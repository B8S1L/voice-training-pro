# Privacy

[← Home](../README.md) · [User guide](GUIDE.md) · [Clip Match](CLIP-MATCH.md)

Voice Training Pro analyses your voice on your own computer. It has no accounts, ads or analytics,
and it never uploads audio. Automatic updates are off unless you turn them on.

## Audio

- **Training audio** is held in memory only. The app keeps up to the last 30 seconds for replay.
- That recording is erased when you press **Clear**, when you close the app, and five minutes after
  you stop listening. Change the delay under **Settings → Privacy → Wipe replay audio after
  stopping**.
- **Clip Match takes** stay in memory unless you press **Save**, **Keep dub** or **Export**, or turn
  on **Save every take to disk**.

## What gets saved

Out of the box, training saves nothing. Files are written only when you choose to:

| You… | The app saves |
| --- | --- |
| Turn on **Remember settings and script** | Settings, custom script, notes and up to 50 session summaries |
| Turn on **Update automatically** | That one choice |
| Press **Export CSV** | A file of session numbers, without audio or notes |
| Create, save or import a Clip Match pack, or use **Dub a video** | The pack and copies of its media |
| Save a take or keep a dub | A WAV recording |

Each session summary holds the date, voiced time, pitch statistics, intonation spread, time in
target, the target range and your note.

## Where files are stored

| Contents | Linux | Windows |
| --- | --- | --- |
| Settings and history | `~/.config/voice-training-pro/settings.json` | `%APPDATA%\voice-training-pro\settings.json` |
| Automatic update choice | `~/.config/voice-training-pro/updates.json` | `%APPDATA%\voice-training-pro\updates.json` |
| CSV exports | `~/.local/share/voice-training-pro/exports/` | `%LOCALAPPDATA%\voice-training-pro\exports\` |
| Clip Match | `~/.local/share/voice-training-pro/game/` | `%LOCALAPPDATA%\voice-training-pro\game\` |

`XDG_CONFIG_HOME` and `XDG_DATA_HOME` override these locations when set.

Inside the Clip Match folder:

| Path | Contents |
| --- | --- |
| `clips`, `players`, `judges`, `hosts`, `stages`, `menus`, `sounds` | Your packs |
| `recordings` | Takes kept by **Save every take to disk** |
| `dubs` | Dubs saved with **Keep dub** |
| `imported` | Original `.zip` files that were unpacked from a pack folder |
| `options.json` | Game options, including your Twitch channel. Only with **Remember settings and script** on. |

Files you save through a file dialog go wherever you put them.

## When the app goes online

The app connects to the internet only for features that you start or turn on yourself.

- **Updates.** When you press **Check for updates**, or while **Update automatically** is on, the
  app asks `api.github.com` for the latest release. When you press **Update now**, or when an
  automatic check finds a newer version, it downloads that version from GitHub. GitHub can see your
  IP address. The request identifies itself only as `voice-training-pro-updater`, and no settings or
  personal data are sent. Downloads sit in a temporary folder that is removed afterwards.
- **Twitch chat.** The app joins the channel's public chat as an anonymous reader at
  `irc.chat.twitch.tv`. It sends no login and posts nothing. Twitch can see your IP address. Votes
  and viewer names are held in memory during the game. If you accept a viewer's pack that names no
  author, their Twitch name is saved as its author.
- **Pack downloads.** The app fetches the link you entered or accepted. The server hosting it can see
  your IP address.

## Deleting your data

- **One session or all history:** use **Delete** or **Clear History** in **History**.
- **All settings and history:** turn off **Remember settings and script** and confirm. This also
  deletes saved Clip Match options.
- **Automatic update choice:** turn off **Update automatically**.
- **A pack:** use **Delete** in the editor. Dubs kept for that pack remain in the `dubs` folder.
- **Everything:** close the app and delete the folders listed above. On Windows, the uninstaller can
  do this when you tick **Also delete my settings, history, packs and recordings**.

## Backing up or moving

Close the app and copy the `voice-training-pro` folders listed above to the same places on the other
computer.

## Sharing packs

A shared pack includes the media and text files in its folder. Clips removed in the editor are left
out. Check the folder with **Open folder** before you share it.
