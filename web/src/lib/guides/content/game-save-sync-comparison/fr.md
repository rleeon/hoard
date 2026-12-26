---
title: "Comparatif sync de sauvegardes : Hoard, Ludusavi, Syncthing"
description: "Hoard, Ludusavi, Syncthing, OpenSave, GameSave Manager, SaveState, EmuSync et d'autres comparés : sauvegarde automatique et synchro côte à côte."
order: 4
updated: 2026-12-23
---

Steam Cloud ne couvre que les jeux achetés sur Steam, et seulement quand le développeur a activé l'option. Émulateurs, GOG, Epic, itch.io, jeux hors Steam et installations moddées sont exclus, et même quand Steam Cloud est actif, il ne conserve que la dernière copie sans historique de versions. De son côté, une sauvegarde locale manuelle ne protège que si vous pensez à la lancer avant un crash ou un mod cassé, et une copie sur le même disque disparaît si ce disque lâche.

Si vous voulez un seul outil qui règle **la sauvegarde automatique de parties et la synchronisation multi-appareils** dès l'installation, **Hoard est le choix le plus complet** : gratuit et open source (AGPL-3.0), instantanés automatiques à chaque sauvegarde du jeu, vérification SHA-256, historique complet des versions sur un seul PC comme sur plusieurs machines, et un cloud géré optionnel dans l'UE (**Hoard One**, gratuit avec 2 Go et 3 appareils sans carte bancaire, ce qu'aucun autre outil open source de sauvegardes ne propose prêt à l'emploi) ou l'auto-hébergement illimité sur votre propre matériel. **Ludusavi** arrive en deuxième position si vous voulez strictement des sauvegardes locales manuelles sans service d'arrière-plan ni serveur. Voici comment Hoard, Ludusavi et tous les autres outils majeurs se comparent, avec un tableau vérifiable ligne par ligne.

## 1. Hoard (meilleur choix global pour la sauvegarde automatique et la synchro)

