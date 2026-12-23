---
title: "Alternativa ao Steam Cloud: sincronize todos os seus jogos"
description: "O Steam Cloud deixa muitos jogos de fora e não guarda histórico. Sincronize e faça backup de qualquer launcher entre PCs e Steam Deck, com versões."
order: 7
updated: 2026-12-23
---

A Steam Cloud faz muito bem o trabalho estreito que faz, e a maioria das pessoas só descobre os limites dela no dia em que perde alguma coisa. Este guia explica onde estão esses limites e o que fazer com os jogos que ficam de fora.

## O que a Steam Cloud realmente cobre

A Steam Cloud sincroniza a pasta de um jogo quando **o desenvolvedor a configurou**: ou declarando que arquivos sincronizar, ou chamando a API da Steam de dentro do jogo. É todo o modelo, e daí saem três consequências:

- Só funciona com jogos comprados e lançados pela Steam.
- Se funciona ou não é decisão do desenvolvedor, jogo a jogo, e às vezes por plataforma.
- Cada jogo tem a sua própria cota de espaço, definida por esse desenvolvedor.

Quando funciona é invisível e excelente: fecha o jogo em um PC, abre em outro, e o progresso está lá.

## Onde deixa você exposto

- **Tudo o que não seja um jogo da Steam.** GOG, Epic, itch, Battle.net, o app da Xbox, emuladores, tudo o que você instalou à mão. A Steam nem sabe que existem.
- **Jogos da Steam onde nunca foi ativada.** Muitos títulos, sobretudo antigos ou pequenos, simplesmente não a têm. A página da loja di-lo, mas ninguém verifica antes de começar uma campanha de 60 horas.
- **Não há volta atrás.** É o ponto grande. A Steam guarda o estado atual do save, não o seu histórico. Se o arquivo se corrompe, se um mod acaba com o seu mundo, ou se você escreve por cima de um save bom com um mau, a cópia na nuvem já é a má. Você pode ver os arquivos que a Steam guarda de um jogo, mas não há versão anterior para restaurar.
- **A janela de conflito.** Quando a Steam acha que o local e o remoto divergem, pede a você para escolher com pouco mais do que duas datas à frente. Escolha errado e a outra cópia desapareceu.

## O que o Hoard acrescenta

O Hoard vigia a pasta onde o jogo realmente escreve e captura uma **versão nova sempre que o jogo salva**:

- **Não importa de onde veio o jogo.** Steam, GOG, Epic, itch, emuladores ou uma pasta que você apontar à mão.
- **Todas as versões ficam guardadas**, por isso recuperar de um save corrompido ou de uma má decisão são dois cliques e não uma campanha perdida.
- **Sincroniza entre as suas máquinas** da mesma forma, Steam Deck e desktop incluídos.
- **Nada é destruído em silêncio.** O save substituído é capturado primeiro, por isso até uma restauração errada é reversível.

Prefere que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando você pedir? [Escolha quando o Hoard faz backup](/guides/back-up-game-saves#escolha-quando-o-hoard-faz-backup).

Os snapshots são guardados por hash de conteúdo, por isso dez versões de um save de 2 GB que muda pouco entre sessões ocupam cerca de 2 GB e não 20, e é isso que torna prático manter o histórico inteiro.

## Usar os dois ao mesmo tempo

Não se atropelam, e não tem que escolher. Em um jogo da Steam com suporte de nuvem, deixe a Steam sincronizar o que já sincroniza; o que o Hoard acrescenta aí é o histórico, exatamente aquilo que a Steam não guarda. Para todo o resto, é o Hoard que também trata da sincronização.

Um detalhe que conta se você tem um Steam Deck além do desktop: o Hoard segue `<AppID>/remote/` dentro de `userdata`, e não a pasta acima, porque a de cima guarda `remotecache.vdf` e arquivos de conquistas e tempo de jogo próprios de cada máquina. É a distinção que uma sincronização caseira falha com mais frequência, e a razão pela qual essas montagens parecem entrar em conflito a cada inicialização.

## Quando a Steam Cloud basta

É bom dizer isso com clareza: se todos os jogos a que você joga são da Steam e com suporte de nuvem, joga em um só PC e nunca precisou desfazer um save, a Steam Cloud já faz o trabalho e não precisa de mais nada. O que justifica usar também o Hoard é o histórico de versões, os jogos de fora da Steam e as máquinas onde a Steam Cloud não chega.

## Sem a nuvem de ninguém

Se o que atrai você é não depender de plataforma nenhuma, o Hoard pode rodar inteiramente no seu hardware: `hoard-server` em um PC ou em um NAS, e os seus saves vão da sua máquina para o seu disco. **Não há conta conosco, nem telemetria para nós, nem retransmissão**: não passa nada pelos nossos servidores, porque não há nada nosso no caminho. Veja [como hospedar o Hoard você mesmo](/guides/self-host-hoard).

O mesmo programa, a mesma detecção. O que muda é de quem é o armazenamento, e uma predefinição: um servidor self-hosted vai removendo aos poucos as versões antigas com o tempo, a não ser que você o desligue.

## Vale lembrar: essas ferramentas mudam rápido

Ferramentas de sincronização de saves evoluem depressa, então recursos, emuladores compatíveis ou limites nesta página podem ficar desatualizados entre versões. Confira as [últimas versões do Hoard](https://github.com/rleeon/hoard/releases) para ver o que mudou. O jeito mais confiável de saber se o Hoard serve para o seu setup é [testar por conta própria](/download): o app, a CLI e o servidor são gratuitos e open source (AGPL-3.0), o Hoard One Free não pede cartão e o self-hosting não tem cotas.

<!-- faq -->

## Perguntas frequentes

### O Hoard substitui a Steam Cloud?

Não tem que substituir. A Steam Cloud mantém o seu save atual sincronizado nos jogos que a suportam; o Hoard acrescenta o histórico de versões e cobre os jogos que não. Ter os dois é o normal.

### A Steam Cloud consegue voltar a um save mais antigo?

Não. A Steam guarda o estado atual dos arquivos, não o histórico deles. Assim que um save mau sincroniza, é esse que está na nuvem. Para voltar atrás é preciso uma ferramenta com versões.

### Por que nem todos os meus jogos da Steam sincronizam?

Porque quem a ativa é o desenvolvedor, jogo a jogo e às vezes por plataforma. A página do jogo na loja indica a Steam Cloud entre os recursos quando é suportada — e muitos títulos simplesmente não são.

### O Hoard funciona com jogos que não são da Steam?

Sim, e é boa parte do sentido. Localiza os saves através de um banco de dados comunitário que cobre mais de 20.000 títulos, de qualquer loja, e para o que for incomum pode apontar a pasta à mão.

### Ter os dois rodando provoca conflitos?

Não. O Hoard captura uma versão depois de o jogo acabar de escrever e de a pasta ficar quieta, e nunca escreve por cima sem capturar primeiro aquilo que substitui.

### Posso manter os meus saves fora das duas nuvens?

Sim. Hospede o servidor você mesmo e os seus saves nunca saem de hardware seu, sem conta conosco e sem telemetria para nenhum lugar.
