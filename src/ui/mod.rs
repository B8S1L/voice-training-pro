//! Top-level layout and the main window chrome.

pub mod game;
pub mod game_stage;
pub mod motion;
pub mod harmonics;
pub mod history_modal;
pub mod pitch_view;
pub mod playback;
pub mod prompts_drawer;
pub mod settings_drawer;
pub mod shortcuts;
pub mod sidebar;
pub mod spectrogram;
pub mod spectrum;
pub mod widgets;

use eframe::egui::{self, Align, Align2, Context, Layout, Pos2, Rect, RichText, Sense, Ui, UiBuilder, Vec2};

use crate::app::{App, Drawer, View};
use crate::dsp::{coaching_cue, SPECTROGRAM_CEILINGS};
use crate::themes::{alpha, Theme, THEMES};
use pitch_view::PitchOverlay;
use widgets::*;

pub fn hz_or_dash(v: f32) -> String {
    if v > 0.0 { format!("{v:.0}") } else { "—".into() }
}

pub fn khz(hz: f64) -> Label {
    if hz >= 1000.0 { label!("{}k", hz / 1000.0) } else { label!("{hz:.0}") }
}

pub fn region<R>(ui: &mut Ui, rect: Rect, id: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect).id_salt(id).layout(Layout::top_down(Align::Min)));
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    add(&mut child)
}

fn panel(ui: &Ui, t: &Theme, rect: Rect) {
    ui.painter().rect(rect, 12, t.card, stroke(1.0, t.line(1.0)), egui::StrokeKind::Inside);
}

/// Smallest logical size the layout is designed for.
const FIT: Vec2 = Vec2::new(900.0, 640.0);
/// Below this width the side cards move under the graph.
pub const SIDE_BY_SIDE: f32 = 800.0;

/// Zoom that keeps the layout usable on small or heavily scaled screens.
pub fn fit_zoom(window: Vec2, preferred: f32) -> f32 {
    let fit = (window.x / FIT.x).min(window.y / FIT.y);
    // Never shrink below 80% so text stays readable.
    let z = preferred.min(fit.max(0.8));
    (z * 100.0 + 1e-3).floor() / 100.0
}

pub fn apply_zoom(app: &App, ctx: &Context) {
    let current = ctx.zoom_factor();
    let window = ctx.content_rect().size() * current;
    if window.x <= 0.0 || window.y <= 0.0 {
        return;
    }
    let z = fit_zoom(window, app.ui_scale);
    if (z - current).abs() > 0.005 {
        ctx.set_zoom_factor(z);
    }
}

pub fn draw(app: &mut App, ctx: &Context) {
    crate::i18n::set(app.language);
    let t = app.t();
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !app.confirm_wipe && app.error.is_none() {
        app.drawer = None;
    }
    shortcuts::handle(app, ctx);
    egui::CentralPanel::default().frame(egui::Frame::new().fill(t.bg)).show(ctx, |ui| {
        let full = ui.max_rect();
        let status = Rect::from_min_max(Pos2::new(full.left() + 14.0, full.bottom() - 22.0), Pos2::new(full.right() - 14.0, full.bottom()));
        if status_bar(app, ui, status) {
            app.drawer = Some(Drawer::Settings);
            app.updater.reveal = true;
        }
        let area = Rect::from_min_max(full.min + Vec2::new(14.0, 10.0), Pos2::new(full.right() - 14.0, status.top() - 4.0));
        let narrow = area.width() < 960.0;
        let stacked = area.width() < SIDE_BY_SIDE;
        let compact = area.height() < 760.0;
        let short = area.height() < 640.0;

        let header = Rect::from_min_size(area.min, Vec2::new(area.width(), 40.0));
        region(ui, header, "header", |ui| header_bar(app, ui, narrow));

        if app.game.open {
            let body = Rect::from_min_max(Pos2::new(full.left(), header.bottom() + 6.0), Pos2::new(full.right(), status.top()));
            app.game_moving = game::show(&mut app.game, &mut app.game_assets, ui, body, t);
            if app.game_moving {
                ctx.request_repaint_after(std::time::Duration::from_millis(30));
            }
            drawers(app, ctx, body.shrink2(Vec2::new(14.0, 0.0)), body.bottom());
        } else {
            training(app, ctx, ui, area, header, stacked, compact, short);
        }
    });
    modals(app, ctx);
}

