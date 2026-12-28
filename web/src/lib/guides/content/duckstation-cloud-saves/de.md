---
title: "DuckStation Cloud-Saves: PS1-Spielstände (PC & Deck)"
description: "DuckStation hat keine Cloud-Saves. Synchronisiere PS1-Memory-Cards automatisch zwischen PC und Steam Deck mit Verlauf: Pfade, Kartentypen und Fallen."
order: 16.5
updated: 2026-12-28
---

DuckStation synchronisiert keine Spielstände von sich aus: Deine PS1-Memory-Cards bleiben lokal auf dem Gerät, auf dem du gespielt hast. [Hoard](/download) ergänzt automatischen Cloud-Sync und Versionsverlauf. Jedes Mal, wenn DuckStation auf eine Karte schreibt, sichert es deinen `memcards`-Ordner, lädt neue Karten auf andere PCs und dein Steam Deck herunter und bewahrt jede frühere Version auf.

## Wo DuckStation Spielstände speichert

DuckStation legt PlayStation-1-Memory-Cards (`.mcd`-Dateien) im Ordner `memcards` ab:

- **Windows:** `%LOCALAPPDATA%\DuckStation\memcards`. Ältere Installationen nutzen `Documents\DuckStation\memcards`, portable Builds speichern `memcards` neben der `.exe`.
- **Linux:** `~/.local/share/duckstation/memcards`.
- **Steam Deck (Flatpak):** `~/.var/app/org.duckstation.DuckStation/data/duckstation/memcards` (ältere Flatpaks teils unter `config/duckstation/memcards`). Bei EmuDeck verweist `~/Emulation/saves/duckstation` dorthin.
- **macOS:** `~/Library/Application Support/DuckStation/memcards`.

Unter **Settings → Folders** in DuckStation siehst du den aktiven Pfad. Hoard erkennt Windows, Linux und das Steam-Deck-Flatpak automatisch; bei macOS oder portablen Builds fügst du `memcards` einmal manuell hinzu.

## Karte pro Spiel vs. geteilte Karte

Unter **Settings → Memory Cards** legst du das Format für Slot 1 fest:

- **Separate Card Per Game (Title) (empfohlen):** legt pro Spiel-ID eine eigene `.mcd`-Datei an (z. B. `SLUS-00707_1.mcd`). Nur das gespielte Spiel ändert sich, Uploads bleiben winzig und der Verlauf bleibt sauber getrennt.
- **Shared Card:** speichert alle Spiele in einer gemeinsamen `shared_card_1.mcd` (128 KB).

Wichtig: **Nutze auf allen Geräten dieselbe Einstellung.** Verschiedene Kartentypen auf PC und Steam Deck führen zu unterschiedlichen Dateinamen und scheinbar leeren Karten.

## So läuft der Sync im Alltag

Spiele am PC und speichere im Spiel. Sobald sich `memcards` nicht mehr ändert, lädt Hoard die geänderten `.mcd`-Dateien komprimiert und mit SHA-256 geprüft hoch. Sobald dein Steam Deck online ist, holt Hoard die neuen Karten automatisch herunter. Beide Geräte müssen nie gleichzeitig eingeschaltet sein. Soll Hoard lieber nur beim Beenden des Spiels sichern, höchstens alle 10 Minuten oder nur, wenn du es willst? [Wähle, wann Hoard sichert](/guides/back-up-game-saves#wahle-wann-hoard-sichert).

Mit Decky Loader kannst du über [Hoards Decky-Plugin](/download#decky) sichern, jede Version wiederherstellen oder pausieren, ohne den Spielmodus zu verlassen, und du siehst, wenn ein Spielstand hoch- oder heruntergeladen wird.

## Typische Stolperfallen

- **DuckStation komplett schließen.** Hoard tauscht nie eine Karte aus, solange der Emulator offen ist, und Standby auf dem Steam Deck schließt den Prozess nicht.
- **Gleiche Spielregion verwenden.** NTSC-U (`SLUS`), PAL (`SLES`) und NTSC-J (`SLPS`) haben unterschiedliche IDs und teilen keine spielspezifischen Karten.
- **Save States sind versionsabhängig.** `savestates/` brechen oft nach Updates. Hoard synchronisiert standardmäßig echte Memory Cards; wer States will, fügt `savestates/` manuell hinzu und hält DuckStation überall auf derselben Version.

## Einrichtung

1. [Installiere Hoard](/download) auf PC und Steam Deck und melde dich bei Hoard One Free an (2 GB, 3 Geräte, ohne Karte) oder nutze [deinen eigenen Server](/guides/self-host-hoard).
2. Öffne die **Sammlung** und prüfe, ob DuckStation dabei ist. Wenn nicht oder bei einer portablen Installation, füge es unter **Einstellungen → Erkennung → Manuell überwachen** bei **Emulator** hinzu und wähle deinen Ordner `memcards`.
3. Prüfe, dass beide Geräte denselben Memory-Card-Modus nutzen.
4. Spiele, speichere im Spiel und schließe DuckStation.

## Hoard One oder eigener Server

Hoard ist kostenlos und Open Source (AGPL-3.0). **Hoard One** ist unser EU-Server mit kostenlosem 2-GB-Tarif für 3 Geräte. Mit `hoard-server` auf PC, NAS oder Raspberry Pi gibt es kein Konto bei uns, keine Telemetrie an uns und keine Kontingente. Siehe [Hoard selbst hosten](/guides/self-host-hoard) und [Emulator-Spielstände sichern](/guides/back-up-emulator-saves).

<!-- faq -->

## Häufige Fragen

### Hat DuckStation eingebaute Cloud-Saves?

Nein. DuckStation speichert Memory Cards lokal unter `memcards` ohne Sync. Hoard überwacht diesen Ordner und synchronisiert ihn automatisch mit Versionsverlauf.

### Kann ich DuckStation-Saves zwischen Windows und Steam Deck synchronisieren?

Ja. Hoard erkennt die Windows-Pfade und das Steam-Deck-Flatpak bzw. EmuDeck automatisch und führt beide in einem Verlauf zusammen.

### Separate Card Per Game oder Shared Card für den Sync?

Separate Card Per Game (Title): Jedes Spiel bekommt seine eigene `.mcd`-Datei, sodass Änderungen sauber getrennt bleiben. Wichtig ist dieselbe Einstellung auf jedem Gerät.

### Synchronisiert Hoard auch DuckStation-Save-States?

Standardmäßig nicht, weil States nach Emulator-Updates oft nicht mehr laden. Du kannst `savestates` aber manuell ergänzen, wenn überall dieselbe Version läuft.

### Funktioniert das mit DuckStation auf Android?

Derzeit nicht. Hoard läuft auf Windows, macOS, Linux und Steam Deck.
