---
title: "Como fazer backup dos teus saves automaticamente"
description: "Faz backup dos saves do PC automaticamente sempre que o jogo grava e sincroniza-os com os teus outros PCs e o Steam Deck, com histórico de versões."
order: 1
updated: 2026-12-23
---

Perder um save significa perder horas de progresso. O **Hoard** é uma ferramenta gratuita e open source (AGPL-3.0) que faz backup dos teus saves de PC automaticamente sempre que o jogo grava, verifica cada ficheiro com SHA-256, guarda um histórico completo de versões para voltares atrás num clique e sincroniza cada save entre os teus PCs e o Steam Deck.

## O que o Hoard guarda (e porque o automático bate o manual)

As ferramentas de backup local manual só te salvam se te lembrares de as correr antes de um crash ou de um mod avariado, e uma cópia no mesmo disco desaparece se esse disco falhar. O Hoard resolve os dois problemas automaticamente, mesmo num único PC: o seu serviço em segundo plano deteta as pastas de saves dos teus jogos e versiona cada gravação fora da máquina, seja no **Hoard One** (a nossa nuvem gerida opcional na UE, recomendada para todos e **grátis para sempre** com 2 GB, 3 dispositivos e histórico completo sem cartão) ou no teu próprio servidor self-hosted sem quotas.

Embora 2 GB possam parecer pouco à primeira vista, a maioria dos saves ocupa entre kilobytes e poucos megabytes, e o Hoard desduplica cada versão por hash de conteúdo (os ficheiros que não mudam são guardados uma única vez em todo o histórico, reduzindo o espaço **entre 10x e 100x** face a cópias completas, enquanto a compressão zstd torna as transferências rápidas e aligeira o armazenamento self-hosted). Quase todos os jogadores usam os 2 GB gratuitos sem nunca tocar no limite.

Para encontrar onde cada jogo guarda os saves, o Hoard lê o manifesto comunitário da PCGamingWiki (mais de 20 000 jogos) e junta 10 sinais de deteção: launchers da Steam, Epic, GOG e Xbox, prefixos do Proton e do Wine, processos em execução, varrimento do disco, registo do Windows e 21 predefinições de emuladores.

## Configurar backups automáticos

1. **Descarrega e instala o Hoard** para Windows, macOS ou Linux a partir da página de download.
2. Inicia sessão, ou aponta a app para o teu servidor self-hosted.
3. Abre a **Biblioteca**. O Hoard procura jogos instalados e lista os saves que encontra.
4. Adiciona os jogos que queres proteger. O Hoard localiza cada pasta de save automaticamente; podes adicionar um caminho à mão se um jogo não for detectado.
5. Deixa o **modo automático** ligado. O Hoard vigia as pastas de save e faz backup sempre que o jogo grava.

A partir daí cada sessão é capturada sem que faças nada.

## Onde os jogos de PC guardam mesmo os saves

Não há um sítio único, e é exatamente por isso que uma ferramenta destas existe. Na prática, um save acaba num destes lugares:

- **Dentro da Steam**, em `userdata/<UserID>/<AppID>/remote/` — a pasta que a própria Steam Cloud sincroniza.
- **`Documentos\My Games\…`**, o mais parecido com uma convenção que o Windows tem.
- **`%APPDATA%`, `%LOCALAPPDATA%` ou `LocalLow`**, onde escrevem a maioria dos jogos Unity e Unreal.
- **`%USERPROFILE%\Saved Games`**, usada por um grupo menor mas teimoso de títulos.
- **A própria pasta de instalação do jogo**, onde ainda guardam surpreendentemente muitos títulos antigos.
- **No Linux**, `~/.local/share` ou `~/.config` para jogos nativos, e dentro do prefixo Proton — `steamapps/compatdata/<AppID>/pfx/drive_c/users/steamuser/…` — para os de Windows.
- **No macOS**, `~/Library/Application Support`.

De onde veio o jogo pouco importa: os títulos de GOG, Epic e itch caem no mesmo punhado de sítios, porque quem decide é o motor e o programador, não a loja.

Para alguns jogos populares há uma página com os caminhos exatos, o que há na pasta e as armadilhas a evitar: [Cyberpunk 2077](/guides/cyberpunk-2077-save-location), [Crimson Desert](/guides/crimson-desert-save-location), [Marvel's Spider-Man 2](/guides/spider-man-2-save-location), [Baldur's Gate 3](/guides/baldurs-gate-3-save-location) [Palworld](/guides/palworld-save-location), [Elden Ring](/guides/elden-ring-save-location) e [GTA 6](/guides/gta-6-save-location) — ou pesquise [mais de 300 locais de saves](/saves).

## O que é copiado e o que não é

Uma pasta de saves raramente contém só saves, por isso o Hoard separa o que encontra em três montes:

- **Os dados de save** são copiados e restaurados. Isso é o teu progresso.
- **Os arquivos que pertencem a uma máquina concreta** — configuração, registos e afins — são enviados para fazerem parte da cópia, mas nunca escritos por cima da cópia de outro PC. As tuas definições gráficas continuam tuas.
- **O lixo** — caches, despejos de erro, temporários — é ignorado, para que uma cópia não inche com coisas que nunca quererias de volta.

## Quando é feita a cópia

O Hoard vigia a pasta e captura-a **sempre que o jogo grava**, também a meio da sessão, e mais uma vez quando sais. Nunca captura um arquivo a meio: espera que a pasta fique quieta durante uns segundos e, se o jogo ainda tiver um arquivo aberto, espera também por isso. Os jogos que gravam sem parar têm um intervalo mínimo entre cópias, para que uma noite de jogo não se transforme em cem versões.

