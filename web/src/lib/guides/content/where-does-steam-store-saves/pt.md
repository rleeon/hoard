---
title: "Onde ficam os saves da Steam? Todas as localizações no PC e no Steam Deck"
description: "O Steam tem uma pasta userdata, mas a maioria dos jogos salva em AppData, Documentos ou na própria pasta. Onde procurar no Windows, no Steam Deck e no Mac."
order: 30
updated: 2026-12-23
---

O Steam tem uma pasta própria para saves, `userdata\<account-id>\<AppID>\remote` dentro da pasta do Steam, mas a maioria dos jogos nunca a usa. No banco de dados comunitário de saves, que conhece o caminho do Windows de 10 937 jogos do Steam, só **1 em cada 10** salva lá. Os outros escrevem em AppData, em Documentos ou na própria pasta de instalação, e o Steam Cloud, quando o jogo o tem, busca os arquivos onde quer que estejam.

## A pasta do Steam: userdata

- **Windows:** `C:\Program Files (x86)\Steam\userdata\<account-id>\<AppID>\remote`
- **Steam Deck e Linux:** `~/.local/share/Steam/userdata/<account-id>/<AppID>/remote`
- **macOS:** `~/Library/Application Support/Steam/userdata/<account-id>/<AppID>/remote`

`<account-id>` é o número que o Steam mostra como o seu **código de amigo** (Amigos, depois Adicionar um amigo). Há uma pasta por cada conta que iniciou sessão nessa máquina. `<AppID>` é o número no endereço do jogo na loja: `store.steampowered.com/app/413150` é o Stardew Valley.

A pasta acima de `remote`, a do `<AppID>` sozinho, guarda também `remotecache.vdf`. É a contabilidade do próprio Steam, não o seu save, e é normal que seja diferente no PC e no Deck.

## Onde a maioria dos jogos salva de fato

Contado nesse mesmo banco de dados em 5 de novembro de 2026, a porcentagem de jogos do Steam que usa cada lugar (alguns usam mais do que um):

- **`AppData\LocalLow`**, 23 %, sobretudo jogos feitos com Unity: `%USERPROFILE%\AppData\LocalLow\<desenvolvedor>\<jogo>`
- **A pasta de instalação do jogo**, 22 %: `C:\Program Files (x86)\Steam\steamapps\common\<jogo>`
- **`AppData\Local`**, 21 %: `%LOCALAPPDATA%\<desenvolvedor ou jogo>`
- **`Documentos`**, 15 %, muitas vezes dentro de `My Games`: `%USERPROFILE%\Documents\My Games\<jogo>`
- **`AppData\Roaming`**, 12 %: `%APPDATA%\<jogo>`
- **A pasta `userdata` do Steam**, 10 %: vê acima
- **`Jogos Guardados`**, 3 %: `%USERPROFILE%\Saved Games\<desenvolvedor>\<jogo>`

## No Steam Deck: o prefixo do Proton

Os jogos de Windows rodam no Deck através do Proton, e cada um tem o seu pequeno Windows dentro de `~/.local/share/Steam/steamapps/compatdata/<AppID>/pfx/drive_c/users/steamuser/`. AppData, Documentos e Saved Games vivem todos lá dentro, por isso `%APPDATA%\Jogo` em um PC vira `compatdata/<AppID>/pfx/drive_c/users/steamuser/AppData/Roaming/Jogo` no Deck. O prefixo aparece da primeira vez que o jogo inicia.

Os jogos com versão nativa para Linux não usam o prefixo e costumam salvar em `~/.local/share` ou `~/.config`. A pasta de instalação é `~/.local/share/Steam/steamapps/common/<jogo>`, ou a mesma árvore `steamapps` no cartão microSD se o jogo estiver instalado lá.

## Encontrar rápido os saves de um jogo

1. Procure o jogo na [lista de localizações de saves](/saves), ou na sua página da PCGamingWiki, em «Save game data location».
2. Se usar a pasta do Steam, abra `userdata\<account-id>\<AppID>\remote` com o AppID da sua página na loja.
3. Se não, salve no jogo e ordene `%LOCALAPPDATA%`, `%USERPROFILE%\AppData\LocalLow`, `%APPDATA%` e `Documentos` por data de modificação. A pasta que acabou de mudar é a certa.

## O que o Steam Cloud guarda

