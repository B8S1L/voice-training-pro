//! Settings and Training drawers.

use eframe::egui::{self, RichText, Ui};

use super::widgets::*;
use crate::app::{App, Drawer};
use crate::playback::RETENTION_CHOICES;
use crate::dsp::{PITCH_MAX, PITCH_MIN};
use crate::update::State;

pub fn settings(app: &mut App, ui: &mut Ui) {
    let t = app.t();
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        section(ui, t, "Microphone");
        let mut boost = app.engine.input_boost();
        if param(ui, t, "Input boost", &mut boost, (0.0, crate::capture::MAX_INPUT_BOOST_DB), 1.0, ".0 dB", t.accent)
            .on_hover_text(tr("Make a quiet microphone louder inside this app."))
            .changed()
        {
            app.engine.set_input_boost(boost);
        }
        if cfg!(windows) {
            let mut raw = app.engine.raw_input;
            if toggle(ui, t, &mut raw, "Bypass Windows effects")
                .on_hover_text(tr("Record without Windows noise reduction and other effects, when the microphone supports it."))
                .changed()
            {
                app.set_raw_input(raw);
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button(tr("Microphone privacy")).clicked() {
                    crate::capture::open_windows_settings("ms-settings:privacy-microphone");
                }
                if ui.button(tr("Sound settings")).clicked() {
                    crate::capture::open_windows_settings("ms-settings:sound");
                }
            });
        }
        let details = app.engine.details();
        if !details.is_empty() {
            ui.label(RichText::new(details).size(11.0).color(t.faint));
        }

        ui.separator();
        section(ui, t, "Detection");
        let d = &mut app.detection;
        let mut changed = param(ui, t, "Noise gate", &mut d.gate, (-80.0, -10.0), 1.0, ".0 dBFS", t.accent)
            .on_hover_text(tr("Audio quieter than this is treated as silence."))
            .changed();
        changed |= param(ui, t, "Voicing confidence", &mut d.confidence, (0.5, 0.98), 0.01, ".2", t.accent)
            .on_hover_text(tr("Higher values reject more breathy or noisy sounds. Lower values track more loosely."))
            .changed();
        changed |= toggle(ui, t, &mut d.smoothing, "Smooth displayed pitch")
            .on_hover_text(tr("Median filter for the display only. Stats use raw values."))
            .changed();
        let on = d.smoothing;
        changed |= ui
            .add_enabled_ui(on, |ui| param(ui, t, "Smoothing window", &mut d.window, (3.0, 11.0), 2.0, ".0 frames", t.accent))
            .inner
            .changed();
        changed |= toggle(ui, t, &mut d.octave_guard, "Octave-jump guard")
            .on_hover_text(tr("Move brief, low-confidence octave jumps back into the octave you were using"))
            .changed();
        if changed {
            app.apply_detection();
        }
        toggle(ui, t, &mut app.harmonics.corrected, "Formant-corrected H1–H2")
            .on_hover_text(tr("Remove the estimated effect of F1 and F2 from the H1–H2 readout"));

        ui.separator();
        section(ui, t, "Output");
        let current = app.output.and_then(|i| app.outputs.devices.get(i)).map_or(tr("No output devices found").to_string(), |d| d.label.clone());
        let mut pick = None;
        egui::ComboBox::from_id_salt("output").width(ui.available_width() - 8.0).truncate().selected_text(current).show_ui(ui, |ui| {
            for (i, d) in app.outputs.devices.iter().enumerate() {
                if ui.selectable_label(app.output == Some(i), &d.label).clicked() {
                    pick = Some(i);
                }
            }
        });
        if let Some(i) = pick {
            app.select_output(i);
        }
        if toggle(ui, t, &mut app.ignore_bleed, "Ignore tone bleed")
            .on_hover_text(tr("Filter the reference tone out of the microphone signal when it leaks from your speakers"))
            .changed()
        {
            app.sync_playback();
        }

        ui.separator();
        section(ui, t, "Display");
        let w = ui.available_width() - 8.0;
        ui.label(RichText::new(tr("Language")).size(12.0).color(t.muted));
        let mut lang = app.language;
        egui::ComboBox::from_id_salt("language").width(w).selected_text(lang.name()).show_ui(ui, |ui| {
            for l in crate::i18n::Lang::ALL {
                ui.selectable_value(&mut lang, l, l.name());
            }
        });
        if lang != app.language {
            app.set_language(lang);
        }
        super::theme_picker(app, ui, w);
        let scales = [0.8f32, 0.9, 1.0, 1.1, 1.25];
        let cur = scales.iter().position(|s| (s - app.ui_scale).abs() < 0.01).unwrap_or(2);
        ui.label(RichText::new(tr("Interface size")).size(12.0).color(t.muted));
        if let Some(i) = segmented(ui, t, &["80%", "90%", "100%", "110%", "125%"], cur) {
            app.ui_scale = scales[i];
        }
        ui.label(RichText::new(tr("The interface also shrinks automatically to fit small windows.")).size(11.5).color(t.faint));
        if ui.button(tr("Keyboard shortcuts")).clicked() {
            app.toggle_drawer(Drawer::Shortcuts);
        }

        ui.separator();
        section(ui, t, "Privacy");
        muted(ui, t, "Audio is analysed on this device and held only in memory. Buffers are cleared when you close the app.");
        ui.label(RichText::new(tr("Wipe replay audio after stopping")).size(12.0).color(t.muted))
            .on_hover_text(tr("How long the recording stays in memory after you stop listening. Never keeps it until the app closes."));
        let names = RETENTION_CHOICES.map(|c| c.1);
        let cur = RETENTION_CHOICES.iter().position(|c| c.0 == app.retention).unwrap_or(2);
        if let Some(i) = segmented(ui, t, &names, cur) {
            app.set_retention(RETENTION_CHOICES[i].0);
        }
        let mut on = app.store.enabled;
        if toggle(ui, t, &mut on, "Remember settings and script")
            .on_hover_text(tr("Saves settings, your custom script and session summaries as JSON. Audio is never saved. Turning it off deletes all saved summaries."))
            .changed()
        {
            app.request_persistence(on);
        }
        let note = if app.store.enabled {
            trf(
                "Saving to {0} · {1} past sessions. Turning this off permanently deletes your saved settings, script and session summaries.",
                &[&app.store.path.display(), &app.store.history.len()],
            )
        } else {
            tr("Off. Nothing is written to disk.").into()
        };
        ui.label(RichText::new(note).size(11.5).color(t.faint));
        if ui.button(tr("Export Session CSV")).clicked() {
            app.export_csv(None);
        }

        ui.separator();
        updates(app, ui);
    });
}

