# Plan: **oerr-dl** – Analyse, Architektur & Umsetzungsplan

## Vorgaben des Nutzers (verbindlich)
- **Name:** App und GitHub-Repo heißen **`oerr-dl`**: Tauri `productName`/`identifier` (`de.oerr-dl.app`), Cargo-Crate `oerr-dl`, privates Repo `oerr-dl`.
- **`AGENTS.md`** im Repo-Root wird in Phase 0 angelegt und **bei jedem Arbeitsschritt aktuell gehalten**. Inhalt: Projektzweck, Architekturüberblick, Befehle (dev/test/build), Konventionen (Code, Commits, Lizenzregeln, Herkunftsvermerke MV), Vorgaben (keine DMG-Builds auf GitHub), **aktueller Stand und nächste Schritte** (Abschnitt „Status / Fortsetzung“).
- **DMGs werden nur lokal gebaut, nie auf GitHub.** Dafür gibt es `scripts/build-macos.sh` (lokal: `pnpm tauri build --bundles dmg`). Die GitHub-CI führt **keine** macOS-Jobs aus. Sie testet und baut nur unter Windows (Tests, Lint und das `.msi`/NSIS-Artefakt für den Windows-Test). macOS-Tests laufen lokal über `scripts/check.sh` (fmt, clippy, cargo test, Vitest, cargo-deny).
- **Fortschritt regelmäßig sichern, Wiederaufnahme ohne Zeitverlust:**
  - Kleine, häufige Commits nach jedem abgeschlossenen Teilschritt (Test grün → Commit) und regelmäßiger `git push` aufs private Repo, solange Netz da ist. Ohne Netz wird lokal weiter committet.
  - In `AGENTS.md` steht unter „Status / Fortsetzung“ der aktuelle Stand: aktuelle Phase, erledigte und offene Schritte, letzter grüner Commit, bekannte Probleme, nächster konkreter Schritt. Er wird **vor** längeren Arbeiten und nach jedem Teilschritt aktualisiert, sodass ein neuer Agent-Lauf direkt dort weitermacht.
  - Unfertige Arbeit wird als `wip:`-Commit auf einem Feature-Branch gesichert, nicht gestasht.
  - Skripte sind idempotent (Setup, `fetch-ffmpeg`, Fixture-Aufzeichnung) und können nach einem Abbruch einfach erneut laufen. Bereits geladene Artefakte und Fixtures werden per Checksum erkannt und übersprungen.
  - Auch die App selbst ist abbruchsicher: Die Queue in SQLite (WAL), `.part`-Dateien mit Resume und der Fortschritt pro HLS-Segment überstehen einen Strom- oder Netzausfall.

## Kontext
Ziel ist eine moderne, mausorientierte Desktop-App (zuerst macOS, später Windows), mit der man Sendungen öffentlich-rechtlicher Mediatheken sucht, filtert (Serie, Staffel, Sender, Zeitraum, Qualität …), in eine Download-Warteschlange übernimmt und mit sauberen Dateinamen herunterlädt. Seiten-URLs wie `https://www.zdf.de/serien/das-traumschiff-104?staffel=1` sollen sich direkt auflösen lassen.
Das Arbeitsverzeichnis ist leer, es gibt noch kein Git. **Getroffene Entscheidungen:** Tech-Stack **Tauri (Rust + Web-UI)**, Projektlizenz **GPL-3.0-or-later**. Damit dürfen wir MediathekView-Logik (GPL-3.0) adaptieren, also nach Rust portieren, mit Herkunftsvermerk.

---

## 1. Analyse von MediathekView 15.0.0 („Onlinesuche“)
**Codeort:** `src/main/kotlin/mediathek/gui/tabs/tab_online_search/`. Das Repo ist GPL-3.0, geschrieben in Kotlin/Swing mit OkHttp, kotlinx.serialization, Coroutines und jsoup.

**Prinzip:** Die Onlinesuche nutzt **nicht** die lokale Filmliste. Sie fragt **live die Sender-APIs** ab. Pro Sender gibt es einen `OnlineSearchService` mit `search(query, nextToken)` (paginiert) und `loadByUrl(url)` (nur **ein** Video). Die Treffer landen als `OnlineSearchResult`, `OnlineSearchFilmAdapter` übersetzt sie in `DatenFilm`, und über das Kontextmenü „Download anlegen“ gehen sie in die normale MV-Download-Pipeline.

**Datenmodell (`OnlineSearchModels.kt`):** `provider, sender, topic(Thema), title, description, websiteUrl, normal/low/highQualityUrl, subtitleUrl, broadcastTime, duration, isSignLanguage, isAudioDescription`. Felder für Staffel oder Folge **fehlen**, und genau hier setzt unser Mehrwert an.