fn training(app: &mut App, ctx: &Context, ui: &mut Ui, area: Rect, header: Rect, stacked: bool, compact: bool, short: bool) {
    let t = app.t();

    let read_h = if short { 100.0 } else if compact { 108.0 } else { 124.0 };
    let reads = Rect::from_min_size(Pos2::new(area.left(), header.bottom() + 8.0), Vec2::new(area.width(), read_h));
    panel(ui, t, reads);
    readouts(app, ui, reads.shrink2(Vec2::new(16.0, if compact { 7.0 } else { 10.0 })));

    let body = Rect::from_min_max(Pos2::new(area.left(), reads.bottom() + 10.0), area.max);
    let play_top = if stacked {
        // Keep the graph usable while leaving a hint of the cards below.
        let main_h = (body.height() - 70.0).clamp(playback::height(body.width()) + 260.0, 620.0);
        region(ui, body, "narrow-body", |ui| {
            egui::ScrollArea::vertical().id_salt("narrow-scroll").auto_shrink(false).show(ui, |ui| {
                let (main, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), main_h), Sense::hover());
                main_column(app, ui, main);
                ui.add_space(10.0);
                sidebar::show_row(app, ui);
            });
        });
        body.bottom()
    } else {
        let side_w = if body.width() < 960.0 { 250.0 } else if body.width() < 1100.0 { 270.0 } else if body.width() < 1200.0 { 290.0 } else { 320.0 };
        let side = Rect::from_min_max(Pos2::new(body.right() - side_w, body.top()), body.max);
        region(ui, side, "sidebar", |ui| sidebar::show(app, ui));
        let main = Rect::from_min_max(body.min, Pos2::new(side.left() - 10.0, body.bottom()));
        main_column(app, ui, main)
    };
    drawers(app, ctx, body, play_top);
}

/// Graph above the playback bar. Returns the top of the playback bar.
fn main_column(app: &mut App, ui: &mut Ui, main: Rect) -> f32 {
    let t = app.t();
    let play_h = playback::height(main.width());
    let play = Rect::from_min_max(Pos2::new(main.left(), main.bottom() - play_h), main.max);
    panel(ui, t, play);
    region(ui, play.shrink2(Vec2::new(14.0, 10.0)), "playback", |ui| playback::show(app, ui));
    let graph = Rect::from_min_max(main.min, Pos2::new(main.right(), play.top() - 10.0));
    panel(ui, t, graph);
    graph_card(app, ui, graph.shrink2(Vec2::new(12.0, 10.0)));
    play.top()
}

