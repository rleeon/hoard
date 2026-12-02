#!/usr/bin/env bash
# Fast per-runner smoke checks for freshly built release artifacts.
#
# Runs inside each matrix build job before uploading artifacts so broken
# packaging (too-new glibc floor, 0700 AppImage dirs, missing tray library,
# bundled host graphics/OpenSSL libs, crashing Hoard Setup) fails the build
# before anything reaches the draft release.
#
# Usage:
#   scripts/verify-release-artifacts.sh <os> <arch> <version> <dist-dir> [is-tag]
#     os:      linux | windows | macos
#     arch:    x86_64 | aarch64
#     version: X.Y.Z | dev
#     is-tag:  true | false (optional, default false)
set -euo pipefail

OS="${1:?usage: verify-release-artifacts.sh <os> <arch> <version> <dist-dir> [is-tag]}"
ARCH="${2:?missing arch}"
VERSION="${3:?missing version}"
DIST_DIR="${4:?missing dist-dir}"
IS_TAG="${5:-false}"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

fail() {
  echo "::error::verify-release-artifacts: $*" >&2
  exit 1
}

check_sha256() {
  local file="$1"
  local base
  base="$(basename "$file")"
  test -f "$file" || fail "missing expected artifact: $file"
  test -f "${file}.sha256" || fail "missing checksum sidecar: ${file}.sha256"
  if command -v sha256sum >/dev/null 2>&1; then
    (cd "$(dirname "$file")" && sha256sum -c "${base}.sha256" >/dev/null) \
      || fail "sha256 mismatch for $base"
  else
    (cd "$(dirname "$file")" && shasum -a 256 -c "${base}.sha256" >/dev/null) \
      || fail "sha256 mismatch for $base"
  fi
}

check_version_output() {
  local bin="$1"
  local out
  out="$("$bin" --version 2>&1)" || fail "$bin --version failed: $out"
  echo "  $bin --version -> $out"
  if [ "$VERSION" != "dev" ]; then
    echo "$out" | grep -qF "$VERSION" \
      || fail "$bin --version ('$out') does not contain expected version $VERSION"
  fi
}

# ---- Core tarball (all platforms)
TARBALL="${DIST_DIR}/hoard-${VERSION}-${OS}-${ARCH}.tar.gz"
check_sha256 "$TARBALL"

CORE_DIR="$WORK/core"
mkdir -p "$CORE_DIR"
tar -xzf "$TARBALL" -C "$CORE_DIR"
CORE_ROOT="${CORE_DIR}/hoard-${VERSION}-${OS}-${ARCH}"
test -d "$CORE_ROOT" || fail "core tarball missing root dir hoard-${VERSION}-${OS}-${ARCH}"

EXT=""
[ "$OS" = "windows" ] && EXT=".exe"

for bin in hoard hoardd; do
  test -x "${CORE_ROOT}/${bin}${EXT}" || fail "core tarball missing executable ${bin}${EXT}"
  check_version_output "${CORE_ROOT}/${bin}${EXT}"
done

# ---- Linux checks
check_glibc_ceiling() {
  local bin="$1"
  local max_minor=35
  local versions
  versions="$(readelf -V "$bin" 2>/dev/null | grep -oE 'GLIBC_[0-9]+\.[0-9]+(\.[0-9]+)?' | sort -u || true)"
  for v in $versions; do
    local ver="${v#GLIBC_}"
    local major minor
    major="$(echo "$ver" | cut -d. -f1)"
    minor="$(echo "$ver" | cut -d. -f2)"
    if [ "$major" -gt 2 ] || { [ "$major" -eq 2 ] && [ "$minor" -gt "$max_minor" ]; }; then
      fail "$bin requires $v (ceiling is GLIBC_2.${max_minor})"
    fi
  done
  echo "  glibc ok (<= 2.${max_minor}): $(basename "$bin")"
}

