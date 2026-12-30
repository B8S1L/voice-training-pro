//! Loading the user's own clips and scoring how closely an impression matches them.

use std::f64::consts::PI;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

use rustfft::num_complex::Complex;
use rustfft::FftPlanner;
use symphonia::core::audio::{Channels, SampleBuffer};
use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error;
use symphonia::core::formats::{FormatOptions, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;

use crate::dsp::YinPitchDetector;

/// Sample rate every clip and take is converted to.
pub const CLIP_RATE: u32 = 24000;
/// Longest stretch of a file held in memory.
pub const MAX_SOURCE_SECONDS: f64 = 180.0;
pub const MIN_CLIP_SECONDS: f64 = 0.4;
pub const MAX_CLIP_SECONDS: f64 = 60.0;
/// Length picked automatically from a longer file.
pub const AUTO_CLIP_SECONDS: f64 = 6.0;

pub const EXTENSIONS: [&str; 16] = ["wav", "mp3", "ogg", "oga", "flac", "m4a", "aac", "opus", "mp4", "m4v", "mov", "mkv", "webm", "avi", "wma", "ogv"];
pub const VIDEO_EXTENSIONS: [&str; 7] = ["mp4", "m4v", "mov", "mkv", "webm", "avi", "ogv"];

pub fn extension(path: &Path) -> String {
    path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase()
}
pub fn is_media(path: &Path) -> bool {
    EXTENSIONS.contains(&extension(path).as_str())
}
pub fn is_video(path: &Path) -> bool {
    VIDEO_EXTENSIONS.contains(&extension(path).as_str())
}

pub const CLIP_UNREADABLE: &str = "That file could not be opened.";
pub const CLIP_UNSUPPORTED: &str = "No playable sound was found in that file. Try a WAV, MP3, OGG, FLAC or MP4 file.";
pub const CLIP_NEEDS_FFMPEG: &str = "No playable sound was found in that file. Try a WAV or MP3 file, or install FFmpeg to open more formats.";
pub const CLIP_TOO_SHORT: &str = "That clip is too short. Use one that lasts at least half a second.";
pub const CLIP_SILENT: &str = "That part of the clip is silent. Choose a part with sound.";
pub const TAKE_SILENT: &str = "We couldn't hear you. Try again a little closer to the microphone.";

// ------------------------------------------------------------------ loading

/// Mono audio decoded from part of a file.
#[derive(Clone, Debug, Default)]
pub struct Source {
    pub samples: Vec<f32>,
    /// Where `samples` begins in the file, in seconds.
    pub offset: f64,
    /// Length of the whole file when known.
    pub total: Option<f64>,
}

impl Source {
    pub fn seconds(&self) -> f64 {
        self.samples.len() as f64 / CLIP_RATE as f64
    }
    pub fn has_more(&self) -> bool {
        self.total.is_some_and(|t| t > self.offset + self.seconds() + 1.0)
    }
}

/// Convert mono audio to [`CLIP_RATE`], filtering out what the lower rate can't hold.
pub fn resample(x: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || x.is_empty() || from == 0 {
        return x.to_vec();
    }
    let ratio = to as f64 / from as f64;
    let n = (x.len() as f64 * ratio).round() as usize;
    let cutoff = ratio.min(1.0) * 0.95;
    const TAPS: f64 = 8.0;
    const PHASES: usize = 64;
    let half = (TAPS / cutoff).ceil() as isize;
    let width = (2 * half) as usize;
    let mut table = vec![0f32; PHASES * width];
    for (p, row) in table.chunks_exact_mut(width).enumerate() {
        let frac = p as f64 / PHASES as f64;
        let mut sum = 0.0;
        for (k, w) in row.iter_mut().enumerate() {
            let d = (k as isize - half + 1) as f64 - frac;
            let t = d * cutoff;
            let sinc = if t.abs() < 1e-9 { 1.0 } else { (PI * t).sin() / (PI * t) };
            let win = 0.5 + 0.5 * (PI * (d / half as f64).clamp(-1.0, 1.0)).cos();
            *w = (sinc * win) as f32;
            sum += *w;
        }
        for w in row {
            *w /= sum;
        }
    }
    (0..n)
        .map(|i| {
            let pos = i as f64 / ratio;
            let mut base = pos.floor() as isize;
            let mut phase = ((pos - base as f64) * PHASES as f64).round() as usize;
            if phase == PHASES {
                phase = 0;
                base += 1;
            }
            let row = &table[phase * width..(phase + 1) * width];
            let first = base - half + 1;
            if first >= 0 && first as usize + width <= x.len() {
                x[first as usize..first as usize + width].iter().zip(row).map(|(a, b)| a * b).sum()
            } else {
                row.iter().enumerate().filter_map(|(k, w)| x.get(usize::try_from(first + k as isize).ok()?).map(|a| a * w)).sum()
            }
        })
        .collect()
}

/// Decode up to [`MAX_SOURCE_SECONDS`] of a file's sound, starting at `offset` seconds.
pub fn load(path: &Path, offset: f64) -> Result<Source, &'static str> {
    load_span(path, offset, MAX_SOURCE_SECONDS)
}

