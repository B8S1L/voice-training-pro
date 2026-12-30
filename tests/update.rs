//! The updater, run against a pretend GitHub.

mod common;

use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::temp_dir;
use eframe::egui;
use sha2::{Digest, Sha256};
use voice_training_pro::app::{App, Drawer};
use voice_training_pro::i18n::{self, Lang};
use voice_training_pro::update::{self, Fetch, Package, Progress, State, Target, Updater};
use voice_training_pro::{themes, ui};

const BASE: &str = "https://github.com/B8S1L/voice-training-pro/releases/download";

fn program(p: Package) -> Vec<u8> {
    let mut b = if p == Package::Zip { b"MZ\0\0".to_vec() } else { b"\x7fELF".to_vec() };
    b.extend([7u8; 2000]);
    b
}

fn tar_entry(out: &mut Vec<u8>, name: &str, body: &[u8]) {
    let mut h = [0u8; 512];
    h[..name.len()].copy_from_slice(name.as_bytes());
    h[124..135].copy_from_slice(format!("{:011o}", body.len()).as_bytes());
    h[156] = b'0';
    out.extend(h);
    out.extend(body);
    out.resize(out.len().div_ceil(512) * 512, 0);
}

fn pack(p: Package, body: &[u8]) -> Vec<u8> {
    match p {
        Package::AppImage => body.to_vec(),
        Package::Tarball => {
            let mut tar = Vec::new();
            tar_entry(&mut tar, "top/README.md", b"hello");
            tar_entry(&mut tar, "top/docs/voice-training-pro", b"decoy");
            tar_entry(&mut tar, "top/voice-training-pro", body);
            tar.extend([0u8; 1024]);
            let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            gz.write_all(&tar).unwrap();
            gz.finish().unwrap()
        }
        Package::Zip => {
            let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
            let o = zip::write::SimpleFileOptions::default();
            z.start_file("top/README.md", o).unwrap();
            z.write_all(b"hello").unwrap();
            z.start_file("top/voice-training-pro.exe", o).unwrap();
            z.write_all(body).unwrap();
            z.finish().unwrap().into_inner()
        }
    }
}