if [ "$OS" = "linux" ]; then
  for bin in hoard-server hoard-admin; do
    test -x "${CORE_ROOT}/${bin}" || fail "linux core tarball missing executable ${bin}"
    check_version_output "${CORE_ROOT}/${bin}"
  done

  SETUP="${DIST_DIR}/HoardSetup-${ARCH}"
  check_sha256 "$SETUP"
  test -x "$SETUP" || fail "HoardSetup-${ARCH} is not executable"

  APPIMAGE="${DIST_DIR}/hoard-desktop-${VERSION}-linux-${ARCH}.AppImage"
  check_sha256 "$APPIMAGE"
  chmod +x "$APPIMAGE"

  # Legacy packages for 1.1.4-1.2.1 updaters and Flatpak.
  DEB="$(find "$DIST_DIR" -maxdepth 1 -name '*.deb' -type f | head -n1 || true)"
  RPM="$(find "$DIST_DIR" -maxdepth 1 -name '*.rpm' -type f | head -n1 || true)"
  [ -n "$DEB" ] || fail "missing .deb bundle in $DIST_DIR"
  [ -n "$RPM" ] || fail "missing .rpm bundle in $DIST_DIR"
  check_sha256 "$DEB"
  check_sha256 "$RPM"

  # Check GLIBC ceiling on standalone binaries.
  for bin in hoard hoardd hoard-server hoard-admin; do
    check_glibc_ceiling "${CORE_ROOT}/${bin}"
  done
  check_glibc_ceiling "$SETUP"

  # Extract AppImage and audit permissions, tray lib, forbidden host libs, and sidecars.
  APP_WORK="$WORK/appimage"
  mkdir -p "$APP_WORK"
  ABS_APPIMAGE="$(readlink -f "$APPIMAGE")"
  (cd "$APP_WORK" && "$ABS_APPIMAGE" --appimage-extract >/dev/null)
  ROOT_DIR="$APP_WORK/squashfs-root"
  test -d "$ROOT_DIR" || fail "AppImage extraction produced no squashfs-root"

  # Catch 0700 directory permissions inside the SquashFS payload that break
  # firejail/kernel mounts (v1.2.2 regression). `--appimage-extract` itself
  # forces 0700 on extracted dirs, so inspect the SquashFS table directly.
  if command -v unsquashfs >/dev/null 2>&1; then
    OFFSET="$("$ABS_APPIMAGE" --appimage-offset | tail -n1)"
    BAD_DIRS="$(unsquashfs -ll -o "$OFFSET" "$ABS_APPIMAGE" \
      | awk '/^d/ && $1 !~ /^dr.xr.xr.x$/ { print $1, $NF }' \
      | head -n 5 || true)"
    if [ -n "$BAD_DIRS" ]; then
      fail "AppImage SquashFS contains directories without world read/exec bits: $BAD_DIRS"
    fi
    echo "  AppImage SquashFS directory permissions ok"
  fi

  # Tray library (dlopen'd at runtime, invisible to linker).
  if [ -z "$(find "$ROOT_DIR/usr/lib" -name 'libayatana-appindicator3.so.1' 2>/dev/null)" ]; then
    fail "AppImage missing libayatana-appindicator3.so.1"
  fi
  echo "  AppImage tray library ok"

  # Forbidden host graphics and OpenSSL libraries under usr/lib.
  FORBIDDEN=(
    'libwayland-client.so*' 'libwayland-cursor.so*' 'libwayland-egl.so*'
    'libwayland-server.so*' 'libEGL.so*' 'libGL.so*' 'libGLX.so*'
    'libGLdispatch.so*' 'libOpenGL.so*' 'libgbm.so*' 'libdrm.so*'
    'libssl.so*' 'libcrypto.so*'
  )
  for pat in "${FORBIDDEN[@]}"; do
    found="$(find "$ROOT_DIR/usr/lib" \( -type f -o -type l \) -name "$pat" -print -quit 2>/dev/null || true)"
    [ -z "$found" ] || fail "AppImage still bundles forbidden host library: $found"
  done
  echo "  AppImage host-library exclusion ok"

  # AppImageLauncher opt-out flag.
  DESKTOP_FILE="$(find "$ROOT_DIR" -maxdepth 1 -name '*.desktop' -print -quit)"
  [ -n "$DESKTOP_FILE" ] || fail "AppImage missing root .desktop file"
  grep -qx 'X-AppImage-Integrate=false' "$(readlink -f "$DESKTOP_FILE")" \
    || fail "AppImage desktop entry missing X-AppImage-Integrate=false"
  echo "  AppImage integration opt-out ok"

  # Sidecars and desktop binary inside AppImage.
  for bin in hoard hoardd hoard-desktop; do
    path="$(find "$ROOT_DIR/usr/bin" -maxdepth 1 -name "$bin" -type f -print -quit || true)"
    [ -n "$path" ] || fail "AppImage missing usr/bin/$bin"
    test -x "$path" || fail "AppImage usr/bin/$bin is not executable"
    check_glibc_ceiling "$path"
  done
  check_version_output "$ROOT_DIR/usr/bin/hoard"
  check_version_output "$ROOT_DIR/usr/bin/hoardd"

  # Headless startup smoke test for Hoard Setup (catches startup panics like v1.2.0 zbus).
  # Launch Xvfb directly and unset WAYLAND_DISPLAY so winit/Slint cannot escape
  # onto a live desktop session, and redirect stdin from /dev/null so background
  # shells never stall on SIGTTIN.
  if command -v Xvfb >/dev/null 2>&1; then
    echo "  testing HoardSetup headless startup (4s)..."
    SETUP_LOG="$WORK/setup-smoke.log"
    SETUP_HOME="$WORK/fake-home"
    mkdir -p "$SETUP_HOME/run"
    chmod 700 "$SETUP_HOME/run"
    XVFB_DISPLAY=":$((90 + ($$ % 50)))"
    Xvfb "$XVFB_DISPLAY" -screen 0 1024x768x24 -nolisten tcp >"$WORK/xvfb.log" 2>&1 &
    XVFB_PID=$!
    trap 'kill "$XVFB_PID" 2>/dev/null || true; rm -rf "$WORK"' EXIT
    sleep 0.5
    set +e
    if command -v dbus-run-session >/dev/null 2>&1; then
      env -u WAYLAND_DISPLAY -u XDG_SESSION_TYPE \
        DISPLAY="$XVFB_DISPLAY" \
        HOME="$SETUP_HOME" \
        XDG_CONFIG_HOME="$SETUP_HOME/.config" \
        XDG_DATA_HOME="$SETUP_HOME/.local/share" \
        XDG_RUNTIME_DIR="$SETUP_HOME/run" \
        dbus-run-session -- timeout -k 2s 4s "$SETUP" </dev/null >"$SETUP_LOG" 2>&1
    else
      env -u WAYLAND_DISPLAY -u XDG_SESSION_TYPE \
        DISPLAY="$XVFB_DISPLAY" \
        HOME="$SETUP_HOME" \
        XDG_CONFIG_HOME="$SETUP_HOME/.config" \
        XDG_DATA_HOME="$SETUP_HOME/.local/share" \
        XDG_RUNTIME_DIR="$SETUP_HOME/run" \
        timeout -k 2s 4s "$SETUP" </dev/null >"$SETUP_LOG" 2>&1
    fi
    rc=$?
    set -e
    kill "$XVFB_PID" 2>/dev/null || true
    wait "$XVFB_PID" 2>/dev/null || true
    if [ "$rc" -ne 124 ] && [ "$rc" -ne 0 ]; then
      cat "$SETUP_LOG" >&2 || true
      fail "HoardSetup exited early with code $rc during headless startup check"
    fi
    echo "  HoardSetup headless startup ok (exit=$rc)"
  fi
