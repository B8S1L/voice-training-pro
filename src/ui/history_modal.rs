//! Recent saved sessions and long-term progress.

use eframe::egui::{self, Align, Align2, Layout, Pos2, Rect, RichText, Sense, Shape, Ui, Vec2};

use super::widgets::*;
use crate::app::App;
use crate::dsp::Summary;
use crate::themes::{alpha, Theme};
use crate::training::{session_row_text, ProgressMetric};

pub fn show(app: &mut App, ui: &mut Ui) {
    let t = app.t();
    if app.store.history.is_empty() {
        muted(
            ui,
            t,
            if app.store.enabled {
                "No saved sessions yet. A summary is saved when you reset or close a session."
            } else {
                "Turn on “Remember settings and script” in Settings to keep session summaries and see your progress over time."
            },
        );
    } else {
        section(ui, t, "Progress");
        let cur = app.progress_metric.min(ProgressMetric::ALL.len() - 1);
        if let Some(i) = segmented(ui, t, &ProgressMetric::NAMES, cur) {
            app.progress_metric = i;
        }
        let metric = ProgressMetric::ALL[app.progress_metric.min(ProgressMetric::ALL.len() - 1)];
        let height = (ui.available_height() * 0.38).clamp(110.0, 190.0);
        chart(ui, t, &app.store.history, metric, height);
        let h = &app.store.history;
        let total: f64 = h.iter().map(|s| s.voiced_seconds).sum();
        let trend = match metric.trend(h) {
            Some(d) if metric == ProgressMetric::InTarget => trf("Trend {0}", &[&format!("{d:+.1} pts")]),
            Some(d) => trf("Trend {0}", &[&format!("{d:+.1}{}", metric.unit())]),
            None => tr("Save another session to see a trend").into(),
        };
        mono_label(ui, trf("{0} · {1} sessions · {2} min total", &[&trend, &h.len(), &n0(total / 60.0)]), 10.5, t.muted)
            .on_hover_text(tr("Average of your latest sessions compared with your earliest ones"));
        ui.separator();
    }
    let h = &app.store.history;
    let editing = &mut app.editing_note;
    let mut delete = None;
    let mut save = None;
    let list_h = (ui.available_height() - 40.0).max(40.0);
    egui::ScrollArea::vertical().max_height(list_h).auto_shrink(false).show(ui, |ui| {
        for i in (0..h.len()).rev() {
            let (when, detail, trend) = session_row_text(&h[i], i.checked_sub(1).map(|j| &h[j]));
            card(ui, t, 10, |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                let is_editing = editing.as_ref().is_some_and(|e| e.0 == i);
                ui.horizontal(|ui| {
                    mono_label(ui, when, 12.0, t.text);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ghost(ui, t, "Delete", false).clicked() {
                            delete = Some(i);
                        }
                        if !is_editing {
                            let label = if h[i].notes.is_empty() { "Add note" } else { "Edit note" };
                            if ghost(ui, t, label, false).clicked() {
                                *editing = Some((i, h[i].notes.clone()));
                            }
                        }
                    });
                });
                ui.label(RichText::new(detail).size(12.0).color(t.muted));
                mono_label(ui, trend, 10.5, t.muted);
                if let Some((_, draft)) = editing.as_mut().filter(|e| e.0 == i) {
                    ui.add(
                        egui::TextEdit::multiline(draft)
                            .id_salt(("session-note", i))
                            .char_limit(crate::storage::NOTES_LIMIT)
                            .desired_rows(2)
                            .desired_width(f32::INFINITY)
                            .hint_text(tr("Notes for this session")),
                    );
                    let mut close = false;
                    ui.horizontal(|ui| {
                        if ui.button(tr("Save")).clicked() {
                            save = Some((i, draft.clone()));
                            close = true;
                        }
                        if ui.button(tr("Cancel")).clicked() {
                            close = true;
                        }
                    });
                    if close {
                        *editing = None;
                    }
                } else if !h[i].notes.is_empty() {
                    ui.label(RichText::new(&h[i].notes).size(12.0).italics().color(t.text));
                }
            });
        }
    });
    if let Some((i, notes)) = save {
        app.set_session_notes(i, &notes);
    }
    if let Some(i) = delete {
        app.delete_session(i);
    }
    let w = ui.available_width();
    if action(ui, t, "Clear History", false, !app.store.history.is_empty(), w).clicked() {
        app.clear_history();
    }
}

