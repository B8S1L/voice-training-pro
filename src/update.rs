//! Finds newer releases on GitHub and swaps them in for the running program.
//! Nothing is fetched until the user checks for updates or turns on automatic updates.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
pub const LATEST_API: &str = "https://api.github.com/repos/B8S1L/voice-training-pro/releases/latest";
pub const RELEASES: &str = "https://github.com/B8S1L/voice-training-pro/releases";
const DOWNLOADS: &str = "https://github.com/B8S1L/voice-training-pro/releases/download/";
const PREFS_FILE: &str = "updates.json";
const STAGING: &str = ".voice-training-pro-update-";
const MAX_INFO: u64 = 2 << 20;
const MAX_PACKAGE: u64 = 300 << 20;
/// How often automatic updates look again while the app stays open.
pub const RECHECK: Duration = Duration::from_secs(6 * 3600);

pub const CHECK_FAILED: &str = "Couldn't check for updates. Check your internet connection and try again.";
pub const NO_CURL: &str = "Updates need the curl program. Install curl and try again.";
pub const DOWNLOAD_FAILED: &str = "The update couldn't be downloaded. Try again.";
pub const DAMAGED: &str = "The downloaded update was damaged, so nothing was changed. Try again.";
pub const INSTALL_FAILED: &str = "The update couldn't be installed. Nothing was changed.";
pub const CANCELLED: &str = "cancelled";
pub const MANAGED: &str = "This copy was installed by your system's package manager. Update it there.";
pub const FROM_SOURCE: &str = "This copy was built from source. Update it from source, or download a release.";
pub const READ_ONLY: &str = "The app can't write to the folder it's in. Download the new version yourself.";
pub const NO_BUILD: &str = "There is no ready-made download for this system.";
pub const ERRORS: [&str; 9] = [CHECK_FAILED, NO_CURL, DOWNLOAD_FAILED, DAMAGED, INSTALL_FAILED, MANAGED, FROM_SOURCE, READ_ONLY, NO_BUILD];

// ------------------------------------------------------------------ releases

/// Parse `1.4.0` or `v1.4.0`.
pub fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let mut parts = s.strip_prefix('v').unwrap_or(s).split('.');
    let mut next = || {
        let p = parts.next()?;
        (!p.is_empty() && p.len() <= 6 && p.bytes().all(|b| b.is_ascii_digit())).then(|| p.parse().ok()).flatten()
    };
    let v = (next()?, next()?, next()?);
    parts.next().is_none().then_some(v)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Package {
    AppImage,
    Tarball,
    Zip,
}

