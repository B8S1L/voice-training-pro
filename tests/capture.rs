//! Microphone capture robustness.

mod common;

use common::temp_dir;
use voice_training_pro::app::App;
use voice_training_pro::audio::AudioEngine;
use voice_training_pro::capture::*;
use voice_training_pro::i18n;

fn wave(tag: u16, ch: u16, rate: u32, bits: u16, sub: Option<u32>) -> Vec<u8> {
    let align = ch * bits / 8;
    let mut b = Vec::new();
    b.extend(tag.to_le_bytes());
    b.extend(ch.to_le_bytes());
    b.extend(rate.to_le_bytes());
    b.extend((rate * align as u32).to_le_bytes());
    b.extend(align.to_le_bytes());
    b.extend(bits.to_le_bytes());
    b.extend((if sub.is_some() { 22u16 } else { 0 }).to_le_bytes());
    if let Some(sub) = sub {
        b.extend(bits.to_le_bytes());
        b.extend(3u32.to_le_bytes());
        b.extend(sub.to_le_bytes());
        b.extend([0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71]);
    }
    b
}

fn tone(n: usize) -> Vec<f32> {
    (0..n).map(|i| 0.3 * (i as f32 * 0.05).sin()).collect()
}

#[test]
fn windows_formats_are_decoded() {
    let l = WaveLayout::parse(&wave(0xFFFE, 2, 48000, 32, Some(3))).unwrap();
    assert_eq!(l, WaveLayout { rate: 48000, channels: 2, encoding: Encoding::F32 });
    assert_eq!(WaveLayout::parse(&wave(0xFFFE, 4, 48000, 24, Some(1))).unwrap().encoding, Encoding::I24);
    assert_eq!(WaveLayout::parse(&wave(1, 1, 16000, 16, None)).unwrap().encoding, Encoding::I16);
    assert!(WaveLayout::parse(&wave(0x55, 1, 16000, 16, None)).is_none());
    assert!(WaveLayout::parse(&[0; 4]).is_none());

    let mut out = Vec::new();
    WaveLayout { rate: 48000, channels: 1, encoding: Encoding::I24 }.decode_append(&[0, 0, 0x40, 0, 0, 0xC0], &mut out);
    assert_eq!(out, [0.5, -0.5]);
    out.clear();
    WaveLayout { rate: 48000, channels: 1, encoding: Encoding::F32 }.decode_append(&f32::NAN.to_le_bytes(), &mut out);
    assert_eq!(out, [0.0]);
}

#[test]
fn mixing_keeps_the_level() {
    let x = tone(4800);
    let level = ac_rms(&x);
    let run = |f: &dyn Fn(f32) -> Vec<f32>| {
        let data: Vec<f32> = x.iter().flat_map(|&v| f(v)).collect();
        let mut out = Vec::new();
        Downmixer::new(f(0.0).len(), 48000).mix(&data, &mut out);
        ac_rms(&out)
    };
    assert!((run(&|v| vec![v, v]) - level).abs() < 1e-4);
    assert!((run(&|v| vec![v, 0.0, 0.0, 0.0]) - level).abs() < 1e-4);
    assert!((run(&|v| vec![0.0, v]) - level).abs() < 1e-4);
    assert!((run(&|v| vec![v, -v]) - level).abs() < 1e-4);
}

#[test]
fn resampler_keeps_duration() {
    let mut r = Resampler::new(16000, 48000);
    let (mut out, mut total) = (Vec::new(), 0);
    for _ in 0..100 {
        r.process(&[0.1; 160], &mut out);
        total += out.len();
    }
    assert!((total as i64 - 48000).abs() <= 2);
}

#[test]
fn boost_and_mixing_apply_to_capture() {
    let mut e = AudioEngine::new();
    e.configure(48000, None);
    e.set_input_boost(20.0);
    let (sink, mut src) = e.channel(2);
    let mut sink = sink.adaptive(48000);
    let data: Vec<f32> = (0..480).flat_map(|i| [if i % 2 == 0 { 0.05 } else { -0.05 }, 0.0]).collect();
    sink.push_interleaved(&data);
    src.drain_into(&e.history);
    assert!((e.snapshot(None)[0] - 0.5).abs() < 1e-4);
}