fn header_bar(app: &mut App, ui: &mut Ui, narrow: bool) {
    let t = app.t();
    ui.horizontal_centered(|ui| {
        brand_mark(ui, t);
        let width = ui.available_width();
        if !narrow && width > 1220.0 {
            let (r, _) = ui.allocate_exact_size(Vec2::new(150.0, 36.0), Sense::hover());
            ui.painter().text(r.left_top() + Vec2::new(0.0, 1.0), Align2::LEFT_TOP, "Voice Training Pro", sans(16.0), t.text);
            ui.painter().text(r.left_bottom() - Vec2::new(0.0, 1.0), Align2::LEFT_BOTTOM, tr("VOCAL BIOFEEDBACK"), sans(10.0), t.muted);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let playing = app.game.open;
            let on = app.listening() || app.reconnecting();
            let (fill, fg) = if playing { (t.control, t.text) } else if on { (alpha(t.bad, 0.2), t.bad) } else { (t.accent, t.on_accent) };
            let label = if playing { "Back to training" } else if on { "Stop Listening" } else { "Start Listening" };
            let b = egui::Button::new(RichText::new(tr(label)).color(fg).strong())
                .fill(fill)
                .stroke(stroke(1.0, if playing { t.line(3.0) } else if on { t.bad } else { t.accent }))
                .corner_radius(16)
                .min_size(Vec2::new(if narrow { 120.0 } else { 140.0 }, 32.0));
            let r = ui.add(b).on_hover_text(tr(if playing { "Open or close Clip Match (M)" } else { "Start or stop listening (Space)" }));
            motion::feedback(ui, t, &r, 16);
            if on {
                let k = 0.5 + 0.5 * (app.time() * 2.6).sin();
                ui.painter().rect_stroke(r.rect.expand(2.0 + 2.0 * k), 18, stroke(2.0, alpha(t.bad, 0.25 * k)), egui::StrokeKind::Outside);
            }
            if r.clicked() {
                if playing { app.request_game_toggle() } else { app.toggle_listening() }
            }
            if width > 760.0 && pill(ui, t, "?", app.drawer == Some(Drawer::Shortcuts)).on_hover_text(tr("Keyboard shortcuts (?)")).clicked() {
                app.toggle_drawer(Drawer::Shortcuts);
            }
            if pill(ui, t, "Settings", app.drawer == Some(Drawer::Settings)).on_hover_text(tr("Open detection and output settings (S)")).clicked() {
                app.toggle_drawer(Drawer::Settings);
            }
            if !playing {
                if pill(ui, t, "Prompts", app.drawer == Some(Drawer::Prompts)).on_hover_text(tr("Open practice prompts (O)")).clicked() {
                    app.toggle_drawer(Drawer::Prompts);
                }
                if pill(ui, t, "Clip Match", false).on_hover_text(tr("Open or close Clip Match (M)")).clicked() {
                    app.toggle_game();
                }
            }
            if ui.button("↻").on_hover_text(tr("Rescan audio devices")).clicked() {
                app.refresh_devices();
            }
            let room = ui.available_width() - 16.0;
            let show_theme = room > 260.0;
            let w = if show_theme { (room * 0.58).clamp(60.0, 240.0) } else { room.clamp(60.0, 240.0) };
            let theme_w = (room - w).clamp(60.0, 170.0);
            let current = app.input.and_then(|i| app.inputs.devices.get(i)).map_or(tr("No input devices found"), |d| d.label.as_str());
            let mut pick = None;
            ui.allocate_ui_with_layout(Vec2::new(w, 28.0), Layout::left_to_right(Align::Center), |ui| {
                ui.set_max_width(w);
                egui::ComboBox::from_id_salt("input")
                    .width(w)
                    .truncate()
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        for (i, d) in app.inputs.devices.iter().enumerate() {
                            if ui.selectable_label(app.input == Some(i), &d.label).clicked() {
                                pick = Some(i);
                            }
                        }
                    })
                    .response
                    .on_hover_text(tr("Microphone input"));
            });
            if let Some(i) = pick {
                app.select_input(i);
            }
            if show_theme {
                theme_picker(app, ui, theme_w);
            }
        });
    });
}

pub fn theme_picker(app: &mut App, ui: &mut Ui, w: f32) {
    let name = app.t().name;
    ui.allocate_ui_with_layout(Vec2::new(w, 28.0), Layout::left_to_right(Align::Center), |ui| {
        ui.set_max_width(w);
        egui::ComboBox::from_id_salt("theme").width(w).truncate().selected_text(name).show_ui(ui, |ui| {
            for (i, th) in THEMES.iter().enumerate() {
                ui.selectable_value(&mut app.theme, i, th.name);
            }
        });
    });
}

