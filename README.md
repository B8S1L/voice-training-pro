<p align="center"><img src="docs/images/logo.png" width="96" alt="Voice Training Pro logo"></p>

<h1 align="center">Voice Training Pro</h1>

<p align="center">See your voice while you speak. A private, real-time voice trainer for Linux and Windows.</p>

<p align="center">
<a href="https://github.com/B8S1L/voice-training-pro/releases/latest"><img src="https://img.shields.io/github/v/release/B8S1L/voice-training-pro?label=download" alt="Latest release"></a>
<a href="https://github.com/B8S1L/voice-training-pro/actions/workflows/ci.yml"><img src="https://github.com/B8S1L/voice-training-pro/actions/workflows/ci.yml/badge.svg" alt="CI status"></a>
<img src="https://img.shields.io/badge/platform-Linux%20%7C%20Windows-lightgrey" alt="Linux and Windows">
<a href="https://github.com/B8S1L/voice-training-pro/blob/main/LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT license"></a>
<a href="https://buymeacoffee.com/b8s1l"><img src="https://img.shields.io/badge/Buy%20Me%20a%20Coffee-b8s1l-FFDD00?logo=buymeacoffee&logoColor=black" alt="Buy Me a Coffee"></a>
</p>

<p align="center">
<a href="#install">Install</a> ·
<a href="docs/GUIDE.md">User guide</a> ·
<a href="docs/CLIP-MATCH.md">Clip Match</a> ·
<a href="docs/TROUBLESHOOTING.md">Troubleshooting</a> ·
<a href="CHANGELOG.md">Patch notes</a>
</p>

![The pitch view showing a voice moving through a target range](docs/images/pitch.jpg)

Voice Training Pro listens to your microphone and shows your pitch, resonance and vocal weight as you
speak. It measures your voice without altering it, and all analysis happens on your own computer. The
app is written in Rust and was inspired by Voice Tools.

## What you can do

- **Track your pitch** from 50 to 500 Hz on a scrolling graph, with the note name and how far you are
  from your target.
- **Set a target range** and see how much of your practice time you spend inside it.
- **Watch resonance and weight** with a spectrogram, F1 and F2 markers, a brightness meter and a
  harmonics view.
- **Practise with structure** using reading passages, drills, your own script, reference tones and
  glide markers.
- **Hear yourself back** by replaying up to the last 30 seconds.
- **Follow your progress** across saved sessions, with charts, notes and CSV export.
- **Play Clip Match**, a game where you imitate clips, compete with friends or dub a whole scene.
- **Stay up to date** from **Settings → Updates**, with one click or automatically.

The app is available in English, Español, Français, Deutsch and Português, with five color themes and
keyboard shortcuts for the main controls.

## Clip Match

![A Clip Match game show with three players and five judges](docs/images/show.jpg)

Press **M** to open Clip Match. Bring your own audio or video clips, copy them with your voice and get
scored on pitch, timing and sound.

- **Game Show** for one to four players on the same computer.
- **Practice** with a tip after every attempt.
- **Dub** a scene line by line or in one take.
- **Twitch Show**, where your chat votes, picks clips and triggers sounds.
- **Custom packs** for voices, contestants, judges, hosts, studios, menus and soundboards, made in the built-in
  editor and shared as `.zip` files.

## Install

Get the newest version from the [Releases page](https://github.com/B8S1L/voice-training-pro/releases/latest).

| System | Download | How to start |
| --- | --- | --- |
| Windows 10 or 11 (64-bit) | `…-windows-setup.exe` | Run the installer. No administrator rights needed. |
| Windows, portable | `…-windows.zip` | Extract the zip and run `voice-training-pro.exe`. |
| Linux (x86_64) | `VoiceTrainingPro-….AppImage` | Make it executable and run it. |
| Linux, tarball | `…-linux.tar.gz` | Extract it and run `./voice-training-pro`. |

```bash
chmod +x VoiceTrainingPro-*.AppImage
./VoiceTrainingPro-*.AppImage
```

If Windows SmartScreen warns about the download, choose **More info → Run anyway**.

Once installed, the app can update itself from **Settings → Updates**. See the
[installation guide](docs/INSTALL.md) for Arch Linux, building from source, updating and
uninstalling.

## Your first session

1. Choose your microphone at the top of the window.
2. Press **Start Listening** or the **Space** key, then speak.
3. Pick a band under **Target range** and adjust **Min** and **Max**.
4. Press **R** to hear the last 10 seconds.
5. To keep your settings and history, open **Settings** and turn on **Remember settings and script**.

Press **?** at any time to see the keyboard shortcuts.

## Documentation

| Guide | What's inside |
| --- | --- |
| [Installation](docs/INSTALL.md) | Downloads, building from source, updates and removal |
| [User guide](docs/GUIDE.md) | Every view, control, setting and shortcut |
| [Clip Match](docs/CLIP-MATCH.md) | Game modes, scoring, dubbing, options and Twitch |
| [Making packs](docs/PACKS.md) | The pack editor, sharing and the `pack.json` format |
| [Troubleshooting](docs/TROUBLESHOOTING.md) | Fixes for microphone, playback, update and game problems |
| [Privacy](docs/PRIVACY.md) | What is stored, where it lives and when the app goes online |
| [Screenshots](docs/SCREENSHOTS.md) | A tour of the app |
| [Architecture](docs/ARCHITECTURE.md) | How the audio, analysis and game code work |
| [Contributing](https://github.com/B8S1L/voice-training-pro/blob/main/CONTRIBUTING.md) | Development setup, translations and tests |
| [Packaging and releases](https://github.com/B8S1L/voice-training-pro/blob/main/packaging/README.md) | Building installers and publishing a release |

## Privacy

Training audio stays in memory and is never saved. Clip Match saves a recording only when you ask.
There is no telemetry, and the app goes online only when you check for updates, turn on automatic
updates, connect Twitch chat or download a pack. Read the [privacy notes](docs/PRIVACY.md) for
details.

## Good to know

- Resonance and vocal weight readings are estimates. They are most useful for comparing your own
  attempts on the same vowel.
- Headphones give the cleanest readings when you practise with the reference tone.
- Clip Match needs [FFmpeg](https://ffmpeg.org/) installed to show video. Its scores are a playful
  estimate, and multiplayer is local only.
- A macOS version and more languages are on the roadmap.

## Support

Voice Training Pro is free. If it helps your practice, you can
[buy me a coffee](https://buymeacoffee.com/b8s1l). Report bugs and ideas in
[GitHub Issues](https://github.com/B8S1L/voice-training-pro/issues).

## License

Voice Training Pro is released under the [MIT License](https://github.com/B8S1L/voice-training-pro/blob/main/LICENSE). The Shrikhand and Atkinson
Hyperlegible fonts used in Clip Match are under the [SIL Open Font License](https://openfontlicense.org).