/// Decode up to `span` seconds of a file's sound.
pub fn load_span(path: &Path, offset: f64, span: f64) -> Result<Source, &'static str> {
    if !path.is_file() {
        return Err(CLIP_UNREADABLE);
    }
    let offset = if offset.is_finite() { offset.max(0.0) } else { 0.0 };
    // A malformed file must never take the app down with it.
    let native = std::panic::catch_unwind(|| decode_native(path, offset, span)).unwrap_or(Err(CLIP_UNSUPPORTED));
    let mut src = match native {
        Ok(s) => s,
        Err(e) => decode_ffmpeg(path, offset, span).ok_or(if e == CLIP_UNSUPPORTED && !crate::media::has_ffmpeg() { CLIP_NEEDS_FFMPEG } else { e })?,
    };
    for v in &mut src.samples {
        *v = if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 };
    }
    if src.seconds() < MIN_CLIP_SECONDS.min(span) {
        return Err(CLIP_TOO_SHORT);
    }
    Ok(src)
}

fn seconds(t: Time) -> f64 {
    t.seconds as f64 + t.frac
}

/// Decode a short sound effect, which may be briefer than a clip.
pub fn load_effect(path: &Path, span: f64) -> Option<Vec<f32>> {
    let native = std::panic::catch_unwind(|| decode_native(path, 0.0, span)).unwrap_or(Err(CLIP_UNSUPPORTED));
    let mut x = native.ok().or_else(|| decode_ffmpeg(path, 0.0, span))?.samples;
    for v in &mut x {
        *v = if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 };
    }
    Some(x)
}

/// Containers FFmpeg may open. Playlists and manifests are left out because they can point at other files.
pub(crate) const FFMPEG_FORMATS: &str = "wav,w64,aiff,caf,mp3,ogg,flac,aac,ac3,eac3,dts,amr,mov,matroska,avi,asf,flv,mpeg,mpegts,mpegvideo";

pub fn probe_duration(path: &Path) -> Option<f64> {
    let input = format!("file:{}", path.to_str()?);
    quiet(Command::new("ffprobe").args(["-v", "error", "-protocol_whitelist", "file", "-format_whitelist", FFMPEG_FORMATS, "-show_entries", "format=duration", "-of", "csv=p=0", &input]))
        .output()
        .ok()
        .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<f64>().ok())
        .filter(|d| d.is_finite() && *d > 0.0)
}

fn decode_native(path: &Path, offset: f64, span: f64) -> Result<Source, &'static str> {
    let file = std::fs::File::open(path).map_err(|_| CLIP_UNREADABLE)?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(&ext.to_ascii_lowercase());
    }
    let opts = FormatOptions { enable_gapless: true, ..Default::default() };
    let mut format = symphonia::default::get_probe().format(&hint, stream, &opts, &MetadataOptions::default()).map_err(|_| CLIP_UNSUPPORTED)?.format;
    let codecs = symphonia::default::get_codecs();
    let (track, mut decoder) = format
        .tracks()
        .iter()
        .filter(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .find_map(|t| codecs.make(&t.codec_params, &DecoderOptions::default()).ok().map(|d| (t.clone(), d)))
        .ok_or(CLIP_UNSUPPORTED)?;
    let params = &track.codec_params;
    let base = params.time_base;
    let mut total = match (params.n_frames, base, params.sample_rate) {
        (Some(n), Some(b), _) => Some(seconds(b.calc_time(n))),
        (Some(n), None, Some(r)) if r > 0 => Some(n as f64 / r as f64),
        _ => None,
    };

    let mut skip = offset;
    if offset > 0.0 {
        if let Some(b) = base {
            let to = SeekTo::Time { time: Time::from(offset), track_id: Some(track.id) };
            if let Ok(s) = format.seek(SeekMode::Accurate, to) {
                skip = seconds(b.calc_time(s.required_ts.saturating_sub(s.actual_ts)));
                decoder.reset();
            }
        }
    }

    let mut out: Vec<f32> = Vec::new();
    let mut pending: Vec<f32> = Vec::new();
    let mut rate = 0u32;
    let mut buf: Option<(SampleBuffer<f32>, usize)> = None;
    let limit = (span * CLIP_RATE as f64) as usize;
    let mut errors = 0;
    let mut ended = false;
    let mut skipped = 0usize;
    while out.len() < limit {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(_) => {
                ended = true;
                break;
            }
        };
        if packet.track_id() != track.id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(Error::DecodeError(_)) if errors < 50 => {
                errors += 1;
                continue;
            }
            Err(_) => {
                ended = true;
                break;
            }
        };
        let spec = *decoded.spec();
        let ch = spec.channels.count();
        if ch == 0 || spec.rate < 4000 || spec.rate > 384_000 || decoded.frames() == 0 {
            continue;
        }
        if rate == 0 {
            rate = spec.rate;
        } else if rate != spec.rate {
            break;
        }
        let need = decoded.capacity() * ch;
        if buf.as_ref().is_none_or(|(_, cap)| *cap < need) {
            buf = Some((SampleBuffer::new(decoded.capacity() as u64, spec), need));
        }
        let Some((b, _)) = buf.as_mut() else { break };
        b.copy_interleaved_ref(decoded);
        // Films keep dialogue in the centre channel.
        let centre = (ch >= 5 && spec.channels.contains(Channels::FRONT_CENTRE))
            .then(|| (spec.channels.bits() & (Channels::FRONT_CENTRE.bits() - 1)).count_ones() as usize);
        let drop = (skip * rate as f64) as usize;
        for f in b.samples().chunks_exact(ch) {
            if skipped < drop {
                skipped += 1;
                continue;
            }
            let avg = f.iter().sum::<f32>() / ch as f32;
            pending.push(match centre {
                Some(c) => 0.6 * f[c] + 0.6 * avg,
                None => avg,
            });
        }
        // Convert in whole seconds so long files stay small in memory.
        if pending.len() >= rate as usize * 10 {
            let cut = rate as usize * 10;
            out.extend(resample(&pending[..cut], rate, CLIP_RATE));
            pending.drain(..cut);
        }
    }
    out.extend(resample(&pending, rate, CLIP_RATE));
    if out.is_empty() {
        return Err(CLIP_UNSUPPORTED);
    }
    if out.len() > limit + CLIP_RATE as usize / 10 {
        ended = false;
    }
    out.truncate(limit);
    let reach = offset + out.len() as f64 / CLIP_RATE as f64;
    if ended {
        total = Some(reach);
    } else if total.is_none_or(|t| t <= reach) {
        total = Some(reach + MAX_SOURCE_SECONDS);
    }
    Ok(Source { samples: out, offset, total })
}

