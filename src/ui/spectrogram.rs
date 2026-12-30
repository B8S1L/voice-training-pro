//! Scrolling spectrogram rendered from a pre-allocated texture buffer.

use std::sync::Arc;

use eframe::egui::{Align2, Color32, ColorImage, Context, Pos2, Rect, Sense, TextureHandle, TextureOptions, Ui, Vec2};

use super::widgets::{dashed, mono, readout_box, stroke, stroke_into, Recycled};
use crate::dsp::{erb_to_hz, hz_to_erb, hz_to_note, spectrum_remap, SpectroColumn, SpectrogramBuffer, SPECTRUM_BINS, SPECTRUM_HI, SPECTRUM_LO};
use crate::themes::{alpha, mix, Theme};

pub struct SpectrogramView {
    pub buffer: SpectrogramBuffer,
    pub show_markers: bool,
    pub paused: bool,
    pub ceiling: f64,
    pub erb: bool,
    rows: [usize; SPECTRUM_BINS],
    cols: Vec<SpectroColumn>,
    present: Vec<bool>,
    image: Arc<ColorImage>,
    texture: Option<TextureHandle>,
    lut: [Color32; 256],
    theme: &'static str,
    seen: Option<u64>,
    now: f64,
    has_image: bool,
    dirty: bool,
    run: Vec<Pos2>,
    mesh: Recycled,
}

fn fraction(hz: f64, ceiling: f64, erb: bool) -> f64 {
    let hz = hz.clamp(SPECTRUM_LO, ceiling);
    if erb {
        let (lo, hi) = (hz_to_erb(SPECTRUM_LO), hz_to_erb(ceiling));
        (hz_to_erb(hz) - lo) / (hi - lo)
    } else {
        (hz / SPECTRUM_LO).ln() / (ceiling / SPECTRUM_LO).ln()
    }
}

fn build_lut(t: &Theme) -> [Color32; 256] {
    let stops = [t.inset, mix(t.inset, t.spectrum_a, 0.35), t.spectrum_a, t.spectrum_b, t.spectrum_c];
    std::array::from_fn(|i| {
        let pos = i as f32 / 255.0 * 4.0;
        let k = (pos as usize).min(3);
        mix(stops[k], stops[k + 1], pos - k as f32)
    })
}

impl Default for SpectrogramView {
    fn default() -> Self {
        let buffer = SpectrogramBuffer::new();
        let n = buffer.capacity();
        Self {
            buffer,
            show_markers: true,
            paused: false,
            ceiling: SPECTRUM_HI,
            erb: false,
            rows: spectrum_remap(SPECTRUM_HI, false),
            cols: vec![SpectroColumn::default(); n],
            present: vec![false; n],
            image: Arc::new(ColorImage::filled([n, SPECTRUM_BINS], Color32::BLACK)),
            texture: None,
            lut: [Color32::BLACK; 256],
            theme: "",
            seen: None,
            now: 0.0,
            has_image: false,
            dirty: true,
            run: Vec::with_capacity(n / 2 + 1),
            mesh: Recycled::default(),
        }
    }
}

pub struct SpectroInfo {
    pub t: f64,
    pub hz: f32,
    pub band_hz: f64,
    pub dbfs: f32,
    pub f1: f32,
    pub f2: f32,
}

impl SpectrogramView {
    pub fn set_axis(&mut self, ceiling: f64, erb: bool) {
        self.ceiling = ceiling;
        self.erb = erb;
        self.rows = spectrum_remap(ceiling, erb);
        self.dirty = true;
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        if !paused {
            self.seen = None;
        }
    }

    pub fn clear(&mut self) {
        self.buffer.clear();
        self.cols.fill(SpectroColumn::default());
        self.present.fill(false);
        self.has_image = false;
        self.seen = None;
        self.dirty = true;
    }

