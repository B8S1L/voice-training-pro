//! Clip Match: scoring, packs, game modes, chat and screens.

mod common;

use std::collections::HashSet;
use std::f64::consts::TAU;
use std::io::Write;
use std::path::{Path, PathBuf};

use common::temp_dir;
use eframe::egui;
use voice_training_pro::app::{App, Drawer};
use voice_training_pro::chat::{self, Ballot, Chat, Command, Message};
use voice_training_pro::clips::{self, Judging, CLIP_RATE};
use voice_training_pro::game::{self, Game, Mode, Order, Phase, Pick, Rng, Voting};
use voice_training_pro::i18n::{self, Lang};
use voice_training_pro::media;
use voice_training_pro::packs::{self, Clip, Kind, Pack, Trigger};
use voice_training_pro::{themes, ui};

/// A short phrase of syllables: (pitch, vowel centre, seconds).
fn phrase(notes: &[(f64, f64, f64)], shift: f64) -> Vec<f32> {
    let mut out = vec![0.0; 2400];
    let mut ph = 0.0;
    for &(hz, centre, len) in notes {
        let n = (len * CLIP_RATE as f64) as usize;
        for i in 0..n {
            let u = i as f64 / n as f64;
            if hz == 0.0 {
                out.push(0.0);
                continue;
            }
            let f = hz * shift * (1.0 + 0.1 * u);
            ph += TAU * f / CLIP_RATE as f64;
            let env = (u * 8.0).min(1.0) * ((1.0 - u) * 8.0).min(1.0);
            let v: f64 = (1..14).map(|k| (ph * k as f64).sin() * (-((f * k as f64 - centre) / 400.0).powi(2)).exp().max(0.05)).sum();
            out.push((0.15 * env * v) as f32);
        }
    }
    out.extend([0.0; 2400]);
    out
}

fn hello() -> Vec<f32> {
    phrase(&[(150.0, 700.0, 0.3), (0.0, 0.0, 0.15), (220.0, 1500.0, 0.4), (180.0, 500.0, 0.3)], 1.0)
}
fn other() -> Vec<f32> {
    phrase(&[(380.0, 2200.0, 0.6), (0.0, 0.0, 0.5), (300.0, 2000.0, 0.15), (420.0, 2500.0, 0.7)], 1.0)
}

fn folder(name: &str) -> PathBuf {
    let d = temp_dir(name);
    clips::save_wav(&d.join("src/hello.wav"), &hello()).unwrap();
    clips::save_wav(&d.join("src/other.wav"), &other()).unwrap();
    d
}

fn open(root: &Path) -> Game {
    let mut g = Game::new(root.to_path_buf());
    g.offline = true;
    g.manual_clock = Some(0.0);
    g.enter();
    g.opts.countdown = 0.0;
    g.opts.autoplay = false;
    g.opts.replay_take = false;
    g
}

fn advance(g: &mut Game, s: f64) {
    g.manual_clock = Some(g.now() + s);
    g.tick();
}

fn perform(g: &mut Game) {
    g.tick();
    assert_eq!(g.phase(), Some(Phase::Ready), "{}", g.message);
    g.record();
    assert_eq!(g.phase(), Some(Phase::Recording));
    let a = g.session.as_ref().unwrap().clip.as_ref().unwrap().audio.to_vec();
    g.feed(&a, CLIP_RATE);
    g.finish_recording();
    g.tick();
}

fn say(g: &mut Game, user: &str, text: &str) {
    g.hear(Message { user: user.into(), text: text.into() });
}

#[test]
fn faithful_impressions_score_higher() {
    let a = clips::analyze(&hello(), -60.0).unwrap();
    let same = clips::compare(&a, &a, false);
    assert!(same.total >= 95, "{same:?}");
    let bad = clips::compare(&a, &clips::analyze(&other(), -60.0).unwrap(), false);
    assert!(bad.total + 30 < same.total, "{bad:?}");
    let high = clips::analyze(&phrase(&[(150.0, 700.0, 0.3), (0.0, 0.0, 0.15), (220.0, 1500.0, 0.4), (180.0, 500.0, 0.3)], 1.5), -60.0).unwrap();
    assert!(clips::compare(&a, &high, true).pitch > clips::compare(&a, &high, false).pitch);
    let lenient = clips::compare_with(&a, &high, &Judging { strictness: -1.0, ..Default::default() });
    let strict = clips::compare_with(&a, &high, &Judging { strictness: 1.0, ..Default::default() });
    assert!(lenient.total > strict.total);
    assert_eq!(clips::judge(&a, &vec![0.0; 48000], 48000, -50.0, &Judging::default()).unwrap_err(), clips::TAKE_SILENT);
}

