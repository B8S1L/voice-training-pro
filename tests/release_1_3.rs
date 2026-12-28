//! Features added in 1.3.

mod common;

use std::collections::HashSet;

use common::temp_dir;
use eframe::egui;
use voice_training_pro::app::{App, Drawer, View};
use voice_training_pro::dsp::Summary;
use voice_training_pro::i18n::{self, Lang};
use voice_training_pro::prompts::{builtin, split_phrases};
use voice_training_pro::storage::NOTES_LIMIT;
use voice_training_pro::{themes, ui};

#[test]
fn session_notes_are_saved_with_each_session() {
    let dir = temp_dir("notes");
    let mut app = App::new(Some(dir.clone()), false);
    app.request_persistence(true);
    app.stats.add(160.0, None);
    app.notes = "  Morning warm-up  ".into();
    app.reset_session();
    assert!(app.notes.is_empty());
    assert_eq!(app.store.history[0].notes, "Morning warm-up");

    app.stats.add(170.0, None);
    app.notes = "Evening".into();
    app.shutdown();

    let mut again = App::new(Some(dir.clone()), false);
    assert!(again.notes.is_empty());
    assert_eq!(again.store.history[1].notes, "Evening");
    again.set_session_notes(0, &"x".repeat(400));
    again.shutdown();

    let last = App::new(Some(dir.clone()), false);
    assert_eq!(last.store.history[0].notes.chars().count(), NOTES_LIMIT);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn notes_stay_put_without_storage() {
    let mut app = App::new(Some(temp_dir("notes-off")), false);
    app.stats.add(160.0, None);
    app.notes = "Keep me".into();
    app.reset_session();
    assert_eq!(app.notes, "Keep me");
}

fn placeholders(s: &str) -> Vec<usize> {
    let mut v: Vec<usize> = (0..10).filter(|i| s.contains(&format!("{{{i}}}"))).collect();
    v.sort();
    v
}

#[test]
fn translations_are_complete() {
    let mut seen = HashSet::new();
    for row in i18n::rows() {
        assert!(seen.insert(row[0]), "duplicate {}", row[0]);
        for t in &row[1..] {
            assert!(!t.trim().is_empty(), "empty translation for {}", row[0]);
            assert_eq!(placeholders(row[0]), placeholders(t), "placeholders in {t}");
        }
    }
    assert_eq!(Lang::from_code("es_MX.UTF-8"), Some(Lang::Es));
    assert_eq!(Lang::from_code("ja"), None);
    i18n::set(Lang::Fr);
    assert_eq!(i18n::trf("Phrase {0}/{1}", &[&2, &5]), "Phrase 2/5");
    i18n::set(Lang::Es);
    assert_eq!(i18n::trf("Phrase {0}/{1}", &[&2, &5]), "Frase 2/5");
    for l in Lang::ALL {
        i18n::set(l);
        assert_eq!(split_phrases(builtin(3).unwrap().1).len(), 5);
        assert!(split_phrases(builtin(0).unwrap().1).len() >= 4);
    }
    i18n::set(Lang::En);
}

#[test]
fn every_language_renders_and_persists() {
    let ctx = egui::Context::default();
    themes::install_fonts(&ctx);
    let dir = temp_dir("langs");
    let mut app = App::new(Some(dir.clone()), false);
    app.request_persistence(true);
    app.store.history.push(Summary { frames: 10, median_hz: 160.0, notes: "hello".into(), ..Default::default() });
    app.t().apply(&ctx);
    let frame = |app: &mut App| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0))),
            ..Default::default()
        };
        assert!(!ctx.run(input, |ctx| ui::draw(app, ctx)).shapes.is_empty());
    };
    for l in Lang::ALL {
        app.set_language(l);
        for v in View::ALL {
            app.set_view(v);
            frame(&mut app);
        }
        for d in [Drawer::Prompts, Drawer::Settings, Drawer::History, Drawer::Training, Drawer::Shortcuts] {
            app.drawer = Some(d);
            app.editing_note = Some((0, "draft".into()));
            frame(&mut app);
        }
        app.drawer = None;
    }
    let chars: HashSet<char> = i18n::rows().iter().flatten().flat_map(|s| s.chars()).filter(|c| !c.is_control()).collect();
    for font in [egui::FontId::proportional(12.0), egui::FontId::monospace(12.0)] {
        for &c in &chars {
            assert!(ctx.fonts_mut(|f| f.has_glyph(&font, c)), "missing glyph {c} in {font:?}");
        }
    }
    app.set_language(Lang::De);
    app.shutdown();
    let again = App::new(Some(dir.clone()), false);
    assert_eq!(again.language, Lang::De);
    i18n::set(Lang::En);
    std::fs::remove_dir_all(&dir).unwrap();
}
