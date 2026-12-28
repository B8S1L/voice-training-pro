# Packaging

- `voice-training-pro.desktop` and `voice-training-pro.svg` are the launcher and icon.
- `appimage/build-appimage.sh` builds an AppImage into `dist/`. It uses `appimagetool` from your
  `PATH` or `$APPIMAGETOOL`, and downloads it if neither is set.
- `aur/PKGBUILD` is an Arch Linux package recipe. After tagging a release, set `pkgver`, replace
  `SKIP` with the tarball checksum (`updpkgsums`), and run `makepkg -si`.
- `.github/workflows/release.yml` builds a tarball and an AppImage and attaches them to a GitHub
  release whenever a `v*` tag is pushed.
