# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

@AGENTS.md

AGENTS.md (oben importiert) ist maßgeblich für Regeln, Befehle, Crate-Übersicht und Projektstand; Stand und
nächste Schritte nur dort pflegen. Hier steht nur, was darüber hinaus beim Arbeiten im Code hilft.

## Weitere Befehle
```sh
npm --prefix ui ci                                   # UI-Abhängigkeiten (einmalig)
cargo test -p oerr-core episode::                    # ein Modul bzw. Tests nach Namensfilter
cargo test -p oerr-providers registry::tests::url_routing -- --exact   # genau ein Test
npm --prefix ui test -- src/state/selection.test.ts  # eine UI-Testdatei
npm --prefix ui run typecheck
npm --prefix ui run lint                             # oxlint; Warnungen zu useVirtualizer sind bekannt

# nach Änderungen an Typen, die an die UI gehen; danach typecheck
OERR_WRITE_CONTRACT=1 cargo test -p oerr-dl contract

# Fixtures eines Senders live neu aufzeichnen (zdf | ard | arte | dreisat | srf)
OERR_RECORD=1 cargo test -p oerr-providers zdf::tests::live_record -- --ignored
node scripts/clean-fixtures.mjs                       # danach immer: fremde Texte und Token entfernen

# Website: Bilder aus der echten Oberfläche mit erfundenen Daten (braucht Playwright), dann Seiten bauen
npm --prefix ui run build && PLAYWRIGHT=<Ordner mit node_modules/playwright> node site/demo/bilder.mjs
node site/bauen.mjs
```

Fehlt `cargo` im PATH (nicht-interaktive Shell): `export PATH="$HOME/.cargo/bin:$PATH"`.

## Zusammenspiel der Schichten
**Rust hält die Treffer, die UI nur die Ansicht.** `search`, `search_more` und `resolve_url` schreiben in
`AppState.results` und geben nur Zusammenfassungen zurück. Die UI ruft danach `query_results(filter)` auf und
erhält gefilterte Items, Facetten und Seriengruppen. Filter-, Gruppierungs- und Dateinamenlogik gehört deshalb
nach `oerr-core`, nicht nach TypeScript. `enqueue` bekommt nur Item-IDs und Filter und schlägt sie in `results` nach.

**`results` ist roh, `AppState::visible()` gilt.** Die HLS-Einstellung wird erst dort angewendet; Anzeige, Prüfung und
Einreihen müssen `visible()` benutzen. Reihenfolge in `query_results`: HLS-Einstellung → Filter → Doppelte
zusammenfassen (`oerr-core/src/dedupe.rs`) → Sortieren (`sort.rs`), damit ein Senderfilter auch die sonst verdeckten Treffer zeigt.

**Laden und Abbrechen.** Jede Suche, Adresse oder Nachladung ruft `AppState::begin()`; `set_results` nimmt nur Treffer der jüngsten Nummer an.
In der UI entspricht dem `loadSeq`. Jeder Sender meldet sich einzeln über das Ereignis `search`; `CANCELLED` steht wortgleich in Rust und `store.ts`.

**Hauptthread.** Synchrone Commands blockieren das Fenster; was Dateien anfasst oder rechnet, bekommt `#[tauri::command(async)]`. `job_action`
bleibt absichtlich im Hauptthread (Reihenfolge der Klicks), Einreihen ist über `AppState.enqueueing` nacheinander. Ob Dateien noch da sind,
prüfen nur `check_files` und `history`; `query_results` benutzt das gemerkte Ergebnis (`AppState.missing`).

**Staffeln vervollständigen** läuft über `SearchPage.series` → `SeriesIndex` (`state.rs`) → `load_seasons`, das je Serie
die Staffel-URL per `resolve_url` lädt und vorhandene Treffer ersetzt.

**Serienvorschläge** (`SearchPage.collections`) ergänzt und bewertet `suggest` in `registry.rs` nach der Suche über alle Sender; Titel ohne
Bezug zum Suchbegriff bleiben nur, wenn gar nichts passt. Die UI sortiert nur nach `rank`.