fn readouts(app: &mut App, ui: &mut Ui, r: Rect) {
    let t = app.t();
    let band = app.bands.target();
    let shown = app.shown;
    let w = r.width();
    let show_gauge = w > 860.0;
    let pitch_w = 190.0;
    let gauge_w = if show_gauge { 150.0 } else { 0.0 };
    let rest = w - pitch_w - gauge_w;
    let mut x = r.left();
    let mut col = |cw: f32| {
        let c = Rect::from_min_size(Pos2::new(x, r.top()), Vec2::new(cw, r.height()));
        x += cw;
        c
    };
    let c_pitch = col(pitch_w);
    let c_gauge = col(gauge_w);
    let c_note = col(rest * 0.27);
    let c_voice = col(rest * 0.27);
    let c_level = col(rest * 0.46);
    for c in [c_note, c_voice, c_level] {
        ui.painter().line_segment([c.left_top(), c.left_bottom()], stroke(1.0, t.line(1.0)));
    }

    region(ui, c_pitch, "r-pitch", |ui| {
        section(ui, t, "Current pitch");
        let (text, color, cue) = match shown {
            Some(s) => {
                let cue = coaching_cue(s.display_pitch, band.0, band.1);
                let color = if cue == "In band" { t.good } else { t.bad };
                (label!("{:.1}", s.display_pitch), color, cue)
            }
            None => (label!("—"), t.faint, ""),
        };
        ui.horizontal(|ui| {
            let px = if r.height() < 100.0 { 32.0 } else { 38.0 };
            ui.label(RichText::new(text.as_str()).font(mono(px)).color(color));
            mono_label(ui, "Hz", 12.0, t.muted);
        });
        let cc = if cue == "In band" { t.good } else if cue.starts_with("Slightly") { t.warn } else { t.bad };
        ui.label(RichText::new(tr(cue)).size(12.0).color(cc)).on_hover_text(tr("Where your pitch sits relative to the target band."));
    });
    if show_gauge {
        region(ui, c_gauge, "r-gauge", |ui| app.gauge.show(ui, t, band, app.active_tone()));
    }
    region(ui, c_note.shrink2(Vec2::new(14.0, 0.0)), "r-note", |ui| {
        section(ui, t, "Note");
        ui.horizontal(|ui| match shown {
            Some(s) => {
                let (n, o, c) = crate::dsp::note_parts(s.display_pitch).unwrap_or(("—", 0, 0.0));
                mono_label(ui, label!("{n}{o}").as_str(), 26.0, t.text);
                mono_label(ui, label!("{c:+.0}¢").as_str(), 13.0, t.muted);
            }
            None => {
                mono_label(ui, "—", 26.0, t.faint);
            }
        });
        cents_meter(ui, t, &app.cents);
    });
    region(ui, c_voice.shrink2(Vec2::new(14.0, 0.0)), "r-voice", |ui| {
        section(ui, t, "Voicing");
        let live = app.latest.filter(|_| !app.replaying);
        let (text, c, pulse) = match live {
            _ if app.replaying => ("Replaying", t.accent, None),
            Some(f) if f.voiced => ("Voiced", t.good, Some(app.time() * 5.0)),
            Some(f) if f.bleed => ("Tone bleed", t.tone, None),
            Some(f) if f.gated => ("Unvoiced · quiet", t.muted, None),
            Some(_) => ("Unvoiced", t.warn, None),
            None => ("Idle", t.muted, None),
        };
        status_pill(ui, text, c, pulse);
        let conf = match live {
            Some(f) if !f.gated => label!("CONF {:.2}", f.confidence),
            _ => label!("CONF —"),
        };
        mono_label(ui, conf.as_str(), 11.0, t.muted);
    });
    region(ui, Rect::from_min_max(c_level.min + Vec2::new(14.0, 0.0), c_level.max), "r-level", |ui| {
        section(ui, t, "Input level");
        let db = match app.latest.filter(|_| !app.replaying) {
            Some(f) => label!("{:.1} dBFS", f.dbfs.max(-99.9)),
            None => label!("— dBFS"),
        };
        mono_label(ui, db.as_str(), 18.0, t.text);
        app.meter.show(ui, t, app.detection.gate);
    });
}

