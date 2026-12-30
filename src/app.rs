//! Application state and the capture, playback and persistence flows.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;

use crate::capture;
use crate::audio::{self, AudioEngine, DeviceList, Health};
use crate::dsp::{
    format_summary, midi_to_hz, AnalysisFrame, AnalysisWorker, DetectionParams, Intonation, PhraseTracker, SessionStats,
    StatsSnapshot, PITCH_MAX, PITCH_MIN, SPECTROGRAM_CEILINGS,
};
use crate::playback::{ReplayPlayer, ToneGenerator, DEFAULT_RETENTION, REPLAY_LENGTHS, RETENTION_CHOICES};
use crate::i18n::{self, n0, tr, trf, Lang};
use crate::prompts;
use crate::storage::{self, Settings, SettingsStore};
use crate::themes::{self, Theme, THEMES};
use crate::training::{quick_check, Bands, DrillStepper, Glide, BAND_NAMES, TONE_PRESETS};
use crate::ui::harmonics::HarmonicsView;
use crate::ui::pitch_view::PitchView;
use crate::ui::spectrogram::SpectrogramView;
use crate::ui::spectrum::SpectrumRibbon;
use crate::ui::widgets::{brightness_pos, histogram_bars, LevelMeter, Marker, PitchGauge, ProgressRing, HIST_BARS};

const GAP_SECONDS: f64 = 0.2;
const LOW_SIGNAL_SECONDS: f64 = 3.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Pitch,
    Spectrogram,
    Harmonics,
}

