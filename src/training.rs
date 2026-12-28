//! Target bands, the guided drill stepper and session history rows.

use crate::dsp::{coaching_cue, AnalysisFrame, Summary, PITCH_MAX, PITCH_MIN};
use crate::i18n::{n0, tr, trf};
use crate::prompts::{split_phrases, DRILL_CUES, DRILL_STEPS};

pub const BAND_NAMES: [&str; 4] = ["Low", "Neutral", "High", "Custom"];
pub const DEFAULT_BANDS: [(f64, f64); 4] = [(85.0, 155.0), (145.0, 185.0), (180.0, 255.0), (150.0, 220.0)];
pub const TONE_PRESETS: [(&str, i32); 6] = [("C3", 48), ("E3", 52), ("G3", 55), ("A3", 57), ("C4", 60), ("E4", 64)];

#[derive(Clone, Debug)]
pub struct Bands {
    pub ranges: [(f64, f64); 4],
    pub active: usize,
    pub show_all: bool,
    pub locked: bool,
}

impl Default for Bands {
    fn default() -> Self {
        Self { ranges: DEFAULT_BANDS, active: 1, show_all: true, locked: false }
    }
}

impl Bands {
    pub fn target(&self) -> (f64, f64) {
        self.ranges[self.active]
    }
    pub fn name(&self) -> &'static str {
        BAND_NAMES[self.active]
    }
    pub fn select(&mut self, i: usize) {
        if !self.locked && i < 4 {
            self.active = i;
        }
    }
    pub fn set_min(&mut self, v: f64) {
        if self.locked {
            return;
        }
        let lo = v.clamp(PITCH_MIN, PITCH_MAX - 5.0);
        let hi = self.ranges[self.active].1.max(lo + 5.0);
        self.ranges[self.active] = (lo, hi);
    }
    pub fn set_max(&mut self, v: f64) {
        if self.locked {
            return;
        }
        let hi = v.clamp(PITCH_MIN + 5.0, PITCH_MAX);
        let lo = self.ranges[self.active].0.min(hi - 5.0);
        self.ranges[self.active] = (lo, hi);
    }
    pub fn restore(&mut self) {
        if !self.locked {
            self.ranges[self.active] = DEFAULT_BANDS[self.active];
        }
    }
    pub fn center(&self) -> f64 {
        let (lo, hi) = self.target();
        (lo * hi).sqrt().round_ties_even()
    }
}

#[derive(Clone, Debug)]
pub struct Glide {
    pub enabled: bool,
    pub start: f64,
    pub end: f64,
}

impl Default for Glide {
    fn default() -> Self {
        Self { enabled: false, start: 110.0, end: 220.0 }
    }
}

impl Glide {
    pub fn markers(&self) -> Option<(f64, f64)> {
        self.enabled.then_some((self.start, self.end))
    }
    pub fn swap(&mut self) {
        std::mem::swap(&mut self.start, &mut self.end);
    }
    pub fn from_band(&mut self, (lo, hi): (f64, f64)) {
        self.start = lo;
        self.end = hi;
        self.enabled = true;
    }
}

pub fn quick_check(bands: &Bands, frame: Option<&AnalysisFrame>) -> String {
    let (lo, hi) = bands.target();
    let state = if bands.locked { "locked" } else { "unlocked" };
    let mut lines = vec![trf("{0} band {1}–{2} Hz ({3}).", &[&tr(bands.name()), &n0(lo), &n0(hi), &tr(state)])];
    if let Some(f) = frame {
        lines.push(trf("Pitch: {0}.", &[&tr(coaching_cue(f.display_pitch, lo, hi))]));
        if f.centroid > 0.0 {
            let tone = if f.centroid < 600.0 {
                "darker"
            } else if f.centroid > 1100.0 {
                "brighter"
            } else {
                "balanced"
            };
            lines.push(trf("Resonance reads {0} ({1} Hz centroid).", &[&tr(tone), &n0(f.centroid)]));
        }
    }
    lines.push(tr("Pitch and resonance are measured separately, so changing vocal weight or brightness does not move your pitch target.").into());
    lines.join(" ")
}