| Sender | Suche | Detail/Streams | Besonderheiten |
|---|---|---|---|
| **ARD** (`ArdOnlineSearchService.kt`) | `api.ardmediathek.de/search-system/search/vods/ard?query=…&pageNumber&pageSize=20` | `page-gateway/pages/ard/item/{id}` → `widgets[0].mediaCollection.embedded.streams[].media[].url` | nimmt die **erste** URL, oft HLS; nur „normal“-Qualität; Topic = `show.title` |
| **ZDF** (`ZdfOnlineSearchService.kt`, `ZdfTokenExtractor.kt`) | holt das Bearer-Token per Regex aus `www.zdf.de/suche` (`appToken.apiToken` im Script), dann GraphQL `api.zdf.de/graphql?operationName=getSearchResults` (Cursor-Paginierung, 24 Treffer) → Canonicals | `api.zdf.de/content/documents/{canonical}.json` → PTMD-Template (`{playerId}=android_native_5`) → `priorityList[].formitaeten[]` (nur `video/mp4`), Qualitäten `hd/fhd`→HIGH, `veryhigh`→NORMAL | Header `zdf-app-id: ffw-mt-web-036df51e`, `api-auth: Bearer …`; Token-Refresh bei 401/403; Varianten pro Sprache/AD/DGS; Untertitel aus `captions`; clientseitiger Relevanzfilter (alle Suchwörter müssen vorkommen) |
| **ARTE** (`ArteOnlineSearchService.kt`) | EMAC v4 `api.arte.tv/api/emac/v4/de/web/zones/<zoneId>/content?query&page` | Player-Config v2 `api.arte.tv/api/player/v2/config/de/{id}` (HLS) + OPA v3 `…/OPA/v3/streams/{programId}/{kind}/de` mit statischem Bearer (MP4: SQ/EQ/HQ/MQ) | **Collections/Serien** werden expandiert: Sub-Collection-IDs per Regex aus HTML, dann paginierter Abruf; Rate-Limit mit Backoff und `Retry-After` (429) |

Gemeinsam: Ein `OnlineSearchHttpClient` wirft eine typisierte Exception (`isAuthorizationFailure`, `isRateLimit`, `isUnavailableItem` 404/410). Die Detailabrufe laufen parallel (`mapConcurrently`). Für Such- und URL-Verlauf gibt es pro Provider einen `OnlineSearchHistoryStore`. Unit-Tests arbeiten mit `FakeOnlineSearchHttpClient`, also Fixtures statt Live-Requests, und dieses Muster übernehmen wir.

**Eigene Verifikation der ZDF-Serienseite (Live-Abruf):** `das-traumschiff-104?staffel=1` ist eine Next.js-Seite. Im RSC-Payload `self.__next_f.push(...)` stecken:
- das `apiToken`,
- die GraphQL-Query `smartCollectionByCanonical(canonical) { …on ISeriesSmartCollection { seasons(first:1 offset:$seasonIndex) { …SeasonWithEpisodes } } }`,
- Staffel-Daten (`number`, `title`, `countEpisodes`), Episoden-Knoten (`canonical`, `title`, `episodeInfo{seasonNumber, episodeNumber}`, `sharingUrl`) sowie `countSeasons: 37` und `countEpisodes: 90`.
- **Grenzfall:** Bei vielen Traumschiff-Folgen ist `episodeInfo.episodeNumber = null`. Die Nummer muss dann aus Staffelnummer und Reihenfolge abgeleitet werden.

**Was wir übernehmen bzw. adaptieren (GPL-konform):** Provider-Interface, das Trefferschema (um Serien- und Variantenfelder erweitert), die ZDF-Token- und GraphQL/PTMD-Kette, ARD-Search/Page-Gateway, ARTE EMAC/Config/OPA inklusive Collection-Expansion und Rate-Limit-Strategie, das Fehlerklassen-Modell und den Fixture-Teststil. **Nicht übernehmen** wir die Swing-UI und den `DatenFilm`/Pset-Komplex. Ebenso wenig den HLS-„Lookup/Upload“-Telemetrie-Dienst (`hls-privacy.md`), der Daten an einen MV-Server sendet.

**Schwächen in MV, die wir verbessern:** `loadByUrl` liefert nur ein Video und keine Serien- oder Staffel-Expansion bei ZDF/ARD. ARD liefert nur eine Qualität. Es gibt keine Staffel-/Folgenfelder und keine Dateinamen-Logik auf Serienbasis.

**Weitere Datenquelle für alle Sender (3sat, KiKA, phoenix, SWR, …):** die MediathekView-**Filmliste** (`liste.mediathekview.de/Filmliste-akt.xz`, stündlich aktualisiert, rund 30 Sender) oder die API von MediathekViewWeb (`mediathekviewweb.de/api/query`). Sie kommt als zusätzlicher Provider in Phase 6 dazu. Ob wir sie nutzen dürfen, ist noch offen (siehe Abschnitt 6).

---

## 2. Tech-Stack & Architektur

**Begründung für Tauri 2:** Die Web-UI eignet sich am besten für eine moderne, mausorientierte Oberfläche (Tabellen, Drag & Drop, Facettenfilter). Die Binaries sind klein (rund 10–15 MB statt etwa 90 MB bei JVM oder Electron), weil Tauri das System-WebView nutzt. Das Rust-Backend eignet sich gut für parallele Downloads mit tokio. Die Builds für macOS und Windows entstehen aus einer Codebasis.
- Gegen **Electron** sprechen ein Bundle von über 100 MB und hoher RAM-Bedarf.
- Gegen **Kotlin/Compose** spricht die JVM-Größe. Der einzige Vorteil wäre die 1:1-Übernahme des MV-Codes, und der lässt sich in Rust gut portieren.
- Gegen **Qt/PySide** sprechen das fummeligere Packaging und eine weniger moderne UI-Ästhetik.

