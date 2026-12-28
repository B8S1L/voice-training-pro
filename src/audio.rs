//! Microphone capture, lock-free transfer and the in-memory replay history.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample, StreamConfig};
use rtrb::{Consumer, Producer, RingBuffer};
use zeroize::{Zeroize, Zeroizing};

pub const PREFERRED_SAMPLE_RATE: u32 = 44100;
pub const REPLAY_SECONDS: f64 = 30.0;
pub const STALL_SECONDS: f64 = 1.0;
/// How often the watcher checks that the active microphone still exists.
pub const PRESENCE_SECONDS: f64 = 0.4;
pub(crate) const OPEN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);

pub type AudioResult<T> = Result<T, String>;

/// Atomic f32 for lock-free control values.
#[derive(Default)]
pub struct AtomicF32(AtomicU32);

impl AtomicF32 {
    pub fn new(v: f32) -> Self {
        Self(AtomicU32::new(v.to_bits()))
    }
    pub fn load(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }
    pub fn store(&self, v: f32) {
        self.0.store(v.to_bits(), Ordering::Relaxed)
    }
}

// ------------------------------------------------------------------ devices

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Direction {
    Input,
    Output,
}

#[derive(Clone)]
pub struct AudioDevice {
    pub name: String,
    pub label: String,
    pub(crate) device: cpal::Device,
}

#[derive(Default)]
pub struct DeviceList {
    pub devices: Vec<AudioDevice>,
    pub default: Option<usize>,
}

/// Enumerate input and output devices over a single host connection.
pub fn scan_devices() -> (DeviceList, DeviceList) {
    let host = cpal::default_host();
    let all: Vec<cpal::Device> = host.devices().map(|i| i.collect()).unwrap_or_default();
    (list_devices(&host, &all, Direction::Input), list_devices(&host, &all, Direction::Output))
}

/// Hide ALSA plugin aliases and output monitors so the list shows real devices.
fn usable_device(host: cpal::HostId, id: &str) -> bool {
    match host {
        cpal::HostId::PulseAudio => !id.ends_with(".monitor"),
        cpal::HostId::Alsa => matches!(id, "default" | "pipewire" | "pulse") || id.starts_with("plughw:"),
    }
}

fn list_devices(host: &cpal::Host, all: &[cpal::Device], dir: Direction) -> DeviceList {
    let hid = host.id();
    let api = hid.name();
    let default = match dir {
        Direction::Input => host.default_input_device(),
        Direction::Output => host.default_output_device(),
    };
    let default_id = default.as_ref().and_then(|d| d.id().ok()).map(|i| i.id().to_string());
    let mut list = DeviceList::default();
    for device in all {
        let supported = match dir {
            Direction::Input => device.supports_input(),
            Direction::Output => device.supports_output(),
        };
        let Ok(id) = device.id() else { continue };
        let name = id.id().to_string();
        let is_default = Some(&name) == default_id.as_ref();
        if !supported || !(is_default || usable_device(hid, &name)) || list.devices.iter().any(|d| d.name == name) {
            continue;
        }
        if is_default {
            list.default = Some(list.devices.len());
        }
        list.devices.push(AudioDevice::new(name, api, device.clone()));
    }
    if list.default.is_none() {
        if let (Some(device), Some(name)) = (default, default_id) {
            list.devices.insert(0, AudioDevice::new(name, api, device));
            list.default = Some(0);
        } else if !list.devices.is_empty() {
            list.default = Some(0);
        }
    }
    list
}

/// Readable name for an ALSA device.
pub fn alsa_label(id: &str, desc: &str) -> String {
    match id {
        "default" => "System default".into(),
        "pipewire" => "PipeWire".into(),
        "pulse" => "PulseAudio".into(),
        _ => {
            let (card, dev) = desc.split_once(", ").unwrap_or((desc, ""));
            let card = card.trim();
            let dev = dev.trim();
            if dev.is_empty() || dev == card || dev == "USB Audio" {
                card.to_string()
            } else {
                format!("{card} · {dev}")
            }
        }
    }
}

/// Watches whether the active input device is still present.
struct PresenceWatcher {
    stop: Arc<AtomicBool>,
}

