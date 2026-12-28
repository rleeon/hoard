---
title: "Sauvegardes cloud EmuDeck : synchro Steam Deck & PC"
description: "Synchronisez automatiquement vos émulateurs EmuDeck entre Steam Deck et PC avec historique : chemins ~/Emulation/saves, plugin Decky et réglages."
order: 14.5
updated: 2026-12-28
---

EmuDeck configure vos émulateurs sur Steam Deck et regroupe leurs dossiers sous `~/Emulation/saves/`, mais les garder synchronisés avec un PC Windows ou Linux — avec un vrai historique de versions — est un autre sujet. [Hoard](/download) sauvegarde et synchronise vos émulateurs EmuDeck en arrière-plan depuis le mode Jeu, propose un [plugin Decky Loader](/download#decky) et associe directement les dossiers du Deck aux mêmes émulateurs sur votre PC.

## Comment EmuDeck range les sauvegardes

EmuDeck crée un dossier par émulateur dans `~/Emulation/saves/` (ou `<microSD>/Emulation/saves/` sur carte SD). La plupart sont des liens symboliques vers le Flatpak de chaque émulateur (`~/.var/app/<id>/...`), tandis que RetroArch enregistre directement dans `~/Emulation/saves/retroarch/saves`.

Chemins courants d'EmuDeck :

- **RetroArch :** `~/Emulation/saves/retroarch/saves` (et `states`)
- **PCSX2 (PS2) :** `~/Emulation/saves/pcsx2/saves`
- **Dolphin (GameCube / Wii) :** `~/Emulation/saves/dolphin/GC` et `Wii`
- **DuckStation (PS1) :** `~/Emulation/saves/duckstation/saves`
- **PPSSPP (PSP) :** `~/Emulation/saves/ppsspp/saves`
- **RPCS3 (PS3) :** `~/Emulation/saves/rpcs3/saves`
- **Cemu (Wii U) :** `~/Emulation/saves/cemu/saves`

## Sauvegarder EmuDeck à la main

Copier `~/Emulation/saves` sur une clé USB ressemble à une sauvegarde, mais ce n'en est peut-être pas une : là où un dossier est un lien, vous risquez de copier le lien et non les sauvegardes qui sont derrière. Le wiki d'EmuDeck met lui-même en garde contre cela.

Pour récupérer les vrais fichiers, fermez vos émulateurs, passez en **mode Bureau**, ouvrez Konsole et créez une archive qui suit les liens :

```
tar -chzf ~/emudeck-saves.tar.gz -C ~/Emulation saves
```

C'est le `h` qui suit les liens. Si EmuDeck est sur une carte microSD, remplacez `~/Emulation` par le dossier de la carte. Un avertissement sur un fichier manquant signale en général un lien vers un émulateur que vous n'avez pas installé, et le reste est copié quand même. Mettez ensuite `emudeck-saves.tar.gz` ailleurs que sur le Deck.

Vous avez ainsi une copie d'un jour donné. Pour une nouvelle version après chaque sauvegarde, laissez faire Hoard. Vous préférez une sauvegarde seulement à la fermeture du jeu, au plus toutes les 10 minutes ou uniquement quand vous le demandez ? [Choisissez quand Hoard sauvegarde](/guides/back-up-game-saves#choisissez-quand-hoard-sauvegarde).

## EmuDeck CloudSync face à Hoard

Le CloudSync d'EmuDeck repose sur Rclone vers Google Drive, OneDrive ou Dropbox, mais ne conserve que le dernier état : une carte mémoire corrompue écrase la bonne copie sans historique où revenir.

Hoard reconnaît 21 émulateurs sur Windows, Linux, macOS et Steam Deck (Flatpak et EmuDeck), relie les dossiers différents de chaque plateforme, garde **chaque version dédupliquée par empreinte de contenu** et vérifie chaque fichier en SHA-256.

## Installer Hoard avec EmuDeck et Decky

1. Sur le Steam Deck, passez en **Mode Bureau**, ouvrez [la page de téléchargement](/download) et lancez **Hoard Setup** pour Linux. L'installation reste dans votre dossier personnel et résiste aux mises à jour de SteamOS.
2. Connectez-vous à **Hoard One Free** (2 Go, 3 appareils, sans carte) ou à [votre propre serveur](/guides/self-host-hoard).
3. Ouvrez la **Collection** : Hoard détecte seul les émulateurs installés. Si EmuDeck est sur une carte microSD, ajoutez une fois le dossier de chaque émulateur dans **Paramètres → Détection → Surveiller manuellement**.
4. Optionnel : installez [le plugin Decky de Hoard](/download#decky) pour sauvegarder, restaurer n'importe quelle version, mettre en pause et chercher de nouveaux jeux sans quitter le mode Jeu, avec une notification à chaque envoi, restauration ou erreur.
5. Installez Hoard sur votre PC Windows ou Linux avec le même compte et activez les mêmes émulateurs.
6. Revenez en mode Jeu : `hoardd` tourne en arrière-plan sans fenêtre.

## Pièges à éviter

- **Ne lancez pas deux outils sur le même dossier :** désactivez EmuDeck CloudSync pour les émulateurs gérés par Hoard.
- **Ajoutez le dossier qui contient les sauvegardes, pas celui du dessus :** `~/Emulation/saves/retroarch` ne contient que des liens, et Hoard ne suit pas les liens à l'intérieur d'un dossier. Ajoutez plutôt `~/Emulation/saves/retroarch/saves`. Ce que Hoard détecte seul pointe déjà au bon endroit.
- **Fermez l'émulateur avant de changer d'appareil :** la mise en veille ne ferme pas le processus.
- **Harmonisez les réglages de cartes mémoire :** même mode sur PC et Deck dans [PCSX2](/guides/pcsx2-cloud-saves), [Dolphin](/guides/dolphin-cloud-saves) et [DuckStation](/guides/duckstation-cloud-saves).
- **Carte microSD :** si la carte est retirée, Hoard attend sans écrire dans un chemin vide.

## Hoard One ou votre propre serveur

Hoard est gratuit et open source (AGPL-3.0). Utilisez **Hoard One** (hébergé dans l'UE, gratuit avec 2 Go et 3 appareils) ou faites tourner `hoard-server` sur votre PC, NAS ou Raspberry Pi sans compte chez nous, sans télémétrie vers nous et sans quota. Voir [auto-héberger Hoard](/guides/self-host-hoard) et [synchroniser Steam Deck et PC](/guides/sync-saves-steam-deck-pc).

<!-- faq -->

## Questions fréquentes

### Hoard fonctionne-t-il avec EmuDeck sur carte microSD ?

Oui. Ajoutez une fois les dossiers de sauvegarde situés sur la carte. Si la carte est absente, Hoard met en pause jusqu'à son retour.

### Hoard propose-t-il un plugin Decky Loader pour le mode Jeu ?

Oui. Le moteur tourne déjà sans plugin en mode Jeu, et [le plugin Decky de Hoard](/download#decky) ajoute la liste de vos jeux avec l'état de chacun : sauvegarder, restaurer n'importe quelle version, mettre en pause, en chercher de nouveaux, et une notification à chaque envoi, restauration ou erreur.

### Puis-je synchroniser EmuDeck avec un PC Windows ?

Oui. Hoard associe automatiquement le même émulateur entre le Steam Deck (EmuDeck/Flatpak) et Windows, même avec des chemins différents.

### Dois-je laisser EmuDeck CloudSync actif avec Hoard ?

Non. Gardez un seul outil par dossier d'émulateur pour éviter qu'ils ne s'écrasent mutuellement.

### Hoard synchronise-t-il les save states d'EmuDeck ?

Par défaut il synchronise les vraies sauvegardes et cartes mémoire, car les save states cassent d'une version à l'autre. RetroArch dispose d'un preset dédié aux états, et vous pouvez ajouter manuellement les autres dossiers d'états si vos versions sont identiques.