O que chega das tuas outras máquinas funciona ao contrário: espera que feches o jogo, para que o teu progresso nunca mude debaixo dos teus pés.

Cada captura é uma versão. Os snapshots são guardados por hash de conteúdo, por isso um arquivo que não muda é guardado uma só vez: dez versões de um save de 2 GB que muda pouco entre sessões ocupam cerca de 2 GB, não 20.

### Escolhe quando o Hoard faz backup

Fazer backup a cada save é a predefinição, não uma regra. Decides tu:

- **Sempre que o jogo grava:** a predefinição. A cópia sobe 5 segundos depois da última escrita, ou ao fim de 30 se o jogo nunca parar de escrever. Um jogo que grava automaticamente sem parar fica por uma versão por minuto.
- **Só quando o jogo fecha:** **Fazer backup ao fechar o jogo**, em **Definições**, aplica-se a todos os jogos, e cada jogo pode ter a sua escolha. As sessões muito longas têm na mesma uma cópia de segurança a cada quatro horas, e se o Hoard não vir o jogo aberto, faz backup à medida que ele grava.
- **De tempos a tempos:** na página do jogo, a predefinição **Economia de dados** faz no máximo um backup a cada 10 minutos, e **Sessão curta**, no máximo um a cada 30 segundos.
- **Só quando pedires:** com **Tudo manual**, em **Definições**, nada sobe nem desce sozinho. Carregas em **Enviar agora**, um botão que funciona em todos os modos.
- **Com o teu próprio horário:** `hoard backup <save-id>` faz backup de um jogo a partir do terminal, por isso o cron ou o Agendador de Tarefas do Windows podem corrê-lo as vezes que quiseres. `hoard saves` mostra os IDs.

## E sincronizados em todas as máquinas

Um backup já te salva de um arquivo corrompido. Se jogas em mais de uma máquina, os mesmos backups dão-te também a sincronização: instala o Hoard nos teus outros PCs ou numa Steam Deck com a mesma conta, e o Hoard associa cada jogo entre eles. Quando deixas de jogar num, o save mais recente espera-te no seguinte. Mais em [sincronizar saves entre PCs](/guides/sync-game-saves-across-pcs) e [entre Steam Deck e PC](/guides/sync-saves-steam-deck-pc).

## Cópias sem passar pelos nossos servidores

Se preferes não usar a nuvem de ninguém, corre o `hoard-server` tu mesmo e aponta a aplicação para lá. Os teus saves vão do teu PC para o teu disco: sem conta conosco, sem telemetria para nós e sem nada a passar pelos nossos servidores. Vê [como alojar o Hoard tu mesmo](/guides/self-host-hoard).

## Dica: verifica o teu histórico

Abre o separador **Histórico** de um jogo para ver cada backup com data e tamanho. A partir daí podes restaurar qualquer versão anterior com um clique. Os teus saves viajam cifrados, são guardados na UE, e podes exportá-los ou apagá-los quando quiseres.

Queres ver como o Hoard se compara com as ferramentas de backup manual? Lê a nossa [comparação completa de backup e sync de saves](/guides/game-save-sync-comparison) ou o frente a frente [Hoard vs Ludusavi](/guides/ludusavi-alternative).

<!-- faq -->

## Perguntas frequentes

### O Hoard é gratuito para fazer backup de saves, e 2 GB chegam?

Sim. A aplicação de secretária, a CLI, o plugin do Decky e o servidor são 100 % gratuitos e open source (AGPL-3.0). O backup gerido na nuvem (**Hoard One**) é opcional, recomendado para não teres nada para configurar, e inclui **2 GB, 3 dispositivos e histórico completo grátis** (sem cartão), algo que nenhuma outra ferramenta open source de saves oferece pronta a usar. Como os saves típicos são pequenos e o Hoard desduplica ficheiros inalterados entre versões (poupando **entre 10x e 100x** ao longo do histórico face a cópias completas, com compressão zstd nas transferências e em servidores próprios), a maioria dos jogadores nunca chega aos 2 GB. O Pro (1,99 €/mês, 100 GB, dispositivos ilimitados) é puramente opcional, e o self-hosting não tem limites.

### O Hoard faz cópias enquanto jogo?

Sim. Sempre que o jogo acaba de escrever um save e a pasta fica quieta durante uns segundos, o Hoard captura-o, e mais uma vez quando sais. Nunca envia um arquivo escrito a meio, e os saves das tuas outras máquinas esperam que feches o jogo. Preferes que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando pedires? [Escolhe quando o Hoard faz backup](/guides/back-up-game-saves#escolhe-quando-o-hoard-faz-backup).

### Quanto espaço ocupam os meus saves?

Menos do que imaginas. As versões são desduplicadas por hash de conteúdo, por isso só ocupa espaço novo aquilo que mudou mesmo entre sessões: a maioria das coleções cabe à vontade em dois gigabytes.

### E se um dos meus jogos não for detectado?

Aponta o Hoard para a pasta à mão e ele segue-a como qualquer outra. A detecção cobre milhares de títulos, mas um jogo que guarde num sítio invulgar, ou que tenhas instalado à mão, às vezes precisa da pista.

### Também copia as minhas mods?

O Hoard segue a pasta de saves, por isso mods que vivam noutro sítio não entram na cópia. É de propósito: as mods são grandes, voltam a descarregar-se, e uma pasta de mods a sincronizar entre máquinas dá mais problemas do que resolve.

### O self-hosting muda a forma como as cópias funcionam?

Quase nada. A mesma detecção, a mesma captura automática. A única diferença é uma predefinição: um servidor self-hosted vai desbastando as versões antigas com o tempo, e podes desligar isso na configuração dele.