| Baustein | Wahl | Lizenz |
|---|---|---|
| App-Shell | Tauri 2 (+ Plugins: shell/sidecar, dialog, store, opener) | MIT / Apache-2.0 |
| Backend | Rust stable, tokio, reqwest (rustls), serde/serde_json, scraper (HTML), regex, m3u8-rs, rusqlite (`bundled`, mit FTS5), thiserror, tracing, unicode-normalization | MIT/Apache/ISC/BSD |
| Frontend | TypeScript, React 18, Vite, TanStack Table + TanStack Virtual (große Listen), Tailwind CSS, Radix UI / shadcn-Komponenten, Zustand (State), dnd-kit | alle MIT |
| Tests | cargo test + insta (Snapshots), Vitest, Playwright (optional, UI) | MIT/Apache |
| Muxing/HLS | **ffmpeg**, extern als Prozess (Tauri-Sidecar bzw. aus PATH) | LGPL-2.1+ / GPL-2+ (je nach Build) → mit GPL-3-Projekt verträglich |
| Optionaler Fallback-Extraktor | yt-dlp (Sidecar) | Unlicense (Public Domain) |

**Lizenzhinweise und Fallstricke:**
- **WebView2** (Windows) ist eine proprietäre Systemkomponente von Microsoft und **macOS WKWebView** ebenfalls. Beide fallen unter die GPL-„System Library“-Ausnahme, wir linken sie nicht und liefern sie nicht mit. Das ist unkritisch, wird aber in `docs/licenses.md` vermerkt.
- **ffmpeg:** Läuft als separater Prozess („mere aggregation“). Wenn wir es im Release mitliefern, müssen Lizenztext und Quellangebot beiliegen. Bevorzugt werden LGPL-Builds (z. B. die LGPL-Varianten von BtbN für Windows). Keine `--enable-nonfree`-Builds (z. B. libfdk_aac): Die sind **nicht weiterverteilbar**.
- Durchgesetzt wird das mit **cargo-deny** (`deny.toml`: Allowlist MIT, Apache-2.0, BSD-2/3, ISC, Zlib, MPL-2.0, Unicode-3.0, CC0, Unlicense, GPL-3.0-kompatible; unbekannte oder proprietäre Lizenzen blockieren den Build). Für npm übernimmt das `license-checker` in der CI. Die Liste der Drittlizenzen erzeugt `cargo-about`.
- Hartkodierte Sender-Tokens (ZDF-App-ID, ARTE-OPA-Bearer) kommen aus öffentlichen Web-Playern. Sie sind lizenzrechtlich unkritisch, technisch aber fragil, deshalb werden sie zentral konfigurierbar.

**Architektur (Schichten):**
```
UI (React)  ⇄  Tauri-Commands/Events (typisiert via tauri-specta)
                 │
  app (src-tauri)  – Commands, Event-Bridge, Settings
  ├─ core         – Domain: MediaItem, Variant, EpisodeInfo, Filter-Engine, Dateinamen, Episoden-Parser (rein, ohne IO)
  ├─ providers    – Trait Provider { search, resolve_url, details }; zdf, ard, arte, (3sat), filmliste
  ├─ downloader   – Queue-Scheduler, HTTP-Download (Range/Resume), HLS (Segmente → ffmpeg-Remux), Untertitel
  └─ store        – SQLite: Queue, Verlauf (bereits geladen), Such-/URL-Historie, Cache
```

**Repo-Struktur:**
```
oerr-dl/   (lokal derzeit: oerr-downloadhelper/)
├─ AGENTS.md            (Agent-Leitfaden + Status/Fortsetzung, stets aktuell)
├─ scripts/             (check.sh, build-macos.sh [DMG lokal], fetch-ffmpeg.sh/.ps1)
├─ src-tauri/            (Cargo-Workspace: app + crates/{core,providers,downloader,store})
├─ ui/                   (Vite/React/TS)
├─ tests/fixtures/       (aufgezeichnete JSON/HTML-Antworten je Sender)
├─ docs/                 (architecture.md, providers.md, filenames.md, licenses.md)
├─ .github/workflows/    (ci.yml: nur Windows – Tests + .msi-Artefakt; KEIN macOS/DMG)
├─ LICENSE (GPL-3.0)  NOTICE (MediathekView-Herkunft)  deny.toml  .gitignore  README.md
└─ rust-toolchain.toml, .nvmrc, pnpm-lock.yaml, Cargo.lock   (Reproduzierbarkeit)
```
`.gitignore`: `target/`, `node_modules/`, `ui/dist/`, `src-tauri/binaries/` (ffmpeg wird per Skript geladen, nicht eingecheckt), `.DS_Store`, `*.log`, `.env*`, `/.vscode/*` außer `extensions.json`.

---

## 3. Suche, Filter, Warteschlange, URL-Parser

**Erweitertes Trefferschema (`MediaItem`):**
`id, provider, sender, series/topic, title, episode_title, season: Option<u32>, episode: Option<u32>, episode_source (Api|Parsed|Ordinal), broadcast, duration, description, page_url, variants[] {language, kind: Normal|AD|DGS|OV, quality: Low|Normal|HD|FHD, height, url, format: Mp4|Hls}, subtitles[], available_until, is_trailer`.