impl Package {
    fn affixes(self) -> (&'static str, &'static str) {
        match self {
            Package::AppImage => ("VoiceTrainingPro-", "-x86_64.AppImage"),
            Package::Tarball => ("voice-training-pro-", "-x86_64-linux.tar.gz"),
            Package::Zip => ("voice-training-pro-", "-x86_64-windows.zip"),
        }
    }
    pub fn file_name(self, version: &str) -> String {
        let (a, b) = self.affixes();
        format!("{a}{version}{b}")
    }
    fn version_of(self, name: &str) -> Option<&str> {
        let (a, b) = self.affixes();
        name.strip_prefix(a)?.strip_suffix(b).filter(|v| parse_version(v).is_some() && !v.starts_with('v'))
    }
    fn program(self) -> &'static str {
        if self == Package::Zip { "voice-training-pro.exe" } else { "voice-training-pro" }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    /// Version of the package for this system.
    pub version: String,
    pub notes: String,
    pub page: String,
    pub file: String,
    pub url: String,
    pub size: u64,
    pub sums: String,
    digest: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiRelease {
    tag_name: String,
    body: Option<String>,
    draft: bool,
    prerelease: bool,
    assets: Vec<ApiAsset>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiAsset {
    name: String,
    size: u64,
    browser_download_url: String,
    digest: Option<String>,
}

/// Read GitHub's answer and return the release when it holds a newer `package`.
/// The package's own version decides, since a hotfix for one system carries over older files for the other.
pub fn parse_release(json: &str, current: &str, package: Package) -> Result<Option<Release>, &'static str> {
    let r: ApiRelease = serde_json::from_str(json).map_err(|_| CHECK_FAILED)?;
    let tag = parse_version(&r.tag_name).ok_or(CHECK_FAILED)?;
    let now = parse_version(current).ok_or(CHECK_FAILED)?;
    if r.draft || r.prerelease || tag <= now {
        return Ok(None);
    }
    let official = |a: &&ApiAsset| a.browser_download_url == format!("{DOWNLOADS}{}/{}", r.tag_name, a.name);
    let found = r
        .assets
        .iter()
        .filter(official)
        .filter_map(|a| Some((parse_version(package.version_of(&a.name)?)?, a)))
        .max_by_key(|(v, _)| *v);
    let Some((version, asset)) = found else { return Ok(None) };
    if version <= now || version > tag {
        return Ok(None);
    }
    let sums = r.assets.iter().filter(official).find(|a| a.name == "SHA256SUMS").ok_or(CHECK_FAILED)?;
    if asset.size == 0 || asset.size > MAX_PACKAGE {
        return Err(CHECK_FAILED);
    }
    Ok(Some(Release {
        version: format!("{}.{}.{}", version.0, version.1, version.2),
        notes: plain_notes(r.body.as_deref().unwrap_or("")),
        page: format!("{RELEASES}/tag/{}", r.tag_name),
        file: asset.name.clone(),
        url: asset.browser_download_url.clone(),
        size: asset.size,
        sums: sums.browser_download_url.clone(),
        digest: asset.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")).map(str::to_lowercase),
    }))
}

/// Turn release notes written in Markdown into plain text.
pub fn plain_notes(md: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut open = false;
    for line in md.lines().map(str::trim) {
        if line == "## Downloads" {
            break;
        }
        if line.is_empty() {
            if out.last().is_some_and(|l| !l.is_empty()) {
                out.push(String::new());
            }
            open = false;
            continue;
        }
        let heading = line.starts_with('#');
        let bullet = line.strip_prefix("- ").or_else(|| line.strip_prefix("* "));
        let text = strip_links(bullet.unwrap_or(line.trim_start_matches('#').trim())).replace("**", "").replace('`', "");
        match out.last_mut() {
            Some(last) if open && bullet.is_none() && !heading => {
                last.push(' ');
                last.push_str(&text);
            }
            _ => out.push(if bullet.is_some() { format!("• {text}") } else { text }),
        }
        open = !heading;
    }
    out.join("\n").trim().chars().take(6000).collect()
}

fn strip_links(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(a) = rest.find('[') {
        let tail = &rest[a + 1..];
        let link = tail.find("](").and_then(|b| Some((b, b + tail[b..].find(')')?)));
        match link {
            Some((b, c)) if !tail[..b].contains('[') => {
                out.push_str(&rest[..a]);
                out.push_str(&tail[..b]);
                rest = &tail[c + 1..];
            }
            _ => {
                out.push_str(&rest[..=a]);
                rest = tail;
            }
        }
    }
    out + rest
}

/// The checksum listed for `file` in a `SHA256SUMS` file.
pub fn checksum_for(sums: &str, file: &str) -> Option<String> {
    sums.lines().find_map(|l| {
        let (hash, name) = l.trim().split_once(char::is_whitespace)?;
        let ok = name.trim_start().trim_start_matches('*') == file && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit());
        ok.then(|| hash.to_lowercase())
    })
}

pub fn sha256(path: &Path) -> io::Result<String> {
    let mut f = File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 << 10];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

// ------------------------------------------------------------------ this copy

/// How this copy of the app is installed.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub package: Package,
    /// The file an update replaces.
    pub path: PathBuf,
    /// Why this copy can't replace itself.
    pub blocked: Option<&'static str>,
}

impl Target {
    pub fn detect() -> Target {
        let exe = std::env::current_exe().unwrap_or_default();
        let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
        let mut t = Target::locate(&exe, var("APPIMAGE").as_deref(), var("APPDIR").as_deref(), cfg!(windows));
        if t.blocked.is_none() {
            if !cfg!(all(target_arch = "x86_64", any(windows, target_os = "linux"))) {
                t.blocked = Some(NO_BUILD);
            } else if cfg!(debug_assertions) {
                t.blocked = Some(FROM_SOURCE);
            }
        }
        t
    }

