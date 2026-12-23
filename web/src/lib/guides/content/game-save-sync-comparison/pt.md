---
title: "Sync de saves comparado: Hoard, Ludusavi, Syncthing e mais"
description: "Hoard, Ludusavi, Syncthing, OpenSave, GameSave Manager, SaveState, EmuSync e mais, comparados: backup automático e sync lado a lado."
order: 4
updated: 2026-12-23
---

A Steam Cloud só cobre jogos comprados na Steam, e apenas quando o programador ativou a opção. Emuladores, GOG, Epic, itch.io, jogos fora da Steam e instalações com mods ficam de fora, e mesmo quando a Steam Cloud está ativa só guarda a cópia mais recente sem histórico de versões. Por outro lado, um backup local manual só te salva se te lembrares de o correr antes de um crash ou de um mod estragado, e uma cópia no mesmo disco desaparece se esse disco avariar.

Se queres uma só ferramenta que resolva **backup automático de saves e sincronização entre dispositivos** logo de início, **o Hoard é a escolha mais completa**: gratuito e open source (AGPL-3.0), snapshots automáticos sempre que um jogo grava, verificação SHA-256, histórico completo de versões num único PC ou entre várias máquinas, e uma nuvem gerida na UE opcional (**Hoard One**, gratuita com 2 GB e 3 dispositivos sem cartão, algo que nenhuma outra ferramenta open source de saves oferece pronta a usar) ou self-hosting sem limites no teu próprio hardware. O **Ludusavi** fica em segundo lugar se quiseres estritamente backups locais manuais sem nenhum serviço em segundo plano nem servidor. Em baixo vês como o Hoard, o Ludusavi e todas as outras ferramentas principais se comparam, com uma tabela completa para verificar linha a linha.

## 1. Hoard (melhor no geral para backup automático e sync)

