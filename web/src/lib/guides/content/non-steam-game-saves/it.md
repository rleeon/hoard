---
title: "Salvataggi giochi non-Steam: Heroic, Lutris e Deck"
description: "Dove i giochi non-Steam, Heroic, Lutris, DRM-free e cartelle personalizzate salvano su PC e Steam Deck, e come sincronizzarli con Hoard."
order: 11.5
updated: 2026-12-28
---

Steam Cloud copre solo i giochi acquistati su Steam in cui lo sviluppatore lo ha attivato. Tutto il resto — installer offline di GOG, giochi itch.io, titoli avviati tramite Heroic, Lutris o Bottles, scorciatoie non-Steam su Steam Deck e installazioni autonome su PC — resta senza cloud. [Hoard](/download) monitora direttamente le cartelle locali su disco, rileva automaticamente migliaia di titoli non-Steam e permette di aggiungere qualsiasi cartella personalizzata con cronologia completa delle versioni.

## Dove salvano i giochi non-Steam

Usano in genere gli stessi percorsi di Windows, dentro un prefisso Wine o Proton su Linux e Steam Deck:

| Configurazione | Percorso tipico |
|---|---|
| **Windows (DRM-free, itch.io, autonomi)** | `Documents\My Games`, `%USERPROFILE%\Saved Games`, `%APPDATA%`, `%LOCALAPPDATA%`, `AppData\LocalLow` o cartella del gioco |
| **Steam Deck (gioco non-Steam in Steam)** | `~/.local/share/Steam/steamapps/compatdata/<ID a 10 cifre>/pfx/drive_c/users/steamuser/...` |
| **Heroic (Epic, GOG, Amazon su Linux/Deck)** | `~/Games/Heroic/Prefixes/default/<Gioco>/pfx/drive_c/users/steamuser/...` (o `drive_c/users/<utente>/`) |
| **Lutris** | `~/Games/<gioco>/drive_c/users/<utente>/...` |
| **Bottles** | `~/.var/app/com.usebottles.bottles/data/bottles/bottles/<bottle>/drive_c/users/<utente>/...` |

Due trappole comuni sullo Steam Deck:

- **ID casuali nei prefissi:** un gioco aggiunto manualmente a Steam riceve un numero di 10 cifre in `compatdata/`. Rimuovere la scorciatoia da Steam può eliminare l'intero prefisso con tutti i salvataggi dentro.
- **Installazioni autonome o non elencate:** anche senza store o voce nel database, il gioco scrive normali file su disco.

## Come trovare la cartella di qualsiasi gioco in 60 secondi

1. Avvia il gioco, salva ed esci.
2. **Windows:** in Esplora File dentro `C:\Users\<utente>`, cerca `datemodified:today` e ordina per data di modifica (controlla anche la cartella di installazione).
3. **Linux / Steam Deck:** esegui `find ~ -type f -mmin -5 -not -path '*/.cache/*'` da terminale per vedere subito il file appena modificato.

Vedi anche [dove vengono salvati i giochi per PC](/guides/where-are-pc-game-saves-stored).

## Backup e sync dei giochi non-Steam con Hoard

1. [Installa Hoard](/download) su PC e Steam Deck e accedi a **Hoard One Free** (2 GB, 3 dispositivi, senza carta) oppure collega [il tuo server](/guides/self-host-hoard).
2. Apri la **Collezione**: Hoard analizza il database comunitario (20.000+ giochi) e i prefissi di Heroic, Lutris, Bottles e Proton e le scorciatoie non-Steam aggiunte a Steam.
3. Per qualsiasi gioco autonomo o non elencato, **aggiungi la sua cartella una volta a mano**.
4. Gioca normalmente: Hoard crea snapshot deduplicati e verificati con SHA-256 a ogni salvataggio e all'uscita, senza mai sovrascrivere un gioco aperto.

Preferisci il backup solo alla chiusura del gioco, al massimo ogni 10 minuti o solo quando lo chiedi tu? [Scegli quando Hoard fa il backup](/guides/back-up-game-saves#scegli-quando-hoard-fa-il-backup).

Su Steam Deck `hoardd` gira in background in modalità Gioco e [il plugin Decky di Hoard](/download#decky) ti fa fare il backup, ripristinare qualsiasi versione, mettere in pausa e cercare nuovi giochi da lì, e ti avvisa quando un salvataggio sale, scende o fallisce.

## Hoard One o il tuo server

Hoard è gratuito e open source (AGPL-3.0). Usa **Hoard One** (server in UE, gratis con 2 GB e 3 dispositivi) o esegui `hoard-server` su PC, NAS o Raspberry Pi senza account da noi, senza telemetria verso di noi e senza limiti. Vedi [come fare self-host](/guides/self-host-hoard).

<!-- faq -->

## Domande frequenti

### Steam Cloud funziona con i giochi non-Steam aggiunti a Steam?

No. Aggiungere un eseguibile esterno crea solo una scorciatoia e un prefisso Proton; Steam non carica mai quei salvataggi sul cloud.

### Cosa succede ai salvataggi se rimuovo un gioco non-Steam dallo Steam Deck?

Steam può eliminare il prefisso `compatdata/<ID a 10 cifre>` insieme ai salvataggi al suo interno. Tenerlo sotto Hoard protegge ogni versione.

### Hoard può sincronizzare un gioco non presente in nessun database?

Sì. Hoard monitora qualunque cartella locale su disco senza launcher, con snapshot automatici, ripristino dopo crash e sync tra dispositivi.

### Posso sincronizzare tra Windows e Heroic o Lutris su Steam Deck?

Sì. Hoard abbina la cartella Windows del desktop a quella equivalente nel prefisso Proton o Wine sullo Steam Deck in un'unica cronologia.

### Come fa Hoard a sapere che un gioco con Proton o Wine è ancora aperto?

Dal `.exe` del gioco stesso. Con Proton e Wine il sistema mostra ogni gioco Windows come Wine, quindi Hoard cerca l'eseguibile del gioco tra i file che Wine ha caricato e lo riconosce come qualsiasi altro gioco. Così un salvataggio arrivato da un'altra macchina aspetta che tu esca dal gioco, e quando esci Hoard fa un'altra copia.

### Hoard sovrascrive le impostazioni grafiche tra PC e Steam Deck?

Di default Hoard salva i file di impostazioni insieme ai salvataggi ma non sovrascrive quelli di un'altra macchina al ripristino.
