---
title: "GTA 6 Speicherort & PC-Backup (PS5, Xbox & PC)"
description: "Wo GTA 6 Spielstände auf PS5 und Xbox liegen, erwartete PC-Pfade und wie du jeden eigenständigen oder eigenen GTA-6-PC-Ordner mit Hoard sicherst."
order: 25
updated: 2026-12-23
---

GTA 6 ist derzeit **nur für Konsolen (PS5 und Xbox Series X|S)** erschienen; ein offizielles PC-Datum hat Rockstar noch nicht genannt. Auf Konsolen liegen Spielstände im geschlossenen System der Konsole und ihrer Cloud, nicht in einem zugänglichen Ordner. Unten findest du die Konsolen-Speicherorte, die wahrscheinlichen PC-Pfade nach Rockstars bisherigen PC-Spielen und wie du **jeden eigenständigen, noch nicht gelisteten oder eigenen PC-Spielstandordner** automatisch mit [Hoard](/download) sicherst und synchronisierst.

## Wo GTA 6 Spielstände auf Konsolen speichert

- **PS5:** auf dem internen Speicher der Konsole. Mit PlayStation Plus lädt die PS5 Spielstände zusätzlich automatisch in die PlayStation-Cloud hoch. Ohne Abo bleibt die einzige Kopie auf der Konsole.
- **Xbox Series X|S:** auf der Konsole und automatisch über dein Microsoft-Konto in der Xbox-Cloud, kostenlos und ohne Abo.

Beide sind vom PC aus nicht als normale Ordner erreichbar. Eine PS5 kann die gesamte Konsole samt Spielständen auf USB sichern, aber dieses Backup lässt sich nur auf einer PS5 wiederherstellen.

## Wo PC-Spielstände von GTA 6 voraussichtlich landen

Rockstars jüngste PC-Spiele nutzen alle dieselbe Struktur unter `Documents\Rockstar Games`:

- **GTA V Legacy:** `%USERPROFILE%\Documents\Rockstar Games\GTA V\Profiles\<Profil-ID>`
- **GTA V Enhanced:** `%USERPROFILE%\Documents\Rockstar Games\GTAV Enhanced\Profiles\<Profil-ID>`
- **Red Dead Redemption 2:** `%USERPROFILE%\Documents\Rockstar Games\Red Dead Redemption 2\Profiles\<Profil-ID>`

Jedes Konto erhält einen eigenen Unterordner unter `Profiles\<Profil-ID>`. Nach diesem Muster dürfte eine offizielle PC-Version in `Documents\Rockstar Games\<Spielname>\Profiles\<Profil-ID>` speichern, **bestätigt ist das aber noch nicht**. Sobald die PC-Version erscheint, aktualisieren wir diese Seite.

Achtung bei OneDrive: Leitet Windows `Documents` in OneDrive um, wandert `Rockstar Games` nach `%USERPROFILE%\OneDrive\Documents\Rockstar Games`, wo OneDrive aktive Spielstände blockieren oder überschreiben kann. Siehe [OneDrive und Spielstände](/guides/onedrive-game-saves).

## GTA 6 Spielstände am PC sichern und synchronisieren (jeder Ordner)

Hoard ist weder auf Steam Cloud noch auf den Rockstar Games Launcher oder einen Eintrag in der Community-Datenbank angewiesen. Es arbeitet direkt auf **lokalen Ordnern auf der Festplatte** und schützt daher jede eigenständige, Nicht-Steam- oder benutzerdefinierte PC-Installation sofort.

So sicherst du einen nicht gelisteten oder eigenen PC-Spielstandordner:

1. **Aktiven Speicherordner finden.** Prüfe `Documents\Rockstar Games`, `%APPDATA%`, `%LOCALAPPDATA%`, `%USERPROFILE%\Saved Games` oder den Installationsordner des Spiels. Am sichersten findest du ihn, indem du im Spiel speicherst, es schließt und im Windows-Explorer unter `C:\Users\<Name>` nach `datemodified:today` suchst (unter Linux/Steam Deck: `find ~ -type f -mmin -5 -not -path '*/.cache/*'`). Siehe [wo PC-Spielstände gespeichert werden](/guides/where-are-pc-game-saves-stored).
2. **Ordner manuell in Hoard hinzufügen.** [Lade Hoard herunter](/download) (Windows, Linux, macOS oder Steam Deck), melde dich bei Hoard One Free an (2 GB, 3 Geräte, ohne Karte) oder nutze [deinen eigenen Server](/guides/self-host-hoard), öffne die **Bibliothek** und füge den Ordner einmal als eigenes Spiel hinzu.
3. **Mit automatischem Verlauf spielen.** Bei jedem Speichern und beim Beenden erstellt Hoard einen mit SHA-256 geprüften, deduplierten Snapshot. Beschädigt ein Absturz den Spielstand, stellst du mit einem Klick die vorherige Version wieder her oder synchronisierst den Ordner auf einen zweiten PC oder ein Steam Deck.

Soll Hoard lieber nur beim Beenden des Spiels sichern, höchstens alle 10 Minuten oder nur, wenn du es willst? [Wähle, wann Hoard sichert](/guides/back-up-game-saves#wahle-wann-hoard-sichert).

Weitere Infos zu Installationen ohne Store findest du unter [Nicht-Steam-Spielstände synchronisieren](/guides/non-steam-game-saves).

## Rockstars eigene PC-Cloud

Bei GTA V und Red Dead Redemption 2 läuft die Cloud-Synchronisierung am PC über den Rockstar Games Launcher statt über Steam Cloud, auch bei Steam-Versionen. Wie Steam Cloud speichert sie nur den letzten Stand ohne Verlauf. Mit Hoard zusätzlich erhältst du jede ältere Version zum Zurückspringen.

## Spielst du bis dahin GTA V oder Red Dead Redemption 2 am PC?

Beide gibt es schon für den PC, und beide stehen in der Community-Datenbank für Spielstände, die Hoard nutzt. Du musst also keinen Ordner angeben: Hoard findet den Ordner `Profiles` von selbst. Der Launcher von Rockstar behält nur die letzte Kopie, deshalb bringt dich nach einem Absturz oder einem schlechten Mod erst der Verlauf zum Stand von gestern zurück. Eingerichtet wird es wie bei jedem anderen Spiel: siehe [Spielstände sichern](/guides/back-up-game-saves) und [Spielstände zwischen PCs synchronisieren](/guides/sync-game-saves-across-pcs).

## Kann Hoard Konsolen-Spielstände sichern?

Nicht auf PS5 oder Xbox. Hoard arbeitet mit lokalen Dateien auf Windows, macOS, Linux und Steam Deck.

<!-- faq -->

## Häufige Fragen

### Ist GTA 6 schon für PC erschienen?

Offiziell noch nicht. GTA 6 ist zuerst auf PS5 und Xbox Series X|S erschienen, ein offizielles PC-Datum steht noch aus.

### Wo liegen GTA-6-Spielstände auf PS5 und Xbox?

Auf der PS5 auf der Konsole und bei aktivem PlayStation Plus zusätzlich in der PS-Cloud. Auf Xbox Series X|S lokal und automatisch kostenlos in der Xbox-Cloud.

### Kann Hoard GTA-6-PC-Spielstände sichern, wenn das Spiel noch nicht in der Datenbank ist oder keinen Launcher nutzt?

Ja. Hoard überwacht jeden lokalen Ordner auf der Festplatte ohne Steam- oder Rockstar-Launcher-Anbindung. Füge den Ordner einmal manuell hinzu, und Hoard sichert jeden Spielstand mit Verlauf, schützt gegen defekte Dateien nach Abstürzen und synchronisiert zwischen PCs und Steam Deck.

### Was passiert, wenn ein Spiel nur einen Autosave hat und abstürzt?

Hoard speichert jeden Schreibvorgang als eigene, deduplierte Version im Verlauf, auch wenn das Spiel selbst immer dieselbe Datei überschreibt. Nach einem Absturz kannst du jede frühere Version wiederherstellen.

### Enthält der Speicherordner Online-Fortschritte?

Bei Rockstars PC-Spielen (GTA Online und Red Dead Online) liegen Online-Daten auf Rockstars Servern, nicht im lokalen Ordner; lokale Backups betreffen daher nur den Story-Modus.
