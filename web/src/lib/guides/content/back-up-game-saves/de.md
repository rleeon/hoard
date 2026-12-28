---
title: "So sicherst du deine Spielstände automatisch"
description: "Sichere PC-Spielstände bei jedem Speichern automatisch und synchronisiere sie mit deinen anderen PCs und dem Steam Deck, mit Versionsverlauf."
order: 1
updated: 2026-12-28
---

Ein verlorener Spielstand bedeutet verlorene Stunden an Fortschritt. **Hoard** ist ein kostenloses Open-Source-Tool (AGPL-3.0), das deine PC-Spielstände automatisch bei jedem Speichern sichert, jede Datei mit SHA-256 prüft, eine vollständige Versionshistorie für den Rücksprung bereithält und alle Spielstände zwischen deinen PCs und dem Steam Deck synchronisiert.

## Was Hoard sichert (und warum automatisch besser ist als manuell)

Manuelle lokale Backup-Tools helfen nur, wenn du vor einem Absturz oder defekten Mod daran denkst, sie auszuführen, und eine Kopie auf derselben Festplatte verschwindet bei einem Laufwerksausfall mit. Hoard löst beides automatisch, auch auf einem einzelnen PC: Sein Hintergrunddienst erkennt die Speicherordner deiner Spiele und versioniert jeden Spielstand außerhalb des Geräts, entweder in **Hoard One** (unserer optionalen verwalteten EU-Cloud, empfohlen für alle und **dauerhaft kostenlos** mit 2 GB, 3 Geräten und voller Versionshistorie ohne Karte) oder auf deinem eigenen selbst gehosteten Server ohne Kontingent.

Auch wenn 2 GB auf den ersten Blick knapp klingen: Die meisten Spielstände sind nur Kilobyte bis wenige Megabyte groß, und Hoard dedupliziert jede Version per Inhalts-Hash (unveränderte Dateien werden über die gesamte Historie nur einmal gespeichert, was **10- bis 100-fach** Platz gegenüber Vollkopien spart, während zstd-Komprimierung Übertragungen beschleunigt und Self-Hosting-Speicher schlank hält). Fast alle Spieler bleiben dauerhaft unter dem 2-GB-Limit.

Um die Speicherorte zu finden, liest Hoard das PCGamingWiki-Community-Manifest (über 20.000 Spiele) und kombiniert es mit 10 Erkennungssignalen: Steam-, Epic-, GOG- und Xbox-Launcher, Proton- und Wine-Präfixe, laufende Prozesse, Dateisystem-Scan, Windows-Registry und 21 Emulator-Presets.

## Automatische Backups einrichten

1. **Lade Hoard herunter und installiere es** für Windows, macOS oder Linux von der Download-Seite.
2. Melde dich an oder richte die App auf deinen selbst gehosteten Server aus.
3. Öffne die **Sammlung**. Hoard sucht nach installierten Spielen und listet die gefundenen Stände auf.
4. Füge die Spiele hinzu, die du schützen willst. Hoard findet jeden Speicherordner automatisch; du kannst einen Pfad von Hand ergänzen, falls ein Spiel nicht erkannt wird.
5. Lass den **Automatikmodus** an. Hoard überwacht die Speicherordner und sichert sie jedes Mal, wenn ein Spiel speichert.

Ab jetzt wird jede Sitzung erfasst, ohne dass du etwas tun musst.

## Wo PC-Spiele ihre Stände wirklich ablegen

Es gibt keinen einzigen Ort, und genau deshalb existiert so ein Werkzeug. In der Praxis landet ein Spielstand an einer dieser Stellen:

- **In Steam**, unter `userdata/<UserID>/<AppID>/remote/` — dem Ordner, den Steam Cloud selbst synchronisiert.
- **`Dokumente\My Games\…`**, das Nächste, was Windows an Konvention zu bieten hat.
- **`%APPDATA%`, `%LOCALAPPDATA%` oder `LocalLow`**, wo die meisten Unity- und Unreal-Spiele schreiben.
- **`%USERPROFILE%\Saved Games`**, genutzt von einer kleineren, aber hartnäckigen Gruppe von Titeln.
- **Im Installationsordner des Spiels selbst**, wo erstaunlich viele ältere Titel weiterhin speichern.
- **Unter Linux** `~/.local/share` oder `~/.config` für native Spiele, und im Proton-Prefix — `steamapps/compatdata/<AppID>/pfx/drive_c/users/steamuser/…` — für Windows-Spiele.
- **Unter macOS** `~/Library/Application Support`.

