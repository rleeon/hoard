---
title: "Sauvegarder et synchroniser ses émulateurs (PC & Deck)"
description: "Sauvegardez et synchronisez vos sauvegardes d'émulateur entre PC et Steam Deck : RetroArch, Dolphin, PCSX2, DuckStation, avec historique et emplacements."
order: 6
updated: 2026-12-28
---

Les sauvegardes d'émulateur se perdent facilement : fichiers de sauvegarde et save states vivent dans des dossiers éparpillés, et une réinstallation ou un nouveau PC peut effacer des années de progression. Hoard les sauvegarde automatiquement et les garde synchronisés entre vos machines, Steam Deck compris.

## Émulateurs pris en charge par Hoard

Hoard gère les fichiers de sauvegarde d'émulateur standard (`.srm`, `.sav`, cartes mémoire, dossiers de sauvegarde par jeu) et les save states. Il sait d'office où ces émulateurs rangent leurs sauvegardes :

- **Sony :** PCSX2 (PS2), DuckStation (PS1), PPSSPP (PSP), RPCS3 (PS3), shadPS4 (PS4), Vita3K (PS Vita)
- **Nintendo :** Dolphin (GameCube / Wii), Cemu (Wii U), Ryujinx, yuzu, Eden, Suyu, Citron et Sudachi (Switch), Citra / Azahar (3DS), Project64 (N64)
- **Autres :** RetroArch (multisystème), xemu (Xbox), Flycast (Dreamcast)

mGBA (GBA) et melonDS (DS) sont reconnus aussi, mais ils rangent les sauvegardes à côté de la ROM : ce dossier-là, vous l'ajoutez une fois vous-même.

Comme Hoard combine le manifeste communautaire PCGamingWiki (plus de 20 000 jeux) avec 21 préréglages d'émulateurs intégrés, la plupart des chemins sont détectés automatiquement. Pour un emplacement personnalisé, vous pouvez indiquer un dossier à la main.

## Configurer les sauvegardes d'émulateur

1. **Installez Hoard** pour Windows, macOS ou Linux et connectez-vous.
2. Ouvrez la **Collection** et vérifiez que votre émulateur y est. Sinon, ou si vous avez déplacé son dossier, ajoutez-le dans **Paramètres → Détection → Surveiller manuellement**, sous **Émulateur**. Quand un émulateur range tous les jeux dans un seul dossier, **Paramètres → Détection → Analyser un dossier** le découpe et chaque jeu a ses propres versions.
3. Gardez le **mode automatique** activé. Hoard sauvegarde chaque fois que l'émulateur enregistre, et une fois de plus quand vous quittez, et conserve un historique versionné.
4. Installez Hoard sur vos autres PC avec le même compte pour synchroniser ces sauvegardes partout — voir [synchroniser ses parties entre plusieurs PC](/guides/sync-game-saves-across-pcs).

