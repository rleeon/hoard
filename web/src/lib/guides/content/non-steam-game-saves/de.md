---
title: "Nicht-Steam-Spielstände syncen: Heroic, Lutris & Deck"
description: "Wo Nicht-Steam-, Heroic-, Lutris-, DRM-freie und eigene PC-Spiele auf Windows und Steam Deck speichern und wie Hoard sie automatisch synchronisiert."
order: 11.5
updated: 2026-12-28
---

Steam Cloud funktioniert nur für auf Steam gekaufte Spiele, bei denen der Entwickler es aktiviert hat. Alles andere — GOG-Offline-Installer, itch.io-Titel, Spiele über Heroic, Lutris oder Bottles, Nicht-Steam-Verknüpfungen auf dem Steam Deck und eigenständige PC-Installationen — hat überhaupt keine Steam Cloud. [Hoard](/download) arbeitet direkt auf lokalen Ordnern, erkennt Tausende Nicht-Steam-Titel automatisch und sichert jeden eigenen Ordner per Mausklick mit vollem Versionsverlauf.

## Wo Nicht-Steam-Spiele ihre Spielstände ablegen

Meist nutzen sie dieselben Windows-Pfade, unter Linux oder Steam Deck jedoch in einem Wine- oder Proton-Präfix:

| Umgebung | Typischer Speicherort |
|---|---|
| **Windows (DRM-frei, itch.io, eigenständig)** | `Documents\My Games`, `%USERPROFILE%\Saved Games`, `%APPDATA%`, `%LOCALAPPDATA%`, `AppData\LocalLow` oder der Spielordner |
| **Steam Deck (Nicht-Steam-Spiel)** | `~/.local/share/Steam/steamapps/compatdata/<10-stellige ID>/pfx/drive_c/users/steamuser/...` |
| **Heroic (Epic, GOG, Amazon auf Linux/Deck)** | `~/Games/Heroic/Prefixes/default/<Spiel>/pfx/drive_c/users/steamuser/...` (oder `drive_c/users/<Name>/`) |
| **Lutris** | `~/Games/<Spiel>/drive_c/users/<Name>/...` |
| **Bottles** | `~/.var/app/com.usebottles.bottles/data/bottles/bottles/<Bottle>/drive_c/users/<Name>/...` |

Zwei typische Fallen auf dem Steam Deck:

- **Zufällige Präfix-IDs:** Nicht-Steam-Verknüpfungen bekommen eine 10-stellige Nummer unter `compatdata/`. Entfernst du den Eintrag aus Steam, kann das gesamte Präfix samt Spielständen gelöscht werden.
- **Unbekannte oder eigenständige Builds:** Auch Spiele ohne Eintrag in einer Datenbank schreiben normale Dateien auf die Platte.

## Jeden Spielstandordner in 60 Sekunden finden

1. Spiel starten, speichern und sauber schließen.
2. **Windows:** Im Explorer in `C:\Users\<Name>` nach `datemodified:today` suchen und nach Änderungsdatum sortieren (auch den Spielordner prüfen).
3. **Linux / Steam Deck:** `find ~ -type f -mmin -5 -not -path '*/.cache/*'` im Terminal zeigt sofort die geänderten Dateien.

Mehr Details findest du unter [wo PC-Spielstände gespeichert werden](/guides/where-are-pc-game-saves-stored).

## Nicht-Steam-Spiele mit Hoard sichern und synchronisieren

1. [Installiere Hoard](/download) auf PC und Steam Deck und melde dich bei **Hoard One Free** an (2 GB, 3 Geräte, ohne Karte) oder nutze [deinen eigenen Server](/guides/self-host-hoard).
2. Öffne die **Sammlung**: Hoard scannt die Community-Datenbank (20.000+ Spiele) sowie Heroic-, Lutris-, Bottles- und Proton-Präfixe sowie zu Steam hinzugefügte Nicht-Steam-Verknüpfungen.
3. Für eigenständige oder nicht gelistete Spiele **fügst du den Ordner einmal manuell hinzu**.
4. Spiele wie gewohnt: Hoard sichert jeden Spielstand mit SHA-256-Prüfung, Deduplizierung und Verlauf, ohne je in ein laufendes Spiel zu schreiben.

Soll Hoard lieber nur beim Beenden des Spiels sichern, höchstens alle 10 Minuten oder nur, wenn du es willst? [Wähle, wann Hoard sichert](/guides/back-up-game-saves#wahle-wann-hoard-sichert).

Auf dem Steam Deck läuft `hoardd` im Hintergrund im Spielmodus, und mit [Hoards Decky-Plugin](/download#decky) sicherst du dort, stellst jede Version wieder her, pausierst und suchst neue Spiele, mit einer Meldung, wenn ein Spielstand hoch- oder heruntergeladen wird oder etwas fehlschlägt.

## Hoard One oder eigener Server

Hoard ist kostenlos und Open Source (AGPL-3.0): **Hoard One** (EU-Server, 2 GB und 3 Geräte gratis) oder `hoard-server` auf PC, NAS oder Raspberry Pi ohne Konto bei uns, ohne Telemetrie an uns und ohne Kontingent. Siehe [Hoard selbst hosten](/guides/self-host-hoard).

<!-- faq -->

## Häufige Fragen

### Funktioniert Steam Cloud für Nicht-Steam-Spiele?

Nein. Ein Nicht-Steam-Eintrag erstellt nur eine Verknüpfung und ein Proton-Präfix; Steam lädt dessen Spielstände nicht in die Cloud hoch.

### Was passiert beim Entfernen eines Nicht-Steam-Spiels auf dem Steam Deck?

Steam kann das zugehörige `compatdata/<10-stellige ID>`-Präfix samt Spielständen löschen. Mit Hoard bleibt jede Version vorher gesichert.

### Kann Hoard ein Spiel synchronisieren, das in keiner Datenbank steht?

Ja. Hoard überwacht jeden lokalen Ordner auf der Festplatte ohne Launcher-Bindung — mit automatischen Snapshots, Rollback nach Abstürzen und Geräte-Sync.

### Kann ich zwischen Windows und Heroic oder Lutris auf dem Steam Deck synchronisieren?

Ja. Hoard verknüpft den Windows-Ordner auf dem Desktop mit dem entsprechenden Proton- oder Wine-Präfix auf dem Steam Deck in einem gemeinsamen Verlauf.

### Woran erkennt Hoard, dass ein Spiel unter Proton oder Wine noch läuft?

An der `.exe` des Spiels selbst. Unter Proton und Wine zeigt das System jedes Windows-Spiel als Wine an, deshalb sucht Hoard die ausführbare Datei des Spiels unter den Dateien, die Wine geladen hat, und erkennt sie wie jedes andere Spiel. So wartet ein Spielstand von einem anderen Gerät, bis du das Spiel beendest, und beim Beenden sichert Hoard noch einmal.

### Überschreibt Hoard Grafikeinstellungen zwischen PC und Deck?

Standardmäßig sichert Hoard Einstellungsdateien mit, überschreibt sie aber beim Wiederherstellen auf einer anderen Maschine nicht.
