//! Shared timing and easing for interface motion.

use eframe::egui::{self, emath::TSTransform, Color32, Id, Rect, Response, StrokeKind, Ui, Vec2};

use crate::themes::{alpha, Theme};

pub const PRESS: f32 = 0.14;
pub const HOVER_OUT: f32 = 0.14;
pub const POP: f32 = 0.18;
pub const DRAWER: f32 = 0.28;
pub const PAGE: f32 = 0.26;
pub const REVEAL: f32 = 0.5;
pub const STAGGER: f32 = 0.05;
pub const CELEBRATE: f32 = 2.4;

/// Evaluate a CSS-style cubic bezier at `x`.
pub fn bezier(c: [f32; 4], x: f32) -> f32 {
    if x <= 0.0 || x >= 1.0 {
        return x.clamp(0.0, 1.0);
    }
    let at = |a: f32, b: f32, t: f32| {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    };
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..14 {
        let mid = (lo + hi) / 2.0;
        if at(c[0], c[2], mid) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    at(c[1], c[3], (lo + hi) / 2.0)
}

pub fn enter(x: f32) -> f32 {
    bezier([0.22, 1.0, 0.36, 1.0], x)
}
pub fn slide(x: f32) -> f32 {
    bezier([0.25, 1.0, 0.5, 1.0], x)
}
pub fn drawer(x: f32) -> f32 {
    bezier([0.32, 0.72, 0.0, 1.0], x)
}
/// Overshoots slightly before settling.
pub fn spring(x: f32) -> f32 {
    bezier([0.34, 1.56, 0.64, 1.0], x)
}

/// Linear progress through a step that starts `delay` seconds in.
pub fn step(elapsed: f32, delay: f32, len: f32) -> f32 {
    ((elapsed - delay) / len).clamp(0.0, 1.0)
}

/// Two hops that die away.
pub fn hop(elapsed: f32) -> f32 {
    if !(0.0..0.8).contains(&elapsed) {
        return 0.0;
    }
    (elapsed * std::f32::consts::TAU * 1.25).sin().abs() * (1.0 - elapsed / 0.8)
}

/// Clock for one predetermined sequence. With reduced motion, travel is skipped and fades remain.
#[derive(Clone, Copy)]
pub struct Seq {
    pub t: f32,
    pub calm: bool,
}

impl Seq {
    pub const DONE: Seq = Seq { t: 1000.0, calm: true };

    pub fn fade(&self, delay: f32, len: f32) -> f32 {
        if self.calm {
            enter(step(self.t, 0.0, len.min(POP)))
        } else {
            enter(step(self.t, delay, len))
        }
    }
    pub fn travel(&self, delay: f32, len: f32, curve: fn(f32) -> f32) -> f32 {
        if self.calm {
            1.0
        } else {
            curve(step(self.t, delay, len))
        }
    }
    pub fn hop(&self, delay: f32) -> f32 {
        if self.calm {
            0.0
        } else {
            hop(self.t - delay)
        }
    }
}


/// Seconds since `key` last changed, and whether it grew. The first value seen counts as settled.
pub fn since(ctx: &egui::Context, id: Id, key: i64) -> (f32, bool) {
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| {
        let s = d.get_temp_mut_or_insert_with(id, || (key, f64::NEG_INFINITY, true));
        if s.0 != key {
            *s = (key, now, key > s.0);
        }
        ((now - s.1) as f32, s.2)
    })
}

/// Hover that arrives at once and fades out briefly.
pub fn hover(ctx: &egui::Context, r: &Response) -> f32 {
    let on = r.hovered() || r.has_focus();
    ctx.animate_bool_with_time_and_easing(r.id.with("hover"), on, if on { 0.0 } else { HOVER_OUT }, enter)
}

/// Press feedback that lands at once and eases back.
pub fn press(ctx: &egui::Context, r: &Response) -> f32 {
    let on = r.is_pointer_button_down_on();
    ctx.animate_bool_with_time_and_easing(r.id.with("press"), on, if on { 0.0 } else { PRESS }, enter)
}

/// Feedback for controls painted with a fixed fill, which hides egui's own states.
pub fn feedback(ui: &Ui, t: &Theme, r: &Response, radius: u8) {
    if !r.enabled() {
        return;
    }
    let (h, p) = (hover(ui.ctx(), r), press(ui.ctx(), r));
    if h > 0.0 {
        ui.painter().rect_filled(r.rect, radius, alpha(t.text, 0.08 * h));
    }
    if p > 0.0 {
        ui.painter().rect_filled(r.rect, radius, alpha(Color32::BLACK, 0.18 * p));
    }
    focus_ring(ui, t, r, r.rect, radius);
}

pub fn focus_ring(ui: &Ui, t: &Theme, r: &Response, rect: Rect, radius: u8) {
    if r.has_focus() {
        ui.painter().rect_stroke(rect.expand(1.0), radius.saturating_add(1), egui::Stroke::new(2.0_f32, t.text), StrokeKind::Outside);
    }
}

/// Slide and fade content in without moving its layout.
pub fn arrive<R>(ui: &mut Ui, seq: Seq, from: Vec2, len: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    if seq.t >= len {
        return add(ui);
    }
    ui.ctx().request_repaint();
    let off = from * (1.0 - seq.travel(0.0, len, slide));
    let a = seq.fade(0.0, len);
    ui.with_visual_transform(TSTransform::from_translation(off), |ui| {
        ui.multiply_opacity(a);
        add(ui)
    })
    .inner
}

/// Whether the desktop asks apps to reduce motion. May run a helper program, so call it off the UI thread.
pub fn system_prefers_calm() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS};
        let mut on = windows::core::BOOL(1);
        let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
        ok.is_ok() && !on.as_bool()
    }
    #[cfg(not(windows))]
    {
        let ask = |cmd: &str, args: &[&str]| {
            std::process::Command::new(cmd).args(args).output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        };
        let kde = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.contains("KDE"));
        if kde {
            return ask("kreadconfig6", &["--group", "KDE", "--key", "AnimationDurationFactor"]).and_then(|v| v.parse::<f32>().ok()) == Some(0.0);
        }
        ask("gsettings", &["get", "org.gnome.desktop.interface", "enable-animations"]).as_deref() == Some("false")
    }
}
