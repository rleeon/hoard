---
title: "Como sincronizar saves entre vários PCs"
description: "Jogue no desktop, no notebook e no Steam Deck sem perder progresso: sincronize os saves entre PCs automaticamente, com histórico. Passo a passo."
order: 2
updated: 2026-12-28
---

Se você joga em mais de um computador — um desktop em casa e um notebook em viagem — o Hoard mantém os seus saves sincronizados para que você retome sempre onde você parou.

## Como funciona a sincronização

O Hoard faz backup de cada save para a sua nuvem e baixa a versão mais recente nas suas outras máquinas. Quando você acaba de jogar em um PC, o save mais recente espera você no seguinte.

Os saves sincronizam-se entre dispositivos de uma de duas maneiras. A nuvem de uma loja (Steam Cloud, Epic, GOG) envia ao sair os arquivos que o jogo declara e baixa antes de iniciar, mas só nos jogos em que o desenvolvedor a ativou, só dentro do launcher dessa loja e só a última cópia. Uma ferramenta de sincronização trabalha sobre a própria pasta de saves, por isso não importa de onde veio o jogo.

O Hoard é do segundo tipo. Passo a passo:

1. Ele vigia a pasta de saves de cada jogo. Quando o jogo salva e a pasta está parada há uns segundos, o Hoard envia os arquivos que mudaram, comprimidos, para o seu servidor: o Hoard One ou o seu.
2. Ele faz isso de novo quando você sai do jogo.
3. As suas outras máquinas veem a versão nova e a baixam antes de jogar nelas. Não precisam estar ligadas ao mesmo tempo: o save mais recente espera no servidor.
4. Cada envio é uma versão no histórico, por isso a cópia que sincronizou nunca é a única.