impl PresenceWatcher {
    fn start(id: cpal::DeviceId, shared: Arc<CaptureShared>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let _ = std::thread::Builder::new().name("device-watch".into()).spawn(move || {
            let Ok(host) = cpal::host_from_id(id.host()) else { return };
            // Only trust the watcher once it has seen the device at least once.
            let mut seen = false;
            let mut misses = 0;
            while !flag.load(Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_secs_f64(PRESENCE_SECONDS));
                if flag.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(mut devices) = host.devices() else { continue };
                if devices.any(|d| d.id().is_ok_and(|d| d == id)) {
                    seen = true;
                    misses = 0;
                } else if seen {
                    misses += 1;
                    if misses >= 2 {
                        shared.failed.store(true, Ordering::Relaxed);
                        break;
                    }
                } else {
                    break;
                }
            }
        });
        Self { stop }
    }
}

impl Drop for PresenceWatcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl AudioDevice {
    fn new(name: String, api: &str, device: cpal::Device) -> Self {
        let shown = device.description().map(|d| d.name().to_string()).unwrap_or_else(|_| name.clone());
        let shown = shown.lines().next().unwrap_or(&name).to_string();
        let shown = if api == "ALSA" { alsa_label(&name, &shown) } else { shown };
        let label = format!("{shown} ({api})");
        Self { name, label, device }
    }

    /// PulseAudio's default buffering is far too long for live feedback.
    pub(crate) fn stream_config(&self, cfg: &cpal::SupportedStreamConfig) -> StreamConfig {
        let mut config = cfg.config();
        if self.device.id().is_ok_and(|i| i.host() == cpal::HostId::PulseAudio) {
            config.buffer_size = cpal::BufferSize::Fixed(config.sample_rate / 50);
        }
        config
    }
}

fn format_rank(f: SampleFormat) -> u8 {
    match f {
        SampleFormat::F32 => 0,
        SampleFormat::I16 => 1,
        SampleFormat::I32 => 2,
        SampleFormat::U16 => 3,
        _ => 9,
    }
}

/// Candidate stream configurations, best first.
pub(crate) fn stream_candidates(dev: &AudioDevice, dir: Direction, preferred: u32) -> AudioResult<Vec<cpal::SupportedStreamConfig>> {
    let (default, ranges): (_, Vec<_>) = match dir {
        Direction::Input => (
            dev.device.default_input_config(),
            dev.device.supported_input_configs().map(|i| i.collect()).unwrap_or_default(),
        ),
        Direction::Output => (
            dev.device.default_output_config(),
            dev.device.supported_output_configs().map(|i| i.collect()).unwrap_or_default(),
        ),
    };
    let native = default.as_ref().map(|c| c.sample_rate()).unwrap_or(0);
    let mut rates = Vec::new();
    for r in [preferred, native, 48000, 44100, 32000, 22050, 16000] {
        if r >= 8000 && !rates.contains(&r) {
            rates.push(r);
        }
    }
    let channel_pref = if dir == Direction::Input { [1u16, 2] } else { [2u16, 1] };
    let mut out = Vec::new();
    for rate in rates {
        let mut best: Option<(u32, cpal::SupportedStreamConfig)> = None;
        for r in &ranges {
            let rank = format_rank(r.sample_format());
            if rank == 9 || r.channels() == 0 {
                continue;
            }
            let Some(cfg) = r.try_with_sample_rate(rate) else { continue };
            let ch = channel_pref.iter().position(|&c| c == r.channels()).unwrap_or(2 + r.channels() as usize);
            let score = ch as u32 * 10 + rank as u32;
            if best.as_ref().is_none_or(|(s, _)| score < *s) {
                best = Some((score, cfg));
            }
        }
        if let Some((_, cfg)) = best {
            out.push(cfg);
        }
    }
    if let Ok(cfg) = default {
        if format_rank(cfg.sample_format()) != 9 && cfg.sample_rate() >= 8000 && !out.contains(&cfg) {
            out.push(cfg);
        }
    }
    if out.is_empty() {
        return Err(format!("No supported audio format for '{}'.", dev.label));
    }
    Ok(out)
}

// ------------------------------------------------------------------ history

/// Circular buffer of mono samples shared lock-free between one writer and readers.
pub struct History {
    data: Box<[AtomicU32]>,
    total: AtomicU64,
}

