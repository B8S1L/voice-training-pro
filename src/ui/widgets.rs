//! Shared controls, gauges and meters.

use std::f32::consts::{PI, TAU};

use eframe::egui::{
    self, epaint::Mesh, Align2, Color32, FontId, Painter, Pos2, Rect, Response, RichText, Sense, Shape, Stroke,
    StrokeKind, Ui, Vec2,
};

pub use crate::i18n::{n0, n1, tr, trf};
use crate::dsp::{SessionStats, HISTOGRAM_BINS, PITCH_MAX, PITCH_MIN};
use crate::themes::{alpha, mix, Theme};

pub fn mono(px: f32) -> FontId {
    FontId::monospace(px)
}
pub fn sans(px: f32) -> FontId {
    FontId::proportional(px)
}
pub fn stroke(w: f32, c: Color32) -> Stroke {
    Stroke::new(w, c)
}

pub fn ease(v: &mut f32, target: f32, rate: f32, dt: f32) -> bool {
    let d = target - *v;
    if d.abs() < 1e-3 * (1.0 + target.abs() * 0.01) {
        *v = target;
        return false;
    }
    *v += d * (1.0 - (-rate * dt).exp());
    true
}

pub fn card<R>(ui: &mut Ui, t: &Theme, pad: i8, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(t.card)
        .stroke(stroke(1.0, t.line(1.0)))
        .corner_radius(12)
        .inner_margin(pad)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Short label formatted on the stack.
pub struct Label {
    buf: [u8; 96],
    len: usize,
}

impl Label {
    pub fn new(args: std::fmt::Arguments) -> Self {
        use std::fmt::Write;
        let mut l = Self { buf: [0; 96], len: 0 };
        let _ = l.write_fmt(args);
        l
    }
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }
    pub fn uppercase(text: &str) -> Self {
        use std::fmt::Write;
        let mut l = Self { buf: [0; 96], len: 0 };
        for c in text.chars().flat_map(char::to_uppercase) {
            if l.write_char(c).is_err() {
                break;
            }
        }
        l
    }
}

impl std::fmt::Write for Label {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        let end = self.len + s.len();
        if end > self.buf.len() {
            return Err(std::fmt::Error);
        }
        self.buf[self.len..end].copy_from_slice(s.as_bytes());
        self.len = end;
        Ok(())
    }
}

macro_rules! label {
    ($($arg:tt)*) => { $crate::ui::widgets::Label::new(format_args!($($arg)*)) };
}
pub(crate) use label;

pub fn time_tick(s: i32) -> &'static str {
    match s {
        0 => tr("now"),
        2 => "-2s",
        4 => "-4s",
        6 => "-6s",
        8 => "-8s",
        _ => "-10s",
    }
}

fn mesh(vertices: usize, indices: usize) -> Mesh {
    let mut m = Mesh::default();
    m.vertices.reserve_exact(vertices);
    m.indices.reserve_exact(indices);
    m
}

/// A mesh whose buffers are reused from frame to frame.
#[derive(Default)]
pub struct Recycled(std::sync::Arc<Mesh>);

impl Recycled {
    pub fn begin(&mut self) -> &mut Mesh {
        let m = std::sync::Arc::make_mut(&mut self.0);
        m.clear();
        m
    }
    pub fn paint(&self, p: &Painter) {
        if !self.0.is_empty() {
            p.add(Shape::Mesh(self.0.clone()));
        }
    }
}

/// Append an anti-aliased polyline to a mesh.
pub fn stroke_into(m: &mut Mesh, n: usize, at: impl Fn(usize) -> Pos2, s: Stroke) {
    if n < 2 || s.color.a() == 0 {
        return;
    }
    let feather = 1.0;
    let (core, edge) = ((s.width - feather).max(0.0) / 2.0, (s.width + feather).max(feather) / 2.0);
    let color = if s.width < feather { s.color.gamma_multiply(s.width) } else { s.color };
    let base = m.vertices.len() as u32;
    let normal = |a: Pos2, b: Pos2| (b - a).normalized().rot90();
    for i in 0..n {
        let p = at(i);
        let before = if i > 0 { normal(at(i - 1), p) } else { Vec2::ZERO };
        let after = if i + 1 < n { normal(p, at(i + 1)) } else { Vec2::ZERO };
        let mut d = (before + after).normalized();
        if d == Vec2::ZERO {
            d = if after == Vec2::ZERO { before } else { after };
        }
        let side = if after == Vec2::ZERO { before } else { after };
        let d = d / d.dot(side).max(0.6);
        m.colored_vertex(p - d * edge, Color32::TRANSPARENT);
        m.colored_vertex(p - d * core, color);
        m.colored_vertex(p + d * core, color);
        m.colored_vertex(p + d * edge, Color32::TRANSPARENT);
        if i > 0 {
            let c = base + i as u32 * 4;
            for k in 0..3 {
                m.add_triangle(c - 4 + k, c - 3 + k, c + k);
                m.add_triangle(c - 3 + k, c + k, c + 1 + k);
            }
        }
    }
}

