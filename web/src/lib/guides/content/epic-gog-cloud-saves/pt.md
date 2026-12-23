---
title: "Saves na nuvem da Epic e GOG: o que cobrem e como sincronizar"
description: "A nuvem da Epic e da GOG só funciona para alguns jogos, só no seu launcher e sem histórico. O que cobre e como sincronizar o resto automaticamente."
order: 19.5
updated: 2026-12-23
---

Tanto a Epic como a GOG têm saves na nuvem, com as mesmas limitações do Steam: o desenvolvedor tem de os suportar jogo a jogo, só funcionam através do launcher da própria loja e guardam a última cópia em vez de um histórico. Aqui tem o que cada uma cobre, onde estão as falhas e como manter todos os seus jogos sincronizados entre os seus PCs e um Steam Deck, comprados onde forem.

## Epic Games Store

O launcher da Epic tem um interruptor de saves na nuvem nas configurações, e os jogos que os suportam sincronizam-se através dele quando você joga em outro PC. O suporte é jogo a jogo: o desenvolvedor tem de o implementar, e muitos jogos da loja nunca o fizeram.

No Linux e no Steam Deck não há launcher oficial da Epic. O Heroic consegue sincronizar a nuvem da Epic nos jogos que a suportam, mas você tem de a ativar jogo a jogo.

## GOG

O GOG Galaxy sincroniza os saves na nuvem dos jogos que incluem «Cloud saves» nas características da página da loja. Há duas limitações próprias da GOG:

- **Só através do Galaxy.** Os instaladores offline da GOG, a parte sem DRM que é o grande atrativo, não têm nuvem nenhuma. Jogue com o instalador e os seus saves ficam nesse PC.
- **Jogo a jogo e plataforma a plataforma.** Um jogo só se sincroniza entre as plataformas para as quais o desenvolvedor o preparou.

Tal como na Epic, o Heroic consegue sincronizar a nuvem da GOG no Linux e no Steam Deck se você a ativar jogo a jogo.

## Ubisoft, EA e as outras

O Ubisoft Connect e o app da EA têm saves na nuvem para muitos dos seus próprios jogos, cada um só dentro do seu launcher. Na Amazon Games e nas lojas mais pequenas varia de jogo para jogo.

## O que nenhuma faz

- **Histórico.** Todos os launchers guardam o save atual. Se um save se estraga e é sincronizado, o bom desaparece em todo lugar.
- **Entre lojas.** O mesmo jogo comprado no Steam para um PC e na GOG para outro tem duas nuvens separadas que nunca falam.
- **Tudo o que está fora do launcher.** Emuladores, instaladores sem DRM, jogos instalados à mão.
- **Jogos sem suporte.** Se o desenvolvedor não o implementou, o launcher não pode fazer nada.

## Sincronizar o resto

O Hoard trabalha por jogo, não por loja. Encontra a pasta de saves de cada jogo com um banco de dados comunitário que cobre milhares de títulos, venha o jogo de onde vier, faz backup dela automaticamente sempre que o jogo salva e a sincroniza com os seus outros PCs e o seu Steam Deck, guardando todas as versões. Prefere que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando você pedir? [Escolha quando o Hoard faz backup](/guides/back-up-game-saves#escolha-quando-o-hoard-faz-backup).

Isso cobre as falhas acima:

- **Qualquer launcher, ou nenhum.** Epic, GOG, Galaxy ou o instalador offline, o Heroic no Linux, um jogo que você descompactou em uma pasta.
- **Entre lojas.** A maioria dos jogos guarda no mesmo lugar seja qual for a loja que os vendeu, normalmente em `AppData` ou `Documents`, por isso uma instalação da GOG em um PC e uma do Steam em outro podem compartilhar um save. Alguns acrescentam uma pasta com o ID da conta ou mudam de nome consoante a loja; confirme antes de contar com isso.
- **Um histórico.** Cada gravação é uma versão para onde você pode voltar.

Onde a nuvem de um launcher já sincroniza um jogo, deixe-a continuar. O Hoard acrescenta o histórico e sincroniza todo o resto.

Se você prefere não usar a nuvem de ninguém, rode o `hoard-server` no seu PC ou NAS. Sem conta conosco, sem telemetria para nós, nada passando pelos nossos servidores. Veja [como hospedar o Hoard você mesmo](/guides/self-host-hoard).

<!-- faq -->

## Perguntas frequentes

### A Epic tem saves na nuvem?

Sim, nos jogos cujo desenvolvedor os implementou, através do launcher da Epic. Muitos jogos da loja não os suportam, e o launcher não guarda histórico de saves anteriores.

### A GOG tem saves na nuvem?

Sim, através do GOG Galaxy, nos jogos que o indicam na página da loja. Os instaladores offline não sincronizam nada.

### A Epic ou a GOG guardam versões antigas dos meus saves?

Não. As duas guardam só a última cópia. Para voltar a um save anterior precisa de um backup que guarde versões.

### Posso passar um save da versão da GOG para a do Steam?

Muitas vezes, sim: a maioria dos jogos guarda na mesma pasta seja qual for a loja. Alguns acrescentam uma pasta com o ID da conta ou usam outro nome de pasta, por isso confirma primeiro os caminhos.

### Os instaladores offline da GOG sincronizam os saves?

Não através da GOG, porque a nuvem dela só funciona no Galaxy. O Hoard os sincroniza como qualquer outro jogo, porque segue a pasta de saves e não o launcher.
