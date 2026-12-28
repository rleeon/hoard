---
title: "DuckStation na nuvem: sincronize PS1 (PC e Steam Deck)"
description: "O DuckStation não tem nuvem nativa. Sincronize memory cards de PS1 entre PC e Steam Deck automaticamente com histórico: caminhos, tipos de card e dicas."
order: 16.5
updated: 2026-12-28
---

O DuckStation não sincroniza saves sozinho: seus memory cards de PS1 ficam em uma pasta local na máquina em que você jogou. O [Hoard](/download) adiciona sincronização automática na nuvem e histórico de versões por cima. Sempre que o DuckStation salva em um card, ele faz backup da pasta `memcards`, baixa os cards atualizados nos seus outros PCs e no Steam Deck e guarda cada versão anterior.

## Onde o DuckStation guarda seus saves

O DuckStation salva os memory cards de PlayStation 1 (arquivos `.mcd`) dentro de uma pasta `memcards`:

- **Windows:** `%LOCALAPPDATA%\DuckStation\memcards`. Instalações antigas usam `Documents\DuckStation\memcards`, e versões portáteis mantêm `memcards` ao lado do executável.
- **Linux:** `~/.local/share/duckstation/memcards`.
- **Steam Deck (Flatpak):** `~/.var/app/org.duckstation.DuckStation/data/duckstation/memcards` (builds mais antigos podem usar `config/duckstation/memcards`). Com o EmuDeck, `~/Emulation/saves/duckstation` aponta para lá.
- **macOS:** `~/Library/Application Support/DuckStation/memcards`.

Abra **Settings → Folders** no DuckStation para confirmar a pasta ativa. O Hoard detecta automaticamente Windows, Linux e o Flatpak do Steam Deck; no macOS ou em versão portátil, aponte para `memcards` uma única vez.

## Memory card por jogo vs card compartilhado

Em **Settings → Memory Cards**, você escolhe como o Slot 1 funciona:

- **Separate Card Per Game (Title) (recomendado):** cria um arquivo `.mcd` por código de jogo (como `SLUS-00707_1.mcd`). Só o jogo que você jogou muda no disco, mantendo envios pequenos e histórico organizado.
- **Shared Card:** coloca todos os jogos em um único `shared_card_1.mcd` (128 KB).

Qualquer que seja a escolha, **use a mesma opção em todas as máquinas**. Se o PC usar card por jogo e o Steam Deck usar card compartilhado, os nomes de arquivo não batem e o outro aparelho mostra um card vazio.

## Como o sync funciona no dia a dia

Jogue no PC e salve dentro do jogo. Assim que a pasta `memcards` para de mudar, o Hoard envia os arquivos `.mcd` modificados, compactados e verificados com SHA-256. Quando você ligar o Steam Deck online, o Hoard baixa os cards novos antes de abrir o jogo. Os dois aparelhos não precisam ficar ligados ao mesmo tempo. Prefere que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando você pedir? [Escolha quando o Hoard faz backup](/guides/back-up-game-saves#escolha-quando-o-hoard-faz-backup).

Se você usa Decky Loader no Steam Deck, [o plugin Decky do Hoard](/download#decky) deixa você fazer backup, restaurar qualquer versão ou pausar sem sair do Modo Jogo, e avisa quando um save sobe ou desce.

## Armadilhas para evitar

- **Feche o DuckStation, não só o jogo.** Suspender o Steam Deck deixa o processo aberto; feche o emulador antes de trocar de máquina.
- **Use a mesma região de disco.** Imagens NTSC-U (`SLUS`), PAL (`SLES`) e NTSC-J (`SLPS`) têm códigos diferentes e não compartilham cards por jogo.
- **Save states quebram entre versões.** Arquivos em `savestates/` dependem da versão exata do DuckStation. O Hoard sincroniza os memory cards reais por padrão; se quiser states, adicione `savestates/` manualmente e mantenha a mesma versão em todos os dispositivos.

## Como configurar

1. [Instale o Hoard](/download) no PC e no Steam Deck e entre no Hoard One Free (2 GB e 3 dispositivos, sem cartão) ou aponte para [seu próprio servidor](/guides/self-host-hoard).
2. Abra a **Coleção** e veja se o DuckStation está lá. Se não estiver, ou se você usa uma versão portátil, adicione-o em **Configurações → Detecção → Monitorar manualmente**, em **Emulador**, e aponte para a sua pasta `memcards`.
3. Confira se as duas máquinas usam o mesmo modo de memory card.
4. Jogue, salve no jogo e feche o DuckStation.

## Hoard One ou servidor próprio

O Hoard é gratuito e open source (AGPL-3.0). O **Hoard One** é nosso servidor gerenciado na UE, grátis com 2 GB e 3 dispositivos. Se preferir manter tudo em casa, rode `hoard-server` em um PC, NAS ou Raspberry Pi: sem conta conosco, sem telemetria para nós e sem cotas. Veja [como fazer self-host do Hoard](/guides/self-host-hoard) e [backup de saves de emuladores](/guides/back-up-emulator-saves).

<!-- faq -->

## Perguntas frequentes

### O DuckStation tem saves na nuvem integrados?

Não. O DuckStation salva os memory cards de PS1 na pasta local `memcards` sem sincronizar. O Hoard monitora essa pasta e sincroniza automaticamente com histórico completo.

### Posso sincronizar saves do DuckStation entre Windows e Steam Deck?

Sim. O Hoard detecta o DuckStation no Windows e nos caminhos Flatpak ou EmuDeck do Steam Deck, unindo tudo em um só histórico.

### É melhor usar card por jogo ou card compartilhado?

Separate Card Per Game (Title): cada jogo tem seu próprio `.mcd`, mantendo versões separadas por título. Só garanta que todos os aparelhos usem a mesma configuração.

### O Hoard sincroniza save states do DuckStation?

Não por padrão, porque states podem parar de funcionar após uma atualização. Se quiser sincronizá-los, adicione `savestates` manualmente e mantenha a mesma versão do DuckStation em todos os dispositivos.

### Funciona com DuckStation no Android?

Ainda não. Hoje o Hoard roda no Windows, macOS, Linux e Steam Deck.