    pub fn locate(exe: &Path, appimage: Option<&Path>, appdir: Option<&Path>, windows: bool) -> Target {
        if windows {
            let blocked = in_cargo_target(exe).then_some(FROM_SOURCE);
            return Target { package: Package::Zip, path: exe.into(), blocked };
        }
        // Programs started from another AppImage inherit these variables too.
        if let (Some(image), Some(dir)) = (appimage, appdir) {
            let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.into());
            if image.is_absolute() && image.is_file() && real(exe).starts_with(real(dir)) {
                return Target { package: Package::AppImage, path: image.into(), blocked: None };
            }
        }
        let managed = ["/usr/bin", "/usr/sbin", "/usr/lib", "/usr/libexec", "/usr/share", "/bin", "/nix", "/snap", "/gnu", "/app"].iter().any(|d| exe.starts_with(d));
        let blocked = if managed {
            Some(MANAGED)
        } else if in_cargo_target(exe) {
            Some(FROM_SOURCE)
        } else if exe.as_os_str().is_empty() {
            Some(READ_ONLY)
        } else {
            None
        };
        Target { package: Package::Tarball, path: exe.into(), blocked }
    }
}

fn in_cargo_target(exe: &Path) -> bool {
    exe.ancestors().skip(1).take(4).any(|d| d.join("CACHEDIR.TAG").is_file() || d.join(".rustc_info.json").is_file())
}

// ------------------------------------------------------------------ fetching

#[derive(Default)]
pub struct Progress {
    pub done: AtomicU64,
    pub cancel: AtomicBool,
}

/// Fetch a URL into a file, refusing more than the given number of bytes.
pub type Fetch = Arc<dyn Fn(&str, &Path, u64, &Progress) -> Result<(), &'static str> + Send + Sync>;

fn system_tool(name: &str) -> PathBuf {
    // Name the copy that ships with Windows so one left in the working folder is never run.
    match std::env::var_os("SystemRoot").filter(|_| cfg!(windows)) {
        Some(root) => PathBuf::from(root).join("System32").join(format!("{name}.exe")),
        None => name.into(),
    }
}

pub fn curl(url: &str, to: &Path, max: u64, p: &Progress) -> Result<(), &'static str> {
    let mut child = crate::clips::quiet(Command::new(system_tool("curl")).args([
        "-q", "-fsSL", "--globoff", "--proto", "=https", "--proto-redir", "=https", "--max-redirs", "5",
        "--connect-timeout", "15", "--speed-limit", "1000", "--speed-time", "30", "--max-time", "1800",
        "-A", "voice-training-pro-updater", "--max-filesize", &max.to_string(), "-o",
    ]))
    .arg(to)
    .arg("--")
    .arg(url)
    .stdout(Stdio::null())
    .spawn()
    .map_err(|e| if e.kind() == io::ErrorKind::NotFound { NO_CURL } else { DOWNLOAD_FAILED })?;
    loop {
        let size = fs::metadata(to).map_or(0, |m| m.len());
        p.done.store(size, Ordering::Relaxed);
        let stop = if p.cancel.load(Ordering::Relaxed) {
            Some(CANCELLED)
        } else if size > max {
            Some(DOWNLOAD_FAILED)
        } else {
            None
        };
        if let Some(why) = stop {
            let _ = child.kill();
            let _ = child.wait();
            return Err(why);
        }
        match child.try_wait() {
            Ok(Some(s)) if s.success() => return Ok(()),
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            _ => return Err(DOWNLOAD_FAILED),
        }
    }
}

/// A private folder removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(base: &Path) -> io::Result<Scratch> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = base.join(format!("{STAGING}{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut b = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
        b.create(&dir)?;
        Ok(Scratch(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fetch_text(fetch: &Fetch, url: &str, dir: &Path, p: &Progress) -> Result<String, &'static str> {
    let file = dir.join("info");
    fetch(url, &file, MAX_INFO, p)?;
    let text = fs::read_to_string(&file).map_err(|_| DOWNLOAD_FAILED);
    let _ = fs::remove_file(file);
    text
}

pub fn check(fetch: &Fetch, current: &str, package: Package, p: &Progress) -> Result<Option<Release>, &'static str> {
    let tmp = Scratch::new(&std::env::temp_dir()).map_err(|_| CHECK_FAILED)?;
    let json = fetch_text(fetch, LATEST_API, &tmp.0, p).map_err(|e| if e == DOWNLOAD_FAILED { CHECK_FAILED } else { e })?;
    parse_release(&json, current, package)
}

