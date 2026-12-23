---
title: "Sauvegardes GTA 6 : emplacement & backup PC, PS5, Xbox"
description: "Où sont les sauvegardes de GTA 6 sur PS5 et Xbox, chemins PC probables et comment sauvegarder et synchroniser tout dossier PC personnalisé avec Hoard."
order: 25
updated: 2026-12-23
---

GTA 6 est pour l'instant **uniquement sur consoles (PS5 et Xbox Series X|S)**, sans date officielle de sortie PC annoncée par Rockstar. Sur console, les sauvegardes restent dans le système fermé de la machine et son cloud, pas dans un dossier accessible. Voici où se trouvent les sauvegardes console, où une version PC officielle devrait enregistrer d'après les derniers titres Rockstar, et comment sauvegarder et synchroniser automatiquement **n'importe quel dossier de sauvegarde PC autonome, non listé ou personnalisé** avec [Hoard](/download) pour éviter qu'un crash ne détruise votre progression.

## Où GTA 6 stocke ses sauvegardes sur console

- **PS5 :** sur le stockage interne de la console. Avec PlayStation Plus, la PS5 envoie aussi automatiquement les sauvegardes dans le cloud PlayStation. Sans abonnement, la seule copie reste sur la console.
- **Xbox Series X|S :** sur la console, avec synchronisation automatique et gratuite vers le cloud Xbox lié à votre compte Microsoft.

Aucun de ces emplacements n'est consultable comme un dossier depuis un PC. La PS5 peut sauvegarder l'ensemble de la console sur clé USB, mais cette sauvegarde ne se restaure que sur une PS5.

## Où seront probablement les sauvegardes PC de GTA 6

Les sorties PC récentes de Rockstar utilisent toutes la même arborescence dans `Documents\Rockstar Games` :

- **GTA V Legacy :** `%USERPROFILE%\Documents\Rockstar Games\GTA V\Profiles\<ID profil>`
- **GTA V Enhanced :** `%USERPROFILE%\Documents\Rockstar Games\GTAV Enhanced\Profiles\<ID profil>`
- **Red Dead Redemption 2 :** `%USERPROFILE%\Documents\Rockstar Games\Red Dead Redemption 2\Profiles\<ID profil>`

Chaque compte a son propre sous-dossier `Profiles\<ID profil>`. Par précédent, une version PC officielle devrait utiliser `Documents\Rockstar Games\<nom du jeu>\Profiles\<ID profil>`, mais **ce chemin n'est pas encore confirmé officiellement** et cette page sera mise à jour dès la sortie PC.

Attention à OneDrive : si Windows redirige `Documents` vers OneDrive, `Rockstar Games` se retrouve dans `%USERPROFILE%\OneDrive\Documents\Rockstar Games`, ce qui peut provoquer des conflits en pleine partie. Voir [OneDrive et les sauvegardes de jeux](/guides/onedrive-game-saves).

## Sauvegarder et synchroniser GTA 6 sur PC (tout dossier ou installation autonome)

Hoard ne dépend ni de Steam Cloud, ni du Rockstar Games Launcher, ni du fait qu'un jeu soit déjà dans la base communautaire. Il travaille directement sur **des dossiers locaux sur disque** et peut donc protéger et synchroniser immédiatement toute installation PC autonome, hors Steam ou personnalisée.

Pour sauvegarder un dossier PC non listé ou personnalisé :