#[test]
fn clips_load_trim_and_split() {
    let d = folder("load");
    let src = clips::load(&d.join("src/hello.wav"), 0.0).unwrap();
    assert!((src.seconds() - 1.35).abs() < 0.02);
    assert_eq!(clips::resample(&vec![0.1; 48000], 48000, CLIP_RATE).len(), 24000);
    std::fs::write(d.join("junk.mp3"), b"not audio at all").unwrap();
    assert!(clips::load(&d.join("junk.mp3"), 0.0).is_err());
    assert_eq!(clips::clamp_range(0.0, 100.0, 200.0), (0.0, 60.0));
    let mut long = hello();
    long.extend(vec![0.0; 24000]);
    long.extend(hello());
    assert_eq!(clips::split_lines(&long, 6.0).len(), 2);
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn packs_are_made_from_folders_and_shared() {
    let d = folder("packs");
    let root = d.join("lib");
    std::fs::write(d.join("src/hello.txt"), "[data]\ncaption=\"Hello there\"\ntags=[\"greet\"]\ndub_timestamps=[1.5, 4.0]\ndub_characters=[\"Ann\"]\n").unwrap();
    let mut p = packs::import(&d.join("src"), &root, Kind::Clips).unwrap().remove(0);
    assert_eq!(p.clips.len(), 2);
    assert_eq!(p.clips[0].caption, "Hello there");
    assert_eq!(p.clips[0].times, vec![1.5, 4.0]);
    assert!(p.is_scene() && p.characters() == ["Ann"]);
    assert!(p.path("../outside.wav").is_none() && p.path("/etc/passwd").is_none());

    // Audio dropped into the folder later shows up.
    clips::save_wav(&p.dir.join("new.wav"), &hello()).unwrap();
    p = packs::open(&p.dir, Kind::Clips).unwrap();
    assert_eq!(p.clips.len(), 3);

    let zip = d.join("share.zip");
    packs::export_zip(&p, &root, &zip).unwrap();
    let back = packs::import_zip(&zip, &root, Kind::Menu, None).unwrap().remove(0);
    assert_eq!((back.kind, back.clips.clone()), (Kind::Clips, p.clips.clone()));
    assert_ne!(back.dir, p.dir);

    // Unsafe and unrelated entries are skipped.
    let evil = d.join("evil.zip");
    let mut z = zip::ZipWriter::new(std::fs::File::create(&evil).unwrap());
    let o = zip::write::SimpleFileOptions::default();
    for (n, b) in [("../escape.wav", vec![1u8; 10]), ("run.exe", vec![1; 10]), ("ok.wav", std::fs::read(d.join("src/hello.wav")).unwrap())] {
        z.start_file(n, o).unwrap();
        z.write_all(&b).unwrap();
    }
    z.finish().unwrap();
    let e = packs::import_zip(&evil, &root, Kind::Clips, None).unwrap().remove(0);
    assert_eq!(e.clips.len(), 1);
    assert!(!e.dir.join("run.exe").exists());
    assert_eq!(packs::import_zip(&d.join("src/hello.wav"), &root, Kind::Clips, None).unwrap_err(), packs::ZIP_ERROR);

    // Loose audio and zip files dropped into the library folder become packs.
    let lib = d.join("lib2");
    std::fs::create_dir_all(lib.join("clips")).unwrap();
    clips::save_wav(&lib.join("clips/loose.wav"), &hello()).unwrap();
    std::fs::copy(&zip, lib.join("clips/share.zip")).unwrap();
    assert_eq!(packs::scan(&lib).len(), 2);
    assert_eq!(packs::scan(&lib).len(), 2);
    assert_eq!(packs::sniff(&d.join("src/hello.wav")), Some("wav"));
    assert_eq!(packs::sniff(&zip), None);

    assert!(packs::link_host("https://example.com/a.zip").is_some());
    for bad in ["http://example.com/a.zip", "https://127.0.0.1/a", "https://localhost/a", "file:///etc/passwd", "https://a@b.com/"] {
        assert!(packs::link_host(bad).is_none(), "{bad}");
    }
    assert!(packs::direct_link("https://drive.google.com/file/d/ABC/view").contains("id=ABC"));
    assert_eq!(packs::parse_time("1:02.5"), Some(62.5));
    assert_eq!(packs::time_in_name("07_Line_44-048"), Some(44.048));
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn every_kind_of_pack_can_be_swapped() {
    let d = folder("kinds");
    let mut g = open(&d.join("lib"));
    for k in Kind::ALL {
        g.new_pack(k);
        let i = g.editor.pack.unwrap();
        g.packs[i].name = format!("{k:?} custom");
        let key = g.pack_key(i);
        if k == Kind::Player {
            g.opts.seats[0] = key;
            assert_eq!(g.player_name(0), "Player custom");
        } else {
            g.opts.chosen.insert(k, key);
            assert_eq!(g.chosen(k).name, format!("{k:?} custom"));
        }
    }
    g.save_all();
    assert_eq!(packs::scan(&d.join("lib")).len(), 7);
    let mut host = Pack::builtin(Kind::Host);
    host.props.set_text("win", "{player} got {score}");
    assert_eq!(host.line(1, "Bo", 9), "Bo got 9");
    let mut s = Pack::builtin(Kind::Sounds);
    s.sounds = vec![Trigger { file: "a".into(), keywords: vec!["clap".into()], exact: false }, Trigger { file: "b".into(), keywords: vec!["LUL".into()], exact: true }];
    assert_eq!(s.triggered("Clapping now"), vec![0]);
    assert!(s.triggered("lul").is_empty());
    g.delete_pack(0);
    assert_eq!(packs::scan(&d.join("lib")).len(), 6);
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn selection_and_judging() {
    let pool: Vec<_> = (0..10).map(|i| (i / 5, i)).collect();
    let mut r = Rng::new(3);
    let got = game::pick(&pool, 10, Order::Random, 100.0, &HashSet::new(), &mut r);
    assert_eq!(got.iter().collect::<HashSet<_>>().len(), 10);
    assert_eq!(game::pick(&pool, 2, Order::InOrder, 0.0, &HashSet::new(), &mut r), pool[..2]);
    let strict = [-0.5, -0.2, 0.0, 0.2, 0.5];
    assert_eq!(game::rating(&game::judge_votes(100, &strict, &mut r), 100), 6);
    assert_eq!(game::rating(&game::judge_votes(0, &strict, &mut r), 0), 0);
}

#[test]
fn practice_and_four_player_show() {
    let d = folder("show");
    let mut g = open(&d.join("lib"));
    g.start(Mode::Show, None);
    assert!(g.session.is_none() && !g.message.is_empty());
    g.add_files(vec![d.join("src/hello.wav"), d.join("src/other.wav")]);
    assert!(!d.join("lib").exists(), "loose clips stay in memory");

    g.start(Mode::Practice, Some((0, 0)));
    perform(&mut g);
    assert_eq!(g.phase(), Some(Phase::Result));
    assert!(g.best[&(0, 0)] >= 90);
    g.record();
    g.feed(&vec![0.0; 24000], CLIP_RATE);
    g.finish_recording();
    g.tick();
    assert_eq!(g.session.as_ref().unwrap().error, Some(clips::TAKE_SILENT));

    g.opts.players = 9;
    g.opts.rounds = 2;
    g.start(Mode::Show, None);
    assert_eq!(g.phase(), Some(Phase::Intro));
    g.primary();
    for turn in 0..8 {
        assert_eq!(g.session.as_ref().unwrap().seat(), turn % 4);
        perform(&mut g);
        advance(&mut g, 3.0);
        assert!(!g.can_record());
        g.primary();
    }
    let s = g.session.as_ref().unwrap();
    assert_eq!((s.phase, s.players.len()), (Phase::Finished, 4));
    assert!(s.players.iter().all(|p| p.points == 10 && p.scores.len() == 2));
    g.quit();
    assert!(!d.join("lib").exists(), "takes are not written unless asked");
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn dubbing_a_scene() {
    let d = folder("dub");
    let mut g = open(&d.join("lib"));
    let mut long = hello();
    long.extend(vec![0.0; 24000]);
    long.extend(hello());
    let video = d.join("scene.mp4");
    clips::save_wav(&video, &long).unwrap();
    g.picked(Pick::NewScene, vec![video]);
    g.tick();
    assert!(g.packs[0].is_scene(), "{}", g.message);
    assert_eq!(g.packs[0].clips.len(), 2);
    g.packs[0].clips[0].character = "Ann".into();
    g.packs[0].clips[1].character = "Bo".into();
    g.cast = vec!["Ann".into()];
    g.start(Mode::Dub, None);
    g.tick();
    assert_eq!(g.session.as_ref().unwrap().queue.len(), 1);
    perform(&mut g);
    g.primary();
    assert_eq!(g.phase(), Some(Phase::Finished));
    assert!(g.dub_mix().unwrap().iter().any(|v| v.abs() > 0.05));
    g.keep_dub();
    assert_eq!(g.saved_dubs.len(), 1);
    let saved = g.saved_dubs[0].clone();
    g.watch_saved(&saved);
    assert_eq!(g.phase(), Some(Phase::Watching));
    advance(&mut g, 20.0);
    assert_eq!(g.phase(), Some(Phase::Finished));

    g.start(Mode::Freestyle, None);
    g.tick();
    g.record();
    g.feed(&hello(), CLIP_RATE);
    advance(&mut g, 20.0);
    assert_eq!(g.phase(), Some(Phase::Finished));
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn twitch_chat_votes_picks_and_offers_packs() {
    let d = folder("chat");
    assert_eq!(chat::channel_name("https://twitch.tv/Some_One/").as_deref(), Some("some_one"));
    assert!(chat::channel_name("a\r\nQUIT").is_none());
    assert_eq!(chat::parse_line(":bob!bob@x PRIVMSG #c :hi there\r\n").unwrap().text, "hi there");
    assert_eq!(chat::parse_command("!pick 2"), Some(Command::Pick(1)));
    let mut b = Ballot::new(0.0);
    b.cast("a", 0, 1.0);
    b.cast("a", 5, 2.0);
    assert_eq!(b.average(), Some(5.0));

    let mut g = open(&d.join("lib"));
    g.start_twitch();
    assert!(g.session.is_none() && g.tab == 2, "a channel is needed first");
    g.add_files(vec![d.join("src/hello.wav"), d.join("src/other.wav")]);
    g.chat = Some(Chat::simulated());
    g.opts.rounds = 1;
    g.opts.chat_picks = true;
    g.start_twitch();
    g.again();
    assert_eq!(g.voting(), Voting::ChatPass);
    g.primary();
    assert_eq!(g.phase(), Some(Phase::Choosing));
    let want = g.session.as_ref().unwrap().choices[1];
    say(&mut g, "ann", "!pick 2");
    advance(&mut g, 30.0);
    assert_eq!(g.session.as_ref().unwrap().current(), Some(want));
    perform(&mut g);
    assert_eq!(g.phase(), Some(Phase::Voting));
    say(&mut g, "ann", "no");
    say(&mut g, "bo", "no");
    g.primary();
    assert_eq!(g.session.as_ref().unwrap().players[0].points, 0);

    say(&mut g, "ann", "!pack https://example.com/a.zip");
    assert!(g.offers.is_empty(), "offers are off by default");
    g.opts.submissions = true;
    say(&mut g, "ann", "!pack https://example.com/a.zip");
    say(&mut g, "ann", "!pack https://example.com/b.zip");
    say(&mut g, "bo", "!pack http://example.com/c.zip");
    assert_eq!(g.offers.len(), 1);
    assert_eq!(g.packs.len(), 1, "nothing downloads before approval");

    let mut s = Pack::builtin(Kind::Sounds);
    s.name = "s".into();
    s.sounds.push(Trigger { file: d.join("src/hello.wav").to_string_lossy().into(), keywords: vec!["clap".into()], exact: false });
    let s = s.save_as_new(&g.root).unwrap();
    g.packs.push(s);
    let key = g.pack_key(1);
    g.opts.chosen.insert(Kind::Sounds, key);
    say(&mut g, "cy", "clap");
    assert_eq!(g.session.as_ref().unwrap().speaker.0, "cy");
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn pictures_and_models_render() {
    let d = temp_dir("media");
    std::fs::create_dir_all(&d).unwrap();
    let icon = Path::new(env!("CARGO_MANIFEST_DIR")).join("packaging/voice-training-pro.png");
    assert_eq!(media::load_picture(&icon, 64).unwrap().width, 64);
    let tri: Vec<u8> = [-1f32, -1.0, 0.0, 1.0, -1.0, 0.0, 0.0, 1.0, 0.0].iter().flat_map(|v| v.to_le_bytes()).collect();
    std::fs::write(d.join("m.bin"), tri).unwrap();
    std::fs::write(d.join("m.gltf"), r#"{"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],"meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],"buffers":[{"uri":"m.bin","byteLength":36}],"bufferViews":[{"buffer":0,"byteLength":36}],"accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}]}"#).unwrap();
    let pic = media::render_model(&d.join("m.gltf"), 64, 36, 0.0, 1.0, true).unwrap();
    assert!(pic.rgba.chunks(4).any(|p| p[3] == 255));
    let mut stage = Pack { name: "Stage".into(), ..Pack::builtin(Kind::Stage) }.save_as_new(&d.join("lib")).unwrap();
    let name = stage.adopt(&d.join("m.gltf")).unwrap();
    stage.props.set_text("model", &name);
    assert!(media::render_model(&stage.file("model").unwrap(), 64, 36, 0.0, 1.0, true).is_some(), "model data comes along");
    std::fs::write(d.join("bad.glb"), b"glTF\x02\0\0\0\xff\xff\xff\xff\xff\xff\xff\x7fJSON").unwrap();
    assert!(media::render_model(&d.join("bad.glb"), 64, 36, 0.0, 1.0, true).is_none());
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn game_screens_render_in_every_language() {
    let d = folder("screens");
    let ctx = egui::Context::default();
    themes::install_fonts(&ctx);
    let mut app = App::new(Some(d.join("cfg")), false);
    app.game = Game::new(d.join("lib"));
    app.game.offline = true;
    app.game.manual_clock = Some(0.0);
    app.t().apply(&ctx);
    let frame = |app: &mut App| {
        app.step(0.016);
        for size in [egui::vec2(1280.0, 720.0), egui::vec2(900.0, 640.0)] {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)), ..Default::default() };
            assert!(!ctx.run(input, |ctx| ui::draw(app, ctx)).shapes.is_empty());
        }
    };
    app.toggle_game();
    frame(&mut app);
    app.game.import(d.join("src"), Kind::Clips);
    app.game.tick();
    app.game.packs[0].clips[0] = Clip { times: vec![0.5], tags: vec!["t".into()], character: "Ann".into(), ..app.game.packs[0].clips[0].clone() };
    for k in Kind::ALL.into_iter().skip(1) {
        app.game.new_pack(k);
    }
    app.game.packs[5].props.set_flag("custom_colors", true);
    let key = app.game.pack_key(5);
    app.game.opts.chosen.insert(Kind::Menu, key);
    app.game.offers.push(("ann".into(), "https://example.com/a.zip".into()));
    for l in Lang::ALL {
        app.set_language(l);
        for tab in [0, 2] {
            app.game.tab = tab;
            frame(&mut app);
        }
    }
    app.set_language(Lang::En);
    app.game.tab = 1;
    for i in 0..app.game.packs.len() {
        app.game.edit_pack(i);
        frame(&mut app);
    }
    app.drawer = Some(Drawer::Shortcuts);
    frame(&mut app);
    app.drawer = None;
    app.game.opts.rounds = 1;
    app.game.opts.players = 2;
    app.game.chat = Some(Chat::simulated());
    app.game.opts.chat_picks = true;
    app.game.start_twitch();
    frame(&mut app);
    app.game.primary();
    frame(&mut app);
    app.game.primary();
    frame(&mut app);
    advance(&mut app.game, 5.0);
    frame(&mut app);
    app.game.record();
    frame(&mut app);
    advance(&mut app.game, 2.0);
    let a = app.game.session.as_ref().unwrap().clip.as_ref().unwrap().audio.to_vec();
    app.game.feed(&a, CLIP_RATE);
    frame(&mut app);
    app.game.finish_recording();
    frame(&mut app);
    for _ in 0..5 {
        app.game.primary();
        frame(&mut app);
    }
    app.game.next();
    frame(&mut app);
    for m in [Mode::Practice, Mode::Dub, Mode::Freestyle] {
        app.game.start(m, None);
        frame(&mut app);
        app.game.finish_dub();
        frame(&mut app);
    }
    app.toggle_game();
    assert!(!app.game.open && app.game.session.is_none());
    frame(&mut app);
    i18n::set(Lang::En);
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn game_text_is_translated() {
    let rows: HashSet<&str> = i18n::rows().iter().map(|r| r[0]).collect();
    let mut all: Vec<&str> = clips::VERDICTS.iter().chain(&clips::TIPS).chain(&packs::HOST_LINES).copied().collect();
    all.extend([clips::CLIP_UNREADABLE, clips::CLIP_UNSUPPORTED, clips::CLIP_NEEDS_FFMPEG, packs::PACK_BROKEN, clips::CLIP_TOO_SHORT, clips::CLIP_SILENT, clips::TAKE_SILENT]);
    all.extend([packs::PACK_ERROR, packs::PACK_EMPTY, packs::DOWNLOAD_ERROR, packs::ZIP_ERROR, game::NO_CLIPS, game::NO_LINES, game::CHAT_FALLBACK]);
    all.extend(packs::EVENTS.iter().map(|e| e.1));
    all.extend(packs::JUDGE_SLOTS.iter().map(|s| s.label));
    all.extend(ui::shortcuts::GAME_SHORTCUTS.iter().map(|s| s.1));
    for k in Kind::ALL {
        all.push(k.label());
        all.extend(k.slots().iter().map(|s| s.label));
    }
    for s in all {
        assert!(rows.contains(s), "missing translation: {s}");
    }
}

#[test]
fn motion_settles_and_text_stays_readable() {
    use ui::game_stage::{contrast, ink_on, legible, tone};
    use ui::motion::{self, Seq};
    for curve in [motion::enter, motion::slide, motion::drawer, motion::spring] {
        assert_eq!((curve(0.0), curve(1.0)), (0.0, 1.0));
        assert!(curve(0.3) > 0.5, "motion starts quickly");
    }
    assert!(motion::spring(0.6) > 1.0);
    assert_eq!(motion::hop(1.0), 0.0);
    let calm = Seq { t: 0.05, calm: true };
    assert_eq!((calm.travel(0.0, 0.3, motion::enter), calm.hop(0.0)), (1.0, 0.0));
    assert!(calm.fade(0.0, 0.3) > 0.0 && calm.fade(0.0, 0.3) < 1.0);

    let ctx = egui::Context::default();
    let id = egui::Id::new("k");
    assert!(motion::since(&ctx, id, 1).0 > 100.0, "nothing animates on first sight");
    assert_eq!(motion::since(&ctx, id, 2), (0.0, true));

    let g = Game::new(PathBuf::new());
    for base in &themes::THEMES {
        let t = ui::game::themed(&g, base);
        for bg in [t.bg, t.card] {
            for fg in [t.text, t.muted] {
                assert!(contrast(fg, bg) >= 4.5);
            }
        }
        assert!(contrast(t.on_accent, t.accent) >= 4.5);
    }
    for bg in [tone::YES, tone::NO, tone::DESK] {
        assert!(contrast(egui::Color32::WHITE, bg) >= 4.5);
    }
    for c in tone::CAST {
        assert!(contrast(ink_on(c), c) >= 4.5 && contrast(legible(c, tone::SCREEN), tone::SCREEN) >= 4.5);
    }
}

#[test]
fn errors_and_reduced_motion_show_in_the_game() {
    let d = folder("calm");
    let ctx = egui::Context::default();
    themes::install_fonts(&ctx);
    let mut app = App::new(Some(d.join("cfg")), false);
    app.game = open(&d.join("lib"));
    app.game.offline = true;
    app.game.manual_clock = Some(0.0);
    app.toggle_game();
    let frame = |app: &mut App| {
        app.step(0.016);
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0))), ..Default::default() };
        ctx.run(input, |ctx| ui::draw(app, ctx)).shapes.len()
    };
    frame(&mut app);
    let plain = frame(&mut app);
    app.error = Some(("Oops".into(), "Something broke".into()));
    frame(&mut app);
    assert!(frame(&mut app) > plain, "dialogs appear over the game");
    app.error = None;

    app.game.link = "nope".into();
    app.game.download(Kind::Clips);
    assert!(app.game.link_error.is_some() && app.game.link == "nope");

    app.game.opts.reduce_motion = true;
    app.game.opts.rounds = 1;
    app.game.import(d.join("src"), Kind::Clips);
    app.game.tick();
    app.game.start(Mode::Show, None);
    frame(&mut app);
    app.game.primary();
    advance(&mut app.game, 5.0);
    perform(&mut app.game);
    frame(&mut app);
    app.game.next();
    frame(&mut app);
    advance(&mut app.game, 10.0);
    frame(&mut app);
    assert!(!app.game_moving, "the screen rests once motion ends");
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn packs_survive_hand_edits_and_share_only_what_is_kept() {
    let d = folder("care");
    let root = d.join("lib");
    std::fs::write(d.join("src/other.txt"), "private words").unwrap();
    let mut g = open(&root);
    g.import(d.join("src"), Kind::Clips);
    g.tick();
    let dir = g.packs[0].dir.clone();

    // Edits made by hand in the folder survive a refresh.
    let mut hand = g.packs[0].clone();
    hand.name = "By hand".into();
    hand.save().unwrap();
    g.rescan();
    assert_eq!(g.packs[0].name, "By hand");

    // Removed clips and their captions stay out of shared copies.
    g.edit_pack(0);
    g.edit_clip(1);
    g.remove_clip();
    let zip = d.join("s.zip");
    packs::export_zip(&g.packs[0], &root, &zip).unwrap();
    let back = packs::import_zip(&zip, &d.join("lib2"), Kind::Clips, None).unwrap();
    assert!(!back[0].dir.join("other.wav").exists() && !back[0].dir.join("other.txt").exists());
    let out = packs::export(&g.packs[0], &d.join("out")).unwrap();
    assert!(out.join("hello.wav").exists() && !out.join("other.wav").exists());

    // A viewer's voice pack can become a soundboard.
    let board = packs::accept_as(back, &d.join("lib2"), Kind::Sounds).unwrap().remove(0);
    assert_eq!(board.kind, Kind::Sounds);
    assert_eq!(packs::open(&board.dir, Kind::Sounds).unwrap().triggered("hello there"), vec![0]);
    let mut s = Pack::builtin(Kind::Sounds);
    s.sounds.push(Trigger { file: "a".into(), keywords: vec!["air horn".into()], exact: false });
    assert_eq!(s.triggered("Air Horn now"), vec![0]);

    // Stale filters are dropped and failed copies don't break an empty pack.
    g.tags = vec!["gone".into()];
    g.tidy();
    assert!(g.tags.is_empty());
    g.new_pack(Kind::Clips);
    g.tab = 1;
    g.add_files(vec![d.join("missing.wav")]);
    assert_eq!(g.message, packs::PACK_ERROR);

    // A folder deleted by hand stays deleted.
    std::fs::remove_dir_all(&dir).unwrap();
    g.rescan();
    assert!(!dir.exists());
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn progress_and_votes_are_protected() {
    let d = folder("guard");
    let mut g = open(&d.join("lib"));
    g.add_files(vec![d.join("src/hello.wav"), d.join("src/other.wav")]);
    g.new_pack(Kind::Judges);
    let j = g.editor.pack.unwrap();
    g.packs[j].judges[0].props.set_text("voter", "bob");
    let key = g.pack_key(j);
    g.opts.chosen.insert(Kind::Judges, key);
    g.chat = Some(Chat::simulated());
    g.opts.rounds = 2;

    // An assigned viewer speaks only for their own judge.
    g.opts.voting = Voting::ChatPass;
    g.start_twitch();
    g.primary();
    perform(&mut g);
    say(&mut g, "bob", "yes");
    say(&mut g, "ann", "no");
    g.primary();
    assert_eq!(g.session.as_ref().unwrap().votes, [true, false, false, false, false]);
    advance(&mut g, 3.0);
    g.replay();
    advance(&mut g, 5.0);
    assert_eq!(g.session.as_ref().unwrap().revealed, 5, "votes stay shown after a replay");
    g.next();
    assert!(!g.request_leave(false) && g.session.is_some());
    assert!(g.request_leave(false) && g.session.is_none());

    // With only the panel voting, strangers can't end the vote.
    g.opts.voting = Voting::Judges;
    g.opts.vote_limit = 1;
    g.start(Mode::Show, None);
    g.primary();
    perform(&mut g);
    say(&mut g, "ann", "no");
    advance(&mut g, 0.1);
    assert_eq!(g.phase(), Some(Phase::Voting));
    say(&mut g, "bob", "no");
    advance(&mut g, 0.1);
    assert_eq!(g.phase(), Some(Phase::Result));
    g.quit();

    let mut long = hello();
    long.extend(vec![0.0; 24000]);
    long.extend(hello());
    let video = d.join("scene.mp4");
    clips::save_wav(&video, &long).unwrap();
    g.new_scene(&video);
    g.tick();
    let i = g.focus.unwrap();
    g.packs[i].clips[0].character = "Ann".into();
    g.packs[i].clips[1].character = "Bo".into();
    g.packs[i].clips[1].times.push(1e12);
    g.cast = vec!["Ann".into()];
    g.start(Mode::Freestyle, None);
    g.tick();
    ui::game::key(&mut g, egui::Key::N);
    assert_eq!(g.phase(), Some(Phase::Ready));
    g.record();
    g.feed(&vec![0.0; 2400], CLIP_RATE);
    g.finish_recording();
    assert!(g.dub_mix().unwrap().iter().any(|v| v.abs() > 0.05), "other characters keep their voices");
    assert!(g.session.as_ref().unwrap().at_stake());
    g.keep_dub();
    assert!(!g.session.as_ref().unwrap().at_stake());
    g.quit();

    // Cutting again asks first and waits for a running game.
    g.edit_pack(i);
    g.find_lines();
    assert!(g.editor.confirm_cut && !g.busy);
    g.find_lines();
    g.start(Mode::Dub, None);
    g.tick();
    assert_eq!(g.packs[i].clips[0].character, "Ann");
    g.quit();
    g.tick();
    assert!(g.packs[i].clips[0].character.is_empty() && !g.busy && g.cast.is_empty());

    // A new scene with the same name doesn't inherit old dubs.
    g.delete_pack(i);
    g.new_scene(&video);
    g.tick();
    assert!(g.saved_dubs.is_empty());
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn prompts_and_confirmations_stay_on_screen() {
    fn find(s: &egui::Shape, clip: egui::Rect, want: &str) -> bool {
        match s {
            egui::Shape::Text(t) => t.galley.text() == want && clip.expand(1.0).contains_rect(t.visual_bounding_rect()),
            egui::Shape::Vec(v) => v.iter().any(|s| find(s, clip, want)),
            _ => false,
        }
    }
    let d = folder("prompts");
    let ctx = egui::Context::default();
    themes::install_fonts(&ctx);
    let mut app = App::new(Some(d.join("cfg")), false);
    app.game = Game::new(d.join("lib"));
    (app.game.offline, app.game.manual_clock) = (true, Some(0.0));
    app.toggle_game();
    let o = &mut app.game.opts;
    (o.reduce_motion, o.countdown, o.autoplay, o.replay_take) = (true, 0.0, false, false);
    let shows = |app: &mut App, want: &str| {
        let mut seen = false;
        for _ in 0..3 {
            app.step(0.016);
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 640.0))), ..Default::default() };
            seen = ctx.run(input, |ctx| ui::draw(app, ctx)).shapes.iter().any(|s| find(&s.shape, s.clip_rect, want));
        }
        seen
    };
    app.game.import(d.join("src"), Kind::Clips);
    app.game.tick();
    app.game.start_twitch();
    assert!(shows(&mut app, "Enter a valid Twitch channel name."));

    app.game.tab = 0;
    app.game.offers = (0..20).map(|i| (format!("v{i}"), format!("https://example.com/{i}.zip"))).collect();
    assert!(shows(&mut app, "Decline all") && shows(&mut app, "Practice"));

    app.game.opts.rounds = 3;
    app.game.start(Mode::Show, None);
    app.game.primary();
    perform(&mut app.game);
    app.game.next();
    app.request_game_toggle();
    assert!(app.game.open && shows(&mut app, "Keep playing"));
    app.game.close_requested = true;
    app.step(0.016);
    assert!(!app.game.open);
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn unusual_packs_and_sparse_clips_still_work() {
    let d = folder("unusual");
    let root = d.join("lib");
    let wav = std::fs::read(d.join("src/hello.wav")).unwrap();

    // A pack.json without a kind takes the kind it is imported as.
    std::fs::create_dir_all(d.join("bob")).unwrap();
    std::fs::write(d.join("bob/pack.json"), r#"{"name":"Bob","props":{"image":"me.png"}}"#).unwrap();
    std::fs::write(d.join("bob/private.key"), "secret").unwrap();
    let bob = packs::import(&d.join("bob"), &root, Kind::Player).unwrap().remove(0);
    assert_eq!(bob.kind, Kind::Player);
    assert!(!bob.dir.join("private.key").exists());
    clips::save_wav(&root.join("sounds/board/a.wav"), &hello()).unwrap();
    std::fs::write(root.join("sounds/board/pack.json"), r#"{"name":"Board"}"#).unwrap();
    assert_eq!(packs::scan(&root).iter().find(|p| p.name == "Board").unwrap().sounds.len(), 1);
    std::fs::create_dir_all(d.join("empty")).unwrap();
    std::fs::write(d.join("empty/private.key"), "secret").unwrap();
    assert_eq!(packs::import(&d.join("empty"), &root, Kind::Player).unwrap_err(), packs::PACK_EMPTY);

    let zip = |name: &str, files: &[(&str, &[u8])]| {
        let path = d.join(name);
        let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        for (n, b) in files {
            z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b).unwrap();
        }
        z.finish().unwrap();
        path
    };
    let noted = zip("noted.zip", &[("readme.txt", b"hi"), ("Pack/pack.json", br#"{"kind":"clips","name":"Real"}"#), ("Pack/a.wav", &wav)]);
    assert_eq!(packs::import_zip(&noted, &root, Kind::Clips, None).unwrap()[0].name, "Real");
    let shelf = zip("shelf.zip", &[("players/A/pack.json", br#"{"kind":"player"}"#), ("players/B/pack.json", br#"{"kind":"player"}"#)]);
    assert_eq!(packs::import_zip(&shelf, &root, Kind::Clips, None).unwrap().len(), 2);

    // Each line of a scene becomes its own sound.
    let mut scene = vec![0.0; CLIP_RATE as usize * 40];
    clips::mix_into(&mut scene, &hello(), 20.0, 1.0);
    clips::mix_into(&mut scene, &hello(), 30.0, 1.0);
    let (a, b) = clips::auto_range(&scene);
    assert!(clips::analyze(clips::slice(&scene, (a, b)), -65.0).is_some());
    assert_eq!(clips::split_lines(&scene, 6.0).len(), 2);
    clips::save_wav(&d.join("scene.wav"), &scene).unwrap();
    let line = |n: &str, t: f64| Clip { file: d.join("scene.wav").to_string_lossy().into(), name: n.into(), start: t, end: t + 1.5, ..Default::default() };
    let p = Pack { name: "Scene".into(), clips: vec![line("One", 20.0), line("Two", 30.0)], ..Default::default() }.save_as_new(&root).unwrap();
    let board = packs::accept_as(vec![p], &root, Kind::Sounds).unwrap().remove(0);
    assert_eq!(packs::open(&board.dir, Kind::Sounds).unwrap().sounds.len(), 2);
    assert!(clips::load(&board.path(&board.sounds[0].file).unwrap(), 0.0).unwrap().seconds() < 2.0);

    // Captions, odd names and mistakes in hand-made packs.
    std::fs::create_dir_all(d.join("many/one")).unwrap();
    std::fs::create_dir_all(d.join("many/two")).unwrap();
    for n in ["one", "two"] {
        std::fs::write(d.join(format!("many/{n}/pack.json")), r#"{"kind":"Clips","clips":[{"file":"a.wav","caption":null}]}"#).unwrap();
        std::fs::write(d.join(format!("many/{n}/a.wav")), &wav).unwrap();
    }
    assert_eq!(packs::import(&d.join("many"), &root, Kind::Clips).unwrap().len(), 2);
    std::fs::write(d.join("src/hello.txt"), "2+2=4").unwrap();
    std::fs::write(d.join("src/other.txt"), b"caf\xe9").unwrap();
    let said: Vec<String> = packs::open(&d.join("src"), Kind::Clips).unwrap().clips.into_iter().map(|c| c.caption).collect();
    assert_eq!(said, ["2+2=4", "café"]);
    std::fs::write(d.join("many/one/pack.json"), "{oops").unwrap();
    assert_eq!(packs::import(&d.join("many/one"), &root, Kind::Clips).unwrap_err(), packs::PACK_BROKEN);
    let odd = zip("odd.zip", &[("P/pack.json", br#"{"clips":[{"file":"what?.wav","caption":"kept"}]}"#), ("P/what?.wav", &wav)]);
    let odd = packs::import_zip(&odd, &root, Kind::Clips, None).unwrap().remove(0);
    assert!(odd.clips.len() == 1 && odd.clips[0].caption == "kept" && odd.path(&odd.clips[0].file).unwrap().is_file());
    assert_eq!(packs::safe_name("CON"), "CON_");
    assert!(packs::is_public("93.184.216.34".parse().unwrap()));
    for ip in ["127.0.0.1", "192.168.1.1", "169.254.0.1", "::1", "fd00::1", "::ffff:10.0.0.1"] {
        assert!(!packs::is_public(ip.parse().unwrap()), "{ip}");
    }

    // A playlist dressed up as a video can't reach other files.
    let list = format!("ffconcat version 1.0\nfile 'file:{}'\n", d.join("src/hello.wav").display());
    std::fs::write(d.join("list.mp4"), list).unwrap();
    assert!(clips::load(&d.join("list.mp4"), 0.0).is_err());
    std::fs::remove_dir_all(&d).unwrap();
}
