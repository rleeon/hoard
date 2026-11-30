---
title: "Ludusavi-Alternative: automatischer Cloud-Save-Sync"
description: "Ludusavi ist top für lokale Backups. Hoard ergänzt automatischen Sync zwischen PCs und Steam Deck mit Versionsverlauf, auf derselben Spielstand-Datenbank."
order: 5
updated: 2026-11-30
---

Wenn du nach einer Möglichkeit suchst, deine Spielstände zu sichern und zu synchronisieren, bist du wahrscheinlich auf **Ludusavi** gestoßen — und es ist hervorragend. Diese Anleitung ist ein ehrlicher Vergleich, damit du das richtige Tool wählst, und erklärt, wo Hoard passt, wenn du automatische Cloud-Synchronisierung über mehrere Geräte willst.

## Was Ludusavi gut macht

Ludusavi ist ein kostenloses Open-Source-Tool (von mtkennerly), um PC-Spielstände unter Windows, macOS und Linux zu sichern und wiederherzustellen. Es hat eine aufgeräumte GUI und eine CLI, findet Stände für Tausende Spiele automatisch, führt versionierte lokale Backups und kann diese über **Rclone** in eine eigene Cloud übertragen (Google Drive, Dropbox und viele andere). Wenn du volle Kontrolle und ein Do-it-yourself-Setup willst, ist Ludusavi eine fantastische Wahl — und völlig kostenlos.

Hoard will das nicht ersetzen. Tatsächlich nutzt **Hoard dieselbe Community-Datenbank für Speicherorte, auf die sich auch Ludusavi stützt**, um zu finden, wo jedes Spiel seine Stände ablegt — die Erkennungsqualität ist also gleichwertig.

## Worin sich Hoard unterscheidet

Die Lücke, auf die die meisten bei jedem lokalen Tool stoßen, ist die **Synchronisierung über Geräte hinweg**. Mit Ludusavi machst du das selbst: Backup planen, Rclone-Remote konfigurieren, dann auf dem anderen PC wiederherstellen, bevor du spielst. Das funktioniert, ist aber manuell.

Hoard macht daraus **verwaltete Cloud-Synchronisierung**:

- **Anmelden und loslegen.** Keine Rclone-Remotes, keine Skripte. Hoard lädt deinen Stand jedes Mal hoch, wenn das Spiel ihn schreibt, und vor dem Start die neueste Version herunter, auf jedem PC deines Kontos.
- **Versionierte Historie in der Cloud.** Jedes Backup bleibt erhalten, du kannst also zu jedem früheren Stand zurück — sogar nach einem Festplattenausfall oder einer Neuinstallation.
- **Konfliktbewusst.** Hoard vergleicht Zeitstempel und behält eine lokale Kopie von allem, was es ersetzt, sodass eine Synchronisierung nie stillschweigend Fortschritt zerstört.
- **Weiterhin Open Source und selbst hostbar.** Wie bei Ludusavi gibt es keine Bindung — nutze Hoard One oder hoste den Server selbst.

## Direkter Vergleich

| | Ludusavi | Hoard |
|---|---|---|
| Lokale Backups | Ja | Ja |
| Erkennung der Stände | Community-Manifest | Dasselbe Manifest, dazu Steam-Bibliotheken, laufende Prozesse und ein Dateisystem-Scan |
| Cloud-Speicher | Eigener, über Rclone | Enthalten, oder dein eigener Server |
| Synchronisierung zwischen PCs | Manuell: hier sichern, dort wiederherstellen | Automatisch, bei jedem Speichern und vor dem Start |
| Anderer PC darf aus sein | Nur mit einem Rclone-Remote | Ja, der Stand wartet auf dem Server |
| Versionshistorie | Lokale Backups, die du selbst aufräumst | Jede Version in der Cloud, dedupliziert per Inhalts-Hash |
| Emulatoren | Ja | Ja |
| Oberflächen | Desktop-App und CLI | Desktop-App, CLI, Steam-Deck-Decky-Plugin und Overlay im Spiel |
| Preis | Kostenlos | Kostenlos mit 2 GB und 3 Geräten, Pro darüber, ohne Limit beim Selbsthosten |
| Lizenz | MIT | AGPL-3.0 |

## Wann Ludusavi die bessere Wahl ist

Das ist der Teil, den die meisten Vergleichsseiten weglassen. Ludusavi ist das bessere Werkzeug, wenn:

- **Du nur an einem PC spielst.** Cloud-Synchronisierung löst dann ein Problem, das du nicht hast. Ein lokales Backup reicht, und darin ist Ludusavi sehr gut.
- **Du bereits ein Rclone-Remote hast, dem du vertraust.** Wenn dein Speicher eingerichtet ist und läuft, ist Hoards Hauptvorteil ein Einrichtungsschritt, den du längst hinter dir hast.
- **Du nur manuelle Backups per Knopfdruck im Spielmodus willst.** Beide Tools haben ein Decky-Loader-Plugin für das Steam Deck: Das von Ludusavi startet lokale Backups auf Knopfdruck, während [Hoards Decky-Plugin](/download#decky) Sync-Benachrichtigungen und einen manuellen Upload-Button zusätzlich zum automatischen Hintergrund-Sync bietet.
- **Du eine permissive Lizenz brauchst.** Ludusavi ist MIT, Hoard ist AGPL-3.0. Wenn du etwas darauf aufbauen und das Ergebnis nicht veröffentlichen willst, macht dieser Unterschied viel aus.
- **Du willst nichts laufen haben.** Hoard selbst zu hosten heißt, irgendwo einen kleinen Server am Laufen zu halten, und sei es derselbe PC. Ludusavi ist eine App, die du öffnest, wenn du sie brauchst.

## Ludusavi vs. GameSave Manager

Der andere Name, der neben Ludusavi fällt, ist **GameSave Manager**, ein altgedientes Windows-Werkzeug. Beide lösen dasselbe Problem auf unterschiedliche Weise:

- **Plattform.** Ludusavi läuft unter Windows, macOS und Linux, Steam Deck eingeschlossen. GameSave Manager nur unter Windows.
- **Lizenz.** Ludusavi ist quelloffen (MIT). GameSave Manager ist kostenlos, aber Closed Source.
- **Spielstände finden.** Ludusavi liest das Community-Manifest, das aus PCGamingWiki entsteht, rund 20.000 Spiele. GameSave Manager bringt eine eigene Datenbank mit.
- **Spielstände in die Cloud bringen.** Ludusavi kopiert seine Backups per Rclone auf ein Remote. „Sync & Link“ von GameSave Manager verschiebt einen Spielstand-Ordner in einen Cloud-Ordner wie Dropbox oder OneDrive und hinterlässt an seiner Stelle einen Link, sodass der Cloud-Client den aktiven Ordner synchronisiert.

Dieser letzte Punkt ist der, den man abwägen sollte. Ein aktiver Ordner, den ein allgemeiner Cloud-Client synchronisiert, ist genau das Setup, das einen halb geschriebenen Spielstand auf jedem PC zu einem kaputten macht; die [Syncthing-Anleitung](/guides/syncthing-game-saves) erklärt, warum. Hoard steht auf der anderen Seite dieser Linie: Es wartet nach jedem Speichern, bis der Ordner ruhig ist (und sichert beim Beenden noch einmal), lädt eine Version hoch und behält die alten.

## Von Ludusavi zu Hoard wechseln

Es gibt keinen Import, und das ist Absicht. Die Schritte:

1. **Lass deine Ludusavi-Backups genau dort, wo sie sind.** Es wird nichts migriert und nichts gelöscht. Behalte sie in den ersten Wochen als Sicherheitsnetz.
2. **Installiere Hoard und melde dich an**, oder richte es auf deinen eigenen Server.
3. **Lass es scannen.** Es liest dasselbe Manifest, die Liste der erkannten Spiele sollte dir also bekannt vorkommen.
4. **Richte Hoard nicht auf deinen Ludusavi-Backup-Ordner.** Verfolge den Ordner, in den das Spiel selbst schreibt. Ein Backup-Ordner ist eine Kopie, die sich nach Zeitplan ändert statt beim Spielen, und die Kopie einer Kopie zu synchronisieren ist der Weg, am Ende den Fortschritt von gestern wiederherzustellen. Hoard versucht das selbst zu erkennen — `hoard doctor` meldet einen verfolgten Ordner, der wie ein Backup-Spiegel aussieht — aber am einfachsten ist, ihn gar nicht erst aufzunehmen.
5. **Spiel einmal.** Beim Beenden erscheint die erste Version in der Historie.
6. **Wiederhole das am zweiten PC.** Dort anmelden, und die Versionen liegen schon bereit.

## Zwei Details, die man kennen sollte

**Steam-Spielstände liegen einen Ordner tiefer als gedacht.** Bei Steam-Spielen verfolgt Hoard `<AppID>/remote/` innerhalb von `userdata`, nicht den Ordner darüber. Der übergeordnete Ordner enthält auch `remotecache.vdf` sowie Dateien für Erfolge und Spielzeit, und die unterscheiden sich zu Recht von Rechner zu Rechner. Synchronisierst du den übergeordneten Ordner, sieht jeder Start nach einem Konflikt aus, obwohl sich kein einziger Spielstand bewegt hat. Das ist der häufigste Grund, warum ein selbstgebautes Setup zwischen Steam Deck und Desktop gegen sich selbst arbeitet.

**Versionen sind billig.** Snapshots werden per Inhalts-Hash gespeichert, unveränderte Dateien also nur einmal. Zehn Versionen eines 2 GB großen Spielstands, an dem sich zwischen den Sitzungen wenig ändert, kosten etwa 2 GB, nicht 20, und deshalb kann Hoard One die komplette Historie behalten, statt sie auszudünnen.

## Was Selbsthosten wirklich bedeutet

Genau hier liegen die meisten Vergleiche bei Hoard falsch, deshalb der Punkt im Detail. Es gibt zwei Betriebsarten, und sie unterscheiden sich wirklich:

- **Hoard One** ist die verwaltete Variante, die wir allen empfehlen: du meldest dich an, und deine Spielstände liegen auf unseren Servern in der EU.
- **Selbsthosten gehört vollständig dir.** Du betreibst `hoard-server` auf deinem eigenen PC oder NAS, und deine Stände gehen von deiner Maschine auf deine Platte. Es gibt **kein Konto bei uns, keine Telemetrie zu uns, kein Limit und kein Relay** — nichts läuft über unsere Server, weil nichts von uns im Weg steht. Wir können weder einen Spielstand noch einen Spieltitel noch eine E-Mail-Adresse sehen, schlicht weil davon nichts bei uns ankommt. Verschwände Hoard One morgen, liefe ein selbst gehostetes Setup unverändert weiter.

Dasselbe Programm, dieselbe Erkennung. Es ändert sich, wem der Speicher gehört, und eine Voreinstellung: Ein selbst gehosteter Server dünnt alte Versionen mit der Zeit aus, solange du das nicht abschaltest.

## Was solltest du wählen?

- Wähle **Ludusavi**, wenn du ein kostenloses, lokal orientiertes Backup-Tool willst und gern deine eigene Cloud mit Rclone einrichtest.
- Wähle **Hoard**, wenn Backups *und* automatische Synchronisierung über PCs einfach funktionieren sollen, mit versionierter Cloud-Historie und der Option, selbst zu hosten.

Viele beginnen mit Ludusavi für lokale Backups und wechseln zu Hoard, sobald sie dieselben Spiele auf mehr als einem Gerät spielen. Wenn das auf dich zutrifft, siehe [wie du Spielstände über PCs synchronisierst](/guides/sync-game-saves-across-pcs) oder [lade einfach Hoard herunter](/download) und melde dich an. Einen Blick auf das ganze Feld gibt der [Vergleich aller Sync-Tools](/guides/game-save-sync-comparison).

## Hinweis: Diese Tools ändern sich schnell

Tools für Spielstand-Sync entwickeln sich schnell weiter; Funktionen, unterstützte Emulatoren oder Limits auf dieser Seite können zwischen Releases veralten. Schau in die [aktuellen Hoard-Releases](https://github.com/rleeon/hoard/releases) für die neuesten Änderungen. Der schnellste Weg zu prüfen, ob Hoard zu deinem Setup passt, ist [es selbst auszuprobieren](/download): App, CLI und Server sind kostenlos und Open Source (AGPL-3.0), Hoard One Free braucht keine Karte und Self-Hosting hat keine Kontingente.

<!-- faq -->

## Häufige Fragen

### Kann ich Ludusavi und Hoard gleichzeitig nutzen?

Ja. Beide lesen dieselben Speicherorte und keines hält die Dateien geöffnet. Viele behalten Ludusavi für lokale Archiv-Backups und überlassen Hoard die Synchronisierung zwischen Geräten. Die einzige Regel: richte keines der beiden Werkzeuge auf den Backup-Ordner des anderen.

### Importiert Hoard meine Ludusavi-Backups?

Nein, und das ist Absicht. Ein Backup-Ordner ist eine Kopie, die sich nach eigenem Zeitplan ändert; ihn zu verfolgen würde einen veralteten Spiegel synchronisieren statt deines echten Spielstands. Hoard verfolgt den Ordner, in den das Spiel schreibt, und beginnt seine eigene Historie mit deiner nächsten Sitzung. Behalte das Ludusavi-Archiv als Sicherheitsnetz.

### Ist Hoard kostenlos?

Hoard One hat einen kostenlosen Tarif mit 2 GB Speicher und 3 Geräten, was für die meisten Sammlungen reicht; Pro hebt beides an. Den Server selbst zu hosten ist kostenlos und hat überhaupt kein Limit. Alles ist Open Source unter AGPL-3.0.

### Funktioniert Hoard auf dem Steam Deck?

Ja, auf dem Steam Deck und jedem Linux-Desktop, ebenso unter Windows und macOS. Das Deck ist genau der Fall, für den das `remote/`-Detail oben wichtig ist: Deck und Desktop schreiben neben demselben Spielstand unterschiedliche Dateien für Erfolge und Spielzeit.

### Brauche ich Rclone oder ein eigenes Cloud-Konto?

Nein. Das ist der wesentliche praktische Unterschied: Bei Hoard One ist der Speicher schon eingerichtet, sobald du dich anmeldest. Wenn dir der Speicher lieber selbst gehört, betreibe den Server selbst gegen einen S3-kompatiblen Bucket oder einen gewöhnlichen Ordner auf deiner eigenen Maschine.

### Sendet Selbsthosten irgendetwas an Hoard?

Nein. Im selbst gehosteten Betrieb gibt es kein Konto bei uns und keine Telemetrie zu uns: deine Spielstände, deine Nutzer und deine Logs liegen auf deinem eigenen Server und berühren unseren nie. Das ist der ganze Sinn dieses Modus, und deshalb entsteht der Server aus demselben quelloffenen Code, den wir selbst betreiben, und ist keine abgespeckte Fassung.

### Ist Ludusavi sicher?

Ja. Es ist quelloffen, weit verbreitet und kopiert lediglich Spielstand-Dateien in einen Backup-Ordner und zurück; Spieldateien rührt es nicht an. Worauf du achten solltest, gilt für jedes Backup-Werkzeug: Ein altes Backup über einen neueren Spielstand wiederherzustellen ersetzt ihn, also prüfe vorher das Datum.

### Funktioniert Ludusavi auf dem Steam Deck?

Ja. Es gibt eine Linux-Version, die du im Desktop-Modus installierst, und ein Decky-Plugin, um Backups aus dem Spielmodus auszulösen. Was es allein nicht leistet, ist, Deck und Desktop auf demselben Stand zu halten: Du sicherst auf dem einen und stellst auf dem anderen wieder her. Hoard erledigt diesen Teil automatisch über einen Hintergrunddienst, ohne dass du etwas auslösen musst. Hoard bringt außerdem ein eigenes [Decky-Loader-Plugin](/download#decky) für Benachrichtigungen im Spielmodus und manuelle Uploads mit.

### Kann Ludusavi in Google Drive oder eine andere Cloud sichern?

Ja, über Rclone: Du richtest ein Remote für Google Drive, Dropbox, OneDrive oder einen anderen von Rclone unterstützten Anbieter ein, und Ludusavi kopiert seine Backups dorthin. Bei Hoard gibt es kein Remote einzurichten, und wenn dir der Speicher gehören soll, zeigst du es auf deinen eigenen Server.

### Sichert Ludusavi automatisch?

Nicht von selbst: Es sichert, wenn du es ausführst. Du kannst es mit der Kommandozeile und einer geplanten Aufgabe automatisieren oder den Startbefehl eines Spiels umhüllen, damit beim Beenden gesichert wird. Hoard bemerkt ohne jede Umhüllung, wenn ein Spiel geschlossen wird, und sichert dann.

### Unterstützt Ludusavi Spiele außerhalb von Steam?

Ja. Das Manifest deckt Spiele von GOG, Epic, Xbox und anderen Launchern ab, dazu viele ohne Store, und du kannst eigene Einträge für Fehlendes anlegen. Hoard liest dasselbe Manifest und ergänzt einen Dateisystem-Scan für Spiele, die dort nicht stehen.
