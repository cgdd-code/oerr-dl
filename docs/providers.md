# Provider-Notizen (Stand: 2026-12-28, live verifiziert)

Nach dem Aufzeichnen neuer Fixtures `node scripts/clean-fixtures.mjs` ausführen: Beschreibungen, Bildnachweise und Seitentexte der
Sender werden durch Platzhalter ersetzt, Token entfernt. `scripts/check.sh` prüft das.

## ZDF
**Token:** `GET https://www.zdf.de/suche` → im Next.js-RSC-Script `\"appToken\":{…\"apiToken\":\"<token>\"…\"expiresAt\":\"…\"}`
(escaped) bzw. unescaped. Header für API-Aufrufe:
`api-auth: Bearer <token>`, `zdf-app-id: ffw-mt-web-036df51e`, `Referer: https://www.zdf.de/`, `Origin: https://www.zdf.de`.
Bei 401/403: Token neu holen, einmal wiederholen (wie MediathekView).

**GraphQL:** `GET https://api.zdf.de/graphql?operationName=<name>&variables=<json>&query=<query>` – eigene
Queries werden akzeptiert (keine Persisted Queries nötig). Felder-Validierung ist strikt
(`totalResultsCount` existiert z. B. **nicht** auf `SearchResults`).

**Suche (besser als MV):** `searchDocuments(query, mode:ALL_RESULTS_EXCLUDING_TOP_RESULTS, first:24, after)` mit
`results{item{__typename ...on Video{…}}}` liefert direkt `episodeInfo{seasonNumber episodeNumber}`,
`smartCollection{title}` (= Serienname), `teaser{description}`, `streamingOptions{ad dgs ut ov}`,
`availability{vod{visibleTo fsk}}`, `currentMedia{nodes{ptmdTemplate …on VodMedia{duration geoLocation}}}`.
→ Kein `content/documents/*.json`-Abruf nötig (die sind ~550 KB groß). Paginierung per `pageInfo.endCursor`.

**Serie/Staffel:** `smartCollectionByCanonical(canonical){…on ISeriesSmartCollection{seasons(first:100){nodes{number title countEpisodes}}}}`
liefert Staffeln **absteigend** (Index 0 = neueste). URL-Parameter `?staffel=N` = Staffel**nummer**
(nicht Index); Nummern können Lücken haben (Traumschiff: 37 Staffeln, Nummern bis 39).
Folgen: `seasons(first:1 offset:<index>){nodes{episodes(first:50 after:$after){nodes{…Video…} pageInfo{…}}}}`.

**Streams (PTMD, wie MV):** `https://api.zdf.de` + `ptmdTemplate` mit `{playerId}` → `android_native_5`.
`priorityList[].formitaeten[]` mit `mimeType` (`video/mp4`, `video/webm`, `application/x-mpegURL`),
`qualities[]{quality, highestVerticalResolution, audio.tracks[]{language, class(main|ad|…), uri}}`.
Qualitäten: `low/high/veryhigh/hd/fhd/uhd`; MP4 meist bis 720p (`hd`). `captions[]{language, uri}` (`.xml` EBU-TT und `.vtt`).

**Document (Fallback, Einzel-URL):** `api.zdf.de/content/documents/<canonical>.json` – enthält
`programmeItem[0].target.{episodeNumber, episodeTitle, season.seasonNumber}` und `mainVideoContent…ptmd-template`.
- **Übernahmen der ARD** (Canonical enthält `page-video-ard`): PTMD nennt keine Auflösung (`highestVerticalResolution` fehlt). `height_from_url`
  liest sie aus dem Dateinamen; geprüft am 29.12.2026 an 468 Versionen aus acht Suchen.
- **Anfragegrenze** (`api.zdf.de`, gemessen am 29.12.2026): gut 300 Anfragen in 10 s führen zu 429 ohne `Retry-After`, die Sperre dauert rund
  4 Minuten. 5 Anfragen je Sekunde gehen dauerhaft. `polite.rs` hält das ein (100 sofort, danach 5/s).
