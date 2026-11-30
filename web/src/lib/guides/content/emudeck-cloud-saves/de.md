---
title: "EmuDeck Cloud-Saves: Steam Deck & PC Emulatoren syncen"
description: "Synchronisiere EmuDeck-Spielstände automatisch zwischen Steam Deck und PC mit Verlauf: ~/Emulation/saves-Pfade, Hoards Decky-Plugin und Einrichtung."
order: 14.5
updated: 2026-11-30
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

## EmuDeck CloudSync vs. Hoard

EmuDeck bietet CloudSync über Rclone für Google Drive, OneDrive oder Dropbox. Das spiegelt jedoch nur den letzten Stand: Ein beschädigter Spielstand überschreibt die gute Kopie auf dem anderen Gerät ohne Verlauf.

Hoard kennt 21 Emulator-Presets unter Windows, Linux, macOS und Steam Deck (Flatpak und EmuDeck), verknüpft die unterschiedlichen Pfade beider Systeme, behält **jede Version dedupliert per Content-Hash** und prüft jede Datei mit SHA-256.

## Hoard mit EmuDeck und Decky einrichten

1. Wechsle auf dem Steam Deck in den **Desktop-Modus**, öffne [die Download-Seite](/download) und starte **Hoard Setup** für Linux. Alles landet im Home-Ordner und überlebt SteamOS-Updates.
2. Melde dich bei **Hoard One Free** an (2 GB, 3 Geräte, ohne Karte) oder verbinde [deinen eigenen Server](/guides/self-host-hoard).
3. Öffne die **Bibliothek** und aktiviere deine Emulatoren (bei microSD-Installation den jeweiligen Save-Ordner einmal angeben).
4. Optional: Installiere [Hoards Decky-Plugin](/download#decky) für Sync-Benachrichtigungen und manuellen Upload im Spielmodus.
5. Installiere Hoard mit demselben Konto auf dem PC und aktiviere dieselben Emulatoren.
6. Zurück in den Spielmodus — `hoardd` läuft automatisch im Hintergrund.

## Typische Stolperfallen

- **Nicht zwei Sync-Tools parallel laufen lassen:** Deaktiviere EmuDeck CloudSync für Ordner, die Hoard übernimmt.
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

Ja. Der Sync läuft auch ohne Plugin im Spielmodus, und [Hoards Decky-Plugin](/download#decky) ergänzt Benachrichtigungen für Uploads, Wiederherstellungen und Fehler sowie einen manuellen Upload-Button.

### Kann ich EmuDeck-Saves mit einem Windows-PC synchronisieren?

Ja. Hoard ordnet denselben Emulator zwischen Steam Deck (EmuDeck/Flatpak) und Windows automatisch einander zu.

### Sollte EmuDeck CloudSync neben Hoard aktiv bleiben?

Nein. Nutze pro Emulator-Ordner nur ein Sync-Tool, damit sich zwei Dienste nicht gegenseitig überschreiben.

### Synchronisiert Hoard auch Save States aus EmuDeck?

Standardmäßig synchronisiert Hoard echte Saves und Memory Cards, weil States zwischen Emulator-Versionen oft brechen. Für RetroArch gibt es ein separates States-Preset; andere States-Ordner kannst du bei gleicher Emulator-Version manuell ergänzen.
