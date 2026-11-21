#!/usr/bin/env bash
# package-appimage.sh: build johjoh-<version>-<arch>.AppImage.
#
#   tools/package-appimage.sh
#
# Both binaries carry the bundle (see tools/package-windows.ps1); the
# AppImage adds the desktop entry, icon and an AppRun that starts the GUI, or
# the CLI with `johjoh.AppImage cli ...`.
#
# Needs a staged bundle: manifests/bundle.toml (from tools/stage-bundle.ps1,
# platform-neutral) plus tools/stage-tools-linux.sh for the Linux tools.
# Build on the oldest distribution you want to support: the binaries need a
# glibc at least as new as the build machine's.
set -euo pipefail

here=$(cd "$(dirname "$0")/.." && pwd)
arch=$(uname -m)
version=$(sed -n 's/^version *= *"\([^"]*\)".*/\1/p' "$here/Cargo.toml" | head -n1)
target_dir="${CARGO_TARGET_DIR:-$here/target}"
out_dir="${OUT_DIR:-$here/dist}"
work="$target_dir/appimage"

test -f "$here/bundled/native/linux-$arch/tools.toml" ||
  { echo "no staged Linux tools; run tools/stage-tools-linux.sh first" >&2; exit 1; }

(cd "$here" && cargo build --release --locked -p johjoh-cli -p johjoh-gui \
  --features johjoh-cli/embedded-bundle,johjoh-gui/embedded-bundle)

# appimagetool, pinned by version and hash.
APPIMAGETOOL_VERSION=1.9.0
APPIMAGETOOL_URL="https://github.com/AppImage/appimagetool/releases/download/$APPIMAGETOOL_VERSION/appimagetool-$arch.AppImage"
APPIMAGETOOL_SHA256_x86_64=46fdd785094c7f6e545b61afcfb0f3d98d8eab243f644b4b17698c01d06083d1
tool="$work/appimagetool-$APPIMAGETOOL_VERSION-$arch.AppImage"
mkdir -p "$work"
if [ ! -x "$tool" ]; then
  curl -fsSL -o "$tool.part" "$APPIMAGETOOL_URL"
  mv "$tool.part" "$tool"
  chmod +x "$tool"
fi
want_var="APPIMAGETOOL_SHA256_$arch"
want="${!want_var:-}"
got=$(sha256sum "$tool" | cut -d' ' -f1)
if [ "$got" != "$want" ]; then
  echo "appimagetool hash mismatch: got $got, pinned ${want:-nothing}" >&2
  exit 1
fi

appdir="$work/johjoh.AppDir"
rm -rf -- "$appdir"
install -Dm755 "$target_dir/release/johjoh-gui" "$appdir/usr/bin/johjoh-gui"
install -Dm755 "$target_dir/release/johjoh" "$appdir/usr/bin/johjoh"
install -Dm755 "$here/packaging/linux/AppRun" "$appdir/AppRun"
install -Dm644 "$here/packaging/linux/johjoh.desktop" "$appdir/johjoh.desktop"
install -Dm644 "$here/packaging/linux/johjoh.desktop" "$appdir/usr/share/applications/johjoh.desktop"
install -Dm644 "$here/packaging/johjoh.svg" "$appdir/johjoh.svg"
install -Dm644 "$here/packaging/johjoh.svg" "$appdir/usr/share/icons/hicolor/scalable/apps/johjoh.svg"
install -Dm644 "$here/THIRD_PARTY.md" "$appdir/usr/share/doc/johjoh/THIRD_PARTY.md"
for f in "$here"/bundled/licenses/* "$here"/packaging/licenses/*; do
  install -Dm644 "$f" "$appdir/usr/share/doc/johjoh/licenses/$(basename "$f")"
done
install -Dm644 "$here/LICENSE" "$appdir/usr/share/doc/johjoh/LICENSE"

mkdir -p "$out_dir"
out="$out_dir/johjoh-$version-$arch.AppImage"
# --appimage-extract-and-run: works without FUSE (containers, WSL, CI).
ARCH="$arch" "$tool" --appimage-extract-and-run --no-appstream "$appdir" "$out"
sha256sum "$out"
