#!/usr/bin/env bash
# Build an AppImage from a release binary.
# Usage: packaging/appimage/build-appimage.sh [binary] [output-dir]
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
bin="${1:-$root/target/release/voice-training-pro}"
out="${2:-$root/dist}"
app=voice-training-pro
arch="$(uname -m)"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n1)"

if [[ ! -x "$bin" ]]; then
  cargo build --release --locked --manifest-path "$root/Cargo.toml"
  bin="$root/target/release/$app"
fi

mkdir -p "$out"
out="$(cd "$out" && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
appdir="$work/$app.AppDir"

install -Dm755 "$bin" "$appdir/usr/bin/$app"
install -Dm644 "$root/packaging/$app.desktop" "$appdir/usr/share/applications/$app.desktop"
install -Dm644 "$root/packaging/$app.svg" "$appdir/usr/share/icons/hicolor/scalable/apps/$app.svg"
install -Dm644 "$root/LICENSE" "$appdir/usr/share/licenses/$app/LICENSE"
install -Dm644 "$root/assets/fonts/OFL.txt" "$appdir/usr/share/licenses/$app/FONT-LICENSES.txt"
cp "$root/packaging/$app.desktop" "$appdir/$app.desktop"
install -Dm644 "$root/packaging/$app.png" "$appdir/usr/share/icons/hicolor/256x256/apps/$app.png"
cp "$root/packaging/$app.png" "$appdir/$app.png"
ln -s "$app.png" "$appdir/.DirIcon"

cat > "$appdir/AppRun" <<RUN
#!/bin/sh
here="\$(dirname "\$(readlink -f "\$0")")"
exec "\$here/usr/bin/$app" "\$@"
RUN
chmod +x "$appdir/AppRun"

tool="${APPIMAGETOOL:-$(command -v appimagetool || true)}"
if [[ -z "$tool" ]]; then
  tool="$work/appimagetool"
  curl -fsSL -o "$tool" "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-$arch.AppImage"
  chmod +x "$tool"
fi

# Graphics and audio libraries come from the host system, as is usual for AppImages.
ARCH="$arch" APPIMAGE_EXTRACT_AND_RUN=1 "$tool" --no-appstream "$appdir" "$out/VoiceTrainingPro-$version-$arch.AppImage"
