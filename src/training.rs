//! Target bands, the guided drill stepper and session history rows.

use crate::dsp::{coaching_cue, AnalysisFrame, Summary, PITCH_MAX, PITCH_MIN};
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
    let mut lines = vec![format!("{} band {lo:.0}–{hi:.0} Hz ({state}).", bands.name())];
    if let Some(f) = frame {
        lines.push(format!("Pitch: {}.", coaching_cue(f.display_pitch, lo, hi)));
        if f.centroid > 0.0 {
            let tone = if f.centroid < 600.0 {
                "darker"
            } else if f.centroid > 1100.0 {
                "brighter"
            } else {
                "balanced"
            };
            lines.push(format!("Resonance reads {tone} ({:.0} Hz centroid).", f.centroid));
        }
    }
    lines.push("Pitch and resonance are measured separately, so changing vocal weight or brightness does not move your pitch target.".into());
    lines.join(" ")
}

pub fn session_row_text(e: &Summary, previous: Option<&Summary>) -> (String, String, String) {
    let when: String = e.ended_at.replace('T', " ").chars().take(16).collect();
    let when = if when.is_empty() { "Unknown date".to_string() } else { when };
    let s = e.voiced_seconds;
    let duration = if s >= 60.0 { format!("{}m {:02}s", (s / 60.0) as u64, (s % 60.0) as u64) } else { format!("{s:.0}s") };
    let detail = format!("{duration} · median {:.0} Hz · {:.0}% in target", e.median_hz, e.in_target_pct);
    let trend = match previous {
        None => "First session".to_string(),
        Some(p) => {
            let d = e.in_target_pct - p.in_target_pct;
            let hz = e.median_hz - p.median_hz;
            let arrow = if d > 0.5 { "▲" } else if d < -0.5 { "▼" } else { "•" };
            format!("{arrow} {d:+.1} pts in target · {hz:+.0} Hz median")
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
        format!("Phrase {}/{total}", if total > 0 { self.index + 1 } else { 0 })
    }
    pub fn cue(&self) -> String {
        let p = self.phrase();
        let cue = DRILL_CUES[self.step];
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
