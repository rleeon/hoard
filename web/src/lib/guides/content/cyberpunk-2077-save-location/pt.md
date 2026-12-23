---
title: "Onde ficam os saves de Cyberpunk 2077 (PC e Steam Deck)"
description: "Onde ficam os saves de Cyberpunk 2077 no PC, Steam Deck e Mac, por que desaparecem os autosaves antigos e como copiar tudo automaticamente para o Deck."
order: 20
updated: 2026-12-23
---

No Windows, o Cyberpunk 2077 guarda os saves em `%USERPROFILE%\Saved Games\CD Projekt Red\Cyberpunk 2077`, uma pasta por save. Essa é a resposta curta. O resto da página cobre os caminhos no Steam Deck e no Mac, o que há realmente na pasta e como mantê-la com backup e sincronizada entre o PC e o Steam Deck.

## Onde o Cyberpunk 2077 guarda os saves

- **Windows** (Steam, GOG ou Epic): `%USERPROFILE%\Saved Games\CD Projekt Red\Cyberpunk 2077`
- **Steam Deck e Linux** (Proton): `~/.local/share/Steam/steamapps/compatdata/1091500/pfx/drive_c/users/steamuser/Saved Games/CD Projekt Red/Cyberpunk 2077`
- **Mac:** `~/Library/Application Support/CD Projekt Red/Cyberpunk 2077/Saves`

Os caminhos do Windows e do Mac são os que a CD Projekt Red indica nas suas páginas de suporte. No Steam Deck, o jogo roda dentro de um prefixo do Proton, uma pequena árvore de pastas do Windows que o Steam mantém para cada jogo; `1091500` é o ID do Cyberpunk no Steam. Se o jogo estiver instalado no cartão microSD, procure `steamapps/compatdata/1091500` no cartão.

## O que há na pasta

O Cyberpunk não escreve um único arquivo de save. Escreve **uma pasta por save**: `AutoSave-0`, `AutoSave-1` e seguintes, `ManualSave-0`, `ManualSave-1` e `QuickSave-0`. Cada uma guarda o save em si (`sav.dat`) e a captura e os metadados que o menu de carregamento mostra.

Daqui saem duas coisas:

- **Faz backup da pasta mãe, não de um save solto.** Copiar só o `ManualSave` mais recente deixa de fora os autosaves, que muitas vezes têm o progresso mais novo.
- **Os autosaves são rotativos.** O jogo reutiliza umas poucas pastas `AutoSave` e escreve por cima da mais antiga. Um autosave de há três horas normalmente já não existe, e é por isso que vale a pena ter um histórico fora do jogo.

As configurações não estão aqui. Gráficos e controles vivem em `UserSettings.json`, em `%LOCALAPPDATA%\CD Projekt Red\Cyberpunk 2077`, junto a caches e logs. É a pasta que muita gente (e algumas ferramentas) copia por engano: não guarda nada cuja perda custe a você progresso.

## O Cyberpunk 2077 tem saves na nuvem?

Sim. A versão Steam usa o Steam Cloud e a da GOG a nuvem do GOG Galaxy. Ambas mantêm em dia o último estado dos seus saves entre máquinas da mesma loja.

O que nenhuma faz:

- **Guardar versões anteriores.** Se um save se corromper, ou um mod o estragar, a nuvem também fica com a cópia estragada.
- **Atravessar lojas.** O Steam Cloud e a nuvem da GOG não falam um com o outro, embora os saves de PC do Steam, GOG e Epic carreguem sem problemas em qualquer um se você copiar a pasta.

## Fazer backup à mão

1. Feche o jogo por completo.
2. Copie a pasta `Cyberpunk 2077` inteira do caminho acima para um pen drive, outro disco ou uma pasta na nuvem.
3. Para restaurar, feche o jogo e volte a copiar a pasta, substituindo o que lá estiver.

Funciona, mas só com a frequência com que você se lembrar, e só tem a cópia da última vez.

## Backup e sincronização automáticos com o Hoard

O [Hoard](/download) faz backup da pasta de saves sempre que o jogo salva e outra vez quando você sai, e guarda todas as versões, por isso um save corrompido ou um autosave já substituído estão a um clique. Também sincroniza a pasta entre os seus PCs e um Steam Deck. Prefere que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando você pedir? [Escolha quando o Hoard faz backup](/guides/back-up-game-saves#escolha-quando-o-hoard-faz-backup).

1. Instale o Hoard e entre na sua conta, ou aponte-o para [seu próprio servidor](/guides/self-host-hoard).
2. Abra a **Biblioteca**. O Cyberpunk é detectado a partir da sua biblioteca Steam e do banco de dados comunitário de saves.
3. Confirme que a pasta mostrada é a de `Saved Games\CD Projekt Red\Cyberpunk 2077`. Se aparecer a de `AppData\Local`, mude-a: essa só tem configurações.
4. Jogue. A primeira versão aparece no histórico pouco depois de o jogo salvar.

O Hoard acompanha a pasta inteira, por isso cada `AutoSave`, `ManualSave` e `QuickSave` entra na mesma versão. Com um Deck e um PC, a versão mais recente espera por você no que você pegar a seguir — veja [como funciona a sincronização entre PCs](/guides/sync-game-saves-across-pcs).

<!-- faq -->

## Perguntas frequentes

### Onde ficam os saves de Cyberpunk 2077 no Steam Deck?

Dentro do prefixo do Proton do jogo: `~/.local/share/Steam/steamapps/compatdata/1091500/pfx/drive_c/users/steamuser/Saved Games/CD Projekt Red/Cyberpunk 2077`. Se o jogo estiver no cartão microSD, a pasta `compatdata` está no cartão.

### Posso passar os meus saves de Cyberpunk 2077 da GOG para o Steam?

Sim. Os saves de PC são os mesmos no Steam, GOG e Epic. Copie as pastas de save para o mesmo caminho na outra instalação com o jogo fechado e aparecem no menu de carregamento.

### Por que há tantas pastas AutoSave?

O jogo mantém alguns slots de autosave e grava por cima do mais antigo a cada vez. São saves normais, só que são substituídos sozinhos.

### Por que desapareceu o meu autosave antigo?

Por que o slot em que ele estava foi reutilizado. O jogo só guarda uns poucos. Uma ferramenta de backup que guarde versões é a única forma de recuperá-lo depois de substituído.

### O Hoard também sincroniza as minhas configurações?

Não. As configurações vivem em outra pasta que não faz parte do save, por isso cada máquina mantém as suas, que normalmente é o que você quer: um Deck e um PC precisam de configurações gráficas diferentes. Mais sobre isto em [sincronizar saves entre PCs](/guides/sync-game-saves-across-pcs).
