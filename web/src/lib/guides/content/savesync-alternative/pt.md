---
title: "Alternativa ao SaveSync: sync de saves grátis e open source"
description: "Procurando uma alternativa gratuita ao SaveSync? O Hoard faz backup e sincroniza saves de todos os jogos, não só cooperativos, em PC, Linux, macOS e Deck."
order: 29
updated: 2026-12-23
---

O SaveSync é um app pago no Steam, em acesso antecipado, pensado para o cooperativo: mantém um mundo compartilhado disponível para o grupo através de entradas privadas do Steam Workshop, mesmo quando o anfitrião está offline. Se o que você quer é sincronizar de graça seus próprios saves, de todos os jogos que você joga e em todas as máquinas que você tem, o [Hoard](/download) faz isso, e é open source.

## O que o SaveSync faz bem

- **Mundos cooperativos.** Passar um mundo de Valheim ou Factorio a quem vai hospedar esta noite é precisamente o trabalho para o qual foi feito.
- **O Steam como transporte.** Os saves viajam como entradas privadas, não listadas e cifradas do Workshop, por isso não há outra conta para criar.
- **Convive bem com o Steam Cloud.** Funciona ao lado da sincronização do Steam em vez de lutar com ela.

## Onde o Hoard é diferente

| | SaveSync | Hoard |
|---|---|---|
| Preço | Pago, no Steam | Gratuito e open source (AGPL-3.0) |
| Jogos | Um conjunto de jogos cooperativos suportados | Todos os jogos do banco de dados comunitário, 21 emuladores e qualquer pasta que você adicione |
| Armazenamento | 500 MB incluídos, mais à venda dentro do app | Hoard One gratuito com 2 GB e três dispositivos, ou seu próprio servidor sem cota nossa |
| Histórico | Conforme o app | Todas as versões, desduplicadas |
| Plataformas | Windows | Windows, Linux, macOS e SteamOS |
| Compartilhar um mundo com amigos | Sim | Não |

A última linha é a honesta. Se o objetivo é passar um mundo entre amigos, o SaveSync foi feito para isso e o Hoard não. Para todo o resto, seus próprios saves no desktop, no notebook e no Steam Deck, o Hoard cobre mais jogos e não custa nada.

## Como começar

1. Instale o Hoard e entre no Hoard One, recomendado para todos, ou aponte-o para o [seu próprio servidor](/guides/self-host-hoard).
2. Abra a **Biblioteca**. Os seus jogos são detectados a partir dos seus launchers e do banco de dados comunitário de saves.
3. Jogue. Cada gravação junta uma versão, e com o Hoard nas suas outras máquinas com a mesma conta, a mais recente espera você lá. Veja [como sincronizar saves entre o Steam Deck e o PC](/guides/sync-saves-steam-deck-pc).

Prefere que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando você pedir? [Escolha quando o Hoard faz backup](/guides/back-up-game-saves#escolha-quando-o-hoard-faz-backup).

## Hoard One, ou seu próprio servidor

O Hoard é gratuito das duas maneiras, e o app é o mesmo em ambas:

- **Hoard One**, recomendado para todos. Nada para configurar nem para manter rodando: um servidor gerenciado na UE, gratuito com 2 GB e três dispositivos, sem cartão. O [Pro](/pricing) só acrescenta espaço, 100 GB e dispositivos ilimitados, para quando os seus saves já não couberem.
- **Seu próprio servidor.** Roda o `hoard-server` em um PC, em um NAS ou em um Raspberry Pi e todas as suas máquinas sincronizam através dele. Sem conta conosco, sem telemetria para nós e sem cota nossa: nada passa pelos nossos servidores, porque não há nada nosso no caminho. Veja [como hospedar o Hoard você mesmo](/guides/self-host-hoard).

O mesmo programa, a mesma detecção, o mesmo histórico. O Hoard One guarda todas as versões para sempre; no seu próprio servidor você decide quanto histórico guardar.

## Vale lembrar: essas ferramentas mudam rápido

Ferramentas de sincronização de saves evoluem depressa, então recursos, emuladores compatíveis ou limites nesta página podem ficar desatualizados entre versões. Confira as [últimas versões do Hoard](https://github.com/rleeon/hoard/releases) para ver o que mudou. O jeito mais confiável de saber se o Hoard serve para o seu setup é [testar por conta própria](/download): o app, a CLI e o servidor são gratuitos e open source (AGPL-3.0), o Hoard One Free não pede cartão e o self-hosting não tem cotas.

<!-- faq -->

## Perguntas frequentes

### Há uma alternativa gratuita ao SaveSync?

O Hoard. O app, a linha de comando e o servidor são gratuitos e open source, e o Hoard One, o servidor gerenciado, é gratuito com 2 GB e três dispositivos. Não compartilha mundos entre amigos, mas sincroniza seus próprios saves de todos os jogos.

### Posso mandar um save a um amigo com o Hoard?

Não como recurso: o Hoard mantém os seus saves sincronizados entre suas próprias máquinas. Você pode exportar os seus saves tal como o jogo os escreveu e enviar os arquivos você mesmo.

### O Hoard é gratuito?

Sim. O app, a linha de comando e o servidor são gratuitos e de código aberto (AGPL-3.0), e rodar seu próprio servidor não custa mais do que a máquina. O Hoard One, o servidor gerenciado que recomendamos a todos, também é gratuito com 2 GB e três dispositivos; o Pro acrescenta espaço por 1,99 € por mês.

### O self-hosting envia alguma coisa ao Hoard?

Não. Nseu próprio servidor não há conta conosco nem telemetria para nós: os seus saves, os seus usuários e os seus logs ficam na sua máquina e nunca passam pelos nossos.
