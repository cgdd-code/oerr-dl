# AV1, H.265, Opus und HE-AAC: Wie viel Platz spart das Umcodieren?

Messung vom 28.12.2026. Frage: Um wie viel schrumpfen heruntergeladene MP4-Dateien in 360p und 540p bei ähnlicher Qualität,
wenn ein optionaler Zusatzschritt sie umcodiert?

## Zusammenfassung

- **540p, Film und Serie: lohnt sich.** Der ganze Tatort schrumpfte von 682 auf 334 MB (−51 %), bei geringem Qualitätsverlust.
- **360p: lohnt sich kaum.** Das ganze Traumschiff schrumpfte von 303 auf 211 MB (−30 %), wurde dabei aber sichtbar weicher. Bei
  höherer Qualität (CRF 28) blieben nur −9 %, und die kamen allein vom Ton.
- **Sport und Naturdoku: beim Bild meist kein Gewinn.** Die Sender komprimieren sie schon so stark, dass AV1 bei ähnlicher Qualität
  oft größere Dateien erzeugt.
- **Ton: Opus mit 64 kbit/s ist die beste Wahl.** Er braucht weniger als die Hälfte des Platzes bei geringem Verlust. Das spart
  30 bis 35 MB pro Stunde.
- **Besser als 360p umzucodieren:** 540p laden und nach AV1 umcodieren. Bei Tatort und Traumschiff ist das Ergebnis etwa so groß
  wie die gelieferte 360p-Datei, sieht aber deutlich besser aus.
- **H.265 10-Bit über VideoToolbox (Mac): schneller, aber klar schlechter als AV1.** Mit 80 % der Originalbitrate schrumpfen ganze
  Sendungen um 22 bis 27 %, das Bild verliert dabei 3 bis 10 Punkte. AV1 schafft beim Tatort −54 % bei
  gleicher mittlerer Qualität.
- **Eingebaut in 0.4.0:** AV1 (CRF 32, Preset 6, höchstens 90 % der Originalbitrate) oder H.265 (80 % der Originalbitrate), Ton immer Opus 64.
  Die umcodierte Datei wird immer übernommen.

## Was wurde wie getestet?

### Material
Vier Sendungen mit verschiedenem Bildcharakter: Traumschiff (ZDF, altes und körniges Material), Tatort (dunkel), eine
Naturdoku (feine Details) und Sport (viel Bewegung). Alle Dateien sind H.264. Der Ton ist überall Stereo-AAC mit 125 bis
128 kbit/s, unabhängig von der Auflösung.

| Sendung | Auflösung | Bilder/s | Video kbit/s | Länge |
|---|---|---|---|---|
| Traumschiff | 480×270 | 25 | 294 | 60 min |
| Traumschiff | 640×360 | 25 | 536 | 60 min |
| Traumschiff | 960×540 | 25 | 1200 | 60 min |
| Traumschiff | 1280×720 | 50 | 2577 | 60 min |
| Tatort | 640×360 | 50 | 475 | 88 min |
| Tatort | 960×540 | 50 | 895 | 88 min |
| Tatort | 1280×720 | 50 | 1538 | 88 min |
| Tatort | 1920×1080 | 50 | 2847 | 88 min |
| Naturdoku | 640×360 | 50 | 709 | 43 min |
| Naturdoku | 960×540 | 50 | 1028 | 43 min |
| Naturdoku | 1280×720 | 50 | 1915 | 43 min |
| Naturdoku | 1920×1080 | 50 | 3102 | 43 min |
| Sport | 640×360 | 50 | 1055 | 76 min |
| Sport | 960×540 | 50 | 1399 | 76 min |
| Sport | 1280×720 | 50 | 2727 | 76 min |
| Sport | 1920×1080 | 50 | 4441 | 76 min |

Aus jeder Sendung stammen drei Ausschnitte zu je 20 Sekunden (bei 20, 50 und 80 % der Laufzeit), jeweils in 360p, 540p und der
höchsten Auflösung (ZDF 720p, ARD 1080p).

### Bildqualität
Maß ist **VMAF** (Modell v0.6.1, Skala 0 bis 100), das den Seheindruck schätzt. Alle Bilder wurden dafür auf 1080p
hochgerechnet, wie beim Ansehen im Vollbild. Ausgewertet wurde jedes fünfte Bild, bei ganzen Sendungen jedes hundertste.

Zwei Blickwinkel:
- **VMAF zu geliefert:** Wie nah ist die neue Datei an der heruntergeladenen?
- **Abstand zur gelieferten Datei:** Beide Dateien werden mit der höchsten Auflösung verglichen. −2 heißt: Die neue Datei liegt
  2 Punkte unter der gelieferten. Positive Werte heißen besser als geliefert.

### Testreihen
- **A:** gelieferte Datei → AV1 (SVT-AV1 4.3.0, Preset 6, 10 Bit). Das ist der Zusatzschritt, um den es geht.
- **B:** gelieferte Datei → x264 (Preset „slow“). Zeigt, ob der Gewinn von AV1 kommt oder vom bloßen Neucodieren.
- **C:** höchste Auflösung → AV1 in 360p oder 540p. Erfordert einen größeren Download.
- **Ton:** Opus 1.6.1 sowie AAC-LC und HE-AAC mit dem Encoder von macOS, zwölf Ausschnitte zu je 60 Sekunden.
- **Gegenprobe:** ganze Sendungen, Bild und Ton zusammen.

CRF ist die Qualitätsstufe des Encoders: höher heißt kleiner und schlechter. CRF-Werte von AV1 und x264 sind nicht vergleichbar.

### Prüfung des Verfahrens
- Eine Datei gegen sich selbst ergab 97,5 statt 100. Bei ruhigem Bild ist das die Obergrenze.
- Die Ausschnitte sind bildgenau ausgerichtet: Bei Traumschiff, Sport und Naturdoku fiel der Wert schon bei einem oder zwei Bildern Versatz deutlich,
  beim ruhigen Tatort kaum.
- Ein Naturdoku-Ausschnitt hat schon geliefert einen sehr niedrigen Wert. Die Kontrolle per Augenschein zeigte
  deckungsgleiche Bilder; die Szene mit glitzerndem Wasser ist einfach schwer zu komprimieren.
- Zwei Anläufe waren fehlerhaft und wurden korrigiert: Zuerst fehlte dem Test-ffmpeg ein AV1-Decoder, später liefen kurz zwei
  Messreihen gleichzeitig. Dadurch fehlt CRF 14 bei einem Teil der Ausschnitte; diese Stufe steht nur dort in den Tabellen, wo
  alle drei Ausschnitte vorliegen.