pub(crate) fn quiet(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.stdin(Stdio::null()).stderr(Stdio::null())
}

/// Fall back to an installed FFmpeg for formats such as Opus, AC-3 and AVI.
fn decode_ffmpeg(path: &Path, offset: f64, span: f64) -> Option<Source> {
    let input = format!("file:{}", path.to_str()?);
    let mut child = quiet(Command::new("ffmpeg").args([
        "-v", "error", "-nostdin", "-protocol_whitelist", "file", "-format_whitelist", FFMPEG_FORMATS, "-ss", &format!("{offset:.3}"), "-i", &input,
        "-t", &span.to_string(), "-vn", "-sn", "-dn", "-ac", "1", "-ar", &CLIP_RATE.to_string(), "-f", "f32le", "pipe:1",
    ]))
    .stdout(Stdio::piped())
    .spawn()
    .ok()?;
    let mut bytes = Vec::new();
    let cap = (span * CLIP_RATE as f64) as u64 * 4;
    let read = child.stdout.take()?.take(cap).read_to_end(&mut bytes);
    let _ = child.kill();
    let _ = child.wait();
    read.ok()?;
    let samples: Vec<f32> = bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    if samples.is_empty() {
        return None;
    }
    let reach = offset + samples.len() as f64 / CLIP_RATE as f64;
    let total = if (bytes.len() as u64) < cap.saturating_sub(CLIP_RATE as u64 * 4) {
        Some(reach)
    } else {
        probe_duration(path).or(Some(reach + MAX_SOURCE_SECONDS))
    };
    Some(Source { samples, offset, total })
}

/// Peak level per column, for drawing a waveform.
pub fn peaks(x: &[f32], columns: usize) -> Vec<f32> {
    if x.is_empty() || columns == 0 {
        return Vec::new();
    }
    (0..columns)
        .map(|i| {
            let a = i * x.len() / columns;
            let b = ((i + 1) * x.len() / columns).clamp(a + 1, x.len().max(a + 1)).min(x.len());
            x[a.min(x.len() - 1)..b.max(a.min(x.len() - 1) + 1)].iter().fold(0.0f32, |m, v| m.max(v.abs()))
        })
        .collect()
}

fn db(x: &[f32]) -> f32 {
    if x.is_empty() {
        return -100.0;
    }
    let p = x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32;
    (10.0 * (p + 1e-10).log10()).max(-100.0)
}

fn percentile(v: &[f32], q: f32) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let mut s = v.to_vec();
    s.sort_by(f32::total_cmp);
    s[((s.len() - 1) as f32 * q).round() as usize]
}

/// The level of the louder moments, even when most of a recording is silent.
fn loud_level(levels: &[f32], q: f32) -> f32 {
    let l = percentile(levels, q);
    let top = percentile(levels, 0.995);
    if l > -60.0 && top - l < 20.0 {
        return l;
    }
    let heard: Vec<f32> = levels.iter().copied().filter(|&v| v > (top - 20.0).max(-60.0)).collect();
    if heard.len() >= 5 { percentile(&heard, q) } else { l }
}

