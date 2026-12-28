//! Training features: coaching, drills, bands and playback controls.

mod common;

use common::{series, temp_dir};
use voice_training_pro::app::{App, Drawer};
use voice_training_pro::dsp::*;
use voice_training_pro::prompts::{self, split_phrases, tab_title, DRILLS};
use voice_training_pro::training::*;

#[test]
fn intonation_coaching_summary() {
    let (mut flat, mut wide) = (SessionStats::default(), SessionStats::default());
    for i in 0..200 {
        flat.add(150.0 + (i % 3) as f64, None);
        wide.add(120.0 + i as f64 * 0.6, None);
    }
    assert_eq!(flat.intonation().cue, "Monotone");
    assert_eq!(wide.intonation().cue, "Expressive");
    assert_eq!(coaching_cue(160.0, 145.0, 185.0), "In band");
    assert_eq!(coaching_cue(140.0, 145.0, 185.0), "Slightly below");
    assert_eq!(coaching_cue(300.0, 145.0, 185.0), "Above band");
    let mut s = SessionStats::default();
    for hz in [150.0, 160.0, 170.0] {
        s.add(hz, None);
    }
    let r = format_summary(&s.summary(145.0, 185.0), "Felt relaxed", "2026-12-28 10:00");
    for e in ["Range:", "Median: 160.0 Hz", "Time in target: 100.0%", "Notes: Felt relaxed"] {
        assert!(r.contains(e), "{e}");
    }
}

#[test]
fn octave_guard_and_phrases() {
    let mut g = OctaveGuard::default();
    let p = |hz, confidence| PitchResult { hz, confidence };
    assert!(g.check(p(300.0, 0.85)).voiced());
    g.enabled = true;
    g.check(p(150.0, 0.9));
    assert_eq!(g.check(p(300.0, 0.85)).hz, 150.0);
    assert_eq!(g.corrected, 1);
    assert!(g.check(p(152.0, 0.9)).voiced());
    assert_eq!(g.check(p(304.0, 0.99)).hz, 304.0);

    let mut tr = PhraseTracker::default();
    let mut t = 0.0;
    for _ in 0..2 {
        for i in 0..55 {
            tr.update(t, i < 25);
            t += 0.02;
        }
    }
    assert_eq!(tr.count, 2);
    assert!(tr.longest > 0.4);
}

#[test]
fn phrases_split() {
    assert_eq!(split_phrases("One. Two! Three?"), ["One.", "Two!", "Three?"]);
    assert_eq!(split_phrases("1. First\n2. Second"), ["First", "Second"]);
    assert!(split_phrases("  ").is_empty());
    assert_eq!(split_phrases(DRILLS[0].1).len(), 5);
    assert_eq!(tab_title(6), "Custom script");
}

#[test]
fn bands_clamp_and_lock() {
    let mut b = Bands::default();
    b.set_max(100.0);
    assert!(b.target().0 < b.target().1);
    b.set_min(499.0);
    assert_eq!(b.target(), (495.0, 500.0));
    b.restore();
    assert_eq!(b.target(), (145.0, 185.0));
    b.locked = true;
    b.select(0);
    b.set_min(100.0);
    assert_eq!(b.target(), (145.0, 185.0));
    assert!(quick_check(&b, None).contains("locked"));
}

#[test]
fn stepper_flow() {
    let mut s = DrillStepper::default();
    s.set_text(prompts::PASSAGES[0].1);
    assert!(s.phrases.len() > 1);
    assert!(!s.advance());
    assert_eq!(s.step, 1);
    assert!(s.advance());
    assert!(!s.advance());
    assert_eq!((s.index, s.step), (1, 0));
    s.move_phrase(-2);
    assert_eq!(s.index, s.phrases.len() - 1);
}

#[test]
fn history_rows() {
    let a = Summary { ended_at: "2026-12-28T10:00:00".into(), voiced_seconds: 75.0, median_hz: 160.0, in_target_pct: 50.0, ..Default::default() };
    let b = Summary { in_target_pct: 60.0, median_hz: 170.0, ..a.clone() };
    let (w, d, t) = session_row_text(&a, None);
    assert_eq!(w, "2026-12-28 10:00");
    assert!(d.starts_with("1m 15s"));
    assert_eq!(t, "First session");
    assert!(session_row_text(&b, Some(&a)).2.starts_with("▲ +10.0"));
}

#[test]
fn controls() {
    let mut app = App::new(Some(temp_dir("ctl")), false);
    app.apply_preset(4);
    assert!((app.tone.frequency - 261.63).abs() < 0.01);
    app.set_tone_volume(10.0);
    assert!((app.tone.frequency - 261.63).abs() < 0.01);
    app.tone_to_target();
    assert_eq!(app.tone.frequency, 164.0);
    app.set_replay_length(30.0);
    assert_eq!(app.replay.length_seconds, 30.0);
    app.toggle_drawer(Drawer::Prompts);
    app.toggle_drawer(Drawer::Settings);
    assert_eq!(app.drawer, Some(Drawer::Settings));
    assert!(app.copy_summary().is_none());
    app.stats.add(165.0, None);
    app.notes = "Morning practice".into();
    assert!(app.copy_summary().unwrap().contains("Notes: Morning practice"));
}

#[test]
fn bounded_session_memory() {
    assert_eq!(EXACT_STATS_LIMIT as f64 * HOP_SECONDS, 300.0);
    let mut s = SessionStats::default();
    for i in 0..=EXACT_STATS_LIMIT {
        s.add(120.0 + (i % 100) as f64, None);
    }
    assert!(!s.is_exact());
    assert_eq!(s.bins().iter().sum::<u64>(), s.count());
}

#[test]
fn glide_and_band_defaults() {
    assert_eq!(DEFAULT_BANDS, [(85.0, 155.0), (145.0, 185.0), (180.0, 255.0), (150.0, 220.0)]);
    let mut g = Glide::default();
    assert!(g.markers().is_none());
    g.from_band((145.0, 185.0));
    g.swap();
    assert_eq!(g.markers(), Some((185.0, 145.0)));
    let mut a = VoiceAnalyzer::new(48000);
    let f = a.analyze(&series(165.0, &[1.0, 0.5, 0.3], a.window_size, 48000), 0.0);
    assert!(quick_check(&Bands::default(), Some(&f)).contains("In band"));
}

#[test]
fn history_delete_and_clear() {
    let dir = temp_dir("history");
    let mut app = App::new(Some(dir.clone()), false);
    app.request_persistence(true);
    for hz in [150.0, 170.0] {
        app.stats.add(hz, None);
        app.reset_session();
    }
    assert_eq!(app.store.history.len(), 2);
    app.delete_session(0);
    assert_eq!(app.store.history.len(), 1);
    app.clear_history();
    assert!(app.store.history.is_empty());
    app.shutdown();
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn playback_without_devices_is_safe() {
    let mut app = App::new(Some(temp_dir("nodev")), false);
    app.toggle_replay();
    assert!(app.status.contains("Nothing to replay"));
    app.toggle_tone();
    assert!(app.error.is_some() && !app.tone.is_playing());
    app.error = None;
    app.engine.feed(&[0.1; 4410], 1);
    app.toggle_replay();
    assert!(app.error.is_some() && !app.replaying);
}