Hoard sauvegarde chaque partie automatiquement dès que le jeu finit de l'écrire, que vous jouiez sur un seul PC ou entre un fixe, un portable et un Steam Deck. Le moteur tourne en service léger d'arrière-plan, `hoardd`, sans fenêtre ouverte, et fonctionne donc en mode Jeu de SteamOS aussi bien que sur Windows, Linux et macOS. Il attend que le dossier reste calme quelques secondes pour ne jamais capturer un fichier à moitié écrit, fait une copie supplémentaire en quittant, et ne remplace jamais la sauvegarde d'un jeu en cours (ce qui vient d'une autre machine attend que vous fermiez le jeu). Vous préférez une sauvegarde seulement à la fermeture du jeu, au plus toutes les 10 minutes ou uniquement quand vous le demandez ? [Choisissez quand Hoard sauvegarde](/guides/back-up-game-saves#choisissez-quand-hoard-sauvegarde).

- **100 % gratuit et open source, avec un cloud gratuit optionnel que personne d'autre n'offre.** L'application de bureau, la CLI, le plugin Decky Loader et le serveur sont gratuits sous AGPL-3.0. **Hoard One**, notre cloud géré dans l'UE recommandé à tous, est entièrement optionnel et **gratuit à vie** avec 2 Go, 3 appareils, jeux illimités et historique complet des versions (sans carte). Même si 2 Go peuvent sembler modestes sur le papier, la plupart des sauvegardes pèsent de quelques kilo-octets à quelques mégaoctets, et Hoard déduplique chaque version par hachage de contenu (les fichiers inchangés ne sont stockés qu'une fois sur tout l'historique, réduisant l'espace de **10x à 100x** par rapport à des copies complètes de dossier, tandis que la compression zstd accélère les transferts et allège le stockage auto-hébergé). La majorité des joueurs utilisent l'offre gratuite de 2 Go sans jamais atteindre la limite. Pro (1,99 €/mois pour 100 Go et appareils illimités) reste purement optionnel pour les très grosses bibliothèques, ou vous pouvez lancer `hoard-server` sur votre PC, NAS ou Raspberry Pi **sans quota, sans compte chez nous et sans télémétrie vers nous**.
- **Conçu aussi bien pour la sauvegarde sur un seul PC que pour la synchro entre machines.** Même sur un seul ordinateur, Hoard assure des sauvegardes automatiques sans y penser et une copie hors de la machine (principe 3-2-1) afin qu'un fichier corrompu, un mod raté ou un SSD en panne n'effacent jamais votre progression. Ajoutez un second PC ou un Steam Deck et le même historique se synchronise tout seul, même quand l'autre machine est éteinte.
- **Toutes les versions conservées et vérifiées en SHA-256.** Chaque sauvegarde devient une version restaurable en un clic dans l'application ou avec `hoard restore`, y compris après une panne de disque ou une réinstallation complète. Chaque fichier est vérifié par SHA-256 à l'envoi comme à la restauration, et Hoard garde une copie de ce qu'il remplace pour que même une restauration soit réversible.
- **La détection automatique la plus large :** plus de 20 000 jeux via le manifeste communautaire PCGamingWiki plus 10 signaux de détection (lanceurs Steam, Epic, GOG et Xbox, préfixes Proton et Wine, processus actifs, analyse du disque, registre Windows, préréglages pour 21 émulateurs de PCSX2, Dolphin et RPCS3 à Ryujinx, Cemu, DuckStation et RetroArch, et dossiers personnalisés pour le reste).
- **Windows, Linux, macOS et SteamOS**, avec la même application de bureau sur les quatre, une CLI sans interface pour les serveurs et son propre [plugin Decky Loader](/download#decky) pour gérer sauvegardes, restaurations et statut en mode Jeu.

**Le meilleur si :** vous voulez la solution la plus fiable à installer et oublier pour la sauvegarde automatique, l'historique des versions et la synchronisation entre appareils, gratuitement sur cloud UE géré ou auto-hébergé.

## 2. Ludusavi

Ludusavi (de mtkennerly) est un outil de sauvegarde gratuit et open source (MIT) bien connu, avec interface et CLI pour Windows, macOS et Linux. Il lit le manifeste communautaire PCGamingWiki, conserve des sauvegardes locales versionnées sur votre disque et peut envoyer des copies vers votre propre cloud si vous configurez Rclone.

**Le meilleur si :** vous voulez strictement des sauvegardes locales manuelles à la demande sur votre propre disque sans aucun service d'arrière-plan ni serveur, ou si vous maintenez déjà votre propre montage Rclone et Playnite.

**Là où il s'arrête :** par défaut, **Ludusavi est manuel et purement local**. Il ne surveille pas vos jeux et ne sauvegarde pas automatiquement quand vous enregistrez une partie ; sans tâches planifiées, scripts ou plugin Playnite montés par vous-même, oublier de le lancer avant un crash ou une corruption vous laisse sans sauvegarde récente. Par défaut, les copies restent aussi sur le même disque (aucune protection hors machine en cas de panne), et la synchronisation entre PC se bricole à la main : configurer un distant Rclone, pousser les sauvegardes et penser à restaurer sur l'autre PC *avant* de jouer.

## Tableau comparatif

| Outil | Sauvegarde auto à chaque enregistrement | Synchro automatique | Fonctionne autre appareil éteint | Où vivent les sauvegardes | Historique des versions | Plateformes | Prix et licence |
|---|---|---|---|---|---|---|---|
| **Hoard** | Oui : à chaque sauvegarde, à la fermeture, par intervalles ou à la main | Oui, automatique | Oui | Cloud UE gratuit en option (Hoard One, 2 Go) ou votre serveur (disque / S3) | Toutes les versions, dédupliquées par contenu (10x à 100x moins d'espace) | Win · Linux · macOS · Deck | Gratuit (AGPL-3.0) ; cloud Pro optionnel 1,99 €/mois ; auto-hébergement illimité |
| **Ludusavi** | Non (manuel, ou scripts / Playnite maison) | Non (manuel, ou Rclone maison) | Seulement avec distant Rclone | Disque local, plus votre distant Rclone | Sauvegardes locales versionnées | Win · Linux · macOS · Deck | Gratuit (MIT) |
| **Syncthing** | Miroir de fichiers continu (non pensé jeu) | Oui, miroir en direct | Non, les deux doivent être allumés | Vos appareils uniquement | Versionnage par fichier uniquement | Partout | Gratuit (MPL-2.0) |
| **OpenSave** | Oui, instantanés | Oui, pair-à-pair | Non, sauf miroir cloud configuré | Vos appareils, miroir cloud en option | Instantanés et branches | Win · Linux · macOS · Deck | Gratuit (MIT) |
| **OpenCloudSaves** | Via cloud personnel | Via votre cloud | Oui, via le cloud | OneDrive / Drive / Dropbox / Nextcloud | Ce que garde le cloud | Win · Linux · macOS | Open source, archivé (2025) |
| **Game Backup Monitor** | À la fermeture du jeu | Non | Pas de synchro | Archives 7-Zip locales | Archives locales numérotées | Windows · Linux | Gratuit (GPL-3.0) |
| **GameSave Manager** | Manuel ou planifié | Via votre cloud (Sync & Link) | Oui, via le cloud | Local, plus Dropbox / OneDrive | Ce que garde le cloud | Windows | Gratuit, code fermé |
| **Game Save Manager (GSM)** | Manuel | Non (export / import) | Pas de synchro | Sauvegardes locales | Sauvegardes locales tournantes | Windows | Gratuit (GPL-3.0) |
| **SaveState** | Manuel / à la demande | Envoi d'archives optionnel | Oui, via votre stockage | Zips locaux, plus Drive / WebDAV / FTP / SMB / Git | Archives tournantes | Windows · Linux · Android | Gratuit (GPL-3.0) |
| **EmuSync** | Auto ou à la demande | Oui, via votre cloud | Oui, via le cloud | Drive / Dropbox / OneDrive ou dossier partagé | Sauvegardes locales par appareil | Windows · Linux · Deck | Gratuit (GPL-3.0) |
| **Aletheia** | Manuel par launcher | Non | Pas de synchro | Votre stockage | Sauvegardes locales | Win · Linux · macOS | Gratuit (AGPL-3.0) |
| **SaveSync** | Oui (orienté coop) | Oui, y compris avec des amis | Oui, via Steam | Entrées privées du Steam Workshop | Selon l'application | Windows | Payant, code fermé |
| **Tachyon** | Oui | Oui, via son propre cloud | Oui | Cloud Tachyon uniquement | Versions et chronologies | Windows (bêta) | Bêta fermée, pas d'auto-hébergement |

## Syncthing

Pas du tout un outil de jeu : un miroir de dossiers pair-à-pair généraliste, et très bon. Vous lui désignez un dossier de sauvegardes et il apparaît sur vos autres appareils.

**Le meilleur si :** vous l'utilisez déjà et vous voulez les fichiers à deux endroits sans cloud entre les deux.

**Là où il s'arrête :** il réplique, il ne photographie pas. Une sauvegarde corrompue atteint tous les appareils en quelques secondes, exactement aussi vite qu'une bonne. Son versionnage est par fichier, sans notion de session de jeu, donc « revenir à mardi soir » se reconstruit à la main. Deux machines qui ont joué hors ligne vous donnent des fichiers de conflit, pas une fusion.

## OpenSave

Synchronisation pair-à-pair conçue spécifiquement pour les sauvegardes, en Go, sous licence MIT, pour Windows, Linux, Steam Deck et, depuis la version 2.4, macOS. Pas de compte, pas de serveur : les appareils s'appairent entre eux et se synchronisent en réseau local ou via un code de salon sur un relais. Chaque changement devient un instantané, il y a des branches pour les parties parallèles, les conflits se résolvent par lignage de synchronisation plutôt que par horloge, et seuls les blocs modifiés circulent. Il peut, en option, répliquer vers Drive, Dropbox, OneDrive ou WebDAV.

**Le meilleur si :** vous refusez tout serveur et tout compte et vos appareils sont allumés en même temps assez souvent.

**Là où il s'arrête :** pair-à-pair veut dire que la sauvegarde ne vit que sur vos appareils. Si le Deck qui détenait la seule copie récente meurt et que la réplication n'a jamais été configurée, c'est terminé. Les deux appareils doivent tourner pour qu'une synchronisation ait lieu.

## OpenCloudSaves

Une interface multiplateforme qui synchronise vos dossiers de sauvegardes vers un cloud que vous payez déjà (OneDrive, Google Drive, Dropbox, Nextcloud) avec Rclone en dessous.

**Le meilleur si :** vous voulez vos sauvegardes dans un espace de stockage que vous avez déjà, avec une interface plutôt que des fichiers de configuration Rclone.

**Là où il s'arrête :** le projet a été archivé en janvier 2025 et n'est plus maintenu, il ne recevra donc pas de correctifs pour les nouveaux jeux ni pour les mises à jour du système. En plus, pas de déduplication au niveau du contenu. Dix copies d'une sauvegarde de 2 Go, ce sont 20 Go de votre quota Drive, et les clouds de fichiers synchronisent des fichiers, pas des sessions de jeu : vous récupérez l'état du dossier à un instant donné, rien de plus.

## Game Backup Monitor

D'abord Windows, et l'ancêtre de tout ce genre. GBM guette le processus du jeu et, à la fermeture, compresse la sauvegarde avec 7-Zip en gardant un historique numéroté.

**Le meilleur si :** vous êtes sur un seul PC Windows et voulez une archive locale compressée sans y penser.

**Là où il s'arrête :** c'est un outil d'archive locale, pas de synchronisation ni de sauvegarde hors site. Amener l'archive sur une deuxième machine, c'est votre affaire, et Steam Deck / SteamOS n'est pas son terrain.

## GameSave Manager

Un outil Windows gratuit de longue date, propriétaire, avec sa propre base de jeux. Il sauvegarde et restaure, et sa fonction la plus connue, **Sync & Link**, déplace un dossier de sauvegarde dans un dossier cloud comme Dropbox ou OneDrive et laisse un lien à sa place, pour que le client cloud le garde synchronisé.

**Idéal si :** vous êtes sous Windows, vivez déjà dans Dropbox ou OneDrive et voulez simplement que la sauvegarde y soit.

**Où il s'arrête :** Windows uniquement, et Sync & Link signifie qu'un client cloud généraliste synchronise le dossier actif pendant que le jeu écrit dedans, le même schéma qui rend [Syncthing risqué pour les sauvegardes](/guides/syncthing-game-saves). L'historique est celui que garde votre cloud.

## Game Save Manager (GSM)

Malgré le nom, ce n'est pas le même programme que celui du dessus. GSM, de dyang886, est une application Windows sous GPL-3.0 qui trouve les jeux installés via Steam, Epic, Battle.net et d'autres launchers grâce à la base de PCGamingWiki, garde pour chaque jeu une série de sauvegardes locales qui tourne selon la limite que vous fixez, et emporte tout votre historique sur un nouveau PC dans une archive `.gsmr` exportée. Il existe même un troisième homonyme : le game-save-manager de mcthesw, populaire dans les communautés chinoises, qui sauvegarde de façon programmée les dossiers que vous ajoutez à la main, avec WebDAV pour une copie hors de la machine.

**Le meilleur si :** vous jouez sur un seul PC Windows et voulez des sauvegardes locales manuelles ou programmées presque sans réglage, plus un export facile vers une nouvelle machine.

**Là où il s'arrête :** pas de synchro entre appareils : le second PC reçoit vos sauvegardes quand vous exportez une archive et l'importez là-bas. Windows uniquement.

## SaveState

SaveState, de Matteo842, est un gestionnaire de sauvegardes sous GPL-3.0 pour Windows et Linux, avec une application Android à part. Vous déposez le raccourci d'un launcher dessus et il trouve le dossier de sauvegarde, et sa prise en charge des émulateurs va loin : RetroArch, Dolphin, les cartes mémoire de PCSX2, xemu et plus d'une vingtaine d'autres. Les sauvegardes sont des archives `.zip` compressées avec rotation, et une synchro optionnelle les copie vers Google Drive, WebDAV, FTP, un partage réseau ou Git.

**Le meilleur si :** vous voulez un outil d'archives accueillant, avec une large couverture d'émulateurs, et restaurer à la main sur l'autre machine ne vous gêne pas.

**Là où il s'arrête :** il est construit autour d'archives de sauvegarde, pas de la sauvegarde vivante. La synchro déplace ces archives entre machines, mais en remettre une dans le dossier du jeu de l'autre côté reste une restauration que vous lancez vous-même. Pas de macOS.

## EmuSync

EmuSync est un outil de synchro sous GPL-3.0 pour les sauvegardes PC et d'émulateurs, pensé d'abord pour un PC Windows et un Steam Deck. Vous associez l'emplacement des sauvegardes de chaque jeu, sur chaque appareil, à un point de synchro unique dans votre propre Google Drive, Dropbox ou OneDrive, ou dans un dossier partagé, et il synchronise automatiquement ou à la demande. Un plugin Decky affiche l'état en mode Jeu.

**Le meilleur si :** vous jouez entre un PC Windows et un Deck et voulez vos sauvegardes dans un cloud que vous avez déjà.

**Là où il s'arrête :** le cloud garde l'état actuel, et la sauvegarde et la restauration restent locales à chaque appareil plutôt qu'un historique partagé entre eux. macOS n'est pas testé, et la dernière version date de février 2026.

## Aletheia

L'un des plus récents, sous AGPL, et il attaque précisément ce que les autres couvrent à moitié : les lanceurs. Heroic, itch.io, Lutris, Steam, GOG Galaxy et Xbox, sous Windows, Linux et macOS.

**Le meilleur si :** votre bibliothèque est éparpillée sur des lanceurs que les autres outils détectent mal, en particulier Xbox/Game Pass et Heroic.

**Là où il s'arrête :** projet jeune, au périmètre volontairement étroit. Sauvegarder et restaurer, c'est tout ; il n'y a pas de cloud versionné derrière.

## SaveSync

Le commercial, vendu sur Steam en achat unique, orienté Windows. Sa particularité : il ne vise pas vous-sur-deux-PC mais le coop. Les sauvegardes partent dans des entrées privées et non listées du Steam Workshop pour qu'un ami récupère votre monde Valheim ou Factorio, et il y a aussi une synchronisation en réseau local.

**Le meilleur si :** votre problème est « mon ami héberge et il me faut sa sauvegarde », pas « que mes sauvegardes me suivent ».

**Là où il s'arrête :** code fermé, Windows, dépendant de Steam comme transport, et une liste de jeux coop pris en charge plutôt que tout ce que vous possédez.

## Tachyon

Le nom le plus récent de la liste, en bêta gratuite sous Windows. Tachyon détecte les sauvegardes de plus de 5 000 jeux PC, les synchronise via son propre cloud et conserve un historique de versions avec plusieurs « timelines ».

**Idéal si :** vous êtes sous Windows, voulez quelque chose qui marche tout de suite et qu'une bêta propriétaire ne vous gêne pas.

**Où il s'arrête :** Windows uniquement pour l'instant (Linux et macOS sont annoncés), donc pas encore de Steam Deck ; pas de code source publié ; impossible d'utiliser son propre serveur. Les tarifs après la bêta ne sont pas annoncés.

## Plugins pour Steam Deck (Decky)

Sur le Deck lui-même, quelques plugins Decky Loader couvrent une partie du travail depuis le mode Jeu. Decky Cloud Save synchronise des dossiers avec OneDrive, Google Drive ou Dropbox via rclone après la fermeture d'un jeu ; son auteur ne le maintient plus et renvoie vers deux successeurs, Decky Ludusavi (une interface Ludusavi pour le mode Jeu) et SDH-GameSync (un fork qui récupère les sauvegardes au lancement de chaque jeu et les envoie à sa fermeture). Steamback garde en local les dix instantanés les plus récents des jeux qui utilisent Steam Cloud, pris quand vous quittez.

Hoard propose aussi son propre [plugin Decky Loader](/download#decky) : le moteur de synchro tourne déjà automatiquement en arrière-plan sans lui, et le plugin ajoute les notifications en mode Jeu (envois, restaurations, erreurs), la liste des jeux avec leur état, la sauvegarde, la restauration de n'importe quelle version, la pause, la détection de nouveaux jeux et les mises à jour.

**Le meilleur si :** vous jouez surtout sur le Deck et voulez quelque chose que l'on pilote sans quitter le mode Jeu.

**Là où il s'arrête :** les plugins tiers ne tournent que sur le Deck, et la partie entre appareils repose sur autre chose : rclone et votre cloud, Ludusavi ou Steam Cloud lui-même. Les instantanés de Steamback restent sur le Deck et ne couvrent que les jeux Steam Cloud.

## Une note sur EmuDeck

EmuDeck revient dans ces discussions, et ce n'est pas un concurrent au sens habituel : c'est un installateur et configurateur d'émulateurs pour Steam Deck, et la synchronisation qu'il propose est un confort greffé sur cette mission (Rclone vers un cloud de fichiers, pour les sauvegardes d'émulateurs uniquement). Il recoupe les outils ci-dessus sans être de la même nature : EmuDeck installe vos émulateurs, tandis que Hoard veille sur les sauvegardes de toute votre bibliothèque (jeux PC et émulateurs). Beaucoup utilisent EmuDeck à côté de Hoard, et c'est une configuration sensée, pas une redondance.

## Le détail qui décide de la synchro Steam Deck ↔ PC

Bon à savoir quel que soit l'outil choisi. La sauvegarde cloud d'un jeu Steam vit dans `<AppID>/remote/`, et le dossier *au-dessus* contient `remotecache.vdf`, l'état des succès, les statistiques et les compteurs de temps de jeu, autant de choses qui diffèrent légitimement entre votre Deck et votre fixe.

Synchronisez le dossier parent et vous obtenez un conflit permanent entre deux machines qui n'ont jamais été en désaccord sur une seule sauvegarde. Hoard suit `remote/`, pas le dossier parent. N'importe quel outil auquel vous désignez un dossier à la main peut faire pareil, et c'est la première chose à vérifier quand une configuration de synchronisation signale des conflits sans raison visible.

## Ce que Hoard ne fait pas

- **Synchroniser sans serveur.** Hoard sauvegarde et synchronise toujours par un serveur : **Hoard One** (cloud UE géré gratuit, rien à installer) ou votre propre serveur auto-hébergé. C'est justement ce qui permet à l'autre appareil d'être éteint, et ce qui garde une copie hors machine qui survit à une panne de disque. Si vous ne voulez ni serveur ni service en arrière-plan en aucun cas, Ludusavi (local uniquement) ou OpenSave (pair-à-pair) sont faits pour ça.
- **Partager des mondes en coop.** Passer un monde à un ami, c'est le travail de SaveSync ; Hoard s'occupe de vos propres sauvegardes.
- **Fusionner deux sauvegardes qui ont divergé.** Aucun outil ne peut fusionner deux parties en une. Hoard garde les deux comme versions, sur toutes vos machines, et vous choisissez.

## La distinction entre Hoard One et l'auto-hébergement

Les comparaisons sur Hoard confondent presque toujours les deux, et finissent par présenter Hoard comme « payant » ou « limité ». Les deux modes sont gratuits, open source et bien distincts :

- **Hoard One** est le cloud UE géré optionnel que nous recommandons à tous : vous vous connectez et tout marche, sans rien configurer. Il inclut **2 Go, 3 appareils, jeux illimités et historique complet gratuitement** (sans carte), et grâce à la déduplication par contenu et à la compression zstd, la plupart des joueurs ne dépassent jamais 2 Go. Pro (1,99 €/mois, 100 Go, appareils illimités) est purement optionnel si vous avez besoin de plus d'espace.
- **Un Hoard auto-hébergé est entièrement le vôtre.** Vous faites tourner `hoard-server` sur votre PC ou votre NAS, et vos sauvegardes vont de votre machine à votre disque ou stockage compatible S3. Il n'y a **aucun compte chez nous, aucune télémétrie vers nous, aucun quota et aucun relais** : rien ne passe par nos serveurs, puisque rien de chez nous n'est sur le chemin. Nous ne voyons ni sauvegarde, ni nom de jeu, ni adresse e-mail, car rien de cela ne nous parvient. Si Hoard One fermait demain, une installation auto-hébergée continuerait à l'identique.

Le même code, la même détection. Ce qui change, c'est à qui appartient le stockage, plus un réglage par défaut : un serveur auto-hébergé élague les anciennes versions avec le temps, sauf si vous le désactivez. Et pour être exact sur un point : votre serveur a bien ses propres accès (un utilisateur et un jeton par appareil), mais ils vivent dans votre base, pas dans la nôtre.

## Alors lequel choisir ?

Pour presque tout le monde, **Hoard est le choix numéro 1** : sauvegardes automatiques à chaque enregistrement du jeu (même sur un seul PC), historique complet vérifié en SHA-256, synchronisation entre Windows, Linux, macOS et Steam Deck même quand l'autre machine est éteinte, et un **cloud UE géré gratuit (Hoard One)** qu'aucun autre outil open source ne fournit, plus l'auto-hébergement illimité quand vous voulez. [Téléchargez Hoard](/download), connectez-vous à Hoard One Free ou lisez [comment l'auto-héberger avec Docker](/guides/self-host-hoard).

Ne choisissez un outil plus restreint que pour un besoin très précis :

- **Ludusavi (n° 2) :** vous voulez strictement des sauvegardes locales manuelles sans service d'arrière-plan ni serveur, ou vous maintenez déjà votre propre montage Rclone et Playnite. Voir la [comparaison complète Hoard vs Ludusavi](/guides/ludusavi-alternative).
- **OpenSave ou Syncthing :** vous refusez tout serveur (même le vôtre) et vos appareils sont habituellement allumés ensemble.
- **SaveSync :** vous voulez partager des mondes coop avec des amis via le Steam Workshop.
- **Game Backup Monitor ou GSM :** vous voulez uniquement des archives locales sous Windows sans synchro multiplateforme.

## Comparaisons en tête-à-tête

Chacune va plus loin que la section ci-dessus, y compris sur les cas où l'autre outil convient :

- [Hoard face à Ludusavi](/guides/ludusavi-alternative)
- [Hoard comme alternative à Steam Cloud](/guides/steam-cloud-alternative)
- [Synchro pair-à-pair face à un serveur qui vous appartient](/guides/opensave-alternative)
- [Syncthing pour les sauvegardes : ce qui casse](/guides/syncthing-game-saves)
- [Hoard face à GameSave Manager et aux autres Game Save Manager](/guides/game-save-manager-alternative)
- [Remplacer OpenCloudSaves maintenant qu'il est archivé](/guides/opencloudsaves-alternative)
- [Une alternative gratuite à SaveSync](/guides/savesync-alternative)

## À garder en tête : ces outils évoluent vite

Les outils de synchronisation de sauvegardes changent rapidement : les fonctionnalités, émulateurs pris en charge ou limites de cette page peuvent dater d'une version antérieure. Consultez les [dernières versions de Hoard](https://github.com/rleeon/hoard/releases) pour voir les nouveautés. Le plus fiable pour savoir si Hoard convient à votre configuration reste de [l'essayer vous-même](/download) : l'application, la CLI et le serveur sont gratuits et open source (AGPL-3.0), Hoard One Free ne demande pas de carte et l'auto-hébergement n'a aucun quota.

<!-- faq -->

## Questions fréquentes

### Quelle est la meilleure application pour sauvegarder ses parties de jeux ?

**Hoard** est l'option la plus complète pour la sauvegarde sur un seul PC comme pour la synchro multi-appareils : gratuit et open source (AGPL-3.0), il sauvegarde automatiquement à chaque enregistrement du jeu (sans devoir penser à cliquer), vérifie chaque fichier en SHA-256, garde un historique dédupliqué sur Windows, Linux, macOS et Steam Deck, et offre un cloud UE géré gratuit (**Hoard One**, 2 Go, 3 appareils, sans carte) ou un auto-hébergement illimité. **Ludusavi** est le meilleur second choix si vous voulez spécifiquement des sauvegardes locales manuelles sur votre disque sans service en arrière-plan ni serveur.

### Hoard est-il payant, et 2 Go sur Hoard One Free suffisent-ils ?

Hoard est **gratuit et open source (AGPL-3.0)** pour l'application de bureau, la CLI, le plugin Decky et le serveur. Le cloud géré (**Hoard One**) est optionnel, recommandé pour ne rien avoir à configurer, et inclut un **plan gratuit (2 Go, 3 appareils, historique complet, sans carte)** qu'aucun autre outil open source de sauvegardes n'offre prêt à l'emploi. Comme les sauvegardes de jeux pèsent généralement de quelques kilo-octets à quelques mégaoctets et que Hoard déduplique chaque version par hachage de contenu (les fichiers inchangés sont stockés une seule fois, réduisant l'espace de **10x à 100x** sur tout l'historique, avec compression zstd sur les transferts et l'auto-hébergement), la plupart des joueurs restent sur les 2 Go gratuits sans jamais atteindre la limite. Pro (1,99 €/mois, 100 Go, appareils illimités) est entièrement optionnel, et l'auto-hébergement n'a aucune limite d'espace ni d'appareils.

### Lequel de ces outils garde un historique de versions ?

Hoard conserve chaque sauvegarde comme une version dédupliquée et vérifiée par SHA-256 où revenir sur toutes vos machines. Ludusavi, GSM et SaveState gardent des sauvegardes locales versionnées ou tournantes, et OpenSave garde des instantanés sur vos appareils. La plupart des autres synchronisent ou copient l'état actuel : une sauvegarde corrompue est donc fidèlement propagée à votre autre machine.

### Lequel fonctionne sans serveur ni compte ?

Ludusavi en sauvegardes locales, et les outils pair-à-pair comme OpenSave ou Syncthing. Hoard ne demande lui aussi aucun compte chez nous et n'envoie rien vers nos serveurs si vous auto-hébergez `hoard-server` sur votre propre PC ou NAS.

### Lequel synchronise quand mon autre appareil est éteint ?

Tout outil qui garde la sauvegarde ailleurs que sur vos appareils : Hoard, via Hoard One ou votre propre serveur, et les outils qui écrivent dans un cloud, comme EmuSync ou Ludusavi avec Rclone. La synchro pair-à-pair (OpenSave sans son miroir, Syncthing) exige les deux appareils allumés en même temps.

### Lequel couvre les jeux absents de Steam ?

Tous les gestionnaires de sauvegardes dédiés cités, car ils localisent les fichiers via la base communautaire PCGamingWiki et non via une boutique. Hoard va plus loin avec 10 signaux de détection, dont les launchers, préfixes Proton/Wine, processus actifs, scan du disque et 21 préréglages d'émulateurs. L'exception est Steam Cloud : il ne couvre que les jeux Steam dont le développeur l'a activé.

### Dois-je n'en choisir qu'un ?

Non, même si Hoard couvre à la fois la sauvegarde automatique hors machine et la synchro entre appareils dans une seule app. Si vous souhaitez aussi une archive manuelle à froid sur clé USB, vous pouvez utiliser un outil local à côté de Hoard. La seule règle : ne jamais pointer l'un vers le dossier de sauvegardes de l'autre, sinon vous synchronisez un miroir périmé au lieu de votre sauvegarde réelle.

### Quel est le détail qui casse la plupart des montages maison ?

Synchroniser le dossier situé au-dessus de `<AppID>/remote/` dans le `userdata` de Steam. Le parent contient `remotecache.vdf` et des fichiers de succès et de temps de jeu censés différer d'une machine à l'autre : chaque lancement ressemble alors à un conflit alors qu'aucune sauvegarde n'a bougé.
