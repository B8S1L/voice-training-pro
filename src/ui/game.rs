//! Screens of the clip game: setup, pack editor, options and play.

use std::path::Path;

use eframe::egui::{self, Align, Align2, Color32, Layout, Pos2, Rect, RichText, Sense, StrokeKind, Ui, Vec2};

use super::game_stage::{self as stage, ink_on, legible, rgb, tone, Assets};
use super::motion::{self, Seq};
use super::region;
use super::widgets::*;
use crate::chat::ChatState;
use crate::clips;
use crate::game::{Game, Mode, Order, Phase, Pick, Voting, MAIN};
use crate::packs::{self, Field, Kind, Pack, Props, Slot, EVENTS, EVENT_SOUNDS, HOST_LINES, IMAGE_EXTENSIONS, JUDGE_SLOTS, MAX_JUDGES, MAX_PLAYERS, MODEL_EXTENSIONS};
use crate::themes::{alpha, mix, Theme};

fn backdrop_exts() -> Vec<&'static str> {
    IMAGE_EXTENSIONS.iter().chain(&clips::VIDEO_EXTENSIONS).copied().collect()
}

/// The game's own colors, unless a menu pack sets others.
pub fn themed(g: &Game, base: &Theme) -> Theme {
    let mut t = *base;
    let h = crate::themes::hex;
    if base.light {
        (t.bg, t.bg_alt, t.card, t.card_alt, t.inset) = (h(0xEAF0FF), h(0xEAF0FF), h(0xFFFFFF), h(0xF4F7FF), h(0xDCE5FF));
        (t.control, t.control_hover, t.border, t.border_alpha) = (h(0xDCE5FF), h(0xC6D4FF), h(0x0F1B52), 0.16);
        (t.text, t.muted, t.faint) = (h(0x0F1B52), h(0x3F4E8C), h(0x6B78AD));
        (t.accent, t.accent2, t.on_accent) = (h(0x1F3FA8), h(0xB8430A), h(0xFFFFFF));
        (t.good, t.bad, t.warn) = (h(0x157A45), h(0xB3261E), h(0x9A5B00));
    } else {
        (t.bg, t.bg_alt, t.card, t.card_alt, t.inset) = (h(0x14246B), h(0x14246B), h(0x1C2F80), h(0x22368A), h(0x0F1B52));
        (t.control, t.control_hover, t.border, t.border_alpha) = (h(0x2A41A0), h(0x3650B8), h(0xFFF4DC), 0.16);
        (t.text, t.muted, t.faint) = (h(0xFFF4DC), h(0xC3CEF5), h(0x8E9CD6));
        (t.accent, t.accent2, t.on_accent) = (h(0xFFC531), h(0xFF8A4C), h(0x0F1B52));
        (t.good, t.bad, t.warn) = (h(0x6EE7A0), h(0xFF9C94), h(0xFFC531));
    }
    if let Some(m) = g.chosen_ref(Kind::Menu).filter(|m| m.flag("custom_colors")) {
        let (accent, panel, text) = (rgb(m.color("color")), rgb(m.color("panel")), rgb(m.color("text")));
        t.light = ink_on(panel) == Color32::BLACK;
        t.bg = mix(panel, if t.light { Color32::WHITE } else { Color32::BLACK }, 0.3);
        t.bg_alt = mix(panel, t.bg, 0.5);
        t.card = panel;
        t.card_alt = mix(panel, text, 0.04);
        t.inset = mix(panel, t.bg, 0.7);
        t.control = mix(panel, text, 0.1);
        t.control_hover = mix(panel, text, 0.18);
        t.text = text;
        t.muted = mix(text, panel, 0.3);
        t.faint = mix(text, panel, 0.55);
        t.border = text;
        t.border_alpha = 0.14;
        t.accent = accent;
        t.accent2 = mix(accent, text, 0.3);
        t.on_accent = ink_on(accent);
    }
    t
}

fn filled(ui: &mut Ui, t: &Theme, text: &str, fill: Color32, ink: Color32, enabled: bool) -> bool {
    let b = egui::Button::new(RichText::new(tr(text)).color(ink).font(stage::bold(15.0))).fill(fill).corner_radius(16).min_size(Vec2::new(128.0, 36.0));
    let r = ui.add_enabled(enabled, b).on_hover_cursor(egui::CursorIcon::PointingHand);
    motion::feedback(ui, t, &r, 16);
    r.clicked()
}
fn primary(ui: &mut Ui, t: &Theme, text: &str, enabled: bool) -> bool {
    filled(ui, t, text, t.accent, t.on_accent, enabled)
}
fn secondary(ui: &mut Ui, text: &str) -> egui::Response {
    ui.add(egui::Button::new(tr(text)).corner_radius(16).min_size(Vec2::new(80.0, 36.0)))
}
fn button(ui: &mut Ui, text: &str) -> bool {
    ui.button(tr(text)).clicked()
}
fn small(ui: &mut Ui, text: &str) -> bool {
    ui.add(egui::Button::new(tr(text)).min_size(Vec2::new(0.0, 28.0))).clicked()
}
/// A button showing only a symbol, named for screen readers and on hover.
fn icon_button(ui: &mut Ui, symbol: &str, name: &str) -> bool {
    let r = ui.add(egui::Button::new(symbol).min_size(Vec2::splat(28.0))).on_hover_text(tr(name));
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tr(name)));
    r.clicked()
}
fn chip(ui: &mut Ui, t: &Theme, text: &str, on: bool) -> bool {
    let (fill, fg, line) = if on { (t.accent, t.on_accent, t.accent) } else { (t.control, t.text, t.line(1.5)) };
    let r = ui.add(egui::Button::new(RichText::new(tr(text)).color(fg)).fill(fill).stroke(stroke(1.0, line)).corner_radius(14).min_size(Vec2::new(32.0, 28.0)));
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, tr(text)));
    motion::feedback(ui, t, &r, 14);
    r.clicked()
}
fn panel<R>(ui: &mut Ui, t: &Theme, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(t.card)
        .corner_radius(16)
        .inner_margin(16)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}
fn heading(ui: &mut Ui, t: &Theme, text: &str) {
    ui.label(RichText::new(tr(text)).font(stage::bold(17.0)).color(t.text));
}
fn label(ui: &mut Ui, text: &str) -> egui::Id {
    ui.allocate_ui_with_layout(Vec2::new(136.0, 28.0), Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_width(136.0);
        ui.add(egui::Label::new(tr(text)).truncate()).id
    })
    .inner
}
/// Lay out a group on one line, moving it to the next line when it won't fit.
fn group(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui)) {
    let key = egui::Id::new(("group", id));
    let w = ui.data(|d| d.get_temp::<f32>(key)).unwrap_or(200.0);
    let got = ui.allocate_ui_with_layout(Vec2::new(w, 36.0), Layout::left_to_right(Align::Center), |ui| {
        add(ui);
        ui.min_rect().width()
    })
    .inner;
    if (got - w).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(key, got));
        ui.ctx().request_repaint();
    }
}
fn stepper(ui: &mut Ui, v: &mut u32, range: (u32, u32), text: &str, less: &str, more: &str) {
    group(ui, text, |ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let id = ui.label(tr(text)).id;
        ui.add_space(4.0);
        if ui.add_enabled_ui(*v > range.0, |ui| icon_button(ui, "−", less)).inner {
            *v -= 1;
        }
        ui.add_sized([40.0, 28.0], egui::DragValue::new(v).range(range.0..=range.1)).labelled_by(id);
        if ui.add_enabled_ui(*v < range.1, |ui| icon_button(ui, "+", more)).inner {
            *v += 1;
        }
    });
}
fn check(ui: &mut Ui, v: &mut bool, text: &str) -> bool {
    ui.checkbox(v, tr(text)).changed()
}
fn slider(ui: &mut Ui, v: &mut f64, range: (f64, f64), text: &str, suffix: &str) -> bool {
    ui.add(egui::Slider::new(v, range.0..=range.1).text(tr(text)).suffix(suffix).max_decimals(2)).changed()
}
fn field(ui: &mut Ui, text: &str, v: &mut String) -> bool {
    ui.horizontal(|ui| {
        let id = self::label(ui, text);
        ui.add(egui::TextEdit::singleline(v).desired_width(f32::INFINITY).margin(Vec2::new(8.0, 6.0))).labelled_by(id).changed()
    })
    .inner
}
/// Tabs with a highlight that slides to the chosen one.
fn tabs(ui: &mut Ui, t: &Theme, id: &str, names: &[&str], cur: usize, calm: bool) -> Option<usize> {
    let mut picked = None;
    let fill = t.accent;
    egui::Frame::new().fill(t.inset).stroke(stroke(1.0, t.line(1.5))).corner_radius(12).inner_margin(3).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.spacing_mut().button_padding = Vec2::new(12.0, 4.0);
            let under = ui.painter().add(egui::Shape::Noop);
            let origin = ui.cursor().left();
            for (i, o) in names.iter().enumerate() {
                let on = i == cur;
                let text = RichText::new(tr(o)).color(if on { t.on_accent } else { t.text });
                let r = ui.add(egui::Button::new(text).fill(Color32::TRANSPARENT).stroke(egui::Stroke::NONE).corner_radius(9));
                r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, tr(o)));
                if on {
                    let time = if calm { 0.0 } else { motion::POP };
                    let key = egui::Id::new(("tabs", id));
                    let x = ui.ctx().animate_value_with_time(key.with("x"), r.rect.left() - origin, time);
                    let w = ui.ctx().animate_value_with_time(key.with("w"), r.rect.width(), time);
                    let hl = Rect::from_min_size(Pos2::new(origin + x, r.rect.top()), Vec2::new(w, r.rect.height()));
                    ui.painter().set(under, egui::epaint::RectShape::new(hl, 9, fill, stroke(1.0, t.accent), StrokeKind::Inside));
                } else if r.clicked() {
                    picked = Some(i);
                }
                motion::feedback(ui, t, &r, 9);
            }
        });
    });
    picked
}
fn choice<T: PartialEq + Copy>(ui: &mut Ui, t: &Theme, id: &str, v: &mut T, opts: &[(T, &str)]) {
    let names: Vec<&str> = opts.iter().map(|o| o.1).collect();
    let cur = opts.iter().position(|o| o.0 == *v).unwrap_or(0);
    let calm = ui.ctx().data(|d| d.get_temp::<bool>(egui::Id::new("calm"))).unwrap_or(false);
    if let Some(i) = tabs(ui, t, id, &names, cur, calm) {
        *v = opts[i].0;
    }
}
fn file_name(f: &str) -> String {
    Path::new(f).file_name().map(|n| n.to_string_lossy().into()).unwrap_or_default()
}
fn scroll(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui)) {
    egui::ScrollArea::vertical().id_salt(id).auto_shrink(false).show(ui, |ui| {
        ui.set_max_width(ui.available_width() - 12.0);
        add(ui);
        ui.add_space(16.0);
    });
}

