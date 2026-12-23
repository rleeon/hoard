---
title: "Onde ficam os saves dos jogos no PC? Todos os caminhos"
description: "Onde os jogos de PC guardam os saves no Windows, Steam Deck, Linux e Mac, quais launchers criam pastas próprias e como achar os de qualquer jogo."
order: 11
updated: 2026-12-23
---

Não há uma só pasta. No Windows, quase todos os jogos guardam em um de seis lugares: `Documents`, `Saved Games`, uma das três pastas `AppData`, o `userdata` do Steam ou a própria pasta de instalação. Quem decide é o motor e o desenvolvedor, não a loja onde você o comprou. Esta página lista todas as localizações habituais, os launchers que acrescentam uma camada própria e uma forma rápida de encontrar os saves de qualquer jogo, mesmo de um que ninguém documentou.

## Windows: os seis lugares do costume

| Pasta | Caminho típico | Quem a usa |
|---|---|---|
| Documentos | `%USERPROFILE%\Documents\My Games\<Jogo>` | Jogos da Bethesda, Rockstar (`Documents\Rockstar Games`), muitos títulos grandes mais antigos |
| Jogos guardados | `%USERPROFILE%\Saved Games\<Editora>\<Jogo>` | Cyberpunk 2077 e uma minoria teimosa |
| AppData\Roaming | `%APPDATA%\<Jogo>` | Elden Ring, Stardew Valley, Minecraft (`.minecraft`), muitos indies |
| AppData\Local | `%LOCALAPPDATA%\<Jogo>\Saved\SaveGames` | Jogos em Unreal Engine (o Palworld usa `Pal\Saved\SaveGames`) |
| AppData\LocalLow | `%USERPROFILE%\AppData\LocalLow\<Empresa>\<Jogo>` | Jogos em Unity (Hollow Knight e muitos mais) |
| userdata do Steam | `C:\Program Files (x86)\Steam\userdata\<UserID>\<AppID>\remote` | Jogos que usam o espaço de saves do Steam |

E um sétimo que se recusa a desaparecer: **a pasta de instalação do jogo**, onde muitos jogos antigos e alguns indies ainda escrevem.

Duas notas práticas. A `AppData` está oculta, por isso escreva `%APPDATA%` ou `%LOCALAPPDATA%` na barra de endereço do Explorador em vez de ir clicando até lá. E se o OneDrive faz backup da sua pasta `Documentos`, o caminho real é `C:\Users\<seu usuário>\OneDrive\Documents`, o que surpreende muita gente. Veja [OneDrive e os saves dos jogos](/guides/onedrive-game-saves).

## Launchers que acrescentam uma camada própria

A maioria dos launchers não decide onde ficam os saves; decide o jogo. Há algumas exceções:

- **O Steam** tem um espaço de saves por jogo em `userdata`. `<UserID>` é um número ligado à sua conta do Steam (há uma pasta por cada conta que iniciou sessão nesse PC) e `<AppID>` é o número no URL do jogo na loja.
- **O Ubisoft Connect** guarda em `C:\Program Files (x86)\Ubisoft\Ubisoft Game Launcher\savegames\<ID de usuário>\<ID do jogo>`, com números em vez de nomes nos dois níveis.
- **O app Xbox e o PC Game Pass** usam `%LOCALAPPDATA%\Packages\<pacote>\SystemAppData\wgs`, com arquivos de nomes aleatórios que só o app Xbox entende. Deixe esses com os saves na nuvem da Xbox; copiá-los à mão raramente funciona.
- **A Epic, a GOG e o app da EA** normalmente deixam isso com o jogo, por isso os seus títulos acabam nos lugares habituais acima. Os seus saves na nuvem, quando existem, copiam a partir daí.

## O registro, raramente

Alguns jogos, sobretudo títulos pequenos em Unity, guardam o progresso no registro do Windows, em `HKEY_CURRENT_USER\Software\<Empresa>\<Jogo>`, e não em um arquivo. Não há nada para copiar em uma pasta, e as ferramentas de cópia baseadas em pastas, incluindo o Hoard, não o veem. Se você precisar, exporte essa chave com o `regedit`.

## Steam Deck e Linux

- **Os jogos de Windows através do Proton** guardam dentro de um prefixo por jogo: `~/.local/share/Steam/steamapps/compatdata/<AppID>/pfx/drive_c/users/steamuser/`, seguido do caminho do Windows da tabela (`Documents`, `AppData/Roaming`, etc.). Os jogos em um cartão microSD têm a mesma árvore no `steamapps/compatdata` do próprio cartão.
- **Os jogos nativos de Linux** usam `~/.local/share/<jogo>` ou `~/.config/<jogo>`. Os de Unity vão para `~/.config/unity3d/<Empresa>/<Jogo>`.
- **O userdata do Steam** está em `~/.local/share/Steam/userdata/<UserID>/<AppID>/remote`.
- **Heroic, Lutris e Bottles** mantêm um prefixo do Wine por jogo. Lá dentro, a árvore do Windows fica em `drive_c/users/<seu usuário>/`, não em `steamuser`.

