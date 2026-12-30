# AGENTS.md – oerr-dl

Leitfaden für KI-Agenten und Mitwirkende. **Diese Datei wird bei jedem Arbeitsschritt aktualisiert**,
insbesondere der Abschnitt [Status / Fortsetzung](#status--fortsetzung). Wer eine Sitzung (neu) beginnt,
liest zuerst diesen Abschnitt und macht beim „Nächsten Schritt“ weiter.

## Projekt
**oerr-dl** ist eine Desktop-App (macOS, Windows) zum Suchen, Filtern und Herunterladen von Sendungen
aus den Mediatheken öffentlich-rechtlicher Sender (ARD, ZDF, ARTE, 3sat, …):
- Live-Suche über die Sender-APIs (adaptiert aus MediathekView 15.0.0 „Onlinesuche“, GPL-3.0)
- Auflösen von Mediathek-Seiten-URLs (z. B. ZDF-Serie/Staffel) in einzelne Folgen
- Facettenfilter (Sender, Serie, Staffel, Zeitraum, Qualität, …), Download-Warteschlange mit
  konfigurierbarer Parallelität, Pause/Resume
- Saubere Dateinamen, Serienfolgen einheitlich als `S01E01 - Serie - Titel.mp4`

Vollständiger Plan: `docs/plan.md`.

## Architektur
```
ui/                 React + TypeScript + Vite (Web-UI im Tauri-WebView)
src-tauri/          Tauri-2-App-Crate `oerr-dl` (Commands, Events, Settings)
crates/oerr-core        Domain (MediaItem, Varianten, Episoden-Parser, Dateinamen, Filter) – rein, ohne IO
crates/oerr-providers   Sender-Provider (zdf, ard, arte, dreisat, dw, srf): Suche + URL-Resolver
crates/oerr-downloader  Queue/Scheduler, HTTP-Download mit Resume, HLS + ffmpeg-Remux
crates/oerr-store       SQLite-Persistenz (Queue, Verlauf, Historie)
tests/fixtures/     Aufgezeichnete Sender-Antworten für Offline-Tests
site/               Projektseite (Deutsch/Englisch) für GitHub Pages, gebaut mit site/bauen.mjs
scripts/            check.sh, clean-fixtures.mjs, licenses.sh, build-macos.sh, build-ffmpeg-{macos,windows}.sh (mit ffmpeg-pkg-config.sh)
docs/               Plan, Architektur, Provider-Notizen, Lizenzen
```

## Befehle
| Zweck | Befehl |
|---|---|
| Alle Prüfungen lokal (fmt, clippy, Tests, Lint, Lizenzen) | `scripts/check.sh` |
| App im Dev-Modus | `cd ui && npm run tauri dev` |
| Rust-Tests | `cargo test --workspace` |
| Live-Tests gegen Sender (Netz nötig) | `cargo test --workspace -- --ignored` |
| UI-Tests | `cd ui && npm test` |
| **macOS-DMG bauen (nur lokal!)** | `scripts/build-macos.sh` |
| Pakete als GitHub-Release hochladen | `scripts/release.sh` |

Git-Hooks einmalig aktivieren: `git config core.hooksPath .githooks` (prüft vor jedem Commit Autor-Adresse und `cargo fmt`).

Paketmanager fürs Frontend ist **npm** (`ui/package-lock.json` wird eingecheckt).

## Verbindliche Regeln
1. **DMGs werden nur lokal gebaut, niemals auf GitHub.** Die GitHub-CI enthält **keine** macOS-Jobs;
   sie läuft nur auf `windows-latest` (Tests + `.msi`/NSIS fürs Release). Zwei Ausnahmen unter Linux: `pages.yml` veröffentlicht
   die Projektseite, und `live.yml` prüft wöchentlich,
   ob die Schnittstellen der Sender noch antworten (`crates/oerr-providers/tests/live.rs`); Pakete baut er nicht.
2. **Häufig sichern:** Nach jedem grünen Teilschritt committen, danach „Status / Fortsetzung“ hier
   aktualisieren und (wenn online) pushen. Unfertiges als `wip:`-Commit auf Feature-Branch, nicht stashen.
3. **Lizenzen:** Projekt ist GPL-3.0-or-later. Nur Abhängigkeiten mit OSI-Lizenzen, die mit GPL-3.0
   verträglich sind (geprüft via `cargo deny check licenses`). Keine `nonfree`-ffmpeg-Builds.
   **Ausnahme:** SVT-AV1 (im mitgelieferten ffmpeg) steht unter der „BSD 3-Clause Clear License“. Sie gilt als
   GPL-verträglich, ist aber nicht OSI-anerkannt; vom Projektinhaber am 28.12.2026 ausdrücklich erlaubt.
4. **Herkunftsvermerke:** Aus MediathekView adaptierte Dateien beginnen mit einem Kommentar
   `Adapted from MediathekView 15.0.0: <Pfad der Originaldatei> (GPL-3.0)`.
5. **Keine Live-Requests in normalen Tests.** Provider-Tests laufen gegen `tests/fixtures/`;
   Live-Tests sind `#[ignore]`.
6. **Skripte idempotent** halten (erneut ausführbar nach Abbruch).
7. **Version im Dateinamen:** DMG und Windows-Installer (`.msi`/NSIS) tragen immer die aktuelle Version im
   Dateinamen (`oerr-dl_<version>_<arch>…`). Einzige Quelle ist `version` unter `[workspace.package]` in `Cargo.toml`;
   in `tauri.conf.json` keine eigene Version eintragen. `build-macos.sh` und die CI prüfen das.
   **ffmpeg** baut `scripts/build-ffmpeg-macos.sh` minimal und LGPL-konform (nie `--enable-nonfree`); für Windows
   gilt dasselbe mit `scripts/build-ffmpeg-windows.sh`. Version und Prüfsumme stehen in beiden Skripten (gemeinsam ändern),
   die Version zusätzlich in `NOTICE`. Wird ein DMG oder Installer veröffentlicht, muss der Quellcode
   (`ffmpeg-<version>.tar.xz`, dazu SVT-AV1 und Opus) beim selben Release mit angeboten werden.
   **Releases:** Jedes gebaute Paket kommt als normales Release („Latest“, nicht „Pre-release“) in die GitHub-Releases (`scripts/release.sh`, Wunsch des Nutzers); die
   Quellarchive lädt das Skript mit hoch. Den Windows-Installer hängt die CI an
   (Release muss dafür schon bestehen; Artefakte gehen nicht, der kostenlose Speicher ist voll).
8. Keine Umgehung von DRM, Geo- oder FSK-Sperren.
9. **Privatsphäre in Commits:** Autor und Committer nur mit GitHub-Noreply-Adresse
   (`<ID>+<login>@users.noreply.github.com`), eingestellt per `git config --local user.email`; nach einem frischen
   Klon neu setzen. Keine Klarnamen, privaten E-Mail-Adressen oder Rechnernamen in Commits und Dateien.
   Den GitHub-Schutz gegen das Veröffentlichen privater Adressen nicht umgehen oder abschalten.
10. **Sparsam mit GitHub-Läufen** (Wunsch des Nutzers): Das Repo ist öffentlich, die Minuten kosten nichts mehr; unnötige Läufe trotzdem vermeiden. Erst lokal
   alles prüfen (`scripts/check.sh`), Pushes auf `main` bündeln und mit `[skip ci]` versehen, wenn danach ohnehin der Installer-Lauf kommt
   (er enthält dieselben Tests). `[skip ci]` hält auch `pages.yml` an; nach Änderungen an `site/` dann `gh workflow run pages.yml` starten.
   Was nur unter Windows auffällt (Zeilenenden, Pfade), vorher lokal nachstellen.
11. **Das Repo ist öffentlich.** Keine Texte, Bilder oder Token der Sender einchecken: Nach dem Aufzeichnen von Fixtures
   `node scripts/clean-fixtures.mjs` ausführen. Bildschirmfotos zeigen nur erfundene Sendungen (`site/demo/mock.js`).
   Die Entwicklungsgeschichte bis 0.9.1 liegt im privaten Archiv `oerr-dl-archiv`; von dort nichts herüberschieben.
12. **Jede neue Version auf der Website:** Download-Links zeigen fest auf die Version aus `Cargo.toml`. Die Seite deshalb erst veröffentlichen,
   wenn DMG und Windows-Installer am Release hängen, also auch bei reinen Mac-Änderungen einen Installer bauen.

## Konventionen
- Rust: `cargo fmt`, `cargo clippy -- -D warnings`; Fehler via `thiserror`, Logging via `tracing`.
- TypeScript: strict; Komponenten in `ui/src/components`, State in `ui/src/state`.
- Commits: Conventional Commits (`feat:`, `fix:`, `chore:`, `test:`, `docs:`, `wip:`), Sprache Deutsch oder Englisch.
- UI-Texte: Deutsch (i18n-fähig vorbereiten).

## Status / Fortsetzung
- **Aktuelle Phase:** 0.9.2, erste öffentliche Version (Mac und Windows) mit Projektseite
- **Erledigt:**
  - Phase 0: Repo `cgdd-code/oerr-dl`, Workspace, Tauri-/UI-Gerüst, Skripte, CI nur Windows.
  - Phase 1 (`crates/oerr-core`, 25 Tests): `model.rs` (MediaItem, Variant, EpisodeInfo, Variantenwahl),
    `episode.rs` (Parser + Korpus, `resolve`, `fill_ordinals`), `filename.rs` (S01E01-Präfix, Vorlagen,
    Sanitizer, `unique_name`, `fit_to_path`), `filter.rs` (Filter, Facetten, `group_by_series`).
  - Phase 2 (teilweise): `oerr-providers` mit `http.rs` (ReqwestClient, FixtureClient, RecordingClient),
    `zdf.rs` (Token, GraphQL-Suche mit Folgeninfos, Serie/Staffel via `smartCollectionByCanonical`, PTMD,
    Document-Fallback). Fixtures: `tests/fixtures/zdf/` (neu aufnehmen:
    `OERR_RECORD=1 cargo test -p oerr-providers zdf::tests::live_record -- --ignored`).
  - `ard.rs`: Suche, Item (alle MP4-Qualitäten, AD/DGS/Klare Sprache, Untertitel), Serie/Staffel über
    `widgets/ard/asset/<showId>`; Fixtures `tests/fixtures/ard/`.
  - `arte.rs`: EMAC-Suche, Player-Config (nur HLS – OPA-MP4 liefert 404), Collections/Staffeln, 429-Backoff.
  - `SearchPage.collections`: Serien/Sammlungen aus Suchergebnissen (ZDF, ARTE) zum Öffnen per `resolve_url`.
  - `registry.rs`: `Registry::for_url`, `resolve_url`, parallele `search` über Sender.
  - Phase 4 (`crates/oerr-downloader`, 17 Tests): `http.rs` (MP4 mit `.part` + Range-Resume),
    `hls.rs` (Master-Playlist → beste Variante + dt. Tonspur, ffmpeg `-c copy` mit Fortschritt),
    `subtitles.rs` (VTT→SRT), `queue.rs` (`DownloadManager`: Parallelität 1–10 live, Start/Pause global,
    Pause/Resume/Cancel/Remove/Move je Job, Retry mit Backoff, Events, `JobStore`-Trait), `ffmpeg.rs` (Suche).
  - `crates/oerr-store` (SQLite/WAL: jobs, settings, history, recent; implementiert `JobStore`).
  - `src-tauri`: `state.rs` (AppState, AppSettings), `commands.rs` (search, search_more, resolve_url,
    query_results → Items+Facetten+Gruppen, enqueue → Zielpfade, queue_*, job_action, settings, reveal),
    Event `queue` an die UI; Verlauf bei „Completed“.
  - Phase 5 (UI, erste Fassung): `ui/src/api.ts` (Typen = serde-Formate), `state/store.ts` (zustand, Queue-Events),
    `state/selection.ts` (Klick/⌘/Shift, Tri-State), Komponenten SearchBar, FilterSidebar, ResultsList (virtuell),
    SeriesTree, QueuePanel (Drag & Drop, Umsortieren), SettingsDialog, DetailsDialog; `index.css` hell/dunkel.
    `npm run tauri dev` startet (Skript wechselt ins Repo-Root, da `src-tauri` neben `ui` liegt).
  - 0.2.0: Versionsauswahl vor dem Einreihen (`availability.rs`, `probe.rs`, `VariantDialog.tsx`), Filter „Qualität
    höchstens“, Mehrfachauswahl in der Downloadliste, Infokasten (`HoverCard.tsx`), Repo-Link (`AppInfo.tsx`).
    Live-Test: `cargo test -p oerr-dl live_check -- --ignored`.
  - 0.2.1: Hinweis „verschoben/entfernt“ neben „geladen“, wenn die Datei nicht mehr am Speicherort liegt
    (`ItemView.file_missing`, Prüfung bei jeder Abfrage und beim Fokussieren des Fensters).
  - 0.3.0: Einstellung `HlsMode` (Standard: HLS nur ohne MP4), Staffeln per Button vervollständigen
    (`SearchPage.series`, `SeriesIndex`, `load_seasons`), Doppelte zusammenfassen (`dedupe.rs`), Matrix-Filter
    (`ui/src/state/matrix.ts`), ffmpeg im DMG (`src-tauri/tauri.bundle.conf.json`), H.264 vor H.265 bei gleicher Auflösung.
    Live-Tests: `cargo test -p oerr-dl live_ -- --ignored` (`live_hls_download` siehe 0.8.0).
  - 0.4.0: Umcodieren nach dem Laden (`crates/oerr-downloader/src/convert.rs`): AV1 (SVT-AV1, CPU) oder H.265 10 Bit
    (VideoToolbox), Ton immer Opus 64 kbit/s, MKV oder MP4 mit Metadaten, Cover und Untertiteln (`ItemMeta`).
    Encoder-Prüfung mit Testbild (`check_encoders`), Auswahl in `VariantDialog.tsx`, Vorgaben in `ConvertSettings.tsx`.
    Keine Prüfung auf Mindestersparnis (Nutzerwunsch). Messwerte: `docs/av1-messung.md`.
  - 0.4.1: dritte Umcodier-Option „Platzsparer extrem“ (`Encoder::HevcVideotoolboxSmall`: 40 % der Originalbitrate, Opus 42 kbit/s
    VBR); H.265 läuft immer über VideoToolbox-Hardware (`-allow_sw 0`, per Test abgesichert). Lange Downloadlisten (geprüft bis 3000):
    Sammelaktionen in einem Schritt, Einzeländerungen speichern nur ihre Zeile, virtuelle Liste, keine verlorenen Ereignisse.
  - 0.4.2: Knopf „Ausgewählte Staffeln laden“ neben „Weitere Treffer laden“ (`ui/src/state/seasons.ts`), Version im Fenstertitel,
    Prüfung des Bildverhältnisses nach dem Umcodieren, „Platzsparer extrem“ immer mit höchstens 640×360 und 120–450 kbit/s.
  - 0.5.0 (in Arbeit, Branch `feat/windows`): Windows-ffmpeg (`scripts/build-ffmpeg-windows.sh`, lokal mit llvm-mingw oder in der CI
    mit MSYS2), AV1 auf der GPU (`Encoder::Av1Amf`, dazu ungetestet `Av1Nvenc` und `Av1Mf`) mit Rückfall auf SVT-AV1. AMF bekommt Bildmaße in
    64×16-Blöcken, die Pixelform gleicht das aus. H.265 bleibt auf den Mac beschränkt.
    Parallele Umcodierung (`ConvertSlots`, Einstellung `parallel_convert`, Standard an). 3sat (`dreisat.rs`: Suche, Reihen, Einzelvideos).
    Messungen: `docs/leistung.md`; Analyse weiterer Sender: `docs/providers.md`.
    Betrieb ohne Aufsicht: Fehler geben den Platz frei und werden später erneut versucht (`Retry`, `Job::fail`), vorhandene Dateien
    werden nie überschrieben (`place.rs`), HLS-Lücken erkannt, Ruhezustand verhindert (`src-tauri/src/awake.rs`). Fehlertests:
    `crates/oerr-downloader/src/robustness.rs`; volle Platte: `OERR_SMALL_DISK=<12-MB-Datenträger> cargo test … full_disk -- --ignored`.
    Nach einem Neustart lädt die Queue weiter, wenn sie zuletzt lief; offene Sendungen werden nicht doppelt eingereiht; ein zweiter
    Programmstart holt nur das vorhandene Fenster nach vorn (`tauri-plugin-single-instance`).
  - 0.5.1: Zwischenstand für den Durchgang von Hand auf dem Mac (Nachtbetrieb, Weiterladen nach Neustart).
  - 0.6.0: Umfang siehe `docs/plan.md`, Abschnitt „Umsetzung 0.6.0“. Fertig: Schritt 1 (abgelaufene Adressen:
    `MediaProvider::refresh`, `Refresher` in `queue.rs`, `src-tauri/src/refresh.rs`) und Schritt 2 (FSK/Länder: `Restriction`,
    `youth.rs`, `Job.not_before`, `BlockedDialog.tsx`). Live-Test, nur tagsüber: `cargo test -p oerr-dl live_sender -- --ignored`.
    Ob ARD und ZDF abends wirklich freigeben, ist noch nicht geprüft. Schritt 3: `dw.rs` (Liste lokal durchsucht) und `srf.rs`.
    Schritt 4: yt-dlp als Zusatz (`oerr-downloader/src/ytdlp.rs`, Einstellung `ytdlp`, Standard aus). Live-Test:
    `OERR_FFMPEG=… cargo test -p oerr-downloader live_ytdlp -- --ignored`, mit `OERR_YTDLP=<Adresse>` vollständig.
    Schritt 5: `THIRD-PARTY-LICENSES` (`scripts/licenses.sh`, nach jeder Änderung an Abhängigkeiten ausführen; `check.sh` prüft das).
    Schritt 6: TTML/EBU-TT → SRT, Kontextmenüs (`ContextMenu.tsx`, `state/menus.ts`), Merkliste (`SavedSearches.tsx`, Einstellung
    `savedSearches` in der Datenbank), `/regex/` im Textfilter, Tempolimit und Platzprüfung (`oerr-downloader/src/limit.rs`).
    Schritt 7: `live.yml` (wöchentlich; GitHub startet Zeitpläne nur vom Standardbranch `main`).
    DW-Fixtures sind gekürzte echte Antworten (von Hand erstellt, nicht per `OERR_RECORD`).
  - 0.6.1: Serienvorschläge aller Sender, nach Übereinstimmung mit dem Suchbegriff geordnet (`suggest` in `registry.rs`, `title_rank`);
    Auflösung übernommener ARD-Sendungen beim ZDF aus dem Dateinamen (`height_from_url`), Sender „ZDF – ARD“, bei Doppelten gewinnt
    das ARD-Original.
  - 0.6.2: Zwischenspeicher und Geduld für alle Sender (`oerr-providers/src/polite.rs`), Hinweise dazu (`LoadNotes.tsx`), Laden abbrechen,
    Filmseiten des ZDF, keine stillschweigend fehlenden Folgen mehr bei abgelehnten Anfragen (`reject_busy`).
  - 0.6.3: Unterordner im Fenster „Zur Downloadliste“ (`FolderChoice`, `auto_folders` in `filename.rs`): nach Serie/Staffel oder Thema
    (Standard an), zusätzlich ein Ordner je Datei (Standard aus). Die Wahl gilt nur für diesen Auftrag.
  - 0.7.0: Datensicherheit (`oerr-store/src/recover.rs`: tägliche Sicherung, beschädigte Datenbank beiseitelegen, Einstellungen feldweise
    lesen), Protokolldateien (`logging.rs`), Rückfrage beim Beenden (`quit.rs`), leere Ordner aufräumen; Treffer je Sender sofort, Laden
    jederzeit abbrechen, Ordnerwahl als Einstellung für alle Wege, Mitteilung am Ende (`notify.rs`), gemeinsames `Modal`; Sortierung
    (`oerr-core/src/sort.rs`), Bereiche ziehen und einklappen (`Splitter.tsx`, `state/prefs.ts`), Reiter und Restzeit in der Downloadliste
    (`state/queue.ts`), eigene Symbole (`Icon.tsx`), Pfeiltasten. Tempo bei 5.000 Treffern: Ansicht 63 statt 565 ms (zwei Sender),
    Serienansicht öffnen 13 statt 101 ms. `commands.rs` ist nach Themen geteilt; `ui/src/contract.ts` gleicht die Typen ab.
    Bauordner: nur noch `rlib` und knappe Debug-Daten, ein voller Bau belegt 2,4 GB. Wächst `target/debug` wieder stark an, darf es weg
    (`target/ffmpeg*` und `target/release/bundle` behalten).
  - 0.8.0: Verlauf (`commands/history.rs`, `HistoryDialog.tsx`), Autostart (`tauri-plugin-autostart`, Einstellung liegt im System; Start
    mit `--autostart` verkleinert), Zeitfenster (`oerr-downloader/src/schedule.rs`), Vorschaubilder (`Thumb.tsx`), Abos
    (`src-tauri/src/watch.rs`, Merkliste), HLS fortsetzen (`oerr-downloader/src/segments.rs`).
    Live-Tests: `live_hls_download` (braucht `OERR_FFMPEG` und `OERR_OUT` = Ordner) und `live_watch`, beide in `oerr-dl`.
  - 0.9.0: Umcodieren nach Verfahren statt Encoder (`Method` in `convert.rs`): unter Windows genau drei (Nutzerwunsch): AV1 Prozessor,
    AV1 Grafikkarte, AV1 Platzsparer extrem; das Gerät wird erst beim Start bestimmt. Werte bis 0.8 (`encoder: av1Svt` …) bleiben lesbar.
    Anleitung für Laien (`docs/anleitung.md`, `ui/src/help.ts`, `HelpDialog.tsx`), Symbole dazu in `docs/symbole/`.
    Installer deutsch mit App-Symbol (`tauri.bundle.windows.conf.json`).
  - 0.9.1: auf dem Mac als viertes Verfahren „AV1 – Platzsparer extrem“ (Prozessor); die drei vorhandenen bleiben (Nutzerwunsch).
    Der Nutzer hat AV1 auf der Radeon 780M geprüft: Tempo, Bild und Platzsparer in Ordnung.
  - 0.9.2: Videos ohne Tonspur lassen sich umcodieren; Projektseite <https://cgdd-code.github.io/oerr-dl/> (`site/`: Übersicht, FAQ,
    Beispielanleitung, je Deutsch und Englisch); fremde Texte aus den Fixtures entfernt; `SECURITY.md`; Repo mit frischer Historie veröffentlicht.