## Ergebnisse Bild

Alle Tabellen enthalten Mittelwerte über die drei Ausschnitte je Sendung, sofern nicht anders angegeben. „Bildgröße“ ist die Änderung
des reinen Bildstroms ohne Ton.

### Ausgangslage: gelieferte Dateien gegen die höchste Auflösung
| Ausschnitt | 360p kbit/s | 360p VMAF | 540p kbit/s | 540p VMAF |
|---|---|---|---|---|
| Traumschiff 1 | 495 | 67,8 | 1140 | 81,5 |
| Traumschiff 2 | 493 | 71,9 | 1050 | 80,2 |
| Traumschiff 3 | 607 | 72,9 | 1328 | 80,3 |
| Tatort 1 | 843 | 73,2 | 1497 | 82,7 |
| Tatort 2 | 429 | 75,7 | 855 | 84,3 |
| Tatort 3 | 393 | 79,8 | 755 | 86,2 |
| Naturdoku 1 | 295 | 76,5 | 536 | 85,9 |
| Naturdoku 2 | 242 | 82,2 | 435 | 89,8 |
| Naturdoku 3 | 881 | 46,9 | 1165 | 53,8 |
| Sport 1 | 1111 | 56,7 | 1462 | 72,9 |
| Sport 2 | 1155 | 54,2 | 1451 | 69,5 |
| Sport 3 | 1049 | 57,5 | 1371 | 73,5 |

### A: Gelieferte Datei nach AV1, 360p
| Sendung | CRF | geliefert kbit/s | neu kbit/s | Bildgröße | VMAF zu geliefert | schwächste 5 % | Abstand zur gelieferten Datei |
|---|---|---|---|---|---|---|---|
| Traumschiff | 14 | 532 | 1281 | +141 % | 94,4 | 91,4 | −0,6 |
| Traumschiff | 20 | 532 | 763 | +43 % | 91,0 | 86,7 | −1,3 |
| Traumschiff | 26 | 532 | 502 | −6 % | 87,6 | 82,9 | −2,4 |
| Traumschiff | 32 | 532 | 321 | −40 % | 83,2 | 77,7 | −4,1 |
| Traumschiff | 38 | 532 | 212 | −60 % | 78,7 | 72,4 | −6,5 |
| Tatort | 14 | 555 | 1012 | +82 % | 92,8 | 90,6 | −0,5 |
| Tatort | 20 | 555 | 636 | +15 % | 90,6 | 87,4 | −1,1 |
| Tatort | 26 | 555 | 443 | −20 % | 88,4 | 84,0 | −1,9 |
| Tatort | 32 | 555 | 302 | −46 % | 85,4 | 79,6 | −3,3 |
| Tatort | 38 | 555 | 211 | −62 % | 81,9 | 74,4 | −5,6 |
| Naturdoku | 20 | 473 | 861 | +82 % | 90,4 | 86,6 | −1,2 |
| Naturdoku | 26 | 473 | 621 | +31 % | 88,1 | 83,4 | −2,0 |
| Naturdoku | 32 | 473 | 428 | −9 % | 84,9 | 78,7 | −3,2 |
| Naturdoku | 38 | 473 | 292 | −38 % | 80,7 | 72,7 | −5,1 |
| Sport | 20 | 1105 | 2984 | +170 % | 95,9 | 91,5 | −0,4 |
| Sport | 26 | 1105 | 2036 | +84 % | 93,7 | 88,5 | −0,7 |
| Sport | 32 | 1105 | 1326 | +20 % | 90,3 | 84,4 | −1,5 |
| Sport | 38 | 1105 | 874 | −21 % | 85,9 | 79,3 | −2,8 |

### A: Gelieferte Datei nach AV1, 540p
| Sendung | CRF | geliefert kbit/s | neu kbit/s | Bildgröße | VMAF zu geliefert | schwächste 5 % | Abstand zur gelieferten Datei |
|---|---|---|---|---|---|---|---|
| Traumschiff | 14 | 1173 | 2806 | +139 % | 96,0 | 93,5 | −0,3 |
| Traumschiff | 20 | 1173 | 1603 | +37 % | 93,4 | 89,5 | −0,7 |
| Traumschiff | 26 | 1173 | 985 | −16 % | 90,4 | 85,6 | −1,4 |
| Traumschiff | 32 | 1173 | 571 | −51 % | 86,5 | 81,1 | −2,7 |
| Traumschiff | 38 | 1173 | 352 | −70 % | 82,6 | 76,9 | −4,6 |
| Tatort | 20 | 1036 | 1140 | +10 % | 92,5 | 90,0 | −0,5 |
| Tatort | 26 | 1036 | 774 | −25 % | 90,9 | 87,7 | −1,0 |
| Tatort | 32 | 1036 | 512 | −51 % | 88,8 | 84,6 | −1,9 |
| Tatort | 38 | 1036 | 349 | −66 % | 86,0 | 80,6 | −3,6 |
| Naturdoku | 20 | 712 | 1531 | +115 % | 92,5 | 89,6 | −0,8 |
| Naturdoku | 26 | 712 | 1104 | +55 % | 90,9 | 87,2 | −1,3 |
| Naturdoku | 32 | 712 | 756 | +6 % | 88,6 | 83,6 | −2,3 |
| Naturdoku | 38 | 712 | 514 | −28 % | 85,5 | 79,1 | −3,5 |
| Sport | 20 | 1428 | 5314 | +272 % | 97,7 | 94,5 | −0,1 |
| Sport | 26 | 1428 | 3648 | +155 % | 96,6 | 92,8 | −0,3 |
| Sport | 32 | 1428 | 2387 | +67 % | 94,5 | 90,1 | −0,7 |
| Sport | 38 | 1428 | 1576 | +10 % | 91,7 | 86,7 | −1,5 |

