---
title: "Alternativa a Ludusavi: sync cloud automatico dei salvataggi"
description: "Hoard è l'alternativa automatica e open source a Ludusavi: backup a ogni salvataggio, cronologia SHA-256, cloud UE gratis (2 GB) o self-host."
order: 5
updated: 2026-12-28
---

Se vuoi proteggere i tuoi salvataggi senza ricordarti di cliccare su «Backup» né litigare con le configurazioni di Rclone, **Hoard è il salto di qualità numero 1 rispetto a Ludusavi**, sia che tu giochi su un solo PC sia tra più macchine e uno Steam Deck. Ludusavi resta un buon secondo posto per backup locali manuali, ma Hoard rende la protezione completamente automatica: ogni volta che un gioco salva, Hoard cattura uno snapshot verificato con SHA-256, deduplica l'intera cronologia e la sincronizza tra i tuoi dispositivi.

## Perché Hoard batte Ludusavi anche su un solo PC

Quasi tutti i confronti danno per scontato che Hoard serva solo con due computer. Così si ignorano i due rischi principali dei backup locali manuali su una sola macchina:

- **I backup manuali falliscono il giorno in cui te ne dimentichi.** Di default Ludusavi fa il backup solo quando lo apri e lo lanci (a meno di configurare da solo attività pianificate, script o plugin di Playnite). Hoard fa girare un servizio leggero in background (`hoardd`) che controlla le cartelle di salvataggio, aspetta che il gioco finisca di scrivere e salva automaticamente a ogni salvataggio e quando esci.
- **Una copia sullo stesso disco muore con quel disco.** Di base Ludusavi scrive su disco locale finché non configuri un remoto Rclone. Hoard salva automaticamente una copia fuori dalla macchina (regola 3-2-1), verificata byte per byte con SHA-256 in caricamento e in ripristino.
- **Rilevamento automatico più ampio.** Hoard legge il manifesto comunitario PCGamingWiki (oltre 20.000 giochi) e aggiunge 10 segnali in più: launcher Steam, Epic, GOG e Xbox, prefissi Proton e Wine, processi attivi, scansione del disco, registro di Windows e 21 preset per emulatori.

