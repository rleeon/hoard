---
title: "Onde ficam os saves de Baldur's Gate 3 (PC e Steam Deck)"
description: "Onde o Baldur's Gate 3 guarda os saves no Windows, Steam Deck e Mac, o que é save e o que são mods ou configurações, o modo Honra, backup e sincronização."
order: 23
updated: 2026-12-23
---

No Windows, o Baldur's Gate 3 guarda os saves em `%LOCALAPPDATA%\Larian Studios\Baldur's Gate 3\PlayerProfiles\Public\Savegames\Story`, uma pasta por save. É o caminho que a Larian indica no seu FAQ de suporte. Abaixo tem os caminhos no Steam Deck e no Mac, o que está ao lado dos saves, o modo Honra e como manter tudo com backup e sincronizado entre o PC e o Steam Deck.

## Onde o Baldur's Gate 3 guarda os saves

- **Windows:** `%LOCALAPPDATA%\Larian Studios\Baldur's Gate 3\PlayerProfiles\Public\Savegames\Story`
- **Steam Deck** (versão nativa, a padrão desde setembro de 2025): `~/.local/share/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`
- **Steam Deck com Proton, e outros PCs com Linux:** `~/.local/share/Steam/steamapps/compatdata/1086940/pfx/drive_c/users/steamuser/AppData/Local/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`
- **Mac:** `~/Documents/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`

Desde o Hotfix 34, em setembro de 2025, o Steam Deck roda uma versão nativa do jogo que guarda fora do Proton, na primeira pasta acima. A Larian só suporta essa versão no Steam Deck: os outros PCs com Linux continuam rodando a versão de Windows com o Proton, com os saves dentro do prefixo do Proton que o Steam mantém para ele; `1086940` é o ID do jogo no Steam. Os saves de antes da mudança ficam nesse prefixo. Com o Steam Cloud ligado, os mais recentes chegam sozinhos na pasta nova; sem ele, copie a pasta `Savegames` uma vez no modo de área de trabalho. Se o jogo estiver instalado no cartão microSD, a pasta `compatdata` desse prefixo está no cartão.

## O que é save e o que não é

Cada save é **uma pasta** dentro de `Story`, com um arquivo `.lsv` e uma miniatura. O que está à volta é outra coisa:

- **`Mods`** (dentro de `Baldur's Gate 3`) guarda os arquivos dos mods.
- **`modsettings.lsx`** (dentro de `PlayerProfiles\Public`) é a lista de mods ativos e a sua ordem de carregamento.
- **As configurações**, como gráficos e controles, são arquivos de configuração junto ao perfil, não fazem parte de um save.

A armadilha são os mods. Um save feito com mods espera os mesmos mods ativos ao carregar. Se você levar um save com mods para outro PC, leve também a lista de mods, ou o jogo avisa que faltam mods e o save pode não carregar como espera.

## Quanto ocupam os saves de Baldur's Gate 3

Um save sozinho ocupa pouco. O problema é que cada save que você guarda, manual, rápido ou automático, é mais uma pasta dentro de `Story`, e em uma campanha longa vão-se acumulando. É habitual a pasta `Story` passar de 1 GB, e algumas chegam a vários.

Para a aliviar, apague na tela de carregamento do jogo os saves que nunca mais vai usar, ou apague as pastas deles em `Story` com o jogo fechado. Guarde os mais recentes e aqueles a que você queira poder voltar antes de uma grande escolha.

## O modo Honra

O modo Honra tem um único save que o jogo sobrescreve enquanto você joga, e se o seu grupo cair, a partida em Honra acaba (pode continuar no modo Personalizado, sem a Honra). Fazer backup desse save é uma decisão sua: uma cópia antes de um combate difícil é, tecnicamente, uma forma de voltar atrás, e há quem a queira precisamente depois de um crash ou de um bug, enquanto outros o veem como trapacear no modo. Uma ferramenta de backup guarda as versões mesmo assim; se alguma vez restaurar uma, é entre você e os dados.

