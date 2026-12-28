---
title: "Dolphin na nuvem: sincronize GameCube e Wii (PC e Deck)"
description: "O Dolphin não tem saves na nuvem. Sincronize GameCube e Wii entre PC e Steam Deck automaticamente, com histórico: caminhos, cartões e armadilhas."
order: 17
updated: 2026-12-28
---

O Dolphin não sincroniza saves entre máquinas: os seus memory cards de GameCube e o seu Wii emulado vivem em uma pasta de um só PC. O Hoard os sincroniza automaticamente. Sempre que o Dolphin salva, faz backup dos seus saves de GameCube e Wii, baixa nos seus outros PCs e no seu Steam Deck, e guarda todas as versões para que você possa sempre voltar atrás.

## Onde o Dolphin guarda os seus saves

Tudo vive na pasta de usuário do Dolphin. A forma mais rápida de a encontrar é **File → Open User Folder** dentro do Dolphin. Lá dentro:

- `GC` tem os memory cards de GameCube.
- `Wii` é a memória interna do Wii emulado, com os saves.
- `StateSaves` tem os estados.

Onde fica essa pasta:

- **Windows:** `Documents\Dolphin Emulator`. As instalações mais recentes podem usar `%APPDATA%\Dolphin Emulator`, e uma instalação portátil tem uma pasta `User` ao lado de `Dolphin.exe`.
- **Linux:** `~/.local/share/dolphin-emu`.
- **Steam Deck** (o Flatpak da Discover): `~/.var/app/org.DolphinEmu.dolphin-emu/data/dolphin-emu`.
- **Mac:** `~/Library/Application Support/Dolphin`.

O Hoard encontra sozinho as pastas de `Documents`, Linux e Steam Deck. Para `%APPDATA%`, uma instalação portátil ou um Mac, aponte uma vez para as pastas `GC` e `Wii`.

## GameCube: arquivos de cartão ou pastas GCI

Em **Options → Configuration → GameCube**, cada slot de memory card pode ser uma de duas coisas:

- **Um arquivo de cartão**, uma imagem em bruto como `MemoryCardA.USA.raw` com os saves de todos os jogos. Cada gravação reescreve o arquivo inteiro.
- **Uma pasta GCI**, onde cada save é o seu próprio arquivo `.gci`, em uma pasta como `GC/USA/Card A`. Só é novo o save que mudou, por isso as versões ficam leves e fáceis de ler.

Para sincronizar, as pastas GCI combinam melhor. Seja como for, **use a mesma configuração em todas as máquinas**: um arquivo de cartão em um PC e uma pasta GCI no outro faz com que cada um veja um cartão vazio. Se você precisar passar saves de um tipo para o outro, o **Tools → Memory Card Manager** do Dolphin importa e exporta arquivos `.gci`.

Os cartões também são separados **por região** (USA, EUR, JAP). Uma cópia PAL e uma NTSC do mesmo jogo não veem os saves uma da outra, por isso use a mesma imagem de disco em todo lugar.

## Wii: a memória do console emulado

Os saves do Wii vivem dentro da pasta `Wii`, em `Wii/title/00010000/<ID do jogo>/data` para os jogos em disco. Essa pasta é toda a memória do console emulado: saves, Miis, configurações do sistema e os canais que você tenha instalado. O Hoard copia só os saves, cada jogo separado, então restaurar um não mexe nos outros nem nas configurações do console. Antes de confirmar, o Hoard mostra o que vai mudar, e os seus arquivos atuais são guardados primeiro.

Se você só quiser passar um save do Wii à mão, o Dolphin consegue exportá-lo: clique com o botão direito no jogo da lista e escolha **Export Wii Save**.

## Como funciona a sincronização no dia a dia

Você joga no desktop. A cada save, o Hoard espera que as pastas fiquem paradas e envia a versão nova, e quando você fecha o Dolphin envia o que faltava. Mais tarde você pega o Steam Deck; assim que fica online, o Hoard baixa os saves mais recentes. Feche o Dolphin no Deck e acontece o mesmo no sentido contrário. Nenhuma das máquinas tem que estar ligada ao mesmo tempo que a outra. Prefere que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando você pedir? [Escolha quando o Hoard faz backup](/guides/back-up-game-saves#escolha-quando-o-hoard-faz-backup).

## Armadilhas que convém conhecer

- **Feche o Dolphin, não só o jogo.** A última escrita pode acontecer ao sair, e o Hoard nunca troca um save enquanto o emulador está aberto. Em um Deck, suspender não conta como fechar.
- **Os estados são frágeis.** Os estados do Dolphin quebram muitas vezes entre versões do Dolphin. O Hoard sincroniza os saves de verdade; se você também quiser `StateSaves`, acrescente-a como elemento próprio e mantenha o Dolphin na mesma versão em todo lugar.
- **Caminhos personalizados.** Se você mudou a raiz da NAND do Wii ou o caminho das pastas GCI em **Options → Configuration → Paths**, aponte o Hoard para essas pastas.

## Configurar

1. Instale o Hoard em cada máquina e entre com a mesma conta.
2. Abra a **Coleção** e veja se o Dolphin está lá. Se não estiver, adicione-o em **Configurações → Detecção → Monitorar manualmente**, em **Emulador**, como duas entradas: Dolphin para GameCube e Dolphin (Wii) para Wii.
3. Use a mesma configuração de cartão e a mesma região em todas as máquinas.
4. Jogue, feche o Dolphin e continue na outra máquina.

Prefere que fique em casa? Rode o `hoard-server` no seu PC ou NAS e aponte todas as máquinas para ele. Sem conta conosco, sem telemetria para nós, nada passando pelos nossos servidores. Veja [como hospedar o Hoard você mesmo](/guides/self-host-hoard). Para os outros emuladores, veja [saves de emuladores](/guides/back-up-emulator-saves).

<!-- faq -->

## Perguntas frequentes

### O Dolphin tem saves na nuvem?

Não. O Dolphin guarda os saves em uma pasta local e deixa a sincronização com você. O Hoard é uma forma de os sincronizar automaticamente, com histórico de versões por cima.

### Posso sincronizar o Dolphin entre um PC e um Steam Deck?

Sim. Instale o Hoard nos dois com a mesma conta. O Hoard sabe onde o Dolphin guarda os saves no Windows, no Linux e no Flatpak do Steam Deck, e os associa entre máquinas.

### Arquivo de cartão ou pasta GCI?

Para sincronizar, a pasta GCI: cada save é o seu próprio arquivo, por isso as versões são leves e mostram que jogo mudou. Seja qual for a sua escolha, use o mesmo em todas as máquinas.

### Também sincroniza os saves do Wii?

Sim. O Hoard encontra o save de cada jogo dentro da pasta `Wii` e faz backup e sincroniza cada um separado, como os cartões de GameCube.

### O Hoard sincroniza os estados do Dolphin?

Não por padrão, porque os estados quebram entre versões do Dolphin. Acrescente a pasta `StateSaves` à mão se você os quiser.

### Funciona com o Dolphin em Android?

Hoje não. O Hoard funciona em Windows, macOS, Linux e Steam Deck.