/// Download, verify and put a release in place of the target.
pub fn install(fetch: &Fetch, r: &Release, t: &Target, p: &Progress) -> Result<(), &'static str> {
    if let Some(why) = t.blocked {
        return Err(why);
    }
    let dir = t.path.parent().ok_or(INSTALL_FAILED)?;
    let tmp = Scratch::new(dir).map_err(|_| READ_ONLY)?;
    let sums = fetch_text(fetch, &r.sums, &tmp.0, p)?;
    let want = checksum_for(&sums, &r.file).ok_or(DAMAGED)?;
    if r.digest.as_ref().is_some_and(|d| *d != want) {
        return Err(DAMAGED);
    }
    p.done.store(0, Ordering::Relaxed);
    let file = tmp.0.join("package");
    fetch(&r.url, &file, r.size, p)?;
    if fs::metadata(&file).map_or(0, |m| m.len()) != r.size || sha256(&file).map_err(|_| DAMAGED)? != want {
        return Err(DAMAGED);
    }
    let new = tmp.0.join("program");
    unpack(t.package, &file, &new).map_err(|_| DAMAGED)?;
    if p.cancel.load(Ordering::Relaxed) {
        return Err(CANCELLED);
    }
    replace(&new, &t.path).map_err(|_| INSTALL_FAILED)?;
    if cfg!(windows) && dir.join("uninstall.exe").is_file() {
        // Keep the version shown in Windows' list of installed apps right.
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\VoiceTrainingPro";
        let _ = crate::clips::quiet(Command::new(system_tool("reg")).args(["add", key, "/v", "DisplayVersion", "/d", &r.version, "/f"]))
            .stdout(Stdio::null())
            .status();
    }
    Ok(())
}

fn copy_limited(from: &mut dyn Read, to: &Path) -> io::Result<()> {
    let mut out = File::create_new(to)?;
    let n = io::copy(&mut from.take(MAX_PACKAGE + 1), &mut out)?;
    if n > MAX_PACKAGE {
        return Err(io::Error::other("too large"));
    }
    out.flush()?;
    out.sync_all()
}

/// Whether an archive entry is the program at the top of the package folder.
fn is_program(entry: &str, package: Package) -> bool {
    let entry = entry.replace('\\', "/");
    matches!(entry.split('/').collect::<Vec<_>>()[..], [top, name] if !top.is_empty() && name == package.program())
}

fn unpack(package: Package, file: &Path, to: &Path) -> io::Result<()> {
    let missing = || io::Error::new(io::ErrorKind::NotFound, "program missing");
    match package {
        Package::AppImage => fs::rename(file, to)?,
        Package::Zip => {
            let mut z = zip::ZipArchive::new(File::open(file)?).map_err(io::Error::other)?;
            let i = (0..z.len()).find(|&i| z.name_for_index(i).is_some_and(|n| is_program(n, package))).ok_or_else(missing)?;
            let mut e = z.by_index(i).map_err(io::Error::other)?;
            copy_limited(&mut e, to)?;
        }
        Package::Tarball => {
            let mut tar = flate2::read::GzDecoder::new(io::BufReader::new(File::open(file)?)).take(MAX_PACKAGE * 2);
            let mut head = [0u8; 512];
            loop {
                tar.read_exact(&mut head)?;
                if head.iter().all(|&b| b == 0) {
                    return Err(missing());
                }
                let field = |r: std::ops::Range<usize>| String::from_utf8_lossy(&head[r]).trim_matches(['\0', ' ']).to_string();
                let size = u64::from_str_radix(&field(124..136), 8).map_err(io::Error::other)?;
                if size > MAX_PACKAGE {
                    return Err(io::Error::other("too large"));
                }
                if matches!(head[156], b'0' | 0) && is_program(&field(0..100), package) {
                    copy_limited(&mut (&mut tar).take(size), to)?;
                    if fs::metadata(to)?.len() != size {
                        return Err(io::ErrorKind::UnexpectedEof.into());
                    }
                    break;
                }
                io::copy(&mut (&mut tar).take(size.div_ceil(512) * 512), &mut io::sink())?;
            }
        }
    }
    let mut magic = [0u8; 4];
    File::open(to)?.read_exact(&mut magic)?;
    let ok = if package == Package::Zip { &magic[..2] == b"MZ" } else { &magic == b"\x7fELF" };
    if ok { Ok(()) } else { Err(io::Error::other("not a program")) }
}

#[cfg_attr(unix, allow(dead_code))]
fn old_copy(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".old");
    s.into()
}

#[cfg(unix)]
fn replace(new: &Path, path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mode = fs::metadata(path).map_or(0o755, |m| m.permissions().mode() & 0o777) | 0o700;
    fs::set_permissions(new, fs::Permissions::from_mode(mode))?;
    fs::rename(new, path)
}