fi

# ---- Windows checks
if [ "$OS" = "windows" ]; then
  APP_EXE="${DIST_DIR}/hoard-desktop-${VERSION}-windows-${ARCH}.exe"
  SETUP_EXE="${DIST_DIR}/HoardSetup-${ARCH}.exe"
  check_sha256 "$APP_EXE"
  check_sha256 "$SETUP_EXE"
  test -s "$APP_EXE" || fail "empty $APP_EXE"
  test -s "$SETUP_EXE" || fail "empty $SETUP_EXE"

  if [ "$IS_TAG" = "true" ]; then
    LEGACY_ARCH="x64"
    [ "$ARCH" = "aarch64" ] && LEGACY_ARCH="arm64"
    LEGACY_EXE="${DIST_DIR}/Hoard_${VERSION}_${LEGACY_ARCH}-setup.exe"
    check_sha256 "$LEGACY_EXE"
  fi
  echo "  Windows bundles and setup binaries ok"
fi

# ---- macOS checks
if [ "$OS" = "macos" ]; then
  DMG="${DIST_DIR}/hoard-desktop-${VERSION}-macos-${ARCH}.dmg"
  SETUP_ZIP="${DIST_DIR}/HoardSetup-${ARCH}.zip"
  check_sha256 "$DMG"
  check_sha256 "$SETUP_ZIP"

  SETUP_UNPACK="$WORK/setup-unpack"
  mkdir -p "$SETUP_UNPACK"
  ditto -x -k "$SETUP_ZIP" "$SETUP_UNPACK"
  test -x "${SETUP_UNPACK}/Hoard Setup.app/Contents/MacOS/HoardSetup" \
    || fail "HoardSetup-${ARCH}.zip missing executable HoardSetup binary"

  MOUNT_POINT="$WORK/dmg-mount"
  mkdir -p "$MOUNT_POINT"
  hdiutil attach -nobrowse -readonly -mountpoint "$MOUNT_POINT" "$DMG" >/dev/null
  trap 'hdiutil detach -force "$MOUNT_POINT" >/dev/null 2>&1 || true; rm -rf "$WORK"' EXIT

  APP_BUNDLE="$(find "$MOUNT_POINT" -maxdepth 1 -name '*.app' -type d | head -n1 || true)"
  [ -n "$APP_BUNDLE" ] || fail "DMG contains no .app bundle"
  for bin in hoard-desktop hoard hoardd; do
    test -x "${APP_BUNDLE}/Contents/MacOS/${bin}" \
      || fail "macOS .app bundle missing executable Contents/MacOS/${bin}"
  done
  check_version_output "${APP_BUNDLE}/Contents/MacOS/hoard"
  check_version_output "${APP_BUNDLE}/Contents/MacOS/hoardd"
  hdiutil detach "$MOUNT_POINT" >/dev/null
  echo "  macOS DMG and HoardSetup.zip ok"
fi

echo "verify-release-artifacts: all checks passed for ${OS}-${ARCH} (${VERSION})"
