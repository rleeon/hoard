---
title: "EmuDeck Cloud-Saves: Steam Deck & PC Emulatoren syncen"
description: "Synchronisiere EmuDeck-Spielstände automatisch zwischen Steam Deck und PC mit Verlauf: ~/Emulation/saves-Pfade, Hoards Decky-Plugin und Einrichtung."
order: 14.5
updated: 2026-12-28
---

EmuDeck richtet Emulatoren auf dem Steam Deck ein und sammelt ihre Spielstände unter `~/Emulation/saves/`. Diese Spielstände aber zuverlässig mit einem Windows- oder Linux-PC abzugleichen — samt echtem Versionsverlauf — ist eine eigene Aufgabe. [Hoard](/download) sichert und synchronisiert EmuDeck-Emulatoren automatisch im Hintergrund aus dem Spielmodus heraus, bringt ein [Decky-Loader-Plugin](/download#decky) mit und ordnet Deck-Ordner direkt denselben Emulatoren auf dem PC zu.

## Wie EmuDeck Spielstände ablegt

EmuDeck legt pro Emulator einen Ordner unter `~/Emulation/saves/` an (oder `<microSD>/Emulation/saves/` auf SD-Karte). Meist sind es symbolische Links in die jeweiligen Flatpak-Verzeichnisse (`~/.var/app/<id>/...`), während RetroArch direkt nach `~/Emulation/saves/retroarch/saves` schreibt.

Typische EmuDeck-Pfade:

- **RetroArch:** `~/Emulation/saves/retroarch/saves` (und `states`)
- **PCSX2 (PS2):** `~/Emulation/saves/pcsx2/saves`
- **Dolphin (GameCube / Wii):** `~/Emulation/saves/dolphin/GC` und `Wii`
- **DuckStation (PS1):** `~/Emulation/saves/duckstation/saves`
- **PPSSPP (PSP):** `~/Emulation/saves/ppsspp/saves`
- **RPCS3 (PS3):** `~/Emulation/saves/rpcs3/saves`
- **Cemu (Wii U):** `~/Emulation/saves/cemu/saves`

## EmuDeck-Spielstände von Hand sichern

`~/Emulation/saves` auf einen USB-Stick zu kopieren sieht nach einem Backup aus, ist aber vielleicht keins: Wo ein Ordner nur eine Verknüpfung ist, kopierst du womöglich die Verknüpfung und nicht die Spielstände dahinter. Das eigene Wiki von EmuDeck warnt davor.

Um die echten Dateien zu bekommen, schließ deine Emulatoren, wechsle in den **Desktop-Modus**, öffne Konsole und leg ein Archiv an, das den Verknüpfungen folgt:

```
tar -chzf ~/emudeck-saves.tar.gz -C ~/Emulation saves
```

Das `h` sorgt dafür, dass den Verknüpfungen gefolgt wird. Liegt EmuDeck auf einer microSD-Karte, ersetze `~/Emulation` durch den Ordner auf der Karte. Eine Warnung über eine fehlende Datei bedeutet meist eine Verknüpfung zu einem Emulator, den du nicht installiert hast; der Rest wird trotzdem kopiert. Bring `emudeck-saves.tar.gz` danach an einen Ort, der nicht das Deck ist.

Damit hast du eine Kopie von einem Tag. Für eine neue Version nach jedem Speichern überlass es Hoard. Soll Hoard lieber nur beim Beenden des Spiels sichern, höchstens alle 10 Minuten oder nur, wenn du es willst? [Wähle, wann Hoard sichert](/guides/back-up-game-saves#wahle-wann-hoard-sichert).

## EmuDeck CloudSync vs. Hoard

EmuDeck bietet CloudSync über Rclone für Google Drive, OneDrive oder Dropbox. Das spiegelt jedoch nur den letzten Stand: Ein beschädigter Spielstand überschreibt die gute Kopie auf dem anderen Gerät ohne Verlauf.

Hoard kennt 21 Emulator-Presets unter Windows, Linux, macOS und Steam Deck (Flatpak und EmuDeck), verknüpft die unterschiedlichen Pfade beider Systeme, behält **jede Version dedupliert per Content-Hash** und prüft jede Datei mit SHA-256.

## Hoard mit EmuDeck und Decky einrichten

1. Wechsle auf dem Steam Deck in den **Desktop-Modus**, öffne [die Download-Seite](/download) und starte **Hoard Setup** für Linux. Alles landet im Home-Ordner und überlebt SteamOS-Updates.
2. Melde dich bei **Hoard One Free** an (2 GB, 3 Geräte, ohne Karte) oder verbinde [deinen eigenen Server](/guides/self-host-hoard).
3. Öffne die **Sammlung**: Hoard erkennt installierte Emulatoren selbst. Liegt EmuDeck auf einer microSD-Karte, gib den Save-Ordner jedes Emulators einmal unter **Einstellungen → Erkennung → Manuell überwachen** an.
4. Optional: Installiere [Hoards Decky-Plugin](/download#decky), um im Spielmodus zu sichern, jede Version wiederherzustellen, zu pausieren und neue Spiele zu suchen, mit einer Meldung bei jedem Upload, jeder Wiederherstellung und jedem Fehler.
5. Installiere Hoard mit demselben Konto auf dem PC und aktiviere dieselben Emulatoren.
6. Zurück in den Spielmodus — `hoardd` läuft automatisch im Hintergrund.

## Typische Stolperfallen

- **Nicht zwei Sync-Tools parallel laufen lassen:** Deaktiviere EmuDeck CloudSync für Ordner, die Hoard übernimmt.
- **Den Ordner mit den Spielständen hinzufügen, nicht den darüber:** `~/Emulation/saves/retroarch` enthält nur Verknüpfungen, und Hoard folgt keinen Verknüpfungen in einem Ordner. Füge stattdessen `~/Emulation/saves/retroarch/saves` hinzu. Was Hoard selbst erkennt, zeigt schon auf die richtige Stelle.
- **Emulator schließen statt nur Standby:** Erst beim Beenden erstellt Hoard den finalen Snapshot.
- **Gleiche Memory-Card-Einstellungen:** Nutze auf PC und Deck denselben Modus in [PCSX2](/guides/pcsx2-cloud-saves), [Dolphin](/guides/dolphin-cloud-saves) und [DuckStation](/guides/duckstation-cloud-saves).
- **microSD-Karten:** Fehlt die Karte, wartet Hoard sicher ab, statt in einen leeren Pfad zu schreiben.

## Hoard One oder eigener Server

Hoard ist kostenlos und Open Source (AGPL-3.0). Nutze **Hoard One** (EU-Server, 2 GB und 3 Geräte gratis) oder betreibe `hoard-server` auf PC, NAS oder Raspberry Pi ohne Konto bei uns, ohne Telemetrie an uns und ohne Kontingent. Siehe [Hoard selbst hosten](/guides/self-host-hoard) und [Steam Deck & PC synchronisieren](/guides/sync-saves-steam-deck-pc).

<!-- faq -->

## Häufige Fragen

### Funktioniert Hoard mit EmuDeck auf einer microSD-Karte?

Ja. Gib die Save-Ordner auf der Karte einmal in Hoard an. Ist die Karte nicht eingelegt, pausiert Hoard diesen Ordner, bis sie wieder da ist.

### Gibt es ein Decky-Loader-Plugin für Hoard?

Ja. Der Sync läuft auch ohne Plugin im Spielmodus, und [Hoards Decky-Plugin](/download#decky) ergänzt die Liste deiner Spiele mit dem Stand jedes einzelnen: sichern, jede Version wiederherstellen, pausieren, neue suchen und eine Meldung bei jedem Upload, jeder Wiederherstellung und jedem Fehler.

### Kann ich EmuDeck-Saves mit einem Windows-PC synchronisieren?

Ja. Hoard ordnet denselben Emulator zwischen Steam Deck (EmuDeck/Flatpak) und Windows automatisch einander zu.

### Sollte EmuDeck CloudSync neben Hoard aktiv bleiben?

Nein. Nutze pro Emulator-Ordner nur ein Sync-Tool, damit sich zwei Dienste nicht gegenseitig überschreiben.

### Synchronisiert Hoard auch Save States aus EmuDeck?

Standardmäßig synchronisiert Hoard echte Saves und Memory Cards, weil States zwischen Emulator-Versionen oft brechen. Für RetroArch gibt es ein separates States-Preset; andere States-Ordner kannst du bei gleicher Emulator-Version manuell ergänzen.
