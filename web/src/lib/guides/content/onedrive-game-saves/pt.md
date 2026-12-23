---
title: "OneDrive e os saves dos jogos: o que se estraga e como resolver"
description: "O OneDrive mudou os seus Documentos e agora os saves falham, desaparecem ou aparecem em dobro. Por que acontece, como resolver e uma forma melhor de sincronizar."
order: 15
updated: 2026-12-23
---

Em muitos PCs com Windows, o OneDrive faz backup da pasta `Documentos`, muitas vezes ativada durante a instalação sem ninguém perceber. Os jogos que guardam em `Documentos`, ou seja, quase tudo em `My Games`, seguem-na para dentro do OneDrive. E aí começam os problemas: saves que não são escritos, saves que têm que ser baixados antes de carregarem, e cópias com o nome do seu PC que o jogo nunca lê. Veja por que acontece e como resolver.

## Como os seus saves foram parar ao OneDrive

O backup de pastas do OneDrive move `Documentos`, `Área de Trabalho` e `Imagens` para `C:\Users\<seu usuário>\OneDrive\...`. Os jogos perguntam ao Windows onde está `Documentos`, por isso seguem-na sem dizer nada. Para confirmar, clique com o botão direito em `Documentos` e abra **Propriedades → Local**: se o caminho tiver `OneDrive`, os seus saves estão lá dentro.

A `AppData` e a `Saved Games` não fazem parte dessa cópia, por isso os jogos que guardam aí não são afetados.

## O que dá errado

- **Escritas que chocam.** O OneDrive envia os arquivos assim que mudam. Um jogo que escreve o save no mesmo instante pode encontrar o arquivo em uso.
- **Saves só online.** O OneDrive pode liberar espaço guardando arquivos só na nuvem (o ícone da nuvem). O jogo tem então de baixar o save antes de o carregar, e offline não há nada para carregar.
- **Cópias em conflito.** Você usa o OneDrive em dois PCs com a mesma conta e os dois sincronizam o mesmo `My Games`. Jogue nos dois antes de um pegar o outro e o OneDrive guarda as duas versões, mudando o nome de uma para incluir o nome do PC. O jogo ignora esse arquivo.
- **Espaço.** O plano gratuito tem 5 GB, e alguns jogos também põem mods, caches ou gravações em `Documentos`.
- **Nenhuma noção de sessão de jogo.** O OneDrive sincroniza arquivo a arquivo, no meio do jogo, e guarda versões de cada arquivo em separado em vez do save inteiro.

## Como resolver

### Rápido: manter os saves no dispositivo

Clique com o botão direito em `Documentos\My Games` (ou na pasta do jogo) e escolha **Sempre manter neste dispositivo**. Isso acaba com o problema dos arquivos só online. Não impede o OneDrive de sincronizar enquanto você joga.

### Limpo: deixar de fazer backup dos Documentos

No OneDrive, abra **Configurações → Sincronizar e fazer backup → Gerenciar backup** e desative `Documentos`. O Windows volta a apontar `Documentos` para a pasta local, mas os arquivos que já foram copiados ficam na pasta do OneDrive. Antes de desativar, marque-os como **Sempre manter neste dispositivo** para que estejam mesmo no disco. Depois, com os jogos fechados, mova as pastas dos jogos de volta para os `Documentos` locais, senão os jogos começam do zero.

## Uma divisão melhor

O OneDrive é bom com documentos. Os saves precisam de outra coisa: um backup feito só quando o jogo acabou de escrever, versões do save inteiro em vez de arquivos soltos, e sincronização com os seus outros PCs e com um Steam Deck.

É isso que o Hoard faz. Encontra os seus saves quer `Documentos` esteja no OneDrive quer não, porque pergunta ao Windows onde a pasta está de fato. Faz backup deles automaticamente sempre que o jogo salva, guarda todas as versões e os sincroniza com as suas outras máquinas. Prefere que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando você pedir? [Escolha quando o Hoard faz backup](/guides/back-up-game-saves#escolha-quando-o-hoard-faz-backup).

Uma regra: a sincronização entre PCs deve ficar a cargo de uma só ferramenta. Se o OneDrive faz cópia de `Documentos` em vários PCs de jogo com a mesma conta, já está sincronizando esses saves entre eles. Desative a cópia de `Documentos` nesses PCs e deixe os saves com o Hoard.

Prefere nada de nuvem? Rode o `hoard-server` no seu PC ou NAS: sem conta conosco, sem telemetria para nós, nada passando pelos nossos servidores. Veja [como hospedar o Hoard você mesmo](/guides/self-host-hoard).

<!-- faq -->

## Perguntas frequentes

### Devo deixar o OneDrive fazer backup dos meus saves?

Em um só PC, como cópia, é melhor do que nada. Como forma de sincronizar saves entre PCs cria conflitos, porque não sabe quando um jogo está aberto.

### Desativei a cópia e os meus saves desapareceram. Onde estão?

Continuam na pasta do OneDrive: `C:\Users\<seu usuário>\OneDrive\Documents\My Games`. Feche os jogos e mova-os de volta para os `Documentos` locais.

### O que são os arquivos de save com o nome do meu PC?

Cópias em conflito do OneDrive. Dois PCs alteraram o mesmo arquivo antes de sincronizarem, e o OneDrive guardou os dois. Descubra qual é o mais recente, dê a ele o nome original e coloque o outro de lado.

### O OneDrive pode me devolver um save mais antigo?

Às vezes. Em onedrive.com, clique com o botão direito no arquivo e escolha **Histórico de versões**. Funciona arquivo a arquivo e só durante um tempo limitado. Veja [como recuperar um save corrompido](/guides/recover-corrupted-game-save).

### O Hoard funciona se a minha pasta Documentos estiver no OneDrive?

Sim. O Hoard lê onde o Windows diz que está `Documentos`, por isso encontra os saves em qualquer dos dois lugares.
