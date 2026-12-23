---
title: "Save corrompido? Como recuperar sua partida"
description: "Um save que não carrega nem sempre está perdido. Onde achar uma cópia intacta (backups do jogo, Steam Cloud, Windows, OneDrive) e como evitar perder de novo."
order: 12
updated: 2026-12-23
---

Um save que não carrega raramente está perdido para sempre. Na maior parte das vezes existe uma cópia boa em algum lugar: um backup feito pelo próprio jogo, a cópia do Steam Cloud, uma versão anterior guardada pelo Windows ou pelo OneDrive, ou o save em outro PC. Mas a ordem importa, porque um passo errado pode escrever a cópia estragada por cima da boa. Comece por aqui.

## Primeiro: pare e copie a pasta

1. **Feche o jogo** e não comece um jogo novo nesse slot. Cada gravação a partir de agora pode empurrar uma cópia mais antiga para fora.
2. **Copie a pasta de saves inteira** para a área de trabalho ou para um pen drive. Assim, tudo o que você tentar a seguir pode ser desfeito. Se você não sabe onde fica a pasta, veja [onde os jogos de PC guardam os saves](/guides/where-are-pc-game-saves-stored).
3. **Coloque em pausa tudo o que sincroniza essa pasta.** Steam Cloud (jogo a jogo, em **Propriedades → Geral**), OneDrive, Syncthing. Caso contrário, o arquivo estragado pode chegar ao único lugar que ainda tem uma cópia boa.

## Confirme que está mesmo corrompido

Há coisas que parecem corrupção e não são:

- **O jogo foi atualizado** e os saves antigos não carregam, ou precisam de um patch. Veja as notícias ou o fórum do jogo.
- **Faltam mods.** Os jogos da Bethesda, sobretudo, avisam quando faltam plugins e podem recusar um save que os usava. Reinstale os mods primeiro.
- **Está em outra conta.** Alguns jogos arquivam os saves sob o ID da sua conta do Steam ou da Ubisoft, por isso outra conta vê o slot vazio.
- **O arquivo só está online.** Com o OneDrive, um save com o ícone da nuvem foi tirado do disco para liberar espaço. Clique com o botão direito e escolha **Sempre manter neste dispositivo**.

Um save com **0 KB**, ou muito mais pequeno do que os do lado, está mesmo estragado: a escrita foi cortada pela metade.

## Onde pode estar uma cópia boa

Siga a ordem. As primeiras são mais rápidas e têm mais chances de dar certo.

### 1. Os backups do próprio jogo

Muitos jogos guardam uma cópia de reserva sem avisar. Procure na pasta de saves arquivos que acabem em `.bak`, `_old` ou `.backup`, e slots de gravação automática extras. Alguns casos conhecidos:

- **Elden Ring** escreve `ER0000.sl2.bak` ao lado do save.
- **Stardew Valley** guarda uma cópia `_old` de cada quinta, que é o dia anterior do jogo.
- **Terraria** guarda arquivos `.bak` de personagens e mundos.
- **Minecraft Java** guarda `level.dat_old` dentro de cada mundo.

Para usar um, coloque de lado o arquivo estragado (já copiou a pasta) e mude o nome do backup para o nome original.

### 2. Steam Cloud