fn updates(app: &mut App, ui: &mut Ui) {
    let t = app.t();
    let head = section(ui, t, "Updates");
    if std::mem::take(&mut app.updater.reveal) {
        head.scroll_to_me(Some(egui::Align::TOP));
    }
    let note = |ui: &mut Ui, text: &str, color| ui.label(RichText::new(text).size(11.5).color(color));
    muted(ui, t, trf("You have version {0}.", &[&app.updater.current]));

    let mut auto = app.updater.auto;
    if toggle(ui, t, &mut auto, "Update automatically").changed() {
        app.set_auto_update(auto);
    }
    note(ui, tr("Checks GitHub for new versions and installs them in the background."), t.faint);

    let w = ui.available_width();
    let blocked = app.updater.target.blocked;
    let u = &mut app.updater;
    let (mut check, mut install, mut restart) = (false, false, false);
    match &u.state {
        State::Idle | State::UpToDate | State::Failed(_, None) => {
            match &u.state {
                State::UpToDate => {
                    ui.colored_label(t.good, tr("You're up to date."));
                }
                State::Failed(e, _) => {
                    ui.colored_label(t.warn, tr(e));
                }
                _ => {}
            }
            check = action(ui, t, "Check for updates", false, true, w).clicked();
        }
        State::Checking => {
            ui.horizontal(|ui| {
                ui.spinner();
                muted(ui, t, "Checking for updates…");
            });
        }
        State::Available(r) | State::Failed(_, Some(r)) => {
            ui.label(RichText::new(trf("Version {0} is available.", &[&r.version])).color(t.accent).strong());
            if let State::Failed(e, _) = &u.state {
                ui.colored_label(t.warn, tr(e));
            }
            if !r.notes.is_empty() {
                egui::CollapsingHeader::new(tr("What's new")).id_salt("update-notes").show(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt("update-notes-body").max_height(180.0).show(ui, |ui| {
                        note(ui, &r.notes, t.muted);
                    });
                });
            }
            let retry = matches!(u.state, State::Failed(..));
            if let Some(why) = blocked {
                note(ui, tr(why), t.muted);
            } else {
                install = action(ui, t, if retry { "Try again" } else { "Update now" }, false, true, w).clicked();
            }
            if (blocked.is_some() || retry) && action(ui, t, "Open download page", false, true, w).clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(&r.page));
            }
        }
        State::Installing(r) => {
            let f = u.fraction();
            ui.horizontal(|ui| {
                muted(ui, t, trf("Downloading version {0}…", &[&r.version]));
                mono_label(ui, format!("{:.0}%", f * 100.0), 11.5, t.muted);
            });
            let (bar, _) = ui.allocate_exact_size(egui::vec2(w, 8.0), egui::Sense::hover());
            ui.painter().rect_filled(bar, 4, t.track());
            ui.painter().rect_filled(egui::Rect::from_min_size(bar.min, egui::vec2(w * f, 8.0)), 4, t.accent);
            if action(ui, t, "Cancel", false, true, w).clicked() {
                u.cancel();
            }
        }
        State::Ready(v) => {
            ui.colored_label(t.good, trf("Version {0} is installed. It starts the next time you open the app.", &[v]));
            if u.confirm_restart {
                ui.colored_label(t.warn, tr("Leave and lose this game's progress?"));
                ui.horizontal(|ui| {
                    restart = action(ui, t, "Leave", true, true, 110.0).clicked();
                    if action(ui, t, "Keep playing", false, true, 110.0).clicked() {
                        u.confirm_restart = false;
                    }
                });
            } else {
                restart = action(ui, t, "Restart now", false, true, w).clicked();
            }
        }
    }
    if check {
        u.check();
    } else if install {
        u.install();
    } else if restart {
        app.restart_to_update();
    }
}

