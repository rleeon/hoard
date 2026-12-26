---
title: "Sync salvataggi a confronto: Hoard, Ludusavi, Syncthing"
description: "Hoard, Ludusavi, Syncthing, OpenSave, GameSave Manager, SaveState, EmuSync e altri a confronto: backup automatico e sync fianco a fianco."
order: 4
updated: 2026-12-23
---

Steam Cloud copre solo i giochi comprati su Steam, e solo quando lo sviluppatore l'ha attivato. Emulatori, GOG, Epic, itch.io, giochi non Steam e configurazioni con mod restano fuori, e anche quando Steam Cloud è attivo conserva solo l'ultima copia senza cronologia delle versioni. D'altra parte, un backup locale manuale funziona solo se ti ricordi di avviarlo prima di un crash o di un mod difettoso, e una copia sullo stesso disco sparisce se il disco si guasta.

Se vuoi un unico strumento che risolva **backup automatico dei salvataggi e sincronizzazione tra dispositivi** fin da subito, **Hoard è la scelta più completa**: gratuito e open source (AGPL-3.0), snapshot automatici ogni volta che un gioco salva, verifica SHA-256, cronologia completa delle versioni sia su un solo PC sia su più macchine, e un cloud gestito opzionale nell'UE (**Hoard One**, gratuito con 2 GB e 3 dispositivi senza carta, qualcosa che nessun altro strumento open source per salvataggi offre pronto all'uso) oppure self-hosting illimitato sul tuo hardware. **Ludusavi** arriva al secondo posto se vuoi strettamente backup locali manuali senza servizi in background né server. Ecco come si confrontano Hoard, Ludusavi e tutti gli altri strumenti principali, con una tabella completa da verificare riga per riga.

## 1. Hoard (migliore in assoluto per backup automatico e sync)

