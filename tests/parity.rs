//! Feature parity: stats, spectrogram, storage, themes and the app flow.

mod common;

use std::time::Instant;

use common::{series, temp_dir, voice};
use eframe::egui::{self, Color32};
use voice_training_pro::app::{App, Drawer, View};
use voice_training_pro::audio::{AudioEngine, REPLAY_SECONDS};
use voice_training_pro::dsp::*;
use voice_training_pro::playback::{ReplayPlayer, REPLAY_LENGTHS};
use voice_training_pro::storage::{self, iso_now, Settings, SettingsStore};
use voice_training_pro::themes::{self, hex, index_of, THEMES};
use voice_training_pro::ui::{self, widgets::histogram_bars};
use voice_training_pro::{app, dsp};

#[test]
fn stats_exact_rollover_reset() {
    let mut s = SessionStats::default();
    for v in [100.0, 150.0, 200.0, 250.0] {
        s.add(v, None);
    }
    let snap = s.snapshot(140.0, 210.0);
    assert_eq!((snap.minimum, snap.maximum), (100.0, 250.0));
    assert!((snap.median - 175.0).abs() < 1e-6 && (snap.in_target_pct - 50.0).abs() < 1e-6);

    let mut s = SessionStats::new(1000);
    for _ in 0..2 {
        for i in 0..5000 {
            s.add(100.0 + 200.0 * i as f64 / 4999.0, None);
        }
    }
    assert!(!s.is_exact());
    let snap = s.snapshot(100.0, 200.0);
    assert_eq!(snap.count, 10000);
    assert!((snap.median - 200.0).abs() < 0.1);
    assert!((snap.in_target_pct - 50.0).abs() < 1.0);
    s.reset();
    assert_eq!(s.percentile(50.0), 0.0);
    assert!(s.is_exact());
    s.add(150.0, None);
    assert_eq!(s.snapshot(100.0, 200.0).median, 150.0);
}

#[test]
fn csv_export() {
    let mut s = SessionStats::default();
    s.add(150.0, None);
    s.add(250.0, None);
    let path = std::env::temp_dir().join(format!("vtp-csv-{}.csv", std::process::id()));
    s.export_csv(&path, 100.0, 200.0).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert!(text.contains("frames,2"));
    let bins = text.split("bin_low_hz,bin_high_hz,frames\n").nth(1).unwrap();
    let total: u64 = bins.lines().map(|l| l.rsplit(',').next().unwrap().parse::<u64>().unwrap()).sum();
    assert_eq!(total, 2);
}

#[test]
fn spectrogram_buffer_and_axis() {
    let mut b = SpectrogramBuffer::new();
    assert_eq!(b.capacity(), 500);
    for i in 0..1200 {
        b.push(SpectroColumn { t: i as f64 * 0.02, data: [0.5; SPECTRUM_BINS], ..Default::default() });
    }
    assert_eq!(b.len(), 500);
    assert!(b.get(0).t < b.get(499).t);
    b.push_gap(30.0);
    assert!(b.get(499).data.iter().all(|&v| v == 0.0));
    assert!(spectrum_axis(2000.0, false)[95] < 2000.0);
    assert!(spectrum_axis(6000.0, true).windows(2).all(|w| w[1] > w[0]));
    assert!(spectrum_remap(4000.0, true).iter().all(|&i| i < SPECTRUM_BINS));
}