Woher das Spiel stammt, spielt kaum eine Rolle: Titel von GOG, Epic und itch landen an derselben Handvoll Orte, denn das entscheiden Engine und Entwickler, nicht der Store.

Für einige beliebte Spiele gibt es eine eigene Seite mit den genauen Pfaden, dem Ordnerinhalt und den Fallen, die man meiden sollte: [Cyberpunk 2077](/guides/cyberpunk-2077-save-location), [Crimson Desert](/guides/crimson-desert-save-location), [Marvel's Spider-Man 2](/guides/spider-man-2-save-location), [Baldur's Gate 3](/guides/baldurs-gate-3-save-location) [Palworld](/guides/palworld-save-location), [Elden Ring](/guides/elden-ring-save-location) und [GTA 6](/guides/gta-6-save-location) — oder durchsuche [über 300 Speicherorte](/saves).

## Was gesichert wird und was nicht

Ein Speicherordner enthält selten nur Spielstände, deshalb sortiert Hoard, was es findet, auf drei Stapel:

- **Spielstanddaten** werden gesichert und wiederhergestellt. Das ist dein Fortschritt.
- **Dateien, die zu einem bestimmten Rechner gehören** — Konfiguration, Logs und Ähnliches — werden hochgeladen, damit sie Teil des Backups sind, aber nie über die Kopie eines anderen PCs geschrieben. Deine Grafikeinstellungen bleiben deine.
- **Müll** — Caches, Absturzberichte, temporäre Dateien — wird ignoriert, damit ein Backup nicht mit Dingen aufquillt, die du nie zurückhaben willst.

## Wann gesichert wird

Hoard beobachtet den Ordner und sichert ihn **jedes Mal, wenn das Spiel speichert**, auch mitten in einer Sitzung, und noch einmal beim Beenden. Halbe Dateien sichert es nie: Es wartet, bis der Ordner ein paar Sekunden ruhig ist, und wenn das Spiel eine Datei noch offen hält, wartet es auch darauf. Spiele, die ständig speichern, bekommen einen Mindestabstand zwischen den Sicherungen, damit aus einem Spieleabend nicht hundert Versionen werden.

Was von deinen anderen Rechnern kommt, läuft andersherum: Es wartet, bis du das Spiel schließt, damit sich dein Spielstand nie unter dir verändert.

Jede Sicherung ist eine Version. Snapshots werden per Inhalts-Hash gespeichert, unveränderte Dateien also nur einmal: Zehn Versionen eines 2 GB großen Stands, an dem sich zwischen den Sitzungen wenig ändert, kosten etwa 2 GB, nicht 20.

### Wähle, wann Hoard sichert

Bei jedem Speichern zu sichern ist die Voreinstellung, keine Vorschrift. Du entscheidest:

- **Jedes Mal, wenn das Spiel speichert:** die Voreinstellung. Die Kopie geht 5 Sekunden nach dem letzten Schreibvorgang hoch, und mit **Vor dem Sichern warten** in den **Einstellungen** wählst du 3 bis 15. Nach 30 Sekunden geht sie auch dann hoch, wenn das Spiel gar nicht aufhört zu schreiben. Ein Spiel, das ununterbrochen automatisch speichert, pendelt sich bei einer Version pro Minute ein.
- **Nur beim Beenden des Spiels:** **Beim Beenden des Spiels sichern** in den **Einstellungen** gilt für alle Spiele, und jedes Spiel kann davon abweichen. Sehr lange Sitzungen bekommen trotzdem alle vier Stunden eine Sicherheitskopie, und wenn Hoard nicht sieht, dass das Spiel läuft, sichert es bei jedem Speichern.
- **In Abständen:** Auf der Seite des Spiels macht die Voreinstellung **Datensparmodus** höchstens alle 10 Minuten ein Backup, **Kurze Sitzung** höchstens alle 30 Sekunden.
- **Nur wenn du es willst:** Mit **Alles manuell** in den **Einstellungen** wird nichts von allein hoch- oder heruntergeladen. Du drückst **Jetzt sichern**, und dieser Knopf funktioniert in jedem Modus.
- **Nach deinem eigenen Zeitplan:** `hoard backup <save-id>` sichert ein Spiel vom Terminal aus, also können cron oder die Windows-Aufgabenplanung es so oft ausführen, wie du möchtest. `hoard saves` zeigt die IDs.

## Und synchron auf jedem Gerät

