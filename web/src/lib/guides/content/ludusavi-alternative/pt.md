---
title: "Alternativa ao Ludusavi: sync automático de saves na nuvem"
description: "O Hoard é a alternativa automática e open source ao Ludusavi: backup ao gravar, histórico SHA-256, nuvem UE grátis (2 GB) ou self-host sem limites."
order: 5
updated: 2026-12-23
---

Se queres proteger os teus saves sem te lembrares de carregar em «Fazer backup» nem lutar com configurações do Rclone, **o Hoard é a melhor alternativa e o salto número 1 face ao Ludusavi**, quer jogues num único PC quer entre vários computadores e um Steam Deck. O Ludusavi é um bom segundo lugar para backups locais manuais, mas o Hoard torna a proteção totalmente automática: sempre que um jogo grava, o Hoard captura um snapshot verificado com SHA-256, desduplica todo o teu histórico de versões e sincroniza-o entre as tuas máquinas.

## Porque é que o Hoard supera o Ludusavi mesmo num único PC

A maioria das comparações assume que só precisas do Hoard se tiveres dois PCs. Isso ignora os dois maiores riscos dos backups locais manuais numa única máquina:

- **Um backup manual falha no dia em que te esqueces.** Por defeito, o Ludusavi só faz backup quando o abres e o corres (a menos que montes tarefas agendadas, scripts ou plugins do Playnite por conta própria). O Hoard corre um serviço leve em segundo plano (`hoardd`) que vigia as tuas pastas de saves, espera que o jogo acabe de escrever e faz backup automaticamente a cada gravação e ao sair.
- **Uma cópia no mesmo disco morre com esse disco.** De origem, o Ludusavi escreve em disco local até configurares um remoto do Rclone. O Hoard guarda automaticamente uma cópia fora da máquina (regra 3-2-1), verificada byte a byte com SHA-256 ao enviar e ao restaurar.
- **Deteção automática mais ampla.** O Hoard lê o manifesto comunitário da PCGamingWiki (mais de 20 000 jogos) e junta 10 sinais extra: launchers da Steam, Epic, GOG e Xbox, prefixos do Proton e do Wine, processos em execução, varrimento do disco, registo do Windows e 21 predefinições de emuladores.

