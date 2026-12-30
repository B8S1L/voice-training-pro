//! Analysis, device and app improvements in 1.4.

mod common;

use common::{temp_dir, voice, vowel, VOWELS};
#[cfg(unix)]
use voice_training_pro::alsa_names;
use voice_training_pro::app::App;
use voice_training_pro::audio::{self, stall_limit};
use voice_training_pro::dsp::*;
use voice_training_pro::i18n::{self, Lang};

#[test]
fn stats_stay_exact_in_long_sessions() {
    let mut s = SessionStats::new();
    for i in 0..40000 {
        s.add(173.371 + (i % 2) as f64 * 0.02, None);
    }
    assert!(s.is_exact());
    assert!((s.snapshot(170.0, 180.0).median - 173.381).abs() < 0.002);
}

#[test]
fn octave_guard_follows_clear_evidence_at_once() {
    let p = |hz| PitchResult { hz, confidence: 0.85 };
    let mut g = OctaveGuard::default();
    g.enabled = true;
    g.check(p(150.0));
    assert_eq!(g.check_with_evidence(p(300.0), Some(0.8)).hz, 150.0);
    assert_eq!(g.check_with_evidence(p(300.0), Some(0.02)).hz, 300.0);
    assert_eq!(g.check_with_evidence(p(150.0), Some(0.8)).hz, 150.0);
}

#[test]
fn formant_correction_reduces_vowel_spread() {
    let (mut raw, mut fixed) = (0.0, 0.0);
    let mut n = 0;
    for (f1, f2, f3) in VOWELS {
        for f0 in [120.0, 180.0] {
            let mut a = VoiceAnalyzer::new(48000);
            let x = vowel(f0, &[(f1, 80.0), (f2, 100.0), (f3, 140.0), (3500.0, 200.0)], -12.0, 0.0, a.window_size, 48000);
            let Some(h) = a.analyze(&x, 0.0).harmonics else { continue };
            raw += (h.h1_h2_db - 12.0).abs();
            fixed += (h.corrected_h1_h2_db - 12.0).abs();
            n += 1;
        }
    }
    assert!(n >= 12);
    assert!(fixed < raw, "raw {raw} corrected {fixed}");
    assert!(vocal_tract_correction(150.0, [(0.0, 0.0); 2], 0.0).is_none());
}

#[test]
fn tone_is_removed_while_speaking() {
    let sr = 48000;
    let mut a = VoiceAnalyzer::new(sr);
    a.tone_hz = 330.0;
    let n = a.window_size;
    let v = voice(170.0, sr, 1.0, 0.15);
    let tone = |i: usize| (0.15 * (std::f64::consts::TAU * 330.0 * i as f64 / sr as f64).sin()) as f32;
    let alone: Vec<f32> = (0..n).map(tone).collect();
    assert!(a.analyze_at(&alone, 0.0, 0).bleed);
    let mixed: Vec<f32> = v.iter().enumerate().map(|(i, s)| s + tone(i)).collect();
    let mut last = AnalysisFrame::default();
    for k in 1..10 {
        let at = k * 960;
        last = a.analyze_at(&mixed[at..at + n], k as f64 * 0.02, at as u64);
    }
    assert!(last.tone_removed && last.voiced, "{last:?}");
    assert!((last.pitch - 170.0).abs() < 3.0);
}

#[test]
fn disconnects_are_noticed_sooner_and_recoverable() {
    assert!(stall_limit(true, true) < stall_limit(true, false));
    assert!(stall_limit(false, true) <= 1.0);
    let mut app = App::new(Some(temp_dir("reconnect")), false);
    app.await_device("mic".into());
    assert!(app.reconnecting() && app.health.is_some());
    app.toggle_listening();
    assert!(!app.reconnecting() && app.health.is_none());
}

#[test]
#[cfg(unix)]
fn alsa_devices_get_friendly_names() {
    let d = temp_dir("alsa");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("cards"), " 0 [PCH            ]: HDA-Intel - HDA Intel PCH\n                      HDA Intel PCH at 0xf7\n 1 [Mic            ]: USB-Audio - Yeti\n").unwrap();
    std::fs::write(d.join("pcm"), "00-00: ALC892 Analog : ALC892 Analog : playback 1 : capture 1\n00-03: HDMI 0 : HDMI 0 : playback 1\n01-00: USB Audio : USB Audio : capture 1\n").unwrap();
    std::fs::write(d.join("+sound:card1"), "E:ID_BUS=usb\nE:ID_VENDOR_ENC=Blue\\x20Microphones\nE:ID_MODEL_ENC=Yeti\\x20Stereo\\x20Microphone\n").unwrap();
    let name = |id| alsa_names::lookup_in(id, &d, &d).unwrap();
    assert_eq!(name("plughw:CARD=PCH,DEV=0"), "Built-in Audio · Analog");
    assert_eq!(name("plughw:CARD=PCH,DEV=3"), "HDMI 1");
    assert_eq!(name("plughw:CARD=Mic,DEV=0"), "Blue Microphones Yeti Stereo Microphone");
    assert!(alsa_names::parse_id("hw:CARD=../x").is_none());
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn summary_csv_and_driver_errors_are_translated() {
    let d = temp_dir("csv14");
    std::fs::create_dir_all(&d).unwrap();
    let mut app = App::new(Some(d.join("cfg")), false);
    app.stats.add(160.0, None);
    app.set_language(Lang::De);
    let s = app.copy_summary().unwrap();
    assert!(!s.contains("Session Summary") && !s.contains("Voiced time"), "{s}");
    let csv = std::fs::read_to_string(app.export_csv(Some(d.join("a.csv"))).unwrap()).unwrap();
    assert!(csv.contains(i18n::translate(Lang::De, "Metric")) && !csv.contains("voiced_seconds"));
    let rows = i18n::rows();
    for e in audio::AUDIO_ERRORS.iter().chain(&["10th percentile (Hz)", "Frames", "Notes: {0}", "Built-in Audio"]) {
        assert!(rows.iter().any(|r| r[0] == *e), "{e}");
    }
    i18n::set(Lang::En);
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn small_windows_keep_the_sidebar() {
    let w = eframe::egui::vec2(760.0, 600.0);
    let z = voice_training_pro::ui::fit_zoom(w, 1.0);
    assert!(z >= 0.8);
    assert!(w.x / z - 28.0 >= voice_training_pro::ui::SIDE_BY_SIDE);
}

#[test]
fn tone_canceller_follows_clock_drift() {
    use voice_training_pro::tone_cancel::ToneCanceller;
    let (sr, n) = (48000u32, 2048usize);
    for drift in [0.02, 0.2] {
        let mut c = ToneCanceller::new(sr, n);
        c.set_tone(200.0);
        let x: Vec<f32> = (0..sr as usize * 6).map(|i| (0.2 * (std::f64::consts::TAU * (200.0 + drift) * i as f64 / sr as f64).sin()) as f32).collect();
        for k in 0..100 {
            c.learn(&x[k * 960..k * 960 + n], (k * 960) as u64);
        }
        let at = 250 * 960;
        c.cancel(&x[at..at + n], at as u64, 200.0);
        assert!(rms_dbfs(&c.out) < rms_dbfs(&x[at..at + n]) - 30.0, "drift {drift}");
    }
}