### B: Gelieferte Datei nach x264, 360p
| Sendung | CRF | geliefert kbit/s | neu kbit/s | Bildgröße | VMAF zu geliefert | schwächste 5 % | Abstand zur gelieferten Datei |
|---|---|---|---|---|---|---|---|
| Traumschiff | 18 | 532 | 833 | +57 % | 91,1 | 86,8 | −1,9 |
| Traumschiff | 20 | 532 | 637 | +20 % | 88,2 | 83,1 | −2,9 |
| Traumschiff | 23 | 532 | 421 | −21 % | 83,0 | 77,3 | −5,1 |
| Tatort | 18 | 555 | 698 | +26 % | 89,4 | 85,2 | −2,9 |
| Tatort | 20 | 555 | 566 | +2 % | 86,9 | 81,5 | −4,2 |
| Tatort | 23 | 555 | 403 | −27 % | 81,3 | 74,2 | −7,7 |
| Naturdoku | 18 | 473 | 736 | +56 % | 89,3 | 85,7 | −1,9 |
| Naturdoku | 20 | 473 | 608 | +29 % | 86,9 | 82,2 | −2,8 |
| Naturdoku | 23 | 473 | 458 | −3 % | 82,1 | 75,2 | −5,0 |
| Sport | 18 | 1105 | 1814 | +64 % | 93,5 | 88,0 | −1,8 |
| Sport | 20 | 1105 | 1469 | +33 % | 91,0 | 84,7 | −2,7 |
| Sport | 23 | 1105 | 1063 | −4 % | 85,5 | 79,1 | −4,7 |

### B: Gelieferte Datei nach x264, 540p
| Sendung | CRF | geliefert kbit/s | neu kbit/s | Bildgröße | VMAF zu geliefert | schwächste 5 % | Abstand zur gelieferten Datei |
|---|---|---|---|---|---|---|---|
| Traumschiff | 18 | 1173 | 2026 | +73 % | 93,9 | 90,5 | −1,1 |
| Traumschiff | 20 | 1173 | 1534 | +31 % | 91,6 | 87,3 | −1,8 |
| Traumschiff | 23 | 1173 | 952 | −19 % | 87,2 | 81,9 | −3,4 |
| Tatort | 18 | 1036 | 1419 | +37 % | 91,5 | 88,9 | −1,7 |
| Tatort | 20 | 1036 | 1119 | +8 % | 89,7 | 86,3 | −2,6 |
| Tatort | 23 | 1036 | 771 | −26 % | 85,8 | 81,3 | −5,0 |
| Naturdoku | 18 | 712 | 1194 | +68 % | 92,0 | 89,1 | −1,3 |
| Naturdoku | 20 | 712 | 988 | +39 % | 90,5 | 86,9 | −1,9 |
| Naturdoku | 23 | 712 | 749 | +5 % | 87,0 | 81,9 | −3,7 |
| Sport | 18 | 1428 | 2965 | +108 % | 96,3 | 92,7 | −1,2 |
| Sport | 20 | 1428 | 2403 | +68 % | 94,9 | 90,6 | −1,7 |
| Sport | 23 | 1428 | 1773 | +24 % | 91,7 | 86,4 | −3,1 |

### C: Höchste Auflösung nach AV1, 360p
| Sendung | CRF | geliefert kbit/s | neu kbit/s | Bildgröße | Abstand zur gelieferten Datei |
|---|---|---|---|---|---|
| Traumschiff | 22 | 532 | 755 | +42 % | +10,3 |
| Traumschiff | 28 | 532 | 435 | −18 % | +6,5 |
| Traumschiff | 34 | 532 | 274 | −48 % | +2,8 |
| Traumschiff | 40 | 532 | 184 | −65 % | −1,1 |
| Tatort | 22 | 555 | 515 | −7 % | +6,3 |
| Tatort | 28 | 555 | 363 | −35 % | +4,3 |
| Tatort | 34 | 555 | 256 | −54 % | +1,6 |
| Tatort | 40 | 555 | 183 | −67 % | −1,9 |
| Naturdoku | 22 | 473 | 828 | +75 % | +10,7 |
| Naturdoku | 28 | 473 | 584 | +23 % | +8,4 |
| Naturdoku | 34 | 473 | 404 | −15 % | +5,4 |
| Naturdoku | 40 | 473 | 269 | −43 % | +1,4 |
| Sport | 22 | 1105 | 2789 | +152 % | +20,0 |
| Sport | 28 | 1105 | 1816 | +64 % | +17,6 |
| Sport | 34 | 1105 | 1185 | +7 % | +14,4 |
| Sport | 40 | 1105 | 791 | −28 % | +10,8 |

### C: Höchste Auflösung nach AV1, 540p
| Sendung | CRF | geliefert kbit/s | neu kbit/s | Bildgröße | Abstand zur gelieferten Datei |
|---|---|---|---|---|---|
| Traumschiff | 22 | 1173 | 1643 | +40 % | +9,9 |
| Traumschiff | 28 | 1173 | 883 | −25 % | +6,0 |
| Traumschiff | 34 | 1173 | 481 | −59 % | +1,9 |
| Traumschiff | 40 | 1173 | 296 | −75 % | −1,7 |
| Tatort | 22 | 1036 | 895 | −14 % | +5,8 |
| Tatort | 28 | 1036 | 616 | −41 % | +4,2 |
| Tatort | 34 | 1036 | 423 | −59 % | +2,2 |
| Tatort | 40 | 1036 | 296 | −71 % | −0,5 |
| Naturdoku | 22 | 712 | 1532 | +115 % | +10,9 |
| Naturdoku | 28 | 712 | 1086 | +53 % | +9,2 |
| Naturdoku | 34 | 712 | 743 | +4 % | +6,8 |
| Naturdoku | 40 | 712 | 496 | −30 % | +3,4 |
| Sport | 22 | 1428 | 5144 | +260 % | +19,4 |
| Sport | 28 | 1428 | 3339 | +134 % | +17,7 |
| Sport | 34 | 1428 | 2153 | +51 % | +15,4 |
| Sport | 40 | 1428 | 1415 | −1 % | +12,4 |

### Einfluss des Presets
Mittelwert über den mittleren Ausschnitt aller vier Sendungen. Niedrigeres Preset heißt gründlicher und langsamer.

| Auflösung | CRF | Preset | kbit/s | Abstand zur gelieferten Datei |
|---|---|---|---|---|
| 360p | 26 | 4 | 723 | −1,5 |
| 360p | 26 | 6 | 749 | −1,6 |
| 360p | 26 | 8 | 798 | −1,8 |
| 360p | 32 | 4 | 487 | −2,4 |
| 360p | 32 | 6 | 496 | −2,7 |
| 360p | 32 | 8 | 544 | −2,8 |
| 540p | 26 | 4 | 1295 | −0,7 |
| 540p | 26 | 6 | 1357 | −0,9 |
| 540p | 26 | 8 | 1482 | −1,2 |
| 540p | 32 | 4 | 855 | −1,3 |
| 540p | 32 | 6 | 876 | −1,7 |
| 540p | 32 | 8 | 989 | −2,0 |

