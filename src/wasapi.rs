//! Native Windows microphone capture through WASAPI.
//!
//! The stream uses the exact mix format Windows reports, reads packets on a
//! timer so it never depends on driver events, and falls back to other ways of
//! opening the same microphone when one of them fails or stays silent.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows::core::{Interface, GUID, HSTRING};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED};
use zeroize::{Zeroize, Zeroizing};

use crate::audio::{CaptureShared, CaptureSink, CaptureSource};
use crate::capture::{windows_error_hint, Downmixer, Encoding, MicLevel, Resampler, WaveLayout};

const POLL: Duration = Duration::from_millis(5);
/// 200 ms of buffering inside Windows, in 100 ns units.
const BUFFER_HNS: i64 = 2_000_000;
const OPEN_WAIT: Duration = Duration::from_secs(6);
const NO_PACKETS: Duration = Duration::from_millis(2000);
const SILENCE_PROBE: f64 = 1.5;
const PROBE_LENGTH: Duration = Duration::from_secs(30);
const MAX_RECOVERIES: u32 = 4;

pub enum OpenError {
    /// A known problem with a plain-language remedy.
    Known(&'static str),
    Other(String),
}

struct Failure {
    code: u32,
    text: String,
}

impl Failure {
    fn new(what: &str, e: windows::core::Error) -> Self {
        let code = e.code().0 as u32;
        Self { code, text: format!("{what}: {} (0x{code:08X})", e.message().trim()) }
    }
    fn other(text: &str) -> Self {
        Self { code: 0, text: text.into() }
    }
    fn fatal(&self) -> bool {
        matches!(self.code, 0x8007_0005 | 0x8889_000A | 0x8889_0004)
    }
}

trait Ctx<T> {
    fn ctx(self, what: &str) -> Result<T, Failure>;
}

impl<T> Ctx<T> for windows::core::Result<T> {
    fn ctx(self, what: &str) -> Result<T, Failure> {
        self.map_err(|e| Failure::new(what, e))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Native,
    Raw,
    Converted,
}

impl Mode {
    fn name(self) -> &'static str {
        match self {
            Mode::Native => "WASAPI",
            Mode::Raw => "WASAPI raw",
            Mode::Converted => "WASAPI converted",
        }
    }
}

struct Com(bool);

impl Com {
    fn init() -> Self {
        // SAFETY: paired with CoUninitialize on the same thread when it succeeds.
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: this thread initialised COM and its objects are already released.
            unsafe { CoUninitialize() };
        }
    }
}

struct MixFormat(*mut WAVEFORMATEX);

impl Drop for MixFormat {
    fn drop(&mut self) {
        // SAFETY: the pointer came from GetMixFormat.
        unsafe { CoTaskMemFree(Some(self.0 as *const _)) };
    }
}

impl MixFormat {
    fn layout(&self) -> Option<WaveLayout> {
        // SAFETY: GetMixFormat returns a valid WAVEFORMATEX followed by cbSize extra bytes.
        unsafe {
            let head = std::ptr::read_unaligned(self.0);
            let len = 18 + (head.cbSize as usize).min(22);
            WaveLayout::parse(std::slice::from_raw_parts(self.0 as *const u8, len))
        }
    }
}

fn float_format(rate: u32, channels: u16) -> WAVEFORMATEXTENSIBLE {
    let align = channels * 4;
    WAVEFORMATEXTENSIBLE {
        Format: WAVEFORMATEX {
            wFormatTag: 0xFFFE,
            nChannels: channels,
            nSamplesPerSec: rate,
            nAvgBytesPerSec: rate * align as u32,
            nBlockAlign: align,
            wBitsPerSample: 32,
            cbSize: 22,
        },
        Samples: WAVEFORMATEXTENSIBLE_0 { wValidBitsPerSample: 32 },
        dwChannelMask: if channels == 1 { 0x4 } else { 0x3 },
        SubFormat: GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71),
    }
}

struct Stream {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    layout: WaveLayout,
    mode: Mode,
    opened: Instant,
    got_packets: bool,
    samples: Vec<f32>,
}