Prefere que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando você pedir? [Escolha quando o Hoard faz backup](/guides/back-up-game-saves#escolha-quando-o-hoard-faz-backup).

## Configurar a sincronização

1. Instale o **Hoard** em cada PC onde você joga (Windows, macOS ou Linux).
2. Entre com a **mesma conta** em cada máquina, ou conecte-as ao mesmo servidor self-hosted.
3. Adicione os mesmos jogos à **Coleção** em cada PC. O Hoard os associa por jogo, por isso um save feito em um aparece nos outros.
4. Mantenha o **modo automático** ligado. O Hoard envia sempre que o jogo salva e baixa a versão mais recente antes de começar.

## Vindo do Ludusavi?

O Ludusavi trata de backups locais manuais e pode enviar cópias para uma nuvem via Rclone, mas tanto a automatização como a sincronização entre dispositivos são montadas à mão: agendar cópias, configurar um remoto Rclone e você se lembrar de restaurar no outro PC antes de jogar.

O Hoard automatiza o fluxo todo de fábrica. Combina o manifesto comunitário da PCGamingWiki (mais de 20 000 jogos) com 10 sinais de detecção, envia automaticamente sempre que o jogo salva e baixa a versão mais recente antes de começar, com histórico desduplicado verificado com SHA-256 em todos os seus PCs. Sem remotos Rclone, sem scripts, nuvem UE gratuita incluída (**Hoard One Free**, 2 GB, 3 dispositivos, sem cartão) e self-hosting sem limites quando quiser. Veja a [comparação completa Hoard vs Ludusavi](/guides/ludusavi-alternative).

## Evitar conflitos

O Hoard tem em conta os conflitos: compara as datas de modificação e guarda uma cópia local de qualquer save substituído, por isso uma sincronização nunca destrói progresso em silêncio. Se um jogo ainda estiver aberto ou um save foi tocado nos últimos segundos, o Hoard espera.

## Steam Deck e desktop

A montagem de duas máquinas mais comum é também a que mais se estraga quando é feita à mão, e quase sempre pelo mesmo motivo.

No Windows, o save de um jogo pode estar em `Documentos\My Games\…` ou dentro do `userdata` da Steam. Em um Steam Deck, esse mesmo jogo de Windows roda com Proton, por isso o save vive dentro de um prefixo de compatibilidade: `steamapps/compatdata/<AppID>/pfx/drive_c/users/steamuser/…`. Dois caminhos muito diferentes, um só jogo, um só progresso. O Hoard lê os prefixos Proton além das localizações nativas e associa o que encontra por jogo, por isso o save do Deck e o do desktop viram duas versões do mesmo histórico em vez de duas pastas sem relação.

O detalhe de que tudo depende: nos jogos da Steam, o Hoard segue `<AppID>/remote/` dentro de `userdata`, e **não** a pasta acima. A pasta acima guarda também `remotecache.vdf` e arquivos de conquistas e tempo de jogo próprios de cada máquina, que devem ser diferentes entre o seu Deck e o seu desktop. Se você sincronizar a de cima, cada inicialização parece um conflito mesmo sem nenhum save se ter mexido. É esse único erro que faz parecerem com defeito quase todas as montagens caseiras entre Deck e PC.

## Jogos que a Steam Cloud não cobre

Se todos os jogos que você joga suportassem Steam Cloud, não precisaria de nada disto. Na prática:

- **Jogos vindos de qualquer lugar que não a Steam.** GOG, Epic, itch, Battle.net, o app da Xbox e tudo o que você instalou à mão.
- **Jogos da Steam em que o desenvolvedor nunca a ativou**, ou ativou só para uma plataforma.
- **Emuladores.** RetroArch, Dolphin, PCSX2, RPCS3 e companhia guardam onde querem, e a Steam não sabe nada disso.
- **Jogos que escrevem fora da pasta vigiada pela Steam**, e são mais do que se imagina.

Para o Hoard tanto faz quem publicou o jogo ou de onde veio: segue a pasta que muda quando você joga.

## Quando dois PCs mexem no mesmo save

Você joga no notebook sem deixar o desktop acabar de sincronizar e você tem o problema clássico: dois saves, ambos mais recentes do que a última versão comum.

O Hoard nunca escreve por cima às cegas. Compara datas de modificação, guarda uma cópia local do que substitui, e espera enquanto houver um jogo aberto ou o save tiver sido tocado nos últimos segundos: um arquivo sendo escrito não é um arquivo que você queira enviar pela metade. Todas as versões anteriores ficam no histórico da nuvem, por isso errar de versão custa dois cliques e não um fim de semana.

O limite honesto: **o Hoard não funde dois saves divergentes.** Nenhuma ferramenta consegue — um arquivo de save é opaco, e não há forma correta de misturar duas sessões de jogo diferentes. O que você tem em troca é todas as versões, em todas as máquinas, e a possibilidade de escolher.

## As configurações sincronizam entre PCs?

Os saves sim. As configurações, por padrão, não, e é de propósito. O Steam Deck mostra por quê: roda a 1280×800 com uma GPU de notebook, enquanto o seu PC talvez rode a 4K em algo muito maior. Copie o `graphics.ini` do PC para o Deck e o jogo inicia em uma resolução que a tela não consegue mostrar, com configurações que o hardware não aguenta.

Por isso o Hoard classifica o que encontra em uma pasta de saves:

- **Os saves** sincronizam entre máquinas, sempre que o jogo escreve um.
- **Os arquivos de configurações** (`graphics.ini`, `settings.cfg` e afins) ficam em cada backup, por isso nunca se perdem, mas uma restauração não os escreve por cima dos de outra máquina. Se a entrada do jogo no banco de dados de saves disser que um `.ini` *é* o save, é tratado como save.
- **O lixo**, como crash dumps, arquivos temporários, logs do motor tipo `Player.log` e a contabilidade própria do Steam, nem sequer entra no backup, para que abrir um jogo não crie por si só uma versão nova.

Quando você quiser mesmo que as configurações viajem, marque **Restaurar também os arquivos de configuração** ao restaurar uma versão, ou marque o tipo deles em **Tipos de arquivo**, na aba **Versões** do jogo nos dois PCs, para que cada restauração as traga, incluindo as automáticas. Útil quando os dois PCs têm a mesma tela e já ajustou o jogo uma vez.

## Sincronizar sem passar pelos nossos servidores

Vale a pena dizer isso de forma explícita, porque é o ponto em que quase todas as comparações se enganam. Há duas formas de o usar:

- **O Hoard One** é a opção gerenciada, a que recomendamos a todos: você entra na sua conta e os seus saves ficam nos nossos servidores, na UE.
- **O self-hosting é inteiramente seu.** Roda o `hoard-server` no seu PC ou no seu NAS e as suas máquinas sincronizam através dele. **Não há conta conosco, nem telemetria para nós, nem cota, nem retransmissão**: não passa nada pelos nossos servidores, porque não há nada nosso no caminho. Veja [como hospedar o Hoard você mesmo](/guides/self-host-hoard).

O mesmo programa, a mesma detecção. O que muda é de quem é o armazenamento, e uma predefinição: um servidor self-hosted vai removendo aos poucos as versões antigas com o tempo, a não ser que você o desligue.

## Dica

Abra o jogo com **Jogar** no Hoard: ele procura um save mais novo nos seus outros dispositivos, baixa e só então abre o jogo. Se você abrir de outro jeito, espere o Hoard terminar primeiro; a **Coleção** mostra o estado de cada jogo.

<!-- faq -->

## Perguntas frequentes

### Quantos PCs posso sincronizar?

Três no plano gratuito, ilimitados no Pro e ilimitados em self-hosting: o seu servidor, as suas regras.

### As duas máquinas têm que estar ligadas ao mesmo tempo?

Não. O seu save sobe para o servidor sempre que o jogo o escreve e desce quando a outra máquina o pede, por isso o segundo PC pode estar desligado uma semana e mesmo assim receber a versão mais recente ao ligar.

### E se jogar sem conexão?

Sem problema. O Hoard registra o que muda enquanto você joga sem conexão e envia o save mais recente sozinho assim que a máquina volta a ter conexão.

### Também sincroniza mods e configurações?

Os saves, sim. Os arquivos que pertencem a uma máquina em concreto — configuração, registros e afins — são enviados para ficarem no backup, mas não são escritos por cima da cópia de outro PC: uma configuração gráfica que serve ao seu desktop raramente é a que o seu notebook quer.

### O self-hosting envia alguma coisa para o Hoard?

Não. Em modo self-hosted não há conta conosco nem telemetria para nós: os seus saves, os seus usuários e os seus registros vivem no seu próprio servidor e nunca tocam no nosso.

### Posso copiar as minhas configurações para o outro PC mesmo assim?

Sim. Marque **Restaurar também os arquivos de configuração** ao restaurar uma versão, ou marque o tipo deles em **Tipos de arquivo**, nos dois PCs, para trazê-las em cada restauração. Na linha de comando, `hoard restore --allow-ini` faz o mesmo.