    pub fn render(&mut self, now: f64) {
        if self.paused {
            return;
        }
        if self.seen == Some(self.buffer.version) && (now - self.now).abs() < self.buffer.hop {
            return;
        }
        self.seen = Some(self.buffer.version);
        self.now = now;
        self.cols.fill(SpectroColumn::default());
        self.present.fill(false);
        let n = self.cols.len() as i64;
        let mut prev: Option<i64> = None;
        for i in 0..self.buffer.len() {
            let c = self.buffer.get(i);
            let age = ((now - c.t) / self.buffer.hop).round_ties_even().max(0.0) as i64;
            let col = n - 1 - age;
            if col < 0 || col >= n {
                continue;
            }
            if let Some(p) = prev {
                if col - p == 2 {
                    self.cols[(p + 1) as usize] = self.cols[p as usize];
                    self.present[(p + 1) as usize] = true;
                }
            }
            self.cols[col as usize] = *c;
            self.present[col as usize] = true;
            prev = Some(col);
        }
        self.has_image = true;
        self.dirty = true;
    }

    fn upload(&mut self, ctx: &Context, t: &Theme) {
        if self.theme != t.name {
            self.lut = build_lut(t);
            self.theme = t.name;
            self.dirty = true;
        }
        if !self.dirty {
            return;
        }
        self.dirty = false;
        let w = self.cols.len();
        // Reuses the same allocation unless the renderer still holds the previous frame.
        let img = Arc::make_mut(&mut self.image);
        for (x, c) in self.cols.iter().enumerate() {
            for (r, &src) in self.rows.iter().enumerate() {
                let v = (c.data[src].clamp(0.0, 1.0) * 255.0) as usize;
                img.pixels[(SPECTRUM_BINS - 1 - r) * w + x] = self.lut[v];
            }
        }
        match &mut self.texture {
            Some(tex) => tex.set(self.image.clone(), TextureOptions::LINEAR),
            None => self.texture = Some(ctx.load_texture("spectrogram", self.image.clone(), TextureOptions::LINEAR)),
        }
    }

    pub fn fraction(&self, hz: f64) -> f64 {
        fraction(hz, self.ceiling, self.erb)
    }

    pub fn hz_at(&self, frac: f64) -> f64 {
        let frac = frac.clamp(0.0, 1.0);
        if self.erb {
            let (lo, hi) = (hz_to_erb(SPECTRUM_LO), hz_to_erb(self.ceiling));
            erb_to_hz(lo + frac * (hi - lo))
        } else {
            SPECTRUM_LO * (self.ceiling / SPECTRUM_LO).powf(frac)
        }
    }

    pub fn inspect(&self, x: f64, frac: f64) -> Option<SpectroInfo> {
        let n = self.cols.len() as i64;
        let c = n - 1 - (-x / self.buffer.hop).round_ties_even() as i64;
        if !self.has_image || c < 0 || c >= n || !self.present[c as usize] {
            return None;
        }
        let col = &self.cols[c as usize];
        Some(SpectroInfo {
            t: -((n - 1 - c) as f64) * self.buffer.hop,
            hz: col.pitch,
            band_hz: self.hz_at(frac),
            dbfs: col.dbfs,
            f1: col.markers[0],
            f2: col.markers[1],
        })
    }