/// Choose which part of a file to practise: all of a short file, or the first lively stretch.
pub fn auto_range(x: &[f32]) -> (f64, f64) {
    let len = x.len() as f64 / CLIP_RATE as f64;
    if len <= 12.0 {
        return (0.0, len);
    }
    let block = CLIP_RATE as usize / 10;
    let levels: Vec<f32> = x.chunks(block).map(db).collect();
    let gate = loud_level(&levels, 0.9) - 15.0;
    let want = (AUTO_CLIP_SECONDS * 10.0) as usize;
    let lively = |i: usize| levels[i..(i + want).min(levels.len())].iter().filter(|&&l| l > gate).count();
    let starts = |room: usize| (0..levels.len().saturating_sub(room)).filter(|&i| levels[i] > gate);
    let start = starts(want)
        .find(|&i| lively(i) * 10 >= want * 6)
        // Sparse sound: take the busiest stretch, earliest first.
        .or_else(|| starts(20).rev().max_by_key(|&i| lively(i)))
        .unwrap_or(0);
    // End in the quietest moment near the target length.
    let end = (start + want - 15..(start + want + 15).min(levels.len() - 1)).min_by(|&a, &b| levels[a].total_cmp(&levels[b])).unwrap_or(start + want);
    let end = if start + want > levels.len() { levels.len() } else { end };
    ((start as f64 / 10.0 - 0.1).max(0.0), (end as f64 / 10.0).min(len))
}

/// Keep a selection inside the file and within the allowed lengths.
pub fn clamp_range(start: f64, end: f64, len: f64) -> (f64, f64) {
    let (a, b) = if start <= end { (start, end) } else { (end, start) };
    let span = (b - a).clamp(MIN_CLIP_SECONDS.min(len), MAX_CLIP_SECONDS.min(len));
    let a = a.clamp(0.0, (len - span).max(0.0));
    (a, (a + span).min(len))
}

pub fn slice(x: &[f32], range: (f64, f64)) -> &[f32] {
    let a = ((range.0.max(0.0) * CLIP_RATE as f64) as usize).min(x.len());
    let b = ((range.1.max(0.0) * CLIP_RATE as f64) as usize).clamp(a, x.len());
    &x[a..b]
}

/// Bring quiet and loud recordings to a similar playback level.
pub fn normalize(x: &mut [f32]) {
    let levels: Vec<f32> = x.chunks(CLIP_RATE as usize / 20).map(db).collect();
    let loud = percentile(&levels, 0.9);
    if loud < -70.0 {
        return;
    }
    let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let gain = 10f32.powf((-18.0 - loud) / 20.0).min(0.95 / peak.max(1e-6)).min(20.0);
    for v in x {
        *v *= gain;
    }
}

// ------------------------------------------------------------------ analysis

pub const HOP: f64 = 0.02;
const HOP_N: usize = 480;
const WIN: usize = 1024;
const BANDS: usize = 24;
const CEPS: usize = 12;

#[derive(Clone, Debug, Default)]
pub struct Features {
    /// Loudness per frame, 0 for silence and 1 for the loudest moments.
    pub level: Vec<f32>,
    /// Pitch per frame in semitones above 55 Hz, or `None` when unvoiced.
    pub pitch: Vec<Option<f32>>,
    shape: Vec<[f32; CEPS]>,
    /// Brightness per frame in octaves above 500 Hz.
    bright: Vec<f32>,
    /// Seconds trimmed from the front.
    pub lead: f64,
    pub median_pitch: Option<f32>,
}

impl Features {
    pub fn len(&self) -> usize {
        self.level.len()
    }
    pub fn is_empty(&self) -> bool {
        self.level.is_empty()
    }
    pub fn seconds(&self) -> f64 {
        self.len() as f64 * HOP
    }
}

fn mel(hz: f64) -> f64 {
    2595.0 * (1.0 + hz / 700.0).log10()
}
fn unmel(m: f64) -> f64 {
    700.0 * (10f64.powf(m / 2595.0) - 1.0)
}

