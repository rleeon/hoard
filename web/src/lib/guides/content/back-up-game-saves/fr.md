---
title: "Comment sauvegarder vos parties automatiquement"
description: "Sauvegardez vos parties PC automatiquement à chaque sauvegarde du jeu et synchronisez-les avec vos autres PC et votre Steam Deck, avec historique des versions."
order: 1
updated: 2026-12-28
---

Perdre une sauvegarde, c'est perdre des heures de progression. **Hoard** est un outil gratuit et open source (AGPL-3.0) qui sauvegarde vos parties PC automatiquement chaque fois qu'un jeu enregistre, vérifie chaque fichier en SHA-256, garde un historique complet des versions pour revenir en arrière en un clic et synchronise vos sauvegardes entre vos PC et votre Steam Deck.

## Ce que Hoard sauvegarde (et pourquoi l'automatique bat le manuel)

Les outils de sauvegarde locale manuelle ne protègent que si vous pensez à les lancer avant un crash ou un mod cassé, et une copie sur le même disque disparaît si ce disque lâche. Hoard règle les deux problèmes automatiquement, même sur un seul PC : son service en arrière-plan détecte les dossiers de sauvegarde de vos jeux et versionne chaque partie hors de la machine, soit sur **Hoard One** (notre cloud UE géré optionnel, recommandé à tous et **gratuit à vie** avec 2 Go, 3 appareils et historique complet sans carte), soit sur votre propre serveur auto-hébergé sans quota.

