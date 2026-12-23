---
title: "Onde ficam os saves de Elden Ring (PC e Steam Deck)"
description: "Onde o Elden Ring guarda o ER0000.sl2 no PC e no Steam Deck, o que contém, Seamless Co-op e Nightreign, e como fazer backup de todos os personagens."
order: 26
updated: 2026-12-23
---

No PC, o Elden Ring guarda os saves em `%APPDATA%\EldenRing\<o seu ID do Steam>`, em um único arquivo, `ER0000.sl2`, que contém todos os personagens que você criou, até dez. Abaixo tem o caminho no Steam Deck, o que mais há na pasta, onde o Seamless Co-op e o Nightreign guardam os saves, e como manter tudo com backup e sincronizado entre o PC e o Steam Deck.

## Onde o Elden Ring guarda os saves

- **Windows (Steam):** `%APPDATA%\EldenRing\<o seu ID do Steam>\ER0000.sl2`
- **Steam Deck e Linux** (Proton): `~/.local/share/Steam/steamapps/compatdata/1245620/pfx/drive_c/users/steamuser/AppData/Roaming/EldenRing/<o seu ID do Steam>/`

`%APPDATA%` é `C:\Users\<seu usuário>\AppData\Roaming`: cole `%APPDATA%\EldenRing` na barra de endereço do Explorador de Arquivos para ir diretamente. A pasta do ID do Steam é um número longo ligado à sua conta Steam. No Steam Deck o jogo roda com o Proton, por isso o save está dentro do prefixo do Proton que o Steam mantém para ele; `1245620` é o ID do jogo no Steam.

## O que há na pasta de saves

- **`ER0000.sl2`** é o seu progresso: todos os personagens, o equipamento e onde estão no mundo, Shadow of the Erdtree incluído.
- **`ER0000.sl2.bak`** é um backup que o jogo guarda ao lado.
- **`ER0000.co2`**, se você o vir, é do mod Seamless Co-op (mais abaixo).

As configurações gráficas não estão nesta pasta: ficam um nível acima, em `%APPDATA%\EldenRing\GraphicsConfig.xml`.

Da forma como o arquivo funciona resultam duas coisas:

- **Os personagens não se copiam nem se restauram uma a uma.** Restaurar um `ER0000.sl2` antigo leva todos os personagens de volta a esse momento, não só a que você queria corrigir.
- **O save está ligado à sua conta Steam.** O seu ID do Steam está escrito dentro do arquivo, e o jogo não carrega um save criado em outra conta. Passar seu próprio save entre os seus PCs e um Steam Deck funciona sem problemas.

## Seamless Co-op e Nightreign

### Seamless Co-op

O mod Seamless Co-op não mexe no `ER0000.sl2`: guarda o seu próprio save, `ER0000.co2`, na mesma pasta, por isso os seus personagens com e sem mod são arquivos diferentes. A comunidade do mod desaconselha copiar um `.co2` por cima do save normal para jogar online.

### Elden Ring Nightreign

O Nightreign é outro jogo, com a sua própria pasta: `%APPDATA%\Nightreign\<o seu ID do Steam>\NR0000.sl2` no Windows, e o mesmo caminho dentro do seu próprio prefixo do Proton no Steam Deck (`compatdata/2622380`). Nunca toca nos seus personagens de Elden Ring.

## O Elden Ring tem saves na nuvem?

Sim, através do Steam Cloud, que mantém o `ER0000.sl2` em dia entre as máquinas da mesma conta. Só guarda o último estado, sem versões anteriores para onde voltar, e o `.bak` do jogo fica no mesmo disco que o save: um disco morto leva os dois.

## Fazer backup à mão

1. Feche o jogo por completo.
2. Copie a sua pasta do ID do Steam de `%APPDATA%\EldenRing` para um lugar seguro. Contém o `ER0000.sl2`, o seu `.bak` e o save do Seamless Co-op, se você o tiver.
3. Para restaurar, feche o jogo e volte a copiar a pasta para o mesmo lugar.