O Steam Cloud guarda a cópia **mais recente**, não um histórico. Só ajuda se o save se estragou depois do último envio, por exemplo porque o jogo travou e o arquivo mau nunca chegou a ser sincronizado. Você pode ver e baixar o que o Steam guarda de cada jogo em [store.steampowered.com/account/remotestorage](https://store.steampowered.com/account/remotestorage) e voltar a pôr o arquivo no lugar à mão.

### 3. Versões anteriores do Windows

Clique com o botão direito na pasta de saves e abra **Propriedades → Versões Anteriores**. Se o Histórico de Arquivos ou a Proteção do Sistema estavam ativos nesse disco, aparecem aqui cópias antigas da pasta, e pode abri-las para tirar os arquivos de que você precisa. Se a lista estiver vazia, nenhum dos dois estava ativo.

### 4. O histórico de versões do OneDrive

Se o OneDrive faz backup da sua pasta `Documentos`, muitos saves estão lá sem você saber. Em onedrive.com, clique com o botão direito no arquivo do save e escolha **Histórico de versões** para baixar uma versão anterior. O OneDrive as guarda durante um tempo limitado, e os arquivos apagados também passam algum tempo na lixeira dele.

### 5. As suas outras máquinas

Jogou há pouco em um portátil ou em um Steam Deck? A cópia dele pode ser anterior ao problema. Copie-a antes que essa máquina sincronize a estragada.

### 6. Se o arquivo foi apagado, e não estragado

Veja primeiro a Lixeira. Depois, uma ferramenta de recuperação de arquivos pode encontrá-lo, desde que você deixe de escrever nesse disco. Cada instalação e cada transferência reduzem as chances.

## Quando não aparece nada

Para alguns jogos populares, a comunidade tem editores de saves ou ferramentas de reparação capazes de reconstruir um arquivo danificado: procure o nome do jogo com "save repair". Caso contrário, a resposta honesta é que a única cópia que conta é a que foi feita antes do problema.

## Por que os saves se estragam

- **Um crash ou um corte de luz no meio da escrita.** O jogo estava salvando quando morreu.
- **O disco cheio.** O jogo não conseguiu acabar de escrever e deixou um arquivo truncado.
- **Uma ferramenta de sincronização copiou-o no meio da escrita**, ou dois PCs editaram o mesmo save e uma das cópias ganhou.
- **Um mod** escreveu algo que o jogo não consegue voltar a ler.
- **Um disco falhando**, o que costuma notar-se também em outros arquivos.

## Nunca mais ficar sem save

Todas as recuperações acima dependem da sorte: que o jogo tenha feito um backup, ou que o Steam ainda não tenha sincronizado. Um backup com versões tira a sorte da equação. É o que faz o Hoard: faz backup de cada save automaticamente sempre que o jogo o escreve, assim que a pasta fica parada, por isso um backup nunca é um arquivo pela metade. Todas as versões ficam guardadas. Quando algo se estraga, abre o **Histórico** do jogo e restaura a última boa com um clique; o seu save atual é guardado primeiro, por isso até isso se pode desfazer. E como o Hoard também mantém os saves sincronizados, a cópia no notebook ou no Steam Deck nunca é uma cópia antiga e esquecida: todas as suas máquinas trabalham com o mesmo histórico. Prefere que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando você pedir? [Escolha quando o Hoard faz backup](/guides/back-up-game-saves#escolha-quando-o-hoard-faz-backup).

Uma dica para perceber quando se estragou: uma queda brusca de tamanho entre duas versões costuma indicar um save truncado. Mais em [como restaurar um save antigo](/guides/restore-a-game-save).

Se você prefere que os backups fiquem em casa, rode o `hoard-server` no seu PC ou NAS. Sem conta conosco, sem telemetria para nós, nada passando pelos nossos servidores. Veja [como hospedar o Hoard você mesmo](/guides/self-host-hoard).

<!-- faq -->

## Perguntas frequentes

### Um save corrompido pode ser reparado?

Raramente no próprio arquivo. Alguns jogos têm ferramentas de reparação da comunidade, mas quase sempre recuperar significa encontrar uma cópia mais antiga: o backup do jogo, o Steam Cloud, o Windows ou o OneDrive, ou outro PC.

### O Steam Cloud guarda versões antigas dos meus saves?

Não. Só guarda o arquivo atual. Se um save estragado já foi enviado, o Steam Cloud também tem o estragado.

### Verificar os arquivos do jogo repara um save corrompido?

Não. A verificação compara os arquivos do jogo com os do Steam, não os seus saves. Ajuda se o próprio jogo estiver danificado, mas não devolve a você o progresso.

### Por que o meu save tem 0 KB?

O jogo começou a escrevê-lo e nunca acabou: um crash, um corte de luz ou o disco cheio. Procure ao lado um arquivo `.bak` ou `_old`, ou uma versão anterior em outro lugar.

### Como evito que volte a acontecer?

Com backups com versões, que nunca são feitos no meio de uma escrita. O Hoard faz isso automaticamente sempre que o jogo salva, esperando o arquivo ficar completo, e guarda cada versão, por isso você pode voltar a qualquer uma.