- **Regel Anleitung:** Ändert sich etwas an der Bedienung oder an Beschriftungen, `docs/anleitung.md` im selben Schritt anpassen.
- **Offen (Betrieb ohne Aufsicht):** Autostart nach echtem Ab- und Anmelden ist noch nicht ausprobiert. `awake.rs` und der Schutz vor Doppelstart sind unter Windows ungetestet.
- **Offen:** manueller Test ab 0.2.0 in der echten App (inkl. HLS-Download mit ffmpeg),
  ARTE meldet nur 720p: Filter „mindestens Full HD“ blendet ARTE daher aus.
- **Packaging macOS:** `scripts/build-macos.sh` baut `target/release/bundle/dmg/oerr-dl_<version>_aarch64.dmg`
  (nur Apple Silicon, ad hoc signiert, nicht notarisiert; mit eigenem ffmpeg). Windows-Bundle noch ungetestet.
- **Letzter grüner Commit:** siehe `git log` (UI-Commit `7892e1c` + Folgecommit)
- **Bekannte Probleme:** Der H.265-Hardware-Encoder von macOS hängt gelegentlich beim Öffnen (`VTCompressionSessionCreate`, Abbruch nach 15 s,
  auch bei nur einer Codierung; am 29.12.2026 beobachtet). Die Umcodier-Tests lassen H.265 dann aus und dauern länger. pnpm nicht installiert → npm; im Dev-Modus fehlt ffmpeg, falls nicht installiert (Pfad zu `src-tauri/binaries/ffmpeg-aarch64-apple-darwin` in den Einstellungen angeben); Tests überspringen ffmpeg-Teile.
  Die CI war bis 0.4.2 immer rot, weil `cargo-deny-action` nur unter Linux läuft; Tests unter Windows waren grün.
- **Nächster Schritt:** Rückmeldungen zu 0.9.2 einarbeiten; abends prüfen, ob ARD und ZDF gesperrte Sendungen wirklich freigeben. Gearbeitet
  wird wieder auf `main` (oder Feature-Branch). Windows-Installer baut `gh workflow run ci.yml --ref main -f bundle=true` (Release muss bestehen).
- **Idee/Optimierung später:** Fixtures sind groß (ARD ~4,7 MB) → ggf. gzip-Unterstützung im FixtureClient; Streams evtl. lazy laden.