impl View {
    pub const ALL: [View; 3] = [View::Pitch, View::Spectrogram, View::Harmonics];
    pub const NAMES: [&'static str; 3] = ["Pitch", "Spectrogram", "Harmonics"];
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Drawer {
    Prompts,
    Settings,
    History,
    Training,
    Shortcuts,
}

#[derive(Clone, Copy, Debug)]
pub struct Detection {
    pub gate: f64,
    pub confidence: f64,
    pub smoothing: bool,
    pub window: f64,
    pub octave_guard: bool,
}

pub struct App {
    pub theme: usize,
    pub engine: AudioEngine,
    pub tone: ToneGenerator,
    pub replay: ReplayPlayer,
    pub inputs: DeviceList,
    pub outputs: DeviceList,
    pub input: Option<usize>,
    pub output: Option<usize>,
    worker: Option<AnalysisWorker>,
    params: Arc<DetectionParams>,
    pub detection: Detection,

    pub stats: SessionStats,
    pub snap: StatsSnapshot,
    pub intonation: Intonation,
    pub hist: [u64; HIST_BARS],
    stats_dirty: bool,
    last_stats: f64,
    pub phrases: PhraseTracker,

    pub bands: Bands,
    pub glide: Glide,
    pub notes: String,
    pub check_text: String,

    pub view: View,
    pub paused: bool,
    pub pitch: PitchView,
    pub spectrogram: SpectrogramView,
    pub harmonics: HarmonicsView,
    pub spectrum: SpectrumRibbon,
    pub meter: LevelMeter,
    pub gauge: PitchGauge,
    pub ring: ProgressRing,
    pub cents: Marker,
    pub brightness: Marker,

    pub clock: f64,
    pub last_frame_t: f64,
    last_arrival: Instant,
    gap_offset: f64,
    pub latest: Option<AnalysisFrame>,
    last_voiced: Option<AnalysisFrame>,
    pub shown: Option<AnalysisFrame>,
    pub replaying: bool,
    quiet_since: Option<f64>,
    pub low_signal: Option<&'static str>,
    health_clock: f32,
    seen_xruns: u64,
    xrun_until: f64,
    pub health: Option<(String, bool)>,

    pub ignore_bleed: bool,
    pub retention: f64,
    stopped_at: Option<Instant>,
    pub ui_scale: f32,
    pub progress_metric: usize,
    pub language: Lang,
    /// Saved session whose note is being edited, and the draft text.
    pub editing_note: Option<(usize, String)>,

    pub tone_volume: f64,
    pub tone_preset: Option<usize>,

    pub drawer: Option<Drawer>,
    pub prompt_tab: usize,
    pub prompt_size: f32,
    pub custom_script: String,
    pub stepper: DrillStepper,

    pub store: SettingsStore,
    pub confirm_wipe: bool,
    pub error: Option<(String, String)>,
    pub status: String,
    started: Instant,
    last_tick: Instant,
    shut_down: bool,

    pub game: crate::game::Game,
    pub game_assets: crate::ui::game_stage::Assets,
    /// Whether the game's pictures or video are still moving.
    pub game_moving: bool,
    pub updater: crate::update::Updater,
    reconnect: Option<Reconnect>,
    /// When the last reconnect succeeded and how many tries it took.
    reconnected: Option<(f64, u32)>,
}

/// Waiting for a lost microphone to come back.
struct Reconnect {
    device: String,
    since: f64,
    next: f64,
    tries: u32,
    scan: Option<std::sync::mpsc::Receiver<(DeviceList, DeviceList)>>,
}

/// How long to wait for a lost microphone.
pub const RECONNECT_SECONDS: f64 = 120.0;

impl App {
    pub fn new(config_dir: Option<PathBuf>, scan_devices: bool) -> Self {
        let mut app = Self {
            theme: 0,
            engine: AudioEngine::new(),
            tone: ToneGenerator::default(),
            replay: ReplayPlayer::default(),
            inputs: DeviceList::default(),
            outputs: DeviceList::default(),
            input: None,
            output: None,
            worker: None,
            params: Arc::default(),
            detection: Detection { gate: -50.0, confidence: 0.8, smoothing: true, window: 5.0, octave_guard: false },
            stats: SessionStats::default(),
            snap: StatsSnapshot::default(),
            intonation: Intonation::default(),
            hist: [0; HIST_BARS],
            stats_dirty: true,
            last_stats: 0.0,
            phrases: PhraseTracker::default(),
            bands: Bands::default(),
            glide: Glide::default(),
            notes: String::new(),
            check_text: String::new(),
            view: View::Pitch,
            paused: false,
            pitch: PitchView::default(),
            spectrogram: SpectrogramView::default(),
            harmonics: HarmonicsView::default(),
            spectrum: SpectrumRibbon::default(),
            meter: LevelMeter::default(),
            gauge: PitchGauge::default(),
            ring: ProgressRing::default(),
            cents: Marker::default(),
            brightness: Marker::default(),
            clock: 0.0,
            last_frame_t: 0.0,
            last_arrival: Instant::now(),
            gap_offset: 0.0,
            latest: None,
            last_voiced: None,
            shown: None,
            replaying: false,
            quiet_since: None,
            low_signal: None,
            health_clock: 0.0,
            seen_xruns: 0,
            xrun_until: 0.0,
            health: None,
            ignore_bleed: true,
            retention: DEFAULT_RETENTION,
            stopped_at: None,
            ui_scale: 1.0,
            progress_metric: 0,
            language: Lang::En,
            editing_note: None,
            tone_volume: 20.0,
            tone_preset: None,
            drawer: None,
            prompt_tab: 0,
            prompt_size: 17.0,
            custom_script: String::new(),
            stepper: DrillStepper::default(),
            store: SettingsStore::new(config_dir),
            confirm_wipe: false,
            error: None,
            status: "Ready. All audio is processed locally and kept only in memory.".into(),
            started: Instant::now(),
            last_tick: Instant::now(),
            shut_down: false,
            game: crate::game::Game::new(crate::packs::library_dir()),
            game_assets: Default::default(),
            game_moving: false,
            updater: crate::update::Updater::new(Path::new("")),
            reconnect: None,
            reconnected: None,
        };
        app.updater = crate::update::Updater::new(&app.store.directory);
        if scan_devices {
            app.language = Lang::system();
            app.populate_devices();
        }
        if app.store.enabled {
            if let Some(s) = app.store.load() {
                app.restore(s);
            }
        }
        i18n::set(app.language);
        app.relabel_devices();
        app.status = tr(&app.status).to_string();
        app.load_drill();
        app.update_stats();
        app.run_check();
        app
    }

    pub fn set_language(&mut self, lang: Lang) {
        self.language = lang;
        i18n::set(lang);
        self.relabel_devices();
        self.load_drill();
        self.run_check();
        self.status = trf("Language set to {0}.", &[&lang.name()]);
    }

    pub fn t(&self) -> &'static Theme {
        &THEMES[self.theme]
    }

    fn secs(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    pub fn time(&self) -> f32 {
        self.secs() as f32
    }

    fn fail(&mut self, title: &str, msg: String) {
        let title = tr(title);
        let msg = tr(&msg).to_string();
        self.status = format!("{title}: {msg}");
        self.error = Some((title.into(), msg));
    }

    // ------------------------------------------------------------ devices

    fn relabel_devices(&mut self) {
        self.inputs.devices.iter_mut().chain(&mut self.outputs.devices).for_each(audio::AudioDevice::relabel);
    }

    fn populate_devices(&mut self) {
        fn refill(list: &mut DeviceList, sel: &mut Option<usize>, fresh: DeviceList) {
            let prev = sel.and_then(|i| list.devices.get(i)).map(|d| d.name.clone());
            *list = fresh;
            *sel = prev.and_then(|n| list.devices.iter().position(|d| d.name == n)).or(list.default);
        }
        let (inputs, outputs) = audio::scan_devices();
        refill(&mut self.inputs, &mut self.input, inputs);
        refill(&mut self.outputs, &mut self.output, outputs);
    }

    pub fn refresh_devices(&mut self) {
        let was = self.engine.is_running();
        self.stop_listening();
        self.tone.close();
        self.replay.close();
        self.sync_playback();
        self.game.mixer.close();
        self.populate_devices();
        if self.game.open {
            self.game.set_output(self.output.and_then(|i| self.outputs.devices.get(i)).cloned());
            self.game.reopen_output();
        }
        if was {
            self.start_listening();
        }
    }

    pub fn select_input(&mut self, i: usize) {
        if self.input == Some(i) {
            return;
        }
        self.input = Some(i);
        self.cancel_reconnect();
        if self.engine.is_running() {
            self.stop_listening();
            self.start_listening();
        }
    }

    pub fn select_output(&mut self, i: usize) {
        if self.output == Some(i) {
            return;
        }
        let was = self.tone.is_playing();
        self.tone.close();
        self.replay.close();
        self.output = Some(i);
        self.sync_playback();
        if was {
            self.toggle_tone();
        }
    }

    // ------------------------------------------------------------ capture

    pub fn listening(&self) -> bool {
        self.worker.is_some()
    }

    pub fn toggle_listening(&mut self) {
        if self.listening() {
            self.stop_listening();
        } else if self.reconnect.is_some() {
            self.cancel_reconnect();
            self.status = tr("Stopped. Captured audio remains in memory for replay.").into();
        } else {
            self.start_listening();
        }
    }

    pub fn set_raw_input(&mut self, on: bool) {
        if self.engine.raw_input == on {
            return;
        }
        self.engine.raw_input = on;
        if self.engine.is_running() {
            self.stop_listening();
            self.start_listening();
        }
    }

    pub fn reconnecting(&self) -> bool {
        self.reconnect.is_some()
    }

    /// Keep looking for a lost microphone for a while.
    pub fn await_device(&mut self, device: String) {
        let now = self.secs();
        // A device that drops out again right away keeps using up its tries.
        let tries = self.reconnected.take().filter(|(at, _)| now - at < 20.0).map_or(0, |(_, t)| t);
        self.reconnect = Some(Reconnect { device, since: now, next: now + 1.0, tries, scan: None });
        self.health = Some((tr("● Microphone disconnected").into(), true));
        self.status = tr("The microphone stopped responding. Listening resumes when it comes back.").into();
    }

    fn cancel_reconnect(&mut self) {
        if self.reconnect.take().is_some() {
            self.health = None;
        }
    }

    fn try_reconnect(&mut self) {
        let now = self.secs();
        let Some(r) = &mut self.reconnect else { return };
        if now - r.since > RECONNECT_SECONDS || r.tries >= 5 {
            self.reconnect = None;
            self.status = tr("The microphone stopped responding. Reconnect it and press Refresh.").into();
            return;
        }
        let Some(rx) = &r.scan else {
            if now >= r.next {
                let (tx, rx) = std::sync::mpsc::channel();
                r.scan = Some(rx);
                let lang = self.language;
                let _ = std::thread::Builder::new().name("rescan".into()).spawn(move || {
                    i18n::set(lang);
                    let _ = tx.send(audio::scan_devices());
                });
            }
            return;
        };
        let (inputs, outputs) = match rx.try_recv() {
            Ok(l) => l,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(_) => Default::default(),
        };
        r.scan = None;
        r.next = now + 1.5;
        let Some(i) = inputs.devices.iter().position(|d| d.name == r.device) else { return };
        if self.replaying {
            return;
        }
        r.tries += 1;
        r.next = now + 3.0;
        let dev = inputs.devices[i].clone();
        let Ok(src) = self.engine.start(&dev) else { return };
        self.reconnected = Some((now, r.tries));
        self.reconnect = None;
        self.inputs = inputs;
        self.input = Some(i);
        if !self.tone.is_playing() {
            let prev = self.output.and_then(|i| self.outputs.devices.get(i)).map(|d| d.name.clone());
            self.output = prev.and_then(|n| outputs.devices.iter().position(|d| d.name == n)).or(outputs.default);
            self.outputs = outputs;
        }
        self.begin_analysis(Some(src));
        self.status = tr("Microphone reconnected. Listening again.").into();
    }

    // ------------------------------------------------------------ game

    /// Like [`Self::toggle_game`], but asks before throwing away game progress.
    pub fn request_game_toggle(&mut self) {
        if self.game.open && !self.game.request_leave(true) {
            self.drawer = None;
            return;
        }
        self.toggle_game();
    }

    pub fn toggle_game(&mut self) {
        self.drawer = None;
        if self.game.open {
            self.game.persist = self.store.enabled;
            self.game.leave();
            self.game_assets.clear();
            self.game_moving = false;
            self.status = tr("Ready. All audio is processed locally and kept only in memory.").into();
            return;
        }
        self.stop_listening();
        self.tone.close();
        self.replay.close();
        self.sync_playback();
        self.game.persist = self.store.enabled;
        self.game.input = self.input.and_then(|i| self.inputs.devices.get(i)).cloned();
        self.game.set_output(self.output.and_then(|i| self.outputs.devices.get(i)).cloned());
        self.status = tr("Clip Match is open. Takes stay in memory unless you save them.").into();
        self.game.enter();
    }

    fn step_game(&mut self) -> bool {
        let g = &mut self.game;
        g.persist = self.store.enabled;
        let input = self.input.and_then(|i| self.inputs.devices.get(i));
        if input.map(|d| &d.name) != g.input.as_ref().map(|d| &d.name) {
            g.input = input.cloned();
        }
        let output = self.output.and_then(|i| self.outputs.devices.get(i));
        if output.map(|d| &d.name) != g.output.as_ref().map(|d| &d.name) {
            g.set_output(output.cloned());
        }
        g.gate = self.detection.gate;
        g.boost = self.engine.input_boost();
        g.raw = self.engine.raw_input;
        if g.close_requested {
            g.close_requested = false;
            self.toggle_game();
            return true;
        }
        let moving = g.tick();
        if !g.message.is_empty() {
            let m = std::mem::take(&mut g.message);
            if m == tr(capture::MIC_BLOCKED) || m == tr(capture::MIC_BUSY) {
                self.fail("Microphone error", m);
            } else {
                g.notice = (m.clone(), g.now());
                self.status = m;
            }
        }
        moving || self.game_moving
    }

    pub fn start_listening(&mut self) {
        self.cancel_reconnect();
        self.reconnected = None;
        // A microphone plugged in after launch should work without a manual rescan.
        if cfg!(windows) && self.input.is_none() {
            self.populate_devices();
        }
        let Some(dev) = self.input.and_then(|i| self.inputs.devices.get(i)).cloned() else {
            self.fail("Microphone unavailable", "No input device is selected.".into());
            return;
        };
        match self.engine.start(&dev) {
            Ok(src) => self.begin_analysis(Some(src)),
            Err(e) => self.fail("Microphone error", e),
        }
    }

    pub fn begin_analysis(&mut self, src: Option<audio::CaptureSource>) {
        self.apply_detection();
        let w = AnalysisWorker::start(self.engine.history.clone(), src, self.engine.sample_rate, self.params.clone(), self.clock);
        self.status = trf(
            "Listening at {0} Hz · {1}-sample window · {2} ms hop",
            &[&self.engine.sample_rate, &w.window_size, &n0(w.hop_seconds * 1000.0)],
        );
        self.worker = Some(w);
        self.stopped_at = None;
        self.gap_offset = 0.0;
        self.last_frame_t = self.clock;
        self.last_arrival = Instant::now();
        self.quiet_since = None;
        self.seen_xruns = self.engine.overflow_count();
        self.xrun_until = 0.0;
        self.health = None;
    }

    fn drain_worker(&mut self) {
        let Some(mut w) = self.worker.take() else { return };
        let hop = w.hop_seconds;
        let mut last = None;
        while let Some(f) = w.next_frame() {
            self.consume(&f, hop);
            last = Some(f);
        }
        self.worker = Some(w);
        if let Some(f) = last {
            self.finish_batch(f);
        }
    }

    fn end_analysis(&mut self) {
        if let Some(w) = self.worker.as_mut() {
            w.stop();
            self.drain_worker();
            self.worker = None;
        }
        self.insert_gap();
        self.clock = self.last_frame_t + GAP_SECONDS;
    }

    fn insert_gap(&mut self) {
        let t = self.last_frame_t + 0.02;
        self.phrases.end_phrase();
        self.pitch.insert_gap(t);
        if !self.spectrogram.buffer.is_empty() {
            self.spectrogram.buffer.push_gap(t);
        }
    }

    pub fn stop_listening(&mut self) {
        self.cancel_reconnect();
        if !self.engine.is_running() && self.worker.is_none() {
            return;
        }
        self.engine.stop();
        self.end_analysis();
        self.health = None;
        self.latest = None;
        self.last_voiced = None;
        self.show_idle();
        self.pitch.set_now(self.last_frame_t);
        self.spectrogram.render(self.last_frame_t);
        self.status = tr("Stopped. Captured audio remains in memory for replay.").into();
        self.stopped_at = Some(Instant::now());
        if self.retention == 0.0 && !self.replaying {
            self.engine.clear();
            self.stopped_at = None;
            self.status = tr("Stopped. Captured audio was wiped from memory.").into();
        }
    }

    pub fn set_retention(&mut self, seconds: f64) {
        if RETENTION_CHOICES.iter().any(|c| c.0 == seconds) {
            self.retention = seconds;
        }
    }

    /// Seconds until the stopped recording is wiped, if a timer is running.
    pub fn retention_left(&self) -> Option<f64> {
        let at = self.stopped_at?;
        if self.retention < 0.0 || self.engine.history.available() == 0 {
            return None;
        }
        Some((self.retention - at.elapsed().as_secs_f64()).max(0.0))
    }

    fn expire_replay(&mut self) {
        if !self.listening() && !self.replaying && self.retention_left() == Some(0.0) {
            self.engine.clear();
            self.stopped_at = None;
            self.status = tr("Captured audio was wiped from memory after sitting idle.").into();
        }
    }

    pub fn apply_detection(&self) {
        let d = self.detection;
        self.params.noise_gate.store(d.gate as f32);
        self.params.confidence.store(d.confidence as f32);
        self.params.smoothing.store(d.smoothing, Ordering::Relaxed);
        self.params.smoothing_window.store(d.window as usize, Ordering::Relaxed);
        self.params.octave_guard.store(d.octave_guard, Ordering::Relaxed);
    }

    // ------------------------------------------------------------ views

    pub fn set_view(&mut self, v: View) {
        self.view = v;
        match v {
            View::Spectrogram => self.spectrogram.render(self.last_frame_t),
            View::Harmonics => {
                self.sync_harmonics();
                if !self.paused {
                    self.harmonics.snap();
                }
            }
            View::Pitch => self.pitch.set_now(self.last_frame_t),
        }
    }

    fn sync_harmonics(&mut self) {
        if self.paused {
            return;
        }
        let h = if self.replaying { None } else { self.latest.and_then(|f| f.harmonics) };
        self.harmonics.set(h);
        self.spectrum.harmonics = h.map(|h| h.freqs);
    }

    pub fn set_paused(&mut self, paused: bool) {
        if paused == self.paused {
            return;
        }
        if paused {
            self.pitch.set_now(self.last_frame_t);
            self.spectrogram.render(self.last_frame_t);
        }
        self.paused = paused;
        self.pitch.set_paused(paused);
        self.spectrogram.set_paused(paused);
        self.harmonics.set_paused(paused);
        if !paused {
            self.sync_harmonics();
            match self.latest.filter(|_| !self.replaying) {
                Some(f) => self.spectrum.set_column(f.spectrum.as_ref()),
                None => self.spectrum.silence(),
            }
            self.pitch.set_now(self.last_frame_t);
            self.spectrogram.render(self.last_frame_t);
        }
    }

    pub fn toggle_drawer(&mut self, d: Drawer) {
        self.drawer = if self.drawer == Some(d) { None } else { Some(d) };
        if self.drawer == Some(Drawer::Training) {
            self.run_check();
        }
    }

    pub fn run_check(&mut self) {
        self.check_text = quick_check(&self.bands, self.last_voiced.as_ref());
    }

    pub fn load_drill(&mut self) {
        match prompts::builtin(self.prompt_tab) {
            Some((_, text)) => self.stepper.set_text(text),
            None => self.stepper.set_text(&self.custom_script),
        }
    }

    pub fn drill_replay(&mut self) {
        if !self.replay.is_playing() && self.engine.buffered_seconds() > 0.0 {
            self.toggle_replay();
        }
    }

    // ------------------------------------------------------------ stats

    pub fn band_changed(&mut self) {
        self.stats_dirty = true;
    }

    pub fn reset_session(&mut self) {
        self.record_session();
        self.stats.reset();
        self.phrases.reset();
        self.pitch.clear();
        self.spectrogram.clear();
        self.harmonics.clear();
        self.last_voiced = None;
        self.update_stats();
        self.status = tr("Session stats reset.").into();
    }

    pub fn update_stats(&mut self) {
        let (lo, hi) = self.bands.target();
        self.snap = self.stats.snapshot(lo, hi);
        self.intonation = self.stats.intonation();
        self.hist = histogram_bars(&self.stats);
        self.ring.set(self.snap.in_target_pct);
        self.stats_dirty = false;
        self.last_stats = self.secs();
    }

    pub fn copy_summary(&mut self) -> Option<String> {
        if self.stats.count() == 0 {
            self.status = tr("Nothing to copy yet. Record some voiced audio first.").into();
            return None;
        }
        let (lo, hi) = self.bands.target();
        let (y, mo, d, h, mi, _) = storage::local_now();
        let when = format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}");
        self.status = tr("Session summary copied to the clipboard.").into();
        Some(format_summary(&self.stats.summary(lo, hi), &self.notes, &when))
    }

    pub fn export_csv(&mut self, path: Option<PathBuf>) -> Option<PathBuf> {
        if self.stats.count() == 0 {
            self.status = tr("Nothing to export yet. Record some voiced audio first.").into();
            return None;
        }
        let (lo, hi) = self.bands.target();
        let result = (|| {
            let path = match path {
                Some(p) => p,
                None => {
                    let dir = storage::export_dir();
                    std::fs::create_dir_all(&dir)?;
                    let (y, mo, d, h, mi, s) = storage::local_now();
                    dir.join(format!("session-{y:04}{mo:02}{d:02}-{h:02}{mi:02}{s:02}.csv"))
                }
            };
            self.stats.export_csv_in(&path, lo, hi, self.language)?;
            Ok::<_, std::io::Error>(path)
        })();
        match result {
            Ok(p) => {
                self.status = trf("Exported session metrics to {0}", &[&p.display()]);
                Some(p)
            }
            Err(e) => {
                self.fail("Export failed", e.to_string());
                None
            }
        }
    }

    // ------------------------------------------------------------ playback

    pub fn set_tone(&mut self, hz: f64, preset: Option<usize>) {
        self.tone.set_frequency(hz.clamp(PITCH_MIN, PITCH_MAX));
        self.tone_preset = preset;
    }

    pub fn apply_preset(&mut self, i: usize) {
        self.set_tone(midi_to_hz(TONE_PRESETS[i].1), Some(i));
    }

    pub fn set_tone_volume(&mut self, pct: f64) {
        self.tone_volume = pct.clamp(0.0, 60.0);
        self.tone.set_volume((self.tone_volume / 100.0) as f32);
    }

    pub fn tone_to_target(&mut self) {
        self.set_tone(self.bands.center(), None);
    }

    pub fn active_tone(&self) -> Option<f64> {
        self.tone.is_playing().then_some(self.tone.frequency)
    }

    pub fn toggle_tone(&mut self) {
        if self.tone.is_playing() {
            self.tone.stop();
        } else if self.replay.is_playing() {
            self.status = tr("Stop the replay before playing the reference tone.").into();
            return;
        } else {
            let Some(dev) = self.output.and_then(|i| self.outputs.devices.get(i)).cloned() else {
                self.fail("Tone error", "No output device is selected.".into());
                return;
            };
            if self.listening() {
                self.status = String::from(if self.ignore_bleed {
                    "Tone playing. Tone bleed is filtered, but headphones still give the cleanest reading."
                } else {
                    "Tone playing. Use headphones so the microphone doesn't pick it up."
                });
            self.status = tr(&self.status).to_string();
            }
            if let Err(e) = self.tone.play(&dev) {
                self.fail("Tone error", e);
            }
        }
        self.sync_playback();
    }

    pub fn set_replay_length(&mut self, s: f64) {
        if REPLAY_LENGTHS.contains(&s) {
            self.replay.length_seconds = s;
        }
    }

    pub fn toggle_replay(&mut self) {
        if self.replay.is_playing() {
            self.replay.stop();
            return;
        }
        let audio = self.engine.snapshot(Some(self.replay.length_seconds));
        if audio.is_empty() {
            self.status = tr("Nothing to replay yet. Start listening first.").into();
            return;
        }
        let Some(dev) = self.output.and_then(|i| self.outputs.devices.get(i)).cloned() else {
            self.fail("Replay error", "No output device is selected.".into());
            return;
        };
        if self.tone.is_playing() {
            self.tone.stop();
            self.status = tr("Reference tone stopped for replay.").into();
        }
        self.engine.set_paused(true);
        if let Err(e) = self.replay.play(audio, self.engine.sample_rate, &dev) {
            self.engine.set_paused(false);
            self.fail("Replay error", e);
        }
        self.sync_playback();
    }

    pub fn clear_replay(&mut self) {
        self.replay.close();
        self.sync_playback();
        if self.engine.is_running() {
            self.engine.stop();
            self.end_analysis();
            self.engine.clear();
            self.start_listening();
        } else if self.listening() {
            self.end_analysis();
            self.engine.clear();
            self.begin_analysis(None);
        } else {
            self.engine.clear();
        }
        self.status = tr("Captured audio discarded.").into();
        self.sync_playback();
    }

    pub fn sync_playback(&mut self) {
        self.tone.poll();
        self.replay.poll();
        let replaying = self.replay.is_playing();
        if replaying != self.replaying {
            self.replaying = replaying;
            self.engine.set_paused(replaying);
            if replaying {
                if self.listening() {
                    self.drain_worker();
                    self.insert_gap();
                    self.gap_offset += GAP_SECONDS;
                }
                self.show_idle();
            }
            self.quiet_since = None;
            if !replaying && self.stopped_at.is_some() {
                self.stopped_at = Some(Instant::now());
            }
        }
        let tone = if self.ignore_bleed { self.active_tone().unwrap_or(0.0) } else { 0.0 };
        self.params.tone_hz.store(tone as f32);
    }

    // ------------------------------------------------------------ loop

    fn consume(&mut self, f: &AnalysisFrame, hop: f64) {
        let t = f.t + self.gap_offset;
        self.pitch.append(t, f);
        self.spectrogram.buffer.push_frame(t, f);
        self.phrases.update(t, f.voiced);
        if f.voiced {
            self.stats.add(f.pitch, Some(hop));
            self.last_voiced = Some(*f);
            self.stats_dirty = true;
        }
        if !(f.gated || f.dbfs <= -70.0) {
            self.quiet_since = None;
            self.low_signal = None;
        } else if let Some(hint) = self.engine.mic_level().hint() {
            self.low_signal = Some(hint);
        } else {
            let since = *self.quiet_since.get_or_insert(t);
            if matches!(self.low_signal, Some(capture::MIC_MUTED | capture::MIC_ZERO_VOLUME)) {
                self.low_signal = None;
            }
            if t - since > LOW_SIGNAL_SECONDS && self.low_signal.is_none() {
                self.low_signal = Some(if f.dbfs <= -90.0 && cfg!(windows) {
                    capture::MIC_SILENT_WINDOWS
                } else if f.dbfs <= -90.0 {
                    "No input detected. Check that the right microphone is selected and unmuted."
                } else {
                    "Input is very quiet. Move closer to the microphone or lower the noise gate in Settings."
                });
            }
        }
    }

    fn finish_batch(&mut self, f: AnalysisFrame) {
        self.latest = Some(f);
        self.last_frame_t = f.t + self.gap_offset;
        self.last_arrival = Instant::now();
        if !self.paused {
            self.spectrum.set_column(f.spectrum.as_ref());
            self.sync_harmonics();
        }
    }

    /// Push already-analysed frames through the same path the worker uses.
    pub fn feed_frames(&mut self, frames: &[AnalysisFrame]) {
        for f in frames {
            self.consume(f, 0.02);
        }
        if let Some(f) = frames.last() {
            self.finish_batch(*f);
            self.show_frame(*f);
        }
    }

    fn show_idle(&mut self) {
        self.clear_pitch();
        self.meter.reset();
        if !self.paused {
            self.spectrum.silence();
        }
        self.harmonics.set(None);
        self.low_signal = None;
    }

    fn clear_pitch(&mut self) {
        self.shown = None;
        self.cents.set(None);
        self.gauge.set(0.0, self.bands.target());
        self.brightness.set(None);
        if !self.paused {
            self.spectrum.set_markers(0.0, 0.0, 0.0);
        }
    }

    fn show_frame(&mut self, f: AnalysisFrame) {
        self.meter.set(f.dbfs);
        let shown = if f.voiced { Some(f) } else { self.last_voiced.filter(|s| f.t - s.t <= 0.25) };
        let Some(s) = shown else {
            self.clear_pitch();
            return;
        };
        self.shown = Some(s);
        self.gauge.set(s.display_pitch, self.bands.target());
        self.cents.set(Some(crate::dsp::note_parts(s.display_pitch).map_or(0.0, |n| n.2) as f32));
        self.brightness.set(brightness_pos(s.centroid));
        if !self.paused {
            self.spectrum.set_markers(s.f1, s.f2, s.centroid);
        }
    }

    fn check_health(&mut self) {
        if !self.engine.is_running() {
            return;
        }
        if self.engine.health() == Health::Disconnected {
            let why = self.engine.last_error();
            let device = self.engine.device.clone();
            self.stop_listening();
            self.health = Some((tr("● Microphone disconnected").into(), true));
            self.status = tr("The microphone stopped responding. Reconnect it and press Refresh.").into();
            match why {
                Some(why) if why == capture::MIC_BLOCKED || why == capture::MIC_BUSY => self.fail("Microphone error", why),
                why => {
                    if let Some(d) = device {
                        self.await_device(d);
                    }
                    if let Some(why) = why.filter(|w| w != capture::MIC_GONE) {
                        self.status = format!("{} ({})", self.status, tr(&why));
                    }
                }
            }
            return;
        }
        let now = self.secs();
        let x = self.engine.overflow_count();
        if x > self.seen_xruns {
            self.seen_xruns = x;
            self.xrun_until = now + 4.0;
        }
        self.health = (now < self.xrun_until).then(|| (trf("● Audio dropouts: {0}", &[&x]), false));
    }

    /// Advance one UI frame. Returns true while anything is moving.
    pub fn tick(&mut self) -> bool {
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f32().clamp(0.0, 0.05);
        self.last_tick = now;
        self.step(dt)
    }

    pub fn step(&mut self, dt: f32) -> bool {
        i18n::set(self.language);
        self.sync_playback();
        self.expire_replay();
        self.updater.poll();
        if let Some(w) = &self.worker {
            if w.failed() {
                self.stop_listening();
                self.fail("Analysis error", "The analysis thread stopped unexpectedly.".into());
                return true;
            }
            self.drain_worker();
            let elapsed = self.last_arrival.elapsed().as_secs_f64().min(0.04);
            match self.view {
                View::Spectrogram => self.spectrogram.render(self.last_frame_t),
                View::Pitch => self.pitch.set_now(self.last_frame_t + elapsed),
                View::Harmonics => {}
            }
            if let (Some(f), false) = (self.latest, self.replaying) {
                self.show_frame(f);
            }
        }
        if self.stats_dirty && self.secs() - self.last_stats > 0.2 {
            self.update_stats();
        }
        self.health_clock += dt;
        if self.health_clock >= 0.1 || self.reconnect.is_some() {
            self.health_clock = 0.0;
            self.check_health();
            self.try_reconnect();
        }
        if self.game.open {
            return self.step_game();
        }
        self.game.tick();
        let live = self.listening() && !self.replaying;
        let mut moving = false;
        moving |= self.meter.animate(dt);
        moving |= self.gauge.animate(dt);
        moving |= self.ring.animate(dt);
        moving |= self.cents.animate(dt, 14.0);
        moving |= self.brightness.animate(dt, 8.0);
        moving |= self.pitch.animate(dt, live);
        moving |= self.spectrum.animate(dt);
        if self.view == View::Harmonics {
            moving |= self.harmonics.animate(dt);
        }
        moving || self.listening() || self.tone.is_active() || self.replaying || self.stats_dirty
    }

    // ------------------------------------------------------------ persistence

    pub fn settings(&self) -> Settings {
        Settings {
            version: 1,
            theme: self.t().name.into(),
            bands: BAND_NAMES.iter().zip(self.bands.ranges).map(|(n, (a, b))| (n.to_string(), [a, b])).collect(),
            active_band: self.bands.name().into(),
            show_all_bands: self.bands.show_all,
            log_scale: self.pitch.log_scale,
            noise_gate: self.detection.gate,
            confidence: self.detection.confidence,
            smoothing: self.detection.smoothing,
            smoothing_window: self.detection.window,
            tone_hz: self.tone.frequency,
            tone_volume: self.tone_volume,
            replay_length: self.replay.length_seconds,
            prompt_size: self.prompt_size as f64,
            custom_script: self.custom_script.clone(),
            octave_guard: self.detection.octave_guard,
            glide: (self.glide.enabled, self.glide.start, self.glide.end),
            spectrogram: (self.spectrogram.ceiling, self.spectrogram.erb),
            notes: self.notes.clone(),
            formant_correction: self.harmonics.corrected,
            ignore_bleed: self.ignore_bleed,
            replay_retention: self.retention,
            ui_scale: self.ui_scale as f64,
            language: self.language.code().into(),
            input_boost: self.engine.input_boost(),
            raw_input: self.engine.raw_input,
        }
    }

    fn restore(&mut self, s: Settings) {
        if let Some(l) = Lang::from_code(&s.language) {
            self.language = l;
            i18n::set(l);
        }
        if let Some(i) = themes::index_of(&s.theme) {
            self.theme = i;
        }
        for (i, n) in BAND_NAMES.iter().enumerate() {
            if let Some(&[lo, hi]) = s.bands.get(*n) {
                if PITCH_MIN <= lo && lo < hi && hi <= PITCH_MAX {
                    self.bands.ranges[i] = (lo, hi);
                }
            }
        }
        if let Some(i) = BAND_NAMES.iter().position(|n| *n == s.active_band) {
            self.bands.active = i;
        }
        self.bands.show_all = s.show_all_bands;
        self.pitch.log_scale = s.log_scale;
        self.detection = Detection {
            gate: s.noise_gate.clamp(-80.0, -10.0),
            confidence: s.confidence.clamp(0.5, 0.98),
            smoothing: s.smoothing,
            window: s.smoothing_window.clamp(3.0, 11.0).round(),
            octave_guard: s.octave_guard,
        };
        self.apply_detection();
        self.glide = Glide { enabled: s.glide.0, start: s.glide.1.clamp(PITCH_MIN, PITCH_MAX), end: s.glide.2.clamp(PITCH_MIN, PITCH_MAX) };
        if SPECTROGRAM_CEILINGS.contains(&s.spectrogram.0) {
            self.spectrogram.set_axis(s.spectrogram.0, s.spectrogram.1);
        }
        self.notes = s.notes.chars().take(300).collect();
        self.set_tone(s.tone_hz, None);
        self.set_tone_volume(s.tone_volume);
        self.set_replay_length(s.replay_length);
        self.prompt_size = (s.prompt_size as f32).clamp(11.0, 32.0);
        self.custom_script = s.custom_script;
        self.harmonics.corrected = s.formant_correction;
        self.ignore_bleed = s.ignore_bleed;
        self.engine.set_input_boost(s.input_boost);
        self.engine.raw_input = s.raw_input;
        self.set_retention(s.replay_retention);
        self.ui_scale = (s.ui_scale as f32).clamp(0.75, 1.5);
    }

    pub fn set_auto_update(&mut self, on: bool) {
        if let Err(e) = self.updater.set_auto(on) {
            self.fail("Could not save settings", e.to_string());
        }
    }

    /// Restart into an installed update, asking first when a game would be lost.
    pub fn restart_to_update(&mut self) {
        let at_stake = self.game.open && self.game.session.as_ref().is_some_and(|s| s.at_stake());
        if at_stake && !self.updater.confirm_restart {
            self.updater.confirm_restart = true;
        } else {
            self.updater.restart = true;
        }
    }

    pub fn request_persistence(&mut self, on: bool) {
        if on {
            let s = self.settings();
            if let Err(e) = self.store.enable(&s) {
                self.store.enabled = false;
                self.fail("Could not save settings", e.to_string());
            }
        } else if self.store.enabled {
            self.confirm_wipe = true;
        }
    }

    pub fn resolve_wipe(&mut self, yes: bool) {
        self.confirm_wipe = false;
        if yes {
            self.game.forget_options();
            if let Err(e) = self.store.disable() {
                self.fail("Could not save settings", e.to_string());
            }
        }
    }

    fn save_settings(&mut self) {
        if self.store.enabled {
            if let Err(e) = self.store.save(&self.settings()) {
                self.status = trf("Could not save settings: {0}", &[&e]);
            }
        }
    }

    fn record_session(&mut self) {
        if !self.store.enabled || self.stats.count() == 0 {
            return;
        }
        let (lo, hi) = self.bands.target();
        let mut s = self.stats.summary(lo, hi);
        s.ended_at = storage::iso_now();
        // The note belongs to this session, so the next one starts blank.
        s.notes = std::mem::take(&mut self.notes).trim().chars().take(storage::NOTES_LIMIT).collect();
        self.editing_note = None;
        self.store.record_session(s);
        self.save_settings();
    }

    pub fn set_session_notes(&mut self, i: usize, notes: &str) {
        if self.store.set_session_notes(i, notes) {
            self.save_settings();
        }
    }

    pub fn delete_session(&mut self, i: usize) {
        self.editing_note = None;
        if self.store.delete_session(i) {
            self.save_settings();
        }
    }

    pub fn clear_history(&mut self) {
        self.editing_note = None;
        self.store.clear_history();
        self.save_settings();
    }

    pub fn shutdown(&mut self) {
        if self.shut_down {
            return;
        }
        self.shut_down = true;
        self.updater.stop();
        self.game.persist = self.store.enabled;
        self.game.leave();
        self.record_session();
        self.save_settings();
        self.engine.stop();
        self.worker = None;
        self.tone.close();
        self.replay.close();
        self.engine.shutdown();
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.shutdown();
    }
}
