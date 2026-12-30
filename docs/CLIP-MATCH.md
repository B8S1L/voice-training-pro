# Clip Match

[← Home](../README.md) · [Making packs](PACKS.md) · [Troubleshooting](TROUBLESHOOTING.md)

Clip Match is a game inside Voice Training Pro, inspired by The Choicer Voicer. You hear a clip, copy
it with your own voice and get a score.

- [Getting started](#getting-started)
- [Controls](#controls)
- [Game Show](#game-show)
- [Practice](#practice)
- [Scoring](#scoring)
- [Dubbing](#dubbing)
- [Twitch](#twitch)
- [Options](#options)
- [Recordings](#recordings)

## Getting started

1. Choose your microphone in the header. Clip Match also uses your output device, input boost and
   noise gate from **Settings**.
2. Press **Clip Match** or **M**.
3. Press **Add clips**, or drop files onto the window. No clips come with the app.
4. Choose **Game Show**, **Practice** or **Twitch Show**.

![The Clip Match lobby](images/lobby.jpg)

### Supported files

| | Formats |
| --- | --- |
| Built in | WAV, MP3, OGG, FLAC, M4A, AAC, and the sound in MP4, MOV and MKV files |
| With [FFmpeg](https://ffmpeg.org/) | Video playback, Opus, AC-3, AVI, WMA and surround AAC |

Clips last from about half a second up to 60 seconds. Audio files up to 60 seconds and videos up to
12 seconds play in full. From anything longer, the app picks an excerpt of about six seconds, which
you can change in the [editor](PACKS.md#editing-clips).

### Choosing clips

- Clips added on the **Play** tab go into a temporary pack. Press **Save pack** to keep it for next
  time.
- Click a pack to add it to the game. Click the highlighted pack again to remove it. Several packs
  can be in play at once.
- **Search** finds packs by name or subtitle. Type `author:name` to search by author.
- Pick **Tags** to play only clips that carry one of them.
- Choose how clips are picked: **Random**, **In order**, or **Even per pack**, which gives each pack
  the same chance.
- **Cast and stage** sets the contestants, judges, host, studio, menu and soundboard. See
  [Making packs](PACKS.md) to create your own.

## Controls

| Key | Action |
| --- | --- |
| **Space** | The main button: start, record, stop, continue or end voting |
| **L** | Listen to the clip again |
| **R** | Replay your take |
| **N** | Next clip, or skip in Practice and Dub |
| **S** | App settings |
| **?** or **F1** | Shortcut list |
| **M** | Back to training |

Press **Leave** to return to the lobby. The app checks with you first if you would lose progress.

## Game Show

Set **Players** (1 to 4) and **Rounds** (1 to 50). Everyone plays on the same computer and takes one
turn per round.

![Judges voting on a take in Game Show](images/show.jpg)

1. The host welcomes the players. Press **Start**.
2. Listen to the clip.
3. Press **Record** and perform after the countdown. Recording stops by itself, or earlier with
   **Stop**.
4. Your take plays back and the judges vote.
5. Press **Next**.

Each judge who approves gives you one point. The player with the most points wins, and tied players
share the win. When you play alone, you win by averaging at least 3 votes out of 5 per round. Change
that with **Votes needed to win alone**.

![The winner screen](images/winner.jpg)

## Practice

Practice runs through every selected clip and starts over at the end. You can retry as often as you
like. **Play** beside a clip in the lobby starts with that clip.

![A practice result with the score breakdown](images/practice.jpg)

Your best score for each clip appears in the lobby. Best scores are cleared when you refresh the
pack list or close the app.

## Scoring

Each take gets a score out of 100, made of three parts.

| Part | Default weight | What it compares |
| --- | --- | --- |
| Pitch | 40 | How high or low you are and the shape of your melody |
| Timing | 30 | Your pace and rhythm |
| Sound | 30 | Your vowel shapes and overall brightness |

If a clip has too little pitch to measure, such as a whisper or a noise, only timing and sound count.
A tip after each take points out what to work on.

| Score | Verdict |
| --- | --- |
| 90–100 | Spot on! |
| 75–89 | Great impression! |
| 55–74 | Getting close! |
| 35–54 | Keep practising! |
| 0–34 | That was… creative. |

In Game Show, each computer judge has their own passing score, with a little variation from turn to
turn. A score of 97 or more wins all their votes and counts as a perfect score.

To make the game easier, lower **Strictness** or turn on **Judge the melody in any key**, which
ignores the difference between your natural pitch and the clip's. Scores are meant for fun.

## Dubbing

Dubbing replaces the voices in a scene with yours. Install FFmpeg to see the picture.

1. Press **Dub a video** and choose a video. The first 10 minutes are used.
2. The app saves it as a pack and cuts the sound into lines of up to about six seconds.
3. Optionally press **Edit** to fix the cuts, add captions and characters, or choose a backing track.
   See [Making packs](PACKS.md#dub-scenes).
4. Select the pack and choose **Line by line** or **Freestyle**.

If the lines have characters, pick the ones you want to voice. The others keep their original voices.

### Line by line

Hear each line and record your version. Use the numbered buttons to jump to any line, **Try again**
to redo one and **Finish** to stop early. Lines you skip stay silent.

### Freestyle

Voice the whole scene in one take. During recording you hear the backing track, or the other
characters if you picked some. To hear the original audio, turn on **Hear the original in freestyle**
and wear headphones.

### Background sound

A backing track plays under your voice for the whole scene. Without one, a line-by-line dub keeps the
original sound between the lines.

### Keeping your dub

- **Watch** plays the result.
- **Keep dub** saves it with the pack. Watch it again later from the lobby.
- **Export** saves the audio as a WAV file wherever you like.

If your voice lands late, raise **Microphone delay** in **Options**.

## Twitch

Let your chat take part in the show. Press **Twitch Show** and enter your channel, or connect under
**Options → Twitch chat**. The app reads chat anonymously. It needs no login and never posts. Leaving
Clip Match disconnects.

### Voting

| Choice | How chat votes |
| --- | --- |
| **Judges** | The computer judges vote. In a Twitch Show this becomes **Yes or no**. |
| **Yes or no** | Chat types one of your yes or no words. |
| **0–5** | Chat types a number from 0 to 5. |

- The whole message has to be the vote. Each viewer has one vote and can change it.
- The average decides how many judges approve.
- Voting ends when time runs out, when you press **End voting**, or at an optional vote count or
  silence limit.
- If chat isn't connected or nobody votes, the computer judges decide.

To give one viewer a judge's seat, put their Twitch name in that judge's **Twitch voter** field. They
control only that judge, and a score of 3 or more counts as yes. With voting set to **Judges**, only
these viewers vote.

### Chat commands

| Command | What it does |
| --- | --- |
| `!pick 1` or `!choose 1` | Votes for one of up to three clips offered before a turn |
| `!pack <link>` or `!submit <link>` | Offers you a pack |

Both are off until you enable them in **Options**.

### Soundboard

Choose a soundboard under **Cast and stage**. When a chat message starts with one of its keywords,
that sound plays and the viewer's name appears. Sounds play only during a game, never while someone
is recording, and wait for a cooldown between plays. Use recordings from your viewers to put them in
the show.

### Packs from viewers

Offers wait under **Packs from viewers** on the **Play** tab. Nothing is downloaded until you decide.

- **Accept** adds the clips to your game.
- **Use as soundboard** turns them into sounds chat can trigger.
- **Decline** drops the offer.

Each viewer can have one offer waiting, up to 20 in total. Only accept links from people you trust.

## Options

| Game | Default | Range or effect |
| --- | --- | --- |
| Countdown | 1.5 s | 0–5 s |
| Extra recording time | 1.5 s | 0–10 s added to the clip's length |
| Longest clip | 60 s | 2–60 s. Longer trimmed clips are left out. |
| Prefer new clips | 100% | Chance of picking a clip you haven't heard yet |
| Votes needed to win alone | 3 | 0–5 average votes per round |
| Play each clip automatically | On | Plays the clip when a turn begins |
| Replay each take before judging | On | Plays your take in Game Show |
| Allow retakes in the game show | Off | A retake replaces your points for that turn |
| Show the guide while recording | On | Shows the clip's waveform as you record |
| Show captions | On | Shows clip captions |
| Use folder names as tags | On | Subfolders in a pack count as tags |
| Save every take to disk | Off | Keeps each take as a WAV file |
| Reduce motion | Off | Uses short fades, no confetti and still backgrounds |

**Reduce motion** starts on when animations are turned off in Windows, KDE or GNOME settings.

| Scoring | Default | Range or effect |
| --- | --- | --- |
| Pitch, Timing, Sound | 40, 30, 30 | 0–100, relative to each other |
| Strictness | 0 | −1 (lenient) to 1 (strict) |
| Judge the melody in any key | Off | Compares the melody shape in your own range |

| Volume | Default |
| --- | --- |
| Clips | 90% |
| Your voice | 90% |
| Effects | 60% |
| Music | 30% |
| Backing track | 70% |

| Dub | Default | Range or effect |
| --- | --- | --- |
| Order | In order | In order or Random |
| Show captions | On | Shows captions while dubbing |
| Hear the original in freestyle | Off | Plays the original audio while you record |
| Microphone delay | 0.1 s | 0–0.6 s trimmed from the start of dub recordings |

| Twitch chat | Default | Range or effect |
| --- | --- | --- |
| Voting | Judges | Judges, Yes or no, 0–5 |
| Yes words | yes, 1, good | Separated by commas |
| No words | no, 0, bad | Separated by commas |
| Voting time | 35 s | 5–120 s |
| Stop after silence | 0 | 0–60 s. 0 is off. |
| Stop after votes | 0 | 0–500. 0 is off. |
| Let chat choose clips with !pick | Off | Offers clips before each turn |
| Time to choose | 20 s | 5–90 s |
| Let viewers offer packs with !pack | Off | Collects offers for your approval |

**Reset options** restores the defaults and keeps your chosen cast and stage. Options are remembered
between launches when **Remember settings and script** is on in **Settings → Privacy**.

## Recordings

Takes stay in memory and are discarded when you move on or leave. To keep one from Game Show or
Practice, press **Save** after the take or turn on **Save every take to disk**. See [Privacy](PRIVACY.md) for where files go.
