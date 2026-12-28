---
title: "So synchronisierst du Spielstände über mehrere PCs"
description: "Spiele auf Desktop, Laptop und Steam Deck ohne Fortschrittsverlust: Spielstände automatisch zwischen PCs synchronisieren, mit Versionsverlauf."
order: 2
updated: 2026-12-28
---

Wenn du an mehr als einem Computer spielst — ein Desktop zu Hause und ein Laptop unterwegs — hält Hoard deine Stände synchron, damit du immer dort weitermachst, wo du aufgehört hast.

## So funktioniert die Synchronisierung

Hoard sichert jeden Stand in deine Cloud und lädt die neueste Version auf deinen anderen Geräten herunter. Wenn du auf einem PC fertig bist, wartet der neueste Stand auf dem nächsten.

Spielstände werden auf eine von zwei Arten zwischen Geräten synchronisiert. Die Cloud eines Stores (Steam Cloud, Epic, GOG) lädt beim Beenden die Dateien hoch, die ein Spiel angibt, und lädt sie vor dem Start herunter, aber nur bei Spielen, deren Entwickler sie eingeschaltet hat, nur im Launcher dieses Stores und nur den letzten Stand. Ein Sync-Tool arbeitet direkt mit dem Spielstandordner, es ist also egal, woher das Spiel kommt.

Hoard gehört zur zweiten Art. Schritt für Schritt:

1. Es beobachtet den Spielstandordner jedes Spiels. Hat das Spiel gespeichert und ist der Ordner ein paar Sekunden ruhig, lädt Hoard die geänderten Dateien komprimiert auf deinen Server hoch: Hoard One oder deinen eigenen.
2. Beim Beenden des Spiels macht es das noch einmal.
3. Deine anderen Geräte sehen die neue Version und laden sie herunter, bevor du dort spielst. Sie müssen nicht gleichzeitig an sein: Der neueste Stand wartet auf dem Server.
4. Jeder Upload ist eine Version im Verlauf, die synchronisierte Kopie ist also nie die einzige.