Preferes que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando pedires? [Escolhe quando o Hoard faz backup](/guides/back-up-game-saves#escolhe-quando-o-hoard-faz-backup).

Se mais tarde juntares um segundo PC, um portátil ou um Steam Deck, o mesmo histórico sincroniza-se sozinho, mesmo com a outra máquina desligada.

## 100 % gratuito e open source, com backup na nuvem grátis opcional que mais ninguém dá

Um mito frequente nas comparações é tratar o Hoard como «pago» ou «limitado» ao lado do Ludusavi. Na prática:

- **O Hoard é totalmente gratuito e open source (AGPL-3.0):** aplicação de secretária, CLI, HUD em jogo, plugin do Decky Loader e servidor.
- **Nuvem gerida na UE opcional (Hoard One) incluída de graça:** ao contrário do Ludusavi (onde tens de trazer e configurar a tua própria nuvem via Rclone), o Hoard oferece a todos o **Hoard One**, um servidor gerido na UE sem nada para configurar. Começa **grátis para sempre** com **2 GB, 3 dispositivos, jogos ilimitados e histórico completo de versões**, sem cartão, e é a opção mais fácil que recomendamos a toda a gente.
- **Porque é que 2 GB chegam sem nunca tocar no limite:** os saves típicos ocupam entre kilobytes e poucos megabytes, e o Hoard desduplica cada versão por hash de conteúdo. Os ficheiros que não mudam são guardados uma única vez em todo o histórico, reduzindo o espaço **entre 10x e 100x** face a cópias completas de pasta, enquanto a compressão zstd torna as transferências rápidas e mantém o disco leve em self-hosting. Quase todos os jogadores ficam confortavelmente abaixo dos 2 GB para sempre. O Pro (1,99 €/mês por 100 GB e dispositivos ilimitados) é puramente opcional para bibliotecas enormes.
- **Self-hosting sem limites quando quiseres:** corre o `hoard-server` no teu próprio PC, NAS ou Raspberry Pi (disco local ou armazenamento S3) **sem quotas, sem conta connosco e sem telemetria para nós**.

## Lado a lado: Hoard vs Ludusavi

| | Hoard (n.º 1) | Ludusavi (n.º 2) |
|---|---|---|
| Backup automático ao gravar | Sim: a cada save, ao fechar, de tempos a tempos ou à mão (serviço `hoardd`) | Não (manual, ou scripts / plugin Playnite à parte) |
| Sync entre PCs e Deck | Automático: envia ao gravar, descarrega a mais recente antes de jogar | Manual: copiar aqui, montar Rclone, restaurar ali |
| Armazenamento na nuvem fora da máquina | Nuvem UE grátis incluída (Hoard One, 2 GB, sem cartão) ou servidor teu | A tua própria nuvem via Rclone |
| O outro PC pode estar desligado | Sim, o save mais recente espera no servidor | Só com um remoto Rclone montado por ti |
| Deteção de saves | Manifesto PCGamingWiki (20 000+ jogos) + 10 sinais (launchers, processos, Proton/Wine, varrimento disco, 21 emuladores) | Manifesto comunitário + caminhos manuais |
| Histórico e eficiência de espaço | Todas as versões, desduplicadas por conteúdo (10x-100x menos espaço) + zstd + SHA-256 | Backups locais versionados que podas tu |
| Emuladores | Sim (21 predefinições integradas + pastas personalizadas) | Sim |
| Interfaces | App de secretária, CLI, HUD em jogo e plugin nativo Decky para Steam Deck | App de secretária, CLI e plugin Decky de terceiros |
| Preço e licença | Gratuito (AGPL-3.0); nuvem Pro opcional 1,99 €/mês; self-host ilimitado | Gratuito (MIT) |

## O que o Ludusavi faz bem

O Ludusavi (de mtkennerly) é uma ferramenta limpa com licença MIT, aplicação de secretária e CLI para Windows, macOS e Linux. Encontra milhares de jogos através do manifesto comunitário, cria backups locais versionados no teu disco e pode enviá-los para o Google Drive, Dropbox ou outras nuvens se configurares o **Rclone**.

## Quando o Ludusavi continua a fazer sentido

Sendo totalmente honestos sobre os casos particulares em que o Ludusavi faz sentido:

- **Queres estritamente backups locais manuais a pedido, sem nenhum serviço em segundo plano nem servidor.** O Hoard faz sempre backup através do Hoard One ou de um `hoard-server` self-hosted; o Ludusavi é uma app que só abres quando queres correr uma cópia.
- **Já manténs um remoto de Rclone e automação no Playnite que te serve bem.** Se já fizeste esse trabalho e preferes manter os backups numa pasta existente do Drive ou Dropbox, o Ludusavi encaixa aí.
- **Precisas especificamente da licença permissiva MIT** (por exemplo para reutilizar código em software fechado) em vez de AGPL-3.0.

O suporte para Decky Loader no Steam Deck já não é exclusivo do Ludusavi: [o plugin Decky do Hoard](/download#decky) mostra estado em direto, notificações no modo Jogo e um botão de envio manual em cima da sincronização automática em segundo plano.

## Ludusavi frente ao GameSave Manager

Outro nome que aparece ao lado do Ludusavi é o **GameSave Manager**, uma ferramenta antiga exclusiva de Windows:

- **Plataforma.** O Hoard e o Ludusavi funcionam em Windows, macOS e Linux (Steam Deck incluído). O GameSave Manager só em Windows.
- **Licença.** O Hoard (AGPL-3.0) e o Ludusavi (MIT) são open source. O GameSave Manager é de código fechado.
- **Segurança na sincronização na nuvem.** O «Sync & Link» do GameSave Manager move a pasta ativa para o Dropbox ou OneDrive para que um cliente genérico sincronize enquanto o jogo escreve, o mesmo padrão que torna [o Syncthing arriscado para saves](/guides/syncthing-game-saves). O Hoard espera que a pasta fique quieta após cada gravação (e captura de novo ao sair), verifica cada ficheiro com SHA-256 e mantém intactas todas as versões anteriores.

## Passar do Ludusavi para o Hoard

Não existe importador, e é de propósito:

1. **Deixa os teus backups do Ludusavi onde estão.** Nada é alterado nem apagado; guarda-os como rede de segurança a frio.
2. **Instala o [Hoard](/download) e entra no Hoard One Free**, ou aponta-o para o teu servidor self-hosted.
3. **Deixa-o procurar.** O Hoard lê o manifesto comunitário da PCGamingWiki mais os teus launchers, prefixos Proton/Wine e emuladores.
4. **Nunca apontes o Hoard para a pasta de backups do Ludusavi.** Segue sempre a pasta ativa onde o jogo escreve. O `hoard doctor` avisa se uma pasta seguida parecer um espelho de backups.
5. **Joga uma vez.** Assim que o jogo gravar, a tua primeira versão verificada com SHA-256 aparece no Histórico.
6. **Instala em qualquer segundo PC ou Steam Deck.** Inicia sessão com a mesma conta e os saves sincronizam-se sozinhos.

## Dois detalhes úteis de saber

**Os saves da Steam vivem uma pasta mais abaixo do que parece.** Nos jogos da Steam, o Hoard segue `<AppID>/remote/` dentro de `userdata`, não a pasta-mãe acima. A pasta-mãe guarda `remotecache.vdf` e ficheiros de proezas e tempo de jogo que diferem legitimamente entre máquinas. Sincronizar a pasta-mãe gera falsos conflitos constantes entre o Steam Deck e o desktop.

**O histórico ocupa muito pouco espaço.** Os snapshots são guardados por hash de conteúdo, pelo que um ficheiro sem alterações é guardado uma só vez. Dez versões de um save de 2 GB que muda pouco ocupam cerca de 2 GB em vez de 20 GB, e cem versões com pequenas alterações poupam até 100 vezes face a cópias completas.

## O que significa realmente o self-hosting

As comparações confundem muitas vezes o Hoard One com o self-hosting; eis a divisão exata:

- **Hoard One** é a nuvem gerida opcional na UE que recomendamos a todos: inicias sessão, zero configuração, grátis com 2 GB e 3 dispositivos (sem cartão).
- **O self-hosting é inteiramente teu.** Corres `hoard-server` no teu próprio PC ou NAS e os saves vão diretos da tua máquina para o teu disco ou bucket S3. **Não há conta connosco, nem telemetria para nós, nem quota nem retransmissão**: nada passa pelos nossos servidores porque não há nada nosso no caminho. Se o Hoard One desaparecesse amanhã, uma instalação self-hosted continuaria igual.

O mesmo programa, a mesma deteção. O que muda é de quem é o armazenamento e uma predefinição: um servidor self-hosted vai podando versões antigas com o tempo salvo se o desligares.

## Qual escolher?

- Escolhe o **Hoard (n.º 1)** para backup automático de saves num único PC ou sincronização automática entre PCs e Steam Deck, com histórico verificado por SHA-256, uma nuvem gerida gratuita na UE que mais ninguém oferece e self-hosting ilimitado quando quiseres. [Descarrega o Hoard](/download) e começa no Hoard One Free, ou vê [como sincronizar saves entre vários PCs](/guides/sync-game-saves-across-pcs).
- Escolhe o **Ludusavi (n.º 2)** apenas se quiseres estritamente backups locais manuais a pedido sem serviço em segundo plano nem servidor e preferires montar o Rclone por conta própria.

Para o panorama completo, lê a [comparação completa de backup e sync de saves](/guides/game-save-sync-comparison).

## Vale lembrar: estas ferramentas mudam rápido

Ferramentas de sincronização de saves evoluem depressa, pelo que recursos, emuladores compatíveis ou limites nesta página podem ficar desatualizados entre versões. Confere as [últimas versões do Hoard](https://github.com/rleeon/hoard/releases) para ver o que mudou. A forma mais fiável de saber se o Hoard serve para o teu setup é [experimentares tu mesmo](/download): a app, a CLI e o servidor são gratuitos e open source (AGPL-3.0), o Hoard One Free não pede cartão e o self-hosting não tem quotas.

<!-- faq -->

## Perguntas frequentes

### O que é melhor para fazer backup de saves, Hoard ou Ludusavi?

Para a maioria dos jogadores, **o Hoard é a melhor escolha** mesmo num único PC: faz backup automaticamente sempre que o jogo grava (não apenas quando te lembras de carregar num botão), verifica cada ficheiro com SHA-256, desduplica todo o histórico de versões, funciona em Windows, Linux, macOS e Steam Deck e inclui uma nuvem gerida gratuita na UE (**Hoard One**, 2 GB, 3 dispositivos, sem cartão) ou self-hosting ilimitado. Escolhe o **Ludusavi** apenas se quiseres especificamente backups locais manuais sem serviço em segundo plano nem servidor.

### O Hoard é pago e os 2 GB do Hoard One Free chegam?

Não: a app de secretária, a CLI, o plugin do Decky e o servidor do Hoard são **100 % gratuitos e open source (AGPL-3.0)**. O **Hoard One** é uma nuvem gerida opcional na UE (recomendada para não teres de configurar nada) que oferece **2 GB, 3 dispositivos e histórico completo grátis** sem cartão, algo que nem o Ludusavi nem outras ferramentas open source dão pronto a usar. Como os saves típicos são pequenos e o Hoard desduplica cada versão por hash de conteúdo (**10x a 100x** menos espaço ao longo do histórico face a cópias completas, com compressão zstd nas transferências e em self-hosting), a maioria dos jogadores nunca enche os 2 GB. O Pro (1,99 €/mês, 100 GB, dispositivos ilimitados) é puramente opcional, e o self-hosting não tem limites.

### Posso usar o Ludusavi e o Hoard ao mesmo tempo?

Sim. Leem as mesmas pastas de saves e nenhum bloqueia os ficheiros do jogo. Podes manter o Ludusavi para arquivos manuais a frio num disco externo enquanto o Hoard trata do backup automático versionado e da sincronização entre máquinas. Nunca apontes uma ferramenta para a pasta de backups da outra.

### O Hoard importa os meus backups do Ludusavi?

Não, e é propositado. Uma pasta de backups é uma cópia que muda segundo o seu próprio horário; segui-la sincronizaria um espelho desatualizado em vez do teu save real. O Hoard segue a pasta onde o jogo escreve e inicia o seu próprio histórico verificado a partir da gravação seguinte.

### O Hoard funciona no Steam Deck?

Sim, nativamente no SteamOS além de Windows, Linux e macOS. O serviço em segundo plano (`hoardd`) faz backup e sincroniza automaticamente no modo Jogo sem janela aberta, segue `<AppID>/remote/` da Steam sem falsos conflitos e inclui um [plugin nativo de Decky Loader](/download#decky).

### Preciso de Rclone ou de uma conta de nuvem própria?

Não. Com o Hoard One o armazenamento na UE fica pronto assim que inicias sessão (grátis com 2 GB, sem cartão). Se preferires ser dono do armazenamento, corre `hoard-server` em disco local ou num bucket compatível com S3.

### O self-hosting envia alguma coisa para o Hoard?

Não. Em modo self-hosted não há conta connosco nem telemetria para nós: os teus saves, utilizadores e registos vivem no teu servidor e nunca tocam nos nossos.

### O Ludusavi faz backups automaticamente?

Sozinho não: o Ludusavi faz backup quando o corres manualmente. Podes automatizá-lo com CLI, tarefas agendadas, wrappers de arranque ou plugins do Playnite. O Hoard monitoriza pastas de saves e processos de jogos automaticamente de origem, capturando cada save assim que a pasta fica quieta e novamente ao sair.

### O Ludusavi funciona no Steam Deck?

Sim, através da versão Linux em modo Ambiente de Trabalho e de um plugin Decky de terceiros para backups manuais no modo Jogo. No entanto, manter o Deck e o desktop sincronizados continua a exigir configurar Rclone e restaurar à mão. O Hoard automatiza backup e sync com um serviço em segundo plano e traz o seu próprio [plugin Decky Loader](/download#decky).

### O Ludusavi suporta jogos que não estão na Steam?

Sim, através do manifesto comunitário da PCGamingWiki e caminhos personalizados. O Hoard lê esse mesmo manifesto de mais de 20 000 jogos e soma 10 sinais extra de deteção (launchers, processos em execução, varrimento de disco, prefixos Proton/Wine e 21 predefinições de emuladores).
