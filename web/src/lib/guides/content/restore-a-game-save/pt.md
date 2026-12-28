---
title: "Como restaurar um save antigo"
description: "Save corrompido, mod estragado ou uma escolha de que você se arrepende? Volte a uma versão anterior, passo a passo, sem perder o que você tem agora."
order: 3
updated: 2026-12-28
---

Uma má decisão no jogo, um arquivo corrompido ou um mod que quebra tudo — às vezes só precisa voltar atrás. Como o Hoard guarda um histórico completo de versões de cada save, restaurar um anterior leva segundos. E como esse histórico está no servidor e é compartilhado por todas as suas máquinas, pode voltar atrás a partir de qualquer PC ou Steam Deck, não só daquele onde deu errado.

## Restaurar uma versão anterior

1. Abra o **Hoard** e vá até o jogo na sua **Coleção**.
2. Abra a aba **Versões**. Você verá cada backup com data e tamanho.
3. Escolha a versão que você quer e clique em **Restaurar**.
4. O Hoard volta a escrever esse snapshot na pasta de save do jogo. O seu save atual é guardado primeiro, por isso a restauração é reversível.

## Restaurar em um PC novo ou reinstalado

1. Instale o Hoard e entre com a sua conta.
2. Instale o jogo e procure-o na **Coleção**, que também mostra o que você tem na nuvem. Se aparecer **Na nuvem**, clique em **Vincular** para ligá-lo à pasta dele neste PC.
3. Restaure a versão mais recente, ou uma mais antiga, e continue jogando.

Como o Hoard localiza as pastas de saves com o manifesto comunitário da PCGamingWiki (mais de 20 000 jogos) mais detecção de launchers e Proton/Wine, sabe onde colocar um save restaurado mesmo em uma instalação limpa, sem procurar caminhos à mão.

## Quando um save fica corrompido ou um mod o quebra

Um jogo que trava ao carregar, um mod que reescreveu o que não devia, um autosave que caiu no meio de uma escrita: a solução é a mesma. Abra as **Versões** do jogo, escolha a última versão anterior ao problema e restaure-a. As datas e os tamanhos costumam bastar para ver onde deu errado — uma queda súbita de tamanho é bom sinal de que um save ficou truncado.

Se você não tem a certeza de qual é a boa, restaure a candidata mais provável e confirme dentro do jogo. Tentar de novo não custa nada, porque a versão que você acabou de substituir também ficou guardada.

## O que uma restauração faz mesmo

Três coisas que vale a pena saber, porque são as que tornam seguro experimentar:

1. **O seu save atual é capturado primeiro.** A restauração é reversível: o que você substituiu vira uma versão do histórico como outra qualquer.
2. **Só se baixa o que falta.** Os arquivos já em disco com o conteúdo certo são aproveitados tal como estão, por isso restaurar um save grande depois de uma pequena alteração move alguns megabytes e não a pasta inteira.
3. **Os arquivos próprios desta máquina ficam intactos.** A configuração e os registros ao lado do save são copiados, mas não escritos por cima das suas cópias locais: os seus controles e as suas configurações gráficas sobrevivem a uma restauração vinda de outro PC.

## Restaurar sem passar pelos nossos servidores

Se você roda seu próprio `hoard-server`, as restaurações funcionam exatamente da mesma maneira, só que as versões vêm da sua máquina e não da nossa. Não há conta conosco, nem telemetria para nós, nem nada que passe pelos nossos servidores. Veja [como hospedar o Hoard você mesmo](/guides/self-host-hoard).

## Dica

As restaurações nunca são destrutivas: o save que você substitui é primeiro capturado como nova versão, por isso você pode sempre desfazer uma restauração restaurando a entrada anterior. Passar de backups locais manuais para o Hoard acrescenta captura automática a cada gravação mais um histórico versionado e verificado com SHA-256 fora da máquina, a partir do qual pode restaurar mesmo depois de uma falha de disco.

<!-- faq -->

## Perguntas frequentes

### Restaurar sobrescreve o meu progresso atual?

Só depois de o seu save atual ter sido capturado como uma nova versão. Se você restaurar a errada, restaure a entrada anterior e fica onde você estava.

### Até onde vai o histórico?

No Hoard One, até ao início: nenhum plano tem limite de versões. O único limite é o que você definir, **Versões a guardar** em **Configurações → Versões**, e nem esse apaga a versão mais recente de cada jogo ou as que você protegeu com o escudo. Um servidor self-hosted, por padrão, vai removendo aos poucos as versões antigas: o histórico recente fica completo e o antigo mais espaçado. Você pode desligar isso na configuração dele para guardar tudo.

### Posso restaurar em um PC onde o jogo ainda não está instalado?

Instale primeiro o jogo para que a pasta de saves exista, e depois restaure. O Hoard sabe onde cada jogo espera os seus saves, por isso escreve o snapshot no lugar certo sem ter que procurar o caminho.

### Funciona entre Windows e um Steam Deck?

Sim. O mesmo jogo guarda em lugares diferentes em cada um — no Deck, dentro do prefixo Proton — e o Hoard escreve a versão restaurada onde essa máquina a espera.

### Restaurar é diferente em um servidor self-hosted?

Quase nada. Mesma app, mesma restauração em um clique. A diferença está em até onde você pode voltar: por padrão, um servidor self-hosted vai removendo aos poucos as versões antigas com o tempo, e pode desligar isso na configuração dele.
