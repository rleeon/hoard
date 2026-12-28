---
title: "Backup e sync de saves de emuladores (RetroArch, Dolphin, PCSX2)"
description: "Backup e sincronização de saves de emuladores entre PC e Steam Deck: RetroArch, Dolphin, PCSX2, DuckStation e mais, com histórico e onde cada um salva."
order: 6
updated: 2026-12-28
---

Os saves de emulador perdem-se com facilidade: arquivos de save e save states vivem em pastas espalhadas, e uma reinstalação ou um PC novo podem apagar anos de progresso. O Hoard faz backup deles automaticamente e os mantém sincronizados entre as suas máquinas, incluindo o Steam Deck.

## Emuladores com que o Hoard funciona

O Hoard trata os arquivos de save habituais dos emuladores (`.srm`, `.sav`, memory cards, pastas de save por jogo) e os save states. Sabe de fábrica onde estes emuladores guardam:

- **Sony:** PCSX2 (PS2), DuckStation (PS1), PPSSPP (PSP), RPCS3 (PS3), shadPS4 (PS4), Vita3K (PS Vita)
- **Nintendo:** Dolphin (GameCube / Wii), Cemu (Wii U), Ryujinx, yuzu, Eden, Suyu, Citron e Sudachi (Switch), Citra / Azahar (3DS), Project64 (N64)
- **Outros:** RetroArch (multissistema), xemu (Xbox), Flycast (Dreamcast)

O mGBA (GBA) e o melonDS (DS) também são reconhecidos, mas guardam os saves ao lado da ROM, por isso essa pasta você adiciona uma vez.

Como o Hoard combina o manifesto comunitário da PCGamingWiki (mais de 20 000 jogos) com 21 predefinições integradas de emuladores, a maioria dos caminhos é detectada automaticamente. Para qualquer caminho personalizado, pode apontar o Hoard para uma pasta à mão.

## Configurar backups de saves de emulador

1. **Instale o Hoard** para Windows, macOS ou Linux e entre na sua conta.
2. Abra a **Coleção** e veja se o seu emulador está lá. Se não estiver, ou se você mudou a pasta dele, adicione-o em **Configurações → Detecção → Monitorar manualmente**, em **Emulador**. Quando um emulador guarda todos os jogos em uma só pasta, **Configurações → Detecção → Analisar uma pasta** a divide e cada jogo passa a ter as próprias versões.
3. Mantenha o **modo automático** ligado. O Hoard faz backup sempre que o emulador salva, e outra vez quando você sai, e guarda um histórico versionado.
4. Instale o Hoard nos seus outros PCs com a mesma conta para sincronizar esses saves em todo lugar — veja [como sincronizar saves entre PCs](/guides/sync-game-saves-across-pcs).

