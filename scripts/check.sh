#!/usr/bin/env bash
# Lokale Komplettprüfung (macOS/Linux). Idempotent, kann jederzeit erneut laufen.
set -euo pipefail
cd "$(dirname "$0")/.."

step() { printf '\n\033[1m▶ %s\033[0m\n' "$*"; }

step "cargo fmt --check"
cargo fmt --all -- --check

step "cargo clippy"
cargo clippy --workspace --all-targets -- -D warnings

step "cargo test"
cargo test --workspace

if command -v cargo-deny >/dev/null 2>&1; then
  step "cargo deny (Lizenzen, Advisories, Quellen)"
  cargo deny check licenses bans sources
else
  echo "⚠ cargo-deny fehlt – überspringe Lizenzprüfung (cargo install --locked cargo-deny)"
fi

step "Fixtures ohne fremde Texte"
node scripts/clean-fixtures.mjs --check

step "UI: Abhängigkeiten"
[ -d ui/node_modules ] || npm --prefix ui ci --no-fund --no-audit

step "Lizenztexte"
scripts/licenses.sh --check

step "UI: Typecheck, Lint, Tests, Lizenzen"
npm --prefix ui run typecheck
npm --prefix ui run lint
npm --prefix ui test -- --passWithNoTests
npm --prefix ui run licenses

printf '\n\033[32m✔ Alle Prüfungen grün\033[0m\n'
