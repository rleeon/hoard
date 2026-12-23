---
title: "Baldur's Gate 3: Speicherort der Spielstände (PC & Steam Deck)"
description: "Wo Baldur's Gate 3 seine Spielstände unter Windows, Steam Deck und Mac ablegt, was Spielstand und was Mods sind, der Ehrenmodus, Backup und Sync."
order: 23
updated: 2026-12-23
---

Unter Windows legt Baldur's Gate 3 seine Spielstände in `%LOCALAPPDATA%\Larian Studios\Baldur's Gate 3\PlayerProfiles\Public\Savegames\Story` ab, ein Ordner pro Spielstand. Diesen Pfad nennt Larian in der eigenen Support-FAQ. Darunter findest du die Pfade für Steam Deck und Mac, was neben den Spielständen liegt, den Ehrenmodus und wie du alles gesichert und zwischen PC und Steam Deck synchron hältst.

## Wo Baldur's Gate 3 seine Spielstände ablegt

- **Windows:** `%LOCALAPPDATA%\Larian Studios\Baldur's Gate 3\PlayerProfiles\Public\Savegames\Story`
- **Steam Deck** (native Version, Standard seit September 2025): `~/.local/share/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`
- **Steam Deck mit Proton und andere Linux-PCs:** `~/.local/share/Steam/steamapps/compatdata/1086940/pfx/drive_c/users/steamuser/AppData/Local/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`
- **Mac:** `~/Documents/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`

Seit Hotfix 34 im September 2025 läuft auf dem Steam Deck eine native Version des Spiels, die außerhalb von Proton speichert, im ersten Ordner oben. Larian unterstützt diese Version nur auf dem Steam Deck: Andere Linux-PCs spielen weiter die Windows-Version über Proton, mit den Spielständen im Proton-Präfix, das Steam dafür anlegt; `1086940` ist die Steam-App-ID des Spiels. Spielstände von vor dem Wechsel bleiben in diesem Präfix. Mit Steam Cloud landen die neuesten von selbst im neuen Ordner; ohne kopierst du den Ordner `Savegames` einmal im Desktop-Modus hinüber. Ist das Spiel auf der microSD-Karte installiert, liegt der `compatdata`-Ordner dieses Präfixes auf der Karte.

## Was Spielstand ist und was nicht

Jeder Spielstand ist **ein Ordner** in `Story` mit einer `.lsv`-Datei und einem Vorschaubild. Alles drumherum ist etwas anderes:

- **`Mods`** (unter `Baldur's Gate 3`) enthält die Mod-Dateien.
- **`modsettings.lsx`** (unter `PlayerProfiles\Public`) ist die Liste der aktiven Mods und ihre Ladereihenfolge.
- **Einstellungen** wie Grafik und Steuerung sind Konfigurationsdateien neben dem Profil, kein Teil eines Spielstands.

Die Falle sind die Mods. Ein mit Mods erstellter Spielstand erwartet beim Laden dieselben aktiven Mods. Nimmst du einen gemoddeten Spielstand auf einen anderen PC mit, nimm die Mod-Liste mit, sonst warnt das Spiel vor fehlenden Mods und der Spielstand lädt womöglich nicht wie erwartet.

## Wie groß die Spielstände von Baldur's Gate 3 werden

Ein einzelner Spielstand ist klein genug. Der Haken: Jeder Spielstand, den du behältst, ob manuell, schnell oder automatisch gespeichert, ist ein weiterer Ordner in `Story`, und in einer langen Kampagne sammeln sie sich an. Es kommt oft vor, dass der Ordner `Story` 1 GB überschreitet, manche erreichen mehrere.

Um ihn zu verkleinern, lösche Spielstände, die du nie wieder lädst, im Ladebildschirm des Spiels, oder lösche ihre Ordner in `Story` bei geschlossenem Spiel. Behalte die neuesten und jeden, zu dem du vor einer großen Entscheidung zurückwillst.

## Der Ehrenmodus

Der Ehrenmodus hat einen einzigen Spielstand, den das Spiel beim Spielen überschreibt, und fällt deine Gruppe, ist der Ehrendurchlauf vorbei (du kannst im benutzerdefinierten Modus weiterspielen, ohne die Ehre). Diesen Spielstand zu sichern ist deine Entscheidung: Eine Kopie vor einem schweren Kampf ist technisch ein Weg zurück, und manche wollen genau das nach einem Absturz oder Bug, während andere es als Schummeln am Modus sehen. Ein Backup-Werkzeug behält die Versionen so oder so; ob du je eine wiederherstellst, ist eine Sache zwischen dir und den Würfeln.

## Hat Baldur's Gate 3 Cloud-Saves?

