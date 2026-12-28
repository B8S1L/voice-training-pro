//! Scrolling pitch trace with target bands and a gradient fill.

use eframe::egui::{epaint::Mesh, Align2, Color32, Pos2, Rect, Sense, Shape, Ui, Vec2};

use super::widgets::{dashed, ease, label, mono, readout_box, sans, stroke, time_tick};
use crate::i18n::tr;
use crate::dsp::{hz_to_note, AnalysisFrame, PITCH_MAX, PITCH_MIN};
use crate::themes::{alpha, Theme};
use crate::training::Bands;

const SPAN: f64 = 10.0;
const BAND_LABELS: [&str; 4] = ["LOW", "NEUTRAL", "HIGH", "CUSTOM"];
const CAPACITY: usize = 1024;
const LOG_TICKS: [f64; 11] = [50.0, 60.0, 75.0, 100.0, 125.0, 150.0, 200.0, 250.0, 300.0, 400.0, 500.0];
const LINEAR_TICKS: [f64; 10] = [50.0, 100.0, 150.0, 200.0, 250.0, 300.0, 350.0, 400.0, 450.0, 500.0];

#[derive(Clone, Copy, Default, Debug)]
pub struct Sample {
    pub t: f64,
    pub hz: f32,
    pub dbfs: f32,
    pub f1: f32,
    pub f2: f32,
}

struct Trace {
    buf: Vec<Sample>,
    head: usize,
    len: usize,
}

impl Trace {
    fn new() -> Self {
        Self { buf: vec![Sample::default(); CAPACITY], head: 0, len: 0 }
    }
    fn push(&mut self, s: Sample) {
        self.buf[self.head] = s;
        self.head = (self.head + 1) % CAPACITY;
        self.len = (self.len + 1).min(CAPACITY);
    }
    fn get(&self, i: usize) -> Sample {
        self.buf[(self.head + CAPACITY - self.len + i) % CAPACITY]
    }
    fn last(&self) -> Option<Sample> {
        (self.len > 0).then(|| self.get(self.len - 1))
    }
    fn clear(&mut self) {
        self.head = 0;
        self.len = 0;
    }
    fn copy_from(&mut self, o: &Trace) {
        self.buf.copy_from_slice(&o.buf);
        self.head = o.head;
        self.len = o.len;
    }
    fn lower_bound(&self, t: f64) -> usize {
        let (mut lo, mut hi) = (0, self.len);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if self.get(mid).t < t {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        lo
    }
}

pub struct PitchView {
    live: Trace,
    frozen: Trace,
    pub paused: bool,
    pub log_scale: bool,
    pub now: f64,
    presence: f32,
    phase: f32,
    head: Option<Sample>,
    points: Vec<(Pos2, f64)>,
}

pub struct PitchOverlay<'a> {
    pub bands: &'a Bands,
    pub tone: Option<f64>,
    pub glide: Option<(f64, f64)>,
}

impl Default for PitchView {
    fn default() -> Self {
        Self {
            live: Trace::new(),
            frozen: Trace::new(),
            paused: false,
            log_scale: true,
            now: 0.0,
            presence: 0.0,
            phase: 0.0,
            head: None,
            points: Vec::with_capacity(CAPACITY),
        }
    }
}

impl PitchView {
    pub fn append(&mut self, t: f64, f: &AnalysisFrame) {
        self.live.push(Sample { t, hz: f.display_pitch as f32, dbfs: f.dbfs as f32, f1: f.f1 as f32, f2: f.f2 as f32 });
    }

    /// Break the trace so separate capture stretches are not joined.
    pub fn insert_gap(&mut self, t: f64) {
        if let Some(last) = self.live.last() {
            if last.hz > 0.0 {
                self.live.push(Sample { t, dbfs: last.dbfs, ..Default::default() });
            }
        }
    }

    pub fn clear(&mut self) {
        self.live.clear();
        self.frozen.clear();
        self.head = None;
        self.presence = 0.0;
    }