fn chart(ui: &mut Ui, t: &Theme, h: &[Summary], metric: ProgressMetric, height: f32) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 8, t.inset);
    let plot = Rect::from_min_max(rect.min + Vec2::new(40.0, 12.0), rect.max - Vec2::new(12.0, 20.0));
    let (lo, hi) = metric.range(h);
    let y_of = |v: f64| plot.bottom() - ((v - lo) / (hi - lo).max(1e-6)).clamp(0.0, 1.0) as f32 * plot.height();
    let n = h.len();
    let x_of = |i: usize| if n < 2 { plot.center().x } else { plot.left() + plot.width() * i as f32 / (n - 1) as f32 };

    for k in 0..=2 {
        let v = lo + (hi - lo) * k as f64 / 2.0;
        let y = y_of(v);
        p.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], stroke(1.0, alpha(t.muted, 0.14)));
        let text = if hi < 10.0 { label!("{v:.1}") } else { label!("{v:.0}") };
        p.text(Pos2::new(plot.left() - 6.0, y), Align2::RIGHT_CENTER, text.as_str(), mono(9.5), t.muted);
    }

    if metric == ProgressMetric::Median {
        // Shade the target band each session used.
        let half = if n < 2 { plot.width() / 2.0 } else { plot.width() / (n - 1) as f32 / 2.0 };
        for (i, s) in h.iter().enumerate() {
            if s.target_high_hz > s.target_low_hz {
                let x = x_of(i);
                let band = Rect::from_min_max(
                    Pos2::new((x - half).max(plot.left()), y_of(s.target_high_hz)),
                    Pos2::new((x + half).min(plot.right()), y_of(s.target_low_hz)),
                );
                p.rect_filled(band, 0, alpha(t.good, 0.14));
            }
        }
    }

    let pts: Vec<Pos2> = h.iter().enumerate().map(|(i, s)| Pos2::new(x_of(i), y_of(metric.value(s)))).collect();
    let color = if metric == ProgressMetric::InTarget { t.good } else { t.accent };
    if n > 1 {
        p.add(Shape::line(pts.clone(), stroke(2.0, color)));
    }
    let hover = resp.hover_pos().filter(|q| rect.contains(*q)).map(|q| {
        if n < 2 { 0 } else { (((q.x - plot.left()) / plot.width()).clamp(0.0, 1.0) * (n - 1) as f32).round() as usize }
    });
    for (i, &pt) in pts.iter().enumerate() {
        let r = if hover == Some(i) { 4.5 } else if n > 25 { 1.8 } else { 3.0 };
        p.circle_filled(pt, r, color);
    }
    let date = |s: &Summary| s.ended_at.get(..10).unwrap_or("").to_string();
    if let (Some(a), Some(b)) = (h.first(), h.last()) {
        p.text(Pos2::new(plot.left(), plot.bottom() + 4.0), Align2::LEFT_TOP, date(a), mono(9.5), t.faint);
        if n > 1 {
            p.text(Pos2::new(plot.right(), plot.bottom() + 4.0), Align2::RIGHT_TOP, date(b), mono(9.5), t.faint);
        }
    }
    if let Some(i) = hover {
        let s = &h[i];
        let x = pts[i].x;
        p.line_segment([Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())], stroke(1.0, alpha(t.text, 0.25)));
        let when: String = s.ended_at.replace('T', " ").chars().take(16).collect();
        readout_box(&p, t, plot, x, format!("{when}\n{:.1}{}", metric.value(s), metric.unit()));
    }
}