pub fn session_row_text(e: &Summary, previous: Option<&Summary>) -> (String, String, String) {
    let when: String = e.ended_at.replace('T', " ").chars().take(16).collect();
    let when = if when.is_empty() { tr("Unknown date").to_string() } else { when };
    let s = e.voiced_seconds;
    let duration = if s >= 60.0 { format!("{}m {:02}s", (s / 60.0) as u64, (s % 60.0) as u64) } else { format!("{s:.0}s") };
    let detail = trf("{0} · median {1} Hz · {2}% in target", &[&duration, &n0(e.median_hz), &n0(e.in_target_pct)]);
    let trend = match previous {
        None => tr("First session").to_string(),
        Some(p) => {
            let d = e.in_target_pct - p.in_target_pct;
            let hz = e.median_hz - p.median_hz;
            let arrow = if d > 0.5 { "▲" } else if d < -0.5 { "▼" } else { "•" };
            trf("{0} {1} pts in target · {2} Hz median", &[&arrow, &format!("{d:+.1}"), &format!("{hz:+.0}")])
        }
    };
    (when, detail, trend)
}

/// Steps through phrases with a Read → Hum → Replay cue.
#[derive(Default)]
pub struct DrillStepper {
    pub phrases: Vec<String>,
    pub index: usize,
    pub step: usize,
}

impl DrillStepper {
    pub fn set_text(&mut self, text: &str) {
        self.phrases = split_phrases(text);
        self.index = 0;
        self.step = 0;
    }
    pub fn phrase(&self) -> &str {
        self.phrases.get(self.index).map_or("", String::as_str)
    }
    pub fn counter(&self) -> String {
        let total = self.phrases.len();
        trf("Phrase {0}/{1}", &[&if total > 0 { self.index + 1 } else { 0 }, &total])
    }
    pub fn cue(&self) -> String {
        let p = self.phrase();
        let cue = tr(DRILL_CUES[self.step]);
        if p.is_empty() {
            return cue.into();
        }
        let short = if p.chars().count() <= 70 { p.to_string() } else { format!("{}…", p.chars().take(67).collect::<String>()) };
        format!("{cue}  {short}")
    }
    pub fn move_phrase(&mut self, delta: isize) {
        if !self.phrases.is_empty() {
            self.index = (self.index as isize + delta).rem_euclid(self.phrases.len() as isize) as usize;
        }
        self.step = 0;
    }
    /// Returns true when the Replay step was entered.
    pub fn set_step(&mut self, step: usize) -> bool {
        self.step = step % DRILL_STEPS.len();
        DRILL_STEPS[self.step] == "Replay"
    }
    pub fn advance(&mut self) -> bool {
        if self.step == DRILL_STEPS.len() - 1 {
            self.move_phrase(1);
            false
        } else {
            self.set_step(self.step + 1)
        }
    }
}

/// Metric plotted by the progress chart.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ProgressMetric {
    InTarget,
    Median,
    Spread,
    Practice,
}

impl ProgressMetric {
    pub const ALL: [ProgressMetric; 4] = [Self::InTarget, Self::Median, Self::Spread, Self::Practice];
    pub const NAMES: [&'static str; 4] = ["In target", "Median", "Spread", "Time"];

    pub fn value(self, s: &Summary) -> f64 {
        match self {
            Self::InTarget => s.in_target_pct,
            Self::Median => s.median_hz,
            Self::Spread => s.spread_st,
            Self::Practice => s.voiced_seconds / 60.0,
        }
    }

    pub fn unit(self) -> &'static str {
        match self {
            Self::InTarget => "%",
            Self::Median => " Hz",
            Self::Spread => " st",
            Self::Practice => " min",
        }
    }

    /// Vertical range that fits every session.
    pub fn range(self, h: &[Summary]) -> (f64, f64) {
        match self {
            Self::InTarget => (0.0, 100.0),
            Self::Spread | Self::Practice => {
                let hi = h.iter().map(|s| self.value(s)).fold(0.0, f64::max);
                (0.0, (hi * 1.15).max(1.0))
            }
            Self::Median => {
                let lo = h.iter().map(|s| if s.target_low_hz > 0.0 { s.median_hz.min(s.target_low_hz) } else { s.median_hz }).fold(f64::INFINITY, f64::min);
                let hi = h.iter().map(|s| s.median_hz.max(s.target_high_hz)).fold(0.0, f64::max);
                if !lo.is_finite() {
                    return (PITCH_MIN, PITCH_MAX);
                }
                let pad = ((hi - lo) * 0.1).max(10.0);
                ((lo - pad).max(0.0), hi + pad)
            }
        }
    }

    /// Change between the average of the earliest and latest sessions.
    pub fn trend(self, h: &[Summary]) -> Option<f64> {
        if h.len() < 2 {
            return None;
        }
        let k = (h.len() / 3).clamp(1, 5);
        let avg = |part: &[Summary]| part.iter().map(|s| self.value(s)).sum::<f64>() / part.len() as f64;
        Some(avg(&h[h.len() - k..]) - avg(&h[..k]))
    }
}