fn graph_card(app: &mut App, ui: &mut Ui, r: Rect) {
    let t = app.t();
    // On a narrow graph the view controls get a row of their own.
    let split = r.width() < 640.0;
    let mut head = Rect::from_min_size(r.min, Vec2::new(r.width(), 30.0));
    let cur = View::ALL.iter().position(|v| *v == app.view).unwrap_or(0);
    if split {
        region(ui, head, "g-tabs", |ui| {
            ui.horizontal_centered(|ui| {
                if let Some(i) = segmented(ui, t, &View::NAMES, cur) {
                    app.set_view(View::ALL[i]);
                }
            });
        });
        head = head.translate(Vec2::new(0.0, 34.0));
    }
    region(ui, head, "g-head", |ui| {
        ui.horizontal_centered(|ui| {
            if !split {
                if let Some(i) = segmented(ui, t, &View::NAMES, cur) {
                    app.set_view(View::ALL[i]);
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = if app.paused { "Resume" } else { "Pause" };
                if ui.button(tr(label)).on_hover_text(tr("Freeze the trace to inspect it. Stats keep recording. (P)")).clicked() {
                    app.set_paused(!app.paused);
                }
                match app.view {
                    View::Pitch => {
                        toggle(ui, t, &mut app.pitch.log_scale, "Log scale");
                        if ui.available_width() > 280.0 {
                            legend(ui, "Tone", t.tone, true);
                            legend(ui, "Out of target", t.bad, false);
                            legend(ui, "In target", t.good, false);
                        }
                    }
                    View::Spectrogram => {
                        let s = &mut app.spectrogram;
                        toggle(ui, t, &mut s.show_markers, "Markers").on_hover_text(tr("Show F1, F2 and centroid on the spectrogram"));
                        let mut erb = s.erb;
                        if toggle(ui, t, &mut erb, "ERB").on_hover_text(tr("Perceptual ERB frequency spacing")).changed() {
                            s.set_axis(s.ceiling, erb);
                        }
                        let cur = SPECTROGRAM_CEILINGS.iter().position(|c| *c == s.ceiling).unwrap_or(2);
                        ui.allocate_ui_with_layout(Vec2::new(110.0, 28.0), Layout::left_to_right(Align::Center), |ui| {
                            if let Some(i) = segmented(ui, t, &["2k", "4k", "6k"], cur) {
                                s.set_axis(SPECTROGRAM_CEILINGS[i], s.erb);
                            }
                        });
                    }
                    View::Harmonics => {
                        toggle(ui, t, &mut app.harmonics.corrected, "Formant-corrected")
                            .on_hover_text(tr("Remove the estimated effect of F1 and F2 from H1–H2 (C)"));
                    }
                }
            });
        });
    });

    let hint_h = if app.low_signal.is_some() { 20.0 } else { 0.0 };
    let foot = Rect::from_min_max(Pos2::new(r.left(), r.bottom() - 26.0 - hint_h), Pos2::new(r.right(), r.bottom() - hint_h));
    if let Some(h) = app.low_signal {
        ui.painter().text(Pos2::new(r.left(), r.bottom()), Align2::LEFT_BOTTOM, tr(h), sans(11.5), t.warn);
    }
    region(ui, foot, "g-foot", |ui| {
        ui.horizontal_centered(|ui| {
            let p = &app.phrases;
            let tight = ui.available_width() < 760.0;
            let text = if tight { trf("Phrases {0} · {1}s", &[&p.count, &n1(p.current)]) } else { trf("Phrases {0} · {1}s · longest {2}s", &[&p.count, &n1(p.current), &n1(p.longest)]) };
            mono_label(ui, text, 11.0, t.muted)
                .on_hover_text(tr("Breath phrases and the length of the current voiced phrase"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ghost(ui, t, "Training", app.drawer == Some(Drawer::Training)).on_hover_text(tr("Glide markers, target lock and session notes")).clicked() {
                    app.toggle_drawer(Drawer::Training);
                }
                toggle(ui, t, &mut app.spectrum.show_harmonics, "Harmonic markers").on_hover_text(tr("Mark H1–H8 on the FFT spectrum strip"));
                if let Some((a, b)) = app.glide.markers().filter(|_| !tight) {
                    mono_label(ui, trf("Glide {0} → {1} Hz", &[&n0(a), &n0(b)]), 11.0, t.muted);
                }
            });
        });
    });

    let well = Rect::from_min_max(Pos2::new(r.left(), head.bottom() + 6.0), Pos2::new(r.right(), foot.top() - 6.0));
    let strip_h = if well.height() > 300.0 { 72.0 } else if well.height() > 200.0 { 52.0 } else { 40.0 };
    let strip = Rect::from_min_max(Pos2::new(well.left(), well.bottom() - strip_h), well.max);
    let view = Rect::from_min_max(well.min, Pos2::new(well.right(), strip.top() - 4.0));
    if view.height() > 60.0 {
        match app.view {
            View::Pitch => {
                let o = PitchOverlay { bands: &app.bands, tone: app.active_tone(), glide: app.glide.markers() };
                app.pitch.show(ui, t, view, &o);
            }
            View::Spectrogram => app.spectrogram.show(ui, t, view),
            View::Harmonics => app.harmonics.show(ui, t, view),
        }
    }
    app.spectrum.show(ui, t, strip);
}

