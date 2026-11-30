---
title: "Como fazer backup dos teus saves automaticamente"
description: "Faz backup dos saves do PC automaticamente sempre que o jogo grava e sincroniza-os com os teus outros PCs e o Steam Deck, com histórico de versões."
order: 1
updated: 2026-11-30
---

Perder um save significa perder horas de progresso. O Hoard faz backup dos teus saves de PC automaticamente, guarda um histórico completo de versões para que possas sempre voltar atrás, e mantém cada save sincronizado entre os teus PCs e o Steam Deck, para continuares onde paraste.

## O que o Hoard guarda

O Hoard detecta as pastas de save dos jogos a que jogas e copia-as para a tua própria nuvem — Hoard One ou um servidor que alojes tu mesmo. Cada backup é versionado, por isso as cópias antigas nunca são sobrescritas.

Para encontrar onde cada jogo guarda os saves, o Hoard usa o mesmo banco de dados comunitário de localizações que alimenta o Ludusavi, por isso a detecção funciona logo para milhares de títulos. A diferença está no que acontece a seguir: em vez de deixar o backup no teu disco, o Hoard versiona-o automaticamente na nuvem.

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

## E sincronizados em todas as máquinas

Um backup já te salva de um arquivo corrompido. Se jogas em mais de uma máquina, os mesmos backups dão-te também a sincronização: instala o Hoard nos teus outros PCs ou numa Steam Deck com a mesma conta, e o Hoard associa cada jogo entre eles. Quando deixas de jogar num, o save mais recente espera-te no seguinte. Mais em [sincronizar saves entre PCs](/guides/sync-game-saves-across-pcs) e [entre Steam Deck e PC](/guides/sync-saves-steam-deck-pc).

## Cópias sem passar pelos nossos servidores

Se preferes não usar a nuvem de ninguém, corre o `hoard-server` tu mesmo e aponta a aplicação para lá. Os teus saves vão do teu PC para o teu disco: sem conta conosco, sem telemetria para nós e sem nada a passar pelos nossos servidores. Vê [como alojar o Hoard tu mesmo](/guides/self-host-hoard).

## Dica: verifica o teu histórico

Abre o separador **Histórico** de um jogo para ver cada backup com data e tamanho. A partir daí podes restaurar qualquer versão anterior com um clique. Os teus saves viajam cifrados, são guardados na UE, e podes exportá-los ou apagá-los quando quiseres.

Já usas uma ferramenta de backup local como o Ludusavi? Podes mantê-la — mas se queres que esses backups cheguem à nuvem e sincronizem entre máquinas sem configurares o Rclone tu mesmo, é exatamente isso que o Hoard automatiza. Vê [Ludusavi vs Hoard](/guides/ludusavi-alternative) para uma comparação justa.

<!-- faq -->

## Perguntas frequentes

### O Hoard faz cópias enquanto jogo?

Sim. Sempre que o jogo acaba de escrever um save e a pasta fica quieta durante uns segundos, o Hoard captura-o, e mais uma vez quando sais. Nunca envia um arquivo escrito a meio, e os saves das tuas outras máquinas esperam que feches o jogo.

### Quanto espaço ocupam os meus saves?

Menos do que imaginas. As versões são desduplicadas por hash de conteúdo, por isso só ocupa espaço novo aquilo que mudou mesmo entre sessões: a maioria das coleções cabe à vontade em dois gigabytes.

### E se um dos meus jogos não for detectado?

Aponta o Hoard para a pasta à mão e ele segue-a como qualquer outra. A detecção cobre milhares de títulos, mas um jogo que guarde num sítio invulgar, ou que tenhas instalado à mão, às vezes precisa da pista.

### Também copia as minhas mods?

O Hoard segue a pasta de saves, por isso mods que vivam noutro sítio não entram na cópia. É de propósito: as mods são grandes, voltam a descarregar-se, e uma pasta de mods a sincronizar entre máquinas dá mais problemas do que resolve.

### O self-hosting muda a forma como as cópias funcionam?

Quase nada. A mesma detecção, a mesma captura automática. A única diferença é uma predefinição: um servidor self-hosted vai desbastando as versões antigas com o tempo, e podes desligar isso na configuração dele.