#[test]
fn windows_problems_are_explained() {
    assert_eq!(windows_error_hint(0x8007_0005), Some(MIC_BLOCKED));
    assert_eq!(windows_error_hint(0x8889_000A), Some(MIC_BUSY));
    assert_eq!(windows_error_hint(0x8000_4005), None);
    assert_eq!(MicLevel::from_controls(true, 1.0).hint(), Some(MIC_MUTED));
    assert_eq!(MicLevel::from_controls(false, 0.0).hint(), Some(MIC_ZERO_VOLUME));
    assert_eq!(MicLevel::from_controls(false, 0.5).hint(), None);
    for s in [MIC_BLOCKED, MIC_BUSY, MIC_GONE, MIC_MUTED, MIC_ZERO_VOLUME, MIC_SILENT_WINDOWS] {
        assert!(i18n::rows().iter().any(|r| r[0] == s), "untranslated: {s}");
    }
}

#[test]
fn microphone_settings_persist() {
    let dir = temp_dir("mic");
    let mut app = App::new(Some(dir.clone()), false);
    app.request_persistence(true);
    app.engine.set_input_boost(12.0);
    app.set_raw_input(true);
    app.shutdown();
    let again = App::new(Some(dir.clone()), false);
    assert_eq!(again.engine.input_boost(), 12.0);
    assert!(again.engine.raw_input);
    std::fs::remove_dir_all(&dir).unwrap();
}

fn frame(ctx: &eframe::egui::Context, app: &mut App, events: Vec<eframe::egui::Event>) -> Vec<(String, eframe::egui::Rect)> {
    use eframe::egui;
    fn collect(s: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
        match s {
            egui::Shape::Text(t) => out.push((t.galley.text().to_string(), t.visual_bounding_rect())),
            egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, out)),
            _ => {}
        }
    }
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0))),
        events,
        ..Default::default()
    };
    let mut out = Vec::new();
    for s in ctx.run(input, |ctx| voice_training_pro::ui::draw(app, ctx)).shapes {
        collect(&s.shape, &mut out);
    }
    out
}

#[test]
fn boost_slider_works_in_settings() {
    use eframe::egui::{Event, PointerButton};
    let ctx = eframe::egui::Context::default();
    voice_training_pro::themes::install_fonts(&ctx);
    let mut app = App::new(Some(temp_dir("slider")), false);
    app.drawer = Some(voice_training_pro::app::Drawer::Settings);
    frame(&ctx, &mut app, vec![]);
    let texts = frame(&ctx, &mut app, vec![]);
    let find = |t: &[(String, eframe::egui::Rect)], s: &str| t.iter().find(|(x, _)| x == s).map(|(_, r)| *r);
    let label = find(&texts, "Input boost").expect("slider label");
    let value = find(&texts, "0 dB").expect("slider value");
    assert!(find(&texts, "Noise gate").is_some());
    let pos = eframe::egui::pos2((label.left() + value.right()) / 2.0, label.bottom() + 12.0);
    let click = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
    frame(&ctx, &mut app, vec![Event::PointerMoved(pos)]);
    frame(&ctx, &mut app, vec![click(true)]);
    frame(&ctx, &mut app, vec![click(false)]);
    let boost = app.engine.input_boost();
    assert!((10.0..=20.0).contains(&boost), "boost {boost}");
    assert!(find(&frame(&ctx, &mut app, vec![]), &format!("{boost:.0} dB")).is_some());

    app.error = Some(("Microphone error".into(), MIC_BLOCKED.into()));
    frame(&ctx, &mut app, vec![]);
    let texts = frame(&ctx, &mut app, vec![]);
    assert!(find(&texts, MIC_BLOCKED).is_some());
    assert_eq!(find(&texts, "Microphone privacy").is_some(), cfg!(windows));
}