/// Describe a recording at [`CLIP_RATE`] with the silence at both ends removed.
/// `floor_db` is the quietest level that can count as sound.
pub fn analyze(x: &[f32], floor_db: f32) -> Option<Features> {
    if x.len() < HOP_N * 5 {
        return None;
    }
    let mean = x.iter().sum::<f32>() / x.len() as f32;
    let mut padded = vec![0f32; x.len() + WIN];
    for (o, v) in padded[WIN / 2..].iter_mut().zip(x) {
        *o = v - mean;
    }
    let frames = x.len() / HOP_N;
    let raw: Vec<f32> = (0..frames).map(|i| db(&padded[i * HOP_N + WIN / 2 - HOP_N / 2..][..HOP_N * 2])).collect();
    let loud = percentile(&raw, 0.95);
    let loud = if loud < floor_db { loud_level(&raw, 0.95) } else { loud };
    if loud < floor_db {
        return None;
    }
    let noise = percentile(&raw, 0.1);
    let gate = (loud - 32.0).max((noise + 8.0).min(loud - 12.0)).max(floor_db - 10.0);
    // Ignore isolated clicks when finding the edges.
    let on = |i: usize| raw[i] > gate && raw[i..(i + 4).min(frames)].iter().filter(|&&l| l > gate).count() >= 3;
    let first = (0..frames).find(|&i| on(i))?;
    let last = (first..frames).rev().find(|&i| raw[i] > gate && raw[i.saturating_sub(3)..=i].iter().filter(|&&l| l > gate).count() >= 2)?;
    if last < first + 5 {
        return None;
    }

    let fft = FftPlanner::<f32>::new().plan_fft_forward(WIN);
    let window: Vec<f32> = (0..WIN).map(|i| (0.5 - 0.5 * (2.0 * PI * i as f64 / WIN as f64).cos()) as f32).collect();
    let bin = CLIP_RATE as f64 / WIN as f64;
    let edges: Vec<f64> = (0..BANDS + 2).map(|i| unmel(mel(100.0) + (mel(7000.0) - mel(100.0)) * i as f64 / (BANDS + 1) as f64) / bin).collect();
    let dct: Vec<[f32; BANDS]> = (1..=CEPS)
        .map(|c| std::array::from_fn(|b| (PI * c as f64 * (b as f64 + 0.5) / BANDS as f64).cos() as f32))
        .collect();
    let mut yin = YinPitchDetector::with_range(CLIP_RATE, 60.0, 1000.0);
    yin.confidence_threshold = 0.7;
    let mut spec = vec![Complex::default(); WIN];

    let mut f = Features { lead: first as f64 * HOP, ..Default::default() };
    for i in first..=last {
        let frame = &padded[i * HOP_N + HOP_N / 2..][..WIN];
        let level = ((raw[i] - gate) / (loud - gate).max(6.0)).clamp(0.0, 1.0);
        f.level.push(level);
        let p = if level > 0.1 { yin.detect(&frame[..yin.window_size]).hz } else { 0.0 };
        f.pitch.push((p > 0.0).then(|| (12.0 * (p / 55.0).log2()) as f32));

        for k in 0..WIN {
            let prev = if k > 0 { frame[k - 1] } else { frame[0] };
            spec[k] = Complex::new((frame[k] - 0.95 * prev) * window[k], 0.0);
        }
        fft.process(&mut spec);
        let mut bands = [0f32; BANDS];
        let (mut num, mut den) = (0f32, 0f32);
        for (b, e) in bands.iter_mut().enumerate() {
            let (l, c, r) = (edges[b], edges[b + 1], edges[b + 2]);
            let mut acc = 0f32;
            for k in (l.floor() as usize)..=(r.ceil() as usize).min(WIN / 2) {
                let k_f = k as f64;
                let w = if k_f <= c { (k_f - l) / (c - l) } else { (r - k_f) / (r - c) };
                if w > 0.0 {
                    acc += w as f32 * spec[k].norm_sqr();
                }
            }
            *e = acc;
            num += acc * (c * bin / 500.0).log2() as f32;
            den += acc;
        }
        let top = bands.iter().copied().fold(1e-12, f32::max);
        for e in &mut bands {
            *e = 10.0 * (e.max(top * 1e-5)).log10();
        }
        f.shape.push(std::array::from_fn(|c| bands.iter().zip(&dct[c]).map(|(a, b)| a * b).sum::<f32>() / BANDS as f32));
        f.bright.push(if den > 0.0 { num / den } else { 0.0 });
    }

    // Drop stray pitch readings and smooth the rest.
    let orig = f.pitch.clone();
    for i in 0..orig.len() {
        let Some(_) = orig[i] else { continue };
        let mut near: Vec<f32> = orig[i.saturating_sub(2)..(i + 3).min(orig.len())].iter().flatten().copied().collect();
        near.sort_by(f32::total_cmp);
        f.pitch[i] = (near.len() >= 3).then(|| near[near.len() / 2]);
    }
    let voiced: Vec<f32> = f.pitch.iter().flatten().copied().collect();
    if voiced.len() >= 5 && voiced.len() * 6 >= f.len() {
        f.median_pitch = Some(percentile(&voiced, 0.5));
    }
    Some(f)
}

// ------------------------------------------------------------------ scoring

#[derive(Clone, Debug, Default)]
pub struct Score {
    pub total: u32,
    /// `None` when the clip has too little pitch to judge.
    pub pitch: Option<u32>,
    pub timing: u32,
    pub sound: u32,
    /// For each clip frame, the take frame matched to it.
    pub path: Vec<usize>,
    /// Semitones added to the take before comparing, when matching in any key.
    pub shift: f32,
    pub tip: &'static str,
}

pub const VERDICTS: [&str; 5] = ["Spot on!", "Great impression!", "Getting close!", "Keep practising!", "That was… creative."];
pub const TIPS: [&str; 8] = [
    "Nothing to fix. Try the next clip!",
    "Try a higher voice.",
    "Try a lower voice.",
    "Follow the rises and falls of the voice more closely.",
    "Slow down a little.",
    "Speed up a little.",
    "Match the rhythm and pauses more closely.",
    "Listen again to the vowels and the tone of the voice.",
];

pub fn verdict(score: u32) -> &'static str {
    match score {
        90.. => VERDICTS[0],
        75..=89 => VERDICTS[1],
        55..=74 => VERDICTS[2],
        35..=54 => VERDICTS[3],
        _ => VERDICTS[4],
    }
}

