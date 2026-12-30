//! Compact live FFT strip with formant, centroid and harmonic markers.

use eframe::egui::{Align2, Pos2, Rect, Ui, Vec2};

use super::widgets::{dashed, ease, mono, stroke, stroke_into, Recycled};
use crate::dsp::{SpectrumColumn, HARMONIC_COUNT, SPECTRUM_BINS, SPECTRUM_HI, SPECTRUM_LO};
use crate::themes::{alpha, mix, Theme};

pub const RIBBON_BINS: usize = 72;

pub struct SpectrumRibbon {
    levels: [f32; RIBBON_BINS],
    target: [f32; RIBBON_BINS],
    peaks: [f32; RIBBON_BINS],
    markers: [f64; 3],
    markers_on: bool,
    mesh: Recycled,
    marker_alpha: f32,
    pub show_harmonics: bool,
    pub harmonics: Option<[f32; HARMONIC_COUNT]>,
}

impl Default for SpectrumRibbon {
    fn default() -> Self {
        Self {
            levels: [0.0; RIBBON_BINS],
            target: [0.0; RIBBON_BINS],
            peaks: [0.0; RIBBON_BINS],
            markers: [0.0; 3],
            markers_on: false,
            mesh: Recycled::default(),
            marker_alpha: 0.0,
            show_harmonics: false,
            harmonics: None,
        }
    }
}

impl SpectrumRibbon {
    pub fn set_column(&mut self, col: Option<&SpectrumColumn>) {
        let Some(col) = col else {
            self.target = [0.0; RIBBON_BINS];
            return;
        };
        for (i, o) in self.target.iter_mut().enumerate() {
            let pos = i as f32 / (RIBBON_BINS - 1) as f32 * (SPECTRUM_BINS - 1) as f32;
            let j = pos as usize;
            let k = (j + 1).min(SPECTRUM_BINS - 1);
            *o = col[j] + (col[k] - col[j]) * (pos - j as f32);
        }
    }

    pub fn silence(&mut self) {
        self.target = [0.0; RIBBON_BINS];
        self.markers_on = false;
        self.harmonics = None;
    }

    pub fn set_markers(&mut self, f1: f64, f2: f64, centroid: f64) {
        self.markers_on = centroid > 0.0 || f1 > 0.0;
        if self.markers_on {
            self.markers = [f1, f2, centroid];
        }
    }

    pub fn animate(&mut self, dt: f32) -> bool {
        let up = 1.0 - (-25.0 * dt).exp();
        let down = 1.0 - (-8.0 * dt).exp();
        let mut moving = false;
        for i in 0..RIBBON_BINS {
            let d = self.target[i] - self.levels[i];
            if d.abs() > 1e-3 {
                self.levels[i] += d * if d > 0.0 { up } else { down };
                moving = true;
            } else {
                self.levels[i] = self.target[i];
            }
            let pk = self.levels[i].max(self.peaks[i] - 0.5 * dt);
            moving |= pk > self.levels[i] + 1e-3;
            self.peaks[i] = pk;
        }
        moving | ease(&mut self.marker_alpha, if self.markers_on { 1.0 } else { 0.0 }, 8.0, dt)
    }

    pub fn show(&mut self, ui: &mut Ui, t: &Theme, rect: Rect) {
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 8, t.inset);
        let left = rect.left() + 44.0;
        let width = rect.width() - 52.0;
        let (top, bottom) = (rect.top() + 16.0, rect.bottom() - 4.0);
        let height = bottom - top;
        let x_for = |hz: f64| left + width * ((hz.clamp(SPECTRUM_LO, SPECTRUM_HI) / SPECTRUM_LO).ln() / (SPECTRUM_HI / SPECTRUM_LO).ln()) as f32;
        p.text(Pos2::new(left - 6.0, (top + bottom) / 2.0), Align2::RIGHT_CENTER, "FFT", mono(9.5), t.faint);
        let step = width / RIBBON_BINS as f32;
        let mesh = self.mesh.begin();
        for i in 0..RIBBON_BINS {
            let f = i as f32 / (RIBBON_BINS - 1) as f32;
            let c = if f < 0.55 { mix(t.spectrum_a, t.spectrum_b, f / 0.55) } else { mix(t.spectrum_b, t.spectrum_c, (f - 0.55) / 0.45) };
            let h = (self.levels[i] * height).max(1.5);
            let x = left + i as f32 * step;
            mesh.add_colored_rect(Rect::from_min_size(Pos2::new(x + 1.0, bottom - h), Vec2::new((step - 2.0).max(1.0), h)), alpha(c, 0.85));
        }
        let peaks = &self.peaks;
        stroke_into(mesh, RIBBON_BINS, |i| Pos2::new(left + (i as f32 + 0.5) * step, bottom - peaks[i] * height), stroke(1.2, alpha(t.spectrum_b, 0.5)));
        self.mesh.paint(&p);
        for (hz, name) in [(100.0, "100"), (250.0, "250"), (500.0, "500"), (1000.0, "1k"), (2000.0, "2k"), (4000.0, "4k")] {
            p.text(Pos2::new(x_for(hz), rect.top() + 2.0), Align2::CENTER_TOP, name, mono(9.0), t.faint);
        }
        if let (true, Some(freqs)) = (self.show_harmonics, self.harmonics) {
            for hz in freqs {
                let hz = hz as f64;
                if (SPECTRUM_LO..=SPECTRUM_HI).contains(&hz) {
                    let x = x_for(hz);
                    dashed(&p, Pos2::new(x, top), Pos2::new(x, bottom), stroke(1.0, alpha(t.text, 0.45)), 2.0, 3.0);
                    p.line_segment([Pos2::new(x, bottom - 6.0), Pos2::new(x, bottom)], stroke(1.5, alpha(t.text, 0.85)));
                }
            }
        }
        if self.marker_alpha > 0.02 {
            let a = self.marker_alpha;
            for (hz, name, c) in [(self.markers[0], "F1", t.good), (self.markers[1], "F2", t.accent), (self.markers[2], "C", t.warn)] {
                if hz <= 0.0 {
                    continue;
                }
                let x = x_for(hz);
                dashed(&p, Pos2::new(x, top), Pos2::new(x, bottom), stroke(1.2, alpha(c, 0.8 * a)), 4.0, 3.0);
                let tag = Rect::from_min_size(Pos2::new(x + 3.0, top + 1.0), Vec2::new(22.0, 12.0));
                p.rect_filled(tag, 3, alpha(t.inset, 0.8 * a));
                p.text(tag.center(), Align2::CENTER_CENTER, name, mono(9.0), alpha(c, a));
            }
        }
    }
}
