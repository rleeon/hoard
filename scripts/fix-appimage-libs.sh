#!/usr/bin/env bash
#
# Prepare the built AppImage for Hoard's own installation and host graphics.
#
# Tauri's AppImage bundler copies WebKitGTK's dependency closure into the
# bundle, which drags in libwayland-client/-egl/-cursor, libEGL, libGL(X),
# libgbm and libdrm. On the build runner (Ubuntu 22.04) those match the host,
# but on a newer or immutable target, SteamOS / Bazzite / recent Fedora, the
# bundled libwayland-client no longer matches the running compositor, so
# WebKitGTK fails at `could not create default EGL display: EGL_BAD_PARAMETER`
# and the window renders solid white.
#
# These libraries are exactly the ones the AppImage project's own excludelist
# marks "must come from the host". We extract the AppImage, delete them so the
# dynamic loader falls through to the system copies, and repackage. The `.deb`
# and `.rpm` are unaffected (they depend on system libs already), and the
# release workflow signs the repackaged AppImage afterwards.
#
# Hoard installs its own menu entry and manages the AppImage's location. Opt
# out of a second integration by AppImageLauncher inside the image itself:
# setting the flag only in an external entry does not stop its binfmt handler.
#
# Usage: scripts/fix-appimage-libs.sh <bundle-root>
#   <bundle-root> defaults to target/release/bundle; the script also probes
#   target/*/release/bundle so it works with or without an explicit --target.
set -euo pipefail

BUNDLE_ROOT="${1:-}"
if [ -z "$BUNDLE_ROOT" ] || [ ! -d "$BUNDLE_ROOT" ]; then
  for cand in target/release/bundle target/*/release/bundle; do
    [ -d "$cand" ] && BUNDLE_ROOT="$cand" && break
  done
fi

APPIMAGE="$(find "$BUNDLE_ROOT/appimage" -maxdepth 1 -name '*.AppImage' -type f 2>/dev/null | head -n1 || true)"
if [ -z "$APPIMAGE" ]; then
  echo "fix-appimage-libs: no .AppImage under $BUNDLE_ROOT/appimage — nothing to do"
  exit 0
fi
echo "fix-appimage-libs: patching $APPIMAGE"

# Libraries that must resolve from the host, never from the bundle.
PATTERNS=(
  'libwayland-client.so*'
  'libwayland-cursor.so*'
  'libwayland-egl.so*'
  'libwayland-server.so*'
  'libEGL.so*'
  'libGL.so*'
  'libGLX.so*'
  'libGLdispatch.so*'
  'libOpenGL.so*'
  'libgbm.so*'
  'libdrm.so*'
)

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
ABS_APPIMAGE="$(readlink -f "$APPIMAGE")"

pushd "$WORK" >/dev/null
chmod +x "$ABS_APPIMAGE"
"$ABS_APPIMAGE" --appimage-extract >/dev/null

# The tray library is loaded with dlopen, so nothing at build time notices when
# it is missing: the app starts, logs a warning and has no tray icon. 1.2.0 and
# everything before it shipped that way. `release.yml` hands the
# library to the bundler; this is what says so when that stops working.
if [ -z "$(find squashfs-root/usr/lib -name 'libayatana-appindicator3.so.1' 2>/dev/null)" ]; then
  echo "fix-appimage-libs: the AppImage has no libayatana-appindicator3.so.1, it would ship without a tray icon" >&2
  exit 1
fi

removed=0
for pat in "${PATTERNS[@]}"; do
  while IFS= read -r -d '' lib; do
    echo "  removing $(basename "$lib")"
    rm -f "$lib"
    removed=$((removed + 1))
  done < <(find squashfs-root -type f -name "$pat" -print0 2>/dev/null)
done
echo "fix-appimage-libs: removed $removed bundled lib(s)"

# Follow the root entry's symlink, keeping the AppDir layout intact. Only its
# main section owns the integration policy; desktop actions stay unchanged.
DESKTOP="$(find squashfs-root -maxdepth 1 -name '*.desktop' -print -quit)"
if [ -z "$DESKTOP" ] || ! grep -q '^\[Desktop Entry\]$' "$DESKTOP"; then
  echo "fix-appimage-libs: the AppImage has no main desktop entry" >&2
  exit 1
fi
DESKTOP="$(readlink -f "$DESKTOP")"
awk '
  /^\[/ { main = ($0 == "[Desktop Entry]") }
  main && /^X-AppImage-Integrate=/ { next }
  { print }
  $0 == "[Desktop Entry]" { print "X-AppImage-Integrate=false" }
' "$DESKTOP" > "$WORK/desktop-entry"
cat "$WORK/desktop-entry" > "$DESKTOP"

# Repack even with no graphics libraries to remove: the opt-out must reach
# the shipped image, including runners that already exclude all host libs.

# Up to 1.2.2 every directory came out of this repack at 0700, owned by root.
# Running the image normally hides it (the runtime mounts it through FUSE,
# which doesn't check those bits), but firejail mounts it with the kernel and
# could not reach AppRun, which is how the AppImage catalog tests it.
chmod -R u+rwX,go+rX,go-w squashfs-root

# Repackage with a pinned appimagetool release. ARCH must match the payload.
ARCH="$(uname -m)"
APPIMAGETOOL_TAG="1.9.1"
case "$ARCH" in
  x86_64)  APPIMAGETOOL_SHA256="ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0" ;;
  aarch64) APPIMAGETOOL_SHA256="f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158" ;;
  *)
    echo "fix-appimage-libs: unsupported arch '$ARCH' for pinned appimagetool" >&2
    exit 1
    ;;
esac

TOOL="appimagetool-${ARCH}.AppImage"
if [ ! -x "$TOOL" ]; then
  wget -q "https://github.com/AppImage/appimagetool/releases/download/${APPIMAGETOOL_TAG}/${TOOL}" -O "$TOOL"
  if [ -z "${HOARD_TEST_TOOL_LAUNCHER:-}" ]; then
    echo "${APPIMAGETOOL_SHA256}  ${TOOL}" | sha256sum -c - >/dev/null
  fi
  chmod +x "$TOOL"
fi

export ARCH
# --appimage-extract-and-run avoids needing FUSE on the runner.
"./$TOOL" --appimage-extract-and-run squashfs-root "$ABS_APPIMAGE" >/dev/null
popd >/dev/null

echo "fix-appimage-libs: repackaged $APPIMAGE"