### Standbilder
Verglichen wurden drei Standbilder (gelieferte Datei gegen AV1 mit CRF 32, vergrößert):
- **Traumschiff 360p:** sichtbar weicher. Filmkorn und feine Struktur in Gesicht und Vorhang gehen verloren.
- **Naturdoku 360p:** Sand und Steine etwas glatter.
- **Tatort 540p:** Unterschiede nur in sehr dunklen Bereichen.

## Ergebnisse Ton

Maß ist **Zimtohrli** (Google), umgerechnet auf eine Skala von 1 bis 5 (5 = kein hörbarer Unterschied). Die Umrechnung ist laut
Projekt nur eine grobe Näherung. Verglichen wird mit dem gelieferten AAC-Ton, nicht mit dem Studio-Original. Die Werte taugen
für die Reihenfolge der Varianten, nicht als Hörtest. Angehört wurde nichts.

| Variante | gemessen kbit/s | Wert im Mittel | schlechtester | Traumschiff | Tatort | Naturdoku | Sport |
|---|---|---|---|---|---|---|---|
| AAC-LC 96 | 96,1 | 4,88 | 4,80 | 4,96 | 4,88 | 4,83 | 4,86 |
| AAC-LC 64 | 64,1 | 4,30 | 3,95 | 4,58 | 4,26 | 4,09 | 4,27 |
| HE-AAC 64 | 64,2 | 4,62 | 4,49 | 4,76 | 4,62 | 4,55 | 4,54 |
| HE-AAC 48 | 48,1 | 4,38 | 4,23 | 4,57 | 4,36 | 4,30 | 4,28 |
| HE-AAC v2 32 | 32,1 | 3,84 | 3,53 | 4,30 | 3,69 | 3,60 | 3,75 |
| Opus 96 | 89,3 | 4,87 | 4,81 | 4,89 | 4,89 | 4,84 | 4,87 |
| Opus 64 | 60,8 | 4,71 | 4,61 | 4,76 | 4,74 | 4,64 | 4,69 |
| Opus 48 | 47,1 | 4,48 | 4,26 | 4,64 | 4,57 | 4,38 | 4,31 |
| Opus 40 | 39,5 | 4,33 | 4,12 | 4,52 | 4,42 | 4,22 | 4,17 |
| Opus 32 | 31,7 | 4,12 | 3,91 | 4,29 | 4,24 | 4,03 | 3,92 |
| Kontrolle: dumpfer Ton (3,5 kHz) | – | 3,16 | 2,82 | 3,33 | 3,00 | 3,30 | 3,03 |

- HE-AAC lief nach dem Decodieren mit ffmpeg um 3.074 bis 3.346 Abtastwerte (64 bis 70 ms) nach. Für die Messung wurde das ausgeglichen; in der App
  müsste es behandelt werden, sonst verschiebt sich der Ton gegen das Bild. Opus hatte praktisch keinen Versatz.
- Apples Medienframework konnte Opus 48, HE-AAC 48 und HE-AAC v2 32 in MP4 sowie eine AV1-Testdatei auf diesem Mac decodieren.

## Gegenprobe mit ganzen Sendungen

