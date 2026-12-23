---
title: "Como transferir saves de jogos para um PC novo"
description: "PC novo ou vai reinstalar o Windows? Leve todos os seus saves: o que o Steam Cloud cobre, como copiar à mão, como sincronizar sozinho e as armadilhas."
order: 13
updated: 2026-12-02
---

Os jogos com Steam Cloud voltam sozinhos quando você entra na sua conta no PC novo. Todo o resto é uma pasta que você tem que levar você: jogos sem saves na nuvem, emuladores, qualquer coisa fora do Steam. Você pode copiar essas pastas à mão, ou deixar o Hoard fazer backup delas no PC antigo e pôr cada uma no lugar certo no novo. Aqui estão as duas formas, e as armadilhas que custam os saves a muita gente.

## Antes de excluir qualquer coisa

- **Faça uma lista do que você joga**, incluindo jogos em que você não toca há meses. São esses que ficam esquecidos.
- **Veja quais jogos têm saves na nuvem.** No Steam, a página da loja diz a você, e **Propriedades → Geral** mostra se está ativo. A Epic e a GOG também o mostram jogo a jogo.
- **Faça backup do resto, e de preferência de tudo.** Os saves na nuvem guardam uma só cópia, a última. Se essa cópia estiver estragada, está estragada em todo lugar.

## À mão

1. **Encontre a pasta de cada jogo.** A maioria está em `Documents\My Games`, `Saved Games` ou nas pastas `AppData` (`Roaming`, `Local`, `LocalLow`). A lista completa está em [onde os jogos de PC guardam os saves](/guides/where-are-pc-game-saves-stored).
2. **Copie-as para um disco externo**, mantendo a estrutura de pastas. Leve também a pasta `userdata` inteira do Steam: é pequena e cobre os jogos que guardam através do Steam sem terem o Steam Cloud ativo.
3. **No PC novo, instale primeiro o jogo.** Se o jogo precisar criar as pastas, abra-o uma vez e saia no menu principal. Não comece um jogo novo.
4. **Copie os saves para o lugar** e abra o jogo. Confirme que o progresso está lá antes de excluir alguma coisa do disco antigo.

Funciona. O problema é que é uma cópia de uma só vez: você tem que se lembrar de todas as pastas, e se você continuar jogando no PC antigo, os dois se distanciam a partir desse dia.

## As armadilhas

- **Saves ligados a uma conta.** Alguns jogos põem o ID da sua conta no nome da pasta ou dentro do save: o Elden Ring guarda sob o seu SteamID, e os jogos da Ubisoft sob o seu ID da Ubisoft. Mesma conta nos dois PCs: sem problema. Outra conta: o jogo vê o slot vazio.
- **O OneDrive mudou os Documentos de lugar.** Se um PC faz backup de `Documentos` com o OneDrive e o outro não, a "mesma" pasta está em dois lugares diferentes. Clique com o botão direito em `Documentos` e abra **Propriedades → Local** para ver onde está de fato. Mais em [OneDrive e os saves dos jogos](/guides/onedrive-game-saves).
- **Versões do jogo.** Um save de uma versão mais recente do jogo pode não carregar em uma mais antiga. Atualize o jogo no PC novo antes de copiar.
- **Mods.** Um save com mods (sobretudo nos jogos da Bethesda) pode recusar-se a carregar sem os mesmos mods. Reinstale-os primeiro.
- **Do Windows para um Steam Deck ou Linux.** O save vai para dentro do prefixo do Proton do jogo, que só existe depois de o jogo ter sido aberto uma vez. Veja [sincronizar saves entre Steam Deck e PC](/guides/sync-saves-steam-deck-pc).

## Automaticamente

O Hoard transforma a mudança naquilo que faz todos os dias: backup em uma máquina, restauração em outra.

1. **No PC antigo**, instale o Hoard e entre na sua conta. Abra a **Biblioteca**: o Hoard lista os saves que encontrou para os seus jogos usando o manifesto comunitário da PCGamingWiki (mais de 20 000 jogos) mais detecção de launchers e emuladores. Acrescente o que faltar apontando para a pasta.
2. **Confirme que cada jogo tem uma versão** no seu **Histórico**. É a sua rede de segurança antes de excluir o disco antigo.
3. **No PC novo**, instale o Hoard, entre com a mesma conta e instale os seus jogos. O Hoard os associa aos seus backups jogo a jogo e restaura a última versão na pasta que esta máquina espera, mesmo que o caminho seja outro (outro disco, outro nome de usuário, um prefixo do Proton em um Deck).
4. **Antes de começar um jogo novo**, deixe o Hoard terminar de restaurar os seus saves. O app mostra o estado de cada jogo.

Dois detalhes tornam isto mais seguro do que uma cópia. Os arquivos de configurações como `graphics.ini` entram no backup mas não são escritos por cima dos do PC novo, por isso o hardware novo inicia com configurações que lhe servem (pode trazê-las ao restaurar, se as duas máquinas forem parecidas). E nada é definitivo: todas as versões ficam no histórico, por isso uma restauração errada desfaz-se restaurando o anterior.

Se o PC antigo continuar em uso, simplesmente continua sincronizando com o novo. Se for de vez, tire-o dos seus dispositivos. O plano gratuito inclui três.

## Sem os nossos servidores

Você pode fazer tudo isto contra seu próprio servidor: rode o `hoard-server` em um PC ou em um NAS, aponte as duas máquinas para ele e os saves nunca saem de casa. Sem conta conosco, sem telemetria para nós. Veja [como hospedar o Hoard você mesmo](/guides/self-host-hoard).

<!-- faq -->

## Perguntas frequentes

### Os saves do Steam passam sozinhos?

Só os dos jogos com Steam Cloud. Entre na sua conta no PC novo, instale o jogo e o save é baixado. Os jogos sem Steam Cloud precisam que você copie a pasta, ou de uma ferramenta que o faça por você.

### Posso simplesmente copiar a minha pasta de usuário inteira?

Funciona para a maioria dos saves, mas também arrasta gigabytes de caches, configurações pensadas para o hardware antigo e dados de apps que podem dar problemas em uma instalação nova. Copiar só as pastas de saves é mais limpo.

### Os meus saves funcionam se o meu usuário do Windows tiver outro nome?

Sim, quase sempre. Os saves ficam dentro da sua pasta de usuário, por isso o nome no caminho não interessa. O Hoard trata disso sozinho.

### Posso passar saves do Windows para um Steam Deck?

Sim. Abra o jogo uma vez no Deck para que o prefixo do Proton exista e coloque o save lá dentro, ou deixe o Hoard fazer isso. Veja [o guia do Steam Deck](/guides/sync-saves-steam-deck-pc).

### Tenho que guardar o PC antigo até o novo estar pronto?

Se você copiar à mão, guarde o disco externo até você ter confirmado todos os jogos. Com o Hoard, os saves já estão no servidor, por isso o PC antigo pode ir embora assim que cada jogo mostrar uma versão no histórico.