**Anfragen an die Sender** laufen in der App alle über `Polite` (`polite.rs`): JSON-Antworten gelten 1 Stunde (nur im Arbeitsspeicher, höchstens
100 MB), auf 429 wird gewartet, `api.zdf.de` von vornherein gedrosselt. `Registry::refresh` und „neu abfragen“ umgehen den Speicher mit
`polite::fresh`; wer aktuelle Stream-Adressen braucht, muss das auch tun. Suchen geben früh auf (`impatient`), damit ein Sender nicht alle
aufhält. Der Kontext steckt in `task_local`s, deshalb in Providern kein `tokio::spawn`. Nach endgültiger Ablehnung kommt `ProviderError::Busy`.

**Zwei Wege in die Queue.** `enqueue` reiht sofort die beste zum Filter passende Version ein (⤓, Enter, Ziehen, Details).
Der Button rechts oben öffnet `VariantDialog`: `check_variants` prüft per `oerr-downloader/src/probe.rs`, wertet mit
`oerr-core/src/availability.rs` aus und merkt sich das Angebot in `AppState.checks`; `enqueue_variants` löst die
Versions-IDs daraus auf. Vom Sender gemeldete HLS-Höhen sind unzuverlässig (ARTE meldet 720p trotz 1080p), deshalb
gibt es bei HLS `JobSpec.max_height` statt `variant.height` als Obergrenze.

**Unterordner:** `enqueue_variants` bekommt eine `FolderChoice` aus dem Fenster; eine `folder_template` aus den Einstellungen hat Vorrang vor
der Automatik (`auto_folders`). `enqueue` nimmt die Vorgabe `AppSettings.folders`. `JobSpec.new_dirs` merkt sich neu entstandene Ordner zum Aufräumen.

**Queue-Status kommt per Event.** `DownloadManager` sendet `QueueEvent`s über einen Broadcast-Kanal;
`src-tauri/src/lib.rs` reicht sie als Tauri-Event `queue` weiter und schreibt bei `Completed` den Verlauf.
`applyEvent` in `ui/src/state/store.ts` spiegelt sie in den UI-Zustand. `oerr-downloader` kennt `oerr-store` nicht,
sondern nur den Trait `JobStore`. Zielpfad und Variante werden beim Einreihen festgelegt; spätere
Einstellungsänderungen wirken nicht auf vorhandene Jobs. `move_job` sendet kein Event; die UI lädt danach die
Queue per `loadQueue` neu. Fortschritt sammelt `lib.rs` und schickt ihn höchstens viermal je Sekunde als Ereignis `progress` (Liste). Änderungen an mehreren Einträgen senden ein einziges `Reload` statt vieler `Changed` (der Kanal fasst
1024 Ereignisse) und speichern einmal; Änderungen an einem Eintrag schreiben nur dessen Zeile (`JobStore::update`).
In Komponenten `usePick('feld', …)` statt `useStore()` verwenden, sonst zeichnet jede Fortschrittsmeldung sie neu.

**Fehler in der Queue.** Jeder Start ist genau ein Versuch. `Job::fail` plant den nächsten (`retry_at`, Zustand bleibt `Queued` bzw.
`WaitingConvert`): Netz-, Server- und Dateifehler (`Retry::Always`) ohne Ende, alles andere (`Retry::Few`) höchstens `max_retries`-mal, dann
`Failed`. `deferred()`-Einträge kommen erst nach allen anderen. Wartezeiten laufen in Tests 50-mal schneller (`RETRY_UNIT`).
Downloader schreiben nur in `.part`; an den Zielnamen bringt sie `place()`, das bei belegtem Namen „ (2)“ anhängt. Der Pfad kann sich also
beim Fertigstellen ändern. `Job.started` unterscheidet die eigene Datei am Ziel von einer fremden.

