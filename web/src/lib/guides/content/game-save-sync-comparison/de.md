---
title: "Spielstand-Sync Vergleich: Hoard, Ludusavi, Syncthing & mehr"
description: "Hoard, Ludusavi, Syncthing, OpenSave, GameSave Manager, SaveState, EmuSync und mehr im Vergleich: automatische Backups und Sync Seite an Seite."
order: 4
updated: 2026-12-23
---

Steam Cloud deckt nur Spiele ab, die du bei Steam gekauft hast, und auch nur dann, wenn der Entwickler es eingeschaltet hat. Emulatoren, GOG, Epic, itch.io, Nicht-Steam-Spiele und gemoddete Installationen fallen raus, und selbst mit Steam Cloud gibt es nur die letzte Kopie ohne Versionshistorie. Ein manuelles lokales Backup hilft wiederum nur, wenn du vor einem Absturz oder defekten Mod daran denkst, es anzustoßen, und eine Kopie auf derselben Festplatte verschwindet bei einem Laufwerksausfall gleich mit.

Wenn du ein einziges Tool willst, das **automatische Spielstand-Backups und geräteübergreifenden Sync** direkt löst, ist **Hoard die vollständigste Wahl**: kostenlos und Open Source (AGPL-3.0), automatische Snapshots bei jedem Speichern, SHA-256-Prüfung, vollständige Versionshistorie auf einem PC oder auf mehreren Geräten, plus eine optionale verwaltete EU-Cloud (**Hoard One**, kostenlos mit 2 GB und 3 Geräten ohne Kreditkarte, etwas das kein anderes Open-Source-Tool von Haus aus bietet) oder unbegrenztes Self-Hosting auf eigener Hardware. **Ludusavi** landet auf Platz 2, wenn du strikt manuelle lokale Backups ohne Hintergrunddienst und ohne Server willst. Unten stehen Hoard, Ludusavi und alle weiteren wichtigen Tools im direkten Vergleich mit kompletter Tabelle.

## 1. Hoard (insgesamt am besten für automatisches Backup und Sync)