/// Draw the game below the header. Returns true while media is loading or moving.
pub fn show(g: &mut Game, a: &mut Assets, ui: &mut Ui, r: Rect, base: &Theme) -> bool {
    let ctx = ui.ctx().clone();
    let calm = g.opts.reduce_motion;
    a.begin(&ctx, calm);
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("calm"), calm));
    let t = themed(g, base);
    let dropped: Vec<_> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
    if !dropped.is_empty() && g.session.is_none() {
        g.add_files(dropped);
    }
    let menu = g.chosen(Kind::Menu);
    let custom = g.session.is_none();
    let mut style = t;
    ui.painter().rect_filled(r, 0, t.bg);
    if custom {
        if let Some(bg) = a.backdrop(&ctx, "menu", menu.file("backdrop"), g.now()) {
            stage::cover(ui.painter(), &bg, r);
            style.card = alpha(t.card, 0.9);
        }
    }
    let gutter = if r.width() > 1200.0 { 24.0 } else { 16.0 };
    let inner = r.shrink2(Vec2::new(gutter, 12.0));
    let (age, _) = motion::since(&ctx, egui::Id::new("game-page"), !custom as i64);
    let page = Seq { t: age, calm };
    region(ui, r, "game-frame", |ui| {
        restyle(ui, &t);
        region(ui, inner, "game", |ui| {
            motion::arrive(ui, page, Vec2::new(0.0, 12.0), motion::PAGE, |ui| {
                if g.session.is_some() {
                    play(g, a, ui, &t);
                } else {
                    lobby(g, a, ui, &style, &menu);
                }
            });
        });
    });
    if custom {
        if let Some(o) = a.image(menu.file("overlay"), 1600) {
            ui.painter().image(o.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
    }
    if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
        ui.painter().rect(inner, 16, alpha(t.accent, 0.2), stroke(3.0, t.accent), StrokeKind::Inside);
    }
    let age = (g.now() - g.notice.1) as f32;
    let noticing = !g.notice.0.is_empty() && age < NOTICE;
    if noticing {
        notice(ui, &t, inner, &g.notice.0, Seq { t: age, calm });
    }
    let settling = g.session.as_ref().is_some_and(|s| s.age(g.now()) < stage::settling(s));
    a.end() || noticing || settling
}

const NOTICE: f32 = 5.0;

fn restyle(ui: &mut Ui, t: &Theme) {
    let s = ui.style_mut();
    s.spacing.item_spacing = Vec2::new(8.0, 8.0);
    s.spacing.button_padding = Vec2::new(12.0, 5.0);
    s.spacing.interact_size.y = 30.0;
    s.spacing.icon_width = 18.0;
    s.spacing.icon_width_inner = 10.0;
    s.text_styles.insert(egui::TextStyle::Body, stage::text_font(14.0));
    s.text_styles.insert(egui::TextStyle::Button, stage::text_font(14.0));
    s.text_styles.insert(egui::TextStyle::Small, stage::text_font(12.0));
    let v = &mut s.visuals;
    v.override_text_color = Some(t.text);
    v.extreme_bg_color = t.inset;
    v.faint_bg_color = t.card_alt;
    v.selection.bg_fill = mix(t.control, t.accent, 0.45);
    v.selection.stroke = stroke(1.0, t.text);
    v.interact_cursor = Some(egui::CursorIcon::PointingHand);
    for (w, c) in [(&mut v.widgets.inactive, t.control), (&mut v.widgets.hovered, t.control_hover), (&mut v.widgets.active, mix(t.control, t.accent, 0.3)), (&mut v.widgets.open, t.control_hover)] {
        w.bg_fill = c;
        w.weak_bg_fill = c;
        w.bg_stroke = stroke(1.0, t.line(1.2));
        w.fg_stroke = stroke(1.5, t.text);
        w.corner_radius = egui::CornerRadius::same(10);
    }
    v.widgets.inactive.bg_fill = t.control_hover;
    v.widgets.hovered.bg_stroke = stroke(1.0, t.accent);
    v.widgets.active.bg_stroke = stroke(2.0, t.text);
    v.widgets.noninteractive.bg_stroke = stroke(1.0, t.line(1.0));
    v.widgets.noninteractive.fg_stroke = stroke(1.0, t.text);
}

/// A short message above the status bar, for results of background work.
fn notice(ui: &Ui, t: &Theme, r: Rect, text: &str, seq: Seq) {
    let out = motion::step(seq.t, NOTICE - 0.2, 0.2);
    let mut p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("notice")));
    p.multiply_opacity(seq.fade(0.0, motion::POP) * (1.0 - out));
    let g = p.layout(text.to_string(), stage::text_font(14.0), t.bg, (r.width() - 48.0).min(520.0));
    let size = g.size() + Vec2::new(32.0, 20.0);
    let lift = 12.0 * (1.0 - seq.travel(0.0, motion::PAGE, motion::enter));
    let bx = Rect::from_min_size(Pos2::new(r.right() - size.x, r.top() - lift), size);
    p.rect_filled(bx, 12, t.text);
    p.galley(bx.min + Vec2::new(16.0, 10.0), g, t.bg);
}

fn lobby(g: &mut Game, a: &mut Assets, ui: &mut Ui, t: &Theme, menu: &Pack) {
    ui.horizontal(|ui| {
        if let Some(logo) = a.image(menu.file("logo"), 600) {
            let (r, _) = ui.allocate_exact_size(Vec2::new(160.0, 44.0), Sense::hover());
            stage::contain(ui.painter(), &logo, r);
        } else {
            let title = if menu.text("title").is_empty() { tr("Clip Match") } else { menu.text("title") };
            ui.label(RichText::new(title).font(stage::display(28.0)).color(legible(t.accent, t.bg)));
        }
        ui.add_space(16.0);
        if let Some(i) = tabs(ui, t, "lobby", &["Play", "Customize", "Options"], g.tab, g.opts.reduce_motion) {
            if g.tab == 1 {
                g.save_all();
                g.update_music();
            }
            g.tidy();
            g.mixer.stop(MAIN);
            g.wants_twitch = false;
            g.tab = i;
        }
        if g.busy || g.picking {
            ui.spinner();
            muted(ui, t, "Loading…");
        }
    });
    ui.add_space(8.0);
    match g.tab {
        0 => setup(g, a, ui, t),
        1 => editor(g, a, ui, t),
        _ => options(g, ui, t),
    }
}

fn columns(ui: &mut Ui, left: f32) -> (Rect, Rect) {
    let r = ui.available_rect_before_wrap();
    let split = r.left() + left;
    (Rect::from_min_max(r.min, Pos2::new(split - 16.0, r.bottom())), Rect::from_min_max(Pos2::new(split, r.top()), r.max))
}