pub fn section(ui: &mut Ui, t: &Theme, text: &str) -> Response {
    ui.label(RichText::new(Label::uppercase(tr(text)).as_str()).font(sans(10.5)).color(t.muted).strong())
}

pub fn mono_label(ui: &mut Ui, text: impl Into<String>, px: f32, c: Color32) -> Response {
    ui.label(RichText::new(text).font(mono(px)).color(c))
}

pub fn muted(ui: &mut Ui, t: &Theme, text: impl Into<String>) -> Response {
    let text: String = text.into();
    ui.label(RichText::new(tr(&text)).color(t.muted))
}

pub fn ghost(ui: &mut Ui, t: &Theme, text: &str, on: bool) -> Response {
    let color = if on { t.accent } else { t.muted };
    ui.add(egui::Button::new(RichText::new(tr(text)).color(color).size(12.0)).frame(false))
}

pub fn pill(ui: &mut Ui, t: &Theme, text: &str, on: bool) -> Response {
    let (fill, fg, line) = if on { (alpha(t.accent, 0.18), t.accent, alpha(t.accent, 0.7)) } else { (t.control, t.text, t.line(1.5)) };
    let r = ui.add(egui::Button::new(RichText::new(tr(text)).color(fg).size(12.0)).fill(fill).stroke(stroke(1.0, line)).corner_radius(12));
    super::motion::feedback(ui, t, &r, 12);
    r
}

pub fn action(ui: &mut Ui, t: &Theme, text: &str, danger: bool, enabled: bool, width: f32) -> Response {
    let mut b = egui::Button::new(RichText::new(tr(text)).color(if danger { t.bad } else { t.text }));
    if danger {
        b = b.fill(alpha(t.bad, 0.16)).stroke(stroke(1.0, alpha(t.bad, 0.6)));
    }
    ui.add_enabled(enabled, b.min_size(Vec2::new(width, 28.0)))
}

/// Segmented control; returns the newly selected index.
pub fn segmented(ui: &mut Ui, t: &Theme, options: &[&str], current: usize) -> Option<usize> {
    let mut picked = None;
    egui::Frame::new()
        .fill(t.inset)
        .stroke(stroke(1.0, t.line(1.0)))
        .corner_radius(8)
        .inner_margin(2)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.spacing_mut().button_padding = Vec2::new(8.0, 3.0);
                for (i, o) in options.iter().enumerate() {
                    let on = i == current;
                    let b = egui::Button::new(RichText::new(tr(o)).size(12.0).color(if on { t.accent } else { t.text }))
                        .fill(if on { alpha(t.accent, 0.16) } else { Color32::TRANSPARENT })
                        .stroke(if on { stroke(1.0, alpha(t.accent, 0.6)) } else { Stroke::NONE })
                        .corner_radius(6);
                    let r = ui.add(b);
                    super::motion::feedback(ui, t, &r, 6);
                    if r.clicked() && !on {
                        picked = Some(i);
                    }
                }
            });
        });
    picked
}