impl Stream {
    fn open(device: &IMMDevice, mode: Mode, rate: Option<u32>) -> Result<Self, Failure> {
        // SAFETY: plain COM calls on objects owned by this thread.
        unsafe {
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None).ctx("Activate")?;
            if mode == Mode::Raw {
                let client2: IAudioClient2 = client.cast().ctx("IAudioClient2")?;
                let props = AudioClientProperties {
                    cbSize: std::mem::size_of::<AudioClientProperties>() as u32,
                    bIsOffload: false.into(),
                    eCategory: AudioCategory_Other,
                    Options: AUDCLNT_STREAMOPTIONS_RAW,
                };
                client2.SetClientProperties(&props).ctx("SetClientProperties")?;
            }
            let layout = if mode == Mode::Converted {
                let rate = rate.unwrap_or(48000);
                let fmt = float_format(rate, 1);
                let flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
                client
                    .Initialize(AUDCLNT_SHAREMODE_SHARED, flags, BUFFER_HNS, 0, &fmt as *const _ as *const WAVEFORMATEX, None)
                    .ctx("Initialize")?;
                WaveLayout { rate, channels: 1, encoding: Encoding::F32 }
            } else {
                let fmt = MixFormat(client.GetMixFormat().ctx("GetMixFormat")?);
                let layout = fmt.layout().ok_or_else(|| Failure::other("Unrecognised microphone format"))?;
                client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, BUFFER_HNS, 0, fmt.0, None).ctx("Initialize")?;
                layout
            };
            let capture: IAudioCaptureClient = client.GetService().ctx("GetService")?;
            let frames = client.GetBufferSize().ctx("GetBufferSize")? as usize;
            client.Start().ctx("Start")?;
            Ok(Self {
                client,
                capture,
                layout,
                mode,
                opened: Instant::now(),
                got_packets: false,
                samples: Vec::with_capacity(frames.max(layout.rate as usize / 10) * layout.channels),
            })
        }
    }

    /// Read every waiting packet into `self.samples`. Returns the number of dropouts.
    fn read(&mut self) -> Result<u64, Failure> {
        self.samples.clear();
        let mut dropouts = 0;
        // SAFETY: GetBuffer hands out `frames` readable frames until ReleaseBuffer.
        unsafe {
            loop {
                if self.capture.GetNextPacketSize().ctx("GetNextPacketSize")? == 0 {
                    break;
                }
                let mut data: *mut u8 = std::ptr::null_mut();
                let (mut frames, mut flags) = (0u32, 0u32);
                match self.capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None) {
                    Ok(()) => {}
                    Err(e) if e.code() == AUDCLNT_E_BUFFER_ERROR => break,
                    Err(e) => return Err(Failure::new("GetBuffer", e)),
                }
                if frames == 0 {
                    break;
                }
                if self.got_packets && flags & AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.0 as u32 != 0 {
                    dropouts += 1;
                }
                self.got_packets = true;
                let count = frames as usize * self.layout.channels;
                if data.is_null() || flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                    self.samples.resize(self.samples.len() + count, 0.0);
                } else {
                    let bytes = std::slice::from_raw_parts(data, frames as usize * self.layout.frame_bytes());
                    self.layout.decode_append(bytes, &mut self.samples);
                }
                self.capture.ReleaseBuffer(frames).ctx("ReleaseBuffer")?;
                if self.samples.len() > self.layout.rate as usize * self.layout.channels {
                    break;
                }
            }
        }
        Ok(dropouts)
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: the client belongs to this thread.
        let _ = unsafe { self.client.Stop() };
        self.samples.zeroize();
    }
}

/// Converts one stream's packets into mono at the rate the analyser expects.
struct Pipe {
    mixer: Downmixer,
    resampler: Option<Resampler>,
    mono: Zeroizing<Vec<f32>>,
    out: Zeroizing<Vec<f32>>,
}

impl Pipe {
    fn new(layout: WaveLayout, target: u32) -> Self {
        let cap = (layout.rate.max(target) / 2) as usize;
        Self {
            mixer: Downmixer::new(layout.channels, layout.rate),
            resampler: (layout.rate != target).then(|| Resampler::new(layout.rate, target)),
            mono: Zeroizing::new(Vec::with_capacity(cap)),
            out: Zeroizing::new(Vec::with_capacity(cap)),
        }
    }