fn pack_row(g: &Game, a: &mut Assets, ui: &mut Ui, t: &Theme, i: usize, on: bool) -> bool {
    let p = &g.packs[i];
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, &p.name));
    let h = motion::hover(ui.ctx(), &resp);
    let base = mix(t.card, t.control, h);
    let fill = if on { t.control_hover } else { base };
    let fill = mix(fill, t.text, 0.08 * motion::press(ui.ctx(), &resp));
    ui.painter().rect(r, 12, fill, if on { stroke(2.0, t.accent) } else { egui::Stroke::NONE }, StrokeKind::Inside);
    motion::focus_ring(ui, t, &resp, r.shrink(3.0), 10);
    let icon = Rect::from_min_size(r.min + Vec2::splat(8.0), Vec2::splat(36.0));
    let img = p.file("icon").or_else(|| p.file("image")).or_else(|| p.file("logo")).or_else(|| p.judges.first().and_then(|j| p.path(j.props.text("image"))));
    match a.image(img, 96) {
        Some(tex) => stage::cover(ui.painter(), &tex, icon),
        None => {
            let c = tone::CAST[p.name.bytes().map(usize::from).sum::<usize>() % 5];
            ui.painter().rect_filled(icon, 10, c);
            let ch: String = p.name.chars().take(1).flat_map(char::to_uppercase).collect();
            ui.painter().text(icon.center(), Align2::CENTER_CENTER, ch, stage::display(18.0), tone::INK);
        }
    }
    let right = if on { 32.0 } else { 8.0 };
    if on {
        stage::tick_mark(ui.painter(), r.right_center() - Vec2::new(18.0, 0.0), 12.0, legible(t.accent, fill));
    }
    let pt = ui.painter().with_clip_rect(Rect::from_min_max(r.min, r.max - Vec2::new(right, 0.0)).intersect(ui.clip_rect()));
    pt.text(Pos2::new(icon.right() + 10.0, r.top() + 17.0), Align2::LEFT_CENTER, &p.name, stage::bold(15.0), t.text);
    let mut sub = vec![if p.kind == Kind::Clips { trf("Clips: {0}", &[&p.clips.len()]) } else { tr(p.kind.label()).to_string() }];
    if !p.text("subtitle").is_empty() {
        sub.insert(0, p.text("subtitle").to_string());
    }
    if p.is_scene() {
        sub.push(tr("Dub").to_string());
    }
    if !p.saved() {
        sub.push(tr("Not saved").to_string());
    }
    pt.text(Pos2::new(icon.right() + 10.0, r.top() + 36.0), Align2::LEFT_CENTER, sub.join(", "), stage::text_font(13.0), legible(t.muted, fill));
    resp.clicked()
}

fn add_buttons(g: &mut Game, ui: &mut Ui, t: &Theme, kind: Kind) {
    ui.horizontal_wrapped(|ui| {
        match kind {
            Kind::Clips if g.tab == 0 => {
                if button(ui, "Add clips") {
                    g.ask(Pick::AddClips, &clips::EXTENSIONS);
                }
            }
            _ => {
                if button(ui, "New pack") {
                    g.new_pack(kind);
                }
                if kind == Kind::Clips && button(ui, "Add clips") {
                    g.ask(Pick::AddClips, &clips::EXTENSIONS);
                }
            }
        }
        ui.menu_button(tr("Import"), |ui| {
            if button(ui, "Import folder") {
                g.ask(Pick::Import(kind), &[]);
            }
            if button(ui, "Import .zip") {
                g.ask(Pick::Import(kind), &["zip"]);
            }
        });
        if button(ui, "Open folder") {
            g.open_folder();
        }
        if button(ui, "Refresh") {
            g.rescan();
        }
    });
    download(g, ui, t, kind);
}

fn download(g: &mut Game, ui: &mut Ui, t: &Theme, kind: Kind) {
    let id = ui.label(RichText::new(tr("Download a pack")).color(t.muted)).id;
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let ready = !g.busy && !g.link.trim().is_empty();
            let clicked = ui.add_enabled(ready, egui::Button::new(tr("Download"))).clicked();
            let r = ui.add(egui::TextEdit::singleline(&mut g.link).hint_text(tr("Paste a link to a pack")).desired_width(f32::INFINITY).margin(Vec2::new(8.0, 6.0))).labelled_by(id);
            if r.changed() {
                g.link_error = None;
            }
            let go = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (clicked || go) && ready {
                g.download(kind);
            }
        });
    });
    if let Some(e) = g.link_error {
        ui.colored_label(legible(t.bad, t.card), tr(e));
    }
}

fn offers(g: &mut Game, ui: &mut Ui, t: &Theme) {
    if g.offers.is_empty() {
        return;
    }
    panel(ui, t, |ui| {
        ui.horizontal(|ui| {
            heading(ui, t, "Packs from viewers");
            if g.offers.len() > 1 && small(ui, "Decline all") {
                g.offers.clear();
            }
        });
        muted(ui, t, "Only accept links from viewers you trust.");
        let mut act = None;
        egui::ScrollArea::vertical().id_salt("offers").max_height(120.0).show(ui, |ui| for (i, (user, url)) in g.offers.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.add_enabled(!g.busy, egui::Button::new(tr("Accept"))).clicked() {
                    act = Some((i, Some(Kind::Clips)));
                }
                if ui.add_enabled(!g.busy, egui::Button::new(tr("Use as soundboard"))).clicked() {
                    act = Some((i, Some(Kind::Sounds)));
                }
                if button(ui, "Decline") {
                    act = Some((i, None));
                }
                ui.label(RichText::new(user).font(stage::bold(14.0)));
                ui.add(egui::Label::new(url).truncate());
            });
        });
        match act {
            Some((i, Some(k))) => g.accept_offer(i, k),
            Some((i, None)) => {
                g.offers.remove(i);
            }
            None => {}
        }
    });
    ui.add_space(8.0);
}

fn chips(ui: &mut Ui, t: &Theme, all: &[String], chosen: &mut Vec<String>) {
    ui.horizontal_wrapped(|ui| {
        for c in all {
            let on = chosen.contains(c);
            if chip(ui, t, c, on) {
                if on {
                    chosen.retain(|x| x != c);
                } else {
                    chosen.push(c.clone());
                }
            }
        }
    });
}

/// The set the next show will be played on, with a headline on its screen.
fn marquee(g: &Game, a: &mut Assets, ui: &mut Ui, height: f32, headline: &str) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let p = ui.painter_at(r);
    let ctx = ui.ctx().clone();
    stage::backdrop(&p, a, &ctx, &g.chosen(Kind::Stage), r, g.now());
    let screen = Rect::from_min_max(r.min + Vec2::new(24.0, 20.0), Pos2::new(r.left() + r.width() * 0.56, r.bottom() - 20.0));
    p.rect(screen, 14, tone::SCREEN, stroke(5.0, tone::CREAM), StrokeKind::Outside);
    let size = if height > 200.0 { 34.0 } else { 24.0 };
    let text = p.layout(headline.to_string(), stage::display(size), tone::GOLD, screen.width() - 40.0);
    p.galley(Pos2::new(screen.left() + 20.0, screen.center().y - text.size().y / 2.0), text, tone::GOLD);
    let cast = Rect::from_min_max(Pos2::new(screen.right() + 20.0, r.top() + 24.0), Pos2::new(r.right() - 16.0, r.bottom() + 8.0));
    stage::lineup(g, a, &p, cast);
}

fn setup(g: &mut Game, a: &mut Assets, ui: &mut Ui, t: &Theme) {
    offers(g, ui, t);
    if !g.packs.iter().any(|p| p.kind == Kind::Clips) {
        scroll(ui, "welcome", |ui| {
            let h = (ui.available_height() * 0.45).clamp(180.0, 340.0);
            marquee(g, a, ui, h, tr("Hear a clip, copy it, and get scored."));
            ui.add_space(16.0);
            ui.scope(|ui| {
                ui.set_max_width(ui.available_width().min(560.0));
                ui.label(RichText::new(tr("Add your own voice or movie clips, or drop files and folders here.")).size(16.0));
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if primary(ui, t, "Add clips", true) {
                        g.ask(Pick::AddClips, &clips::EXTENSIONS);
                    }
                    if secondary(ui, "Dub a video").clicked() {
                        g.ask(Pick::NewScene, &clips::VIDEO_EXTENSIONS);
                    }
                });
                ui.add_space(16.0);
                ui.horizontal_wrapped(|ui| {
                    if button(ui, "Import folder") {
                        g.ask(Pick::Import(Kind::Clips), &[]);
                    }
                    if button(ui, "Import .zip") {
                        g.ask(Pick::Import(Kind::Clips), &["zip"]);
                    }
                    if button(ui, "Open folder") {
                        g.open_folder();
                    }
                    if button(ui, "Refresh") {
                        g.rescan();
                    }
                });
                ui.add_space(8.0);
                download(g, ui, t, Kind::Clips);
            });
        });
        return;
    }
    let (left, right) = columns(ui, (ui.available_width() * 0.32).clamp(280.0, 360.0));
    region(ui, left, "packs", |ui| {
        panel(ui, t, |ui| {
            heading(ui, t, "Voice packs");
            add_buttons(g, ui, t, Kind::Clips);
            ui.horizontal(|ui| {
                let id = ui.label(RichText::new(tr("Search")).color(t.muted)).id;
                ui.add(egui::TextEdit::singleline(&mut g.search).hint_text(tr("Search, or author:name")).desired_width(f32::INFINITY).margin(Vec2::new(8.0, 6.0))).labelled_by(id);
            });
            scroll(ui, "pack-list", |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                let mut any = false;
                for i in 0..g.packs.len() {
                    if g.packs[i].kind == Kind::Clips && g.packs[i].matches(&g.search) {
                        any = true;
                        let on = g.selected.contains(&i);
                        if pack_row(g, a, ui, t, i, on) {
                            if on && g.focus != Some(i) {
                                g.set_focus(Some(i));
                            } else {
                                g.toggle_pack(i);
                            }
                            g.refresh_dubs();
                        }
                    }
                }
                if !any {
                    muted(ui, t, "No packs match this search.");
                }
            });
        });
    });
    region(ui, right, "setup", |ui| scroll(ui, "setup-scroll", |ui| modes(g, a, ui, t)));
}

