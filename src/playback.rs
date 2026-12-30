//! Reference tone and replay output.

use std::f64::consts::TAU;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};
use zeroize::{Zeroize, Zeroizing};

use crate::audio::{stream_candidates, AtomicF32, AudioDevice, AudioResult, Direction, OPEN_TIMEOUT, PREFERRED_SAMPLE_RATE};

pub const REPLAY_LENGTHS: [f64; 4] = [5.0, 10.0, 15.0, 30.0];
pub const DEFAULT_REPLAY_LENGTH: f64 = 10.0;

/// How long the recording stays in memory after listening stops, in seconds.
/// 0 wipes immediately and a negative value keeps it until the app closes.
pub const RETENTION_CHOICES: [(f64, &str); 4] = [(0.0, "On stop"), (60.0, "1 min"), (300.0, "5 min"), (-1.0, "Never")];
pub const DEFAULT_RETENTION: f64 = 300.0;

/// A mono sample source rendered inside the output callback.
pub trait Renderer: Send + 'static {
    fn begin_block(&mut self, frames: usize);
    fn next_sample(&mut self) -> f32;
    fn end_block(&mut self) -> bool;
}

fn build_output<T, R>(device: &cpal::Device, config: &StreamConfig, mut r: R, finished: Arc<AtomicBool>) -> AudioResult<cpal::Stream>
where
    T: SizedSample + FromSample<f32>,
    R: Renderer,
{
    let ch = config.channels as usize;
    let err_flag = finished.clone();
    // Keep feeding silence briefly so the backend can drain the final samples.
    let mut tail = config.sample_rate as usize / 10;
    let mut draining = false;
    device
        .build_output_stream(
            *config,
            move |out: &mut [T], _| {
                if finished.load(Ordering::Relaxed) {
                    out.fill(T::EQUILIBRIUM);
                    return;
                }
                if draining {
                    out.fill(T::EQUILIBRIUM);
                    tail = tail.saturating_sub(out.len() / ch);
                    if tail == 0 {
                        finished.store(true, Ordering::Relaxed);
                    }
                    return;
                }
                r.begin_block(out.len() / ch);
                for frame in out.chunks_exact_mut(ch) {
                    frame.fill(T::from_sample(r.next_sample()));
                }
                draining = r.end_block();
            },
            move |err| {
                use cpal::ErrorKind::*;
                if !matches!(err.kind(), Xrun | DeviceChanged | RealtimeDenied) {
                    err_flag.store(true, Ordering::Relaxed);
                }
            },
            Some(OPEN_TIMEOUT),
        )
        .map_err(|e| output_error(&e))
}

struct OutputStream {
    _stream: cpal::Stream,
    finished: Arc<AtomicBool>,
}

fn open_output<R: Renderer>(
    dev: &AudioDevice,
    preferred: u32,
    mut make: impl FnMut(u32) -> R,
) -> AudioResult<(OutputStream, u32)> {
    let mut last = String::new();
    for cfg in stream_candidates(dev, Direction::Output, preferred)? {
        let rate = cfg.sample_rate();
        let config = dev.stream_config(&cfg);
        let finished = Arc::new(AtomicBool::new(false));
        let r = make(rate);
        let built = match cfg.sample_format() {
            SampleFormat::F32 => build_output::<f32, R>(&dev.device, &config, r, finished.clone()),
            SampleFormat::I16 => build_output::<i16, R>(&dev.device, &config, r, finished.clone()),
            SampleFormat::I32 => build_output::<i32, R>(&dev.device, &config, r, finished.clone()),
            SampleFormat::U16 => build_output::<u16, R>(&dev.device, &config, r, finished.clone()),
            _ => Err(crate::audio::AUDIO_FORMAT.into()),
        };
        match built.and_then(|s| s.play().map(|_| s).map_err(|e| output_error(&e))) {
            Ok(stream) => return Ok((OutputStream { _stream: stream, finished }, rate)),
            Err(e) => last = e,
        }
    }
    Err(if last.is_empty() { crate::audio::AUDIO_DRIVER.into() } else { last })
}

fn output_error(e: &cpal::Error) -> String {
    eprintln!("Audio output error: {e}");
    crate::audio::driver_message(e.kind(), Direction::Output).into()
}

fn active(s: &Option<OutputStream>) -> bool {
    s.as_ref().is_some_and(|s| !s.finished.load(Ordering::Relaxed))
}

// ------------------------------------------------------------------ tone

pub struct ToneControl {
    pub frequency: AtomicF32,
    pub volume: AtomicF32,
    releasing: AtomicBool,
}