impl History {
    pub fn new(capacity: usize) -> Self {
        assert!(capacity > 0);
        Self { data: (0..capacity).map(|_| AtomicU32::new(0)).collect(), total: AtomicU64::new(0) }
    }
    pub fn capacity(&self) -> usize {
        self.data.len()
    }
    pub fn total_written(&self) -> u64 {
        self.total.load(Ordering::Acquire)
    }
    pub fn available(&self) -> usize {
        (self.total_written().min(self.capacity() as u64)) as usize
    }
    pub fn write(&self, samples: &[f32]) {
        let cap = self.capacity() as u64;
        let mut total = self.total.load(Ordering::Relaxed);
        let mut s = samples;
        if s.len() as u64 > cap {
            let skip = s.len() as u64 - cap;
            total += skip;
            s = &s[skip as usize..];
        }
        for &v in s {
            self.data[(total % cap) as usize].store(v.to_bits(), Ordering::Relaxed);
            total += 1;
        }
        self.total.store(total, Ordering::Release);
    }
    /// Copy samples beginning at absolute index `start` into `out`.
    pub fn read_range(&self, start: u64, out: &mut [f32]) -> bool {
        let cap = self.capacity() as u64;
        let total = self.total_written();
        let oldest = total.saturating_sub(cap);
        if start < oldest || start + out.len() as u64 > total {
            return false;
        }
        for (i, o) in out.iter_mut().enumerate() {
            *o = f32::from_bits(self.data[((start + i as u64) % cap) as usize].load(Ordering::Relaxed));
        }
        true
    }
    pub fn read_latest(&self, count: Option<usize>) -> Zeroizing<Vec<f32>> {
        let total = self.total_written();
        let avail = total.min(self.capacity() as u64) as usize;
        let n = count.map_or(avail, |c| c.min(avail));
        let mut out = Zeroizing::new(vec![0.0; n]);
        self.read_range(total - n as u64, &mut out);
        out
    }
    /// True when every slot holds zero.
    pub fn is_wiped(&self) -> bool {
        self.data.iter().all(|s| s.load(Ordering::Relaxed) == 0)
    }
    pub fn clear(&self) {
        for slot in self.data.iter() {
            slot.store(0, Ordering::Relaxed);
        }
        std::sync::atomic::compiler_fence(Ordering::SeqCst);
        self.total.store(0, Ordering::Release);
    }
}

impl Drop for History {
    fn drop(&mut self) {
        for slot in self.data.iter_mut() {
            slot.get_mut().zeroize();
        }
    }
}

// ------------------------------------------------------------------ capture

/// The producer half living inside the audio callback.
pub struct CaptureSink {
    producer: Producer<f32>,
    shared: Arc<CaptureShared>,
    channels: usize,
}

pub struct CaptureShared {
    paused: AtomicBool,
    overflow: AtomicU64,
    failed: AtomicBool,
    last_callback_ms: AtomicU64,
    started: AtomicBool,
    epoch: Instant,
}

impl CaptureShared {
    fn new() -> Self {
        Self {
            paused: AtomicBool::new(false),
            overflow: AtomicU64::new(0),
            failed: AtomicBool::new(false),
            last_callback_ms: AtomicU64::new(0),
            started: AtomicBool::new(false),
            epoch: Instant::now(),
        }
    }
    fn now_ms(&self) -> u64 {
        self.epoch.elapsed().as_millis() as u64
    }
    fn touch(&self) {
        self.last_callback_ms.store(self.now_ms(), Ordering::Relaxed);
    }
}

impl CaptureSink {
    /// Downmix interleaved input to mono straight into the ring. No allocation, no locks.
    pub fn push_interleaved<T: Sample>(&mut self, data: &[T])
    where
        f32: FromSample<T>,
    {
        if self.shared.paused.load(Ordering::Relaxed) {
            return;
        }
        let ch = self.channels;
        let frames = data.len() / ch;
        let n = frames.min(self.producer.slots());
        if n < frames {
            self.shared.overflow.fetch_add(1, Ordering::Relaxed);
        }
        if n == 0 {
            return;
        }
        if let Ok(chunk) = self.producer.write_chunk_uninit(n) {
            let inv = 1.0 / ch as f32;
            chunk.fill_from_iter(data.chunks_exact(ch).take(n).map(|frame| {
                if ch == 1 {
                    frame[0].to_sample::<f32>()
                } else {
                    let mut acc = 0.0f32;
                    for &s in frame {
                        acc += s.to_sample::<f32>();
                    }
                    acc * inv
                }
            }));
        }
    }
}