fn pack_choice(g: &mut Game, ui: &mut Ui, kind: Kind, seat: Option<usize>) {
    let cur = match seat {
        Some(s) => g.opts.seats[s].clone(),
        None => g.opts.chosen.get(&kind).cloned().unwrap_or_default(),
    };
    let mut val = cur.clone();
    let shown = g.find(kind, &cur).map_or(tr("Default").to_string(), |i| g.packs[i].name.clone());
    let list: Vec<(String, String)> = (0..g.packs.len()).filter(|&i| g.packs[i].kind == kind).map(|i| (g.pack_key(i), g.packs[i].name.clone())).collect();
    ui.horizontal(|ui| {
        let text = seat.map_or(tr(kind.label()).to_string(), |s| trf("Player {0}", &[&(s + 1)]));
        let id = label(ui, &text);
        egui::ComboBox::from_id_salt(("choice", kind, seat)).width(180.0).truncate().selected_text(shown).show_ui(ui, |ui| {
            ui.selectable_value(&mut val, String::new(), tr("Default"));
            for (k, n) in list {
                ui.selectable_value(&mut val, k, n);
            }
        })
        .response
        .labelled_by(id);
    });
    if val != cur {
        match seat {
            Some(s) => g.opts.seats[s] = val,
            None => {
                g.opts.chosen.insert(kind, val);
                g.update_music();
            }
        }
    }
}

fn modes(g: &mut Game, a: &mut Assets, ui: &mut Ui, t: &Theme) {
    let count = g.pool().len();
    let focus = g.focus.filter(|&i| i < g.packs.len());
    let dubbing = focus.is_some_and(|i| g.packs[i].is_scene());
    marquee(g, a, ui, 150.0, tr("Game Show"));
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        let go = if dubbing { ui.add_enabled_ui(count > 0, |ui| secondary(ui, "Game Show").clicked()).inner } else { primary(ui, t, "Game Show", count > 0) };
        if go {
            g.start(Mode::Show, None);
        }
        if ui.add_enabled_ui(count > 0, |ui| secondary(ui, "Practice").clicked()).inner {
            g.start(Mode::Practice, None);
        }
        if ui.add_enabled_ui(count > 0, |ui| secondary(ui, "Twitch Show").clicked()).inner {
            g.start_twitch();
        }
        if ui.add_enabled_ui(!g.busy, |ui| secondary(ui, "Dub a video").clicked()).inner {
            g.ask(Pick::NewScene, &clips::VIDEO_EXTENSIONS);
        }
    });
    if count == 0 {
        ui.colored_label(t.warn, tr(crate::game::NO_CLIPS));
    } else {
        muted(ui, t, trf("Clips: {0}", &[&count]));
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 20.0;
        stepper(ui, &mut g.opts.players, (1, MAX_PLAYERS as u32), "Players", "Fewer players", "More players");
        stepper(ui, &mut g.opts.rounds, (1, 50), "Rounds", "Fewer rounds", "More rounds");
        group(ui, "order", |ui| choice(ui, t, "order", &mut g.opts.order, &[(Order::Random, "Random"), (Order::InOrder, "In order"), (Order::Balanced, "Even per pack")]));
    });
    let tags = g.all_tags();
    if !tags.is_empty() {
        heading(ui, t, "Tags");
        chips(ui, t, &tags, &mut g.tags);
    }
    egui::CollapsingHeader::new(tr("Cast and stage")).id_salt("cast").show(ui, |ui| {
        for s in 0..(g.opts.players as usize).clamp(1, MAX_PLAYERS) {
            pack_choice(g, ui, Kind::Player, Some(s));
        }
        for k in [Kind::Judges, Kind::Host, Kind::Stage, Kind::Menu, Kind::Sounds] {
            pack_choice(g, ui, k, None);
        }
    });
    let Some(i) = focus else {
        muted(ui, t, "Choose a voice pack from the list.");
        return;
    };
    ui.add_space(8.0);
    panel(ui, t, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(&g.packs[i].name).font(stage::bold(20.0)));
            if !g.packs[i].text("authors").is_empty() {
                ui.label(RichText::new(g.packs[i].text("authors")).color(t.muted));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button(ui, "Edit") {
                    g.tab = 1;
                    g.edit_pack(i);
                }
                if !g.packs[i].saved() && button(ui, "Save pack") {
                    g.keep_pack(i);
                }
            });
        });
        if !g.packs[i].text("description").is_empty() {
            ui.scope(|ui| {
                ui.set_max_width(560.0);
                ui.label(g.packs[i].text("description").to_string());
            });
        }
        if dubbing {
            heading(ui, t, "Dub");
            ui.horizontal_wrapped(|ui| {
                if primary(ui, t, "Line by line", true) {
                    g.start(Mode::Dub, None);
                }
                if secondary(ui, "Freestyle").clicked() {
                    g.start(Mode::Freestyle, None);
                }
            });
            let cast = g.packs[i].characters();
            if !cast.is_empty() {
                chips(ui, t, &cast, &mut g.cast);
            }
            for d in g.saved_dubs.clone() {
                ui.horizontal(|ui| {
                    if small(ui, "Watch") {
                        g.watch_saved(&d);
                    }
                    ui.label(d.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default());
                });
            }
        }
        ui.add_space(4.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        for j in 0..g.packs[i].clips.len() {
            let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::hover());
            if !ui.is_rect_visible(row) {
                continue;
            }
            let mut line = ui.new_child(egui::UiBuilder::new().max_rect(row).id_salt(j).layout(Layout::left_to_right(Align::Center)));
            line.spacing_mut().item_spacing.x = 12.0;
            let (r, _) = line.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
            let p = &g.packs[i];
            let c = &p.clips[j];
            match a.image(p.clip_image(c), 96) {
                Some(tex) => stage::cover(line.painter(), &tex, r),
                None => {
                    line.painter().rect_filled(r, 8, t.control);
                    let c = r.center();
                    for (k, h) in [4.0, 9.0, 6.0].into_iter().enumerate() {
                        let x = c.x + (k as f32 - 1.0) * 6.0;
                        line.painter().line_segment([Pos2::new(x, c.y - h), Pos2::new(x, c.y + h)], stroke(3.0, t.muted));
                    }
                }
            }
            let go = small(&mut line, "Play");
            let c = &g.packs[i].clips[j];
            if let Some(b) = g.best.get(&(i, j)) {
                line.label(RichText::new(b.to_string()).font(stage::bold(14.0)).color(legible(t.good, t.card)));
            }
            line.add(egui::Label::new(if c.caption.is_empty() { c.title() } else { &c.caption }).truncate());
            if go {
                g.start(Mode::Practice, Some((i, j)));
            }
        }
    });
}

// ------------------------------------------------------------------ options

