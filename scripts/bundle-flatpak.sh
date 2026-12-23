#!/usr/bin/env bash
# Pack a Hoard .deb into a single-file Flatpak, plus its .sha256.
#
# Usage:
#   scripts/bundle-flatpak.sh <hoard.deb> <out.flatpak>
set -euo pipefail

DEB="$(realpath "${1:?usage: bundle-flatpak.sh <hoard.deb> <out.flatpak>}")"
OUT="$(realpath -m "${2:?missing output path}")"
FP="$(cd "$(dirname "${BASH_SOURCE[0]}")/../flatpak" && pwd)"
APP_ID="services.hoard.saves"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK" "$FP/hoard.deb"' EXIT
cp "$DEB" "$FP/hoard.deb"
mkdir -p "$(dirname "$OUT")"

flatpak-builder --force-clean --disable-rofiles-fuse --default-branch=stable \
  --state-dir="$WORK/state" --repo="$WORK/repo" "$WORK/app" "$FP/$APP_ID.yml"

# Without the runtime repo, a machine that has no Flathub remote can't find the
# GNOME runtime and the install fails.
flatpak build-bundle \
  --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo \
  "$WORK/repo" "$OUT" "$APP_ID" stable

(cd "$(dirname "$OUT")" && sha256sum "$(basename "$OUT")" > "$(basename "$OUT").sha256")

flatpak install --user --noninteractive "$OUT"
for bin in hoard hoardd; do
  flatpak run --user --command="$bin" "$APP_ID" --version
done
missing="$(flatpak run --user --command=ldd "$APP_ID" /app/bin/hoard-desktop | grep 'not found' || true)"
[ -z "$missing" ] || { echo "::error::hoard-desktop misses libraries in the runtime: $missing" >&2; exit 1; }