    pub fn set_paused(&mut self, paused: bool) {
        if paused && !self.paused {
            self.frozen.copy_from(&self.live);
        }
        self.paused = paused;
    }

    pub fn set_now(&mut self, now: f64) {
        if !self.paused {
            self.now = now;
        }
    }

    fn trace(&self) -> &Trace {
        if self.paused { &self.frozen } else { &self.live }
    }

    pub fn last(&self) -> Option<Sample> {
        self.trace().last()
    }

    /// Sample nearest to `x` seconds relative to now.
    pub fn inspect(&self, x: f64) -> Option<Sample> {
        let tr = self.trace();
        if tr.len == 0 {
            return None;
        }
        let when = self.now + x;
        let i = tr.lower_bound(when);
        let best = [i.checked_sub(1), (i < tr.len).then_some(i)]
            .into_iter()
            .flatten()
            .map(|j| tr.get(j))
            .min_by(|a, b| (a.t - when).abs().total_cmp(&(b.t - when).abs()))?;
        ((best.t - when).abs() <= 0.1).then_some(best)
    }

    pub fn animate(&mut self, dt: f32, live: bool) -> bool {
        let last = self.trace().last();
        let voiced = last.is_some_and(|s| s.hz > 0.0);
        if voiced {
            self.head = last;
        }
        let target = if live && voiced && !self.paused { 1.0 } else { 0.0 };
        let rate = if target > self.presence { 14.0 } else { 4.0 };
        let moving = ease(&mut self.presence, target, rate, dt);
        if self.presence > 0.0 {
            self.phase = (self.phase + dt * 6.0) % std::f32::consts::TAU;
        }
        moving || self.presence > 0.0
    }