pub struct ToneOsc {
    ctl: Arc<ToneControl>,
    sr: f64,
    phase: f64,
    gain: f64,
    ramp: f64,
    freq: f64,
    freq_step: f64,
    vol: f64,
    vol_step: f64,
    releasing: bool,
}

pub const TONE_FADE_SECONDS: f64 = 0.04;

impl ToneOsc {
    pub fn new(ctl: Arc<ToneControl>, sr: u32) -> Self {
        Self {
            freq: ctl.frequency.load() as f64,
            vol: ctl.volume.load() as f64,
            ctl,
            sr: sr as f64,
            phase: 0.0,
            gain: 0.0,
            ramp: 1.0 / (TONE_FADE_SECONDS * sr as f64).max(1.0),
            freq_step: 0.0,
            vol_step: 0.0,
            releasing: false,
        }
    }
}

impl Renderer for ToneOsc {
    fn begin_block(&mut self, frames: usize) {
        let n = frames.max(1) as f64;
        let glide = (n / (0.03 * self.sr)).min(1.0);
        let target = self.ctl.frequency.load() as f64;
        self.freq_step = (target - self.freq) * glide / n;
        self.vol_step = (self.ctl.volume.load() as f64 - self.vol) / n;
        self.releasing = self.ctl.releasing.load(Ordering::Relaxed);
    }
    fn next_sample(&mut self) -> f32 {
        self.freq += self.freq_step;
        self.vol += self.vol_step;
        self.gain = if self.releasing { (self.gain - self.ramp).max(0.0) } else { (self.gain + self.ramp).min(1.0) };
        let out = self.phase.sin() * self.gain * self.vol;
        self.phase = (self.phase + TAU * self.freq / self.sr) % TAU;
        out as f32
    }
    fn end_block(&mut self) -> bool {
        self.releasing && self.gain <= 0.0
    }
}

pub struct ToneGenerator {
    ctl: Arc<ToneControl>,
    stream: Option<OutputStream>,
    pub frequency: f64,
}

impl Default for ToneGenerator {
    fn default() -> Self {
        Self::new(165.0, 0.2)
    }
}

impl ToneGenerator {
    pub fn new(frequency: f64, volume: f32) -> Self {
        Self {
            ctl: Arc::new(ToneControl {
                frequency: AtomicF32::new(frequency as f32),
                volume: AtomicF32::new(volume),
                releasing: AtomicBool::new(false),
            }),
            stream: None,
            frequency,
        }
    }
    pub fn control(&self) -> Arc<ToneControl> {
        self.ctl.clone()
    }
    pub fn set_frequency(&mut self, hz: f64) {
        self.frequency = hz;
        self.ctl.frequency.store(hz as f32);
    }
    pub fn set_volume(&self, v: f32) {
        self.ctl.volume.store(v);
    }
    pub fn is_active(&self) -> bool {
        active(&self.stream)
    }
    pub fn is_playing(&self) -> bool {
        self.is_active() && !self.ctl.releasing.load(Ordering::Relaxed)
    }
    pub fn play(&mut self, dev: &AudioDevice) -> AudioResult<()> {
        self.ctl.releasing.store(false, Ordering::Relaxed);
        if self.is_active() {
            return Ok(());
        }
        self.stream = None;
        let ctl = self.ctl.clone();
        let (s, _) = open_output(dev, PREFERRED_SAMPLE_RATE, |rate| ToneOsc::new(ctl.clone(), rate))?;
        self.stream = Some(s);
        Ok(())
    }
    pub fn stop(&self) {
        self.ctl.releasing.store(true, Ordering::Relaxed);
    }
    pub fn poll(&mut self) {
        if self.stream.is_some() && !self.is_active() {
            self.stream = None;
        }
    }
    pub fn close(&mut self) {
        self.stream = None;
    }
}

// ------------------------------------------------------------------ replay

const REPLAY_FADE: f64 = 0.015;

#[derive(Default)]
pub struct ReplayControl {
    stopping: AtomicBool,
    pos: AtomicUsize,
}

impl ReplayControl {
    pub fn stop(&self) {
        self.stopping.store(true, Ordering::Relaxed);
    }
}

pub struct ReplaySource {
    audio: Zeroizing<Vec<f32>>,
    ctl: Arc<ReplayControl>,
    pos: usize,
    stop_gain: f32,
    step: f32,
    stopping: bool,
}