O Deck tem um guia só seu: [sincronizar saves entre Steam Deck e PC](/guides/sync-saves-steam-deck-pc).

## Mac

- **A maioria dos jogos:** `~/Library/Application Support/<Jogo>`. Os de Unity usam `~/Library/Application Support/<Empresa>/<Jogo>`.
- **Os jogos da Mac App Store** ficam isolados em `~/Library/Containers/<id do pacote>/Data/Library/Application Support/`.

A `~/Library` também está oculta. No Finder, abra o menu **Ir** com a tecla Option pressionada e ela aparece.

## Como encontrar os saves de qualquer jogo

Quando um jogo não está em nenhuma lista, três truques encontram-no em poucos minutos:

1. **Procure-o no PCGamingWiki.** Quase todas as páginas de jogos têm uma seção "Save game data location". É a mesma fonte comunitária por trás do banco de dados de mais de 20 000 jogos usada pelo Hoard.
2. **Veja o que muda.** Salve no jogo, saia e procure na sua pasta de usuário os arquivos alterados nos últimos minutos. No Windows, procure `datemodified:today` dentro de `C:\Users\<seu usuário>` e ordene por data. Em Linux ou em um Deck: `find ~ -type f -mmin -5 -not -path '*/.cache/*'`.
3. **Pergunte ao Steam.** Em um jogo com Steam Cloud, [store.steampowered.com/account/remotestorage](https://store.steampowered.com/account/remotestorage) lista os arquivos que o Steam guarda de cada jogo, com nome e tamanho. Sabendo como se chama o arquivo, encontrar a pasta é fácil.

## Ou deixe alguém encontrá-los por você

O Hoard lê esse mesmo banco de dados comunitário, que cobre milhares de jogos, e verifica cada caminho possível na sua máquina: prefixos do Proton, Heroic e Lutris, a pasta `Documentos` do OneDrive, emuladores, instalações portáteis. O que encontra é guardado automaticamente sempre que o jogo salva, com todas as versões guardadas, e mantido sincronizado entre os seus PCs e o Steam Deck. O que ele não encontrar, você acrescenta apontando para a pasta uma vez. Veja [como fazer backup automático dos seus saves](/guides/back-up-game-saves), ou procure um jogo na [lista de localizações de centenas de jogos populares](/saves). Prefere que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando você pedir? [Escolha quando o Hoard faz backup](/guides/back-up-game-saves#escolha-quando-o-hoard-faz-backup).

Também há páginas com os caminhos exatos de alguns jogos populares: [Cyberpunk 2077](/guides/cyberpunk-2077-save-location), [Baldur's Gate 3](/guides/baldurs-gate-3-save-location), [Palworld](/guides/palworld-save-location), [Crimson Desert](/guides/crimson-desert-save-location) [Marvel's Spider-Man 2](/guides/spider-man-2-save-location), [Elden Ring](/guides/elden-ring-save-location) e [GTA 6](/guides/gta-6-save-location). Para jogos fora do Steam, veja [como sincronizar saves de jogos fora do Steam](/guides/non-steam-game-saves).

<!-- faq -->

## Perguntas frequentes

### Onde o Steam guarda os saves?

Depende do jogo. Alguns usam o espaço próprio do Steam, `Steam\userdata\<UserID>\<AppID>\remote`; a maioria escreve em `Documents`, `AppData` ou `Saved Games` como qualquer outro jogo, e o Steam Cloud os copia a partir daí.

### Por que não encontro a pasta AppData?

Porque está oculta. Escreva `%APPDATA%` (Roaming) ou `%LOCALAPPDATA%` (Local) na barra de endereço do Explorador ou em Executar (Win + R). A `LocalLow` fica ao lado da `Local`.

### As versões do Steam, GOG e Epic guardam no mesmo lugar?

Normalmente sim, porque quem decide é o jogo e não a loja. Há exceções: alguns jogos acrescentam uma pasta com o ID da sua conta, e uma ou outra versão de loja usa outro nome de pasta. Confirme antes de copiar saves de uma versão para outra.

### Onde estão os saves do app Xbox e do Game Pass?

Em `%LOCALAPPDATA%\Packages\<pacote>\SystemAppData\wgs`, em arquivos com nomes aleatórios que só o app Xbox entende. São sincronizados pela nuvem da Xbox; copiá-los à mão raramente funciona.

### A minha pasta Documentos está dentro do OneDrive. É um problema?

Pode ser. Os jogos seguem a pasta para dentro do OneDrive, e o OneDrive sincroniza os saves enquanto os jogos os escrevem. Veja [OneDrive e os saves dos jogos](/guides/onedrive-game-saves).
