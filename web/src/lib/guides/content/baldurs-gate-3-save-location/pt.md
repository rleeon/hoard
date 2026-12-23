---
title: "Onde ficam os saves de Baldur's Gate 3 (PC e Steam Deck)"
description: "Onde o Baldur's Gate 3 guarda os saves no Windows, Steam Deck e Mac, o que é save e o que são mods ou definições, o modo Honra, backup e sincronização."
order: 23
updated: 2026-12-23
---

No Windows, o Baldur's Gate 3 guarda os saves em `%LOCALAPPDATA%\Larian Studios\Baldur's Gate 3\PlayerProfiles\Public\Savegames\Story`, uma pasta por save. É o caminho que a Larian indica no seu FAQ de suporte. Abaixo tens os caminhos no Steam Deck e no Mac, o que está ao lado dos saves, o modo Honra e como manter tudo com backup e sincronizado entre o PC e o Steam Deck.

## Onde o Baldur's Gate 3 guarda os saves

- **Windows:** `%LOCALAPPDATA%\Larian Studios\Baldur's Gate 3\PlayerProfiles\Public\Savegames\Story`
- **Steam Deck** (versão nativa, a predefinida desde setembro de 2025): `~/.local/share/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`
- **Steam Deck com Proton, e outros PCs com Linux:** `~/.local/share/Steam/steamapps/compatdata/1086940/pfx/drive_c/users/steamuser/AppData/Local/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`
- **Mac:** `~/Documents/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`

Desde o Hotfix 34, em setembro de 2025, o Steam Deck corre uma versão nativa do jogo que guarda fora do Proton, na primeira pasta acima. A Larian só suporta essa versão no Steam Deck: os outros PCs com Linux continuam a correr a versão de Windows com o Proton, com os saves dentro do prefixo do Proton que o Steam mantém para ele; `1086940` é o ID do jogo no Steam. Os saves de antes da mudança ficam nesse prefixo. Com o Steam Cloud ligado, os mais recentes chegam sozinhos à pasta nova; sem ele, copia a pasta `Savegames` uma vez no modo de área de trabalho. Se o jogo estiver instalado no cartão microSD, a pasta `compatdata` desse prefixo está no cartão.

## O que é save e o que não é

Cada save é **uma pasta** dentro de `Story`, com um arquivo `.lsv` e uma miniatura. O que está à volta é outra coisa:

- **`Mods`** (dentro de `Baldur's Gate 3`) guarda os arquivos dos mods.
- **`modsettings.lsx`** (dentro de `PlayerProfiles\Public`) é a lista de mods ativos e a sua ordem de carregamento.
- **As definições**, como gráficos e controlos, são arquivos de configuração junto ao perfil, não fazem parte de um save.

A armadilha são os mods. Um save feito com mods espera os mesmos mods ativos ao carregar. Se levares um save com mods para outro PC, leva também a lista de mods, ou o jogo avisa que faltam mods e o save pode não carregar como esperas.

## Quanto ocupam os saves de Baldur's Gate 3

Um save sozinho ocupa pouco. O problema é que cada save que guardas, manual, rápido ou automático, é mais uma pasta dentro de `Story`, e numa campanha longa vão-se acumulando. É habitual a pasta `Story` passar de 1 GB, e algumas chegam a vários.

Para a aliviar, apaga no ecrã de carregamento do jogo os saves que nunca mais vais usar, ou apaga as pastas deles em `Story` com o jogo fechado. Guarda os mais recentes e aqueles a que queiras poder voltar antes de uma grande escolha.

## O modo Honra

O modo Honra tem um único save que o jogo sobrescreve enquanto jogas, e se o teu grupo cair, a partida em Honra acaba (podes continuar no modo Personalizado, sem a Honra). Fazer backup desse save é decisão tua: uma cópia antes de um combate difícil é, tecnicamente, uma forma de voltar atrás, e há quem a queira precisamente depois de um crash ou de um bug, enquanto outros o veem como fazer batota ao modo. Uma ferramenta de backup guarda as versões na mesma; se alguma vez restaurares uma, é entre ti e os dados.

