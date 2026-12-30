# Architecture

[← Home](../README.md) · [User guide](GUIDE.md) · [Privacy](PRIVACY.md)

How Voice Training Pro works inside. Paths refer to the
[source repository](https://github.com/B8S1L/voice-training-pro).

- [Overview](#overview)
- [Source layout](#source-layout)
- [Audio capture](#audio-capture)
- [Analysis](#analysis)
- [Playback](#playback)
- [Interface](#interface)
- [Storage and translations](#storage-and-translations)
- [Updates](#updates)
- [Clip Match](#clip-match)
- [Platforms](#platforms)

## Overview

The app is a single Rust binary. `egui` and `eframe` draw the interface with OpenGL, `cpal` handles
audio, and `rustfft` provides the FFTs.

```text
microphone ─▶ capture thread ─▶ lock-free ring ─▶ analysis worker ─▶ frame ring ─▶ interface
              (mix to mono)                       │
                                                  └─▶ 30 s history ─▶ replay output
```

- The capture callback only touches atomics and a pre-allocated ring buffer. When the ring is full,
  extra samples are dropped and counted.
- The analysis worker empties the ring, zeroes what it read and analyses a window every 20 ms.
- Detection settings reach the worker through atomics.
- The interface redraws continuously only while something moves, at about 60 fps when focused and
  20 fps in the background.

## Source layout

| Path | Responsibility |
| --- | --- |
| `src/main.rs` | Window setup and entry point |
| `src/app.rs` | Application state and the capture, playback and storage flows |
| `src/audio.rs` | Devices, capture, ring buffer, replay history and health checks |
| `src/capture.rs` | Sample decoding, channel mixing, input boost, microphone errors |
| `src/wasapi.rs` | Native Windows capture |
| `src/alsa_names.rs` | Readable ALSA device names |
| `src/dsp.rs` | Pitch, spectrum, formants, harmonics, worker thread, statistics |
| `src/tone_cancel.rs` | Removal of leaked reference tone |
| `src/playback.rs` | Output streams, tone, replay and the game mixer |
| `src/training.rs` | Target bands, glides, drill steps, progress metrics |
| `src/prompts.rs` | Passages, drills and phrase splitting |
| `src/storage.rs` | Opt-in settings and history |
| `src/update.rs` | Checking GitHub for releases and installing them |
| `src/i18n.rs`, `src/i18n_table.rs` | Translations |
| `src/themes.rs` | Color themes |
| `src/ui/` | Layout, views, panels and shortcuts |
| `src/game.rs` | Clip Match state, modes, dubbing and background jobs |
| `src/clips.rs` | Clip decoding, features and scoring |
| `src/packs.rs` | Pack format, import, export and download |
| `src/media.rs` | Images, FFmpeg video and glTF rendering |
| `src/chat.rs` | Read-only Twitch chat |
| `src/ui/game.rs`, `src/ui/game_stage.rs` | Clip Match screens and stage |
| `src/ui/motion.rs` | Timing, easing and reduced motion |
| `assets/fonts/` | Fonts embedded for Clip Match |
| `tests/` | Integration tests with synthetic audio |
| `packaging/`, `build.rs` | Installers, icons and release tooling |

## Audio capture

Multichannel input is mixed to mono from the channels that carry signal. Channels more than 15 dB
below the loudest are skipped, and if channels cancel each other only the loudest is used. Input
boost is applied before samples enter the ring.

### Losing a device

On Linux a watcher checks every 0.25 s that the microphone is still present and checks again 0.1 s
after a miss. On Windows the capture thread checks every 0.2 s, and a running stream that stalls for
2 s counts as lost. The app then looks for the same device for up to 2 minutes and resumes when it
returns.

### Windows

`src/wasapi.rs` keeps its COM objects on one thread and reads every 5 ms from a 200 ms shared buffer.
It tries the exact mix format Windows reports, then a converted 48 kHz mono stream, then raw mode. A
mode that delivers nothing for 2 s is replaced by the next. If a stream has carried only digital
silence since opening, a raw stream is tried alongside it. Streams at another rate are resampled. If
no mode opens for an unknown reason, capture falls back to `cpal`.

## Analysis

| Stage | Method |
| --- | --- |
| Pitch | YIN with an FFT-based difference function, cumulative mean normalization and parabolic interpolation. Frames with more than half their energy above 3 kHz are rejected as fricatives. |
| Spectrum | One Hann-windowed FFT per frame feeds a 96-bin log spectrum from 60 to 6000 Hz and every spectral view. |
| Formants | Decimation to about 11 kHz, pre-emphasis and LPC with Levinson–Durbin. F1 and F2 come from the polynomial roots. |
| Centroid | Power-weighted mean frequency between 100 and 5000 Hz. |
| Harmonics | The strongest peak near each multiple of f0, refined by parabolic interpolation and smoothed over time. |
| Statistics | Every voiced value is kept, grouped by 1 Hz bin, so percentiles stay exact. This takes about 0.7 MB per hour of voiced audio. |

**Weight cue.** Raw H1–H2 of 6 dB or more reads as lighter, −3 dB or less as heavier. The corrected
cue uses thresholds 2 dB higher.

**Formant correction.** F1 to F5 are modelled as two-pole resonances (Iseli & Alwan, 2004), using
typical positions for unmeasured formants. The F1 term is averaged over the likely error of the
estimate. The gain difference between H2 and H1 is added back to H1–H2, limited to ±20 dB.

**Octave-jump guard.** On a jump near 12 semitones, odd and even harmonics of the lower pitch are
compared. Clear evidence settles it in the same frame. Unclear, low-confidence jumps are held for up
to three frames (60 ms).

**Tone bleed.** A frame within 0.35 semitones of the tone whose overtones hold under 1% of the
fundamental's power is treated as leakage, and its level and phase are learned. During speech
`ToneCanceller` measures and subtracts the tone. When the voice sits on the tone, the learned leakage
is subtracted.

## Playback

The reference tone is a phase-continuous sine with 40 ms fades. Replay resamples when needed, applies
short fades and zeroes each sample as it plays.

## Interface

`App` in `src/app.rs` holds the state and `ui::draw` renders it each frame. Views are custom painted,
and the pitch trace, spectrogram markers and spectrum strip reuse their meshes. `egui` itself still
allocates while drawing. Below 800 points of width the side cards move under the graph.

## Storage and translations

`settings.json` holds settings and a `history` array of up to 50 summaries. It is written to a
temporary file and renamed into place. Each field is read separately, so missing or malformed values
fall back to defaults.

English text is the lookup key for translations. `i18n::tr` returns the current language's text or
falls back to English, and `i18n::trf` fills `{0}`, `{1}` placeholders. Shared widgets translate
their labels. The active language is thread-local and set at the start of each frame. English CSV
exports keep machine-readable keys.

## Updates

`Updater` checks and installs on a background thread. It reads the latest release from the GitHub
API with `curl` and accepts only files hosted under this repository's releases. The version in the
package's file name decides whether it is newer, so Linux files carried over into a Windows hotfix
are ignored.

The download goes to a private folder beside the program and must match the SHA-256 in
`SHA256SUMS`, along with the size and digest GitHub reports. Only the program file is extracted and
replaced. On Linux the new file is renamed over the old one. On Windows the running file is renamed
to `.old` first and removed on the next start, and installed copies get their version updated in
the registry.

`Target::detect` works out how the app is installed. Programs in system folders and Cargo build
folders can check for updates but don't replace themselves. The automatic update choice lives in
`updates.json`, which exists only while it is on. **Restart now** closes the window, saves as usual
and then starts the new program.

## Clip Match

`Game` owns a separate capture engine and a `Mixer` with channels for main audio, effects and music.
Slow work runs on background threads and returns through a channel polled by `Game::tick`. A
generation counter discards results from abandoned turns.

### Turn flow

```text
Intro ─▶ (Choosing) ─▶ Loading ─▶ Listening ─▶ Ready ─▶ Countdown ─▶ Recording
   ─▶ Judging ─▶ Replay ─▶ (Voting) ─▶ Result ─▶ next turn or Finished
```

### Scoring

1. Audio is decoded with Symphonia, or FFmpeg as a fallback, and converted to 24 kHz mono.
2. Every 20 ms the app measures loudness, pitch, brightness and 12 mel cepstral coefficients.
3. Dynamic time warping aligns the take with the clip.
4. Timing blends pace (40%) and rhythm (60%). Pitch blends absolute height (55%) and contour (45%).
   Sound blends raw and relative cepstral distance with brightness.
5. The parts are combined with the user's weights and bent by strictness.
6. Judge thresholds are spread between 20 and 85, shifted up to 15 points by each judge's strictness
   and up to 4 points at random.

### Packs

Each kind of pack declares its settings as a list of `Slot`s, and the editor is generated from it.
Saved packs can only refer to files inside their own folder. Archives extract only media and
settings files, skip links and paths that escape the folder, and are limited in size.

### Media

Video is streamed from an FFmpeg process at 640×360 and 24 fps, restricted to local media
containers. glTF models are rendered once in software.

### Network

Twitch chat uses anonymous IRC on port 6667. Downloads run the system `curl` over HTTPS, accept only
public addresses, pin the resolved address and recheck every redirect.

### Look and motion

Clip Match uses its own dark or light palette to match the app theme. Text on custom colors is
adjusted to a 4.5:1 contrast ratio. Animation is derived from the time spent in the current phase,
and redrawing stops once it settles.

## Platforms

| | Linux | Windows |
| --- | --- | --- |
| Capture | PulseAudio or PipeWire, then ALSA | Native WASAPI |
| Playback | `cpal` | `cpal` over WASAPI |
| Settings | `~/.config/voice-training-pro/` | `%APPDATA%\voice-training-pro\` |
| Data | `~/.local/share/voice-training-pro/` | `%LOCALAPPDATA%\voice-training-pro\` |
| Local time | `localtime_r` | `GetLocalTime` |

Windows release builds use the GUI subsystem, so no console window opens.