O Steam Cloud guarda o save mais recente na sua conta Steam, nos jogos cujo desenvolvedor o ativou. A [página de armazenamento remoto](https://store.steampowered.com/account/remotestorage) do Steam lista todos os jogos com arquivos no seu Steam Cloud e deixa você baixá-los.

Guarda o último estado, não um histórico, por isso um save corrompido sincroniza tão fielmente como um bom, e só cobre jogos do Steam: nada da GOG, da Epic, de um emulador ou de um atalho fora do Steam. Há mais no [guia da alternativa ao Steam Cloud](/guides/steam-cloud-alternative).

## Backup e sincronização automáticos com o Hoard

O [Hoard](/download) é gratuito e de código aberto. Encontra os saves de cada jogo onde o jogo os pôs, userdata, AppData, Documentos, a pasta de instalação ou um prefixo do Proton no Deck, faz backup deles sempre que o jogo salva e outra vez quando você sai, guarda um histórico para onde você pode voltar e os sincroniza entre os seus PCs e um Steam Deck. Na pasta do Steam segue `<AppID>/remote/` e deixa `remotecache.vdf` em paz, para que o seu PC e o seu Deck nunca pareçam estar em desacordo. Prefere que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando você pedir? [Escolha quando o Hoard faz backup](/guides/back-up-game-saves#escolha-quando-o-hoard-faz-backup).

1. Instale o Hoard e entre no Hoard One, recomendado para todos, ou aponte-o para [seu próprio servidor](/guides/self-host-hoard).
2. Abra a **Biblioteca**. Os seus jogos do Steam são detectados a partir da sua biblioteca Steam e do banco de dados comunitário de saves.
3. Jogue. A primeira versão aparece no histórico pouco depois de o jogo salvar.

## Hoard One, ou seu próprio servidor

O Hoard é gratuito das duas maneiras, e o app é o mesmo em ambas:

- **Hoard One**, recomendado para todos. Nada para configurar nem para manter rodando: um servidor gerenciado na UE, gratuito com 2 GB e três dispositivos, sem cartão. O [Pro](/pricing) só acrescenta espaço, 100 GB e dispositivos ilimitados, para quando os seus saves já não couberem.
- **Seu próprio servidor.** Roda o `hoard-server` em um PC, em um NAS ou em um Raspberry Pi e todas as suas máquinas sincronizam através dele. Sem conta conosco, sem telemetria para nós e sem cota nossa: nada passa pelos nossos servidores, porque não há nada nosso no caminho. Veja [como hospedar o Hoard você mesmo](/guides/self-host-hoard).

O mesmo programa, a mesma detecção, o mesmo histórico. O Hoard One guarda todas as versões para sempre; no seu próprio servidor você decide quanto histórico guardar.

<!-- faq -->

## Perguntas frequentes

### Onde fica a pasta userdata do Steam?

Dentro da pasta do Steam: `C:\Program Files (x86)\Steam\userdata` no Windows se o Steam estiver no lugar padrão, `~/.local/share/Steam/userdata` em um Steam Deck ou no Linux, e `~/Library/Application Support/Steam/userdata` em um Mac.

### Desinstalar um jogo apaga os saves?

Os saves na pasta de instalação vão com ela. Os de AppData, Documentos ou userdata costumam ficar. No Deck, desinstalar também pode apagar o prefixo do Proton do jogo, e com ele todos os saves lá dentro, por isso faz backup antes.

### Posso copiar à mão saves do Steam para outro PC?

Sim. Feche o jogo, copie a pasta de saves para o mesmo lugar no outro PC e abra lá o jogo. Se usar o Steam Cloud, o Steam pode perguntar que cópia manter na inicialização seguinte; escolha a de data mais recente.

### O Hoard é gratuito?

Sim. O app, a linha de comando e o servidor são gratuitos e de código aberto (AGPL-3.0), e rodar seu próprio servidor não custa mais do que a máquina. O Hoard One, o servidor gerenciado que recomendamos a todos, também é gratuito com 2 GB e três dispositivos; o Pro acrescenta espaço por 1,99 € por mês.

### O self-hosting envia alguma coisa ao Hoard?

Não. Nseu próprio servidor não há conta conosco nem telemetria para nós: os seus saves, os seus usuários e os seus logs ficam na sua máquina e nunca passam pelos nossos.