## O Baldur's Gate 3 tem saves na nuvem?

Sim. No Steam usa o Steam Cloud, que mantém em dia os últimos saves entre máquinas com a mesma conta. Só guarda o estado atual: se um save se corromper ou a atualização de um mod o estragar, é essa a versão que se sincroniza.

## Fazer backup à mão

1. Feche o jogo por completo.
2. Copie a pasta `PlayerProfiles` inteira do caminho acima (contém `Savegames` e `modsettings.lsx`).
3. Para restaurar, feche o jogo e volte a copiá-la.

## Backup e sincronização automáticos com o Hoard

O [Hoard](/download) faz backup da pasta de saves sempre que o jogo salva e outra vez quando você sai, e guarda todas as versões, por isso um save estragado pela atualização de um mod ou por um patch está a uma restauração de distância. Também mantém a pasta sincronizada entre os seus PCs e um Steam Deck. Prefere que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando você pedir? [Escolha quando o Hoard faz backup](/guides/back-up-game-saves#escolha-quando-o-hoard-faz-backup).

1. Instale o Hoard e entre no Hoard One, recomendado para todos, ou aponte-o para [seu próprio servidor](/guides/self-host-hoard).
2. Abra a **Biblioteca**. O Baldur's Gate 3 é detectado a partir da sua biblioteca Steam e do banco de dados comunitário de saves.
3. Jogue. A primeira versão aparece no histórico pouco depois de o jogo salvar.

Cada backup junta uma versão com todos os saves lá dentro. Para voltar atrás, abra o histórico e [restaure uma versão anterior](/guides/restore-a-game-save); o que você tem agora no PC é copiado antes, por isso experimentar uma antiga nunca é uma viagem sem volta.

### Pastas de saves grandes

O Hoard trata a pasta `Story` inteira como um só save, por isso o tamanho que conta é o da pasta. Mas cada save lá dentro é um arquivo à parte, e um backup só envia os arquivos novos ou alterados: os saves já guardados não voltam a ser enviados nem guardados, por isso dez versões da pasta ocupam pouco mais do que uma, não dez vezes mais.

No plano gratuito do Hoard One, um save pode ter até 1 GB, e pode subir para 1,5 GB no app, em **Conta**, **Tamanho por save**. O [Pro](/pricing) leva-o a 10 GB por save e 100 GB no total. Nseu próprio servidor o limite é seu: `max_snapshot_size_mb` na configuração, 4 GB no arquivo de exemplo. Se a pasta passar do limite, o Hoard avisa você e espera até a pasta mudar; no seu PC não se mexe em nada.

<!-- faq -->

## Perguntas frequentes

### Onde ficam os saves de Baldur's Gate 3 no Steam Deck?

Com a versão nativa, a padrão desde setembro de 2025: `~/.local/share/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`. Se você forçou o Proton nas propriedades do jogo, estão dentro do prefixo dele: `~/.local/share/Steam/steamapps/compatdata/1086940/pfx/drive_c/users/steamuser/AppData/Local/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`.

### Posso levar um save com mods para outro PC?

Sim, desde que o outro PC tenha os mesmos mods instalados e ativos pela mesma ordem. Copie o `modsettings.lsx` junto com o save e instale os mesmos arquivos de mods.

### Posso fazer backup de um save do modo Honra?

O save é uma pasta normal, por isso sim, qualquer ferramenta de backup o pode copiar. Se restaurá-lo combina com o espírito do modo, quem decide é você.

### Por que o meu save de Baldur's Gate 3 não está sendo copiado?

Quase sempre porque a pasta `Story` passou do limite por save, 1 GB no plano gratuito do Hoard One. Apague os saves de que você já não precisa na tela de carregamento do jogo, ou aumente o limite para 1,5 GB em **Conta**, **Tamanho por save**.

### Por que o meu save diz que faltam mods?

Foi feito com mods que agora não estão ativos. Volte a ativar os mesmos mods, pela mesma ordem, e carregue normalmente.
