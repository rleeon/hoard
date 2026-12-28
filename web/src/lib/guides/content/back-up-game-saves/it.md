---
title: "Come fare il backup dei salvataggi automaticamente"
description: "Backup automatico dei salvataggi PC a ogni salvataggio e sincronizzazione con gli altri PC e lo Steam Deck, con cronologia: non perdi più nulla."
order: 1
updated: 2026-12-28
---

Perdere un salvataggio significa perdere ore di progressi. **Hoard** è uno strumento gratuito e open source (AGPL-3.0) che fa il backup dei tuoi salvataggi PC automaticamente ogni volta che un gioco salva, verifica ogni file con SHA-256, conserva una cronologia completa delle versioni per tornare indietro in un clic e sincronizza ogni salvataggio tra i tuoi PC e lo Steam Deck.

## Cosa salva Hoard (e perché l'automatico batte il manuale)

Gli strumenti di backup locale manuale ti salvano solo se ti ricordi di lanciarli prima di un crash o di un mod difettoso, e una copia sullo stesso disco sparisce se il disco si rompe. Hoard risolve entrambi i problemi automaticamente, anche su un solo PC: il suo servizio in background rileva le cartelle di salvataggio dei giochi a cui giochi e versiona ogni copia fuori dalla macchina, su **Hoard One** (il nostro cloud gestito opzionale nell'UE, consigliato a tutti e **gratis per sempre** con 2 GB, 3 dispositivi e cronologia completa senza carta) oppure sul tuo server self-hosted senza quote.

Anche se 2 GB possono sembrare pochi a prima vista, la maggior parte dei salvataggi occupa da pochi kilobyte a qualche megabyte, e Hoard deduplica ogni versione tramite hash del contenuto (i file invariati vengono salvati una sola volta sull'intera cronologia, riducendo lo spazio **da 10x a 100x** rispetto a copie complete, mentre la compressione zstd rende veloci i trasferimenti e leggero lo storage self-hosted). Quasi tutti i giocatori usano il piano gratuito da 2 GB senza mai toccare il limite.

Per trovare dove ogni gioco conserva i salvataggi, Hoard legge il manifesto comunitario PCGamingWiki (oltre 20.000 giochi) e lo combina con 10 segnali di rilevamento: launcher Steam, Epic, GOG e Xbox, prefissi Proton e Wine, processi attivi, scansione del disco, registro di Windows e 21 preset per emulatori.

## Imposta i backup automatici

1. **Scarica e installa Hoard** per Windows, macOS o Linux dalla pagina di download.
2. Accedi, oppure punta l'app al tuo server self-hosted.
3. Apri la **Collezione**. Hoard cerca i giochi installati ed elenca i salvataggi trovati.
4. Aggiungi i giochi che vuoi proteggere. Hoard individua ogni cartella di salvataggio automaticamente; puoi aggiungere un percorso a mano se un gioco non viene rilevato.
5. Lascia attiva la **modalità automatica**. Hoard sorveglia le cartelle di salvataggio e fa il backup ogni volta che un gioco salva.

Da ora ogni sessione viene catturata senza che tu faccia nulla.

## Dove i giochi PC tengono davvero i salvataggi

Non esiste un posto solo, ed è esattamente il motivo per cui uno strumento così esiste. Nella pratica un salvataggio finisce in uno di questi punti:

- **Dentro Steam**, in `userdata/<UserID>/<AppID>/remote/`, la cartella che Steam Cloud sincronizza per conto suo.
- **`Documenti\My Games\…`**, la cosa più simile a una convenzione che Windows abbia.
- **`%APPDATA%`, `%LOCALAPPDATA%` o `LocalLow`**, dove scrive la maggior parte dei giochi Unity e Unreal.
- **`%USERPROFILE%\Saved Games`**, usata da un gruppo più ristretto ma testardo di titoli.
- **La cartella di installazione del gioco**, dove sorprendentemente molti titoli vecchi salvano ancora.
- **Su Linux**, `~/.local/share` o `~/.config` per i giochi nativi, e dentro il prefisso Proton — `steamapps/compatdata/<AppID>/pfx/drive_c/users/steamuser/…` — per quelli Windows.
- **Su macOS**, `~/Library/Application Support`.

Da dove arrivi il gioco conta poco: i titoli GOG, Epic e itch finiscono negli stessi pochi posti, perché a decidere sono il motore e lo sviluppatore, non il negozio.

Per alcuni giochi popolari c'è una pagina con i percorsi esatti, cosa c'è nella cartella e le trappole da evitare: [Cyberpunk 2077](/guides/cyberpunk-2077-save-location), [Crimson Desert](/guides/crimson-desert-save-location), [Marvel's Spider-Man 2](/guides/spider-man-2-save-location), [Baldur's Gate 3](/guides/baldurs-gate-3-save-location) [Palworld](/guides/palworld-save-location), [Elden Ring](/guides/elden-ring-save-location) e [GTA 6](/guides/gta-6-save-location), oppure sfoglia [oltre 300 percorsi di salvataggi](/saves).

## Cosa viene salvato e cosa no

Una cartella di salvataggi contiene raramente solo salvataggi, quindi Hoard divide ciò che trova in tre mucchi:

- **I dati di salvataggio** vengono copiati e ripristinati. Quelli sono i tuoi progressi.
- **I file che appartengono a una macchina specifica** — configurazione, log e simili — vengono caricati per far parte del backup, ma mai riscritti sopra la copia di un altro PC. Le tue impostazioni grafiche restano tue.
- **La spazzatura** — cache, dump dei crash, temporanei — viene ignorata, così un backup non si gonfia con roba che non rivorresti mai.

## Quando avviene il backup

Hoard sorveglia la cartella e la cattura **ogni volta che il gioco salva**, anche a metà sessione, e un'ultima volta quando esci. Non cattura mai un file a metà: aspetta che la cartella resti ferma per qualche secondo e, se il gioco tiene ancora un file aperto, aspetta anche quello. I giochi che salvano di continuo hanno un intervallo minimo tra un backup e l'altro, così una serata di gioco non diventa cento versioni.

Quello che arriva dalle tue altre macchine va al contrario: aspetta che tu chiuda il gioco, così la tua partita non cambia mai sotto i tuoi piedi.

Ogni cattura è una versione. Gli snapshot sono archiviati per hash del contenuto, quindi un file invariato viene salvato una volta sola: dieci versioni di un salvataggio da 2 GB che cambia poco tra una sessione e l'altra occupano circa 2 GB, non 20.

### Scegli quando Hoard fa il backup

Fare il backup a ogni salvataggio è l'impostazione predefinita, non una regola. Decidi tu:

- **Ogni volta che il gioco salva:** l'impostazione predefinita. La copia parte 5 secondi dopo l'ultima scrittura, e con **Attendere prima del backup**, in **Impostazioni**, scegli da 3 a 15. Parte dopo 30 secondi se il gioco non smette mai di scrivere. Un gioco che salva in automatico di continuo si assesta su una versione al minuto.
- **Solo alla chiusura del gioco:** **Backup alla chiusura del gioco**, in **Impostazioni**, vale per tutti i giochi, e ogni gioco può avere la sua scelta. Le sessioni molto lunghe hanno comunque una copia di sicurezza ogni quattro ore, e se Hoard non vede il gioco in esecuzione, fa il backup a ogni salvataggio.
- **Ogni tanto:** nella pagina del gioco, il preset **Risparmio dati** fa al massimo un backup ogni 10 minuti, e **Sessione breve** al massimo uno ogni 30 secondi.
- **Solo quando vuoi tu:** con **Tutto manuale**, in **Impostazioni**, niente viene caricato o scaricato da solo. Premi **Backup ora**, un pulsante che funziona in tutte le modalità.
- **Con i tuoi orari:** `hoard backup <save-id>` fa il backup di un gioco dal terminale, quindi cron o l'Utilità di pianificazione di Windows possono lanciarlo ogni quanto vuoi. `hoard saves` mostra gli ID.

## E sincronizzati su ogni macchina

Un backup ti salva già da un file corrotto. Se giochi su più di una macchina, gli stessi backup diventano anche sincronizzazione: installa Hoard sugli altri PC o su uno Steam Deck con lo stesso account e Hoard abbina ogni gioco tra le macchine. Quando smetti di giocare su una, il salvataggio più recente ti aspetta sulla successiva. Altro in [sincronizzare i salvataggi tra più PC](/guides/sync-game-saves-across-pcs) e [tra Steam Deck e PC](/guides/sync-saves-steam-deck-pc).

## Backup senza passare dai nostri server

Se preferisci non usare il cloud di nessuno, fai girare `hoard-server` per conto tuo e punta l'app lì. I salvataggi vanno dal tuo PC al tuo disco: nessun account con noi, nessuna telemetria verso di noi e niente che passi dai nostri server. Vedi [come ospitare Hoard da solo](/guides/self-host-hoard).

## Suggerimento: controlla la cronologia

Apri la scheda **Versioni** di un gioco per vedere ogni backup con data e dimensione. Da lì puoi ripristinare qualsiasi versione precedente con un clic. I tuoi salvataggi viaggiano cifrati, sono archiviati nell'UE, e puoi esportarli o eliminarli quando vuoi.

Vuoi vedere come Hoard regge il confronto con gli strumenti di backup manuale? Leggi il nostro [confronto completo tra strumenti di backup e sync](/guides/game-save-sync-comparison) o il faccia a faccia [Hoard contro Ludusavi](/guides/ludusavi-alternative).

<!-- faq -->

## Domande frequenti

### Hoard è gratis per il backup dei salvataggi, e 2 GB bastano?

Sì. App desktop, CLI, plugin Decky e server sono 100 % gratuiti e open source (AGPL-3.0). Il backup cloud gestito (**Hoard One**) è opzionale, consigliato per non dover configurare nulla, e include **2 GB, 3 dispositivi e cronologia completa gratis** (senza carta), cosa che nessun altro strumento open source offre pronto all'uso. Poiché i salvataggi tipici sono molto piccoli e Hoard deduplica i file invariati tra le versioni (risparmiando **da 10x a 100x** sulla cronologia rispetto a copie complete, con compressione zstd sui trasferimenti e sui server self-hosted), la maggior parte dei giocatori non arriva mai a 2 GB. Pro (1,99 €/mese, 100 GB, dispositivi illimitati) è puramente opzionale, e il self-hosting non ha limiti.

### Hoard fa backup mentre gioco?

Sì. Ogni volta che il gioco finisce di scrivere un salvataggio e la cartella resta ferma per qualche secondo, Hoard lo cattura, e un'ultima volta quando esci. Non carica mai un file scritto a metà, e i salvataggi delle tue altre macchine aspettano che tu chiuda il gioco. Preferisci il backup solo alla chiusura del gioco, al massimo ogni 10 minuti o solo quando lo chiedi tu? [Scegli quando Hoard fa il backup](/guides/back-up-game-saves#scegli-quando-hoard-fa-il-backup).

### Quanto spazio occupano i miei salvataggi?

Meno di quanto pensi. Le versioni sono deduplicate per hash del contenuto, quindi occupa spazio nuovo solo ciò che è davvero cambiato tra una sessione e l'altra: quasi tutte le collezioni stanno comode in un paio di gigabyte.

### E se uno dei miei giochi non viene rilevato?

Punta Hoard alla cartella a mano e la traccerà come qualsiasi altra. Il rilevamento copre migliaia di titoli, ma un gioco che salva in un posto insolito, o installato a mano, a volte ha bisogno dell'indizio.

### Fa il backup anche delle mod?

Hoard traccia la cartella dei salvataggi, quindi le mod che stanno altrove non entrano nel backup. È voluto: le mod sono grandi, si riscaricano, e una cartella di mod sincronizzata tra macchine crea più problemi di quanti ne risolva.

### Il self-hosting cambia il funzionamento dei backup?

Quasi per niente. Stesso rilevamento, stessa cattura automatica. L'unica differenza è un'impostazione predefinita: un server self-hosted sfoltisce le versioni vecchie col tempo, e puoi disattivarlo nella sua configurazione.
