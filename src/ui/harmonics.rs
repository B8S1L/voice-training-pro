//! H1–H8 harmonic bars and the H1–H2 readout.

use eframe::egui::{Align2, Pos2, Rect, Sense, StrokeKind, Ui, Vec2};

use super::widgets::{ease, mono, sans, stroke, vgradient};
use crate::dsp::{harmonic_cue, hz_to_note, Harmonics, HARMONIC_COUNT, HARMONIC_FLOOR_DB};
use crate::themes::{alpha, mix, Theme};

const TOP_DB: f32 = 12.0;
pub const CAVEAT: &str = "Uncorrected for formants · compare on the same vowel, e.g. /a/ or /i/";
const CAVEAT_TIP: &str = "H1–H2 is not corrected for formants, so the vowel you speak also shifts it.\nIt is most accurate when comparing the same vowel, such as /a/ or /i/.";

pub struct HarmonicsView {
    pub paused: bool,
    pub active: bool,
    pub data: Harmonics,
    shown: [f32; HARMONIC_COUNT],
    presence: f32,
}

const EMPTY: Harmonics = Harmonics { freqs: [0.0; HARMONIC_COUNT], levels_db: [HARMONIC_FLOOR_DB; HARMONIC_COUNT], h1_h2_db: 0.0 };

impl Default for HarmonicsView {
    fn default() -> Self {
        Self { paused: false, active: false, data: EMPTY, shown: EMPTY.levels_db, presence: 0.0 }
    }
}

impl HarmonicsView {
    pub fn set(&mut self, h: Option<Harmonics>) {
        if self.paused {
            return;
        }
        match h {
            None => self.active = false,
            Some(h) => {
                if !self.active && self.presence < 0.05 {
                    self.shown = EMPTY.levels_db;
                }
                self.data = h;
                self.active = true;
            }
        }
    }

    pub fn snap(&mut self) {
        self.shown = if self.active { self.data.levels_db } else { EMPTY.levels_db };
        self.presence = if self.active { 1.0 } else { 0.0 };
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        if paused {
            self.snap();
        }
    }

    pub fn clear(&mut self) {
        self.active = false;
        self.data = EMPTY;
        self.snap();
    }

    pub fn animate(&mut self, dt: f32) -> bool {
        if self.paused {
            return false;
        }
        let rate = if self.active { 16.0 } else { 6.0 };
        let mut moving = ease(&mut self.presence, if self.active { 1.0 } else { 0.0 }, rate, dt);
        for i in 0..HARMONIC_COUNT {
            let target = if self.active { self.data.levels_db[i] } else { HARMONIC_FLOOR_DB };
            moving |= ease(&mut self.shown[i], target, rate, dt);
        }
        moving
    }

    pub fn inspect(&self, i: usize) -> Option<(f32, f32)> {
        (self.active && i < HARMONIC_COUNT && self.data.freqs[i] > 0.0).then(|| (self.data.freqs[i], self.data.levels_db[i]))
    }

