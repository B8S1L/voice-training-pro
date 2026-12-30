# Troubleshooting

[← Home](../README.md) · [User guide](GUIDE.md) · [Clip Match](CLIP-MATCH.md)

- [Starting the app](#starting-the-app)
- [Microphone](#microphone)
- [Pitch and readings](#pitch-and-readings)
- [Sound output](#sound-output)
- [Settings and history](#settings-and-history)
- [Updates](#updates)
- [Clip Match](#clip-match)
- [Reporting a bug](#reporting-a-bug)

## Starting the app

**Windows SmartScreen blocks the download.** Choose **More info → Run anyway**. This appears because
the download isn't code-signed. You can [check the download](INSTALL.md#check-a-download) first.

**The AppImage won't start.** Make it executable with `chmod +x`. If FUSE is missing, run
`./VoiceTrainingPro-*.AppImage --appimage-extract-and-run`.

**The window doesn't open or stays blank.** Update your graphics driver. The app needs OpenGL.

## Microphone

Start here on any system:

1. Select the right microphone in the header. Press **↻** to look for devices again.
2. Check that it is unmuted and its input volume is up in your system settings.
3. Close other apps that may be holding the microphone.
4. If the meter barely moves, raise **Input boost** in **Settings → Microphone**.

### Windows

- Open **Settings → Microphone → Microphone privacy** and turn on microphone access, including
  **Let desktop apps access your microphone**.
- Virtual microphones from apps such as SteelSeries Sonar, Voicemeeter or NVIDIA Broadcast stay
  silent while their app is closed.
- Turn on **Bypass Windows effects** if Windows noise reduction cuts out your voice.
- If another app is using the microphone exclusively, close it or turn off exclusive mode in the
  microphone's Windows sound properties.

### Linux

- Install `pipewire-pulse` to see all PipeWire devices.
- Check the input in your desktop's sound settings or in `pavucontrol`.
- If the audio service isn't responding, restart it. For PipeWire:
  `systemctl --user restart pipewire pipewire-pulse wireplumber`.

### Messages

| Message | What to do |
| --- | --- |
| No input detected | Check the selected microphone and that it is unmuted. |
| Input is very quiet | Move closer, raise **Input boost** or lower the **Noise gate**. |
| The microphone stopped responding | Plug it back in within two minutes. After that, press **↻** and start again. |
| This audio device has no format the app can use | Try another device or change its format in your system settings. |
| The system ran out of audio resources | Close other audio apps. |
| The audio driver reported a problem | Reconnect the device or try another one. |

## Pitch and readings

| Problem | What to try |
| --- | --- |
| The meter moves but no pitch shows | Lower the **Noise gate** or **Voicing confidence**. |
| Background noise shows up as pitch | Raise the **Noise gate** or **Voicing confidence**. |
| Pitch jumps an octave | Turn on **Octave-jump guard**. |
| The trace is jittery | Turn on **Smooth displayed pitch** and raise the **Smoothing window**. |
| The display shows **Tone bleed** | The app is filtering out the reference tone. Start speaking, or use headphones. |
| Resonance or weight jumps around | Compare on the same held vowel at a steady pitch and distance. |
| The graph is frozen | Press **P** to resume. |

Pitch is tracked between 50 and 500 Hz. Whispers and breathy sounds have no clear pitch to track.

## Sound output

- Choose the right device under **Settings → Output**.
- Raise the tone's **Volume**.
- The reference tone can't start during replay, and starting replay stops the tone.
- **Nothing to replay yet** means there is no audio in memory. Start listening first. Replay audio is
  erased after the time set under **Settings → Privacy**.

## Settings and history

- Settings and history are kept only while **Remember settings and script** is on in **Settings →
  Privacy**.
- A session is saved when you press **Reset Session** or close the app, and only if it contains
  voiced audio.
- **Copy Summary** and **Export CSV** need some voiced audio too. The status bar shows where an
  export went.
- Keyboard shortcuts are ignored while a text box has focus. Click elsewhere first.

### Updates

| Message | What to do |
| --- | --- |
| Couldn't check for updates | Check your connection. GitHub also limits frequent checks, so try again later. |
| Updates need the curl program | Install `curl`. |
| The update couldn't be downloaded | Check your connection and press **Try again**. |
| The downloaded update was damaged | Try again. Your current version is untouched. |
| The update couldn't be installed | Close other copies of the app and try again, or use **Open download page**. |
| The app can't write to the folder it's in | Move the app to a folder you own, or download the new version yourself. |
| This copy was installed by your system's package manager | Update through that package manager. |
| This copy was built from source | Pull the latest code and rebuild, or download a release. |
| There is no ready-made download for this system | Ready-made downloads are for 64-bit x86 Linux and Windows. [Build from source](INSTALL.md#build-from-source) instead. |

If **Settings** has no **Updates** section, you have a version older than 1.5.0. Install the latest
release [by hand](INSTALL.md#update) once.

## Clip Match

### Clips and video

| Problem | What to do |
| --- | --- |
| **Install FFmpeg to see video** | [Install FFmpeg](INSTALL.md#optional-extras) and restart the app. |
| No playable sound was found | Install FFmpeg, or convert the file to WAV or MP3. |
| That part of the clip is silent | Choose another part in the editor. |
| Only a few seconds of a file play | Trim it yourself in the editor. |
| No clips match these settings | Select a pack, clear the tags, raise **Longest clip**, or check **Only in dub mode**. |
| My clips disappeared | Clips added on the **Play** tab need **Save pack** to be kept. |
| The file picker doesn't open on Linux | Install `xdg-desktop-portal` and the backend for your desktop, or drop files onto the window. |

### Playing

- **We couldn't hear you:** move closer, raise **Input boost** or lower the **Noise gate** in
  **Settings**.
- **Scores feel too harsh:** lower **Strictness** or turn on **Judge the melody in any key**.
- **Dubbed lines are out of sync:** adjust **Microphone delay**. Raise it if your voice is late.
- **No dub buttons:** give at least one clip a scene time, or use **Cut the video into lines**.
- **Automatic cuts are messy:** loud music confuses the cutter. Adjust the lines in the editor.

### Packs

| Message | What to do |
| --- | --- |
| A pack was skipped because its pack.json has a mistake | Check the file for JSON errors and compare it with the [reference](PACKS.md#packjson-reference). |
| No usable files were found in that folder | Make sure the folder contains supported media. |
| That .zip file could not be opened as a pack | Check that the archive opens and unzips to less than 2 GB. |
| That pack could not be downloaded | Use a public, direct `https` link and make sure `curl` is installed. |
| That pack could not be saved | Check free disk space and that you can write to the folder. |

If an imported pack lands in the wrong category, delete it and import it from the right section of
**Customize**.

### Twitch

- **Could not connect:** check the channel name and that your network allows outgoing connections on
  port 6667.
- **Votes aren't counted:** the message must contain only the vote word or number.
- **`!pick` or `!pack` does nothing:** turn the command on in **Options**. `!pick` needs at least two
  clips to choose from.
- **Soundboard is silent:** select it under **Cast and stage**, start a game and wait out the
  cooldown. Sounds are muted during the countdown and recording.

## Reporting a bug

Open an [issue on GitHub](https://github.com/B8S1L/voice-training-pro/issues) and include:

- The app version and your operating system.
- What you did and what happened.
- For audio problems, the details line under **Settings → Microphone**.

Issues are public, so leave out anything private.
