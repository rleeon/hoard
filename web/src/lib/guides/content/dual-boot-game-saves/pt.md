---
title: "Sincronizar saves entre Windows e Linux em um PC com dual boot"
description: "Um PC, dois sistemas, duas pastas de saves. Sincronize os saves entre Windows e Linux automaticamente, e por que compartilhar uma pasta NTFS falha."
order: 18
updated: 2026-11-30
---

Em um PC com dual boot, o mesmo jogo tem dois saves separados: um na sua pasta de usuário do Windows e outro dentro de um prefixo do Proton no Linux. O Steam Cloud liga os dois nos jogos que o suportam; todo o resto separa-se da primeira vez que você muda de sistema. O Hoard os mantém sincronizados automaticamente. Instale-o nos dois sistemas com a mesma conta, e o save de cada jogo acompanha você seja qual for o sistema que você inicia.

## Por que um jogo tem dois saves

O disco é o mesmo, mas as pastas de saves não:

- **No Windows**, um jogo escreve em `Documents`, `Saved Games` ou em uma das pastas `AppData` em `C:\Users\<seu usuário>`.
- **No Linux**, o mesmo jogo de Windows roda através do Proton e escreve dentro do seu próprio prefixo: `~/.local/share/Steam/steamapps/compatdata/<AppID>/pfx/drive_c/users/steamuser/`, seguido do mesmo caminho do Windows.

Duas cópias de um save, em dois sistemas que nunca estão ligados ao mesmo tempo. Jogue onde você jogar por último, o outro sistema não sabe. O Hoard procura nos dois lugares e os associa por jogo, de modo que o save do Windows e o do Linux viram duas versões de um mesmo histórico.

## O que o Steam Cloud já cobre

Nos jogos do Steam com Steam Cloud, o Steam sincroniza sozinho o save entre a sua instalação do Windows e a do Proton. Aí, o que o Hoard acrescenta é o histórico: o Steam guarda só o save atual, por isso um estragado substitui o bom nos dois sistemas. Nos jogos sem Steam Cloud, e em tudo o que está fora do Steam, o Hoard também trata da sincronização.

## Por que não compartilhar simplesmente uma pasta no disco do Windows?

É a primeira ideia de quase todo mundo: apontar o Linux para os saves da partição do Windows e pronto. Costuma falhar de três maneiras:

- **Inicialização rápida e hibernação.** Quando o Windows se desliga com a inicialização rápida ativa, deixa a partição meio hibernada, e o Linux a monta só de leitura ou recusa-se. O seu jogo não consegue escrever o save.
- **NTFS com o Proton.** Usar prefixos do Proton ou bibliotecas do Steam a partir de um disco NTFS é uma fonte conhecida de problemas de permissões e de nomes de arquivos. No Linux, os jogos funcionam melhor em um sistema de arquivos do Linux.
- **Os links são substituídos.** Ligar a pasta de saves de um sistema dentro do outro funciona até um jogo, uma atualização ou uma reinstalação trocar o link por uma pasta de verdade, sem avisar.

Deixar cada sistema guardar os saves onde o jogo os espera, e sincronizá-los entre eles, evita os três.

## Configurar

1. **No Windows**, instale o Hoard e entre na sua conta.
2. **No Linux**, instale o Hoard a partir da [página de download](/download) e entre com a mesma conta.
3. **Abra uma vez cada jogo do Proton no Linux**, para que o prefixo exista. Antes disso não há pasta onde pôr o save.
4. Veja a **Biblioteca** nos dois sistemas: devem aparecer os mesmos jogos em cada um, e o Hoard os associa por jogo.

## A armadilha que só o dual boot tem

Com dois PCs separados, o save espera no servidor até a outra máquina o pedir. Em um PC com dual boot, a "outra máquina" é o mesmo computador depois de reiniciar, e isso muda um hábito.

O Hoard envia um save alguns segundos depois de o jogo o escrever, quando a pasta fica parada. **Se você salva e reinicia logo a seguir, o envio pode ainda não ter acontecido**, e o outro sistema inicia sem o seu último progresso. Ele se atualiza da próxima vez que você voltar a iniciar o primeiro, mas até lá pode ter jogado sobre o save antigo.

Portanto: saia do jogo, dê um momento ao Hoard, confirme no app que o save está atualizado, e só depois reinicie.

## Versões nativas de Linux

Alguns jogos têm versão nativa de Linux além da de Windows. As duas nem sempre usam o mesmo formato de save, e algumas os guardam em lugares completamente diferentes. Se você quer o mesmo save nos dois sistemas, o mais seguro é rodar também no Linux a versão de Windows com o Proton: no Steam, **Propriedades → Compatibilidade** e force uma versão do Proton. Assim os dois sistemas rodam o mesmo jogo e escrevem os mesmos arquivos.

## Configurações e dispositivos

As configurações gráficas podem ser diferentes entre os dois sistemas, por isso o Hoard faz backup dos arquivos de configurações como `graphics.ini` mas não os escreve por cima dos do outro sistema. Se mesmo assim os quiser copiar, há uma opção para isso ao restaurar.

Cada sistema operacional conta como um dispositivo próprio, por isso um PC com dual boot usa dois dos três do plano gratuito. O Pro e os servidores hospedados por você não têm limite de dispositivos.

Prefere que os saves fiquem em casa? Rode o `hoard-server` em um NAS ou em outra máquina e aponte os dois sistemas para ele. Sem conta conosco, sem telemetria para nós, nada passando pelos nossos servidores. Veja [como hospedar o Hoard você mesmo](/guides/self-host-hoard).

<!-- faq -->

## Perguntas frequentes

### O Steam Cloud sincroniza entre Windows e Linux?

Sim, nos jogos que o suportam: o Steam guarda uma cópia na nuvem por conta, seja qual for o sistema em que você joga. Não guarda histórico, e não cobre jogos sem Steam Cloud nem nada fora do Steam.

### Posso deixar os meus saves na partição NTFS compartilhada?

Não é recomendável. A inicialização rápida pode deixar a partição só de leitura no Linux, e o Proton tem problemas conhecidos com NTFS. É mais confiável que cada sistema guarde os seus saves no seu lugar e sincronizá-los.

### Por que o meu save não apareceu depois de reiniciar?

O mais provável é que o envio não tivesse terminado quando você reiniciou. Volte a iniciar o primeiro sistema, deixe o Hoard enviar e confirme no app antes de mudar outra vez.

### Um PC com dual boot conta como um só dispositivo?

Não, conta como dois: cada sistema operacional conta como um dispositivo próprio. No plano gratuito são dois de três; o Pro e os servidores hospedados por você não têm limite.

### E se um jogo tiver versão nativa de Linux?

Os saves dela podem não coincidir com os da versão de Windows. Para compartilhar um save, rode também no Linux a versão de Windows com o Proton.
