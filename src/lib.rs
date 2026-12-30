//! Voice Training Pro: local, real-time vocal biofeedback for Linux and Windows.

pub mod alsa_names;
pub mod app;
pub mod audio;
pub mod capture;
pub mod chat;
pub mod clips;
pub mod dsp;
pub mod i18n;
pub mod game;
pub mod media;
pub mod packs;
pub mod playback;
pub mod prompts;
pub mod storage;
pub mod themes;
pub mod tone_cancel;
pub mod training;
pub mod ui;
pub mod update;
#[cfg(windows)]
mod wasapi;
