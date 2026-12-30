#!/usr/bin/env bash
# Lädt die lokal gebauten Pakete der aktuellen Version als normales Release („Latest“) in die GitHub-Releases des Repos.
# Idempotent: vorhandene Dateien werden ersetzt. Vorher scripts/build-macos.sh ausführen und alles pushen.
# Den Windows-Installer hängt die CI selbst an (Workflow mit bundle=true starten).
set -euo pipefail
cd "$(dirname "$0")/.."

version="$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version *= *"\(.*\)"/\1/p' Cargo.toml)"
tag="v$version"
dmg="target/release/bundle/dmg/oerr-dl_${version}_aarch64.dmg"
[[ -f "$dmg" ]] || { echo "$dmg fehlt, zuerst scripts/build-macos.sh ausführen." >&2; exit 1; }
[[ -z "$(git status --porcelain)" ]] || { echo "Es gibt nicht eingecheckte Änderungen." >&2; exit 1; }
commit="$(git rev-parse HEAD)"
[[ "$(git rev-parse '@{upstream}')" == "$commit" ]] || { echo "Zuerst pushen." >&2; exit 1; }

# Quellcode der mitgelieferten Bibliotheken gehört zu jeder Veröffentlichung (Lizenzpflicht, siehe AGENTS.md).
sources=(target/ffmpeg/ffmpeg-*.tar.xz target/ffmpeg/svt-av1-*.tar.gz target/ffmpeg/opus-*.tar.gz)
sums="target/SHA256SUMS.txt"
(for f in "$dmg" "${sources[@]}"; do (cd "$(dirname "$f")" && shasum -a 256 "$(basename "$f")"); done) >"$sums"

notes="Version $version. macOS (Apple Silicon): DMG öffnen, App nach „Programme“ ziehen. Die App ist nicht notarisiert;
beim ersten Start in den Systemeinstellungen unter „Datenschutz & Sicherheit“ bestätigen.

Windows 10/11 (64 Bit): die Datei mit der Endung setup.exe laden und starten. Sie wird kurz nach dem Mac-Paket ergänzt.
Anleitung und Fragen: https://cgdd-code.github.io/oerr-dl/

Die Archive ffmpeg, svt-av1 und opus sind der Quellcode der mitgelieferten Bibliotheken und zum Benutzen nicht nötig."
if gh release view "$tag" >/dev/null 2>&1; then
  gh api -X PATCH "repos/{owner}/{repo}/git/refs/tags/$tag" -f sha="$commit" -F force=true >/dev/null
else
  gh release create "$tag" --latest --target "$commit" --title "oerr-dl $version" --notes "$notes"
fi
gh release upload "$tag" "$dmg" "${sources[@]}" "$sums" --clobber
gh release view "$tag" --json url,assets -q '.url, (.assets[] | .name)'
