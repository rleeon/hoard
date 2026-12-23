---
title: "Alternativa ao OpenCloudSaves: substituto open source ativo"
description: "O OpenCloudSaves está arquivado desde janeiro de 2025. O Hoard é um substituto mantido e open source que sincroniza sozinho e guarda todas as versões."
order: 28
updated: 2026-12-23
---

O OpenCloudSaves foi arquivado em 20 de janeiro de 2025. O código e a última versão continuam lá, mas o projeto já não aceita alterações, por isso nada o vai corrigir para jogos novos, launchers novos ou atualizações do sistema. Se sincronizava os seus saves através de uma nuvem, o [Hoard](/download) é um substituto gratuito e open source, mantido ativamente, que encontra os seus saves sozinho e os sincroniza sempre que o jogo escreve um.

## O que o OpenCloudSaves fazia bem

- **Sua própria nuvem.** Os saves iam para o OneDrive, Google Drive, Dropbox ou Nextcloud que você já tinha, através do Rclone, com uma interface de verdade em vez de arquivos de configuração.
- **Cauteloso por padrão.** Fazia uma simulação antes de cada sincronização, por isso via o que ia mudar antes de mudar.
- **Filtros e jogos próprios.** Você podia sincronizar só certos arquivos, deixar de fora as configurações gráficas e definir jogos você mesmo, até entre lojas.
- **Todos os ambientes de trabalho.** Windows, macOS e Linux, incluindo o Steam Deck.

## O que um substituto precisa

- **Alguém que o mantenha.** As localizações dos saves mudam e os launchers também; uma ferramenta de sincronização que ninguém atualiza acaba sincronizando a pasta errada.
- **Um histórico, não só a última cópia.** Uma nuvem sincroniza arquivos, por isso um save corrompido chega a todas as máquinas tão fielmente como um bom.
- **Nada de arquivos escritos pela metade.** Uma sincronização genérica pode pegar um save enquanto o jogo ainda o escreve; o [guia do OneDrive](/guides/onedrive-game-saves) mostra o que isso quebra.

## O Hoard como substituto

| | OpenCloudSaves | Hoard |
|---|---|---|
| Mantido | Arquivado desde janeiro de 2025 | Sim, open source (AGPL-3.0) |
| Encontrar saves | Configurações de saves, mais pastas que você adiciona | Automático: banco de dados comunitário, Steam, Epic, GOG, prefixos do Proton e do Wine, 21 emuladores |
| Quando sincroniza | Quando roda uma sincronização, depois de uma simulação | Como quiser: sempre que o jogo salva, ao fechar, de tempos em tempos ou à mão |
| Onde vivem os saves | A sua nuvem | Hoard One, ou seu próprio servidor em disco local ou qualquer armazenamento compatível com S3 |
| Histórico | O que a nuvem guardar | Todas as versões, desduplicadas |
| Dez versões de um save de 2 GB | Cerca de 20 GB de cota da nuvem | Cerca de 2 GB, porque as versões compartilham o que não mudou |
| Plataformas | Windows, macOS, Linux | Windows, Linux, macOS e SteamOS |

Prefere que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando você pedir? [Escolha quando o Hoard faz backup](/guides/back-up-game-saves#escolha-quando-o-hoard-faz-backup).

A única coisa que o Hoard não faz é escrever no seu Google Drive ou OneDrive. Sincroniza através de um servidor, e é isso que lhe dá o histórico e deixa a outra máquina estar desligada. Se o que você queria era armazenamento que você controla, mais do que essa nuvem em concreto, um Hoard self-hosted escreve em um NAS, em um disco local ou em qualquer bucket compatível com S3, como o Backblaze B2. Se tem que ser essa nuvem, o Ludusavi com um remoto Rclone é a opção mantida mais próxima.

## Como mudar

1. Antes de mexer em alguma coisa, copie as suas pastas de saves para um lugar seguro.
2. Deixe de sincronizar essas pastas no OpenCloudSaves, para que duas ferramentas nunca escrevam no mesmo save.
3. Instale o Hoard e entre no Hoard One, recomendado para todos, ou aponte-o para o [seu próprio servidor](/guides/self-host-hoard).
4. Abra a **Biblioteca**. O Hoard encontra os seus jogos; adicione à mão qualquer pasta própria. A primeira versão aparece no histórico assim que o jogo salva.
5. Instale o Hoard nas suas outras máquinas com a mesma conta.

## Hoard One, ou seu próprio servidor

O Hoard é gratuito das duas maneiras, e o app é o mesmo em ambas:

- **Hoard One**, recomendado para todos. Nada para configurar nem para manter rodando: um servidor gerenciado na UE, gratuito com 2 GB e três dispositivos, sem cartão. O [Pro](/pricing) só acrescenta espaço, 100 GB e dispositivos ilimitados, para quando os seus saves já não couberem.
- **Seu próprio servidor.** Roda o `hoard-server` em um PC, em um NAS ou em um Raspberry Pi e todas as suas máquinas sincronizam através dele. Sem conta conosco, sem telemetria para nós e sem cota nossa: nada passa pelos nossos servidores, porque não há nada nosso no caminho. Veja [como hospedar o Hoard você mesmo](/guides/self-host-hoard).

O mesmo programa, a mesma detecção, o mesmo histórico. O Hoard One guarda todas as versões para sempre; no seu próprio servidor você decide quanto histórico guardar.

## Vale lembrar: essas ferramentas mudam rápido

Ferramentas de sincronização de saves evoluem depressa, então recursos, emuladores compatíveis ou limites nesta página podem ficar desatualizados entre versões. Confira as [últimas versões do Hoard](https://github.com/rleeon/hoard/releases) para ver o que mudou. O jeito mais confiável de saber se o Hoard serve para o seu setup é [testar por conta própria](/download): o app, a CLI e o servidor são gratuitos e open source (AGPL-3.0), o Hoard One Free não pede cartão e o self-hosting não tem cotas.

<!-- faq -->

## Perguntas frequentes

### O OpenCloudSaves ainda é seguro de usar?

A última versão continua disponível, mas o projeto está arquivado: não há correções para jogos novos nem para mudanças do sistema. Além disso saiu como beta, e o autor pedia que você fizesse backup dos saves antes de o usar. Se você continuar com ele, guarde uma cópia à mão.

### O Hoard pode guardar os saves no Google Drive ou no OneDrive?

Não. O Hoard sincroniza através de um servidor: o Hoard One, ou o seu em disco local ou armazenamento compatível com S3. A sua pasta `Documentos` pode continuar no OneDrive; o Hoard pergunta ao Windows onde ela está de fato e encontra lá os saves.

### O Hoard é gratuito?

Sim. O app, a linha de comando e o servidor são gratuitos e de código aberto (AGPL-3.0), e rodar seu próprio servidor não custa mais do que a máquina. O Hoard One, o servidor gerenciado que recomendamos a todos, também é gratuito com 2 GB e três dispositivos; o Pro acrescenta espaço por 1,99 € por mês.

### O self-hosting envia alguma coisa ao Hoard?

Não. Nseu próprio servidor não há conta conosco nem telemetria para nós: os seus saves, os seus usuários e os seus logs ficam na sua máquina e nunca passam pelos nossos.