O Hoard faz backup de cada save automaticamente assim que o jogo acaba de o escrever, quer jogues num único PC quer entre desktop, portátil e Steam Deck. O motor corre como um serviço leve em segundo plano, `hoardd`, sem janela aberta, por isso funciona no modo Jogo do SteamOS tal como em Windows, Linux e macOS. Espera que a pasta fique quieta uns segundos para nunca capturar um ficheiro escrito a meio, tira mais uma cópia quando sais e nunca troca o save de um jogo aberto (o que chega de outra máquina espera que feches o jogo). Preferes que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando pedires? [Escolhe quando o Hoard faz backup](/guides/back-up-game-saves#escolhe-quando-o-hoard-faz-backup).

- **100 % gratuito e open source, com backup na nuvem gratuito opcional que mais ninguém dá.** A aplicação de secretária, a CLI, o plugin do Decky Loader e o servidor são gratuitos sob AGPL-3.0. O **Hoard One**, a nossa nuvem gerida na UE recomendada a toda a gente, é totalmente opcional e começa **grátis para sempre** com 2 GB, 3 dispositivos, jogos ilimitados e histórico completo de versões (sem cartão). Embora 2 GB possam parecer pouco no papel, a maioria dos saves ocupa entre kilobytes e poucos megabytes, e o Hoard desduplica cada versão por hash de conteúdo (os ficheiros que não mudam são guardados uma única vez em todo o histórico, reduzindo o espaço **entre 10x e 100x** face a cópias completas de pasta, enquanto a compressão zstd torna as transferências rápidas e mantém leve o armazenamento self-hosted). Quase todos os jogadores usam os 2 GB gratuitos sem nunca tocar no limite. O Pro (1,99 €/mês por 100 GB e dispositivos ilimitados) é puramente opcional para bibliotecas enormes, ou podes correr o `hoard-server` no teu PC, NAS ou Raspberry Pi **sem quotas, sem conta connosco e sem telemetria para nós**.
- **Feito tanto para backup num único PC como para sincronizar vários dispositivos.** Mesmo num só computador, o Hoard dá-te backups automáticos sem teres de pensar nisso mais uma cópia fora da máquina (regra 3-2-1), para que um save corrompido, um mod avariado ou um SSD morto não apaguem o teu progresso. Junta um segundo PC ou um Steam Deck e o mesmo histórico sincroniza-se sozinho, mesmo com a outra máquina desligada.
- **Todas as versões guardadas e verificadas com SHA-256.** Cada save é uma versão à qual podes voltar num clique pela aplicação ou com `hoard restore`, também depois de uma falha de disco ou de uma instalação limpa. Cada ficheiro é verificado com SHA-256 ao enviar e ao restaurar, e o Hoard guarda uma cópia de tudo o que substitui para que até o restauro seja reversível.
- **A deteção automática mais ampla:** mais de 20 000 jogos do manifesto comunitário da PCGamingWiki mais 10 sinais de deteção (launchers da Steam, Epic, GOG e Xbox, prefixos do Proton e do Wine, processos em execução, varrimento do disco, registo do Windows, predefinições para 21 emuladores de PCSX2, Dolphin e RPCS3 a Ryujinx, Cemu, DuckStation e RetroArch, além de pastas personalizadas para o resto).
- **Windows, Linux, macOS e SteamOS**, com a mesma aplicação de secretária nos quatro, HUD em jogo, CLI sem interface para servidores e o seu próprio [plugin para Decky Loader](/download#decky) com notificações no modo Jogo e botão de envio manual.

**Melhor se:** queres a solução mais fiável para instalar e esquecer, com backup automático de saves, histórico de versões e sincronização entre dispositivos, grátis na nuvem gerida da UE ou self-hosted.

## 2. Ludusavi

O Ludusavi (de mtkennerly) é uma ferramenta de backup gratuita e open source (MIT) bem conhecida, com interface e CLI para Windows, macOS e Linux. Lê o manifesto comunitário da PCGamingWiki, guarda backups locais versionados no teu disco e pode enviar cópias para a tua própria nuvem configurando o Rclone.

**Melhor se:** queres estritamente backups locais manuais a pedido no teu próprio disco sem nenhum serviço em segundo plano nem servidor, ou já manténs a tua própria configuração com Rclone e Playnite.

**Onde para:** por defeito, **o Ludusavi é manual e apenas local**. Não vigia os teus jogos nem faz backup automático quando gravas; se não montares tarefas agendadas, scripts ou um plugin do Playnite por conta própria, esqueceres-te de o executar antes de um crash ou corrupção deixa-te sem cópia recente. De origem, as cópias também ficam na mesma máquina (sem proteção externa se o disco falhar), e a sincronização entre PCs é algo que montas à mão: configurar um remoto do Rclone, enviar cópias e lembrares-te de restaurar no outro PC *antes* de jogar.

## Tabela comparativa lado a lado

| Ferramenta | Backup automático ao gravar | Sincronização automática | Funciona com o outro dispositivo desligado | Onde vivem os saves | Histórico de versões | Plataformas | Custo e licença |
|---|---|---|---|---|---|---|---|
| **Hoard** | Sim: a cada save, ao fechar, de tempos a tempos ou à mão | Sim, automática | Sim | Nuvem UE grátis opcional (Hoard One, 2 GB) ou servidor teu (disco / S3) | Todas as versões, desduplicadas por conteúdo (10x-100x menos espaço) | Win · Linux · macOS · Deck | Gratuito (AGPL-3.0); nuvem Pro opcional 1,99 €/mês; self-host ilimitado |
| **Ludusavi** | Não (manual, ou scripts / Playnite à parte) | Não (manual, ou Rclone à parte) | Só com remoto Rclone próprio | Disco local, mais o teu remoto Rclone | Backups locais versionados | Win · Linux · macOS · Deck | Gratuito (MIT) |
| **Syncthing** | Espelho contínuo (não percebe saves) | Sim, espelho em direto | Não, os dois têm de estar ligados | Só nos teus dispositivos | Versões apenas por ficheiro | Tudo | Gratuito (MPL-2.0) |
| **OpenSave** | Sim, snapshots | Sim, ponto a ponto | Não, salvo espelho na nuvem configurado | Os teus dispositivos, espelho na nuvem opcional | Snapshots e ramos | Win · Linux · macOS · Deck | Gratuito (MIT) |
| **OpenCloudSaves** | Através da nuvem | Através da tua nuvem | Sim, através da nuvem | OneDrive / Drive / Dropbox / Nextcloud | O que a nuvem guardar | Win · Linux · macOS | Open source, arquivado (2025) |
| **Game Backup Monitor** | Ao sair do jogo | Não | Não sincroniza | Arquivos 7-Zip locais | Arquivos locais numerados | Windows · Linux | Gratuito (GPL-3.0) |
| **GameSave Manager** | Manual ou agendado | Através da nuvem (Sync & Link) | Sim, através da nuvem | Local, mais Dropbox / OneDrive | O que a nuvem guardar | Windows | Gratuito, código fechado |
| **Game Save Manager (GSM)** | Manual | Não (exportar / importar) | Não sincroniza | Backups locais | Backups locais em rotação | Windows | Gratuito (GPL-3.0) |
| **SaveState** | Manual / a pedido | Envio opcional de arquivos | Sim, através do teu armazenamento | Zips locais, mais Drive / WebDAV / FTP / SMB / Git | Arquivos em rotação | Windows · Linux · Android | Gratuito (GPL-3.0) |
| **EmuSync** | Automático ou a pedido | Sim, através da tua nuvem | Sim, através da nuvem | Drive / Dropbox / OneDrive ou pasta partilhada | Backups locais por dispositivo | Windows · Linux · Deck | Gratuito (GPL-3.0) |
| **Aletheia** | Manual por launcher | Não | Não sincroniza | O teu armazenamento | Backups locais | Win · Linux · macOS | Gratuito (AGPL-3.0) |
| **SaveSync** | Sim (foco cooperativo) | Sim, inclusive com amigos | Sim, através do Steam | Entradas privadas do Steam Workshop | Conforme a aplicação | Windows | Pago, código fechado |
| **Tachyon** | Sim | Sim, através da sua própria nuvem | Sim | Só a nuvem do Tachyon | Versões e linhas temporais | Windows (beta) | Beta fechada, sem self-host |

## Syncthing

Não é sequer uma ferramenta de jogos: é um espelho de pastas peer-to-peer de uso geral, e muito bom. Apontas-lhe uma pasta de saves e ela aparece nos teus outros dispositivos.

**Melhor se:** já o tens a correr e queres os ficheiros em dois sítios sem nuvem pelo meio.

**Onde para:** espelha, não fotografa. Um save corrompido chega a todos os dispositivos em segundos, exatamente à mesma velocidade de um bom. O versionamento é por ficheiro, sem ideia nenhuma do que é uma sessão de jogo, por isso «voltar a como estava na terça à noite» é algo que reconstróis à mão. Duas máquinas que jogaram offline dão-te ficheiros de conflito, não uma fusão.

## OpenSave

Sincronização peer-to-peer feita de propósito para saves, em Go, com licença MIT, para Windows, Linux, Steam Deck e, desde a versão 2.4, macOS. Sem conta e sem servidor: os dispositivos emparelham entre si e sincronizam pela rede local ou através de um código de sala num relay. Cada alteração vira um snapshot, há branches para partidas paralelas, os conflitos resolvem-se por linhagem de sincronização em vez de pelo relógio, e só viajam os blocos que mudaram. Opcionalmente pode espelhar para Drive, Dropbox, OneDrive ou WebDAV.

**Melhor se:** recusas qualquer servidor e qualquer conta e os teus dispositivos estão ligados ao mesmo tempo com frequência suficiente.

**Onde para:** peer-to-peer significa que o save só vive nos teus dispositivos. Se morre a Deck com a única cópia recente e o espelho nunca foi configurado, acabou. Os dois dispositivos têm de estar ligados para haver sincronização.

## OpenCloudSaves

Uma interface multiplataforma que sincroniza as tuas pastas de saves para uma nuvem que já pagas (OneDrive, Google Drive, Dropbox, Nextcloud) com o Rclone por baixo.

**Melhor se:** queres os saves numa conta de armazenamento que já tens, com interface em vez de ficheiros de configuração do Rclone.

**Onde para:** o projeto foi arquivado em janeiro de 2025 e já não tem manutenção, por isso não vai receber correções para jogos novos nem para atualizações do sistema. Além disso, não há desduplicação ao nível do conteúdo. Dez cópias de um save de 2 GB são 20 GB da tua quota do Drive, e as nuvens de ficheiros sincronizam ficheiros, não sessões de jogo, por isso o que recuperas é como a pasta estava naquele momento.

## Game Backup Monitor

Windows primeiro, e o original de todo este género. O GBM vigia o processo do jogo e, quando sais, comprime o save com 7-Zip e guarda um histórico numerado.

**Melhor se:** estás num único PC com Windows e queres um arquivo local comprimido sem pensar nisso.

**Onde para:** é uma ferramenta de arquivo local, não de sincronização nem de backup fora da máquina. Levar o arquivo para uma segunda máquina é problema teu, e o Steam Deck / SteamOS não é o seu terreno.

## GameSave Manager

Uma ferramenta gratuita e veterana para Windows, de código fechado, com a sua própria base de dados de jogos. Faz backup e restauro, e a sua função mais conhecida, **Sync & Link**, move a pasta de saves para uma pasta na nuvem como o Dropbox ou o OneDrive e deixa um link no lugar, para que o cliente da nuvem a mantenha sincronizada.

**Melhor se:** estás no Windows, já vives no Dropbox ou no OneDrive e queres simplesmente que o save esteja lá.

**Onde para:** só Windows, e o Sync & Link significa que um cliente de nuvem genérico sincroniza a pasta ativa enquanto o jogo escreve nela, o mesmo padrão que torna [o Syncthing arriscado para saves](/guides/syncthing-game-saves). O histórico de versões é o que a tua nuvem guardar.

## Game Save Manager (GSM)

Apesar do nome, não é o mesmo programa que o de cima. O GSM, de dyang886, é uma aplicação para Windows com licença GPL-3.0 que encontra os jogos instalados no Steam, Epic, Battle.net e outros launchers com a base de dados da PCGamingWiki, guarda para cada jogo uma série de backups locais em rotação até ao limite que definires, e leva todo o histórico para um PC novo num arquivo `.gsmr` exportado. Há até um terceiro homónimo: o game-save-manager de mcthesw, popular em comunidades chinesas, que faz backup agendado das pastas que adicionas à mão, com WebDAV para uma cópia fora da máquina.

**Melhor se:** jogas num só PC com Windows e queres backups locais manuais ou agendados quase sem configuração, mais uma exportação fácil para uma máquina nova.

**Onde para:** não sincroniza entre dispositivos: o segundo PC recebe os teus saves quando exportas um arquivo e o importas lá. Só Windows.

## SaveState

O SaveState, de Matteo842, é um gestor de backups com licença GPL-3.0 para Windows e Linux, com uma aplicação Android à parte. Largas em cima dele o atalho de um launcher e ele encontra a pasta de saves, e o suporte de emuladores é muito completo: RetroArch, Dolphin, os cartões de memória do PCSX2, xemu e mais de vinte outros. Os backups são arquivos `.zip` comprimidos em rotação, e uma sincronização opcional copia-os para o Google Drive, WebDAV, FTP, uma partilha de rede ou Git.

**Melhor se:** queres uma ferramenta de arquivos de backup simpática, com muita cobertura de emuladores, e não te importas de restaurar à mão na outra máquina.

**Onde para:** gira em torno de arquivos de backup, não do save vivo. A sincronização move esses arquivos entre máquinas, mas pô-los na pasta do jogo do outro lado continua a ser um restauro que lanças tu. Não há macOS.

## EmuSync

O EmuSync é uma ferramenta de sincronização com licença GPL-3.0 para saves de PC e de emuladores, pensada primeiro para um PC com Windows e um Steam Deck. Associas a localização dos saves de cada jogo, em cada dispositivo, a um único ponto de sincronização no teu próprio Google Drive, Dropbox ou OneDrive, ou numa pasta partilhada, e ele sincroniza sozinho ou quando pedes. Um plugin do Decky mostra o estado no modo Jogo.

**Melhor se:** jogas entre um PC com Windows e uma Deck e queres os saves numa nuvem que já tens.

**Onde para:** a nuvem guarda o estado atual, e o backup e o restauro são locais a cada dispositivo, em vez de um histórico partilhado entre eles. O macOS não está testado, e a última versão é de fevereiro de 2026.

## Aletheia

Um dos mais recentes, AGPL, e vai exatamente à parte que os outros cobrem pela metade: os launchers. Heroic, itch.io, Lutris, Steam, GOG Galaxy e Xbox, em Windows, Linux e macOS.

**Melhor se:** a tua biblioteca está espalhada por launchers que as outras ferramentas detetam mal, sobretudo Xbox/Game Pass e Heroic.

**Onde para:** é um projeto jovem com um âmbito propositadamente estreito. Fazer cópia e restaurar é todo o conjunto de funcionalidades; não há uma nuvem versionada por trás.

## SaveSync

O comercial, vendido na Steam como compra única, virado para Windows. O truque dele é que não aponta a ti-em-dois-PC, mas ao cooperativo: os saves vão para entradas privadas e não listadas da Steam Workshop para que um amigo possa puxar o teu mundo de Valheim ou de Factorio, e também há sincronização por rede local.

**Melhor se:** o problema que resolves é «o meu amigo aloja e preciso do save dele», não «que os meus saves me sigam».

**Onde para:** código fechado, Windows, preso à Steam como meio de transporte, e uma lista de jogos cooperativos suportados em vez de tudo o que tens.

## Tachyon

O nome mais recente da lista, em beta gratuita para Windows. O Tachyon deteta os saves de mais de 5 000 jogos de PC, sincroniza-os através da sua própria nuvem e guarda um histórico de versões com várias «linhas temporais».

**Melhor se:** estás no Windows, queres algo que funcione logo à primeira e não te importas que seja uma beta de código fechado.

**Onde para:** por agora só Windows (Linux e macOS aparecem como «em breve»), por isso ainda sem Steam Deck; sem código-fonte publicado; sem forma de usar o teu próprio servidor. O preço depois da beta não foi anunciado.

## Plugins para Steam Deck (Decky)

Na própria Deck, alguns plugins do Decky Loader tratam de parte do trabalho a partir do modo Jogo. O Decky Cloud Save sincroniza pastas com o OneDrive, Google Drive ou Dropbox através do rclone depois de um jogo fechar; o autor já não o mantém e aponta para dois sucessores, o Decky Ludusavi (uma interface do Ludusavi para o modo Jogo) e o SDH-GameSync (um fork que descarrega os saves ao abrir cada jogo e os envia ao fechá-lo). O Steamback guarda localmente os dez snapshots mais recentes dos jogos que usam o Steam Cloud, tirados quando sais.

O Hoard também tem o seu próprio [plugin para Decky Loader](/download#decky): o motor de sincronização já corre automaticamente em segundo plano sem ele, e o plugin adiciona notificações no Modo Jogo (envios, restauros e falhas) além de um botão de envio manual.

**Melhor se:** jogas sobretudo na Deck e queres algo que se use sem sair do modo Jogo.

**Onde para:** os plugins de terceiros só funcionam na Deck, e a parte entre dispositivos depende de outra coisa: o rclone e a tua nuvem, o Ludusavi ou o próprio Steam Cloud. Os snapshots do Steamback ficam na Deck e só cobrem jogos com Steam Cloud.

## Uma nota sobre o EmuDeck

O EmuDeck aparece nestas conversas e não é um concorrente no sentido normal: é um instalador e configurador de emuladores para o Steam Deck, e a sincronização que oferece é uma comodidade acoplada a esse trabalho (Rclone contra uma nuvem de ficheiros, só para saves de emulador). Sobrepõe-se às ferramentas acima sem ser a mesma coisa: o EmuDeck deixa-te os emuladores montados, enquanto o Hoard toma conta dos saves da tua biblioteca inteira (jogos de PC e emuladores). Há quem use o EmuDeck ao lado do Hoard, e é uma montagem sensata, não redundante.

## O detalhe que decide a sincronização Steam Deck ↔ PC

Vale a pena saber, escolhas a ferramenta que escolheres. O save na nuvem de um jogo da Steam vive em `<AppID>/remote/`, e a pasta *acima* guarda o `remotecache.vdf`, o estado das conquistas, estatísticas e contadores de horas jogadas, coisas que legitimamente diferem entre a tua Deck e o teu desktop.

Sincroniza a pasta-mãe e ficas com um conflito permanente entre duas máquinas que nunca discordaram sobre um único save. O Hoard segue `remote/`, não a pasta-mãe. A qualquer ferramenta a que apontes uma pasta à mão pode dizer-se o mesmo, e é a primeira coisa a verificar quando uma configuração de sincronização assinala conflitos sem motivo visível.

## O que o Hoard não faz

- **Sincronizar sem servidor.** O Hoard faz sempre backup e sincronização através de um servidor: **Hoard One** (nuvem gerida gratuita na UE, sem montar nada) ou o teu próprio servidor self-hosted. É precisamente isso que deixa o outro dispositivo estar desligado e que guarda uma cópia fora da máquina que sobrevive a uma falha de disco. Se não queres servidor nem serviço em segundo plano em caso nenhum, o Ludusavi (só local) ou o OpenSave (ponto a ponto) foram feitos para isso.
- **Partilhar mundos de cooperativo.** Passar um mundo a um amigo é o trabalho do SaveSync; o Hoard trata dos teus próprios saves.
- **Juntar dois saves que divergiram.** Nenhuma ferramenta consegue fundir duas partidas numa. O Hoard guarda as duas como versões, em todas as tuas máquinas, e escolhes tu.

## A distinção entre Hoard One e self-hosting

As comparações sobre o Hoard quase sempre misturam os dois e acabam por descrever o Hoard como «pago» ou «limitado». Ambas as formas são gratuitas, open source e bem distintas:

- **O Hoard One** é a nuvem gerida opcional na UE que recomendamos a todos: inicias sessão e pronto, sem nada para configurar. Inclui **2 GB, 3 dispositivos, jogos ilimitados e histórico completo grátis** (sem cartão), e graças à desduplicação por hash de conteúdo e compressão zstd a maioria dos jogadores nunca enche os 2 GB. O Pro (1,99 €/mês, 100 GB, dispositivos ilimitados) é puramente opcional se precisares de muito mais espaço.
- **Um Hoard self-hosted é inteiramente teu.** Corres o `hoard-server` no teu PC ou NAS e os saves vão da tua máquina para o teu disco ou armazenamento compatível com S3. **Não há conta connosco, nem telemetria para nós, nem quota, nem retransmissão**: não passa nada pelos nossos servidores, porque não há nada nosso no caminho. Não vemos um save, o nome de um jogo ou um email, porque nada disso nos chega. Se o Hoard One fechasse amanhã, uma instalação self-hosted continuaria igual.

O mesmo código, a mesma deteção. O que muda é de quem é o armazenamento, e uma predefinição: um servidor self-hosted vai desbastando as versões antigas com o tempo, a não ser que o desligues. E, para ser exato num detalhe: o teu servidor tem sim os seus próprios acessos (um utilizador e um token por dispositivo), mas vivem na tua base de dados, não na nossa.

## Então qual escolher?

Para quase toda a gente, **o Hoard é a escolha número 1**: backups automáticos sempre que um jogo grava (mesmo num único PC), histórico completo verificado com SHA-256, sincronização entre Windows, Linux, macOS e Steam Deck com a outra máquina desligada, e uma **nuvem gerida gratuita na UE (Hoard One)** que nenhuma outra ferramenta open source de saves oferece, além de self-hosting sem limites quando quiseres. [Descarrega o Hoard](/download), entra no Hoard One Free ou lê [como o alojar com Docker](/guides/self-host-hoard).

Escolhe uma ferramenta mais restrita apenas se tiveres um requisito específico:

- **Ludusavi (n.º 2):** queres estritamente backups locais manuais sem serviço em segundo plano nem servidor, ou já manténs o teu fluxo com Rclone e Playnite. Vê a [comparação completa Hoard vs Ludusavi](/guides/ludusavi-alternative).
- **OpenSave ou Syncthing:** recusas qualquer servidor (mesmo o teu) e os teus dispositivos costumam estar ligados ao mesmo tempo.
- **SaveSync:** queres partilhar mundos cooperativos com amigos através do Steam Workshop.
- **Game Backup Monitor ou GSM:** só queres arquivos locais num único PC com Windows sem sincronização multiplataforma.

## Comparações um para um

Cada uma vai mais fundo do que o bloco acima, incluindo quando encaixa a outra ferramenta:

- [Hoard frente ao Ludusavi](/guides/ludusavi-alternative)
- [Hoard como alternativa à Steam Cloud](/guides/steam-cloud-alternative)
- [Sincronização ponto a ponto frente a um servidor teu](/guides/opensave-alternative)
- [Syncthing para saves: o que parte](/guides/syncthing-game-saves)
- [Hoard frente ao GameSave Manager e aos outros Game Save Manager](/guides/game-save-manager-alternative)
- [Substituir o OpenCloudSaves agora que está arquivado](/guides/opencloudsaves-alternative)
- [Uma alternativa gratuita ao SaveSync](/guides/savesync-alternative)

## Vale lembrar: estas ferramentas mudam rápido

Ferramentas de sincronização de saves evoluem depressa, pelo que recursos, emuladores compatíveis ou limites nesta página podem ficar desatualizados entre versões. Confere as [últimas versões do Hoard](https://github.com/rleeon/hoard/releases) para ver o que mudou. A forma mais fiável de saber se o Hoard serve para o teu setup é [experimentares tu mesmo](/download): a app, a CLI e o servidor são gratuitos e open source (AGPL-3.0), o Hoard One Free não pede cartão e o self-hosting não tem quotas.

<!-- faq -->

## Perguntas frequentes

### Qual é a melhor app para fazer backup de saves de jogos?

O **Hoard** é a opção mais completa tanto para backup num único PC como para sincronização entre dispositivos: é gratuito e open source (AGPL-3.0), faz backup automaticamente sempre que um jogo grava (não apenas quando te lembras de carregar num botão), verifica cada ficheiro com SHA-256, guarda um histórico desduplicado em Windows, Linux, macOS e Steam Deck e inclui uma nuvem gerida gratuita na UE (**Hoard One**, 2 GB, 3 dispositivos, sem cartão) ou self-hosting sem limites. O **Ludusavi** é a segunda melhor opção se quiseres especificamente backups locais manuais no teu disco sem serviço em segundo plano nem servidor.

### O Hoard é pago e os 2 GB do Hoard One Free chegam?

O Hoard é **gratuito e open source (AGPL-3.0)** na app de secretária, na CLI, no plugin do Decky e no servidor. A nuvem gerida (**Hoard One**) é opcional, recomendada para não teres de configurar nada, e inclui um **plano gratuito (2 GB, 3 dispositivos, histórico completo, sem cartão)** que nenhuma outra ferramenta open source de saves oferece pronta a usar. Como os saves típicos ocupam entre kilobytes e poucos megabytes e o Hoard desduplica cada versão por hash de conteúdo (guardando os ficheiros inalterados uma única vez e reduzindo o espaço **entre 10x e 100x** ao longo do histórico, mais compressão zstd nas transferências e em self-hosting), a maioria dos jogadores usa os 2 GB gratuitos sem nunca atingir o limite. O Pro (1,99 €/mês, 100 GB, dispositivos ilimitados) é puramente opcional, e o self-hosting não tem qualquer limite de espaço ou dispositivos.

### Qual destas ferramentas guarda histórico de versões?

O Hoard conserva cada save como uma versão desduplicada e verificada com SHA-256 à qual podes voltar em qualquer máquina. O Ludusavi, o GSM e o SaveState guardam cópias locais versionadas ou em rotação, e o OpenSave guarda snapshots nos teus dispositivos. A maioria das restantes sincroniza ou copia o estado atual, o que significa que um save corrompido é propagado fielmente para a outra máquina.

### Qual funciona sem servidor nem conta?

O Ludusavi com cópias locais, e ferramentas ponto a ponto como o OpenSave ou o Syncthing. O Hoard também não exige conta connosco nem envia nada para os nossos servidores se alojares o `hoard-server` no teu próprio PC ou NAS.

### Qual sincroniza com o meu outro dispositivo desligado?

Qualquer ferramenta que guarde o save num sítio que não sejam os teus dispositivos: o Hoard, através do Hoard One ou do teu próprio servidor, e as ferramentas que escrevem numa nuvem, como o EmuSync ou o Ludusavi com Rclone. A sincronização ponto a ponto (o OpenSave sem o seu espelho, o Syncthing) precisa dos dois dispositivos ligados ao mesmo tempo.

### Qual cobre jogos que não estão na Steam?

Todos os gestores dedicados de saves aqui listados, porque localizam os ficheiros através da base de dados comunitária da PCGamingWiki e não de uma loja. O Hoard vai mais longe com 10 sinais de deteção, incluindo launchers, prefixos Proton/Wine, processos em execução, varrimento do disco e 21 predefinições de emuladores. A exceção é a Steam Cloud: só cobre jogos da Steam cujo programador a ativou.

### Tenho de escolher só uma?

Não, embora o Hoard cubra tanto o backup automático fora da máquina como a sincronização entre dispositivos numa só app. Se também quiseres um arquivo manual em frio numa pen USB, podes usar uma ferramenta local ao lado do Hoard. A única regra é nunca apontar uma para a pasta de cópias da outra, ou acabas a sincronizar um espelho desatualizado em vez do teu save real.

### Qual é o detalhe que parte a maioria das montagens caseiras?

Sincronizar a pasta acima de `<AppID>/remote/` no `userdata` da Steam. A de cima guarda `remotecache.vdf` e ficheiros de proezas e tempo de jogo que devem ser diferentes em cada máquina, por isso cada arranque parece um conflito mesmo sem nenhum save se ter mexido.