**Suche:**
- Die Sender-Suche wird gewählt (Multi-Select ARD/ZDF/ARTE). Die Anfragen laufen parallel, die Paginierung per „Mehr laden“ oder Infinite Scroll.
- Die Ergebnisse landen in einem lokalen In-Memory-/SQLite-Cache, und alle Filter wirken **clientseitig sofort**.
- Normalisierung: Varianten (AD, DGS, Sprachen) werden zu **einem** Eintrag pro Folge gebündelt. Die bevorzugte Variante folgt den Einstellungen (Standard: deutsch, normal, höchste Qualität).

**Filter (Seitenleiste, facettiert, mit Trefferzahlen):**
- Sender, Serie/Thema (Liste mit Häufigkeit), Staffel(n), Folgenbereich (von–bis), Zeitraum (Sendedatum), Dauer min/max (blendet Clips oder Trailer aus), Qualität (nur HD), Untertitel vorhanden, Varianten (AD/DGS/OV ein/aus), „bereits heruntergeladen ausblenden“.
- Textfilter mit Ein- und Ausschlussbegriffen (`-Trailer`), optional Regex.
- **Gruppenansicht** als Baum Serie → Staffel → Folge mit Tri-State-Checkboxen („ganze Serie“ oder „Staffel 3“ mit einem Klick).
- Gespeicherte Filter („Merklisten“) kommen später.

**Bedienung mit der Maus:**
- Checkboxen, Shift- und Cmd/Ctrl-Mehrfachauswahl, Kontextmenüs.
- Drag & Drop von Treffern auf die Downloadliste.
- Eine URL, die man ins Fenster zieht oder einfügt (⌘V), startet den Resolver.
- Doppelklick öffnet die Details.

**Warteschlange (Downloader):**
- Zustände: `Wartend → Auflösen → Lädt → (Muxen) → Fertig | Fehler(retry n/3) | Pausiert | Abgebrochen`.
- Scheduler: Ein `tokio::sync::Semaphore` mit **zur Laufzeit änderbarer** Parallelität (1–10, Standard 3), dazu ein globaler Start/Pause-Schalter, Start/Pause/Abbruch je Eintrag, Reihenfolge per Drag & Drop und Prioritäten.
- **MP4 direkt** (ZDF/ARTE fast immer): Streaming nach `*.part` und Resume per HTTP-Range. Pausieren bricht den Request ab, Fortsetzen macht mit Range weiter.
- **HLS** (oft ARD): Wir laden die Segmente selbst (m3u8-rs), wählen die beste Variante (Video plus passende Audio-Rendition), speichern den Fortschritt pro Segment (dadurch funktionieren Pause und Resume) und remuxen anschließend mit `ffmpeg -c copy` nach MP4. Falls der Sender verschlüsselte AES-128-Segmente liefert, laden wir per ffmpeg direkt (Pause bedeutet dann Neustart).
- Fortschritt (Bytes, Prozent, Rate, ETA) geht per Tauri-Event gedrosselt (ca. 4 pro Sekunde) an die UI.
- Fehler werden klar klassifiziert (Netzwerk, 404/abgelaufen, Geo, FSK-Sperrzeit, Plattenplatz), mit Auto-Retry und Backoff. Bei abgelaufener URL wird die Seite neu aufgelöst.
- Die Queue liegt in SQLite und überlebt einen Neustart. Optional gibt es ein globales Bandbreitenlimit und eine Prüfung auf freien Speicher.
- Untertitel: ZDF EBU-TT/XML wird nach SRT konvertiert und optional neben das Video gelegt.

**Seiten-URL-Parser (Resolver):**
Zuerst ordnet eine Host-Erkennung die URL einem Provider zu, dann bestimmt ein URL-Klassifikator den Seitentyp: **Einzelvideo**, **Serie/Staffel** oder **Sammlung**. Die Strategie richtet sich nach dieser Priorität: offizielle JSON-API → eingebettete strukturierte Daten (RSC/`__NEXT_DATA__`/JSON-LD) → HTML-Parsing nur als letzter Ausweg.

| Sender | URL-Typ | Strategie |
|---|---|---|
| ZDF | `/serien/<slug>?staffel=N`, `/dokus/…`, `/show/…` | Seite laden → Token und RSC-Payload parsen → `smartCollectionByCanonical` (Staffelliste, `staffel=N` auf Staffelnummer abbilden) → für **jede Staffel** per GraphQL (`seasonIndex`) die Episoden holen → je Canonical die MV-Kette `content/documents` → PTMD → MP4-Varianten |
| ZDF | `/video/serien/<serie>/<folge>` | Einzelvideo über Canonical (MV-Logik) |
| ARD | `/video/…/<id>` | Page-Gateway `item/{id}` (MV) |
| ARD | `/serie/<slug>/staffel-N/<showId>/N`, `/sendung/…` | Page-Gateway `pages/ard/grouping/{showId}?seasoned=true` bzw. Widgets paginieren (**Spike**) |
| ARTE | `/de/videos/<programId>/…`, `/de/videos/RC-xxxxxx/…` | Program-ID per Regex; Collections und Sub-Collections expandieren (MV-Logik) |
| 3sat | `/<rubrik>/<sendung>/…html` | ZDF-ähnliche Infrastruktur (`api.3sat.de`, PTMD) – **Spike** |
| sonst | – | optional yt-dlp-Fallback (`--flat-playlist -J`), sonst eine klare Meldung „nicht unterstützt“ |

