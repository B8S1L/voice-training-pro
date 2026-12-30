//! Voice Training Pro: local, real-time vocal biofeedback for Linux and Windows.

pub mod app;
pub mod audio;
pub mod capture;
pub mod dsp;
pub mod i18n;
pub mod playback;
pub mod prompts;
pub mod storage;
pub mod themes;
pub mod training;
pub mod ui;
#[cfg(windows)]
mod wasapi;
