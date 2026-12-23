---
title: "Alternativa ao GameSave Manager: sync automático e Linux"
description: "Procurando uma alternativa ao GameSave Manager? O Hoard faz backup de cada save sozinho, sincroniza-o entre PCs e um Steam Deck, e roda no Linux e macOS."
order: 27
updated: 2026-12-23
---

Há três programas diferentes chamados Game Save Manager, e os três fazem backup de saves em um só PC com Windows. Se você quer backups que aconteçam sozinhos e acompanhem você para os seus outros PCs, um Steam Deck ou o Linux, o [Hoard](/download) é gratuito, open source e feito precisamente para isso.

## Qual Game Save Manager você tem

- **GameSave Manager**, o veterano de código fechado para Windows. Tem seu próprio banco de dados de jogos, faz backup para um único arquivo quando você pede ou de forma agendada, e o seu **Sync & Link** move uma pasta de saves para o Dropbox, OneDrive ou Google Drive e deixa um atalho no lugar.
- **Game Save Manager (GSM)**, de dyang886, GPL-3.0, Windows. Encontra os jogos instalados com o banco de dados da PCGamingWiki, guarda para cada jogo uma série de backups locais em rotação e leva o histórico para um PC novo em um arquivo `.gsmr`.
- **game-save-manager**, de mcthesw, AGPL-3.0, Windows, popular em comunidades chinesas. Faz backup agendado das pastas que você adiciona, com WebDAV para uma cópia fora da máquina.

## O que fazem bem

- **Simples e locais.** Você escolhe os jogos, clica em backup e tem um arquivo. Sem conta e sem nada para configurar.
- **Boa detecção no Windows.** Bancos de dados grandes encontram a maioria dos jogos instalados sem precisar procurar caminhos.
- **Uma mudança limpa para um PC novo.** Um só arquivo exportado leva tudo.

Se você só joga em um PC com Windows e não se importa de clicar em um botão, qualquer um deles serve.

## Onde o Hoard vai mais longe

| | Ferramentas Game Save Manager | Hoard |
|---|---|---|
| Quando faz backup | Quando você clica no botão, ou de forma agendada | Como quiser: sempre que o jogo salva, ao fechar, de tempos em tempos ou à mão |
| Sincronização entre PCs | Exportar e importar, ou uma pasta na nuvem com o Sync & Link | Automática: o save mais recente espera você na máquina seguinte |
| O outro PC pode estar desligado | Só através de uma pasta na nuvem | Sim, o save espera no servidor |
| Histórico | Backups locais, ou o que a nuvem guardar | Todas as versões, desduplicadas, em todas as suas máquinas |
| Saves escritos pela metade | Um cliente de nuvem pode sincronizar uma pasta ligada enquanto o jogo escreve | Nunca envia um arquivo escrito pela metade nem troca o save de um jogo aberto |
| Plataformas | Windows | Windows, Linux, macOS e SteamOS |
| Licença | Código fechado, GPL-3.0 ou AGPL-3.0 | AGPL-3.0, gratuito |

