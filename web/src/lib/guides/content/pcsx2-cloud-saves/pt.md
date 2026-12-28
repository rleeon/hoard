---
title: "PCSX2 na nuvem: sincronize memory cards PS2 (PC e Deck)"
description: "O PCSX2 não tem saves na nuvem. Sincronize os memory cards do PS2 entre PC e Steam Deck automaticamente, com histórico: caminhos, cartões de pasta e armadilhas."
order: 16
updated: 2026-12-28
---

O PCSX2 não sincroniza saves por conta própria: o seu progresso do PS2 vive em arquivos de memory card em uma só máquina, e a outra nunca sabe de nada. O Hoard os sincroniza automaticamente. Sempre que o PCSX2 escreve em um cartão, faz backup dos seus memory cards, baixa nos seus outros PCs e no seu Steam Deck, e guarda todas as versões para que um save mau nunca custe a você uma partida inteira.

## Onde o PCSX2 guarda os seus saves

O PCSX2 guarda como um PS2 de verdade: em memory cards. Por padrão há dois, `Mcd001.ps2` e `Mcd002.ps2`, de 8 MB cada, em uma pasta `memcards`. Um só cartão guarda os saves de todos os jogos que você jogou com ele.

- **Windows:** `Documents\PCSX2\memcards`. No modo portátil, a pasta fica ao lado do programa.
- **Linux:** `~/.config/PCSX2/memcards`.
- **Steam Deck** (o Flatpak da Discover): `~/.var/app/net.pcsx2.PCSX2/config/PCSX2/memcards`. Com o EmuDeck, o link em `~/Emulation/saves/pcsx2` aponta para uma destas.
- **Mac:** `~/Library/Application Support/PCSX2/memcards`.

No PCSX2, **Settings → Memory Cards** mostra a pasta que está usando de verdade e que cartão está em cada slot. O Hoard encontra sozinho as pastas do Windows, Linux e Steam Deck; em um Mac ou em uma instalação portátil, aponte uma vez para a pasta `memcards`.

## Cartões de arquivo e cartões de pasta

O PCSX2 consegue criar dois tipos de memory card, e ao sincronizar a escolha importa mais do que parece.

- **Um cartão de arquivo** (`.ps2`) é um só arquivo de 8 MB com os saves de todos os jogos. Salve em qualquer jogo e o arquivo inteiro muda, por isso cada nova versão são os 8 MB completos.
- **Um cartão de pasta** é uma pasta em vez de um arquivo, com cada save na sua subpasta. Salve em um jogo e só mudam os arquivos desse jogo, por isso as versões ficam leves e o histórico mostra que save mudou.

Você pode criar qualquer um deles em **Settings → Memory Cards**. Seja qual for a sua escolha, use **o mesmo tipo, os mesmos nomes e os mesmos slots** em todas as máquinas. Um cartão de arquivo no desktop e um de pasta no Deck são dois cartões diferentes, e cada máquina vai achar que o save da outra não existe.

## Como funciona a sincronização no dia a dia

Você joga no desktop. A cada save, o Hoard espera que os cartões deixem de mudar e envia a versão nova, e quando você fecha o PCSX2 envia o que faltava. Mais tarde você pega o Steam Deck. Assim que fica online, o Hoard baixa os cartões mais recentes, e quando você abre o PCSX2 o seu save está lá. Feche-o no Deck e acontece o mesmo no sentido contrário. Prefere que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando você pedir? [Escolha quando o Hoard faz backup](/guides/back-up-game-saves#escolha-quando-o-hoard-faz-backup).

Nenhuma das máquinas tem que estar ligada ao mesmo tempo. Os cartões esperam no servidor até a outra máquina os pedir.

## Armadilhas que convém conhecer

- **Feche o PCSX2, não só o jogo.** A última escrita pode acontecer ao sair, e o Hoard nunca troca um cartão enquanto o emulador está aberto. Em um Deck, suspender não conta como fechar.
- **Mesmo disco, mesma região.** As versões PAL e NTSC de um jogo têm números de série diferentes (SLES e SLUS, por exemplo) e não veem os saves uma da outra. Use a mesma imagem de disco em todo lugar.
- **Os estados são outra coisa.** Os estados (arquivos `.p2s` em `sstates`) são fotos do emulador e muitas vezes não carregam em outra versão do PCSX2. O Hoard sincroniza os memory cards; se você quiser que os estados também viajem, acrescente a pasta `sstates` como elemento próprio e mantenha o PCSX2 na mesma versão em todas as máquinas.
- **Uma versão é o cartão inteiro.** Restaurar uma versão anterior restaura o cartão inteiro como estava, com todos os jogos. O Hoard mostra o que vai mudar antes de confirmar, e o seu cartão atual é guardado primeiro, por isso uma restauração sempre pode ser desfeita.

## Configurar

1. Instale o Hoard em cada máquina e entre com a mesma conta.
2. Abra a **Coleção** e veja se o PCSX2 está lá. Se não estiver, adicione-o em **Configurações → Detecção → Monitorar manualmente**, em **Emulador**.
3. Confirme que todas as máquinas usam o mesmo tipo de cartão, os mesmos nomes e os mesmos slots.
4. Jogue, feche o PCSX2 e continue na outra máquina.

Prefere que fique em casa? Rode o `hoard-server` no seu PC ou NAS e aponte todas as máquinas para ele. Sem conta conosco, sem telemetria para nós, nada passando pelos nossos servidores. Veja [como hospedar o Hoard você mesmo](/guides/self-host-hoard). Para os outros emuladores, veja [saves de emuladores](/guides/back-up-emulator-saves).

<!-- faq -->

## Perguntas frequentes

### O PCSX2 tem saves na nuvem?

Não. O PCSX2 escreve os memory cards em uma pasta local e deixa a sincronização com você. O Hoard é uma forma de o fazer automaticamente, com histórico de versões por cima.

### Posso sincronizar o PCSX2 entre um PC e um Steam Deck?

Sim. Instale o Hoard nos dois com a mesma conta. O Hoard sabe onde o PCSX2 guarda os cartões no Windows e no Flatpak do Steam Deck, e os associa entre máquinas.

### Cartão de arquivo ou cartão de pasta?

Para sincronizar, o cartão de pasta encaixa melhor: só são enviados os saves que mudaram, e o histórico mostra que jogo mudou. Os dois funcionam, desde que todas as máquinas usem o mesmo.

### O Hoard sincroniza os estados do PCSX2?

Não por padrão, porque os estados quebram entre versões do PCSX2. Acrescente a pasta `sstates` à mão se você os quiser, e mantenha o PCSX2 na mesma versão em todo lugar.

### Restaurar uma versão antiga faz voltar todos os jogos do cartão?

Sim. Uma versão é o cartão inteiro. O Hoard mostra antes o que vai mudar, e guarda também como versão o cartão que você substitui.

### Funciona com emuladores de PS2 em Android?

Hoje não. O Hoard funciona em Windows, macOS, Linux e Steam Deck.