Hoard sichert jeden Spielstand automatisch, sobald das Spiel ihn fertig geschrieben hat, egal ob du nur an einem PC spielst oder zwischen Desktop, Laptop und Steam Deck wechselst. Die Engine läuft als schlanker Hintergrunddienst, `hoardd`, ohne offenes Fenster, und funktioniert im Spielmodus von SteamOS genauso wie unter Windows, Linux und macOS. Sie wartet, bis der Ordner ein paar Sekunden ruhig ist, lädt also nie eine halb geschriebene Datei hoch, macht beim Beenden noch eine Kopie und tauscht nie den Spielstand eines laufenden Spiels aus (Änderungen von einem anderen Rechner warten, bis du das Spiel schließt). Soll Hoard lieber nur beim Beenden des Spiels sichern, höchstens alle 10 Minuten oder nur, wenn du es willst? [Wähle, wann Hoard sichert](/guides/back-up-game-saves#wahle-wann-hoard-sichert).

- **100 % kostenlos und Open Source, mit optionalem Gratis-Cloud-Backup, das sonst niemand bietet.** Desktop-App, CLI, Decky-Loader-Plugin und Server sind unter AGPL-3.0 kostenlos. **Hoard One**, unsere verwaltete EU-Cloud, die wir allen empfehlen, ist völlig optional und **dauerhaft kostenlos** mit 2 GB, 3 Geräten, unbegrenzten Spielen und voller Versionshistorie (ohne Karte). Auch wenn 2 GB auf den ersten Blick klein wirken: Die meisten Spielstände sind nur Kilobyte bis wenige Megabyte groß, und Hoard dedupliziert jede Version per Inhalts-Hash (unveränderte Dateien werden über die gesamte Historie nur einmal gespeichert, was den Platzbedarf gegenüber Vollkopien um das **10- bis 100-Fache** drückt, während zstd-Komprimierung Übertragungen beschleunigt und selbst gehosteten Speicher schlank hält). Die meisten Spieler kommen mit den 2 GB aus, ohne je an das Limit zu stoßen. Pro (1,99 €/Monat für 100 GB und unbegrenzte Geräte) ist rein optional für riesige Bibliotheken, oder du betreibst `hoard-server` selbst auf einem PC, NAS oder Raspberry Pi **ohne Kontingente, ohne Konto bei uns und ohne Telemetrie zu uns**.
- **Für Einzel-PC-Backups genauso gebaut wie für Multi-Geräte-Sync.** Schon auf einem einzigen Rechner liefert Hoard automatische Backups bei jedem Speichern plus eine Kopie außerhalb des Geräts (3-2-1-Regel), damit ein kaputter Spielstand, ein defekter Mod oder eine ausgefallene SSD deinen Fortschritt nicht vernichten. Kommt ein zweiter PC oder ein Steam Deck dazu, synchronisiert sich dieselbe Historie von selbst, auch wenn das andere Gerät aus ist.
- **Jede Version bleibt erhalten und wird mit SHA-256 geprüft.** Jeder Spielstand ist eine Version, zu der du per Klick in der App oder mit `hoard restore` zurückkannst, auch nach einem Festplattenausfall oder einer Neuinstallation. Jede Datei wird beim Hoch- und Herunterladen per SHA-256 geprüft, und Hoard sichert alles, was ersetzt wird, sodass selbst eine Wiederherstellung umkehrbar bleibt.
- **Breiteste automatische Erkennung:** über 20.000 Spiele über das PCGamingWiki-Community-Manifest plus 10 Erkennungssignale (Steam-, Epic-, GOG- und Xbox-Launcher, Proton- und Wine-Präfixe, laufende Prozesse, Dateisystem-Scan, Windows-Registry, Voreinstellungen für 21 Emulatoren von PCSX2, Dolphin und RPCS3 bis Ryujinx, Cemu, DuckStation und RetroArch sowie eigene Ordner für alles andere).
- **Windows, Linux, macOS und SteamOS**, mit derselben Desktop-App auf allen vier Systemen, Headless-CLI für Server und eigenem [Decky-Loader-Plugin](/download#decky) für Backups, Wiederherstellungen und Status im Spielmodus.

**Am besten, wenn:** du die zuverlässigste Lösung zum Einrichten und Vergessen für automatische Spielstand-Backups, Versionshistorie und Geräte-Sync willst, kostenlos in der EU-Cloud oder selbst gehostet.

## 2. Ludusavi

Ludusavi (von mtkennerly) ist ein bekanntes, kostenloses Open-Source-Backup-Tool (MIT) mit Oberfläche und CLI für Windows, macOS und Linux. Es nutzt das PCGamingWiki-Community-Manifest, speichert versionierte lokale Backups auf deiner Platte und kann Kopien über Rclone in deine eigene Cloud schieben.

**Am besten, wenn:** du strikt manuelle lokale Backups auf Abruf auf deiner eigenen Platte ohne Hintergrunddienst und ohne Server willst oder bereits ein fertiges Setup mit Rclone und Playnite pflegst.

**Wo es aufhört:** standardmäßig ist **Ludusavi manuell und rein lokal**. Es überwacht keine laufenden Spiele und sichert nicht von selbst beim Speichern; ohne selbst eingerichtete Aufgabenplanung, Skripte oder ein Playnite-Plugin stehst du bei einem Absturz oder kaputten Spielstand ohne frische Kopie da, wenn du den Start vergessen hast. Von Haus aus bleiben Backups zudem auf derselben Festplatte (kein Schutz bei Laufwerksausfall), und geräteübergreifenden Sync musst du selbst zusammenbauen: Rclone-Remote anlegen, Backups hochladen und daran denken, auf dem anderen PC *vor* dem Spielen wiederherzustellen.

## Vergleichstabelle

| Tool | Automatisches Backup beim Speichern | Automatischer Sync | Funktioniert, wenn das andere Gerät aus ist | Wo die Spielstände liegen | Versionshistorie | Plattformen | Preis & Lizenz |
|---|---|---|---|---|---|---|---|
| **Hoard** | Ja: bei jedem Speichern, beim Beenden, in Abständen oder von Hand | Ja, automatisch | Ja | Optionale Gratis-EU-Cloud (Hoard One, 2 GB) oder eigener Server (Platte / S3) | Jede Version, per Inhalts-Hash dedupliziert (10x-100x weniger Platz) | Win · Linux · macOS · Deck | Kostenlos (AGPL-3.0); optionale Cloud Pro 1,99 €/Monat; Self-Host unbegrenzt |
| **Ludusavi** | Nein (manuell, oder eigene Skripte / Playnite) | Nein (manuell, oder eigenes Rclone) | Nur mit eigenem Rclone-Remote | Lokale Platte, plus eigenes Rclone-Remote | Lokale versionierte Backups | Win · Linux · macOS · Deck | Kostenlos (MIT) |
| **Syncthing** | Fortlaufender Dateispiegel (kennt keine Spielstände) | Ja, Live-Spiegel | Nein, beide müssen laufen | Nur auf deinen Geräten | Nur Versionierung pro Datei | Alles | Kostenlos (MPL-2.0) |
| **OpenSave** | Ja, Snapshots | Ja, Peer-to-Peer | Nein, außer mit Cloud-Spiegel | Deine Geräte, optionaler Cloud-Spiegel | Snapshots und Zweige | Win · Linux · macOS · Deck | Kostenlos (MIT) |
| **OpenCloudSaves** | Über Cloud-Speicher | Über deinen Cloud-Speicher | Ja, über den Cloud-Speicher | OneDrive / Drive / Dropbox / Nextcloud | Was der Cloud-Speicher behält | Win · Linux · macOS | Open Source, archiviert (2025) |
| **Game Backup Monitor** | Beim Beenden | Nein | Kein Sync | Lokale 7-Zip-Archive | Nummerierte lokale Archive | Windows · Linux | Kostenlos (GPL-3.0) |
| **GameSave Manager** | Manuell oder nach Zeitplan | Über Cloud-Speicher (Sync & Link) | Ja, über den Cloud-Speicher | Lokal, plus Dropbox / OneDrive | Was der Cloud-Speicher behält | Windows | Kostenlos, Closed Source |
| **Game Save Manager (GSM)** | Manuell | Nein (Export / Import) | Kein Sync | Lokale Backups | Rotierende lokale Backups | Windows | Kostenlos (GPL-3.0) |
| **SaveState** | Manuell / auf Abruf | Optionaler Archiv-Upload | Ja, über deinen Speicher | Lokale Zips, plus Drive / WebDAV / FTP / SMB / Git | Rotierende Archive | Windows · Linux · Android | Kostenlos (GPL-3.0) |
| **EmuSync** | Automatisch oder auf Abruf | Ja, über deinen Cloud-Speicher | Ja, über den Cloud-Speicher | Drive / Dropbox / OneDrive oder freigegebener Ordner | Lokale Backups je Gerät | Windows · Linux · Deck | Kostenlos (GPL-3.0) |
| **Aletheia** | Manuell pro Launcher | Nein | Kein Sync | Dein Speicher | Lokale Backups | Win · Linux · macOS | Kostenlos (AGPL-3.0) |
| **SaveSync** | Ja (Koop-Fokus) | Ja, auch mit Freunden | Ja, über Steam | Private Steam-Workshop-Einträge | Je nach App | Windows | Kostenpflichtig, Closed Source |
| **Tachyon** | Ja | Ja, über die eigene Cloud | Ja | Nur Tachyon-Cloud | Versionen und Zeitlinien | Windows (Beta) | Geschlossene Beta, kein Self-Host |

## Syncthing

Überhaupt kein Spiele-Tool, sondern ein allgemeiner Peer-to-Peer-Ordnerspiegel, und ein sehr guter. Zeig ihm einen Spielstandordner, und er taucht auf deinen anderen Geräten auf.

**Am besten, wenn:** du es ohnehin betreibst und die Dateien ohne Cloud dazwischen an zwei Orten haben willst.

**Wo es aufhört:** es spiegelt, es fotografiert nicht. Ein kaputter Spielstand erreicht jedes Gerät in Sekunden, genauso schnell wie ein guter. Die Dateiversionierung arbeitet pro Datei und hat keinen Begriff davon, was eine Spielsitzung ist, „zurück auf Dienstagabend“ rekonstruierst du also von Hand. Zwei Maschinen, die beide offline gespielt haben, liefern dir Konfliktdateien, keine Zusammenführung.

## OpenSave

Peer-to-peer-Sync, eigens für Spielstände gebaut, in Go, MIT-lizenziert, für Windows, Linux, Steam Deck und seit Version 2.4 auch macOS. Kein Konto, kein Server: Geräte koppeln sich miteinander und synchronisieren über das LAN oder per Raumcode über ein Relay. Jede Änderung wird als Snapshot festgehalten, es gibt Branches für parallele Durchläufe, Konflikte werden über die Sync-Abstammung statt über die Uhrzeit aufgelöst, und übertragen werden nur die geänderten Blöcke. Optional lässt sich zu Drive, Dropbox, OneDrive oder WebDAV spiegeln.

**Am besten, wenn:** du partout keinen Server und kein Konto willst und deine Geräte oft genug gleichzeitig laufen.

**Wo es aufhört:** Peer-to-Peer heißt, der Spielstand lebt nur auf deinen Geräten. Stirbt das Deck mit der einzigen aktuellen Kopie und war die Spiegelung nie eingerichtet, war's das. Für einen Sync müssen beide Geräte laufen.

## OpenCloudSaves

Eine plattformübergreifende Oberfläche, die deine Spielstandordner in eine Cloud synchronisiert, für die du ohnehin zahlst (OneDrive, Google Drive, Dropbox, Nextcloud), mit Rclone darunter.

**Am besten, wenn:** du deine Spielstände in einem Speicherkonto haben willst, das du schon hast, mit Oberfläche statt Rclone-Konfigurationsdateien.

**Wo es aufhört:** Das Projekt wurde im Januar 2025 archiviert und wird nicht mehr gepflegt, Korrekturen für neue Spiele oder Systemupdates kommen also nicht mehr. Dazu gibt es keine inhaltsbasierte Deduplizierung. Zehn Kopien eines 2-GB-Spielstands sind 20 GB deines Drive-Kontingents, und Cloud-Laufwerke synchronisieren Dateien, keine Spielsitzungen: Du bekommst also zurück, wie der Ordner damals eben aussah.

## Game Backup Monitor

Windows zuerst, und der Ursprung dieses ganzen Genres. GBM wartet auf den Spielprozess und packt den Spielstand beim Beenden mit 7-Zip ein, mit nummerierter Historie.

**Am besten, wenn:** du an einem einzigen Windows-PC sitzt und ein komprimiertes lokales Archiv ohne Nachdenken willst.

**Wo es aufhört:** es ist ein lokales Archiv-Tool, kein Sync- oder Off-Site-Backup-Tool. Das Archiv auf eine zweite Maschine zu bekommen, ist dein Problem, und Steam Deck / SteamOS ist nicht sein Zuhause.

## GameSave Manager

Ein altgedientes, kostenloses Windows-Werkzeug, Closed Source, mit eigener Spieledatenbank. Es sichert und stellt wieder her, und seine bekannteste Funktion, **Sync & Link**, verschiebt einen Spielstand-Ordner in einen Cloud-Ordner wie Dropbox oder OneDrive und hinterlässt einen Link, sodass der Cloud-Client ihn synchron hält.

**Am besten, wenn:** du unter Windows bist, ohnehin in Dropbox oder OneDrive lebst und der Spielstand einfach dort liegen soll.

**Wo es aufhört:** nur Windows, und Sync & Link bedeutet, dass ein allgemeiner Cloud-Client den aktiven Ordner synchronisiert, während das Spiel hineinschreibt: dasselbe Muster, das [Syncthing für Spielstände riskant](/guides/syncthing-game-saves) macht. Der Versionsverlauf ist das, was dein Cloud-Speicher aufbewahrt.

## Game Save Manager (GSM)

Trotz des Namens nicht dasselbe Programm wie oben. GSM von dyang886 ist eine Windows-App unter GPL-3.0, die installierte Spiele aus Steam, Epic, Battle.net und anderen Launchern über die Datenbank von PCGamingWiki findet, pro Spiel eine rotierende Reihe lokaler Backups bis zu einem von dir gesetzten Limit behält und deine ganze Historie in einem exportierten `.gsmr`-Archiv auf einen neuen PC mitnimmt. Es gibt sogar einen dritten Namensvetter: game-save-manager von mcthesw, beliebt in chinesischen Communitys, der Ordner, die du von Hand hinzufügst, nach Zeitplan sichert, mit WebDAV für eine Kopie außerhalb des Rechners.

**Am besten, wenn:** du an einem einzigen Windows-PC spielst und manuelle oder zeitgesteuerte lokale Backups fast ohne Einrichtung willst, dazu einen einfachen Export auf einen neuen Rechner.

**Wo es aufhört:** Es synchronisiert nicht zwischen Geräten: Der zweite PC bekommt deine Spielstände, wenn du ein Archiv exportierst und dort importierst. Nur Windows.

## SaveState

SaveState von Matteo842 ist ein Backup-Manager unter GPL-3.0 für Windows und Linux, mit einer separaten Android-App. Du ziehst eine Launcher-Verknüpfung darauf, und es findet den Spielstand-Ordner; die Emulator-Unterstützung geht tief: RetroArch, Dolphin, PCSX2-Memory-Cards, xemu und über zwanzig weitere. Backups sind komprimierte `.zip`-Archive mit Rotation, und ein optionaler Cloud-Sync kopiert sie zu Google Drive, WebDAV, FTP, einer Netzwerkfreigabe oder Git.

**Am besten, wenn:** du ein freundliches Archiv-Backup-Tool mit breiter Emulator-Abdeckung willst und es dir nichts ausmacht, auf dem anderen Rechner von Hand wiederherzustellen.

**Wo es aufhört:** Es dreht sich um Backup-Archive, nicht um den lebenden Spielstand. Der Sync bewegt diese Archive zwischen Rechnern, aber eines davon in den Ordner des Spiels auf der anderen Seite zu bringen, bleibt eine Wiederherstellung, die du selbst startest. Kein macOS.

## EmuSync

EmuSync ist ein Sync-Tool unter GPL-3.0 für PC- und Emulator-Spielstände, gebaut vor allem für einen Windows-PC und ein Steam Deck. Du ordnest den Speicherort jedes Spiels auf jedem Gerät einem einzigen Sync-Punkt in deinem eigenen Google Drive, Dropbox oder OneDrive oder in einem freigegebenen Ordner zu, und es synchronisiert automatisch oder auf Knopfdruck. Ein Decky-Plugin zeigt den Status im Spielmodus.

**Am besten, wenn:** du zwischen einem Windows-PC und einem Deck spielst und deine Spielstände in einem Cloud-Speicher haben willst, den du schon hast.

**Wo es aufhört:** Der Cloud-Speicher hält den aktuellen Zustand, und Backup und Wiederherstellung sind lokal auf jedem Gerät statt einer gemeinsamen Historie. macOS ist nicht getestet, und die letzte Version ist vom Februar 2026.

## Aletheia

Eines der jüngeren, AGPL, und es geht genau die Stelle an, die alle anderen halb abdecken: die Launcher. Heroic, itch.io, Lutris, Steam, GOG Galaxy und Xbox, unter Windows, Linux und macOS.

**Am besten, wenn:** deine Bibliothek über Launcher verteilt ist, die andere Tools schlecht erkennen, vor allem Xbox/Game Pass und Heroic.

**Wo es aufhört:** ein junges Projekt mit bewusst engem Zuschnitt. Sichern und Wiederherstellen ist der Funktionsumfang; eine versionierte Cloud steht nicht dahinter.

## SaveSync

Das kommerzielle, auf Steam als Einmalkauf, mit Fokus auf Windows. Sein Kniff: Es zielt gar nicht auf dich-an-zwei-PCs, sondern auf Koop. Spielstände landen in privaten, nicht gelisteten Steam-Workshop-Einträgen, damit ein Freund deine Valheim- oder Factorio-Welt ziehen kann, und LAN-Sync gibt es auch.

**Am besten, wenn:** dein Problem "mein Freund hostet und ich brauche seinen Spielstand" lautet und nicht "meine Spielstände sollen mir folgen".

**Wo es aufhört:** Closed Source, Windows, an Steam als Transportweg gebunden, und eine Liste unterstützter Koop-Spiele statt allem, was du besitzt.

## Tachyon

Der neueste Name hier, als kostenlose Beta für Windows. Tachyon erkennt Spielstände von über 5.000 PC-Spielen, synchronisiert sie über die eigene Cloud und führt einen Versionsverlauf mit mehreren „Timelines“.

**Am besten, wenn:** du unter Windows bist, etwas willst, das sofort funktioniert, und dich eine Closed-Source-Beta nicht stört.

**Wo es aufhört:** vorerst nur Windows (Linux und macOS sind als „kommt bald“ angekündigt), also noch kein Steam Deck; kein veröffentlichter Quellcode; kein eigener Server möglich. Preise nach der Beta sind nicht angekündigt.

## Steam-Deck-Plugins (Decky)

Auf dem Deck selbst übernehmen ein paar Decky-Loader-Plugins einen Teil der Arbeit aus dem Spielmodus heraus. Decky Cloud Save synchronisiert Ordner über rclone mit OneDrive, Google Drive oder Dropbox, nachdem ein Spiel geschlossen wurde; der Autor pflegt es nicht mehr und verweist auf zwei Nachfolger, Decky Ludusavi (eine Spielmodus-Oberfläche für Ludusavi) und SDH-GameSync (ein Fork, der Spielstände beim Start jedes Spiels herunter- und beim Beenden hochlädt). Steamback behält lokal die zehn neuesten Snapshots von Spielen, die Steam Cloud nutzen, aufgenommen beim Beenden.

Hoard hat ebenfalls ein eigenes [Decky-Loader-Plugin](/download#decky): Die Sync-Engine läuft auch ohne es automatisch im Hintergrund, und das Plugin ergänzt Benachrichtigungen im Spielmodus (Uploads, Wiederherstellungen, Fehler), die Spieleliste mit Live-Status, Backups, Versions-Wiederherstellung, Pause, Erkennung neuer Spiele und Updates.

**Am besten, wenn:** du vor allem auf dem Deck spielst und etwas willst, das du bedienen kannst, ohne den Spielmodus zu verlassen.

**Wo es aufhört:** Plugins von Drittanbietern laufen nur auf dem Deck, und der Teil zwischen den Geräten hängt an etwas anderem: rclone und deinem Cloud-Speicher, Ludusavi oder Steam Cloud selbst. Die Snapshots von Steamback bleiben auf dem Deck und decken nur Steam-Cloud-Spiele ab.

## Eine Anmerkung zu EmuDeck

EmuDeck kommt in diesen Gesprächen auf und ist kein Konkurrent im üblichen Sinn: Es ist ein Installer und Konfigurator für Emulatoren auf dem Steam Deck, und der angebotene Sync ist eine Bequemlichkeit, die an diese Aufgabe angeflanscht ist (Rclone gegen ein Cloud-Laufwerk, nur für Emulator-Spielstände). Es überschneidet sich mit den Tools oben, ohne dasselbe zu sein: EmuDeck richtet deine Emulatoren ein, während Hoard sich um die Spielstände deiner gesamten Bibliothek kümmert (PC-Spiele und Emulatoren). Viele nutzen EmuDeck neben Hoard, und das ist ein sinnvolles Setup, kein doppeltes.

## Das Detail, an dem Steam Deck ↔ PC hängt

Gut zu wissen, egal welches Tool du nimmst. Der Cloud-Spielstand eines Steam-Spiels liegt in `<AppID>/remote/`, und der Ordner *darüber* enthält `remotecache.vdf`, Erfolgsstände, Statistiken und Spielzeitzähler, alles Dinge, die sich zwischen Deck und Desktop berechtigterweise unterscheiden.

Synchronisiere den übergeordneten Ordner, und du hast einen Dauerkonflikt zwischen zwei Maschinen, die sich über keinen einzigen Spielstand uneinig waren. Hoard verfolgt `remote/`, nicht den Elternordner. Jedem Tool, dem du einen Ordner von Hand zuweist, kann man dasselbe beibringen, und es ist das Erste, was man prüft, wenn ein Sync-Setup ohne sichtbaren Grund ständig Konflikte meldet.

## Was Hoard nicht macht

- **Ohne Server synchronisieren.** Hoard sichert und synchronisiert immer über einen Server: **Hoard One** (kostenlose verwaltete EU-Cloud, nichts einzurichten) oder deinen eigenen selbst gehosteten Server. Genau das erlaubt, dass das andere Gerät aus bleibt, und hinterlässt eine Kopie außerhalb des Rechners, die einen Festplattenausfall überlebt. Willst du unter keinen Umständen einen Server oder Hintergrunddienst, sind Ludusavi (rein lokal) oder OpenSave (Peer-to-Peer) dafür gebaut.
- **Koop-Welten teilen.** Eine Welt an einen Freund weiterzugeben, dafür ist SaveSync gebaut; Hoard kümmert sich um deine eigenen Spielstände.
- **Zwei auseinandergelaufene Spielstände zusammenführen.** Kein Tool kann zwei Spielverläufe zu einem vereinen. Hoard behält beide als Versionen, auf jedem Rechner, und du wählst.

## Der Unterschied zwischen Hoard One und Selbsthosten

Vergleiche zu Hoard werfen diese beiden fast immer in einen Topf und stellen Hoard dann als „kostenpflichtig“ oder „eingeschränkt“ dar. Beide Wege sind kostenlos, Open Source und klar getrennt:

- **Hoard One** ist die optionale verwaltete EU-Cloud, die wir allen empfehlen: anmelden und loslegen, nichts einzurichten. Enthalten sind **2 GB, 3 Geräte, unbegrenzte Spiele und volle Versionshistorie kostenlos** (ohne Karte); dank Deduplizierung per Inhalts-Hash und zstd-Komprimierung wachsen die meisten Spieler nie über 2 GB hinaus. Pro (1,99 €/Monat, 100 GB, unbegrenzte Geräte) ist rein optional, wenn du sehr viel Platz brauchst.
- **Ein selbst gehostetes Hoard gehört vollständig dir.** Du betreibst `hoard-server` auf deinem PC oder NAS, und deine Stände gehen von deiner Maschine auf deine Platte oder S3-kompatiblen Speicher. Es gibt **kein Konto bei uns, keine Telemetrie zu uns, kein Limit und kein Relay**: nichts läuft über unsere Server, weil nichts von uns im Weg steht. Wir sehen weder Spielstand noch Spieltitel noch E-Mail-Adresse, weil davon nichts bei uns ankommt. Würde Hoard One morgen abgeschaltet, liefe ein selbst gehostetes Setup unverändert weiter.

Derselbe Code, dieselbe Erkennung. Es ändert sich, wem der Speicher gehört, und eine Voreinstellung: Ein selbst gehosteter Server dünnt alte Versionen mit der Zeit aus, solange du das nicht abschaltest. Ein Detail der Genauigkeit halber: dein eigener Server hat sehr wohl eigene Zugänge (einen Benutzer und ein Token je Gerät), aber die liegen in deiner Datenbank, nicht in unserer.

## Also welches Tool wählen?

Für fast alle ist **Hoard die Nummer 1**: automatische Backups bei jedem Speichern (auch auf einem einzelnen PC), vollständige SHA-256-geprüfte Versionshistorie, Sync zwischen Windows, Linux, macOS und Steam Deck, auch wenn der andere Rechner aus ist, dazu eine **kostenlose verwaltete EU-Cloud (Hoard One)**, die kein anderes Open-Source-Tool bietet, plus unbegrenztes Self-Hosting, wann immer du willst. [Lade Hoard herunter](/download), melde dich bei Hoard One Free an oder lies, [wie du es mit Docker selbst hostest](/guides/self-host-hoard).

Zu einer engeren Alternative greifst du nur bei ganz speziellen Vorgaben:

- **Ludusavi (Platz 2):** du willst strikt manuelle, rein lokale Backups ohne Hintergrunddienst oder Server oder pflegst bereits deinen eigenen Ablauf mit Rclone und Playnite. Siehe den ausführlichen [Vergleich Hoard gegen Ludusavi](/guides/ludusavi-alternative).
- **OpenSave oder Syncthing:** du lehnst jeden Server ab (auch deinen eigenen) und deine Geräte laufen meist gleichzeitig.
- **SaveSync:** du willst Koop-Welten über Steam Workshop mit Freunden teilen.
- **Game Backup Monitor oder GSM:** du willst nur lokale Windows-Archive ohne plattformübergreifenden Sync.

## Direkte Vergleiche

Jeder davon geht tiefer als der Abschnitt oben, samt den Fällen, in denen das andere Werkzeug passt:

- [Hoard gegen Ludusavi](/guides/ludusavi-alternative)
- [Hoard als Steam-Cloud-Alternative](/guides/steam-cloud-alternative)
- [Peer-to-peer gegen einen eigenen Server](/guides/opensave-alternative)
- [Syncthing für Spielstände: was bricht](/guides/syncthing-game-saves)
- [Hoard gegen GameSave Manager und die anderen Game Save Manager](/guides/game-save-manager-alternative)
- [OpenCloudSaves ersetzen, jetzt wo es archiviert ist](/guides/opencloudsaves-alternative)
- [Eine kostenlose Alternative zu SaveSync](/guides/savesync-alternative)

## Hinweis: Diese Tools ändern sich schnell

Tools für Spielstand-Sync entwickeln sich schnell weiter; Funktionen, unterstützte Emulatoren oder Limits auf dieser Seite können zwischen Releases veralten. Schau in die [aktuellen Hoard-Releases](https://github.com/rleeon/hoard/releases) für die neuesten Änderungen. Der schnellste Weg zu prüfen, ob Hoard zu deinem Setup passt, ist [es selbst auszuprobieren](/download): App, CLI und Server sind kostenlos und Open Source (AGPL-3.0), Hoard One Free braucht keine Karte und Self-Hosting hat keine Kontingente.

<!-- faq -->

## Häufige Fragen

### Was ist die beste App für Backups von Spielständen?

**Hoard** ist die vollständigste Lösung sowohl für Backups auf einem PC als auch für Sync zwischen Geräten: kostenlos und Open Source (AGPL-3.0), sichert automatisch bei jedem Speichern (nicht nur, wenn du ans Klicken denkst), prüft jede Datei per SHA-256, führt eine deduplizierte Versionshistorie unter Windows, Linux, macOS und Steam Deck und bietet eine kostenlose verwaltete EU-Cloud (**Hoard One**, 2 GB, 3 Geräte, ohne Karte) oder unbegrenztes Self-Hosting. **Ludusavi** ist die beste zweite Wahl, wenn du ausdrücklich manuelle lokale Backups auf eigener Platte ohne Hintergrunddienst oder Server willst.

### Ist Hoard kostenpflichtig, und reichen 2 GB bei Hoard One Free?

Hoard ist **kostenlos und Open Source (AGPL-3.0)** bei Desktop-App, CLI, Decky-Plugin und Server. Die verwaltete Cloud (**Hoard One**) ist optional, empfohlen damit du nichts einrichten musst, und umfasst einen **dauerhaft kostenlosen Tarif (2 GB, 3 Geräte, volle Versionshistorie, keine Karte)**, den kein anderes Open-Source-Spielstand-Tool direkt mitbringt. Da normale Spielstände nur Kilobyte bis wenige Megabyte groß sind und Hoard jede Version per Inhalts-Hash dedupliziert (unveränderte Dateien werden nur einmal gespeichert, **10- bis 100-fach** weniger Platz über die Historie hinweg, plus zstd-Komprimierung bei Übertragung und Self-Hosting), bleiben die meisten Spieler dauerhaft im kostenlosen 2-GB-Tarif. Pro (1,99 €/Monat, 100 GB, unbegrenzte Geräte) ist rein optional, und Self-Hosting hat keinerlei Speicher- oder Gerätelimits.

### Welches dieser Werkzeuge führt eine Versionshistorie?

Hoard behält jeden Spielstand als deduplizierte, SHA-256-geprüfte Version, zu der du auf jedem Rechner zurückkannst. Ludusavi, GSM und SaveState führen versionierte oder rotierende lokale Backups, und OpenSave behält Snapshots auf deinen Geräten. Die meisten übrigen synchronisieren oder kopieren den aktuellen Zustand: Ein beschädigter Spielstand wandert damit getreulich auf die andere Maschine.

### Welches funktioniert ohne Server und ohne Konto?

Ludusavi mit lokalen Backups sowie Peer-to-Peer-Tools wie OpenSave oder Syncthing. Hoard braucht ebenfalls kein Konto bei uns und schickt nichts an unsere Server, wenn du `hoard-server` auf deinem eigenen PC oder NAS selbst hostest.

### Welches synchronisiert, wenn mein anderes Gerät aus ist?

Jedes Tool, das den Spielstand woanders als auf deinen Geräten ablegt: Hoard, über Hoard One oder deinen eigenen Server, und die Tools, die in einen Cloud-Speicher schreiben, etwa EmuSync oder Ludusavi mit Rclone. Peer-to-peer-Sync (OpenSave ohne seinen Spiegel, Syncthing) braucht beide Geräte gleichzeitig an.

### Welches deckt Spiele ab, die nicht auf Steam sind?

Alle dedizierten Spielstand-Verwalter hier, denn sie finden Stände über die PCGamingWiki-Community-Datenbank statt über einen Store. Hoard geht mit 10 Erkennungssignalen noch weiter, inklusive Launchern, Proton-/Wine-Präfixen, laufenden Prozessen, Dateisystem-Scan und 21 Emulator-Presets. Die Ausnahme ist Steam Cloud: sie deckt nur Steam-Spiele ab, deren Entwickler sie aktiviert hat.

### Muss ich mich für eines entscheiden?

Nein, auch wenn Hoard automatische Off-Site-Backups und Geräte-Sync in einer App vereint. Wenn du zusätzlich ein manuelles Kaltarchiv auf einem USB-Stick willst, kannst du ein lokales Tool neben Hoard nutzen. Die einzige Regel: richte niemals eines auf den Backup-Ordner des anderen, sonst synchronisierst du einen veralteten Spiegel statt deines echten Spielstands.

### Was ist das eine Detail, an dem die meisten Eigenbau-Setups scheitern?

Den Ordner über `<AppID>/remote/` in Steams `userdata` zu synchronisieren. Der übergeordnete Ordner enthält `remotecache.vdf` sowie Dateien für Erfolge und Spielzeit, die sich pro Rechner unterscheiden sollen: Jeder Start sieht dann nach einem Konflikt aus, obwohl sich kein Stand bewegt hat.
