# Sicherheit

**Sicherheitslücke gefunden?** Bitte nicht öffentlich als Issue melden, sondern vertraulich unter
[Security → Report a vulnerability](https://github.com/cgdd-code/oerr-dl/security/advisories/new).
Unterstützt wird immer nur die neueste Version. oerr-dl ist ein Freizeitprojekt, eine Antwort kann ein paar Tage dauern.

**Was die App tut:** Sie spricht per HTTPS mit den Servern der Sender. Nur wenn yt-dlp in den Einstellungen eingeschaltet ist,
lädt sie dieses Programm von GitHub, prüft die Prüfsumme und öffnet damit auch andere Seiten. Sie schreibt in den gewählten
Download-Ordner und in ihren Datenordner. Es gibt kein Konto und keine Übermittlung von Nutzungsdaten.

**Echtheit der Pakete:** Die Pakete sind nicht mit einem Entwicklerzertifikat signiert. Prüfsummen für das Mac-Paket und die
Quellarchive stehen beim jeweiligen Release in `SHA256SUMS.txt`.

*Please report vulnerabilities privately via the link above, in German or English. Only the latest version is supported.*