fn legend(ui: &mut Ui, text: &str, c: egui::Color32, dash: bool) {
    let g = ui.painter().layout_no_wrap(tr(text).to_string(), sans(11.0), c);
    let (r, _) = ui.allocate_exact_size(Vec2::new(g.size().x + 16.0, 16.0), Sense::hover());
    let y = r.center().y;
    if dash {
        dashed(ui.painter(), Pos2::new(r.left(), y), Pos2::new(r.left() + 12.0, y), stroke(1.5, c), 3.0, 2.0);
    } else {
        ui.painter().circle_filled(Pos2::new(r.left() + 6.0, y), 3.5, c);
    }
    ui.painter().galley(Pos2::new(r.left() + 16.0, y - g.size().y / 2.0), g, c);
}

/// Returns true when the update notice was clicked.
fn status_bar(app: &App, ui: &mut Ui, r: Rect) -> bool {
    let t = app.t();
    let p = ui.painter_at(r);
    let mut right = r.right();
    if let Some((h, bad)) = &app.health {
        let b = p.text(Pos2::new(right, r.center().y), Align2::RIGHT_CENTER, h, sans(11.5), if *bad { t.bad } else { t.warn });
        right = b.left() - 12.0;
    }
    let mut open = false;
    let notice = match &app.updater.state {
        crate::update::State::Ready(v) => Some(trf("Version {0} is ready. Restart to finish.", &[v])),
        crate::update::State::Available(u) => Some(trf("Version {0} is available.", &[&u.version])),
        _ => None,
    };
    if let Some(text) = notice {
        let b = p.text(Pos2::new(right, r.center().y), Align2::RIGHT_CENTER, &text, sans(11.5), t.accent);
        let hit = ui.interact(b.expand2(Vec2::new(4.0, 3.0)), ui.id().with("update-notice"), Sense::click());
        hit.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &text));
        if hit.hovered() || hit.has_focus() {
            p.hline(b.x_range(), b.bottom(), stroke(1.0, t.accent));
        }
        open = hit.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
        right = b.left() - 12.0;
    }
    let clip = p.with_clip_rect(Rect::from_min_max(r.min, Pos2::new(right, r.bottom())));
    clip.text(r.left_center(), Align2::LEFT_CENTER, &app.status, sans(11.5), t.muted);
    open
}

