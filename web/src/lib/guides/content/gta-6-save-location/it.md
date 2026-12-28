---
title: "Salvataggi GTA 6: percorso e backup su PC, PS5 e Xbox"
description: "Dove sono i salvataggi di GTA 6 su PS5 e Xbox, percorsi PC attesi e come fare backup e sync di qualsiasi cartella PC personalizzata con Hoard."
order: 25
updated: 2026-12-28
---

GTA 6 è attualmente **solo su console (PS5 e Xbox Series X|S)**, senza una data ufficiale di uscita su PC annunciata da Rockstar. Su console i salvataggi restano nel sistema chiuso della console e nel relativo cloud, non in una cartella apribile da computer. Qui trovi dove stanno su console, dove finiranno probabilmente su PC secondo i recenti titoli Rockstar e come fare backup e sincronizzazione automatica di **qualsiasi cartella di salvataggio PC autonoma, non elencata o personalizzata** con [Hoard](/download) per proteggerti da crash e file corrotti.

## Dove salva GTA 6 su console

- **PS5:** nella memoria interna della console. Con PlayStation Plus la PS5 carica automaticamente i salvataggi anche sul cloud PlayStation. Senza abbonamento l'unica copia resta sulla console.
- **Xbox Series X|S:** sulla console e sincronizzati gratis in automatico sul cloud Xbox legato al tuo account Microsoft, senza abbonamento.

Nessuna delle due posizioni è navigabile come cartella da PC. La PS5 può fare il backup dell'intera console su USB, ma quel backup può essere ripristinato solo su una PS5.

## Dove saranno probabilmente i salvataggi di GTA 6 su PC

Gli ultimi giochi PC di Rockstar seguono tutti la stessa struttura sotto `Documents\Rockstar Games`:

- **GTA V Legacy:** `%USERPROFILE%\Documents\Rockstar Games\GTA V\Profiles\<ID profilo>`
- **GTA V Enhanced:** `%USERPROFILE%\Documents\Rockstar Games\GTAV Enhanced\Profiles\<ID profilo>`
- **Red Dead Redemption 2:** `%USERPROFILE%\Documents\Rockstar Games\Red Dead Redemption 2\Profiles\<ID profilo>`

Ogni account ha una sottocartella dedicata sotto `Profiles\<ID profilo>`. Per precedente, una versione PC ufficiale userà probabilmente `Documents\Rockstar Games\<nome gioco>\Profiles\<ID profilo>`, ma **il percorso non è ancora confermato ufficialmente** e aggiorneremo la pagina appena uscirà la versione PC.

Attenzione a OneDrive: se Windows reindirizza `Documenti` in OneDrive, `Rockstar Games` si sposta in `%USERPROFILE%\OneDrive\Documents\Rockstar Games` e OneDrive può bloccare o sovrascrivere i salvataggi durante il gioco. Vedi [OneDrive e salvataggi](/guides/onedrive-game-saves).

## Come fare backup e sync dei salvataggi di GTA 6 su PC (qualsiasi cartella)

Hoard non dipende da Steam Cloud, dal Rockstar Games Launcher né dal fatto che un gioco sia già presente nel database comunitario. Lavora direttamente su **cartelle locali su disco**, quindi può proteggere e sincronizzare subito qualsiasi installazione PC autonoma, fuori da Steam o con percorso personalizzato.

Per proteggere una cartella PC non elencata o personalizzata:

1. **Trova la cartella di salvataggio attiva.** Controlla `Documents\Rockstar Games`, `%APPDATA%`, `%LOCALAPPDATA%`, `%USERPROFILE%\Saved Games` o la cartella di installazione del gioco. Per esserne certo, salva nel gioco, chiudilo e cerca `datemodified:today` in Esplora File dentro `C:\Users\<utente>` (o `find ~ -type f -mmin -5 -not -path '*/.cache/*'` su Linux/Steam Deck). Vedi [dove vengono salvati i giochi su PC](/guides/where-are-pc-game-saves-stored).
2. **Aggiungi la cartella a mano in Hoard.** [Scarica Hoard](/download) (Windows, Linux, macOS o Steam Deck), accedi a Hoard One Free (2 GB, 3 dispositivi, senza carta) oppure collega [il tuo server](/guides/self-host-hoard), apri la **Collezione** e aggiungi quella cartella una volta come gioco personalizzato.
3. **Gioca con cronologia automatica.** Ogni volta che il gioco salva e di nuovo quando esci, Hoard crea uno snapshot deduplicato e verificato con SHA-256. Se un crash corrompe il file, torni alla versione precedente con un clic o sincronizzi la cartella con un secondo PC o uno Steam Deck.

Preferisci il backup solo alla chiusura del gioco, al massimo ogni 10 minuti o solo quando lo chiedi tu? [Scegli quando Hoard fa il backup](/guides/back-up-game-saves#scegli-quando-hoard-fa-il-backup).

Per altri launcher e giochi autonomi, vedi [sincronizzare i salvataggi dei giochi non-Steam](/guides/non-steam-game-saves).

## Il cloud di Rockstar su PC

Su GTA V e Red Dead Redemption 2 per PC, il cloud passa dal Rockstar Games Launcher invece che da Steam Cloud, anche sulle copie Steam. Come Steam Cloud conserva solo lo stato più recente, senza cronologia: un file corrotto sovrascrive quello buono. Hoard aggiunge la cronologia completa sopra.

## Nel frattempo giochi a GTA V o Red Dead Redemption 2 su PC?

Sono già entrambi su PC ed entrambi sono nel database comunitario dei salvataggi che Hoard usa, quindi non c'è nessuna cartella da indicare: Hoard trova da solo la cartella `Profiles`. Il launcher di Rockstar tiene solo l'ultima copia, quindi è la cronologia a riportarti al salvataggio di ieri dopo un crash o una mod sbagliata. La configurazione è la stessa di qualsiasi gioco: vedi [come fare il backup dei salvataggi](/guides/back-up-game-saves) e [come sincronizzarli tra più PC](/guides/sync-game-saves-across-pcs).

## Posso fare il backup dei salvataggi console con Hoard?

No su PS5 o Xbox. Hoard gestisce solo file locali su Windows, macOS, Linux e Steam Deck.

<!-- faq -->

## Domande frequenti

### GTA 6 è uscito su PC?

Non ufficialmente. GTA 6 è uscito prima su PS5 e Xbox Series X|S e Rockstar non ha ancora annunciato una data ufficiale per PC.

### Dove sono i salvataggi di GTA 6 su PS5 e Xbox?

Su PS5 nella console e nel cloud PlayStation Plus se i caricamenti automatici sono attivi. Su Xbox Series X|S sulla console e sincronizzati gratis sul cloud Xbox.

### Hoard può fare il backup di GTA 6 su PC se il gioco non è nel database o non usa un launcher?

Sì. Hoard monitora qualsiasi cartella locale su disco senza richiedere Steam o Rockstar Launcher. Aggiungi la cartella una volta come gioco personalizzato e otterrai snapshot automatici a ogni salvataggio, ripristino in un clic dopo un crash e sync tra PC e Steam Deck.

### Cosa succede se un gioco sovrascrive un solo salvataggio automatico o va in crash?

Hoard salva ogni scrittura come versione separata e deduplicata nella cronologia, anche se il gioco usa un solo slot di autosave. Se un crash corrompe il salvataggio, puoi ripristinare qualsiasi versione precedente.

### La cartella include i progressi online?

Nei titoli Rockstar su PC (GTA Online e Red Dead Online) i progressi online restano sui server di Rockstar, non nei file locali: i backup locali riguardano solo la modalità Storia.