**HLS** lädt `segments.rs` Stück für Stück in den Arbeitsordner `<Ziel>.parts` (`video.hls0` Bild, `video.hls1` Ton); `video.hlsN.stand` nennt nach
jedem fertigen Stück die Dateigröße, dort geht es nach einer Unterbrechung weiter. `hls.rs` fügt die Spuren danach mit ffmpeg zusammen.
Verschlüsselte, laufende und zusammengestückelte Streams (`Track::parse` = `None`) liest ffmpeg wie früher direkt und ohne Fortsetzen; ffmpeg
meldet dabei auch bei fehlenden Segmenten Erfolg, deshalb wertet `is_gap` die Warnungen aus.

**Zeitfenster** (`schedule.rs`): `apply_schedule` läuft bei jedem Durchgang der Warteschlange, setzt die Datenrate und hält am Ende des Fensters
laufende Downloads an (kein Fehlversuch). Umcodieren ist nicht betroffen. „Jetzt laden“ gilt bis zum nächsten Fenster und wird nicht gespeichert.

**Abos** (`src-tauri/src/watch.rs`) sind Einträge der Merkliste mit `watch`. Sie fragen alle 6 Stunden mit `polite::fresh` ab und fassen
`AppState.results` nicht an. Die erste Antwort jedes Senders ist nur Bestand. Bei Suchbegriffen zählt außerdem das Sendedatum, weil alte Treffer
je nach Sortierung auftauchen; bei Adressen nicht. Eingereiht wird über `enqueue_new`; geladen wird nur dann von selbst, wenn sonst nichts wartet.

**Abgelaufene Adressen und Sperren.** `DownloadManager::renew` fragt über den Trait `Refresher` den Sender: bei 403/404/410 (einmal je
Versuch), nach jedem Fehler am Eintrag, ohne Adresse (`Variant.url` leer = nur ein Wunsch, tagsüber gesperrte ARD-Sendungen) und immer bei
FSK ab 16. `find_again` wählt nie eine andere Fassung. Zeigt die neue Adresse auf eine andere Datei, wird die `.part` verworfen. Gesperrtes
wartet über `Job.not_before`; anders als `retry_at` heben „Starten“ und „Fortsetzen“ das nicht auf. Es zählt die Antwort des Senders, die
Uhrzeiten in `oerr-core/src/youth.rs` bestimmen nur den nächsten Versuch. `enqueue*` reiht Gesperrtes erst mit `wait: true` ein.

**yt-dlp** ist kein `MediaProvider`: `commands::resolve_url` fragt es nur, wenn `Registry::for_url` nichts findet und die Einstellung an ist.
Die App lädt das Programm selbst in ihren Datenordner (`Ytdlp::install`: Prüfsumme, Probelauf, dann erst Austausch). Versionen haben
`StreamFormat::Ytdlp`; ihre `url` ist die Seite plus `#oerr-height=…`. Geladen wird im Ordner `<Ziel>.parts`, danach wie sonst `.part` → `place()`.
Zum Abbrechen muss die ganze Prozessgruppe enden (`Group`), weil sich das fertige yt-dlp als Kindprozess neu startet.

**Tempolimit und Speicherplatz** (`limit.rs`): Jeder Download bekommt ein `Budget`. MP4 und HLS teilen sich den `Limiter`; ffmpeg (`-readrate`) und
yt-dlp (`--limit-rate`) erhalten beim Start einen festen Anteil. `space_fn` prüft vor dem Schreiben den Platz samt dem, was laufende Einträge
noch brauchen (`State.expected`); zu wenig ergibt `DownloadError::Space` und damit den üblichen späteren Versuch, sodass Kleinere vorgehen.

**Neustart und Doppelte.** `queue_start`/`queue_pause` merken den Stand unter `queueRunning` in der Datenbank; `continue_queue` (`state.rs`)
startet beim Programmstart nur, wenn die Queue lief und etwas wartet. `enqueue_with` überspringt Sendungen, die mit gleicher Fassung und Sprache
(`version_key`, ohne Qualität) noch offen sind, und meldet sie in `EnqueueOutcome.already`; Fertige, Fehlgeschlagene und Abgebrochene zählen nicht.

