#!/usr/bin/env bash
# Build the desktop's sidecar binaries from the in-repo crates and drop them into
# the desktop src-tauri root as Tauri `externalBin`s, named with the host target
# triple (+ `.exe` on Windows) exactly as Tauri's bundler expects.
#
# Two of them:
#   - `hoardd`      , the local sync service that owns the engine (ADR 0021).
#                      The desktop is a thin client of it and starts it when it's
#                      absent, so a bundle without `hoardd` is an app that can't
#                      sync at all.
#   - `hoard`       , the terminal face. It rides along so that installing the
#                      app installs the whole of Hoard: same version, same pass,
#                      no second download. Which copy ends up on PATH is decided
#                      by `hoard_agent::install`, not by whoever wrote last.
#
# `bundle.externalBin` in tauri.conf.json lists both, which means every
# desktop bundle needs them present first, run before `tauri build`. The compiled
# artifacts are gitignored (only the sources under `crates/` are tracked). Run
# once per matrix OS in CI, or locally before a desktop build.
#
#   scripts/build-sidecar.sh   (run from anywhere)
set -euo pipefail

HOARD="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DESK="$HOARD/crates/hoard-desktop"
target=""
if [ "${1:-}" = "--target" ] && [ -n "${2:-}" ]; then
  target="$2"
fi
triple="${target:-$(rustc -Vv | awk '/^host:/ { print $2 }')}"

case "$triple" in
  *windows*) ext=".exe" ;;
  *)         ext="" ;;
esac

if [ -n "$target" ]; then
  bin_dir="$HOARD/target/$target/release"
else
  bin_dir="$HOARD/target/release"
fi

# Place each sidecar in the src-tauri root (next to tauri.conf.json), NOT a
# `binaries/` subdir: the bundler flattens externalBin adjacent to the app exe,
# while the shell plugin resolves a sidecar as `exe_dir.join(name)`. A subdir
# prefix in the name makes runtime look for `<exe_dir>/binaries/<name>`, which
# doesn't exist → ENOENT on spawn. externalBin is just the bare name.
#
# A plain `cargo build --release` (no bundle) needs no copy at all: both binaries
# already land in `target/release`, next to `hoard-desktop`, which is the first
# place the sidecar lookup and `hoardd::client::daemon_binary` look.
# `install -m 0755`, not `cp`, and the execute bit is checked afterwards.
#
# The bundler puts the sidecar into the package **with whatever mode it has here**,
# so a file with no execute permission installs without one and the app cannot launch
# the service: a `.deb` that installs fine, an app that does not sync, and an
# ENOENT/EACCES that leads nowhere. It really happened (2026-07-26): `cp` keeps the
# **destination's** mode when it already exists, so a sidecar that lost the bit once
# stayed without it on every later build of that working copy. `install` sets the
# mode every time, and the check turns a silent packaging failure into a broken
# build.
place() {
  local name="$1"
  local dest="$DESK/$name-$triple$ext"
  install -m 0755 "$bin_dir/$name$ext" "$dest"
  [ -x "$dest" ] || { echo "ERROR: $dest isn't executable" >&2; exit 1; }
  echo "Placed sidecar: $dest"
}

# Build both sidecars in one cargo invocation so shared workspace crates are
# resolved once. `hoardd` owns the sync engine (ADR 0021); `hoard` rides along
# so installing the desktop app installs the CLI at the exact same version.
echo "Building hoardd and hoard sidecars ($triple)"
if [ -n "$target" ]; then
  cargo build --manifest-path "$HOARD/Cargo.toml" --release --target "$target" -p hoardd -p hoard-cli
else
  cargo build --manifest-path "$HOARD/Cargo.toml" --release -p hoardd -p hoard-cli
fi
place hoardd
place hoard