## O Baldur's Gate 3 tem saves na nuvem?

Sim. No Steam usa o Steam Cloud, que mantém em dia os últimos saves entre máquinas com a mesma conta. Só guarda o estado atual: se um save se corromper ou a atualização de um mod o estragar, é essa a versão que se sincroniza.

## Fazer backup à mão

1. Fecha o jogo por completo.
2. Copia a pasta `PlayerProfiles` inteira do caminho acima (contém `Savegames` e `modsettings.lsx`).
3. Para restaurar, fecha o jogo e volta a copiá-la.

## Backup e sincronização automáticos com o Hoard

O [Hoard](/download) faz backup da pasta de saves sempre que o jogo grava e outra vez quando sais, e guarda todas as versões, por isso um save estragado pela atualização de um mod ou por um patch está a um restauro de distância. Também mantém a pasta sincronizada entre os teus PCs e um Steam Deck. Preferes que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando pedires? [Escolhe quando o Hoard faz backup](/guides/back-up-game-saves#escolhe-quando-o-hoard-faz-backup).

1. Instala o Hoard e inicia sessão no Hoard One, recomendado para todos, ou aponta-o para [o teu próprio servidor](/guides/self-host-hoard).
2. Abre a **Biblioteca**. O Baldur's Gate 3 é detectado a partir da tua biblioteca Steam e do banco de dados comunitário de saves.
3. Joga. A primeira versão aparece no histórico pouco depois de o jogo gravar.

Cada backup junta uma versão com todos os saves lá dentro. Para voltar atrás, abre o histórico e [restaura uma versão anterior](/guides/restore-a-game-save); o que tens agora no PC é copiado antes, por isso experimentar uma antiga nunca é uma viagem sem volta.

### Pastas de saves grandes

O Hoard trata a pasta `Story` inteira como um só save, por isso o tamanho que conta é o da pasta. Mas cada save lá dentro é um ficheiro à parte, e um backup só envia os ficheiros novos ou alterados: os saves já guardados não voltam a ser enviados nem guardados, por isso dez versões da pasta ocupam pouco mais do que uma, não dez vezes mais.

No plano gratuito do Hoard One, um save pode ter até 1 GB, e podes subir para 1,5 GB na aplicação, em **Conta**, **Tamanho por save**. O [Pro](/pricing) leva-o a 10 GB por save e 100 GB no total. No teu próprio servidor o limite é teu: `max_snapshot_size_mb` na configuração, 4 GB no ficheiro de exemplo. Se a pasta passar do limite, o Hoard avisa-te e espera até a pasta mudar; no teu PC não se mexe em nada.

<!-- faq -->

## Perguntas frequentes

### Onde ficam os saves de Baldur's Gate 3 no Steam Deck?

Com a versão nativa, a predefinida desde setembro de 2025: `~/.local/share/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`. Se forçaste o Proton nas propriedades do jogo, estão dentro do prefixo dele: `~/.local/share/Steam/steamapps/compatdata/1086940/pfx/drive_c/users/steamuser/AppData/Local/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`.

### Posso levar um save com mods para outro PC?

Sim, desde que o outro PC tenha os mesmos mods instalados e ativos pela mesma ordem. Copia o `modsettings.lsx` junto com o save e instala os mesmos arquivos de mods.

### Posso fazer backup de um save do modo Honra?

O save é uma pasta normal, por isso sim, qualquer ferramenta de backup o pode copiar. Se restaurá-lo combina com o espírito do modo, decides tu.

### Porque é que o meu save de Baldur's Gate 3 não está a ser copiado?

Quase sempre porque a pasta `Story` passou do limite por save, 1 GB no plano gratuito do Hoard One. Apaga os saves de que já não precisas no ecrã de carregamento do jogo, ou sobe o limite para 1,5 GB em **Conta**, **Tamanho por save**.

### Porque é que o meu save diz que faltam mods?

Foi feito com mods que agora não estão ativos. Volta a ativar os mesmos mods, pela mesma ordem, e carrega normalmente.
