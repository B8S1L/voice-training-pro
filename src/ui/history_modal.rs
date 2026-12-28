//! Recent saved sessions.

use eframe::egui::{self, Align, Layout, RichText, Ui};

use super::widgets::*;
use crate::app::App;
use crate::training::session_row_text;

pub fn show(app: &mut App, ui: &mut Ui) {
    let t = app.t();
    let h = &app.store.history;
    if h.is_empty() {
        muted(
            ui,
            t,
            if app.store.enabled {
                "No saved sessions yet. A summary is saved when you reset or close a session."
            } else {
                "Turn on “Remember settings and script” in Settings to keep session summaries."
            },
        );
    }
    let mut delete = None;
    let list_h = (ui.available_height() - 40.0).max(40.0);
    egui::ScrollArea::vertical().max_height(list_h).auto_shrink(false).show(ui, |ui| {
        for i in (0..h.len()).rev() {
            let (when, detail, trend) = session_row_text(&h[i], i.checked_sub(1).map(|j| &h[j]));
            card(ui, t, 10, |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.horizontal(|ui| {
                    mono_label(ui, when, 12.0, t.text);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ghost(ui, t, "Delete", false).clicked() {
                            delete = Some(i);
                        }
                    });
                });
                ui.label(RichText::new(detail).size(12.0).color(t.muted));
                mono_label(ui, trend, 10.5, t.muted);
            });
        }
    });
    if let Some(i) = delete {
        app.delete_session(i);
    }
    let w = ui.available_width();
    if action(ui, t, "Clear History", false, !app.store.history.is_empty(), w).clicked() {
        app.clear_history();
    }
}