Soll Hoard lieber nur beim Beenden des Spiels sichern, höchstens alle 10 Minuten oder nur, wenn du es willst? [Wähle, wann Hoard sichert](/guides/back-up-game-saves#wahle-wann-hoard-sichert).

## Synchronisierung einrichten

1. Installiere **Hoard** auf jedem PC, auf dem du spielst (Windows, macOS oder Linux).
2. Melde dich mit **demselben Konto** auf jedem Gerät an oder verbinde sie mit demselben selbst gehosteten Server.
3. Füge auf jedem PC dieselben Spiele zur **Sammlung** hinzu. Hoard ordnet sie nach Spiel zu, sodass ein auf einem Gerät gesicherter Stand auf den anderen erscheint.
4. Lass den **Automatikmodus** an. Hoard lädt bei jedem Speichern hoch und vor dem Start die neueste Version herunter.

## Wechsel von Ludusavi?

Ludusavi übernimmt manuelle lokale Backups und kann Kopien über Rclone in eine Cloud schieben, aber Automatisierung und Geräte-Sync musst du selbst bauen: Backups planen, Rclone-Remote einrichten und daran denken, vor dem Spielen auf dem anderen PC wiederherzustellen.

Hoard automatisiert den gesamten Ablauf ab Werk. Es kombiniert das PCGamingWiki-Community-Manifest (über 20.000 Spiele) mit 10 Erkennungssignalen, lädt automatisch bei jedem Speichern hoch und holt vor dem Start die neueste Version, mit deduplizierter SHA-256-Historie auf jedem PC deines Kontos. Keine Rclone-Remotes, keine Skripte, kostenlose EU-Cloud inklusive (**Hoard One Free**, 2 GB, 3 Geräte, ohne Karte) und unbegrenztes Self-Hosting jederzeit. Siehe den vollständigen [Vergleich Hoard gegen Ludusavi](/guides/ludusavi-alternative).

## Konflikte vermeiden

Hoard ist konfliktbewusst: Es vergleicht Änderungszeiten und behält eine lokale Kopie jedes ersetzten Stands, sodass eine Synchronisierung nie stillschweigend Fortschritt zerstört. Läuft ein Spiel noch oder wurde ein Stand in den letzten Sekunden berührt, wartet Hoard.

## Steam Deck und Desktop

Das häufigste Zwei-Geräte-Setup ist auch das, was von Hand gebaut am öftesten kaputtgeht, und fast immer aus demselben Grund.

Unter Windows liegt der Spielstand vielleicht in `Dokumente\My Games\…` oder in Steams `userdata`. Auf einem Steam Deck läuft dasselbe Windows-Spiel über Proton, sein Stand liegt also in einem Kompatibilitäts-Prefix: `steamapps/compatdata/<AppID>/pfx/drive_c/users/steamuser/…`. Zwei sehr verschiedene Pfade, ein Spiel, ein Spielfortschritt. Hoard liest die Proton-Prefixes ebenso wie die nativen Orte und ordnet Gefundenes dem Spiel zu, sodass Deck-Stand und Desktop-Stand zwei Versionen einer Historie werden statt zweier zusammenhangloser Ordner.

Das Detail, an dem alles hängt: Bei Steam-Spielen verfolgt Hoard `<AppID>/remote/` innerhalb von `userdata`, **nicht** den Ordner darüber. Der übergeordnete Ordner enthält auch `remotecache.vdf` sowie gerätebezogene Dateien für Erfolge und Spielzeit, die sich zwischen Deck und Desktop unterscheiden sollen. Synchronisierst du den übergeordneten Ordner, sieht jeder Start nach einem Konflikt aus, obwohl sich kein Stand bewegt hat. Genau dieser eine Fehler lässt die meisten selbstgebauten Deck-PC-Setups defekt wirken.

## Spiele, die Steam Cloud nicht abdeckt

Würden alle deine Spiele Steam Cloud unterstützen, bräuchtest du nichts davon. In der Praxis:

- **Spiele von überall außer Steam.** GOG, Epic, itch, Battle.net, die Xbox-App und alles von Hand Installierte.
- **Steam-Spiele, bei denen die Entwickler es nie aktiviert haben**, oder nur für eine Plattform.
- **Emulatoren.** RetroArch, Dolphin, PCSX2, RPCS3 und der Rest speichern, wo sie wollen, und Steam weiß nichts davon.
- **Spiele, die außerhalb des von Steam beobachteten Ordners schreiben**, und das sind mehr, als man denkt.

Hoard ist egal, wer ein Spiel veröffentlicht hat oder woher es kommt. Es verfolgt den Ordner, der sich beim Spielen ändert.

## Wenn zwei PCs denselben Stand ändern

Du spielst am Laptop, ohne den Desktop zu Ende synchronisieren zu lassen, und hast das klassische Problem: zwei Stände, beide neuer als die letzte gemeinsame Version.

Hoard überschreibt nie blind. Es vergleicht Änderungszeiten, behält eine lokale Kopie von allem, was es ersetzt, und wartet, solange ein Spiel läuft oder der Stand in den letzten Sekunden angefasst wurde — eine Datei, die gerade geschrieben wird, will man nicht halb hochladen. Alle früheren Versionen bleiben in der Cloud-Historie, die falsche Wahl kostet dich also zwei Klicks statt eines Wochenendes.

Die ehrliche Grenze: **Hoard führt zwei auseinandergelaufene Stände nicht zusammen.** Das kann kein Werkzeug — eine Speicherdatei ist undurchsichtig, und es gibt keinen richtigen Weg, zwei verschiedene Spielnachmittage zu vermischen. Was du stattdessen bekommst: jede Version, auf jedem Gerät, und die Wahl.

## Werden Einstellungen zwischen PCs synchronisiert?

Spielstände ja. Einstellungen standardmäßig nicht, und das ist Absicht. Das Steam Deck zeigt, warum: Es läuft mit 1280×800 auf einer Handheld-GPU, dein Desktop vielleicht mit 4K auf etwas viel Größerem. Kopierst du die `graphics.ini` des Desktops auf das Deck, startet das Spiel in einer Auflösung, die der Bildschirm nicht darstellen kann, mit Einstellungen, die die Hardware nicht schafft.

Deshalb sortiert Hoard, was es in einem Spielstand-Ordner findet:

- **Spielstände** werden bei jedem Speichern zwischen den Rechnern synchronisiert.
- **Einstellungsdateien** (`graphics.ini`, `settings.cfg` und Ähnliches) landen in jedem Backup und gehen nie verloren, aber eine Wiederherstellung schreibt sie nicht über die Dateien eines anderen Rechners. Sagt der Eintrag des Spiels in der Spielstand-Datenbank, dass eine `.ini` *der* Spielstand ist, wird sie als Spielstand behandelt.
- **Ballast** wie Absturzberichte, temporäre Dateien, Engine-Logs wie `Player.log` und Steams eigene Buchhaltung wird gar nicht gesichert, damit das bloße Öffnen eines Spiels keine neue Version erzeugt.

Wenn die Einstellungen doch mitreisen sollen, setz beim Wiederherstellen einer Version den Haken bei **Auch Einstellungsdateien wiederherstellen**, oder hak ihren Typ unter **Dateitypen** im Reiter **Versionen** des Spiels auf beiden PCs an, damit jede Wiederherstellung sie mitbringt, automatische eingeschlossen. Praktisch, wenn beide PCs denselben Bildschirm haben und du das Spiel einmal eingestellt hast.

## Synchronisieren ohne unsere Server

Das gehört ausdrücklich gesagt, weil die meisten Vergleiche genau hier danebenliegen. Es gibt zwei Betriebsarten:

- **Hoard One** ist die verwaltete Variante, die wir allen empfehlen: du meldest dich an, und deine Stände liegen auf unseren Servern in der EU.
- **Selbsthosten gehört vollständig dir.** Du betreibst `hoard-server` auf deinem eigenen PC oder NAS, und deine Geräte synchronisieren darüber. Es gibt **kein Konto bei uns, keine Telemetrie zu uns, kein Limit und kein Relay** — nichts läuft über unsere Server, weil nichts von uns im Weg steht. Siehe [wie du Hoard selbst hostest](/guides/self-host-hoard).

Dasselbe Programm, dieselbe Erkennung. Es ändert sich, wem der Speicher gehört, und eine Voreinstellung: Ein selbst gehosteter Server dünnt alte Versionen mit der Zeit aus, solange du das nicht abschaltest.

## Tipp

Starte das Spiel mit **Spielen** in Hoard: Es sucht auf deinen anderen Geräten nach einem neueren Spielstand, lädt ihn herunter und öffnet erst dann das Spiel. Startest du es anders, lass Hoard vorher kurz fertig werden; die **Sammlung** zeigt den Stand jedes Spiels.

<!-- faq -->

## Häufige Fragen

### Wie viele PCs kann ich synchronisieren?

Drei im kostenlosen Tarif, unbegrenzt mit Pro und unbegrenzt beim Selbsthosten — dein Server, deine Regeln.

### Müssen beide Geräte gleichzeitig online sein?

Nein. Dein Stand geht bei jedem Speichern zum Server und kommt herunter, wenn das andere Gerät danach fragt. Der zweite PC kann also eine Woche ausgeschaltet sein und bekommt beim Einschalten trotzdem die neueste Version.

### Was, wenn ich offline spiele?

Kein Problem. Hoard merkt sich, was sich offline geändert hat, und lädt den neuesten Stand von selbst hoch, sobald die Maschine wieder Verbindung hat.

### Werden auch Mods und Einstellungen synchronisiert?

Spielstände ja. Dateien, die zu einem bestimmten Rechner gehören — Konfiguration, Logs und Ähnliches — werden hochgeladen, damit sie im Backup sind, aber nicht über die Kopie eines anderen PCs geschrieben: eine Grafikeinstellung, die zu deinem Desktop passt, ist selten die, die dein Laptop will.

### Sendet Selbsthosten irgendetwas an Hoard?

Nein. Im selbst gehosteten Betrieb gibt es kein Konto bei uns und keine Telemetrie zu uns: deine Stände, deine Nutzer und deine Logs liegen auf deinem eigenen Server und berühren unseren nie.

### Kann ich meine Einstellungen trotzdem auf den anderen PC übernehmen?

Ja. Setz beim Wiederherstellen einer Version den Haken bei **Auch Einstellungsdateien wiederherstellen**, oder hak ihren Typ unter **Dateitypen** auf beiden PCs an, damit sie bei jeder Wiederherstellung mitkommen. Auf der Kommandozeile macht `hoard restore --allow-ini` dasselbe.
