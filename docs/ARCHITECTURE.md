# Architecture and DSP

## Data flow

```text
microphone ─▶ capture thread ─▶ lock-free SPSC ring ─▶ DSP worker ─▶ frame ring ─▶ UI
               (downmix)                               │
                                                       └─▶ 30 s history ─▶ replay output
```

| Module | Responsibility |
| --- | --- |
| `src/audio.rs` | Device discovery, capture, the SPSC ring, the 30 s history and health checks |
| `src/capture.rs` | Sample decoding, adaptive channel mixing, input boost and microphone error messages |
| `src/wasapi.rs` | Native Windows microphone capture with fallback modes |
| `src/playback.rs` | Output streams, the reference tone and replay |
| `src/dsp.rs` | Pitch, spectrum, formants, harmonics, the worker thread and session stats |
| `src/app.rs` | Application state and the capture, playback and storage flows |
| `src/training.rs` | Target bands, glide markers, drill stepper, history rows and progress metrics |
| `src/prompts.rs` | Passages, drills and phrase splitting |
| `src/storage.rs` | Opt-in JSON settings and history |
| `src/i18n.rs` | Language selection and lookup, keyed by the English text |
| `src/i18n_table.rs` | Translation rows for English, Spanish, French, German and Portuguese |
| `src/themes.rs` | The five colour themes |
| `src/ui/` | egui layout, custom-painted views, the progress chart and keyboard shortcuts |
| `src/main.rs` | Window setup and the eframe entry point |

## Real-time rules

- The capture callback only touches atomics and the pre-allocated ring. If the ring is full, the
  overflow counter goes up and the extra samples are dropped.
- The DSP worker drains the ring, zeroes the slots it read, and analyses a window every 20 ms.
- Detection settings reach the worker through atomics.
- The UI only redraws continuously while something is moving, and slows to 20 fps in the background.
- On Linux a background thread checks every 0.4 s that the active microphone is still present.
- Live multichannel input is mixed to mono from the channels that carry signal. Channels more than
  15 dB below the loudest are skipped, and if the channels cancel each other only the loudest is used.
  Input boost (0–30 dB) is applied before samples enter the ring.

## Windows capture

`src/wasapi.rs` owns its COM objects on one thread and reads packets every 5 ms from a 200 ms shared
buffer. It opens the microphone with the exact mix format Windows reports, then falls back to a
converted 48 kHz mono stream and to raw mode. A mode that delivers no packets for 2 s is replaced by
the next one, and driver errors are retried while the device is still present. If the stream has
carried only digital silence since it opened, a raw stream is opened alongside it and takes over
when it hears sound. Streams that come back at another rate are resampled. If none of these modes
opens for an unknown reason, capture falls back to cpal.

## Analysis

- **Pitch:** YIN with an FFT-based difference function, cumulative mean normalisation and parabolic
  interpolation. Frames with more than half their energy above 3 kHz are rejected as fricatives.
- **Spectrum:** one Hann-windowed FFT per frame feeds the 96-bin log spectrum, the FFT strip, the
  spectrogram, the centroid and the harmonics.
- **Formants:** the signal is decimated to about 11 kHz, pre-emphasised and fitted with LPC using
  Levinson–Durbin. F1 and F2 come from the roots of the LPC polynomial.
- **Centroid:** the power-weighted mean frequency between 100 and 5000 Hz.
- **Harmonics:** the strongest peak near each multiple of f0 is refined with parabolic interpolation.
  Levels are in dB relative to H1 and are smoothed over time. H1–H2 of 6 dB or more reads as
  "Lighter / softer", −3 dB or less as "Heavier / brighter", and anything between as "Balanced".
- **Formant correction:** each of F1 and F2 is modelled as a two-pole resonance (Iseli & Alwan, 2004).
  The difference between the gain at H2 and at H1 is added back to H1–H2, clamped to ±15 dB. The
  corrected cue uses thresholds 2 dB higher than the raw one.
- **Octave-jump guard:** a low-confidence jump of about 12 semitones is folded back into the previous
  octave for up to three frames.
- **Tone bleed:** while the tone plays, a frame within 0.35 semitones of the tone whose overtones hold
  less than 1% of the fundamental's power is treated as leakage.
- **Stats:** exact values for the first 15,000 voiced frames (5 minutes), then 9,000 bins of 0.05 Hz.
  The 1 Hz bins remain for the histogram display and CSV export.

## Playback

The tone is a phase-continuous sine with 40 ms linear fades. Replay resamples when needed, applies
short fades, and zeroes each sample as it is played.

## Platforms

| | Linux | Windows |
| --- | --- | --- |
| Audio | PulseAudio/PipeWire, falling back to ALSA | Native WASAPI capture, cpal WASAPI playback |
| Settings | `~/.config/voice-training-pro/` | `%APPDATA%\voice-training-pro\` |
| Exports | `~/.local/share/voice-training-pro/exports/` | `%LOCALAPPDATA%\voice-training-pro\exports\` |
| Local time | `localtime_r` | `GetLocalTime` |

Windows release builds use the GUI subsystem, so no console window opens.

## Storage

`settings.json` holds the settings and a `history` array of up to 50 session summaries. Each summary
can carry its own `notes` field. When a session is recorded, the current note moves into that summary
and the note field is cleared for the next session. Missing fields fall back to their defaults, so
older settings files keep working.

## Translations

`i18n::tr` looks up English text in `src/i18n_table.rs` and returns the current language's version,
or the English text if there is no row. `i18n::trf` fills `{0}`, `{1}`, … placeholders. The shared
widgets translate their labels automatically. The active language is stored per thread, and the UI
thread sets it at the start of every frame.