Même si 2 Go peuvent sembler peu au premier abord, la plupart des sauvegardes pèsent de quelques kilo-octets à quelques mégaoctets, et Hoard déduplique chaque version par hachage de contenu (les fichiers inchangés ne sont stockés qu'une fois sur tout l'historique, économisant **10x à 100x** d'espace par rapport à des copies complètes, tandis que la compression zstd accélère les transferts et allège les disques auto-hébergés). Presque tous les joueurs utilisent l'offre gratuite de 2 Go sans jamais toucher la limite.

Pour trouver où chaque jeu range ses sauvegardes, Hoard lit le manifeste communautaire PCGamingWiki (plus de 20 000 jeux) et y ajoute 10 signaux de détection : lanceurs Steam, Epic, GOG et Xbox, préfixes Proton et Wine, processus actifs, scan du disque, registre Windows et 21 préréglages d'émulateurs.

## Configurer les sauvegardes automatiques

1. **Téléchargez et installez Hoard** pour Windows, macOS ou Linux depuis la page de téléchargement.
2. Connectez-vous, ou pointez l'application vers votre serveur auto-hébergé.
3. Ouvrez la **Collection**. Hoard recherche les jeux installés et liste les sauvegardes trouvées.
4. Ajoutez les jeux à protéger. Hoard localise chaque dossier de sauvegarde automatiquement ; vous pouvez ajouter un chemin à la main si un jeu n'est pas détecté.
5. Laissez le **mode automatique** activé. Hoard surveille les dossiers de sauvegarde et les sauvegarde chaque fois qu'un jeu enregistre.

Désormais, chaque session est capturée sans que vous ayez à faire quoi que ce soit.

## Où les jeux PC rangent vraiment leurs sauvegardes

Il n'y a pas d'endroit unique, et c'est précisément pour ça qu'un outil comme celui-ci existe. En pratique, une sauvegarde atterrit dans l'un de ces endroits :

- **Dans Steam**, sous `userdata/<UserID>/<AppID>/remote/` — le dossier que Steam Cloud synchronise lui-même.
- **`Documents\My Games\…`**, ce qui se rapproche le plus d'une convention sous Windows.
- **`%APPDATA%`, `%LOCALAPPDATA%` ou `LocalLow`**, où écrivent la plupart des jeux Unity et Unreal.
- **`%USERPROFILE%\Saved Games`**, utilisé par un groupe plus restreint mais tenace de titres.
- **Le dossier d'installation du jeu lui-même**, où un nombre surprenant de titres anciens sauvegardent encore.
- **Sous Linux**, `~/.local/share` ou `~/.config` pour les jeux natifs, et dans le préfixe Proton — `steamapps/compatdata/<AppID>/pfx/drive_c/users/steamuser/…` — pour les jeux Windows.
- **Sous macOS**, `~/Library/Application Support`.

La provenance du jeu ne change presque rien : les titres GOG, Epic et itch atterrissent dans la même poignée d'endroits, car ce sont le moteur et le développeur qui décident, pas la boutique.

Pour quelques jeux populaires, une page détaille les chemins exacts, le contenu du dossier et les pièges à éviter : [Cyberpunk 2077](/guides/cyberpunk-2077-save-location), [Crimson Desert](/guides/crimson-desert-save-location), [Marvel's Spider-Man 2](/guides/spider-man-2-save-location), [Baldur's Gate 3](/guides/baldurs-gate-3-save-location) [Palworld](/guides/palworld-save-location), [Elden Ring](/guides/elden-ring-save-location) et [GTA 6](/guides/gta-6-save-location), ou parcourez [plus de 300 emplacements de sauvegardes](/saves).

## Ce qui est sauvegardé, et ce qui ne l'est pas

Un dossier de sauvegarde ne contient presque jamais que des sauvegardes, alors Hoard trie ce qu'il trouve en trois tas :

- **Les données de sauvegarde** sont sauvegardées et restaurées. C'est votre progression.
- **Les fichiers propres à une machine** — configuration, journaux et compagnie — sont envoyés pour faire partie de la sauvegarde, mais jamais réécrits par-dessus la copie d'un autre PC. Vos réglages graphiques restent les vôtres.
- **Le déchet** — caches, rapports de plantage, fichiers temporaires — est ignoré, pour qu'une sauvegarde n'enfle pas avec ce que vous ne voudriez jamais récupérer.

## Quand la sauvegarde a lieu

Hoard surveille le dossier et le capture **chaque fois que le jeu enregistre**, y compris en pleine session, puis une dernière fois quand vous quittez. Il ne capture jamais un fichier à moitié : il attend que le dossier soit calme depuis quelques secondes et, si le jeu garde encore un fichier ouvert, il attend aussi qu'il le libère. Les jeux qui enregistrent sans arrêt ont un intervalle minimum entre deux copies, pour qu'une soirée de jeu ne devienne pas cent versions.

Ce qui arrive de vos autres machines fonctionne dans l'autre sens : il attend que vous fermiez le jeu, pour que votre partie ne change jamais sous vos pieds.

Chaque capture est une version. Les instantanés sont stockés par empreinte de contenu : un fichier inchangé n'est stocké qu'une fois, et dix versions d'une sauvegarde de 2 Go qui change peu d'une session à l'autre coûtent environ 2 Go, pas 20.

### Choisissez quand Hoard sauvegarde

Sauvegarder à chaque enregistrement est le réglage par défaut, pas une règle. C'est vous qui décidez :

- **Chaque fois que le jeu sauvegarde :** le réglage par défaut. La copie part 5 secondes après la dernière écriture, et **Attendre avant de sauvegarder**, dans **Paramètres**, vous laisse choisir entre 3 et 15. Elle part au bout de 30 secondes si le jeu n'arrête jamais d'écrire. Un jeu qui sauvegarde automatiquement sans arrêt se stabilise à une version par minute.
- **Seulement à la fermeture du jeu :** **Sauvegarder à la fermeture du jeu**, dans **Paramètres**, s'applique à tous les jeux, et chaque jeu peut avoir son propre réglage. Les très longues sessions gardent une copie de sécurité toutes les quatre heures, et si Hoard ne voit pas que le jeu tourne, il sauvegarde au fil des enregistrements.
- **De temps en temps :** sur la page du jeu, le préréglage **Économie de données** fait au plus une sauvegarde toutes les 10 minutes, et **Session courte** au plus une toutes les 30 secondes.
- **Seulement quand vous le voulez :** avec **Tout manuel**, dans **Paramètres**, rien n'est envoyé ni récupéré tout seul. Vous appuyez sur **Sauvegarder maintenant**, un bouton qui marche dans tous les modes.
- **Selon votre propre planning :** `hoard backup <save-id>` sauvegarde un jeu depuis un terminal, donc cron ou le Planificateur de tâches de Windows peuvent le lancer aussi souvent que vous voulez. `hoard saves` affiche les identifiants.

## Et synchronisées sur toutes vos machines

Une sauvegarde vous protège déjà d'un fichier corrompu. Si vous jouez sur plusieurs machines, ces mêmes sauvegardes vous donnent aussi la synchronisation : installez Hoard sur vos autres PC ou un Steam Deck avec le même compte, et Hoard associe chaque jeu d'une machine à l'autre. Quand vous arrêtez de jouer sur l'une, la sauvegarde la plus récente vous attend sur la suivante. Plus d'infos dans [synchroniser ses sauvegardes entre plusieurs PC](/guides/sync-game-saves-across-pcs) et [entre Steam Deck et PC](/guides/sync-saves-steam-deck-pc).

## Sauvegarder sans passer par nos serveurs

Si vous préférez n'utiliser le cloud de personne, faites tourner `hoard-server` vous-même et pointez l'application dessus. Vos sauvegardes vont de votre PC à votre disque : aucun compte chez nous, aucune télémétrie vers nous, et rien qui passe par nos serveurs. Voir [comment auto-héberger Hoard](/guides/self-host-hoard).

## Astuce : consultez votre historique

Ouvrez l'onglet **Versions** d'un jeu pour voir chaque sauvegarde avec sa date et sa taille. De là, vous pouvez restaurer n'importe quelle version précédente en un clic. Vos sauvegardes circulent chiffrées, sont stockées dans l'UE, et vous pouvez les exporter ou les supprimer quand vous voulez.

Vous voulez voir comment Hoard se place face aux outils de sauvegarde manuelle ? Consultez notre [comparatif complet des outils de sauvegarde et synchro](/guides/game-save-sync-comparison) ou le face-à-face [Hoard contre Ludusavi](/guides/ludusavi-alternative).

<!-- faq -->

## Questions fréquentes

### Hoard est-il gratuit pour sauvegarder des parties, et 2 Go suffisent-ils ?

Oui. L'application de bureau, la CLI, le plugin Decky et le serveur sont 100 % gratuits et open source (AGPL-3.0). La sauvegarde cloud gérée (**Hoard One**) est optionnelle, recommandée pour ne rien avoir à configurer, et inclut **2 Go, 3 appareils et un historique complet gratuitement** (sans carte bancaire), ce qu'aucun autre outil open source ne fournit prêt à l'emploi. Comme les sauvegardes sont généralement très légères et que Hoard déduplique les fichiers inchangés d'une version à l'autre (**10x à 100x** moins d'espace sur l'historique qu'avec des copies complètes, plus compression zstd sur les transferts et les serveurs auto-hébergés), la plupart des joueurs n'atteignent jamais 2 Go. Pro (1,99 €/mois, 100 Go, appareils illimités) est purement optionnel, et l'auto-hébergement n'a aucune limite.