- **Filmseiten** sind Sammlungen vom Typ `MovieSmartCollection` ohne `seasons`, dafür mit genau einem `video`. Introspection ist abgeschaltet.

## ARD
**Suche (wie MV):** `GET https://api.ardmediathek.de/search-system/search/vods/ard?query=…&pageNumber=0&pageSize=20&sortingCriteria=SCORE_DESC&platform=MEDIA_THEK`
→ `pagination.totalElements`, `teasers[]{id, longTitle, mediumTitle, duration, broadcastedOn, availableTo, show{title,id(crid),availableSeasons,hasSeasons}, publicationService{name}}`.

**Item/Streams:** `GET https://api.ardmediathek.de/page-gateway/pages/ard/item/<id>` (~170 KB) →
`widgets[0]{title, synopsis, broadcastedOn, show{title}, publicationService{name}, mediaCollection.embedded}`;
`embedded.streams[]{kind(main|…), media[]{mimeType(video/mp4|application/vnd.apple.mpegurl), maxVResolutionPx, url, audios[]{kind, languageCode}}}`
mit Audio-Arten `standard`, `audio-description`, `speech-optimized` (Klare Sprache); MP4 bis 1080p.
`embedded.subtitles[]{sources[]{kind(ebutt|webvtt), url}}`, `embedded.meta{durationSeconds, seriesTitle, availableToDateTime}`.
⚠ MediathekView nimmt die **erste** Media-URL – das ist oft HLS **mit Audiodeskription**. Wir wählen gezielt.

**Serien:** Website-URL `/serie/<slug>/staffel-<N>/<showId>/<N>`; `showId` = Base64url(`crid://…`).
Staffel-Folgen: `GET https://api.ardmediathek.de/page-gateway/widgets/ard/asset/<showId>?pageNumber=0&pageSize=48&embedded=true&seasoned=true&seasonNumber=<N>&withAudiodescription=false`
(ohne Staffel: `seasoned=false&seasonNumber=` → alle Folgen der Sendung, inkl. AD-/DGS-Duplikaten mit Titelzusatz).
Grouping `pages/ard/grouping/<showId>?seasoned=true` liefert alle Staffel-Widgets, ist aber ~1,4 MB groß → vermeiden.
Teaser-Titel: `Folge 8 · Staffel 5 | Babylon Berlin (S05/E08)`.

## ARTE
**Suche (wie MV):** `GET https://api.arte.tv/api/emac/v4/de/web/zones/f75e7b54-a37b-4f8f-b01b-dbefa877c041/content?page=<n>&query=…`
→ `pagination{page,pages,totalCount}`, `data[]{programId, title, subtitle, kind{code(SHOW|TV_SERIES|BONUS|MANUAL_CLIP|…), isCollection}, url, duration, episodeInfo, genre{label}, availability{hasVideoStreams}}`.
Collections (`RC-xxxxxx`, `TV_SERIES`) erscheinen als eigene Treffer.

**Streams:** Player-Config `GET https://api.arte.tv/api/player/v2/config/de/<programId>` → `data.attributes{metadata{title,subtitle,description,duration.seconds,providerId}, rights{begin,end}, streams[]{url (HLS-Manifest), versions[0]{eStat.ml5 (VA-STA, VOA-…), label}, mainQuality{label: 720p}}}`.
⚠ **OPA v3** (`…/OPA/v3/streams/<id>/SHOW/de`, MP4-Fallback in MV) liefert **404** (Stand 2026-12) → ARTE derzeit **nur HLS** → ffmpeg nötig.

**Collections/Serien (wie MV):** Collection-HTML (`https://www.arte.tv/de/videos/RC-…/…`, ~900 KB) nach
`subCollectionId(=|\u003d)(RC-\d{6})` durchsuchen (ohne eigene ID), dann je Sub-Collection
`GET https://api-cdn.arte.tv/api/emac/v4/de/web/zones/8fbf35e4-324d-4d3e-a194-28f7d288789b/content?collectionId=<RC>&page=<n>&pageId=collection&subCollectionId=<RC-sub>&type=collection`
→ `data[]` mit `episodeInfo{season, episode, totalEpisodes}`. Kein JSON-Endpunkt für die Collection-Struktur gefunden
(`…/pages/COLLECTION/…` → 404). Rate-Limit: 429 mit `Retry-After` → Pause in `polite.rs`.

