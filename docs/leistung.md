# Leistung von Download und Umcodierung (28.12.2026)

Gemessen auf einem Mac mit Apple M4 Pro (virtuelle Maschine, 6 Kerne) mit dem mitgelieferten ffmpeg 9.1. Kurze Ausschnitte
eines Spielfilms, je Fall eine Messung; Downloads zweimal. Die Werte zeigen Größenordnungen, keine exakten Grenzen.

## Ergebnis
- **CPU:** AV1 lastet alle Kerne aus (100 %). Mehr Threads bringen nichts. ffmpeg läuft mit niedriger Priorität
  (`nice 10`, Windows „niedriger als normal“), andere Programme gehen also vor.
- **Zwei AV1-Umcodierungen gleichzeitig** sind zusammen schneller als nacheinander, vor allem bei kleinen Auflösungen.
- **GPU:** Zwei H.265-Umcodierungen gleichzeitig bringen nichts. Eine auf der GPU neben einer auf der CPU kostet fast nichts.
- **Download:** Mehrere Verbindungen je Datei und parallele HLS-Segmente bringen nichts.
- Download und Umcodierung laufen schon nebeneinander, mehrere Downloads ebenso (Standard 3).

## Umcodieren
| Fall | Film | Dauer | CPU-Auslastung |
|---|---:|---:|---:|
| AV1 360p | 60 s | 9,2 s | 100 % |
| AV1 540p | 60 s | 12,7 s | 100 % |
| AV1 1080p | 20 s | 10,9 s | 100 % |
| 2 × AV1 360p gleichzeitig | 2 × 60 s | 11,5 s (nacheinander 18,4 s) | 100 % |
| 2 × AV1 540p gleichzeitig | 2 × 60 s | 19,7 s (nacheinander 25,5 s) | 100 % |
| H.265 540p (GPU) | 90 s | 7,5 s | 83 % |
| 2 × H.265 540p gleichzeitig | 2 × 90 s | 15,7 s (nacheinander 15,0 s) | 85 % |
| AV1 540p und H.265 540p gleichzeitig | 60 s und 90 s | 12,9 s (nacheinander 20,2 s) | 100 % |

„Nacheinander“ ist aus den Einzelwerten gerechnet.

## Laden
| Fall | Durchsatz |
|---|---:|
| ARD-MP4, 1 Verbindung | 45,3 / 44,2 MB/s |
| ARD-MP4, 4 Verbindungen | 40,1 / 38,0 MB/s |
| ARTE-HLS 1080p mit ffmpeg | 52,0 / 61,3 MB/s |
| ARTE-HLS, 8 Segmente gleichzeitig (eigenes Testprogramm) | 45,2 MB/s |

## Umgesetzt in 0.5.0: parallele Umcodierung
Standardmäßig an, abschaltbar unter Einstellungen → Umcodieren (`QueueConfig.parallel_convert`). Regeln (`ConvertSlots` in `queue.rs`):
- **CPU:** zwei Dateien bis 576p gleichzeitig, wenn der Rechner mindestens 6 Kerne hat; größere oder unbekannte Auflösungen einzeln.
- **GPU:** höchstens eine Datei, zusätzlich zur CPU.
- Die Reihenfolge der Liste bleibt: Wartet eine Datei auf die CPU, überholt sie keine spätere CPU-Datei.

Gemessen über die echte Warteschlange (Ausschnitte von je 30 s, drei Durchgänge, `convert::tests::queue_speed`):

| Fall | nacheinander | parallel | Ersparnis |
|---|---:|---:|---:|
| 2 × AV1 360p | 10,0 / 10,2 / 7,6 s | 8,3 / 7,8 / 6,8 s | 17 / 24 / 11 % |
| 2 × AV1 540p | 16,2 / 14,3 / 12,8 s | 13,5 / 11,6 / 10,7 s | 17 / 19 / 16 % |

**Bei freiem Host bleibt davon wenig.** Diese Werte und die erste Tabelle entstanden, während auf dem Host der virtuellen Maschine eine andere
Codierung lief. Danach wiederholt (Ausschnitte von je 45 s, direkt mit ffmpeg, drei Durchgänge):

| Fall | nacheinander | parallel | Ersparnis |
|---|---:|---:|---:|
| 2 × AV1 360p | 8,0 / 8,2 / 8,5 s | 8,2 / 7,6 / 7,8 s | −3 / 7 / 8 % |
| 2 × AV1 540p | 15,0 / 13,9 / 13,8 s | 13,8 / 13,6 / 13,3 s | 8 / 3 / 3 % |

Größer dürfte der Vorteil auf Rechnern mit mehr Kernen sein; gemessen ist das nicht.

AV1 neben H.265 ließ sich über die Warteschlange nicht messen: Der virtuellen Maschine fehlte der Hardware-Encoder (Fehler −12908). Dafür gilt
bisher nur der Direktvergleich oben. Dass beide Aufträge nebeneinander starten, sichert ein Test ab (`gpu_and_cpu_convert_side_by_side`).

## Nicht empfohlen
**Schon während des Ladens umcodieren:** Das Laden ist viel kürzer als das Umcodieren, der Gewinn also klein. Dafür würden Fortsetzen,
Prüfung gegen das Original und Rückfall deutlich aufwendiger.
