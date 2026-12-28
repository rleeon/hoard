---
title: "Come sincronizzare i salvataggi tra più PC"
description: "Gioca su fisso, portatile e Steam Deck senza perdere progressi: sincronizza i salvataggi tra PC in automatico, con cronologia. Passo dopo passo."
order: 2
updated: 2026-12-28
---

Se giochi su più di un computer — un fisso a casa e un portatile in giro — Hoard mantiene i salvataggi sincronizzati così riprendi sempre da dove avevi lasciato.

## Come funziona la sincronizzazione

Hoard fa il backup di ogni salvataggio sul tuo cloud e scarica l'ultima versione sulle altre macchine. Quando finisci di giocare su un PC, il salvataggio più recente ti aspetta sul successivo.

I salvataggi si sincronizzano tra dispositivi in uno di due modi. Il cloud di un negozio (Steam Cloud, Epic, GOG) carica all'uscita i file che il gioco dichiara e li scarica prima dell'avvio, ma solo per i giochi in cui lo sviluppatore l'ha attivato, solo dentro il launcher di quel negozio e solo l'ultima copia. Uno strumento di sincronizzazione lavora sulla cartella dei salvataggi stessa, quindi non importa da dove arrivi il gioco.

Hoard è del secondo tipo. Passo dopo passo:

1. Tiene d'occhio la cartella dei salvataggi di ogni gioco. Quando il gioco salva e la cartella è ferma da qualche secondo, Hoard carica i file cambiati, compressi, sul tuo server: Hoard One o il tuo.
2. Lo fa di nuovo quando esci dal gioco.
3. Le altre macchine vedono la nuova versione e la scaricano prima che tu ci giochi. Non devono essere accese nello stesso momento: l'ultimo salvataggio aspetta sul server.
4. Ogni caricamento è una versione nella cronologia, quindi la copia sincronizzata non è mai l'unica.