fn hex(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

fn info(tag: &str, files: &[(&str, usize)]) -> String {
    let assets: Vec<_> = files.iter().map(|(n, s)| serde_json::json!({"name": n, "size": s, "browser_download_url": format!("{BASE}/{tag}/{n}")})).collect();
    serde_json::json!({"tag_name": tag, "body": "### Added\n\n- **New** [thing](https://x.y)\n  wrapped\n\n## Downloads\n\n- skip", "assets": assets}).to_string()
}

fn server(p: Package, data: Vec<u8>, sum: Option<String>) -> (Fetch, Arc<AtomicUsize>) {
    let name = p.file_name("2.0.0");
    let sums = format!("{}  {name}\n", sum.unwrap_or_else(|| hex(&data)));
    let mut map = HashMap::new();
    map.insert(update::LATEST_API.to_string(), info("v2.0.0", &[("SHA256SUMS", sums.len()), (&name, data.len())]).into_bytes());
    map.insert(format!("{BASE}/v2.0.0/SHA256SUMS"), sums.into_bytes());
    map.insert(format!("{BASE}/v2.0.0/{name}"), data);
    let hits = Arc::new(AtomicUsize::new(0));
    let h = hits.clone();
    let f: Fetch = Arc::new(move |url, to, max, pr| {
        h.fetch_add(1, Ordering::Relaxed);
        let b = map.get(url).ok_or(update::DOWNLOAD_FAILED)?;
        assert!(b.len() as u64 <= max);
        pr.done.store(b.len() as u64, Ordering::Relaxed);
        fs::write(to, b).map_err(|_| update::DOWNLOAD_FAILED)
    });
    (f, hits)
}

fn installed(name: &str, p: Package) -> (PathBuf, Target) {
    let d = temp_dir(name);
    fs::create_dir_all(&d).unwrap();
    let path = d.join("app");
    fs::write(&path, b"old").unwrap();
    (d, Target { package: p, path, blocked: None })
}

fn settle(u: &mut Updater) {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        u.poll();
        if !u.busy() {
            return;
        }
        assert!(Instant::now() < end, "updater hung");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn only_newer_official_releases_count() {
    assert!(update::parse_version("v1.10.0") > update::parse_version("1.9.9"));
    for bad in ["1.2", "1.2.3.4", "1.2.x", "1.2.3-rc1", "", "+1.2.3"] {
        assert_eq!(update::parse_version(bad), None, "{bad}");
    }
    let name = Package::Tarball.file_name("2.0.0");
    let json = info("v2.0.0", &[("SHA256SUMS", 10), (&name, 100)]);
    let r = update::parse_release(&json, "1.4.0", Package::Tarball).unwrap().unwrap();
    assert_eq!(r.version, "2.0.0");
    assert_eq!(r.notes, "Added\n\n• New thing wrapped");
    assert_eq!(update::parse_release(&json, "2.0.0", Package::Tarball), Ok(None));
    assert_eq!(update::parse_release(&json, "3.0.0", Package::Tarball), Ok(None));
    assert_eq!(update::parse_release(&json, "1.4.0", Package::Zip), Ok(None));
    // A Windows hotfix reattaches the previous Linux files.
    let carried = info("v2.0.1", &[("SHA256SUMS", 10), (&name, 100)]);
    assert_eq!(update::parse_release(&carried, "2.0.0", Package::Tarball), Ok(None));
    let elsewhere = json.replace("https://github.com/", "https://example.com/");
    assert_eq!(update::parse_release(&elsewhere, "1.4.0", Package::Tarball), Ok(None));
    assert!(update::parse_release("{\"message\":\"rate limit\"}", "1.4.0", Package::Tarball).is_err());
}

#[test]
fn every_package_replaces_the_program() {
    for p in [Package::AppImage, Package::Tarball, Package::Zip] {
        let (d, t) = installed("upd-ok", p);
        let (f, _) = server(p, pack(p, &program(p)), None);
        let pr = Progress::default();
        let r = update::check(&f, "1.0.0", p, &pr).unwrap().unwrap();
        update::install(&f, &r, &t, &pr).unwrap();
        assert_eq!(fs::read(&t.path).unwrap(), program(p));
        update::clean_up(&t);
        assert_eq!(fs::read_dir(&d).unwrap().count(), 1, "no leftovers");
        #[cfg(unix)]
        assert!(std::os::unix::fs::PermissionsExt::mode(&fs::metadata(&t.path).unwrap().permissions()) & 0o100 != 0);
        fs::remove_dir_all(d).unwrap();
    }
}

/// Runs inside the copied program started by `a_running_program_can_be_replaced`.
#[test]
fn stand_in_program() {
    if std::env::var_os("VTP_STAND_IN").is_some() {
        std::thread::sleep(Duration::from_secs(30));
    }
}

#[test]
fn a_running_program_can_be_replaced() {
    let p = if cfg!(windows) { Package::Zip } else { Package::Tarball };
    let (d, mut t) = installed("upd-running", p);
    fs::remove_file(&t.path).unwrap();
    t.path = d.join(format!("app{}", std::env::consts::EXE_SUFFIX));
    fs::copy(std::env::current_exe().unwrap(), &t.path).unwrap();
    let mut child = loop {
        let spawned = std::process::Command::new(&t.path)
            .args(["--exact", "stand_in_program"])
            .env("VTP_STAND_IN", "1")
            .stdout(std::process::Stdio::null())
            .spawn();
        match spawned {
            Ok(c) => break c,
            // Another test's child may briefly hold the copy open.
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => panic!("{e}"),
        }
    };
    std::thread::sleep(Duration::from_millis(300));
    let (f, _) = server(p, pack(p, &program(p)), None);
    let pr = Progress::default();
    let r = update::check(&f, "1.0.0", p, &pr).unwrap().unwrap();
    let result = update::install(&f, &r, &t, &pr);
    let running = child.try_wait().unwrap().is_none();
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(running);
    result.unwrap();
    assert_eq!(fs::read(&t.path).unwrap(), program(p));
    for _ in 0..20 {
        update::clean_up(&t);
        if fs::read_dir(&d).unwrap().count() == 1 {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(fs::read_dir(&d).unwrap().count(), 1, "no leftovers");
    fs::remove_dir_all(d).unwrap();
}

#[test]
fn bad_downloads_change_nothing() {
    for p in [Package::AppImage, Package::Tarball, Package::Zip] {
        let (d, t) = installed("upd-bad", p);
        let pr = Progress::default();
        for (f, _) in [server(p, pack(p, &program(p)), Some("0".repeat(64))), server(p, pack(p, b"not a program"), None)] {
            let r = update::check(&f, "1.0.0", p, &pr).unwrap().unwrap();
            assert_eq!(update::install(&f, &r, &t, &pr), Err(update::DAMAGED));
            assert_eq!(fs::read(&t.path).unwrap(), b"old");
            assert_eq!(fs::read_dir(&d).unwrap().count(), 1);
        }
        fs::remove_dir_all(d).unwrap();
    }
}

#[test]
fn install_kind_is_recognised() {
    let (d, t) = installed("upd-kind", Package::AppImage);
    let inside = d.join("mount/usr/bin/voice-training-pro");
    assert_eq!(Target::locate(&inside, Some(&t.path), Some(&d.join("mount")), false).package, Package::AppImage);
    let other = Target::locate(Path::new("/opt/vtp/voice-training-pro"), Some(&t.path), Some(&d.join("mount")), false);
    assert_eq!((other.package, other.blocked), (Package::Tarball, None));
    assert_eq!(Target::locate(Path::new("/usr/bin/voice-training-pro"), None, None, false).blocked, Some(update::MANAGED));
    fs::write(d.join("CACHEDIR.TAG"), "").unwrap();
    assert_eq!(Target::locate(&d.join("release/app"), None, None, true).blocked, Some(update::FROM_SOURCE));
    fs::remove_dir_all(d).unwrap();
}

#[test]
fn stays_offline_until_asked() {
    let p = Package::AppImage;
    let (d, t) = installed("upd-manual", p);
    let (f, hits) = server(p, pack(p, &program(p)), None);
    let mut u = Updater::new(&d.join("cfg"));
    u.fetch = f;
    u.current = "1.0.0".into();
    u.start(t.clone());
    settle(&mut u);
    assert_eq!(hits.load(Ordering::Relaxed), 0);
    assert!(!d.join("cfg").exists());

    u.check();
    settle(&mut u);
    assert!(matches!(u.state, State::Available(_)));
    assert_eq!(fs::read(&t.path).unwrap(), b"old");
    u.install();
    settle(&mut u);
    assert_eq!(u.state, State::Ready("2.0.0".into()));
    fs::remove_dir_all(d).unwrap();
}

#[test]
fn automatic_updates_install_and_are_remembered() {
    let p = Package::Tarball;
    let (d, t) = installed("upd-auto", p);
    let cfg = d.join("cfg");
    Updater::new(&cfg).set_auto(true).unwrap();

    let (f, _) = server(p, pack(p, &program(p)), None);
    let mut u = Updater::new(&cfg);
    assert!(u.auto);
    u.fetch = f.clone();
    u.current = "1.0.0".into();
    u.start(Target { blocked: Some(update::MANAGED), ..t.clone() });
    settle(&mut u);
    assert!(matches!(u.state, State::Available(_)), "a managed copy only announces");

    let mut u = Updater::new(&cfg);
    u.fetch = f;
    u.current = "1.0.0".into();
    u.start(t.clone());
    settle(&mut u);
    assert_eq!(u.state, State::Ready("2.0.0".into()));
    assert_eq!(fs::read(&t.path).unwrap(), program(p));

    u.set_auto(false).unwrap();
    assert!(!Updater::new(&cfg).auto);
    assert_eq!(fs::read_dir(&cfg).unwrap().count(), 0);
    fs::remove_dir_all(d).unwrap();
}

#[test]
fn update_settings_render_in_every_language() {
    for e in update::ERRORS {
        assert!(i18n::rows().iter().any(|r| r[0] == e), "missing translation: {e}");
    }
    let ctx = egui::Context::default();
    themes::install_fonts(&ctx);
    let mut app = App::new(Some(temp_dir("upd-ui")), false);
    app.t().apply(&ctx);
    app.drawer = Some(Drawer::Settings);
    let name = Package::Zip.file_name("2.0.0");
    let r = update::parse_release(&info("v2.0.0", &[("SHA256SUMS", 1), (&name, 9)]), "1.0.0", Package::Zip).unwrap().unwrap();
    let states = [
        State::Idle,
        State::Checking,
        State::UpToDate,
        State::Available(r.clone()),
        State::Installing(r.clone()),
        State::Ready("2.0.0".into()),
        State::Failed(update::CHECK_FAILED, None),
        State::Failed(update::DAMAGED, Some(r)),
    ];
    for l in Lang::ALL {
        app.set_language(l);
        for s in &states {
            app.updater.state = s.clone();
            app.updater.reveal = true;
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0))), ..Default::default() };
            assert!(!ctx.run(input, |ctx| ui::draw(&mut app, ctx)).shapes.is_empty());
        }
    }
    app.restart_to_update();
    assert!(app.updater.restart);
    i18n::set(Lang::En);
}

/// Downloads the real latest release: `cargo test live_update -- --ignored --nocapture`.
#[test]
#[ignore]
fn live_update() {
    let f: Fetch = Arc::new(update::curl);
    for p in [Package::AppImage, Package::Tarball, Package::Zip] {
        let (d, t) = installed("upd-live", p);
        let pr = Progress::default();
        let r = update::check(&f, "0.0.1", p, &pr).unwrap().expect("a release");
        update::install(&f, &r, &t, &pr).unwrap();
        println!("{p:?} {} -> {} bytes", r.version, fs::metadata(&t.path).unwrap().len());
        fs::remove_dir_all(d).unwrap();
    }
}
