---
title: "EmuDeck cloud saves: sync emulatori tra Deck e PC"
description: "Sincronizza automaticamente i salvataggi di EmuDeck tra Steam Deck e PC con cronologia: percorsi ~/Emulation/saves, plugin Decky e guida."
order: 14.5
updated: 2026-11-30
---

EmuDeck configura gli emulatori sullo Steam Deck e raccoglie le loro cartelle sotto `~/Emulation/saves/`, ma tenerli sincronizzati con un PC Windows o Linux — con una vera cronologia delle versioni — è un altro lavoro. [Hoard](/download) esegue backup e sincronizzazione in background dalla modalità Gioco, include un [plugin Decky Loader](/download#decky) e abbina le cartelle dello Steam Deck agli stessi emulatori sul tuo PC fisso.

## Come EmuDeck organizza i salvataggi

EmuDeck crea una cartella per emulatore in `~/Emulation/saves/` (o `<microSD>/Emulation/saves/` su scheda SD). Quasi tutte sono collegamenti simbolici verso i rispettivi Flatpak (`~/.var/app/<id>/...`), mentre RetroArch salva direttamente in `~/Emulation/saves/retroarch/saves`.

Percorsi principali di EmuDeck:

- **RetroArch:** `~/Emulation/saves/retroarch/saves` (e `states`)
- **PCSX2 (PS2):** `~/Emulation/saves/pcsx2/saves`
- **Dolphin (GameCube / Wii):** `~/Emulation/saves/dolphin/GC` e `Wii`
- **DuckStation (PS1):** `~/Emulation/saves/duckstation/saves`
- **PPSSPP (PSP):** `~/Emulation/saves/ppsspp/saves`
- **RPCS3 (PS3):** `~/Emulation/saves/rpcs3/saves`
- **Cemu (Wii U):** `~/Emulation/saves/cemu/saves`

## EmuDeck CloudSync vs Hoard

Il CloudSync di EmuDeck usa Rclone verso Google Drive, OneDrive o Dropbox, ma conserva solo l'ultima copia: una memory card corrotta sovrascrive quella sana senza cronologia a cui tornare.

Hoard include 21 preset di emulatori su Windows, Linux, macOS e Steam Deck (Flatpak ed EmuDeck), collega automaticamente i percorsi diversi tra Deck e PC, mantiene **ogni versione deduplicata per hash** e verifica ogni trasferimento con SHA-256.

## Configurare Hoard con EmuDeck e Decky

1. Sullo Steam Deck passa alla **modalità Desktop**, vai alla [pagina download](/download) ed esegui **Hoard Setup** per Linux. Resta nella cartella home e sopravvive agli aggiornamenti di SteamOS.
2. Accedi a **Hoard One Free** (2 GB, 3 dispositivi, senza carta) oppure collega [il tuo server](/guides/self-host-hoard).
3. Apri la **Libreria** e abilita i tuoi emulatori (se EmuDeck è su microSD, aggiungi le cartelle sulla scheda una volta).
4. Opzionale: installa [il plugin Decky di Hoard](/download#decky) per ricevere notifiche di sync e avere un pulsante di caricamento manuale in modalità Gioco.
5. Installa Hoard sul PC Windows o Linux con lo stesso account e abilita gli stessi emulatori.
6. Torna in modalità Gioco: `hoardd` gira in background senza finestre.

## Trappole da evitare

- **Non usare due strumenti sulla stessa cartella:** disattiva EmuDeck CloudSync per gli emulatori gestiti da Hoard.
- **Chiudi l'emulatore prima di cambiare dispositivo:** sospendere il Deck non chiude il processo.
- **Allinea le impostazioni delle memory card:** stessa modalità su PC e Deck per [PCSX2](/guides/pcsx2-cloud-saves), [Dolphin](/guides/dolphin-cloud-saves) e [DuckStation](/guides/duckstation-cloud-saves).
- **microSD:** se la scheda non è inserita, Hoard attende senza scrivere su percorsi vuoti.

## Hoard One o il tuo server

Hoard è gratuito e open source (AGPL-3.0). Usa **Hoard One** (server in UE, gratis con 2 GB e 3 dispositivi) o esegui `hoard-server` su PC, NAS o Raspberry Pi senza account da noi, senza telemetria verso di noi e senza limiti. Vedi [come fare self-host](/guides/self-host-hoard) e [sincronizzare Steam Deck e PC](/guides/sync-saves-steam-deck-pc).

<!-- faq -->

## Domande frequenti

### Hoard funziona con EmuDeck su scheda microSD?

Sì. Indica una volta le cartelle dei salvataggi sulla microSD. Se la scheda è rimossa, Hoard mette in pausa fino al reinserimento.

### Hoard ha un plugin Decky Loader per la modalità Gioco?

Sì. Il servizio funziona già in background senza plugin, e [il plugin Decky di Hoard](/download#decky) aggiunge notifiche a schermo per upload, ripristini ed errori più un pulsante di caricamento manuale.

### Posso sincronizzare EmuDeck con emulatori Windows su PC?

Sì. Hoard abbina automaticamente lo stesso emulatore tra Steam Deck (EmuDeck/Flatpak) e Windows anche se i percorsi sono diversi.

### Devo tenere attivo EmuDeck CloudSync insieme a Hoard?

No. Usa un solo strumento di sync per ogni cartella così non si sovrascrivono a vicenda.

### Hoard sincronizza i save state di EmuDeck?

Di default sincronizza i salvataggi reali e le memory card perché i save state si rompono tra versioni diverse. Per RetroArch c'è un preset dedicato agli stati; per altri emulatori puoi aggiungerli a mano tenendo la stessa versione ovunque.
