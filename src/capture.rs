//! Platform-independent pieces of microphone capture: sample decoding, channel
//! mixing and the messages shown when Windows refuses or silences a microphone.

use zeroize::Zeroize;

pub const MIC_BLOCKED: &str = "Windows is blocking microphone access. Open Windows Settings > Privacy & security > Microphone and turn on \"Microphone access\" and \"Let desktop apps access your microphone\".";
pub const MIC_BUSY: &str = "Another app is using this microphone exclusively. Close that app, or turn off exclusive mode in the microphone's Windows sound properties.";
pub const MIC_GONE: &str = "This microphone is no longer available. Reconnect it and press Refresh.";
pub const MIC_MUTED: &str = "This microphone is muted in Windows. Unmute it in Windows sound settings.";
pub const MIC_ZERO_VOLUME: &str = "This microphone's input volume is at 0 in Windows. Raise it in Windows sound settings.";
pub const MIC_SILENT_WINDOWS: &str = "No input detected. Check the selected microphone and Windows microphone privacy settings.";

/// Highest software boost offered for quiet microphones.
pub const MAX_INPUT_BOOST_DB: f64 = 30.0;

pub fn boost_gain(db: f64) -> f32 {
    10f64.powf(db.clamp(0.0, MAX_INPUT_BOOST_DB) / 20.0) as f32
}

/// What the operating system reports about the active microphone's level controls.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum MicLevel {
    #[default]
    Normal,
    Muted,
    ZeroVolume,
}

impl MicLevel {
    pub fn from_controls(muted: bool, volume: f32) -> Self {
        if muted {
            Self::Muted
        } else if volume <= 0.001 {
            Self::ZeroVolume
        } else {
            Self::Normal
        }
    }
    pub fn hint(self) -> Option<&'static str> {
        match self {
            Self::Normal => None,
            Self::Muted => Some(MIC_MUTED),
            Self::ZeroVolume => Some(MIC_ZERO_VOLUME),
        }
    }
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) fn code(self) -> u32 {
        self as u32
    }
    pub(crate) fn from_code(c: u32) -> Self {
        match c {
            1 => Self::Muted,
            2 => Self::ZeroVolume,
            _ => Self::Normal,
        }
    }
}

/// Explain a Windows audio error code in plain words when there is a known remedy.
pub fn windows_error_hint(hresult: u32) -> Option<&'static str> {
    match hresult {
        0x8007_0005 => Some(MIC_BLOCKED),
        0x8889_000A => Some(MIC_BUSY),
        // AUDCLNT_E_DEVICE_INVALIDATED and E_NOTFOUND.
        0x8889_0004 | 0x8007_0490 => Some(MIC_GONE),
        _ => None,
    }
}

/// Sample encodings a Windows capture stream can deliver.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Encoding {
    U8,
    I16,
    I24,
    I32,
    F32,
    F64,
}

impl Encoding {
    pub fn bytes(self) -> usize {
        match self {
            Self::U8 => 1,
            Self::I16 => 2,
            Self::I24 => 3,
            Self::I32 | Self::F32 => 4,
            Self::F64 => 8,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::U8 => "u8",
            Self::I16 => "i16",
            Self::I24 => "i24",
            Self::I32 => "i32",
            Self::F32 => "f32",
            Self::F64 => "f64",
        }
    }

    #[inline]
    fn decode(self, b: &[u8]) -> f32 {
        match self {
            Self::U8 => (b[0] as f32 - 128.0) / 128.0,
            Self::I16 => i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0,
            Self::I24 => (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8_388_608.0,
            Self::I32 => (i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64 / 2_147_483_648.0) as f32,
            Self::F32 => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            Self::F64 => f64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]) as f32,
        }
    }
}

/// Layout of an interleaved capture buffer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WaveLayout {
    pub rate: u32,
    pub channels: usize,
    pub encoding: Encoding,
}

impl WaveLayout {
    /// Parse a little-endian WAVEFORMATEX or WAVEFORMATEXTENSIBLE structure.
    pub fn parse(b: &[u8]) -> Option<Self> {
        if b.len() < 16 {
            return None;
        }
        let u16_at = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
        let u32_at = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        let (mut tag, channels, rate, align, bits) = (u16_at(0) as u32, u16_at(2) as usize, u32_at(4), u16_at(12) as usize, u16_at(14));
        if tag == 0xFFFE {
            if b.len() < 40 || u16_at(16) < 22 {
                return None;
            }
            // Both PCM and float subtypes share this tail after the format tag.
            const TAIL: [u8; 12] = [0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71];
            if b[28..40] != TAIL {
                return None;
            }
            tag = u32_at(24);
        }
        let encoding = match (tag, bits) {
            (1, 8) => Encoding::U8,
            (1, 16) => Encoding::I16,
            (1, 24) => Encoding::I24,
            // 24 valid bits in a 32-bit container are left-aligned, so i32 scaling holds.
            (1, 32) => Encoding::I32,
            (3, 32) => Encoding::F32,
            (3, 64) => Encoding::F64,
            _ => return None,
        };
        if channels == 0 || channels > 64 || rate < 8000 || align != channels * encoding.bytes() {
            return None;
        }
        Some(Self { rate, channels, encoding })
    }

    pub fn frame_bytes(&self) -> usize {
        self.channels * self.encoding.bytes()
    }

