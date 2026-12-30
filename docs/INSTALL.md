# Installation

[← Home](../README.md) · [User guide](GUIDE.md) · [Troubleshooting](TROUBLESHOOTING.md)

## Requirements

| | Windows | Linux |
| --- | --- | --- |
| System | Windows 10 or 11, 64-bit | 64-bit x86 desktop Linux (glibc 2.35 or newer, such as Ubuntu 22.04) |
| Audio | Any microphone Windows recognizes | PipeWire with `pipewire-pulse`, PulseAudio or ALSA |
| Graphics | OpenGL driver | OpenGL driver, on Wayland or X11 |

### Optional extras

| Program | Needed for | Windows | Linux |
| --- | --- | --- | --- |
| [FFmpeg](https://ffmpeg.org/) | Showing video and opening less common formats | `winget install Gyan.FFmpeg` | `sudo apt install ffmpeg` or `sudo pacman -S ffmpeg` |
| `curl` | Updates and downloading packs | Included | Included on most distributions |
| `xdg-desktop-portal` | File picker | Not needed | Usually included with your desktop |

Restart Voice Training Pro after installing FFmpeg. The `ffmpeg` command has to be on your `PATH`.

## Windows

1. Download `voice-training-pro-<version>-x86_64-windows-setup.exe` from the
   [Releases page](https://github.com/B8S1L/voice-training-pro/releases/latest).
2. Run it. If SmartScreen appears, choose **More info → Run anyway**.
3. Follow the steps. A Start menu shortcut is created by default, and a desktop shortcut is optional.

The installer works in English, Spanish, French, German and Portuguese. It installs for your user
only, in `%LOCALAPPDATA%\Programs\Voice Training Pro`, so it needs no administrator rights. For a
silent install, run the installer with `/S`.

**Portable copy:** extract `voice-training-pro-<version>-x86_64-windows.zip` anywhere and run
`voice-training-pro.exe`.

Allow desktop apps to use the microphone under **Settings → Privacy & security → Microphone**.

## Linux

### AppImage

```bash
chmod +x VoiceTrainingPro-*.AppImage
./VoiceTrainingPro-*.AppImage
```

If your system has no FUSE, start it with `--appimage-extract-and-run`.

### Tarball

```bash
tar -xzf voice-training-pro-*-x86_64-linux.tar.gz
cd voice-training-pro-*-x86_64-linux
./voice-training-pro
```

To add it to your app menu, run this inside the extracted folder:

```bash
install -Dm755 voice-training-pro ~/.local/bin/voice-training-pro
install -Dm644 voice-training-pro.svg ~/.local/share/icons/hicolor/scalable/apps/voice-training-pro.svg
install -Dm644 voice-training-pro.desktop ~/.local/share/applications/voice-training-pro.desktop
sed -i "s|^Exec=.*|Exec=$HOME/.local/bin/voice-training-pro|" ~/.local/share/applications/voice-training-pro.desktop
```

### Arch Linux and CachyOS

```bash
git clone https://github.com/B8S1L/voice-training-pro.git
cd voice-training-pro/packaging/aur
makepkg -si
```

Install `pipewire-pulse` to see all of your PipeWire devices.

## Check a download

Each release includes a `SHA256SUMS` file. On Linux, put it beside your download and run
`sha256sum -c --ignore-missing SHA256SUMS`. On Windows, compare it with the output of
`Get-FileHash <file>` in PowerShell. The built-in updater does this check for you.

## Build from source

Install Rust 1.89 or newer with [rustup](https://rustup.rs/).

**Debian and Ubuntu**

```bash
sudo apt install build-essential pkg-config libasound2-dev \
  libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev \
  libxrandr-dev libxi-dev libgl1-mesa-dev
```

**Arch and CachyOS**

```bash
sudo pacman -S --needed base-devel pkgconf alsa-lib libxkbcommon wayland \
  libx11 libxcursor libxrandr libxi libglvnd
```

**Windows:** use the MSVC toolchain and the Visual Studio C++ Build Tools that rustup offers.

Then build and run:

```bash
git clone https://github.com/B8S1L/voice-training-pro.git
cd voice-training-pro
cargo run --release
```

The finished program is `target/release/voice-training-pro`, or `voice-training-pro.exe` on Windows.

## Update

Open **Settings → Updates** and press **Check for updates**, then **Update now**. Turn on **Update
automatically** to have the app do this for you. See the [user guide](GUIDE.md#updates).

- The updater replaces the program file where it is, so keep the app in a folder you can write to.
- An AppImage keeps its old file name after an update. **Settings → Updates** shows the real version.
- The guides that came with your download aren't refreshed. The newest ones are always on
  [GitHub](https://github.com/B8S1L/voice-training-pro/tree/main/docs).
- On Linux the updater needs `curl`.

Versions before 1.5.0 have no updater. To update by hand, run the newer installer over the old one,
or replace your AppImage or extracted files. Arch users pull the latest PKGBUILD with `git pull` and
run `makepkg -si` again. Either way, your settings, history and Clip Match packs are kept separately
and carry over.

## Uninstall

- **Windows installer:** open **Settings → Apps**, find Voice Training Pro and choose **Uninstall**.
  Your data is kept unless you tick **Also delete my settings, history, packs and recordings**.
- **Portable, AppImage or tarball:** delete the files.
- **Arch:** `sudo pacman -R voice-training-pro`.

To remove leftover data, delete the folders listed in [Privacy](PRIVACY.md#where-files-are-stored).