fn options(g: &mut Game, ui: &mut Ui, t: &Theme) {
    if g.wants_twitch {
        panel(ui, t, |ui| {
            heading(ui, t, "Twitch chat");
            ui.colored_label(legible(t.warn, t.card), tr("Enter a valid Twitch channel name."));
            muted(ui, t, "Off until you connect. The app only reads chat.");
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let go = primary(ui, t, "Twitch Show", !g.opts.channel.trim().is_empty());
                    let r = ui.add(egui::TextEdit::singleline(&mut g.opts.channel).hint_text(tr("Channel")).desired_width(f32::INFINITY).margin(Vec2::new(8.0, 6.0)));
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if go || enter {
                        g.tab = 0;
                        g.start_twitch();
                    }
                });
            });
        });
        ui.add_space(8.0);
    }
    scroll(ui, "options", |ui| {
        ui.columns(2, |c| {
            let o = &mut g.opts;
            panel(&mut c[0], t, |ui| {
                heading(ui, t, "Game");
                slider(ui, &mut o.countdown, (0.0, 5.0), "Countdown", " s");
                slider(ui, &mut o.extra_time, (0.0, 10.0), "Extra recording time", " s");
                slider(ui, &mut o.max_length, (2.0, clips::MAX_CLIP_SECONDS), "Longest clip", " s");
                slider(ui, &mut o.fresh_bias, (0.0, 100.0), "Prefer new clips", "%");
                slider(ui, &mut o.goal, (0.0, 5.0), "Votes needed to win alone", "");
                check(ui, &mut o.autoplay, "Play each clip automatically");
                check(ui, &mut o.replay_take, "Replay each take before judging");
                check(ui, &mut o.retakes, "Allow retakes in the game show");
                check(ui, &mut o.show_guide, "Show the guide while recording");
                check(ui, &mut o.show_captions, "Show captions");
                check(ui, &mut o.folder_tags, "Use folder names as tags");
                check(ui, &mut o.auto_save, "Save every take to disk");
                check(ui, &mut o.reduce_motion, "Reduce motion");
            });
            c[0].add_space(8.0);
            panel(&mut c[0], t, |ui| {
                heading(ui, t, "Scoring");
                for (v, l) in [(&mut o.judging.pitch, "Pitch"), (&mut o.judging.timing, "Timing"), (&mut o.judging.sound, "Sound")] {
                    ui.add(egui::Slider::new(v, 0.0..=100.0).text(tr(l)).max_decimals(0));
                }
                ui.add(egui::Slider::new(&mut o.judging.strictness, -1.0..=1.0).text(tr("Strictness")));
                check(ui, &mut o.judging.any_key, "Judge the melody in any key");
            });
            panel(&mut c[1], t, |ui| {
                heading(ui, t, "Volume");
                for (v, l) in [(&mut o.clip_volume, "Clips"), (&mut o.take_volume, "Your voice"), (&mut o.effect_volume, "Effects"), (&mut o.music_volume, "Music"), (&mut o.backing_volume, "Backing track")] {
                    slider(ui, v, (0.0, 100.0), l, "%");
                }
            });
            c[1].add_space(8.0);
            panel(&mut c[1], t, |ui| {
                heading(ui, t, "Dub");
                choice(ui, t, "dub-order", &mut o.dub_order, &[(Order::InOrder, "In order"), (Order::Random, "Random")]);
                check(ui, &mut o.dub_guide, "Show captions");
                check(ui, &mut o.dub_monitor, "Hear the original in freestyle (use headphones)");
                slider(ui, &mut o.mic_delay, (0.0, 0.6), "Microphone delay", " s");
            });
            c[1].add_space(8.0);
            let mut toggle_chat = false;
            panel(&mut c[1], t, |ui| {
                heading(ui, t, "Twitch chat");
                muted(ui, t, "Off until you connect. The app only reads chat.");
                field(ui, "Channel", &mut o.channel);
                match g.chat.as_ref().map(|c| c.state()) {
                    None => toggle_chat = button(ui, "Connect"),
                    Some(s) => {
                        ui.horizontal(|ui| {
                            toggle_chat = button(ui, if s == ChatState::Failed { "Connect" } else { "Disconnect" });
                            let (l, col) = match s {
                                ChatState::Connecting => ("Connecting…", t.warn),
                                ChatState::Connected => ("Connected", t.good),
                                ChatState::Failed => ("Could not connect", t.bad),
                            };
                            ui.colored_label(col, tr(l));
                        });
                    }
                }
                choice(ui, t, "voting", &mut o.voting, &[(Voting::Judges, "Judges"), (Voting::ChatPass, "Yes or no"), (Voting::ChatScore, "0–5")]);
                field(ui, "Yes words", &mut o.pass_words);
                field(ui, "No words", &mut o.fail_words);
                slider(ui, &mut o.vote_seconds, (5.0, 120.0), "Voting time", " s");
                slider(ui, &mut o.vote_idle, (0.0, 60.0), "Stop after silence", " s");
                ui.add(egui::Slider::new(&mut o.vote_limit, 0..=500).text(tr("Stop after votes")));
                check(ui, &mut o.chat_picks, "Let chat choose clips with !pick");
                slider(ui, &mut o.pick_seconds, (5.0, 90.0), "Time to choose", " s");
                check(ui, &mut o.submissions, "Let viewers offer packs with !pack");
            });
            if toggle_chat {
                g.toggle_chat();
            }
            c[1].add_space(8.0);
            if button(&mut c[1], "Reset options") {
                let (chosen, seats) = (g.opts.chosen.clone(), g.opts.seats.clone());
                g.opts = crate::game::Options { chosen, seats, ..Default::default() };
            }
        });
        g.update_music();
    });
    if !g.tags.is_empty() {
        let all = g.all_tags();
        g.tags.retain(|t| all.contains(t));
    }
}

// ------------------------------------------------------------------ editor

enum Edit {
    Pick(Pick, Vec<String>),
    Preview(std::path::PathBuf),
}

fn file_row(ui: &mut Ui, t: &Theme, label: &str, value: &mut String, pack: &Pack, what: Pick, exts: &[&str], out: &mut Option<Edit>) {
    ui.horizontal(|ui| {
        self::label(ui, label);
        if small(ui, "Choose…") {
            *out = Some(Edit::Pick(what, exts.iter().map(|e| e.to_string()).collect()));
        }
        if value.is_empty() {
            ui.label(RichText::new(tr("None")).color(t.muted));
            return;
        }
        if icon_button(ui, "×", "Clear") {
            value.clear();
            return;
        }
        if clips::is_media(Path::new(value.as_str())) && small(ui, "Play") {
            *out = pack.path(value).map(Edit::Preview);
        }
        ui.add(egui::Label::new(file_name(value)).truncate());
    });
}

fn slots(ui: &mut Ui, t: &Theme, list: &[Slot], props: &mut Props, pack: &Pack, judge: Option<usize>, out: &mut Option<Edit>) {
    for s in list {
        let exts: Vec<&str> = match s.field {
            Field::Image => IMAGE_EXTENSIONS.to_vec(),
            Field::Backdrop => backdrop_exts(),
            Field::Video => clips::VIDEO_EXTENSIONS.to_vec(),
            Field::Model => MODEL_EXTENSIONS.to_vec(),
            Field::Sound => clips::EXTENSIONS.to_vec(),
            _ => Vec::new(),
        };
        ui.push_id(s.key, |ui| match s.field {
            Field::Text | Field::Long => {
                let mut v = props.text(s.key).to_string();
                let changed = if s.field == Field::Long {
                    let id = ui.label(tr(s.label)).id;
                    ui.add(egui::TextEdit::multiline(&mut v).desired_rows(2).desired_width(f32::INFINITY)).labelled_by(id).changed()
                } else {
                    field(ui, s.label, &mut v)
                };
                if changed {
                    props.set_text(s.key, &v);
                }
            }
            Field::Color(d) => {
                let mut c = props.color(s.key, d);
                ui.horizontal(|ui| {
                    let id = label(ui, s.label);
                    if ui.color_edit_button_srgb(&mut c).labelled_by(id).changed() {
                        props.set_color(s.key, c);
                    }
                });
            }
            Field::Number(lo, hi, d) => {
                let mut v = props.num(s.key, d);
                if slider(ui, &mut v, (lo, hi), s.label, "") {
                    props.set_num(s.key, v);
                }
            }
            Field::Flag(d) => {
                let mut v = props.flag(s.key, d);
                if check(ui, &mut v, s.label) {
                    props.set_flag(s.key, v);
                }
            }
            _ => {
                let mut v = props.text(s.key).to_string();
                file_row(ui, t, s.label, &mut v, pack, Pick::Prop(judge, s.key.into()), &exts, out);
                props.set_text(s.key, &v);
            }
        });
    }
}

fn editor(g: &mut Game, a: &mut Assets, ui: &mut Ui, t: &Theme) {
    ui.horizontal_wrapped(|ui| {
        for k in Kind::ALL {
            if chip(ui, t, k.label(), g.editor.kind == k) && g.editor.kind != k {
                g.save_all();
                g.editor.kind = k;
                g.editor.pack = None;
                if let Some(i) = g.packs.iter().position(|p| p.kind == k) {
                    g.edit_pack(i);
                }
            }
        }
    });
    if g.editor.pack.is_none() {
        let k = g.editor.kind;
        if let Some(i) = g.focus.filter(|&i| g.packs.get(i).is_some_and(|p| p.kind == k)).or_else(|| g.packs.iter().position(|p| p.kind == k)) {
            g.edit_pack(i);
        }
    }
    let k = g.editor.kind;
    if k != Kind::Clips {
        ui.horizontal_wrapped(|ui| {
            if k == Kind::Player {
                for s in 0..MAX_PLAYERS {
                    ui.scope(|ui| pack_choice(g, ui, k, Some(s)));
                }
            } else {
                ui.scope(|ui| pack_choice(g, ui, k, None));
            }
        });
        ui.add_space(4.0);
    }
    let (left, right) = columns(ui, 300.0);
    region(ui, left, "ed-list", |ui| {
        panel(ui, t, |ui| {
            add_buttons(g, ui, t, k);
            scroll(ui, "ed-packs", |ui| {
                for i in 0..g.packs.len() {
                    if g.packs[i].kind == k && pack_row(g, a, ui, t, i, g.editor.pack == Some(i)) {
                        g.edit_pack(i);
                    }
                }
            });
        });
    });
    let Some(i) = g.editor.pack.filter(|&i| i < g.packs.len()) else {
        region(ui, right, "ed-empty", |ui| {
            ui.add_space(24.0);
            heading(ui, t, k.label());
            muted(ui, t, "Create a pack or import a folder to start customizing.");
            ui.add_space(8.0);
            if primary(ui, t, "New pack", true) {
                g.new_pack(k);
            }
        });
        return;
    };
    let mut out = None;
    region(ui, right, "ed-body", |ui| scroll(ui, "ed-scroll", |ui| edit_body(g, a, ui, t, i, &mut out)));
    match out {
        Some(Edit::Pick(w, e)) => g.ask(w, &e.iter().map(String::as_str).collect::<Vec<_>>()),
        Some(Edit::Preview(p)) => g.preview_file(p),
        None => {}
    }
}