fn drawers(app: &mut App, ctx: &Context, body: Rect, play_top: f32) {
    let (age, _) = motion::since(ctx, egui::Id::new("drawer-age"), app.drawer.map_or(0, |d| d as i64 + 1));
    let Some(d) = app.drawer else { return };
    let seq = motion::Seq { t: age, calm: app.game.opts.reduce_motion };
    let t = app.t();
    let (title, rect) = match d {
        Drawer::Prompts => {
            let h = 320.0_f32.min((play_top - body.top()).max(200.0));
            let bottom = play_top.max(body.top() + h);
            ("Practice Prompts", Rect::from_min_max(Pos2::new(body.left(), bottom - h), Pos2::new(body.right(), bottom)))
        }
        other => {
            let (title, w) = match other {
                Drawer::Settings => ("Settings", 340.0),
                Drawer::History => ("Recent Sessions", 440.0),
                Drawer::Shortcuts => ("Keyboard Shortcuts", 340.0),
                _ => ("Training", 340.0),
            };
            let w = f32::min(w, body.width());
            (title, Rect::from_min_max(Pos2::new(body.right() - w, body.top()), body.max))
        }
    };
    let from = if d == Drawer::Prompts { Vec2::new(0.0, 24.0) } else { Vec2::new(32.0, 0.0) };
    let off = from * (1.0 - seq.travel(0.0, motion::DRAWER, motion::drawer));
    if age < motion::DRAWER {
        ctx.request_repaint();
    }
    let rect = rect.translate(off);
    egui::Area::new(egui::Id::new("drawer")).order(egui::Order::Foreground).fixed_pos(rect.min).fade_in(false).constrain(false).show(ctx, |ui| {
        ui.multiply_opacity(seq.fade(0.0, motion::POP));
        ui.painter().rect(rect, 12, t.bg_alt, stroke(1.0, t.line(2.5)), egui::StrokeKind::Inside);
        ui.allocate_rect(rect, Sense::click());
        region(ui, rect.shrink(14.0), "drawer-body", |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr(title)).size(15.0).strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let close = ghost(ui, t, "×", false).on_hover_text(tr("Close"));
                    close.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tr("Close")));
                    if close.clicked() {
                        app.drawer = None;
                    }
                    if d == Drawer::Prompts {
                        if ghost(ui, t, "A+", false).on_hover_text(tr("Larger text")).clicked() {
                            app.prompt_size = (app.prompt_size + 1.0).min(32.0);
                        }
                        if ghost(ui, t, "A−", false).on_hover_text(tr("Smaller text")).clicked() {
                            app.prompt_size = (app.prompt_size - 1.0).max(11.0);
                        }
                    }
                });
            });
            ui.separator();
            match d {
                Drawer::Prompts => prompts_drawer::show(app, ui),
                Drawer::Settings => settings_drawer::settings(app, ui),
                Drawer::History => history_modal::show(app, ui),
                Drawer::Training => settings_drawer::training(app, ui),
                Drawer::Shortcuts => shortcuts::show(app, ui),
            }
        });
    });
}

fn modals(app: &mut App, ctx: &Context) {
    let t = app.t();
    if app.confirm_wipe {
        let n = app.store.history.len();
        let m = egui::Modal::new(egui::Id::new("wipe")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.heading(tr("Delete saved data?"));
            ui.label(if n == 1 {
                tr("Turning this off permanently deletes your saved settings, custom script and 1 saved session summary.").to_string()
            } else {
                trf("Turning this off permanently deletes your saved settings, custom script and {0} saved session summaries.", &[&n])
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if action(ui, t, "Cancel", false, true, 90.0).clicked() {
                    app.resolve_wipe(false);
                }
                if action(ui, t, "Delete", true, true, 90.0).clicked() {
                    app.resolve_wipe(true);
                }
            });
        });
        if m.should_close() {
            app.resolve_wipe(false);
        }
    }
    if let Some((title, msg)) = app.error.clone() {
        let m = egui::Modal::new(egui::Id::new("error")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.heading(title);
            let blocked = cfg!(windows) && msg == tr(crate::capture::MIC_BLOCKED);
            ui.label(msg);
            ui.horizontal(|ui| {
                if blocked && ui.button(tr("Microphone privacy")).clicked() {
                    crate::capture::open_windows_settings("ms-settings:privacy-microphone");
                }
                if ui.button(tr("OK")).clicked() {
                    app.error = None;
                }
            });
        });
        if m.should_close() {
            app.error = None;
        }
    }
}
