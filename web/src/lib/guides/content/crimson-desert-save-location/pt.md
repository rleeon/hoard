---
title: "Onde ficam os saves de Crimson Desert (PC e Steam Deck)"
description: "Onde o Crimson Desert guarda os saves no Windows, Steam Deck e Mac, que pasta os contém realmente e como fazer backup e sincronizá-los entre PCs."
order: 21
updated: 2026-12-23
---

No Windows, o Crimson Desert guarda os saves em `%LOCALAPPDATA%\Pearl Abyss\CD\save`. É a pasta que a Pearl Abyss indica no seu próprio FAQ. Abaixo tem os caminhos no Steam Deck e no Mac, o que há lá dentro e como a manter com backup e sincronizada entre o PC e o Steam Deck.

## Onde o Crimson Desert guarda os saves

- **Windows:** `%LOCALAPPDATA%\Pearl Abyss\CD\save` (ou seja, `C:\Users\<seu usuário>\AppData\Local\Pearl Abyss\CD\save`)
- **Steam Deck e Linux** (Proton): `~/.local/share/Steam/steamapps/compatdata/3321460/pfx/drive_c/users/steamuser/AppData/Local/Pearl Abyss/CD/save`
- **Mac, versão Steam:** `~/Library/Application Support/Pearl Abyss/CD/save`
- **Mac, versão App Store:** `~/Library/Containers/com.pearlabyss.CrimsonDesert/Data/Library/Application Support/Pearl Abyss/CD/save`

Não há versão nativa para Linux, por isso no Steam Deck o jogo roda com o Proton e os saves estão dentro do prefixo do Proton que o Steam mantém para ele; `3321460` é o ID do jogo no Steam. Se estiver no cartão microSD, a pasta `compatdata` está no cartão.

`AppData` é uma pasta oculta no Windows. O mais rápido é colar `%LOCALAPPDATA%\Pearl Abyss\CD\save` na barra de endereço do Explorador de Arquivos.

## O que há na pasta

Dentro de `save` há duas subpastas. Segundo a Pearl Abyss, **a que tem um nome numérico guarda os saves que você cria no jogo**. Ao fazer o backup, copie a pasta `save` inteira em vez de escolher arquivos: ocupa pouco e não deixa de fora nada de que o jogo precise.

As versões Steam e App Store no Mac usam caminhos diferentes. Se você mudar de uma para a outra, copie os saves à mão uma vez.

## O Crimson Desert tem saves na nuvem?

Sim, a versão Steam tem Steam Cloud, que mantém em dia os últimos saves entre máquinas com a mesma conta Steam.

O que não faz:

- **Guardar versões anteriores.** O Steam Cloud guarda o estado atual. Se um save se corromper, é o corrompido que se sincroniza.
- **Cobrir outras lojas.** Uma cópia da App Store do Mac e uma do Steam não compartilham nuvem.

## Fazer backup à mão

1. Feche o jogo por completo.
2. Copie a pasta `save` inteira do caminho acima para um lugar seguro: outro disco, um pen drive, uma pasta na nuvem.
3. Para restaurar, feche o jogo e volte a copiá-la, substituindo o que lá estiver.

Serve como cópia pontual antes de uma grande atualização ou de uma reinstalação. Como rotina depende de você se lembrar, e só tem a cópia da última vez.

## Backup e sincronização automáticos com o Hoard

O [Hoard](/download) faz backup da pasta de saves sempre que o jogo salva e outra vez quando você sai, e guarda todas as versões, por isso você pode voltar atrás depois de um save estragado ou de uma escolha de que você se arrepende. Também mantém a pasta sincronizada entre os seus PCs e um Steam Deck. Prefere que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando você pedir? [Escolha quando o Hoard faz backup](/guides/back-up-game-saves#escolha-quando-o-hoard-faz-backup).

1. Instale o Hoard e entre na sua conta, ou aponte-o para [seu próprio servidor](/guides/self-host-hoard).
2. Abra a **Biblioteca**. O Crimson Desert é detectado a partir da sua biblioteca Steam e do banco de dados comunitário de saves, no caminho acima.
3. Jogue. A primeira versão aparece no histórico pouco depois de o jogo salvar.

A partir daí cada gravação junta uma versão, e a mais recente está na máquina em que você se sentar a seguir. Se um save se estragar, [restaurar um anterior](/guides/restore-a-game-save) são dois cliques.

<!-- faq -->

## Perguntas frequentes

### Onde ficam os saves de Crimson Desert no Steam Deck?

Dentro do prefixo do Proton do jogo: `~/.local/share/Steam/steamapps/compatdata/3321460/pfx/drive_c/users/steamuser/AppData/Local/Pearl Abyss/CD/save`. Se o jogo estiver no cartão microSD, a pasta `compatdata` está no cartão.

### Que subpasta tem os meus saves?

A do nome numérico, dentro de `save`. Mesmo assim, faça backup da pasta `save` inteira para não deixar nada de fora.

### Não encontro a pasta AppData. Onde está?

Está oculta por padrão. Cole `%LOCALAPPDATA%\Pearl Abyss\CD\save` na barra de endereço do Explorador de Arquivos e pressione Enter, ou ative os itens ocultos no menu Ver.

### Posso jogar no PC e no Steam Deck com o mesmo save?

Sim. O Steam Cloud faz isso com o último save na mesma conta Steam. O Hoard também, e guarda uma versão sempre que o jogo salva, por isso você pode voltar atrás se algo se estragar.