pub fn toggle(ui: &mut Ui, t: &Theme, value: &mut bool, text: &str) -> Response {
    let galley = ui.painter().layout_no_wrap(tr(text).to_string(), sans(12.5), t.text);
    let size = Vec2::new(38.0 + galley.size().x, 22.0_f32.max(galley.size().y));
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *value = !*value;
        resp.mark_changed();
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, *value, tr(text)));
    let on = ui.ctx().animate_bool_with_time_and_easing(resp.id, *value, super::motion::PRESS, super::motion::enter);
    let track = Rect::from_min_size(Pos2::new(rect.left(), rect.center().y - 8.0), Vec2::new(30.0, 16.0));
    let p = ui.painter();
    p.rect_filled(track, 8, mix(t.control_hover, t.accent, on));
    let x = egui::lerp(track.left() + 8.0..=track.right() - 8.0, on);
    p.circle_filled(Pos2::new(x, track.center().y), 6.0, if *value { Color32::WHITE } else { t.muted });
    p.galley(Pos2::new(rect.left() + 38.0, rect.center().y - galley.size().y / 2.0), galley, t.text);
    super::motion::focus_ring(ui, t, &resp, track, 8);
    resp
}

/// Labelled slider with a monospace readout.
#[allow(clippy::too_many_arguments)]
pub fn param(
    ui: &mut Ui,
    t: &Theme,
    name: &str,
    value: &mut f64,
    range: (f64, f64),
    step: f64,
    fmt: &str,
    color: Color32,
) -> Response {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let w = ui.available_width();
        let readout = match fmt.strip_prefix(".2") {
            Some(unit) => format!("{:.2}{unit}", *value),
            None => format!("{:.0}{}", *value, tr(&fmt[2..])),
        };
        ui.spacing_mut().interact_size.y = 15.0;
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr(name)).size(12.0).color(t.muted));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| mono_label(ui, readout, 11.5, t.text));
        });
        let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(w, 16.0), Sense::click_and_drag());
        let (x0, x1) = (rect.left() + 7.0, rect.right() - 7.0);
        if let Some(pos) = resp.interact_pointer_pos() {
            let f = ((pos.x - x0) / (x1 - x0).max(1.0)).clamp(0.0, 1.0) as f64;
            let raw = range.0 + f * (range.1 - range.0);
            let v = (range.0 + ((raw - range.0) / step).round() * step).clamp(range.0, range.1);
            if (v - *value).abs() > 1e-9 {
                *value = v;
                resp.mark_changed();
            }
        }
        let f = ((*value - range.0) / (range.1 - range.0)).clamp(0.0, 1.0) as f32;
        let y = rect.center().y;
        let x = x0 + f * (x1 - x0);
        let p = ui.painter();
        p.rect_filled(Rect::from_min_max(Pos2::new(x0, y - 2.0), Pos2::new(x1, y + 2.0)), 2, t.control_hover);
        p.rect_filled(Rect::from_min_max(Pos2::new(x0, y - 2.0), Pos2::new(x, y + 2.0)), 2, color);
        p.circle_filled(Pos2::new(x, y), 6.0, if resp.hovered() || resp.dragged() { color } else { t.text });
        resp
    })
    .inner
}

pub fn dashed(p: &Painter, a: Pos2, b: Pos2, s: Stroke, dash: f32, gap: f32) {
    let d = b - a;
    let len = d.length();
    if len <= 0.0 || dash <= 0.0 {
        return;
    }
    let dir = d / len;
    let mut at = 0.0;
    while at < len {
        let end = (at + dash).min(len);
        p.line_segment([a + dir * at, a + dir * end], s);
        at += dash + gap;
    }
}

pub fn readout_box(p: &Painter, t: &Theme, bounds: Rect, x: f32, text: String) {
    let g = p.layout_no_wrap(text, mono(10.5), t.text);
    let size = g.size() + Vec2::new(14.0, 10.0);
    let bx = if x + 10.0 + size.x < bounds.right() { x + 10.0 } else { x - 10.0 - size.x };
    let r = Rect::from_min_size(Pos2::new(bx, bounds.top() + 6.0), size);
    p.rect(r, 4, alpha(t.card, 0.94), stroke(1.0, t.line(3.0)), StrokeKind::Inside);
    p.galley(r.min + Vec2::new(7.0, 5.0), g, t.text);
}

pub fn hgradient(p: &Painter, r: Rect, stops: &[(f32, Color32)]) {
    let mut m = mesh(stops.len() * 2, stops.len().saturating_sub(1) * 6);
    for (i, &(f, c)) in stops.iter().enumerate() {
        let x = r.left() + f * r.width();
        m.colored_vertex(Pos2::new(x, r.top()), c);
        m.colored_vertex(Pos2::new(x, r.bottom()), c);
        if i > 0 {
            let k = (i * 2) as u32;
            m.add_triangle(k - 2, k - 1, k);
            m.add_triangle(k - 1, k, k + 1);
        }
    }
    p.add(m);
}