**Risiken:**
- Inoffizielle APIs ändern sich ohne Ankündigung (ZDF hat 2025 die Website umgebaut, die GraphQL-Persisted-Queries können wechseln). Gegenmittel sind Fixture-Tests und ein wöchentlicher Live-Smoke-Test in der CI.
- Token können ablaufen. Darauf reagieren wir mit Refresh und Retry.
- Rate-Limits (ARTE): Ein Throttle pro Provider fängt sie ab.
- Geo-Blocking gilt nur in Deutschland/DACH.
- FSK-Sperrzeiten: FSK-16- und FSK-18-Inhalte gibt es nur nachts. Das wird angezeigt.
- Verfügbarkeitsfenster: Zeigen wir an („verfügbar bis“).
- Ohne Episodennummer greift die Ordnungsnummer als Fallback.

---

## 4. Regelwerk für Dateinamen
**Vorlage (konfigurierbar, mit Platzhaltern):**
- Serie: `{SxxEyy} - {Serie} - {Folgentitel}.mp4` → `S01E03 - Das Traumschiff - Bangkok.mp4`
- Keine Serie: `{Thema} - {Titel} ({Datum:YYYY-MM-DD}).mp4` → `Terra X - Die Alpen (2025-11-02).mp4`
- Optionaler Unterordner `{Serie}/Staffel {S}/`. Untertitel heißen gleich, nur mit `.de.srt`.

**Woher die Staffel- und Folgennummer kommt (Priorität):**
1. API-Metadaten (ZDF `episodeInfo`, ARD/ARTE-Felder)
2. Kontext (URL `?staffel=N`, Staffelknoten)
3. Parser auf Titel, Untertitel und Beschreibung
4. Ordnungsnummer innerhalb der Staffel (sortiert nach Sendedatum, als `Ordinal` markiert)

**Erkannte Muster** (Regex, Groß-/Kleinschreibung egal, Unicode-normalisiert):

| Muster | Beispiel | Ergebnis |
|---|---|---|
| `S(\d{1,4})\s*[.\-_ ]?\s*E(\d{1,4})` | `S1E3`, `S01.E03`, `s01 e03` | S01E03 |
| ARD-Stil `\(S(\d+)\s*/\s*E(\d+)\)` | `Folge 3 (S01/E03)` | S01E03 |
| `(\d{1,2})x(\d{1,3})` mit Wortgrenze, **nicht** wenn die Zahlen von Einheiten oder Zeichen wie `m`, `cm`, `×` umgeben sind | `1x03` | S01E03 |
| `Staffel\s*(\d+)[,:\-\s]*(Folge|Episode|Teil)\s*(\d+)` | `Staffel 2, Folge 7` | S02E07 |
| `Season\s*(\d+)\s*Episode\s*(\d+)` | `Season 1 Episode 4` | S01E04 |
| `(Folge|Episode|Teil|Ep\.?)\s*(\d+)` ohne Staffel | `Folge 12` | E12 → Staffel aus Kontext |
| `\bE(\d{1,4})\b` | `E05` | E05 |
| `\((\d+)\s*/\s*(\d+)\)` | `(3/6)` | Folge 3 von 6 |
| Doppelfolge `S01E01[-–]E?02` | `S01E01-E02` | `S01E01-E02` |

**Grenzfälle:**
- `Folge vom 12.03.2024` ist **keine** Folgennummer, hier greift das Datum.
- Jahreszahlen wie `Staffel 2023` ergeben `S2023`.
- Folgen über 99 bekommen dreistelliges Padding (`E100`), sonst gilt mindestens zweistellig.
- `Teil II` (römisch) wird zu E02.
- `Tatort 1234` ohne Schlüsselwort wird **nicht** als Folge gelesen.
- Trailer und Clips werden nicht nummeriert.
- Fehlt die Staffel und gibt es keinen Kontext, gilt der Standard aus der Einstellung (siehe Abschnitt 6).
- Gefundene Muster werden aus dem Folgentitel entfernt, ebenso das redundante Serienpräfix (`Das Traumschiff: Bangkok` → `Bangkok`).

