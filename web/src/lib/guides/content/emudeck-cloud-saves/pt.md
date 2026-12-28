---
title: "EmuDeck na nuvem: sincronize emuladores (Deck e PC)"
description: "Sincronize saves do EmuDeck entre Steam Deck e PC automaticamente com histórico: pastas ~/Emulation/saves, plugin Decky do Hoard e configuração."
order: 14.5
updated: 2026-12-28
---

O EmuDeck configura seus emuladores no Steam Deck e reúne as pastas de save em `~/Emulation/saves/`, mas manter tudo sincronizado com um PC Windows ou Linux — com histórico de versões caso um memory card corrompa — é outro trabalho. O [Hoard](/download) faz backup e sincroniza seus emuladores do EmuDeck automaticamente em segundo plano no Modo Jogo, traz um [plugin para Decky Loader](/download#decky) e conecta as pastas do Steam Deck direto aos mesmos emuladores no seu PC.

## Como o EmuDeck organiza os saves

O EmuDeck cria uma pasta por emulador em `~/Emulation/saves/` (ou `<microSD>/Emulation/saves/` no cartão SD). Por baixo dos panos, quase todas são links simbólicos para o Flatpak de cada emulador (`~/.var/app/<id>/...`), enquanto o RetroArch aponta direto para `~/Emulation/saves/retroarch/saves`.

Caminhos comuns do EmuDeck:

- **RetroArch:** `~/Emulation/saves/retroarch/saves` (e `states` para save states)
- **PCSX2 (PS2):** `~/Emulation/saves/pcsx2/saves`
- **Dolphin (GameCube / Wii):** `~/Emulation/saves/dolphin/GC` e `Wii`
- **DuckStation (PS1):** `~/Emulation/saves/duckstation/saves`
- **PPSSPP (PSP):** `~/Emulation/saves/ppsspp/saves`
- **RPCS3 (PS3):** `~/Emulation/saves/rpcs3/saves`
- **Cemu (Wii U):** `~/Emulation/saves/cemu/saves`

## Fazer backup do EmuDeck à mão

Copiar `~/Emulation/saves` para um pen drive parece um backup, mas pode não ser: onde uma pasta é um link, você pode acabar copiando o link e não os saves que estão por trás. A própria wiki do EmuDeck avisa sobre isso.

Para levar os arquivos de verdade, feche os emuladores, mude para o **Modo Desktop**, abra o Konsole e crie um arquivo compactado que siga os links:

```
tar -chzf ~/emudeck-saves.tar.gz -C ~/Emulation saves
```

É o `h` que segue os links. Se o EmuDeck estiver em um cartão microSD, troque `~/Emulation` pela pasta do cartão. Um aviso de arquivo não encontrado costuma ser um link para um emulador que não está instalado, e o resto é copiado mesmo assim. Depois leve o `emudeck-saves.tar.gz` para algum lugar que não seja o Deck.

Isso dá uma cópia de um dia. Para ter uma versão nova a cada save, deixe isso com o Hoard. Prefere que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando você pedir? [Escolha quando o Hoard faz backup](/guides/back-up-game-saves#escolha-quando-o-hoard-faz-backup).

## EmuDeck CloudSync vs Hoard

O CloudSync do EmuDeck usa Rclone com Google Drive, OneDrive ou Dropbox, mas guarda apenas a versão mais recente: se um memory card corrompido subir, ele sobrescreve a cópia boa no outro aparelho sem histórico para voltar atrás.

O Hoard traz 21 presets de emuladores no Windows, Linux, macOS e Steam Deck (Flatpak e EmuDeck), mapeia automaticamente as pastas diferentes entre Deck e PC, mantém **todas as versões deduplicadas por hash** e confere cada arquivo com SHA-256.

## Configurando o Hoard com EmuDeck e Decky

1. No Steam Deck, vá para o **Modo Desktop**, abra [a página de download](/download) e rode o **Hoard Setup** para Linux. Ele instala na sua pasta pessoal, então atualizações do SteamOS não apagam nada.
2. Entre no **Hoard One Free** (2 GB e 3 dispositivos, sem cartão) ou aponte para [seu próprio servidor](/guides/self-host-hoard).
3. Abra a **Coleção**: o Hoard detecta sozinho os emuladores instalados. Se o EmuDeck estiver em um cartão microSD, adicione a pasta de cada emulador uma vez em **Configurações → Detecção → Monitorar manualmente**.
4. Opcional: se usa Decky Loader, instale [o plugin Decky do Hoard](/download#decky) para fazer backup, restaurar qualquer versão, pausar e procurar jogos novos sem sair do Modo Jogo, com um aviso a cada envio, restauração ou erro.
5. Instale o Hoard no seu PC Windows ou Linux com a mesma conta e ative os mesmos emuladores.
6. Volte para o Modo Jogo. O `hoardd` roda em segundo plano sem nenhuma janela aberta.

## Armadilhas para evitar

- **Não rode dois sincronizadores na mesma pasta:** desative o CloudSync do EmuDeck nos emuladores que o Hoard passar a sincronizar.
- **Adicione a pasta que contém os saves, não a de cima:** `~/Emulation/saves/retroarch` só tem links, e o Hoard não segue links dentro de uma pasta. Adicione `~/Emulation/saves/retroarch/saves`. O que o Hoard detecta sozinho já aponta para o lugar certo.
- **Feche o emulador antes de trocar de máquina:** suspender o Steam Deck deixa o processo aberto; feche o emulador para o Hoard enviar o snapshot final.
- **Mantenha o mesmo tipo de memory card:** use o mesmo modo no PC e no Deck em [PCSX2](/guides/pcsx2-cloud-saves), [Dolphin](/guides/dolphin-cloud-saves) e [DuckStation](/guides/duckstation-cloud-saves).
- **Cartões microSD:** se o cartão não estiver inserido, o Hoard aguarda sem salvar em caminho vazio.

## Hoard One ou servidor próprio

O Hoard é gratuito e open source (AGPL-3.0). Use o **Hoard One** (hospedado na UE, grátis com 2 GB e 3 dispositivos) ou rode `hoard-server` no seu PC, NAS ou Raspberry Pi sem conta conosco, sem telemetria para nós e sem cotas. Veja [como fazer self-host do Hoard](/guides/self-host-hoard) e [sincronizar saves entre Steam Deck e PC](/guides/sync-saves-steam-deck-pc).

<!-- faq -->

## Perguntas frequentes

### O Hoard funciona com EmuDeck em um cartão microSD?

Sim. Se o EmuDeck guarda `Emulation/saves` no cartão microSD, adicione essas pastas uma vez no Hoard. Se o cartão for removido, o Hoard pausa até ele voltar.

### O Hoard tem plugin de Decky Loader para o Modo Jogo?

Sim. O serviço já sincroniza no Modo Jogo sem plugin, e [o plugin Decky do Hoard](/download#decky) adiciona a lista dos seus jogos com o estado de cada um: fazer backup, restaurar qualquer versão, pausar, procurar novos e receber um aviso a cada envio, restauração ou erro.

### Posso sincronizar saves do EmuDeck com um PC Windows?

Sim. O Hoard liga o mesmo emulador entre Steam Deck (EmuDeck/Flatpak) e Windows (`Documents`, `%APPDATA%` ou `%LOCALAPPDATA%`), mesmo com caminhos diferentes.

### Devo deixar o EmuDeck CloudSync ligado junto com o Hoard?

Não. Use apenas uma ferramenta de sync por pasta de emulador para que duas ferramentas não sobrescrevam os mesmos arquivos.

### O Hoard sincroniza save states do EmuDeck?

Por padrão sincroniza saves e memory cards reais, porque states quebram entre versões. Para RetroArch existe um preset próprio para states; nos demais, você pode adicionar a pasta manualmente se ambos usarem a mesma versão.
