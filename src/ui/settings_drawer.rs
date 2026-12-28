//! Settings and Training drawers.

use eframe::egui::{self, RichText, Ui};

use super::widgets::*;
use crate::app::{App, Drawer};
use crate::playback::RETENTION_CHOICES;
use crate::dsp::{PITCH_MAX, PITCH_MIN};

pub fn settings(app: &mut App, ui: &mut Ui) {
    let t = app.t();
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        section(ui, t, "Detection");
        let d = &mut app.detection;
        let mut changed = param(ui, t, "Noise gate", &mut d.gate, (-80.0, -10.0), 1.0, ".0 dBFS", t.accent)
            .on_hover_text("Audio quieter than this is treated as silence.")
            .changed();
        changed |= param(ui, t, "Voicing confidence", &mut d.confidence, (0.5, 0.98), 0.01, ".2", t.accent)
            .on_hover_text("Higher values reject more breathy or noisy sounds. Lower values track more loosely.")
            .changed();
        changed |= toggle(ui, t, &mut d.smoothing, "Smooth displayed pitch")
            .on_hover_text("Median filter for the display only. Stats use raw values.")
            .changed();
        let on = d.smoothing;
        changed |= ui
            .add_enabled_ui(on, |ui| param(ui, t, "Smoothing window", &mut d.window, (3.0, 11.0), 2.0, ".0 frames", t.accent))
            .inner
            .changed();
        changed |= toggle(ui, t, &mut d.octave_guard, "Octave-jump guard")
            .on_hover_text("Move brief, low-confidence octave jumps back into the octave you were using")
            .changed();
        if changed {
            app.apply_detection();
        }
        toggle(ui, t, &mut app.harmonics.corrected, "Formant-corrected H1–H2")
            .on_hover_text("Remove the estimated effect of F1 and F2 from the H1–H2 readout");

        ui.separator();
        section(ui, t, "Output");
        let current = app.output.and_then(|i| app.outputs.devices.get(i)).map_or("No output devices found".to_string(), |d| d.label.clone());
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
            .on_hover_text("Skip frames where the microphone only hears the reference tone from your speakers")
            .changed()
        {
            app.sync_playback();
        }

        ui.separator();
        section(ui, t, "Display");
        let w = ui.available_width() - 8.0;
        super::theme_picker(app, ui, w);
        let scales = [0.8f32, 0.9, 1.0, 1.1, 1.25];
        let cur = scales.iter().position(|s| (s - app.ui_scale).abs() < 0.01).unwrap_or(2);
        ui.label(RichText::new("Interface size").size(12.0).color(t.muted));
        if let Some(i) = segmented(ui, t, &["80%", "90%", "100%", "110%", "125%"], cur) {
            app.ui_scale = scales[i];
        }
        ui.label(RichText::new("The interface also shrinks automatically to fit small windows.").size(11.5).color(t.faint));
        if ui.button("Keyboard shortcuts").clicked() {
            app.toggle_drawer(Drawer::Shortcuts);
        }

        ui.separator();
        section(ui, t, "Privacy");
        muted(ui, t, "Audio is analysed on this device and held only in memory. Buffers are cleared when you close the app.");
        ui.label(RichText::new("Wipe replay audio after stopping").size(12.0).color(t.muted))
            .on_hover_text("How long the recording stays in memory after you stop listening. Never keeps it until the app closes.");
        let names = RETENTION_CHOICES.map(|c| c.1);
        let cur = RETENTION_CHOICES.iter().position(|c| c.0 == app.retention).unwrap_or(2);
        if let Some(i) = segmented(ui, t, &names, cur) {
            app.set_retention(RETENTION_CHOICES[i].0);
        }
        let mut on = app.store.enabled;
        if toggle(ui, t, &mut on, "Remember settings and script")
            .on_hover_text("Saves settings, your custom script and session summaries as JSON. Audio is never saved. Turning it off deletes all saved summaries.")
            .changed()
        {
            app.request_persistence(on);
        }
        let note = if app.store.enabled {
            format!(
                "Saving to {} · {} past sessions. Turning this off permanently deletes your saved settings, script and session summaries.",
                app.store.path.display(),
                app.store.history.len()
            )
        } else {
            "Off. Nothing is written to disk.".into()
        };
        ui.label(RichText::new(note).size(11.5).color(t.faint));
        if ui.button("Export Session CSV").clicked() {
            app.export_csv(None);
        }
    });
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
            if ui.button("Swap").on_hover_text("Swap start and end").clicked() {
                app.glide.swap();
            }
            if ui.button("Use target band").clicked() {
                app.glide.from_band(app.bands.target());
            }
        });
        ui.separator();
        section(ui, t, "Target check");
        muted(ui, t, app.check_text.clone());
        if ui.button("Quick check").on_hover_text("Compare your current pitch and resonance against the locked band").clicked() {
            app.run_check();
        }
        ui.separator();
        section(ui, t, "Session notes");
        ui.add(
            egui::TextEdit::singleline(&mut app.notes)
                .char_limit(300)
                .hint_text("Notes to include in Copy Summary")
                .desired_width(f32::INFINITY),
        );
    });
}
