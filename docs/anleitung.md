# Willkommen

Mit oerr-dl suchst du Sendungen in den Mediatheken öffentlich-rechtlicher Sender und speicherst sie als Videodatei auf deinem Rechner. Danach kannst du sie ohne Internet ansehen, so oft und so lange du möchtest.

Diese Anleitung setzt kein technisches Wissen voraus. Fachbegriffe werden beim ersten Vorkommen erklärt. Blau geschriebene Wörter kannst du anklicken: Sie führen zur passenden Stelle oder ins [Wörterbuch](#wörterbuch).

**Wo fange ich an?**

- Du möchtest sofort loslegen: [In fünf Schritten zum ersten Download](#in-fünf-schritten-zum-ersten-download)
- Du möchtest eine ganze Serie laden: [Ganze Staffeln laden](#ganze-staffeln-laden)
- Der Rechner soll nachts laden: [Über Nacht laden](#über-nacht-laden)
- Die Dateien sind dir zu groß: [Platz sparen durch Umcodieren](#platz-sparen-durch-umcodieren)
- Etwas klappt nicht: [Wenn etwas nicht klappt](#wenn-etwas-nicht-klappt)

> Du öffnest diese Anleitung jederzeit mit der Taste F1 oder dem Knopf ![Fragezeichen](symbole/help.svg) oben rechts. An manchen Stellen der App steht ein kleines „?“. Es öffnet gleich das passende Kapitel.

### Was das Programm kann

- Es durchsucht **ZDF, ARD, ARTE, 3sat, Deutsche Welle (DW) und SRF** auf einmal.
- Es lädt einzelne Sendungen, ganze Staffeln oder alles, was du markierst.
- Es gibt den Dateien ordentliche Namen und legt sie in passende Ordner.
- Es lädt nach einer Unterbrechung weiter und versucht es nach Fehlern von selbst noch einmal.
- Es kann Serien im Blick behalten und neue Folgen melden oder gleich laden.

### Was das Programm nicht kann

- Es umgeht **keine Sperren**. Was der Sender nur in bestimmten Ländern oder erst abends freigibt, gibt es auch hier nur unter diesen Bedingungen.
- Es lädt keine kopiergeschützten Filme und nichts von Bezahldiensten wie Netflix.
- Es kann nichts zurückholen, was der Sender schon aus der Mediathek genommen hat.

> Die Sendungen sind urheberrechtlich geschützt. Speichere sie nur für dich privat und stelle sie nicht ins Internet.

## Installieren und erster Start

### Auf dem Mac

Du brauchst einen Mac mit Apple-Chip (M1 oder neuer).

1. Öffne die geladene Datei, die auf `.dmg` endet.
2. Ziehe das Symbol von oerr-dl in den Ordner **Programme**.
3. Starte oerr-dl aus dem Ordner „Programme“.

Beim ersten Start meldet der Mac wahrscheinlich, dass er die App nicht überprüfen kann. Das liegt daran, dass das Programm nicht bei Apple angemeldet ist. So erlaubst du es einmalig:

1. Schließe die Meldung. Wähle dabei **nicht** „In den Papierkorb legen“.
2. Öffne die **Systemeinstellungen** und dort **Datenschutz & Sicherheit**.
3. Scrolle nach unten zum Hinweis auf oerr-dl und klicke auf **Dennoch öffnen**.

### Unter Windows

1. Öffne die geladene Datei, die auf `setup.exe` endet.
2. Erscheint ein blaues Fenster „Der Computer wurde durch Windows geschützt“, klicke auf **Weitere Informationen** und dann auf **Trotzdem ausführen**. Windows zeigt das bei Programmen, die es noch nicht kennt.
3. Folge den Schritten des Installationsprogramms. Die vorgeschlagenen Angaben kannst du übernehmen.

Das Programm wird nur für dein eigenes Benutzerkonto eingerichtet. Du brauchst dafür keine Administratorrechte.

> Bestätige solche Warnungen nur, wenn du die Datei von der Projektseite des Programms hast.

### Das Fenster im Überblick

- **Oben:** das Suchfeld, die Sender und die Knöpfe für Merkliste ![Stern](symbole/star.svg), Verlauf ![Uhr](symbole/history.svg), Einstellungen ![Regler](symbole/settings.svg) und diese Anleitung ![Fragezeichen](symbole/help.svg).
- **Links:** die Filter. Damit grenzt du die gefundenen Sendungen ein. Sie erscheinen nach der ersten Suche.
- **Mitte:** die gefundenen Sendungen, kurz „Treffer“.
- **Unten:** die [Downloadliste](#die-downloadliste) mit allem, was geladen wird.

Die Trennlinien zwischen den Bereichen kannst du mit der Maus verschieben.

## In fünf Schritten zum ersten Download

[Download](#download) bedeutet: Eine Datei wird aus dem Internet auf deinen Rechner kopiert.

1. **Suchen:** Tippe oben einen Titel ein, zum Beispiel `Tatort`, und klicke auf **Suchen**.
2. **Aussuchen:** Suche in der Liste die passende Sendung. Bleibst du mit der Maus kurz auf einer Zeile, erscheint eine Beschreibung.
3. **Hinzufügen:** Klicke am Ende der Zeile auf ![Pfeil nach unten](symbole/download.svg). Die Sendung steht jetzt unten in der Downloadliste.
4. **Starten:** Klicke unten auf ![Dreieck](symbole/play.svg) **Starten**. Ein Balken zeigt, wie weit der Download ist.
5. **Ansehen:** Steht dort **Fertig**, klicke auf ![Ordner](symbole/folder.svg). Der Ordner mit der Datei öffnet sich, und du startest das Video mit einem Doppelklick.

### Wo liegen meine Dateien?

Ohne eigene Wahl liegen sie im Ordner **oerr-dl**. Er befindet sich auf dem Mac im Ordner „Filme“, unter Windows im Ordner „Videos“. Einen anderen Ort wählst du in den Einstellungen ![Regler](symbole/settings.svg) unter „Download-Ordner“.

### Das Video öffnet sich nicht?

Installiere das kostenlose Programm **VLC** ([videolan.org](https://www.videolan.org/vlc/)). Es spielt alle Dateien ab, die oerr-dl erzeugt.

## Sendungen finden

### Nach Titel suchen

Tippe ein oder mehrere Wörter ins Suchfeld und klicke auf **Suchen**. Die Knöpfe daneben bestimmen, welche Sender durchsucht werden. Blau markierte sind eingeschaltet.

Die Sender antworten verschieden schnell. Treffer erscheinen deshalb nach und nach. Unter **Weitere Treffer laden** holst du mehr, falls es noch welche gibt.

Über den Treffern stehen oft Vorschläge unter **Serien & Sammlungen**. Ein Klick darauf öffnet die Serie.

### Eine Adresse einfügen

Hast du die Sendung schon im Internetbrowser gefunden, also in Safari, Edge, Chrome oder Firefox? Dann geht es noch einfacher:

1. Klicke im Browser in die Adresszeile und kopiere die Adresse. Das geht mit ⌘C auf dem Mac und mit Strg+C unter Windows.
2. Füge sie in oerr-dl ins Suchfeld ein, mit ⌘V oder Strg+V.
3. Klicke auf **Adresse öffnen**.

Bei der Seite einer Serie zeigt das Programm deren Folgen, bei der Seite eines Films nur diesen.

### Treffer eingrenzen

Links stehen die [Filter](#filter). Ein Filter blendet aus, was nicht passt. Es wird nichts gelöscht: Klickst du auf **zurücksetzen**, ist alles wieder da.

| Filter | Wofür er gut ist |
|---|---|
| In Treffern filtern | Nur Titel mit diesem Wort zeigen. Ein Minus davor schließt aus: `-hörfassung` |
| Sender, Serie / Thema | Nur bestimmte Sender oder Serien zeigen |
| Staffel, Folge | Zum Beispiel nur Staffel 2, Folge 1 bis 6 |
| Zeitraum | Nur Sendungen, die in dieser Zeit ausgestrahlt wurden |
| Dauer | Zum Beispiel mindestens 60 Minuten, um kurze Ausschnitte auszublenden |
| Qualität | Nur Sendungen in einer bestimmten [Auflösung](#auflösung) |
| Fassungen | Nur Sendungen mit [Audiodeskription](#audiodeskription), [Gebärdensprache](#gebärdensprache) und so weiter |
| Weitere | Unter anderem Trailer zeigen oder schon Geladenes ausblenden |

### Mehrere Sendungen auswählen

- Setze Häkchen vor die gewünschten Zeilen.
- Mit **Alle auswählen** markierst du die ganze Liste.
- Für einen Bereich klickst du auf die erste Zeile, hältst die Umschalttaste gedrückt und klickst auf die letzte.

Klicke danach oben rechts auf **Zur Downloadliste**. Es öffnet sich ein Fenster, in dem du die [Version](#welche-version-soll-ich-nehmen) auswählst.

### Ganze Staffeln laden

Eine Suche liefert oft nur einen Teil der Folgen. So bekommst du alle:

1. Suche nach der Serie.
2. Wähle links unter **Serie / Thema** die Serie und unter **Staffel** die gewünschten Staffeln.
3. Klicke über den Treffern auf **Ausgewählte Staffeln laden**. Das Programm holt jetzt die vollständige Liste der Folgen, aber noch keine Videos.
4. Klicke auf **Alle auswählen** und dann auf **Zur Downloadliste**.

Lässt sich der Knopf nicht anklicken, halte die Maus darüber. Dann steht dort der Grund.

> Mit dem Umschalter **Liste / Serien** ordnest du die Treffer nach Serie und Staffel. So setzt du mit einem Häkchen eine ganze Staffel.

### Was die Kennzeichen bedeuten

| Kennzeichen | Bedeutung |
|---|---|
| S02E05 | Staffel 2, Folge 5. Das S steht für „Season“, englisch für Staffel, das E für „Episode“ |
| geladen | Diese Sendung hast du schon heruntergeladen |
| verschoben/entfernt | Du hast sie geladen, aber die Datei liegt nicht mehr am alten Platz |
| UT | Es gibt Untertitel |
| HLS | Diese Sendung gibt es nur in Stücken, siehe [MP4 oder HLS](#mp4-oder-hls) |
| FSK 16, gesperrt bis … | Wegen des [Jugendschutzes](#jugendschutz) erst abends erhältlich |
| Ländersperre | In dem Land, in dem du gerade bist, nicht erhältlich |

## Welche Version soll ich nehmen?

Die meisten Sendungen gibt es in mehreren Versionen. Sie unterscheiden sich in der Bildschärfe und manchmal im Ton.

> **Kurze Antwort:** Nimm die oberste Version. Wenn dir die Datei zu groß ist, nimm eine mit „SD“.

Der Knopf ![Pfeil nach unten](symbole/download.svg) an einer Zeile wählt selbst: die beste Version, die zu deinen Filtern und Einstellungen passt. Möchtest du selbst entscheiden, markiere die Sendung und klicke auf **Zur Downloadliste**. Hast du mehrere markiert, siehst du zuerst die Versionen, die es für alle gibt. Unter **Version pro Datei wählen** entscheidest du für jede Sendung einzeln.

### Bildschärfe

Ein Bild besteht aus vielen kleinen Punkten. Je mehr Punkte, desto schärfer das Bild und desto größer die Datei. Die Zahl mit dem „p“ nennt die Zahl der Punkte von oben nach unten.

| Name in der App | Übliche Werte | Gut geeignet für |
|---|---|---|
| niedrig | 270p, 360p | Smartphone, sehr wenig Platz |
| SD | 540p, 576p | Tablet, kleiner Laptop |
| HD | 720p | Laptop, kleinerer Fernseher |
| Full HD | 1080p | großer Fernseher |
| UHD | 2160p | großer 4K-Fernseher, selten vorhanden |

Als grobe Orientierung: Ein Film von 90 Minuten braucht in SD ungefähr 700 MB und in Full HD 2 bis 3 GB. Was [MB und GB](#mb-und-gb) bedeutet, steht im Wörterbuch.

### Fassungen

| Fassung | Was anders ist |
|---|---|
| Normalfassung | So, wie die Sendung im Fernsehen lief |
| Audiodeskription | Eine Stimme beschreibt zusätzlich, was zu sehen ist, für blinde und sehbehinderte Menschen |
| Gebärdensprache | Im Bild übersetzt jemand in Gebärdensprache |
| Originalfassung | In der ursprünglichen Sprache, also nicht synchronisiert |
| Klare Sprache | Stimmen sind lauter, Musik und Geräusche leiser |

### MP4 oder HLS

Beides sind Wege, wie der Sender das Video anbietet.

- **MP4:** Das Video ist eine einzige Datei. Das lädt schnell und zuverlässig.
- **HLS:** Das Video kommt in vielen kleinen Stücken, die das Programm zusammensetzt. Das dauert länger. ARTE bietet nur HLS an.

Du musst dich darum nicht kümmern: Das Programm zeigt HLS nur, wenn es kein MP4 gibt. Manchmal gibt es HLS in höherer Auflösung. Möchtest du es immer sehen, stelle in den Einstellungen „HLS-Versionen anzeigen“ auf „immer“.

### Unterordner

Im selben Fenster legst du fest, ob das Programm Ordner anlegt. Bei Serien sieht das so aus: `Das Traumschiff/Staffel 01/`. Andere Sendungen kommen in einen Ordner mit dem Namen der Sendereihe. Die Zeile **Beispiel** zeigt, wo die Datei landen wird.

## Die Downloadliste

Unten im Fenster steht alles, was geladen wird, wartet oder fertig ist. Hinzufügen allein genügt nicht: Geladen wird erst, wenn du auf ![Dreieck](symbole/play.svg) **Starten** klickst. Läuft die Liste schon, kommen neue Einträge von selbst an die Reihe.

### Was die Knöpfe tun

| Knopf | Wirkung |
|---|---|
| ![Dreieck](symbole/play.svg) Starten | Beginnt mit dem Laden |
| ![Zwei Striche](symbole/pause.svg) Alle pausieren | Hält alles an. Schon Geladenes bleibt erhalten |
| ![Kreispfeil](symbole/retry.svg) Fehler erneut | Versucht alle fehlgeschlagenen Einträge noch einmal |
| Fertige entfernen | Räumt die Liste auf. Die Videos bleiben auf deinem Rechner |
| ![Ordner](symbole/folder.svg) an einer Zeile | Zeigt die fertige Datei in ihrem Ordner |
| ![Kreuz](symbole/close.svg) an einer Zeile | Bricht diesen Download ab |
| ![Papierkorb](symbole/trash.svg) an einer Zeile | Nimmt den Eintrag aus der Liste. Fertige Videos bleiben erhalten, angefangene werden gelöscht |

Die Reihenfolge änderst du, indem du eine Zeile mit der Maus an eine andere Stelle ziehst. Ein Rechtsklick auf eine Zeile zeigt weitere Möglichkeiten.

### Was die Zustände bedeuten

| Zustand | Bedeutung |
|---|---|
| Wartend | Kommt noch an die Reihe |
| Lädt | Wird gerade geladen |
| Wartet aufs Umcodieren | Ist geladen und wird noch verkleinert, siehe [Umcodieren](#platz-sparen-durch-umcodieren) |
| Wird umcodiert | Wird gerade verkleinert |
| Pausiert | Du hast angehalten |
| Fertig | Das Video ist da |
| Fehler | Auch nach mehreren Versuchen hat es nicht geklappt, siehe [Häufige Meldungen](#häufige-meldungen) |
| Abgebrochen | Du hast abgebrochen |

### Wie viel gleichzeitig?

Oben in der Downloadliste steht bei **parallel**, wie viele Dateien zugleich geladen werden. „Parallel“ heißt „nebeneinander“. Üblich sind 3. Mehr macht es selten schneller, weil sich alle Downloads dieselbe Internetleitung teilen.

### Was passiert bei einer Unterbrechung?

Bricht die Verbindung ab, versucht es das Programm von selbst wieder, auch über viele Stunden. An der Zeile steht dann, wann der nächste Versuch kommt. Andere Einträge gehen solange vor.

Du kannst das Programm auch mitten im Laden beenden. War die Liste gestartet, geht es beim nächsten Öffnen von selbst weiter, meist an derselben Stelle.

### Doppelte Dateien

Eine vorhandene Datei wird nie überschrieben. Ist der Name schon vergeben, bekommt die neue Datei den Zusatz „(2)“. Steht eine Sendung noch unerledigt in der Liste, wird sie in gleicher Fassung kein zweites Mal hinzugefügt.

## Über Nacht laden

So lässt du deinen Rechner nachts arbeiten:

1. Füge alle gewünschten Sendungen der Downloadliste hinzu.
2. Klicke auf ![Dreieck](symbole/play.svg) **Starten**.
3. Lass das Programm geöffnet. Den Bildschirm kannst du ausschalten.

Solange etwas zu tun ist, hält das Programm den Rechner wach. Klappst du einen Laptop zu, schläft er trotzdem ein. Lass ihn deshalb offen und am Stromnetz.

### Zeitfenster festlegen

Mit einem Zeitfenster lädt das Programm nur zu bestimmten Uhrzeiten, zum Beispiel nachts, wenn niemand sonst das Internet braucht.

1. Öffne die Einstellungen ![Regler](symbole/settings.svg) und suche den Bereich **Downloads**.
2. Setze das Häkchen bei **Nur zu bestimmten Zeiten laden**.
3. Trage Beginn und Ende ein, zum Beispiel 22:00 bis 06:00.
4. Wähle, was außerhalb dieser Zeit gilt: gar nicht laden oder langsamer laden.
5. Klicke unten auf **Speichern**.

Möchtest du ausnahmsweise sofort laden, klicke in der Downloadliste auf **Jetzt laden**. Die Downloadliste muss auch mit Zeitfenster einmal gestartet sein.

### Nach dem Anmelden starten

Setze in den Einstellungen unter **Downloads** das Häkchen bei **Nach dem Anmelden im Hintergrund starten**. Dann öffnet sich das Programm von selbst, sobald du dich am Rechner anmeldest, und macht mit angefangenen Downloads weiter. Das Fenster bleibt dabei verkleinert.

### Sendungen mit Altersfreigabe

Manche Sendungen geben die Sender wegen des [Jugendschutzes](#jugendschutz) nur nachts frei: ab 16 Jahren meist ab 22 Uhr, ab 18 Jahren ab 23 Uhr, jeweils bis 6 Uhr. Das Programm fragt dann, ob es zur Freigabezeit laden soll. Der Eintrag wartet, alles andere läuft weiter.

## Merkliste und Abos

### Suchen merken

Suchst du öfter dasselbe? Dann speichere die Suche:

1. Suche wie gewohnt und stelle bei Bedarf Filter ein.
2. Klicke oben auf ![Stern](symbole/star.svg) und dann auf **Aktuelle Suche merken**.

Ein Klick auf den Namen führt die Suche wieder aus, mit denselben Sendern und Filtern.

### Serien abonnieren

Ein [Abo](#abo) kostet hier nichts. Es bedeutet nur, dass das Programm regelmäßig nachsieht, ob es neue Folgen gibt.

1. Öffne die Serie am besten über ihre Adresse, siehe [Eine Adresse einfügen](#eine-adresse-einfügen).
2. Klicke auf ![Stern](symbole/star.svg) und auf **Aktuelle Suche merken**.
3. Wähle unter dem Namen aus, was geschehen soll:

- **neue Folgen melden:** Du bekommst eine Mitteilung. Am Stern steht die Zahl der neuen Folgen.
- **neue Folgen laden:** Neue Folgen kommen von selbst in die Downloadliste.

Gut zu wissen:

- Nachgesehen wird alle 6 Stunden und nur, solange das Programm läuft.
- Als neu zählt, was nach dem Abonnieren dazukommt. Ältere Folgen lädst du selbst.
- Hast du die Downloadliste angehalten und es warten dort noch Einträge, kommen neue Folgen nur dazu. Starten musst du selbst.

## Verlauf

Der Verlauf ![Uhr](symbole/history.svg) zeigt alles, was du jemals fertig geladen hast, das Neueste zuerst. Oben kannst du darin suchen.

| Knopf | Wirkung |
|---|---|
| ![Ordner](symbole/folder.svg) | Zeigt die Datei in ihrem Ordner |
| ![Kreispfeil](symbole/retry.svg) | Lädt die Sendung noch einmal, falls es sie noch gibt |
| ![Kreuz](symbole/close.svg) | Entfernt nur den Vermerk. Die Datei bleibt |

Der Verlauf sorgt auch dafür, dass bei Treffern **geladen** steht. Er liegt nur auf deinem Rechner und wird nirgendwohin geschickt.

## Platz sparen durch Umcodieren

### Was ist Umcodieren?

Videos sind immer zusammengepackt, sonst wären sie riesig. Das Verfahren dafür heißt [Codec](#codec). Neuere Verfahren packen besser. Beim **Umcodieren** packt dein Rechner das Video nach dem Laden mit einem neueren Verfahren noch einmal. Die Datei wird dadurch meist kleiner.

Das hat zwei Nachteile: Es dauert, je nach Rechner und Video von wenigen Minuten bis zu mehreren Stunden. Und etwas Bildqualität geht immer verloren.

### Soll ich umcodieren?

- **Nein**, wenn du genug Platz hast oder das Video nur einmal ansehen möchtest.
- **Nein**, wenn du es auf einem älteren Fernseher abspielen willst. Viele kennen die neuen Verfahren nicht.
- **Ja**, wenn du viele Filme und Serien aufheben möchtest.
- **Ja, mit „Platzsparer extrem“**, wenn die Datei winzig sein soll und das Bild nicht wichtig ist, etwa bei Gesprächsrunden.

Bei Filmen und Serien spart es am meisten: In einem Test schrumpfte ein Tatort in SD auf etwa die Hälfte. Bei Sport und Naturfilmen bringt es oft wenig.

### So geht es

1. Markiere Sendungen und klicke auf **Zur Downloadliste**.
2. Setze das Häkchen bei **Nach dem Laden umcodieren**.
3. Wähle ein Verfahren und danach wie gewohnt die Version.

Klappt das Umcodieren, ersetzt die kleinere Datei das Original. Klappt es nicht oder brichst du es ab, behältst du das Original.

### Welches Verfahren?

Unter Windows:

| Verfahren | Tempo | Bild | Geeignet für |
|---|---|---|---|
| AV1 – Prozessor (Qualität) | langsam | beinahe wie vorher | Aufheben, wenn der Rechner Zeit hat, etwa nachts |
| AV1 – Grafikkarte (schnell) | schnell | etwas schlechter oder größere Datei | viele Dateien auf einmal |
| AV1 – Platzsparer extrem | meist schnell | deutlich unschärfer, höchstens 360p | möglichst kleine Dateien |

Auf dem Mac:

| Verfahren | Tempo | Bild | Geeignet für |
|---|---|---|---|
| AV1 | langsam | beinahe wie vorher | Aufheben, wenn der Rechner Zeit hat |
| H.265 10-Bit | schnell | etwas weicher | viele Dateien auf einmal, Abspielen auf Apple-Geräten |
| H.265 10-Bit – Platzsparer extrem | schnell | deutlich unschärfer, höchstens 360p | möglichst kleine Dateien |
| AV1 – Platzsparer extrem | langsamer | höchstens 360p, bei gleicher Größe meist etwas besser als mit H.265 | möglichst kleine Dateien, wenn der Rechner Zeit hat |

Der [Prozessor](#prozessor) ist das Rechenwerk deines Computers, die [Grafikkarte](#grafikkarte) ist auf Bilder spezialisiert. Nicht jede Grafikkarte beherrscht AV1. Dann ist der Eintrag grau und der Grund steht dabei. Der „Platzsparer extrem“ nimmt unter Windows von selbst die Grafikkarte, wenn sie es kann, und sonst den Prozessor. Auf dem Mac rechnet AV1 immer auf dem Prozessor.

### MKV oder MP4

Das ist die Verpackung der umcodierten Datei. Bild und Ton sind gleich gut. Du wählst sie in den Einstellungen unter **Umcodieren**.

- **MKV** nimmt mehr Zusatzangaben auf, zum Beispiel Beschreibung und Untertitel. Gut für VLC.
- **MP4** wird von mehr Geräten und Programmen geöffnet.

## Alle Einstellungen

Du öffnest sie oben rechts mit ![Regler](symbole/settings.svg). Änderungen gelten erst, wenn du unten auf **Speichern** klickst. Schon wartende Einträge behalten ihren Speicherort und ihre Version.

### Speichern

| Einstellung | Bedeutung |
|---|---|
| Download-Ordner | Hier landen deine Videos |
| Dateiname für Serienfolgen, für andere Sendungen | Bauplan für die Namen. Wörter in geschweiften Klammern ersetzt das Programm, etwa `{title}` durch den Titel. Du kannst das einfach so lassen |
| Unterordner im Download-Ordner anlegen | Sortiert nach Serie und Staffel |
| Für jede Datei einen eigenen Unterordner anlegen | Nützlich für manche Programme, die Filmsammlungen verwalten |
| Eigene Ordnervorlage | Bauplan für die Ordner. Leer lassen, wenn du unsicher bist |
| Fehlende Staffel als „S01“ annehmen | Kennt der Sender keine Staffel, schreibt das Programm „S01E12“ statt nur „E12“ |

### Fassung und Qualität

| Einstellung | Bedeutung |
|---|---|
| Bevorzugte Fassung | Welche [Fassung](#fassungen) von selbst gewählt wird |
| Höchstens | Begrenzt die Bildschärfe, zum Beispiel auf HD. Das spart Platz |
| HLS-Versionen anzeigen | Siehe [MP4 oder HLS](#mp4-oder-hls) |
| Untertitel mitladen | Legt eine kleine Textdatei neben das Video. VLC und viele andere Programme zeigen sie an |

### Downloads

| Einstellung | Bedeutung |
|---|---|
| Gleichzeitige Downloads | Siehe [Wie viel gleichzeitig?](#wie-viel-gleichzeitig) |
| Höchstens MB/s | Bremst das Laden, damit für andere genug Internet übrig bleibt. Leer heißt: so schnell wie möglich |
| Nur zu bestimmten Zeiten laden | Siehe [Zeitfenster festlegen](#zeitfenster-festlegen) |
| Wiederholungen bei Fehlern | So oft wird es noch einmal versucht, wenn mit einer Sendung etwas nicht stimmt. Bei Störungen im Internet versucht es das Programm immer weiter |
| Gesperrte Sendungen ohne Nachfrage zur Freigabezeit laden | Siehe [Sendungen mit Altersfreigabe](#sendungen-mit-altersfreigabe) |
| Mitteilung anzeigen | Meldet sich, wenn die Downloadliste abgearbeitet ist |
| Nach dem Anmelden im Hintergrund starten | Siehe [Nach dem Anmelden starten](#nach-dem-anmelden-starten) |
| ffmpeg-Pfad | [ffmpeg](#ffmpeg) ist schon dabei. Lass das Feld leer |

### Weitere Seiten

Öffnet Adressen, die oerr-dl nicht selbst kennt, mit dem Zusatzprogramm [yt-dlp](#yt-dlp). Beim Einschalten wird es aus dem Internet geladen, etwa 40 MB. Du brauchst es nur für andere Seiten, zum Beispiel ORF ON.

### Verfahren fürs Umcodieren

Hier siehst du, welche Verfahren auf deinem Rechner funktionieren, und legst fest, welches vorgeschlagen wird. Das allein codiert noch nichts um: Einschalten musst du es im Fenster „Zur Downloadliste“. Alles Weitere steht unter [Platz sparen durch Umcodieren](#platz-sparen-durch-umcodieren).

## Wenn etwas nicht klappt

### Häufige Meldungen

| Meldung | Was du tun kannst |
|---|---|
| Netzwerk … | Die Internetverbindung ist gestört. Das Programm versucht es weiter. Öffnet dein Browser auch keine Seiten, prüfe dein WLAN |
| Server: HTTP 403 oder 404 | Der Sender gibt die Datei nicht heraus. Suche die Sendung noch einmal und füge sie neu hinzu |
| nicht mehr in der Mediathek | Der Sender hat sie entfernt. Vielleicht wird sie irgendwann wiederholt |
| an diesem Standort nicht abrufbar | Die Sendung ist nur in bestimmten Ländern erlaubt |
| Zu wenig Speicherplatz | Lösche nicht benötigte Dateien oder wähle einen anderen Download-Ordner. Danach geht es von selbst weiter |
| Datei: … | Der Ordner lässt sich nicht beschreiben. Ist die externe Festplatte angeschlossen? |
| Umcodieren fehlgeschlagen, Original bleibt | Du hast das Video trotzdem, nur nicht verkleinert. Versuche ein anderes Verfahren |
| nimmt gerade keine Anfragen an | Es gab zu viele Abfragen in kurzer Zeit. Warte einige Minuten |
| Diese Adresse wird nicht unterstützt | Öffne im Browser die Seite der Sendung selbst und kopiere deren Adresse |

### Ich finde eine Sendung nicht

- Versuche weniger Wörter oder nur den Namen der Serie.
- Sieh nach, ob oben alle Sender eingeschaltet sind.
- Klicke links bei den Filtern auf **zurücksetzen**. Oft ist die Sendung nur ausgeblendet.
- Suche sie im Browser in der Mediathek und [füge ihre Adresse ein](#eine-adresse-einfügen).

### Es wird nichts geladen

- Hast du unten auf **Starten** geklickt?
- Steht dort „Geladen wird erst wieder ab …“? Dann gilt ein [Zeitfenster](#zeitfenster-festlegen).
- Steht an der Zeile eine Uhrzeit? Dann wartet der Eintrag auf den nächsten Versuch oder auf die Freigabe. Bei einem Fehler startet ![Kreispfeil](symbole/retry.svg) den Versuch sofort.

### Es lädt sehr langsam

- Stelle bei **parallel** eine kleinere Zahl ein.
- Prüfe in den Einstellungen, ob bei **Höchstens MB/s** etwas eingetragen ist.
- Sendungen von ARTE dauern immer länger, siehe [MP4 oder HLS](#mp4-oder-hls).

### Das Video hat kein Bild oder keinen Ton

Öffne es mit [VLC](https://www.videolan.org/vlc/). Vor allem umcodierte Videos spielen nicht alle Programme und Fernseher ab. Hilft auch das nicht, lade die Sendung ohne Umcodieren.

### Hilfe bekommen

Das Programm schreibt mit, was es tut. Dieses Protokoll hilft bei der Fehlersuche. Du findest es ganz unten in den Einstellungen unter **Protokoll zeigen**. Fehler kannst du auf der Projektseite melden, der Link steht daneben. Sieh das Protokoll vorher durch: Es enthält Namen von Dateien und Ordnern.

## Wörterbuch

### Abo

Das Programm sieht regelmäßig nach, ob es neue Folgen gibt. Es kostet nichts und du gehst keinen Vertrag ein. Siehe [Serien abonnieren](#serien-abonnieren).

### Audiodeskription

Eine Stimme beschreibt in den Sprechpausen, was im Bild geschieht. Gemacht für blinde und sehbehinderte Menschen.

### Auflösung

Gibt an, aus wie vielen Punkten ein Bild besteht. Mehr Punkte bedeuten ein schärferes Bild und eine größere Datei. Siehe [Bildschärfe](#bildschärfe).

### AV1

Ein modernes Verfahren, um Videos klein zu packen. Es spart viel Platz, ältere Geräte können es aber nicht abspielen.

### Bitrate

Die Datenmenge pro Sekunde Video. Eine höhere Bitrate sieht meist besser aus und braucht mehr Platz. Angegeben in kbit/s, also tausend Bit pro Sekunde.

### Codec

Das Verfahren, mit dem Bild oder Ton zusammengepackt und beim Abspielen wieder ausgepackt wird. Beispiele: H.264, [H.265](#h265), [AV1](#av1), [Opus](#opus).

### Download

Das Kopieren einer Datei aus dem Internet auf deinen Rechner, auf Deutsch „Herunterladen“.

### ffmpeg

Ein bekanntes, kostenloses Hilfsprogramm, das Videos zusammensetzt und umwandelt. Es ist in oerr-dl enthalten. Du musst nichts installieren.

### Filter

Blendet Treffer aus, die nicht zu deinen Vorgaben passen. Siehe [Treffer eingrenzen](#treffer-eingrenzen).

### Gebärdensprache

Die Sprache vieler gehörloser Menschen. In dieser Fassung ist im Bild eine Person zu sehen, die übersetzt.

### GitHub

Eine Internetseite, auf der Programme entwickelt und veröffentlicht werden. Dort liegt auch oerr-dl.

### Grafikkarte

Der Teil des Computers, der Bilder berechnet. Manche Grafikkarten können Videos besonders schnell umcodieren. Oft ist sie kein eigenes Bauteil, sondern steckt mit im Prozessor.

### H.265

Ein Verfahren, um Videos klein zu packen, auch „HEVC“ genannt. Apple-Geräte spielen es gut ab.

### HLS

Ein Video, das in vielen kleinen Stücken ausgeliefert wird. Siehe [MP4 oder HLS](#mp4-oder-hls).

### Jugendschutz

Sendungen mit einer Freigabe ab 16 oder 18 Jahren dürfen die Sender nur nachts zeigen, auch im Internet. „FSK 16“ heißt: freigegeben ab 16 Jahren.

### MB und GB

Maße für die Größe von Dateien: Megabyte und Gigabyte. 1 GB sind rund 1000 MB. Ein Foto vom Smartphone hat etwa 3 MB, ein Film oft 1 bis 2 GB. „MB/s“ bedeutet Megabyte pro Sekunde, also das Tempo beim Laden.

### Mediathek

Die Internetseite eines Senders, auf der du Sendungen nachträglich ansehen kannst.

### MKV

Eine Verpackung für Videodateien, die besonders viele Zusatzangaben aufnimmt. Dateien enden auf `.mkv`.

### MP4

Die verbreitetste Verpackung für Videodateien. Fast jedes Gerät öffnet sie. Dateien enden auf `.mp4`.

### Opus

Ein modernes Verfahren, um Ton klein zu packen. Umcodierte Videos bekommen immer Opus-Ton.

### Prozessor

Das Rechenwerk des Computers, auch „CPU“ genannt. Er kann jedes Verfahren berechnen, braucht beim Umcodieren aber länger als eine passende Grafikkarte.

### Umcodieren

Ein Video mit einem anderen Verfahren neu packen, damit es weniger Platz braucht. Siehe [Platz sparen durch Umcodieren](#platz-sparen-durch-umcodieren).

### Untertitel

Der gesprochene Text zum Mitlesen. Das Programm speichert ihn auf Wunsch als eigene kleine Datei mit der Endung `.srt`. Sie muss neben dem Video liegen und genauso heißen.

### yt-dlp

Ein kostenloses Zusatzprogramm, das Videos von vielen weiteren Internetseiten laden kann. Es ist ausgeschaltet, bis du es in den Einstellungen einschaltest.
