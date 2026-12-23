---
title: "Saves de GTA 6: onde ficam e backup no PC, PS5 e Xbox"
description: "Onde ficam os saves de GTA 6 no PS5 e Xbox, caminhos esperados no PC e como fazer backup e sync de qualquer pasta personalizada de PC com o Hoard."
order: 25
updated: 2026-12-23
---

No momento, GTA 6 está **apenas nos consoles (PS5 e Xbox Series X|S)**, sem data oficial de lançamento para PC anunciada pela Rockstar. Nos consoles, os saves ficam dentro do sistema fechado do aparelho e na nuvem da plataforma, não em uma pasta que você possa abrir. Veja abaixo onde os saves ficam nos consoles, onde a versão oficial de PC provavelmente vai salvar segundo os últimos jogos da Rockstar e como fazer backup e sincronização automática de **qualquer pasta de save no PC independente, não listada ou personalizada** com o [Hoard](/download) para que um crash ou arquivo corrompido nunca acabe com o seu progresso.

## Onde o GTA 6 guarda os saves nos consoles

- **PS5:** no armazenamento interno do console. Com PlayStation Plus, o PS5 também envia os saves automaticamente para a nuvem da PlayStation. Sem assinatura, a única cópia fica no próprio console.
- **Xbox Series X|S:** no console, sincronizados automaticamente com a nuvem do Xbox na sua conta Microsoft, de graça e sem precisar de assinatura.

Em nenhum dos dois dá para abrir os saves como pasta pelo PC. O PS5 permite fazer backup completo do console em um pendrive ou HD USB, mas essa cópia só pode ser restaurada em um PS5.

## Onde provavelmente vão ficar os saves de GTA 6 no PC

Os lançamentos recentes da Rockstar para PC seguem todos a mesma estrutura dentro de `Documents\Rockstar Games`:

- **GTA V Legacy:** `%USERPROFILE%\Documents\Rockstar Games\GTA V\Profiles\<ID do perfil>`
- **GTA V Enhanced:** `%USERPROFILE%\Documents\Rockstar Games\GTAV Enhanced\Profiles\<ID do perfil>`
- **Red Dead Redemption 2:** `%USERPROFILE%\Documents\Rockstar Games\Red Dead Redemption 2\Profiles\<ID do perfil>`

Cada conta cria sua própria subpasta dentro de `Profiles\<ID do perfil>`. Seguindo esse padrão, uma versão oficial de PC deve usar `Documents\Rockstar Games\<nome do jogo>\Profiles\<ID do perfil>`, mas **esse caminho ainda não foi confirmado oficialmente** e esta página será atualizada assim que a versão de PC sair.

Atenção ao OneDrive: se o Windows redirecionar `Documentos` para o OneDrive, a pasta `Rockstar Games` vai para `%USERPROFILE%\OneDrive\Documents\Rockstar Games`, e o OneDrive pode travar ou sobrescrever saves enquanto você joga. Veja [OneDrive e saves de jogos](/guides/onedrive-game-saves).

## Como fazer backup e sincronizar saves de GTA 6 no PC (qualquer instalação ou pasta)

O Hoard não depende do Steam Cloud, do Rockstar Games Launcher nem de o jogo já estar no banco de dados da comunidade. Ele trabalha direto em **pastas locais no disco**, então consegue proteger e sincronizar na hora qualquer instalação de PC independente, fora do Steam ou com pasta personalizada.

Para fazer backup de uma pasta no PC ainda não listada ou personalizada:

1. **Encontre a pasta ativa de saves.** Confira `Documents\Rockstar Games`, `%APPDATA%`, `%LOCALAPPDATA%`, `%USERPROFILE%\Saved Games` ou a própria pasta de instalação do jogo. O jeito mais rápido de confirmar é salvar no jogo, fechar e pesquisar `datemodified:today` no Explorador de Arquivos dentro de `C:\Users\<seu usuário>` (ou `find ~ -type f -mmin -5 -not -path '*/.cache/*'` no Linux e Steam Deck). Veja [onde ficam os saves dos jogos no PC](/guides/where-are-pc-game-saves-stored).
2. **Adicione a pasta manualmente no Hoard.** [Baixe o Hoard](/download) (Windows, Linux, macOS ou Steam Deck), entre no Hoard One Free (2 GB e 3 dispositivos, sem cartão) ou aponte para [seu próprio servidor](/guides/self-host-hoard), abra a **Biblioteca** e adicione essa pasta uma única vez como jogo personalizado.
3. **Jogue com histórico automático de versões.** Toda vez que o jogo salva e de novo quando você sai, o Hoard cria um snapshot deduplicado e verificado com SHA-256. Se um crash corromper o save, você volta para a versão anterior em um clique ou sincroniza a pasta com outro PC ou Steam Deck.

Prefere que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando você pedir? [Escolha quando o Hoard faz backup](/guides/back-up-game-saves#escolhe-quando-o-hoard-faz-backup).

Para outros launchers e instalações independentes, veja [como sincronizar saves de jogos fora do Steam](/guides/non-steam-game-saves).

## A nuvem da Rockstar no PC

Em GTA V e Red Dead Redemption 2 no PC, a nuvem funciona pelo Rockstar Games Launcher e não pelo Steam Cloud, mesmo em cópias compradas no Steam. Assim como o Steam Cloud, ela guarda apenas o estado mais recente, sem histórico: se um save corrompido subir, sobrescreve o bom. Usar o Hoard junto adiciona histórico completo para voltar atrás quando precisar.

## Enquanto isso, joga GTA V ou Red Dead Redemption 2 no PC?

Os dois já estão no PC, e os dois constam do banco de dados comunitário de saves que o Hoard usa, por isso não é preciso indicar nenhuma pasta: o Hoard encontra a pasta `Profiles` sozinho. O launcher da Rockstar guarda apenas a última cópia, então é o histórico que traz de volta o save de ontem depois de um crash ou de um mod ruim. A configuração é a mesma de qualquer jogo: veja [como fazer backup dos saves](/guides/back-up-game-saves) e [como sincronizar os saves entre PCs](/guides/sync-game-saves-across-pcs).

## Posso fazer backup de saves de console com o Hoard?

Não no PS5 nem no Xbox. O Hoard funciona com arquivos locais no Windows, macOS, Linux e Steam Deck.

<!-- faq -->

## Perguntas frequentes

### GTA 6 já saiu para PC?

Ainda não oficialmente. GTA 6 chegou primeiro ao PS5 e Xbox Series X|S, e a Rockstar ainda não anunciou uma data oficial para PC.

### Onde ficam os saves de GTA 6 no PS5 e no Xbox?

No PS5, no armazenamento do console e na nuvem do PlayStation Plus se os envios automáticos estiverem ligados. No Xbox Series X|S, no console e sincronizados de graça na nuvem do Xbox.

### O Hoard consegue fazer backup de um save de GTA 6 no PC se o jogo não está no banco de dados ou não usa launcher?

Sim. O Hoard monitora qualquer pasta local no disco sem precisar de integração com Steam ou Rockstar Launcher. Adicione a pasta do jogo uma vez como jogo personalizado para ter snapshots automáticos a cada save, restauração em um clique se um crash corromper o arquivo e sincronização entre PCs e Steam Deck.

### E se o jogo sobrescrever um único autosave ou travar na hora de salvar?

O Hoard guarda cada gravação como uma versão separada e deduplicada no histórico, mesmo que o jogo use um único arquivo de autosave. Se um crash corromper o save, basta restaurar qualquer versão anterior.

### A pasta de saves inclui o progresso online?

Nos jogos da Rockstar no PC (GTA Online e Red Dead Online), o progresso online fica nos servidores da Rockstar e não em arquivos locais, então o backup local cobre apenas o modo História.