/// 0 to 5 stars.
pub fn stars(score: u32) -> u32 {
    match score {
        90.. => 5,
        75..=89 => 4,
        55..=74 => 3,
        35..=54 => 2,
        15..=34 => 1,
        _ => 0,
    }
}

fn shape_dist(a: &[f32; CEPS], b: &[f32; CEPS]) -> f32 {
    a.iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum::<f32>().sqrt()
}

/// Remove each recording's average colour, which mostly reflects the microphone.
fn centred(f: &Features) -> Vec<[f32; CEPS]> {
    let mut mean = [0f32; CEPS];
    let mut w = 0f32;
    for (s, &l) in f.shape.iter().zip(&f.level) {
        for c in 0..CEPS {
            mean[c] += s[c] * l;
        }
        w += l;
    }
    f.shape.iter().map(|s| std::array::from_fn(|c| s[c] - mean[c] / w.max(1e-6))).collect()
}

/// Align the take to the clip, allowing small differences in pace.
fn align(a: &Features, b: &Features, sa: &[[f32; CEPS]], sb: &[[f32; CEPS]]) -> Vec<usize> {
    let (n, m) = (a.len(), b.len());
    let band = ((n.max(m) as f32) * 0.2).clamp(10.0, 150.0) as isize;
    let width = (2 * band + 1) as usize;
    let centre = |i: usize| (i as f64 * (m - 1) as f64 / (n - 1) as f64).round() as isize;
    let mut cost = vec![f32::INFINITY; n * width];
    let mut from = vec![0u8; n * width];
    let at = |i: usize, j: isize| -> Option<usize> {
        let k = j - centre(i) + band;
        (k >= 0 && (k as usize) < width).then(|| i * width + k as usize)
    };
    for i in 0..n {
        let c = centre(i);
        for k in 0..width {
            let j = c + k as isize - band;
            if j < 0 || j >= m as isize {
                continue;
            }
            let ju = j as usize;
            let (la, lb) = (a.level[i], b.level[ju]);
            let d = (la - lb).abs() * 1.5
                + shape_dist(&sa[i], &sb[ju]) * 0.25 * la.min(lb)
                + if a.pitch[i].is_some() != b.pitch[ju].is_some() { 0.3 } else { 0.0 };
            let here = i * width + k;
            if i == 0 && j == 0 {
                cost[here] = d;
                continue;
            }
            let mut best = (f32::INFINITY, 0u8);
            let options = [
                (i.checked_sub(1), j - 1, 1.0, 1u8),
                (i.checked_sub(1), j, 1.4, 2),
                (Some(i), j - 1, 1.4, 3),
            ];
            for (pi, pj, w, tag) in options {
                let Some(pi) = pi else { continue };
                if pj < 0 {
                    continue;
                }
                if let Some(p) = at(pi, pj) {
                    let v = cost[p] + (d + 0.05) * w;
                    if v < best.0 {
                        best = (v, tag);
                    }
                }
            }
            cost[here] = best.0;
            from[here] = best.1;
        }
    }
    let mut path = vec![0usize; n];
    let (mut i, mut j) = (n - 1, m as isize - 1);
    loop {
        path[i] = j as usize;
        match at(i, j).map_or(0, |p| from[p]) {
            1 => (i, j) = (i - 1, j - 1),
            2 => i -= 1,
            3 => j -= 1,
            _ => break,
        }
    }
    path
}

fn scale(v: f32, bad: f32, good: f32) -> f32 {
    ((v - bad) / (good - bad)).clamp(0.0, 1.0)
}

fn correlation(x: &[f32], y: &[f32]) -> Option<f32> {
    let n = x.len() as f32;
    if n < 3.0 {
        return None;
    }
    let (mx, my) = (x.iter().sum::<f32>() / n, y.iter().sum::<f32>() / n);
    let (mut sxy, mut sxx, mut syy) = (0.0, 0.0, 0.0);
    for (a, b) in x.iter().zip(y) {
        sxy += (a - mx) * (b - my);
        sxx += (a - mx) * (a - mx);
        syy += (b - my) * (b - my);
    }
    (sxx / n > 1e-4 && syy / n > 1e-4).then(|| sxy / (sxx * syy).sqrt())
}

fn spread(x: &[f32]) -> f32 {
    let n = x.len().max(1) as f32;
    let m = x.iter().sum::<f32>() / n;
    (x.iter().map(|v| (v - m) * (v - m)).sum::<f32>() / n).sqrt()
}

/// How strictly and on what grounds impressions are judged.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Judging {
    pub pitch: f32,
    pub timing: f32,
    pub sound: f32,
    /// -1 is lenient, 1 is strict.
    pub strictness: f32,
    pub any_key: bool,
}

impl Default for Judging {
    fn default() -> Self {
        Self { pitch: 40.0, timing: 30.0, sound: 30.0, strictness: 0.0, any_key: false }
    }
}

