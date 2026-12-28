---
title: "Sincronizar saves do RetroArch entre PC e Steam Deck"
description: "Sincronize saves e estados do RetroArch entre PC, Steam Deck e notebook: onde ficam os .srm, Cloud Sync integrado ou sincronização automática, e as armadilhas."
order: 14
updated: 2026-12-28
---

O RetroArch guarda os saves do jogo como arquivos `.srm` em uma pasta `saves` e os estados em uma pasta `states`. Para os sincronizar entre dispositivos pode usar o Cloud Sync que vem no RetroArch, com um servidor WebDAV que você forneça você, ou uma ferramenta que vigie as duas pastas. O Hoard faz a segunda coisa automaticamente: faz backup das duas pastas sempre que o RetroArch escreve nelas e outra vez quando você sai, baixa nas outras máquinas, guarda todas as versões e percebe as instalações do EmuDeck.

## Onde o RetroArch guarda os saves

- **Windows:** `%APPDATA%\RetroArch\saves` e `\states`, ou `saves` e `states` ao lado de `retroarch.exe` se você o instalou em uma pasta própria.
- **Linux:** `~/.config/retroarch/saves`. O Flatpak usa `~/.var/app/org.libretro.RetroArch/config/retroarch/saves`.
- **Steam Deck com EmuDeck:** `~/Emulation/saves/retroarch/`, onde `saves` e `states` são links para as pastas reais. O Hoard lê o `retroarch.cfg` para saber para onde apontam de fato.
- **RetroDECK:** `~/retrodeck/saves` e `~/retrodeck/states` por padrão.
- **Em outro lugar qualquer:** **Settings → Directory** mostra as pastas que o RetroArch está usando de verdade.

## Quando o RetroArch realmente grava o save

Isto pega muita gente. O RetroArch mantém o save do jogo em memória e só escreve o `.srm` quando você fecha o jogo ou sai do RetroArch, a não ser que você tenha definido **Settings → Saving → SaveRAM Autosave Interval**. Até lá não há nada no disco: um crash ou uma bateria vazia levam tudo desde a última escrita, e nenhuma ferramenta de sincronização consegue mover um save que não foi escrito.