## 3sat
Ältere Document-API des ZDF auf eigenem Host; `dreisat.rs` nutzt Token-Verwaltung, Streams und Trefferaufbau aus `zdf.rs` (`Site`, `Api`).
**Token:** `apiToken: '…'` im HTML von `https://www.3sat.de/suche`, ohne Ablaufdatum; Header `Api-Auth: Bearer …`.
**Suche:** `GET https://api.3sat.de/search/documents?q=…&hasVideo=true&limit=24&page=<n>` → `totalResultsCount`, `next`,
`http://zdf.de/rels/search/results[]/http://zdf.de/rels/target` mit `contentType` (`episode`, `clip`, `brand`, `topic`), `teaserHeadline` (statt `title`),
`mainVideoContent`, `programmeItem`. `brand` wird als Reihe zum Öffnen angeboten.
**Reihen:** dieselbe Suche mit `q=*&paths=/zdf/<rubrik>/<reihe>&contentTypes=episode&sortBy=date&sortOrder=desc`. Der Pfad ist der der Website mit `/zdf` davor.
Geladen werden die 96 neuesten Folgen („Kulturzeit“ hat über 1500, jede braucht eine PTMD-Anfrage).
**Einzelvideo:** `…/content/documents/<id>.json`, `<id>` = Dateiname der Seiten-URL ohne `.html`.
**Streams:** PTMD mit Player `android_native_5` → MP4 bis 1080p mit Bildhöhe. ⚠ `ngplayer_2_4` liefert weder 720p/1080p als MP4 noch Bildhöhen.
**Folgennummern:** Magazine wie NANO nennen das Jahr als Staffel (`S2026E146`), viele Reihen gar keine. „Ausgewählte Staffeln laden“ gibt es hier nicht.

## Serienangaben in der Suche (28.12.2026)
- **ZDF:** `smartCollection` je Video nennt nur die Serie. Die Staffelliste holt die Suche mit `seriesSeasons` nach, für
  höchstens drei Serien und nur auf der ersten Seite.
- **ARD:** Teaser enthalten `show{id,title,availableSeasons,hasSeasons}`. `show.id` steht dort im Klartext (`crid://…`),
  in Seiten- und Widget-URLs base64url-kodiert ohne `=`.
- **Vollständigkeit:** Die ARD listet ZDF-Serien mit, teils mit Lücken (Traumschiff Staffel 2: ZDF 3 Folgen, ARD 2).

## Weitere Sender (Analyse vom 28.12.2026)
Stichprobe: Titel aus MediathekViewWeb (je Sender 20, bei funk und DW 25), gesucht über die Titelsuche. „App“ = unsere Suche mit ZDF, ARD
und ARTE; „ARD“ = nur die ARD-Suche. Verglichen wurde der Titelanfang, einzelne Fehlzuordnungen sind möglich.

| Sender | Gefunden | Eigene Schnittstelle | Einschätzung |
|---|---|---|---|
| KiKA | 19 von 20 (App) | HTTP 503 auf den beiden geprüften Adressen | nichts nötig |
| funk | 24 von 25 (ARD) | nicht geprüft | nichts nötig |
| phoenix | 16 von 20 (App) | JSON-Suche antwortet, liefert auch Artikel | zunächst nichts nötig |
| 3sat | 8 von 20 (App, vor dem Einbau) | eingebaut, siehe „3sat“ | erledigt |
| DW | 1 von 25 (ARD) | nicht gefunden (geprüfte Seite: 404) | nur über MediathekViewWeb/Filmliste |
| SRF | nicht geprüft | offen, ohne Anmeldung | machbar, eigener Provider |
| ORF | nicht geprüft | verlangt Anmeldung (401) | nur über MediathekViewWeb/Filmliste |

BR, WDR, NDR, SWR, MDR, hr, rbb, ARD alpha, tagesschau24 usw. stehen in der ARD-Mediathek und werden dort gefunden.

