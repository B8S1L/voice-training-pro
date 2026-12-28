//! Reference tone and replay controls.

use eframe::egui::{Align, Layout, Pos2, Rect, Ui, Vec2};

use super::region;
use super::widgets::*;
use crate::app::App;
use crate::audio::REPLAY_SECONDS;
use crate::playback::REPLAY_LENGTHS;
use crate::dsp::{hz_to_note, midi_to_hz, PITCH_MAX, PITCH_MIN};
use crate::training::TONE_PRESETS;

fn stacked(width: f32) -> bool {
    width < 660.0
}

pub fn height(width: f32) -> f32 {
    if stacked(width) { 196.0 } else { 104.0 }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let r = ui.max_rect();
    let t = app.t();
    let (tone_r, replay_r) = if stacked(r.width() + 28.0) {
        let mid = r.top() + 84.0;
        (Rect::from_min_max(r.min, Pos2::new(r.right(), mid)), Rect::from_min_max(Pos2::new(r.left(), mid + 8.0), r.max))
    } else {
        let split = r.right() - if r.width() < 700.0 { 220.0 } else if r.width() < 860.0 { 240.0 } else { 270.0 };
        ui.painter().line_segment([Pos2::new(split - 10.0, r.top()), Pos2::new(split - 10.0, r.bottom())], stroke(1.0, t.line(1.0)));
        (Rect::from_min_max(r.min, Pos2::new(split - 22.0, r.bottom())), Rect::from_min_max(Pos2::new(split, r.top()), r.max))
    };
    region(ui, tone_r, "tone", |ui| tone(app, ui));
    region(ui, replay_r, "replay", |ui| replay(app, ui));
}

fn tone(app: &mut App, ui: &mut Ui) {
    let t = app.t();
    ui.horizontal(|ui| {
        if ui.available_width() > 470.0 {
            section(ui, t, "Reference tone");
        } else {
            section(ui, t, "Tone");
        }
        let hz = app.tone.frequency;
        mono_label(ui, format!("{hz:.1} Hz · {}", hz_to_note(hz).0), 12.0, t.tone);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.spacing_mut().button_padding = Vec2::new(6.0, 2.0);
            for (i, (name, midi)) in TONE_PRESETS.iter().enumerate().rev() {
                let tip = format!("{name} · {:.2} Hz", midi_to_hz(*midi));
                if pill(ui, t, name, app.tone_preset == Some(i)).on_hover_text(tip).clicked() {
                    app.apply_preset(i);
                }
            }
        });
    });
    let total = ui.available_width();
    let sliders = (total - 190.0).max(120.0);
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(Vec2::new(sliders * 0.6, 44.0), Layout::top_down(Align::Min), |ui| {
            let mut hz = app.tone.frequency;
            if param(ui, t, "Frequency", &mut hz, (PITCH_MIN, PITCH_MAX), 1.0, ".0 Hz", t.tone).changed() {
                app.set_tone(hz, None);
            }
        });
        ui.allocate_ui_with_layout(Vec2::new(sliders * 0.4 - 8.0, 44.0), Layout::top_down(Align::Min), |ui| {
            let mut v = app.tone_volume;
            if param(ui, t, "Volume", &mut v, (0.0, 60.0), 1.0, ".0%", t.tone).changed() {
                app.set_tone_volume(v);
            }
        });
        let on = app.tone.is_playing();
        if action(ui, t, if on { "Stop Tone" } else { "Play Tone" }, on, true, 92.0).on_hover_text(tr("Play or stop the reference tone (T)")).clicked() {
            app.toggle_tone();
        }
        if action(ui, t, "Center", false, true, 60.0).on_hover_text(tr("Set the tone to the middle of the target range")).clicked() {
            app.tone_to_target();
        }
    });
}

fn replay(app: &mut App, ui: &mut Ui) {
    let t = app.t();
    ui.horizontal(|ui| {
        section(ui, t, "Replay");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let cur = REPLAY_LENGTHS.iter().position(|s| *s == app.replay.length_seconds).unwrap_or(1);
            ui.allocate_ui_with_layout(Vec2::new(160.0, 28.0), Layout::left_to_right(Align::Center), |ui| {
                if let Some(i) = segmented(ui, t, &["5s", "10s", "15s", "30s"], cur) {
                    app.set_replay_length(REPLAY_LENGTHS[i]);
                }
            });
        });
    });
    let buffered = app.engine.buffered_seconds();
    let text = if app.replaying {
        let d = app.replay.duration();
        trf("Playing {0} / {1} s", &[&n1(app.replay.progress() * d), &n1(d)])
    } else if let Some(left) = app.retention_left() {
        let left = left.ceil() as u64;
        trf("{0} s · wipes in {1}", &[&n1(buffered), &format!("{}:{:02}", left / 60, left % 60)])
    } else {
        trf("{0} s of {1} s in memory", &[&n1(buffered), &n0(REPLAY_SECONDS)])
    };
    mono_label(ui, text, 11.0, t.muted);
    let enabled = app.replaying || buffered > 0.0;
    ui.horizontal(|ui| {
        let label = if app.replaying { "Stop Replay".to_string() } else { trf("Replay Last {0}s", &[&n0(app.replay.length_seconds)]) };
        let w = (ui.available_width() - 72.0).max(120.0);
        if action(ui, t, &label, app.replaying, enabled, w)
            .on_hover_text(tr("Play back the most recent audio held in memory. Capture pauses during replay. (R)"))
            .clicked()
        {
            app.toggle_replay();
        }
        if action(ui, t, "Clear", false, enabled, 60.0).on_hover_text(tr("Discard the captured audio now")).clicked() {
            app.clear_replay();
        }
    });
}