**Hinweis:** Die VMAF-Werte in diesem Abschnitt wurden über die Bildnummer verglichen. Dieses Verfahren hat sich später bei einer anderen Sendung als
unzuverlässig erwiesen. Maßgeblich sind die neu gemessenen Werte in der [Gegenprobe der zweiten Messreihe](#gegenprobe-mit-ganzen-sendungen-1).

Bild mit AV1 (Preset 6), Ton mit Opus (Ziel 64 kbit/s). Bildanzahl und Länge stimmten bei den Läufen mit CRF 28 (360p) und CRF 32
(540p) mit dem Original überein; beim Zusatzlauf mit CRF 32 (360p) wurde das nicht eigens geprüft.

| Sendung | CRF | Datei vorher | Datei nachher | Änderung | Bild vorher | Bild nachher | VMAF zu geliefert | schwächste 5 % | Rechenzeit Bild |
|---|---|---|---|---|---|---|---|---|---|
| Traumschiff 360p (60 min) | 28 | 303 MB | 275 MB | −9 % | 243 MB | 250 MB | 86,7 | 79,5 | 4,1 min |
| Traumschiff 360p (60 min) | 32 | 303 MB | 211 MB | −30 % | 243 MB | 186 MB | 83,1 | 74,9 | 3,9 min |
| Tatort 540p (88 min) | 32 | 682 MB | 334 MB | −51 % | 595 MB | 290 MB | 87,4 | 82,0 | 13,8 min |

| Tonspur der ganzen Sendung | Opus, Ziel 48 kbit/s | Opus, Ziel 64 kbit/s | Rechenzeit (64) |
|---|---|---|---|
| Traumschiff | 21,2 MB | 24,6 MB | 18 s |
| Tatort | 32,9 MB | 41,7 MB | 26 s |

Beim Tatort trifft die ganze Sendung das Ergebnis der Ausschnitte genau (Bild −51 %). Beim Traumschiff waren die Ausschnitte zu
günstig: −40 % dort, −24 % in der ganzen Sendung.

## Interpretation

### Das ursprüngliche Ziel war zu streng
Geplant war „visuell ähnlich“ als VMAF von mindestens 95 zur gelieferten Datei (schwächste 5 %: mindestens 90). Im Mittel je Sendung erreichten das
nur Sport und (in 540p mit CRF 14) Traumschiff, jeweils mit viel größeren Dateien. **Nach diesem Maßstab spart AV1 nichts.** Der Grund dürfte sein, dass VMAF auch den
Verlust von Korn und Artefakten der gelieferten Datei bestraft. Deshalb stützt sich die Bewertung auf das zweite geplante Kriterium:
höchstens etwa 2 Punkte schlechter als die gelieferte Datei, gemessen an der hohen Auflösung. Das ist eine Lockerung gegenüber
dem Plan und bedeutet „ähnlich“, nicht „ununterscheidbar“.

### Bild
- **540p:** Bei CRF 32 halbiert sich der Bildstrom von Tatort (−1,9 Punkte) und Traumschiff (−2,7 Punkte, also knapp über der Grenze).
- **360p:** Bei CRF 26 bleibt die Qualität etwa im Rahmen, aber es wird fast nichts gespart. Bei CRF 32 sinkt die Größe, der Abstand
  steigt jedoch auf 3 bis 4 Punkte.
- **Sport und Naturdoku** wachsen bei CRF 32 in 540p sogar. Eine feste Einstellung für alles ist daher falsch; die App müsste je Datei
  vergleichen und notfalls das Original behalten.
- **Der Gewinn kommt von AV1.** x264 liefert bei ähnlicher Größe durchweg schlechtere Werte.
- **Preset 6** ist ein guter Mittelweg: Preset 4 bringt wenig, Preset 8 macht die Dateien größer.

### Warum 540p nach AV1 besser ist als 360p
Die gemessenen Bitraten liegen nah beieinander. Beim Tatort braucht 540p in AV1 (CRF 32) 512 kbit/s, die gelieferte 360p-Datei
555 kbit/s. Beim Traumschiff sind es 571 gegen 532 kbit/s. Gemessen an der hohen Auflösung liegt die 540p-Fassung dabei rund
6 bis 7 Punkte vorn. Bei der Naturdoku (CRF 38) ist der Vorteil kleiner, und bei Sport ist die 540p-Fassung deutlich größer.
Reihe C bestätigt die Richtung: Je besser die Quelle, desto besser das Ergebnis bei gleicher Größe.

### Ton
- **Opus 64** liegt vor HE-AAC 64 und nahe an der gelieferten Fassung. **Opus 48** ist vertretbar, wenn jedes MB zählt.
- **HE-AAC 48** liegt knapp hinter Opus 48. Sein Vorteil wäre die breitere Unterstützung älterer Geräte, sein Nachteil der
  Zeitversatz. **32 kbit/s** ist bei beiden zu wenig.
- Gemessen an der ganzen Datei bringt der Ton bei 360p rund 12 %, bei 540p rund 6 %. Er geht schnell und lohnt sich auch dort,
  wo AV1 beim Bild nichts bringt.

### Abspielbarkeit
Allgemeinwissen, nicht gemessen: AV1 braucht in Apples eigenen Programmen meist einen Chip mit AV1-Unterstützung (ab M3 bzw. A17 Pro). VLC spielt
es auch ohne. Ältere Fernseher können AV1 oft nicht. Umcodieren ist deshalb nicht voreingestellt.

## H.265 10-Bit über VideoToolbox (Mac)

Zweite Messreihe, ebenfalls vom 28.12.2026. Frage: Welche Einstellung braucht der Hardware-Encoder von Apple, und wie gut ist er im Vergleich zu AV1?

### Was wurde wie getestet?
Dieselben zwölf Ausschnitte, dieselbe Auflösungsumrechnung und dasselbe VMAF-Modell wie bei AV1. Die Werte sind also direkt vergleichbar. Encoder:
`hevc_videotoolbox` aus ffmpeg 9.1, Profil Main 10, Software-Ersatz abgeschaltet, Schlüsselbild alle 250 Bilder.

- **A:** gelieferte Datei → H.265 mit fester Qualitätsstufe (`-q:v`, höher heißt größer und besser)
- **R:** gelieferte Datei → H.265 mit einer Zielbitrate in Prozent des Originals (`-b:v`)
- **C:** höchste Auflösung → H.265 in 360p oder 540p
- **Obergrenze:** AV1 und H.265 mit einer Bitratengrenze von 90 % des Originals (`-maxrate`). VMAF wurde hier an jedem zehnten Bild gemessen.
- **Zusatzoptionen:** ohne B-Bilder und mit `spatial_aq`
- **Gegenprobe:** ganze Sendungen mit dem ffmpeg und den Einstellungen der App, einschließlich Opus-Ton

### A: Feste Qualitätsstufe, 360p
| Sendung | Stufe | geliefert kbit/s | neu kbit/s | Bildgröße | VMAF zu geliefert | schwächste 5 % | Abstand zur gelieferten Datei |
|---|---|---|---|---|---|---|---|
| Traumschiff | 25 | 532 | 75 | −86 % | 40,7 | 33,9 | −37,1 |
| Traumschiff | 35 | 532 | 113 | −79 % | 54,3 | 48,2 | −25,5 |
| Traumschiff | 45 | 532 | 201 | −62 % | 69,8 | 64,1 | −13,4 |
| Traumschiff | 55 | 532 | 439 | −17 % | 85,1 | 80,8 | −4,0 |
| Traumschiff | 60 | 532 | 573 | +8 % | 88,7 | 85,0 | −2,4 |
| Traumschiff | 65 | 532 | 854 | +61 % | 93,3 | 90,1 | −0,7 |
| Tatort | 25 | 555 | 81 | −85 % | 34,7 | 21,6 | −47,0 |
| Tatort | 35 | 555 | 111 | −80 % | 49,0 | 37,2 | −34,2 |
| Tatort | 45 | 555 | 179 | −68 % | 65,1 | 56,1 | −20,1 |
| Tatort | 55 | 555 | 352 | −37 % | 80,5 | 75,4 | −7,8 |
| Tatort | 60 | 555 | 449 | −19 % | 84,3 | 80,3 | −5,3 |
| Tatort | 65 | 555 | 664 | +20 % | 89,3 | 86,5 | −2,2 |
| Naturdoku | 25 | 473 | 81 | −83 % | 26,8 | 12,6 | −48,0 |
| Naturdoku | 35 | 473 | 132 | −72 % | 40,1 | 25,0 | −37,4 |
| Naturdoku | 45 | 473 | 239 | −49 % | 56,2 | 41,4 | −24,9 |
| Naturdoku | 55 | 473 | 466 | −1 % | 74,7 | 66,1 | −11,4 |
| Naturdoku | 60 | 473 | 575 | +22 % | 79,3 | 72,3 | −8,3 |
| Naturdoku | 65 | 473 | 787 | +66 % | 85,7 | 80,7 | −4,3 |
| Sport | 25 | 1105 | 266 | −76 % | 42,2 | 31,9 | −30,8 |
| Sport | 35 | 1105 | 422 | −62 % | 56,1 | 46,9 | −21,3 |
| Sport | 45 | 1105 | 825 | −25 % | 73,2 | 65,4 | −10,9 |
| Sport | 55 | 1105 | 1845 | +67 % | 88,8 | 82,9 | −3,5 |
| Sport | 60 | 1105 | 2362 | +114 % | 92,0 | 86,8 | −2,3 |
| Sport | 65 | 1105 | 3411 | +209 % | 95,6 | 91,7 | −0,9 |

### A: Feste Qualitätsstufe, 540p
| Sendung | Stufe | geliefert kbit/s | neu kbit/s | Bildgröße | VMAF zu geliefert | schwächste 5 % | Abstand zur gelieferten Datei |
|---|---|---|---|---|---|---|---|
| Traumschiff | 25 | 1173 | 121 | −90 % | 50,5 | 44,0 | −32,5 |
| Traumschiff | 35 | 1173 | 185 | −84 % | 63,8 | 58,5 | −20,3 |
| Traumschiff | 45 | 1173 | 346 | −71 % | 77,2 | 73,2 | −9,2 |
| Traumschiff | 55 | 1173 | 927 | −21 % | 89,3 | 85,8 | −2,4 |
| Traumschiff | 60 | 1173 | 1278 | +9 % | 92,0 | 89,0 | −1,5 |
| Traumschiff | 65 | 1173 | 1970 | +68 % | 95,2 | 92,6 | −0,5 |
| Tatort | 25 | 1036 | 128 | −88 % | 46,2 | 33,8 | −40,4 |
| Tatort | 35 | 1036 | 177 | −83 % | 60,1 | 49,8 | −27,4 |
| Tatort | 45 | 1036 | 285 | −72 % | 74,6 | 67,6 | −14,2 |
| Tatort | 55 | 1036 | 559 | −46 % | 86,5 | 82,9 | −4,5 |
| Tatort | 60 | 1036 | 714 | −31 % | 89,1 | 86,0 | −2,8 |
| Tatort | 65 | 1036 | 1056 | +2 % | 92,5 | 90,5 | −0,9 |
| Naturdoku | 25 | 712 | 141 | −80 % | 38,7 | 23,6 | −41,9 |
| Naturdoku | 35 | 712 | 228 | −68 % | 51,3 | 34,4 | −31,1 |
| Naturdoku | 45 | 712 | 406 | −43 % | 66,7 | 54,7 | −19,0 |
| Naturdoku | 55 | 712 | 790 | +11 % | 81,7 | 74,9 | −8,1 |
| Naturdoku | 60 | 712 | 979 | +37 % | 85,1 | 79,7 | −6,0 |
| Naturdoku | 65 | 712 | 1355 | +90 % | 89,6 | 85,9 | −3,0 |
| Sport | 25 | 1428 | 452 | −68 % | 54,9 | 44,7 | −27,1 |
| Sport | 35 | 1428 | 721 | −50 % | 68,7 | 60,4 | −16,5 |
| Sport | 45 | 1428 | 1394 | −2 % | 83,2 | 76,2 | −7,2 |
| Sport | 55 | 1428 | 3056 | +114 % | 93,8 | 89,0 | −2,0 |
| Sport | 60 | 1428 | 3912 | +174 % | 95,6 | 91,5 | −1,3 |
| Sport | 65 | 1428 | 5683 | +298 % | 97,5 | 94,5 | −0,5 |

### R: Zielbitrate im Verhältnis zum Original, 360p
| Sendung | Zielbitrate | geliefert kbit/s | neu kbit/s | Bildgröße | VMAF zu geliefert | schwächste 5 % | Abstand zur gelieferten Datei |
|---|---|---|---|---|---|---|---|
| Traumschiff | 60 % | 532 | 326 | −39 % | 75,7 | 65,2 | −9,7 |
| Traumschiff | 80 % | 532 | 431 | −19 % | 80,7 | 70,7 | −6,8 |
| Tatort | 60 % | 555 | 344 | −38 % | 78,9 | 61,1 | −9,0 |
| Tatort | 80 % | 555 | 450 | −19 % | 83,3 | 68,2 | −5,9 |
| Naturdoku | 60 % | 473 | 284 | −40 % | 72,0 | 49,7 | −9,8 |
| Naturdoku | 80 % | 473 | 365 | −23 % | 76,4 | 54,9 | −7,1 |
| Sport | 60 % | 1105 | 684 | −38 % | 68,3 | 54,1 | −13,4 |
| Sport | 80 % | 1105 | 903 | −18 % | 74,4 | 60,2 | −9,9 |

### R: Zielbitrate im Verhältnis zum Original, 540p
| Sendung | Zielbitrate | geliefert kbit/s | neu kbit/s | Bildgröße | VMAF zu geliefert | schwächste 5 % | Abstand zur gelieferten Datei |
|---|---|---|---|---|---|---|---|
| Traumschiff | 60 % | 1173 | 716 | −39 % | 82,8 | 72,7 | −6,3 |
| Traumschiff | 80 % | 1173 | 949 | −19 % | 86,4 | 77,6 | −4,3 |
| Tatort | 60 % | 1036 | 631 | −39 % | 86,5 | 73,4 | −4,6 |
| Tatort | 80 % | 1036 | 820 | −21 % | 89,1 | 78,6 | −3,0 |
| Naturdoku | 60 % | 712 | 419 | −41 % | 75,7 | 53,4 | −8,4 |
| Naturdoku | 80 % | 712 | 539 | −24 % | 79,3 | 58,5 | −6,3 |
| Sport | 60 % | 1428 | 890 | −38 % | 73,5 | 60,1 | −12,7 |
| Sport | 80 % | 1428 | 1175 | −18 % | 78,7 | 65,7 | −9,4 |

### C: Höchste Auflösung nach H.265, 360p
| Sendung | Stufe | geliefert kbit/s | neu kbit/s | Bildgröße | Abstand zur gelieferten Datei |
|---|---|---|---|---|---|
| Traumschiff | 35 | 532 | 116 | −78 % | −23,0 |
| Traumschiff | 45 | 532 | 211 | −60 % | −8,8 |
| Traumschiff | 55 | 532 | 534 | +0 % | +5,2 |
| Tatort | 35 | 555 | 112 | −80 % | −33,2 |
| Tatort | 45 | 555 | 181 | −67 % | −18,2 |
| Tatort | 55 | 555 | 357 | −36 % | −3,4 |
| Naturdoku | 35 | 473 | 137 | −71 % | −36,0 |
| Naturdoku | 45 | 473 | 263 | −44 % | −21,3 |
| Naturdoku | 55 | 473 | 545 | +15 % | −3,8 |
| Sport | 35 | 1105 | 471 | −57 % | −13,9 |
| Sport | 45 | 1105 | 946 | −14 % | +0,6 |
| Sport | 55 | 1105 | 2225 | +101 % | +14,0 |

### C: Höchste Auflösung nach H.265, 540p
| Sendung | Stufe | geliefert kbit/s | neu kbit/s | Bildgröße | Abstand zur gelieferten Datei |
|---|---|---|---|---|---|
| Traumschiff | 35 | 1173 | 187 | −84 % | −18,7 |
| Traumschiff | 45 | 1173 | 361 | −69 % | −5,7 |
| Traumschiff | 55 | 1173 | 1124 | −4 % | +6,1 |
| Tatort | 35 | 1036 | 178 | −83 % | −26,3 |
| Tatort | 45 | 1036 | 287 | −72 % | −12,2 |
| Tatort | 55 | 1036 | 569 | −45 % | −0,5 |
| Naturdoku | 35 | 712 | 249 | −65 % | −29,8 |
| Naturdoku | 45 | 712 | 470 | −34 % | −13,8 |
| Naturdoku | 55 | 712 | 940 | +32 % | +0,6 |
| Sport | 35 | 1428 | 784 | −45 % | −8,8 |
| Sport | 45 | 1428 | 1555 | +9 % | +5,0 |
| Sport | 55 | 1428 | 3622 | +154 % | +15,6 |

### Zusatzoptionen
Mittelwert über den mittleren Ausschnitt aller Sendungen in 360p und 540p. Die Ergebnisse sind gleich; die Optionen hatten hier keine Wirkung.

| Einstellung (Stufe 45) | kbit/s | Abstand zur gelieferten Datei |
|---|---|---|
| Standard | 397 | −16,2 |
| ohne B-Bilder (`-bf 0`) | 397 | −16,2 |
| `-spatial_aq 1` | 397 | −16,2 |

### Obergrenze für die Bitrate: schwierige Ausschnitte
Angegeben sind kbit/s und in Klammern der Abstand zur gelieferten Datei. AV1 lief mit CRF 32.

| Ausschnitt | geliefert kbit/s | AV1 ohne Grenze | AV1 mit Grenze | H.265 Stufe 55 ohne Grenze | H.265 Stufe 55 mit Grenze |
|---|---|---|---|---|---|
| Sport 1, 540p | 1462 | 2492 (−0,7) | 1479 (−1,9) | 3218 (−2,1) | 881 (−12,1) |
| Sport 2, 540p | 1451 | 2601 (−0,4) | 1523 (−2,3) | 3249 (−1,8) | 875 (−13,8) |
| Sport 3, 540p | 1371 | 2070 (−0,5) | 1313 (−1,8) | 2710 (−2,1) | 821 (−12,2) |
| Sport 1, 360p | 1111 | 1348 (−1,4) | 1047 (−2,1) | 1909 (−3,4) | 670 (−12,7) |
| Sport 2, 360p | 1155 | 1470 (−1,1) | 1091 (−2,0) | 1974 (−3,3) | 697 (−13,3) |
| Sport 3, 360p | 1049 | 1162 (−1,3) | 902 (−2,2) | 1662 (−3,8) | 626 (−12,7) |
| Naturdoku 1, 540p | 536 | 256 (−1,7) | 241 (−1,9) | 161 (−10,9) | 200 (−13,4) |
| Naturdoku 2, 540p | 435 | 152 (−3,1) | 151 (−3,2) | 134 (−8,8) | 171 (−11,2) |
| Naturdoku 3, 540p | 1165 | 1863 (−1,8) | 1074 (−5,3) | 2084 (−4,4) | 704 (−15,1) |

### Obergrenze für die Bitrate: übrige Ausschnitte mit AV1
| Ausschnitt | geliefert kbit/s | AV1 mit Grenze kbit/s | Bildgröße | Abstand zur gelieferten Datei |
|---|---|---|---|---|
| Traumschiff 1, 360p | 495 | 443 | −11 % | −4,5 |
| Traumschiff 2, 360p | 493 | 241 | −51 % | −3,6 |
| Traumschiff 3, 360p | 607 | 234 | −61 % | −3,5 |
| Traumschiff 1, 540p | 1140 | 828 | −27 % | −2,8 |
| Traumschiff 2, 540p | 1050 | 439 | −58 % | −2,0 |
| Traumschiff 3, 540p | 1328 | 435 | −67 % | −2,0 |
| Tatort 1, 360p | 843 | 532 | −37 % | −4,9 |
| Tatort 2, 360p | 429 | 179 | −58 % | −2,1 |
| Tatort 3, 360p | 393 | 169 | −57 % | −3,7 |
| Tatort 1, 540p | 1497 | 908 | −39 % | −2,9 |
| Tatort 2, 540p | 855 | 311 | −64 % | −0,7 |
| Tatort 3, 540p | 755 | 289 | −62 % | −2,3 |
| Naturdoku 1, 360p | 295 | 143 | −52 % | −2,5 |
| Naturdoku 2, 360p | 242 | 90 | −63 % | −3,8 |
| Naturdoku 3, 360p | 881 | 733 | −17 % | −5,7 |

### Gegenprobe mit ganzen Sendungen
Codiert mit dem ffmpeg und den Einstellungen der App, einschließlich Opus-Ton mit 64 kbit/s. VMAF wurde in 40 gleichmäßig verteilten Fenstern
zu je 2 Sekunden gemessen, dort an jedem fünften Bild. Bildanzahl und Länge stimmten bei allen sechs Läufen mit dem
Original überein.

| Sendung | Verfahren | Datei vorher | Datei nachher | Änderung | Bild vorher | Bild nachher | VMAF zu geliefert | schwächste 5 % | Rechenzeit |
|---|---|---|---|---|---|---|---|---|---|
| Traumschiff 360p (60 min) | AV1 | 303 MB | 189 MB | −38 % | 243 MB | 163 MB | 80,9 | 69,1 | 4,2 min |
| Traumschiff 360p (60 min) | H.265 | 303 MB | 222 MB | −27 % | 243 MB | 196 MB | 76,7 | 53,4 | 1,5 min |
| Tatort 540p (88 min) | AV1 | 682 MB | 315 MB | −54 % | 595 MB | 271 MB | 88,0 | 81,6 | 14,4 min |
| Tatort 540p (88 min) | H.265 | 682 MB | 526 MB | −23 % | 595 MB | 482 MB | 88,3 | 70,5 | 7,1 min |
| Sport 540p (76 min) | AV1 | 883 MB | 850 MB | −4 % | 806 MB | 811 MB | 87,0 | 72,6 | 17,4 min |
| Sport 540p (76 min) | H.265 | 883 MB | 691 MB | −22 % | 806 MB | 652 MB | 75,6 | 59,2 | 6,2 min |

**Verworfene Messungen:** Zwei frühere Auswertungen ganzer Sendungen waren fehlerhaft und stehen deshalb nicht in der Tabelle. Beim Vergleich über
die Bildnummer kam Sport auf 33,5 (schwächste 5 %: 0,0), obwohl Bildzahl, Zeitstempel und fünf Stichproben genau übereinstimmten. Mit nur einem Bild
alle zwei Sekunden kam er auf 95,5, weil dabei der Bewegungsanteil von VMAF verfälscht wird und vermutlich vor allem Schlüsselbilder getroffen werden.

### Standbilder
Verglichen wurden Traumschiff 360p und Sport 540p mit 80 % der Originalbitrate. Beide sind etwas weicher als das Original, ohne auffällige Blöcke.
Standbilder zeigen allerdings nicht, wie unruhig ein Bild in Bewegung wirkt.

### Interpretation
- **Feste Qualitätsstufen passen nicht.** Dieselbe Stufe 55 macht den Tatort in 540p um 46 % kleiner und den Sport um 114 % größer, während die
  Naturdoku 8 Punkte verliert und trotzdem wächst.
- **Die Zielbitrate ist berechenbar.** Mit 80 % wird das Bild überall um 18 bis 24 % kleiner. Der Verlust liegt bei 3 bis 7 Punkten, bei Sport bei
  9 bis 10. Das ist mehr als die 2 Punkte, die für „ähnlich“ angesetzt waren. H.265 ist hier die schnelle, nicht die gute Wahl.
- **Gegen AV1:** Beim ganzen Tatort liefern beide im Mittel dieselbe Qualität (88), AV1 aber mit gut der Hälfte der Bilddaten und stabileren
  schwachen Szenen (81,6 gegen 70,5). Beim Traumschiff ist AV1 kleiner und besser.
- **Tempo:** H.265 war rund 2- bis 3-mal so schnell wie AV1. Das ist weniger Vorsprung als erwartet; auf einem Mac ohne Virtualisierung kann er
  anders ausfallen.
- **Die Obergrenze hilft bei AV1.** Sport bleibt damit etwa so groß wie das Original (−14 bis +5 %) statt bis zu 79 % zu wachsen, bei rund 2 Punkten
  Verlust. Die Grenze wird nicht exakt eingehalten. Eine Naturdoku-Szene (glitzerndes Wasser) verliert 5 bis 6 Punkte.
- **Bei H.265 hilft sie nicht:** VideoToolbox unterschreitet die Grenze weit (−40 %) und verliert dabei 11 bis 15 Punkte.
- **Sport lohnt sich mit keinem Verfahren:** AV1 spart 4 % bei 17 Minuten Rechenzeit, H.265 spart 22 % bei sichtbarem Verlust.

### „Platzsparer extrem“ (ab 0.4.2 mit 360p)
H.265 mit höchstens 640×360 (Seitenverhältnis bleibt, nie vergrößert) und Opus mit 42 kbit/s. Diese Einstellung wurde **nicht** eigens gemessen;
sie folgt aus den Tabellen oben und einer Rechenregel:

- **Bitrate:** Bitrate des Originals × (neue Pixelzahl / alte Pixelzahl)^0,75, davon 40 %, begrenzt auf 120 bis 450 kbit/s. Aus dem Tatort in
  1080p (2847 kbit/s) werden so 219 kbit/s. Zusammen mit dem Ton sind das rechnerisch rund 115 MB pro Stunde.
- **Warum 360p:** Bei rund 200 kbit/s liegen 360p und 540p in Reihe C gleichauf, bezogen auf die höchste Auflösung: Traumschiff 62,1 (360p,
  211 kbit/s) gegen 62,0 (540p, 187 kbit/s), Tatort 58,0 (181 kbit/s) gegen 58,1 (178 kbit/s). Mit mehr Bitrate ist 540p besser.
- **Höhere Auflösung als Quelle:** Bei gleicher Stufe (35 und 45) lag Reihe C bei Traumschiff, Tatort und Naturdoku 1 bis 5 Punkte über Reihe A,
  bei 0 bis 10 % mehr Bitrate. Beim Sport waren es 7 bis 12 Punkte bei 12 bis 15 % mehr Bitrate. UHD wurde nicht getestet.

## Grenzen
- Vier Sendungen sind eine Stichprobe. Zwischen den Sendungen schwankt das Ergebnis stark.
- VMAF ist auf große Auflösungen ausgelegt und bei 360p nur ein Anhaltspunkt. Es kann Artefakte und Filmkorn der gelieferten Datei als
  Qualität werten.
- Reihe C ist bevorteilt: Ihr Vergleichsmaßstab ist dieselbe Datei, aus der sie erzeugt wurde.
- Die Rechenzeiten stammen aus einer virtuellen Maschine (Apple M4 Pro, 6 Kerne) und sind Richtwerte.
- Nicht getestet: Abspielen auf Fernsehern, Streaming-Boxen, Handys oder in der QuickTime-Oberfläche.

## Platzsparer extrem in AV1 (29.12.2026, für 0.9.0)
Unter Windows gibt es kein H.265 über VideoToolbox. Der Platzsparer nutzt dort AV1, auf der Grafikkarte mit derselben Zielbitrate wie auf dem Mac (40 % der auf
360p umgerechneten Originalbitrate, 120 bis 450 kbit/s), auf dem Prozessor mit fester Qualitätsstufe und dieser Bitrate als Obergrenze.

Gemessen wurden zwölf Ausschnitte zu je 25 Sekunden aus zwölf Sendungen von ARD, ZDF und 3sat (540p, 680 bis 1310 kbit/s), verkleinert auf 360p, SVT-AV1 Preset 6. Nur Bild:

| CRF | Mittel kbit/s | kleinster | größter |
|---|---|---|---|
| Obergrenze | 241 | 207 | 264 |
| 36 | 210 | 126 | 297 |
| **40** | **192** | **108** | **279** |
| 44 | 166 | 94 | 256 |
| 48 | 141 | 80 | 223 |

Gewählt ist CRF 40: im Mittel 20 % unter der Obergrenze. Höhere Stufen sparen immer weniger, weil der Ton (42 kbit/s)
einen wachsenden Teil der Datei ausmacht. Die Obergrenze wird in kurzen Ausschnitten um bis zu 13 % überschritten. Die Bildqualität wurde hier nicht gemessen; laut Reihe A
kostet CRF 38 bei 360p etwa 3 bis 6 Punkte VMAF. AV1 auf der Grafikkarte ist weiterhin ungemessen.