/// Bend a 0–1 score toward leniency or strictness.
pub fn bend(v: f32, strictness: f32) -> f32 {
    v.clamp(0.0, 1.0).powf(2f32.powf(strictness.clamp(-1.0, 1.0)))
}

/// Compare an impression with the original clip.
pub fn compare(clip: &Features, take: &Features, any_key: bool) -> Score {
    compare_with(clip, take, &Judging { any_key, ..Default::default() })
}

pub fn compare_with(clip: &Features, take: &Features, j: &Judging) -> Score {
    let any_key = j.any_key;
    if clip.len() < 2 || take.len() < 2 {
        return Score { tip: TIPS[7], ..Default::default() };
    }
    let (sa, sb) = (centred(clip), centred(take));
    let path = align(clip, take, &sa, &sb);
    let n = clip.len();

    // Timing: overall pace plus how well the loudness pattern lines up.
    let pace = (take.len() as f32 / n as f32).ln();
    let pace_score = scale(pace.abs(), 0.7, 0.1);
    let straight: Vec<f32> = (0..n).map(|i| take.level[i * (take.len() - 1) / (n - 1)]).collect();
    let warped: Vec<f32> = path.iter().map(|&j| take.level[j]).collect();
    let close = |other: &[f32]| 1.0 - clip.level.iter().zip(other).map(|(a, b)| (a - b).abs()).sum::<f32>() / n as f32;
    let pattern = |other: &[f32]| {
        let c = scale(close(other), 0.55, 0.9);
        match correlation(&clip.level, other) {
            Some(r) if spread(&clip.level) > 0.12 => 0.5 * c + 0.5 * scale(r, 0.0, 0.85),
            _ => c,
        }
    };
    let rhythm = 0.5 * pattern(&straight) + 0.5 * pattern(&warped);
    let timing = 0.4 * pace_score + 0.6 * rhythm;

    // Pitch: absolute height and the shape of the melody.
    let mut shift = 0.0;
    let mut offset = 0.0;
    let mut pitch = None;

    if let Some(ma) = clip.median_pitch {
        let voiced = clip.pitch.iter().flatten().count();
        let (mut pa, mut pb) = (Vec::new(), Vec::new());
        for (i, &j) in path.iter().enumerate() {
            if let Some(a) = clip.pitch[i] {
                let near = (0..=3usize).find_map(|d| take.pitch.get(j + d).copied().flatten().or_else(|| j.checked_sub(d).and_then(|k| take.pitch[k])));
                if let Some(b) = near {
                    pa.push(a);
                    pb.push(b);
                }
            }
        }
        let coverage = scale(pa.len() as f32 / voiced.max(1) as f32, 0.1, 0.7);
        pitch = Some(match take.median_pitch {
            Some(mb) if pa.len() >= 3 => {
                let diffs: Vec<f32> = pa.iter().zip(&pb).map(|(a, b)| b - a).collect();
                offset = percentile(&diffs, 0.5);
                if any_key {
                    shift = ma - mb;
                }
                let height = pa.iter().zip(&pb).map(|(a, b)| scale((b + shift - a).abs(), 7.0, 1.0)).sum::<f32>() / pa.len() as f32;
                let rel = diffs.iter().map(|d| scale((d - offset).abs(), 5.0, 0.75)).sum::<f32>() / pa.len() as f32;
                let contour = if spread(&pa) > 1.0 {
                    0.5 * rel + 0.5 * scale(correlation(&pa, &pb).unwrap_or(0.0), -0.1, 0.8)
                } else {
                    rel
                };
                coverage * if any_key { contour } else { 0.55 * height + 0.45 * contour }
            }
            _ => 0.0,
        });
    }

    // Sound: the changing vowel shapes, plus overall brightness.
    let (mut dist, mut moved, mut w, mut ba, mut bb) = (0f32, 0f32, 0f32, 0f32, 0f32);
    for (i, &j) in path.iter().enumerate() {
        let l = clip.level[i].min(take.level[j]);
        if l <= 0.05 {
            continue;
        }
        dist += l * shape_dist(&clip.shape[i], &take.shape[j]);
        moved += l * shape_dist(&sa[i], &sb[j]);
        ba += l * clip.bright[i];
        bb += l * take.bright[j];
        w += l;
    }
    let sound = if w > 0.0 {
        let raw = scale(dist / w, 9.0, 3.0);
        let rel = scale(moved / w, 6.5, 2.5);
        let tone = scale(((ba - bb) / w).abs(), 1.6, 0.3);
        if any_key { 0.75 * rel + 0.25 * raw.max(tone) } else { 0.4 * raw + 0.4 * rel + 0.2 * tone }
    } else {
        0.0
    };

    let (wp, wt, ws) = (j.pitch.max(0.0), j.timing.max(0.0), j.sound.max(0.0));
    let (wp, wt, ws) = if wt + ws + if pitch.is_some() { wp } else { 0.0 } <= 0.0 { (40.0, 30.0, 30.0) } else { (wp, wt, ws) };
    let total = match pitch {
        Some(p) => (wp * p + wt * timing + ws * sound) / (wp + wt + ws),
        None => (wt * timing + ws * sound) / (wt + ws),
    };
    let pct = |v: f32| (bend(v, j.strictness) * 100.0).round() as u32;
    let total = pct(total);
    let p = pitch.unwrap_or(2.0);
    let tip = if total >= 90 {
        TIPS[0]
    } else if p <= timing && p <= sound {
        if !any_key && offset < -2.0 {
            TIPS[1]
        } else if !any_key && offset > 2.0 {
            TIPS[2]
        } else {
            TIPS[3]
        }
    } else if timing <= sound {
        if pace < -0.2 {
            TIPS[4]
        } else if pace > 0.2 {
            TIPS[5]
        } else {
            TIPS[6]
        }
    } else {
        TIPS[7]
    };
    Score { total, pitch: pitch.map(pct), timing: pct(timing), sound: pct(sound), path, shift, tip }
}