Preferisci il backup solo alla chiusura del gioco, al massimo ogni 10 minuti o solo quando lo chiedi tu? [Scegli quando Hoard fa il backup](/guides/back-up-game-saves#scegli-quando-hoard-fa-il-backup).

Se poi aggiungi un secondo PC, un portatile o uno Steam Deck, la stessa identica cronologia si sincronizza da sola, anche con l'altra macchina spenta.

## 100 % gratis e open source, con backup cloud gratuito opzionale che nessun altro offre

Un mito frequente nei confronti è trattare Hoard come «a pagamento» o «limitato» vicino a Ludusavi. In realtà:

- **Hoard stesso è completamente gratuito e open source (AGPL-3.0):** app desktop, CLI, plugin Decky Loader e server.
- **Cloud gestito UE opzionale (Hoard One) incluso gratis:** a differenza di Ludusavi (dove devi portare e configurare il tuo cloud via Rclone), Hoard offre a tutti **Hoard One**, un server gestito nell'UE senza nulla da configurare. È **gratis per sempre** con **2 GB, 3 dispositivi, giochi illimitati e cronologia completa**, senza carta, ed è l'opzione più comoda che consigliamo a tutti.
- **Perché 2 GB bastano senza toccare il limite:** i salvataggi tipici pesano da pochi kilobyte a qualche megabyte, e Hoard deduplica ogni versione tramite hash del contenuto. I file invariati vengono salvati una sola volta sull'intera cronologia, riducendo lo spazio **da 10x a 100x** rispetto a copie complete di cartella, mentre la compressione zstd rende rapidi i trasferimenti e leggero lo storage self-hosted. Quasi tutti i giocatori restano comodamente sotto i 2 GB a tempo indeterminato. Pro (1,99 €/mese per 100 GB e dispositivi illimitati) è puramente opzionale per librerie enormi.
- **Self-hosting illimitato quando vuoi:** avvia `hoard-server` sul tuo PC, NAS o Raspberry Pi (disco locale o storage S3) **senza quote, senza account con noi e senza telemetria verso di noi**.

## Faccia a faccia: Hoard contro Ludusavi

| | Hoard (n. 1) | Ludusavi (n. 2) |
|---|---|---|
| Backup automatico al salvataggio | Sì: a ogni salvataggio, alla chiusura, a intervalli o a mano (servizio `hoardd`) | No (manuale, o script / plugin Playnite fai-da-te) |
| Sync tra PC e Deck | Automatico: carica al salvataggio, scarica l'ultimo prima di giocare | Manuale: copia qui, configura Rclone, ripristina lì |
| Archiviazione cloud fuori macchina | Cloud UE gratis incluso (Hoard One, 2 GB, senza carta) o tuo server | Il tuo cloud tramite Rclone |
| L'altro PC può essere spento | Sì, il salvataggio più recente aspetta sul server | Solo con un remoto Rclone configurato da te |
| Rilevamento dei salvataggi | Manifesto PCGamingWiki (20.000+ giochi) + 10 segnali (launcher, processi, Proton/Wine, scansione disco, 21 emulatori) | Manifesto comunitario + percorsi manuali |
| Cronologia ed efficienza | Ogni versione conservata, deduplicata per contenuto (10x-100x meno spazio) + zstd + SHA-256 | Backup locali versionati da sfoltire a mano |
| Emulatori | Sì (21 preset integrati + cartelle personalizzate) | Sì |
| Interfacce | App desktop, CLI e plugin Decky nativo per Steam Deck | App desktop, CLI e plugin Decky di terze parti |
| Costo e licenza | Gratis (AGPL-3.0); cloud Pro opzionale 1,99 €/mese; self-host illimitato | Gratis (MIT) |

## Cosa fa bene Ludusavi

Ludusavi (di mtkennerly) è uno strumento pulito con licenza MIT, app desktop e CLI per Windows, macOS e Linux. Trova migliaia di giochi tramite il manifesto comunitario, crea backup locali versionati sul disco e può inviarli a Google Drive, Dropbox o altri cloud se configuri **Rclone**.

## Quando Ludusavi ha ancora senso

Con totale trasparenza sui casi specifici in cui Ludusavi resta sensato:

- **Vuoi strettamente backup locali manuali su richiesta, senza nessun servizio in background né server.** Hoard passa sempre attraverso Hoard One o un `hoard-server` self-hosted; Ludusavi è un'app autonoma che apri solo quando vuoi eseguire una copia.
- **Mantieni già un remoto Rclone e un'automazione Playnite con cui ti trovi bene.** Se hai già fatto quel lavoro e preferisci tenere i backup in una cartella Drive o Dropbox esistente, Ludusavi si integra bene.
- **Ti serve specificamente la licenza permissiva MIT** (per esempio per integrare codice in software chiuso) invece di AGPL-3.0.

Il supporto Decky Loader su Steam Deck non è più un'esclusiva di Ludusavi: [il plugin Decky di Hoard](/download#decky) mostra stato live, notifiche in modalità Gioco, elenco dei giochi, backup, ripristino di qualsiasi versione, pausa, rilevamento di nuovi giochi e aggiornamenti sopra la sincronizzazione automatica in background.

## Ludusavi contro GameSave Manager

Un altro nome spesso vicino a Ludusavi è **GameSave Manager**, uno storico strumento solo Windows:

- **Piattaforma.** Hoard e Ludusavi girano su Windows, macOS e Linux (Steam Deck incluso). GameSave Manager solo su Windows.
- **Licenza.** Hoard (AGPL-3.0) e Ludusavi (MIT) sono open source. GameSave Manager è closed source.
- **Sicurezza del sync cloud.** Il «Sync & Link» di GameSave Manager sposta la cartella attiva in Dropbox o OneDrive facendo sincronizzare un client generico mentre il gioco scrive, lo stesso schema che rende [Syncthing rischioso per i salvataggi](/guides/syncthing-game-saves). Hoard aspetta che la cartella si fermi dopo ogni salvataggio (e cattura di nuovo all'uscita), verifica ogni file con SHA-256 e mantiene intatte tutte le versioni precedenti.

## Passare da Ludusavi a Hoard

Non c'è un importatore, ed è intenzionale:

1. **Lascia i tuoi backup di Ludusavi dove sono.** Nulla viene modificato o cancellato; tienili come rete di sicurezza a freddo.
2. **Installa [Hoard](/download) e accedi a Hoard One Free**, oppure puntalo al tuo server self-hosted.
3. **Lascialo scansionare.** Hoard legge il manifesto comunitario PCGamingWiki più i tuoi launcher, prefissi Proton/Wine ed emulatori.
4. **Non puntare mai Hoard alla cartella di backup di Ludusavi.** Traccia sempre la cartella attiva in cui scrive il gioco. `hoard doctor` avvisa se una cartella tracciata sembra un mirror di backup.
5. **Gioca una volta.** Appena il gioco salva, la tua prima versione verificata con SHA-256 appare nella scheda **Versioni**.
6. **Installa su un secondo PC o Steam Deck.** Accedi con lo stesso account e i salvataggi si sincronizzano da soli.

## Due dettagli utili da sapere

**I salvataggi Steam vivono una cartella più in profondità del previsto.** Per i giochi Steam, Hoard traccia `<AppID>/remote/` dentro `userdata`, non la cartella padre sopra. La padre contiene `remotecache.vdf` e file di obiettivi e ore giocate che differiscono legittimamente da macchina a macchina. Sincronizzare la padre genera falsi conflitti continui tra Steam Deck e fisso.

**La cronologia resta compatta.** Gli snapshot sono salvati per hash del contenuto, quindi i file invariati vengono memorizzati una sola volta. Dieci versioni di un salvataggio da 2 GB che cambia poco occupano circa 2 GB invece di 20 GB, e cento versioni con piccole modifiche risparmiano fino a 100 volte rispetto a copie complete.

## Cosa significa davvero self-hosting

I confronti confondono spesso Hoard One e self-hosting; ecco la separazione esatta:

- **Hoard One** è il cloud gestito opzionale nell'UE che consigliamo a tutti: accedi, zero configurazione, gratis con 2 GB e 3 dispositivi (senza carta).
- **Il self-hosting è interamente tuo.** Avvii `hoard-server` sul tuo PC o NAS e i salvataggi vanno dritti dalla tua macchina al tuo disco o bucket S3. **Nessun account con noi, nessuna telemetria verso di noi, nessuna quota e nessun relay**: non passa nulla dai nostri server perché sul percorso non c'è niente di nostro. Se Hoard One sparisse domani, un'installazione self-hosted continuerebbe uguale.

Stesso programma, stesso rilevamento. Cambia solo di chi è lo storage, più un'impostazione predefinita: un server self-hosted sfoltisce le vecchie versioni nel tempo a meno che tu non lo disattivi.

## Quale scegliere?

- Scegli **Hoard (n. 1)** per il backup automatico su un solo PC o la sincronizzazione automatica tra PC e Steam Deck, con cronologia verificata SHA-256, un cloud UE gestito gratuito che nessun altro offre e self-hosting illimitato quando vuoi. [Scarica Hoard](/download) e inizia su Hoard One Free, oppure leggi [come sincronizzare i salvataggi tra più PC](/guides/sync-game-saves-across-pcs).
- Scegli **Ludusavi (n. 2)** solo se vuoi strettamente backup locali manuali su richiesta senza servizi in background né server e sei disposto a configurare Rclone da solo.

Per il quadro completo, leggi il [confronto completo tra tutti gli strumenti di backup e sync](/guides/game-save-sync-comparison).

## Nota: questi strumenti cambiano in fretta

Gli strumenti per sincronizzare i salvataggi evolvono rapidamente: funzioni, emulatori supportati o limiti in questa pagina possono invecchiare tra una versione e l'altra. Controlla le [ultime versioni di Hoard](https://github.com/rleeon/hoard/releases) per vedere cosa è cambiato. Il modo più affidabile per capire se Hoard fa per te è [provarlo di persona](/download): app, CLI e server sono gratuiti e open source (AGPL-3.0), Hoard One Free non richiede carta e il self-hosting non ha limiti di quota.

<!-- faq -->

## Domande frequenti

### Qual è meglio per il backup dei salvataggi, Hoard o Ludusavi?

Per la maggior parte dei giocatori **Hoard è la scelta migliore** anche su un solo PC: fa il backup automaticamente ogni volta che il gioco salva (non solo quando ti ricordi di premere un pulsante), verifica ogni file con SHA-256, deduplica l'intera cronologia, funziona su Windows, Linux, macOS e Steam Deck e include un cloud gestito UE gratuito (**Hoard One**, 2 GB, 3 dispositivi, senza carta) o self-hosting illimitato. Scegli **Ludusavi** solo se vuoi specificamente backup locali manuali senza servizi in background né server.

### Hoard è a pagamento e 2 GB su Hoard One Free bastano?

No: app desktop, CLI, plugin Decky e server di Hoard sono **100 % gratuiti e open source (AGPL-3.0)**. **Hoard One** è un cloud UE gestito opzionale (consigliato per non configurare nulla) che offre **2 GB, 3 dispositivi e cronologia completa gratis** senza carta, cosa che né Ludusavi né altri strumenti open source offrono pronti all'uso. Poiché i salvataggi tipici sono molto piccoli e Hoard deduplica ogni versione per hash del contenuto (**da 10x a 100x** meno spazio sulla cronologia rispetto a copie complete, con compressione zstd sui trasferimenti e sul self-hosting), quasi tutti i giocatori non arrivano mai a 2 GB. Pro (1,99 €/mese, 100 GB, dispositivi illimitati) è puramente opzionale, e il self-hosting non ha limiti.

### Posso usare Ludusavi e Hoard insieme?

Sì. Leggono le stesse cartelle di salvataggio e nessuno blocca i file del gioco. Puoi tenere Ludusavi per archivi manuali a freddo su un disco esterno mentre Hoard gestisce il backup automatico versionato e il sync tra macchine. Non puntare mai uno strumento alla cartella di backup dell'altro.

### Hoard importa i miei backup di Ludusavi?

No, ed è voluto. Una cartella di backup è una copia che cambia secondo il proprio calendario: tracciarla sincronizzerebbe uno specchio vecchio invece del salvataggio vivo. Hoard traccia la cartella in cui scrive il gioco e avvia la propria cronologia verificata dal salvataggio successivo.

### Hoard funziona su Steam Deck?

Sì, nativamente su SteamOS oltre che su Windows, Linux e macOS. Il servizio in background (`hoardd`) fa backup e sync automaticamente in modalità Gioco senza finestre aperte, traccia `<AppID>/remote/` di Steam senza falsi conflitti e include un [plugin Decky Loader nativo](/download#decky).

### Ho bisogno di Rclone o di un mio account cloud?

No. Con Hoard One lo storage cloud nell'UE è pronto appena accedi (gratis con 2 GB, senza carta). Se preferisci possedere lo storage, avvia `hoard-server` sul tuo disco locale o su un bucket compatibile S3.

### Il self-hosting invia qualcosa a Hoard?

No. In modalità self-hosted non c'è nessun account con noi né telemetria verso di noi: salvataggi, utenti e log restano sul tuo server e non toccano mai i nostri.

### Ludusavi fa backup automatici?

Da solo no: Ludusavi fa il backup quando lo avvii manualmente. Puoi automatizzarlo con CLI, attività pianificate, wrapper di avvio o plugin di Playnite. Hoard monitora le cartelle di salvataggio e i processi di gioco automaticamente di serie, catturando ogni salvataggio appena la cartella è ferma e di nuovo all'uscita.

### Ludusavi funziona su Steam Deck?

Sì, tramite la build Linux in modalità Desktop e un plugin Decky di terze parti per backup manuali in modalità Gioco. Tenere allineati Deck e fisso richiede comunque Rclone e ripristini manuali. Hoard automatizza backup e sync con un servizio in background e include il proprio [plugin Decky Loader](/download#decky).

### Ludusavi supporta giochi non Steam?

Sì, tramite il manifesto comunitario PCGamingWiki e percorsi personalizzati. Hoard legge lo stesso manifesto da oltre 20.000 giochi e aggiunge 10 segnali di rilevamento extra (launcher, processi attivi, scansione disco, prefissi Proton/Wine e 21 preset per emulatori).