Prefere que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando você pedir? [Escolha quando o Hoard faz backup](/guides/back-up-game-saves#escolha-quando-o-hoard-faz-backup).

## Ludusavi para emuladores?

O Ludusavi só faz backups locais manuais de emuladores a menos que você monte Rclone e scripts por conta própria. O Hoard automatiza tudo de fábrica: snapshots automáticos sempre que o emulador salva, histórico desduplicado verificado com SHA-256 e sincronização entre PC e Steam Deck na nuvem UE gratuita (Hoard One, 2 GB, sem cartão) ou em self-hosting sem limites. Leia a [comparação completa Hoard vs Ludusavi](/guides/ludusavi-alternative).

## Saves na nuvem para cada emulador

Nenhum dos emuladores independentes abaixo sincroniza saves entre máquinas por conta própria: os saves são arquivos normais no seu disco. Isso é uma boa notícia, porque qualquer ferramenta que vigie a pasta certa consegue levá-los. Eis onde cada um os guarda. «Steam Deck» refere-se à versão Flatpak instalada a partir da loja Discover.

### Saves na nuvem do PCSX2 (PS2)

O PCSX2 escreve os memory cards (arquivos `.ps2`) em `memcards/`:

- Windows: `Documentos\PCSX2\memcards`
- Linux: `~/.config/PCSX2/memcards`
- Steam Deck: `~/.var/app/net.pcsx2.PCSX2/config/PCSX2/memcards`

Um memory card guarda os saves de todos os jogos que você jogou nela, por isso viaja como uma peça única: restaurar uma versão anterior volta o card inteiro, não um jogo só.

O guia completo, com cartões de arquivo e de pasta: [saves na nuvem para o PCSX2](/guides/pcsx2-cloud-saves).

### Saves na nuvem do Dolphin (GameCube e Wii)

Os saves de GameCube vivem em `GC/` (imagens de memory card ou uma pasta por card) e os de Wii na NAND emulada, em `Wii/`:

- Windows: `Documentos\Dolphin Emulator\GC` e `\Wii`
- Linux: `~/.local/share/dolphin-emu/GC` e `/Wii`
- Steam Deck: `~/.var/app/org.DolphinEmu.dolphin-emu/data/dolphin-emu/`

O guia completo, com pastas GCI e a memória do Wii: [saves na nuvem para o Dolphin](/guides/dolphin-cloud-saves).

### Saves na nuvem do DuckStation (PS1)

O DuckStation guarda os memory cards em `memcards/` e, por padrão, cria um card separado para cada jogo, o que encaixa muito bem na sincronização:

- Windows: `Documentos\DuckStation\memcards` (as versões recentes usam `%LOCALAPPDATA%\DuckStation\memcards`)
- Linux: `~/.local/share/duckstation/memcards`
- Steam Deck: `~/.var/app/org.duckstation.DuckStation/`, em `data/` ou `config/`

Guia completo com memory card por jogo vs compartilhado: [DuckStation na nuvem](/guides/duckstation-cloud-saves).

### Sincronizar saves do RetroArch

O RetroArch separa `saves/` (os saves dos jogos) de `states/` (os save states). O Hoard acompanha a pasta de saves; adicione `states/` como entrada própria se você joga com estados:

- Windows: `%APPDATA%\RetroArch`, ou junto a `retroarch.exe` em uma instalação portátil
- Linux: `~/.config/retroarch`
- Steam Deck: `~/.var/app/org.libretro.RetroArch/config/retroarch`, ou `~/Emulation/saves/retroarch` se você o configurou com o EmuDeck. Para um guia completo de EmuDeck com o plugin Decky do Hoard, veja [EmuDeck na nuvem](/guides/emudeck-cloud-saves).

O RetroArch tem ainda um Cloud Sync integrado que fala com um servidor WebDAV fornecido por você. É uma escolha razoável se você só usa o RetroArch e já tem WebDAV. O Hoard não precisa de WebDAV, guarda um histórico de versões para recuperar e cobre também os emuladores independentes.

### Saves na nuvem do PPSSPP (PSP)

Os saves vão para `PSP/SAVEDATA` e os estados para `PSP/PPSSPP_STATE`:

- Windows: `Documentos\PPSSPP\PSP\SAVEDATA`, ou `memstick\PSP\SAVEDATA` junto ao executável em uma instalação portátil
- Linux: `~/.config/ppsspp/PSP/SAVEDATA`
- Steam Deck: `~/.var/app/org.ppsspp.PPSSPP/config/ppsspp/PSP/SAVEDATA`

Não está aí no Windows? **Settings → System → PSP Memory Stick → Show Memory Stick folder** abre a que o PPSSPP está usando. Cada save é uma pasta própria dentro de `SAVEDATA`, por isso no Hoard cada um tem o seu histórico, e voltar atrás em um jogo não mexe nos outros.

### Saves na nuvem do RPCS3 (PS3)

Os saves vivem em `dev_hdd0/home/00000001/savedata`:

- Windows: dentro da pasta do RPCS3, ao lado de `rpcs3.exe`
- Linux: em `~/.config/rpcs3/`
- Steam Deck: `~/.var/app/net.rpcs3.RPCS3/config/rpcs3/`, ou `~/.config/rpcs3/` com o AppImage

`00000001` é o primeiro usuário do RPCS3. Se você criou um segundo, os saves dele estão na pasta com o número dele. Cada save é uma pasta que começa pelo ID do jogo, como `BLUS30443`, e o Hoard guarda um histórico separado para cada um.

### Emuladores de Switch: Ryujinx, yuzu, Eden, Suyu, Citron, Sudachi

O Ryujinx guarda os saves em `bis/user/save` (em `%APPDATA%\Ryujinx` ou `~/.config/Ryujinx`). A família yuzu usa `nand/user/save` dentro da sua própria pasta em `%APPDATA%` ou `~/.local/share`.

Há aqui uma armadilha. A árvore ao estilo yuzu é `save/<conta>/<perfil>/<id-do-jogo>/`, e o ID do perfil é gerado na primeira vez que o emulador inicia, por isso é diferente em cada instalação. Se você sincronizar a pasta `save/` inteira entre duas máquinas, cada uma fica com o perfil da outra ao lado do seu, e nenhum jogo vê o progresso do outro. O Hoard desce antes até à pasta de cada jogo, para que o mesmo título corresponda entre máquinas seja qual for o nome do perfil.

### Citra e Azahar (3DS)

Os saves estão bem fundo em `sdmc/Nintendo 3DS/<id0>/<id1>/title/…`, e `id0`/`id1` vêm das chaves do console emulado, por isso também mudam em cada instalação. O Hoard os trata como a árvore do Switch: uma entrada por jogo, emparelhada entre máquinas.

### O resto

- **Cemu (Wii U):** `mlc01/usr/save`, em `%APPDATA%\Cemu` ou `~/.local/share/Cemu`.
- **shadPS4 (PS4):** `savedata`, em `%APPDATA%\shadPS4` ou `~/.local/share/shadPS4`.
- **Vita3K (PS Vita):** `ux0/user/00/savedata` dentro da sua pasta de dados.
- **mGBA, melonDS e a maioria dos emuladores da era dos cartuchos:** um `.sav` junto à ROM, salvo se lhes disse outra coisa. Adicione à mão os saves da pasta das ROMs.

## Saves de emulador no Steam Deck

No Steam Deck os emuladores costumam vir em Flatpak, por isso as pastas ficam em `~/.var/app/<id>/` em vez dos habituais `~/.config` ou `~/.local/share`. O EmuDeck junta tudo em `~/Emulation/saves/`, uma pasta por emulador, e quase tudo o que está lá dentro são links para essas pastas do Flatpak. Se você adicionar uma à mão, escolha a que tem os saves, como `retroarch/saves`, e não `retroarch`: o Hoard não segue os links que encontra dentro de uma pasta.

O que conta em um portátil: o motor do Hoard roda como um serviço em segundo plano, por isso faz o backup no modo Jogo, enquanto você joga e quando você sai, sem nenhuma janela aberta. Pegue o Deck depois de uma sessão no PC e o save já lá está.

## Save e save state não são a mesma coisa

Vale a pena separá-los, porque comportam-se de forma diferente quando viajam:

- Um **save** (`.srm`, um memory card, uma pasta `SAVEDATA`) é o save do próprio jogo, escrito pelo console emulado. Passa entre máquinas e versões do emulador sem problemas.
- Um **save state** é uma cópia da memória do emulador. Está preso à build do emulador, muitas vezes ao core exato, por isso um estado criado em uma versão pode recusar-se a carregar em outra.

O Hoard faz backup dos dois. Só não se surpreenda se um estado de uma máquina atualizada não abrir em uma que ficou para trás: mantenha os emuladores na mesma versão e confie nos saves para o que importa.

## Um emulador, muitos jogos

Um emulador é um único processo que hospeda dezenas de títulos, e é isso que torna os seus saves incômodos para uma ferramenta que pensa em «o jogo que está rodando». O Hoard mantém os títulos separados em vez de tratar o emulador como um bloco único, por isso cada jogo tem o seu histórico em vez de um monte comum que muda sempre que você abre alguma coisa. Se um save se estragar, pode [voltar a uma versão anterior](/guides/restore-a-game-save).

## Saves de emulador sem passar pelos nossos servidores

Tudo isso funciona da mesma forma com seu próprio servidor: inicie o `hoard-server`, aponte o app para lá, e os seus saves vão da sua máquina para o seu disco. Sem conta conosco, sem telemetria para nós, nada passa pelos nossos servidores. Veja [como fazer self-host do Hoard](/guides/self-host-hoard).

## Dica

Os save states dependem de uma versão concreta do emulador. Mantenha os emuladores atualizados de forma coerente entre PCs para que um estado sincronizado carregue bem em todo lugar.

<!-- faq -->

## Perguntas frequentes

### O Hoard também faz backup das minhas ROMs?

Não. Acompanha pastas de saves, não arquivos de jogo. As ROMs são grandes, não mudam e já as tem: não há nada para versionar.

### O PCSX2, o Dolphin ou o DuckStation têm saves na nuvem integrados?

Não. Escrevem os saves em pastas locais e deixam a sincronização com você. Aponte uma ferramenta de sincronização às pastas acima e os saves acompanham você entre máquinas.

### O RetroArch tem sincronização na nuvem?

Sim, um Cloud Sync integrado que precisa de um servidor WebDAV que você gerencia ou aluga. O Hoard é a alternativa se você preferir não configurar WebDAV, quiser um histórico de versões para recuperar ou também jogar com emuladores independentes.

### Funciona em um Steam Deck no modo Jogo?

Sim. O motor roda como um serviço em segundo plano, por isso os saves são copiados enquanto você joga e quando você sai, sem janela aberta. As pastas de Flatpak e do EmuDeck funcionam como qualquer outra.

### O meu emulador é portátil. Funciona?

Sim. Adicione à mão a pasta junto ao executável e o Hoard a acompanha como qualquer outra localização de saves. É a configuração habitual nos consoles portáteis.

### Posso sincronizar save states entre dois PCs?

Você pode, e o Hoard faz isso. Se um estado carrega depende de os emuladores estarem na mesma versão nas duas máquinas, uma limitação do emulador e não da sincronização. Os saves não têm esse problema.

### Funciona com um emulador que não está na lista?

Quase de certeza. A detecção cobre os habituais automaticamente, e qualquer outro você adiciona apontando o Hoard para a sua pasta de saves.

### O self-host muda alguma coisa para os emuladores?

Não. A mesma detecção e a mesma sincronização que para qualquer outro jogo. A única predefinição diferente, um servidor self-hosted ir desbastando as versões antigas com o tempo, aplica-se a todos os jogos por igual e pode ser desligada.
