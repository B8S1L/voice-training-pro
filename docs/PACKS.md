# Making packs

[← Home](../README.md) · [Clip Match](CLIP-MATCH.md) · [Troubleshooting](TROUBLESHOOTING.md)

Everything in Clip Match comes in packs. You can build them in the app or by hand in a folder.

- [Kinds of packs](#kinds-of-packs)
- [Using the editor](#using-the-editor)
- [Editing clips](#editing-clips)
- [Dub scenes](#dub-scenes)
- [Cast, studio and menu](#cast-studio-and-menu)
- [Soundboards](#soundboards)
- [Sharing and downloading](#sharing-and-downloading)
- [Building a pack by hand](#building-a-pack-by-hand)
- [pack.json reference](#packjson-reference)
- [Packs from The Choicer Voicer](#packs-from-the-choicer-voicer)

## Kinds of packs

| Pack | `kind` | Folder | What it holds |
| --- | --- | --- | --- |
| Voice packs | `clips` | `clips` | Clips to imitate and scenes to dub |
| Contestants | `player` | `players` | One contestant |
| Judges | `judges` | `judges` | A panel of one to five judges |
| Host | `host` | `hosts` | The host and their lines |
| Studio | `stage` | `stages` | The set behind the show |
| Menu | `menu` | `menus` | The look of the lobby |
| Soundboard | `sounds` | `sounds` | Sounds triggered from Twitch chat |

These folders live in `~/.local/share/voice-training-pro/game/` on Linux and
`%LOCALAPPDATA%\voice-training-pro\game\` on Windows.

## Using the editor

![The pack editor showing a clip's waveform](images/editor.jpg)

1. Open the **Customize** tab and pick a kind of pack.
2. Press **New pack** and give it a name.
3. Fill in what you want. Anything left empty uses the default.
4. Press **Use** to put it in the game. For contestants, **Use** takes seat 1. Assign other seats
   with the lists above the editor.

Changes to a saved pack are stored automatically. Files you choose are copied into the pack.

| Button | What it does |
| --- | --- |
| **Save pack** | Keeps a temporary pack on disk |
| **Duplicate** | Makes a copy |
| **Export** | Copies the pack into a folder you choose |
| **Share as .zip** | Writes the pack to a single file |
| **Delete** | Removes the pack for good after you confirm |
| **Open folder** | Shows the pack's files |
| **Refresh** | Reloads packs after you change files by hand |

Dropping an image onto the editor sets the picture of the current clip or character, or the
background of a studio or menu.

### Supported media

| Type | Formats |
| --- | --- |
| Sound | [The same formats as clips](CLIP-MATCH.md#supported-files) |
| Image | PNG, JPG, WebP, GIF (shown as a still) |
| Background | Any image or video. Video needs FFmpeg. |
| 3D model | GLB, glTF |

Sound effects play for up to 15 seconds and music for up to 10 minutes. Use PNG or WebP with a
transparent background for characters.

## Editing clips

Press **Add clips** or drop files in, then select a clip.

- **Trim:** drag across the waveform, drag either edge, or set **Start** and **End**. Clicking the
  waveform moves the selection there. **Listen** previews it. For long files, **Earlier** and
  **Later** move through the recording.
- **Name** and **Caption:** the caption is shown during play. Without one, the name is shown.
- **Tags:** separate them with commas. Players can filter by tag.
- **Image:** shown while the clip plays.
- **Another clip from this file:** cuts one more clip from the same recording.
- **Remove:** takes the clip out of the pack.

## Dub scenes

A voice pack becomes a dub scene as soon as one of its clips has a scene time.

1. Choose a **Scene video** under **Pack settings**.
2. Press **Cut the video into lines**, or add your own clips and give each one a time.
3. Optionally choose a **Backing track** with the music and effects of the scene.
4. Open **Dub** on each clip to adjust it.

| Field | Meaning |
| --- | --- |
| Scene times (s) | Where the line starts. Accepts `83.5` or `1:23.5`. List several times to reuse the line. |
| Fill in time | Uses the clip's start, or a time at the end of its name such as `line_44-048` |
| Character | Who says the line |
| Only in dub mode | Keeps the line out of Game Show and Practice |

When you trim a line that was cut from the scene video, its scene time moves with it. Cutting the
video again replaces those lines.

## Cast, studio and menu

The editor previews these packs as you work.

- **Contestants:** the pack name is the player's name. The introduction appears at the start of the
  show.
- **Judges:** add up to five with **+**. Stricter judges need a higher score. **Twitch voter** hands
  that seat to one viewer.
- **Host:** write a line for each moment. `{player}` inserts the player's name and `{score}` the
  score out of 100. `{score}` is meant for the score reactions.
- **Reactions:** contestants and hosts can play a sound for the introduction, winning, losing and
  each score from 0 to 5, plus a perfect score.
- **Studio:** use an image, a video or a 3D model. A model is drawn once as a still backdrop, and
  files that belong to a `.gltf` model are copied with it.
- **Menu:** turn on **Custom colors** to apply your own colors.

**Size** scales a character and **Height** moves it up or down. Music pauses while a clip or take is
playing or recording. **Music loop start** is where the track resumes when it repeats.

## Soundboards

Press **Add sounds**. Each file name becomes its first keyword.

- Separate several keywords with commas. A keyword can be more than one word.
- The message has to begin with the keyword. Normally capitals are ignored and a partial match
  counts, so `ha` also matches `Happy`.
- **Exact** requires the whole word with the same capitals.
- If several sounds match, one is chosen at random.
- **Cooldown** is the wait between any two sounds.

## Sharing and downloading

Press **Share as .zip** and send the file. Clips you removed in the editor are left out. Other media
and text files in the pack folder are included, so check the folder first.

To add someone else's pack, use **Import → Import folder** or **Import .zip**, or drop it on the
window. A folder that holds several packs imports all of them. When a pack doesn't say what kind it
is, import it from the matching section of **Customize**.

To download, paste a link under **Download a pack** and press **Download**.

- Use an `https` link that points straight to a `.zip` or a single audio or video file.
- Share links from Google Drive, Dropbox and GitHub work when the file is public.
- Downloads can be up to 1 GB and unzip to at most 2 GB.
- Only media and settings files are unpacked.

## Building a pack by hand

Create a folder inside `clips`, put audio in it and press **Refresh**.

```text
game/clips/Animal Sounds/
├── _icon.png
├── cow.wav
├── cow.png        picture for cow.wav
├── cow.txt        caption for cow.wav
└── birds/         becomes the tag "birds"
    └── owl.mp3
```

- Audio dropped straight into `clips` or `sounds` is gathered into a folder called `My clips`.
- A `.zip` dropped into any of the pack folders is unpacked, and the original moves to
  `game/imported`.
- Audio files whose names start with `_` are not treated as clips.
- New audio added to an existing pack is picked up on **Refresh**.

Without a `pack.json`, these file names are recognized:

| Pack | File names |
| --- | --- |
| Voice packs | `_icon` or `icon`, `filler`, `dub_video`, `_backing_track` |
| Contestants | `player` or `image`, otherwise the first image |
| Judges | `judge1` to `judge5`, `judge1_success`, `judge1_voice`, `scoreblip1`, `success`, `absolute_image` |
| Host | `host` or `image`, otherwise the first image |
| Studio | `background` or `backdrop`, `model`, `screen`, `music` or `music_studio`, `absolute_image` |
| Menu | `background`, `backdrop` or `video`, `logo` or `title`, `overlay`, `music` |
| Reactions | An audio file named after an [event](#reactions), such as `win.wav` |

## pack.json reference

`pack.json` sits at the top of the pack folder. Every field is optional.

```json
{
  "kind": "clips",
  "name": "Animal Sounds",
  "props": {
    "subtitle": "Noises from the farm",
    "authors": "Sam",
    "icon": "icon.png"
  },
  "clips": [
    {
      "file": "cow.wav",
      "name": "Cow",
      "caption": "Moooo!",
      "image": "cow.png",
      "tags": ["farm"],
      "start": 0.5,
      "end": 3.0
    }
  ]
}
```

| Field | Type | Meaning |
| --- | --- | --- |
| `kind` | text | One of the [kinds](#kinds-of-packs). Defaults to the folder it is in. |
| `name` | text | Display name. Defaults to the folder name. |
| `props` | object | Settings for this kind, listed below |
| `clips` | list | Clips in a voice pack |
| `judges` | list | Judges, each with `name` and `props` |
| `sounds` | list | Soundboard entries |
| `ignored` | list | Files in the folder to leave out of the pack |

Paths are relative to the pack folder and use `/`. Colors are written as `"#ffc531"`.

### Clips

| Field | Type | Meaning |
| --- | --- | --- |
| `file` | path | Audio or video file |
| `name` | text | Defaults to the file name |
| `caption` | text | Text shown during play |
| `image` | path | Picture for this clip |
| `tags` | list of text | Up to 50 tags |
| `start`, `end` | seconds | Part of the file to use. Leave both out to choose automatically. |
| `times` | list of seconds | Where the line starts in a dub scene |
| `character` | text | Who says the line |
| `dub_only` | true/false | Hide the clip outside dub mode |

### Voice pack props

| Key | Type | Meaning |
| --- | --- | --- |
| `subtitle` | text | Shown under the name |
| `authors` | text | Searchable with `author:` |
| `description` | text | Shown in the lobby |
| `icon` | image | Pack icon |
| `filler` | image | Picture for clips without one |
| `video` | video | Scene video |
| `backing` | sound | Backing track |
| `default_tags` | text | Comma-separated tags selected with the pack |
| `default_characters` | text | Comma-separated characters selected for dubbing |

### Contestant props

| Key | Type | Default |
| --- | --- | --- |
| `image` | image | Built-in figure |
| `color` | color | `#4cc9f0` |
| `color2` | color of the desk | `#0f1b52` |
| `intro` | text | None |
| `scale` | 0.4–2 | 1 |
| `lift` | −0.5–0.5 | 0 |

### Judges

```json
{
  "kind": "judges",
  "name": "Tough Crowd",
  "props": { "success": "yes.png", "blips": true },
  "judges": [
    { "name": "Dot", "props": { "image": "dot.png", "strictness": 0.6 } },
    { "name": "Max", "props": { "image": "max.png", "voter": "someviewer" } }
  ]
}
```

| Panel key | Type | Meaning |
| --- | --- | --- |
| `success` | image | Shown when a judge approves |
| `perfect` | image | Shown for a perfect score |
| `blips` | true/false | Play vote sounds along with voices. Default `true`. |

| Judge key | Type | Meaning |
| --- | --- | --- |
| `image` | image | The judge |
| `success` | image | This judge's own approval image |
| `voice` | sound | Played when this judge approves |
| `blip` | sound | Vote sound. The first judge's sound plays for the first approval, and so on. |
| `strictness` | −1–1 | Default 0 |
| `scale`, `lift` | number | Same as contestants |
| `voter` | text | Twitch name of the viewer in this seat |

### Host props

`image`, `scale` and `lift` work as for contestants. Each [event](#reactions) key holds the host's
line for that moment.

```json
{
  "kind": "host",
  "name": "Captain Mic",
  "props": {
    "image": "host.png",
    "intro": "Ahoy, {player}!",
    "score_5": "{score} points! Magnificent!",
    "win_sound": "cheer.ogg"
  }
}
```

### Reactions

Events are `intro`, `win`, `lose`, `score_0` through `score_5`, and `score_6` for a perfect score.
Add `_sound` to an event, as in `intro_sound`, to set its sound for a contestant or host.

### Studio props

| Key | Type | Default |
| --- | --- | --- |
| `backdrop` | image or video | None |
| `model` | 3D model | None |
| `model_turn` | −180–180 degrees | 0 |
| `model_zoom` | 0.3–3 | 1 |
| `lighting` | true/false, lights the model or decorates the plain set | `true` |
| `screen` | image or video behind results | None |
| `perfect` | image for a perfect score | None |
| `music` | sound | None |
| `loop_start` | 0–600 seconds | 0 |
| `color` | wall color | `#1f3fa8` |
| `color2` | floor color | `#14246b` |
| `record` | recording light | `#f2453d` |
| `wave` | clip waveform | `#7fd8f0` |
| `take` | your waveform | `#ffc531` |

### Menu props

| Key | Type | Default |
| --- | --- | --- |
| `title` | text | Clip Match |
| `logo` | image shown in place of the title | None |
| `backdrop` | image or video | None |
| `overlay` | image stretched over the lobby | None |
| `music` | sound | None |
| `loop_start` | 0–600 seconds | 0 |
| `custom_colors` | true/false | `false` |
| `color` | accent color | `#ffc531` |
| `panel` | panel color | `#1c2f80` |
| `text` | text color | `#fff4dc` |

### Soundboard

The only prop is `cooldown`, from 0 to 120 seconds with a default of 5.

```json
{
  "kind": "sounds",
  "name": "Studio Audience",
  "props": { "cooldown": 8 },
  "sounds": [
    { "file": "applause.ogg", "keywords": ["clap", "bravo"] },
    { "file": "gasp.ogg", "keywords": ["OMG"], "exact": true }
  ]
}
```

## Packs from The Choicer Voicer

Many packs made for The Choicer Voicer can be imported. The app reads common metadata such as
`_pack_info.ini`, per-clip `.ini` files with `caption`, `image`, `tags`, `dub_timestamps` and
`dub_characters`, and `config_chatter` soundboards. It also recognizes folders named `packs_voice`,
`packs_player`, `packs_judges`, `packs_host`, `packs_studio`, `packs_menu` and `packs_chatter`.

Support is partial. Features specific to that game may be missing, and 3D studios appear as a still
image. Voice Training Pro is an independent project.
