---
title: "Saves de jogos fora do Steam: Heroic, Lutris e Deck"
description: "Onde jogos fora do Steam, Heroic, Lutris, DRM-free e pastas personalizadas salvam no PC e Steam Deck, e como fazer backup e sync com o Hoard."
order: 11.5
updated: 2026-12-28
---

O Steam Cloud só funciona para jogos comprados no Steam em que o desenvolvedor ativou o recurso. Todo o resto — instaladores offline do GOG, jogos do itch.io, títulos instalados pelo Heroic, Lutris ou Bottles, atalhos fora do Steam no Steam Deck e instalações independentes ou personalizadas no PC — fica sem nuvem. O [Hoard](/download) monitora pastas locais direto no disco, detecta milhares de jogos fora do Steam automaticamente e permite adicionar qualquer pasta personalizada em um clique com histórico completo de versões.

## Onde jogos fora do Steam guardam os saves

A maioria usa os mesmos locais do Windows, mas dentro de um prefixo Wine ou Proton quando roda no Linux ou no Steam Deck:

| Ambiente | Caminho típico de save |
|---|---|
| **Windows (DRM-free, itch.io, independentes)** | `Documents\My Games`, `%USERPROFILE%\Saved Games`, `%APPDATA%`, `%LOCALAPPDATA%`, `AppData\LocalLow` ou a pasta de instalação |
| **Steam Deck (adicionado como jogo não-Steam)** | `~/.local/share/Steam/steamapps/compatdata/<ID de 10 dígitos>/pfx/drive_c/users/steamuser/...` |
| **Heroic (Epic, GOG, Amazon no Linux/Deck)** | `~/Games/Heroic/Prefixes/default/<Jogo>/pfx/drive_c/users/steamuser/...` (ou `drive_c/users/<usuário>/`) |
| **Lutris** | `~/Games/<jogo>/drive_c/users/<usuário>/...` |
| **Bottles** | `~/.var/app/com.usebottles.bottles/data/bottles/bottles/<bottle>/drive_c/users/<usuário>/...` |

Duas armadilhas comuns no Steam Deck:

- **IDs aleatórios de prefixo:** jogos adicionados como não-Steam ganham um número de 10 dígitos em `compatdata/`. Remover o atalho do Steam pode apagar o prefixo inteiro — e todos os saves lá dentro — se você não fez backup antes.
- **Instalações independentes ou não listadas:** mesmo sem launcher nem entrada em banco de dados, o jogo salva arquivos normais no disco.

## Como achar a pasta de save de qualquer jogo em 60 segundos

Se um jogo fora do Steam ainda não está no banco de dados comunitário:

1. Abra o jogo, salve e feche normalmente.
2. **Windows:** no Explorador de Arquivos em `C:\Users\<seu usuário>`, pesquise `datemodified:today` e ordene por data de modificação. Confira também a pasta de instalação do jogo.
3. **Linux / Steam Deck:** rode `find ~ -type f -mmin -5 -not -path '*/.cache/*'` no terminal para ver exatamente qual arquivo mudou.

Veja também [onde ficam os saves dos jogos no PC](/guides/where-are-pc-game-saves-stored).

## Backup e sincronização de jogos fora do Steam com o Hoard

O Hoard funciona por pasta no disco, não por loja, então uma cópia DRM-free no PC e uma instalação via Heroic ou Proton no Steam Deck compartilham o mesmo histórico:

1. [Instale o Hoard](/download) no PC e no Steam Deck e entre no **Hoard One Free** (2 GB e 3 dispositivos, sem cartão) ou aponte para [seu próprio servidor](/guides/self-host-hoard).
2. Abra a **Coleção**. O Hoard escaneia automaticamente o banco de dados comunitário (mais de 20.000 jogos) e os prefixos do Heroic, Lutris, Bottles e Proton, além de atalhos não-Steam adicionados ao Steam.
3. Para qualquer jogo independente, personalizado ou não listado, **adicione a pasta de saves manualmente** uma única vez.
4. Jogue normalmente. O Hoard cria snapshots a cada save e ao sair, verifica cada arquivo com SHA-256, deduplica versões por hash e nunca sobrescreve um save com o jogo aberto.

Prefere que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando você pedir? [Escolha quando o Hoard faz backup](/guides/back-up-game-saves#escolha-quando-o-hoard-faz-backup).

No Steam Deck, o `hoardd` roda em segundo plano no Modo Jogo e [o plugin Decky do Hoard](/download#decky) deixa você fazer backup, restaurar qualquer versão, pausar e procurar jogos novos dali mesmo, e avisa quando um save sobe, desce ou falha.

## Hoard One ou servidor próprio

O Hoard é gratuito e open source (AGPL-3.0). O **Hoard One** é hospedado na UE e grátis com 2 GB e 3 dispositivos. Se preferir manter tudo em casa, rode `hoard-server` no seu PC, NAS ou Raspberry Pi: sem conta conosco, sem telemetria para nós e sem cotas. Veja [como fazer self-host do Hoard](/guides/self-host-hoard).

<!-- faq -->

## Perguntas frequentes

### O Steam Cloud funciona para jogos fora do Steam adicionados à biblioteca?

Não. Adicionar um executável externo cria apenas um atalho e um prefixo Proton; o Steam nunca envia esses saves para o Steam Cloud.

### O que acontece com os saves se eu remover um jogo não-Steam no Steam Deck?

O Steam pode apagar o prefixo `compatdata/<ID de 10 dígitos>` junto com todos os saves dentro dele. Manter a pasta no Hoard garante que todas as versões fiquem seguras.

### O Hoard sincroniza um jogo que não está em nenhum banco de dados?

Sim. O Hoard monitora qualquer pasta local no disco sem precisar de launcher: adicione a pasta uma vez como jogo personalizado para ter snapshots automáticos, rollback após crashes e sync entre dispositivos.

### Posso sincronizar entre Windows e Heroic ou Lutris no Steam Deck?

Sim. O Hoard conecta a pasta do Windows no desktop à pasta equivalente dentro do prefixo Proton ou Wine no Steam Deck em um único histórico.

### Como o Hoard sabe que um jogo com Proton ou Wine continua aberto?

Pelo `.exe` do próprio jogo. Com o Proton e o Wine, o sistema mostra qualquer jogo de Windows como Wine, por isso o Hoard procura o executável do jogo entre os arquivos que o Wine carregou e o reconhece como qualquer outro jogo. É assim que um save vindo de outra máquina espera até você sair do jogo, e que o Hoard faz mais uma cópia quando você sai.

### O Hoard sobrescreve configurações gráficas entre PC e Steam Deck?

Por padrão o Hoard faz backup dos arquivos de configuração junto com o save, mas não sobrescreve os de outra máquina na restauração, preservando a resolução e controles do Steam Deck.
