---
title: "Sauvegardes hors Steam : Heroic, Lutris et Steam Deck"
description: "Où les jeux hors Steam, Heroic, Lutris, sans DRM et dossiers personnalisés sauvegardent sur PC et Steam Deck, et comment les synchroniser avec Hoard."
order: 11.5
updated: 2026-12-28
---

Steam Cloud ne couvre que les jeux achetés sur Steam où le développeur l'a activé. Tout le reste — installeurs hors ligne GOG, jeux itch.io, titres lancés via Heroic, Lutris ou Bottles, raccourcis hors Steam sur Steam Deck et installations autonomes sur PC — n'a pas de Steam Cloud. [Hoard](/download) suit directement les dossiers locaux sur disque, détecte des milliers de jeux hors Steam et permet d'ajouter n'importe quel dossier personnalisé en un clic avec historique complet.

## Où les jeux hors Steam rangent leurs sauvegardes

Ils utilisent généralement les mêmes emplacements que sous Windows, placés dans un préfixe Wine ou Proton sur Linux et Steam Deck :

| Configuration | Emplacement habituel |
|---|---|
| **Windows (sans DRM, itch.io, autonome)** | `Documents\My Games`, `%USERPROFILE%\Saved Games`, `%APPDATA%`, `%LOCALAPPDATA%`, `AppData\LocalLow`, ou le dossier d'installation |
| **Steam Deck (jeu non-Steam dans Steam)** | `~/.local/share/Steam/steamapps/compatdata/<ID à 10 chiffres>/pfx/drive_c/users/steamuser/...` |
| **Heroic (Epic, GOG, Amazon sur Linux/Deck)** | `~/Games/Heroic/Prefixes/default/<Jeu>/pfx/drive_c/users/steamuser/...` (ou `drive_c/users/<nom>/`) |
| **Lutris** | `~/Games/<jeu>/drive_c/users/<nom>/...` |
| **Bottles** | `~/.var/app/com.usebottles.bottles/data/bottles/bottles/<bouteille>/drive_c/users/<nom>/...` |

Deux pièges fréquents sur Steam Deck :

- **Identifiants aléatoires de préfixe :** un raccourci hors Steam reçoit un numéro à 10 chiffres dans `compatdata/`. Supprimer le raccourci de Steam peut effacer tout le préfixe et ses sauvegardes si rien n'a été sauvegardé avant.
- **Installations autonomes ou non listées :** même hors boutique et hors base de données, le jeu écrit des fichiers ordinaires sur disque.

## Trouver le dossier de n'importe quel jeu en 60 secondes

1. Lancez le jeu, sauvegardez et quittez proprement.
2. **Windows :** dans l'Explorateur sous `C:\Users\<nom>`, cherchez `datemodified:today` et triez par date de modification (vérifiez aussi le dossier d'installation).
3. **Linux / Steam Deck :** exécutez `find ~ -type f -mmin -5 -not -path '*/.cache/*'` dans le terminal pour voir le fichier modifié.

Voir aussi [où sont stockées les sauvegardes PC](/guides/where-are-pc-game-saves-stored).

## Sauvegarder et synchroniser les jeux hors Steam avec Hoard

1. [Installez Hoard](/download) sur PC et Steam Deck et connectez-vous à **Hoard One Free** (2 Go, 3 appareils, sans carte) ou à [votre propre serveur](/guides/self-host-hoard).
2. Ouvrez la **Collection** : Hoard analyse la base communautaire (20 000+ jeux) ainsi que les préfixes Heroic, Lutris, Bottles et Proton, ainsi que les raccourcis non-Steam ajoutés à Steam.
3. Pour un jeu autonome ou non listé, **ajoutez son dossier une fois à la main**.
4. Jouez normalement : Hoard crée des instantanés dédupliqués et vérifiés par SHA-256 à chaque sauvegarde et à la fermeture, sans jamais écrire dans un jeu ouvert.

Vous préférez une sauvegarde seulement à la fermeture du jeu, au plus toutes les 10 minutes ou uniquement quand vous le demandez ? [Choisissez quand Hoard sauvegarde](/guides/back-up-game-saves#choisissez-quand-hoard-sauvegarde).

Sur Steam Deck, `hoardd` tourne en arrière-plan en mode Jeu et [le plugin Decky de Hoard](/download#decky) vous laisse sauvegarder, restaurer n'importe quelle version, mettre en pause et chercher de nouveaux jeux sans en sortir, et vous prévient quand une sauvegarde part, arrive ou échoue.

## Hoard One ou votre propre serveur

Hoard est gratuit et open source (AGPL-3.0). Utilisez **Hoard One** (serveur UE, 2 Go et 3 appareils gratuits) ou lancez `hoard-server` sur votre PC, NAS ou Raspberry Pi sans compte chez nous, sans télémétrie vers nous et sans quota. Voir [auto-héberger Hoard](/guides/self-host-hoard).

<!-- faq -->

## Questions fréquentes

### Steam Cloud fonctionne-t-il pour les jeux hors Steam ajoutés à Steam ?

Non. Ajouter un exécutable externe crée un raccourci et un préfixe Proton, mais Steam ne synchronise jamais ses sauvegardes.

### Que deviennent les sauvegardes si je retire un jeu non-Steam sur Steam Deck ?

Steam peut supprimer son préfixe `compatdata/<ID à 10 chiffres>` avec toutes les sauvegardes dedans. Sauvegarder le dossier avec Hoard garde chaque version à l'abri.

### Hoard peut-il synchroniser un jeu absent de toute base de données ?

Oui. Hoard suit n'importe quel dossier local sur disque sans dépendre d'un launcher, avec instantanés automatiques, retour arrière après plantage et synchro multi-appareils.

### Puis-je synchroniser entre Windows et Heroic ou Lutris sur Steam Deck ?

Oui. Hoard associe le dossier Windows de votre PC au dossier correspondant du préfixe Proton ou Wine sur Steam Deck dans un seul historique.

### Comment Hoard sait-il qu'un jeu sous Proton ou Wine est encore ouvert ?

Grâce au `.exe` du jeu lui-même. Sous Proton et Wine, le système présente tout jeu Windows comme Wine : Hoard cherche donc l'exécutable du jeu parmi les fichiers que Wine a chargés et le reconnaît comme n'importe quel autre jeu. C'est ainsi qu'une sauvegarde venue d'une autre machine attend que vous quittiez le jeu, et que Hoard en fait une copie de plus quand vous le quittez.

### Hoard écrase-t-il les réglages graphiques entre PC et Steam Deck ?

Par défaut Hoard sauvegarde les fichiers de réglages sans écraser ceux d'une autre machine lors de la restauration, ce qui préserve la résolution du Deck.
