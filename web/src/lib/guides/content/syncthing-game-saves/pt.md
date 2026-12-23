---
title: "Syncthing para saves de jogos: o que funciona e o que quebra"
description: "O Syncthing é um ótimo sincronizador, mas os saves quebram três das suas premissas. O que dá errado, como contornar e quando usar uma ferramenta de saves."
order: 9
updated: 2026-12-23
---

O Syncthing é a resposta a que muita gente chega primeiro, e com razão: é gratuito, open source, ponto a ponto, e funciona. Mas os saves de jogos quebram três dos pressupostos em que se baseia um sincronizador genérico, e as falhas são silenciosas. Este guia é sobre o que dá errado de verdade, e sobre quando vale a pena usar algo que saiba o que é um save.

## Por que fica por aí

É software genuinamente bom. Sem conta, sem assinatura, os seus arquivos nunca ficam no disco de uma empresa, e sincroniza qualquer coisa: documentos, fotos, uma pasta de saves. Se você já o tem rodando para outras coisas, apontá-lo a uma pasta de saves custa trinta segundos. É um argumento real, e para certas montagens é o correto.

## As três coisas que quebram

**Sincroniza com o jogo aberto.** O Syncthing reage à alteração de um arquivo, que é o comportamento certo para um documento. Um jogo escreve o save no meio da sessão, às vezes em várias passagens, e um arquivo apanhado no meio da escrita propaga-se incompleto. A outra máquina fica com um save que o jogo pode recusar carregar.

**Os conflitos tornam-se arquivos, não decisões.** Quando ambas as máquinas mudam o mesmo save, o Syncthing faz o seguro e guarda os dois, renomeando um para `algo.sync-conflict-20260901-143022-ABCDEFG.sav`. Não se perde nada, mas o jogo não sabe o que é esse arquivo, e você fica comparando datas em um gerenciador de arquivos para decidir qual sessão de jogo manter. Repita umas quantas vezes e a pasta enche-se de arquivos de conflito que ninguém se atreve a apagar.

**O versionamento é por arquivo, não por sessão.** O Syncthing pode guardar cópias antigas em `.stversions`, e é melhor do que nada. Mas um save é muitas vezes vários arquivos que só fazem sentido juntos, e restaurar significa encontrar à mão a data certa de cada um. Não existe um "põe este jogo como estava na terça".

E um quarto ponto, específico da Steam: se você o apontar a `userdata/<UserID>/<AppID>/` em vez da pasta `remote/` lá dentro, também está sincronizando `remotecache.vdf` e arquivos de conquistas e tempo de jogo que **devem** ser diferentes entre máquinas. A partir daí cada inicialização parece um conflito mesmo sem nenhum save se ter mexido. É o motivo mais comum para uma montagem caseira entre Steam Deck e desktop parecer quebrada.

## O que você acaba por construir

Nada disto é insolúvel. As pessoas se viram com padrões de exclusão por jogo, uma política de versionamento, e o hábito de fechar o jogo e esperar antes de tocar no outro PC. Funciona, e é manutenção que vira sua para sempre: um jogo novo são caminhos novos, e o dia em que você esquece de esperar é o dia em que você descobre.

## O que faz em vez disso uma ferramenta que entende de saves

O Hoard captura **sempre que o jogo termina de escrever um save**, assim que a pasta fica quieta, por isso um snapshot nunca é um arquivo escrito pela metade. Cada captura é uma versão do save inteiro, e não de arquivos soltos, por isso restaurar é um clique e devolve tudo junto. Sabe que pasta é de que jogo — lê o mesmo manifesto comunitário de localizações que o ecossistema open source compartilha, com mais de 20.000 títulos — por isso não há caminhos para manter, e segue `<AppID>/remote/` em vez da pasta acima. Prefere que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando você pedir? [Escolha quando o Hoard faz backup](/guides/back-up-game-saves#escolha-quando-o-hoard-faz-backup).

## Quando o Syncthing é a melhor resposta

Sendo justos:

- **Já está usando**, e acrescentar uma pasta sai grátis.
- **Quer ponto a ponto sem servidor nenhum**, nem sequer o seu.
- **Sincroniza muito mais do que saves** e prefere uma só ferramenta para tudo.
- **Nunca volta atrás.** Se o último save é tudo o que alguma vez precisou, um histórico de versões é maquinaria que você não vai usar.

## Usar os dois

Convivem sem se atropelar, e é uma montagem razoável: o sincronizador genérico trata dos seus documentos e do resto, e das pastas de saves trata uma ferramenta que as perceba. A única regra é não apontar os dois à mesma pasta — dois programas escrevendo os mesmos arquivos é a forma de fabricar precisamente os conflitos que você queria evitar.

## Sem os nossos servidores também

Se parte do apelo é que nada passe pelo disco de uma empresa, o Hoard pode ser usado da mesma forma: `hoard-server` no seu PC ou NAS, e os seus saves vão da sua máquina para o seu disco. **Não há conta conosco, nem telemetria para nós, nem retransmissão**: não passa nada pelos nossos servidores, porque não há nada nosso no caminho. Veja [como hospedar o Hoard você mesmo](/guides/self-host-hoard).

O mesmo programa, a mesma detecção. O que muda é de quem é o armazenamento, e uma predefinição: um servidor self-hosted vai removendo aos poucos as versões antigas com o tempo, a não ser que você o desligue. Há também uma [comparação completa de todas as ferramentas de sincronização](/guides/game-save-sync-comparison).

## Vale lembrar: essas ferramentas mudam rápido

Ferramentas de sincronização de saves evoluem depressa, então recursos, emuladores compatíveis ou limites nesta página podem ficar desatualizados entre versões. Confira as [últimas versões do Hoard](https://github.com/rleeon/hoard/releases) para ver o que mudou. O jeito mais confiável de saber se o Hoard serve para o seu setup é [testar por conta própria](/download): o app, a CLI e o servidor são gratuitos e open source (AGPL-3.0), o Hoard One Free não pede cartão e o self-hosting não tem cotas.

<!-- faq -->

## Perguntas frequentes

### O Syncthing consegue sincronizar saves de jogos?

Consegue, e em casos simples faz isso bem. Os problemas começam com jogos que escrevem enquanto você joga, saves feitos de vários arquivos, e qualquer montagem em que as duas máquinas sejam editadas entre sincronizações.

### O que são os arquivos .sync-conflict na minha pasta de saves?

É o sincronizador guardando as duas versões depois de um conflito, em vez de escolher uma. Não se perde nada, mas o jogo não os consegue ler, e decidir qual ficar é trabalho manual de cada vez.

### Por que o meu save da Steam dá conflito a cada inicialização?

Quase sempre porque a pasta sincronizada é a que está acima de `remote/`. Contém `remotecache.vdf` e arquivos de conquistas e tempo de jogo que são legitimamente diferentes em cada máquina, por isso as duas pontas nunca coincidem.

### Tenho que fechar o jogo antes de sincronizar?

Com um sincronizador genérico, sim: é esse o hábito que evita saves escritos pela metade. Uma ferramenta que entende de saves espera sozinha que a pasta fique quieta.

### Posso continuar usando os dois?

Sim. Só não aponte os dois à mesma pasta, ou vão disputar os mesmos arquivos.
