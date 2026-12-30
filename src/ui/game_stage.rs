//! Pictures, video and the stage drawn during the clip game.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};

use eframe::egui::{self, Align2, Color32, Painter, Pos2, Rect, Shape, StrokeKind, TextureHandle, TextureOptions, Vec2};

use super::motion::{self, Seq};
use super::widgets::*;
use crate::clips::{Features, HOP};
use crate::game::{Game, Mode, Phase, Session, REVEAL_STEP};
use crate::media::{self, Picture, Video, VIDEO_SIZE};
use crate::packs::{Kind, Pack};
use crate::themes::{alpha, mix, Theme};

/// Colors of the stage itself, which stays dark in every theme.
pub mod tone {
    use crate::themes::hex;
    use eframe::egui::Color32;
    pub const YES: Color32 = hex(0x157A45);
    pub const NO: Color32 = hex(0xB3261E);
    pub const DESK: Color32 = hex(0x0F1B52);
    pub const GOLD: Color32 = hex(0xFFC531);
    pub const TANGERINE: Color32 = hex(0xF26B1D);
    pub const CHERRY: Color32 = hex(0xD7263D);
    pub const CREAM: Color32 = hex(0xFFF4DC);
    pub const INK: Color32 = hex(0x0F1B52);
    pub const SOFT: Color32 = hex(0xC3CEF5);
    pub const SCREEN: Color32 = hex(0x0B143D);
    pub const HOST: Color32 = hex(0xFFC531);
    pub const CAST: [Color32; 5] = [hex(0xF26B1D), hex(0xFF8FB1), hex(0x3CC6A0), hex(0x8FD3F4), hex(0xC3A6FF)];
}