#[test]
fn disabled_store_writes_nothing() {
    let dir = std::env::temp_dir().join(format!("vtp-store-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut store = SettingsStore::new(Some(dir.clone()));
    assert!(!store.enabled);
    assert!(!store.save(&Settings::default()).unwrap());
    store.record_session(Summary { frames: 3, ..Default::default() });
    assert!(store.history.is_empty());
    assert!(!dir.exists());

    let s = Settings { theme: "Forest Moss".into(), custom_script: "hi".into(), ..Default::default() };
    store.enable(&s).unwrap();
    store.record_session(Summary { frames: 3, median_hz: 150.0, ended_at: iso_now(), ..Default::default() });
    store.save(&s).unwrap();
    let mut again = SettingsStore::new(Some(dir.clone()));
    assert!(again.enabled);
    assert_eq!(again.load().unwrap(), s);
    assert_eq!(again.history[0].median_hz, 150.0);
    assert!(again.delete_session(0));
    again.disable().unwrap();
    assert!(!again.path.exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn malformed_fields_fall_back() {
    let dir = std::env::temp_dir().join(format!("vtp-store2-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("settings.json"), r#"{"noise_gate":"x","theme":"Clean Light","glide":[true,100,200],"history":[1,{"frames":2}]}"#).unwrap();
    let mut store = SettingsStore::new(Some(dir.clone()));
    let s = store.load().unwrap();
    assert_eq!(s.noise_gate, -50.0);
    assert_eq!(s.theme, "Clean Light");
    assert_eq!(s.glide, (true, 100.0, 200.0));
    assert_eq!(store.history.len(), 1);
    std::fs::remove_dir_all(&dir).unwrap();
}

fn lum(c: Color32) -> f64 {
    let l = |v: u8| {
        let c = v as f64 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * l(c.r()) + 0.7152 * l(c.g()) + 0.0722 * l(c.b())
}
fn contrast(a: Color32, b: Color32) -> f64 {
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

#[test]
fn themes_present_and_readable() {
    assert_eq!(THEMES[0].name, "Midnight Studio");
    let t = &THEMES[index_of("Forest Moss").unwrap()];
    assert_eq!(t.good, hex(0x4ADE80));
    assert!(contrast(t.text, t.card) > 7.0);
    assert!(contrast(t.muted, t.card) > 4.5);
    assert!(contrast(t.on_accent, t.accent) > 4.5);
    for n in ["Cyberpunk Neon", "Warm Analog", "Clean Light"] {
        assert!(index_of(n).is_some());
    }
}

#[test]
fn capture_gap_and_shutdown() {
    let dir = temp_dir("gap");
    let mut app = App::new(Some(dir.clone()), false);
    app.engine.configure(44100, None);
    app.begin_analysis(None);
    app.engine.feed(&voice(165.0, 44100, 0.4, 0.3), 1);
    let start = Instant::now();
    while app.stats.count() < 10 && start.elapsed().as_secs() < 5 {
        std::thread::sleep(std::time::Duration::from_millis(5));
        app.step(0.016);
    }
    assert!((app.shown.unwrap().display_pitch - 165.0).abs() < 2.0);
    app.update_stats();
    assert!((app.snap.in_target_pct - 100.0).abs() < 1e-6);
    assert!(app.pitch.last().unwrap().hz > 0.0);
    app.stop_listening();
    assert_eq!(app.pitch.last().unwrap().hz, 0.0);
    assert!(app.clock > app.last_frame_t);
    assert!(app.shown.is_none());
    assert!(app.engine.buffered_seconds() > 0.0);
    app.clear_replay();
    assert_eq!(app.engine.history.available(), 0);
    app.engine.feed(&[0.1; 100], 1);
    app.shutdown();
    assert_eq!(app.engine.history.available(), 0);
    assert!(!dir.exists());
}

#[test]
fn persistence_flow() {
    let dir = temp_dir("persist");
    let mut app = App::new(Some(dir.clone()), false);
    app.request_persistence(true);
    for hz in [150.0, 160.0, 170.0] {
        app.stats.add(hz, None);
        app.reset_session();
    }
    assert_eq!(app.store.history.len(), 3);
    app.delete_session(2);
    app.request_persistence(false);
    assert!(app.confirm_wipe);
    app.resolve_wipe(false);
    assert!(app.store.enabled);
    app.theme = themes::index_of("Forest Moss").unwrap();
    app.shutdown();
    let mut again = App::new(Some(dir.clone()), false);
    assert_eq!(again.t().name, "Forest Moss");
    assert_eq!(again.store.history.len(), 2);
    again.request_persistence(false);
    again.resolve_wipe(true);
    assert!(!dir.join("settings.json").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn renders_every_view_theme_and_drawer() {
    let ctx = egui::Context::default();
    themes::install_fonts(&ctx);
    let dir = std::env::temp_dir().join(format!("vtp-ui-{}", std::process::id()));
    let mut app = app::App::new(Some(dir.clone()), false);
    let mut a = dsp::VoiceAnalyzer::new(48000);
    let sig = series(165.0, &[1.0, 0.5, 0.3, 0.2], a.window_size, 48000);
    let frames: Vec<_> = (0..100).map(|i| a.analyze(&sig, i as f64 * 0.02)).collect();
    app.feed_frames(&frames);
    app.spectrum.show_harmonics = true;
    app.glide.enabled = true;
    let frame = |app: &mut app::App, size: egui::Vec2| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            events: vec![egui::Event::PointerMoved(egui::pos2(size.x * 0.3, size.y * 0.45))],
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| ui::draw(app, ctx));
        assert!(!out.shapes.is_empty());
    };
    for i in 0..themes::THEMES.len() {
        app.theme = i;
        app.t().apply(&ctx);
        for v in View::ALL {
            app.set_view(v);
            app.step(0.016);
            frame(&mut app, egui::vec2(1440.0, 900.0));
        }
    }
    for d in [Drawer::Prompts, Drawer::Settings, Drawer::History, Drawer::Training, Drawer::Shortcuts] {
        app.drawer = Some(d);
        frame(&mut app, egui::vec2(1440.0, 900.0));
        frame(&mut app, egui::vec2(760.0, 600.0));
    }
    app.drawer = None;
    app.confirm_wipe = true;
    frame(&mut app, egui::vec2(1280.0, 720.0));
    app.confirm_wipe = false;
    app.shutdown();
    assert!(!dir.exists());
    for font in [egui::FontId::proportional(12.0), egui::FontId::monospace(12.0)] {
        for c in "¢·–—“”•…‹›→↻−▲▼●×".chars() {
            assert!(ctx.fonts_mut(|f| f.has_glyph(&font, c)), "missing glyph {c} in {font:?}");
        }
    }
}

#[test]
fn out_of_range_values_are_clamped() {
    let mut s = SessionStats::default();
    s.add(20.0, None);
    s.add(900.0, None);
    s.add(f64::NAN, None);
    assert_eq!(s.count(), 2);
    assert_eq!(s.bins()[0], 1);
    assert_eq!(s.bins()[HISTOGRAM_BINS - 1], 1);
    assert_eq!(histogram_bars(&s).iter().sum::<u64>(), 2);
}

#[test]
fn replay_lengths_and_ceiling() {
    assert_eq!(REPLAY_LENGTHS, [5.0, 10.0, 15.0, 30.0]);
    assert_eq!(ReplayPlayer::default().length_seconds, 10.0);
    let mut e = AudioEngine::new();
    e.configure(8000, None);
    e.feed(&vec![0.1; 8000 * 35], 1);
    assert_eq!(e.buffered_seconds(), REPLAY_SECONDS);
    for len in REPLAY_LENGTHS {
        assert_eq!(e.snapshot(Some(len)).len(), (len * 8000.0) as usize);
    }
    let mut app = App::new(Some(temp_dir("lengths")), false);
    app.set_replay_length(7.0);
    assert_eq!(app.replay.length_seconds, 10.0);
}

#[test]
fn storage_locations() {
    assert!(storage::config_dir().ends_with("voice-training-pro"));
    assert!(storage::export_dir().ends_with("voice-training-pro/exports"));
}

#[test]
fn pause_and_inspect() {
    let mut app = App::new(Some(temp_dir("inspect")), false);
    let mut a = VoiceAnalyzer::new(48000);
    let sig = series(165.0, &[1.0, 0.5, 0.3], a.window_size, 48000);
    let frames: Vec<_> = (0..50).map(|i| a.analyze(&sig, i as f64 * 0.02)).collect();
    app.feed_frames(&frames);
    app.set_paused(true);
    let later: Vec<_> = (50..100).map(|i| a.analyze(&sig, i as f64 * 0.02)).collect();
    app.feed_frames(&later);
    app.set_view(View::Pitch);
    assert!((app.pitch.now - 0.98).abs() < 1e-9);
    let s = app.pitch.inspect(-0.5).unwrap();
    assert!((s.hz - 165.0).abs() < 2.0);
    app.set_view(View::Spectrogram);
    let info = app.spectrogram.inspect(-0.2, 0.5).unwrap();
    assert!((info.hz - 165.0).abs() < 2.0);
    app.spectrogram.set_axis(2000.0, true);
    assert!((app.spectrogram.hz_at(app.spectrogram.fraction(800.0)) - 800.0).abs() < 1e-6);
    app.set_paused(false);
    assert!((app.pitch.now - 1.98).abs() < 1e-9);
}

#[test]
fn low_signal_hint() {
    let mut app = App::new(Some(temp_dir("quiet")), false);
    let mut a = VoiceAnalyzer::new(48000);
    let silence = vec![0.0; a.window_size];
    let frames: Vec<_> = (0..200).map(|i| a.analyze(&silence, i as f64 * 0.02)).collect();
    app.feed_frames(&frames);
    assert!(app.low_signal.unwrap().contains("No input"));
    let sig = series(165.0, &[1.0, 0.5], a.window_size, 48000);
    app.feed_frames(&[a.analyze(&sig, 4.0)]);
    assert!(app.low_signal.is_none());
}