pub fn vgradient(p: &Painter, r: Rect, top: Color32, bottom: Color32) {
    let mut m = mesh(4, 6);
    m.colored_vertex(r.left_top(), top);
    m.colored_vertex(r.right_top(), top);
    m.colored_vertex(r.left_bottom(), bottom);
    m.colored_vertex(r.right_bottom(), bottom);
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 2, 3);
    p.add(m);
}

pub fn arc(p: &Painter, c: Pos2, r: f32, a0: f32, a1: f32, s: Stroke) {
    let n = (((a1 - a0).abs() * r / 4.0) as usize).clamp(2, 96);
    let pts = (0..=n)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / n as f32;
            c + Vec2::new(a.cos(), -a.sin()) * r
        })
        .collect();
    p.add(Shape::line(pts, s));
}

pub fn pitch_fraction(hz: f64) -> f32 {
    let hz = hz.clamp(PITCH_MIN, PITCH_MAX);
    ((hz / PITCH_MIN).log2() / (PITCH_MAX / PITCH_MIN).log2()) as f32
}

pub fn brand_mark(ui: &mut Ui, t: &Theme) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, 8, t.accent);
    for (i, h) in [8.0, 16.0, 22.0, 13.0, 7.0].iter().enumerate() {
        let x = r.left() + 7.0 + i as f32 * 4.5;
        p.line_segment([Pos2::new(x, r.center().y - h / 2.0), Pos2::new(x, r.center().y + h / 2.0)], stroke(2.2, t.on_accent));
    }
}

pub fn status_pill(ui: &mut Ui, text: &str, c: Color32, pulse: Option<f32>) {
    let g = ui.painter().layout_no_wrap(Label::uppercase(tr(text)).as_str().into(), mono(11.0), c);
    let (r, _) = ui.allocate_exact_size(Vec2::new(g.size().x + 34.0, 26.0), Sense::hover());
    let p = ui.painter();
    p.rect(r, 13, alpha(c, 0.13), stroke(1.0, alpha(c, 0.5)), StrokeKind::Inside);
    let d = Pos2::new(r.left() + 13.0, r.center().y);
    if let Some(ph) = pulse {
        p.circle_filled(d, 7.0, alpha(c, 0.25 * (0.5 + 0.5 * ph.sin())));
    }
    p.circle_filled(d, 3.5, c);
    p.galley(Pos2::new(r.left() + 23.0, r.center().y - g.size().y / 2.0), g, c);
}

// ------------------------------------------------------------------ meters

pub struct LevelMeter {
    level: f32,
    target: f32,
    peak: f32,
    hold: f32,
}

impl Default for LevelMeter {
    fn default() -> Self {
        Self { level: -80.0, target: -80.0, peak: -80.0, hold: 0.0 }
    }
}

