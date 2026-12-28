# Voice Training Pro

[![Rust](https://img.shields.io/badge/rust-1.89%2B-orange?logo=rust)](https://www.rust-lang.org/)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![CI](https://github.com/B8S1L/voice-training-pro/actions/workflows/ci.yml/badge.svg)](https://github.com/B8S1L/voice-training-pro/actions/workflows/ci.yml)
[![Platform](https://img.shields.io/badge/platform-Linux-lightgrey?logo=linux&logoColor=white)](#quick-install--run-linux)

## What It Is

Voice Training Pro is a local-first Linux desktop voice-training app written in Rust and inspired by
Voice Tools. It listens to your microphone and shows you what your voice is doing in real time, so you
can practise pitch, resonance and vocal weight with live feedback. It analyses your voice and never
changes it.

### Features

- **Real-time pitch ($f_0$):** YIN detection from 50 to 500 Hz, with note name, cents offset and a
  scrolling trace on a log or linear scale.
- **Volume and noise gate:** an RMS dBFS meter with peak hold and an adjustable gate (−80 to −10 dBFS).
- **Reference tones:** a 50–500 Hz sine tone with C3–E4 presets and a shortcut to the centre of your
  target band.
- **Reading passages and drills:** three passages, warm-up, pitch glide and resonance drills, your own
  script, and a guided Read → Hum → Replay stepper.
- **Ephemeral replay:** play back the last 5, 10, 15 or 30 seconds held in memory.
- **Spectrogram:** 2, 4 or 6 kHz ceiling, optional ERB spacing, and F1, F2 and spectral centroid markers.
- **Harmonics:** H1–H8 levels relative to H1, an H1–H2 cue, and optional harmonic markers on the FFT strip.
- **Session stats:** min, max, mean, median, time in target, intonation spread, breath phrases and a
  pitch histogram, all with bounded memory.
- **Training tools:** four target bands, Target Lock, glide markers, coaching cues and a copyable summary.
- **Five themes:** Midnight Studio, Cyberpunk Neon, Warm Analog, Clean Light and **Forest Moss**.

## Why Rust

- **One native binary.** The release build is about 9.5 MB and needs no interpreter or virtualenv.
- **Predictable audio path.** The capture callback downmixes to mono straight into a pre-allocated,
  lock-free ring buffer. FFT scratch space, graph history and the spectrogram texture are allocated up
  front, and analysis runs on its own worker thread.
- **No garbage collector.** There are no GC pauses and no interpreter overhead between the microphone
  and the display.
- **Memory zeroing.** Captured samples are wiped as they pass through the transfer ring, the replay copy
  is wiped as it plays, and the recording buffer is wiped on Clear and on shutdown.

Memory use depends heavily on your graphics driver. On a CachyOS desktop with an NVIDIA GPU, the idle
Rust app used roughly 90–115 MB RSS (about 42 MB proportional, PSS), compared with about 180 MB RSS
(about 116 MB PSS) for the earlier Python/Qt prototype. Most of the Rust figure is shared GPU driver
libraries, and it can be higher on some Wayland setups.

## Quick Install & Run (Linux)

You need Rust 1.89 or newer, which you can get from [rustup](https://rustup.rs/).

### System packages

**Debian / Ubuntu**

```bash
sudo apt install build-essential pkg-config libasound2-dev \
  libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev \
  libxrandr-dev libxi-dev libgl1-mesa-dev
```

**Arch / CachyOS**

```bash
sudo pacman -S --needed base-devel pkgconf alsa-lib libxkbcommon wayland \
  libx11 libxcursor libxrandr libxi libglvnd
```

Audio uses PipeWire (through `pipewire-pulse`) or PulseAudio when one is running, and falls back to
plain ALSA otherwise. On Arch, install `pipewire-pulse` if you want the full list of PipeWire devices.

### Build, run and test

```bash
git clone https://github.com/B8S1L/voice-training-pro.git
cd voice-training-pro
cargo build --release
cargo run --release
cargo test
```

The binary is written to `target/release/voice-training-pro`. To check your actual microphone and
speakers, run the optional hardware test:

```bash
cargo test live_audio -- --ignored --nocapture
```

## Controls & Workflow

1. **Listen.** Pick a microphone in the header and press **Start Listening**. Use **↻** to rescan
   devices. You can switch microphones while listening.
2. **Choose a target band.** Select Low (85–155 Hz), Neutral (145–185 Hz), High (180–255 Hz) or Custom
   (150–220 Hz) and fine-tune it with the Min and Max sliders. **Lock** keeps the band fixed while you
   work on resonance.
3. **Pause and inspect.** **Pause** freezes the Pitch, Spectrogram and Harmonics views while stats keep
   recording. Hover over a view to read the values at that point.
4. **Use the tone generator.** Set a frequency or preset and press **Play Tone**. **Center** jumps to the
   middle of your band. Wear headphones so the microphone doesn't pick up the tone.
5. **Replay.** Choose 5, 10, 15 or 30 seconds and press **Replay Last**. Capture pauses during playback.
   **Clear** discards the recording immediately.
6. **Practise with prompts.** Open **Prompts**, pick a passage or drill, and step through Read, Hum and
   Replay. The Replay step starts playback for you.
7. **Train.** Open **Training** under the graph for glide markers, a quick target check and session notes.
8. **Review.** **Copy Summary** puts a text report on the clipboard, and **Export CSV** saves the metrics.
   **History** opens Recent Sessions, where you can compare and delete saved summaries.
9. **Tune detection.** **Settings** holds the noise gate, voicing confidence, smoothing, the octave-jump
   guard, the output device and storage.

Press **Esc** to close any drawer.

## Privacy & Storage

- Audio is processed on your computer and kept only in memory. No audio is ever written to disk.
- The app has no network code and no telemetry.
- By default nothing is saved. Turning on **Remember settings and script** writes settings, your custom
  script, notes and up to 50 session summaries to `~/.config/voice-training-pro/settings.json`.
- Turning that option off asks for confirmation and then deletes the saved file.
- **Export CSV** writes metrics-only files to `~/.local/share/voice-training-pro/exports/`.
- `XDG_CONFIG_HOME` and `XDG_DATA_HOME` are respected.

## Known Trade-Offs & Limitations

- **H1–H2 is not formant-corrected.** The vowel you speak shifts it, so compare readings on the same
  vowel, such as /a/ or /i/.
- **Long sessions are estimated.** After 5 minutes of voiced audio, stats switch from exact values to
  1 Hz histogram bins.
- **The octave-jump guard drops frames.** When enabled, rejected frames are removed from both the
  display and the stats.
- **Disconnects take up to 2 seconds to notice.** A microphone that stops delivering audio for 2 seconds
  is treated as disconnected. Silence still delivers audio, so it doesn't trigger this.
- **Mic bleed.** If the reference tone plays through speakers, the microphone hears it and the app
  analyses the tone. A warning appears when you start the tone while listening.
- **Replay after stopping.** The 30-second buffer stays in memory after you stop listening so you can
  still replay it. It is wiped by Clear or by closing the app.
- **Layout and DPI.** Below about 1000 px wide, the side cards move under the graph and the page scrolls.
  On very short windows the sidebar may scroll. Very high scaling on small screens can crowd the header.
- **Drawing allocates.** The audio callback and analysis loop avoid allocations, but the egui interface
  allocates while drawing each frame.
- **ALSA fallback.** Without PipeWire or PulseAudio, device names are raw ALSA names.

## Roadmap

- Formant-corrected H1–H2.
- Keyboard shortcuts for listening, pausing and replay.
- Packaged builds such as an AppImage or an AUR package.
- Longer-term progress charts across saved sessions.

## Documentation

- [Architecture and DSP notes](docs/ARCHITECTURE.md)
- [Screenshots](docs/SCREENSHOTS.md)
- [Changelog](CHANGELOG.md)

## License

[MIT](LICENSE)
