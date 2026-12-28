# Architecture and DSP

## Data flow

```text
microphone ─▶ cpal callback ─▶ lock-free SPSC ring ─▶ DSP worker ─▶ frame ring ─▶ UI
               (downmix)                               │
                                                       └─▶ 30 s history ─▶ replay output
```

| Module | Responsibility |
| --- | --- |
| `src/audio.rs` | Device discovery, capture, the SPSC ring, the 30 s history and health checks |
| `src/playback.rs` | Output streams, the reference tone and replay |
| `src/dsp.rs` | Pitch, spectrum, formants, harmonics, the worker thread and session stats |
| `src/app.rs` | Application state and the capture, playback and storage flows |
| `src/training.rs` | Target bands, glide markers, drill stepper, history rows and progress metrics |
| `src/prompts.rs` | Passages, drills and phrase splitting |
| `src/storage.rs` | Opt-in JSON settings and history |
| `src/i18n.rs` | Interface translations, keyed by the English text |
| `src/themes.rs` | The five colour themes |
| `src/ui/` | egui layout and custom-painted views |
| `src/main.rs` | Window setup and the eframe entry point |

## Real-time rules

- The capture callback only touches atomics and the pre-allocated ring. If the ring is full, the
  overflow counter goes up and the extra samples are dropped.
- The DSP worker drains the ring, zeroes the slots it read, and analyses a window every 20 ms.
- Detection settings reach the worker through atomics.
- The UI only redraws continuously while something is moving, and slows to 20 fps in the background.
- A background thread checks every 0.4 s that the active microphone is still present.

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