#[cfg(not(unix))]
fn replace(new: &Path, path: &Path) -> io::Result<()> {
    // Windows lets a running program be renamed but not overwritten.
    let old = old_copy(path);
    let _ = fs::remove_file(&old);
    rename_patiently(path, &old)?;
    rename_patiently(new, path).inspect_err(|_| {
        let _ = rename_patiently(&old, path);
    })
}

/// Virus scanners often hold a newly written program open for a moment.
#[cfg(not(unix))]
fn rename_patiently(from: &Path, to: &Path) -> io::Result<()> {
    for _ in 0..10 {
        if fs::rename(from, to).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    fs::rename(from, to)
}

/// Remove what an earlier update left behind.
pub fn clean_up(t: &Target) {
    if t.blocked.is_some() {
        return;
    }
    if cfg!(windows) {
        let _ = fs::remove_file(old_copy(&t.path));
    }
    let Some(dir) = t.path.parent() else { return };
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let stale = e.metadata().and_then(|m| m.modified()).ok().and_then(|m| m.elapsed().ok()).is_some_and(|age| age > Duration::from_secs(3600));
        if stale && e.file_name().to_string_lossy().starts_with(STAGING) && e.file_type().is_ok_and(|k| k.is_dir()) {
            let _ = fs::remove_dir_all(e.path());
        }
    }
}

/// Start the updated program.
pub fn relaunch(path: &Path) -> io::Result<()> {
    let mut c = Command::new(path);
    for k in ["APPIMAGE", "APPDIR", "ARGV0", "OWD"] {
        c.env_remove(k);
    }
    // The old AppImage's mount disappears once this process exits.
    if let (Some(dir), Ok(cwd)) = (std::env::var_os("APPDIR").filter(|d| !d.is_empty()), std::env::current_dir()) {
        if cwd.starts_with(dir) {
            if let Some(home) = path.parent() {
                c.current_dir(home);
            }
        }
    }
    c.spawn().map(|_| ())
}