pub fn training(app: &mut App, ui: &mut Ui) {
    let t = app.t();
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        section(ui, t, "Glide targets");
        let g = &mut app.glide;
        toggle(ui, t, &mut g.enabled, "Show start and end markers");
        param(ui, t, "Start", &mut g.start, (PITCH_MIN, PITCH_MAX), 1.0, ".0 Hz", t.accent);
        param(ui, t, "End", &mut g.end, (PITCH_MIN, PITCH_MAX), 1.0, ".0 Hz", t.warn);
        ui.horizontal(|ui| {
            if ui.button(tr("Swap")).on_hover_text(tr("Swap start and end")).clicked() {
                app.glide.swap();
            }
            if ui.button(tr("Use target band")).clicked() {
                app.glide.from_band(app.bands.target());
            }
        });
        ui.separator();
        section(ui, t, "Target check");
        muted(ui, t, app.check_text.clone());
        if ui.button(tr("Quick check")).on_hover_text(tr("Compare your current pitch and resonance against the locked band")).clicked() {
            app.run_check();
        }
        ui.separator();
        section(ui, t, "Session notes");
        ui.add(
            egui::TextEdit::singleline(&mut app.notes)
                .char_limit(crate::storage::NOTES_LIMIT)
                .hint_text(tr("Notes for this session"))
                .desired_width(f32::INFINITY),
        );
        if app.store.enabled {
            ui.label(RichText::new(tr("Saved with this session in History.")).size(11.5).color(t.faint));
        }
    });
}
