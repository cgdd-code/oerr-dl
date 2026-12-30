# oerr-dl

Sendungen aus den Mediatheken von ARD, ZDF, ARTE, 3sat, Deutscher Welle und SRF suchen, laden und auf Wunsch verkleinern.
Für Mac (Apple-Chip) und Windows, kostenlos und quelloffen.

**[Website](https://cgdd-code.github.io/oerr-dl/)** ·
**[Herunterladen](https://github.com/cgdd-code/oerr-dl/releases/latest)** ·
[Serie laden, Schritt für Schritt](https://cgdd-code.github.io/oerr-dl/serie-laden/) ·
[Fragen und Antworten](https://cgdd-code.github.io/oerr-dl/faq/) ·
[Anleitung](docs/anleitung.md) ·
[English](https://cgdd-code.github.io/oerr-dl/en/)

![Trefferliste mit acht ausgewählten Folgen einer erfundenen Serie](site/bilder/staffel-klein.webp)

- Suche über mehrere Sender, Filter (auch mit regulären Ausdrücken), Merkliste, ganze Staffeln auf einmal
- Treffer sortieren, als Liste oder nach Serien; Bedienung auch per Tastatur
- Serien abonnieren: neue Folgen melden oder gleich laden
- Downloadliste mit Fortsetzen (auch bei HLS), Wiederholung bei Fehlern, Tempolimit, Zeitfenster, Prüfung des freien Speichers und Mitteilung am Ende – für Betrieb über Nacht gedacht, auf Wunsch mit Start nach dem Anmelden
- Verlauf aller Downloads: durchsuchen, Datei zeigen, erneut laden
- Wartet bei Jugendschutzsperren bis zur Freigabezeit; Kopierschutz, Länder- und Alterssperren werden nicht umgangen
- Auf Wunsch Umcodieren nach AV1 oder H.265, Untertitel als SRT, weitere Seiten über [yt-dlp](https://github.com/yt-dlp/yt-dlp)

## Installieren
Vom [neuesten Release](https://github.com/cgdd-code/oerr-dl/releases/latest) die passende Datei laden:
`…_aarch64.dmg` für Macs mit M1 oder neuer, `…_x64-setup.exe` für Windows 10/11.
Die Pakete sind nicht signiert, deshalb warnt das System beim ersten Start.
[So gehst du damit um.](https://cgdd-code.github.io/oerr-dl/faq/#warnung)

## Rechtliches und Datenschutz
- Unabhängiges, privates Projekt ohne Verbindung zu den Sendern. Sendernamen und Marken gehören ihren Inhabern.
- Die Sendungen sind urheberrechtlich geschützt. Die App ist für Kopien zum privaten Gebrauch gedacht; ob und wie das erlaubt ist,
  richtet sich nach dem Recht deines Landes und den Bedingungen des Senders.
- Die App fragt die Sender direkt ab und lädt von dort auch Vorschaubilder. Kein Konto, keine Statistik. GitHub wird nur
  angesprochen, wenn yt-dlp eingeschaltet ist.
- Ohne Gewähr, siehe Lizenz. Sicherheitslücken bitte wie in [SECURITY.md](SECURITY.md) beschrieben melden.

## Entwicklung
Das Projekt entsteht mit Unterstützung von KI. Stand und Regeln stehen in [AGENTS.md](AGENTS.md), der ursprüngliche Plan in
[docs/plan.md](docs/plan.md). Voraussetzungen: Rust (Version via `rust-toolchain.toml`), Node.js (siehe `.nvmrc`), npm.

```sh
npm --prefix ui ci          # UI-Abhängigkeiten
cd ui && npm run tauri dev  # App starten
scripts/check.sh            # alle Prüfungen
scripts/build-macos.sh      # macOS-DMG (nur lokal)
node site/bauen.mjs         # Website nach dist/site
```

Windows-Installer werden über GitHub Actions (manuell: „CI (Windows)“ → *Run workflow*) gebaut und ans passende Release gehängt.

## Lizenz
GPL-3.0-or-later – siehe [LICENSE](LICENSE), [NOTICE](NOTICE) und [THIRD-PARTY-LICENSES](THIRD-PARTY-LICENSES). Teile der Sender-Logik sind aus
[MediathekView](https://github.com/mediathekview/MediathekView) (GPL-3.0) adaptiert.