**SRF:** `GET https://il.srgssr.ch/integrationlayer/2.0/srf/searchResultMediaList?q=…&pageSize=…`, Streams über
`…/2.0/mediaComposition/byUrn/<urn>.json` → `chapterList[].resourceList[]` (MP4 und HLS, geprüftes Beispiel ohne DRM und Token).
Manche Inhalte dürften nur in der Schweiz abrufbar sein; Sperren werden nicht umgangen.

**MediathekViewWeb:** `POST https://mediathekviewweb.de/api/query` (JSON als `text/plain`) deckt alle genannten Sender ab, liefert aber höchstens
drei Qualitäten und keine Staffelangaben. Eine offizielle Erlaubnis für fremde Programme wurde nicht gefunden → vor Einbau beim Projekt fragen.

**Reihenfolge:** 1. MediathekViewWeb nach Rückfrage (DW, ORF), 2. SRF bei Bedarf.

## Jugendschutz und Ländersperren (geprüft 29.12.2026, tagsüber)
| Sender | Kennung | Verhalten bei Sperre |
|---|---|---|
| ARD | `widgets[0].blockedByFsk`, `maturityContentRating`, `geoblocked` | keine Streams in der Antwort |
| ZDF | `availability.fskBlocked`, `vod.fsk` | Streams trotzdem genannt und abrufbar; die App lädt sie dennoch nicht |
| 3sat | nur `fsk` | keine eigene Meldung, daher nach Uhrzeit |
| ARTE | `restriction.geoblocking.restrictedArea`; `ageRating` in der Suche, in 68 geprüften Treffern überall leer | Altersgrenze ungeprüft |

Freigabezeiten: ab 16 von 22 bis 6 Uhr, ab 18 von 23 bis 6 Uhr (Letzteres angenommen).

## DW und SRF (geprüft 29.12.2026)
Vorlage für Adressen und Felder: MServer (GPL-3.0), das Programm hinter den MediathekView-Filmlisten.

**DW** (`https://api.dw.com/api`)
- `list/mediacenter/1?pageIndex=N`: 54 Seiten zu 30, rund 1600 Einträge des letzten Jahres. Weitere Parameter ergeben 404, eine Suche gibt
  es nicht. Deshalb lädt `dw.rs` die Liste (3 h gültig) und sucht lokal. Der Name der Sendereihe steht nur in den Details.
- `detail/video/<id>`: MP4 bis 1080p und HLS, bei gelöschten 404. `video-<id>` in der Adresse genügt, der Titel davor ist beliebig.
- **Drosselung (29.12.2026 gemessen):** Rund 70 bis 150 Abrufe in kurzer Zeit führen zu 403 für alle Adressen, mehrere Minuten lang;
  weitere Versuche scheinen das zu verlängern. Daher 120 ms Abstand, höchstens 3 gleichzeitig, Einzelheiten 3 Stunden merken und nach
  einer Sperre 5 Minuten gar nicht fragen (`ProviderError::Busy`). Namen der Sendereihen ergeben sich erst aus geladenen Treffern.
- `srf/searchResultMediaList?q=…&pageSize=20&mediaType=video` (weiter mit `next`), `mediaComposition/byUrn/<urn>.json`,
  `srf/mediaList/video/latest/byShow/<id>`.
- `blockReason`: `GEOBLOCK` (nur Schweiz, keine Streams), `AGERATING12`/`AGERATING18` (nur nachts; nicht live gesehen, aus der Beschreibung).
- Kennung im Dateinamen (an vier Playlists von 2012 bis 2026 geprüft): q10 = 180, q20 = 270, q30 = 360, q40 = 540, q50 = 720, q60 = 1080.
- Bei „Der Bestatter“ antwortet das genannte MP4 mit 403, HLS geht. Dann weicht die Warteschlange auf HLS aus (`use_alternative`).
- Audiodeskription und Gebärdensprache sind eigene Einträge („… mit Audiodeskription“).

**ORF** verlangt Zugangsdaten und wird deshalb nicht direkt unterstützt, sondern nur über yt-dlp.