thread_local!(static FONTS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

fn family(name: &str, px: f32) -> egui::FontId {
    if FONTS.get() { egui::FontId::new(px, egui::FontFamily::Name(name.into())) } else { sans(px) }
}
/// Show lettering for titles and scores.
pub fn display(px: f32) -> egui::FontId {
    family("show", px)
}
pub fn text_font(px: f32) -> egui::FontId {
    family("body", px)
}
pub fn bold(px: f32) -> egui::FontId {
    family("bold", px)
}

pub fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

fn luminance(c: Color32) -> f32 {
    let f = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
}

/// WCAG contrast ratio between two opaque colors.
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Black or white, whichever reads better on `bg`.
pub fn ink_on(bg: Color32) -> Color32 {
    if contrast(Color32::WHITE, bg) >= contrast(Color32::BLACK, bg) { Color32::WHITE } else { Color32::BLACK }
}

/// `c`, nudged toward readable ink until it reaches 4.5:1 on `bg`.
pub fn legible(c: Color32, bg: Color32) -> Color32 {
    let ink = ink_on(bg);
    (0..=10).map(|k| mix(c, ink, k as f32 / 10.0)).find(|&m| contrast(m, bg) >= 4.5).unwrap_or(ink)
}

pub fn tick_mark(p: &Painter, c: Pos2, s: f32, col: Color32) {
    let w = stroke((s * 0.28).max(1.5), col);
    p.add(Shape::line(vec![c + Vec2::new(-0.5, 0.0) * s, c + Vec2::new(-0.15, 0.38) * s, c + Vec2::new(0.55, -0.4) * s], w));
}

pub fn cross_mark(p: &Painter, c: Pos2, s: f32, col: Color32) {
    let w = stroke((s * 0.28).max(1.5), col);
    let d = s * 0.4;
    p.line_segment([c + Vec2::new(-d, -d), c + Vec2::new(d, d)], w);
    p.line_segment([c + Vec2::new(-d, d), c + Vec2::new(d, -d)], w);
}

fn texture(ctx: &egui::Context, name: &str, p: &Picture) -> TextureHandle {
    ctx.load_texture(name, egui::ColorImage::from_rgba_unmultiplied([p.width, p.height], &p.rgba), TextureOptions::LINEAR)
}

struct Screen {
    video: Option<Video>,
    tex: Option<TextureHandle>,
    key: (PathBuf, f64, bool),
    since: f64,
    used: bool,
}

/// Textures and video streams used by the game screens.
pub struct Assets {
    images: HashMap<String, Option<TextureHandle>>,
    tx: Sender<(String, Option<Picture>)>,
    rx: Receiver<(String, Option<Picture>)>,
    pending: usize,
    screens: HashMap<&'static str, Screen>,
    calm: bool,
    /// The 3D view being rendered, and the last one finished for each model.
    rendering: Option<String>,
    models: HashMap<PathBuf, TextureHandle>,
}

impl Default for Assets {
    fn default() -> Self {
        let (tx, rx) = channel();
        Self { images: HashMap::new(), tx, rx, pending: 0, screens: HashMap::new(), calm: false, rendering: None, models: HashMap::new() }
    }
}

impl Assets {
    pub fn clear(&mut self) {
        self.screens.clear();
        if self.pending == 0 {
            self.images.clear();
            self.models.clear();
        }
    }

    pub fn begin(&mut self, ctx: &egui::Context, calm: bool) {
        self.calm = calm;
        if !FONTS.get() {
            FONTS.set(ctx.fonts(|f| f.families().contains(&egui::FontFamily::Name("show".into()))));
        }
        while let Ok((k, p)) = self.rx.try_recv() {
            self.pending = self.pending.saturating_sub(1);
            if self.rendering.as_ref() == Some(&k) {
                self.rendering = None;
            }
            let t = p.map(|p| texture(ctx, &k, &p));
            self.images.insert(k, t);
        }
        for s in self.screens.values_mut() {
            s.used = false;
        }
    }

    /// Stop videos that were not drawn. Returns true while anything is loading or playing.
    pub fn end(&mut self) -> bool {
        self.screens.retain(|_, s| s.used);
        self.pending > 0 || self.screens.values().any(|s| s.video.as_ref().is_some_and(|v| !v.ended))
    }

    fn get(&mut self, key: String, make: impl FnOnce() -> Option<Picture> + Send + 'static) -> Option<TextureHandle> {
        if let Some(t) = self.images.get(&key) {
            return t.clone();
        }
        if self.pending > 6 {
            return None;
        }
        if self.images.len() > 300 && self.pending == 0 {
            self.images.clear();
        }
        self.images.insert(key.clone(), None);
        self.pending += 1;
        let tx = self.tx.clone();
        let _ = std::thread::Builder::new().name("picture".into()).spawn(move || {
            let p = std::panic::catch_unwind(std::panic::AssertUnwindSafe(make)).ok().flatten();
            let _ = tx.send((key, p));
        });
        None
    }

    pub fn image(&mut self, path: Option<PathBuf>, max: u32) -> Option<TextureHandle> {
        let path = path?;
        self.get(format!("{max}:{}", path.display()), move || media::load_picture(&path, max))
    }

    pub fn model(&mut self, p: &Pack) -> Option<TextureHandle> {
        let path = p.file("model")?;
        let (turn, zoom, light) = (p.num("model_turn") as f32, p.num("model_zoom") as f32, p.flag("lighting"));
        let key = format!("3d:{turn}:{zoom}:{light}:{}", path.display());
        // Render one view at a time and keep the last one up meanwhile.
        if self.rendering.is_some() && !self.images.contains_key(&key) {
            return self.models.get(&path).cloned();
        }
        if !self.images.contains_key(&key) {
            self.images.retain(|k, _| !k.starts_with("3d:") || self.models.len() > 1);
            self.rendering = Some(key.clone());
        }
        let file = path.clone();
        let got = self.get(key.clone(), move || media::render_model(&file, 960, 540, turn, zoom, light));
        if !self.images.contains_key(&key) {
            self.rendering = None;
        }
        match got {
            Some(t) => {
                self.models.insert(path, t.clone());
                Some(t)
            }
            None if self.rendering.is_some() => self.models.get(&path).cloned(),
            None => None,
        }
    }

    /// A frame of `path` at `at` seconds.
    pub fn video(&mut self, ctx: &egui::Context, slot: &'static str, path: &Path, at: f64, playing: bool, looping: bool) -> Option<TextureHandle> {
        let fresh = match self.screens.get(slot) {
            None => true,
            Some(s) if s.key.0 != path => true,
            Some(s) => match &s.video {
                // A still frame was kept; start moving again from here.
                None if s.tex.is_some() => playing || (s.key.1 - at).abs() > 0.05,
                None => false,
                Some(_) if looping => false,
                Some(v) if playing && v.ended => at < s.since || at < s.key.1 - 0.3,
                Some(v) if playing => v.needs_seek(at) && !(s.since > at - 1.0 && s.since <= at),
                Some(_) => (s.since - at).abs() > 0.05 && (s.key.2 || (s.key.1 - at).abs() > 0.05),
            },
        };
        if fresh {
            let old = self.screens.remove(slot).filter(|s| s.key.0 == path).and_then(|s| s.tex);
            let video = Video::open(path, if looping { 0.0 } else { at }, looping);
            self.screens.insert(slot, Screen { video, tex: old, key: (path.to_path_buf(), at, playing), since: at, used: true });
        }
        let s = self.screens.get_mut(slot)?;
        s.used = true;
        s.key.1 = at;
        s.key.2 = playing;
        if let Some(v) = &mut s.video {
            // Looping backgrounds start from their first frame whenever they appear.
            let el = if looping { at - s.since } else if playing { at - v.start } else { 0.0 };
            if let Some(f) = v.frame(el) {
                let img = egui::ColorImage::from_rgba_unmultiplied([VIDEO_SIZE.0, VIDEO_SIZE.1], &f);
                match &mut s.tex {
                    Some(t) => t.set(img, TextureOptions::LINEAR),
                    None => s.tex = Some(ctx.load_texture(slot, img, TextureOptions::LINEAR)),
                }
                if !playing && !looping {
                    s.video = None;
                    s.since = at;
                }
            }
        }
        s.tex.clone()
    }

    pub fn backdrop(&mut self, ctx: &egui::Context, slot: &'static str, path: Option<PathBuf>, now: f64) -> Option<TextureHandle> {
        let path = path?;
        if crate::clips::is_video(&path) {
            if self.calm {
                self.video(ctx, slot, &path, 0.0, false, false)
            } else {
                self.video(ctx, slot, &path, now, true, true)
            }
        } else {
            self.image(Some(path), 1600)
        }
    }
}

const UV: Rect = Rect { min: Pos2::ZERO, max: Pos2::new(1.0, 1.0) };

pub fn fit(tex: &TextureHandle, r: Rect) -> Rect {
    let s = tex.size_vec2();
    let k = (r.width() / s.x).min(r.height() / s.y);
    Rect::from_center_size(r.center(), s * k)
}

pub fn contain(p: &Painter, tex: &TextureHandle, r: Rect) {
    p.image(tex.id(), fit(tex, r), UV, Color32::WHITE);
}

pub fn cover(p: &Painter, tex: &TextureHandle, r: Rect) {
    let s = tex.size_vec2();
    let k = (r.width() / s.x).max(r.height() / s.y);
    let vis = r.size() / (s * k);
    p.image(tex.id(), r, Rect::from_center_size(Pos2::new(0.5, 0.5), vis), Color32::WHITE);
}

/// A friendly stand-in character for packs without pictures.
pub fn figure(p: &Painter, r: Rect, color: Color32, seed: usize, mood: f32, bounce: f32) {
    let u = (r.height() / 2.2).min(r.width());
    let base = r.center_bottom() - Vec2::new(0.0, bounce * u * 0.08);
    let body = Rect::from_center_size(base - Vec2::new(0.0, u * 0.5), Vec2::new(u * 0.9, u));
    p.rect_filled(body, (u * 0.35) as u8, mix(color, Color32::BLACK, 0.18));
    p.rect_filled(Rect::from_min_size(body.min, Vec2::new(body.width() * 0.86, body.height())), (u * 0.35) as u8, color);
    let head = base - Vec2::new(0.0, u * 1.35);
    let skin = mix(color, Color32::from_rgb(255, 236, 214), 0.55);
    match seed % 4 {
        0 => {
            p.circle_filled(head + Vec2::new(-u * 0.3, -u * 0.32), u * 0.15, color);
            p.circle_filled(head + Vec2::new(u * 0.3, -u * 0.32), u * 0.15, color);
        }
        1 => {
            p.line_segment([head, head - Vec2::new(0.0, u * 0.65)], stroke(u * 0.05, color));
            p.circle_filled(head - Vec2::new(0.0, u * 0.68), u * 0.1, tone::GOLD);
        }
        2 => {
            for s in [-1.0, 1.0] {
                let a = head + Vec2::new(s * u * 0.1, -u * 0.35);
                let b = head + Vec2::new(s * u * 0.42, -u * 0.15);
                let c = head + Vec2::new(s * u * 0.38, -u * 0.62);
                p.add(Shape::convex_polygon(vec![a, b, c], color, egui::Stroke::NONE));
            }
        }
        _ => {
            p.rect_filled(Rect::from_center_size(head - Vec2::new(0.0, u * 0.5), Vec2::new(u * 0.5, u * 0.3)), 3, mix(color, Color32::BLACK, 0.4));
            p.rect_filled(Rect::from_center_size(head - Vec2::new(0.0, u * 0.36), Vec2::new(u * 0.85, u * 0.08)), 2, mix(color, Color32::BLACK, 0.4));
        }
    }
    p.circle_filled(head, u * 0.42, skin);
    let ink = tone::INK;
    for s in [-1.0, 1.0] {
        p.circle_filled(head + Vec2::new(s * u * 0.15, -u * 0.05), u * 0.055, ink);
    }
    let m = head + Vec2::new(0.0, u * 0.17);
    let pts: Vec<Pos2> = (0..=8).map(|i| {
        let x = i as f32 / 4.0 - 1.0;
        m + Vec2::new(x * u * 0.16, (1.0 - x * x) * mood * u * 0.09)
    }).collect();
    p.add(Shape::line(pts, stroke((u * 0.045).max(1.0), ink)));
}


#[allow(clippy::too_many_arguments)]
fn actor(p: &Painter, a: &mut Assets, img: Option<PathBuf>, r: Rect, scale: f32, lift: f32, color: Color32, seed: usize, mood: f32, bounce: f32) {
    let h = r.height() * scale;
    let foot = r.center_bottom() - Vec2::new(0.0, lift * r.height());
    match a.image(img, 800) {
        Some(t) => {
            let s = t.size_vec2();
            let k = (h / s.y).min(r.width() * 1.6 * scale / s.x);
            let size = s * k;
            let rect = Rect::from_min_size(foot - Vec2::new(size.x / 2.0, size.y + bounce * h * 0.03), size);
            p.image(t.id(), rect, UV, Color32::WHITE);
        }
        None => figure(p, Rect::from_min_size(foot - Vec2::new(r.width() * scale / 2.0, h), Vec2::new(r.width() * scale, h)), color, seed, mood, bounce),
    }
}

pub fn backdrop(p: &Painter, a: &mut Assets, ctx: &egui::Context, stage: &Pack, r: Rect, now: f64) {
    let (c1, c2) = (rgb(stage.color("color")), rgb(stage.color("color2")));
    p.rect_filled(r, 0, c1);
    let floor = Rect::from_min_max(Pos2::new(r.left(), r.top() + r.height() * 0.72), r.max);
    let bg = a.backdrop(ctx, "stage", stage.file("backdrop"), now);
    let model = a.model(stage);
    if bg.is_none() && model.is_none() && stage.flag("lighting") {
        // Three stripes sweep across the set wall, as on an old game show.
        let band = (r.height() * 0.04).clamp(6.0, 20.0);
        let bend = r.left() + r.width() * 0.3;
        let low = floor.top() - band * 3.0;
        for (k, c) in [tone::GOLD, tone::TANGERINE, tone::CHERRY].into_iter().enumerate() {
            let y = low + band * k as f32;
            let rise = (r.height() * 0.28).min(r.width() * 0.25);
            let x0 = bend + band * k as f32 * 0.6;
            let x1 = x0 + rise;
            let quad = |a: Pos2, b: Pos2| Shape::convex_polygon(vec![a, b, b + Vec2::new(0.0, band + 0.5), a + Vec2::new(0.0, band + 0.5)], c, egui::Stroke::NONE);
            p.add(quad(Pos2::new(r.left(), y - rise), Pos2::new(x0, y - rise)));
            p.add(quad(Pos2::new(x0, y - rise), Pos2::new(x1, y)));
            p.add(quad(Pos2::new(x1, y), Pos2::new(r.right(), y)));
        }
    }
    p.rect_filled(floor, 0, c2);
    for t in [bg, model].into_iter().flatten() {
        cover(p, &t, r);
    }
}

/// The contestants and host who will appear in the next show.
pub fn lineup(g: &Game, a: &mut Assets, p: &Painter, r: Rect) {
    let seats = (g.opts.players as usize).clamp(1, crate::packs::MAX_PLAYERS);
    let judges = g.chosen(Kind::Judges);
    let mut cast: Vec<(Option<PathBuf>, Color32, usize)> = (0..seats).map(|i| g.seat_pack(i)).enumerate().map(|(i, k)| (k.file("image"), rgb(k.color("color")), i)).collect();
    for (i, j) in judges.judges.iter().enumerate().take(4usize.saturating_sub(seats)) {
        cast.push((judges.path(j.props.text("image")), tone::CAST[i], i + 1));
    }
    cast.push((g.chosen(Kind::Host).file("image"), tone::HOST, 3));
    let w = r.width() / cast.len() as f32;
    let last = cast.len() - 1;
    for (i, (img, c, seed)) in cast.into_iter().enumerate() {
        let drop = if i == last { 0.0 } else { r.height() * 0.18 };
        let spot = Rect::from_min_size(r.min + Vec2::new(w * i as f32, drop), Vec2::new(w, r.height() - drop));
        actor(p, a, img, spot.shrink2(Vec2::new(w * 0.1, 0.0)), 1.0, 0.0, c, seed, 0.8, 0.0);
    }
}

fn caption(p: &Painter, r: Rect, text: &str, size: f32, color: Color32) {
    if text.is_empty() {
        return;
    }
    let g = p.layout(text.to_string(), text_font(size), color, (r.width() - 32.0).max(60.0));
    let bx = Rect::from_center_size(Pos2::new(r.center().x, r.bottom() - g.size().y / 2.0 - 16.0), g.size() + Vec2::new(24.0, 12.0));
    p.rect_filled(bx, 10, alpha(Color32::BLACK, 0.78));
    p.galley(bx.min + Vec2::new(12.0, 6.0), g, color);
}

/// Speech bubble whose bottom edge sits at `foot`, growing out of the speaker below it.
fn bubble(p: &Painter, foot: Pos2, bounds: Rect, width: f32, text: &str, seq: Seq, tail: bool) {
    if text.is_empty() {
        return;
    }
    let g = p.layout(text.to_string(), text_font(14.0), tone::INK, width);
    let size = g.size() + Vec2::new(24.0, 16.0);
    let left = (foot.x - size.x / 2.0).min(bounds.right() - size.x - 8.0).max(bounds.left() + 8.0);
    let top = (foot.y - size.y - 10.0).max(bounds.top() + 8.0);
    let bx = Rect::from_min_size(Pos2::new(left, top + 8.0 * (1.0 - seq.travel(0.0, motion::POP, motion::enter))), size);
    let mut p = p.clone();
    p.multiply_opacity(seq.fade(0.0, motion::POP));
    p.rect_filled(bx.translate(Vec2::new(0.0, 4.0)), 14, alpha(tone::SCREEN, 0.5));
    p.rect_filled(bx, 14, tone::CREAM);
    if tail {
        let x = foot.x.clamp(bx.left() + 18.0, (bx.right() - 18.0).max(bx.left() + 18.0));
        p.add(Shape::convex_polygon(vec![Pos2::new(x - 8.0, bx.bottom() - 1.0), Pos2::new(x + 8.0, bx.bottom() - 1.0), Pos2::new(x, bx.bottom() + 10.0)], tone::CREAM, egui::Stroke::NONE));
    }
    p.galley(bx.min + Vec2::new(12.0, 8.0), g, tone::INK);
}

fn star(p: &Painter, o: Pos2, size: f32, col: Color32) {
    let mut m = egui::Mesh::default();
    m.colored_vertex(o, col);
    for k in 0..10u32 {
        let ang = -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::PI / 5.0;
        m.colored_vertex(o + Vec2::angled(ang) * if k % 2 == 0 { size } else { size * 0.45 }, col);
        m.add_triangle(0, 1 + k, 1 + (k + 1) % 10);
    }
    p.add(m);
}

fn stars(p: &Painter, c: Pos2, size: f32, n: u32, seq: Seq, delay: f32) {
    for i in 0..5 {
        let o = c + Vec2::new((i as f32 - 2.0) * size * 2.3, 0.0);
        star(p, o, size, alpha(Color32::WHITE, 0.2));
        let at = delay + i as f32 * motion::STAGGER;
        if i < n && (seq.calm || seq.t >= at) {
            star(p, o, size * (0.4 + 0.6 * seq.travel(at, 0.3, motion::spring)), tone::GOLD);
        }
    }
}

fn confetti(p: &Painter, r: Rect, seq: Seq) {
    if seq.calm || seq.t >= motion::CELEBRATE {
        return;
    }
    let fade = 1.0 - motion::step(seq.t, motion::CELEBRATE - 0.6, 0.6);
    for i in 0..60 {
        let rnd = |k: f32| ((i as f32 * 12.9898 + k * 78.233).sin() * 43758.547).fract().abs();
        let t = seq.t - rnd(1.0) * 0.4;
        if t < 0.0 {
            continue;
        }
        let x = r.left() + rnd(2.0) * r.width() + (t * 4.0 + i as f32).sin() * 14.0;
        let y = r.top() - 10.0 + t * r.height() * (0.35 + rnd(3.0) * 0.3);
        let d = Vec2::angled(t * 6.0 + i as f32) * 5.0;
        let c = Pos2::new(x, y);
        p.line_segment([c - d, c + d], stroke(5.0, alpha(tone::CAST[i % 5], fade)));
    }
}

/// How long after a phase begins its motion keeps running.
pub fn settling(s: &Session) -> f64 {
    match s.phase {
        Phase::Finished => motion::CELEBRATE as f64,
        Phase::Result => REVEAL_STEP * (s.votes.len() + 1) as f64 + 1.2,
        _ => 1.0,
    }
}

/// Draw the scene for the current moment of a session.
pub fn draw(g: &Game, s: &Session, a: &mut Assets, ctx: &egui::Context, p: &Painter, r: Rect, live: bool) {
    let p = &p.with_clip_rect(r.intersect(p.clip_rect()));
    let now = g.now();
    let seq = if live { Seq { t: s.age(now) as f32, calm: g.opts.reduce_motion } } else { Seq::DONE };
    let stage = g.chosen(Kind::Stage);
    let judges = g.chosen(Kind::Judges);
    let host = g.chosen(Kind::Host);

    let video = g.video_at().and_then(|(path, at, playing)| a.video(ctx, "main", &path, at, playing, false));
    let clip = s.current().and_then(|id| g.clip(id));

    if s.is_dub() {
        p.rect_filled(r, 0, Color32::BLACK);
        let audience = s.cinema;
        let view = if audience { Rect::from_min_max(r.min, Pos2::new(r.right(), r.bottom() - r.height() * 0.22)) } else { r };
        let whole = s.mode == Mode::Freestyle || matches!(s.phase, Phase::Watching | Phase::Finished);
        let at = g.position();
        let line = if whole {
            s.queue.first().and_then(|q| g.packs.get(q.0)).and_then(|pk| {
                let sc = s.scene.as_ref()?;
                pk.clips.iter().enumerate().filter(|(_, c)| s.mode != Mode::Freestyle || crate::game::in_cast(c, &s.cast)).find_map(|(i, c)| {
                    let len = sc.lines.get(i).and_then(|l| l.as_ref()).map_or(3.0, |l| l.len() as f64 / crate::clips::CLIP_RATE as f64);
                    c.times.iter().find(|&&t0| at >= t0 - 1.0 && at < t0 + len).map(|&t0| (pk, c, at >= t0))
                })
            })
        } else {
            clip.map(|(pk, c)| (pk, c, true))
        };
        match &video {
            Some(v) => contain(p, v, view),
            None => {
                backdrop(p, a, ctx, &stage, view, now);
                if let Some(img) = line.and_then(|(pk, c, _)| a.image(pk.clip_image(c), 800)) {
                    contain(p, &img, view.shrink(32.0));
                } else if line.is_none() {
                    p.text(view.center(), Align2::CENTER_CENTER, crate::packs::format_time(at), bold(28.0), tone::SOFT);
                }
                if !media::has_ffmpeg() && s.scene.as_ref().is_some_and(|sc| sc.video.is_some()) {
                    p.text(view.left_top() + Vec2::splat(12.0), Align2::LEFT_TOP, tr("Install FFmpeg to see video."), text_font(13.0), Color32::WHITE);
                }
            }
        }
        if g.opts.dub_guide && !audience && s.phase != Phase::Finished {
            if let Some((pk, c, on)) = line {
                let text = if c.caption.is_empty() { c.title() } else { &c.caption };
                let text = if c.character.is_empty() { text.to_string() } else { format!("{}: {text}", c.character) };
                caption(p, view, &text, 18.0, if on { Color32::WHITE } else { tone::SOFT });
                if whole {
                    if let Some(img) = a.image(pk.clip_image(c), 128) {
                        contain(p, &img, Rect::from_min_size(view.left_bottom() + Vec2::new(12.0, -76.0), Vec2::splat(64.0)));
                    }
                }
            }
        }
        if audience {
            let row = Rect::from_min_max(Pos2::new(r.left(), view.bottom()), r.max);
            p.rect_filled(row, 0, tone::INK);
            let mut crowd: Vec<Option<PathBuf>> = g.packs.iter().filter(|k| k.kind == Kind::Player).map(|k| k.file("image")).collect();
            crowd.extend(judges.judges.iter().map(|j| judges.path(j.props.text("image"))));
            crowd.truncate(10);
            let w = row.width() / crowd.len().max(1) as f32;
            for (i, img) in crowd.into_iter().enumerate() {
                let seat = Rect::from_min_size(row.min + Vec2::new(w * i as f32, 4.0), Vec2::new(w, row.height() + 20.0));
                actor(p, a, img, seat.shrink2(Vec2::new(w * 0.2, 0.0)), 1.0, 0.0, tone::CAST[i % 5], i, 1.0, seq.hop(i as f32 * motion::STAGGER));
            }
        }
        countdown(g, seq, p, r, rgb(stage.color("record")));
        return;
    }

    backdrop(p, a, ctx, &stage, r, now);
    let show = s.mode == Mode::Show;
    let floor = r.top() + r.height() * 0.86;
    let done_at = if show { (REVEAL_STEP * s.votes.len() as f64) as f32 } else { 0.0 };
    let settled = !show || s.revealed == s.votes.len();

    if show && s.phase == Phase::Finished && s.rating == 5 {
        confetti(p, r, seq);
    }
    let screen = if show {
        let h = (r.height() * 0.52).min((r.height() - r.width() * 0.3).max(r.height() * 0.45));
        Rect::from_min_max(Pos2::new(r.left() + r.width() * 0.24, r.top() + 16.0), Pos2::new(r.right() - r.width() * 0.24, r.top() + 16.0 + h))
    } else {
        r.shrink(16.0)
    };
    let edge = if s.phase == Phase::Recording { rgb(stage.color("record")) } else { tone::CREAM };
    p.rect(screen, 16, tone::SCREEN, stroke(if show { 6.0 } else { 3.0 }, edge), StrokeKind::Outside);
    let inner = screen.shrink(8.0);
    if matches!(s.phase, Phase::Result | Phase::Finished) {
        if let Some(bg) = a.backdrop(ctx, "score", stage.file("screen"), now) {
            cover(p, &bg, inner);
        }
    }
    let mut sp = p.clone();
    if matches!(s.phase, Phase::Intro | Phase::Finished | Phase::Choosing | Phase::Voting) {
        sp.multiply_opacity(seq.fade(0.0, motion::POP));
    }
    let sp = &sp;
    match s.phase {
        Phase::Loading => {
            sp.text(inner.center(), Align2::CENTER_CENTER, tr("Loading…"), text_font(18.0), Color32::WHITE);
        }
        Phase::Intro => {
            let k = 0.9 + 0.1 * seq.travel(0.0, motion::REVEAL, motion::spring);
            sp.text(inner.center() - Vec2::new(0.0, 14.0), Align2::CENTER_CENTER, tr(if g.twitch { "Twitch Show" } else { "Game Show" }), display(36.0 * k), tone::GOLD);
            sp.text(inner.center() + Vec2::new(0.0, 24.0), Align2::CENTER_CENTER, trf("Rounds: {0}", &[&s.rounds()]), text_font(16.0), tone::SOFT);
        }
        Phase::Finished => {
            let mut order: Vec<usize> = (0..s.players.len()).collect();
            order.sort_by_key(|&i| std::cmp::Reverse(s.players[i].points));
            let step = (inner.height() / (order.len() as f32 + 0.5)).min(48.0);
            let winners = s.winners();
            for (k, &i) in order.iter().enumerate() {
                let pl = &s.players[i];
                let delay = k as f32 * motion::STAGGER;
                let mut rp = sp.clone();
                rp.multiply_opacity(seq.fade(delay, motion::PAGE));
                let dx = 16.0 * (1.0 - seq.travel(delay, motion::PAGE, motion::slide));
                let y = inner.center().y + (k as f32 - (order.len() as f32 - 1.0) / 2.0) * step;
                let row = Rect::from_center_size(Pos2::new(inner.center().x + dx, y), Vec2::new(inner.width() - 24.0, step - 6.0));
                let won = s.rating == 5 && winners.contains(&i);
                rp.rect_filled(row, 10, if won { alpha(tone::GOLD, 0.18) } else { alpha(Color32::WHITE, 0.06) });
                if won {
                    star(&rp, row.left_center() + Vec2::new(22.0, 0.0), 11.0 * seq.travel(0.2, motion::REVEAL, motion::spring), tone::GOLD);
                } else {
                    rp.text(row.left_center() + Vec2::new(22.0, 0.0), Align2::CENTER_CENTER, (k + 1).to_string(), bold(18.0), tone::SOFT);
                }
                rp.text(row.left_center() + Vec2::new(44.0, 0.0), Align2::LEFT_CENTER, &pl.name, text_font(20.0), legible(rgb(pl.pack.color("color")), tone::SCREEN));
                rp.text(row.right_center() - Vec2::new(16.0, 0.0), Align2::RIGHT_CENTER, pl.points.to_string(), display(22.0), tone::CREAM);
            }
        }
        Phase::Choosing => {
            let left = (g.opts.pick_seconds - (now - s.ballot.opened)).max(0.0);
            sp.text(inner.center_top() + Vec2::new(0.0, 16.0), Align2::CENTER_CENTER, format!("{}  {}", tr("Chat is choosing!"), n0(left)), display(18.0), tone::GOLD);
            let step = ((inner.height() - 40.0) / 3.0).min(44.0);
            let tally = g.tally();
            let total = tally.iter().sum::<usize>().max(1) as f32;
            for (k, (id, n)) in s.choices.iter().zip(tally).enumerate() {
                let name = g.clip(*id).map_or("", |(_, c)| c.title());
                let row = Rect::from_min_size(inner.min + Vec2::new(8.0, 36.0 + step * k as f32), Vec2::new(inner.width() - 16.0, step - 6.0));
                sp.rect_filled(row, 8, alpha(Color32::WHITE, 0.08));
                let share = ctx.animate_value_with_time(egui::Id::new(("tally", k)), n as f32 / total, if seq.calm { 0.0 } else { motion::POP });
                if share > 0.0 {
                    sp.rect_filled(Rect::from_min_size(row.min, Vec2::new(row.width() * share, row.height())), 8, alpha(rgb(stage.color("wave")), 0.3));
                }
                sp.text(row.left_center() + Vec2::new(10.0, 0.0), Align2::LEFT_CENTER, format!("!pick {}", k + 1), bold(14.0), tone::GOLD);
                sp.text(row.right_center() - Vec2::new(10.0, 0.0), Align2::RIGHT_CENTER, n.to_string(), bold(15.0), Color32::WHITE);
                let ip = sp.with_clip_rect(Rect::from_min_max(row.min + Vec2::new(84.0, 0.0), row.max - Vec2::new(44.0, 0.0)).intersect(p.clip_rect()));
                ip.text(row.left_center() + Vec2::new(84.0, 0.0), Align2::LEFT_CENTER, name, text_font(15.0), Color32::WHITE);
            }
        }
        Phase::Voting => {
            let left = (g.opts.vote_seconds - (now - s.ballot.opened)).max(0.0);
            sp.text(inner.center() - Vec2::new(0.0, 32.0), Align2::CENTER_CENTER, tr("Chat is voting!"), display(24.0), tone::GOLD);
            let how = if g.voting() == crate::game::Voting::ChatScore { "0 – 5".to_string() } else { format!("{}  /  {}", g.opts.pass_words, g.opts.fail_words) };
            sp.text(inner.center(), Align2::CENTER_CENTER, how, text_font(15.0), tone::SOFT);
            sp.text(inner.center() + Vec2::new(0.0, 32.0), Align2::CENTER_CENTER, format!("{}   {}", trf("Votes: {0}", &[&s.ballot.votes.len()]), n0(left)), bold(16.0), Color32::WHITE);
        }
        _ => {
            let img = video.clone().or_else(|| clip.and_then(|(pk, c)| a.image(pk.clip_image(c), 1000)));
            if let Some(img) = &img {
                contain(p, img, inner);
            } else if let Some(c) = &s.clip {
                let col = rgb(stage.color("wave"));
                let w = inner.width() / c.wave.len().max(1) as f32;
                let played = if s.phase == Phase::Listening { ((g.position() - c.features.lead) / c.features.seconds().max(0.1)) as f32 } else { 1.0 };
                for (i, v) in c.wave.iter().enumerate() {
                    let x = inner.left() + (i as f32 + 0.5) * w;
                    let h = v * inner.height() * 0.4;
                    let lit = (i as f32 / c.wave.len() as f32) <= played;
                    p.line_segment([Pos2::new(x, inner.center().y - h), Pos2::new(x, inner.center().y + h)], stroke((w * 0.6).max(1.0), alpha(col, if lit { 0.85 } else { 0.35 })));
                }
            }
            if let (Phase::Result, Some(take)) = (s.phase, &s.take) {
                p.rect_filled(screen, 16, alpha(tone::SCREEN, 0.8 * seq.fade(0.0, motion::POP)));
                let perfect = (show && s.rating == 6 && settled) || (!show && take.score.total >= 97);
                let badge = if perfect { a.image(judges.file("perfect").or_else(|| stage.file("perfect")), 800) } else { None };
                if let Some(b) = badge {
                    contain(p, &b, inner);
                } else {
                    let big = (inner.height() * 0.36).clamp(28.0, 90.0);
                    let (text, beat) = if show {
                        let yes = s.votes.iter().take(s.revealed).filter(|v| **v).count();
                        let last = s.votes.iter().take(s.revealed).rposition(|v| *v).map_or(0.0, |i| ((i + 1) as f64 * REVEAL_STEP) as f32);
                        (format!("{yes}/{}", s.votes.len()), last)
                    } else {
                        let k = seq.travel(0.0, motion::REVEAL, motion::enter);
                        (((take.score.total as f32 * k).round() as u32).to_string(), 0.0)
                    };
                    let k = 0.9 + 0.1 * seq.travel(beat, 0.3, motion::spring);
                    p.text(inner.center() - Vec2::new(0.0, big * 0.25), Align2::CENTER_CENTER, text, display(big * k), tone::CREAM);
                    let n = if show { if settled { s.rating.min(5) as u32 } else { 0 } } else { crate::clips::stars(take.score.total) };
                    stars(p, inner.center() + Vec2::new(0.0, big * 0.55), (big * 0.18).max(7.0), n, seq, if show { done_at } else { 0.25 });
                }
            } else if g.opts.show_captions {
                if let Some((_, c)) = clip {
                    let text = if c.caption.is_empty() { c.title() } else { &c.caption };
                    caption(p, inner, text, if show { 16.0 } else { 20.0 }, Color32::WHITE);
                }
            }
        }
    }

    if show {
        let side = r.width() * 0.22;
        let n = s.players.len().max(1);
        let w = side / n as f32;
        let h = (r.height() * 0.42).min(w * 2.4 + 20.0).max(90.0_f32.min(r.height() * 0.6));
        let winners = s.winners();

        let voice = if s.phase == Phase::Recording && !seq.calm { (g.live.last().copied().unwrap_or(0.0) * 4.0).min(1.0) } else { 0.0 };
        for (i, pl) in s.players.iter().enumerate() {
            let x = r.left() + 8.0 + w * i as f32;
            let spot = Rect::from_min_max(Pos2::new(x + 3.0, floor - h), Pos2::new(x + w - 3.0, floor));
            let active = i == s.seat() && !matches!(s.phase, Phase::Intro | Phase::Finished);
            let won = s.phase == Phase::Finished && s.rating == 5 && winners.contains(&i);
            let judged = active && s.phase == Phase::Result && settled;
            let happy = won || (judged && s.rating >= 3);
            let mood = if happy { 1.0 } else if judged || s.phase == Phase::Finished { -0.8 } else { 0.4 };
            let bounce = if won { seq.hop(0.2) + seq.hop(1.0) } else if happy { seq.hop(done_at) } else if active { voice } else { 0.0 };
            let col = rgb(pl.pack.color("color"));
            let desk_col = rgb(pl.pack.color("color2"));
            let body = spot.shrink2(Vec2::new(w * 0.08, 0.0)).translate(Vec2::new(0.0, (floor - 34.0).min(r.bottom() - 76.0) - (floor - 34.0)));
            actor(p, a, pl.pack.file("image"), body, pl.pack.num("scale") as f32, pl.pack.num("lift") as f32, col, i, mood, bounce);
            let desk = Rect::from_min_max(Pos2::new(spot.left(), (floor - 34.0).min(r.bottom() - 76.0)), Pos2::new(spot.right(), r.bottom() - 8.0));
            p.rect(desk, 10, desk_col, stroke(if active { 3.0 } else { 1.5 }, col), StrokeKind::Inside);
            if active {
                let c = desk.center_bottom() - Vec2::new(0.0, 9.0);
                p.add(Shape::convex_polygon(vec![c + Vec2::new(-6.0, 3.0), c + Vec2::new(6.0, 3.0), c + Vec2::new(0.0, -4.0)], col, egui::Stroke::NONE));
            }
            let dp = p.with_clip_rect(desk.shrink(2.0).intersect(p.clip_rect()));
            let wide = dp.layout_no_wrap(pl.name.clone(), text_font(13.0), Color32::WHITE).size().x;
            let size = (13.0 * (desk.width() - 8.0) / wide.max(1.0)).clamp(10.0, 13.0);
            dp.text(desk.center_top() + Vec2::new(0.0, 14.0), Align2::CENTER_CENTER, &pl.name, text_font(size), ink_on(desk_col));
            // Points land on the desk as each judge approves.
            let pending = if active && s.phase == Phase::Result { s.votes.iter().skip(s.revealed).filter(|v| **v).count() as u32 } else { 0 };
            dp.text(desk.center_top() + Vec2::new(0.0, 38.0), Align2::CENTER_CENTER, pl.points.saturating_sub(pending).to_string(), display(20.0), legible(col, desk_col));
        }
        let hh = (r.height() * 0.45).min(side * 1.3);
        let spot = Rect::from_min_max(Pos2::new(r.right() - side + side * 0.15, floor - hh + 20.0), Pos2::new(r.right() - side * 0.15, floor + 20.0));
        let talking = !s.host_line.is_empty() && (s.phase != Phase::Result || settled);
        let said = if s.phase == Phase::Result { done_at } else { 0.0 };
        actor(p, a, host.file("image"), spot, host.num("scale") as f32, host.num("lift") as f32, tone::HOST, 3, 1.0, if talking { seq.hop(said) * 0.6 } else { 0.0 });
        if !host.name.is_empty() {
            let g = p.layout_no_wrap(host.name.clone(), text_font(13.0), Color32::WHITE);
            let bx = Rect::from_center_size(Pos2::new(spot.center().x, r.bottom() - 18.0), g.size() + Vec2::new(16.0, 6.0));
            p.rect_filled(bx, 8, alpha(tone::SCREEN, 0.8));
            p.galley(bx.min + Vec2::new(8.0, 3.0), g, Color32::WHITE);
        }

        let n = judges.judges.len();
        let area = Rect::from_min_max(Pos2::new(screen.left(), screen.bottom() + 12.0), Pos2::new(screen.right(), r.bottom() - 8.0));
        let w = area.width() / n.max(1) as f32;
        for (i, j) in judges.judges.iter().enumerate() {
            let cell = Rect::from_min_size(area.min + Vec2::new(w * i as f32, 0.0), Vec2::new(w, area.height()));
            let vote = (s.phase == Phase::Result && i < s.revealed).then(|| s.votes.get(i).copied().unwrap_or(false));
            let at = ((i + 1) as f64 * REVEAL_STEP) as f32;
            let desk_h = (cell.height() * 0.36).clamp(32.0, 60.0);
            let body = Rect::from_min_max(cell.min + Vec2::new(w * 0.15, 0.0), Pos2::new(cell.right() - w * 0.15, cell.bottom() - desk_h * 0.6));
            let mood = match vote { Some(true) => 1.0, Some(false) => -1.0, None => 0.2 };
            actor(p, a, judges.path(j.props.text("image")), body, j.props.num("scale", 1.0).clamp(0.4, 2.0) as f32, j.props.num("lift", 0.0).clamp(-0.5, 0.5) as f32, tone::CAST[i % 5], i, mood, if vote == Some(true) { seq.hop(at) } else { 0.0 });
            let desk = Rect::from_min_max(Pos2::new(cell.left() + 4.0, cell.bottom() - desk_h), Pos2::new(cell.right() - 4.0, cell.bottom()));
            let fill = match vote { Some(true) => tone::YES, Some(false) => tone::NO, None => tone::DESK };
            let fill = if seq.calm { fill } else { mix(tone::DESK, fill, seq.fade(at, motion::PRESS)) };
            p.rect(desk, 10, fill, stroke(1.0, alpha(Color32::WHITE, 0.15)), StrokeKind::Inside);
            let badge = if vote == Some(true) { a.image(judges.path(j.props.text("success")).or_else(|| judges.file("success")), 400) } else { None };
            if let Some(b) = badge {
                cover(p, &b, desk);
                continue;
            }
            let dp = p.with_clip_rect(desk.shrink(2.0).intersect(p.clip_rect()));
            let Some(yes) = vote else {
                dp.text(desk.center(), Align2::CENTER_CENTER, &j.name, text_font(13.0), Color32::WHITE);
                continue;
            };
            let size = 13.0 * (0.5 + 0.5 * seq.travel(at, 0.25, motion::spring));
            let stacked = desk_h >= 44.0;
            let mark = if stacked { desk.center() - Vec2::new(0.0, 9.0) } else { desk.left_center() + Vec2::new(14.0, 0.0) };
            if yes { tick_mark(&dp, mark, size, Color32::WHITE) } else { cross_mark(&dp, mark, size, Color32::WHITE) }
            let name = desk.center() + if stacked { Vec2::new(0.0, 11.0) } else { Vec2::new(9.0, 0.0) };
            dp.text(name, Align2::CENTER_CENTER, &j.name, text_font(13.0), Color32::WHITE);
        }

        if talking {
            let u = (spot.height() / 2.2).min(spot.width());
            let head = if host.file("image").is_some() { spot.top() } else { spot.bottom() - u * 2.1 };
            bubble(p, Pos2::new(spot.center().x, head), r, (side - 24.0).max(130.0), &s.host_line, Seq { t: seq.t - said, ..seq }, true);
        }
    }
    let spoke = (now - s.speaker.1) as f32;
    if !s.speaker.0.is_empty() && spoke < 3.0 {
        bubble(p, r.min + Vec2::new(12.0, 60.0), r, 200.0, &s.speaker.0, Seq { t: spoke, ..seq }, false);
    }
    countdown(g, seq, p, screen, rgb(stage.color("record")));
}

fn countdown(g: &Game, seq: Seq, p: &Painter, r: Rect, c: Color32) {
    if g.phase() != Some(Phase::Countdown) {
        return;
    }
    let each = (g.opts.countdown.max(0.1) / 3.0) as f32;
    p.rect_filled(Rect::from_center_size(r.center(), Vec2::new(192.0, 72.0)), 36, alpha(tone::SCREEN, 0.85));
    for i in 0..3 {
        let o = r.center() + Vec2::new((i as f32 - 1.0) * 56.0, 0.0);
        let at = i as f32 * each;
        p.circle_stroke(o, 20.0, stroke(2.0, alpha(Color32::WHITE, 0.35)));
        if seq.t >= at {
            p.circle_filled(o, 20.0 * (0.6 + 0.4 * seq.travel(at, motion::POP, motion::spring)), c);
        }
    }
}

fn trace(p: &Painter, r: Rect, f: &Features, at: impl Fn(usize) -> usize, n: usize, range: (f32, f32), shift: f32, col: Color32, width: f32) {
    let mut prev: Option<Pos2> = None;
    for i in 0..n {
        match f.pitch.get(at(i)).copied().flatten() {
            Some(v) => {
                let y = ((v + shift - range.0) / (range.1 - range.0)).clamp(0.0, 1.0);
                let pt = Pos2::new(r.left() + r.width() * i as f32 / (n.max(2) - 1) as f32, r.bottom() - y * r.height());
                if let Some(q) = prev {
                    p.line_segment([q, pt], stroke(width, col));
                }
                prev = Some(pt);
            }
            None => prev = None,
        }
    }
}

/// Loudness and pitch of the clip, with the player's take laid over it.
pub fn guide(g: &Game, s: &Session, p: &Painter, r: Rect, t: &Theme) {
    let stage = g.chosen(Kind::Stage);
    let (wave, mine, rec) = (rgb(stage.color("wave")), rgb(stage.color("take")), rgb(stage.color("record")));
    p.rect(r, 8, t.inset, stroke(if s.phase == Phase::Recording { 2.0 } else { 1.0 }, if s.phase == Phase::Recording { rec } else { t.line(1.5) }), StrokeKind::Inside);
    let inner = Rect::from_min_max(r.min + Vec2::new(8.0, 24.0), r.max - Vec2::splat(8.0));
    let wave_ink = legible(wave, t.inset);
    let mine_ink = legible(mine, t.inset);
    let mut lx = r.left() + 12.0;
    for (label, col) in [("Clip", wave_ink), ("Your voice", mine_ink)].into_iter().filter(|_| s.clip.is_some() || s.phase == Phase::Recording) {
        p.line_segment([Pos2::new(lx, r.top() + 13.0), Pos2::new(lx + 14.0, r.top() + 13.0)], stroke(3.0, col));
        lx = p.text(Pos2::new(lx + 20.0, r.top() + 13.0), Align2::LEFT_CENTER, tr(label), text_font(12.0), t.muted).right() + 16.0;
    }
    let bars = |vals: &[f32], span: f32, col: Color32| {
        let w = inner.width() / vals.len().max(1) as f32 * span;
        let step = ((1.5 / w.max(0.01)).ceil() as usize).max(1);
        for (i, ch) in vals.chunks(step).enumerate() {
            let v = ch.iter().copied().fold(0.0, f32::max);
            let x = inner.left() + (i * step) as f32 * w;
            let h = (v * inner.height() / 2.0).max(0.5);
            p.line_segment([Pos2::new(x, inner.center().y - h), Pos2::new(x, inner.center().y + h)], stroke((w * step as f32 * 0.8).max(1.0), col));
        }
    };
    let live: Vec<f32> = if s.phase == Phase::Recording {
        let top = g.live.iter().copied().fold(0.05, f32::max);
        g.live.iter().map(|v| v / top).collect()
    } else {
        Vec::new()
    };
    let Some(c) = &s.clip else {
        if s.phase == Phase::Recording {
            bars(&live, (live.len() as f64 / 25.0 / g.record_limit().max(0.1)).min(1.0) as f32, mine_ink);
        }
        return;
    };
    let f = &c.features;
    let show = g.opts.show_guide || s.phase == Phase::Result;
    let total = if s.phase == Phase::Recording { g.record_limit() } else { f.seconds() };
    let (off, span) = if s.phase == Phase::Recording { ((f.lead / total) as f32, (f.seconds() / total) as f32) } else { (0.0, 1.0) };
    let area = Rect::from_min_size(inner.min + Vec2::new(inner.width() * off, 0.0), Vec2::new(inner.width() * span, inner.height()));
    if show {
        let w = area.width() / f.len().max(1) as f32;
        let step = ((2.0 / w.max(0.01)).ceil() as usize).max(1);
        for (i, ch) in f.level.chunks(step).enumerate() {
            let v = ch.iter().copied().fold(0.0, f32::max);
            let x = area.left() + (i * step) as f32 * w;
            let h = (v * area.height() / 2.0).max(0.5);
            p.line_segment([Pos2::new(x, area.center().y - h), Pos2::new(x, area.center().y + h)], stroke((w * step as f32 * 0.7).max(1.0), alpha(wave, 0.35)));
        }
    }
    if s.phase == Phase::Recording {
        bars(&live, (live.len() as f64 / 25.0 / total.max(0.1)).min(1.0) as f32, alpha(mine_ink, 0.8));
    }
    let take = s.take.as_ref().filter(|k| !k.score.path.is_empty());
    let shift = take.map_or(0.0, |k| k.score.shift);
    let all = f.pitch.iter().flatten().copied().chain(take.into_iter().flat_map(|k| k.features.pitch.iter().flatten().map(|v| v + shift)));
    let (lo, hi) = all.fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
    if lo <= hi {
        let mid = (lo + hi) / 2.0;
        let half = ((hi - lo) / 2.0 + 1.5).max(6.0);
        let range = (mid - half, mid + half);
        if show {
            trace(p, area, f, |i| i, f.len(), range, 0.0, wave_ink, 2.5);
        }
        if let Some(k) = take {
            trace(p, area, &k.features, |i| k.score.path[i], k.score.path.len(), range, shift, mine_ink, 2.0);
        }
    }
    let pos = g.position();
    let head = match s.phase {
        Phase::Recording => Some(pos / total),
        Phase::Listening => Some((pos - f.lead) / (f.len() as f64 * HOP)),
        Phase::Replay => s.take.as_ref().map(|k| (pos - k.features.lead) / k.features.seconds().max(0.1)),
        _ => None,
    };
    if let Some(h) = head {
        let x = inner.left() + inner.width() * h.clamp(0.0, 1.0) as f32;
        p.line_segment([Pos2::new(x, r.top() + 2.0), Pos2::new(x, r.bottom() - 2.0)], stroke(2.0, if s.phase == Phase::Recording { rec } else { t.text }));
    }
}