    fn run(&mut self, samples: &[f32]) -> &[f32] {
        self.mixer.mix(samples, &mut self.mono);
        match self.resampler.as_mut() {
            Some(r) => {
                r.process(&self.mono, &mut self.out);
                &self.out
            }
            None => &self.mono,
        }
    }
}

fn open_first(device: &IMMDevice, modes: &[Mode], rate: Option<u32>) -> Result<Stream, Failure> {
    let mut first: Option<Failure> = None;
    for &mode in modes {
        match Stream::open(device, mode, rate) {
            Ok(s) => return Ok(s),
            Err(e) if e.fatal() => return Err(e),
            Err(e) => {
                first.get_or_insert(e);
            }
        }
    }
    Err(first.unwrap_or_else(|| Failure::other("No capture mode available")))
}

fn level(volume: &Option<IAudioEndpointVolume>) -> MicLevel {
    let Some(v) = volume else { return MicLevel::Normal };
    // SAFETY: plain COM calls on an object owned by this thread.
    unsafe {
        let muted = v.GetMute().map(|m| m.as_bool()).unwrap_or(false);
        MicLevel::from_controls(muted, v.GetMasterVolumeLevelScalar().unwrap_or(1.0))
    }
}

fn active(device: &IMMDevice) -> bool {
    // SAFETY: plain COM call on an object owned by this thread.
    unsafe { device.GetState() }.is_ok_and(|s| s == DEVICE_STATE_ACTIVE)
}

fn describe(s: &Stream) -> String {
    format!("{} · {}", s.mode.name(), s.layout.describe())
}

/// Handle to the capture thread. Dropping it stops capture.
pub struct Capture {
    stop: Arc<AtomicBool>,
    done: mpsc::Receiver<()>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            t.thread().unpark();
            // Never let a stuck driver freeze the interface.
            if !matches!(self.done.recv_timeout(Duration::from_secs(2)), Err(mpsc::RecvTimeoutError::Timeout)) {
                let _ = t.join();
            }
        }
    }
}

type Opened = Result<(u32, CaptureSource), Failure>;

pub fn open(id: &str, raw: bool, shared: Arc<CaptureShared>) -> Result<(Capture, u32, CaptureSource), OpenError> {
    let stop = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel::<Opened>();
    let (done_tx, done) = mpsc::channel::<()>();
    let (id, flag) = (id.to_string(), stop.clone());
    let thread = std::thread::Builder::new()
        .name("wasapi-capture".into())
        .spawn(move || {
            let _done = done_tx;
            let _com = Com::init();
            run(&id, raw, &shared, &flag, tx);
        })
        .map_err(|e| OpenError::Other(e.to_string()))?;
    let capture = Capture { stop, done, thread: Some(thread) };
    match rx.recv_timeout(OPEN_WAIT) {
        Ok(Ok((rate, source))) => Ok((capture, rate, source)),
        Ok(Err(e)) => Err(windows_error_hint(e.code).map_or(OpenError::Other(e.text), OpenError::Known)),
        Err(_) => Err(OpenError::Other("Windows did not answer while opening the microphone".into())),
    }
}

