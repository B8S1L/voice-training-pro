# Clip Match

Clip Match is a side game in Voice Training Pro, inspired by The Choicer Voicer. You hear a clip, copy
it with your own voice and get scored. Open it with the **Clip Match** button in the header or press
**M**. No clips are included, so bring your own.

## Getting started

Press **Add clips** or drop audio and video files onto the window. WAV, MP3, OGG, FLAC, M4A, AAC, MP4,
MOV and MKV work out of the box. Install [FFmpeg](https://ffmpeg.org/) to see video and to open Opus,
AC-3, AVI and WMA files, along with less common sound inside videos such as 5.1 surround AAC. Clips can be up to 60 seconds long. Longer files get a six-second excerpt,
which you can change in the editor.

## Ways to play

| Mode | What happens |
| --- | --- |
| Game Show | One to four players on the same computer take turns. Up to five judges vote on each take. |
| Practice | Try any clip as often as you like, with a breakdown of pitch, timing and sound. |
| Twitch Show | A game show where your Twitch chat votes. |
| Dub: Line by line | Record each line of a scene, then watch the result. |
| Dub: Freestyle | Voice the whole scene in one take. |

Multiplayer is local only. There is no online multiplayer.

Keys: **Space** records, stops or continues, **L** replays the clip, **R** replays your take and **N**
moves on.

## Dubbing

Press **Dub a video** and pick a scene of up to 10 minutes. The app cuts its sound into lines. In the
editor you can adjust each line, add a caption and a character, and choose a backing track. Pick
characters before starting to voice only their lines, while the others keep their original voices.
**Keep dub** saves the result so you can watch it again later, and **Export** saves it as a WAV file.
The app asks before you leave a dub you haven't saved.

## Customizing

The **Customize** tab creates and edits packs and lets you swap which ones are in use. The same
choices are on the Play tab under **Cast and stage**.

| Pack | Folder | What you can change |
| --- | --- | --- |
| Voice packs | `clips` | Clips, captions, images, tags, icon, subtitle, authors, description, scene video, backing track |
| Contestants | `players` | Name, image, colors, introduction, size, position and reaction sounds |
| Judges | `judges` | Up to five judges with names, images, voices, vote images, vote sounds and strictness |
| Host | `hosts` | Image, and a line and sound for each moment of the show |
| Studio | `stages` | Background image or video, 3D model, score screen, music and colors |
| Menu | `menus` | Title, logo, background, overlay, music and colors |
| Soundboard | `sounds` | Sounds that Twitch chat triggers with keywords |

Packs live in `~/.local/share/voice-training-pro/game/` on Linux and
`%LOCALAPPDATA%\voice-training-pro\game\` on Windows. **Open folder** takes you there.

To make a voice pack by hand, create a folder inside `clips`, drop audio files into it and press
**Refresh**. Audio dropped straight into `clips` is gathered into a pack called `My clips`, and a
`.zip` dropped there is unpacked for you. Soundboards work the same way inside `sounds`. An image with the same name as a clip becomes its picture, and a `.txt` file with the
same name becomes its caption. Subfolder names become tags. The editor stores everything else in
`pack.json`. A `pack.json` without a `kind` takes the kind of the folder it is in.

Host lines can include `{player}` and `{score}`. Stages accept `.glb` and `.gltf` models, which are
shown as a still backdrop. Files a `.gltf` model refers to are copied along with it. Many packs made for The Choicer Voicer can be imported as well.

## Sharing and downloading

**Share as .zip** writes a pack to one file. Clips you removed in the editor are left out. Import a
shared pack from the **Import** menu, or drop it on the window. To download one, paste a direct https link to a `.zip` or audio
file and press **Download**. Google Drive, Dropbox and GitHub file links work too. Downloads need
`curl`, which comes with Windows 10 and 11 and most Linux systems.

## Twitch

Enter your channel under **Options → Twitch chat** and press **Connect**. The app reads chat
anonymously, never writes to it and needs no login.

- **Voting:** chat votes yes or no with words you choose, or gives a score from 0 to 5. You can also
  assign a viewer's name to a judge. That viewer controls only their own judge, and the rest of chat
  fills the other seats when chat voting is on.
- **Choosing clips:** with this option on, chat picks the next clip with `!pick 1`, `!pick 2` or
  `!pick 3`.
- **Soundboard:** viewers trigger sounds from a soundboard pack by typing their keywords. Collect
  recordings from your viewers to let them speak in the show.
- **Viewer packs:** with this option on, viewers send `!pack <link>`. Each link waits on the Play tab
  until you accept it as clips to play, press **Use as soundboard**, or decline it. Only accept
  links from people you trust.

## Options

**Options** covers the countdown, extra recording time, clip length, retakes, scoring weights,
strictness, judging in any key, volumes, dub order, microphone delay and reduced motion. **Reduce
motion** replaces movement with short fades, stops confetti and holds video backgrounds still. It
starts on when your desktop has animations turned off. Options are remembered when
**Remember settings and script** is on in Settings.

## Privacy

Takes stay in memory unless you save them or turn on **Save every take to disk**. Clips added loosely
are not copied until you press **Save pack**. The app goes online only when you connect to Twitch or
download a pack.
