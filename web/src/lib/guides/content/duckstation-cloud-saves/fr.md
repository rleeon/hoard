---
title: "Sauvegardes cloud DuckStation : PS1 (PC & Steam Deck)"
description: "DuckStation n'a pas de cloud intégré. Synchronisez vos cartes mémoire PS1 entre PC et Steam Deck avec historique : chemins, types de cartes et pièges."
order: 16.5
updated: 2026-12-28
---

DuckStation ne synchronise pas vos sauvegardes tout seul : vos cartes mémoire PS1 restent dans un dossier local sur la machine utilisée. [Hoard](/download) ajoute la synchronisation cloud automatique et l'historique des versions. Chaque fois que DuckStation écrit sur une carte, il sauvegarde votre dossier `memcards`, récupère les nouvelles cartes sur vos autres PC et votre Steam Deck et garde chaque version antérieure.

## Où DuckStation range vos sauvegardes

DuckStation enregistre les cartes mémoire PlayStation 1 (fichiers `.mcd`) dans un dossier `memcards` :

- **Windows :** `%LOCALAPPDATA%\DuckStation\memcards`. Les anciennes installations utilisent `Documents\DuckStation\memcards`, et les versions portables gardent `memcards` à côté de l'exécutable.
- **Linux :** `~/.local/share/duckstation/memcards`.
- **Steam Deck (Flatpak) :** `~/.var/app/org.duckstation.DuckStation/data/duckstation/memcards` (parfois `config/duckstation/memcards` sur d'anciens builds). Avec EmuDeck, `~/Emulation/saves/duckstation` pointe dessus.
- **macOS :** `~/Library/Application Support/DuckStation/memcards`.

Vérifiez le dossier actif dans **Settings → Folders** dans DuckStation. Hoard détecte automatiquement Windows, Linux et le Flatpak du Steam Deck ; sur macOS ou en version portable, indiquez `memcards` une fois.

## Carte par jeu ou carte partagée

Dans **Settings → Memory Cards**, DuckStation propose deux modes pour le Slot 1 :

- **Separate Card Per Game (Title) (recommandé) :** un fichier `.mcd` par identifiant de jeu (ex. `SLUS-00707_1.mcd`). Seul le jeu lancé change sur disque et l'historique reste propre par titre.
- **Shared Card :** tous les jeux partagent `shared_card_1.mcd` (128 Ko).

Quel que soit votre choix, **utilisez le même réglage sur chaque machine**. Sinon, les noms de fichiers diffèrent et l'autre appareil voit une carte vide.

## Fonctionnement au quotidien

Jouez sur PC et sauvegardez en jeu. Dès que `memcards` ne bouge plus, Hoard envoie les fichiers `.mcd` modifiés, compressés et vérifiés en SHA-256. Dès que le Steam Deck est en ligne, Hoard télécharge la nouvelle version avant le lancement. Les deux machines n'ont pas besoin d'être allumées en même temps. Vous préférez une sauvegarde seulement à la fermeture du jeu, au plus toutes les 10 minutes ou uniquement quand vous le demandez ? [Choisissez quand Hoard sauvegarde](/guides/back-up-game-saves#choisissez-quand-hoard-sauvegarde).

Avec Decky Loader, [le plugin Decky de Hoard](/download#decky) vous laisse sauvegarder, restaurer n'importe quelle version ou mettre en pause sans quitter le mode Jeu, et vous prévient quand une sauvegarde part ou arrive.

## Pièges à connaître

- **Fermez DuckStation, pas seulement le jeu.** Hoard ne remplace jamais une carte tant que l'émulateur est ouvert ; mettre le Steam Deck en veille laisse le processus ouvert.
- **Même région de disque.** NTSC-U (`SLUS`), PAL (`SLES`) et NTSC-J (`SLPS`) ont des identifiants différents et ne partagent pas leurs cartes par jeu.
- **Les save states cassent entre versions.** `savestates/` dépend de la version exacte de DuckStation. Hoard synchronise les vraies cartes mémoire par défaut ; ajoutez `savestates/` à la main uniquement si vous gardez la même version partout.

## Mise en place

1. [Installez Hoard](/download) sur PC et Steam Deck et connectez-vous à Hoard One Free (2 Go, 3 appareils, sans carte) ou à [votre propre serveur](/guides/self-host-hoard).
2. Ouvrez la **Collection** et vérifiez que DuckStation y est. Sinon, ou avec une version portable, ajoutez-le dans **Paramètres → Détection → Surveiller manuellement**, sous **Émulateur**, et indiquez votre dossier `memcards`.
3. Vérifiez que les deux appareils utilisent le même mode de carte mémoire.
4. Jouez, sauvegardez en jeu puis fermez DuckStation.

## Hoard One ou votre propre serveur

Hoard est gratuit et open source (AGPL-3.0). **Hoard One** est notre serveur géré dans l'UE, gratuit avec 2 Go et 3 appareils. En auto-hébergement avec `hoard-server` sur un PC, un NAS ou un Raspberry Pi, il n'y a ni compte chez nous, ni télémétrie vers nous, ni quota. Voir [auto-héberger Hoard](/guides/self-host-hoard) et [sauvegarder les émulateurs](/guides/back-up-emulator-saves).

<!-- faq -->

## Questions fréquentes

### DuckStation a-t-il des sauvegardes cloud intégrées ?

Non. DuckStation écrit ses cartes mémoire PS1 dans un dossier local `memcards` sans synchronisation. Hoard surveille ce dossier et le synchronise automatiquement avec historique.

### Puis-je synchroniser DuckStation entre Windows et Steam Deck ?

Oui. Hoard détecte DuckStation sous Windows et dans le Flatpak ou EmuDeck du Steam Deck pour les réunir dans un même historique.

### Carte par jeu ou carte partagée pour la synchro ?

Carte par jeu (Separate Card Per Game) : chaque titre garde son propre `.mcd`, ce qui rend l'historique plus clair et les envois plus légers. Assurez-vous d'avoir le même mode sur chaque machine.

### Hoard synchronise-t-il les save states de DuckStation ?

Pas par défaut, car ils peuvent devenir incompatibles après une mise à jour. Vous pouvez ajouter `savestates` à la main en gardant la même version de DuckStation partout.

### Cela fonctionne-t-il avec DuckStation sur Android ?

Pas pour l'instant. Hoard tourne sur Windows, macOS, Linux et Steam Deck.
