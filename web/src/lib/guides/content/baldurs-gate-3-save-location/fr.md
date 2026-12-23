---
title: "Emplacement des sauvegardes de Baldur's Gate 3 (PC et Steam Deck)"
description: "Où Baldur's Gate 3 range ses sauvegardes sous Windows, Steam Deck et Mac, sauvegarde ou mod, le mode Honneur, et comment sauvegarder et synchroniser."
order: 23
updated: 2026-12-23
---

Sous Windows, Baldur's Gate 3 range ses sauvegardes dans `%LOCALAPPDATA%\Larian Studios\Baldur's Gate 3\PlayerProfiles\Public\Savegames\Story`, un dossier par sauvegarde. C'est le chemin que donne Larian dans sa propre FAQ. Vous trouverez ci-dessous les chemins sur Steam Deck et Mac, ce qui se trouve à côté des sauvegardes, le mode Honneur et comment tout garder sauvegardé et synchronisé entre votre PC et votre Steam Deck.

## Où Baldur's Gate 3 range ses sauvegardes

- **Windows :** `%LOCALAPPDATA%\Larian Studios\Baldur's Gate 3\PlayerProfiles\Public\Savegames\Story`
- **Steam Deck** (version native, par défaut depuis septembre 2025) : `~/.local/share/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`
- **Steam Deck avec Proton, et autres PC sous Linux :** `~/.local/share/Steam/steamapps/compatdata/1086940/pfx/drive_c/users/steamuser/AppData/Local/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`
- **Mac :** `~/Documents/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`

Depuis le Hotfix 34, en septembre 2025, le Steam Deck fait tourner une version native du jeu qui sauvegarde hors de Proton, dans le premier dossier ci-dessus. Larian ne prend en charge cette version que sur Steam Deck : les autres PC sous Linux continuent de lancer la version Windows via Proton, avec les sauvegardes dans le préfixe Proton que Steam garde pour lui ; `1086940` est l'identifiant Steam du jeu. Les sauvegardes d'avant le changement restent dans ce préfixe. Avec Steam Cloud activé, les plus récentes arrivent seules dans le nouveau dossier ; sinon, copiez une fois le dossier `Savegames` depuis le mode Bureau. Si le jeu est installé sur la carte microSD, le dossier `compatdata` de ce préfixe est sur la carte.

## Ce qui est une sauvegarde et ce qui ne l'est pas

Chaque sauvegarde est **un dossier** dans `Story`, avec un fichier `.lsv` et une miniature. Tout ce qui l'entoure est autre chose :

- **`Mods`** (sous `Baldur's Gate 3`) contient les fichiers des mods.
- **`modsettings.lsx`** (sous `PlayerProfiles\Public`) est la liste des mods activés et leur ordre de chargement.
- **Les réglages**, comme les graphismes et les commandes, sont des fichiers de configuration à côté du profil, pas une partie d'une sauvegarde.

Le piège, ce sont les mods. Une sauvegarde créée avec des mods attend les mêmes mods actifs au chargement. Si vous déplacez une sauvegarde moddée sur un autre PC, emportez la liste des mods, sinon le jeu signale des mods manquants et la sauvegarde risque de ne pas se charger comme prévu.

## Quelle taille prennent les sauvegardes de Baldur's Gate 3

Une sauvegarde seule reste légère. Le problème, c'est que chaque sauvegarde que vous gardez, manuelle, rapide ou automatique, est un dossier de plus dans `Story`, et elles s'accumulent au fil d'une longue campagne. Il est courant que le dossier `Story` dépasse 1 Go, et certains en atteignent plusieurs.

Pour l'alléger, supprimez depuis l'écran de chargement du jeu les sauvegardes que vous ne rechargerez jamais, ou supprimez leurs dossiers dans `Story`, jeu fermé. Gardez les plus récentes et celles où vous voudriez revenir avant un grand choix.

## Le mode Honneur