Prefere que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando você pedir? [Escolha quando o Hoard faz backup](/guides/back-up-game-saves#escolha-quando-o-hoard-faz-backup).

A linha do Linux é a que as pessoas procuram. Nenhuma das ferramentas Game Save Manager roda no Linux nem em um Steam Deck. O Hoard roda, de forma nativa: o mesmo app nos quatro sistemas, com os prefixos do Proton e do Wine detectados, por isso o save de um jogo no seu PC com Windows e o do mesmo jogo no Deck viram duas versões de um mesmo histórico.

## Como mudar

1. Instale o [Hoard](/download) e entre no Hoard One, recomendado para todos, ou aponte-o para o [seu próprio servidor](/guides/self-host-hoard).
2. Se você usava o **Sync & Link**, coloque primeiro a pasta de saves de volta no lugar original, para que um cliente de nuvem e o Hoard não sincronizem os mesmos arquivos.
3. Abra a **Biblioteca**. O Hoard encontra os seus jogos com o banco de dados comunitário de saves e os seus launchers; adicione à mão qualquer pasta que ele não encontre.
4. Jogue. A primeira versão aparece no histórico assim que o jogo salva. Instale o Hoard nas suas outras máquinas com a mesma conta e a [sincronização entre PCs](/guides/sync-game-saves-across-pcs) acontece sozinha.

Os seus arquivos antigos do Game Save Manager podem ficar onde estão, como cópia guardada.

## Hoard One, ou seu próprio servidor

O Hoard é gratuito das duas maneiras, e o app é o mesmo em ambas:

- **Hoard One**, recomendado para todos. Nada para configurar nem para manter rodando: um servidor gerenciado na UE, gratuito com 2 GB e três dispositivos, sem cartão. O [Pro](/pricing) só acrescenta espaço, 100 GB e dispositivos ilimitados, para quando os seus saves já não couberem.
- **Seu próprio servidor.** Roda o `hoard-server` em um PC, em um NAS ou em um Raspberry Pi e todas as suas máquinas sincronizam através dele. Sem conta conosco, sem telemetria para nós e sem cota nossa: nada passa pelos nossos servidores, porque não há nada nosso no caminho. Veja [como hospedar o Hoard você mesmo](/guides/self-host-hoard).

O mesmo programa, a mesma detecção, o mesmo histórico. O Hoard One guarda todas as versões para sempre; no seu próprio servidor você decide quanto histórico guardar.

## Vale lembrar: essas ferramentas mudam rápido

Ferramentas de sincronização de saves evoluem depressa, então recursos, emuladores compatíveis ou limites nesta página podem ficar desatualizados entre versões. Confira as [últimas versões do Hoard](https://github.com/rleeon/hoard/releases) para ver o que mudou. O jeito mais confiável de saber se o Hoard serve para o seu setup é [testar por conta própria](/download): o app, a CLI e o servidor são gratuitos e open source (AGPL-3.0), o Hoard One Free não pede cartão e o self-hosting não tem cotas.

<!-- faq -->

## Perguntas frequentes

### Há um GameSave Manager para Linux?

Não: o GameSave Manager só existe para Windows, tal como os dois Game Save Manager open source. O Hoard roda de forma nativa no Linux e no SteamOS, encontra os saves dentro dos prefixos do Proton e do Wine, e os sincroniza com os seus PCs com Windows.

### Ludusavi ou Game Save Manager?

São ambos ferramentas de backup local manual (o Ludusavi é multiplataforma e open source; os Game Save Manager só rodam no Windows), então nenhum oferece backups automáticos fora da máquina nem sincronização sem configurações à parte. O **Hoard** supera ambos de fábrica: backup automático sempre que o jogo salva, histórico desduplicado verificado com SHA-256 em Windows, Linux, macOS e Steam Deck, mais nuvem UE grátis opcional (**Hoard One**, 2 GB, sem cartão) ou self-hosting sem limites. Leia a [comparação completa Hoard vs Ludusavi](/guides/ludusavi-alternative).

### Posso manter os meus backups antigos?

Sim. O Hoard não mexe neles. Guarde os arquivos como cópia guardada; a partir do primeiro save, o histórico do Hoard assume.

### O Hoard é gratuito?

Sim. O app, a linha de comando e o servidor são gratuitos e de código aberto (AGPL-3.0), e rodar seu próprio servidor não custa mais do que a máquina. O Hoard One, o servidor gerenciado que recomendamos a todos, também é gratuito com 2 GB e três dispositivos; o Pro acrescenta espaço por 1,99 € por mês.

### O self-hosting envia alguma coisa ao Hoard?

Não. Nseu próprio servidor não há conta conosco nem telemetria para nós: os seus saves, os seus usuários e os seus logs ficam na sua máquina e nunca passam pelos nossos.