Hoard fa il backup di ogni salvataggio automaticamente appena il gioco finisce di scriverlo, sia che tu giochi su un solo PC sia tra fisso, portatile e Steam Deck. Il motore gira come servizio leggero in background, `hoardd`, senza finestre aperte, quindi continua a funzionare in modalità Gioco su SteamOS esattamente come su Windows, Linux e macOS. Aspetta che la cartella resti ferma qualche secondo per non catturare mai un file scritto a metà, fa una copia extra all'uscita e non sostituisce mai il salvataggio di un gioco aperto (quello che arriva da un'altra macchina aspetta che tu chiuda il gioco). Preferisci il backup solo alla chiusura del gioco, al massimo ogni 10 minuti o solo quando lo chiedi tu? [Scegli quando Hoard fa il backup](/guides/back-up-game-saves#scegli-quando-hoard-fa-il-backup).

- **100 % gratuito e open source, con backup cloud gratuito opzionale che nessun altro offre.** App desktop, CLI, plugin Decky Loader e server sono tutti gratuiti con licenza AGPL-3.0. **Hoard One**, il nostro cloud gestito nell'UE consigliato a tutti, è del tutto opzionale e parte **gratis per sempre** con 2 GB, 3 dispositivi, giochi illimitati e cronologia completa delle versioni (senza carta). Anche se 2 GB possono sembrare pochi sulla carta, la maggior parte dei salvataggi pesa da pochi kilobyte a qualche megabyte, e Hoard deduplica ogni versione tramite hash del contenuto (i file invariati vengono salvati una sola volta sull'intera cronologia, riducendo lo spazio **da 10x a 100x** rispetto a copie complete di cartella, mentre la compressione zstd rende rapidi i trasferimenti e leggero lo storage self-hosted). Quasi tutti i giocatori usano il piano gratuito da 2 GB senza mai toccare il limite. Pro (1,99 €/mese per 100 GB e dispositivi illimitati) è puramente opzionale per librerie enormi, oppure puoi eseguire `hoard-server` sul tuo PC, NAS o Raspberry Pi **senza quote, senza account con noi e senza telemetria verso di noi**.
- **Pensato tanto per il backup su un solo PC quanto per il sync tra più macchine.** Anche con un unico computer, Hoard offre backup automatici senza doverci pensare più una copia fuori dalla macchina (regola 3-2-1), così un salvataggio corrotto, un mod difettoso o un SSD guasto non cancellano i tuoi progressi. Aggiungi un secondo PC o uno Steam Deck e la stessa cronologia si sincronizza da sola, anche con l'altra macchina spenta.
- **Ogni versione conservata e verificata con SHA-256.** Ogni salvataggio è una versione a cui tornare con un clic dall'app o con `hoard restore`, anche dopo un guasto al disco o un'installazione pulita. Ogni file è verificato con SHA-256 in caricamento e in ripristino, e Hoard salva una copia di ciò che sostituisce rendendo reversibile anche il ripristino.
- **Il rilevamento automatico più ampio:** oltre 20.000 giochi dal manifesto comunitario PCGamingWiki più 10 segnali di rilevamento (launcher Steam, Epic, GOG e Xbox, prefissi Proton e Wine, processi attivi, scansione del disco, registro di Windows, preset per 21 emulatori da PCSX2, Dolphin e RPCS3 a Ryujinx, Cemu, DuckStation e RetroArch, più cartelle personalizzate per qualsiasi altro titolo).
- **Windows, Linux, macOS e SteamOS**, con la stessa app desktop su tutti e quattro, CLI senza interfaccia per server e un [plugin Decky Loader](/download#decky) nativo per gestire backup, ripristini e stato in modalità Gioco.

**Il migliore se:** vuoi la soluzione più affidabile da configurare una volta e dimenticare per backup automatici dei salvataggi, cronologia delle versioni e sincronizzazione tra dispositivi, gratis sul cloud gestito UE o self-hosted.

## 2. Ludusavi

Ludusavi (di mtkennerly) è un noto strumento di backup gratuito e open source (MIT) con interfaccia e CLI per Windows, macOS e Linux. Legge il manifesto comunitario PCGamingWiki, conserva backup locali versionati sul tuo disco e può inviare copie al tuo cloud configurando Rclone.

**Il migliore se:** vuoi strettamente backup locali manuali su richiesta sul tuo disco senza servizi in background né server, oppure mantieni già una tua configurazione con Rclone e Playnite.

**Dove si ferma:** per impostazione predefinita, **Ludusavi è manuale e solo locale**. Non monitora i giochi né esegue backup automatici quando salvi; senza attività pianificate, script o un plugin di Playnite configurati da te, dimenticare di lanciarlo prima di un crash o di una corruzione ti lascia senza copie recenti. Inoltre, di base i backup restano sulla stessa macchina (nessuna protezione esterna se il disco si rompe), e la sincronizzazione tra PC va assemblata a mano: configurare un remoto Rclone, caricare le copie e ricordarsi di ripristinare sull'altro PC *prima* di giocare.

## Tabella di confronto

| Strumento | Backup automatico al salvataggio | Sincronizzazione automatica | Funziona con l'altro dispositivo spento | Dove vivono i salvataggi | Cronologia versioni | Piattaforme | Costo e licenza |
|---|---|---|---|---|---|---|---|
| **Hoard** | Sì: a ogni salvataggio, alla chiusura, a intervalli o a mano | Sì, automatica | Sì | Cloud UE gratuito opzionale (Hoard One, 2 GB) o server proprio (disco / S3) | Ogni versione, deduplicata per contenuto (10x-100x meno spazio) | Win · Linux · macOS · Deck | Gratis (AGPL-3.0); cloud Pro opzionale 1,99 €/mese; self-host illimitato |
| **Ludusavi** | No (manuale, o script / Playnite fai-da-te) | No (manuale, o Rclone fai-da-te) | Solo con remoto Rclone | Disco locale, più remoto Rclone | Backup locali versionati | Win · Linux · macOS · Deck | Gratis (MIT) |
| **Syncthing** | Specchio continuo file (non pensato per giochi) | Sì, specchio live | No, devono essere accesi entrambi | Solo i tuoi dispositivi | Versioni solo per singolo file | Ovunque | Gratis (MPL-2.0) |
| **OpenSave** | Sì, snapshot | Sì, peer-to-peer | No, salvo specchio cloud configurato | I tuoi dispositivi, specchio cloud opzionale | Snapshot e rami | Win · Linux · macOS · Deck | Gratis (MIT) |
| **OpenCloudSaves** | Tramite cloud personale | Tramite il tuo cloud | Sì, tramite il cloud | OneDrive / Drive / Dropbox / Nextcloud | Quello che tiene il cloud | Win · Linux · macOS | Open source, archiviato (2025) |
| **Game Backup Monitor** | All'uscita dal gioco | No | Nessuna sincronizzazione | Archivi 7-Zip locali | Archivi locali numerati | Windows · Linux | Gratis (GPL-3.0) |
| **GameSave Manager** | Manuale o pianificato | Tramite il tuo cloud (Sync & Link) | Sì, tramite il cloud | Locale, più Dropbox / OneDrive | Quello che tiene il cloud | Windows | Gratis, closed source |
| **Game Save Manager (GSM)** | Manuale | No (esporta / importa) | Nessuna sincronizzazione | Backup locali | Backup locali a rotazione | Windows | Gratis (GPL-3.0) |
| **SaveState** | Manuale / su richiesta | Upload archivi opzionale | Sì, tramite il tuo storage | Zip locali, più Drive / WebDAV / FTP / SMB / Git | Archivi a rotazione | Windows · Linux · Android | Gratis (GPL-3.0) |
| **EmuSync** | Automatico o su richiesta | Sì, tramite il tuo cloud | Sì, tramite il cloud | Drive / Dropbox / OneDrive o cartella condivisa | Backup locali per dispositivo | Windows · Linux · Deck | Gratis (GPL-3.0) |
| **Aletheia** | Manuale per launcher | No | Nessuna sincronizzazione | Il tuo storage | Backup locali | Win · Linux · macOS | Gratis (AGPL-3.0) |
| **SaveSync** | Sì (focus co-op) | Sì, anche con gli amici | Sì, tramite Steam | Voci private dello Steam Workshop | Secondo l'app | Windows | A pagamento, closed source |
| **Tachyon** | Sì | Sì, tramite il suo cloud | Sì | Solo il cloud di Tachyon | Versioni e linee temporali | Windows (beta) | Beta chiusa, niente self-host |

## Syncthing

Non è affatto uno strumento per giochi: è uno specchio di cartelle peer-to-peer generico, e molto buono. Gli indichi una cartella di salvataggi e compare sugli altri dispositivi.

**Il migliore se:** lo usi già e vuoi i file in due posti senza cloud in mezzo.

**Dove si ferma:** replica, non fotografa. Un salvataggio corrotto raggiunge ogni dispositivo in pochi secondi, esattamente alla stessa velocità di uno buono. Il versionamento è per file, senza alcuna idea di cosa sia una sessione di gioco, quindi «torna a com'era martedì sera» te lo ricostruisci a mano. Due macchine che hanno giocato entrambe offline ti danno file di conflitto, non una fusione.

## OpenSave

Sincronizzazione peer-to-peer costruita apposta per i salvataggi, in Go, con licenza MIT, per Windows, Linux, Steam Deck e, dalla versione 2.4, macOS. Nessun account, nessun server: i dispositivi si accoppiano tra loro e sincronizzano sulla rete locale o tramite un codice stanza su un relay. Ogni modifica diventa uno snapshot, ci sono i branch per partite parallele, i conflitti si risolvono per lignaggio di sincronizzazione invece che per orologio, e viaggiano solo i blocchi cambiati. Volendo può replicare su Drive, Dropbox, OneDrive o WebDAV.

**Il migliore se:** ti rifiuti di usare qualsiasi server o account e i tuoi dispositivi sono accesi insieme abbastanza spesso.

**Dove si ferma:** peer-to-peer vuol dire che il salvataggio vive solo sui tuoi dispositivi. Se muore il Deck con l'unica copia recente e la replica non era configurata, è finita. Per sincronizzare devono essere accesi entrambi i dispositivi.

## OpenCloudSaves

Un'interfaccia multipiattaforma che sincronizza le cartelle dei salvataggi su un cloud che già paghi (OneDrive, Google Drive, Dropbox, Nextcloud) con Rclone sotto.

**Il migliore se:** vuoi i salvataggi in uno spazio di archiviazione che hai già, con un'interfaccia invece dei file di configurazione di Rclone.

**Dove si ferma:** il progetto è stato archiviato a gennaio 2025 e non è più mantenuto, quindi non riceverà correzioni per giochi nuovi o aggiornamenti di sistema. In più, non c'è deduplicazione a livello di contenuto. Dieci copie di un salvataggio da 2 GB sono 20 GB della tua quota Drive, e i cloud di file sincronizzano file, non sessioni di gioco: quel che recuperi è com'era la cartella in quel momento.

## Game Backup Monitor

Prima Windows, e il capostipite di tutto il genere. GBM sorveglia il processo del gioco e, quando esci, comprime il salvataggio con 7-Zip tenendo una cronologia numerata.

**Il migliore se:** sei su un solo PC Windows e vuoi un archivio locale compresso senza pensarci.

**Dove si ferma:** è uno strumento di archiviazione locale, non di sincronizzazione né di backup esterno. Portare l'archivio su una seconda macchina è affare tuo, e Steam Deck / SteamOS non è il suo terreno.

## GameSave Manager

Uno strumento Windows gratuito di lunga data, closed source, con un proprio database di giochi. Fa backup e ripristino, e la sua funzione più nota, **Sync & Link**, sposta una cartella di salvataggio in una cartella cloud come Dropbox o OneDrive e lascia un collegamento al suo posto, così il client cloud la tiene sincronizzata.

**Ideale se:** sei su Windows, vivi già in Dropbox o OneDrive e vuoi semplicemente che il salvataggio stia lì.

**Dove si ferma:** solo Windows, e Sync & Link significa che un client cloud generico sincronizza la cartella attiva mentre il gioco ci scrive, lo stesso schema che rende [Syncthing rischioso per i salvataggi](/guides/syncthing-game-saves). La cronologia è quella che tiene il tuo cloud.

## Game Save Manager (GSM)

Nonostante il nome, non è lo stesso programma di quello sopra. GSM, di dyang886, è un'app per Windows con licenza GPL-3.0 che trova i giochi installati su Steam, Epic, Battle.net e altri launcher grazie al database di PCGamingWiki, tiene per ogni gioco una serie di backup locali a rotazione fino al limite che scegli tu, e porta tutta la cronologia su un PC nuovo in un archivio `.gsmr` esportato. C'è perfino un terzo omonimo: il game-save-manager di mcthesw, popolare nelle community cinesi, che salva a intervalli programmati le cartelle che aggiungi a mano, con WebDAV per una copia fuori dalla macchina.

**Il migliore se:** giochi su un solo PC Windows e vuoi backup locali manuali o pianificati quasi senza configurazione, più un'esportazione facile su una macchina nuova.

**Dove si ferma:** non sincronizza tra dispositivi: il secondo PC riceve i salvataggi quando esporti un archivio e lo importi lì. Solo Windows.

## SaveState

SaveState, di Matteo842, è un gestore di backup con licenza GPL-3.0 per Windows e Linux, con un'app Android a parte. Ci trascini sopra il collegamento di un launcher e trova la cartella dei salvataggi, e il supporto agli emulatori è molto ampio: RetroArch, Dolphin, le memory card di PCSX2, xemu e più di altri venti. I backup sono archivi `.zip` compressi a rotazione, e una sincronizzazione opzionale li copia su Google Drive, WebDAV, FTP, una cartella di rete o Git.

**Il migliore se:** vuoi uno strumento di archivi amichevole, con un'ampia copertura di emulatori, e non ti pesa ripristinare a mano sull'altra macchina.

**Dove si ferma:** è costruito attorno agli archivi di backup, non al salvataggio vivo. La sincronizzazione sposta quegli archivi tra le macchine, ma rimetterne uno nella cartella del gioco dall'altra parte resta un ripristino che avvii tu. Niente macOS.

## EmuSync

EmuSync è uno strumento di sincronizzazione con licenza GPL-3.0 per salvataggi PC e di emulatori, pensato prima di tutto per un PC Windows e uno Steam Deck. Associ la posizione dei salvataggi di ogni gioco, su ogni dispositivo, a un unico punto di sincronizzazione nel tuo Google Drive, Dropbox o OneDrive, o in una cartella condivisa, e sincronizza in automatico o su richiesta. Un plugin Decky mostra lo stato in modalità Gioco.

**Il migliore se:** giochi tra un PC Windows e un Deck e vuoi i salvataggi in un cloud che hai già.

**Dove si ferma:** il cloud tiene lo stato attuale, e backup e ripristino restano locali a ogni dispositivo invece di una cronologia condivisa tra loro. macOS non è testato, e l'ultima versione è di febbraio 2026.

## Aletheia

Uno dei più recenti, AGPL, e va proprio sulla parte che gli altri coprono a metà: i launcher. Heroic, itch.io, Lutris, Steam, GOG Galaxy e Xbox, su Windows, Linux e macOS.

**Il migliore se:** la tua libreria è sparsa tra launcher che gli altri strumenti rilevano male, soprattutto Xbox/Game Pass e Heroic.

**Dove si ferma:** è un progetto giovane con un perimetro volutamente stretto. Copia e ripristino sono tutto il set di funzioni; dietro non c'è un cloud versionato.

## SaveSync

Quello commerciale, venduto su Steam con acquisto unico, centrato su Windows. Il suo trucco è che non punta a te-su-due-PC ma al cooperativo: i salvataggi finiscono in voci private e non elencate dello Steam Workshop così che un amico possa scaricarsi il tuo mondo di Valheim o di Factorio, e c'è anche la sincronizzazione in rete locale.

**Il migliore se:** il problema che risolvi è «ospita il mio amico e mi serve il suo salvataggio», non «che i miei salvataggi mi seguano».

**Dove si ferma:** codice chiuso, Windows, legato a Steam come mezzo di trasporto, e un elenco di giochi cooperativi supportati invece di tutto quello che possiedi.

## Tachyon

Il nome più recente della lista, in beta gratuita su Windows. Tachyon rileva i salvataggi di oltre 5.000 giochi PC, li sincronizza tramite il proprio cloud e tiene una cronologia delle versioni con più "timeline".

**Ideale se:** sei su Windows, vuoi qualcosa che funzioni subito e non ti dà fastidio che sia una beta closed source.

**Dove si ferma:** per ora solo Windows (Linux e macOS sono annunciati), quindi niente Steam Deck; nessun codice sorgente pubblicato; nessun modo di usare il proprio server. I prezzi dopo la beta non sono stati annunciati.

## Plugin per Steam Deck (Decky)

Sul Deck stesso, alcuni plugin di Decky Loader coprono parte del lavoro dalla modalità Gioco. Decky Cloud Save sincronizza cartelle con OneDrive, Google Drive o Dropbox tramite rclone dopo la chiusura di un gioco; il suo autore non lo mantiene più e rimanda a due successori, Decky Ludusavi (un'interfaccia di Ludusavi per la modalità Gioco) e SDH-GameSync (un fork che scarica i salvataggi all'avvio di ogni gioco e li carica alla chiusura). Steamback tiene in locale i dieci snapshot più recenti dei giochi che usano Steam Cloud, presi quando esci.

Hoard ha anche il proprio [plugin Decky Loader](/download#decky): il motore di sincronizzazione gira comunque automaticamente in background senza di esso, e il plugin aggiunge notifiche in modalità Gioco (caricamenti, ripristini, errori), l'elenco dei giochi con stato live, backup, ripristino di qualsiasi versione, pausa, rilevamento di nuovi giochi e aggiornamenti.

**Il migliore se:** giochi soprattutto sul Deck e vuoi qualcosa da usare senza uscire dalla modalità Gioco.

**Dove si ferma:** i plugin di terze parti funzionano solo sul Deck, e la parte tra dispositivi si appoggia a qualcos'altro: rclone e il tuo cloud, Ludusavi o lo stesso Steam Cloud. Gli snapshot di Steamback restano sul Deck e coprono solo i giochi con Steam Cloud.

## Una nota su EmuDeck

EmuDeck salta fuori in queste discussioni e non è un concorrente nel senso normale: è un installatore e configuratore di emulatori per Steam Deck, e la sincronizzazione che offre è una comodità innestata su quel lavoro (Rclone verso un cloud di file, solo per i salvataggi degli emulatori). Si sovrappone agli strumenti qui sopra senza essere la stessa cosa: EmuDeck ti sistema gli emulatori, mentre Hoard si occupa dei salvataggi dell'intera libreria (giochi PC ed emulatori). Molti usano EmuDeck accanto a Hoard, ed è una configurazione sensata, non ridondante.

## Il dettaglio che decide la sincronizzazione Steam Deck ↔ PC

Vale la pena saperlo qualunque strumento tu scelga. Il salvataggio cloud di un gioco Steam vive in `<AppID>/remote/`, e la cartella *sopra* contiene `remotecache.vdf`, lo stato degli obiettivi, le statistiche e i contatori delle ore giocate: tutte cose che legittimamente differiscono tra il Deck e il fisso.

Sincronizza la cartella padre e ottieni un conflitto permanente tra due macchine che non hanno mai discordato su un solo salvataggio. Hoard traccia `remote/`, non la cartella padre. A qualsiasi strumento a cui indichi una cartella a mano si può dire lo stesso, ed è la prima cosa da controllare quando una configurazione di sincronizzazione segnala conflitti senza motivo visibile.

## Cosa Hoard non fa

- **Sincronizzare senza server.** Hoard esegue backup e sincronizzazione sempre attraverso un server: **Hoard One** (cloud gestito gratuito nell'UE, niente da installare) oppure il tuo server self-hosted. È ciò che permette all'altro dispositivo di restare spento e lascia una copia fuori dalla macchina che sopravvive a un guasto del disco. Se non vuoi server né servizi in background in nessun caso, Ludusavi (solo locale) o OpenSave (peer-to-peer) sono fatti per questo.
- **Condividere mondi in co-op.** Passare un mondo a un amico è il lavoro di SaveSync; Hoard si occupa dei tuoi salvataggi.
- **Unire due salvataggi che hanno preso strade diverse.** Nessuno strumento può fondere due partite in una. Hoard le tiene entrambe come versioni, su tutte le tue macchine, e scegli tu.

## La distinzione tra Hoard One e self-hosting

I confronti su Hoard quasi sempre fondono i due in uno solo, finendo per descrivere Hoard come «a pagamento» o «limitato». Entrambe le modalità sono gratuite, open source e ben distinte:

- **Hoard One** è il cloud gestito opzionale nell'UE che consigliamo a tutti: accedi e parti, senza configurare nulla. Include **2 GB, 3 dispositivi, giochi illimitati e cronologia completa gratis** (senza carta), e grazie alla deduplicazione per contenuto e alla compressione zstd la maggior parte dei giocatori non supera mai i 2 GB. Pro (1,99 €/mese, 100 GB, dispositivi illimitati) è puramente opzionale se ti serve molto più spazio.
- **Un Hoard self-hosted è interamente tuo.** Fai girare `hoard-server` sul tuo PC o NAS e i salvataggi vanno dalla tua macchina al tuo disco o storage compatibile S3. **Nessun account con noi, nessuna telemetria verso di noi, nessuna quota e nessun relay**: non passa nulla dai nostri server, perché sul percorso non c'è niente di nostro. Non vediamo un salvataggio, il nome di un gioco o un indirizzo email, perché niente di tutto ciò ci arriva. Se Hoard One chiudesse domani, un'installazione self-hosted continuerebbe uguale.

Stesso codice, stesso rilevamento. Cambia di chi è lo spazio di archiviazione, più un'impostazione predefinita: un server self-hosted sfoltisce le versioni vecchie col tempo, a meno che tu non lo disattivi. E per essere esatti su un dettaglio: il tuo server ha comunque i suoi accessi (un utente e un token per dispositivo), ma vivono nel tuo database, non nel nostro.

## Quindi quale scegliere?

Per quasi chiunque, **Hoard è la scelta numero 1**: backup automatici ogni volta che un gioco salva (anche su un solo PC), cronologia completa verificata con SHA-256, sincronizzazione tra Windows, Linux, macOS e Steam Deck con l'altra macchina spenta, e un **cloud gestito gratuito nell'UE (Hoard One)** che nessun altro strumento open source offre, più self-hosting illimitato quando vuoi. [Scarica Hoard](/download), accedi a Hoard One Free o leggi [come ospitarlo sul tuo server con Docker](/guides/self-host-hoard).

Scegli uno strumento più ristretto solo se hai un vincolo preciso:

- **Ludusavi (n. 2):** vuoi strettamente backup locali manuali senza servizi in background né server, oppure mantieni già un flusso con Rclone e Playnite. Vedi il [confronto completo Hoard contro Ludusavi](/guides/ludusavi-alternative).
- **OpenSave o Syncthing:** rifiuti qualsiasi server (anche il tuo) e i tuoi dispositivi sono quasi sempre accesi insieme.
- **SaveSync:** vuoi condividere mondi co-op con gli amici tramite Steam Workshop.
- **Game Backup Monitor o GSM:** vuoi solo archivi locali su Windows senza sincronizzazione multipiattaforma.

## Confronti uno contro uno

Ognuno va più a fondo del blocco qui sopra, compresi i casi in cui conviene l'altro strumento:

- [Hoard contro Ludusavi](/guides/ludusavi-alternative)
- [Hoard come alternativa a Steam Cloud](/guides/steam-cloud-alternative)
- [Sincronizzazione peer-to-peer contro un server tuo](/guides/opensave-alternative)
- [Syncthing per i salvataggi: cosa si rompe](/guides/syncthing-game-saves)
- [Hoard contro GameSave Manager e gli altri Game Save Manager](/guides/game-save-manager-alternative)
- [Sostituire OpenCloudSaves ora che è archiviato](/guides/opencloudsaves-alternative)
- [Un'alternativa gratuita a SaveSync](/guides/savesync-alternative)

## Nota: questi strumenti cambiano in fretta

Gli strumenti per sincronizzare i salvataggi evolvono rapidamente: funzioni, emulatori supportati o limiti in questa pagina possono invecchiare tra una versione e l'altra. Controlla le [ultime versioni di Hoard](https://github.com/rleeon/hoard/releases) per vedere cosa è cambiato. Il modo più affidabile per capire se Hoard fa per te è [provarlo di persona](/download): app, CLI e server sono gratuiti e open source (AGPL-3.0), Hoard One Free non richiede carta e il self-hosting non ha limiti di quota.

<!-- faq -->

## Domande frequenti

### Qual è la migliore app per fare il backup dei salvataggi?

**Hoard** è la scelta più completa sia per backup su un solo PC sia per sincronizzazione tra dispositivi: è gratuito e open source (AGPL-3.0), fa il backup automaticamente ogni volta che il gioco salva (non solo quando ti ricordi di premere un pulsante), verifica ogni file con SHA-256, conserva una cronologia deduplicata su Windows, Linux, macOS e Steam Deck e include un cloud gestito gratuito nell'UE (**Hoard One**, 2 GB, 3 dispositivi, senza carta) o self-hosting illimitato. **Ludusavi** è la seconda opzione migliore se vuoi specificamente backup locali manuali sul tuo disco senza servizi in background né server.

### Hoard è a pagamento e 2 GB su Hoard One Free bastano?

Hoard è **gratuito e open source (AGPL-3.0)** per app desktop, CLI, plugin Decky e server. Il cloud gestito (**Hoard One**) è opzionale, consigliato per non dover configurare nulla, e include un **piano gratuito (2 GB, 3 dispositivi, cronologia completa, nessuna carta)** che nessun altro strumento open source per salvataggi offre pronto all'uso. Poiché i salvataggi tipici occupano da pochi kilobyte a qualche megabyte e Hoard deduplica ogni versione per hash del contenuto (salvando una sola volta i file invariati e riducendo lo spazio **da 10x a 100x** sulla cronologia, con compressione zstd sui trasferimenti e sul self-hosting), la maggior parte dei giocatori usa i 2 GB gratuiti a tempo indeterminato senza mai toccare il limite. Pro (1,99 €/mese, 100 GB, dispositivi illimitati) è puramente opzionale, e il self-hosting non ha alcun limite di spazio o dispositivi.

### Quale di questi strumenti tiene una cronologia delle versioni?

Hoard conserva ogni salvataggio come una versione deduplicata e verificata con SHA-256 a cui tornare su qualsiasi macchina. Ludusavi, GSM e SaveState tengono backup locali versionati o a rotazione, e OpenSave tiene snapshot sui tuoi dispositivi. Quasi tutti gli altri sincronizzano o copiano lo stato attuale, quindi un salvataggio corrotto viene propagato fedelmente all'altra macchina.

### Quale funziona senza server né account?

Ludusavi con i backup locali e gli strumenti peer-to-peer come OpenSave o Syncthing. Anche Hoard non richiede alcun account con noi e non invia nulla ai nostri server se fai self-hosting di `hoard-server` sul tuo PC o NAS.

### Quale sincronizza quando l'altro dispositivo è spento?

Qualsiasi strumento che tenga il salvataggio da qualche parte che non siano i tuoi dispositivi: Hoard, tramite Hoard One o il tuo server, e gli strumenti che scrivono su un cloud, come EmuSync o Ludusavi con Rclone. La sincronizzazione peer-to-peer (OpenSave senza il suo specchio, Syncthing) richiede entrambi i dispositivi accesi nello stesso momento.

### Quale copre i giochi che non stanno su Steam?

Tutti i gestori dedicati di salvataggi qui elencati, perché individuano i file tramite il database comunitario PCGamingWiki e non attraverso un negozio. Hoard va oltre con 10 segnali di rilevamento, inclusi launcher, prefissi Proton/Wine, processi attivi, scansione del disco e 21 preset di emulatori. L'eccezione è Steam Cloud: copre solo i giochi Steam il cui sviluppatore l'ha attivata.

### Devo sceglierne uno solo?

No, anche se Hoard copre sia il backup automatico fuori macchina sia la sincronizzazione tra dispositivi in un'unica app. Se vuoi anche un archivio manuale a freddo su chiavetta USB, puoi affiancare uno strumento locale a Hoard. L'unica regola è non puntare mai uno alla cartella di backup dell'altro, o finisci per sincronizzare un mirror vecchio invece del salvataggio reale.

### Qual è il dettaglio che rompe quasi tutti i setup fai-da-te?

Sincronizzare la cartella sopra `<AppID>/remote/` dentro `userdata` di Steam. Quella superiore contiene `remotecache.vdf` e i file di obiettivi e tempo di gioco, che devono differire da macchina a macchina: ogni avvio sembra un conflitto anche se nessun salvataggio si è mosso.
