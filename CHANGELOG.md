# Changelog

Every release needs its own `## [x.y.z] - YYYY-MM-DD` section. That section becomes the release notes
on GitHub.

## [1.3.1] - 2026-12-30

<!-- windows-only -->

Windows hotfix for microphones that delivered no sound to the app.

### Added

- **Microphone section in Settings** with an **Input boost** slider for quiet microphones and the
  format of the active stream.
- **Bypass Windows effects** on Windows, plus shortcuts to the Windows microphone privacy and sound
  settings.

### Fixed

- **Windows microphone capture** now talks to WASAPI directly in the microphone's own format, reads
  audio on a timer, and tries other capture modes when one fails, delivers nothing or stays silent.
- Windows microphones get more time to start before the app treats them as disconnected, and brief
  driver errors are recovered automatically.
- Multichannel microphones with empty or opposite-polarity channels no longer sound quiet or silent.
- 24-bit, 8-bit and 64-bit float input formats are accepted.
- The app explains blocked microphone access, exclusive use by another app, and a microphone that is
  muted or turned down to 0 in Windows. Other driver errors are shown in the status bar.

## [1.3.0] - 2026-12-28

### Added

- **Windows support** with WASAPI audio, settings stored in `%APPDATA%`, and a Windows download in
  each release.
- **Per-session notes** saved with each session in History, where they can be added or edited.
- **Interface languages:** Spanish, French, German and Portuguese alongside English, including the
  practice passages and drills. The app starts in the system language when it is supported.
- **Window icon** for the running app.

### Changed

- Release pages now show the matching section of this changelog.
- The AppImage uses a PNG icon.

## [1.2.0] - 2026-12-28

### Added

- **Formant-corrected H1–H2** using the Iseli & Alwan (2004) correction, with a toggle back to the raw
  value.
- **Keyboard shortcuts** for listening, pausing, replay, the tone, views and drawers, plus a shortcut
  list.
- **Progress charts** across saved sessions for time in target, median pitch, spread and practice time.
- **Tone-bleed filtering** that ignores frames where the microphone only hears the reference tone.
- **Replay retention** that wipes the recording after listening stops (5 minutes by default).
- **Automatic interface scaling** for small windows and a manual interface size setting.
- **Packaging:** an AppImage build script, an AUR PKGBUILD, a desktop launcher and a release workflow.

### Changed

- Long-session stats now use 0.05 Hz bins instead of 1 Hz.
- The octave-jump guard folds brief octave jumps back into the previous octave instead of dropping them.
- Microphone disconnects are detected in about a second, with a background device-presence check.
- ALSA devices have readable names and no duplicate entries.
- Short and narrow layouts are tighter, and the theme picker is also available in Settings.
- Fewer allocations while drawing, and a lower redraw rate while the window is in the background.

## [1.1.0] - 2026-12-28

First release of the native Rust rewrite. It matches the feature set of the Python/Qt 1.1.0 prototype.

### Parity with 1.1.0

- **Pitch and level:** YIN pitch detection (50–500 Hz), adjustable confidence, median smoothing,
  fricative rejection, and an RMS dBFS meter with noise gate and peak hold.
- **Forest Moss theme:** deep pine surfaces with sage text and an emerald in-target colour, alongside
  Midnight Studio, Cyberpunk Neon, Warm Analog and Clean Light.
- **Spectrogram controls:** 2, 4 and 6 kHz ceilings, ERB spacing, gated silence, and optional F1, F2
  and centroid markers.
- **Histogram and stats:** bounded session statistics with a pitch histogram, intonation spread,
  coaching cues and breath-phrase tracking.
- **Pause and inspect:** freeze the Pitch, Spectrogram and Harmonics views and hover for values.
  Switching views while paused keeps the frozen state.
- **Replay:** 5, 10, 15 and 30 second replay from a 30-second in-memory buffer.
- **Opt-in storage and CSV:** settings and session history are saved only when enabled, disabling asks
  for confirmation, and CSV export contains metrics only.
- **Drills:** reading passages, practice drills, a custom script, a phrase counter and Read → Hum →
  Replay steps.
- **Harmonics:** H1–H8 bars, the H1–H2 cue with its formant caveat, and optional markers on the FFT strip.
- **Disconnect and overlap guards:** a 2-second microphone watchdog, a dropout counter, and mutual
  exclusion between the reference tone and replay.
- **Training:** target bands, Target Lock, glide markers, octave-jump guard and Copy Summary.

### New in the Rust version

- **Zero-allocation audio path:** the capture callback downmixes into a pre-allocated lock-free ring
  buffer without locks or heap allocations.
- **Memory wiping:** transfer, replay and recording buffers are zeroed when they are done.
- **Pre-allocated analysis and graphics buffers** for FFTs, graph history and the spectrogram texture.
- **Smoother pitch fill** that fades out at gaps in the trace.
- **Responsive layout** that keeps Resonance visible at 1280×720 and stacks cards on narrow windows.
- **Native PipeWire/PulseAudio device lists** with an ALSA fallback.
- Compatible with the prototype's `settings.json` format.
