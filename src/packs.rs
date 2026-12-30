//! Content packs for the clip game: clips, scenes to dub, players, judges, hosts,
//! stages, menus and soundboards. Each pack is a folder of media plus `pack.json`.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::clips::{self, extension};

pub const PACK_FILE: &str = "pack.json";
pub const IMAGE_EXTENSIONS: [&str; 5] = ["png", "jpg", "jpeg", "webp", "gif"];
pub const MODEL_EXTENSIONS: [&str; 2] = ["glb", "gltf"];
pub const MAX_JUDGES: usize = 5;
pub const MAX_PLAYERS: usize = 4;
const MAX_TIMES: usize = 500;
const CLIP_PIECE: usize = clips::CLIP_RATE as usize / 20;
const MAX_FILES: usize = 10000;
pub const PACK_ERROR: &str = "That pack could not be saved.";
pub const PACK_EMPTY: &str = "No usable files were found in that folder.";
pub const PACK_BROKEN: &str = "A pack was skipped because its pack.json has a mistake.";

pub fn is_image(p: &Path) -> bool {
    IMAGE_EXTENSIONS.contains(&extension(p).as_str())
}
pub fn is_model(p: &Path) -> bool {
    MODEL_EXTENSIONS.contains(&extension(p).as_str())
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Serialize, Deserialize, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Clips,
    Player,
    Judges,
    Host,
    Stage,
    Menu,
    Sounds,
}

impl Kind {
    pub const ALL: [Kind; 7] = [Kind::Clips, Kind::Player, Kind::Judges, Kind::Host, Kind::Stage, Kind::Menu, Kind::Sounds];
    pub fn label(self) -> &'static str {
        ["Voice packs", "Contestants", "Judges", "Host", "Studio", "Menu", "Soundboard"][self as usize]
    }
    pub fn folder(self) -> &'static str {
        ["clips", "players", "judges", "hosts", "stages", "menus", "sounds"][self as usize]
    }
    /// Folder names other games use for the same kind of pack.
    fn aliases(self) -> &'static [&'static str] {
        match self {
            Kind::Clips => &["packs_voice"],
            Kind::Player => &["packs_player", "packs_contestant"],
            Kind::Judges => &["packs_judges", "packs_judge"],
            Kind::Host => &["packs_host"],
            Kind::Stage => &["packs_studio"],
            Kind::Menu => &["packs_menu"],
            Kind::Sounds => &["packs_chatter"],
        }
    }
}

// ------------------------------------------------------------------ schema

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Field {
    Text,
    Long,
    Image,
    /// Image or video.
    Backdrop,
    Video,
    Model,
    Sound,
    Color([u8; 3]),
    Number(f64, f64, f64),
    Flag(bool),
}

#[derive(Clone, Copy, Debug)]
pub struct Slot {
    pub key: &'static str,
    pub label: &'static str,
    pub field: Field,
}

const fn s(key: &'static str, label: &'static str, field: Field) -> Slot {
    Slot { key, label, field }
}

/// Moments a player or host can react to.
pub const EVENTS: [(&str, &str); 10] = [
    ("intro", "Introduction"),
    ("win", "Winning"),
    ("lose", "Losing"),
    ("score_0", "Score 0"),
    ("score_1", "Score 1"),
    ("score_2", "Score 2"),
    ("score_3", "Score 3"),
    ("score_4", "Score 4"),
    ("score_5", "Score 5"),
    ("score_6", "Perfect score"),
];
pub const EVENT_SOUNDS: [&str; 10] =
    ["intro_sound", "win_sound", "lose_sound", "score_0_sound", "score_1_sound", "score_2_sound", "score_3_sound", "score_4_sound", "score_5_sound", "score_6_sound"];

pub const HOST_LINES: [&str; 10] = [
    "Welcome to the show! Please welcome {player}!",
    "{player} takes the crown!",
    "Better luck next time, {player}.",
    "That was… creative.",
    "That was… creative.",
    "Keep practising!",
    "Getting close!",
    "Great impression!",
    "Spot on!",
    "A perfect match!",
];

use Field::*;

const CLIP_SLOTS: &[Slot] = &[
    s("subtitle", "Subtitle", Text),
    s("authors", "Authors", Text),
    s("description", "Description", Long),
    s("icon", "Icon", Image),
    s("filler", "Default image", Image),
    s("video", "Scene video", Video),
    s("backing", "Backing track", Sound),
    s("default_tags", "Tags selected by default", Text),
    s("default_characters", "Characters selected by default", Text),
];
const PLAYER_SLOTS: &[Slot] = &[
    s("image", "Image", Image),
    s("color", "Main color", Color([0x4C, 0xC9, 0xF0])),
    s("color2", "Second color", Color([0x0F, 0x1B, 0x52])),
    s("intro", "Introduction", Long),
    s("scale", "Size", Number(0.4, 2.0, 1.0)),
    s("lift", "Height", Number(-0.5, 0.5, 0.0)),
];
const JUDGES_SLOTS: &[Slot] = &[
    s("success", "Vote image", Image),
    s("perfect", "Perfect score image", Image),
    s("blips", "Vote sounds", Flag(true)),
];
pub const JUDGE_SLOTS: &[Slot] = &[
    s("image", "Image", Image),
    s("success", "Vote image", Image),
    s("voice", "Voice", Sound),
    s("blip", "Vote sound", Sound),
    s("strictness", "Strictness", Number(-1.0, 1.0, 0.0)),
    s("scale", "Size", Number(0.4, 2.0, 1.0)),
    s("lift", "Height", Number(-0.5, 0.5, 0.0)),
    s("voter", "Twitch voter", Text),
];
const HOST_SLOTS: &[Slot] = &[s("image", "Image", Image), s("scale", "Size", Number(0.4, 2.0, 1.0)), s("lift", "Height", Number(-0.5, 0.5, 0.0))];
const STAGE_SLOTS: &[Slot] = &[
    s("backdrop", "Background", Backdrop),
    s("model", "3D model", Model),
    s("model_turn", "Model rotation", Number(-180.0, 180.0, 0.0)),
    s("model_zoom", "Model zoom", Number(0.3, 3.0, 1.0)),
    s("lighting", "Lighting", Flag(true)),
    s("screen", "Score screen", Backdrop),
    s("perfect", "Perfect score image", Image),
    s("music", "Music", Sound),
    s("loop_start", "Music loop start (s)", Number(0.0, 600.0, 0.0)),
    s("color", "Main color", Color([0x1F, 0x3F, 0xA8])),
    s("color2", "Floor color", Color([0x14, 0x24, 0x6B])),
    s("record", "Recording light", Color([0xF2, 0x45, 0x3D])),
    s("wave", "Waveform color", Color([0x7F, 0xD8, 0xF0])),
    s("take", "Your voice color", Color([0xFF, 0xC5, 0x31])),
];
const MENU_SLOTS: &[Slot] = &[
    s("title", "Title", Text),
    s("logo", "Logo", Image),
    s("backdrop", "Background", Backdrop),
    s("overlay", "Overlay", Image),
    s("music", "Music", Sound),
    s("loop_start", "Music loop start (s)", Number(0.0, 600.0, 0.0)),
    s("custom_colors", "Custom colors", Flag(false)),
    s("color", "Main color", Color([0xFF, 0xC5, 0x31])),
    s("panel", "Panel color", Color([0x1C, 0x2F, 0x80])),
    s("text", "Text color", Color([0xFF, 0xF4, 0xDC])),
];
const SOUND_SLOTS: &[Slot] = &[s("cooldown", "Cooldown (s)", Number(0.0, 120.0, 5.0))];

impl Kind {
    pub fn slots(self) -> &'static [Slot] {
        match self {
            Kind::Clips => CLIP_SLOTS,
            Kind::Player => PLAYER_SLOTS,
            Kind::Judges => JUDGES_SLOTS,
            Kind::Host => HOST_SLOTS,
            Kind::Stage => STAGE_SLOTS,
            Kind::Menu => MENU_SLOTS,
            Kind::Sounds => SOUND_SLOTS,
        }
    }
}

// ------------------------------------------------------------------ data

/// Loosely typed settings described by a list of [`Slot`]s.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Props(pub BTreeMap<String, Value>);

