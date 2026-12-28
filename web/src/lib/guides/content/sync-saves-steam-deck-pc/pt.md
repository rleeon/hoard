---
title: "Como sincronizar saves entre Steam Deck e PC"
description: "Sincronize automaticamente os saves entre Steam Deck e PC, incluindo jogos fora do Steam, emuladores e títulos sem Steam Cloud. Passos, caminhos e dicas."
order: 10
updated: 2026-12-28
---

Nos jogos do Steam com Steam Cloud, o seu Deck e o seu PC já compartilham os saves. Todo o resto precisa de ajuda: jogos em que o desenvolvedor nunca ativou o Steam Cloud, jogos da Epic e da GOG que você abre com o Heroic, emuladores e qualquer coisa que você tenha adicionado como jogo fora do Steam. O Hoard trata de todos automaticamente. Sempre que um jogo salva em uma máquina, faz backup do save, e a outra máquina o baixa, com todas as versões anteriores guardadas para o caso de algo dar errado.

## O que o Steam Cloud já faz no Deck

Se um jogo suporta o Steam Cloud, o Steam envia o save quando você sai e o baixa quando você abre o jogo em outra máquina. Na página da loja você vê se o jogo o tem, e pode desativá-lo jogo a jogo em **Propriedades → Geral**.

As falhas são as do costume:

- **Jogos que não o têm.** É o desenvolvedor que decide, jogo a jogo, e muitos jogos de PC nunca o ativaram.
- **Tudo o que está fora do Steam.** Heroic, Lutris, emuladores, um jogo que você instalou à mão.
- **Não há volta atrás.** O Steam guarda o save atual, não um histórico. Se um save estragado for sincronizado, o bom desaparece nas duas máquinas.

Há mais sobre isto no guia [alternativa ao Steam Cloud](/guides/steam-cloud-alternative).

## Onde o Deck guarda os seus saves

O Deck roda os jogos de Windows através do Proton, por isso o mesmo jogo guarda em um lugar diferente do seu PC:

- **Jogos de Windows (Proton):** `~/.local/share/Steam/steamapps/compatdata/<AppID>/pfx/drive_c/users/steamuser/`, seguido do caminho habitual do Windows: `Documents`, `AppData/Roaming`, `AppData/Local`, `AppData/LocalLow` ou `Saved Games`. O AppID é o número que aparece no URL do jogo na loja.
- **Jogos no cartão microSD:** o cartão tem o seu próprio `steamapps/compatdata/<AppID>`, com a mesma árvore lá dentro.
- **Jogos nativos de Linux:** normalmente `~/.local/share/<jogo>` ou `~/.config/<jogo>`. Os jogos feitos em Unity usam `~/.config/unity3d/<Empresa>/<Jogo>`.
- **Heroic, Lutris e Bottles:** cada um mantém um prefixo do Wine por jogo, com a árvore do Windows em `drive_c/users/<seu usuário>/` em vez de `steamuser`.
- **Emuladores:** o EmuDeck os junta em `~/Emulation/saves/`. Veja [saves de emuladores](/guides/back-up-emulator-saves) e [RetroArch](/guides/retroarch-save-sync).

No seu PC, o mesmo jogo escreve em `C:\Users\<seu usuário>\...`. Dois caminhos diferentes para um só save: é por isso que copiar pastas à mão dá errado. O Hoard procura em todos estes lugares e associa o que encontra ao jogo certo, de modo que o save do Deck e o do PC viram duas versões de um mesmo histórico.

## Configurar