impl ReplaySource {
    pub fn load(mut audio: Zeroizing<Vec<f32>>, source_rate: u32, output_rate: u32, ctl: Arc<ReplayControl>) -> Self {
        if source_rate != output_rate && audio.len() > 1 {
            let n_out = ((audio.len() as f64 * output_rate as f64 / source_rate as f64).round() as usize).max(1);
            let scale = if n_out > 1 { (audio.len() - 1) as f64 / (n_out - 1) as f64 } else { 0.0 };
            let mut out = Zeroizing::new(Vec::with_capacity(n_out));
            for i in 0..n_out {
                let p = i as f64 * scale;
                let j = (p as usize).min(audio.len() - 1);
                let k = (j + 1).min(audio.len() - 1);
                let f = (p - j as f64) as f32;
                out.push(audio[j] + (audio[k] - audio[j]) * f);
            }
            audio = out;
        }
        let n = audio.len();
        let fade = ((REPLAY_FADE * output_rate as f64) as usize).min(n / 2);
        if fade > 0 {
            for i in 0..fade {
                let g = if fade > 1 { i as f32 / (fade - 1) as f32 } else { 0.0 };
                audio[i] *= g;
                audio[n - 1 - i] *= g;
            }
        }
        for s in audio.iter_mut() {
            *s = s.clamp(-1.0, 1.0);
        }
        ctl.pos.store(0, Ordering::Relaxed);
        ctl.stopping.store(false, Ordering::Relaxed);
        Self { audio, ctl, pos: 0, stop_gain: 1.0, step: (1.0 / (REPLAY_FADE * output_rate as f64).max(1.0)) as f32, stopping: false }
    }
    pub fn len(&self) -> usize {
        self.audio.len()
    }
    pub fn is_empty(&self) -> bool {
        self.audio.is_empty()
    }
    pub fn samples(&self) -> &[f32] {
        &self.audio
    }
}

impl Renderer for ReplaySource {
    fn begin_block(&mut self, _frames: usize) {
        self.stopping = self.ctl.stopping.load(Ordering::Relaxed);
    }
    fn next_sample(&mut self) -> f32 {
        let mut v = 0.0;
        if self.pos < self.audio.len() {
            v = self.audio[self.pos];
            self.audio[self.pos] = 0.0;
            self.pos += 1;
        }
        if self.stopping {
            self.stop_gain = (self.stop_gain - self.step).max(0.0);
            v *= self.stop_gain;
        }
        v
    }
    fn end_block(&mut self) -> bool {
        self.ctl.pos.store(self.pos, Ordering::Relaxed);
        let done = self.pos >= self.audio.len() || (self.stopping && self.stop_gain <= 0.0);
        if done {
            self.audio[self.pos..].zeroize();
        }
        done
    }
}

pub struct ReplayPlayer {
    pub length_seconds: f64,
    ctl: Arc<ReplayControl>,
    stream: Option<OutputStream>,
    len: usize,
    rate: u32,
}

impl Default for ReplayPlayer {
    fn default() -> Self {
        Self { length_seconds: DEFAULT_REPLAY_LENGTH, ctl: Arc::default(), stream: None, len: 0, rate: 44100 }
    }
}

impl ReplayPlayer {
    pub fn is_playing(&self) -> bool {
        active(&self.stream)
    }
    pub fn progress(&self) -> f64 {
        if self.len == 0 {
            0.0
        } else {
            self.ctl.pos.load(Ordering::Relaxed) as f64 / self.len as f64
        }
    }
    pub fn duration(&self) -> f64 {
        self.len as f64 / self.rate as f64
    }
    pub fn play(&mut self, audio: Zeroizing<Vec<f32>>, source_rate: u32, dev: &AudioDevice) -> AudioResult<()> {
        if audio.is_empty() {
            return Err("There is no captured audio to replay yet.".into());
        }
        self.close();
        let limit = (self.length_seconds * source_rate as f64).round() as usize;
        let start = if limit > 0 { audio.len().saturating_sub(limit) } else { 0 };
        let ctl = self.ctl.clone();
        let mut len = 0;
        let (s, rate) = open_output(dev, source_rate, |rate| {
            let src = ReplaySource::load(Zeroizing::new(audio[start..].to_vec()), source_rate, rate, ctl.clone());
            len = src.len();
            src
        })?;
        self.len = len;
        self.rate = rate;
        self.stream = Some(s);
        Ok(())
    }
    pub fn stop(&self) {
        self.ctl.stop();
    }
    pub fn poll(&mut self) {
        if self.stream.is_some() && !self.is_playing() {
            self.close();
        }
    }
    pub fn close(&mut self) {
        // Dropping the stream drops the Zeroizing replay copy.
        self.stream = None;
        self.len = 0;
        self.ctl.pos.store(0, Ordering::Relaxed);
    }
}