Ja. Auf Steam nutzt es Steam Cloud, die die neuesten Spielstände zwischen Rechnern mit demselben Konto synchron hält. Sie hält nur den aktuellen Stand: Wird ein Spielstand beschädigt oder von einem Mod-Update zerstört, wird genau diese Version synchronisiert.

## Von Hand sichern

1. Beende das Spiel vollständig.
2. Kopiere den ganzen Ordner `PlayerProfiles` vom obigen Pfad (er enthält `Savegames` und `modsettings.lsx`).
3. Zum Wiederherstellen das Spiel schließen und den Ordner zurückkopieren.

## Automatisch sichern und synchronisieren mit Hoard

[Hoard](/download) sichert den Spielstand-Ordner bei jedem Speichern und noch einmal beim Beenden und behält jede Version — ein von einem Mod-Update oder Patch zerstörter Spielstand ist also nur eine Wiederherstellung entfernt. Außerdem hält es den Ordner zwischen deinen PCs und einem Steam Deck synchron. Soll Hoard lieber nur beim Beenden des Spiels sichern, höchstens alle 10 Minuten oder nur, wenn du es willst? [Wähle, wann Hoard sichert](/guides/back-up-game-saves#wahle-wann-hoard-sichert).

1. Installiere Hoard und melde dich bei Hoard One an, empfohlen für alle, oder richte es auf [deinen eigenen Server](/guides/self-host-hoard).
2. Öffne die **Bibliothek**. Baldur's Gate 3 wird über deine Steam-Bibliothek und die Community-Datenbank für Spielstände erkannt.
3. Spiele. Kurz nachdem das Spiel gespeichert hat, erscheint die erste Version im Verlauf.

Jede Sicherung fügt eine Version mit allen Spielständen hinzu. Um zurückzugehen, öffne den Verlauf und [stelle eine ältere Version wieder her](/guides/restore-a-game-save); was gerade auf deinem PC liegt, wird vorher gesichert, ein Versuch mit einer alten Version ist also nie eine Einbahnstraße.

### Große Spielstand-Ordner

Hoard behandelt den ganzen Ordner `Story` als einen Spielstand, es zählt also die Größe des Ordners. Jeder Spielstand darin ist aber eine eigene Datei, und eine Sicherung lädt nur neue oder geänderte Dateien hoch: Bereits gespeicherte Spielstände werden weder erneut übertragen noch erneut abgelegt. Zehn Versionen des Ordners brauchen also kaum mehr Platz als eine, nicht das Zehnfache.

Im kostenlosen Plan von Hoard One darf ein Spielstand bis zu 1 GB groß sein, und du kannst das in der App unter **Konto**, **Größe pro Spielstand** auf 1,5 GB anheben. Mit [Pro](/pricing) sind es 10 GB pro Spielstand und 100 GB insgesamt. Auf deinem eigenen Server bestimmst du die Grenze: `max_snapshot_size_mb` in der Konfiguration, 4 GB in der Beispieldatei. Liegt der Ordner über der Grenze, sagt Hoard dir Bescheid und wartet, bis er sich ändert; auf deinem PC wird nichts angefasst.

<!-- faq -->

## Häufige Fragen

### Wo liegen die Spielstände von Baldur's Gate 3 auf dem Steam Deck?

Mit der nativen Version, Standard seit September 2025: `~/.local/share/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`. Hast du in den Eigenschaften des Spiels Proton erzwungen, liegen sie stattdessen in dessen Präfix: `~/.local/share/Steam/steamapps/compatdata/1086940/pfx/drive_c/users/steamuser/AppData/Local/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`.

### Kann ich einen gemoddeten Spielstand auf einen anderen PC mitnehmen?

Ja, sofern auf dem anderen PC dieselben Mods installiert und in derselben Reihenfolge aktiv sind. Kopiere `modsettings.lsx` zusammen mit dem Spielstand und installiere dieselben Mod-Dateien.

### Kann ich einen Spielstand im Ehrenmodus sichern?

Der Spielstand ist ein gewöhnlicher Ordner, also ja, jedes Backup-Werkzeug kann ihn kopieren. Ob das Wiederherstellen zum Geist des Modus passt, entscheidest du.

### Warum wird mein Spielstand von Baldur's Gate 3 nicht gesichert?

Meist ist der Ordner `Story` über die Grenze pro Spielstand gewachsen, 1 GB im kostenlosen Plan von Hoard One. Lösche nicht mehr benötigte Spielstände im Ladebildschirm des Spiels, oder heb die Grenze unter **Konto**, **Größe pro Spielstand** auf 1,5 GB an.

### Warum meldet mein Spielstand fehlende Mods?

Er wurde mit Mods erstellt, die jetzt nicht aktiv sind. Aktiviere dieselben Mods in derselben Reihenfolge, und er lädt normal.