    pub fn show(&mut self, ui: &mut Ui, t: &Theme, rect: Rect, o: &PitchOverlay) {
        let resp = ui.interact(rect, ui.id().with("pitch"), Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 8, t.inset);
        let plot = Rect::from_min_max(rect.min + Vec2::new(44.0, 8.0), rect.max - Vec2::new(16.0, 20.0));
        let inner = plot.shrink2(Vec2::new(0.0, plot.height() * 0.03));
        let (xmin, xmax) = (-SPAN - 0.15, 0.3);
        let x_of = |x: f64| plot.left() + ((x - xmin) / (xmax - xmin)) as f32 * plot.width();
        let log = self.log_scale;
        let y_of = |hz: f64| {
            let hz = hz.clamp(PITCH_MIN, PITCH_MAX);
            let f = if log { (hz / PITCH_MIN).log2() / (PITCH_MAX / PITCH_MIN).log2() } else { (hz - PITCH_MIN) / (PITCH_MAX - PITCH_MIN) };
            inner.bottom() - f as f32 * inner.height()
        };

        let grid = stroke(1.0, alpha(t.muted, if t.light { 0.12 } else { 0.1 }));
        let ticks: &[f64] = if log { &LOG_TICKS } else { &LINEAR_TICKS };
        let mut last_y = f32::INFINITY;
        for &hz in ticks {
            let y = y_of(hz);
            p.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], grid);
            if last_y - y >= 11.0 {
                p.text(Pos2::new(plot.left() - 6.0, y), Align2::RIGHT_CENTER, label!("{hz:.0}").as_str(), mono(10.0), t.muted);
                last_y = y;
            }
        }
        for s in (0..=10).step_by(2) {
            let x = x_of(-(s as f64));
            p.line_segment([Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())], grid);
            p.text(Pos2::new(x, plot.bottom() + 3.0), Align2::CENTER_TOP, time_tick(s), mono(10.0), t.muted);
        }
        let clip = p.with_clip_rect(plot);

        let b = o.bands;
        let order = (0..4).filter(|&i| i != b.active && b.show_all && i != 3).chain(std::iter::once(b.active));
        for i in order {
            let (lo, hi) = b.ranges[i];
            let active = i == b.active;
            let c = t.band(i);
            let (y0, y1) = (y_of(hi), y_of(lo));
            let fill = if active { if t.light { 0.14 } else { 0.17 } } else { 0.05 };
            clip.rect_filled(Rect::from_min_max(Pos2::new(plot.left(), y0), Pos2::new(plot.right(), y1)), 0, alpha(c, fill));
            let edge = stroke(if active { 1.2 } else { 1.0 }, alpha(c, if active { 0.75 } else { 0.16 }));
            clip.line_segment([Pos2::new(plot.left(), y0), Pos2::new(plot.right(), y0)], edge);
            clip.line_segment([Pos2::new(plot.left(), y1), Pos2::new(plot.right(), y1)], edge);
            let text = label!("{}  {lo:.0}–{hi:.0}", tr(BAND_LABELS[i]));
            let text = text.as_str();
            if active {
                clip.text(Pos2::new(plot.left() + 6.0, y0 - 2.0), Align2::LEFT_BOTTOM, text, sans(10.5), c);
            } else {
                clip.text(Pos2::new(plot.right() - 6.0, y0 + 2.0), Align2::RIGHT_TOP, text, sans(10.0), alpha(c, 0.45));
            }
        }

        if let Some((a, z)) = o.glide {
            for (hz, name, c) in [(a, "START", t.accent), (z, "END", t.warn)] {
                let y = y_of(hz);
                dashed(&clip, Pos2::new(plot.left(), y), Pos2::new(plot.right(), y), stroke(1.4, alpha(c, 0.85)), 8.0, 4.0);
                clip.text(Pos2::new(x_of(-SPAN * 0.55), y - 2.0), Align2::RIGHT_BOTTOM, label!("{} {hz:.0}", tr(name)).as_str(), sans(10.5), c);
            }
        }
        if let Some(hz) = o.tone {
            let y = y_of(hz);
            dashed(&clip, Pos2::new(plot.left(), y), Pos2::new(plot.right(), y), stroke(1.5, alpha(t.tone, 0.9)), 6.0, 4.0);
        }

        // Collect visible points; zero Hz marks a break.
        self.points.clear();
        let tr = if self.paused { &self.frozen } else { &self.live };
        let start = tr.lower_bound(self.now - SPAN - 0.1);
        let mut prev_t = f64::NEG_INFINITY;
        for i in start..tr.len {
            let s = tr.get(i);
            if s.t - prev_t > 0.1 && i > start {
                self.points.push((Pos2::ZERO, 0.0));
            }
            prev_t = s.t;
            let hz = s.hz as f64;
            let y = if hz > 0.0 { y_of(hz) } else { 0.0 };
            self.points.push((Pos2::new(x_of(s.t - self.now), y), hz));
        }

        let (lo, hi) = b.target();
        let inside = |hz: f64| hz >= lo && hz <= hi;
        let strength = if t.light { 0.16 } else { 0.22 };
        let bottom = y_of(PITCH_MIN);
        let mut mesh = Mesh::default();
        mesh.vertices.reserve_exact(self.points.len() * 3);
        mesh.indices.reserve_exact(self.points.len() * 12);
        let mut i = 0;
        let pts = &self.points;
        while i < pts.len() {
            if pts[i].1 <= 0.0 {
                i += 1;
                continue;
            }
            let s0 = i;
            while i < pts.len() && pts[i].1 > 0.0 {
                i += 1;
            }
            let run = &pts[s0..i];
            if run.len() < 2 {
                continue;
            }
            let (xa, xb) = (run[0].0.x, run[run.len() - 1].0.x);
            // Feather both ends so breaks in the trace fade instead of cutting vertically.
            let feather = ((xb - xa) * 0.5).min(28.0).max(1e-3);
            let base = mesh.vertices.len() as u32;
            for (k, (pt, _)) in run.iter().enumerate() {
                let e = ((pt.x - xa).min(xb - pt.x) / feather).clamp(0.0, 1.0);
                let e = e * e * (3.0 - 2.0 * e);
                let mid = pt.y + (bottom - pt.y) * 0.45;
                mesh.colored_vertex(*pt, alpha(t.accent, strength * e));
                mesh.colored_vertex(Pos2::new(pt.x, mid), alpha(t.accent2, strength * 0.3 * e));
                mesh.colored_vertex(Pos2::new(pt.x, pt.y + (bottom - pt.y) * 0.85), Color32::TRANSPARENT);
                if k > 0 {
                    let c = base + (k * 3) as u32;
                    let a = c - 3;
                    for r in 0..2 {
                        mesh.add_triangle(a + r, a + r + 1, c + r);
                        mesh.add_triangle(a + r + 1, c + r, c + r + 1);
                    }
                }
            }
        }
        clip.add(mesh);

        // Trace segments grouped by in/out of band.
        let mut i = 0;
        while i + 1 < pts.len() {
            if pts[i].1 <= 0.0 || pts[i + 1].1 <= 0.0 {
                i += 1;
                continue;
            }
            let state = inside(pts[i].1);
            let s0 = i;
            i += 1;
            while i + 1 < pts.len() && pts[i + 1].1 > 0.0 && inside(pts[i].1) == state {
                i += 1;
            }
            let line: Vec<Pos2> = pts[s0..=i].iter().map(|q| q.0).collect();
            let c = if state { t.good } else { t.bad };
            if state {
                clip.add(Shape::line(line.clone(), stroke(12.0, alpha(c, 0.08 * t.glow))));
                clip.add(Shape::line(line.clone(), stroke(6.5, alpha(c, 0.2 * t.glow))));
            } else {
                clip.add(Shape::line(line.clone(), stroke(6.0, alpha(c, 0.1 * t.glow))));
            }
            clip.add(Shape::line(line, stroke(if state { 2.6 } else { 2.4 }, c)));
        }

        if let (Some(h), true) = (self.head, self.presence > 0.01) {
            let c = if inside(h.hz as f64) { t.good } else { t.bad };
            let pos = Pos2::new(x_of(h.t - self.now), y_of(h.hz as f64));
            let pulse = 0.5 + 0.5 * self.phase.sin();
            let sc = 0.4 + 0.6 * self.presence;
            let a = self.presence;
            p.circle_filled(pos, (12.0 + 6.0 * pulse) * sc, alpha(c, 0.12 * a * t.glow.max(0.6)));
            p.circle_stroke(pos, (8.0 + 6.0 * pulse) * sc, stroke(1.5, alpha(c, 0.45 * (1.0 - pulse * 0.6) * a)));
            p.circle(pos, 5.0 * sc, alpha(c, a), stroke(2.0, alpha(t.inset, a)));
            p.circle_filled(pos, 2.0 * sc, alpha(Color32::WHITE, 0.85 * a));
        }

        if let Some(pos) = resp.hover_pos().filter(|q| plot.contains(*q)) {
            let x = xmin + ((pos.x - plot.left()) / plot.width()) as f64 * (xmax - xmin);
            if let Some(s) = self.inspect(x) {
                let rel = s.t - self.now;
                let px = x_of(rel);
                let cross = stroke(1.0, alpha(t.text, 0.45));
                dashed(&clip, Pos2::new(px, plot.top()), Pos2::new(px, plot.bottom()), cross, 2.0, 3.0);
                let (pitch, formants) = if s.hz > 0.0 {
                    let y = y_of(s.hz as f64);
                    dashed(&clip, Pos2::new(plot.left(), y), Pos2::new(plot.right(), y), cross, 2.0, 3.0);
                    clip.circle(Pos2::new(px, y), 4.0, t.text, stroke(1.5, t.inset));
                    (format!("{:.1} Hz  {}", s.hz, hz_to_note(s.hz as f64).0), format!("F1 {}  F2 {}", super::hz_or_dash(s.f1), super::hz_or_dash(s.f2)))
                } else {
                    (crate::i18n::tr("unvoiced").to_string(), "F1 —  F2 —".to_string())
                };
                readout_box(&p, t, plot, px, format!("t {rel:+.2}s\n{pitch}\n{:.1} dBFS\n{formants}", s.dbfs));
            }
        }
    }
}