**Sanitization (macOS und Windows):**
- `< > : " / \ | ? *` und Steuerzeichen werden ersetzt: `:` → ` -`, `/ \ |` → `-`, `"` → `'`, `? *` entfallen.
- Mehrfache Leerzeichen werden zusammengefasst.
- Punkte und Leerzeichen am Ende werden entfernt.
- Windows-reservierte Namen (`CON, PRN, AUX, NUL, COM1–9, LPT1–9`, auch mit Endung) bekommen das Suffix `_`.
- Unicode wird nach NFC normalisiert (macOS liefert NFD).
- Ein Namensbestandteil hat höchstens 255 UTF-8-Bytes, gekürzt wird am Folgentitel. Unter Windows bleibt der Gesamtpfad unter 240 Zeichen, sonst kommt das `\\?\`-Präfix zum Einsatz.
- Bei Kollisionen wird ` (2)` angehängt.

Alle Regeln werden als **tabellengetriebener Test-Korpus** umgesetzt, mit über 60 realen Titeln aus den Fixtures.

---

## 5. Phasenplan
0. **Repo-Setup:** git init, privates GitHub-Repo `oerr-dl` (`gh repo create oerr-dl --private`), **AGENTS.md**, GPL-3.0-LICENSE und NOTICE, `.gitignore`, Tauri-Gerüst (Rust-Workspace und Vite/React), Toolchain-Pins, `deny.toml`, `scripts/check.sh` für lokale macOS-Prüfung, CI **nur `windows-latest`** (fmt, clippy, cargo test, Vitest, cargo-deny, license-checker). Erster Commit und Push.
1. **core:** Domainmodell, Episoden-Parser, Dateinamen-Generator, Sanitizer und Filter-Engine, testgetrieben mit Korpus. Diese Teile sind rein und ohne IO, deshalb plattformübergreifend in der CI testbar.
2. **providers:** ZDF-, ARD- und ARTE-Suche portiert aus MV. Fixtures werden mit einem kleinen Aufzeichnungs-Tool erfasst. Live-Tests laufen als `#[ignore]` und in einem wöchentlichen CI-Job.
3. **Resolver:** ZDF Serie/Staffel (RSC und GraphQL), ARD Serie/Staffel (Spike), ARTE-Collections, 3sat (Spike), optional yt-dlp-Fallback.
4. **downloader und store:** Queue, Semaphore mit Live-Parallelität, MP4-Resume, HLS-Segmente plus ffmpeg-Remux, Untertitel, SQLite-Persistenz, Verlauf. Dazu ein Skript, das ffmpeg pro Plattform herunterlädt und den Checksum prüft (`scripts/fetch-ffmpeg.*`).
5. **UI:** Suchmaske, Ergebnistabelle (virtuell), Filter-Seitenleiste, Baumansicht Serie/Staffel, Downloadliste mit Fortschritt, Drag & Drop, Einstellungen (Zielordner, Vorlage, Parallelität, Qualität, Varianten), Dark/Light-Modus.
6. **Filmliste-Provider** (alle Sender, lokale FTS5-Suche), sofern die Nutzung geklärt ist.
7. **Packaging und Windows-Test:** Das **DMG entsteht nur lokal** (`scripts/build-macos.sh`). Das Windows-`.msi`/NSIS baut die GitHub-CI als Artefakt. Zum Testen lädst du es herunter und installierst es auf einem Windows-Rechner oder einer VM. Danach folgt das Drittlizenz-Bundle. Ein Nebeneffekt: Ohne macOS-Runner bleibt das Actions-Kontingent des privaten Repos geschont.

**Arbeitsrhythmus in jeder Phase:** Teilschritt umsetzen → `scripts/check.sh` grün → Commit → AGENTS.md „Status / Fortsetzung“ aktualisieren → Push (wenn online).

## 6. Offene Fragen und Annahmen
1. **Fehlende Staffel:** Was soll vor dem Dateinamen stehen, wenn eine Folgennummer bekannt ist, aber keine Staffel? Annahme: `S01E12`, als Einstellung umschaltbar auf nur `E12`.
2. **Filmliste / MediathekViewWeb** als Quelle für 3sat und weitere Sender: Wir nehmen an, dass die Nutzung durch einen Dritt-Client mit eigenem User-Agent und Diff-Updates in Ordnung ist. Die Nutzungsbedingungen und die Lizenz des MVW-Repos prüfe ich vor Phase 6. Alternativ bauen wir eigene 3sat- und KiKA-Provider.
3. **ffmpeg:** Im Release mitliefern (bevorzugt, LGPL-Build) oder Nutzerinstallation voraussetzen (Homebrew/winget)?
4. **Standards:** höchste Qualität, AD/DGS/OV ausgeblendet, Untertitel optional mitladen. Passt das so?
5. **Code-Signing/Notarisierung:** Annahme: vorerst unsigniert. Unter macOS öffnet man dann per Rechtsklick → Öffnen, unter Windows erscheint ein SmartScreen-Hinweis. Ein Apple-Developer-Account ist später optional.
6. **UI-Sprache:** Annahme: Deutsch, i18n-fähig vorbereitet.
7. **Rechtlicher Rahmen:** Nur DRM-freie Inhalte, keine Umgehung von Geo- oder FSK-Sperren, gedacht für die Privatkopie. Die App drosselt höflich und gibt einen eigenen User-Agent an.

## Verifikation
- `cargo test --workspace`: Parser- und Dateinamen-Korpus sowie Provider-Parsing gegen Fixtures (ohne Netzwerk). `pnpm test` für UI-Logik.
- `cargo test -- --ignored`: Live-Smoke-Tests (Suche „Traumschiff“ bei ZDF, ARD und ARTE; Resolver `zdf.de/serien/das-traumschiff-104?staffel=1` liefert mehr als 0 Folgen mit MP4-Varianten).
- Manueller E2E-Test auf macOS (`pnpm tauri dev`): URL einfügen → Staffel erscheint im Baum → drei Folgen in die Queue → Parallelität 2 → Pause und Fortsetzen → Dateien heißen `S01E0x - Das Traumschiff - …mp4`.
- Windows: CI-Matrix ist grün, das `.msi`-Artefakt wird installiert und das gleiche E2E-Szenario durchgespielt. Dabei werden besonders Pfadlänge und reservierte Namen geprüft.

---

