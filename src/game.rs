//! The clip game: free practice, a game show for up to four players, and dubbing.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

use crate::audio::{AudioDevice, AudioEngine, CaptureSource, Health};
use crate::chat::{self, Ballot, Chat};
use crate::clips::{self, Features, Judging, Score, Source, CLIP_RATE};
use crate::i18n::{tr, trf};
use crate::packs::{self, Clip, Kind, Pack, EVENT_SOUNDS, MAX_JUDGES, MAX_PLAYERS};
use crate::playback::{Mixer, Sound};

pub const MAIN: u8 = 0;
pub const EFFECTS: u8 = 1;
pub const MUSIC: u8 = 2;
/// Longest scene that can be dubbed.
pub const MAX_SCENE_SECONDS: f64 = 600.0;
pub const NO_CLIPS: &str = "No clips match these settings.";
pub const NO_LINES: &str = "This pack has no lines with scene times yet.";
pub const CHAT_FALLBACK: &str = "Twitch chat isn't connected, so the judges voted instead.";

pub fn sound(v: Vec<f32>) -> Sound {
    Arc::new(Zeroizing::new(v))
}
fn secs(v: &[f32]) -> f64 {
    v.len() as f64 / CLIP_RATE as f64
}

// ------------------------------------------------------------------ options

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Order {
    #[default]
    Random,
    InOrder,
    Balanced,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Voting {
    #[default]
    Judges,
    ChatPass,
    ChatScore,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub rounds: u32,
    pub players: u32,
    pub order: Order,
    /// Chance in percent of preferring a clip not heard yet.
    pub fresh_bias: f64,
    pub max_length: f64,
    pub countdown: f64,
    pub extra_time: f64,
    pub retakes: bool,
    pub autoplay: bool,
    pub replay_take: bool,
    pub show_guide: bool,
    pub show_captions: bool,
    pub folder_tags: bool,
    pub auto_save: bool,
    pub judging: Judging,
    /// Average votes per round needed to win alone.
    pub goal: f64,
    pub clip_volume: f64,
    pub take_volume: f64,
    pub effect_volume: f64,
    pub music_volume: f64,
    pub backing_volume: f64,
    pub dub_order: Order,
    pub dub_guide: bool,
    pub dub_monitor: bool,
    pub mic_delay: f64,
    pub voting: Voting,
    pub channel: String,
    pub pass_words: String,
    pub fail_words: String,
    pub vote_seconds: f64,
    pub vote_limit: u32,
    pub vote_idle: f64,
    /// Let viewers offer packs with `!pack <link>`.
    pub submissions: bool,
    /// Let chat choose the next clip with `!pick <n>`.
    pub chat_picks: bool,
    pub pick_seconds: f64,
    pub reduce_motion: bool,
    /// Chosen pack folder per kind, and per player seat.
    pub chosen: BTreeMap<Kind, String>,
    pub seats: [String; MAX_PLAYERS],
}

impl Default for Options {
    fn default() -> Self {
        Self {
            rounds: 5,
            players: 1,
            order: Order::Random,
            fresh_bias: 100.0,
            max_length: clips::MAX_CLIP_SECONDS,
            countdown: 1.5,
            extra_time: 1.5,
            retakes: false,
            autoplay: true,
            replay_take: true,
            show_guide: true,
            show_captions: true,
            folder_tags: true,
            auto_save: false,
            judging: Judging::default(),
            goal: 3.0,
            clip_volume: 90.0,
            take_volume: 90.0,
            effect_volume: 60.0,
            music_volume: 30.0,
            backing_volume: 70.0,
            dub_order: Order::InOrder,
            dub_guide: true,
            dub_monitor: false,
            mic_delay: 0.1,
            voting: Voting::Judges,
            channel: String::new(),
            pass_words: "yes, 1, good".into(),
            fail_words: "no, 0, bad".into(),
            vote_seconds: 35.0,
            vote_limit: 0,
            vote_idle: 0.0,
            submissions: false,
            chat_picks: false,
            pick_seconds: 20.0,
            reduce_motion: false,
            chosen: BTreeMap::new(),
            seats: Default::default(),
        }
    }
}

fn gain(v: f64) -> f32 {
    (v.clamp(0.0, 100.0) / 100.0) as f32
}

// ------------------------------------------------------------------ selection

pub struct Rng(u64);
impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed | 1)
    }
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    pub fn chance(&mut self, pct: f64) -> bool {
        ((self.next() % 10000) as f64) < pct * 100.0
    }
    pub fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            v.swap(i, self.below(i + 1));
        }
    }
}

/// A clip in the library: pack index and clip index.
pub type ClipRef = (usize, usize);

/// Choose `n` clips. `Balanced` gives every pack the same chance.
pub fn pick(pool: &[ClipRef], n: usize, order: Order, bias: f64, seen: &HashSet<ClipRef>, rng: &mut Rng) -> Vec<ClipRef> {
    if pool.is_empty() {
        return Vec::new();
    }
    if order == Order::InOrder {
        return pool.iter().copied().cycle().take(n).collect();
    }
    let mut out = Vec::new();
    let mut used: HashSet<ClipRef> = HashSet::new();
    for _ in 0..n {
        if used.len() == pool.len() {
            used.clear();
        }
        let mut left: Vec<ClipRef> = pool.iter().copied().filter(|c| !used.contains(c)).collect();
        if order == Order::Balanced {
            let mut packs: Vec<usize> = left.iter().map(|c| c.0).collect();
            packs.dedup();
            let p = packs[rng.below(packs.len())];
            left.retain(|c| c.0 == p);
        }
        let fresh: Vec<ClipRef> = left.iter().copied().filter(|c| !seen.contains(c)).collect();
        if !fresh.is_empty() && rng.chance(bias) {
            left = fresh;
        }
        let c = left[rng.below(left.len())];
        used.insert(c);
        out.push(c);
    }
    out
}

/// Which judges approve. Each judge needs a different score, spread around the middle.
pub fn judge_votes(score: u32, strictness: &[f32], rng: &mut Rng) -> Vec<bool> {
    let n = strictness.len();
    let mut rank: Vec<usize> = (0..n).collect();
    rank.sort_by(|&a, &b| strictness[a].total_cmp(&strictness[b]));
    let mut votes = vec![false; n];
    for (r, &i) in rank.iter().enumerate() {
        let base = 20.0 + 65.0 * (r as f32 + 0.5) / n as f32;
        let wobble = (rng.below(9) as f32) - 4.0;
        let need = base + strictness[i].clamp(-1.0, 1.0) * 15.0 + wobble;
        votes[i] = score as f32 >= need || score >= 97;
    }
    votes
}

/// Votes scaled to the usual 0–5, with 6 for a near-perfect match.
pub fn rating(votes: &[bool], score: u32) -> usize {
    let yes = votes.iter().filter(|v| **v).count();
    if votes.is_empty() {
        return clips::stars(score) as usize;
    }
    if yes == votes.len() && score >= 97 {
        return 6;
    }
    (yes as f32 * 5.0 / votes.len() as f32).round() as usize
}

// ------------------------------------------------------------------ background work

pub struct Loaded {
    pub clip: ClipRef,
    pub audio: Sound,
    pub features: Arc<Features>,
    pub wave: Vec<f32>,
    /// Start of the clip within its file.
    pub start: f64,
    pub video: Option<PathBuf>,
}

pub struct Take {
    pub audio: Sound,
    pub features: Features,
    pub score: Score,
}

/// Decode and analyse one clip.
pub fn load_clip(path: &Path, c: &Clip, id: ClipRef, max: f64) -> Result<Loaded, &'static str> {
    let max = max.clamp(1.0, clips::MAX_CLIP_SECONDS);
    let (src, range) = if c.trimmed() {
        let len = (c.end - c.start).clamp(clips::MIN_CLIP_SECONDS, max);
        let src = clips::load_span(path, c.start, len)?;
        let len = src.seconds();
        (src, (0.0, len))
    } else {
        let src = clips::load(path, 0.0)?;
        let len = src.seconds();
        let r = if len <= max.min(12.0) || (len <= max && !clips::is_video(path)) { (0.0, len) } else { clips::auto_range(&src.samples) };
        (src, (r.0, r.1.min(r.0 + max)))
    };
    let mut x = clips::slice(&src.samples, range).to_vec();
    let f = clips::analyze(&x, -65.0).ok_or(clips::CLIP_SILENT)?;
    clips::normalize(&mut x);
    let wave = clips::peaks(clips::slice(&x, (f.lead, f.lead + f.seconds())), 160);
    Ok(Loaded {
        clip: id,
        audio: sound(x),
        features: Arc::new(f),
        wave,
        start: src.offset + range.0,
        video: clips::is_video(path).then(|| path.to_path_buf()),
    })
}