pub fn hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}
pub fn parse_hex(s: &str) -> Option<[u8; 3]> {
    let s = s.trim().trim_start_matches('#');
    if s.len() < 6 || !s.is_char_boundary(6) {
        return None;
    }
    let v = u32::from_str_radix(&s[..6], 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

impl Props {
    pub fn text(&self, k: &str) -> &str {
        self.0.get(k).and_then(Value::as_str).unwrap_or("")
    }
    pub fn set_text(&mut self, k: &str, v: &str) {
        if v.is_empty() {
            self.0.remove(k);
        } else {
            self.0.insert(k.into(), Value::from(v));
        }
    }
    pub fn num(&self, k: &str, default: f64) -> f64 {
        self.0.get(k).and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(default)
    }
    pub fn set_num(&mut self, k: &str, v: f64) {
        self.0.insert(k.into(), Value::from(v));
    }
    pub fn flag(&self, k: &str, default: bool) -> bool {
        self.0.get(k).and_then(Value::as_bool).unwrap_or(default)
    }
    pub fn set_flag(&mut self, k: &str, v: bool) {
        self.0.insert(k.into(), Value::from(v));
    }
    pub fn color(&self, k: &str, default: [u8; 3]) -> [u8; 3] {
        parse_hex(self.text(k)).unwrap_or(default)
    }
    pub fn set_color(&mut self, k: &str, c: [u8; 3]) {
        self.set_text(k, &hex(c));
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Clip {
    pub file: String,
    pub name: String,
    pub caption: String,
    pub image: String,
    pub tags: Vec<String>,
    /// Part of the file to use, in seconds. Both zero picks automatically.
    pub start: f64,
    pub end: f64,
    /// Where this line belongs in the scene video.
    pub times: Vec<f64>,
    pub character: String,
    pub dub_only: bool,
}

impl Clip {
    pub fn title(&self) -> &str {
        if !self.name.is_empty() {
            &self.name
        } else {
            Path::new(&self.file).file_stem().and_then(|s| s.to_str()).unwrap_or(&self.file)
        }
    }
    pub fn trimmed(&self) -> bool {
        self.end > self.start
    }
    pub fn first_time(&self) -> f64 {
        self.times.iter().copied().fold(f64::INFINITY, f64::min)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Judge {
    pub name: String,
    pub props: Props,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Trigger {
    pub file: String,
    pub keywords: Vec<String>,
    /// Match the whole first word exactly, including capitals.
    pub exact: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pack {
    pub kind: Kind,
    pub name: String,
    pub props: Props,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub clips: Vec<Clip>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub judges: Vec<Judge>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sounds: Vec<Trigger>,
    /// Files in the folder that were removed from the pack in the editor.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ignored: Vec<String>,
    /// Folder holding the pack. Empty for a pack that only lives in memory.
    #[serde(skip)]
    pub dir: PathBuf,
}

pub fn split_list(s: &str) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    s.split(',').map(str::trim).filter(|p| !p.is_empty() && seen.insert(*p)).map(str::to_string).collect()
}

pub fn parse_times(s: &str) -> Vec<f64> {
    let mut v: Vec<f64> = s.split([',', ' ', ';']).filter_map(parse_time).collect();
    v.sort_by(f64::total_cmp);
    v.truncate(MAX_TIMES);
    v
}

/// Parse `83.5`, `1:23.5` or `0:01:23.5`.
pub fn parse_time(s: &str) -> Option<f64> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let mut t = 0.0;
    for part in s.split(':') {
        let v: f64 = part.parse().ok()?;
        if !v.is_finite() || v < 0.0 {
            return None;
        }
        t = t * 60.0 + v;
    }
    t.is_finite().then_some(t)
}

pub fn format_time(t: f64) -> String {
    let t = (t.max(0.0) * 10.0).round() / 10.0;
    format!("{}:{:04.1}", (t / 60.0) as u64, t % 60.0)
}

/// Read a timestamp from the end of a file name such as `07_Line_44-048` or `line 29.260`.
pub fn time_in_name(stem: &str) -> Option<f64> {
    let tail = stem.rsplit(['_', ' ']).next()?;
    if tail.len() == stem.len() {
        return None;
    }
    let (a, b) = tail.split_once(['.', '-'])?;
    if a.is_empty() || b.is_empty() || !a.bytes().chain(b.bytes()).all(|c| c.is_ascii_digit()) {
        return None;
    }
    format!("{a}.{b}").parse().ok()
}

const JUDGE_NAMES: [&str; 5] = ["Pip", "Marlo", "Juno", "Bram", "Echo"];
const JUDGE_STRICTNESS: [f64; 5] = [-0.5, -0.2, 0.0, 0.2, 0.5];
const PLAYER_COLORS: [[u8; 3]; 4] = [[0x4C, 0xC9, 0xF0], [0xFF, 0x7A, 0xA8], [0x6B, 0xD9, 0x8A], [0xFF, 0xA2, 0x3A]];

impl Pack {
    /// The built-in pack of a kind.
    pub fn builtin(kind: Kind) -> Pack {
        let mut p = Pack { kind, ..Default::default() };
        if kind == Kind::Judges {
            p.judges = (0..MAX_JUDGES)
                .map(|i| {
                    let mut j = Judge { name: JUDGE_NAMES[i].into(), ..Default::default() };
                    j.props.set_num("strictness", JUDGE_STRICTNESS[i]);
                    j
                })
                .collect();
        }
        p
    }

    pub fn builtin_player(i: usize) -> Pack {
        let mut p = Pack::builtin(Kind::Player);
        p.props.set_color("color", PLAYER_COLORS[i % 4]);
        p
    }

    fn slot(&self, k: &str) -> Option<Field> {
        self.kind.slots().iter().find(|s| s.key == k).map(|s| s.field)
    }
    pub fn text(&self, k: &str) -> &str {
        self.props.text(k)
    }
    pub fn num(&self, k: &str) -> f64 {
        match self.slot(k) {
            Some(Number(lo, hi, d)) => self.props.num(k, d).clamp(lo, hi),
            _ => self.props.num(k, 0.0),
        }
    }
    pub fn flag(&self, k: &str) -> bool {
        let d = matches!(self.slot(k), Some(Flag(true)));
        self.props.flag(k, d)
    }
    pub fn color(&self, k: &str) -> [u8; 3] {
        let d = match self.slot(k) {
            Some(Color(c)) => c,
            _ => [128; 3],
        };
        self.props.color(k, d)
    }

    /// Resolve a file named by the pack. Saved packs may only reach inside their folder.
    pub fn path(&self, file: &str) -> Option<PathBuf> {
        if file.is_empty() {
            return None;
        }
        let p = Path::new(file);
        if self.dir.as_os_str().is_empty() {
            return Some(p.to_path_buf());
        }
        p.components().all(|c| matches!(c, Component::Normal(_))).then(|| self.dir.join(p))
    }
    pub fn file(&self, k: &str) -> Option<PathBuf> {
        self.path(self.text(k))
    }

    pub fn clip_image(&self, c: &Clip) -> Option<PathBuf> {
        self.path(&c.image).or_else(|| self.file("filler")).or_else(|| self.file("icon"))
    }

    pub fn is_scene(&self) -> bool {
        self.kind == Kind::Clips && self.clips.iter().any(|c| !c.times.is_empty())
    }

    /// Tags of a clip, optionally including the folders it sits in.
    pub fn tags_of(&self, c: &Clip, folders: bool) -> Vec<String> {
        let mut t = c.tags.clone();
        if folders && !self.dir.as_os_str().is_empty() {
            if let Some(parent) = Path::new(&c.file).parent() {
                for part in parent.components().take(8) {
                    let name = part.as_os_str().to_string_lossy().to_string();
                    if !t.contains(&name) {
                        t.push(name);
                    }
                }
            }
        }
        t
    }

    pub fn all_tags(&self, folders: bool) -> Vec<String> {
        let mut v: Vec<String> = self.clips.iter().flat_map(|c| self.tags_of(c, folders)).collect();
        v.sort();
        v.dedup();
        v
    }

    pub fn characters(&self) -> Vec<String> {
        let mut v: Vec<String> = self.clips.iter().map(|c| c.character.clone()).filter(|c| !c.is_empty()).collect();
        v.sort();
        v.dedup();
        v
    }

    /// Search by name or subtitle, or by author with an `author:` prefix.
    pub fn matches(&self, query: &str) -> bool {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return true;
        }
        if let Some(a) = q.strip_prefix("author:") {
            return self.text("authors").to_lowercase().contains(a.trim());
        }
        self.name.to_lowercase().contains(&q) || self.text("subtitle").to_lowercase().contains(&q)
    }

    /// Host line for an event, with `{player}` and `{score}` filled in.
    pub fn line(&self, event: usize, player: &str, score: u32) -> String {
        let custom = self.text(EVENTS[event].0);
        let text = if custom.trim().is_empty() { crate::i18n::tr(HOST_LINES[event]) } else { custom };
        text.replace("{player}", player).replace("{score}", &score.to_string())
    }

    /// Sounds whose keywords appear in a chat message.
    pub fn triggered(&self, message: &str) -> Vec<usize> {
        let words: Vec<&str> = message.split_whitespace().collect();
        let hit = |k: &str, exact: bool| {
            let n = k.split_whitespace().count();
            if n == 0 || n > words.len() {
                return false;
            }
            let (said, k) = (words[..n].join(" "), k.split_whitespace().collect::<Vec<_>>().join(" "));
            if exact { said == k } else { said.to_lowercase().contains(&k.to_lowercase()) }
        };
        self.sounds.iter().enumerate().filter(|(_, t)| t.keywords.iter().any(|k| hit(k, t.exact))).map(|(i, _)| i).collect()
    }

    // -------------------------------------------------------------- storage

    pub fn saved(&self) -> bool {
        !self.dir.as_os_str().is_empty()
    }

    pub fn save(&self) -> std::io::Result<()> {
        if !self.saved() {
            return Ok(());
        }
        std::fs::create_dir_all(&self.dir)?;
        let tmp = self.dir.join("pack.json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(tmp, self.dir.join(PACK_FILE))
    }

    /// Bring a file into the pack and return the name to store.
    pub fn adopt(&self, src: &Path) -> std::io::Result<String> {
        if !self.saved() {
            return Ok(src.to_string_lossy().into());
        }
        if let Ok(rel) = src.strip_prefix(&self.dir) {
            return Ok(rel_name(rel));
        }
        let name = src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "file".into());
        let extra = crate::media::model_files(src);
        if let (false, Some(from)) = (extra.is_empty(), src.parent()) {
            // A model with files beside it gets a folder of its own so the names keep matching.
            let home = unique(&self.dir, &safe_name(&stem(src)));
            let dest = home.join(&name);
            let copied = (|| {
                std::fs::create_dir_all(&home)?;
                for rel in &extra {
                    let to = home.join(rel);
                    std::fs::create_dir_all(to.parent().unwrap_or(&home))?;
                    std::fs::copy(from.join(rel), to)?;
                }
                std::fs::copy(src, &dest)
            })();
            if let Err(e) = copied {
                let _ = std::fs::remove_dir_all(&home);
                return Err(e);
            }
            return Ok(rel_name(dest.strip_prefix(&self.dir).unwrap_or(&dest)));
        }
        let dest = unique(&self.dir, &name);
        std::fs::copy(src, &dest)?;
        Ok(rel_name(dest.strip_prefix(&self.dir).unwrap_or(&dest)))
    }

    /// Turn a voice pack into a soundboard, or a soundboard into a voice pack.
    fn convert(mut self, root: &Path, kind: Kind) -> std::io::Result<Pack> {
        let mut files: Vec<(String, String)> = Vec::new();
        let mut cuts: Vec<(Clip, PathBuf)> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for c in &self.clips {
            // Lines cut from a longer file become sounds of their own.
            if c.trimmed() {
                if let (Some(src), true) = (self.path(&c.file), cuts.len() < 300) {
                    cuts.push((c.clone(), src));
                }
            } else if seen.insert(c.file.clone()) {
                files.push((c.file.clone(), c.title().to_string()));
            }
        }
        for s in &self.sounds {
            if seen.insert(s.file.clone()) {
                files.push((s.file.clone(), stem(Path::new(&s.file))));
            }
        }
        let mut pieces = Vec::new();
        let mut whole: Option<(PathBuf, clips::Source)> = None;
        let mut room = 900.0;
        for (c, src) in cuts {
            let len = (c.end - c.start).min(15.0);
            if room <= 0.0 {
                break;
            }
            if c.start + len <= clips::MAX_SOURCE_SECONDS * 3.0 && whole.as_ref().is_none_or(|w| w.0 != src) {
                whole = clips::load_span(&src, 0.0, clips::MAX_SOURCE_SECONDS * 3.0).ok().map(|s| (src.clone(), s));
            }
            let x = match &whole {
                Some((f, s)) if *f == src && c.start + len <= s.seconds() => clips::slice(&s.samples, (c.start, c.start + len)).to_vec(),
                _ => clips::load_span(&src, c.start, len).map(|s| s.samples).unwrap_or_default(),
            };
            if x.len() >= CLIP_PIECE {
                room -= x.len() as f64 / clips::CLIP_RATE as f64;
                pieces.push((c.title().to_string(), x));
            }
        }
        if files.is_empty() && pieces.is_empty() {
            return Err(std::io::Error::other("no sounds"));
        }
        if !self.saved() {
            return Err(std::io::Error::other("no sounds"));
        }
        std::fs::create_dir_all(root.join(kind.folder()))?;
        let dir = free_folder(root, kind, &self.name);
        std::fs::rename(&self.dir, &dir)?;
        let mut all = Vec::new();
        walk(&dir, 0, &mut all);
        self.ignored = all.iter().filter(|f| clips::is_media(f)).map(|f| rel_name(f.strip_prefix(&dir).unwrap_or(f))).filter(|f| !seen.contains(f)).collect();
        for (name, samples) in pieces {
            let to = unique(&dir, &format!("{}.wav", safe_name(&name)));
            clips::save_wav(&to, &samples)?;
            files.push((rel_name(to.strip_prefix(&dir).unwrap_or(&to)), name));
        }
        let authors = self.text("authors").to_string();
        self.props = Props::default();
        self.props.set_text("authors", &authors);
        (self.kind, self.dir, self.sounds, self.clips) = (kind, dir, Vec::new(), Vec::new());
        for (file, name) in files {
            if kind == Kind::Sounds {
                let mut keywords = vec![name.trim().to_lowercase()];
                let own = stem(Path::new(&file)).trim().to_lowercase();
                if !keywords.contains(&own) {
                    keywords.push(own);
                }
                keywords.retain(|k| !k.is_empty());
                self.sounds.push(Trigger { file, keywords, exact: false });
            } else {
                self.clips.push(Clip { file, ..Default::default() });
            }
        }
        self.save()?;
        Ok(self)
    }

    /// Files that stay behind when the pack is shared: removed media and the captions beside them.
    fn withheld(&self) -> std::collections::HashSet<String> {
        let mut used = std::collections::HashSet::new();
        let _ = self.clone().visit_files(&mut |f| {
            used.insert(f.clone());
            Ok(())
        });
        let mut out: std::collections::HashSet<String> = self.ignored.iter().filter(|f| !used.contains(*f)).cloned().collect();
        let beside = |f: &str| Path::new(f).with_extension("").to_string_lossy().to_lowercase();
        let gone: std::collections::HashSet<String> = out.iter().map(|f| beside(f)).collect();
        let kept: std::collections::HashSet<String> = used.iter().map(|f| beside(f)).collect();
        if !gone.is_empty() {
            let mut all = Vec::new();
            walk(&self.dir, 0, &mut all);
            for f in all {
                let r = rel_name(f.strip_prefix(&self.dir).unwrap_or(&f));
                let b = beside(&r);
                if r != PACK_FILE && !clips::is_media(&f) && !used.contains(&r) && gone.contains(&b) && !kept.contains(&b) {
                    out.insert(r);
                }
            }
        }
        out
    }

    /// Copy this pack into a new folder under `root`.
    pub fn save_as_new(&self, root: &Path) -> std::io::Result<Pack> {
        let base = root.join(self.kind.folder());
        std::fs::create_dir_all(&base)?;
        let dir = claim_folder(root, self.kind, &self.name)?;
        let made = self.copy_into(&dir);
        if made.is_err() {
            let _ = std::fs::remove_dir_all(&dir);
        }
        made
    }

    fn copy_into(&self, dir: &Path) -> std::io::Result<Pack> {
        let dir = dir.to_path_buf();
        let mut out = Pack { dir: dir.clone(), ..self.clone() };
        if self.saved() {
            copy_tree(&self.dir, &dir, 0)?;
            out.save()?;
            return Ok(out);
        }
        let mut done: BTreeMap<String, String> = BTreeMap::new();
        let mut adopt = |f: &mut String| -> std::io::Result<()> {
            if f.is_empty() {
                return Ok(());
            }
            if let Some(n) = done.get(f) {
                *f = n.clone();
            } else {
                let n = out.adopt(Path::new(f))?;
                done.insert(f.clone(), n.clone());
                *f = n;
            }
            Ok(())
        };
        let mut copy = self.clone();
        copy.visit_files(&mut adopt)?;
        copy.dir = dir;
        out = copy;
        out.save()?;
        Ok(out)
    }

    fn visit_files(&mut self, f: &mut dyn FnMut(&mut String) -> std::io::Result<()>) -> std::io::Result<()> {
        fn props(p: &mut Props, slots: &[Slot], extra: &[&str], f: &mut dyn FnMut(&mut String) -> std::io::Result<()>) -> std::io::Result<()> {
            let keys = slots.iter().filter(|s| matches!(s.field, Image | Backdrop | Video | Model | Sound)).map(|s| s.key).chain(extra.iter().copied());
            for k in keys {
                let mut v = p.text(k).to_string();
                if !v.is_empty() {
                    f(&mut v)?;
                    p.set_text(k, &v);
                }
            }
            Ok(())
        }
        props(&mut self.props, self.kind.slots(), &EVENT_SOUNDS, f)?;
        for j in &mut self.judges {
            props(&mut j.props, JUDGE_SLOTS, &[], f)?;
        }
        for c in &mut self.clips {
            f(&mut c.file)?;
            f(&mut c.image)?;
        }
        for t in &mut self.sounds {
            f(&mut t.file)?;
        }
        Ok(())
    }
}

fn rel_name(p: &Path) -> String {
    p.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
}

pub fn safe_name(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_alphanumeric() || " -_".contains(c) { c } else { '_' }).take(60).collect();
    let s = s.trim().to_string();
    if s.is_empty() {
        "pack".into()
    } else if reserved(&s) {
        format!("{s}_")
    } else {
        s
    }
}

/// Names Windows keeps for devices.
fn reserved(name: &str) -> bool {
    let n = name.split('.').next().unwrap_or("").trim().to_ascii_lowercase();
    matches!(n.as_str(), "con" | "prn" | "aux" | "nul") || (n.len() == 4 && (n.starts_with("com") || n.starts_with("lpt")) && n.as_bytes()[3].is_ascii_digit())
}

/// Make a path from a shared pack usable on every system.
fn portable(path: &str) -> String {
    if path.is_empty() {
        return String::new();
    }
    let part = |c: &str| {
        let c: String = c.chars().map(|c| if c.is_control() || "<>:\"|?*".contains(c) { '_' } else { c }).collect();
        let c = c.trim_end_matches(['.', ' ']);
        if c.is_empty() {
            "_".to_string()
        } else if reserved(c) {
            format!("_{c}")
        } else {
            c.to_string()
        }
    };
    path.split('/').map(part).collect::<Vec<_>>().join("/")
}

fn unique(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let p = Path::new(name);
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (2..).map(|i| dir.join(format!("{stem} {i}{ext}"))).find(|p| !p.exists()).unwrap_or(first)
}

/// An unused folder for a new pack. Folders of deleted packs that still have saved dubs stay taken.
fn free_folder(root: &Path, kind: Kind, name: &str) -> PathBuf {
    let base = root.join(kind.folder());
    let name = safe_name(name);
    let taken = |n: &str| base.join(n).exists() || (kind == Kind::Clips && root.join("dubs").join(n).exists());
    if !taken(&name) {
        return base.join(name);
    }
    (2..).map(|i| format!("{name} {i}")).find(|n| !taken(n)).map_or_else(|| base.join(&name), |n| base.join(n))
}

/// Create a new, empty folder for a pack, even when two packs arrive at once.
fn claim_folder(root: &Path, kind: Kind, name: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(root.join(kind.folder()))?;
    loop {
        let dir = free_folder(root, kind, name);
        match std::fs::create_dir(&dir) {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            r => return r.map(|_| dir),
        }
    }
}

fn copy_tree(from: &Path, to: &Path, depth: usize) -> std::io::Result<()> {
    copy_tree_except(from, to, depth, &|_| false)
}

fn copy_tree_except(from: &Path, to: &Path, depth: usize, skip: &dyn Fn(&Path) -> bool) -> std::io::Result<()> {
    if depth > 6 {
        return Ok(());
    }
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)?.flatten() {
        let Ok(t) = e.file_type() else { continue };
        let dest = to.join(e.file_name());
        if t.is_dir() {
            copy_tree_except(&e.path(), &dest, depth + 1, skip)?;
        } else if t.is_file() && !skip(&e.path()) {
            std::fs::copy(e.path(), dest)?;
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ library

pub fn library_dir() -> PathBuf {
    let e = crate::storage::export_dir();
    e.parent().map(Path::to_path_buf).unwrap_or(e).join("game")
}

fn sorted_entries(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    v.retain(|p| !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')));
    v.sort_by_key(|p| natural_key(&p.to_string_lossy()));
    v
}

/// Sort key that puts `2` before `10`.
fn natural_key(s: &str) -> String {
    let mut out = String::new();
    let mut digits = String::new();
    for c in s.to_lowercase().chars().chain(['\0']) {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        if !digits.is_empty() {
            out.push_str(&format!("{:0>12}", digits));
            digits.clear();
        }
        out.push(c);
    }
    out
}

/// Gather audio dropped straight into a library folder into a pack folder of its own.
fn gather_loose(base: &Path) {
    let loose: Vec<PathBuf> = sorted_entries(base).into_iter().filter(|f| f.is_file() && shareable(f) && extension(f) != "json").collect();
    if !loose.iter().any(|f| clips::is_media(f)) {
        return;
    }
    let dir = base.join("My clips");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    for f in loose {
        let Some(name) = f.file_name().map(|n| n.to_string_lossy().to_string()) else { continue };
        let _ = std::fs::rename(&f, unique(&dir, &name));
    }
}

/// Unpack .zip files dropped into a library folder, keeping the original in `imported`.
fn unpack_dropped(root: &Path, base: &Path, kind: Kind) {
    for f in sorted_entries(base).into_iter().filter(|f| f.is_file() && extension(f) == "zip") {
        let Some(name) = f.file_name().map(|n| n.to_string_lossy().to_string()) else { continue };
        let keep = root.join("imported");
        if std::fs::create_dir_all(&keep).is_err() {
            return;
        }
        let moved = unique(&keep, &name);
        if std::fs::rename(&f, &moved).is_ok() && import_zip(&moved, root, kind, Some(&stem(&f))).is_err() {
            let _ = std::fs::rename(&moved, &f);
        }
    }
}

/// Every saved pack in the library.
pub fn scan(root: &Path) -> Vec<Pack> {
    let mut out = Vec::new();
    for kind in Kind::ALL {
        let base = root.join(kind.folder());
        unpack_dropped(root, &base, kind);
        if matches!(kind, Kind::Clips | Kind::Sounds) {
            gather_loose(&base);
        }
    }
    for kind in Kind::ALL {
        for dir in sorted_entries(&root.join(kind.folder())).into_iter().filter(|d| d.is_dir()) {
            out.extend(open(&dir, kind));
        }
    }
    out
}

/// Whether a pack in the library was skipped because its `pack.json` can't be read.
pub fn has_broken(root: &Path) -> bool {
    Kind::ALL.into_iter().any(|k| sorted_entries(&root.join(k.folder())).iter().any(|d| d.join(PACK_FILE).is_file() && read_pack(d).is_none()))
}

/// Fit packs offered by a viewer to the use the streamer chose.
pub fn accept_as(list: Vec<Pack>, root: &Path, kind: Kind) -> Result<Vec<Pack>, &'static str> {
    let mut out = Vec::new();
    for p in list {
        let dir = p.dir.clone();
        let fits = matches!(p.kind, Kind::Clips | Kind::Sounds);
        let got = if p.kind == kind {
            Some(p)
        } else if fits {
            let target = free_folder(root, kind, &p.name);
            let got = p.convert(root, kind).ok();
            if got.is_none() && !dir.exists() {
                let _ = std::fs::remove_dir_all(target);
            }
            got
        } else {
            None
        };
        match got {
            Some(p) => out.push(p),
            None => {
                let _ = std::fs::remove_dir_all(dir);
            }
        }
    }
    if out.is_empty() { Err(PACK_EMPTY) } else { Ok(out) }
}

/// Copy a pack folder, or a folder of packs, into the library.
pub fn import(src: &Path, root: &Path, kind: Kind) -> Result<Vec<Pack>, &'static str> {
    let mut found: Vec<(PathBuf, Kind)> = Vec::new();
    let top = sorted_entries(src);
    let whole = src.join(PACK_FILE).is_file() || top.iter().any(|f| f.is_file() && (clips::is_media(f) || is_image(f)));
    let shelf = |d: &Path| d.is_dir() && d.file_name().is_some_and(|n| Kind::ALL.iter().any(|k| n.to_string_lossy().eq_ignore_ascii_case(k.folder())));
    let library = top.iter().filter(|d| d.is_dir()).all(|d| shelf(d)) && top.iter().filter(|d| shelf(d)).count() > 1;
    let kind_of = |d: &Path| {
        let n = d.file_name()?.to_string_lossy().to_lowercase();
        Kind::ALL.into_iter().find(|k| k.aliases().contains(&n.as_str()) || (k.folder() == n && !whole && (shelves_packs(d) || (d != src && library))))
    };
    let children = |d: &Path, k: Kind, found: &mut Vec<(PathBuf, Kind)>| found.extend(sorted_entries(d).into_iter().filter(|c| c.is_dir()).map(|c| (c, k)));
    if let Some(k) = kind_of(src) {
        children(src, k, &mut found);
    } else {
        for d in sorted_entries(src).into_iter().filter(|d| d.is_dir()) {
            if let Some(k) = kind_of(&d) {
                children(&d, k, &mut found);
            }
        }
    }
    if found.is_empty() && !whole && shelves_packs(src) {
        children(src, kind, &mut found);
    }
    if found.is_empty() {
        found.push((src.to_path_buf(), guess_kind(src).unwrap_or(kind)));
    }
    let mut out = Vec::new();
    let mut broken = false;
    for (dir, k) in found {
        let Some(mut p) = open(&dir, k) else {
            broken = true;
            continue;
        };
        if p.kind == Kind::Clips && p.clips.is_empty() && p.file("video").is_none() {
            continue;
        }
        let mut used = std::collections::HashSet::new();
        let _ = p.visit_files(&mut |f| {
            if !f.is_empty() {
                used.insert(f.clone());
            }
            Ok(())
        });
        if !dir.join(PACK_FILE).is_file() && used.is_empty() && p.props.0.is_empty() && p.judges == Pack::builtin(p.kind).judges {
            continue;
        }
        let real = |d: &Path| d.canonicalize().unwrap_or_else(|_| d.to_path_buf());
        if real(root).starts_with(real(&dir)) {
            return Err(PACK_ERROR);
        }
        let dest = claim_folder(root, p.kind, &p.name).map_err(|_| PACK_ERROR)?;
        p.dir = dest.clone();
        // Only what a pack can use comes along.
        let skip = |f: &Path| !shareable(f) && !used.contains(&rel_name(f.strip_prefix(&dir).unwrap_or(f)));
        if copy_tree_except(&dir, &dest, 0, &skip).and_then(|_| p.save()).is_err() {
            let _ = std::fs::remove_dir_all(&dest);
            return Err(PACK_ERROR);
        }
        out.push(p);
    }
    if out.is_empty() {
        Err(if broken { PACK_BROKEN } else { PACK_EMPTY })
    } else {
        Ok(out)
    }
}

/// Whether a folder holds several packs of one kind.
fn shelves_packs(d: &Path) -> bool {
    !d.join(PACK_FILE).exists() && sorted_entries(d).iter().any(|c| c.join(PACK_FILE).is_file())
}

/// Copy a saved pack out to another folder for sharing.
pub fn export(p: &Pack, to: &Path) -> std::io::Result<PathBuf> {
    let dest = unique(to, &safe_name(&p.name));
    if p.saved() {
        p.save()?;
        if dest.starts_with(&p.dir) {
            return Err(std::io::Error::other("inside the pack"));
        }
        let skip = p.withheld();
        let copied = copy_tree_except(&p.dir, &dest, 0, &|f| skip.contains(&rel_name(f.strip_prefix(&p.dir).unwrap_or(f))))
            .and_then(|_| Pack { dir: dest.clone(), ignored: Vec::new(), ..p.clone() }.save());
        if copied.is_err() {
            let _ = std::fs::remove_dir_all(&dest);
        }
        copied.map(|_| dest)
    } else {
        let tmp = unique(to, ".vtp-export");
        let saved = p.save_as_new(&tmp);
        let r = saved.and_then(|s| std::fs::rename(&s.dir, &dest));
        let _ = std::fs::remove_dir_all(&tmp);
        r.map(|_| dest)
    }
}

fn stem(p: &Path) -> String {
    p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
}

fn find(files: &[PathBuf], names: &[&str], ok: fn(&Path) -> bool) -> Option<PathBuf> {
    names.iter().find_map(|n| files.iter().find(|f| ok(f) && stem(f).eq_ignore_ascii_case(n)).cloned())
}

fn guess_kind(dir: &Path) -> Option<Kind> {
    let files = sorted_entries(dir);
    let has = |n: &str, ok: fn(&Path) -> bool| find(&files, &[n], ok).is_some();
    let any = |_: &Path| true;
    if has("config_chatter", any) {
        Some(Kind::Sounds)
    } else if has("judge1", is_image) {
        Some(Kind::Judges)
    } else if has("music_studio", clips::is_media) || has("model", is_model) {
        Some(Kind::Stage)
    } else if has("player", is_image) {
        Some(Kind::Player)
    } else {
        None
    }
}

/// Read `pack.json`, and whether it names its kind.
fn read_pack(dir: &Path) -> Option<(Pack, bool)> {
    #[derive(Deserialize)]
    struct Named {
        kind: Option<serde::de::IgnoredAny>,
    }
    // Hand-written files often leave `null` where a value is missing.
    fn fill(v: &mut Value) {
        match v {
            Value::Object(m) => {
                m.retain(|_, v| !v.is_null());
                m.values_mut().for_each(fill);
            }
            Value::Array(a) => a.iter_mut().for_each(fill),
            _ => {}
        }
    }
    if std::fs::metadata(dir.join(PACK_FILE)).ok()?.len() > 16 << 20 {
        return None;
    }
    let text = std::fs::read_to_string(dir.join(PACK_FILE)).ok()?;
    let text = text.trim_start_matches('\u{feff}');
    let named = serde_json::from_str::<Named>(text).ok()?.kind.is_some();
    let p = serde_json::from_str(text).ok().or_else(|| {
        let mut v: Value = serde_json::from_str(text).ok()?;
        fill(&mut v);
        if let Some(Value::String(k)) = v.get_mut("kind") {
            *k = k.trim().to_lowercase();
        }
        serde_json::from_value(v).ok()
    })?;
    Some((p, named))
}

/// Open a pack folder, reading `pack.json` or working it out from the files inside.
pub fn open(dir: &Path, kind: Kind) -> Option<Pack> {
    let folder = dir.file_name()?.to_string_lossy().to_string();
    if dir.join(PACK_FILE).is_file() {
        let (mut p, named) = read_pack(dir)?;
        p.dir = dir.to_path_buf();
        if !named {
            // A hand-written pack.json without a kind takes the kind it was opened as.
            p.kind = kind;
        }
        p.clips.truncate(MAX_FILES);
        p.sounds.truncate(MAX_FILES);
        p.clips.retain(|c| c.file.len() < 1024);
        let tidy = |f: &mut String| {
            let fixed = f.replace('\\', "/");
            let parts: Vec<Component> = Path::new(&fixed).components().filter(|c| *c != Component::CurDir).collect();
            if parts.iter().all(|c| matches!(c, Component::Normal(_))) {
                *f = parts.iter().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
            }
        };
        let _ = p.visit_files(&mut |f| {
            tidy(f);
            Ok(())
        });
        p.ignored.iter_mut().for_each(tidy);
        if p.name.trim().is_empty() {
            p.name = folder;
        }
        p.judges.truncate(MAX_JUDGES);
        if p.kind == Kind::Judges && p.judges.is_empty() {
            p.judges = Pack::builtin(Kind::Judges).judges;
        }
        if p.kind == Kind::Clips {
            // Pick up audio dropped into the folder since the pack was saved.
            let mut files = Vec::new();
            walk(dir, 0, &mut files);
            let known: std::collections::HashSet<String> =
                p.clips.iter().map(|c| c.file.clone()).chain(p.ignored.iter().cloned()).chain(["video", "backing"].map(|k| p.text(k).to_string())).collect();
            let fresh = files.iter().filter(|f| clips::is_media(f) && !stem(f).starts_with('_')).any(|f| !known.contains(&rel_name(f.strip_prefix(dir).unwrap_or(f))));
            if fresh {
                p.clips.extend(discover(dir, Kind::Clips).clips.into_iter().filter(|c| !known.contains(&c.file)));
            }
        }
        if p.kind == Kind::Sounds {
            let mut files = Vec::new();
            walk(dir, 0, &mut files);
            let known: std::collections::HashSet<String> = p.ignored.iter().cloned().chain(p.sounds.iter().map(|s| s.file.clone())).collect();
            for f in files.iter().filter(|f| clips::is_media(f)) {
                let r = rel_name(f.strip_prefix(dir).unwrap_or(f));
                if !known.contains(&r) {
                    p.sounds.push(Trigger { file: r, keywords: vec![stem(f).to_lowercase()], exact: false });
                }
            }
        }
        let mut left = 5000usize;
        for c in &mut p.clips {
            c.times.retain(|t| t.is_finite() && *t >= 0.0);
            c.times.truncate(MAX_TIMES.min(left));
            left -= c.times.len();
            c.tags.truncate(50);
            if !(c.start.is_finite() && c.end.is_finite()) || c.start < 0.0 {
                (c.start, c.end) = (0.0, 0.0);
            }
        }
        return Some(p);
    }
    let mut p = discover(dir, kind);
    p.name = if p.name.is_empty() { folder } else { p.name };
    Some(p)
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    walk_within(dir, depth, (4, 5000), out)
}

fn walk_within(dir: &Path, depth: usize, (deepest, most): (usize, usize), out: &mut Vec<PathBuf>) {
    for f in sorted_entries(dir) {
        if out.len() > most {
            return;
        }
        if f.is_dir() {
            if depth < deepest {
                walk_within(&f, depth + 1, (deepest, most), out);
            }
        } else {
            out.push(f);
        }
    }
}

/// Parse the INI-like metadata some packs ship with.
pub fn parse_ini(text: &str) -> Vec<(String, String, Value)> {
    let mut out = Vec::new();
    let mut section = String::new();
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    while let Some(line) = lines.next() {
        let line = line.trim();
        if out.len() >= 5000 {
            break;
        }
        if line.starts_with('[') && line.ends_with(']') && !line.contains('=') {
            section = line[1..line.len() - 1].chars().take(100).collect();
            continue;
        }
        let Some((k, v)) = line.split_once('=').filter(|(k, _)| !k.trim().is_empty()) else { continue };
        let mut v = v.trim().to_string();
        let open_quote = |v: &str| v.starts_with('"') && (v.len() == 1 || !v.ends_with('"') || v.ends_with("\\\""));
        let open_list = |v: &str| v.starts_with('[') && !v.ends_with(']');
        let mut more = 0;
        while (open_quote(&v) || open_list(&v)) && more < 200 {
            let Some(next) = lines.next() else { break };
            v.push('\n');
            v.push_str(next.trim_end());
            more += 1;
        }
        let value = serde_json::from_str::<Value>(&v.replace('\n', if v.starts_with('"') { "\\n" } else { " " }))
            .unwrap_or_else(|_| Value::from(v.trim_matches('"').to_string()));
        out.push((section.clone(), k.trim().trim_matches('"').to_string(), value));
    }
    out
}

fn strings(v: &Value) -> Vec<String> {
    match v {
        Value::Array(a) => a.iter().filter_map(|x| x.as_str().map(str::to_string)).filter(|s| !s.is_empty()).collect(),
        Value::String(s) => split_list(s),
        _ => Vec::new(),
    }
}

fn read_small(p: &Path) -> Option<String> {
    let b = (std::fs::metadata(p).ok()?.len() < 1 << 20).then(|| std::fs::read(p).ok()).flatten()?;
    if let [0xFF, 0xFE, rest @ ..] | [0xFE, 0xFF, rest @ ..] = b.as_slice() {
        let wide = rest.chunks_exact(2).map(|w| if b[0] == 0xFF { u16::from_le_bytes([w[0], w[1]]) } else { u16::from_be_bytes([w[0], w[1]]) });
        return Some(char::decode_utf16(wide).map(|c| c.unwrap_or('\u{fffd}')).collect());
    }
    if b.contains(&0) {
        return None;
    }
    // Older caption files are often in a Western single-byte encoding.
    Some(String::from_utf8(b).unwrap_or_else(|e| e.into_bytes().into_iter().map(char::from).collect()))
}

fn discover(dir: &Path, kind: Kind) -> Pack {
    let mut p = Pack { kind, dir: dir.to_path_buf(), ..Default::default() };
    let mut files = Vec::new();
    walk(dir, 0, &mut files);
    let rel = |f: &Path| rel_name(f.strip_prefix(dir).unwrap_or(f));
    let set = |p: &mut Pack, key: &str, names: &[&str], ok: fn(&Path) -> bool| {
        if let Some(f) = find(&files, names, ok) {
            p.props.set_text(key, &rel(&f));
        }
    };
    let media: fn(&Path) -> bool = clips::is_media;
    let backdrop: fn(&Path) -> bool = |f| is_image(f) || clips::is_video(f);

    // Shared metadata from other pack formats.
    let mut meta: Vec<(String, Value)> = Vec::new();
    let mut budget = 8usize << 20;
    let mut read = |f: &Path| {
        let t = if budget > 0 { read_small(f)? } else { return None };
        budget = budget.saturating_sub(t.len());
        Some(t)
    };
    for f in &files {
        let n = stem(f).to_lowercase();
        if !(n.starts_with("_pack") || n.starts_with("config") || n.contains("config") || n == "dialog" || n == "dialogue") || kind == Kind::Sounds {
            continue;
        }
        if meta.len() > 5000 {
            break;
        }
        let Some(text) = read(f) else { continue };
        if let Ok(v @ Value::Object(_)) = serde_json::from_str::<Value>(&text) {
            flatten(&v, &mut meta);
        } else {
            meta.extend(parse_ini(&text).into_iter().map(|(_, k, v)| (k, v)));
        }
    }
    let get = |keys: &[&str]| keys.iter().find_map(|k| meta.iter().find(|(m, _)| m.eq_ignore_ascii_case(k)).map(|(_, v)| v.clone()));
    let get_s = |keys: &[&str]| get(keys).map(|v| if let Value::String(s) = v { s } else { strings(&v).join(", ") }).unwrap_or_default();
    p.name = get_s(&["title", "name", "pack_name", "player_name", "host_name"]);

    match kind {
        Kind::Clips => {
            set(&mut p, "icon", &["_icon", "icon"], is_image);
            set(&mut p, "filler", &["_pack_filler_image", "filler"], is_image);
            set(&mut p, "video", &["dub_video"], clips::is_video);
            set(&mut p, "backing", &["_backing_track"], media);
            let icon = get_s(&["icon"]);
            if p.path(&icon).is_some_and(|f| f.is_file()) {
                p.props.set_text("icon", &icon);
            }
            p.props.set_text("subtitle", &get_s(&["subtitle"]));
            p.props.set_text("authors", &get_s(&["authors", "author"]));
            p.props.set_text("description", &get_s(&["readme", "description"]));
            let scene = !p.text("video").is_empty();
            let mut beside: std::collections::HashMap<(Option<&Path>, String), Vec<&PathBuf>> = Default::default();
            for f in files.iter().filter(|f| !clips::is_media(f)) {
                beside.entry((f.parent(), stem(f).to_ascii_lowercase())).or_default().push(f);
            }
            for f in files.iter().filter(|f| clips::is_media(f)) {
                let name = stem(f);
                if name.starts_with('_') || name.eq_ignore_ascii_case("dub_video") {
                    continue;
                }
                let mut c = Clip { file: rel(f), ..Default::default() };
                let near = beside.get(&(f.parent(), name.to_ascii_lowercase())).map(Vec::as_slice).unwrap_or_default();
                if let Some(img) = near.iter().find(|o| is_image(o)) {
                    c.image = rel(img);
                }
                if let Some((o, text)) = near.iter().find(|o| matches!(extension(o).as_str(), "txt" | "ini" | "cfg")).and_then(|o| Some((o, read(o)?))) {
                    let mut ini = parse_ini(&text);
                    // A plain caption may contain an equals sign.
                    if extension(o) == "txt" && !ini.iter().any(|(_, k, _)| k.contains("dub") || matches!(k.as_str(), "caption" | "image" | "tags")) {
                        ini.clear();
                    }
                    if ini.is_empty() {
                        c.caption = text.trim().chars().take(500).collect();
                    }
                    for (_, k, v) in ini {
                        match k.as_str() {
                            "caption" => c.caption = v.as_str().unwrap_or("").chars().take(2000).collect(),
                            "image" => {
                                let img = v.as_str().unwrap_or("");
                                let near = rel(&f.parent().unwrap_or(dir).join(img));
                                let hit = [near, img.to_string()].into_iter().find(|i| !img.is_empty() && p.path(i).is_some_and(|x| x.is_file()));
                                if let Some(i) = hit {
                                    c.image = i;
                                }
                            }
                            "tags" => c.tags = strings(&v).into_iter().take(50).collect(),
                            "dub_timestamps" => {
                                c.times = v.as_array().map(|a| a.iter().filter_map(Value::as_f64).filter(|t| *t >= 0.0).take(MAX_TIMES).collect()).unwrap_or_default()
                            }
                            "dub_characters" => c.character = strings(&v).into_iter().next().unwrap_or_default(),
                            k if k.contains("dub_only") => c.dub_only = v.as_bool().unwrap_or(false),
                            _ => {}
                        }
                    }
                }
                if scene && c.times.is_empty() {
                    c.times.extend(time_in_name(&name));
                }
                p.clips.push(c);
            }
        }
        Kind::Player => {
            if let Some(f) = find(&files, &["player", "image"], is_image).or_else(|| files.iter().find(|f| is_image(f)).cloned()) {
                p.props.set_text("image", &rel(&f));
            }
            p.props.set_text("intro", &get_s(&["introduction", "intro", "description"]));
            let colors: Vec<[u8; 3]> = meta.iter().filter(|(k, _)| k.contains("color")).filter_map(|(_, v)| any_color(v)).collect();
            for (k, c) in ["color", "color2"].iter().zip(colors) {
                p.props.set_color(k, c);
            }
        }
        Kind::Judges => {
            set(&mut p, "success", &["success"], is_image);
            set(&mut p, "perfect", &["absolute_image"], is_image);
            if let Some(b) = get(&["play_voices_with_blips"]).and_then(|v| v.as_bool()) {
                p.props.set_flag("blips", b);
            }
            let names = get(&["names", "judge_names"]).map(|v| strings(&v)).unwrap_or_default();
            p.judges = Pack::builtin(Kind::Judges).judges;
            for (i, j) in p.judges.iter_mut().enumerate() {
                let n = i + 1;
                if let Some(name) = names.get(i).cloned().or_else(|| Some(get_s(&[&format!("judge{n}_name"), &format!("judge{n}"), &format!("name{n}")])).filter(|s| !s.is_empty())) {
                    j.name = name;
                }
                for (k, f) in [
                    ("image", find(&files, &[&format!("judge{n}")], is_image)),
                    ("success", find(&files, &[&format!("judge{n}_success")], is_image)),
                    ("voice", find(&files, &[&format!("judge{n}_voice")], media)),
                    ("blip", find(&files, &[&format!("scoreblip{n}")], media)),
                ] {
                    if let Some(f) = f {
                        j.props.set_text(k, &rel(&f));
                    }
                }
            }
        }
        Kind::Host => {
            if let Some(f) = find(&files, &["host", "image"], is_image).or_else(|| files.iter().find(|f| is_image(f)).cloned()) {
                p.props.set_text("image", &rel(&f));
            }
            for (k, _) in EVENTS {
                let alias = match k {
                    "intro" => "introduction",
                    "win" => "winner",
                    "lose" => "loser",
                    o => o,
                };
                let v = get(&[k, alias]).map(|v| match v {
                    Value::Array(a) => a.first().and_then(Value::as_str).unwrap_or("").to_string(),
                    v => v.as_str().unwrap_or("").to_string(),
                });
                p.props.set_text(k, &v.unwrap_or_default());
            }
        }
        Kind::Stage => {
            set(&mut p, "model", &["model"], is_model);
            set(&mut p, "backdrop", &["background", "backdrop"], backdrop);
            set(&mut p, "screen", &["screen"], backdrop);
            set(&mut p, "perfect", &["absolute_image"], is_image);
            set(&mut p, "music", &["music_studio", "music"], media);
            if let Some(b) = get(&["use_builtin_light"]).and_then(|v| v.as_bool()) {
                p.props.set_flag("lighting", b);
            }
            if let Some(t) = get(&["music_studio_loop_start"]).and_then(|v| v.as_f64()) {
                // WAV loop points are given in samples.
                let wav = extension(Path::new(p.text("music"))) == "wav";
                p.props.set_num("loop_start", if wav { t / 44100.0 } else { t });
            }
        }
        Kind::Menu => {
            set(&mut p, "backdrop", &["video", "background", "backdrop"], backdrop);
            set(&mut p, "logo", &["logo", "title"], is_image);
            set(&mut p, "overlay", &["overlay"], is_image);
            set(&mut p, "music", &["music", "music_menu", "video"], media);
        }
        Kind::Sounds => {
            let cfg = find(&files, &["config_chatter"], |f| matches!(extension(f).as_str(), "ini" | "cfg" | "txt")).and_then(|f| read_small(&f));
            let mut listed = std::collections::HashSet::new();
            for (section, k, v) in cfg.map(|t| parse_ini(&t)).unwrap_or_default() {
                if !listed.contains(&k) && p.path(&k).is_some_and(|f| f.is_file()) {
                    listed.insert(k.clone());
                    p.sounds.push(Trigger { file: k, keywords: strings(&v), exact: section.contains("exact") });
                }
            }
            if p.sounds.is_empty() {
                p.sounds = files.iter().filter(|f| clips::is_media(f)).map(|f| Trigger { file: rel(f), keywords: vec![stem(f).to_lowercase()], exact: false }).collect();
            } else {
                // Sounds the config leaves out stay out.
                p.ignored = files.iter().filter(|f| clips::is_media(f)).map(|f| rel(f)).filter(|f| !listed.contains(f)).collect();
            }
        }
    }
    if matches!(kind, Kind::Player | Kind::Host) {
        for (i, (k, _)) in EVENTS.iter().enumerate() {
            let named = get(&[k, &format!("{k}_audio"), &format!("audio_{k}")]).and_then(|v| v.as_str().map(str::to_string));
            let f = named.filter(|n| clips::is_media(Path::new(n))).and_then(|n| p.path(&n)).filter(|f| f.is_file()).or_else(|| find(&files, &[k], media));
            if let Some(f) = f {
                p.props.set_text(EVENT_SOUNDS[i], &rel(&f));
            }
        }
    }
    p
}

fn flatten(v: &Value, out: &mut Vec<(String, Value)>) {
    if let Value::Object(m) = v {
        for (k, v) in m {
            if v.is_object() {
                flatten(v, out);
            } else {
                out.push((k.clone(), v.clone()));
            }
        }
    }
}

fn any_color(v: &Value) -> Option<[u8; 3]> {
    let s = v.as_str()?;
    if let Some(inner) = s.strip_prefix("Color(") {
        let c: Vec<f64> = inner.trim_end_matches(')').split(',').filter_map(|x| x.trim().parse().ok()).collect();
        return (c.len() >= 3).then(|| [0, 1, 2].map(|i| (c[i].clamp(0.0, 1.0) * 255.0) as u8));
    }
    parse_hex(s)
}

// ------------------------------------------------------------------ sharing

pub const DOWNLOAD_ERROR: &str = "That pack could not be downloaded. Use a direct https link to a .zip file.";
pub const ZIP_ERROR: &str = "That .zip file could not be opened as a pack.";
const MAX_DOWNLOAD: u64 = 1 << 30;
const MAX_UNPACKED: u64 = 2 << 30;

fn shareable(p: &Path) -> bool {
    clips::is_media(p) || is_image(p) || is_model(p) || matches!(extension(p).as_str(), "json" | "txt" | "ini" | "cfg" | "bin" | "md")
}

struct Scratch(PathBuf);
impl Scratch {
    fn new(root: &Path) -> std::io::Result<Self> {
        std::fs::create_dir_all(root)?;
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let d = root.join(format!(".tmp-{n}-{}", NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        std::fs::create_dir_all(&d)?;
        Ok(Self(d))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Pack everything into one .zip file that can be shared.
pub fn export_zip(p: &Pack, root: &Path, dest: &Path) -> std::io::Result<()> {
    let tmp = Scratch::new(root)?;
    let dir = if p.saved() {
        p.save()?;
        p.dir.clone()
    } else {
        p.save_as_new(&tmp.0)?.dir
    };
    if dest.starts_with(&dir) {
        return Err(std::io::Error::other("inside the pack"));
    }
    let mut files = Vec::new();
    walk_within(&dir, 0, (6, MAX_FILES), &mut files);
    if files.len() > MAX_FILES - 1 {
        return Err(std::io::Error::other("too many files"));
    }
    let mut z = zip::ZipWriter::new(std::fs::File::create(dest)?);
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let top = safe_name(&p.name);
    let skip = if p.saved() { p.withheld() } else { Default::default() };
    for f in files.iter().filter(|f| shareable(f) && !f.is_symlink()) {
        let rel = rel_name(f.strip_prefix(&dir).unwrap_or(f));
        if skip.contains(&rel) {
            continue;
        }
        z.start_file(format!("{top}/{rel}"), opts)?;
        if rel == PACK_FILE && !p.ignored.is_empty() {
            std::io::Write::write_all(&mut z, serde_json::to_string_pretty(&Pack { ignored: Vec::new(), ..p.clone() })?.as_bytes())?;
            continue;
        }
        std::io::copy(&mut std::fs::File::open(f)?, &mut z)?;
    }
    z.finish()?;
    Ok(())
}

/// Unpack a shared pack. Only media and settings files are extracted.
pub fn import_zip(file: &Path, root: &Path, kind: Kind, name: Option<&str>) -> Result<Vec<Pack>, &'static str> {
    use std::io::Read;
    let mut z = zip::ZipArchive::new(std::fs::File::open(file).map_err(|_| ZIP_ERROR)?).map_err(|_| ZIP_ERROR)?;
    let tmp = Scratch::new(root).map_err(|_| PACK_ERROR)?;
    let top = tmp.0.join(safe_name(name.unwrap_or(&stem(file))));
    let mut left = MAX_UNPACKED;
    for i in 0..z.len().min(MAX_FILES * 2) {
        let mut e = z.by_index(i).map_err(|_| ZIP_ERROR)?;
        let Some(rel) = e.enclosed_name() else { continue };
        if e.is_dir() || e.is_symlink() || !shareable(&rel) || rel.starts_with("__MACOSX") || !rel.components().all(|c| matches!(c, Component::Normal(_))) {
            continue;
        }
        let dest = top.join(portable(&rel_name(&rel)));
        if let Some(d) = dest.parent() {
            std::fs::create_dir_all(d).map_err(|_| PACK_ERROR)?;
        }
        let mut out = std::fs::File::create(&dest).map_err(|_| PACK_ERROR)?;
        let n = std::io::copy(&mut (&mut e).take(left + 1), &mut out).map_err(|_| ZIP_ERROR)?;
        left = left.checked_sub(n).ok_or(ZIP_ERROR)?;
    }
    let mut written = Vec::new();
    walk_within(&top, 0, (6, MAX_FILES * 2), &mut written);
    for f in written.iter().filter(|f| f.file_name().is_some_and(|n| n == PACK_FILE)) {
        let Some((mut p, named)) = f.parent().and_then(read_pack) else { continue };
        let before = p.clone();
        let _ = p.visit_files(&mut |f| {
            *f = portable(&f.replace('\\', "/").split('/').filter(|c| !c.is_empty() && *c != ".").collect::<Vec<_>>().join("/"));
            Ok(())
        });
        if p != before {
            let mut v = serde_json::to_value(&p).map_err(|_| PACK_ERROR)?;
            if let (false, Some(m)) = (named, v.as_object_mut()) {
                m.remove("kind");
            }
            std::fs::write(f, v.to_string()).map_err(|_| PACK_ERROR)?;
        }
    }
    let mut dir = top;
    // Step into a single wrapping folder, past any notes left beside it.
    loop {
        let (folders, files): (Vec<PathBuf>, Vec<PathBuf>) = sorted_entries(&dir).into_iter().partition(|e| e.is_dir());
        let [only] = folders.as_slice() else { break };
        let n = only.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        let notes = files.iter().all(|f| matches!(extension(f).as_str(), "txt" | "md") && !stem(f).to_lowercase().contains("config") && !stem(f).starts_with('_'));
        if !notes || Kind::ALL.iter().any(|k| k.aliases().contains(&n.as_str())) || (Kind::ALL.iter().any(|k| k.folder() == n) && shelves_packs(only)) {
            break;
        }
        dir = only.clone();
    }
    if !dir.is_dir() {
        return Err(PACK_EMPTY);
    }
    import(&dir, root, kind)
}

/// The host of an https link, if the link is safe to fetch.
pub fn link_host(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://")?;
    if url.len() > 2000 || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let host = rest.split(['/', '?', '#']).next()?.to_ascii_lowercase();
    let tld = host.rsplit('.').next().unwrap_or("");
    let ok = host.contains('.')
        && host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        && tld.len() >= 2
        && tld.bytes().all(|b| b.is_ascii_alphabetic())
        && !matches!(tld, "local" | "localhost" | "internal" | "lan" | "home" | "arpa");
    ok.then_some(host)
}

/// Turn common share links into direct downloads.
pub fn direct_link(url: &str) -> String {
    let url = url.trim();
    match link_host(url).as_deref() {
        Some("drive.google.com") => {
            let id = url.split("/d/").nth(1).and_then(|r| r.split(['/', '?']).next());
            match id {
                Some(id) => format!("https://drive.usercontent.google.com/download?id={id}&export=download&confirm=t"),
                None => url.into(),
            }
        }
        Some("www.dropbox.com" | "dropbox.com") if url.contains("dl=0") => url.replace("dl=0", "dl=1"),
        Some("www.dropbox.com" | "dropbox.com") if !url.contains("dl=1") && !url.contains("raw=1") => format!("{url}{}dl=1", if url.contains('?') { '&' } else { '?' }),
        Some("github.com") if url.contains("/blob/") => url.replacen("github.com", "raw.githubusercontent.com", 1).replacen("/blob/", "/", 1),
        _ => url.into(),
    }
}

/// Whether an address is out on the internet.
pub fn is_public(ip: std::net::IpAddr) -> bool {
    use std::net::IpAddr;
    match ip {
        IpAddr::V4(a) => {
            let [x, y, ..] = a.octets();
            !(a.is_private() || a.is_loopback() || a.is_link_local() || a.is_broadcast() || a.is_documentation() || x == 0 || x >= 224 || (x == 100 && y & 0xC0 == 64))
        }
        IpAddr::V6(a) => {
            if let Some(v4) = a.to_ipv4_mapped() {
                return is_public(IpAddr::V4(v4));
            }
            let s = a.segments()[0];
            !(a.is_loopback() || a.is_unspecified() || a.is_multicast() || s & 0xFE00 == 0xFC00 || s & 0xFFC0 == 0xFE80)
        }
    }
}

/// Fetch one link, returning where it redirects to, if anywhere.
fn fetch(url: &str, file: &Path, seconds: u64) -> Result<Option<String>, &'static str> {
    use std::net::ToSocketAddrs;
    let host = link_host(url).ok_or(DOWNLOAD_ERROR)?;
    let found: Vec<std::net::IpAddr> = (host.as_str(), 443).to_socket_addrs().map_err(|_| DOWNLOAD_ERROR)?.map(|a| a.ip()).collect();
    if found.is_empty() || !found.iter().all(|&a| is_public(a)) {
        return Err(DOWNLOAD_ERROR);
    }
    let list: Vec<String> = found.iter().take(8).map(|a| if a.is_ipv6() { format!("[{a}]") } else { a.to_string() }).collect();
    let mut child = clips::quiet(std::process::Command::new("curl").args([
        "-q", "-fsS", "--globoff", "--proto", "=https", "--connect-timeout", "15", "--max-time", &seconds.to_string(),
        "--resolve", &format!("{host}:443:{}", list.join(",")), "-w", "%{redirect_url}",
        "--max-filesize", &MAX_DOWNLOAD.to_string(), "-o",
    ]))
    .arg(file)
    .arg("--")
    .arg(url)
    .stdout(std::process::Stdio::piped())
    .spawn()
    .map_err(|_| DOWNLOAD_ERROR)?;
    let ok = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s.success(),
            Ok(None) if std::fs::metadata(file).map_or(0, |m| m.len()) <= MAX_DOWNLOAD => std::thread::sleep(std::time::Duration::from_millis(100)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
        }
    };
    if !ok {
        return Err(DOWNLOAD_ERROR);
    }
    let mut next = String::new();
    if let Some(mut out) = child.stdout.take() {
        let _ = std::io::Read::read_to_string(&mut out, &mut next);
    }
    Ok(Some(next.trim().to_string()).filter(|n| !n.is_empty()))
}

/// Download a pack from an https link and import it.
pub fn download(url: &str, root: &Path, kind: Kind) -> Result<Vec<Pack>, &'static str> {
    let url = direct_link(url);
    link_host(&url).ok_or(DOWNLOAD_ERROR)?;
    let tmp = Scratch::new(root).map_err(|_| PACK_ERROR)?;
    let file = tmp.0.join("download");
    let began = std::time::Instant::now();
    let mut at = url.clone();
    let mut hops = 0;
    while let Some(next) = fetch(&at, &file, 600u64.saturating_sub(began.elapsed().as_secs()).max(1))? {
        hops += 1;
        if hops > 5 {
            return Err(DOWNLOAD_ERROR);
        }
        let _ = std::fs::remove_file(&file);
        at = next;
    }
    let last = url.split(['?', '#']).next().unwrap_or("").rsplit('/').next().unwrap_or("").replace("%20", " ");
    let name = safe_name(&stem(Path::new(&last)));
    let name = if name == "pack" || name == "download" { "Downloaded pack".to_string() } else { name };
    let last = Path::new(&last);
    let ext = if clips::is_media(last) { Some(extension(last)) } else { sniff(&file).map(String::from) };
    if let Some(ext) = ext {
        // A single clip becomes a pack of its own.
        let kind = if kind == Kind::Sounds { kind } else { Kind::Clips };
        let dir = claim_folder(root, kind, &name).map_err(|_| PACK_ERROR)?;
        let inside = format!("{}.{ext}", name.trim_start_matches(['_', ' ']));
        let inside = if inside.starts_with('.') { format!("clip{inside}") } else { inside };
        let mut p = Pack { kind, name, dir: dir.clone(), ..Default::default() };
        if kind == Kind::Sounds {
            p.sounds.push(Trigger { file: inside.clone(), keywords: vec![stem(Path::new(&inside)).to_lowercase()], exact: false });
        } else {
            p.clips.push(Clip { file: inside.clone(), ..Default::default() });
        }
        if std::fs::rename(&file, dir.join(&inside)).and_then(|_| p.save()).is_err() {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(PACK_ERROR);
        }
        return Ok(vec![p]);
    }
    import_zip(&file, root, kind, Some(&name))
}

/// Recognize audio from links that carry no file extension.
pub fn sniff(file: &Path) -> Option<&'static str> {
    use std::io::Read;
    let mut h = [0u8; 12];
    std::fs::File::open(file).ok()?.read_exact(&mut h).ok()?;
    match (&h[..4], &h[8..12]) {
        (b"RIFF", b"WAVE") => Some("wav"),
        (b"OggS", _) => Some("ogg"),
        (b"fLaC", _) => Some("flac"),
        _ if &h[4..8] == b"ftyp" => Some(if &h[8..11] == b"M4A" { "m4a" } else { "mp4" }),
        _ if &h[..3] == b"ID3" || (h[0] == 0xFF && h[1] & 0xE6 == 0xE2) => Some("mp3"),
        _ => None,
    }
}

/// Show a folder in the system file manager.
pub fn reveal(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    let tool = if cfg!(windows) { "explorer" } else { "xdg-open" };
    if let Ok(mut c) = clips::quiet(std::process::Command::new(tool).arg(dir)).stdout(std::process::Stdio::null()).spawn() {
        std::thread::spawn(move || c.wait());
    }
}