1. No Deck, mude para o modo de área de trabalho: **botão Steam → Energia → Mudar para a área de trabalho**.
2. Abra um navegador, vá à [página de download](/download) e baixe o **Hoard Setup** para Linux. No gerenciador de arquivos, abra as propriedades do arquivo, permita que ele rode como programa e abra-o.
3. Entre com a mesma conta que você usa no PC, ou aponte o app para seu próprio servidor.
4. Abra a **Coleção** e veja o que o Hoard encontrou. Acrescente o que faltar apontando para a pasta: um prefixo do Heroic, um emulador, um jogo que você instalou você.
5. Instale o Hoard no PC com a mesma conta. Os mesmos jogos associam-se sozinhos.
6. Volte ao modo de jogo. Não precisa voltar à área de trabalho.
7. Opcional: se você usa o Decky Loader, instale [o plugin Decky do Hoard](/download#decky) para fazer backup, restaurar qualquer versão, pausar e procurar jogos novos sem sair do Modo Jogo, com um aviso a cada envio, restauração ou erro.

O Hoard Setup põe o app na sua pasta pessoal e o motor de sincronização em um serviço em segundo plano que inicia com o Deck. Nada é escrito no sistema só de leitura do SteamOS, por isso as atualizações do sistema não mexem nele.

## Como é um dia normal

Você joga no PC à noite. Sempre que o jogo salva, o Hoard envia o save alguns segundos depois, e mais uma vez quando você sai. Na manhã seguinte pegue o Deck. Assim que fica online, o Hoard vê a versão mais recente e a escreve no prefixo do Proton. Você abre o jogo e continua. Quando você sai no Deck, acontece o mesmo no sentido inverso. Prefere que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando você pedir? [Escolha quando o Hoard faz backup](/guides/back-up-game-saves#escolha-quando-o-hoard-faz-backup).

Nenhuma das máquinas tem que estar ligada ao mesmo tempo que a outra. O save espera no servidor até a outra o pedir.

## As armadilhas que convém conhecer

### Suspender não é sair

O Deck torna muito fácil clicar no botão de ligar e deixar o jogo aberto. O Hoard envia cada save alguns segundos depois de o jogo o escrever, também enquanto você joga, por isso o que você salvou antes de suspender normalmente já está no servidor, desde que o Deck tivesse conexão. O que nunca faz é trocar o save de um jogo aberto. Com o Proton, o sistema mostra qualquer jogo de Windows como Wine, por isso o Hoard procura o `.exe` do próprio jogo entre os arquivos que o Wine carregou e é assim que sabe que continua aberto. Por isso, se você suspende o Deck e depois joga no PC, o save novo do PC fica esperando que você feche o jogo no Deck.

O hábito que evita tudo isto: **feche o jogo antes de mudar de máquina.** Se o Proton deixar um processo morto para trás depois de sair, o que acontece muitas vezes, o Hoard percebe que o jogo já não está lá e segue em frente.

### Dê a ele uns segundos ao acordar

Quando o Deck acorda, o Wi-Fi demora um momento a voltar, e só então o Hoard pode procurar um save mais recente. Se você abrir um jogo nesses primeiros segundos, a transferência espera até você o fechar. Dê a ele um momento online antes de começar a jogar.

### O cartão microSD

Se um jogo está no cartão e o cartão não está inserido, o Hoard não baixa um save para uma pasta que não existe. Espera até o cartão voltar.

### As configurações ficam em cada máquina

O Deck roda a 1280×800 em uma GPU de console portátil. O seu desktop, provavelmente não. O Hoard faz backup dos arquivos de configurações como `graphics.ini` junto com o save, mas não os escreve por cima dos da outra máquina, por isso o Deck mantém os seus. Se mesmo assim os quiser copiar, há uma opção para isso ao restaurar. Mais em [sincronizar saves entre PCs](/guides/sync-game-saves-across-pcs).

### A pasta `remote` do Steam

Nos jogos do Steam, o save fica em `userdata/<UserID>/<AppID>/remote/`. A pasta acima também guarda `remotecache.vdf` e arquivos de tempo de jogo e conquistas que devem ser diferentes no Deck e no PC. Sincronize a pasta de cima à mão e cada inicialização parece um conflito. O Hoard segue só `remote/`.

### SteamOS em um celular Android (DroidDeck)

O DroidDeck roda o SteamOS dentro de um app Android. Não tem um gerenciador de serviços que inicie o motor do Hoard com o dispositivo, e fecha todos os programas quando você muda entre o modo de área de trabalho e o Modo Jogo. O Hoard sincroniza mesmo assim, mas cada modo o inicia à sua maneira:

- **Modo de área de trabalho:** com **Abrir a janela do Hoard ao entrar** ligado nas Configurações (vem ligado de fábrica), o Hoard abre quando a área de trabalho inicia e sincroniza enquanto lá está.
- **Modo Jogo:** aí nada inicia o Hoard sozinho. Ative o Decky Loader no DroidDeck e instale [o plugin Decky do Hoard](/download#decky): ele inicia o motor de sincronização quando o Modo Jogo começa. Sem ele, o que você jogar no Modo Jogo só é enviado da próxima vez que você estiver no modo de área de trabalho, e um save mais recente do seu PC também não é baixado até lá.

Se ao entrar não abrir nenhum navegador, o Hoard tenta o do celular e, se nem assim, mostra o link para abrir à mão. No terminal também dá: `hoard login`.

## Steam Cloud e Hoard ao mesmo tempo

Não se atrapalham. Em um jogo com Steam Cloud, deixe o Steam continuar a sincronizá-lo. O que o Hoard acrescenta aí é o histórico de versões, para que um save estragado em uma máquina não leve o seu progresso com ele. Em todos os outros jogos, o Hoard também trata da sincronização.

## Usa o Ludusavi no Deck?

O Ludusavi também roda no Deck, e é uma boa forma de fazer uma cópia à mão antes de tentar algo arriscado. Para levar com ele um save do Deck para o PC, você faz o backup em um, envia a cópia por um remoto Rclone que você configura e restaura no outro, toda vez que você troca. O Hoard faz esses três passos sozinho, a partir de um serviço em segundo plano que continua rodando no Modo Jogo. Você pode usar os dois. Veja [o Hoard e o Ludusavi comparados](/guides/ludusavi-alternative).

## Sem os nossos servidores

Se você prefere que os saves não saiam de casa, rode o `hoard-server` no seu PC ou em um NAS e aponte para ele tanto o Deck como o PC. Sem conta conosco, sem telemetria para nós, nada passando pelos nossos servidores. Veja [como hospedar o Hoard você mesmo](/guides/self-host-hoard).

<!-- faq -->

## Perguntas frequentes

### O Hoard funciona no modo de jogo?

Sim. O motor de sincronização é um serviço em segundo plano que inicia com o Deck, por isso faz backup e restaura sem nenhuma janela aberta. Só precisa da área de trabalho para o instalar e para acrescentar pastas à mão. Para fazer backup, restaurar uma versão ou procurar jogos novos no Modo Jogo, instale [o plugin do Hoard para Decky Loader](/download#decky).

### Uma atualização do SteamOS o remove?

Não. Tudo o que o Hoard instala fica na sua pasta pessoal, e as atualizações do SteamOS não mexem nele.

### Sincroniza jogos do Heroic, Lutris ou EmuDeck?

Sim. O Hoard procura dentro dos prefixos do Heroic, Lutris e Bottles e nas pastas do EmuDeck. Se um jogo não for detectado, aponte uma vez para a pasta de saves e ela passa a ser acompanhada como qualquer outra.

### E se joguei nos dois sem sincronizar?

O Hoard nunca sobrescreve às cegas. Compara versões, guarda uma cópia do que substitui e todas as versões anteriores ficam no histórico. Não consegue juntar duas sessões de jogo diferentes em um só save (ninguém consegue), mas você pode escolher com qual ficar.

### O Deck conta como dispositivo?

Sim. O plano gratuito inclui três dispositivos, por isso cabem um PC, um notebook e um Deck. O Pro e os servidores hospedados por você não têm limite de dispositivos.

### Posso usar a versão de linha de comando no Deck?

Sim. O comando `hoard` roda o mesmo motor sem janela, e há quem o prefira em um console portátil. Veja [a página da CLI](/cli).
