---
title: "Como fazer backup dos seus saves automaticamente"
description: "Faça backup dos saves do PC automaticamente sempre que o jogo salva e sincronize tudo com os seus outros PCs e o Steam Deck, com histórico de versões."
order: 1
updated: 2026-12-28
---

Perder um save significa perder horas de progresso. O **Hoard** é uma ferramenta gratuita e open source (AGPL-3.0) que faz backup dos seus saves de PC automaticamente sempre que o jogo salva, verifica cada arquivo com SHA-256, guarda um histórico completo de versões para voltar atrás em um clique e sincroniza cada save entre os seus PCs e o Steam Deck.

## O que o Hoard guarda (e por que o automático ganha do manual)

As ferramentas de backup local manual só ajudam se você se lembrar de rodá-las antes de um crash ou de um mod quebrado, e uma cópia no mesmo disco desaparece se esse disco falhar. O Hoard resolve os dois problemas automaticamente, mesmo em um único PC: o seu serviço em segundo plano detecta as pastas de saves dos seus jogos e versiona cada gravação fora da máquina, seja no **Hoard One** (a nossa nuvem gerenciada opcional na UE, recomendada para todos e **grátis para sempre** com 2 GB, 3 dispositivos e histórico completo sem cartão) ou no seu próprio servidor self-hosted sem cotas.

Embora 2 GB possam parecer pouco à primeira vista, a maioria dos saves ocupa entre kilobytes e poucos megabytes, e o Hoard desduplica cada versão por hash de conteúdo (os arquivos que não mudam são guardados uma única vez em todo o histórico, reduzindo o espaço **entre 10x e 100x** em comparação com cópias completas, enquanto a compressão zstd torna as transferências rápidas e deixa mais leve o armazenamento self-hosted). Quase todos os jogadores usam os 2 GB gratuitos sem nunca chegar ao limite.

Para encontrar onde cada jogo guarda os saves, o Hoard lê o manifesto comunitário da PCGamingWiki (mais de 20 000 jogos) e junta 10 sinais de detecção: launchers da Steam, Epic, GOG e Xbox, prefixos do Proton e do Wine, processos em execução, varredura do disco, registro do Windows e 21 predefinições de emuladores.

## Configurar backups automáticos

1. **Baixe e instale o Hoard** para Windows, macOS ou Linux a partir da página de download.
2. Entre na sua conta, ou aponte o app para o seu servidor self-hosted.
3. Abra a **Coleção**. O Hoard procura jogos instalados e lista os saves que encontra.
4. Adicione os jogos que você quer proteger. O Hoard localiza cada pasta de save automaticamente; pode adicionar um caminho à mão se um jogo não for detectado.
5. Deixe o **modo automático** ligado. O Hoard vigia as pastas de save e faz backup sempre que o jogo salva.

A partir daí cada sessão é capturada sem que você faça nada.

## Onde os jogos de PC realmente guardam os saves

Não há um lugar único, e é exatamente por isso que uma ferramenta destas existe. Na prática, um save acaba em um destes lugares:

- **Dentro da Steam**, em `userdata/<UserID>/<AppID>/remote/` — a pasta que a própria Steam Cloud sincroniza.
- **`Documentos\My Games\…`**, o mais parecido com uma convenção que o Windows tem.
- **`%APPDATA%`, `%LOCALAPPDATA%` ou `LocalLow`**, onde escrevem a maioria dos jogos Unity e Unreal.
- **`%USERPROFILE%\Saved Games`**, usada por um grupo menor mas teimoso de títulos.
- **A própria pasta de instalação do jogo**, onde ainda guardam surpreendentemente muitos títulos antigos.
- **No Linux**, `~/.local/share` ou `~/.config` para jogos nativos, e dentro do prefixo Proton — `steamapps/compatdata/<AppID>/pfx/drive_c/users/steamuser/…` — para os de Windows.
- **No macOS**, `~/Library/Application Support`.

De onde veio o jogo pouco importa: os títulos de GOG, Epic e itch caem nos mesmos poucos lugares, porque quem decide é o motor e o desenvolvedor, não a loja.

Para alguns jogos populares há uma página com os caminhos exatos, o que há na pasta e as armadilhas a evitar: [Cyberpunk 2077](/guides/cyberpunk-2077-save-location), [Crimson Desert](/guides/crimson-desert-save-location), [Marvel's Spider-Man 2](/guides/spider-man-2-save-location), [Baldur's Gate 3](/guides/baldurs-gate-3-save-location) [Palworld](/guides/palworld-save-location), [Elden Ring](/guides/elden-ring-save-location) e [GTA 6](/guides/gta-6-save-location) — ou pesquise [mais de 300 locais de saves](/saves).

## O que é copiado e o que não é

Uma pasta de saves raramente contém só saves, por isso o Hoard separa o que encontra em três grupos:

- **Os dados de save** são copiados e restaurados. Isso é o seu progresso.
- **Os arquivos que pertencem a uma máquina concreta** — configuração, registros e afins — são enviados para fazerem parte da cópia, mas nunca escritos por cima da cópia de outro PC. As suas configurações gráficas continuam suas.
- **O lixo** — caches, despejos de erro, temporários — é ignorado, para que uma cópia não inche com coisas que você nunca iria querer de volta.

## Quando é feita a cópia

O Hoard vigia a pasta e a captura **sempre que o jogo salva**, inclusive no meio da sessão, e mais uma vez quando você sai. Nunca captura um arquivo pela metade: espera que a pasta fique quieta durante uns segundos e, se o jogo ainda tiver um arquivo aberto, espera também por isso. Os jogos que salvam sem parar têm um intervalo mínimo entre cópias, para que uma noite de jogo não se transforme em cem versões.

