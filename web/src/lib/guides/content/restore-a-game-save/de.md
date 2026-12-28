---
title: "So stellst du einen alten Spielstand wieder her"
description: "Kaputter Spielstand, fehlerhafte Mod oder eine bereute Entscheidung? Setz deinen Spielstand Schritt für Schritt zurück, ohne den aktuellen zu verlieren."
order: 3
updated: 2026-12-28
---

Eine schlechte Entscheidung im Spiel, eine beschädigte Datei oder ein verpfuschter Mod — manchmal musst du einfach zurück. Da Hoard eine vollständige Versionshistorie jedes Stands führt, dauert die Wiederherstellung eines früheren nur Sekunden. Und weil diese Historie auf dem Server liegt und alle deine Geräte sie teilen, kannst du von jedem PC oder Steam Deck aus zurückgehen, nicht nur von dem, auf dem es schiefging.

## Eine frühere Version wiederherstellen

1. Öffne **Hoard** und gehe zum Spiel in deiner **Sammlung**.
2. Öffne den Reiter **Versionen**. Du siehst jedes Backup mit Datum und Größe.
3. Wähle die gewünschte Version und klicke auf **Wiederherstellen**.
4. Hoard schreibt diesen Snapshot zurück in den Speicherordner des Spiels. Dein aktueller Stand wird zuerst gesichert, die Wiederherstellung ist also umkehrbar.

## Auf einem neuen oder neu installierten PC wiederherstellen

1. Installiere Hoard und melde dich mit deinem Konto an.
2. Installiere das Spiel und such es in der **Sammlung**, die auch zeigt, was du in der Cloud hast. Steht dort **In der Cloud**, drück **Verknüpfen**, um es mit seinem Ordner auf diesem PC zu verbinden.
3. Stelle die neueste Version oder eine ältere wieder her und spiele weiter.

Da Hoard Speicherordner über das PCGamingWiki-Community-Manifest (über 20.000 Spiele) plus Launcher- und Proton-/Wine-Erkennung findet, weiß es selbst bei einer Neuinstallation, wohin ein wiederhergestellter Stand gehört, ganz ohne manuelle Pfadsuche.

## Wenn ein Spielstand beschädigt ist oder ein Mod ihn zerlegt hat

Ein Spiel, das beim Laden abstürzt, ein Mod, der etwas überschrieben hat, ein Autosave mitten im Schreibvorgang: die Lösung ist dieselbe. Öffne die **Versionen** des Spiels, wähle die letzte Version von vor dem Problem und stelle sie wieder her. Datum und Größe reichen meist, um den Moment zu finden — ein plötzlicher Größensturz ist ein gutes Zeichen dafür, dass ein Stand abgeschnitten wurde.

Wenn du nicht sicher bist, welche die richtige ist, stelle die wahrscheinlichste wieder her und prüfe es im Spiel. Ein zweiter Versuch kostet nichts, denn die eben ersetzte Version wurde ebenfalls behalten.

## Was beim Wiederherstellen tatsächlich passiert

Drei Dinge, die man wissen sollte, denn sie machen einen Versuch gefahrlos:

1. **Dein aktueller Stand wird zuerst gesichert.** Die Wiederherstellung ist umkehrbar: das Ersetzte wird eine Version in der Historie wie jede andere.
2. **Es wird nur geladen, was fehlt.** Dateien, die mit dem richtigen Inhalt schon auf der Platte liegen, werden so verwendet — einen großen Spielstand nach einer kleinen Änderung wiederherzustellen bewegt ein paar Megabyte statt des ganzen Ordners.
3. **Dateien dieses Rechners bleiben unangetastet.** Konfiguration und Logs neben dem Spielstand werden gesichert, aber nicht über deine lokalen Kopien geschrieben: Tastenbelegung und Grafikeinstellungen überleben eine Wiederherstellung von einem anderen PC.

## Wiederherstellen ohne unsere Server

Wenn du deinen eigenen `hoard-server` betreibst, funktioniert das Wiederherstellen genauso, nur kommen die Versionen von deiner Maschine statt von unserer. Es gibt kein Konto bei uns, keine Telemetrie zu uns und nichts, was über unsere Server läuft. Siehe [wie du Hoard selbst hostest](/guides/self-host-hoard).

## Tipp

Wiederherstellungen sind nie zerstörerisch: Der ersetzte Stand wird zuerst als neue Version erfasst, du kannst eine Wiederherstellung also immer rückgängig machen, indem du den vorherigen Eintrag wiederherstellst. Der Wechsel von manuellen lokalen Backups zu Hoard ergänzt automatische Sicherung bei jedem Speichern plus eine geräteunabhängige, SHA-256-geprüfte Historie, aus der du selbst nach einem Festplattenausfall wiederherstellen kannst.

<!-- faq -->

## Häufige Fragen

### Überschreibt eine Wiederherstellung meinen aktuellen Fortschritt?

Erst nachdem dein aktueller Stand als neue Version gesichert wurde. Hast du die falsche gewählt, stelle den vorherigen Eintrag wieder her und du bist zurück am Ausgangspunkt.

### Wie weit reicht die Historie zurück?

Bei Hoard One bis ganz zum Anfang: Kein Tarif hat ein Versionslimit. Die einzige Grenze ist eine, die du selbst setzt, **Behaltene Versionen** unter **Einstellungen → Versionen**, und selbst die entfernt nie die neueste Version eines Spiels oder die, die du mit dem Schild geschützt hast. Ein selbst gehosteter Server dünnt alte Versionen standardmäßig aus: Die jüngere Historie bleibt vollständig, die ältere wird lückenhafter. In seiner Konfiguration kannst du das abschalten und alles behalten.

### Kann ich auf einen PC wiederherstellen, auf dem das Spiel noch nicht installiert ist?

Installiere zuerst das Spiel, damit sein Speicherordner existiert, und stelle dann wieder her. Hoard weiß, wo jedes Spiel seine Stände erwartet, und schreibt den Snapshot an die richtige Stelle, ohne dass du den Pfad suchen musst.

### Klappt das zwischen Windows und einem Steam Deck?

Ja. Dasselbe Spiel legt seinen Stand auf beiden Geräten woanders ab — auf dem Deck im Proton-Prefix — und Hoard schreibt die wiederhergestellte Version dorthin, wo diese Maschine sie erwartet.

### Ist die Wiederherstellung auf einem selbst gehosteten Server anders?

Kaum. Gleiche App, gleiche Wiederherstellung per Klick. Der Unterschied ist, wie weit du zurückgehen kannst: Standardmäßig dünnt ein selbst gehosteter Server alte Versionen mit der Zeit aus, was du in seiner Konfiguration abschalten kannst.