/// Analyse and score a take recorded at any rate.
pub fn judge(clip: &Features, take: &[f32], rate: u32, gate_db: f64, j: &Judging) -> Result<(Features, Score, Vec<f32>), &'static str> {
    let mut audio = resample(take, rate, CLIP_RATE);
    let f = analyze(&audio, (gate_db as f32).clamp(-70.0, -35.0)).ok_or(TAKE_SILENT)?;
    let s = compare_with(clip, &f, j);
    normalize(&mut audio);
    Ok((f, s, audio))
}

// ------------------------------------------------------------------ editing

/// Find separate spoken lines in a longer recording, as (start, end) seconds.
pub fn split_lines(x: &[f32], longest: f64) -> Vec<(f64, f64)> {
    const STEP: f64 = 0.05;
    let block = (CLIP_RATE as f64 * STEP) as usize;
    let levels: Vec<f32> = x.chunks(block).map(db).collect();
    let loud = loud_level(&levels, 0.95);
    if loud < -60.0 {
        return Vec::new();
    }
    let gate = (loud - 22.0).max((percentile(&levels, 0.15) + 6.0).min(loud - 8.0));
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for (i, &l) in levels.iter().enumerate() {
        if l <= gate {
            continue;
        }
        match runs.last_mut() {
            Some(r) if i - r.1 <= 8 => r.1 = i + 1,
            _ => runs.push((i, i + 1)),
        }
    }
    let max = ((longest / STEP) as usize).max(20);
    let len = x.len() as f64 / CLIP_RATE as f64;
    let mut out = Vec::new();
    for (mut a, b) in runs {
        while b - a >= 8 {
            let mut end = b;
            if b - a > max {
                end = (a + max / 2..a + max).min_by(|&i, &j| levels[i].total_cmp(&levels[j])).unwrap_or(a + max);
            }
            out.push(((a as f64 * STEP - 0.1).max(0.0), (end as f64 * STEP + 0.1).min(len)));
            a = end;
        }
    }
    out
}

/// Add `src` into `dst` starting at `at` seconds.
pub fn mix_into(dst: &mut Vec<f32>, src: &[f32], at: f64, gain: f32) {
    let start = (at.max(0.0) * CLIP_RATE as f64).round() as usize;
    if dst.len() < start + src.len() {
        dst.resize(start + src.len(), 0.0);
    }
    for (d, s) in dst[start..].iter_mut().zip(src) {
        *d += s * gain;
    }
}

/// Keep a mix from clipping.
pub fn limit(x: &mut [f32]) {
    let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    if peak > 0.98 {
        for v in x {
            *v *= 0.98 / peak;
        }
    }
}

/// A short soft tone for countdowns and votes.
pub fn beep(hz: f32, seconds: f32) -> Vec<f32> {
    let n = (seconds * CLIP_RATE as f32) as usize;
    (0..n)
        .map(|i| {
            let t = i as f32 / CLIP_RATE as f32;
            let env = (t / 0.005).min(1.0) * (1.0 - i as f32 / n as f32).powi(2);
            let ph = std::f32::consts::TAU * hz * t;
            0.3 * env * (ph.sin() + 0.3 * (2.0 * ph).sin())
        })
        .collect()
}

/// Three countdown beeps followed by silence up to the moment recording starts.
pub fn countdown(seconds: f64) -> Vec<f32> {
    let mut out = vec![0.0; (seconds.max(0.0) * CLIP_RATE as f64) as usize];
    if seconds >= 0.3 {
        let b = beep(660.0, (seconds / 3.0 * 0.6).min(0.15) as f32);
        for k in 0..3 {
            mix_into(&mut out, &b, seconds * k as f64 / 3.0, 1.0);
        }
    }
    out
}

/// Write mono audio as a 16-bit WAV file.
pub fn save_wav(path: &Path, x: &[f32]) -> std::io::Result<()> {
    let bytes = (x.len() * 2) as u32;
    let mut b = Vec::with_capacity(44 + bytes as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + bytes).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&CLIP_RATE.to_le_bytes());
    b.extend_from_slice(&(CLIP_RATE * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&bytes.to_le_bytes());
    for v in x {
        b.extend_from_slice(&((v.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, b)
}
