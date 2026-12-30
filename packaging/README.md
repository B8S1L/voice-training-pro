# Packaging and releases

[← Home](../README.md) · [Contributing](../CONTRIBUTING.md)

## Files

| Path | Purpose |
| --- | --- |
| `voice-training-pro.desktop`, `.svg`, `.png` | Linux launcher and icons |
| `appimage/build-appimage.sh` | Builds the AppImage |
| `aur/PKGBUILD` | Arch Linux recipe |
| `windows/installer.nsi` | NSIS installer script |
| `windows/build-installer.ps1` | Builds the installer |
| `windows/test-installer.ps1` | Silently installs and uninstalls it |
| `windows/sign.ps1` | Optional code signing |
| `windows/voice-training-pro.ico` | Windows icon, embedded by `build.rs` |
| `release-notes.sh` | Extracts one version's notes from `CHANGELOG.md` |

## Building packages locally

**AppImage.** Builds into `dist/`. It uses `$APPIMAGETOOL` or `appimagetool` from `PATH`, and
downloads the tool otherwise.

```bash
cargo build --release --locked
packaging/appimage/build-appimage.sh
```

**Arch Linux.** The recipe builds from the tagged source on GitHub.

```bash
cd packaging/aur
makepkg -si
```

Before submitting to the AUR, replace `SKIP` with a real checksum using `updpkgsums`.

**Windows installer.** Needs [NSIS 3](https://nsis.sourceforge.io/), which the script installs with
Chocolatey if missing.

```powershell
cargo build --release --locked
$setup = ./packaging/windows/build-installer.ps1 | Select-Object -Last 1
./packaging/windows/test-installer.ps1 -Installer $setup
```

The installer supports `/S` for silent installs and `/D=<path>` to choose a folder. Its uninstaller
deletes only files it installed, so add any newly shipped file to the uninstall section.

## Making a release

Every release needs patch notes and documentation for what it adds. Before you start, review the
changes since the previous release with `git log <previous tag>..HEAD`, and update `README.md` and
the pages in `docs/` to cover them.

1. Set `version` in `Cargo.toml` and `pkgver` in `packaging/aur/PKGBUILD`.
2. Run `cargo update -p voice-training-pro` to refresh `Cargo.lock`.
3. Turn `## [Unreleased]` in `CHANGELOG.md` into `## [x.y.z] - YYYY-MM-DD`. The section needs at
   least one `- ` bullet. Use absolute links, since the text is shown on the release page.
4. Check everything:

   ```bash
   cargo test --locked
   packaging/release-notes.sh
   ```

5. Commit, tag and push:

   ```bash
   git add Cargo.toml Cargo.lock CHANGELOG.md packaging docs
   git commit -m "Release Voice Training Pro x.y.z"
   git tag vx.y.z
   git push origin main vx.y.z
   ```

## What the workflow does

`.github/workflows/release.yml` runs for every `v*` tag.

1. Confirms the tag matches `Cargo.toml` and that release notes exist.
2. Tests and builds on Ubuntu 22.04 and Windows.
3. Packages a Linux tarball, an AppImage, a Windows installer and a Windows zip. The tarball, zip and
   installer include the documentation.
4. Writes `SHA256SUMS` and publishes the GitHub release with the changelog section as its notes.

### In-app updates

The updater in `src/update.rs` depends on the current file names and on `SHA256SUMS`. Keep them
unchanged, or older copies of the app won't find new releases. The program also has to stay at the
top of the folder inside the tarball and zip. The release notes are shown in the app under
**What's new**, without the **Downloads** section the workflow adds.

### Windows-only hotfix

Put `<!-- windows-only -->` on its own line in the changelog section. Only the Windows packages are
built, the title says Windows hotfix, and the Linux packages from the previous release are attached
again.

## Code signing

Set these repository secrets to sign Windows builds:

| Secret | Value |
| --- | --- |
| `WINDOWS_CERT_PFX` | Base64-encoded `.pfx` certificate |
| `WINDOWS_CERT_PASSWORD` | Its password |

Without them, builds are unsigned. Locally, `WINDOWS_TIMESTAMP_URL` overrides the timestamp server.
