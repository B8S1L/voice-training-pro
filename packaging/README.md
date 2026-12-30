# Packaging and releases

- `voice-training-pro.desktop`, `voice-training-pro.svg` and `voice-training-pro.png` are the launcher
  and icons.
- `appimage/build-appimage.sh` builds an AppImage into `dist/`. It uses `appimagetool` from your
  `PATH` or `$APPIMAGETOOL`, and downloads it if neither is set.
- `aur/PKGBUILD` is an Arch Linux package recipe. After tagging a release, set `pkgver`, replace
  `SKIP` with the tarball checksum (`updpkgsums`), and run `makepkg -si`.
- `.github/workflows/release.yml` builds a Linux tarball, an AppImage and a Windows zip and attaches
  them to a GitHub release whenever a `v*` tag is pushed.
- `release-notes.sh` pulls the current version's section out of `CHANGELOG.md`. CI and the release
  workflow both fail if that section is missing, and the release page shows it as the release notes.

## Making a release

1. Bump `version` in `Cargo.toml` and `pkgver` in `aur/PKGBUILD`.
2. Add a `## [x.y.z] - YYYY-MM-DD` section to `CHANGELOG.md` describing the changes.
3. Run `cargo test` and `packaging/release-notes.sh` to confirm everything is in place.
4. Commit, tag the commit `vx.y.z`, and push the commit and the tag.

The release workflow then builds the Linux and Windows packages, writes `SHA256SUMS`, and publishes
the release with the changelog section as its notes.

For a Windows-only hotfix, put `<!-- windows-only -->` on its own line in that changelog section.
The workflow then builds only the Windows zip, titles the release as a Windows hotfix, and reattaches
the Linux packages from the previous release.
