---
title: "Alternativa ao OpenSave: direto entre máquinas ou com um servidor seu"
description: "O OpenSave sincroniza ponto a ponto; o Hoard passa por um servidor, o nosso ou o seu, e guarda cada versão. Quando ganha cada abordagem."
order: 8
updated: 2026-12-23
---

As duas ferramentas resolvem o mesmo problema e discordam quanto à arquitetura, que é a única coisa que vale a pena comparar. Esta página põe os dois desenhos lado a lado, incluindo os casos em que o outro é a melhor resposta.

## A diferença de verdade: direto ou com servidor

**O OpenSave** é ponto a ponto. As suas máquinas falam diretamente umas com as outras e no meio não há nada. Sem conta e sem armazenamento a pagar, e opcionalmente pode espelhar uma cópia para uma nuvem que você já tenha.

**O Hoard** sincroniza através de um servidor. Esse servidor é o Hoard One, gerenciado por nós, ou o `hoard-server` rodando no seu PC ou no seu NAS. O seu save sobe sempre que o jogo o escreve, e desce quando outra máquina o pede. Prefere que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando você pedir? [Escolha quando o Hoard faz backup](/guides/back-up-game-saves#escolha-quando-o-hoard-faz-backup).

Todo o resto sai dessa única escolha.

## O que um servidor dá a você

- **A outra máquina não tem que estar ligada.** Você termina no desktop, o notebook fica fechado uma semana, e o save mais recente está esperando quando você o abre. O ponto a ponto precisa das duas pontas acordadas ao mesmo tempo: perfeito em uma mesa, chato com um console portátil que você pega duas vezes por mês.
- **Um histórico de versões, não só o último estado.** Cada gravação vira uma versão à qual pode voltar. É a parte que conta no dia em que um mod acaba com o seu mundo ou um save fica escrito pela metade: uma sincronização direta copia fielmente o arquivo corrompido para o outro PC.
- **Uma cópia que sobrevive ao hardware.** Os dois PCs morrerem na mesma casa não é um cenário exótico. Um save que só existiu nessas duas máquinas morre com elas.
- **Nada para preparar na rede.** Sem NAT para atravessar, sem porta para abrir, sem a condição de estarem os dois na mesma LAN.

## O que o ponto a ponto dá a você

Sendo justos com o outro lado:

- **Nunca há armazenamento a pagar.** Não há cota para esgotar porque não há depósito. O plano gratuito do Hoard One são 2 GB; acima disso você paga ou hospeda por conta própria.
- **Nada pelo meio, por desenho.** Se o objetivo é que um arquivo nunca toque no disco de terceiros, a transferência direta é a resposta mais curta possível.
- **Nada para manter.** Nenhum servidor de pé, nem sequer o seu.

Se você joga em dois desktops ambos ligados, nunca quer voltar atrás e prefere não pensar em armazenamento, esse desenho combina bem e o Hoard é mais maquinaria do que você precisa.

## A questão da privacidade, com precisão

É aqui que as comparações ao Hoard costumam falhar, por isso sejamos exatos: há duas formas de o usar e são genuinamente diferentes.

- **O Hoard One** é a opção gerenciada, a que recomendamos a todos: você entra na sua conta e os saves ficam nos nossos servidores, na UE.
- **O self-hosting é inteiramente seu.** Roda o `hoard-server` no seu PC ou NAS e os saves vão da sua máquina para o seu disco. **Não há conta conosco, nem telemetria para nós, nem cota, nem retransmissão**: não passa nada pelos nossos servidores, porque não há nada nosso no caminho. Não vemos um save, o nome de um jogo ou um email, porque nada disso nos chega. Se o Hoard One fechasse amanhã, uma instalação self-hosted continuaria igual.

Ou seja, "servidor" não significa "o computador de outra pessoa" a não ser que você escolha. Um Hoard self-hosted mantém os saves em hardware seu, tal como uma transferência direta, e ainda dá a você o histórico e o caso da máquina desligada.

## Detecção e cobertura

Ambas as ferramentas encontram automaticamente os saves de um catálogo grande. O Hoard lê o mesmo manifesto comunitário de localizações que o ecossistema open source compartilha, com mais de 20.000 títulos, e soma as bibliotecas da Steam, os processos em execução e uma varredura do disco. Nos jogos da Steam segue `<AppID>/remote/` dentro de `userdata` e não a pasta acima, porque a de cima guarda `remotecache.vdf` e arquivos de conquistas e tempo de jogo próprios de cada máquina: sincronizá-los é ver um conflito a cada inicialização. Para o que for incomum, aponte a pasta para ele.

## Qual deve usar?

- **Ponto a ponto** se as suas máquinas estão ligadas ao mesmo tempo, não quer armazenamento na equação e o último save é tudo o que alguma vez precisou.
- **O Hoard** se você quer um histórico ao qual voltar, uma máquina que possa estar desligada uma semana e uma cópia que sobreviva aos dois PCs — com a escolha entre a nossa nuvem e seu próprio servidor.

Há uma [comparação de todas as ferramentas de sincronização](/guides/game-save-sync-comparison) para o panorama completo, e uma [comparação com o Ludusavi](/guides/ludusavi-alternative) para o lado das cópias locais.

## Vale lembrar: essas ferramentas mudam rápido

Ferramentas de sincronização de saves evoluem depressa, então recursos, emuladores compatíveis ou limites nesta página podem ficar desatualizados entre versões. Confira as [últimas versões do Hoard](https://github.com/rleeon/hoard/releases) para ver o que mudou. O jeito mais confiável de saber se o Hoard serve para o seu setup é [testar por conta própria](/download): o app, a CLI e o servidor são gratuitos e open source (AGPL-3.0), o Hoard One Free não pede cartão e o self-hosting não tem cotas.

<!-- faq -->

## Perguntas frequentes

### O Hoard precisa de conta?

Para o Hoard One sim, é a isso que a sincronização está ligada. Em self-hosted não há conta nenhuma conosco: o seu servidor tem os seus usuários e um token por dispositivo, e não saem da sua máquina.

### O Hoard funciona sem nuvem nenhuma?

Sim. Rode o `hoard-server` em um PC ou em um NAS e os seus saves vão da sua máquina para o seu disco, sem nada passando pelos nossos servidores.

### Os dois PCs têm que estar online ao mesmo tempo?

Não, e essa é a vantagem prática de sincronizar através de um servidor. O save sobe sempre que o jogo o escreve e desce quando a outra máquina o pedir.

### Uma transferência direta guarda histórico de versões?

Por si só não: copiar um arquivo para outra máquina dá a você o estado atual nas duas. O Hoard guarda cada gravação como uma versão, e é isso que torna possível voltar atrás a partir de um save corrompido.

### O Hoard também é open source?

Sim, AGPL-3.0, servidor incluído. O servidor self-hosted é feito a partir do mesmo código que nós corremos, não de uma edição reduzida.