impl LevelMeter {
    pub fn set(&mut self, db: f64) {
        self.target = (db as f32).clamp(-80.0, 0.0);
    }
    pub fn reset(&mut self) {
        self.target = -80.0;
    }
    pub fn animate(&mut self, dt: f32) -> bool {
        let rate = if self.target > self.level { 22.0 } else { 7.0 };
        let mut moving = ease(&mut self.level, self.target, rate, dt);
        if self.level >= self.peak {
            self.peak = self.level;
            self.hold = 0.8;
        } else if self.hold > 0.0 {
            self.hold -= dt;
            moving = true;
        } else if self.peak > -80.0 {
            self.peak = self.level.max(self.peak - 30.0 * dt);
            moving = true;
        }
        moving
    }
    pub fn show(&self, ui: &mut Ui, t: &Theme, gate: f64) {
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::hover());
        let p = ui.painter();
        let bar = Rect::from_min_size(r.min + Vec2::new(0.0, 4.0), Vec2::new(r.width(), 12.0));
        let frac = |db: f32| ((db + 80.0) / 80.0).clamp(0.0, 1.0);
        p.rect_filled(bar, 6, t.inset);
        let fill = frac(self.level) * bar.width();
        let clip = p.with_clip_rect(Rect::from_min_size(bar.min, Vec2::new(fill, bar.height())));
        let a = if (self.level as f64) < gate { 0.4 } else { 1.0 };
        hgradient(&clip, bar, &[(0.0, alpha(t.accent2, a)), (0.55, alpha(t.accent, a)), (0.8, alpha(t.warn, a)), (1.0, alpha(t.bad, a))]);
        let mut x = bar.left() + 6.0;
        while x < bar.left() + fill {
            clip.line_segment([Pos2::new(x, bar.top()), Pos2::new(x, bar.bottom())], stroke(1.0, alpha(t.inset, 0.55)));
            x += 6.0;
        }
        if self.peak > -79.5 {
            let px = bar.left() + frac(self.peak) * bar.width();
            p.line_segment([Pos2::new(px, bar.top()), Pos2::new(px, bar.bottom())], stroke(2.5, t.text));
        }
        p.rect_stroke(bar, 6, stroke(1.0, t.line(1.5)), StrokeKind::Inside);
        let gx = bar.left() + frac(gate as f32) * bar.width();
        p.line_segment([Pos2::new(gx, r.top()), Pos2::new(gx, r.top() + 20.0)], stroke(1.5, t.text));
        for (i, s) in ["-80", "-60", "-40", "-20", "0"].iter().enumerate() {
            let x = r.left() + r.width() * i as f32 / 4.0;
            let anchor = match i {
                0 => Align2::LEFT_TOP,
                4 => Align2::RIGHT_TOP,
                _ => Align2::CENTER_TOP,
            };
            p.text(Pos2::new(x, r.top() + 21.0), anchor, s, mono(9.5), t.faint);
        }
    }
}

#[derive(Default)]
pub struct PitchGauge {
    needle: f32,
    vel: f32,
    target: f32,
    presence: f32,
    on: bool,
    inside: bool,
}

impl PitchGauge {
    pub fn set(&mut self, hz: f64, band: (f64, f64)) {
        self.on = hz > 0.0;
        if self.on {
            self.target = pitch_fraction(hz);
            if self.presence < 0.05 {
                self.needle = self.target;
                self.vel = 0.0;
            }
            self.inside = hz >= band.0 && hz <= band.1;
        }
    }
    pub fn animate(&mut self, dt: f32) -> bool {
        let a = ease(&mut self.presence, if self.on { 1.0 } else { 0.0 }, 10.0, dt);
        let steps = 4;
        let h = dt / steps as f32;
        for _ in 0..steps {
            let acc = 160.0 * (self.target - self.needle) - 20.0 * self.vel;
            self.vel += acc * h;
            self.needle += self.vel * h;
        }
        let moving = (self.target - self.needle).abs() > 1e-3 || self.vel.abs() > 1e-3;
        if !moving {
            self.needle = self.target;
            self.vel = 0.0;
        }
        a || moving
    }
    pub fn show(&self, ui: &mut Ui, t: &Theme, band: (f64, f64), tone: Option<f64>) {
        let h = ui.available_height().clamp(80.0, 104.0);
        let (r, _) = ui.allocate_exact_size(Vec2::new(150.0, h), Sense::hover());
        let p = ui.painter();
        let k = h / 104.0;
        let c = Pos2::new(r.center().x, r.top() + 56.0 * k);
        let rad = 44.0 * k;
        let ang = |f: f32| (210.0 - 240.0 * f) * PI / 180.0;
        let dir = |f: f32| Vec2::new(ang(f).cos(), -ang(f).sin());
        arc(p, c, rad, ang(0.0), ang(1.0), stroke(8.0, t.track()));
        arc(p, c, rad, ang(pitch_fraction(band.0)), ang(pitch_fraction(band.1)), stroke(8.0, alpha(t.good, 0.55)));
        for hz in [50.0, 100.0, 200.0, 300.0, 500.0] {
            let d = dir(pitch_fraction(hz));
            p.line_segment([c + d * (rad - 9.0), c + d * (rad - 13.0)], stroke(1.0, alpha(t.muted, 0.5)));
        }
        if let Some(hz) = tone {
            p.circle_filled(c + dir(pitch_fraction(hz)) * (rad + 7.0), 3.0, t.tone);
        }
        if self.presence > 0.01 {
            let col = if self.inside { t.good } else { t.bad };
            let f = self.needle.clamp(0.0, 1.0);
            arc(p, c, rad - 10.0, ang(0.0), ang(f.max(0.002)), stroke(2.5, alpha(col, 0.8 * self.presence)));
            let tip = c + dir(f) * (rad - 2.0);
            p.line_segment([c, tip], stroke(7.0, alpha(col, 0.15 * t.glow * self.presence)));
            p.line_segment([c, tip], stroke(2.5, alpha(col, self.presence)));
            p.circle_filled(tip, 4.0, alpha(col, self.presence));
        }
        p.circle(c, 6.0, t.control, stroke(1.0, t.line(2.0)));
        for (f, s) in [(0.0, "50"), (1.0, "500")] {
            p.text(c + dir(f) * rad + Vec2::new(0.0, 14.0), Align2::CENTER_CENTER, s, mono(9.0), t.faint);
        }
    }
}

