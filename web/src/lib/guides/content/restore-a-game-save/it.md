---
title: "Come ripristinare un vecchio salvataggio"
description: "Salvataggio corrotto, mod difettosa o una scelta di cui ti penti? Torna a una versione precedente, passo dopo passo, senza perdere quella attuale."
order: 3
updated: 2026-12-28
---

Una brutta decisione nel gioco, un file corrotto o una mod che rompe tutto — a volte devi solo tornare indietro. Poiché Hoard conserva una cronologia completa delle versioni di ogni salvataggio, ripristinarne uno precedente richiede pochi secondi. E poiché quella cronologia sta sul server ed è condivisa da tutte le tue macchine, puoi tornare indietro da qualsiasi PC o Steam Deck, non solo da quello dove è nato il problema.

## Ripristinare una versione precedente

1. Apri **Hoard** e vai al gioco nella tua **Collezione**.
2. Apri la scheda **Versioni**. Vedrai ogni backup con data e dimensione.
3. Scegli la versione che vuoi e premi **Ripristina**.
4. Hoard riscrive quello snapshot nella cartella di salvataggio del gioco. Il salvataggio attuale viene salvato prima, quindi il ripristino è reversibile.

## Ripristinare su un PC nuovo o reinstallato

1. Installa Hoard e accedi con il tuo account.
2. Installa il gioco e cercalo nella **Collezione**, che elenca anche quello che hai nel cloud. Se dice **Nel cloud**, premi **Collega** per unirlo alla sua cartella su questo PC.
3. Ripristina l'ultima versione, o una più vecchia, e continua a giocare.

Poiché Hoard individua le cartelle di salvataggio tramite il manifesto comunitario PCGamingWiki (oltre 20.000 giochi) più il rilevamento di launcher e Proton/Wine, sa dove mettere un salvataggio ripristinato anche su un'installazione pulita, senza cercare percorsi a mano.

## Quando un salvataggio è corrotto o l'ha rotto una mod

Un gioco che crasha al caricamento, una mod che ha riscritto ciò che non doveva, un salvataggio automatico caduto a metà scrittura: il rimedio è lo stesso. Apri le **Versioni** del gioco, scegli l'ultima versione precedente al problema e ripristinala. Date e dimensioni bastano di solito a individuare il momento in cui è andata storta: un calo improvviso di dimensione è un buon indizio di un salvataggio troncato.

Se non sai quale sia quella buona, ripristina la candidata più probabile e verifica nel gioco. Riprovare non costa nulla, perché anche la versione appena sostituita è stata conservata.

## Cosa fa davvero un ripristino

Tre cose da sapere, perché sono quelle che rendono sicuro provarci:

1. **Il salvataggio attuale viene catturato per primo.** Il ripristino è reversibile: ciò che hai sostituito diventa una versione della cronologia come tutte le altre.
2. **Si scarica solo ciò che manca.** I file già su disco con il contenuto giusto vengono usati così come sono, quindi ripristinare un salvataggio grande dopo una piccola modifica sposta qualche megabyte e non l'intera cartella.
3. **I file che appartengono a questa macchina restano intatti.** Configurazione e log accanto al salvataggio vengono salvati, ma non riscritti sopra le tue copie locali: i tuoi comandi e le tue impostazioni grafiche sopravvivono a un ripristino arrivato da un altro PC.

## Ripristinare senza passare dai nostri server

Se fai girare il tuo `hoard-server`, i ripristini funzionano esattamente allo stesso modo, solo che le versioni arrivano dalla tua macchina invece che dalla nostra. Nessun account con noi, nessuna telemetria verso di noi, niente che passi dai nostri server. Vedi [come ospitare Hoard da solo](/guides/self-host-hoard).

## Suggerimento

I ripristini non sono mai distruttivi: il salvataggio che sostituisci viene prima catturato come nuova versione, quindi puoi sempre annullare un ripristino ripristinando la voce precedente. Passare dai backup locali manuali a Hoard aggiunge la cattura automatica a ogni salvataggio più una cronologia versionata e verificata con SHA-256 fuori dalla macchina, da cui ripristinare anche dopo un guasto del disco.

<!-- faq -->

## Domande frequenti

### Il ripristino sovrascrive i miei progressi attuali?

Solo dopo che il salvataggio attuale è stato catturato come nuova versione. Se ripristini quella sbagliata, ripristina la voce precedente e sei di nuovo al punto di partenza.

### Fin dove arriva la cronologia?

Su Hoard One, fino all'inizio: nessun piano ha un limite di versioni. L'unico tetto è quello che imposti tu, **Versioni da conservare** in **Impostazioni → Versioni**, e nemmeno quello elimina mai la versione più recente di un gioco o quelle che hai protetto con lo scudo. Un server self-hosted, per impostazione predefinita, sfoltisce le versioni vecchie: la cronologia recente resta completa e quella più vecchia si dirada. Puoi disattivarlo nella sua configurazione per tenere tutto.

### Posso ripristinare su un PC dove il gioco non è ancora installato?

Installa prima il gioco, così esiste la sua cartella dei salvataggi, poi ripristina. Hoard sa dove ogni gioco si aspetta i salvataggi e scrive lo snapshot nel posto giusto senza che tu debba cercare il percorso.

### Funziona tra Windows e una Steam Deck?

Sì. Lo stesso gioco tiene il salvataggio in posti diversi sui due — sulla Deck, dentro il prefisso Proton — e Hoard scrive la versione ripristinata dove quella macchina se l'aspetta.

### Il ripristino cambia su un server self-hosted?

Quasi per niente. Stessa app, stesso ripristino in un clic. La differenza è quanto indietro puoi andare: per impostazione predefinita un server self-hosted sfoltisce le versioni vecchie col tempo, e puoi disattivarlo nella sua configurazione.