    /// Decode interleaved bytes and append them to `out`.
    pub fn decode_append(&self, bytes: &[u8], out: &mut Vec<f32>) {
        out.extend(bytes.chunks_exact(self.encoding.bytes()).map(|b| self.encoding.decode(b)).map(|v| if v.is_finite() { v } else { 0.0 }));
    }

    pub fn describe(&self) -> String {
        format!("{} Hz · {} ch · {}", self.rate, self.channels, self.encoding.name())
    }
}

/// Turns multichannel input into mono without losing level to empty channels
/// or cancelling out channels that are wired in opposite polarity.
pub struct Downmixer {
    energy: Vec<f32>,
    weights: Vec<f32>,
    correlation: f32,
    seen: bool,
    decay: f32,
}

impl Downmixer {
    pub fn new(channels: usize, rate: u32) -> Self {
        let channels = channels.max(1);
        Self {
            energy: vec![0.0; channels],
            weights: vec![1.0 / channels as f32; channels],
            correlation: 1.0,
            seen: false,
            decay: (-1.0 / (0.5 * rate.max(1) as f32)).exp(),
        }
    }

    pub fn channels(&self) -> usize {
        self.energy.len()
    }

    /// Learn the channel layout from one block of interleaved samples.
    pub fn observe(&mut self, frames: usize, sample: impl Fn(usize, usize) -> f32) {
        let ch = self.channels();
        if ch == 1 || frames == 0 {
            return;
        }
        let mut block = [0.0f32; 64];
        let n = ch.min(64);
        for f in 0..frames {
            for (c, e) in block.iter_mut().enumerate().take(n) {
                let v = sample(f, c);
                *e += v * v;
            }
        }
        let total: f32 = block[..n].iter().sum();
        // Silence says nothing about the layout.
        if total / (frames as f32) < 1e-10 {
            return;
        }
        let keep = if self.seen { self.decay.powi(frames.min(1 << 20) as i32) } else { 0.0 };
        let scale = (1.0 - keep) / frames as f32;
        for (e, b) in self.energy.iter_mut().zip(&block[..n]) {
            *e = *e * keep + b * scale;
        }
        let (lead, peak) = self.energy.iter().copied().enumerate().fold((0, 0.0), |a, (i, e)| if e > a.1 { (i, e) } else { a });
        // Channels more than 15 dB below the loudest one are treated as empty.
        let floor = peak * 0.03;
        let active = self.energy.iter().filter(|&&e| e >= floor).count().max(1);
        let (mut mixed, mut own) = (0.0f32, 0.0f32);
        for f in 0..frames {
            let mut acc = 0.0;
            for (c, &e) in self.energy.iter().enumerate() {
                if e >= floor {
                    let v = sample(f, c);
                    acc += v;
                    own += v * v;
                }
            }
            mixed += acc * acc;
        }
        // 1 for identical channels, about 1/active for unrelated ones, near 0 for cancellation.
        let ratio = if own > 0.0 { mixed / (own * active as f32) } else { 1.0 };
        self.correlation = self.correlation * keep + ratio * (1.0 - keep);
        self.seen = true;
        let cancelling = active > 1 && self.correlation < 0.25 / active as f32;
        for (c, w) in self.weights.iter_mut().enumerate() {
            *w = if cancelling {
                if c == lead { 1.0 } else { 0.0 }
            } else if self.energy[c] >= floor {
                1.0 / active as f32
            } else {
                0.0
            };
        }
    }

    #[inline]
    pub fn weight(&self, c: usize) -> f32 {
        self.weights[c]
    }

    /// Mix interleaved samples down to mono in `out`.
    pub fn mix(&mut self, samples: &[f32], out: &mut Vec<f32>) {
        let ch = self.channels();
        out.clear();
        if ch == 1 {
            out.extend_from_slice(samples);
            return;
        }
        self.observe(samples.len() / ch, |f, c| samples[f * ch + c]);
        out.extend(samples.chunks_exact(ch).map(|f| f.iter().zip(&self.weights).map(|(v, w)| v * w).sum::<f32>()));
    }
}

/// RMS level with any constant offset removed.
pub fn ac_rms(x: &[f32]) -> f32 {
    if x.is_empty() {
        return 0.0;
    }
    let n = x.len() as f32;
    let mean = x.iter().sum::<f32>() / n;
    (x.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / n).sqrt()
}

impl Drop for Downmixer {
    fn drop(&mut self) {
        self.energy.zeroize();
    }
}

/// Linear resampler used only when a recovered stream comes back at another rate.
pub struct Resampler {
    step: f64,
    pos: f64,
    prev: f32,
}

impl Resampler {
    pub fn new(from: u32, to: u32) -> Self {
        Self { step: from as f64 / to.max(1) as f64, pos: 0.0, prev: 0.0 }
    }

    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        out.clear();
        while self.pos < input.len() as f64 {
            let i = self.pos as usize;
            let frac = (self.pos - i as f64) as f32;
            let a = if i == 0 { self.prev } else { input[i - 1] };
            out.push(a + (input[i] - a) * frac);
            self.pos += self.step;
        }
        self.pos -= input.len() as f64;
        if let Some(&last) = input.last() {
            self.prev = last;
        }
    }
}

/// Open a page of the Windows Settings app.
pub fn open_windows_settings(page: &str) {
    if cfg!(windows) {
        let _ = std::process::Command::new("explorer.exe").arg(page).spawn();
    }
}