// ------------------------------------------------------------------ state

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Prefs {
    auto_update: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Installing(Release),
    /// Installed and waiting for a restart.
    Ready(String),
    Failed(&'static str, Option<Release>),
}

enum Done {
    Checked(Result<Option<Release>, &'static str>),
    Installed(Result<(), &'static str>),
}

pub struct Updater {
    pub state: State,
    pub target: Target,
    pub auto: bool,
    pub current: String,
    pub fetch: Fetch,
    /// The user asked to restart into the new version.
    pub restart: bool,
    /// Bring the update settings into view.
    pub reveal: bool,
    /// Asking before a restart throws away a game in progress.
    pub confirm_restart: bool,
    prefs: PathBuf,
    job: Option<Receiver<Done>>,
    progress: Arc<Progress>,
    /// The running job was started by automatic updates.
    background: bool,
    /// Automatic checks may run.
    live: bool,
    last_check: Option<Instant>,
}

impl Updater {
    pub fn new(config_dir: &Path) -> Updater {
        let prefs = config_dir.join(PREFS_FILE);
        let auto = fs::read_to_string(&prefs).ok().and_then(|t| serde_json::from_str::<Prefs>(&t).ok()).is_some_and(|p| p.auto_update);
        Updater {
            state: State::Idle,
            target: Target { package: if cfg!(windows) { Package::Zip } else { Package::Tarball }, path: PathBuf::new(), blocked: Some(FROM_SOURCE) },
            auto,
            current: CURRENT.into(),
            fetch: Arc::new(curl),
            restart: false,
            reveal: false,
            confirm_restart: false,
            prefs,
            job: None,
            progress: Arc::default(),
            background: false,
            live: false,
            last_check: None,
        }
    }

    /// Allow automatic checks for this copy of the app.
    pub fn start(&mut self, target: Target) {
        self.target = target;
        self.live = true;
    }

    /// Remember the choice. The file exists only while automatic updates are on.
    pub fn set_auto(&mut self, on: bool) -> io::Result<()> {
        if on {
            if let Some(d) = self.prefs.parent() {
                fs::create_dir_all(d)?;
            }
            fs::write(&self.prefs, serde_json::to_string_pretty(&Prefs { auto_update: true })?)?;
        } else if let Err(e) = fs::remove_file(&self.prefs) {
            if e.kind() != io::ErrorKind::NotFound {
                return Err(e);
            }
        }
        self.auto = on;
        if on {
            match &self.state {
                State::Available(_) if self.target.blocked.is_none() => {
                    self.install();
                    self.background = true;
                }
                State::Checking => self.background = true,
                _ => self.last_check = None,
            }
        } else if self.background {
            self.cancel();
        }
        Ok(())
    }

    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    /// Whether automatic checks are waiting to run.
    pub fn scheduled(&self) -> bool {
        self.live && self.auto && !matches!(self.state, State::Ready(_))
    }

    /// Whether the next poll starts an automatic check.
    pub fn due(&self) -> bool {
        !self.busy() && self.scheduled() && self.last_check.is_none_or(|t| t.elapsed() >= RECHECK)
    }

    fn spawn(&mut self, f: impl FnOnce(&Fetch, &Progress) -> Done + Send + 'static) -> bool {
        let (tx, rx) = channel();
        let (fetch, progress) = (self.fetch.clone(), Arc::new(Progress::default()));
        self.progress = progress.clone();
        let ok = std::thread::Builder::new()
            .name("updater".into())
            .spawn(move || {
                let _ = tx.send(f(&fetch, &progress));
            })
            .is_ok();
        self.job = ok.then_some(rx);
        ok
    }

    pub fn check(&mut self) {
        if self.busy() || matches!(self.state, State::Ready(_)) {
            return;
        }
        self.background = false;
        self.last_check = Some(Instant::now());
        let (current, package) = (self.current.clone(), self.target.package);
        let ok = self.spawn(move |f, p| Done::Checked(check(f, &current, package, p)));
        self.state = if ok { State::Checking } else { State::Failed(CHECK_FAILED, None) };
    }

    pub fn install(&mut self) {
        let (State::Available(r) | State::Failed(_, Some(r))) = &self.state else { return };
        let (r, t) = (r.clone(), self.target.clone());
        self.background = false;
        let job = r.clone();
        let ok = self.spawn(move |f, p| Done::Installed(install(f, &job, &t, p)));
        self.state = if ok { State::Installing(r) } else { State::Failed(INSTALL_FAILED, Some(r)) };
    }

    pub fn cancel(&self) {
        self.progress.cancel.store(true, Ordering::Relaxed);
    }

    /// Share of the download received, from 0 to 1.
    pub fn fraction(&self) -> f32 {
        match &self.state {
            State::Installing(r) => (self.progress.done.load(Ordering::Relaxed) as f64 / r.size.max(1) as f64).min(1.0) as f32,
            _ => 0.0,
        }
    }

    /// Collect finished work and start automatic checks when due.
    pub fn poll(&mut self) {
        if let Some(rx) = &self.job {
            let done = match rx.try_recv() {
                Ok(d) => d,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) if self.state == State::Checking => Done::Checked(Err(CHECK_FAILED)),
                Err(TryRecvError::Disconnected) => Done::Installed(Err(INSTALL_FAILED)),
            };
            self.job = None;
            let before = std::mem::replace(&mut self.state, State::Idle);
            self.state = match (done, before) {
                (Done::Checked(Ok(Some(r))), _) => State::Available(r),
                (Done::Checked(Ok(None)), _) => State::UpToDate,
                (Done::Checked(Err(CANCELLED)), _) => State::Idle,
                (Done::Checked(Err(e)), _) => State::Failed(e, None),
                (Done::Installed(Ok(())), State::Installing(r)) => State::Ready(r.version),
                (Done::Installed(Err(CANCELLED)), State::Installing(r)) => State::Available(r),
                (Done::Installed(Err(e)), State::Installing(r)) => State::Failed(e, Some(r)),
                (Done::Installed(_), other) => other,
            };
            if self.background && self.auto && matches!(self.state, State::Available(_)) && self.target.blocked.is_none() {
                self.install();
                self.background = true;
            }
        } else if self.due() {
            self.check();
            self.background = true;
        }
    }

    /// Wait briefly for work to stop, so a half-finished swap isn't cut off.
    pub fn stop(&mut self) {
        self.live = false;
        self.cancel();
        if let (Some(rx), State::Installing(r)) = (self.job.take(), &self.state) {
            if let Ok(Done::Installed(Ok(()))) = rx.recv_timeout(Duration::from_secs(5)) {
                self.state = State::Ready(r.version.clone());
            }
        }
    }
}