fn edit_body(g: &mut Game, a: &mut Assets, ui: &mut Ui, t: &Theme, i: usize, out: &mut Option<Edit>) {
    let mut gone = false;
    panel(ui, t, |ui| {
        ui.horizontal_wrapped(|ui| {
            let id = ui.label(tr("Name")).id;
            ui.add(egui::TextEdit::singleline(&mut g.packs[i].name).font(stage::bold(17.0)).desired_width(240.0).margin(Vec2::new(8.0, 5.0))).labelled_by(id);
            let kind = g.packs[i].kind;
            if kind != Kind::Clips {
                let key = g.pack_key(i);
                let used = if kind == Kind::Player { g.opts.seats.contains(&key) } else { g.opts.chosen.get(&kind) == Some(&key) };
                if used {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                    let c = legible(t.good, t.card);
                    stage::tick_mark(ui.painter(), r.center(), 12.0, c);
                    ui.colored_label(c, tr("In use"));
                } else if button(ui, "Use") {
                    if kind == Kind::Player {
                        g.opts.seats[0] = key;
                    } else {
                        g.opts.chosen.insert(kind, key);
                    }
                    g.save_all();
                    g.update_music();
                }
            }
            if button(ui, if g.packs[i].saved() { "Duplicate" } else { "Save pack" }) {
                g.keep_pack(i);
                gone = g.editor.pack != Some(i);
            }
            if button(ui, "Export") {
                g.ask(Pick::Export, &[]);
            }
            if button(ui, "Share as .zip") {
                g.ask(Pick::Share, &["zip"]);
            }
            if !g.editor.confirm_delete && button(ui, "Delete") {
                g.editor.confirm_delete = true;
            }
        });
        if g.editor.confirm_delete && !gone {
            ui.horizontal_wrapped(|ui| {
                ui.label(trf("Delete {0}? This can't be undone.", &[&g.packs[i].name]));
                if filled(ui, t, "Delete forever", tone::NO, Color32::WHITE, true) {
                    g.delete_pack(i);
                    gone = true;
                } else if button(ui, "Keep pack") {
                    g.editor.confirm_delete = false;
                }
            });
        }
    });
    if gone || i >= g.packs.len() {
        return;
    }
    ui.add_space(8.0);
    let kind = g.packs[i].kind;
    let snap = Pack { clips: Vec::new(), ..g.packs[i].clone() };
    if kind == Kind::Clips {
        clip_editor(g, a, ui, t, i, &snap, out);
        ui.add_space(8.0);
    } else {
        preview(g, a, ui, t, &snap);
        ui.add_space(8.0);
    }
    panel(ui, t, |ui| {
        heading(ui, t, "Pack settings");
        slots(ui, t, kind.slots(), &mut g.packs[i].props, &snap, None, out);
        if kind == Kind::Clips {
            // A cleared scene file shouldn't come back as a clip.
            for k in ["video", "backing"] {
                let old = snap.text(k);
                let p = &mut g.packs[i];
                if !old.is_empty() && p.text(k).is_empty() && !p.clips.iter().any(|c| c.file == old) {
                    p.ignored.push(old.to_string());
                }
            }
        }
        if kind == Kind::Clips && snap.file("video").is_some() {
            if g.editor.confirm_cut {
                ui.horizontal_wrapped(|ui| {
                    ui.label(tr("Replace the lines cut from this video?"));
                    if filled(ui, t, "Replace lines", tone::NO, Color32::WHITE, true) {
                        g.find_lines();
                    } else if button(ui, "Cancel") {
                        g.editor.confirm_cut = false;
                    }
                });
            } else if ui.add_enabled(!g.busy, egui::Button::new(tr("Cut the video into lines"))).clicked() {
                g.find_lines();
            }
        }
    });
    ui.add_space(8.0);
    match kind {
        Kind::Judges => panel(ui, t, |ui| {
            heading(ui, t, "Judges");
            ui.horizontal_wrapped(|ui| {
                for j in 0..g.packs[i].judges.len() {
                    if chip(ui, t, &g.packs[i].judges[j].name, g.editor.judge == j) {
                        g.editor.judge = j;
                    }
                }
                if g.packs[i].judges.len() < MAX_JUDGES && icon_button(ui, "+", "Add judge") {
                    let n = g.packs[i].judges.len();
                    g.packs[i].judges.push(Pack::builtin(Kind::Judges).judges.swap_remove(n));
                    g.editor.judge = n;
                }
                if g.packs[i].judges.len() > 1 && small(ui, "Remove") {
                    let j = g.editor.judge.min(g.packs[i].judges.len() - 1);
                    g.packs[i].judges.remove(j);
                    g.editor.judge = j.saturating_sub(1);
                }
            });
            let j = g.editor.judge;
            if let Some(jd) = g.packs[i].judges.get_mut(j) {
                field(ui, "Name", &mut jd.name);
                ui.push_id(j, |ui| slots(ui, t, JUDGE_SLOTS, &mut jd.props, &snap, Some(j), out));
            }
        }),
        Kind::Player | Kind::Host => panel(ui, t, |ui| {
            heading(ui, t, "Reactions");
            ui.horizontal_wrapped(|ui| {
                for (e, (_, l)) in EVENTS.iter().enumerate() {
                    if chip(ui, t, l, g.editor.event == e) {
                        g.editor.event = e;
                    }
                }
            });
            let e = g.editor.event.min(EVENTS.len() - 1);
            let props = &mut g.packs[i].props;
            if kind == Kind::Host {
                let mut v = props.text(EVENTS[e].0).to_string();
                if ui.add(egui::TextEdit::multiline(&mut v).hint_text(tr(HOST_LINES[e])).desired_rows(2).desired_width(f32::INFINITY)).changed() {
                    props.set_text(EVENTS[e].0, &v);
                }
                muted(ui, t, "Use {player} and {score} to fill in the player's name and score.");
            }
            let mut v = props.text(EVENT_SOUNDS[e]).to_string();
            file_row(ui, t, "Sound", &mut v, &snap, Pick::Prop(None, EVENT_SOUNDS[e].into()), &clips::EXTENSIONS, out);
            props.set_text(EVENT_SOUNDS[e], &v);
        }),
        Kind::Sounds => panel(ui, t, |ui| {
            heading(ui, t, "Soundboard");
            muted(ui, t, "Chat triggers a sound when its first word matches a keyword.");
            if button(ui, "Add sounds") {
                *out = Some(Edit::Pick(Pick::Sounds, clips::EXTENSIONS.map(String::from).to_vec()));
            }
            let mut drop = None;
            for (k, s) in g.packs[i].sounds.iter_mut().enumerate() {
                ui.push_id(k, |ui| {
                    ui.horizontal(|ui| {
                        if small(ui, "Play") {
                            *out = snap.path(&s.file).map(Edit::Preview);
                        }
                        ui.add_sized([120.0, 20.0], egui::Label::new(file_name(&s.file)).truncate());
                        let id = ui.id().with("kw");
                        let mut text = ui.data_mut(|d| d.get_temp::<String>(id)).unwrap_or_else(|| s.keywords.join(", "));
                        let r = ui.add(egui::TextEdit::singleline(&mut text).hint_text(tr("Keywords")).desired_width(180.0));
                        if r.changed() {
                            s.keywords = packs::split_list(&text);
                        }
                        ui.data_mut(|d| if r.has_focus() { d.insert_temp(id, text) } else { d.remove::<String>(id) });
                        check(ui, &mut s.exact, "Exact");
                        if icon_button(ui, "×", "Remove") {
                            drop = Some(k);
                        }
                    });
                });
            }
            if let Some(k) = drop {
                let gone = g.packs[i].sounds.remove(k);
                if !g.packs[i].sounds.iter().any(|s| s.file == gone.file) {
                    g.packs[i].ignored.push(gone.file);
                }
            }
        }),
        _ => {}
    }
}

