//! Opt-in persistence for settings, the custom script and session metrics.

use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::dsp::Summary;

const APP_DIR: &str = "voice-training-pro";
const SETTINGS_FILE: &str = "settings.json";
pub const HISTORY_LIMIT: usize = 50;
pub const NOTES_LIMIT: usize = 300;

fn env_dir(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn base_dir(xdg: &str, fallback: &str, windows: &str) -> PathBuf {
    if let Some(d) = env_dir(xdg) {
        return d;
    }
    if cfg!(windows) {
        if let Some(d) = env_dir(windows) {
            return d;
        }
        return env_dir("USERPROFILE").unwrap_or_default().join("AppData").join("Roaming");
    }
    env_dir("HOME").unwrap_or_default().join(fallback)
}

pub fn config_dir() -> PathBuf {
    base_dir("XDG_CONFIG_HOME", ".config", "APPDATA").join(APP_DIR)
}

pub fn export_dir() -> PathBuf {
    base_dir("XDG_DATA_HOME", ".local/share", "LOCALAPPDATA").join(APP_DIR).join("exports")
}

/// Same layout as the Python version's settings.json.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    pub theme: String,
    pub bands: BTreeMap<String, [f64; 2]>,
    pub active_band: String,
    pub show_all_bands: bool,
    pub log_scale: bool,
    pub noise_gate: f64,
    pub confidence: f64,
    pub smoothing: bool,
    pub smoothing_window: f64,
    pub tone_hz: f64,
    pub tone_volume: f64,
    pub replay_length: f64,
    pub prompt_size: f64,
    pub custom_script: String,
    pub octave_guard: bool,
    pub glide: (bool, f64, f64),
    pub spectrogram: (f64, bool),
    pub notes: String,
    pub formant_correction: bool,
    pub ignore_bleed: bool,
    pub replay_retention: f64,
    pub ui_scale: f64,
    pub language: String,
    pub input_boost: f64,
    pub raw_input: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: 1,
            theme: "Midnight Studio".into(),
            bands: BTreeMap::new(),
            active_band: "Neutral".into(),
            show_all_bands: true,
            log_scale: true,
            noise_gate: -50.0,
            confidence: 0.8,
            smoothing: true,
            smoothing_window: 5.0,
            tone_hz: 165.0,
            tone_volume: 20.0,
            replay_length: 10.0,
            prompt_size: 17.0,
            custom_script: String::new(),
            octave_guard: false,
            glide: (false, 110.0, 220.0),
            spectrogram: (6000.0, false),
            notes: String::new(),
            formant_correction: true,
            ignore_bleed: true,
            replay_retention: 300.0,
            ui_scale: 1.0,
            language: String::new(),
            input_boost: 0.0,
            raw_input: false,
        }
    }
}

/// JSON store that touches the disk only while enabled.
pub struct SettingsStore {
    pub directory: PathBuf,
    pub path: PathBuf,
    pub enabled: bool,
    pub history: Vec<Summary>,
}

impl SettingsStore {
    pub fn new(directory: Option<PathBuf>) -> Self {
        let directory = directory.unwrap_or_else(config_dir);
        let path = directory.join(SETTINGS_FILE);
        let enabled = path.is_file();
        Self { directory, path, enabled, history: Vec::new() }
    }

    pub fn load(&mut self) -> Option<Settings> {
        let text = std::fs::read_to_string(&self.path).ok()?;
        let Value::Object(map) = serde_json::from_str::<Value>(&text).ok()? else { return None };
        self.history = map
            .get("history")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|h| serde_json::from_value(h.clone()).ok()).collect())
            .unwrap_or_default();
        self.trim();
        // Merge field by field so one malformed value doesn't discard the rest.
        let Ok(Value::Object(mut base)) = serde_json::to_value(Settings::default()) else { return None };
        for (k, v) in map {
            if !base.contains_key(&k) {
                continue;
            }
            let mut trial = base.clone();
            trial.insert(k, v);
            if serde_json::from_value::<Settings>(Value::Object(trial.clone())).is_ok() {
                base = trial;
            }
        }
        serde_json::from_value(Value::Object(base)).ok()
    }

    fn trim(&mut self) {
        if self.history.len() > HISTORY_LIMIT {
            self.history.drain(..self.history.len() - HISTORY_LIMIT);
        }
    }

    pub fn record_session(&mut self, s: Summary) {
        if self.enabled && s.frames > 0 {
            self.history.push(s);
            self.trim();
        }
    }

    pub fn delete_session(&mut self, i: usize) -> bool {
        if i < self.history.len() {
            self.history.remove(i);
            true
        } else {
            false
        }
    }

    pub fn set_session_notes(&mut self, i: usize, notes: &str) -> bool {
        let Some(s) = self.history.get_mut(i) else { return false };
        s.notes = notes.trim().chars().take(NOTES_LIMIT).collect();
        true
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
    }

    pub fn save(&self, settings: &Settings) -> io::Result<bool> {
        if !self.enabled {
            return Ok(false);
        }
        std::fs::create_dir_all(&self.directory)?;
        #[derive(Serialize)]
        struct Payload<'a> {
            #[serde(flatten)]
            settings: &'a Settings,
            history: &'a [Summary],
        }
        let text = serde_json::to_string_pretty(&Payload { settings, history: &self.history })?;
        let tmp = self.path.with_extension("tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, &self.path)?;
        Ok(true)
    }

    pub fn enable(&mut self, settings: &Settings) -> io::Result<()> {
        self.enabled = true;
        self.save(settings).map(|_| ())
    }

    pub fn disable(&mut self) -> io::Result<()> {
        self.enabled = false;
        self.history.clear();
        match std::fs::remove_file(&self.path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

/// Local wall-clock time as (year, month, day, hour, minute, second).
#[cfg(windows)]
pub fn local_now() -> (i32, u32, u32, u32, u32, u32) {
    #[repr(C)]
    #[derive(Default)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        millis: u16,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetLocalTime(out: *mut SystemTime);
    }
    let mut t = SystemTime::default();
    // SAFETY: the pointer is valid for the duration of the call.
    unsafe { GetLocalTime(&mut t) };
    (t.year as i32, t.month as u32, t.day as u32, t.hour as u32, t.minute as u32, t.second as u32)
}

/// Local wall-clock time as (year, month, day, hour, minute, second).
#[cfg(not(windows))]
pub fn local_now() -> (i32, u32, u32, u32, u32, u32) {
    #[repr(C)]
    struct Tm {
        sec: i32,
        min: i32,
        hour: i32,
        mday: i32,
        mon: i32,
        year: i32,
        wday: i32,
        yday: i32,
        isdst: i32,
        gmtoff: i64,
        zone: *const i8,
    }
    extern "C" {
        fn localtime_r(t: *const i64, out: *mut Tm) -> *mut Tm;
    }
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let mut tm = Tm { sec: 0, min: 0, hour: 0, mday: 1, mon: 0, year: 70, wday: 0, yday: 0, isdst: 0, gmtoff: 0, zone: std::ptr::null() };
    // SAFETY: both pointers are valid for the duration of the call.
    unsafe { localtime_r(&secs, &mut tm) };
    (tm.year + 1900, tm.mon as u32 + 1, tm.mday as u32, tm.hour as u32, tm.min as u32, tm.sec as u32)
}

pub fn iso_now() -> String {
    let (y, mo, d, h, mi, s) = local_now();
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}")
}