Ein Backup rettet dich schon vor einer beschädigten Datei. Spielst du auf mehr als einem Gerät, werden dieselben Backups auch zum Sync: Installiere Hoard mit demselben Konto auf deinen anderen PCs oder einem Steam Deck, und Hoard ordnet jedes Spiel geräteübergreifend zu. Hörst du auf einem auf, wartet der neueste Spielstand schon auf dem nächsten. Mehr unter [Spielstände zwischen mehreren PCs synchronisieren](/guides/sync-game-saves-across-pcs) und [zwischen Steam Deck und PC](/guides/sync-saves-steam-deck-pc).

## Sichern ohne unsere Server

Wenn du lieber niemandes Cloud nutzt, betreibe `hoard-server` selbst und richte die App darauf. Deine Stände gehen von deinem PC auf deine Platte: kein Konto bei uns, keine Telemetrie zu uns, und nichts, was über unsere Server läuft. Siehe [wie du Hoard selbst hostest](/guides/self-host-hoard).

## Tipp: Prüfe deine Historie

Öffne den Reiter **Versionen** eines Spiels, um jedes Backup mit Datum und Größe zu sehen. Von dort kannst du jede frühere Version mit einem Klick wiederherstellen. Deine Stände werden verschlüsselt übertragen, in der EU gespeichert, und du kannst sie jederzeit exportieren oder löschen.

Du willst sehen, wie Hoard im Vergleich zu manuellen Backup-Tools abschneidet? Lies unseren [vollständigen Vergleich für Spielstand-Backups und Sync](/guides/game-save-sync-comparison) oder den direkten Vergleich [Hoard gegen Ludusavi](/guides/ludusavi-alternative).

<!-- faq -->

## Häufige Fragen

### Ist Hoard für Spielstand-Backups kostenlos, und reichen 2 GB?

Ja. Desktop-App, CLI, Decky-Plugin und Server sind 100 % kostenlos und Open Source (AGPL-3.0). Das verwaltete Cloud-Backup (**Hoard One**) ist optional, empfohlen damit du nichts einrichten musst, und umfasst **2 GB, 3 Geräte und volle Versionshistorie kostenlos** (ohne Karte), etwas das kein anderes Open-Source-Tool direkt anbietet. Da normale Spielstände klein sind und Hoard unveränderte Dateien über alle Versionen dedupliziert (**10- bis 100-fach** weniger Platz gegenüber Vollkopien, plus zstd-Komprimierung bei Übertragungen und Self-Hosting), stoßen die meisten Spieler nie an 2 GB. Pro (1,99 €/Monat, 100 GB, unbegrenzte Geräte) ist rein optional, und Self-Hosting hat keinerlei Grenzen.

### Sichert Hoard, während ich spiele?

Ja. Jedes Mal, wenn das Spiel einen Spielstand fertig geschrieben hat und der Ordner ein paar Sekunden ruhig ist, sichert Hoard ihn, und noch einmal beim Beenden. Eine halb geschriebene Datei lädt es nie hoch, und Spielstände von deinen anderen Rechnern warten, bis du das Spiel schließt. Soll Hoard lieber nur beim Beenden des Spiels sichern, höchstens alle 10 Minuten oder nur, wenn du es willst? [Wähle, wann Hoard sichert](/guides/back-up-game-saves#wahle-wann-hoard-sichert).

### Wie viel Platz brauchen meine Spielstände?

Weniger als gedacht. Versionen werden per Inhalts-Hash dedupliziert, neuen Platz belegt also nur, was sich zwischen zwei Sitzungen wirklich geändert hat — die meisten Sammlungen passen bequem in ein paar Gigabyte.

### Was, wenn eines meiner Spiele nicht erkannt wird?

Richte Hoard von Hand auf den Ordner, dann verfolgt es ihn wie jeden anderen. Die Erkennung deckt Tausende Titel ab, aber ein Spiel, das an einer ungewöhnlichen Stelle speichert oder das du von Hand installiert hast, braucht manchmal den Hinweis.

### Sichert es auch meine Mods?

Hoard verfolgt den Speicherordner, Mods an anderer Stelle sind also nicht Teil des Backups. Das ist Absicht: Mods sind groß, sie lassen sich neu herunterladen, und ein zwischen Rechnern synchronisierter Mod-Ordner schafft mehr Probleme, als er löst.

### Ändert Selbsthosten etwas an den Backups?

Kaum. Gleiche Erkennung, gleiche automatische Sicherung. Der einzige Unterschied ist eine Voreinstellung: Ein selbst gehosteter Server dünnt alte Versionen mit der Zeit aus, was du in seiner Konfiguration abschalten kannst.
