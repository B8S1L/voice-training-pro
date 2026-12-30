# User guide

[← Home](../README.md) · [Clip Match](CLIP-MATCH.md) · [Troubleshooting](TROUBLESHOOTING.md)

- [Getting started](#getting-started)
- [Reading the display](#reading-the-display)
- [Target range](#target-range)
- [The three views](#the-three-views)
- [Reference tone](#reference-tone)
- [Replay](#replay)
- [Prompts and drills](#prompts-and-drills)
- [Training tools](#training-tools)
- [Stats, history and export](#stats-history-and-export)
- [Settings](#settings)
- [Updates](#updates)
- [Keyboard shortcuts](#keyboard-shortcuts)
- [Glossary](#glossary)

## Getting started

1. Pick your microphone from the list in the header. Press **↻** if a newly connected device is
   missing.
2. Press **Start Listening** (**Space**).
3. Speak normally. The **Input level** meter should move and your pitch should appear.

You can switch microphones while listening. If your microphone is unplugged, the app waits up to two
minutes for it and carries on when it comes back. Press **Space** to stop waiting.

![The main window with the pitch view](images/pitch.jpg)

## Reading the display

| Area | What it shows |
| --- | --- |
| **Current pitch** | How high or low your voice is right now, in hertz. |
| Gauge | Where that pitch sits compared with your target range. |
| **Note** | The nearest musical note and how many cents you are above or below it. |
| **Voicing** | Whether the app hears a voiced sound, and how confident it is. |
| **Input level** | How loud the microphone signal is. |
| **Resonance** | Whether your voice sounds darker or brighter, with the F1 and F2 formants. |

The coaching cue beside your pitch says **In band**, **Slightly below**, **Slightly above**, **Below
band** or **Above band**. "Slightly" means within two semitones.

## Target range

| Band | Default range |
| --- | --- |
| Low | 85–155 Hz |
| Neutral | 145–185 Hz |
| High | 180–255 Hz |
| Custom | 150–220 Hz |

- Drag **Min** and **Max** to adjust the selected band. **Default** restores it.
- **Other bands** shows the remaining bands on the graph.
- **Lock** holds the band steady, which helps when you want to work on resonance alone.

These ranges are starting points. Choose one that feels comfortable for you.

## The three views

Switch views with the tabs above the graph or the **1**, **2** and **3** keys. **Pause** (**P**)
freezes the display so you can hover over it and read values. Your stats keep recording.

### Pitch

A trace of the last 10 seconds, colored by whether you are inside your target. **Log scale** spaces
the graph like musical notes. Turn it off for evenly spaced hertz.

### Spectrogram

![The spectrogram with formant markers](images/spectrogram.jpg)

A moving picture of the frequencies in your voice. Brighter areas hold more energy.

- **2k**, **4k** and **6k** set the highest frequency shown.
- **ERB** spaces frequencies closer to the way people hear them.
- **Markers** draws F1, F2 and the centroid on top.

### Harmonics

![The harmonics view in the Forest Moss theme](images/harmonics.jpg)

Bars show the strength of your first eight harmonics relative to the first. The difference between
the first two, **H1–H2**, is a rough cue for vocal weight.

| H1–H2 (uncorrected) | Reading |
| --- | --- |
| 6 dB or more | Lighter / softer |
| Between −3 and 6 dB | Balanced |
| −3 dB or less | Heavier / brighter |

**Formant-corrected** (**C**) estimates and removes the influence of the vowel you are saying. The
corrected value is shown as **H1\*–H2\*** and its thresholds are 2 dB higher. Even with correction,
compare attempts on the same vowel, such as a held "ah".

### Below the graph

The spectrum strip shows the frequencies present right now. **Harmonic markers** labels H1 to H8 on
it. **Phrases** counts the stretches of continuous voicing and shows how long they last.

## Reference tone

The tone generator plays a steady note to match your voice against.

- Set any **Frequency** from 50 to 500 Hz, or pick C3, E3, G3, A3, C4 or E4.
- **Center** jumps to the middle of your target range.
- **Play Tone** (**T**) starts and stops it.

**Ignore tone bleed**, on by default in **Settings → Output**, filters the tone out of the microphone
signal. Let the tone play alone for a moment before you speak so the app can learn how loud it is.
Headphones still work best. The tone and replay can't play at the same time.

## Replay

Choose 5, 10, 15 or 30 seconds and press **Replay Last** (**R**). Listening pauses while it plays.

**Clear** erases the recording right away. Otherwise it is erased five minutes after you stop
listening. Change that under **Settings → Privacy**.

## Prompts and drills

![The practice prompts panel](images/prompts.jpg)

Open **Prompts** (**O**) and choose a passage, a drill or **Custom script**. **A−** and **A+** change
the text size.

| Passages | Drills |
| --- | --- |
| Morning Market | Warm-up |
| The Lighthouse | Pitch Glides |
| North Wind & Sun | Resonance |

The text is split into phrases. Move between them with **‹** and **›**, and work through each one:

1. **Read** the phrase aloud in your target voice.
2. **Hum** the same melody and rhythm.
3. **Replay** to hear yourself. Playback starts automatically.

**Next step** moves you along.

## Training tools

Open **Training** (**G**) below the graph.

- **Glide targets** puts start and end markers on the pitch graph. **Swap** reverses them and **Use
  target band** matches them to your range.
- **Quick check** summarizes your current pitch and resonance.
- **Session notes** holds up to 300 characters about this session.

## Stats, history and export

The **Session** card shows the share of time in your target, your minimum, maximum, mean and median
pitch, a histogram and your total voiced time. **Intonation** is the spread between your 10th and 90th
percentile pitch in semitones. A larger number means a more varied melody.

- **Copy Summary** copies a text report, including your note.
- **Export CSV** saves the stats and histogram to a spreadsheet file. The status bar shows where.
- **Reset Session** starts over.

### History

![The history panel with a progress chart](images/history.jpg)

Turn on **Remember settings and script** in **Settings → Privacy** to keep history. A summary is saved
each time you reset a session or close the app, up to the latest 50.

Open **History** (**H**) to chart **In target**, **Median**, **Spread** or **Time**. The trend compares
your latest sessions with your earliest ones. You can add or edit a note on any session, delete one
session or **Clear History**.

## Settings

Open **Settings** (**S**). Changes apply immediately. They are remembered for next time only when
**Remember settings and script** is on.

### Microphone

| Setting | Default | What it does |
| --- | --- | --- |
| Input boost | 0 dB | Raises a quiet microphone by up to 30 dB inside the app. |
| Bypass Windows effects | Off | Windows only. Records without Windows noise reduction when supported. |

On Windows there are also shortcuts to **Microphone privacy** and **Sound settings**.

### Detection

| Setting | Default | What it does |
| --- | --- | --- |
| Noise gate | −50 dBFS | Sound quieter than this counts as silence. Range −80 to −10. |
| Voicing confidence | 0.80 | Higher rejects more breathy or noisy sound. Range 0.50 to 0.98. |
| Smooth displayed pitch | On | Steadies the display. Stats use the raw values. |
| Smoothing window | 5 frames | How much smoothing to apply, from 3 to 11 frames. |
| Octave-jump guard | Off | Catches sudden jumps of an octave caused by misdetection. |
| Formant-corrected H1–H2 | On | Adjusts the weight cue for the vowel being spoken. |

### Output

Choose the speakers or headphones used for tones, replay and Clip Match. **Ignore tone bleed** is on
by default.

### Display

- **Language:** English, Español, Français, Deutsch or Português. The app starts in your system
  language when it has it. Practice texts, summaries and CSV exports follow your choice.
- **Theme:** Midnight Studio, Cyberpunk Neon, Warm Analog, Forest Moss or Clean Light.
- **Interface size:** 80% to 125%. The interface also shrinks a little to fit small windows, and on
  narrow windows the side cards move below the graph.

### Privacy

- **Wipe replay audio after stopping:** On stop, 1 min, 5 min (default) or Never. Never keeps it until
  the app closes.
- **Remember settings and script:** off by default. Turning it off asks first and then deletes your
  saved settings, script and history.

### Updates

This section is at the bottom of **Settings** and shows the version you have.

- **Check for updates** looks on GitHub for a newer version. If there is one, open **What's new** to
  read about it and press **Update now**. **Cancel** stops the download and keeps your current
  version.
- **Update automatically** checks when the app starts and every six hours while it is open, and
  installs new versions in the background. It is off by default. This choice is remembered even when
  **Remember settings and script** is off.
- The new version starts the next time you open the app. Press **Restart now** to switch right away.
  The app never restarts on its own, and it asks first if a Clip Match game is in progress.
- A notice in the status bar tells you when an update is available or ready. Click it to open this
  section.

The updater works with the AppImage, the tarball, the Windows installer and the portable Windows
copy. Copies installed through a package manager such as `pacman`, or run from a source build
folder, show that an update exists and link to the download page with **Open download page**.

Each download is checked against the release's `SHA256SUMS` before it is installed. Your settings,
history and packs are kept. See [Update](INSTALL.md#update) for details and
[Troubleshooting](TROUBLESHOOTING.md#updates) if something goes wrong.

## Keyboard shortcuts

| Key | Action |
| --- | --- |
| **Space** | Start or stop listening |
| **P** | Pause or resume the display |
| **R** | Start or stop replay |
| **T** | Start or stop the reference tone |
| **1** / **2** / **3** | Pitch, Spectrogram, Harmonics |
| **O** | Prompts |
| **S** | Settings |
| **H** | History |
| **G** | Training |
| **C** | Toggle formant correction |
| **M** | Open or close Clip Match |
| **?** or **F1** | Show shortcuts |
| **Esc** | Close the open panel |

Shortcuts are paused while you type in a text box. Clip Match has [its own keys](CLIP-MATCH.md#controls).

## Glossary

| Term | Meaning |
| --- | --- |
| Pitch (f0) | The base frequency of your voice, heard as high or low. |
| Semitone, cent | Steps of musical pitch. One semitone is 100 cents. |
| dBFS | Loudness of the digital signal. 0 is the maximum and quieter is more negative. |
| Formants (F1, F2) | Resonances shaped by your mouth and throat. |
| Centroid | The balance point of your sound's energy, used for the brightness meter. |
| Harmonics | Overtones at whole multiples of your pitch. |
| Vocal weight | How light or heavy a voice sounds. |