    pub fn show(&mut self, ui: &mut Ui, t: &Theme, rect: Rect) {
        let resp = ui.interact(rect, ui.id().with("spectrogram"), Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 8, t.inset);
        let plot = Rect::from_min_max(rect.min + Vec2::new(44.0, 6.0), rect.max - Vec2::new(20.0, 20.0));
        if self.has_image {
            self.upload(ui.ctx(), t);
            if let Some(tex) = &self.texture {
                p.image(tex.id(), plot, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            }
        }
        let (ceiling, erb) = (self.ceiling, self.erb);
        let y_for = |hz: f64| plot.bottom() - fraction(hz, ceiling, erb) as f32 * plot.height();
        let mut last = plot.bottom() + 20.0;
        for hz in [100.0, 250.0, 500.0, 1000.0, 1500.0, 2000.0, 3000.0, 4000.0, 5000.0] {
            if hz >= self.ceiling {
                continue;
            }
            let y = y_for(hz);
            if last - y < 16.0 {
                continue;
            }
            last = y;
            p.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], stroke(1.0, alpha(t.muted, 0.18)));
            p.text(Pos2::new(plot.left() - 6.0, y), Align2::RIGHT_CENTER, super::khz(hz).as_str(), mono(10.0), t.muted);
        }
        let span = self.buffer.span;
        for s in (0..=10).step_by(2) {
            let x = plot.right() - plot.width() * (s as f64 / span) as f32;
            p.text(Pos2::new(x, plot.bottom() + 3.0), Align2::CENTER_TOP, super::widgets::time_tick(s), mono(10.0), t.muted);
        }

        if self.show_markers && self.has_image {
            let n = self.cols.len();
            let step = plot.width() / n as f32;
            let markers = [(0, "F1", t.text), (1, "F2", t.bad), (2, "Centroid", t.tone)];
            let mut run = std::mem::take(&mut self.run);
            let mut recycled = std::mem::take(&mut self.mesh);
            let mesh = recycled.begin();
            for (k, _, c) in markers {
                let mut flush = |run: &mut Vec<Pos2>| {
                    stroke_into(mesh, run.len(), |i| run[i], stroke(3.5, alpha(t.inset, 0.7)));
                    stroke_into(mesh, run.len(), |i| run[i], stroke(1.6, c));
                    run.clear();
                };
                for i in (0..n).step_by(2) {
                    let hz = self.cols[i].markers[k] as f64;
                    if hz <= 0.0 || hz > self.ceiling {
                        flush(&mut run);
                        continue;
                    }
                    run.push(Pos2::new(plot.left() + (i as f32 + 0.5) * step, y_for(hz)));
                }
                flush(&mut run);
            }
            recycled.paint(&p);
            (self.run, self.mesh) = (run, recycled);
            let mut x = plot.left() + 8.0;
            let w = 60.0 + crate::i18n::tr("Centroid").chars().count() as f32 * 6.0;
            p.rect_filled(Rect::from_min_size(Pos2::new(x - 4.0, plot.top() + 2.0), Vec2::new(w, 15.0)), 3, alpha(t.inset, 0.85));
            for (_, name, c) in markers {
                p.text(Pos2::new(x, plot.top() + 4.0), Align2::LEFT_TOP, crate::i18n::tr(name), mono(10.0), c);
                x += 24.0;
            }
        }

        if let Some(pos) = resp.hover_pos().filter(|q| plot.contains(*q)) {
            let x = -((plot.right() - pos.x) / plot.width()) as f64 * span;
            let frac = ((plot.bottom() - pos.y) / plot.height()) as f64;
            if let Some(i) = self.inspect(x, frac) {
                let cross = stroke(1.0, alpha(t.text, 0.5));
                dashed(&p, Pos2::new(pos.x, plot.top()), Pos2::new(pos.x, plot.bottom()), cross, 2.0, 3.0);
                dashed(&p, Pos2::new(plot.left(), pos.y), Pos2::new(plot.right(), pos.y), cross, 2.0, 3.0);
                let pitch = if i.hz > 0.0 { format!("{:.1} Hz  {}", i.hz, hz_to_note(i.hz as f64).0) } else { crate::i18n::tr("unvoiced").into() };
                let text = format!(
                    "t {:+.2}s\n{pitch}\n{} {:.0} Hz\n{:.1} dBFS\nF1 {}  F2 {}",
                    i.t,
                    crate::i18n::tr("band"),
                    i.band_hz,
                    i.dbfs,
                    super::hz_or_dash(i.f1),
                    super::hz_or_dash(i.f2)
                );
                readout_box(&p, t, plot, pos.x, text);
            }
        }
    }
}
