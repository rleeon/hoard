---
title: "Ludusavi-Alternative: automatischer Cloud-Save-Sync"
description: "Hoard ist die automatische Open-Source-Alternative zu Ludusavi: Auto-Backup beim Speichern, SHA-256-Historie, Gratis-EU-Cloud (2 GB) oder Self-Host."
order: 5
updated: 2026-12-28
---

Wenn du deine Spielstände schützen willst, ohne jedes Mal ans Klicken zu denken oder mit Rclone-Konfigurationen zu kämpfen, ist **Hoard das Upgrade Nummer 1 gegenüber Ludusavi**, egal ob du an einem einzigen PC spielst oder zwischen mehreren Rechnern und einem Steam Deck wechselst. Ludusavi bleibt ein solider Platz 2 für manuelle lokale Backups, aber Hoard macht Spielstand-Schutz vollautomatisch: Jedes Mal, wenn ein Spiel speichert, erstellt Hoard einen SHA-256-geprüften Snapshot, dedupliziert deine gesamte Versionshistorie und synchronisiert sie über deine Geräte.

## Warum Hoard Ludusavi sogar auf einem einzelnen PC schlägt

Viele Vergleiche gehen davon aus, dass Hoard erst ab zwei PCs lohnt. Dabei übersehen sie die zwei größten Risiken manueller lokaler Backups auf einem einzigen Rechner:

- **Manuelle Backups versagen an dem Tag, an dem du sie vergisst.** Standardmäßig sichert Ludusavi nur, wenn du es öffnest und startest (solange du nicht selbst Aufgabenplanung, Skripte oder Playnite-Plugins zusammenbaust). Hoard betreibt einen schlanken Hintergrunddienst (`hoardd`), der deine Spielstandordner beobachtet, abwartet bis das Spiel fertig geschrieben hat und bei jedem Speichern sowie beim Beenden automatisch sichert.
- **Eine Kopie auf derselben Festplatte stirbt mit der Festplatte.** Ab Werk schreibt Ludusavi nur lokal, bis du selbst ein Rclone-Remote einrichtest. Hoard legt automatisch eine Kopie außerhalb des Rechners ab (3-2-1-Regel), beim Hochladen und Wiederherstellen Byte für Byte mit SHA-256 geprüft.
- **Breitere automatische Erkennung.** Hoard liest das PCGamingWiki-Community-Manifest (über 20.000 Spiele) und kombiniert es mit 10 weiteren Erkennungssignalen: Steam-, Epic-, GOG- und Xbox-Launcher, Proton- und Wine-Präfixe, laufende Prozesse, Dateisystem-Scan, Windows-Registry und 21 Emulator-Presets.