Le mode Honneur n'a qu'une seule sauvegarde, que le jeu écrase au fil de la partie, et si votre groupe tombe, la partie Honneur est terminée (vous pouvez continuer en mode Personnalisé, sans l'Honneur). Sauvegarder ce fichier, c'est votre choix : une copie avant un combat difficile est techniquement un retour en arrière, et certains la veulent justement après un plantage ou un bug, tandis que d'autres y voient une triche. Un outil de sauvegarde garde les versions de toute façon ; en restaurer une, c'est entre vous et les dés.

## Baldur's Gate 3 a-t-il des sauvegardes cloud ?

Oui. Sur Steam, il utilise Steam Cloud, qui garde les dernières sauvegardes synchronisées entre les machines d'un même compte. Il ne conserve que l'état actuel : si une sauvegarde est corrompue ou cassée par la mise à jour d'un mod, c'est cette version qui se synchronise.

## Sauvegarder à la main

1. Fermez complètement le jeu.
2. Copiez tout le dossier `PlayerProfiles` depuis le chemin ci-dessus (il contient `Savegames` et `modsettings.lsx`).
3. Pour restaurer, fermez le jeu et recopiez-le.

## Sauvegarde et synchro automatiques avec Hoard

[Hoard](/download) sauvegarde le dossier chaque fois que le jeu enregistre, et une fois de plus quand vous quittez, puis garde toutes les versions : une sauvegarde cassée par la mise à jour d'un mod ou un patch n'est qu'à une restauration. Il garde aussi le dossier synchronisé entre vos PC et un Steam Deck. Vous préférez une sauvegarde seulement à la fermeture du jeu, au plus toutes les 10 minutes ou uniquement quand vous le demandez ? [Choisissez quand Hoard sauvegarde](/guides/back-up-game-saves#choisissez-quand-hoard-sauvegarde).

1. Installez Hoard et connectez-vous à Hoard One, recommandé pour tout le monde, ou pointez-le vers [votre propre serveur](/guides/self-host-hoard).
2. Ouvrez la **Bibliothèque**. Baldur's Gate 3 est détecté à partir de votre bibliothèque Steam et de la base de données communautaire des sauvegardes.
3. Jouez. La première version apparaît dans l'historique peu après la première sauvegarde du jeu.

Chaque copie ajoute une version contenant toutes les sauvegardes. Pour revenir en arrière, ouvrez l'historique et [restaurez une version antérieure](/guides/restore-a-game-save) ; ce qui se trouve sur votre PC est sauvegardé avant, donc essayer une ancienne version n'est jamais un aller simple.

### Les gros dossiers de sauvegardes

Hoard traite le dossier `Story` entier comme une seule sauvegarde, donc c'est la taille du dossier qui compte. Mais chaque sauvegarde qu'il contient est un fichier à part, et une copie n'envoie que les fichiers nouveaux ou modifiés : les sauvegardes déjà stockées ne sont ni renvoyées ni stockées une deuxième fois. Dix versions du dossier prennent donc à peine plus de place qu'une seule, pas dix fois plus.

Avec l'offre gratuite de Hoard One, une sauvegarde peut faire jusqu'à 1 Go, et vous pouvez monter à 1,5 Go dans l'application, sous **Compte**, **Taille par sauvegarde**. [Pro](/pricing) passe à 10 Go par sauvegarde et 100 Go au total. Sur votre propre serveur, c'est vous qui fixez la limite : `max_snapshot_size_mb` dans sa configuration, 4 Go dans le fichier d'exemple. Si le dossier dépasse la limite, Hoard vous prévient et attend qu'il change ; rien n'est touché sur votre PC.

<!-- faq -->

## Questions fréquentes

### Où sont les sauvegardes de Baldur's Gate 3 sur Steam Deck ?

Avec la version native, par défaut depuis septembre 2025 : `~/.local/share/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`. Si vous avez forcé Proton dans les propriétés du jeu, elles sont dans son préfixe : `~/.local/share/Steam/steamapps/compatdata/1086940/pfx/drive_c/users/steamuser/AppData/Local/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`.

### Puis-je déplacer une sauvegarde moddée sur un autre PC ?

Oui, à condition que l'autre PC ait les mêmes mods installés et activés dans le même ordre. Copiez `modsettings.lsx` avec la sauvegarde et installez les mêmes fichiers de mods.

### Puis-je sauvegarder une partie en mode Honneur ?

La sauvegarde est un dossier ordinaire, donc oui, n'importe quel outil peut la copier. Que la restaurer respecte l'esprit du mode, c'est à vous de voir.

### Pourquoi ma sauvegarde de Baldur's Gate 3 n'est-elle pas copiée ?

Le plus souvent, le dossier `Story` a dépassé la limite par sauvegarde, 1 Go avec l'offre gratuite de Hoard One. Supprimez les sauvegardes inutiles depuis l'écran de chargement du jeu, ou montez la limite à 1,5 Go sous **Compte**, **Taille par sauvegarde**.

### Pourquoi ma sauvegarde signale-t-elle des mods manquants ?

Elle a été créée avec des mods qui ne sont plus actifs. Réactivez les mêmes mods, dans le même ordre, et elle se charge normalement.