1. **Trouver le dossier actif.** Vérifiez `Documents\Rockstar Games`, `%APPDATA%`, `%LOCALAPPDATA%`, `%USERPROFILE%\Saved Games` ou le dossier d'installation du jeu. Le plus sûr : sauvegardez en jeu, quittez, puis cherchez `datemodified:today` dans l'Explorateur Windows sous `C:\Users\<nom>` (ou `find ~ -type f -mmin -5 -not -path '*/.cache/*'` sous Linux/Steam Deck). Voir [où sont stockées les sauvegardes PC](/guides/where-are-pc-game-saves-stored).
2. **Ajouter le dossier à la main dans Hoard.** [Téléchargez Hoard](/download) (Windows, Linux, macOS ou Steam Deck), connectez-vous à Hoard One Free (2 Go, 3 appareils, sans carte) ou à [votre propre serveur](/guides/self-host-hoard), ouvrez la **Bibliothèque** et ajoutez ce dossier une fois comme jeu personnalisé.
3. **Profiter d'un historique automatique.** À chaque sauvegarde du jeu et à la fermeture, Hoard crée un instantané dédupliqué et vérifié par SHA-256. Si un crash corrompt votre fichier, revenez à la version précédente en un clic ou synchronisez le dossier sur un autre PC ou un Steam Deck.

Vous préférez une sauvegarde seulement à la fermeture du jeu, au plus toutes les 10 minutes ou uniquement quand vous le demandez ? [Choisissez quand Hoard sauvegarde](/guides/back-up-game-saves#choisissez-quand-hoard-sauvegarde).

Pour les autres installations hors boutique, voir [synchroniser les sauvegardes des jeux hors Steam](/guides/non-steam-game-saves).

## Le cloud Rockstar sur PC

Sur GTA V et Red Dead Redemption 2 sur PC, le cloud passe par le Rockstar Games Launcher et non Steam Cloud, même pour les copies Steam. Il ne conserve que le dernier état, sans historique : une sauvegarde corrompue écrase la bonne. Hoard en complément ajoute l'historique complet.

## En attendant, vous jouez à GTA V ou Red Dead Redemption 2 sur PC ?

Les deux sont déjà sur PC, et les deux figurent dans la base communautaire de sauvegardes qu'utilise Hoard, donc aucun dossier à indiquer : Hoard trouve le dossier `Profiles` tout seul. Le launcher de Rockstar ne garde que la dernière copie ; c'est donc l'historique qui vous ramène à la sauvegarde d'hier après un crash ou un mauvais mod. La mise en place est la même que pour n'importe quel jeu : voir [comment sauvegarder vos parties](/guides/back-up-game-saves) et [comment les synchroniser entre plusieurs PC](/guides/sync-game-saves-across-pcs).

## Hoard peut-il sauvegarder les parties console ?

Non sur PS5 ou Xbox. Hoard ne gère que les fichiers locaux sur Windows, macOS, Linux et Steam Deck.

<!-- faq -->

## Questions fréquentes

### GTA 6 est-il sorti sur PC ?

Pas officiellement. GTA 6 est sorti d'abord sur PS5 et Xbox Series X|S, et Rockstar n'a pas encore annoncé de date officielle sur PC.

### Où sont les sauvegardes de GTA 6 sur PS5 et Xbox ?

Sur PS5, dans la console et dans le cloud PlayStation Plus si l'envoi automatique est actif. Sur Xbox Series X|S, sur la console et synchronisées gratuitement dans le cloud Xbox.

### Hoard peut-il sauvegarder GTA 6 sur PC si le jeu n'est pas dans la base ou sans launcher ?

Oui. Hoard suit n'importe quel dossier local sur disque, sans lien requis avec Steam ou le Rockstar Launcher. Ajoutez le dossier une fois comme jeu personnalisé pour obtenir des instantanés automatiques à chaque sauvegarde, un retour arrière en un clic après un crash et la synchro entre PC et Steam Deck.

### Que faire si le jeu écrase une seule sauvegarde auto ou plante ?

Hoard enregistre chaque écriture comme une version distincte et dédupliquée dans l'historique, même si le jeu n'utilise qu'un seul emplacement de sauvegarde automatique. Vous pouvez restaurer n'importe quelle version antérieure après un plantage.

### Le dossier de sauvegarde contient-il la progression en ligne ?

Sur les jeux Rockstar sur PC (GTA Online et Red Dead Online), la progression en ligne est stockée sur les serveurs de Rockstar, pas en local : les sauvegardes locales ne couvrent que le mode Histoire.