    pub fn show(&self, ui: &mut Ui, t: &Theme, rect: Rect) {
        let resp = ui.interact(rect, ui.id().with("harmonics"), Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 8, t.inset);
        let plot = Rect::from_min_max(rect.min + Vec2::new(44.0, 64.0), rect.max - Vec2::new(16.0, 40.0));
        let y_of = |db: f32| plot.bottom() - ((db - HARMONIC_FLOOR_DB) / (TOP_DB - HARMONIC_FLOOR_DB)).clamp(0.0, 1.0) * plot.height();
        let hy = rect.top() + 20.0;
        if self.active {
            let r = p.text(Pos2::new(plot.left(), hy), Align2::LEFT_CENTER, format!("H1–H2  {:+.1} dB", self.data.h1_h2_db), mono(12.5), t.text);
            let g = p.layout_no_wrap(harmonic_cue(self.data.h1_h2_db).into(), sans(12.0), t.accent);
            let pill = Rect::from_min_size(Pos2::new(r.right() + 12.0, hy - 10.0), Vec2::new(g.size().x + 16.0, 20.0));
            p.rect_filled(pill, 10, alpha(t.accent, 0.14));
            p.galley(pill.center() - g.size() / 2.0, g, t.accent);
        } else {
            p.text(Pos2::new(plot.left(), hy), Align2::LEFT_CENTER, "H1–H2  —", mono(12.5), t.faint);
        }
        let cav = p.text(Pos2::new(plot.left(), rect.top() + 40.0), Align2::LEFT_CENTER, CAVEAT, sans(10.5), t.muted);
        ui.interact(cav.expand(2.0), ui.id().with("caveat"), Sense::hover()).on_hover_text(CAVEAT_TIP);

        for db in [0.0, -20.0, -40.0, -60.0] {
            let y = y_of(db);
            p.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], stroke(1.0, alpha(t.muted, if db == 0.0 { 0.3 } else { 0.14 })));
            p.text(Pos2::new(plot.left() - 6.0, y), Align2::RIGHT_CENTER, format!("{db:.0}"), mono(10.0), t.muted);
        }

        let slot = plot.width() / HARMONIC_COUNT as f32;
        let bar_w = (slot * 0.56).min(56.0);
        let hover = resp.hover_pos().filter(|q| plot.contains(*q)).map(|q| (((q.x - plot.left()) / slot) as usize).min(HARMONIC_COUNT - 1));
        for i in 0..HARMONIC_COUNT {
            let cx = plot.left() + (i as f32 + 0.5) * slot;
            let present = self.data.freqs[i] > 0.0;
            if hover == Some(i) && self.active && present {
                p.rect_filled(Rect::from_center_size(Pos2::new(cx, plot.center().y), Vec2::new(slot - 4.0, plot.height())), 0, alpha(t.text, 0.05));
            }
            p.rect_filled(Rect::from_center_size(Pos2::new(cx, plot.center().y), Vec2::new(bar_w, plot.height())), 6, alpha(t.muted, 0.08));
            if present && self.presence > 0.01 {
                let top = y_of(self.shown[i]).min(plot.bottom() - 2.0);
                let bar = Rect::from_min_max(Pos2::new(cx - bar_w / 2.0, top), Pos2::new(cx + bar_w / 2.0, plot.bottom()));
                let c = mix(t.accent, t.accent2, i as f32 / (HARMONIC_COUNT - 1) as f32);
                vgradient(&p, bar, alpha(c, 0.95 * self.presence), alpha(c, 0.35 * self.presence));
                if self.active {
                    let v = if i == 0 { "0.0".to_string() } else { format!("{:+.1}", self.data.levels_db[i]) };
                    p.text(Pos2::new(cx, top - 3.0), Align2::CENTER_BOTTOM, v, mono(10.0), t.text);
                }
            }
            let lit = self.active && present;
            let name = if i == 0 { "H1 (f0)".to_string() } else { format!("H{}", i + 1) };
            p.text(Pos2::new(cx, plot.bottom() + 5.0), Align2::CENTER_TOP, name, mono(11.0), if lit { t.text } else { t.faint });
            let f = if lit { format!("{:.0} Hz", self.data.freqs[i]) } else { "—".into() };
            p.text(Pos2::new(cx, plot.bottom() + 20.0), Align2::CENTER_TOP, f, mono(10.0), if lit { t.muted } else { t.faint });
        }

        if !self.active && self.presence < 0.3 {
            let g = p.layout_no_wrap("No voiced sound".into(), sans(13.0), t.muted);
            let badge = Rect::from_center_size(plot.center(), Vec2::new(g.size().x + 24.0, 28.0));
            p.rect_filled(badge, 6, alpha(t.inset, 0.92));
            p.galley(badge.center() - g.size() / 2.0, g, t.muted);
        }

        match hover.and_then(|i| self.inspect(i).map(|v| (i, v))) {
            Some((i, (hz, db))) => {
                let text = format!("H{}  {hz:.1} Hz  {}  {db:+.1} dB re H1", i + 1, hz_to_note(hz as f64).0);
                let g = p.layout_no_wrap(text, mono(10.5), t.text);
                let size = g.size() + Vec2::new(14.0, 10.0);
                let r = Rect::from_min_size(Pos2::new(plot.right() - size.x, hy - size.y / 2.0), size);
                p.rect(r, 4, alpha(t.card, 0.94), stroke(1.0, t.line(3.0)), StrokeKind::Inside);
                p.galley(r.min + Vec2::new(7.0, 5.0), g, t.text);
            }
            None => {
                p.text(Pos2::new(plot.right(), hy), Align2::RIGHT_CENTER, "dB relative to H1", sans(11.0), t.muted);
            }
        }
    }
}