# Umsetzung 0.6.0 (29.12.2026)
### Befunde (29.12.2026, gegen 11 Uhr gemessen)
- **ARD:** Gesperrte Sendungen melden `blockedByFsk: true` und liefern **keine Streams**. Unsere App lässt sie bisher stillschweigend weg.
- **ZDF:** `availability.fskBlocked: true` und `fsk: "FSK 16"/"FSK 18"`. Die Dateien sind trotzdem abrufbar, unsere App hält die Sperre also
  bisher nicht ein. Das widerspricht Regel 8 in `AGENTS.md` und wird behoben.
- **ZDF-Zeiten:** ab 16 laut ZDF 22–6 Uhr. Für ab 18 nehme ich 23–6 Uhr an. Verlässlich ist die Meldung des Senders, sie wird beim Start erneut geprüft.
- **ARTE:** Ländersperre über `restriction.geoblocking.restrictedArea`. Eine FSK-Kennung habe ich noch nicht gefunden, das kläre ich an einem Beispiel.
- **MediathekView** erzeugt die Filmlisten mit MServer (GPL-3.0), das je Sender dessen Schnittstelle abfragt.
  **DW:** `api.dw.com/api/list/mediacenter/1` (rund 1600 Videos, keine Suche gefunden), Details unter `/api/detail/video/<id>` mit MP4 bis 1080p.
  **SRF:** offene Suche, MP4 ohne DRM; `blockReason: GEOBLOCK` kennzeichnet nur in der Schweiz Abrufbares. **ORF** verlangt Zugangsdaten → nur yt-dlp.
- **yt-dlp:** Die fertigen Programme stehen als Ganzes unter GPLv3+, das passt zu unserer Lizenz.

**Stand:** Schritte 0 bis 8 umgesetzt. Abweichungen: `--xff never` statt `--no-geo-bypass` (heutiger Name); gesperrtes DW wird 5 Minuten nicht
gefragt; zu wenig Speicherplatz nutzt die üblichen Wiederholungen. Offen: Freigabe durch ARD und ZDF am Abend, Verhalten von ARTE bei FSK.

### Schritte (je Schritt: Tests grün → Commit → `AGENTS.md` → Push)

#### 0. DMG für deinen Durchgang
Das DMG im Release ist älter als die Nachtbetrieb-Änderungen. Deshalb zuerst der jetzige Stand als **0.5.1** (`scripts/build-macos.sh`,
`scripts/release.sh`). Alles Weitere wird 0.6.0.

#### 1. Abgelaufene Adressen neu holen
- `oerr-providers`: neue Trait-Methode `MediaProvider::refresh(&MediaItem)`. Standard ist `resolve_url(page_url)` mit Abgleich der ID;
  ZDF nutzt `videoByCanonical` (geprüft, liefert auch `fskBlocked`).
- `oerr-downloader/src/queue.rs`: Trait `Refresher`, analog zu `JobStore`, damit der Downloader die Provider nicht kennt. Umsetzung in `src-tauri`.
- Auslöser: `DownloadError::is_gone()` (403/404/410, vorhanden, bisher ungenutzt), auch bei HLS. Höchstens einmal je Versuch.
- Neue Version: gleiche Fassung und Sprache, nächstliegende Qualität innerhalb der Obergrenze. Nie stillschweigend eine andere Fassung.
- Zeigt die neue Adresse auf eine **andere Datei**, wird die `.part` verworfen, sonst entstünde ein gemischtes Video.
- Sendung ganz entfernt → „Fehler: nicht mehr in der Mediathek“. Netzfehler beim Neuholen → weiter versuchen.

#### 2. FSK- und Ländersperren
- `MediaItem.restriction` (`#[serde(default)]`): FSK mit Alter oder Land. ARD, ZDF, 3sat, ARTE und SRF füllen das Feld.
- ARD-Treffer ohne Streams bleiben sichtbar, wenn sie nur wegen FSK gesperrt sind. Ihr Eintrag merkt sich die Wunschfassung; die Adresse holt Schritt 1 zur Freigabezeit.
- Beim Hinzufügen ein Fenster: „3 Sendungen sind bis 22:00 gesperrt. Dann laden?“ mit „Immer so machen“ (in den Einstellungen änderbar).
- `Job.not_before`, getrennt von `retry_at`, weil „Starten“ und „Fortsetzen“ Letzteres aufheben. Anzeige „wartet bis 22:00 (FSK 16)“.
- Rechnung mit Systemuhr in deutscher Zeit, inkl. Sommerzeit. Vor dem Start fragt die App den Sender erneut; noch gesperrt → alle 15 min bis 6 Uhr, danach nächster Abend.
- Ländersperren werden nur gekennzeichnet und nicht umgangen.

#### 3. Neue Sender DW und SRF
- `dw.rs`: Liste laden, lokal durchsuchen, höchstens alle paar Stunden auffrischen; Details nur für Treffer.
- `srf.rs`: Suche, Einzelvideo, Sendungsseiten; MP4 vor HLS.
- Einträge in `Provider`, `Registry::new`, `ALL_PROVIDERS`; Fixtures; Herkunftsvermerk MServer; `docs/providers.md`.

#### 4. yt-dlp als Option (Standard: aus)
- Beim Einschalten lädt die App das offizielle Programm von GitHub in ihren Datenordner und prüft es gegen `SHA2-256SUMS`. Es liegt nicht im DMG.
- Beim Start: installierte gegen neueste Version vergleichen. Gibt es eine neuere, erscheint „Version X verfügbar – aktualisieren?“. Getauscht wird nur
  nach erfolgreicher Prüfung und nie während eines yt-dlp-Downloads. Ohne Netz bleibt die alte Version.