Defina um intervalo de gravação automática de poucos segundos. E antes de mudar de dispositivo, **saia do RetroArch**, não só do jogo: é aí que acontece a última escrita, e o Hoard nunca troca um save enquanto o RetroArch está aberto. Em um Deck, suspender não conta como sair. Prefere que o Hoard faça backup só quando o jogo fecha, no máximo a cada 10 minutos ou só quando você pedir? [Escolha quando o Hoard faz backup](/guides/back-up-game-saves#escolha-quando-o-hoard-faz-backup).

## Configure todos os dispositivos da mesma forma

- **Opções de ordenação.** **Settings → Saving** pode separar saves e estados em subpastas por nome do núcleo ou por pasta de conteúdo. Se um dispositivo ordena e o outro não, o arquivo sincronizado cai em uma pasta onde o RetroArch não procura. Use as mesmas configurações em todos.
- **Nomes das ROMs.** O `.srm` tem o nome da ROM: `Super Metroid (USA).sfc` guarda em `Super Metroid (USA).srm`. Uma ROM com outro nome no outro dispositivo não o encontra.
- **O mesmo núcleo.** Dois núcleos do mesmo console nem sempre leem os saves um do outro. Escolha um por sistema e use-o em todo lugar.
- **Versões do núcleo, para os estados.** Um estado é uma fotografia da memória do núcleo e muitas vezes não carrega em outra versão. Os saves normais não têm esse problema.

Outra armadilha com os estados: um estado inclui a memória do jogo, save incluído. Carregue um estado antigo e a escrita seguinte do `.srm` traz de volta esse save antigo. Se você usa **Auto Load State**, sincronize também os estados, para que seja o mais recente viajando.

## Cloud Sync do RetroArch ou Hoard?

Sendo justo com os dois:

- **O Cloud Sync do RetroArch** vem integrado e sincroniza saves e estados com um servidor WebDAV que você gerencia ou aluga. Funciona também em Android e iOS, o que o Hoard hoje não faz. Se você já usa o Nextcloud, que guarda versões dos arquivos por conta própria, combina bem, e é a melhor escolha se o celular faz parte da sua configuração.
- **O Hoard** não precisa de servidor WebDAV. Faz backup e sincroniza automaticamente, guarda um histórico de versões para onde voltar e cobre também os seus emuladores autônomos e os jogos de PC. Leva a pasta `saves` inteira ou, se você preferir, jogo a jogo: escolha-a em **Configurações → Detecção → Analisar uma pasta** e cada jogo passa a ter as próprias versões, então voltar atrás em um nunca mexe nos outros. Antes de confirmar, mostra o que vai mudar, e os seus arquivos atuais são guardados primeiro.

Escolha um por pasta. Duas ferramentas escrevendo os mesmos saves é a receita para conflitos.

### Ativar o Cloud Sync do RetroArch

Se você for pela via do WebDAV, leva um minuto em cada dispositivo:

1. Abra **Settings → Saving → Cloud Sync** e ative **Enable Cloud Sync**.
2. Coloque **Cloud Sync Backend** em `webdav`.
3. Escreva o URL do WebDAV. A documentação do RetroArch pede uma barra no fim. No Nextcloud é algo como `https://<your-server>/remote.php/dav/files/<user>/RetroArch/`.
4. Escreva o usuário e a senha. Se a sua conta Nextcloud usa autenticação de dois fatores, crie uma senha de app para isto.
5. Reinicie o RetroArch. A primeira sincronização começa sozinha.

Sincroniza quando o RetroArch inicia e quando você volta ao menu dele, por isso usa **Close Content** antes de sair, ou o último save pode não ser enviado.

O Hoard não precisa de nada disto: é o mesmo login em todos os dispositivos.

## Configurar com o Hoard

1. Instale o Hoard em cada dispositivo e entre com a mesma conta.
2. Abra a **Coleção** e veja se o RetroArch e o RetroArch States estão lá: um para os saves, outro para os estados. Se não estiverem, adicione-os em **Configurações → Detecção → Monitorar manualmente**, em **Emulador**.
3. Iguale as configurações acima em todos os dispositivos.
4. Jogue, saia do RetroArch e continue no outro dispositivo.

Prefere que fique em casa? Rode o `hoard-server` no seu PC ou NAS: sem conta conosco, sem telemetria para nós, nada passando pelos nossos servidores. Veja [como hospedar o Hoard você mesmo](/guides/self-host-hoard).

<!-- faq -->

## Perguntas frequentes

### O RetroArch tem saves na nuvem?

Sim, um Cloud Sync integrado que precisa de um servidor WebDAV. O Hoard é a alternativa se você não quiser manter um, quiser um histórico de versões ou também usar emuladores autônomos.

### Por que o meu save do RetroArch não sincronizou?

Quase sempre por uma de três razões: o RetroArch ainda não tinha escrito o `.srm` (continuava aberto, sem intervalo de gravação automática), os dois dispositivos separam os saves em subpastas diferentes, ou as ROMs têm nomes diferentes.

### Também posso sincronizar os estados?

Sim. O Hoard segue `states` como um elemento próprio. Se um estado carrega no outro dispositivo depende de ambos usarem a mesma versão do núcleo.

### Funciona com o EmuDeck e o RetroDECK?

Sim. O Hoard lê a configuração do RetroArch para seguir os links do EmuDeck até às pastas reais. No RetroDECK, acrescente `~/retrodeck/saves` e `~/retrodeck/states` se não aparecerem sozinhas.

### O Hoard sincroniza o RetroArch em Android?

Hoje não. O Hoard funciona em Windows, macOS, Linux e Steam Deck.