### Hoard sauvegarde-t-il pendant que je joue ?

Oui. Chaque fois que le jeu a fini d'écrire une sauvegarde et que le dossier reste calme quelques secondes, Hoard la capture, puis une dernière fois quand vous quittez. Il n'envoie jamais un fichier à moitié écrit, et les sauvegardes de vos autres machines attendent que vous fermiez le jeu. Vous préférez une sauvegarde seulement à la fermeture du jeu, au plus toutes les 10 minutes ou uniquement quand vous le demandez ? [Choisissez quand Hoard sauvegarde](/guides/back-up-game-saves#choisissez-quand-hoard-sauvegarde).

### Quelle place prennent mes sauvegardes ?

Moins qu'on ne croit. Les versions sont dédupliquées par empreinte de contenu : seule la partie réellement modifiée entre deux sessions occupe de la place — la plupart des collections tiennent largement dans quelques gigaoctets.

### Et si l'un de mes jeux n'est pas détecté ?

Pointez Hoard sur le dossier à la main et il le suivra comme les autres. La détection couvre des milliers de titres, mais un jeu qui sauvegarde à un endroit inhabituel, ou que vous avez installé à la main, a parfois besoin de l'indice.

### Est-ce qu'il sauvegarde mes mods ?

Hoard suit le dossier de sauvegarde : les mods rangés ailleurs ne font pas partie de la sauvegarde. C'est volontaire — les mods sont volumineux, ils se retéléchargent, et un dossier de mods synchronisé entre machines crée plus de problèmes qu'il n'en résout.

### L'auto-hébergement change-t-il quelque chose aux sauvegardes ?

À peine. Même détection, même capture automatique. La seule différence est un réglage par défaut : un serveur auto-hébergé élague les anciennes versions avec le temps, ce que vous pouvez désactiver dans sa configuration.
