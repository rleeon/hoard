---
title: "Sincronizar saves entre ROG Ally, Legion Go, MSI Claw e o seu PC"
description: "Os consoles portáteis com Windows como o ROG Ally, o Legion Go e o MSI Claw são PCs. Sincronize os saves deles com o seu desktop automaticamente, com histórico."
order: 19
updated: 2026-12-23
---

O ROG Ally, o Legion Go e o MSI Claw rodam Windows, por isso para um jogo são só mais um PC. E esse é precisamente o problema: o seu desktop e o seu portátil guardam cada um seus próprios saves. O Steam Cloud cobre parte da sua biblioteca e a nuvem da Xbox cobre o Game Pass, mas todo o resto fica na máquina onde você jogou. O Hoard mantém os saves sincronizados entre o portátil e o desktop automaticamente: deixa de jogar em uma e o jogo espera você na outra, com todas as versões anteriores guardadas.

## O que já acompanha você

- **Os jogos do Steam com Steam Cloud** sincronizam-se sozinhos.
- **Os jogos do Game Pass e do app Xbox** usam a nuvem da Xbox, desde que você jogue a versão da Xbox nas duas máquinas.
- **Epic, GOG, Ubisoft e EA** têm saves na nuvem para alguns dos seus jogos, dentro dos seus próprios launchers. Veja [os saves na nuvem da Epic e da GOG](/guides/epic-gog-cloud-saves).

O que fica de fora: jogos em que o desenvolvedor nunca ativou a nuvem, emuladores, jogos instalados à mão e qualquer jogo em que o desktop e o portátil não usam o mesmo launcher.

## Configurar

1. **No portátil**, mude para a área de trabalho do Windows, abra a [página de download](/download) e instale o Hoard para Windows.
2. **Entre** com a conta que você usa no desktop, ou aponte o app para seu próprio servidor.
3. Abra a **Biblioteca** e veja o que o Hoard encontrou. Acrescente o que faltar apontando para a pasta, por exemplo um emulador.
4. **No desktop**, instale o Hoard com a mesma conta. Os mesmos jogos associam-se sozinhos.

O motor de sincronização é um serviço em segundo plano que inicia com o Windows, por isso continua funcionando enquanto você está no Armoury Crate, no Legion Space, no MSI Center M ou no modo Big Picture do Steam. Não precisa abrir a janela do Hoard para jogar. Prefere que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando você pedir? [Escolha quando o Hoard faz backup](/guides/back-up-game-saves#escolha-quando-o-hoard-faz-backup).

## Armadilhas dos portáteis

### Suspender não é sair

Em um portátil é muito fácil clicar no botão de ligar e guardar o aparelho com o jogo aberto. O Hoard envia cada save alguns segundos depois de o jogo o escrever, também enquanto você joga, mas nunca troca o save de um jogo aberto. Se você suspende o portátil com o jogo aberto e depois joga no desktop, o portátil só recebe o save mais recente do desktop quando você fechar o jogo nela. **Feche o jogo antes de mudar de máquina.**

### Jogos no cartão microSD

Instalar os jogos no cartão é normal em um portátil, e quase nunca afeta os saves: a maioria dos jogos guarda na sua pasta de usuário no disco interno, seja qual for o local de instalação. A exceção são os jogos que guardam ao lado da pasta de instalação; se algum não for detectado, acrescente a pasta à mão.

### Tela e configurações

O seu portátil roda a uma resolução mais baixa e com uma GPU menor do que o desktop. O Hoard faz backup dos arquivos de configurações como `graphics.ini` junto com o save, mas não os escreve por cima dos da outra máquina, por isso cada uma mantém as configurações que lhe servem. Se mesmo assim os quiser copiar, há uma opção para isso ao restaurar.

### Mesmo jogo, loja diferente

Um jogo comprado no Steam para o desktop e jogado com o Game Pass no portátil são duas instalações diferentes, e a versão da Xbox guarda os saves em um formato que só o app Xbox entende. Para compartilhar um save, jogue a versão da mesma loja nas duas.

### SteamOS ou Bazzite em vez de Windows?

Então o seu portátil é uma máquina Linux e os saves vivem dentro de prefixos do Proton, tal como em um Steam Deck. Veja [sincronizar saves entre Steam Deck e PC](/guides/sync-saves-steam-deck-pc).

## Sem os nossos servidores

Se você prefere que os saves fiquem em casa, rode o `hoard-server` no seu PC ou em um NAS e aponte as duas máquinas para ele. Sem conta conosco, sem telemetria para nós, nada passando pelos nossos servidores. Veja [como hospedar o Hoard você mesmo](/guides/self-host-hoard).

<!-- faq -->

## Perguntas frequentes

### O ROG Ally tem saves na nuvem?

Tem o que cada launcher tiver: Steam Cloud, a nuvem da Xbox e as da Epic, GOG, Ubisoft ou EA nos jogos que a suportam. Não há uma sincronização de saves para todo o sistema. O Hoard acrescenta uma para os jogos que esses deixam de fora.

### O Hoard funciona com o Armoury Crate ou o Legion Space?

Sim. O motor de sincronização do Hoard é um serviço em segundo plano do Windows, independente do launcher com que você abre os jogos.

### O portátil conta como dispositivo?

Sim. O plano gratuito inclui três dispositivos, por isso cabem um desktop, um notebook e um console portátil. O Pro e os servidores hospedados por você não têm limite de dispositivos.

### E os saves do Game Pass?

Deixe-os com a nuvem da Xbox, que os sincroniza entre as instalações do app Xbox das duas máquinas. O Hoard cobre os jogos que não têm nuvem própria.

### Posso sincronizar o portátil também com um Steam Deck?

Sim. O Hoard funciona nas duas e associa cada jogo entre o Windows e os prefixos do Proton do Deck.