Preferisci il backup solo alla chiusura del gioco, al massimo ogni 10 minuti o solo quando lo chiedi tu? [Scegli quando Hoard fa il backup](/guides/back-up-game-saves#scegli-quando-hoard-fa-il-backup).

## Imposta la sincronizzazione

1. Installa **Hoard** su ogni PC su cui giochi (Windows, macOS o Linux).
2. Accedi con lo **stesso account** su ogni macchina, o collegale allo stesso server self-hosted.
3. Aggiungi gli stessi giochi alla **Collezione** su ogni PC. Hoard li abbina per gioco, così un salvataggio fatto su uno appare sugli altri.
4. Tieni attiva la **modalità automatica**. Hoard carica a ogni salvataggio del gioco e scarica l'ultima versione prima che inizi.

## Arrivi da Ludusavi?

Ludusavi gestisce backup locali manuali e può inviare copie su un cloud tramite Rclone, ma automazione e sincronizzazione tra dispositivi restano fai-da-te: pianificare le copie, configurare un remoto Rclone e ricordarsi di ripristinare sull'altro PC prima di giocare.

Hoard automatizza l'intero flusso di serie. Combina il manifesto comunitario PCGamingWiki (oltre 20.000 giochi) con 10 segnali di rilevamento, carica automaticamente a ogni salvataggio e scarica l'ultima versione prima di iniziare, con cronologia deduplicata verificata con SHA-256 su tutti i tuoi PC. Niente remoti Rclone, niente script, cloud UE gratuito incluso (**Hoard One Free**, 2 GB, 3 dispositivi, senza carta) e self-hosting illimitato quando vuoi. Vedi il [confronto completo Hoard contro Ludusavi](/guides/ludusavi-alternative).

## Evitare i conflitti

Hoard è consapevole dei conflitti: confronta le date di modifica e conserva una copia locale di ogni salvataggio sostituito, così una sincronizzazione non distrugge mai i progressi in silenzio. Se un gioco è ancora aperto o un salvataggio è stato toccato negli ultimi secondi, Hoard aspetta.

## Steam Deck e desktop

Il setup a due macchine più comune è anche quello che si rompe più spesso quando lo si monta a mano, e quasi sempre per lo stesso motivo.

Su Windows il salvataggio di un gioco può stare in `Documenti\My Games\…` oppure dentro `userdata` di Steam. Su una Steam Deck lo stesso gioco Windows gira con Proton, quindi il salvataggio vive dentro un prefisso di compatibilità: `steamapps/compatdata/<AppID>/pfx/drive_c/users/steamuser/…`. Due percorsi molto diversi, un gioco solo, un solo progresso. Hoard legge i prefissi Proton oltre alle posizioni native e abbina quello che trova per gioco, così il salvataggio della Deck e quello del desktop diventano due versioni della stessa cronologia invece di due cartelle scollegate.

Il dettaglio da cui dipende tutto: per i giochi Steam, Hoard traccia `<AppID>/remote/` dentro `userdata`, **non** la cartella superiore. Quella superiore contiene anche `remotecache.vdf` e i file di obiettivi e tempo di gioco propri di ogni macchina, che tra Deck e desktop devono essere diversi. Se sincronizzi la cartella superiore, ogni avvio sembra un conflitto anche se nessun salvataggio si è mosso. È quell'unico errore a far sembrare rotti quasi tutti i setup artigianali tra Deck e PC.

## I giochi che Steam Cloud non copre

Se tutti i giochi a cui giochi supportassero Steam Cloud non ti servirebbe niente di tutto questo. Nella pratica:

- **Giochi che non vengono da Steam.** GOG, Epic, itch, Battle.net, l'app Xbox e tutto ciò che hai installato a mano.
- **Giochi Steam in cui lo sviluppatore non l'ha mai attivato**, o l'ha attivato per una sola piattaforma.
- **Emulatori.** RetroArch, Dolphin, PCSX2, RPCS3 e gli altri salvano dove preferiscono, e Steam non ne sa nulla.
- **Giochi che scrivono fuori dalla cartella sorvegliata da Steam**, e sono più di quanti immagini.

A Hoard non importa chi abbia pubblicato un gioco né da dove arrivi: traccia la cartella che cambia quando giochi.

## Quando due PC toccano lo stesso salvataggio

Giochi sul portatile senza lasciare che il fisso finisca di sincronizzare ed ecco il problema classico: due salvataggi, entrambi più recenti dell'ultima versione comune.

Hoard non sovrascrive mai alla cieca. Confronta le date di modifica, conserva una copia locale di ciò che sostituisce e aspetta finché un gioco è aperto o il salvataggio è stato toccato negli ultimi secondi: un file in scrittura non è un file da caricare a metà. Tutte le versioni precedenti restano nella cronologia cloud, quindi sbagliare versione costa due clic e non un fine settimana.

Il limite onesto: **Hoard non fonde due salvataggi divergenti.** Nessuno strumento può farlo — un file di salvataggio è opaco e non esiste un modo corretto di mescolare due pomeriggi di gioco diversi. Quello che ottieni invece è ogni versione, su ogni macchina, e la possibilità di scegliere.

## Le impostazioni si sincronizzano tra PC?

I salvataggi sì. Le impostazioni, di default, no, ed è voluto. La Steam Deck mostra perché: gira a 1280×800 con una GPU da portatile, mentre il tuo fisso magari va in 4K su qualcosa di molto più grosso. Copia il `graphics.ini` del fisso sulla Deck e il gioco parte a una risoluzione che lo schermo non può mostrare, con impostazioni che l'hardware non regge.

Per questo Hoard classifica ciò che trova in una cartella di salvataggio:

- **I salvataggi** si sincronizzano tra le macchine, ogni volta che il gioco ne scrive uno.
- **I file di impostazioni** (`graphics.ini`, `settings.cfg` e simili) restano in ogni backup, quindi non si perdono mai, ma un ripristino non li scrive sopra quelli di un'altra macchina. Se la voce del gioco nel database dei salvataggi dice che un `.ini` *è* il salvataggio, viene trattato come salvataggio.
- **Il superfluo**, come crash dump, file temporanei, log del motore tipo `Player.log` e la contabilità di Steam, non viene salvato affatto, così aprire un gioco non crea da solo una nuova versione.

Se invece vuoi che le impostazioni viaggino, spunta **Ripristina anche i file di impostazioni** quando ripristini una versione, oppure spunta il loro tipo in **Tipi di file**, nella scheda **Versioni** del gioco su entrambi i PC, perché ogni ripristino le porti, compresi quelli automatici. Utile quando i due PC hanno lo stesso schermo e hai già messo a punto il gioco una volta.

## Sincronizzare senza passare dai nostri server

Vale la pena dirlo chiaramente, perché è il punto su cui quasi tutti i confronti sbagliano. Ci sono due modi di usarlo:

- **Hoard One** è l'opzione gestita, quella che consigliamo a tutti: accedi e i salvataggi stanno sui nostri server, nell'UE.
- **Il self-hosting è interamente tuo.** Fai girare `hoard-server` sul tuo PC o sul tuo NAS e le tue macchine si sincronizzano attraverso quello. **Nessun account con noi, nessuna telemetria verso di noi, nessuna quota e nessun relay**: non passa nulla dai nostri server, perché sul percorso non c'è niente di nostro. Vedi [come ospitare Hoard da solo](/guides/self-host-hoard).

Stesso programma, stesso rilevamento. Cambia di chi è lo spazio di archiviazione, più un'impostazione predefinita: un server self-hosted sfoltisce le versioni vecchie col tempo, a meno che tu non lo disattivi.

## Suggerimento

Avvia il gioco con **Gioca** in Hoard: cerca un salvataggio più recente sugli altri dispositivi, lo scarica e solo allora apre il gioco. Se lo avvii in un altro modo, lascia prima che Hoard finisca; la **Collezione** mostra lo stato di ogni gioco.

<!-- faq -->

## Domande frequenti

### Quanti PC posso sincronizzare?

Tre nel piano gratuito, illimitati con Pro e illimitati in self-hosting: il tuo server, le tue regole.

### Le due macchine devono essere accese nello stesso momento?

No. Il salvataggio sale al server ogni volta che il gioco lo scrive e scende quando l'altra macchina lo chiede: il secondo PC può restare spento una settimana e ricevere comunque l'ultima versione all'accensione.

### E se gioco offline?

Nessun problema. Hoard tiene traccia di cosa cambia mentre giochi offline e carica da solo l'ultimo salvataggio appena la macchina torna online.

### Sincronizza anche mod e impostazioni?

I salvataggi sì. I file che appartengono a una macchina specifica — configurazione, log e simili — vengono caricati per essere nel backup, ma non riscritti sopra la copia di un altro PC: un'impostazione grafica che va bene al fisso è raramente quella che vuole il portatile.

### Il self-hosting manda qualcosa a Hoard?

No. In modalità self-hosted non c'è alcun account con noi né telemetria verso di noi: i tuoi salvataggi, i tuoi utenti e i tuoi log stanno sul tuo server e non toccano mai il nostro.

### Posso comunque copiare le mie impostazioni sull'altro PC?

Sì. Spunta **Ripristina anche i file di impostazioni** quando ripristini una versione, oppure spunta il loro tipo in **Tipi di file**, su entrambi i PC, per portarle a ogni ripristino. Da riga di comando, `hoard restore --allow-ini` fa lo stesso.