O que chega das suas outras máquinas funciona ao contrário: espera que você feche o jogo, para que o seu progresso nunca mude debaixo dos seus pés.

Cada captura é uma versão. Os snapshots são guardados por hash de conteúdo, por isso um arquivo que não muda é guardado uma só vez: dez versões de um save de 2 GB que muda pouco entre sessões ocupam cerca de 2 GB, não 20.

### Escolha quando o Hoard faz backup

Fazer backup a cada save é a predefinição, não uma regra. Quem decide é você:

- **Sempre que o jogo salva:** o padrão. A cópia sobe 5 segundos depois da última escrita, e com **Esperar antes do backup**, em **Configurações**, você escolhe entre 3 e 15. Se o jogo nunca parar de escrever, ela sobe depois de 30 segundos. Um jogo que salva automaticamente sem parar fica em uma versão por minuto.
- **Só quando o jogo fecha:** **Fazer backup ao fechar o jogo**, em **Configurações**, aplica-se a todos os jogos, e cada jogo pode ter a sua escolha. As sessões muito longas mesmo assim têm um backup a cada quatro horas, e se o Hoard não vir o jogo aberto, faz backup conforme ele salva.
- **De tempos a tempos:** na página do jogo, a predefinição **Economia de dados** faz no máximo um backup a cada 10 minutos, e **Sessão curta**, no máximo um a cada 30 segundos.
- **Só quando você pedir:** com **Tudo manual**, em **Configurações**, nada sobe nem desce sozinho. Clique em **Fazer backup agora**, um botão que funciona em todos os modos.
- **Com seu próprio horário:** `hoard backup <save-id>` faz backup de um jogo a partir do terminal, por isso o cron ou o Agendador de Tarefas do Windows podem rodá-lo quantas vezes você quiser. `hoard saves` mostra os IDs.

## E sincronizados em todas as máquinas

Um backup já protege você de um arquivo corrompido. Se você joga em mais de uma máquina, os mesmos backups também dão a você a sincronização: instale o Hoard nos seus outros PCs ou em um Steam Deck com a mesma conta, e o Hoard associa cada jogo entre eles. Quando você deixa de jogar em um, o save mais recente espera você no seguinte. Mais em [sincronizar saves entre PCs](/guides/sync-game-saves-across-pcs) e [entre Steam Deck e PC](/guides/sync-saves-steam-deck-pc).

## Cópias sem passar pelos nossos servidores

Se você prefere não usar a nuvem de ninguém, rode o `hoard-server` você mesmo e aponte o app para lá. Os seus saves vão do seu PC para o seu disco: sem conta conosco, sem telemetria para nós e sem nada passando pelos nossos servidores. Veja [como hospedar o Hoard você mesmo](/guides/self-host-hoard).

## Dica: verifique o seu histórico

Abra a aba **Versões** de um jogo para ver cada backup com data e tamanho. A partir daí pode restaurar qualquer versão anterior com um clique. Os seus saves viajam cifrados, são guardados na UE, e pode exportá-los ou apagá-los quando quiser.

Quer ver como o Hoard se compara com as ferramentas de backup manual? Leia a nossa [comparação completa de backup e sync de saves](/guides/game-save-sync-comparison) ou o frente a frente [Hoard vs Ludusavi](/guides/ludusavi-alternative).

<!-- faq -->

## Perguntas frequentes

### O Hoard é gratuito para fazer backup de saves, e 2 GB bastam?

Sim. O app de mesa, a CLI, o plugin do Decky e o servidor são 100 % gratuitos e open source (AGPL-3.0). O backup gerenciado na nuvem (**Hoard One**) é opcional, recomendado para não ter nada para configurar, e inclui **2 GB, 3 dispositivos e histórico completo grátis** (sem cartão), algo que nenhuma outra ferramenta open source de saves oferece pronta para usar. Como os saves típicos são pequenos e o Hoard desduplica arquivos inalterados entre versões (economizando **entre 10x e 100x** ao longo do histórico em comparação com cópias completas, com compressão zstd nas transferências e em servidores próprios), a maioria dos jogadores nunca chega aos 2 GB. O Pro (1,99 €/mês, 100 GB, dispositivos ilimitados) é puramente opcional, e o self-hosting não tem limites.

### O Hoard faz cópias enquanto jogo?

Sim. Sempre que o jogo termina de escrever um save e a pasta fica quieta durante uns segundos, o Hoard o captura, e mais uma vez quando você sai. Nunca envia um arquivo escrito pela metade, e os saves das suas outras máquinas esperam que você feche o jogo. Prefere que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando você pedir? [Escolha quando o Hoard faz backup](/guides/back-up-game-saves#escolha-quando-o-hoard-faz-backup).

### Quanto espaço ocupam os meus saves?

Menos do que você imagina. As versões são desduplicadas por hash de conteúdo, por isso só ocupa espaço novo aquilo que mudou mesmo entre sessões: a maioria das coleções cabe com folga em dois gigabytes.

### E se um dos meus jogos não for detectado?

Aponte o Hoard para a pasta à mão e ele a segue como qualquer outra. A detecção cobre milhares de títulos, mas um jogo que guarde em um lugar incomum, ou que você tenha instalado à mão, às vezes precisa da pista.

### Também copia os meus mods?

O Hoard segue a pasta de saves, por isso mods que vivam em outro lugar não entram na cópia. É de propósito: os mods são grandes, são baixados de novo, e uma pasta de mods sincronizando entre máquinas dá mais problemas do que resolve.

### O self-hosting muda a forma como as cópias funcionam?

Quase nada. A mesma detecção, a mesma captura automática. A única diferença é uma predefinição: um servidor self-hosted vai removendo aos poucos as versões antigas com o tempo, e pode desligar isso na configuração dele.