// ------------------------------------------------------------------ game mixer

pub type Sound = Arc<Zeroizing<Vec<f32>>>;

struct MixVoice {
    id: u64,
    channel: u8,
    audio: Sound,
    pos: f64,
    gain: f32,
    loop_from: Option<usize>,
}

enum MixCmd {
    Play(MixVoice),
    Stop(u8),
    Gain(u8, f32),
}

#[derive(Default)]
struct MixShared {
    cmds: Vec<MixCmd>,
    /// Channel, id and position of everything playing.
    live: Vec<(u8, u64, f64)>,
}

struct MixSource {
    shared: Arc<std::sync::Mutex<MixShared>>,
    voices: Vec<MixVoice>,
    step: f64,
}

impl Renderer for MixSource {
    fn begin_block(&mut self, _frames: usize) {
        let Ok(mut s) = self.shared.try_lock() else { return };
        for c in s.cmds.drain(..) {
            match c {
                MixCmd::Play(v) => self.voices.push(v),
                MixCmd::Stop(ch) => self.voices.retain(|v| v.channel != ch),
                MixCmd::Gain(ch, g) => self.voices.iter_mut().filter(|v| v.channel == ch).for_each(|v| v.gain = g),
            }
        }
        s.live.clear();
        s.live.extend(self.voices.iter().map(|v| (v.channel, v.id, v.pos)));
    }
    fn next_sample(&mut self) -> f32 {
        let mut out = 0.0;
        for v in &mut self.voices {
            if v.pos as usize >= v.audio.len() {
                match v.loop_from {
                    Some(l) if l < v.audio.len() => v.pos = l as f64,
                    _ => continue,
                }
            }
            let i = v.pos as usize;
            let f = (v.pos - i as f64) as f32;
            let a = v.audio[i];
            let b = v.audio.get(i + 1).copied().unwrap_or(a);
            out += (a + (b - a) * f) * v.gain;
            v.pos += self.step;
        }
        out.clamp(-1.0, 1.0)
    }
    fn end_block(&mut self) -> bool {
        self.voices.retain(|v| v.loop_from.is_some_and(|l| l < v.audio.len()) || (v.pos as usize) < v.audio.len());
        false
    }
}

/// Plays several overlapping sounds, used by the clip game.
#[derive(Default)]
pub struct Mixer {
    shared: Arc<std::sync::Mutex<MixShared>>,
    stream: Option<OutputStream>,
    next: u64,
}

impl Mixer {
    pub fn is_open(&self) -> bool {
        active(&self.stream)
    }
    pub fn open(&mut self, dev: &AudioDevice) -> AudioResult<()> {
        if self.is_open() {
            return Ok(());
        }
        self.close();
        let shared = self.shared.clone();
        let (s, _) = open_output(dev, 48000, |rate| MixSource {
            shared: shared.clone(),
            voices: Vec::with_capacity(32),
            step: crate::clips::CLIP_RATE as f64 / rate as f64,
        })?;
        self.stream = Some(s);
        Ok(())
    }
    fn with<R: Default>(&self, f: impl FnOnce(&mut MixShared) -> R) -> R {
        self.shared.lock().map(|mut s| f(&mut s)).unwrap_or_default()
    }
    pub fn play(&mut self, channel: u8, audio: Sound, gain: f32, loop_from: Option<usize>) {
        if audio.is_empty() || !self.is_open() {
            return;
        }
        self.next += 1;
        let id = self.next;
        self.with(|s| {
            s.live.push((channel, id, 0.0));
            s.cmds.push(MixCmd::Play(MixVoice { id, channel, audio, pos: 0.0, gain, loop_from }));
        });
    }
    pub fn stop(&self, channel: u8) {
        if !self.is_open() {
            return;
        }
        self.with(|s| {
            s.live.retain(|v| v.0 != channel);
            s.cmds.push(MixCmd::Stop(channel));
        });
    }
    pub fn set_gain(&self, channel: u8, gain: f32) {
        if !self.is_open() {
            return;
        }
        self.with(|s| s.cmds.push(MixCmd::Gain(channel, gain)));
    }
    /// Seconds played of the newest sound on a channel.
    pub fn position(&self, channel: u8) -> Option<f64> {
        self.with(|s| s.live.iter().rev().find(|v| v.0 == channel).map(|v| v.2 / crate::clips::CLIP_RATE as f64))
    }
    pub fn close(&mut self) {
        self.stream = None;
        self.shared = Arc::default();
    }
}