#[derive(Default)]
pub struct ProgressRing {
    value: f32,
    target: f32,
}

impl ProgressRing {
    pub fn set(&mut self, pct: f64) {
        self.target = (pct as f32).clamp(0.0, 100.0);
    }
    pub fn animate(&mut self, dt: f32) -> bool {
        ease(&mut self.value, self.target, 6.0, dt)
    }
    pub fn show(&self, ui: &mut Ui, t: &Theme, size: f32, label: Option<&str>) {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
        let p = ui.painter();
        let c = r.center();
        let rad = size / 2.0 - 8.0;
        p.circle_stroke(c, rad, stroke(8.0, t.track()));
        let col = if self.target >= 70.0 { t.good } else if self.target >= 40.0 { t.warn } else { t.bad };
        let f = self.value / 100.0;
        if f > 0.002 {
            let a0 = PI / 2.0;
            arc(p, c, rad, a0, a0 - TAU * f, stroke(8.0, col));
        }
        p.text(c - Vec2::new(0.0, 5.0), Align2::CENTER_CENTER, label.unwrap_or("—"), mono(14.0), if label.is_some() { col } else { t.muted });
        p.text(c + Vec2::new(0.0, 12.0), Align2::CENTER_CENTER, tr("TARGET"), sans(9.0), t.muted);
    }
}

/// A marker that eases along a strip and fades out when absent.
#[derive(Default)]
pub struct Marker {
    pos: f32,
    target: f32,
    presence: f32,
    on: bool,
}

impl Marker {
    pub fn set(&mut self, v: Option<f32>) {
        self.on = v.is_some();
        if let Some(v) = v {
            self.target = v;
        }
    }
    pub fn animate(&mut self, dt: f32, rate: f32) -> bool {
        let a = ease(&mut self.pos, self.target, rate, dt);
        let b = ease(&mut self.presence, if self.on { 1.0 } else { 0.0 }, 10.0, dt);
        a || b
    }
}

pub fn cents_meter(ui: &mut Ui, t: &Theme, m: &Marker) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 14.0), Sense::hover());
    let p = ui.painter();
    let cy = r.center().y;
    p.rect_filled(Rect::from_center_size(r.center(), Vec2::new(r.width(), 4.0)), 2, t.control_hover);
    p.line_segment([Pos2::new(r.center().x, r.top() + 1.0), Pos2::new(r.center().x, r.bottom() - 1.0)], stroke(1.0, alpha(t.muted, 0.7)));
    if m.presence > 0.01 {
        let c = m.pos.clamp(-50.0, 50.0);
        let x = r.center().x + c / 50.0 * (r.width() / 2.0 - 6.0);
        let col = if c.abs() <= 10.0 { t.good } else { t.warn };
        p.circle_filled(Pos2::new(x, cy), 6.5, alpha(col, 0.25 * m.presence));
        p.circle_filled(Pos2::new(x, cy), 3.5, alpha(col, m.presence));
    }
}

pub fn brightness_pos(hz: f64) -> Option<f32> {
    (hz > 0.0).then(|| ((hz / 200.0).log2() / (2500.0f64 / 200.0).log2()).clamp(0.0, 1.0) as f32)
}