fn preview(g: &mut Game, a: &mut Assets, ui: &mut Ui, t: &Theme, p: &Pack) {
    if p.kind == Kind::Sounds {
        return;
    }
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, (w * 0.45).clamp(240.0, 360.0)), Sense::hover());
    let ctx = ui.ctx().clone();
    let pt = ui.painter_at(r);
    if p.kind == Kind::Menu {
        pt.rect_filled(r, 8, if p.flag("custom_colors") { rgb(p.color("panel")) } else { t.bg });
        if let Some(bg) = a.backdrop(&ctx, "preview", p.file("backdrop"), g.now()) {
            stage::cover(&pt, &bg, r);
        }
        match a.image(p.file("logo"), 600) {
            Some(l) => stage::contain(&pt, &l, r.shrink(50.0)),
            None => {
                let title = if p.text("title").is_empty() { tr("Clip Match") } else { p.text("title") };
                pt.text(r.center(), Align2::CENTER_CENTER, title, stage::display(28.0), if p.flag("custom_colors") { rgb(p.color("text")) } else { t.text });
            }
        }
        pt.rect_filled(Rect::from_center_size(r.center_bottom() - Vec2::new(0.0, 26.0), Vec2::new(120.0, 28.0)), 14, if p.flag("custom_colors") { rgb(p.color("color")) } else { t.accent });
        if let Some(o) = a.image(p.file("overlay"), 1600) {
            pt.image(o.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
        return;
    }
    // Borrow the real stage so the preview matches play.
    let saved = (g.opts.chosen.clone(), g.opts.seats.clone());
    let key = g.editor.pack.map(|i| g.pack_key(i)).unwrap_or_default();
    if p.kind == Kind::Player {
        g.opts.seats[0] = key;
    } else {
        g.opts.chosen.insert(p.kind, key);
    }
    let s = g.preview_session();
    stage::draw(g, &s, a, &ctx, &pt, r, false);
    (g.opts.chosen, g.opts.seats) = saved;
}

fn clip_editor(g: &mut Game, a: &mut Assets, ui: &mut Ui, t: &Theme, i: usize, snap: &Pack, out: &mut Option<Edit>) {
    panel(ui, t, |ui| {
        heading(ui, t, "Clips");
        if g.packs[i].clips.is_empty() {
            muted(ui, t, "Add your own voice or movie clips, or drop files and folders here.");
            return;
        }
        egui::ScrollArea::vertical().id_salt("ed-clips").max_height(130.0).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for j in 0..g.packs[i].clips.len() {
                    let name: String = g.packs[i].clips[j].title().chars().take(28).collect();
                    if chip(ui, t, &name, g.editor.clip == j) {
                        g.store(i);
                        g.edit_clip(j);
                    }
                }
            });
        });
        ui.separator();
        trimmer(g, ui, t);
        let j = g.editor.clip;
        let Some(c) = g.packs[i].clips.get_mut(j) else { return };
        let mut name = c.title().to_string();
        if field(ui, "Name", &mut name) {
            c.name = name;
        }
        let id = ui.label(tr("Caption")).id;
        ui.add(egui::TextEdit::multiline(&mut c.caption).desired_rows(2).desired_width(f32::INFINITY)).labelled_by(id);
        if field(ui, "Tags", &mut g.editor.tags) {
            c.tags = packs::split_list(&g.editor.tags);
        }
        ui.horizontal(|ui| {
            if let Some(img) = a.image(snap.clip_image(c), 128) {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(48.0), Sense::hover());
                stage::contain(ui.painter(), &img, r);
            }
            file_row(ui, t, "Image", &mut c.image, snap, Pick::ClipImage, &IMAGE_EXTENSIONS, out);
        });
        egui::CollapsingHeader::new(tr("Dub")).id_salt("ed-dub").default_open(!c.times.is_empty()).show(ui, |ui| {
            if field(ui, "Scene times (s)", &mut g.editor.times) {
                c.times = packs::parse_times(&g.editor.times);
            }
            ui.horizontal_wrapped(|ui| {
                let guess = packs::time_in_name(c.title()).or(c.trimmed().then_some(c.start));
                if let Some(v) = guess {
                    if small(ui, "Fill in time") {
                        c.times = vec![v];
                        g.editor.times = format!("{v:.2}");
                    }
                }
            });
            field(ui, "Character", &mut c.character);
            check(ui, &mut c.dub_only, "Only in dub mode");
        });
        ui.horizontal(|ui| {
            if button(ui, "Another clip from this file") {
                g.split_clip();
            }
            if button(ui, "Remove") {
                g.remove_clip();
            }
        });
    });
}

fn trimmer(g: &mut Game, ui: &mut Ui, t: &Theme) {
    if g.editor.loading.is_some() {
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 80.0), Sense::hover());
        ui.painter().rect_filled(r, 8, t.inset);
        ui.put(Rect::from_center_size(r.center(), Vec2::splat(24.0)), egui::Spinner::new());
        return;
    }
    let Some((path, src, wave)) = &g.editor.source else { return };
    let (path, len, off, more) = (path.clone(), src.seconds(), src.offset, src.has_more());
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 80.0), Sense::click_and_drag());
    let resp = resp.on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
    let (mut a, mut b) = g.editor.range;
    let x = |s: f64| r.left() + (s / len) as f32 * r.width();
    let at = |px: f32| (((px - r.left()) / r.width()).clamp(0.0, 1.0) as f64) * len;
    let id = resp.id.with("anchor");
    let mut changed = false;
    if let Some(pos) = resp.interact_pointer_pos() {
        let v = at(pos.x);
        if resp.drag_started() {
            let start = ui.input(|i| i.pointer.press_origin()).map_or(pos.x, |o| o.x);
            let anchor = if (start - x(a)).abs() < 10.0 { b } else if (start - x(b)).abs() < 10.0 { a } else { at(start) };
            ui.data_mut(|d| d.insert_temp(id, anchor));
        }
        if resp.dragged() {
            if let Some(anchor) = ui.data(|d| d.get_temp::<f64>(id)) {
                let v = v.clamp(anchor - clips::MAX_CLIP_SECONDS, anchor + clips::MAX_CLIP_SECONDS);
                (a, b) = (anchor.min(v), anchor.max(v));
                changed = true;
            }
        } else if resp.clicked() {
            (a, b) = (v, v + (b - a));
            changed = true;
        }
    }
    let p = ui.painter_at(r);
    p.rect_filled(r, 6, t.inset);
    p.rect_filled(Rect::from_min_max(Pos2::new(x(a), r.top()), Pos2::new(x(b), r.bottom())), 0, alpha(t.accent, 0.2));
    let top = wave.iter().copied().fold(0.05, f32::max);
    for (k, v) in wave.iter().enumerate() {
        let s = (k as f64 + 0.5) / wave.len() as f64 * len;
        let h = (v / top * r.height() * 0.45).max(0.5);
        p.line_segment([Pos2::new(x(s), r.center().y - h), Pos2::new(x(s), r.center().y + h)], stroke(1.5, if s >= a && s <= b { t.accent } else { t.faint }));
    }
    for e in [a, b] {
        p.line_segment([Pos2::new(x(e), r.top()), Pos2::new(x(e), r.bottom())], stroke(2.0, t.accent));
    }
    if let Some(pos) = g.mixer.position(MAIN) {
        let px = x(a + pos);
        p.line_segment([Pos2::new(px, r.top()), Pos2::new(px, r.bottom())], stroke(2.0, t.text));
    }
    let mut jump = None;
    ui.horizontal_wrapped(|ui| {
        if button(ui, if g.mixer.position(MAIN).is_some() { "Stop" } else { "Listen" }) {
            g.preview_range();
        }
        for (label, v) in [("Start", &mut a), ("End", &mut b)] {
            ui.label(tr(label));
            let mut shown = *v + off;
            if ui.add(egui::DragValue::new(&mut shown).speed(0.02).range(off..=off + len).fixed_decimals(2).suffix(" s")).changed() {
                *v = shown - off;
                changed = true;
            }
        }
        ui.label(RichText::new(format!("{:.1} s", b - a)).font(stage::bold(14.0)).color(t.muted));
        if off > 0.0 && button(ui, "Earlier") {
            jump = Some((off - 120.0).max(0.0));
        }
        if more && button(ui, "Later") {
            jump = Some(off + 120.0);
        }
    });
    if changed {
        g.set_range(a, b);
    }
    if let Some(o) = jump {
        g.load_source(path, o);
    }
}

// ------------------------------------------------------------------ play

