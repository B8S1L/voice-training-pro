# Voice Training Pro

[![Rust](https://img.shields.io/badge/rust-1.89%2B-orange?logo=rust)](https://www.rust-lang.org/)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![CI](https://github.com/B8S1L/voice-training-pro/actions/workflows/ci.yml/badge.svg)](https://github.com/B8S1L/voice-training-pro/actions/workflows/ci.yml)
[![Platform](https://img.shields.io/badge/platform-Linux%20%7C%20Windows-lightgrey)](#quick-install--run)
[![Buy Me a Coffee](https://img.shields.io/badge/Buy%20Me%20a%20Coffee-b8s1l-FFDD00?logo=buymeacoffee&logoColor=black)](https://buymeacoffee.com/b8s1l)

## What It Is

Voice Training Pro is a local-first desktop voice-training app for Linux and Windows, written in Rust
and inspired by Voice Tools. It listens to your microphone and shows you what your voice is doing in real time, so you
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
- **Ephemeral replay:** play back the last 5, 10, 15 or 30 seconds held in memory. The recording is
  wiped automatically after you stop listening.
- **Spectrogram:** 2, 4 or 6 kHz ceiling, optional ERB spacing, and F1, F2 and spectral centroid markers.
- **Harmonics:** H1–H8 levels relative to H1, a formant-corrected H1–H2 cue, and optional harmonic
  markers on the FFT strip.
- **Session stats:** min, max, mean, median, time in target, intonation spread, breath phrases and a
  pitch histogram, kept exact for sessions of any length.
- **Clip Match:** a side game where you imitate your own voice and movie clips, alone or with up to
  four local players. It includes a dub mode, customizable content packs and optional Twitch chat
  voting. See the [Clip Match guide](docs/CLIP-MATCH.md).
- **Training tools:** four target bands, Target Lock, glide markers, coaching cues and a copyable summary.
- **Progress over time:** charts of time in target, median pitch, intonation spread and practice time
  across saved sessions.
- **Session notes:** each saved session keeps its own note, which you can add or edit in History.
- **Languages:** English, Español, Français, Deutsch and Português, including the practice texts.
- **Keyboard shortcuts:** control listening, pausing, replay and the tone without the mouse.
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

## Quick Install & Run

### Prebuilt packages

Tagged releases on the [Releases page](https://github.com/B8S1L/voice-training-pro/releases) include
a Linux AppImage and tarball, and a Windows installer and zip. A Windows hotfix release carries over the Linux
packages from the release before it.

**Windows (10 or 11, 64-bit):** download `voice-training-pro-<version>-x86_64-windows-setup.exe` and
run it. It installs for your user without administrator rights, adds a Start menu shortcut and can be
removed from **Settings → Apps**. For a portable copy, extract
`voice-training-pro-<version>-x86_64-windows.zip` and run `voice-training-pro.exe`. If Windows SmartScreen appears, choose
**More info → Run anyway**. Allow microphone access for desktop apps under
**Settings → Privacy & security → Microphone**.

**Linux:**

```bash
chmod +x VoiceTrainingPro-*.AppImage
./VoiceTrainingPro-*.AppImage
```

Arch users can build a package from `packaging/aur/PKGBUILD`. See [packaging](packaging/README.md).

### From source

You need Rust 1.89 or newer, which you can get from [rustup](https://rustup.rs/).

### Linux system packages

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

### Windows requirements

Install Rust with the MSVC toolchain and the Visual Studio C++ Build Tools that rustup asks for.
Audio uses WASAPI, so no extra audio packages are needed.

### Build, run and test

```bash
git clone https://github.com/B8S1L/voice-training-pro.git
cd voice-training-pro
cargo build --release
cargo run --release
cargo test
```

The binary is written to `target/release/voice-training-pro` (`voice-training-pro.exe` on Windows).
To check your actual microphone and speakers, run the optional hardware test:

```bash
cargo test live_audio -- --ignored --nocapture
```

## Controls & Workflow

1. **Listen.** Pick a microphone in the header and press **Start Listening**. Use **↻** to rescan
   devices. You can switch microphones while listening, and listening resumes by itself when an
   unplugged microphone comes back. **Settings → Microphone** has an **Input
   boost** slider for quiet microphones.
2. **Choose a target band.** Select Low (85–155 Hz), Neutral (145–185 Hz), High (180–255 Hz) or Custom
   (150–220 Hz) and fine-tune it with the Min and Max sliders. **Lock** keeps the band fixed while you
   work on resonance.
3. **Pause and inspect.** **Pause** freezes the Pitch, Spectrogram and Harmonics views while stats keep
   recording. Hover over a view to read the values at that point.
4. **Use the tone generator.** Set a frequency or preset and press **Play Tone**. **Center** jumps to the
   middle of your band. **Ignore tone bleed** filters the tone out of the microphone signal, including
   while you speak.
   Headphones still give the cleanest reading.
5. **Replay.** Choose 5, 10, 15 or 30 seconds and press **Replay Last**. Capture pauses during playback.
   **Clear** discards the recording immediately. After you stop listening, the recording is wiped
   after 5 minutes by default. Change this under **Settings → Privacy**.
6. **Practise with prompts.** Open **Prompts**, pick a passage or drill, and step through Read, Hum and
   Replay. The Replay step starts playback for you.
7. **Train.** Open **Training** under the graph for glide markers, a quick target check and session notes.
   With storage on, the note is saved with that session and the next session starts with a blank note.
8. **Review.** **Copy Summary** puts a text report on the clipboard, and **Export CSV** saves the metrics.
   **History** opens Recent Sessions, where you can chart your progress, edit each session's note and
   delete saved summaries.
9. **Tune detection.** **Settings** holds the noise gate, voicing confidence, smoothing, the octave-jump
   guard, formant correction, the output device, tone-bleed filtering, language, interface size and
   storage.

### Language

The app starts in your system language when it is English, Spanish, French, German or Portuguese,
and in English otherwise. Change it under **Settings → Display → Language**. The interface, tooltips,
status messages, practice texts, the summary, CSV export and audio errors switch right away. Your choice is remembered when
**Remember settings and script** is on.

### Session notes

Write a note of up to 300 characters under **Training → Session notes**. It is included in
**Copy Summary**. With **Remember settings and script** on, the note is stored with that session when
you reset or close it. In **History**, use **Add note** or **Edit note** on any saved session.

### Keyboard shortcuts

| Key | Action |
| --- | --- |
| Space | Start or stop listening |
| P | Pause or resume the display |
| R | Replay or stop the replay |
| T | Play or stop the reference tone |
| 1, 2, 3 | Pitch, Spectrogram, Harmonics |
| O, S, H, G | Prompts, Settings, History, Training |
| C | Toggle formant correction |
| M | Open or close Clip Match |
| ? or F1 | Show the shortcut list |
| Esc | Close the open drawer |

Shortcuts are ignored while you type in a text box.

### No microphone input on Windows

1. Open **Settings → Microphone → Microphone privacy** and allow microphone access for desktop apps.
2. Pick the right microphone in the header. Virtual devices from apps such as SteelSeries Sonar,
   Voicemeeter or NVIDIA Broadcast stay silent while their app is closed.
3. Check in **Sound settings** that the microphone is unmuted and its input volume is up.
4. Turn on **Bypass Windows effects** if Windows noise reduction cuts out your voice.
5. Raise **Input boost** if the level meter barely moves.

The line under those controls shows the active capture format. Include it when reporting a problem.

## Privacy & Storage

- Audio is processed on your computer and kept only in memory. Training audio is never written to
  disk. Clip Match saves a take only when you ask it to.
- The replay buffer is wiped on Clear, on shutdown, and after the retention time you choose once
  listening stops.
- The app has no telemetry and stays offline. It connects only when you start Twitch chat or download
  a pack in Clip Match, and it never uploads audio.
- By default nothing is saved. Turning on **Remember settings and script** writes settings, your custom
  script, notes and up to 50 session summaries to `~/.config/voice-training-pro/settings.json`
  (`%APPDATA%\voice-training-pro\settings.json` on Windows).
- Turning that option off asks for confirmation and then deletes the saved file.
- **Export CSV** writes metrics-only files to `~/.local/share/voice-training-pro/exports/`
  (`%LOCALAPPDATA%\voice-training-pro\exports\` on Windows).
- Clip Match packs you create or import are stored in `~/.local/share/voice-training-pro/game/`
  (`%LOCALAPPDATA%\voice-training-pro\game\` on Windows).
- `XDG_CONFIG_HOME` and `XDG_DATA_HOME` are respected.

## Known Trade-Offs & Limitations

- **Formant correction is an estimate.** It models the whole vocal tract, but it depends on measured
  formants, so comparing on the same vowel is still the most reliable approach.
- **The octave-jump guard** settles clear jumps at once. An unclear jump can still take up to three
  frames (60 ms).
- **Tone bleed filtering** works best after the app has heard the tone alone for a moment. Headphones
  give the cleanest reading.
- **Drawing.** The graphs reuse their buffers, but the egui toolkit still allocates while drawing.
- **Windows signing.** Release builds are signed only when the maintainer has configured a
  code-signing certificate. Unsigned builds may trigger a SmartScreen prompt.
- **Clip Match** needs FFmpeg to show video. 3D stages are shown as a still image, and scores are a
  game estimate of how similar two recordings sound.

## Roadmap

- A macOS build.
- More interface languages.

## Documentation

- [Clip Match guide](docs/CLIP-MATCH.md)
- [Architecture and DSP notes](docs/ARCHITECTURE.md)
- [Screenshots](docs/SCREENSHOTS.md)
- [Packaging and releases](packaging/README.md)
- [Contributing notes](AGENTS.md)
- [Changelog](CHANGELOG.md)

## Support

Voice Training Pro is free to use. If it helps your practice and you'd like to support its development,
you can [buy me a coffee](https://buymeacoffee.com/b8s1l).

## License

[MIT](LICENSE)

The Shrikhand and Atkinson Hyperlegible fonts used in Clip Match are under the [SIL Open Font License](assets/fonts/OFL.txt).