pub fn brightness_meter(ui: &mut Ui, t: &Theme, m: &Marker, width: f32) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(width, 16.0), Sense::hover());
    let p = ui.painter();
    let a = 0.35 + 0.65 * m.presence;
    let bar = Rect::from_center_size(r.center(), Vec2::new(r.width(), 6.0));
    hgradient(p, bar, &[(0.0, alpha(t.spectrum_a, a)), (0.5, alpha(t.spectrum_b, a)), (1.0, alpha(t.spectrum_c, a))]);
    if m.presence > 0.01 {
        let x = r.left() + 7.0 + m.pos * (r.width() - 14.0);
        p.circle(Pos2::new(x, r.center().y), 6.0, alpha(t.text, m.presence), stroke(2.0, alpha(t.card, m.presence)));
    }
}

pub const HIST_BARS: usize = 40;

pub fn histogram_bars(stats: &SessionStats) -> [u64; HIST_BARS] {
    let mut bars = [0; HIST_BARS];
    for i in 0..HISTOGRAM_BINS {
        let c = stats.bins()[i];
        if c > 0 {
            let mid = SessionStats::edge(i) + 0.5;
            bars[((pitch_fraction(mid) * HIST_BARS as f32) as usize).min(HIST_BARS - 1)] += c;
        }
    }
    bars
}

pub fn histogram(ui: &mut Ui, t: &Theme, bars: &[u64; HIST_BARS], median: f64, band: (f64, f64), height: f32) {
    let (outer, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let r = Rect::from_min_max(outer.min, Pos2::new(outer.right(), outer.bottom() - 14.0));
    let p = ui.painter();
    let x_of = |hz: f64| r.left() + pitch_fraction(hz) * r.width();
    p.rect_filled(r, 6, t.inset);
    let (x0, x1) = (x_of(band.0), x_of(band.1));
    p.rect_filled(Rect::from_min_max(Pos2::new(x0, r.top()), Pos2::new(x1.max(x0 + 1.0), r.bottom())), 0, alpha(t.good, 0.16));
    for x in [x0, x1] {
        p.line_segment([Pos2::new(x, r.top()), Pos2::new(x, r.bottom())], stroke(1.0, alpha(t.good, 0.5)));
    }
    let peak = bars.iter().copied().max().unwrap_or(0);
    if peak > 0 {
        let w = r.width() / HIST_BARS as f32;
        let n = bars.iter().filter(|&&c| c > 0).count();
        let mut m = mesh(n * 4, n * 6);
        for (i, &c) in bars.iter().enumerate() {
            if c == 0 {
                continue;
            }
            let mid = PITCH_MIN * (PITCH_MAX / PITCH_MIN).powf((i as f64 + 0.5) / HIST_BARS as f64);
            let h = ((r.height() - 6.0) * c as f32 / peak as f32).max(1.5);
            let left = r.left() + i as f32 * w;
            let col = if mid >= band.0 && mid <= band.1 { t.good } else { t.accent2 };
            m.add_colored_rect(Rect::from_min_max(Pos2::new(left, r.bottom() - h), Pos2::new(left + (w - 0.5).max(1.0), r.bottom())), alpha(col, 0.85));
        }
        p.add(m);
        if median > 0.0 {
            let mx = x_of(median);
            p.line_segment([Pos2::new(mx, r.top()), Pos2::new(mx, r.bottom())], stroke(1.5, t.text));
            let mut m = mesh(3, 3);
            m.colored_vertex(Pos2::new(mx - 4.0, r.top()), t.text);
            m.colored_vertex(Pos2::new(mx + 4.0, r.top()), t.text);
            m.colored_vertex(Pos2::new(mx, r.top() + 6.0), t.text);
            m.add_triangle(0, 1, 2);
            p.add(m);
        }
    } else {
        p.text(r.center(), Align2::CENTER_CENTER, tr("No voiced audio yet"), sans(11.0), t.faint);
    }
    for (hz, name) in [(50.0, "50"), (100.0, "100"), (200.0, "200"), (300.0, "300"), (500.0, "500")] {
        let x = x_of(hz).clamp(outer.left() + 10.0, outer.right() - 10.0);
        p.text(Pos2::new(x, r.bottom() + 2.0), Align2::CENTER_TOP, name, mono(9.0), t.faint);
    }
}