fn play(g: &mut Game, a: &mut Assets, ui: &mut Ui, t: &Theme) {
    let full = ui.max_rect();
    let ctx = ui.ctx().clone();
    let Some(s) = &g.session else { return };
    let (mode, phase) = (s.mode, s.phase);

    let top = Rect::from_min_size(full.min, Vec2::new(full.width(), 36.0));
    let mut leave = false;
    let mut jump = None;
    let mut wrap = false;
    let seq = Seq { t: s.age(g.now()) as f32, calm: g.opts.reduce_motion };
    let sure = g.leaving.is_some();
    let (mut stay, mut confirm) = (false, false);
    region(ui, top, "play-top", |ui| {
        ui.horizontal_centered(|ui| {
            if sure {
                ui.label(tr("Leave and lose this game's progress?"));
                confirm = filled(ui, t, "Leave", tone::NO, Color32::WHITE, true);
                stay = button(ui, "Keep playing");
                return;
            }
            leave = button(ui, "Leave");
            ui.add_space(8.0);
            let (title, extra) = match mode {
                Mode::Show => (trf("Round {0}/{1}", &[&(s.round() + 1).min(s.rounds()), &s.rounds()]), s.players[s.seat()].name.clone()),
                Mode::Practice => (tr("Practice").to_string(), format!("{}/{}", s.turn + 1, s.queue.len())),
                Mode::Dub => (tr("Dub").to_string(), format!("{}/{}", s.turn + 1, s.queue.len())),
                Mode::Freestyle => (tr(if s.cinema { "Watch" } else { "Freestyle" }).to_string(), String::new()),
            };
            ui.label(RichText::new(title).font(stage::display(20.0)).color(legible(t.accent, t.bg)));
            if !extra.is_empty() {
                ui.label(RichText::new(extra).font(stage::bold(16.0)));
            }
            if let Some((_, c)) = s.current().and_then(|id| g.clip(id)).filter(|_| !s.cinema && mode != Mode::Freestyle) {
                ui.add(egui::Label::new(RichText::new(c.title()).color(t.muted)).truncate());
            }
        });
    });

    let dub_strip = mode == Mode::Dub && s.scene.is_some();
    let foot_h = if dub_strip { 156.0 } else { 116.0 };
    let guide_h = if mode == Mode::Freestyle && phase != Phase::Recording { 0.0 } else { (full.height() * 0.18).clamp(84.0, 140.0) };
    let foot = Rect::from_min_max(Pos2::new(full.left(), full.bottom() - foot_h), full.max);
    let guide = Rect::from_min_max(Pos2::new(full.left(), foot.top() - guide_h - 8.0), Pos2::new(full.right(), foot.top() - 8.0));
    let view = Rect::from_min_max(Pos2::new(full.left(), top.bottom() + 6.0), Pos2::new(full.right(), guide.top() - 8.0));
    stage::draw(g, s, a, &ctx, ui.painter(), view, true);
    if guide_h > 0.0 {
        stage::guide(g, s, ui.painter(), guide, t);
    }

    let mut act: Option<fn(&mut Game)> = None;
    let mut ask = None;
    region(ui, foot, "play-foot", |ui| {
        if dub_strip {
            egui::ScrollArea::horizontal().id_salt("dub-lines").show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (k, c) in s.queue.iter().enumerate() {
                        let done = s.dubs.contains_key(&c.1);
                        let on = k == s.turn && phase != Phase::Finished;
                        let label = (k + 1).to_string();
                        let hit = if done && !on {
                            let fill = mix(t.bg, t.good, 0.2);
                            let ink = legible(t.good, fill);
                            let r = ui.add(egui::Button::new(RichText::new(format!("    {label}")).color(ink)).fill(fill).stroke(stroke(1.0, ink)).corner_radius(14).min_size(Vec2::new(32.0, 28.0)));
                            stage::tick_mark(ui.painter(), r.rect.left_center() + Vec2::new(16.0, 0.0), 10.0, ink);
                            motion::feedback(ui, t, &r, 14);
                            r.clicked()
                        } else {
                            chip(ui, t, &label, on)
                        };
                        if hit {
                            jump = Some(k);
                        }
                    }
                });
            });
        }
        ui.horizontal_wrapped(|ui| {
            let mut main = |ui: &mut Ui, l: &str| {
                if primary(ui, t, l, true) {
                    act = Some(Game::primary);
                }
            };
            match phase {
                Phase::Loading | Phase::Judging => {
                    ui.spinner();
                    muted(ui, t, if phase == Phase::Loading { "Loading…" } else { "Judging…" });
                }
                Phase::Intro => main(ui, "Start"),
                Phase::Countdown => {
                    muted(ui, t, "Get ready…");
                }
                Phase::Recording => {
                    if filled(ui, t, "Stop", tone::NO, Color32::WHITE, true) {
                        act = Some(Game::finish_recording);
                    }
                    ui.label(RichText::new(format!("{} / {}", packs::format_time(g.position()), packs::format_time(g.record_limit()))).font(stage::bold(14.0)).color(t.muted));
                }
                Phase::Ready | Phase::Listening | Phase::Replay => {
                    if g.can_record() {
                        main(ui, "Record");
                    } else {
                        main(ui, "Skip");
                    }
                }
                Phase::Voting | Phase::Choosing => main(ui, "End voting"),
                Phase::Watching => main(ui, "Stop"),
                Phase::Result => main(ui, if mode == Mode::Practice { "Try again" } else { "Next" }),
                Phase::Finished if s.is_dub() => main(ui, "Watch"),
                Phase::Finished => {
                    if primary(ui, t, "Play again", true) {
                        act = Some(Game::again);
                    }
                }
            }
            let idle = matches!(phase, Phase::Ready | Phase::Result);
            if idle && s.clip.is_some() && secondary(ui, "Listen").on_hover_text("L").clicked() {
                act = Some(Game::listen);
            }
            if phase == Phase::Result {
                if secondary(ui, "Replay").on_hover_text("R").clicked() {
                    act = Some(Game::replay);
                }
                if mode == Mode::Practice {
                    if secondary(ui, "Next").on_hover_text("N").clicked() {
                        act = Some(Game::next);
                    }
                } else if g.can_record() && secondary(ui, "Try again").clicked() {
                    act = Some(Game::record);
                }
                if mode != Mode::Dub && secondary(ui, "Save").clicked() {
                    ask = Some(Pick::SaveTake);
                }
            }
            if phase == Phase::Ready && matches!(mode, Mode::Practice | Mode::Dub) && secondary(ui, "Skip").clicked() {
                act = Some(Game::next);
            }
            if mode == Mode::Dub && idle && !s.dubs.is_empty() {
                wrap = secondary(ui, "Finish").clicked();
            }
            if phase == Phase::Finished && s.is_dub() {
                if !s.cinema && secondary(ui, "Keep dub").clicked() {
                    act = Some(Game::keep_dub);
                }
                if secondary(ui, "Export").clicked() {
                    ask = Some(Pick::SaveDub);
                }
                if mode == Mode::Freestyle && !s.cinema && secondary(ui, "Try again").clicked() {
                    act = Some(|g| g.start(Mode::Freestyle, None));
                }
            }
        });
        if !g.offers.is_empty() {
            ui.colored_label(legible(t.accent, t.bg), trf("Packs from viewers waiting: {0}", &[&g.offers.len()]));
        }
        // Hold the breakdown back so it doesn't give away the judges' votes.
        let wait = if mode == Mode::Show { (crate::game::REVEAL_STEP * s.votes.len() as f64) as f32 } else { 0.0 };
        let after = Seq { t: seq.t - wait, ..seq };
        if let Some(e) = s.error {
            ui.colored_label(legible(t.warn, t.bg), tr(e));
        } else if let Some(k) = s.take.as_ref().filter(|k| phase == Phase::Result && after.t >= 0.0 && !k.features.is_empty()) {
            ui.multiply_opacity(after.fade(0.0, motion::POP));
            ui.horizontal_wrapped(|ui| {
                if mode != Mode::Show {
                    ui.label(RichText::new(tr(clips::verdict(k.score.total))).font(stage::bold(17.0)).color(legible(t.accent, t.bg)));
                }
                ui.label(RichText::new(format!("{}/100", k.score.total)).font(stage::bold(14.0)).color(t.text));
                for (l, v) in [("Pitch", k.score.pitch), ("Timing", Some(k.score.timing)), ("Sound", Some(k.score.sound))] {
                    if let Some(v) = v {
                        ui.add_space(8.0);
                        ui.label(tr(l));
                        let (r, _) = ui.allocate_exact_size(Vec2::new(70.0, 8.0), Sense::hover());
                        ui.painter().rect_filled(r, 4, t.track());
                        let col = if v >= 70 { t.good } else if v >= 40 { t.warn } else { t.bad };
                        let grow = after.travel(0.0, motion::REVEAL, motion::enter);
                        ui.painter().rect_filled(Rect::from_min_size(r.min, Vec2::new(r.width() * v as f32 / 100.0 * grow, 8.0)), 4, col);
                        ui.label(RichText::new(v.to_string()).font(stage::bold(14.0)).color(t.muted));
                    }
                }
            });
            muted(ui, t, k.score.tip);
        } else if phase == Phase::Ready {
            muted(ui, t, "Press Space to record.");
        }
    });
    if confirm {
        g.close_requested = g.leaving == Some(true);
        g.quit();
        g.refresh_dubs();
        ctx.request_repaint();
    } else if leave {
        g.request_leave(false);
    } else if stay {
        g.leaving = None;
    } else if wrap {
        g.finish_dub();
    } else if let Some(k) = jump {
        g.goto(k);
    } else if let Some(f) = act {
        f(g);
    } else if let Some(w) = ask {
        g.ask(w, &["wav"]);
    }
}

/// Keyboard control inside the game.
pub fn key(g: &mut Game, k: egui::Key) {
    match k {
        egui::Key::Space => g.primary(),
        egui::Key::L => g.listen(),
        egui::Key::R => g.replay(),
        egui::Key::N if matches!(g.phase(), Some(Phase::Result)) || (g.phase() == Some(Phase::Ready) && g.session.as_ref().is_some_and(|s| matches!(s.mode, Mode::Practice | Mode::Dub))) => g.next(),
        _ => {}
    }
}