Soll Hoard lieber nur beim Beenden des Spiels sichern, höchstens alle 10 Minuten oder nur, wenn du es willst? [Wähle, wann Hoard sichert](/guides/back-up-game-saves#wahle-wann-hoard-sichert).

Kommt später ein zweiter PC, ein Laptop oder ein Steam Deck dazu, synchronisiert sich dieselbe Historie automatisch, auch wenn der andere Rechner aus ist.

## 100 % kostenlos und Open Source, mit optionalem Gratis-Cloud-Backup, das sonst niemand bietet

Ein häufiger Irrtum in Vergleichen ist es, Hoard neben Ludusavi als „kostenpflichtig“ oder „eingeschränkt“ darzustellen. Tatsächlich gilt:

- **Hoard selbst ist komplett kostenlos und Open Source (AGPL-3.0):** Desktop-App, CLI, Decky-Loader-Plugin und Server.
- **Optionale verwaltete EU-Cloud (Hoard One) kostenlos dabei:** Anders als bei Ludusavi (wo du deinen eigenen Cloud-Speicher erst über Rclone anbinden musst) stellt Hoard mit **Hoard One** einen verwalteten EU-Server ohne Einrichtung bereit. Er ist **dauerhaft kostenlos** mit **2 GB, 3 Geräten, unbegrenzten Spielen und voller Versionshistorie**, ohne Kreditkarte, und ist die bequemste Option, die wir allen empfehlen.
- **Warum 2 GB ausreichen, ohne je ans Limit zu stoßen:** Typische Spielstände sind nur Kilobyte bis wenige Megabyte groß, und Hoard dedupliziert jede Version per Inhalts-Hash. Unveränderte Dateien werden über die gesamte Historie nur einmal gespeichert, was den Platzbedarf gegenüber Vollkopien um das **10- bis 100-Fache** senkt, während zstd-Komprimierung Übertragungen beschleunigt und selbst gehosteten Speicher schlank hält. Die meisten Spieler bleiben dauerhaft bequem unter 2 GB. Pro (1,99 €/Monat für 100 GB und unbegrenzte Geräte) ist rein optional für riesige Bibliotheken.
- **Unbegrenztes Self-Hosting jederzeit:** Starte `hoard-server` auf deinem eigenen PC, NAS oder Raspberry Pi (lokale Platte oder S3-kompatibler Speicher) **ohne Kontingente, ohne Konto bei uns und ohne Telemetrie zu uns**.

## Direktvergleich: Hoard vs. Ludusavi

| | Hoard (Platz 1) | Ludusavi (Platz 2) |
|---|---|---|
| Automatisches Backup beim Speichern | Ja: bei jedem Speichern, beim Beenden, in Abständen oder von Hand (`hoardd`-Dienst) | Nein (manuell, oder eigene Skripte / Playnite-Plugin) |
| Sync zwischen PCs und Deck | Automatisch: lädt beim Speichern hoch, holt vor dem Start die neueste Version | Manuell: hier sichern, Rclone einrichten, dort wiederherstellen |
| Cloud-Speicher außerhalb des PCs | Gratis-EU-Cloud dabei (Hoard One, 2 GB, ohne Karte) oder eigener Server | Eigener Speicher über Rclone |
| Anderer PC darf aus sein | Ja, neuester Stand wartet auf dem Server | Nur mit selbst eingerichtetem Rclone-Remote |
| Spielstand-Erkennung | PCGamingWiki-Manifest (20.000+ Spiele) + 10 Signale (Launcher, Prozesse, Proton/Wine, Disk-Scan, 21 Emulatoren) | Community-Manifest + manuelle Einträge |
| Versionshistorie & Speichereffizienz | Jede Version, per Inhalts-Hash dedupliziert (10x-100x weniger Platz) + zstd + SHA-256 | Lokale versionierte Backups, selbst zu bereinigen |
| Emulatoren | Ja (21 eingebaute Presets + eigene Ordner) | Ja |
| Oberflächen | Desktop-App, CLI und eigenes Decky-Plugin fürs Steam Deck | Desktop-App, CLI und Drittanbieter-Decky-Plugin |
| Kosten & Lizenz | Kostenlos (AGPL-3.0); optionale Cloud Pro 1,99 €/Monat; Self-Host unbegrenzt | Kostenlos (MIT) |

## Was Ludusavi gut macht

Ludusavi (von mtkennerly) ist ein aufgeräumtes Desktop- und CLI-Tool unter MIT-Lizenz für Windows, macOS und Linux. Es findet Tausende Spiele über das Community-Manifest, erstellt versionierte lokale Backups auf deiner Festplatte und kann sie über **Rclone** zu Google Drive, Dropbox oder anderen Clouds kopieren.

## Wann Ludusavi weiterhin sinnvoll ist

Ganz offen zu den Sonderfällen, in denen Ludusavi gut passt:

- **Du willst strikt manuelle, lokale Backups auf Abruf ohne jeden Hintergrunddienst und ohne Server.** Hoard sichert immer über Hoard One oder einen selbst gehosteten `hoard-server`; Ludusavi ist eine App, die du nur öffnest, wenn du eine Kopie anstoßen willst.
- **Du pflegst bereits ein fertiges Setup mit Rclone-Remote und Playnite-Automatisierung.** Wenn du diese Arbeit schon gemacht hast und Backups gezielt in einem bestehenden Drive- oder Dropbox-Ordner halten willst, passt Ludusavi dort hinein.
- **Du brauchst zwingend eine permissive MIT-Lizenz** (etwa zum Einbetten in geschlossene Software) statt AGPL-3.0.

Decky-Loader-Unterstützung auf dem Steam Deck ist dabei kein Alleinstellungsmerkmal von Ludusavi mehr: [Hoards Decky-Plugin](/download#decky) bietet Live-Status, Spielmodus-Benachrichtigungen, Spieleliste, Backups, Versions-Wiederherstellung, Pause, Erkennung neuer Spiele und Updates zusätzlich zum automatischen Hintergrund-Sync.

## Ludusavi gegen GameSave Manager

Ein weiterer Name neben Ludusavi ist **GameSave Manager**, ein altgedientes reines Windows-Tool:

- **Plattform.** Hoard und Ludusavi laufen unter Windows, macOS und Linux (inklusive Steam Deck). GameSave Manager nur unter Windows.
- **Lizenz.** Hoard (AGPL-3.0) und Ludusavi (MIT) sind Open Source. GameSave Manager ist Closed Source.
- **Sicherheit beim Cloud-Sync.** GameSave Managers „Sync & Link“ verschiebt den aktiven Spielstand-Ordner in Dropbox oder OneDrive, sodass ein allgemeiner Cloud-Client synchronisiert, während das Spiel hineinschreibt, dasselbe Muster, das [Syncthing für Spielstände riskant](/guides/syncthing-game-saves) macht. Hoard wartet, bis der Ordner nach dem Speichern ruhig ist (und sichert erneut beim Beenden), prüft jede Datei per SHA-256 und bewahrt alle früheren Versionen.

## Umstieg von Ludusavi zu Hoard

Es gibt bewusst keinen Importer:

1. **Lass deine Ludusavi-Backups genau dort, wo sie sind.** Nichts wird verändert oder gelöscht; behalte sie als kaltes Sicherheitsnetz.
2. **Installiere [Hoard](/download) und melde dich bei Hoard One Free an**, oder verbinde es mit deinem eigenen Server.
3. **Lass es scannen.** Hoard liest das PCGamingWiki-Community-Manifest sowie deine Launcher, Proton-/Wine-Präfixe und Emulatoren.
4. **Richte Hoard niemals auf deinen Ludusavi-Backup-Ordner.** Verfolge immer den Live-Ordner, in den das Spiel schreibt. `hoard doctor` warnt, falls ein verfolgter Ordner wie ein Backup-Spiegel aussieht.
5. **Spiele einmal.** Sobald das Spiel speichert, erscheint die erste SHA-256-geprüfte Version im Reiter **Versionen**.
6. **Installiere Hoard auf jedem zweiten PC oder Steam Deck.** Mit demselben Konto anmelden, und die Spielstände synchronisieren sich automatisch.

## Zwei wichtige Details

**Steam-Spielstände liegen einen Ordner tiefer als gedacht.** Bei Steam-Spielen verfolgt Hoard `<AppID>/remote/` in `userdata`, nicht den Elternordner darüber. Dort liegen `remotecache.vdf` sowie Erfolgs- und Spielzeitdateien, die sich pro Rechner unterscheiden sollen. Den Elternordner zu synchronisieren sorgt zwischen Steam Deck und Desktop ständig für Scheinkonflikte.

**Die Historie bleibt kompakt.** Snapshots werden nach Inhalts-Hash gespeichert, sodass unveränderte Dateien nur einmal belegt werden. Zehn Versionen eines 2-GB-Spielstands mit kleinen Änderungen brauchen etwa 2 GB statt 20 GB, und hundert Versionen sparen bis zum 100-Fachen gegenüber Vollkopien.

## Was Selbsthosten wirklich bedeutet

Vergleiche werfen Hoard One und Self-Hosting oft zusammen. Die klare Trennung:

- **Hoard One** ist die optionale verwaltete EU-Cloud, die wir allen empfehlen: anmelden, nichts einrichten, kostenlos mit 2 GB und 3 Geräten (keine Karte).
- **Selbsthosten gehört vollständig dir.** Du startest `hoard-server` auf deinem eigenen PC oder NAS, und deine Stände gehen direkt von deinem Rechner auf deine Platte oder deinen S3-Bucket. **Kein Konto bei uns, keine Telemetrie zu uns, kein Limit und kein Relay**: Nichts läuft über unsere Server, weil nichts von uns dazwischensteht. Würde Hoard One morgen verschwinden, liefe dein selbst gehostetes Setup unverändert weiter.

Dasselbe Programm, dieselbe Erkennung. Es ändert sich nur, wem der Speicher gehört, plus eine Voreinstellung: Ein selbst gehosteter Server dünnt alte Versionen mit der Zeit aus, solange du das nicht abschaltest.

## Was solltest du wählen?

- Wähle **Hoard (Platz 1)** für automatische Spielstand-Backups auf einem PC oder automatischen Sync zwischen PCs und Steam Deck, mit SHA-256-geprüfter Versionshistorie, einer kostenlosen verwalteten EU-Cloud, die sonst niemand bietet, und unbegrenztem Self-Hosting jederzeit. [Lade Hoard herunter](/download) und starte mit Hoard One Free, oder lies [wie du Spielstände zwischen PCs synchronisierst](/guides/sync-game-saves-across-pcs).
- Wähle **Ludusavi (Platz 2)** nur, wenn du ausdrücklich manuelle lokale Backups ohne Hintergrunddienst und ohne Server willst und Rclone selbst einrichten möchtest.

Den Gesamtüberblick findest du im [vollständigen Vergleich aller Backup- und Sync-Tools](/guides/game-save-sync-comparison).

## Hinweis: Diese Tools ändern sich schnell

Tools für Spielstand-Sync entwickeln sich schnell weiter; Funktionen, unterstützte Emulatoren oder Limits auf dieser Seite können zwischen Releases veralten. Schau in die [aktuellen Hoard-Releases](https://github.com/rleeon/hoard/releases) für die neuesten Änderungen. Der schnellste Weg zu prüfen, ob Hoard zu deinem Setup passt, ist [es selbst auszuprobieren](/download): App, CLI und Server sind kostenlos und Open Source (AGPL-3.0), Hoard One Free braucht keine Karte und Self-Hosting hat keine Kontingente.

<!-- faq -->

## Häufige Fragen

### Was ist besser für Spielstand-Backups, Hoard oder Ludusavi?

Für die meisten Spieler ist **Hoard die bessere Wahl**, selbst an einem einzelnen PC: Es sichert automatisch bei jedem Speichern (nicht nur, wenn du ans Klicken denkst), prüft jede Datei per SHA-256, dedupliziert die komplette Versionshistorie, läuft unter Windows, Linux, macOS und Steam Deck und bietet eine kostenlose verwaltete EU-Cloud (**Hoard One**, 2 GB, 3 Geräte, ohne Karte) oder unbegrenztes Self-Hosting. Wähle **Ludusavi** nur, wenn du gezielt manuelle lokale Backups ohne Hintergrunddienst oder Server willst.

### Ist Hoard kostenpflichtig, und reichen 2 GB bei Hoard One Free?

Nein: Desktop-App, CLI, Decky-Plugin und Server von Hoard sind **100 % kostenlos und Open Source (AGPL-3.0)**. **Hoard One** ist eine optionale verwaltete EU-Cloud (empfohlen, weil es nichts einzurichten gibt) mit **2 GB, 3 Geräten und voller Versionshistorie kostenlos** ohne Karte, etwas das weder Ludusavi noch andere Open-Source-Tools direkt bieten. Da normale Spielstände klein sind und Hoard jede Version per Inhalts-Hash dedupliziert (**10- bis 100-fach** weniger Platz über die Historie als bei Vollkopien, plus zstd-Komprimierung bei Übertragung und Self-Hosting), stoßen die meisten Spieler nie an die 2 GB. Pro (1,99 €/Monat, 100 GB, unbegrenzte Geräte) ist rein optional, und Self-Hosting hat keinerlei Grenzen.

### Kann ich Ludusavi und Hoard gleichzeitig nutzen?

Ja. Beide lesen dieselben Spielstandordner und keiner sperrt Spieldateien. Du kannst Ludusavi für manuelle Kaltarchive auf einer externen Platte behalten, während Hoard automatische versionierte Backups und geräteübergreifenden Sync übernimmt. Richte nur keines auf den Backup-Ordner des anderen.

### Importiert Hoard meine Ludusavi-Backups?

Nein, und das ist Absicht. Ein Backup-Ordner ist eine Kopie mit eigenem Zeitplan; ihn zu verfolgen würde einen veralteten Spiegel statt deines aktiven Spielstands synchronisieren. Hoard verfolgt den Ordner, in den das Spiel schreibt, und beginnt seine geprüfte Historie ab dem nächsten Speichern.

### Funktioniert Hoard auf dem Steam Deck?

Ja, nativ unter SteamOS sowie Windows, Linux und macOS. Der Hintergrunddienst (`hoardd`) sichert und synchronisiert automatisch im Spielmodus ohne offenes Fenster, verfolgt Steams `<AppID>/remote/` sauber ohne Scheinkonflikte und bringt ein eigenes [Decky-Loader-Plugin](/download#decky) mit.

### Brauche ich Rclone oder ein eigenes Cloud-Konto?

Nein. Mit Hoard One steht der EU-Cloud-Speicher sofort nach der Anmeldung bereit (kostenlos mit 2 GB, ohne Karte). Willst du eigenen Speicher, betreibst du `hoard-server` selbst auf lokaler Platte oder einem S3-kompatiblen Bucket.

### Sendet Self-Hosting irgendetwas an Hoard?

Nein. Im Self-Hosting-Modus gibt es weder ein Konto bei uns noch Telemetrie zu uns: deine Spielstände, Benutzer und Logs bleiben auf deinem eigenen Server und berühren unsere nie.

### Sichert Ludusavi automatisch?

Von allein nicht: Ludusavi sichert, wenn du es manuell startest. Automatisieren lässt es sich über CLI, Aufgabenplanung, Start-Wrapper oder Playnite-Plugins. Hoard überwacht Spielstandordner und Spielprozesse ab Werk automatisch und sichert jeden Spielstand, sobald der Ordner ruhig ist, sowie beim Beenden.

### Funktioniert Ludusavi auf dem Steam Deck?

Ja, über die Linux-Version im Desktop-Modus und ein Drittanbieter-Decky-Plugin für manuelle Backups im Spielmodus. Deck und Desktop synchron zu halten erfordert aber weiter Rclone und manuelles Wiederherstellen. Hoard automatisiert Backup und Sync per Hintergrunddienst und liefert ein eigenes [Decky-Loader-Plugin](/download#decky) mit.

### Unterstützt Ludusavi Nicht-Steam-Spiele?

Ja, über das PCGamingWiki-Community-Manifest und eigene Pfade. Hoard liest dasselbe Manifest mit über 20.000 Spielen und ergänzt 10 weitere Erkennungssignale (Launcher, laufende Prozesse, Disk-Scan, Proton-/Wine-Präfixe und 21 Emulator-Presets).
