---
title: "Onde ficam os saves de Palworld (PC e Steam Deck)"
description: "Onde o Palworld guarda os mundos no PC e no Steam Deck, o que é cada arquivo, como funcionam os mundos em co-op e como fazer backup e sincronizar os saves."
order: 24
updated: 2026-12-23
---

No PC (Steam), o Palworld guarda os saves em `%LOCALAPPDATA%\Pal\Saved\SaveGames\<o seu ID do Steam>`, com uma pasta por mundo lá dentro. É o caminho que a Pocketpair indica no seu FAQ oficial. Abaixo tem o caminho no Steam Deck, o que faz cada arquivo, o que muda no co-op e como manter os seus mundos com backup e sincronizados entre o PC e o Steam Deck.

## Onde o Palworld guarda os saves

- **Windows, versão Steam:** `%LOCALAPPDATA%\Pal\Saved\SaveGames\<o seu ID do Steam>\<ID do mundo>`
- **Steam Deck e Linux** (Proton): `~/.local/share/Steam/steamapps/compatdata/1623730/pfx/drive_c/users/steamuser/AppData/Local/Pal/Saved/SaveGames/`

A pasta do ID do Steam é um número longo ligado à sua conta Steam. Lá dentro, cada mundo que você criou tem a sua pasta com um nome hexadecimal longo. No Steam Deck o jogo roda com o Proton, por isso os saves estão dentro do prefixo do Proton que o Steam mantém para ele; `1623730` é o ID do jogo no Steam.

A versão do app Xbox / Game Pass guarda os saves em outro lugar, empacotado, e não são os mesmos arquivos que você copiaria entre instalações do Steam.

## O que há na pasta de um mundo

- **`Level.sav`** é o mundo em si: a sua base, o mapa, os Pals lá colocados.
- **`LevelMeta.sav`** guarda o nome e o resumo do mundo para o menu.
- **`Players\`** guarda um `.sav` por cada jogador que esteve nesse mundo.
- **`LocalData.sav`** e **`WorldOption.sav`** guardam dados locais e as configurações do mundo.
- **`backup\`** são os backups automáticos do mundo feitos pelo próprio jogo.

As configurações estão em outro lugar: `Pal\Saved\Config\Windows\GameUserSettings.ini` guarda gráficos e controles, e `Pal\Saved\Logs` os logs. Nenhum faz parte do seu progresso.

Ao fazer o backup, copie **a pasta do mundo inteira**, não só o `Level.sav`. O mundo e os arquivos de jogador andam juntos, e restaurar um sem o outro é como os personagens acabam dessincronizados do mundo em que estão.

## Co-op e servidores dedicados

No co-op, **o mundo vive no PC do anfitrião**. O seu personagem nesse mundo é um arquivo na pasta `Players` do anfitrião, não na sua máquina. Se o anfitrião perder o save, o progresso de todos nesse mundo vai com ele. Em um servidor dedicado, o mundo vive no servidor.

Por isso, em um mundo compartilhado, é a pasta do anfitrião que precisa de backup.

## O Palworld tem saves na nuvem?

A versão Steam usa o Steam Cloud, que mantém em dia o último estado dos seus mundos entre máquinas com a mesma conta. Não guarda versões anteriores, e a pasta `backup\` do jogo está no mesmo disco que o save, por isso um disco morto leva os dois.

## Fazer backup à mão

1. Feche o jogo por completo.
2. Copie a sua pasta do ID do Steam de `SaveGames` (contém todos os seus mundos) para um lugar seguro.
3. Para restaurar, feche o jogo e volte a copiá-la para o mesmo lugar.

## Backup e sincronização automáticos com o Hoard

O [Hoard](/download) faz backup dos seus mundos sempre que o jogo salva e outra vez quando você sai, e guarda todas as versões fora da máquina, por isso um mundo corrompido ou um disco perdido não são o fim de uma base em que você trabalha há semanas. Também sincroniza os mundos entre os seus PCs e um Steam Deck. Prefere que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando você pedir? [Escolha quando o Hoard faz backup](/guides/back-up-game-saves#escolha-quando-o-hoard-faz-backup).

1. Instale o Hoard e entre na sua conta, ou aponte-o para [seu próprio servidor](/guides/self-host-hoard).
2. Abra a **Biblioteca**. O Palworld é detectado a partir da sua biblioteca Steam e do banco de dados comunitário de saves.
3. Jogue. A primeira versão aparece no histórico pouco depois de o jogo salvar.

Se você é anfitrião no co-op, esta é a máquina que importa: faça backup do anfitrião e o mundo compartilhado fica coberto. Para voltar um mundo, [restaure uma versão anterior](/guides/restore-a-game-save).

<!-- faq -->

## Perguntas frequentes

### Onde ficam os saves de Palworld no Steam Deck?

Dentro do prefixo do Proton: `~/.local/share/Steam/steamapps/compatdata/1623730/pfx/drive_c/users/steamuser/AppData/Local/Pal/Saved/SaveGames/`, na pasta com o seu ID do Steam.

### Onde fica guardado o meu personagem no mundo de um amigo?

No PC do anfitrião, na pasta `Players` desse mundo. O seu PC não guarda cópia dos mundos hospedados por outra pessoa.

### Que arquivo é o meu mundo?

O `Level.sav`, mas faz backup da pasta do mundo inteira: os arquivos de jogador e o mundo andam juntos.

### O Palworld faz backup do meu mundo sozinho?

Guarda backups automáticos na pasta `backup` do mundo. Estão no mesmo disco que o save, por isso protegem você de um save mau, não de perder o disco.