## Backup e sincronização automáticos com o Hoard

O [Hoard](/download) é gratuito e de código aberto. Faz backup dos seus saves de Elden Ring sempre que o jogo salva um e outra vez quando você sai, guarda um histórico para onde você pode voltar e sincroniza a pasta entre os seus PCs e um Steam Deck. Só viajam os arquivos que mudaram, comprimidos, e cada arquivo é verificado com o seu hash SHA-256 quando regressa. Prefere que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando você pedir? [Escolha quando o Hoard faz backup](/guides/back-up-game-saves#escolha-quando-o-hoard-faz-backup).

1. Instale o Hoard e entre no Hoard One, recomendado para todos, ou aponte-o para [seu próprio servidor](/guides/self-host-hoard).
2. Abra a **Biblioteca**. O Elden Ring é detectado a partir da sua biblioteca Steam e do banco de dados comunitário de saves.
3. Jogue. A primeira versão aparece no histórico pouco depois de o jogo salvar.

O Hoard leva a pasta do ID do Steam inteira, por isso um save do Seamless Co-op também vai em cada versão. Cada versão são todos os seus personagens nesse momento: para voltar atrás, [restaure uma versão anterior](/guides/restore-a-game-save), e as versões mais recentes ficam no histórico se você mudar de ideia.

## Hoard One, ou seu próprio servidor

O Hoard é gratuito das duas maneiras, e o app é o mesmo em ambas:

- **Hoard One**, recomendado para todos. Nada para configurar nem para manter rodando: um servidor gerenciado na UE, gratuito com 2 GB e três dispositivos, sem cartão. O [Pro](/pricing) só acrescenta espaço, 100 GB e dispositivos ilimitados, para quando os seus saves já não couberem.
- **Seu próprio servidor.** Roda o `hoard-server` em um PC, em um NAS ou em um Raspberry Pi e todas as suas máquinas sincronizam através dele. Sem conta conosco, sem telemetria para nós e sem cota nossa: nada passa pelos nossos servidores, porque não há nada nosso no caminho. Veja [como hospedar o Hoard você mesmo](/guides/self-host-hoard).

O mesmo programa, a mesma detecção, o mesmo histórico. O Hoard One guarda todas as versões para sempre; no seu próprio servidor você decide quanto histórico guardar.

<!-- faq -->

## Perguntas frequentes

### Posso usar o meu save de Elden Ring em outra conta Steam?

Tal como está, não. O seu ID do Steam está escrito dentro do `ER0000.sl2`, e o jogo não carrega um save criado em outra conta. Seu próprio save, na sua própria conta, passa sem problemas entre os seus PCs e um Steam Deck.

### Restaurar um save antigo faz voltar todos os meus personagens?

Sim. Todos os personagens compartilham o `ER0000.sl2`, por isso qualquer restauração os leva todos de volta a esse momento. Com o Hoard as versões mais recentes ficam no histórico, por isso voltar atrás nunca é uma viagem só de ida.

### O Hoard faz backup dos saves do Seamless Co-op?

Sim. O mod guarda o `ER0000.co2` na mesma pasta do ID do Steam que o save normal, e o Hoard faz backup da pasta inteira: os dois vão em cada versão.

### O Hoard é gratuito?

Sim. O app, a linha de comando e o servidor são gratuitos e de código aberto (AGPL-3.0), e rodar seu próprio servidor não custa mais do que a máquina. O Hoard One, o servidor gerenciado que recomendamos a todos, também é gratuito com 2 GB e três dispositivos; o Pro acrescenta espaço por 1,99 € por mês.

### O self-hosting envia alguma coisa ao Hoard?

Não. Nseu próprio servidor não há conta conosco nem telemetria para nós: os seus saves, os seus usuários e os seus logs ficam na sua máquina e nunca passam pelos nossos.