pub enum Job {
    Clip(u64, Result<Loaded, &'static str>),
    Take(u64, Result<Take, &'static str>),
    Effect(EffectKey, Option<Sound>),
    Source(PathBuf, Result<Source, &'static str>),
    Scene(u64, Result<Scene, &'static str>),
    Lines(PathBuf, Result<Vec<(f64, f64)>, &'static str>),
    Imported(Result<Vec<Pack>, &'static str>),
    Downloaded(Result<Vec<Pack>, &'static str>),
    Submitted(String, Kind, Result<Vec<Pack>, &'static str>),
    Exported(Result<PathBuf, &'static str>),
    Picked(Pick, Vec<PathBuf>),
    Calm(bool),
}

/// A decoded sound, keyed by file and whether it was decoded in full for music.
pub type EffectKey = (PathBuf, bool);

/// What a file dialog was opened for.
#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    AddClips,
    Import(Kind),
    Export,
    Share,
    NewScene,
    Prop(Option<usize>, String),
    ClipImage,
    Sounds,
    SaveTake,
    SaveDub,
}

// ------------------------------------------------------------------ session

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Practice,
    Show,
    Dub,
    Freestyle,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Loading,
    Intro,
    Choosing,
    Ready,
    Listening,
    Countdown,
    Recording,
    Judging,
    Replay,
    Voting,
    Result,
    Finished,
    Watching,
}

#[derive(Clone)]
pub struct Player {
    pub pack: Pack,
    pub name: String,
    pub points: u32,
    pub scores: Vec<u32>,
}

pub struct Scene {
    pub length: f64,
    pub original: Sound,
    pub backing: Option<Sound>,
    /// Original audio of each clip in the pack.
    pub lines: Vec<Option<Sound>>,
    pub video: Option<PathBuf>,
}

pub struct Session {
    pub mode: Mode,
    pub phase: Phase,
    pub since: f64,
    pub queue: Vec<ClipRef>,
    pub turn: usize,
    pub players: Vec<Player>,
    pub clip: Option<Loaded>,
    pub take: Option<Take>,
    pub votes: Vec<bool>,
    pub revealed: usize,
    pub rating: usize,
    pub ballot: Ballot,
    pub host_line: String,
    pub error: Option<&'static str>,
    pub scene: Option<Scene>,
    pub dubs: HashMap<usize, Sound>,
    pub freestyle: Option<Sound>,
    pub cast: Vec<String>,
    pub failures: usize,
    /// Clips chat may choose between.
    pub choices: Vec<ClipRef>,
    /// Viewer whose sound played last.
    pub speaker: (String, f64),
    /// Rewatching a saved dub.
    pub cinema: bool,
    /// The finished dub has been kept or exported.
    pub kept: bool,
    after_listen: bool,
    /// The judges' votes were already shown before this replay.
    seen_result: bool,
}

impl Session {
    fn new(mode: Mode, queue: Vec<ClipRef>, players: Vec<Player>, now: f64) -> Self {
        Self {
            mode, phase: Phase::Loading, since: now, queue, turn: 0, players, clip: None, take: None, votes: Vec::new(), revealed: 0, rating: 0,
            ballot: Ballot::default(), host_line: String::new(), error: None, scene: None, dubs: HashMap::new(), freestyle: None,
            cast: Vec::new(), failures: 0, choices: Vec::new(), speaker: (String::new(), -100.0), cinema: false, kept: false, after_listen: false, seen_result: false,
        }
    }
    pub fn seat(&self) -> usize {
        if self.players.is_empty() { 0 } else { self.turn % self.players.len() }
    }
    pub fn round(&self) -> usize {
        self.turn / self.players.len().max(1)
    }
    pub fn rounds(&self) -> usize {
        self.queue.len() / self.players.len().max(1)
    }
    pub fn current(&self) -> Option<ClipRef> {
        self.queue.get(self.turn).copied()
    }
    /// Seconds since the current phase began, for animation.
    pub fn age(&self, now: f64) -> f64 {
        if self.seen_result && self.phase == Phase::Result { 100.0 } else { now - self.since }
    }
    /// Whether leaving now would throw away progress.
    pub fn at_stake(&self) -> bool {
        if self.cinema {
            return false;
        }
        match self.mode {
            Mode::Practice => false,
            Mode::Show => self.phase != Phase::Finished && self.turn > 0,
            Mode::Dub => !self.dubs.is_empty() && !self.kept,
            Mode::Freestyle => self.phase == Phase::Recording || (self.freestyle.is_some() && !self.kept),
        }
    }
    pub fn is_dub(&self) -> bool {
        matches!(self.mode, Mode::Dub | Mode::Freestyle)
    }
    pub fn winners(&self) -> Vec<usize> {
        let top = self.players.iter().map(|p| p.points).max().unwrap_or(0);
        (0..self.players.len()).filter(|&i| self.players[i].points == top).collect()
    }
}

/// Whether a clip's line is performed by the player.
pub fn in_cast(c: &Clip, cast: &[String]) -> bool {
    cast.is_empty() || c.character.is_empty() || cast.contains(&c.character)
}

/// Build the soundtrack of a dubbed scene.
pub fn mix_scene(pack: &Pack, scene: &Scene, dubs: &HashMap<usize, Sound>, cast: &[String], backing: f32, voice: f32) -> Vec<f32> {
    let n = (scene.length * CLIP_RATE as f64) as usize;
    let mut out = vec![0f32; n];
    let mut room = 12 * MAX_SCENE_SECONDS as usize * CLIP_RATE as usize;
    // A line can't overlap itself, which also keeps odd packs quick to mix.
    let places = |c: &Clip, len: usize| {
        let mut times: Vec<f64> = c.times.iter().copied().filter(|&t| t < MAX_SCENE_SECONDS).collect();
        times.sort_by(f64::total_cmp);
        let mut free = f64::MIN;
        times.retain(|&t| {
            let fits = t >= free;
            if fits {
                free = t + len as f64 / CLIP_RATE as f64 * 0.5;
            }
            fits
        });
        times
    };
    match &scene.backing {
        Some(b) => clips::mix_into(&mut out, b, 0.0, backing),
        None if !scene.original.is_empty() => {
            // Without a backing track, keep the original sound between the lines.
            clips::mix_into(&mut out, &scene.original, 0.0, backing);
            for (i, c) in pack.clips.iter().enumerate() {
                let Some(Some(line)) = scene.lines.get(i) else { continue };
                for t in places(c, line.len()) {
                    let Some(left) = room.checked_sub(line.len() / 4) else { break };
                    room = left;
                    let a = ((t * CLIP_RATE as f64) as usize).min(out.len());
                    let b = (a + line.len()).min(out.len());
                    out[a..b].fill(0.0);
                }
            }
        }
        None => {}
    }
    for (i, c) in pack.clips.iter().enumerate() {
        let (src, g) = match dubs.get(&i) {
            Some(d) if in_cast(c, cast) => (d, voice),
            _ if !in_cast(c, cast) => match scene.lines.get(i) {
                Some(Some(l)) => (l, backing.max(0.5)),
                _ => continue,
            },
            _ => continue,
        };
        for t in places(c, src.len()) {
            let Some(left) = room.checked_sub(src.len()) else { break };
            room = left;
            clips::mix_into(&mut out, src, t, g);
        }
    }
    clips::limit(&mut out);
    out
}

fn load_scene(pack: &Pack) -> Result<Scene, &'static str> {
    let video = pack.file("video").filter(|p| p.is_file());
    let original = video.as_ref().and_then(|v| clips::load_span(v, 0.0, MAX_SCENE_SECONDS).ok()).map(|s| s.samples).unwrap_or_default();
    let backing = pack.file("backing").and_then(|b| clips::load_span(&b, 0.0, MAX_SCENE_SECONDS).ok()).map(|s| sound(s.samples));
    let mut length = secs(&original).max(backing.as_ref().map_or(0.0, |b| secs(b)));
    if length == 0.0 {
        length = video.as_ref().and_then(|v| clips::probe_duration(v)).unwrap_or(0.0).min(MAX_SCENE_SECONDS);
    }
    let mut lines = Vec::new();
    let mut loaded: HashMap<(String, u64, u64), Option<Sound>> = HashMap::new();
    let mut held = 0.0;
    for c in &pack.clips {
        let key = (c.file.clone(), c.start.to_bits(), c.end.to_bits());
        let line = if !c.times.iter().any(|&t| t < MAX_SCENE_SECONDS) || held > 6.0 * MAX_SCENE_SECONDS {
            None
        } else if let Some(l) = loaded.get(&key) {
            l.clone()
        } else if c.trimmed() && !original.is_empty() && video.is_some() && pack.path(&c.file) == video {
            // Lines cut from the scene reuse its decoded sound.
            let len = (c.end - c.start).clamp(clips::MIN_CLIP_SECONDS, clips::MAX_CLIP_SECONDS);
            let mut x = clips::slice(&original, (c.start, c.start + len)).to_vec();
            let usable = secs(&x) >= clips::MIN_CLIP_SECONDS && clips::analyze(&x, -65.0).is_some();
            clips::normalize(&mut x);
            usable.then(|| sound(x))
        } else {
            pack.path(&c.file).and_then(|p| load_clip(&p, c, (0, 0), clips::MAX_CLIP_SECONDS).ok()).map(|l| l.audio)
        };
        if c.times.iter().any(|&t| t < MAX_SCENE_SECONDS) && !loaded.contains_key(&key) {
            held += line.as_ref().map_or(0.0, |l| secs(l));
            loaded.insert(key, line.clone());
        }
        if let Some(l) = &line {
            for &t in &c.times {
                length = length.max((t + secs(l)).min(MAX_SCENE_SECONDS));
            }
        }
        lines.push(line);
    }
    if lines.iter().all(Option::is_none) {
        return Err(NO_LINES);
    }
    Ok(Scene { length, original: sound(original), backing, lines, video })
}

// ------------------------------------------------------------------ game

pub struct Editor {
    pub pack: Option<usize>,
    pub kind: Kind,
    pub clip: usize,
    pub judge: usize,
    pub event: usize,
    pub source: Option<(PathBuf, Source, Vec<f32>)>,
    pub loading: Option<PathBuf>,
    pub range: (f64, f64),
    pub confirm_delete: bool,
    pub confirm_cut: bool,
    pub tags: String,
    pub times: String,
}

pub struct Game {
    pub open: bool,
    pub root: PathBuf,
    pub opts: Options,
    pub packs: Vec<Pack>,
    /// Clip packs taking part.
    pub selected: Vec<usize>,
    pub focus: Option<usize>,
    pub tags: Vec<String>,
    pub cast: Vec<String>,
    pub search: String,
    pub tab: usize,
    pub session: Option<Session>,
    pub editor: Editor,
    pub message: String,
    pub best: HashMap<ClipRef, u32>,
    seen: HashSet<ClipRef>,
    pub saved_dubs: Vec<PathBuf>,
    pub chat: Option<Chat>,
    last_trigger: f64,
    /// Packs offered by viewers, waiting for approval: (viewer, link).
    pub offers: Vec<(String, String)>,
    pub link: String,
    /// Why the last download failed.
    pub link_error: Option<&'static str>,
    /// Latest message and when it arrived.
    pub notice: (String, f64),
    /// The current show is judged by chat.
    pub twitch: bool,
    /// Twitch Show was pressed before a channel was set.
    pub wants_twitch: bool,
    loaded: bool,
    pub persist: bool,

    pub mixer: Mixer,
    engine: AudioEngine,
    source: Option<CaptureSource>,
    recording: Zeroizing<Vec<f32>>,
    pub live: Vec<f32>,
    pub input: Option<AudioDevice>,
    pub output: Option<AudioDevice>,
    pub gate: f64,
    pub boost: f64,
    pub raw: bool,
    /// Accept recordings without a microphone, for tests.
    pub offline: bool,
    effects: HashMap<EffectKey, Option<Sound>>,
    waiting: Vec<(PathBuf, u8, f32, Option<f64>)>,
    decoding: HashSet<EffectKey>,
    /// Each pack as last read from or written to disk.
    synced: HashMap<PathBuf, Pack>,
    /// Asking whether to leave and lose progress. `Some(true)` also closes the game.
    pub leaving: Option<bool>,
    /// The player confirmed leaving the game altogether.
    pub close_requested: bool,
    music: Option<PathBuf>,

    tx: Sender<Job>,
    rx: Receiver<Job>,
    generation: u64,
    pub picking: bool,
    pub busy: bool,
    /// Background library jobs still running.
    jobs: usize,
    /// Line cuts that finished while a game was running.
    deferred: Vec<Job>,
    rng: Rng,
    epoch: Instant,
    /// Overrides the clock in tests.
    pub manual_clock: Option<f64>,
    record_rate: u32,
}

impl Game {
    pub fn new(root: PathBuf) -> Self {
        let (tx, rx) = channel();
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(7, |d| d.as_nanos() as u64);
        Self {
            open: false, root, opts: Options::default(), packs: Vec::new(), selected: Vec::new(), focus: None, tags: Vec::new(), cast: Vec::new(),
            search: String::new(), tab: 0, session: None,
            editor: Editor { pack: None, kind: Kind::Clips, clip: 0, judge: 0, event: 0, source: None, loading: None, range: (0.0, 0.0), confirm_delete: false, confirm_cut: false, tags: String::new(), times: String::new() },
            message: String::new(), best: HashMap::new(), seen: HashSet::new(), saved_dubs: Vec::new(), chat: None, last_trigger: -1000.0, offers: Vec::new(), link: String::new(), link_error: None, notice: (String::new(), f64::NEG_INFINITY), twitch: false, wants_twitch: false, loaded: false, persist: false,
            mixer: Mixer::default(), engine: AudioEngine::new(), source: None, recording: Zeroizing::new(Vec::new()), live: Vec::new(),
            input: None, output: None, gate: -50.0, boost: 0.0, raw: false, offline: false, effects: HashMap::new(), waiting: Vec::new(), decoding: HashSet::new(), synced: HashMap::new(), leaving: None, close_requested: false, music: None,
            tx, rx, generation: 0, picking: false, busy: false, jobs: 0, deferred: Vec::new(), rng: Rng::new(seed), epoch: Instant::now(), manual_clock: None, record_rate: CLIP_RATE,
        }
    }

    pub fn now(&self) -> f64 {
        self.manual_clock.unwrap_or_else(|| self.epoch.elapsed().as_secs_f64())
    }

    fn spawn(&self, f: impl FnOnce() -> Job + Send + 'static) {
        let tx = self.tx.clone();
        if self.offline {
            let _ = tx.send(f());
        } else {
            let _ = std::thread::Builder::new().name("clip-game".into()).spawn(move || {
                let _ = tx.send(f());
            });
        }
    }

    fn work(&mut self, f: impl FnOnce() -> Job + Send + 'static) {
        self.jobs += 1;
        self.spawn(f);
    }

    fn worked(&mut self) {
        self.jobs = self.jobs.saturating_sub(1);
        self.busy = self.jobs > 0;
    }

    // -------------------------------------------------------------- library

    pub fn enter(&mut self) {
        self.open = true;
        if !self.loaded {
            self.loaded = true;
            self.packs = packs::scan(&self.root);
            self.mark_synced();
            self.report_broken();
            if self.persist {
                if let Some(o) = std::fs::read_to_string(self.root.join("options.json")).ok().and_then(|t| serde_json::from_str(&t).ok()) {
                    self.opts = o;
                }
            }
            if let Some(i) = self.packs.iter().position(|p| p.kind == Kind::Clips) {
                self.toggle_pack(i);
            }
            if !self.offline && !(self.persist && self.root.join("options.json").exists()) {
                self.spawn(|| Job::Calm(crate::ui::motion::system_prefers_calm()));
            }
        }
        self.tidy();
        self.update_music();
    }

    pub fn leave(&mut self) {
        if !self.open {
            return;
        }
        self.quit();
        self.save_all();
        self.open = false;
        self.offers.clear();
        self.chat = None;
        self.mixer.close();
        self.music = None;
        self.waiting.clear();
        self.effects.clear();
    }

    fn add_pack(&mut self, p: Pack) {
        self.synced.insert(p.dir.clone(), p.clone());
        self.packs.push(p);
    }

    fn mark_synced(&mut self) {
        self.synced = self.packs.iter().filter(|p| p.saved()).map(|p| (p.dir.clone(), p.clone())).collect();
    }

    /// Write a pack only when it changed here, so edits made by hand in its folder survive.
    fn flush(&mut self, i: usize) -> bool {
        let Some(p) = self.packs.get(i).filter(|p| p.saved()) else { return true };
        if self.synced.get(&p.dir) == Some(p) || !p.dir.is_dir() {
            return true;
        }
        let ok = p.save().is_ok();
        if ok {
            self.synced.insert(p.dir.clone(), p.clone());
        }
        ok
    }

    pub fn save_all(&mut self) {
        let mut failed = false;
        for i in 0..self.packs.len() {
            failed |= !self.flush(i);
        }
        if self.persist {
            failed |= std::fs::create_dir_all(&self.root).is_err();
            if let Ok(t) = serde_json::to_string_pretty(&self.opts) {
                failed |= std::fs::write(self.root.join("options.json"), t).is_err();
            }
        }
        if failed {
            self.message = tr(packs::PACK_ERROR).into();
        }
    }

    /// Look again for packs and files dropped into the library folder.
    pub fn rescan(&mut self) {
        if self.session.is_some() {
            return;
        }
        self.save_all();
        let keys: Vec<String> = self.selected.iter().map(|&i| self.pack_key(i)).collect();
        let focused = self.focus.map(|i| self.pack_key(i));
        let before: Vec<String> = (0..self.packs.len()).filter(|&i| self.packs[i].kind == Kind::Clips).map(|i| self.pack_key(i)).collect();
        let editing = self.editor.pack.and_then(|i| self.packs.get(i)).map(|p| p.dir.clone());
        let scratch: Vec<Pack> = self.packs.drain(..).filter(|p| !p.saved()).collect();
        self.packs = packs::scan(&self.root);
        self.mark_synced();
        self.packs.extend(scratch);
        // Newly found packs join the selection.
        self.selected = (0..self.packs.len())
            .filter(|&i| self.packs[i].kind == Kind::Clips && (keys.contains(&self.pack_key(i)) || !before.contains(&self.pack_key(i))))
            .collect();
        if self.selected.is_empty() {
            self.selected.extend(self.packs.iter().position(|p| p.kind == Kind::Clips));
        }
        self.focus = focused.and_then(|k| self.selected.iter().copied().find(|&i| self.pack_key(i) == k));
        if self.focus.is_none() {
            self.set_focus(self.selected.first().copied());
        }
        self.best.clear();
        self.seen.clear();
        self.effects.clear();
        self.editor.pack = None;
        self.editor.source = None;
        self.editor.loading = None;
        if let Some(i) = editing.and_then(|d| self.packs.iter().position(|p| p.dir == d)) {
            self.edit_pack(i);
        }
        self.tidy();
        self.reopen_output();
        self.report_broken();
    }

    fn report_broken(&mut self) {
        if packs::has_broken(&self.root) {
            self.message = tr(packs::PACK_BROKEN).into();
        }
    }

    /// Show a pack's details in the lobby.
    pub fn set_focus(&mut self, i: Option<usize>) {
        if i != self.focus || self.cast.is_empty() {
            self.cast = i.and_then(|i| self.packs.get(i)).map(|p| packs::split_list(p.text("default_characters"))).unwrap_or_default();
        }
        self.focus = i;
        self.tidy();
    }

    /// Drop chosen tags and characters that no longer exist.
    pub fn tidy(&mut self) {
        if !self.tags.is_empty() {
            let all = self.all_tags();
            self.tags.retain(|t| all.contains(t));
        }
        if !self.cast.is_empty() {
            let all = self.focus.and_then(|i| self.packs.get(i)).map(Pack::characters).unwrap_or_default();
            self.cast.retain(|c| all.contains(c));
        }
        self.refresh_dubs();
    }

    /// Open the folder of the pack being edited, or of its kind.
    pub fn open_folder(&mut self) {
        self.save_all();
        let dir = match self.editor.pack.and_then(|i| self.packs.get(i)).filter(|p| p.saved() && self.tab == 1) {
            Some(p) => p.dir.clone(),
            None => self.root.join(if self.tab == 1 { self.editor.kind } else { Kind::Clips }.folder()),
        };
        packs::reveal(&dir);
    }

    pub fn download(&mut self, kind: Kind) {
        let (url, root) = (self.link.trim().to_string(), self.root.clone());
        self.link_error = None;
        if packs::link_host(&url).is_none() {
            self.link_error = Some(packs::DOWNLOAD_ERROR);
            return;
        }
        self.work(move || Job::Downloaded(packs::download(&url, &root, kind)));
    }

    /// Accept a viewer's pack as clips to play or as sounds chat can trigger.
    pub fn accept_offer(&mut self, i: usize, kind: Kind) {
        if i >= self.offers.len() {
            return;
        }
        let (user, url) = self.offers.remove(i);
        let root = self.root.clone();
        self.spawn(move || {
            let got = packs::download(&url, &root, kind).and_then(|list| packs::accept_as(list, &root, kind));
            Job::Submitted(user, kind, got)
        });
    }

    /// Turn one video into a scene ready to dub.
    pub fn new_scene(&mut self, video: &Path) {
        let mut p = Pack::builtin(Kind::Clips);
        p.name = video.file_stem().map(|s| s.to_string_lossy().into()).unwrap_or_default();
        p.props.set_text("video", &video.to_string_lossy());
        match p.save_as_new(&self.root) {
            Ok(p) => {
                self.add_pack(p);
                let i = self.packs.len() - 1;
                self.toggle_pack(i);
                self.refresh_dubs();
                self.cut_lines(i);
            }
            Err(_) => self.message = tr(packs::PACK_ERROR).into(),
        }
    }

    pub fn forget_options(&mut self) {
        self.persist = false;
        let _ = std::fs::remove_file(self.root.join("options.json"));
    }

    fn key(p: &Pack) -> String {
        p.dir.file_name().map(|n| n.to_string_lossy().into()).unwrap_or_default()
    }
    pub fn pack_key(&self, i: usize) -> String {
        self.packs.get(i).map(Self::key).unwrap_or_default()
    }
    pub fn find(&self, kind: Kind, key: &str) -> Option<usize> {
        (!key.is_empty()).then(|| self.packs.iter().position(|p| p.kind == kind && Self::key(p) == key)).flatten()
    }
    pub fn chosen(&self, kind: Kind) -> Pack {
        self.opts.chosen.get(&kind).and_then(|k| self.find(kind, k)).map_or_else(|| Pack::builtin(kind), |i| self.packs[i].clone())
    }
    pub fn chosen_ref(&self, kind: Kind) -> Option<&Pack> {
        self.opts.chosen.get(&kind).and_then(|k| self.find(kind, k)).map(|i| &self.packs[i])
    }
    pub fn seat_pack(&self, seat: usize) -> Pack {
        self.find(Kind::Player, &self.opts.seats[seat]).map_or_else(|| Pack::builtin_player(seat), |i| self.packs[i].clone())
    }
    pub fn player_name(&self, seat: usize) -> String {
        match self.find(Kind::Player, &self.opts.seats[seat]) {
            Some(i) => self.packs[i].name.clone(),
            None => trf("Player {0}", &[&(seat + 1)]),
        }
    }

    pub fn toggle_pack(&mut self, i: usize) {
        if let Some(at) = self.selected.iter().position(|&s| s == i) {
            self.selected.remove(at);
            if self.focus == Some(i) {
                self.set_focus(self.selected.last().copied());
            }
        } else if i < self.packs.len() {
            self.selected.push(i);
            self.selected.sort();
            for t in packs::split_list(self.packs[i].text("default_tags")) {
                if !self.tags.contains(&t) {
                    self.tags.push(t);
                }
            }
            self.set_focus(Some(i));
        }
        self.tidy();
    }

    pub fn all_tags(&self) -> Vec<String> {
        let mut v: Vec<String> = self.selected.iter().flat_map(|&i| self.packs[i].all_tags(self.opts.folder_tags)).collect();
        v.sort();
        v.dedup();
        v
    }

    pub fn pool(&self) -> Vec<ClipRef> {
        let mut out = Vec::new();
        for &i in &self.selected {
            let p = &self.packs[i];
            for (j, c) in p.clips.iter().enumerate() {
                if c.dub_only {
                    continue;
                }
                if c.trimmed() && c.end - c.start > self.opts.max_length + 0.05 {
                    continue;
                }
                if !self.tags.is_empty() && !p.tags_of(c, self.opts.folder_tags).iter().any(|t| self.tags.contains(t)) {
                    continue;
                }
                out.push((i, j));
            }
        }
        out
    }

    pub fn clip(&self, id: ClipRef) -> Option<(&Pack, &Clip)> {
        let p = self.packs.get(id.0)?;
        Some((p, p.clips.get(id.1)?))
    }

    /// Add files to the pack being edited, or to a scratch pack kept in memory.
    pub fn add_files(&mut self, files: Vec<PathBuf>) {
        let mut media = Vec::new();
        for f in files {
            if f.is_dir() || clips::extension(&f) == "zip" {
                self.import(f, if self.tab == 1 { self.editor.kind } else { Kind::Clips });
            } else if clips::is_media(&f) {
                media.push(f);
            } else if packs::is_image(&f) && self.tab == 1 {
                let kind = self.editor.pack.and_then(|i| self.packs.get(i)).map(|p| p.kind);
                let what = match kind {
                    Some(Kind::Clips) => Pick::ClipImage,
                    Some(Kind::Player | Kind::Host) => Pick::Prop(None, "image".into()),
                    Some(Kind::Judges) => Pick::Prop(Some(self.editor.judge), "image".into()),
                    Some(Kind::Stage | Kind::Menu) => Pick::Prop(None, "backdrop".into()),
                    _ => continue,
                };
                self.picked(what, vec![f]);
            } else if self.message.is_empty() {
                self.message = tr(clips::CLIP_UNSUPPORTED).into();
            }
        }
        if media.is_empty() {
            return;
        }
        if self.tab == 1 && self.editor.pack.and_then(|i| self.packs.get(i)).is_some_and(|p| p.kind == Kind::Sounds) {
            self.picked(Pick::Sounds, media);
            return;
        }
        let editing = self.editor.pack.filter(|&i| self.tab == 1 && self.packs.get(i).is_some_and(|p| p.kind == Kind::Clips));
        let i = match editing.or_else(|| self.packs.iter().position(|p| !p.saved())) {
            Some(i) => i,
            None => {
                self.packs.push(Pack { name: tr("My clips").into(), ..Pack::builtin(Kind::Clips) });
                self.packs.len() - 1
            }
        };
        let before = self.packs[i].clips.len();
        for f in media {
            match self.packs[i].adopt(&f) {
                Ok(file) => {
                    self.packs[i].ignored.retain(|x| *x != file);
                    self.packs[i].clips.push(Clip { file, ..Default::default() });
                }
                Err(_) => self.message = tr(packs::PACK_ERROR).into(),
            }
        }
        if self.packs[i].clips.len() == before {
            return;
        }
        if !self.selected.contains(&i) {
            self.toggle_pack(i);
        }
        self.set_focus(Some(i));
        if editing.is_some() {
            self.edit_clip(self.packs[i].clips.len() - 1);
        }
        self.store(i);
    }

    pub fn store(&mut self, i: usize) {
        if !self.flush(i) {
            self.message = tr(packs::PACK_ERROR).into();
        }
    }

    pub fn import(&mut self, dir: PathBuf, kind: Kind) {
        let root = self.root.clone();
        self.work(move || Job::Imported(if dir.is_file() { packs::import_zip(&dir, &root, kind, None) } else { packs::import(&dir, &root, kind) }));
    }

    pub fn new_pack(&mut self, kind: Kind) {
        let mut p = Pack::builtin(kind);
        p.name = tr("New pack").into();
        match p.save_as_new(&self.root) {
            Ok(p) => {
                self.add_pack(p);
                self.edit_pack(self.packs.len() - 1);
            }
            Err(_) => self.message = tr(packs::PACK_ERROR).into(),
        }
    }

    /// Save the scratch pack, or duplicate a saved one.
    pub fn keep_pack(&mut self, i: usize) {
        let Some(p) = self.packs.get(i) else { return };
        let scratch = !p.saved();
        match p.save_as_new(&self.root) {
            Ok(p) if scratch => {
                self.synced.insert(p.dir.clone(), p.clone());
                self.packs[i] = p;
            }
            Ok(p) => {
                self.add_pack(p);
                self.edit_pack(self.packs.len() - 1);
            }
            Err(_) => self.message = tr(packs::PACK_ERROR).into(),
        }
    }

    pub fn delete_pack(&mut self, i: usize) {
        if i >= self.packs.len() {
            return;
        }
        let p = &self.packs[i];
        // Only ever delete folders inside the library.
        if p.saved() && p.dir.parent().and_then(Path::parent) == Some(self.root.as_path()) && p.dir.exists() && std::fs::remove_dir_all(&p.dir).is_err() {
            self.message = tr(packs::PACK_ERROR).into();
            return;
        }
        let (kind, key) = (p.kind, Self::key(p));
        self.packs.remove(i);
        if !key.is_empty() {
            self.opts.chosen.retain(|k, v| !(*k == kind && *v == key));
            if kind == Kind::Player {
                self.opts.seats.iter_mut().filter(|s| **s == key).for_each(String::clear);
            }
        }
        self.selected.retain(|&s| s != i);
        for s in &mut self.selected {
            if *s > i {
                *s -= 1;
            }
        }
        match self.focus {
            Some(f) if f > i => self.focus = Some(f - 1),
            Some(f) if f == i => {
                self.focus = None;
                self.set_focus(self.selected.first().copied());
            }
            _ => {}
        }
        self.best.clear();
        self.seen.clear();
        self.editor.pack = None;
        self.editor.source = None;
        self.editor.loading = None;
        self.editor.confirm_delete = false;
        self.effects.clear();
        self.tidy();
        self.update_music();
    }

    // -------------------------------------------------------------- editor

    pub fn edit_pack(&mut self, i: usize) {
        self.save_all();
        self.editor.pack = Some(i);
        self.editor.kind = self.packs[i].kind;
        self.editor.judge = 0;
        self.editor.confirm_delete = false;
        self.editor.confirm_cut = false;
        self.editor.source = None;
        self.editor.loading = None;
        self.edit_clip(0);
    }

    pub fn edit_clip(&mut self, j: usize) {
        self.editor.clip = j;
        let Some(i) = self.editor.pack else { return };
        let Some((p, c)) = self.clip((i, j)) else {
            self.editor.source = None;
            self.editor.loading = None;
            return;
        };
        let (tags, times) = (c.tags.join(", "), c.times.iter().map(|t| format!("{t:.2}")).collect::<Vec<_>>().join(", "));
        let (path, start) = (p.path(&c.file), c.start);
        self.editor.tags = tags;
        self.editor.times = times;
        let Some(path) = path else {
            self.editor.source = None;
            self.editor.loading = None;
            return;
        };
        if let Some((have, src, _)) = &self.editor.source {
            if *have == path && start >= src.offset && start < src.offset + src.seconds() {
                self.sync_range();
                return;
            }
        }
        let offset = if start > clips::MAX_SOURCE_SECONDS - clips::MAX_CLIP_SECONDS { (start - 10.0).max(0.0) } else { 0.0 };
        self.load_source(path, offset);
    }

    pub fn load_source(&mut self, path: PathBuf, offset: f64) {
        self.editor.source = None;
        self.editor.loading = Some(path.clone());
        self.spawn(move || {
            let r = clips::load(&path, offset);
            Job::Source(path, r)
        });
    }

    fn sync_range(&mut self) {
        let Some(i) = self.editor.pack else { return };
        let (Some((_, c)), Some((_, src, _))) = (self.clip((i, self.editor.clip)), &self.editor.source) else { return };
        let len = src.seconds();
        self.editor.range = if c.trimmed() {
            clips::clamp_range(c.start - src.offset, c.end - src.offset, len)
        } else if len <= clips::MAX_CLIP_SECONDS && !clips::is_video(Path::new(&c.file)) {
            (0.0, len)
        } else {
            clips::auto_range(&src.samples)
        };
    }

    /// Store the editor's selection on the clip.
    pub fn set_range(&mut self, a: f64, b: f64) {
        let (Some(i), Some((_, src, _))) = (self.editor.pack, &self.editor.source) else { return };
        let r = clips::clamp_range(a, b, src.seconds());
        let off = src.offset;
        self.editor.range = r;
        let video = self.packs[i].text("video").to_string();
        if let Some(c) = self.packs[i].clips.get_mut(self.editor.clip) {
            let follows = c.trimmed() && c.times.len() == 1 && (c.times[0] - c.start).abs() < 0.01 && c.file == video;
            (c.start, c.end) = (r.0 + off, r.1 + off);
            if follows {
                c.times[0] = c.start;
                self.editor.times = format!("{:.2}", c.start);
            }
        }
        self.best.remove(&(i, self.editor.clip));
    }

    /// Add another clip cut from the same file.
    pub fn split_clip(&mut self) {
        let (Some(i), Some((_, src, _))) = (self.editor.pack, &self.editor.source) else { return };
        let Some(mut c) = self.packs[i].clips.get(self.editor.clip).cloned() else { return };
        let (a, b) = self.editor.range;
        let len = (b - a).min(clips::AUTO_CLIP_SECONDS);
        let r = clips::clamp_range(b, b + len, src.seconds());
        (c.start, c.end) = (r.0 + src.offset, r.1 + src.offset);
        c.name = format!("{} {}", c.title(), self.packs[i].clips.len() + 1);
        c.caption.clear();
        c.times = if c.file == self.packs[i].text("video") { vec![c.start] } else { Vec::new() };
        self.packs[i].clips.push(c);
        self.edit_clip(self.packs[i].clips.len() - 1);
    }

    pub fn remove_clip(&mut self) {
        let Some(i) = self.editor.pack else { return };
        if self.editor.clip < self.packs[i].clips.len() {
            let gone = self.packs[i].clips.remove(self.editor.clip);
            if !self.packs[i].clips.iter().any(|c| c.file == gone.file) {
                self.packs[i].ignored.push(gone.file);
            }
            self.best.clear();
            self.seen.clear();
            self.edit_clip(self.editor.clip.saturating_sub(1));
            self.store(i);
        }
    }

    /// Cut the scene video's sound into lines automatically.
    pub fn find_lines(&mut self) {
        let Some(i) = self.editor.pack else { return };
        let Some(p) = self.packs.get(i) else { return };
        // Cutting again replaces edited lines, so ask first.
        if !self.editor.confirm_cut && p.clips.iter().any(|c| c.file == p.text("video")) {
            self.editor.confirm_cut = true;
            return;
        }
        self.editor.confirm_cut = false;
        self.cut_lines(i);
    }

    pub fn cut_lines(&mut self, i: usize) {
        let Some(path) = self.packs.get(i).and_then(|p| p.file("video")) else { return };
        self.work(move || {
            let r = clips::load_span(&path, 0.0, MAX_SCENE_SECONDS).map(|s| clips::split_lines(&s.samples, clips::AUTO_CLIP_SECONDS));
            Job::Lines(path, r)
        });
    }

    pub fn preview_range(&mut self) {
        if self.mixer.position(MAIN).is_some() {
            self.mixer.stop(MAIN);
            return;
        }
        let Some((_, src, _)) = &self.editor.source else { return };
        let mut x = clips::slice(&src.samples, self.editor.range).to_vec();
        clips::normalize(&mut x);
        self.play(MAIN, sound(x), gain(self.opts.clip_volume));
    }

    pub fn preview_file(&mut self, path: PathBuf) {
        self.mixer.stop(EFFECTS);
        self.effect(Some(path), EFFECTS, gain(self.opts.effect_volume).max(0.3), None);
    }

    // -------------------------------------------------------------- dialogs

    pub fn ask(&mut self, what: Pick, exts: &[&str]) {
        if self.picking {
            return;
        }
        self.picking = true;
        let exts: Vec<String> = exts.iter().flat_map(|e| [e.to_string(), e.to_uppercase()]).collect();
        let zip_name = format!("{}.zip", packs::safe_name(self.editor.pack.and_then(|i| self.packs.get(i)).map_or("", |p| &p.name)));
        let tx = self.tx.clone();
        let _ = std::thread::Builder::new().name("file-dialog".into()).spawn(move || {
            let mut d = rfd::FileDialog::new();
            if !exts.is_empty() {
                d = d.add_filter("*", &exts);
            }
            let files = match &what {
                Pick::AddClips | Pick::Sounds => d.pick_files().unwrap_or_default(),
                Pick::Import(_) if !exts.is_empty() => d.pick_file().into_iter().collect(),
                Pick::Import(_) | Pick::Export => d.pick_folder().into_iter().collect(),
                Pick::Share => d.set_file_name(zip_name).save_file().into_iter().collect(),
                Pick::SaveTake | Pick::SaveDub => d.set_file_name("take.wav").save_file().into_iter().collect(),
                _ => d.pick_file().into_iter().collect(),
            };
            let _ = tx.send(Job::Picked(what, files));
        });
    }

    pub fn picked(&mut self, what: Pick, files: Vec<PathBuf>) {
        let Some(first) = files.first().cloned() else { return };
        let with_ext = |p: PathBuf, ext: &str| {
            if clips::extension(&p) == ext {
                p
            } else {
                let mut s = p.into_os_string();
                s.push(".");
                s.push(ext);
                PathBuf::from(s)
            }
        };
        let wav = |p: PathBuf| with_ext(p, "wav");
        let target = self.editor.pack.filter(|&i| i < self.packs.len());
        match what {
            Pick::AddClips => self.add_files(files),
            Pick::Import(k) => self.import(first, k),
            Pick::NewScene => self.new_scene(&first),
            Pick::SaveTake => {
                if let Some(t) = self.session.as_ref().and_then(|s| s.take.as_ref()) {
                    let a = t.audio.clone();
                    self.write_wav(&wav(first), &a);
                }
            }
            Pick::SaveDub => {
                if let Some(a) = self.dub_mix() {
                    self.keep(&wav(first), &a);
                }
            }
            _ => {
                let Some(i) = target else { return };
                let r = (|| -> std::io::Result<()> {
                    match what {
                        Pick::Export => {
                            let dest = packs::export(&self.packs[i], &first)?;
                            self.message = trf("Saved to {0}", &[&dest.display()]);
                        }
                        Pick::Share => {
                            let dest = with_ext(first, "zip");
                            let (p, root) = (self.packs[i].clone(), self.root.clone());
                            self.work(move || Job::Exported(packs::export_zip(&p, &root, &dest).map(|_| dest).map_err(|_| packs::PACK_ERROR)));
                        }
                        Pick::Prop(judge, key) => {
                            let name = self.packs[i].adopt(&first)?;
                            let p = &mut self.packs[i];
                            let old = p.text(&key).to_string();
                            if judge.is_none() && p.kind == Kind::Clips && !old.is_empty() && old != name && !p.clips.iter().any(|c| c.file == old) {
                                p.ignored.push(old);
                            }
                            match judge {
                                Some(j) => p.judges.get_mut(j).into_iter().for_each(|j| j.props.set_text(&key, &name)),
                                None => p.props.set_text(&key, &name),
                            }
                        }
                        Pick::ClipImage => {
                            if self.editor.clip < self.packs[i].clips.len() {
                                let name = self.packs[i].adopt(&first)?;
                                self.packs[i].clips[self.editor.clip].image = name;
                            }
                        }
                        Pick::Sounds => {
                            for f in &files {
                                let name = self.packs[i].adopt(f)?;
                                self.packs[i].ignored.retain(|x| *x != name);
                                let word = f.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
                                self.packs[i].sounds.push(packs::Trigger { file: name, keywords: vec![word], exact: false });
                            }
                        }
                        _ => {}
                    }
                    Ok(())
                })();
                if r.is_err() {
                    self.message = tr(packs::PACK_ERROR).into();
                }
                self.store(i);
            }
        }
    }

    fn keep(&mut self, path: &Path, x: &[f32]) {
        self.write_wav(path, x);
        if let Some(s) = &mut self.session {
            s.kept |= self.message != tr(packs::PACK_ERROR);
        }
    }

    fn write_wav(&mut self, path: &Path, x: &[f32]) {
        self.message = match clips::save_wav(path, x) {
            Ok(()) => trf("Saved to {0}", &[&path.display()]),
            Err(_) => tr(packs::PACK_ERROR).into(),
        };
    }

    fn stamped(&self, folder: &str, name: &str) -> PathBuf {
        let (y, mo, d, h, mi, s) = crate::storage::local_now();
        self.root.join(folder).join(format!("{y:04}-{mo:02}-{d:02} {h:02}.{mi:02}.{s:02} {}.wav", packs::safe_name(name)))
    }

    // -------------------------------------------------------------- sound

    fn ensure_output(&mut self) -> bool {
        if self.mixer.is_open() {
            return true;
        }
        let Some(dev) = self.output.clone() else {
            if !self.offline {
                self.message = tr("No output device is selected.").into();
            }
            return false;
        };
        self.music = None;
        match self.mixer.open(&dev) {
            Ok(()) => true,
            Err(e) => {
                self.message = tr(&e).into();
                false
            }
        }
    }

    pub fn set_output(&mut self, dev: Option<AudioDevice>) {
        if dev.as_ref().map(|d| &d.name) != self.output.as_ref().map(|d| &d.name) {
            self.mixer.close();
            self.music = None;
            self.output = dev;
            if self.open {
                self.update_music();
            }
        }
    }

    /// Bring the music back after the output was closed for a device rescan.
    pub fn reopen_output(&mut self) {
        self.mixer.close();
        self.music = None;
        self.waiting.retain(|w| w.1 != MUSIC);
        self.update_music();
    }

    fn play(&mut self, ch: u8, a: Sound, g: f32) {
        if self.ensure_output() {
            if ch == MAIN {
                self.mixer.stop(MAIN);
            }
            self.mixer.play(ch, a, g, None);
        }
    }

    fn effect(&mut self, path: Option<PathBuf>, ch: u8, g: f32, looped: Option<f64>) {
        let Some(path) = path else { return };
        let key = (path.clone(), ch == MUSIC);
        match self.effects.get(&key) {
            Some(Some(a)) => {
                let a = a.clone();
                if self.ensure_output() {
                    let from = looped.map(|l| (l * CLIP_RATE as f64) as usize).map(|l| if l < a.len() { l } else { 0 });
                    self.mixer.play(ch, a, g, from);
                }
            }
            Some(None) => {}
            None => {
                self.waiting.push((path.clone(), ch, g, looped));
                if self.decoding.insert(key.clone()) {
                    let span = if ch == MUSIC { 600.0 } else { 15.0 };
                    self.spawn(move || Job::Effect(key, clips::load_effect(&path, span).map(sound)));
                }
            }
        }
    }

    fn cached(&mut self, path: Option<PathBuf>) -> Option<Sound> {
        let path = path?;
        self.effects.entry((path.clone(), false)).or_insert_with(|| clips::load_effect(&path, 15.0).map(sound)).clone()
    }

    pub fn update_music(&mut self) {
        let kind = if self.session.is_some() { Kind::Stage } else { Kind::Menu };
        let dub = self.session.as_ref().is_some_and(|s| s.is_dub());
        let want = if dub || !self.open { None } else { self.chosen_ref(kind).and_then(|p| Some((p.file("music")?, p.num("loop_start")))) };
        let path = want.as_ref().map(|w| w.0.clone());
        if path != self.music {
            self.mixer.stop(MUSIC);
            self.waiting.retain(|w| w.1 != MUSIC);
            self.music = path;
            if let Some((p, l)) = want {
                self.effect(Some(p), MUSIC, gain(self.opts.music_volume), Some(l));
            }
        }
        self.duck();
    }

    fn duck(&self) {
        let quiet = self.session.as_ref().is_some_and(|s| matches!(s.phase, Phase::Listening | Phase::Countdown | Phase::Recording | Phase::Replay | Phase::Watching));
        self.mixer.set_gain(MUSIC, if quiet { 0.0 } else { gain(self.opts.music_volume) });
    }

    // -------------------------------------------------------------- flow

    fn set_phase(&mut self, p: Phase) {
        let now = self.now();
        if let Some(s) = &mut self.session {
            s.phase = p;
            s.since = now;
        }
        self.duck();
    }

    pub fn phase(&self) -> Option<Phase> {
        self.session.as_ref().map(|s| s.phase)
    }

    fn elapsed(&self) -> f64 {
        self.session.as_ref().map_or(0.0, |s| self.now() - s.since)
    }

    /// A staged moment for the editor preview.
    pub fn preview_session(&self) -> Session {
        let player = Player { pack: self.seat_pack(0), name: self.player_name(0), points: 3, scores: vec![70] };
        let host = self.chosen(Kind::Host);
        let mut s = Session::new(Mode::Show, Vec::new(), vec![player], self.now() - 10.0);
        let e = self.editor.event.min(packs::EVENTS.len() - 1);
        s.phase = Phase::Result;
        s.votes = self.chosen(Kind::Judges).judges.iter().enumerate().map(|(i, _)| i < 3).collect();
        s.revealed = s.votes.len();
        s.rating = 3;
        s.host_line = host.line(if self.editor.kind == Kind::Host { e } else { 6 }, &s.players[0].name, 70);
        s.take = Some(Take { audio: sound(Vec::new()), features: Features::default(), score: Score { total: 70, ..Default::default() } });
        s
    }

    /// Start a show judged by Twitch chat.
    pub fn start_twitch(&mut self) {
        if self.chat.as_ref().is_none_or(|c| c.state() == chat::ChatState::Failed) {
            self.chat = None;
            self.toggle_chat();
            if self.chat.is_none() {
                self.tab = 2;
                self.wants_twitch = true;
                return;
            }
        }
        self.wants_twitch = false;
        self.start(Mode::Show, None);
        self.twitch = self.session.is_some();
    }

    /// Start the same kind of show again.
    pub fn again(&mut self) {
        if self.twitch {
            self.start_twitch();
        } else {
            self.start(Mode::Show, None);
        }
    }

    pub fn voting(&self) -> Voting {
        if self.twitch && self.opts.voting == Voting::Judges { Voting::ChatPass } else { self.opts.voting }
    }

    fn chat_live(&self) -> bool {
        self.chat.as_ref().is_some_and(|c| c.state() == chat::ChatState::Connected)
    }

    pub fn start(&mut self, mode: Mode, only: Option<ClipRef>) {
        self.quit();
        self.tidy();
        self.twitch = false;
        self.message.clear();
        let seats = if mode == Mode::Show { (self.opts.players as usize).clamp(1, MAX_PLAYERS) } else { 1 };
        let players: Vec<Player> = (0..seats).map(|i| Player { pack: self.seat_pack(i), name: self.player_name(i), points: 0, scores: Vec::new() }).collect();
        let now = self.now();
        match mode {
            Mode::Practice | Mode::Show => {
                let pool = self.pool();
                let queue = match only {
                    Some(c) => {
                        let mut q = vec![c];
                        let rest: Vec<ClipRef> = pool.into_iter().filter(|&o| o != c).collect();
                        q.extend(pick(&rest, rest.len(), self.opts.order, self.opts.fresh_bias, &self.seen, &mut self.rng));
                        q
                    }
                    None => {
                        let n = if mode == Mode::Show { self.opts.rounds.clamp(1, 50) as usize * seats } else { pool.len() };
                        pick(&pool, n, self.opts.order, self.opts.fresh_bias, &self.seen, &mut self.rng)
                    }
                };
                if queue.is_empty() {
                    self.message = tr(NO_CLIPS).into();
                    return;
                }
                self.session = Some(Session::new(mode, queue, players, now));
                self.update_music();
                if mode == Mode::Show {
                    let host = self.chosen(Kind::Host);
                    let names = self.session.as_ref().map(|s| s.players.iter().map(|p| p.name.clone()).collect::<Vec<_>>().join(", ")).unwrap_or_default();
                    let mut line = host.line(0, &names, 0);
                    let mut sounds = vec![host.file(EVENT_SOUNDS[0])];
                    if let Some(s) = &mut self.session {
                        for p in &s.players {
                            let intro = p.pack.text("intro").trim();
                            if !intro.is_empty() {
                                line.push('\n');
                                line.push_str(intro);
                            }
                            sounds.push(p.pack.file(EVENT_SOUNDS[0]));
                        }
                        s.host_line = line;
                    }
                    self.set_phase(Phase::Intro);
                    for f in sounds {
                        self.effect(f, EFFECTS, gain(self.opts.effect_volume), None);
                    }
                } else {
                    self.load_turn();
                }
            }
            Mode::Dub | Mode::Freestyle => {
                let Some(i) = self.focus.filter(|&i| self.packs.get(i).is_some_and(Pack::is_scene)) else {
                    self.message = tr(NO_LINES).into();
                    return;
                };
                let pack = self.packs[i].clone();
                let mut queue: Vec<ClipRef> = (0..pack.clips.len()).filter(|&j| !pack.clips[j].times.is_empty() && in_cast(&pack.clips[j], &self.cast)).map(|j| (i, j)).collect();
                if queue.is_empty() {
                    self.message = tr(NO_CLIPS).into();
                    return;
                }
                queue.sort_by(|a, b| pack.clips[a.1].first_time().total_cmp(&pack.clips[b.1].first_time()));
                if self.opts.dub_order != Order::InOrder && mode == Mode::Dub {
                    self.rng.shuffle(&mut queue);
                }
                let mut s = Session::new(mode, queue, players, now);
                s.cast = self.cast.clone();
                self.session = Some(s);
                self.update_music();
                let g = self.generation;
                self.spawn(move || Job::Scene(g, load_scene(&pack)));
            }
        }
    }

    /// Leave the session, asking first when progress would be lost. Returns false while asking.
    pub fn request_leave(&mut self, close: bool) -> bool {
        if self.leaving.is_none() && self.session.as_ref().is_some_and(Session::at_stake) {
            self.leaving = Some(close);
            return false;
        }
        self.quit();
        self.refresh_dubs();
        true
    }

    pub fn quit(&mut self) {
        self.leaving = None;
        self.generation += 1;
        self.stop_recording();
        self.recording.zeroize();
        self.mixer.stop(MAIN);
        self.mixer.stop(EFFECTS);
        self.waiting.retain(|w| w.1 == MUSIC);
        if self.session.take().is_some() {
            self.update_music();
            for job in self.deferred.drain(..) {
                let _ = self.tx.send(job);
            }
        }
    }

    /// Begin a turn, letting chat choose the clip first when that is on.
    fn begin_turn(&mut self) {
        let offer = self.opts.chat_picks && self.chat_live() && self.session.as_ref().is_some_and(|s| s.mode == Mode::Show);
        if offer {
            let pool = self.pool();
            let choices = pick(&pool, pool.len().min(3), Order::Random, self.opts.fresh_bias, &self.seen, &mut self.rng);
            let now = self.now();
            if let (true, Some(s)) = (choices.len() > 1, &mut self.session) {
                s.choices = choices;
                s.ballot = Ballot::new(now);
                s.clip = None;
                s.take = None;
                s.votes.clear();
                s.error = None;
                s.host_line.clear();
                self.mixer.stop(MAIN);
                self.set_phase(Phase::Choosing);
                return;
            }
        }
        self.load_turn();
    }

    /// Votes chat has cast for each offered clip.
    pub fn tally(&self) -> Vec<usize> {
        let Some(s) = &self.session else { return Vec::new() };
        let mut t = vec![0; s.choices.len()];
        for &v in s.ballot.votes.values() {
            if let Some(n) = t.get_mut(v as usize) {
                *n += 1;
            }
        }
        t
    }

    fn choose(&mut self) {
        let t = self.tally();
        let top = t.iter().copied().max().unwrap_or(0);
        let best: Vec<usize> = (0..t.len()).filter(|&i| t[i] == top).collect();
        if let (Some(&k), Some(s)) = (best.get(self.rng.below(best.len())), &mut self.session) {
            let turn = s.turn;
            s.queue[turn] = s.choices[k];
            s.choices.clear();
        }
        self.load_turn();
    }

    fn load_turn(&mut self) {
        self.generation += 1;
        self.stop_recording();
        self.mixer.stop(MAIN);
        let Some(s) = &mut self.session else { return };
        let Some(id) = s.current() else { return };
        s.clip = None;
        s.take = None;
        s.votes.clear();
        s.error = None;
        s.host_line.clear();
        s.after_listen = false;
        s.seen_result = false;
        let g = self.generation;
        self.set_phase(Phase::Loading);
        let Some((p, c)) = self.clip(id) else {
            self.quit();
            self.message = tr(NO_CLIPS).into();
            return;
        };
        let (path, c, max) = (p.path(&c.file), c.clone(), self.opts.max_length);
        let max = if self.session.as_ref().is_some_and(Session::is_dub) { clips::MAX_CLIP_SECONDS } else { max };
        self.spawn(move || Job::Clip(g, path.ok_or(clips::CLIP_UNREADABLE).and_then(|p| load_clip(&p, &c, id, max))));
    }

    pub fn listen(&mut self) {
        let Some(s) = &self.session else { return };
        if !matches!(s.phase, Phase::Ready | Phase::Result) {
            return;
        }
        let Some(a) = s.clip.as_ref().map(|c| c.audio.clone()) else { return };
        let back = s.phase == Phase::Result;
        if let Some(s) = &mut self.session {
            s.after_listen = back;
        }
        self.play(MAIN, a, gain(self.opts.clip_volume));
        self.set_phase(Phase::Listening);
    }

    pub fn replay(&mut self) {
        let Some(s) = &mut self.session else { return };
        let Some(a) = s.take.as_ref().map(|t| t.audio.clone()) else { return };
        if s.phase != Phase::Result {
            return;
        }
        s.after_listen = true;
        self.play(MAIN, a, gain(self.opts.take_volume));
        self.set_phase(Phase::Replay);
    }

    pub fn can_record(&self) -> bool {
        let Some(s) = &self.session else { return false };
        match s.phase {
            Phase::Ready => true,
            Phase::Listening => !s.after_listen,
            Phase::Result => s.mode != Mode::Show || self.opts.retakes,
            _ => false,
        }
    }

    pub fn record(&mut self) {
        if !self.can_record() {
            return;
        }
        self.mixer.stop(MAIN);
        self.mixer.stop(EFFECTS);
        self.waiting.retain(|w| w.1 == MUSIC);
        if let Some(s) = &mut self.session {
            s.error = None;
            s.after_listen = false;
            s.seen_result = false;
            if s.phase == Phase::Result && s.mode == Mode::Show {
                let seat = s.seat();
                let got = s.votes.iter().filter(|v| **v).count() as u32;
                s.players[seat].points = s.players[seat].points.saturating_sub(got);
                s.players[seat].scores.pop();
            }
            s.take = None;
            s.votes.clear();
            s.host_line.clear();
        }
        // Open the microphone early so slow devices are ready in time.
        if !self.offline {
            let Some(dev) = self.input.clone() else {
                self.message = tr("No input device is selected.").into();
                self.set_phase(Phase::Ready);
                return;
            };
            self.engine.set_input_boost(self.boost);
            self.engine.raw_input = self.raw;
            match self.engine.start(&dev) {
                Ok(src) => {
                    self.source = Some(src);
                    self.record_rate = self.engine.sample_rate;
                }
                Err(e) => {
                    self.message = tr(&e).into();
                    self.set_phase(Phase::Ready);
                    return;
                }
            }
        }
        self.live.clear();
        if self.opts.countdown >= 0.3 {
            self.play(EFFECTS, sound(clips::countdown(self.opts.countdown)), gain(self.opts.effect_volume));
            self.set_phase(Phase::Countdown);
        } else {
            self.begin_recording();
        }
    }

    fn begin_recording(&mut self) {
        self.mixer.stop(EFFECTS);
        if let Some(src) = &mut self.source {
            src.wipe();
        }
        self.recording.zeroize();
        self.live.clear();
        let monitor = self.session.as_ref().filter(|s| s.mode == Mode::Freestyle).and_then(|s| {
            let sc = s.scene.as_ref()?;
            let b = gain(self.opts.backing_volume);
            if !s.cast.is_empty() {
                let pack = self.packs.get(s.queue.first()?.0)?;
                return Some((sound(mix_scene(pack, sc, &HashMap::new(), &s.cast, b, 0.0)), 1.0));
            }
            sc.backing.clone().or_else(|| self.opts.dub_monitor.then(|| sc.original.clone())).map(|a| (a, b))
        });
        if let Some((a, g)) = monitor {
            self.play(MAIN, a, g);
        }
        self.set_phase(Phase::Recording);
    }

    /// Seconds of recording allowed for this turn.
    pub fn record_limit(&self) -> f64 {
        let Some(s) = &self.session else { return 0.0 };
        if s.mode == Mode::Freestyle {
            return s.scene.as_ref().map_or(0.0, |sc| sc.length);
        }
        let len = s.clip.as_ref().map_or(0.0, |c| secs(&c.audio));
        if s.mode == Mode::Dub { len + 0.5 } else { len + self.opts.extra_time.clamp(0.0, 10.0) }
    }

    /// Feed samples into the current recording.
    pub fn feed(&mut self, x: &[f32], rate: u32) {
        self.record_rate = rate.max(1);
        self.recording.extend_from_slice(x);
        let block = (self.record_rate as usize / 25).max(1);
        while (self.live.len() + 1) * block <= self.recording.len() {
            let a = self.live.len() * block;
            self.live.push(self.recording[a..a + block].iter().fold(0.0f32, |m, v| m.max(v.abs())));
        }
    }

    fn drain(&mut self) {
        let Some(src) = &mut self.source else { return };
        let n = src.drain_into(&self.engine.history);
        if n > 0 && self.phase() == Some(Phase::Recording) {
            let x = self.engine.history.read_latest(Some(n));
            self.feed(&x, self.engine.sample_rate);
        }
    }

    fn stop_recording(&mut self) {
        self.engine.stop();
        self.source = None;
        self.engine.clear();
    }

    pub fn finish_recording(&mut self) {
        if self.phase() != Some(Phase::Recording) {
            return;
        }
        self.drain();
        self.stop_recording();
        self.mixer.stop(MAIN);
        let rec = std::mem::take(&mut self.recording);
        let rate = self.record_rate;
        let delay = (self.opts.mic_delay.clamp(0.0, 1.0) * CLIP_RATE as f64) as usize;
        let g = self.generation;
        let Some(s) = &mut self.session else { return };
        if s.mode == Mode::Freestyle {
            let mut x = clips::resample(&rec, rate, CLIP_RATE);
            x.drain(..delay.min(x.len()));
            clips::normalize(&mut x);
            s.freestyle = Some(sound(x));
            self.set_phase(Phase::Finished);
            return;
        }
        let Some(c) = &s.clip else { return };
        let (f, len, dub) = (c.features.clone(), c.audio.len(), s.mode == Mode::Dub);
        let (gate, j) = (self.gate, self.opts.judging);
        self.set_phase(Phase::Judging);
        self.spawn(move || {
            let mut r = clips::judge(&f, &rec, rate, gate, &j);
            if dub {
                // Keep dubbed lines in step with the picture.
                let mut x = clips::resample(&rec, rate, CLIP_RATE);
                x.drain(..delay.min(x.len()));
                x.truncate(len + CLIP_RATE as usize / 2);
                clips::normalize(&mut x);
                r = Ok(match r {
                    Ok((f, s, _)) => (f, s, x),
                    Err(_) => (Features::default(), Score::default(), x),
                });
            }
            Job::Take(g, r.map(|(features, score, a)| Take { audio: sound(a), features, score }))
        });
    }

    /// The main action for the current phase, bound to Space.
    pub fn primary(&mut self) {
        let Some(s) = &self.session else { return };
        match s.phase {
            Phase::Intro => self.begin_turn(),
            Phase::Choosing => self.choose(),
            Phase::Ready => self.record(),
            Phase::Listening if !s.after_listen => self.record(),
            Phase::Listening | Phase::Replay => self.end_playback(),
            Phase::Recording => self.finish_recording(),
            Phase::Voting => self.reveal(),
            Phase::Result if s.mode == Mode::Practice => self.record(),
            Phase::Result => self.next(),
            Phase::Watching => self.end_playback(),
            Phase::Finished if s.is_dub() => self.watch(),

            _ => {}
        }
    }

    fn end_playback(&mut self) {
        self.mixer.stop(MAIN);
        let Some(s) = &self.session else { return };
        let (phase, back, mode) = (s.phase, s.after_listen, s.mode);
        match phase {
            Phase::Watching => self.set_phase(Phase::Finished),
            _ if back => {
                self.set_phase(Phase::Result);
                if let Some(s) = &mut self.session {
                    s.seen_result = true;
                    s.revealed = s.votes.len();
                }
            }
            Phase::Replay if mode == Mode::Show => self.after_take(),
            _ => self.set_phase(Phase::Ready),
        }
    }

    /// Viewers assigned to judges.
    fn panel_voters(&self) -> Vec<String> {
        let Some(p) = self.chosen_ref(Kind::Judges) else { return Vec::new() };
        let mut v: Vec<String> = p.judges.iter().take(MAX_JUDGES).filter_map(|j| chat::channel_name(j.props.text("voter"))).collect();
        v.sort();
        v.dedup();
        v
    }

    /// Only assigned viewers vote, so everyone else is ignored.
    fn panel_only(&self) -> bool {
        self.voting() == Voting::Judges
    }

    fn after_take(&mut self) {
        let now = self.now();
        if self.chat_live() && (!self.panel_only() || !self.panel_voters().is_empty()) {
            if let Some(s) = &mut self.session {
                s.ballot = Ballot::new(now);
            }
            self.set_phase(Phase::Voting);
        } else {
            if self.twitch {
                self.message = tr(CHAT_FALLBACK).into();
            }
            self.reveal();
        }
    }

    fn reveal(&mut self) {
        let panel = self.chosen(Kind::Judges);
        let host = self.chosen(Kind::Host);
        let strict: Vec<f32> = panel.judges.iter().take(MAX_JUDGES).map(|j| j.props.num("strictness", 0.0) as f32).collect();
        let Some(s) = &mut self.session else { return };
        let Some(score) = s.take.as_ref().map(|t| t.score.total) else { return };
        let mut votes = judge_votes(score, &strict, &mut self.rng);
        let mut shown = score;
        if s.phase == Phase::Voting {
            let seats: Vec<Option<String>> = panel.judges.iter().take(votes.len()).map(|j| chat::channel_name(j.props.text("voter"))).collect();
            if self.twitch || self.opts.voting != Voting::Judges {
                // The crowd fills the open seats and assigned viewers speak for their own judge.
                let crowd: Vec<u32> = s.ballot.votes.iter().filter(|(u, _)| !seats.iter().flatten().any(|v| v == *u)).map(|(_, v)| *v).collect();
                let avg = if crowd.is_empty() { s.ballot.average() } else { Some(crowd.iter().sum::<u32>() as f32 / crowd.len() as f32) };
                if let Some(avg) = avg {
                    let yes = (avg / 5.0 * votes.len() as f32).round() as usize;
                    votes = (0..votes.len()).map(|i| i < yes).collect();
                    shown = (avg * 20.0).round().min(96.0) as u32;
                }
            }
            for (i, seat) in seats.iter().enumerate() {
                if let Some(v) = seat.as_ref().and_then(|u| s.ballot.votes.get(u)) {
                    votes[i] = *v >= 3;
                }
            }
        }
        s.rating = rating(&votes, shown);
        let seat = s.seat();
        s.players[seat].points += votes.iter().filter(|v| **v).count() as u32;
        s.players[seat].scores.push(score);
        s.host_line = host.line(3 + s.rating, &s.players[seat].name, score);
        let reaction = [host.file(EVENT_SOUNDS[3 + s.rating]), s.players[seat].pack.file(EVENT_SOUNDS[3 + s.rating])];
        s.votes = votes.clone();
        s.revealed = 0;
        self.set_phase(Phase::Result);

        // One sound per approving judge, then the reactions.
        let mut track: Vec<f32> = Vec::new();
        let mut k = 0;
        for (i, _) in votes.iter().enumerate().filter(|(_, v)| **v) {
            let at = REVEAL_STEP * (i + 1) as f64;
            let voice = self.cached(panel.path(panel.judges[i].props.text("voice")));
            if panel.flag("blips") || voice.is_none() {
                let blip = panel.judges.get(k).and_then(|j| panel.path(j.props.text("blip")));
                let b = self.cached(blip).unwrap_or_else(|| sound(clips::beep(440.0 * 2f32.powf([0., 2., 4., 7., 9.][k % 5] / 12.0), 0.25)));
                clips::mix_into(&mut track, &b, at, 1.0);
            }
            if let Some(v) = voice {
                clips::mix_into(&mut track, &v, at, 1.0);
            }
            k += 1;
        }
        let mut at = REVEAL_STEP * (votes.len() + 1) as f64;
        for r in reaction {
            if let Some(a) = self.cached(r) {
                clips::mix_into(&mut track, &a, at, 1.0);
                at += secs(&a);
            }
        }
        if !track.is_empty() {
            clips::limit(&mut track);
            self.play(EFFECTS, sound(track), gain(self.opts.effect_volume));
        }
    }

    pub fn next(&mut self) {
        if self.session.as_ref().is_some_and(|s| s.mode == Mode::Freestyle) {
            return;
        }
        self.mixer.stop(EFFECTS);
        let Some(s) = &mut self.session else { return };
        s.turn += 1;
        if s.turn < s.queue.len() {
            self.begin_turn();
            return;
        }
        match s.mode {
            Mode::Practice => {
                s.turn = 0;
                self.load_turn();
            }
            Mode::Show => self.finish_show(),
            _ => {
                s.turn = s.queue.len() - 1;
                self.mixer.stop(MAIN);
                self.set_phase(Phase::Finished);
            }
        }
    }

    pub fn goto(&mut self, turn: usize) {
        if let Some(s) = &mut self.session {
            if turn < s.queue.len() {
                s.turn = turn;
                self.load_turn();
            }
        }
    }

    fn finish_show(&mut self) {
        let host = self.chosen(Kind::Host);
        let judges = self.chosen(Kind::Judges).judges.len().max(1) as f64;
        let goal = self.opts.goal;
        self.mixer.stop(MAIN);
        let Some(s) = &mut self.session else { return };
        let mut winners = s.winners();
        if s.players.len() == 1 {
            let avg = s.players[0].points as f64 / s.rounds().max(1) as f64 * 5.0 / judges;
            if avg < goal {
                winners.clear();
            }
        }
        let names = if winners.is_empty() { s.players[0].name.clone() } else { winners.iter().map(|&i| s.players[i].name.clone()).collect::<Vec<_>>().join(", ") };
        let ev = if winners.is_empty() { 2 } else { 1 };
        s.host_line = host.line(ev, &names, 0);
        s.rating = if winners.is_empty() { 0 } else { 5 };
        let mut sounds = vec![host.file(EVENT_SOUNDS[ev])];
        for (i, p) in s.players.iter().enumerate() {
            sounds.push(p.pack.file(EVENT_SOUNDS[if winners.contains(&i) { 1 } else { 2 }]));
        }
        self.set_phase(Phase::Finished);
        for f in sounds {
            self.effect(f, EFFECTS, gain(self.opts.effect_volume), None);
        }
    }

    // -------------------------------------------------------------- dubbing

    pub fn finish_dub(&mut self) {
        self.generation += 1;
        self.stop_recording();
        self.mixer.stop(MAIN);
        self.set_phase(Phase::Finished);
    }

    pub fn dub_mix(&self) -> Option<Vec<f32>> {
        let s = self.session.as_ref()?;
        let sc = s.scene.as_ref()?;
        let (b, v) = (gain(self.opts.backing_volume), gain(self.opts.take_volume));
        if let Some(f) = &s.freestyle {
            if s.cinema {
                return Some(f.to_vec());
            }
            let mut out = Vec::new();
            if !s.cast.is_empty() {
                // Other characters keep their own voices.
                out = mix_scene(self.packs.get(s.queue.first()?.0)?, sc, &HashMap::new(), &s.cast, b, v);
            } else if let Some(back) = &sc.backing {
                clips::mix_into(&mut out, back, 0.0, b);
            }
            clips::mix_into(&mut out, f, 0.0, v);
            clips::limit(&mut out);
            return Some(out);
        }
        let pack = self.packs.get(s.queue.first()?.0)?;
        Some(mix_scene(pack, sc, &s.dubs, &s.cast, b, v))
    }

    pub fn watch(&mut self) {
        if let Some(a) = self.dub_mix() {
            self.play(MAIN, sound(a), 1.0);
            self.set_phase(Phase::Watching);
        }
    }

    fn dub_dir(&self) -> Option<PathBuf> {
        let p = self.packs.get(self.focus?)?;
        p.saved().then(|| self.root.join("dubs").join(Self::key(p)))
    }

    pub fn keep_dub(&mut self) {
        let Some(i) = self.session.as_ref().and_then(|s| s.queue.first()).map(|c| c.0) else { return };
        let Some(a) = self.dub_mix() else { return };
        self.focus = Some(i);
        if !self.packs[i].saved() {
            self.keep_pack(i);
        }
        let path = self.stamped(&format!("dubs/{}", self.pack_key(i)), &self.packs[i].name);
        self.keep(&path, &a);
        self.refresh_dubs();
    }

    pub fn refresh_dubs(&mut self) {
        self.saved_dubs = self
            .dub_dir()
            .and_then(|d| std::fs::read_dir(d).ok())
            .map(|r| r.flatten().map(|e| e.path()).filter(|p| clips::extension(p) == "wav").collect())
            .unwrap_or_default();
        self.saved_dubs.sort();
        self.saved_dubs.reverse();
    }

    /// Rewatch a saved dub over its scene.
    pub fn watch_saved(&mut self, path: &Path) {
        let Some(i) = self.focus else { return };
        let Ok(src) = clips::load_span(path, 0.0, MAX_SCENE_SECONDS) else {
            self.message = tr(clips::CLIP_UNREADABLE).into();
            return;
        };
        self.quit();
        let mut s = Session::new(Mode::Freestyle, vec![(i, 0)], Vec::new(), self.now());
        s.cinema = true;
        s.scene = Some(Scene { length: src.seconds(), original: sound(Vec::new()), backing: None, lines: Vec::new(), video: self.packs[i].file("video") });
        s.freestyle = Some(sound(src.samples));
        self.session = Some(s);
        self.update_music();
        self.play(MAIN, self.session.as_ref().and_then(|s| s.freestyle.clone()).unwrap_or_default(), 1.0);
        self.set_phase(Phase::Watching);
    }

    /// Video file and position that should be on screen now.
    pub fn video_at(&self) -> Option<(PathBuf, f64, bool)> {
        let s = self.session.as_ref()?;
        let moving = matches!(s.phase, Phase::Listening | Phase::Recording | Phase::Replay | Phase::Watching);
        let t = if moving { self.position() } else { 0.0 };
        if let Some(sc) = &s.scene {
            let v = sc.video.clone()?;
            if matches!(s.phase, Phase::Watching | Phase::Finished) || s.mode == Mode::Freestyle {
                return Some((v, t, moving));
            }
            let (_, c) = self.clip(s.current()?)?;
            return Some((v, c.first_time() + t, moving));
        }
        let c = s.clip.as_ref()?;
        let moving = moving && s.phase != Phase::Replay;
        Some((c.video.clone()?, c.start + if moving { t } else { 0.0 }, moving))
    }

    /// Seconds into the current playback or recording.
    pub fn position(&self) -> f64 {
        match self.phase() {
            Some(Phase::Recording) => self.elapsed(),
            Some(Phase::Listening | Phase::Replay | Phase::Watching) => self.mixer.position(MAIN).unwrap_or_else(|| self.elapsed()),
            _ => 0.0,
        }
    }

    // -------------------------------------------------------------- chat

    pub fn toggle_chat(&mut self) {
        if self.chat.take().is_none_or(|c| c.state() == chat::ChatState::Failed) {
            self.chat = Chat::connect(&self.opts.channel);
            if self.chat.is_none() {
                self.message = tr("Enter a valid Twitch channel name.").into();
            }
        }
    }

    pub fn hear(&mut self, m: chat::Message) {
        let now = self.now();
        match chat::parse_command(&m.text) {
            Some(chat::Command::Pack(url)) if self.opts.submissions => {
                if packs::link_host(&url).is_some() && self.offers.len() < 20 && !self.offers.iter().any(|o| o.0 == m.user || o.1 == url) {
                    self.offers.push((m.user, url));
                }
                return;
            }
            Some(chat::Command::Pick(k)) => {
                if let Some(s) = self.session.as_mut().filter(|s| s.phase == Phase::Choosing && k < s.choices.len()) {
                    s.ballot.cast(&m.user, k as u32, now);
                }
                return;
            }
            _ => {}
        }
        let voting = self.phase() == Some(Phase::Voting);
        if voting {
            let scored = self.voting() == Voting::ChatScore;
            let (pass, fail) = (packs::split_list(&self.opts.pass_words), packs::split_list(&self.opts.fail_words));
            if let Some(v) = chat::parse_vote(&m.text, scored, &pass, &fail) {
                if !self.panel_only() || self.panel_voters().contains(&m.user) {
                    if let Some(s) = &mut self.session {
                        s.ballot.cast(&m.user, v, now);
                    }
                    return;
                }
            }
        }
        let Some(s) = &self.session else { return };
        if matches!(s.phase, Phase::Countdown | Phase::Recording) {
            return;
        }
        let Some(p) = self.chosen_ref(Kind::Sounds) else { return };
        if now - self.last_trigger < p.num("cooldown") {
            return;
        }
        let hits = p.triggered(&m.text);
        if hits.is_empty() {
            return;
        }
        let files: Vec<_> = hits.iter().map(|&i| p.path(&p.sounds[i].file)).collect();
        let f = files[self.rng.below(files.len())].clone();
        self.last_trigger = now;
        if let Some(s) = &mut self.session {
            s.speaker = (m.user, now);
        }
        self.effect(f, EFFECTS, gain(self.opts.effect_volume), None);
    }

    // -------------------------------------------------------------- loop

    fn handle(&mut self, job: Job) {
        match job {
            Job::Picked(what, files) => {
                self.picking = false;
                self.picked(what, files);
            }
            Job::Exported(r) => {
                self.worked();
                self.message = match r {
                    Ok(p) => trf("Saved to {0}", &[&p.display()]),
                    Err(e) => tr(e).into(),
                };
            }
            Job::Submitted(user, want, r) => {
                self.worked();
                match r {
                    Ok(list) => {
                        self.message = trf("Packs imported: {0}", &[&list.len()]);
                        for mut p in list {
                            if p.text("authors").is_empty() {
                                p.props.set_text("authors", &user);
                                let _ = p.save();
                            }
                            let kind = p.kind;
                            self.add_pack(p);
                            let i = self.packs.len() - 1;
                            if kind == Kind::Clips {
                                self.toggle_pack(i);
                            } else if kind == Kind::Sounds && want == Kind::Sounds {
                                self.opts.chosen.insert(kind, self.pack_key(i));
                            }
                        }
                        self.refresh_dubs();
                    }
                    Err(e) => self.message = tr(e).into(),
                }
            }
            Job::Calm(calm) => self.opts.reduce_motion |= calm,
            Job::Downloaded(r) => {
                self.worked();
                match r {
                    Ok(list) => {
                        self.link.clear();
                        self.handle(Job::Imported(Ok(list)));
                    }
                    Err(e) => self.link_error = Some(e),
                }
            }
            Job::Imported(r) => {
                self.worked();
                match r {
                    Ok(list) => {
                        self.message = trf("Packs imported: {0}", &[&list.len()]);
                        let first = self.packs.len();
                        list.into_iter().for_each(|p| self.add_pack(p));
                        if let Some(i) = (first..self.packs.len()).find(|&i| self.packs[i].kind == Kind::Clips) {
                            self.toggle_pack(i);
                            self.refresh_dubs();
                        }
                        if self.tab == 1 && first < self.packs.len() {
                            self.edit_pack(first);
                        }
                    }
                    Err(e) => self.message = tr(e).into(),
                }
            }
            Job::Effect(key, a) => {
                self.decoding.remove(&key);
                let (now, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.waiting).into_iter().partition(|w| w.0 == key.0 && (w.1 == MUSIC) == key.1);
                self.effects.insert(key, a);
                self.waiting = later;
                for (p, ch, g, l) in now {
                    self.effect(Some(p), ch, g, l);
                }
                self.duck();
            }
            Job::Source(path, r) => {
                if self.editor.loading.as_ref() != Some(&path) {
                    return;
                }
                self.editor.loading = None;
                match r {
                    Ok(src) => {
                        let w = clips::peaks(&src.samples, 400);
                        self.editor.source = Some((path, src, w));
                        self.sync_range();
                    }
                    Err(e) => self.message = tr(e).into(),
                }
            }
            Job::Lines(path, r) if self.session.is_some() => self.deferred.push(Job::Lines(path, r)),
            Job::Lines(path, r) => {
                self.worked();
                let Some(i) = self.packs.iter().position(|p| p.file("video").as_ref() == Some(&path)) else { return };
                let p = &mut self.packs[i];
                match r {
                    Ok(lines) if !lines.is_empty() => {
                        let file = p.text("video").to_string();
                        p.clips.retain(|c| c.file != file);
                        for (k, (a, b)) in lines.into_iter().enumerate() {
                            p.clips.push(Clip { file: file.clone(), name: trf("Line {0}", &[&(k + 1)]), start: a, end: b, times: vec![a], ..Default::default() });
                        }
                        self.best.clear();
                        self.seen.clear();
                        self.store(i);
                        self.tidy();
                        if self.editor.pack == Some(i) {
                            self.edit_clip(0);
                        }
                    }
                    Ok(_) => self.message = tr(clips::CLIP_SILENT).into(),
                    Err(e) => self.message = tr(e).into(),
                }
            }
            Job::Scene(g, r) if g == self.generation => match r {
                Ok(sc) => {
                    let Some(s) = &mut self.session else { return };
                    s.queue.retain(|c| sc.lines.get(c.1).is_some_and(Option::is_some));
                    s.scene = Some(sc);
                    if s.queue.is_empty() {
                        self.quit();
                        self.message = tr(NO_LINES).into();
                    } else if s.mode == Mode::Freestyle {
                        self.set_phase(Phase::Ready);
                    } else {
                        self.load_turn();
                    }
                }
                Err(e) => {
                    self.quit();
                    self.message = tr(e).into();
                }
            },
            Job::Clip(g, r) if g == self.generation => match r {
                Ok(c) => {
                    self.seen.insert(c.clip);
                    let Some(s) = &mut self.session else { return };
                    s.clip = Some(c);
                    s.failures = 0;
                    self.set_phase(Phase::Ready);
                    if self.opts.autoplay {
                        self.listen();
                    }
                }
                Err(e) => {
                    self.message = tr(e).into();
                    let Some(s) = &mut self.session else { return };
                    s.failures += 1;
                    s.error = Some(e);
                    let bad = s.current();
                    if s.failures < s.queue.len().min(8) && s.queue.iter().any(|c| Some(*c) != bad) {
                        // Swap in another clip so the show keeps its length.
                        let spare = s.queue.iter().cycle().skip(s.turn + 1).take(s.queue.len()).copied().find(|c| Some(*c) != bad);
                        if let Some(c) = spare {
                            let t = s.turn;
                            s.queue[t] = c;
                            // Later turns skip the broken clip too.
                            for q in &mut s.queue[t + 1..] {
                                if Some(*q) == bad {
                                    *q = c;
                                }
                            }
                            let n = s.failures;
                            self.load_turn();
                            if let Some(s) = &mut self.session {
                                s.failures = n;
                            }
                        }
                    } else {
                        self.quit();
                    }
                }
            },
            Job::Take(g, r) if g == self.generation => match r {
                Ok(t) => {
                    let Some(s) = &mut self.session else { return };
                    let Some(id) = s.current() else { return };
                    let best = self.best.entry(id).or_insert(0);
                    *best = (*best).max(t.score.total);
                    let (mode, audio, total) = (s.mode, t.audio.clone(), t.score.total);
                    let name = s.players.get(s.seat()).map(|p| p.name.clone()).unwrap_or_default();
                    if mode == Mode::Dub {
                        s.dubs.insert(id.1, audio.clone());
                        s.kept = false;
                    }
                    s.take = Some(t);
                    if self.opts.auto_save && mode != Mode::Dub {
                        let title = self.clip(id).map(|(_, c)| c.title().to_string()).unwrap_or_default();
                        let path = self.stamped("recordings", &format!("{name} {title} {total}"));
                        self.write_wav(&path, &audio);
                    }
                    if mode == Mode::Show {
                        if self.opts.replay_take {
                            self.play(MAIN, audio, gain(self.opts.take_volume));
                            self.set_phase(Phase::Replay);
                        } else {
                            self.after_take();
                        }
                    } else {
                        self.set_phase(Phase::Result);
                    }
                }
                Err(e) => {
                    if let Some(s) = &mut self.session {
                        s.error = Some(e);
                    }
                    self.set_phase(Phase::Ready);
                }
            },
            _ => {}
        }
    }

    /// Advance the game. Returns true while something is in motion.
    pub fn tick(&mut self) -> bool {
        while let Ok(job) = self.rx.try_recv() {
            self.handle(job);
        }
        if !self.open {
            return false;
        }
        for m in self.chat.as_ref().map(Chat::poll).unwrap_or_default() {
            self.hear(m);
        }
        self.drain();
        let t = self.elapsed();
        let now = self.now();
        if let Some(s) = &mut self.session {
            let playing = |len: f64, m: &Mixer| t > len + 1.0 || (t > 0.15 && m.position(MAIN).is_none() && (m.is_open() || t >= len));
            match s.phase {
                Phase::Listening => {
                    let len = s.clip.as_ref().map_or(0.0, |c| secs(&c.audio));
                    if playing(len, &self.mixer) {
                        self.end_playback();
                    }
                }
                Phase::Replay => {
                    let len = s.take.as_ref().map_or(0.0, |c| secs(&c.audio));
                    if playing(len, &self.mixer) {
                        self.end_playback();
                    }
                }
                Phase::Watching => {
                    let len = s.scene.as_ref().map_or(0.0, |c| c.length);
                    if playing(len, &self.mixer) {
                        self.end_playback();
                    }
                }
                Phase::Countdown => {
                    if t >= self.opts.countdown {
                        self.begin_recording();
                    }
                }
                Phase::Recording => {
                    if self.engine.health() == Health::Disconnected {
                        let why = self.engine.last_error().unwrap_or_else(|| crate::capture::MIC_GONE.into());
                        self.message = tr(&why).into();
                        if s.mode == Mode::Freestyle && !self.recording.is_empty() {
                            // Keep what was recorded of a long take.
                            self.finish_recording();
                            return true;
                        }
                        self.stop_recording();
                        self.recording.zeroize();
                        self.mixer.stop(MAIN);
                        self.set_phase(Phase::Ready);
                    } else if t >= self.record_limit() {
                        self.finish_recording();
                    }
                }
                Phase::Choosing => {
                    if s.ballot.closed(now, self.opts.pick_seconds, self.opts.vote_limit as usize, self.opts.vote_idle) {
                        self.choose();
                    }
                }
                Phase::Voting => {
                    let mut limit = self.opts.vote_limit as usize;
                    let voters = if self.panel_only() { self.panel_voters().len() } else { 0 };
                    if voters > 0 {
                        limit = if limit > 0 { limit.min(voters) } else { voters };
                    }
                    if self.session.as_ref().is_some_and(|s| s.ballot.closed(now, self.opts.vote_seconds, limit, self.opts.vote_idle)) {
                        self.reveal();
                    }
                }
                Phase::Result => s.revealed = if s.seen_result { s.votes.len() } else { ((t / REVEAL_STEP) as usize).min(s.votes.len()) },
                _ => {}
            }
        }
        let active = self.session.as_ref().is_some_and(|s| !matches!(s.phase, Phase::Ready | Phase::Finished | Phase::Intro) && !(s.phase == Phase::Result && t > 3.0));
        active || self.busy || self.picking || self.editor.loading.is_some() || !self.waiting.is_empty() || self.chat.is_some() || self.mixer.position(MAIN).is_some()
    }
}

pub const REVEAL_STEP: f64 = 0.35;
