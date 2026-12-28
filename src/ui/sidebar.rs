//! Target range, session stats and resonance cards.

use eframe::egui::{self, Align, Layout, RichText, Ui};

use super::widgets::*;
use crate::app::{App, Drawer};
use crate::dsp::{hz_to_note, PITCH_MAX, PITCH_MIN};
use crate::training::BAND_NAMES;

pub fn show(app: &mut App, ui: &mut Ui) {
    let h = ui.available_height();
    // Shrink the flexible parts before resorting to scrolling.
    let tight = h < 640.0;
    let ring = if h < 540.0 { 64.0 } else if tight { 74.0 } else { 100.0 };
    let hist = if tight { (h - 450.0).clamp(34.0, 90.0) } else { 76.0 };
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = if tight { 6.0 } else { 8.0 };
        target(app, ui, tight);
        session(app, ui, ring, hist, tight);
        resonance(app, ui, tight);
    });
}

/// Narrow-window layout: cards side by side below the graph.
pub fn show_row(app: &mut App, ui: &mut Ui) {
    ui.columns(2, |c| {
        c[0].spacing_mut().item_spacing.y = 8.0;
        target(app, &mut c[0], true);
        resonance(app, &mut c[0], true);
        session(app, &mut c[1], 80.0, 60.0, true);
    });
}

fn header(ui: &mut Ui, app: &App, title: &str, right: impl FnOnce(&mut Ui)) {
    let t = app.t();
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = 16.0;
        ui.horizontal(|ui| {
            section(ui, t, title);
            ui.with_layout(Layout::right_to_left(Align::Center), right);
        });
    });
}

fn target(app: &mut App, ui: &mut Ui, tight: bool) {
    let t = app.t();
    card(ui, t, if tight { 9 } else { 12 }, |ui| {
        ui.spacing_mut().item_spacing.y = if tight { 4.0 } else { 6.0 };
        let locked = app.bands.locked;
        let (mut lock, mut restore) = (false, false);
        header(ui, app, "Target range", |ui| {
            restore = ui.add_enabled_ui(!locked, |ui| ghost(ui, t, "Default", false)).inner.on_hover_text(tr("Restore this band's default range")).clicked();
            lock = ghost(ui, t, if locked { "Locked" } else { "Lock" }, locked)
                .on_hover_text(tr("Target Lock: keep this pitch band fixed while you work on resonance"))
                .clicked();
        });
        if lock {
            app.bands.locked = !locked;
            app.run_check();
        }
        if restore {
            app.bands.restore();
            app.band_changed();
        }
        ui.add_enabled_ui(!app.bands.locked, |ui| {
            if let Some(i) = segmented(ui, t, &BAND_NAMES, app.bands.active) {
                app.bands.select(i);
                app.band_changed();
            }
            let (mut lo, mut hi) = app.bands.target();
            ui.columns(2, |c| {
                if param(&mut c[0], t, "Min", &mut lo, (PITCH_MIN, PITCH_MAX), 1.0, ".0 Hz", t.accent).changed() {
                    app.bands.set_min(lo);
                    app.band_changed();
                }
                if param(&mut c[1], t, "Max", &mut hi, (PITCH_MIN, PITCH_MAX), 1.0, ".0 Hz", t.accent).changed() {
                    app.bands.set_max(hi);
                    app.band_changed();
                }
            });
        });
        let (lo, hi) = app.bands.target();
        ui.horizontal(|ui| {
            mono_label(ui, format!("{}  →  {}", hz_to_note(lo).0, hz_to_note(hi).0), 11.0, t.muted);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| toggle(ui, t, &mut app.bands.show_all, "Other bands"));
        });
    });
}

fn session(app: &mut App, ui: &mut Ui, ring: f32, hist: f32, tight: bool) {
    let t = app.t();
    card(ui, t, if tight { 9 } else { 12 }, |ui| {
        ui.spacing_mut().item_spacing.y = if tight { 3.0 } else { 5.0 };
        let (mut history, mut reset) = (false, false);
        let open = app.drawer == Some(Drawer::History);
        header(ui, app, "Session", |ui| {
            reset = ghost(ui, t, "Reset Session", false).clicked();
            history = ghost(ui, t, "History", open).on_hover_text(tr("Recent saved sessions and progress (H)")).clicked();
        });
        if reset {
            app.reset_session();
        }
        if history {
            app.toggle_drawer(Drawer::History);
        }
        let s = app.snap;
        let has = s.count > 0;
        ui.horizontal(|ui| {
            let pct = format!("{:.1}%", s.in_target_pct);
            app.ring.show(ui, t, ring, has.then_some(pct.as_str()));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.spacing_mut().interact_size.y = 16.0;
                for (name, v) in [("Min", s.minimum), ("Max", s.maximum), ("Mean", s.mean), ("Median", s.median)] {
                    ui.horizontal(|ui| {
                        section(ui, t, name);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            mono_label(ui, if has { format!("{v:.1} Hz") } else { "—".into() }, 12.0, t.text);
                        });
                    });
                }
            });
        });
        if !tight {
            ui.separator();
        }
        ui.spacing_mut().interact_size.y = 16.0;
        ui.horizontal(|ui| {
            let i = app.intonation;
            section(ui, t, if has { i.cue } else { "Intonation" }).on_hover_text(tr("Spread between the 10th and 90th percentile pitch, in semitones"));
            if has {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    mono_label(ui, trf("{0} st · IQR {1}", &[&n1(i.spread_st), &n1(i.iqr_st)]), 11.0, t.muted);
                });
            }
        });
        histogram(ui, t, &app.hist, s.median, app.bands.target(), hist);
        mono_label(ui, trf("Voiced time {0} s", &[&n1(s.voiced_seconds)]), 11.0, t.muted);
        ui.spacing_mut().interact_size.y = 24.0;
        let w = (ui.available_width() - 8.0) / 2.0;
        ui.horizontal(|ui| {
            if action(ui, t, "Copy Summary", false, true, w).on_hover_text(tr("Copy a plain-text session report to the clipboard")).clicked() {
                if let Some(r) = app.copy_summary() {
                    ui.ctx().copy_text(r);
                }
            }
            if action(ui, t, "Export CSV", false, true, w).on_hover_text(tr("Save summary stats and histogram bins as a CSV file")).clicked() {
                app.export_csv(None);
            }
        });
    });
}

fn resonance(app: &mut App, ui: &mut Ui, tight: bool) {
    let t = app.t();
    card(ui, t, if tight { 9 } else { 12 }, |ui| {
        ui.spacing_mut().item_spacing.y = if tight { 3.0 } else { 5.0 };
        ui.spacing_mut().interact_size.y = 16.0;
        let s = app.shown;
        header(ui, app, "Resonance", |ui| {
            let c = s.filter(|s| s.centroid > 0.0).map_or("—".into(), |s| format!("{:.0} Hz", s.centroid));
            mono_label(ui, c, 12.0, t.text);
        });
        let f = match s {
            Some(s) => {
                let fmt = |v: f64| if v > 0.0 { format!("{v:.0} Hz") } else { "— Hz".into() };
                format!("F1 {}   F2 {}", fmt(s.f1), fmt(s.f2))
            }
            None => "F1 —   F2 —".into(),
        };
        mono_label(ui, f, 12.0, t.text);
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Darker")).size(11.0).color(t.faint));
            let w = (ui.available_width() - 56.0).max(40.0);
            brightness_meter(ui, t, &app.brightness, w);
            ui.label(RichText::new(tr("Brighter")).size(11.0).color(t.faint));
        });
    });
}