fn run(id: &str, raw: bool, shared: &Arc<CaptureShared>, stop: &AtomicBool, tx: mpsc::Sender<Opened>) {
    let modes: &[Mode] = if raw { &[Mode::Raw, Mode::Native, Mode::Converted] } else { &[Mode::Native, Mode::Converted, Mode::Raw] };
    // SAFETY: plain COM calls on objects owned by this thread.
    let opened = unsafe {
        (|| {
            let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ctx("MMDeviceEnumerator")?;
            let device = enumerator.GetDevice(&HSTRING::from(id)).ctx("GetDevice")?;
            let stream = open_first(&device, modes, None)?;
            let volume: Option<IAudioEndpointVolume> = device.Activate(CLSCTX_ALL, None).ok();
            Ok::<_, Failure>((device, stream, volume))
        })()
    };
    let (device, mut stream, volume) = match opened {
        Ok(v) => v,
        Err(e) => {
            let _ = tx.send(Err(e));
            return;
        }
    };
    let rate = stream.layout.rate;
    let (mut sink, source): (CaptureSink, CaptureSource) = CaptureSink::pair(rate, 1, shared.clone());
    shared.set_details(describe(&stream));
    shared.set_level(level(&volume));
    shared.touch();
    if tx.send(Ok((rate, source))).is_err() {
        return;
    }

    let mut pipe = Pipe::new(stream.layout, rate);
    let mut tried = vec![stream.mode];
    let mut recoveries = 0;
    let mut heard = false;
    let mut silent_frames = 0usize;
    let mut probed = raw || stream.mode == Mode::Raw;
    let mut probe: Option<(Stream, Pipe, f64)> = None;
    let mut checked = Instant::now();

    while !stop.load(Ordering::Relaxed) {
        std::thread::park_timeout(POLL);

        if checked.elapsed() >= Duration::from_millis(200) {
            checked = Instant::now();
            if !active(&device) {
                shared.fail(crate::capture::MIC_GONE.into());
                return;
            }
            shared.set_level(level(&volume));
        }

        let mut next: Option<Stream> = None;
        match stream.read() {
            Ok(dropouts) => {
                shared.add_overflows(dropouts);
                if !stream.samples.is_empty() {
                    shared.arrived();
                    if recoveries > 0 && stream.opened.elapsed() > Duration::from_secs(10) {
                        recoveries = 0;
                    }
                    let mono = pipe.run(&stream.samples);
                    if !heard {
                        if mono.iter().any(|&v| v != 0.0) {
                            heard = true;
                            probe = None;
                        } else {
                            silent_frames += mono.len();
                        }
                    }
                    sink.push_interleaved(mono);
                } else if !stream.got_packets && stream.opened.elapsed() > NO_PACKETS {
                    let rest: Vec<Mode> = modes.iter().copied().filter(|m| !tried.contains(m)).collect();
                    tried.extend(&rest);
                    if !rest.is_empty() {
                        next = open_first(&device, &rest, Some(rate)).ok();
                    }
                }
            }
            Err(e) => {
                recoveries += 1;
                if recoveries > MAX_RECOVERIES || !active(&device) {
                    shared.note_driver_error(&e.text);
                    shared.fail(windows_error_hint(e.code).unwrap_or(crate::audio::AUDIO_DRIVER).to_string());
                    return;
                }
                shared.touch();
                std::thread::sleep(Duration::from_millis(150));
                match open_first(&device, modes, Some(rate)) {
                    Ok(s) => next = Some(s),
                    Err(e) => {
                        shared.note_driver_error(&e.text);
                        shared.fail(windows_error_hint(e.code).unwrap_or(crate::audio::AUDIO_DRIVER).to_string());
                        return;
                    }
                }
            }
        }

        // Some drivers' effects silence the normal stream. Listen to the
        // unprocessed stream alongside it and switch only if that one hears sound.
        if !heard && !probed && silent_frames as f64 > SILENCE_PROBE * rate as f64 && shared.level() == MicLevel::Normal {
            probed = true;
            if let Ok(s) = Stream::open(&device, Mode::Raw, None) {
                let p = Pipe::new(s.layout, rate);
                probe = Some((s, p, 0.0));
            }
        }
        if let Some((s, p, loud)) = probe.as_mut() {
            let mut keep = s.opened.elapsed() < PROBE_LENGTH;
            match s.read() {
                Ok(_) if !s.samples.is_empty() => {
                    let mono = p.run(&s.samples);
                    let secs = mono.len() as f64 / rate as f64;
                    if crate::capture::ac_rms(mono) > 0.01 {
                        *loud += secs;
                    } else {
                        *loud = (*loud - secs * 0.25).max(0.0);
                    }
                }
                Ok(_) => {}
                Err(_) => keep = false,
            }
            if *loud > 0.3 {
                heard = true;
                next = probe.take().map(|(s, _, _)| s);
            } else if !keep {
                probe = None;
            }
        }

        if let Some(s) = next {
            stream = s;
            pipe = Pipe::new(stream.layout, rate);
            shared.set_details(describe(&stream));
            shared.touch();
        }
    }
}