- Zuständig für jede Adresse, die `Registry::for_url` nicht kennt. `-J` liefert Titel und Versionen, der Download läuft als eigener Weg in der Queue
  (Pause, Fortschritt, Abbruch wie bei ffmpeg, `.part`, `place()`).
- Aufruf ohne Shell, Adresse nach `--`, mit `--ignore-config` und `--no-geo-bypass`, ohne Cookies. Keine DRM- oder Altersumgehung.
- **Risiken:** Unser ffmpeg ist minimal gebaut und kann evtl. nicht jede Bild-/Tonkombination zusammenfügen; ich bevorzuge H.264/AAC und melde den Rest verständlich.
  YouTube ist ohne JavaScript-Laufzeit eingeschränkt.

#### 5. Lizenztexte
- `cargo-about` (installiert) für Rust, kleines Skript für npm → eine eingecheckte Datei `THIRD-PARTY-LICENSES`, damit Windows später nichts Zusätzliches braucht.
- Ins Paket aufnehmen (beide `tauri.bundle*.conf.json`), in der App über „Lizenzen“ in `AppInfo.tsx` zu öffnen; `check.sh` meldet, wenn sie veraltet ist.

#### 6. Kleinere Punkte
- **Untertitel:** EBU-TT/TTML → SRT in `subtitles.rs` (neben `vtt_to_srt`), mit echtem ZDF-Beispiel als Test. Nützt auch SRF.
- **Kontextmenüs:** Treffer, Serienbaum, Downloadliste. Nur vorhandene Aktionen (laden, Version wählen, Details, Adresse kopieren, im Finder zeigen, pausieren, entfernen …).
- **Merklisten:** Suchbegriff, Sender und Filter unter einem Namen speichern, per Klick erneut suchen, umbenennen, löschen.
- **Regex:** `/ausdruck/` im Textfilter (`filter.rs`); ungültige Ausdrücke werden angezeigt statt alles auszublenden.
- **Bandbreitenlimit:** gemeinsame Obergrenze für MP4-Downloads; HLS (ffmpeg `-readrate`) und yt-dlp (`--limit-rate`) bekommen einen Anteil, dort nur ungefähr.
- **Freier Speicher:** vor dem Start mit der erwarteten Größe vergleichen, beim Umcodieren mit Reserve. Zu wenig → Eintrag wartet, kleinere dürfen vor. Anzeige des freien Platzes.

#### 7. Wöchentlicher Live-Test auf GitHub
- Neuer Workflow `live.yml`: Linux, wöchentlich und von Hand startbar, nur Provider-Tests (Suche, Auflösen, Streams je Sender). Fehler meldet GitHub per E-Mail.
- Ländersperren gelten als Hinweis, nicht als Fehler, weil der Test außerhalb Deutschlands läuft.
- Regel 1 in `AGENTS.md` wird um diese Ausnahme ergänzt. macOS bleibt dort weiter ausgeschlossen.
- **Nötig:** Zeitgesteuerte Läufe startet GitHub nur vom Standardbranch. Deshalb führe ich am Ende `feat/windows` nach `main` zusammen. Das löst **einen** Windows-CI-Lauf aus (nur Prüfungen, kein Installer).

#### 8. Abschluss
Version 0.6.0, `AGENTS.md`, `CLAUDE.md`, `docs/plan.md` (Erledigtes markiert), README; DMG bauen und als Vorabversion hochladen.

### Wichtigste Dateien
`crates/oerr-downloader/src/{queue,http,hls,subtitles}.rs`, neu `ytdlp.rs`, `limit.rs` · `crates/oerr-providers/src/{lib,registry,zdf,ard,arte,dreisat}.rs`,
neu `dw.rs`, `srf.rs` · `crates/oerr-core/src/{model,filter}.rs` · `src-tauri/src/{commands,state,lib}.rs` ·
`ui/src/{api.ts,state/store.ts,components/*}` · `scripts/`, `.github/workflows/live.yml`

Neue gespeicherte Felder immer mit `#[serde(default)]`, damit deine Downloadliste und Einstellungen erhalten bleiben. Neue Abhängigkeiten nur nach Lizenzprüfung.

### Verifikation
- **Automatisch:** `scripts/check.sh`. Neue Szenarien in `robustness.rs`: Adresse läuft vor oder mitten im Download ab, neue Datei statt alter, Sendung entfernt,
  FSK-Wartezeit mit gestellter Uhr (auch Zeitumstellung), zu wenig Platz, Bandbreite. yt-dlp gegen ein Ersatzprogramm (Absturz, falsche Prüfsumme, Update).
- **Alte Daten:** Laden einer 0.5-Datenbank im Test; deine echte Datenbank bleibt unberührt.
- **Live:** je Sender suchen und kurz laden; ORF-Adresse über yt-dlp, sofern frei abrufbar; ARD- und ZDF-Sendung mit FSK 16 tagsüber: Eintrag muss warten.
- **App:** gebaute App mit eigenem Datenordner starten; neue Fenster und Menüs ansehen.
- **Nur abends prüfbar:** dass ARD und ZDF ab 22 Uhr wirklich freigeben. Läuft meine Arbeit dann nicht mehr, bitte einmal über Nacht warten lassen; im Bericht steht, ob es geprüft ist.
