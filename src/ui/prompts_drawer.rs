//! Practice prompts with the guided drill stepper.

use eframe::egui::{self, Align, Layout, RichText, Ui};

use super::widgets::*;
use crate::app::App;
use crate::prompts::{builtin, tab_title, CUSTOM_PLACEHOLDER, DRILL_STEPS, TAB_COUNT};

pub fn show(app: &mut App, ui: &mut Ui) {
    let t = app.t();
    ui.horizontal_wrapped(|ui| {
        for i in 0..TAB_COUNT {
            if pill(ui, t, tab_title(i), app.prompt_tab == i).clicked() && app.prompt_tab != i {
                app.prompt_tab = i;
                app.load_drill();
            }
        }
    });
    let body_h = (ui.available_height() - 40.0).max(40.0);
    let font = sans(app.prompt_size);
    egui::Frame::new().fill(t.inset).corner_radius(8).inner_margin(10).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_height(body_h - 20.0);
        egui::ScrollArea::vertical().id_salt(("prompt", app.prompt_tab)).auto_shrink(false).show(ui, |ui| match builtin(app.prompt_tab) {
            Some((_, text)) => {
                ui.label(RichText::new(text).font(font.clone()).color(t.text));
            }
            None => {
                let edit = egui::TextEdit::multiline(&mut app.custom_script)
                    .font(font.clone())
                    .hint_text(tr(CUSTOM_PLACEHOLDER))
                    .frame(false)
                    .desired_width(f32::INFINITY)
                    .desired_rows(6);
                if ui.add(edit).changed() {
                    app.load_drill();
                }
            }
        });
    });
    let mut replay = false;
    ui.horizontal(|ui| {
        let s = &mut app.stepper;
        if ghost(ui, t, "‹", false).on_hover_text(tr("Previous phrase")).clicked() {
            s.move_phrase(-1);
        }
        mono_label(ui, s.counter(), 12.0, t.text);
        if ghost(ui, t, "›", false).on_hover_text(tr("Next phrase")).clicked() {
            s.move_phrase(1);
        }
        for (i, name) in DRILL_STEPS.iter().enumerate() {
            if i > 0 {
                ui.label(RichText::new("→").color(t.faint));
            }
            if pill(ui, t, name, s.step == i).clicked() {
                replay |= s.set_step(i);
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.button(tr("Next step")).clicked() {
                replay |= s.advance();
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(egui::Label::new(RichText::new(s.cue()).color(t.muted)).truncate()).on_hover_text(s.phrase());
            });
        });
    });
    if replay {
        app.drill_replay();
    }
}