/// Consumer half of the SPSC ring; wipes every slot it reads.
pub struct CaptureSource {
    consumer: Consumer<f32>,
}

impl CaptureSource {
    /// Move all pending samples into `history`.
    pub fn drain_into(&mut self, history: &History) -> usize {
        let n = self.consumer.slots();
        if n == 0 {
            return 0;
        }
        if let Ok(mut chunk) = self.consumer.read_chunk(n) {
            let (a, b) = chunk.as_mut_slices();
            history.write(a);
            history.write(b);
            a.zeroize();
            b.zeroize();
            chunk.commit_all();
        }
        n
    }
    pub fn pending(&self) -> usize {
        self.consumer.slots()
    }
    pub fn wipe(&mut self) {
        let n = self.consumer.slots();
        if n > 0 {
            if let Ok(mut chunk) = self.consumer.read_chunk(n) {
                let (a, b) = chunk.as_mut_slices();
                a.zeroize();
                b.zeroize();
                chunk.commit_all();
            }
        }
    }
}

impl Drop for CaptureSource {
    fn drop(&mut self) {
        self.wipe();
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Health {
    Ok,
    Xrun,
    Disconnected,
}

pub struct AudioEngine {
    pub sample_rate: u32,
    pub device: Option<String>,
    pub history: Arc<History>,
    stream: Option<cpal::Stream>,
    watcher: Option<PresenceWatcher>,
    shared: Arc<CaptureShared>,
    configured: bool,
    manual: Option<(CaptureSink, CaptureSource)>,
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioEngine {
    pub fn new() -> Self {
        Self {
            sample_rate: PREFERRED_SAMPLE_RATE,
            device: None,
            history: Arc::new(History::new((PREFERRED_SAMPLE_RATE as f64 * REPLAY_SECONDS) as usize)),
            stream: None,
            watcher: None,
            shared: Arc::new(CaptureShared::new()),
            configured: false,
            manual: None,
        }
    }

    pub fn is_running(&self) -> bool {
        self.stream.is_some()
    }

    pub fn overflow_count(&self) -> u64 {
        self.shared.overflow.load(Ordering::Relaxed)
    }

    pub fn health(&self) -> Health {
        if self.stream.is_none() {
            return Health::Ok;
        }
        let s = &self.shared;
        let idle = s.now_ms().saturating_sub(s.last_callback_ms.load(Ordering::Relaxed)) as f64 / 1000.0;
        // Give a freshly opened device extra time to deliver its first buffer.
        let idle = if s.started.load(Ordering::Relaxed) { idle } else { (idle - 1.0).max(0.0) };
        classify_health(s.failed.load(Ordering::Relaxed), idle, self.overflow_count())
    }

    pub fn buffered_seconds(&self) -> f64 {
        self.history.available() as f64 / self.sample_rate as f64
    }

    pub fn configure(&mut self, sample_rate: u32, device: Option<String>) {
        if self.configured && sample_rate == self.sample_rate && device == self.device {
            return;
        }
        self.history.clear();
        self.sample_rate = sample_rate;
        self.device = device;
        self.history = Arc::new(History::new((sample_rate as f64 * REPLAY_SECONDS) as usize));
        self.configured = true;
    }

    /// Create the SPSC pair used between the capture callback and the DSP worker.
    pub fn channel(&self, channels: usize) -> (CaptureSink, CaptureSource) {
        let (producer, consumer) = RingBuffer::new(self.sample_rate as usize);
        (CaptureSink { producer, shared: self.shared.clone(), channels }, CaptureSource { consumer })
    }

    /// Open the microphone and return the consumer end for the DSP worker.
    pub fn start(&mut self, dev: &AudioDevice) -> AudioResult<CaptureSource> {
        self.stop();
        let paused = self.shared.paused.load(Ordering::Relaxed);
        self.shared = Arc::new(CaptureShared::new());
        self.shared.paused.store(paused, Ordering::Relaxed);
        let mut last = String::new();
        for cfg in stream_candidates(dev, Direction::Input, PREFERRED_SAMPLE_RATE)? {
            self.configure(cfg.sample_rate(), Some(dev.name.clone()));
            let (sink, source) = self.channel(cfg.channels() as usize);
            let config = dev.stream_config(&cfg);
            let built = match cfg.sample_format() {
                SampleFormat::F32 => build_input::<f32>(&dev.device, &config, sink),
                SampleFormat::I16 => build_input::<i16>(&dev.device, &config, sink),
                SampleFormat::I32 => build_input::<i32>(&dev.device, &config, sink),
                SampleFormat::U16 => build_input::<u16>(&dev.device, &config, sink),
                other => Err(format!("unsupported sample format {other:?}")),
            };
            match built {
                Ok(stream) => {
                    self.shared.touch();
                    match stream.play() {
                        Ok(()) => {
                            self.stream = Some(stream);
                            if let Ok(id) = dev.device.id() {
                                self.watcher = Some(PresenceWatcher::start(id, self.shared.clone()));
                            }
                            return Ok(source);
                        }
                        Err(e) => last = e.to_string(),
                    }
                }
                Err(e) => last = e,
            }
        }
        Err(format!("Could not open the microphone: {last}"))
    }

    /// Feed samples through the same SPSC path without a device.
    pub fn feed(&mut self, samples: &[f32], channels: usize) {
        if self.manual.as_ref().is_none_or(|(s, _)| s.channels != channels) {
            self.manual = Some(self.channel(channels.max(1)));
        }
        let (sink, source) = self.manual.as_mut().unwrap();
        for part in samples.chunks((self.sample_rate as usize / 2).max(1) * channels.max(1)) {
            sink.push_interleaved(part);
            source.drain_into(&self.history);
        }
    }

    pub fn set_paused(&self, paused: bool) {
        self.shared.paused.store(paused, Ordering::Relaxed);
    }

    pub fn stop(&mut self) {
        self.watcher = None;
        if let Some(stream) = self.stream.take() {
            let _ = stream.pause();
            drop(stream);
        }
    }

    pub fn snapshot(&self, seconds: Option<f64>) -> Zeroizing<Vec<f32>> {
        match seconds {
            None => self.history.read_latest(None),
            Some(s) => {
                let s = s.clamp(0.0, REPLAY_SECONDS);
                self.history.read_latest(Some((s * self.sample_rate as f64).round() as usize))
            }
        }
    }

    pub fn clear(&mut self) {
        if let Some((_, source)) = self.manual.as_mut() {
            source.wipe();
        }
        self.history.clear();
    }

    pub fn shutdown(&mut self) {
        self.stop();
        self.manual = None;
        self.history.clear();
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.shutdown();
    }
}

pub fn classify_health(failed: bool, idle_seconds: f64, overflows: u64) -> Health {
    if failed || idle_seconds > STALL_SECONDS {
        Health::Disconnected
    } else if overflows > 0 {
        Health::Xrun
    } else {
        Health::Ok
    }
}

fn build_input<T>(device: &cpal::Device, config: &StreamConfig, mut sink: CaptureSink) -> AudioResult<cpal::Stream>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let errors = sink.shared.clone();
    let rate = config.sample_rate as f64;
    let mut expected: Option<cpal::StreamInstant> = None;
    device
        .build_input_stream(
            *config,
            move |data: &[T], info: &cpal::InputCallbackInfo| {
                sink.shared.touch();
                sink.shared.started.store(true, Ordering::Relaxed);
                // Not every backend reports xruns, so also detect gaps in the capture clock.
                let capture = info.timestamp().capture;
                if let Some(prev) = expected {
                    if let Some(gap) = capture.checked_duration_since(prev) {
                        if gap.as_secs_f64() > 0.25 {
                            sink.shared.overflow.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                }
                let frames = data.len() / sink.channels;
                expected = capture.checked_add(std::time::Duration::from_secs_f64(frames as f64 / rate));
                sink.push_interleaved(data);
            },
            move |err| match err.kind() {
                cpal::ErrorKind::Xrun => {
                    errors.overflow.fetch_add(1, Ordering::Relaxed);
                }
                cpal::ErrorKind::DeviceChanged | cpal::ErrorKind::RealtimeDenied => {}
                _ => errors.failed.store(true, Ordering::Relaxed),
            },
            Some(OPEN_TIMEOUT),
        )
        .map_err(|e| e.to_string())
}
