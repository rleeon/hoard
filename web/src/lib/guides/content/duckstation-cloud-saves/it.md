---
title: "DuckStation cloud saves: sync PS1 tra PC e Steam Deck"
description: "DuckStation non ha il cloud integrato. Sincronizza le memory card PS1 tra PC e Steam Deck con cronologia: percorsi, tipi di card e trappole."
order: 16.5
updated: 2026-12-28
---

DuckStation non sincronizza i salvataggi da solo: le tue memory card PS1 restano in una cartella locale sul dispositivo in cui hai giocato. [Hoard](/download) aggiunge sincronizzazione cloud automatica e cronologia delle versioni. Ogni volta che DuckStation scrive su una card, esegue il backup della cartella `memcards`, scarica le card aggiornate sugli altri PC e sullo Steam Deck e conserva ogni versione precedente.

## Dove DuckStation salva i dati

DuckStation salva le memory card PlayStation 1 (file `.mcd`) nella cartella `memcards`:

- **Windows:** `%LOCALAPPDATA%\DuckStation\memcards`. Le installazioni più vecchie usano `Documents\DuckStation\memcards`, mentre le versioni portatili tengono `memcards` accanto all'eseguibile.
- **Linux:** `~/.local/share/duckstation/memcards`.
- **Steam Deck (Flatpak):** `~/.var/app/org.duckstation.DuckStation/data/duckstation/memcards` (alcuni build precedenti usano `config/duckstation/memcards`). Con EmuDeck, `~/Emulation/saves/duckstation` punta lì.
- **macOS:** `~/Library/Application Support/DuckStation/memcards`.

Apri **Settings → Folders** in DuckStation per verificare la cartella attiva. Hoard rileva automaticamente Windows, Linux e il Flatpak di Steam Deck; su macOS o installazioni portatili indica `memcards` una volta.

## Memory card per gioco o condivisa

In **Settings → Memory Cards** puoi impostare lo Slot 1:

- **Separate Card Per Game (Title) (consigliata):** crea un file `.mcd` per ogni seriale (es. `SLUS-00707_1.mcd`). Cambia solo il titolo giocato, mantenendo cronologia e upload puliti.
- **Shared Card:** mette tutti i giochi in un solo `shared_card_1.mcd` (128 KB).

Qualunque modalità scegli, **usa la stessa su ogni macchina**, altrimenti i nomi file non coincidono e l'altro dispositivo vede una card vuota.

## Come funziona ogni giorno

Gioca su PC e salva in gioco. Appena `memcards` smette di cambiare, Hoard carica i `.mcd` cambiati, compressi e verificati con SHA-256. Quando lo Steam Deck torna online, Hoard scarica le card nuove prima dell'avvio. Le due macchine non devono essere accese insieme. Preferisci il backup solo alla chiusura del gioco, al massimo ogni 10 minuti o solo quando lo chiedi tu? [Scegli quando Hoard fa il backup](/guides/back-up-game-saves#scegli-quando-hoard-fa-il-backup).

Se usi Decky Loader, [il plugin Decky di Hoard](/download#decky) ti fa fare il backup, ripristinare qualsiasi versione o mettere in pausa senza uscire dalla modalità Gioco, e ti avvisa quando un salvataggio sale o scende.

## Trappole da conoscere

- **Chiudi DuckStation, non solo il gioco.** Sospendere lo Steam Deck lascia aperto il processo; chiudi l'emulatore prima di cambiare dispositivo.
- **Stessa regione del disco.** NTSC-U (`SLUS`), PAL (`SLES`) e NTSC-J (`SLPS`) hanno seriali diversi e non condividono le card per gioco.
- **I save state si rompono tra versioni.** `savestates/` dipende dalla versione esatta di DuckStation. Hoard sincronizza le memory card reali di default; aggiungi `savestates/` a mano solo se tieni la stessa versione ovunque.

## Configurazione

1. [Installa Hoard](/download) su PC e Steam Deck e accedi a Hoard One Free (2 GB, 3 dispositivi, senza carta) oppure collega [il tuo server](/guides/self-host-hoard).
2. Apri la **Collezione** e controlla che ci sia DuckStation. Se non c'è, o usi una versione portatile, aggiungilo in **Impostazioni → Rilevamento → Monitora manualmente**, alla voce **Emulatore**, e indica la tua cartella `memcards`.
3. Controlla che entrambe le macchine usino lo stesso tipo di memory card.
4. Gioca, salva e chiudi DuckStation.

## Hoard One o il tuo server

Hoard è gratuito e open source (AGPL-3.0). **Hoard One** è il nostro server gestito in UE, gratis con 2 GB e 3 dispositivi. Con `hoard-server` sul tuo PC, NAS o Raspberry Pi non c'è nessun account da noi, nessuna telemetria verso di noi e nessun limite imposto da noi. Vedi [come fare self-host](/guides/self-host-hoard) e [backup salvataggi emulatori](/guides/back-up-emulator-saves).

<!-- faq -->

## Domande frequenti

### DuckStation ha i salvataggi cloud integrati?

No. DuckStation salva le memory card PS1 nella cartella locale `memcards` senza sincronizzarle. Hoard monitora la cartella e la sincronizza in automatico con cronologia.

### Posso sincronizzare DuckStation tra Windows e Steam Deck?

Sì. Hoard rileva DuckStation su Windows e nel Flatpak o EmuDeck di Steam Deck e li unisce nella stessa cronologia.

### Meglio Separate Card Per Game o Shared Card?

Separate Card Per Game (Title): ogni gioco ha il proprio `.mcd` e la cronologia resta separata per titolo. Basta mantenere la stessa impostazione su tutti i dispositivi.

### Hoard sincronizza i save state di DuckStation?

Non di default, perché possono smettere di caricarsi dopo un aggiornamento. Se li vuoi, aggiungi a mano `savestates` e usa la stessa versione di DuckStation ovunque.

### Funziona con DuckStation su Android?

Non ancora. Hoard funziona su Windows, macOS, Linux e Steam Deck.
