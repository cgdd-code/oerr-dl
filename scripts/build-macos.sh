#!/usr/bin/env bash
# Baut das macOS-DMG – AUSSCHLIESSLICH LOKAL (niemals in GitHub Actions).
set -euo pipefail
cd "$(dirname "$0")/.."

if [[ "$(uname)" != "Darwin" ]]; then
  echo "Dieses Skript läuft nur unter macOS." >&2
  exit 1
fi
if [[ -n "${GITHUB_ACTIONS:-}" ]]; then
  echo "DMGs werden nicht auf GitHub gebaut (siehe AGENTS.md)." >&2
  exit 1
fi

# Einzige Versionsquelle: [workspace.package] in Cargo.toml (Tauri übernimmt sie in den Dateinamen).
version="$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version *= *"\(.*\)"/\1/p' Cargo.toml)"
[ -n "$version" ] || { echo "Version in Cargo.toml nicht gefunden." >&2; exit 1; }

[ -d ui/node_modules ] || npm --prefix ui ci --no-fund --no-audit
# ffmpeg wird mitgeliefert; die Zusatz-Konfiguration gilt nur für dieses Paket.
scripts/build-ffmpeg-macos.sh
# Keine Pfade dieses Rechners (Benutzername) in die Programmdatei schreiben.
export RUSTFLAGS="--remap-path-prefix=$PWD=. --remap-path-prefix=$HOME=~"
npm --prefix ui run tauri -- build --bundles dmg --config "$PWD/src-tauri/tauri.bundle.conf.json" "$@"

echo
echo "DMG (Version $version):"
ls -1 target/release/bundle/dmg/*_"$version"_*.dmg || {
  echo "Kein DMG mit Version $version im Dateinamen gefunden." >&2
  exit 1
}
for f in target/release/oerr-dl src-tauri/binaries/ffmpeg-aarch64-apple-darwin; do
  if grep -aqF "$HOME/" "$f"; then
    echo "$f enthält Pfade dieses Rechners." >&2
    exit 1
  fi
done