**Umcodieren ist ein eigener Schritt der Queue.** Ist `JobSpec.convert` gesetzt, folgt auf `Running` erst `WaitingConvert`,
dann `Converting`. `ConvertSpec.method` ist die Wahl des Nutzers; `Method::profile` legt Encoder und Gerät erst beim Start fest. Braucht das Verfahren
die Grafikkarte, prüft `check_gpu` sie vorher (Ergebnis gilt 10 Minuten), solange wartet der Eintrag.
Umcodierungen (`State.converting`) zählen nicht zur Download-Parallelität; was zusammen laufen darf, entscheidet `ConvertSlots`. Danach zeigt `spec.target` auf
die neue Datei (evtl. `.mkv`). Abbrechen in dieser Phase ergibt `Completed` mit dem Original; Fehler lassen es ebenfalls stehen.
`ffmpeg::run` ist der gemeinsame Aufruf für HLS und Umcodieren.

**Gespeicherte Daten sind serde-JSON ohne Migration.** `oerr-store` legt Jobs (samt `MediaItem` und `Variant`) und
`AppSettings` als JSON in SQLite ab. Passt ein alter Eintrag nicht mehr zum Typ, landet der Job in `unreadable_jobs`
(`load_jobs` nennt die Zahl) und nur die betroffene Einstellung fällt auf den Standard zurück (`setting_lenient`); beides wird beim Start gemeldet. Neue Felder in diesen Typen deshalb als `Option`
oder mit `#[serde(default)]` anlegen; `AppSettings` und `QueueConfig` haben das bereits, `NamingOptions`,
`VariantPreferences` und `MediaItem` nicht.

**Typen sind doppelt gepflegt.** `ui/src/api.ts` bildet die serde-Formate (camelCase) von Hand nach. `ui/src/contract.ts` wird aus echten
Rust-Ausgaben erzeugt, `tsc` meldet Abweichungen; neue Typen in `commands/contract.rs` ergänzen. Ein neuer
oder geänderter Command betrifft `src-tauri/src/commands/`, `generate_handler!` in `src-tauri/src/lib.rs` und `api.ts`. Auch `QueueEvent` und `AppSettings` sind dort nachgebildet.

**Anleitung:** `docs/anleitung.md` ist die einzige Quelle und wird beim Bauen eingebunden; `ui/src/help.ts` versteht nur das dort benutzte Markdown.
Sprungziele aus der App stehen in `HELP`; `help.test.ts` prüft Verweise, Sprungmarken und Symbole.

**Website:** `site/seiten/<seite>.<de|en>.html` enthält nur den Inhalt; Kopf, Verweise, Sprachumschalter, strukturierte Daten und Sitemap
ergänzt `site/bauen.mjs`. Version und Download-Links stammen aus `Cargo.toml`. Die Seiten dürfen nichts von fremden Servern laden.
Bilder zeigen nur die erfundenen Sendungen aus `site/demo/mock.js`, nie echte.

**Fenster der UI** benutzen `Modal.tsx` (Esc, Fokus, Stapel); Größen, Ansicht und Sender merkt sich `state/prefs.ts` im Webview, nicht in der Datenbank.

**Provider** implementieren `MediaProvider` (`crates/oerr-providers/src/lib.rs`) und greifen nur über den Trait
`HttpClient` aufs Netz zu, damit Tests mit `FixtureClient` laufen. Fixtures werden über die **exakte URL** in
`index.json` gefunden: Ändert sich eine Anfrage-URL (auch nur eine GraphQL-Query), schlagen Tests mit
`MissingFixture` fehl, bis neu aufgezeichnet wurde. Ein neuer Sender braucht außerdem einen Eintrag in
`Registry::new` und in `ALL_PROVIDERS` (`ui/src/state/store.ts`). `filmliste` gibt es bisher nur als Enum-Wert, ohne Provider.

Vor Änderungen an einem Provider `docs/providers.md` lesen: dort stehen die live geprüften Endpunkte und
Eigenheiten der Sender-APIs (Token, Staffelnummer ≠ Index, Endpunkte mit 404, Rate-Limits).
