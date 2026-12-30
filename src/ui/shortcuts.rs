//! Keyboard shortcuts.

use eframe::egui::{self, Context, Event, Key, Modifiers, RichText, Ui};

use super::widgets::*;
use crate::app::{App, Drawer, View};

pub const GAME_SHORTCUTS: [(&str, &str); 7] = [
    ("Space", "Record, stop or continue"),
    ("L", "Listen to the clip"),
    ("R", "Replay your take"),
    ("N", "Next clip"),
    ("S", "Open settings"),
    ("M", "Open or close Clip Match"),
    ("? or F1", "Show these shortcuts"),
];

pub const SHORTCUTS: [(&str, &str); 13] = [
    ("Space", "Start or stop listening"),
    ("P", "Pause or resume the display"),
    ("R", "Replay or stop the replay"),
    ("T", "Play or stop the reference tone"),
    ("1  2  3", "Pitch, Spectrogram, Harmonics"),
    ("O", "Open practice prompts"),
    ("S", "Open settings"),
    ("H", "Open session history"),
    ("G", "Open training"),
    ("C", "Toggle formant correction"),
    ("M", "Open or close Clip Match"),
    ("? or F1", "Show these shortcuts"),
    ("Esc", "Close the open panel"),
];

/// Apply this frame's shortcuts unless the user is typing or a dialog is open.
pub fn handle(app: &mut App, ctx: &Context) {
    if app.confirm_wipe || app.error.is_some() || egui::Popup::is_any_open(ctx) {
        return;
    }
    if ctx.memory(|m| m.focused().is_some()) {
        return;
    }
    let mut keys = [None; 4];
    let mut help = false;
    ctx.input_mut(|i| {
        if i.modifiers.ctrl || i.modifiers.alt || i.modifiers.command {
            return;
        }
        let mut n = 0;
        for e in &i.events {
            match e {
                Event::Key { key, pressed: true, repeat: false, .. } if n < keys.len() => {
                    keys[n] = Some(*key);
                    n += 1;
                }
                Event::Text(s) if s == "?" => help = true,
                _ => {}
            }
        }
        if keys.contains(&Some(Key::Space)) {
            i.consume_key(Modifiers::NONE, Key::Space);
        }
    });
    if help {
        app.toggle_drawer(Drawer::Shortcuts);
    }
    for key in keys.into_iter().flatten() {
        if key == Key::M {
            app.request_game_toggle();
            continue;
        }
        if app.game.open && !matches!(key, Key::S | Key::F1) {
            super::game::key(&mut app.game, key);
            continue;
        }
        match key {
            Key::Space => app.toggle_listening(),
            Key::P => app.set_paused(!app.paused),
            Key::R => app.toggle_replay(),
            Key::T => app.toggle_tone(),
            Key::Num1 => app.set_view(View::Pitch),
            Key::Num2 => app.set_view(View::Spectrogram),
            Key::Num3 => app.set_view(View::Harmonics),
            Key::O => app.toggle_drawer(Drawer::Prompts),
            Key::S => app.toggle_drawer(Drawer::Settings),
            Key::H => app.toggle_drawer(Drawer::History),
            Key::G => app.toggle_drawer(Drawer::Training),
            Key::C => app.harmonics.corrected = !app.harmonics.corrected,
            Key::F1 => app.toggle_drawer(Drawer::Shortcuts),
            _ => {}
        }
    }
}

pub fn show(app: &App, ui: &mut Ui) {
    let t = app.t();
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        egui::Grid::new("shortcuts").num_columns(2).spacing([16.0, 10.0]).show(ui, |ui| {
            let list: &[(&str, &str)] = if app.game.open { &GAME_SHORTCUTS } else { &SHORTCUTS };
            for &(key, what) in list {
                mono_label(ui, tr(key), 12.0, t.accent);
                ui.label(RichText::new(tr(what)).size(12.5).color(t.text));
                ui.end_row();
            }
        });
        ui.add_space(10.0);
        muted(ui, t, "Shortcuts are paused while you type in a text box.");
    });
}