Vous préférez une sauvegarde seulement à la fermeture du jeu, au plus toutes les 10 minutes ou uniquement quand vous le demandez ? [Choisissez quand Hoard sauvegarde](/guides/back-up-game-saves#choisissez-quand-hoard-sauvegarde).

## Ludusavi pour les émulateurs ?

Ludusavi ne fait que des sauvegardes locales manuelles d'émulateurs à moins de monter vous-même Rclone et des scripts. Hoard automatise tout d'emblée : instantanés automatiques à chaque sauvegarde, historique dédupliqué vérifié par SHA-256 et synchro entre PC et Steam Deck sur cloud UE gratuit (Hoard One, 2 Go, sans carte) ou en auto-hébergement illimité. Lisez la [comparaison complète Hoard vs Ludusavi](/guides/ludusavi-alternative).

## Sauvegardes cloud pour chaque émulateur

Aucun des émulateurs autonomes ci-dessous ne synchronise seul les sauvegardes entre machines : ce sont de simples fichiers sur votre disque. C'est une bonne nouvelle, car n'importe quel outil qui surveille le bon dossier peut les transporter. Voici où chacun les range. « Steam Deck » désigne la version Flatpak installée depuis la boutique Discover.

### Sauvegardes cloud PCSX2 (PS2)

PCSX2 écrit les cartes mémoire (fichiers `.ps2`) dans `memcards/` :

- Windows : `Documents\PCSX2\memcards`
- Linux : `~/.config/PCSX2/memcards`
- Steam Deck : `~/.var/app/net.pcsx2.PCSX2/config/PCSX2/memcards`

Une carte mémoire contient les sauvegardes de tous les jeux joués dessus, elle voyage donc d'un bloc : restaurer une version antérieure remet toute la carte en arrière, pas un seul jeu.

Le guide complet, avec cartes fichier et cartes dossier : [sauvegardes cloud pour PCSX2](/guides/pcsx2-cloud-saves).

### Sauvegardes cloud Dolphin (GameCube et Wii)

Les sauvegardes GameCube vivent sous `GC/` (images de carte mémoire ou un dossier par carte), celles de Wii dans la NAND émulée sous `Wii/` :

- Windows : `Documents\Dolphin Emulator\GC` et `\Wii`
- Linux : `~/.local/share/dolphin-emu/GC` et `/Wii`
- Steam Deck : `~/.var/app/org.DolphinEmu.dolphin-emu/data/dolphin-emu/`

Le guide complet, avec les dossiers GCI et la mémoire de la Wii : [sauvegardes cloud pour Dolphin](/guides/dolphin-cloud-saves).

### Sauvegardes cloud DuckStation (PS1)

DuckStation range les cartes mémoire dans `memcards/` et crée par défaut une carte distincte pour chaque jeu, ce qui se prête très bien à la synchronisation :

- Windows : `Documents\DuckStation\memcards` (les versions récentes utilisent `%LOCALAPPDATA%\DuckStation\memcards`)
- Linux : `~/.local/share/duckstation/memcards`
- Steam Deck : `~/.var/app/org.duckstation.DuckStation/`, sous `data/` ou `config/`

Guide complet, cartes par jeu ou partagées incluses : [sauvegardes cloud DuckStation](/guides/duckstation-cloud-saves).

### Synchroniser les sauvegardes RetroArch

RetroArch sépare `saves/` (les sauvegardes du jeu) de `states/` (les save states). Hoard suit le dossier des sauvegardes ; ajoutez `states/` comme entrée à part si vous jouez avec des états :

- Windows : `%APPDATA%\RetroArch`, ou à côté de `retroarch.exe` pour une installation portable
- Linux : `~/.config/retroarch`
- Steam Deck : `~/.var/app/org.libretro.RetroArch/config/retroarch`, ou `~/Emulation/saves/retroarch` si vous l'avez installé avec EmuDeck. Pour un guide complet avec EmuDeck et le plugin Decky de Hoard, voir [sauvegardes cloud EmuDeck](/guides/emudeck-cloud-saves).

RetroArch possède aussi un Cloud Sync intégré qui dialogue avec un serveur WebDAV que vous fournissez. C'est un choix raisonnable si vous n'utilisez que RetroArch et avez déjà un WebDAV. Hoard n'a pas besoin de WebDAV, garde un historique de versions à restaurer et couvre aussi les émulateurs autonomes.

### Sauvegardes cloud PPSSPP (PSP)

Les sauvegardes vont dans `PSP/SAVEDATA`, les états dans `PSP/PPSSPP_STATE` :

- Windows : `Documents\PPSSPP\PSP\SAVEDATA`, ou `memstick\PSP\SAVEDATA` à côté de l'exécutable pour une installation portable
- Linux : `~/.config/ppsspp/PSP/SAVEDATA`
- Steam Deck : `~/.var/app/org.ppsspp.PPSSPP/config/ppsspp/PSP/SAVEDATA`

Rien à cet endroit sous Windows ? **Settings → System → PSP Memory Stick → Show Memory Stick folder** ouvre le dossier que PPSSPP utilise. Chaque sauvegarde est un dossier à part dans `SAVEDATA` : dans Hoard, chacune a donc son propre historique, et revenir en arrière dans un jeu ne touche pas aux autres.

### Sauvegardes cloud RPCS3 (PS3)

Les sauvegardes vivent dans `dev_hdd0/home/00000001/savedata` :

- Windows : dans le dossier de RPCS3, à côté de `rpcs3.exe`
- Linux : sous `~/.config/rpcs3/`
- Steam Deck : `~/.var/app/net.rpcs3.RPCS3/config/rpcs3/`, ou `~/.config/rpcs3/` avec l'AppImage

`00000001` est le premier utilisateur de RPCS3. Si vous en avez créé un deuxième, ses sauvegardes sont sous son numéro. Chaque sauvegarde est un dossier qui commence par l'identifiant du jeu, comme `BLUS30443`, et Hoard garde un historique séparé pour chacune.

### Émulateurs Switch : Ryujinx, yuzu, Eden, Suyu, Citron, Sudachi

Ryujinx range les sauvegardes dans `bis/user/save` (sous `%APPDATA%\Ryujinx` ou `~/.config/Ryujinx`). La famille yuzu utilise `nand/user/save` dans son propre dossier sous `%APPDATA%` ou `~/.local/share`.

Il y a un piège. L'arborescence de type yuzu est `save/<compte>/<profil>/<id-du-jeu>/`, et l'identifiant de profil est généré au premier lancement de l'émulateur : il diffère donc à chaque installation. Synchronisez tout le dossier `save/` entre deux machines et chacune se retrouve avec le profil de l'autre à côté du sien, sans qu'aucun jeu ne voie la progression de l'autre. Hoard descend plutôt jusqu'au dossier propre à chaque jeu, pour que le même titre corresponde d'une machine à l'autre, quel que soit le nom du profil.

### Citra et Azahar (3DS)

Les sauvegardes sont enfouies sous `sdmc/Nintendo 3DS/<id0>/<id1>/title/…`, et `id0`/`id1` dérivent des clés de la console émulée : ils diffèrent donc aussi à chaque installation. Hoard procède comme pour la Switch : une entrée par jeu, associée entre machines.

### Les autres

- **Cemu (Wii U) :** `mlc01/usr/save`, sous `%APPDATA%\Cemu` ou `~/.local/share/Cemu`.
- **shadPS4 (PS4) :** `savedata`, sous `%APPDATA%\shadPS4` ou `~/.local/share/shadPS4`.
- **Vita3K (PS Vita) :** `ux0/user/00/savedata` dans son dossier de données.
- **mGBA, melonDS et la plupart des émulateurs de l'ère cartouche :** un `.sav` à côté de la ROM, sauf réglage contraire. Ajoutez à la main les sauvegardes du dossier des ROM.

## Sauvegardes d'émulateur sur Steam Deck

Sur Steam Deck, les émulateurs viennent généralement de Flatpak : leurs dossiers se trouvent donc sous `~/.var/app/<id>/` plutôt que dans les habituels `~/.config` ou `~/.local/share`. EmuDeck regroupe tout sous `~/Emulation/saves/`, un dossier par émulateur, et l'essentiel de son contenu est fait de liens vers ces dossiers Flatpak. Si vous en ajoutez un à la main, prenez celui qui contient les sauvegardes, comme `retroarch/saves`, et non `retroarch` : Hoard ne suit pas les liens qu'il trouve dans un dossier.

Ce qui compte sur une console portable : le moteur de Hoard tourne comme un service en arrière-plan, il sauvegarde donc en mode Jeu, pendant que vous jouez et quand vous quittez, sans aucune fenêtre ouverte. Reprenez le Deck après une session sur le PC fixe, la sauvegarde est déjà là.

## Sauvegarde et état sauvegardé, ce n'est pas pareil

Mieux vaut les distinguer, car ils ne voyagent pas de la même manière :

- Une **sauvegarde** (`.srm`, une carte mémoire, un dossier `SAVEDATA`) est la sauvegarde propre du jeu, écrite par la console émulée. Elle passe d'une machine et d'une version d'émulateur à l'autre sans problème.
- Un **save state** est une copie de la mémoire de l'émulateur. Il est lié à la version de l'émulateur, souvent au core exact, et un état créé par une version peut refuser de se charger dans une autre.

Hoard sauvegarde les deux. Ne soyez simplement pas surpris si un état venu d'une machine à jour ne s'ouvre pas sur une machine en retard : gardez vos émulateurs sur les mêmes versions et comptez sur les sauvegardes pour ce qui compte.

## Un émulateur, beaucoup de jeux

Un émulateur est un seul processus qui héberge des dizaines de titres, et c'est ce qui rend ses sauvegardes délicates pour un outil qui raisonne en « jeu en cours ». Hoard sépare les titres au lieu de traiter l'émulateur comme un bloc, chaque jeu a donc son propre historique au lieu d'un tas commun qui change à chaque lancement. Si une sauvegarde tourne mal, vous pouvez [revenir à une version antérieure](/guides/restore-a-game-save).

## Sauvegardes d'émulateur sans passer par nos serveurs

Tout ceci fonctionne de la même façon avec votre propre serveur : lancez `hoard-server`, pointez l'application dessus, et vos sauvegardes vont de votre machine à votre disque. Pas de compte chez nous, pas de télémétrie vers nous, rien ne passe par nos serveurs. Voir [comment auto-héberger Hoard](/guides/self-host-hoard).

## Astuce

Les save states dépendent d'une version précise de l'émulateur. Mettez vos émulateurs à jour de façon cohérente sur tous vos PC pour qu'un état synchronisé se charge partout.

<!-- faq -->

## Questions fréquentes

### Hoard sauvegarde-t-il aussi mes ROM ?

Non. Il suit les dossiers de sauvegarde, pas les fichiers de jeu. Les ROM sont lourdes, ne changent pas, et vous les avez déjà : il n'y a rien à versionner.

### PCSX2, Dolphin ou DuckStation ont-ils des sauvegardes cloud intégrées ?

Non. Ils écrivent les sauvegardes dans des dossiers locaux et vous laissent la synchronisation. Pointez un outil de synchro sur les dossiers ci-dessus et vos sauvegardes vous suivront d'une machine à l'autre.

### RetroArch a-t-il une synchro cloud ?

Oui, un Cloud Sync intégré qui nécessite un serveur WebDAV que vous hébergez ou louez. Hoard est l'alternative si vous préférez éviter WebDAV, voulez un historique de versions à restaurer ou jouez aussi sur des émulateurs autonomes.

### Est-ce que ça marche sur Steam Deck en mode Jeu ?

Oui. Le moteur tourne comme un service en arrière-plan : les sauvegardes sont copiées pendant que vous jouez et quand vous quittez, sans fenêtre ouverte. Les dossiers Flatpak et EmuDeck fonctionnent comme n'importe quels autres.

### Mon émulateur est une version portable. Ça fonctionne ?

Oui. Ajoutez à la main le dossier situé à côté de l'exécutable et Hoard le suit comme n'importe quel autre emplacement. C'est la configuration habituelle sur les consoles portables.

### Puis-je synchroniser des save states entre deux PC ?

Oui, et Hoard le fera. Qu'un état se charge dépend de la même version d'émulateur sur les deux machines, une limite de l'émulateur et non de la synchronisation. Les sauvegardes n'ont pas ce problème.

### Est-ce que ça marchera avec un émulateur absent de la liste ?

Très probablement. La détection couvre automatiquement les plus courants, et vous ajoutez les autres en indiquant à Hoard leur dossier de sauvegarde.

### L'auto-hébergement change-t-il quelque chose pour les émulateurs ?

Non. Même détection et même synchronisation que pour n'importe quel autre jeu. Le seul réglage par défaut qui diffère, un serveur auto-hébergé qui élague les anciennes versions avec le temps, s'applique à tous les jeux de la même façon et peut être désactivé.
