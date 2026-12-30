#!/usr/bin/env bash
# Erzeugt THIRD-PARTY-LICENSES (Lizenztexte aller mitgelieferten Rust- und npm-Pakete).
# Mit --check nur prüfen, ob die eingecheckte Datei dieselben Pakete und Versionen nennt (schnell).
set -euo pipefail
cd "$(dirname "$0")/.."

if [[ "${1:-}" == "--check" ]]; then
  packages() { # Rust-Pakete für macOS und Windows; $1: Arten von Abhängigkeiten
    for target in aarch64-apple-darwin x86_64-pc-windows-msvc; do
      cargo tree --workspace --locked -e "$1" --target "$target" --prefix none --no-dedupe -f '{p}'
    done | awk 'NF && !/ \((\/|[A-Z]:)/ { sub(/^v/, "", $2); print $1, $2 }'
  }
  npm="$(node scripts/licenses-npm.mjs | sed -n 's/^- \([^ ]* [0-9][^ ]*\).*/\1/p')"
  listed="$(sed -n 's/^- \([^ ]* [0-9][^ ]*\)\( (.*\)\{0,1\}$/\1/p' THIRD-PARTY-LICENSES | sort -u)"
  # Was nur beim Übersetzen läuft (Makros), muss nicht drinstehen, darf aber.
  needed="$(packages "normal,no-proc-macro")"
  allowed="$(packages "normal")"
  missing="$(comm -13 <(echo "$listed") <(printf '%s\n' "$needed" "$npm" | sort -u))"
  extra="$(comm -23 <(echo "$listed") <(printf '%s\n' "$allowed" "$npm" | sort -u))"
  if [[ -n "$missing$extra" ]]; then
    printf 'THIRD-PARTY-LICENSES ist veraltet, scripts/licenses.sh ausführen.\nfehlt: %s\nüberzählig: %s\n' "$missing" "$extra" >&2
    exit 1
  fi
  exit 0
fi

if ! cargo about --version >/dev/null 2>&1; then
  echo "cargo-about fehlt (cargo install --locked cargo-about --features cli)." >&2
  exit 2
fi

new="$(mktemp)"
trap 'rm -f "$new"' EXIT
{
  echo "oerr-dl enthält die folgenden Programme und Bibliotheken anderer Urheber."
  echo "Die Lizenzen von ffmpeg, SVT-AV1 und Opus stehen in ffmpeg-LICENSE.txt, alles Weitere in NOTICE."
  echo "Den Quellcode aller Pakete gibt es unter den genannten Adressen sowie auf crates.io und npmjs.com."
  echo
  cargo about generate --fail --locked scripts/licenses.hbs
  node scripts/licenses-npm.mjs
} | sed 's/[[:space:]]*$//' >"$new"

cat "$new" >THIRD-PARTY-LICENSES
