---
title: "Comment synchroniser vos parties entre plusieurs PC"
description: "Jouez sur votre fixe, votre portable et votre Steam Deck sans perdre votre progression : synchro automatique des parties entre PC, avec historique."
order: 2
updated: 2026-12-28
---

Si vous jouez sur plus d'un ordinateur — un fixe à la maison et un portable en déplacement — Hoard garde vos sauvegardes synchronisées pour que vous repreniez toujours là où vous en étiez.

## Comment fonctionne la synchronisation

Hoard sauvegarde chaque partie vers votre cloud et récupère la dernière version sur vos autres machines. Quand vous finissez de jouer sur un PC, la sauvegarde la plus récente vous attend sur le suivant.

Les sauvegardes se synchronisent entre appareils de deux façons. Le cloud d'une boutique (Steam Cloud, Epic, GOG) envoie à la fermeture les fichiers déclarés par le jeu et les récupère avant le lancement, mais seulement pour les jeux dont le développeur l'a activé, seulement dans le launcher de cette boutique et seulement la dernière copie. Un outil de synchro travaille sur le dossier de sauvegarde lui-même, donc peu importe d'où vient le jeu.

Hoard est de la seconde sorte. Étape par étape :

1. Il surveille le dossier de sauvegarde de chaque jeu. Quand le jeu enregistre et que le dossier ne bouge plus depuis quelques secondes, Hoard envoie les fichiers modifiés, compressés, vers votre serveur : Hoard One ou le vôtre.
2. Il recommence quand vous quittez le jeu.
3. Vos autres machines voient la nouvelle version et la téléchargent avant que vous y jouiez. Elles n'ont pas besoin d'être allumées en même temps : la dernière sauvegarde attend sur le serveur.
4. Chaque envoi est une version de l'historique, donc la copie synchronisée n'est jamais la seule.

Vous préférez une sauvegarde seulement à la fermeture du jeu, au plus toutes les 10 minutes ou uniquement quand vous le demandez ? [Choisissez quand Hoard sauvegarde](/guides/back-up-game-saves#choisissez-quand-hoard-sauvegarde).

## Configurer la synchronisation

1. Installez **Hoard** sur chaque PC où vous jouez (Windows, macOS ou Linux).
2. Connectez-vous avec le **même compte** sur chaque machine, ou reliez-les au même serveur auto-hébergé.
3. Ajoutez les mêmes jeux à votre **Collection** sur chaque PC. Hoard les associe par jeu, donc une sauvegarde faite sur l'un apparaît sur les autres.
4. Gardez le **mode automatique** activé. Hoard envoie à chaque sauvegarde du jeu et télécharge la dernière version avant que vous commenciez.

## Vous venez de Ludusavi ?

Ludusavi gère des sauvegardes locales manuelles et peut pousser des copies vers un cloud via Rclone, mais l'automatisation comme la synchro entre appareils restent à bricoler soi-même : planifier les copies, configurer un distant Rclone et penser à restaurer sur l'autre PC avant de jouer.

Hoard automatise tout d'emblée. Il associe le manifeste communautaire PCGamingWiki (plus de 20 000 jeux) à 10 signaux de détection, envoie automatiquement à chaque sauvegarde du jeu et récupère la dernière version avant de jouer, avec un historique dédupliqué vérifié par SHA-256 sur tous vos PC. Pas de distant Rclone, pas de scripts, cloud UE gratuit inclus (**Hoard One Free**, 2 Go, 3 appareils, sans carte) et auto-hébergement illimité à tout moment. Voir la [comparaison complète Hoard vs Ludusavi](/guides/ludusavi-alternative).

## Éviter les conflits

Hoard gère les conflits : il compare les dates de modification et conserve une copie locale de toute sauvegarde remplacée, donc une synchro ne détruit jamais la progression en silence. Si un jeu tourne encore ou qu'une sauvegarde a été modifiée il y a quelques secondes, Hoard attend.

## Steam Deck et PC de bureau

Le montage à deux machines le plus courant est aussi celui qui casse le plus souvent quand on le fait à la main, et presque toujours pour la même raison.

Sous Windows, la sauvegarde d'un jeu peut se trouver dans `Documents\My Games\…` ou dans le `userdata` de Steam. Sur un Steam Deck, ce même jeu Windows tourne via Proton : sa sauvegarde vit donc dans un préfixe de compatibilité, `steamapps/compatdata/<AppID>/pfx/drive_c/users/steamuser/…`. Deux chemins très différents, un seul jeu, une seule progression. Hoard lit les préfixes Proton comme les emplacements natifs et rapproche ce qu'il trouve par jeu : la sauvegarde du Deck et celle du bureau deviennent deux versions d'un même historique au lieu de deux dossiers sans rapport.

Le détail dont tout dépend : pour les jeux Steam, Hoard suit `<AppID>/remote/` dans `userdata`, et **non** le dossier au-dessus. Le dossier parent contient aussi `remotecache.vdf` ainsi que des fichiers de succès et de temps de jeu propres à chaque machine, qui doivent différer entre votre Deck et votre bureau. Synchronisez le parent et chaque lancement ressemble à un conflit alors qu'aucune sauvegarde n'a bougé. Cette seule erreur suffit à faire paraître cassés la plupart des montages maison Deck ↔ PC.

## Les jeux que Steam Cloud ne couvre pas

Si tous vos jeux géraient Steam Cloud, vous n'auriez besoin de rien de tout cela. En pratique :

- **Les jeux venus d'ailleurs que Steam.** GOG, Epic, itch, Battle.net, l'application Xbox, et tout ce que vous avez installé à la main.
- **Les jeux Steam où le développeur ne l'a jamais activé**, ou seulement pour une plateforme.
- **Les émulateurs.** RetroArch, Dolphin, PCSX2, RPCS3 et les autres écrivent où bon leur semble, et Steam n'en sait rien.
- **Les jeux qui écrivent hors du dossier surveillé par Steam**, et il y en a plus qu'on ne croit.

Hoard se moque de qui a publié un jeu et d'où il vient : il suit le dossier qui change quand vous jouez.

## Quand deux PC modifient la même sauvegarde

Vous jouez sur le portable sans laisser le fixe finir sa synchro, et voilà le problème classique : deux sauvegardes, toutes deux plus récentes que la dernière version commune.

Hoard n'écrase jamais à l'aveugle. Il compare les dates de modification, conserve une copie locale de ce qu'il remplace, et attend tant qu'un jeu tourne ou que la sauvegarde a été touchée dans les dernières secondes : un fichier en cours d'écriture n'est pas un fichier qu'on veut envoyer à moitié. Toutes les versions antérieures restent dans l'historique cloud : se tromper de version coûte deux clics, pas un week-end.

La limite honnête : **Hoard ne fusionne pas deux sauvegardes divergentes.** Aucun outil ne le peut — un fichier de sauvegarde est opaque, et il n'existe aucune façon correcte de mélanger deux après-midi de jeu différents. Ce que vous obtenez à la place, c'est toutes les versions, sur toutes les machines, et le choix.

## Les réglages se synchronisent-ils entre PC ?

Les sauvegardes, oui. Les réglages, par défaut, non, et c'est voulu. Le Steam Deck montre pourquoi : il tourne en 1280×800 avec un GPU de console portable, alors que votre PC fixe tourne peut-être en 4K sur une machine bien plus puissante. Copiez le `graphics.ini` du PC fixe sur le Deck et le jeu démarre dans une résolution que l'écran ne peut pas afficher, avec des réglages que le matériel ne tient pas.

Hoard trie donc ce qu'il trouve dans un dossier de sauvegarde :

- **Les sauvegardes** se synchronisent entre machines, chaque fois que le jeu en écrit une.
- **Les fichiers de réglages** (`graphics.ini`, `settings.cfg` et autres) sont conservés dans chaque sauvegarde, donc jamais perdus, mais une restauration ne les écrit pas par-dessus ceux d'une autre machine. Si l'entrée du jeu dans la base de données des sauvegardes indique qu'un `.ini` *est* la sauvegarde, il est traité comme tel.
- **Le superflu**, comme les rapports de plantage, les fichiers temporaires, les journaux du moteur type `Player.log` et la comptabilité propre à Steam, n'est pas sauvegardé du tout, pour qu'ouvrir un jeu ne crée pas à lui seul une nouvelle version.

Si vous voulez que les réglages voyagent, cochez **Restaurer aussi les fichiers de réglages** en restaurant une version, ou cochez leur type dans **Types de fichiers**, dans l'onglet **Versions** du jeu sur les deux PC, pour qu'ils suivent à chaque restauration, automatiques comprises. Pratique quand les deux PC ont le même écran et que vous avez déjà peaufiné le jeu.

## Synchroniser sans passer par nos serveurs

Autant le dire franchement, car c'est le point sur lequel presque toutes les comparaisons se trompent. Il y a deux façons de l'utiliser :

- **Hoard One** est l'option gérée, celle que nous recommandons à tous : vous vous connectez, et vos sauvegardes sont stockées sur nos serveurs, dans l'UE.
- **L'auto-hébergement est entièrement le vôtre.** Vous faites tourner `hoard-server` sur votre PC ou votre NAS et vos machines se synchronisent à travers lui. Il n'y a **aucun compte chez nous, aucune télémétrie vers nous, aucun quota et aucun relais** : rien ne passe par nos serveurs, puisque rien de chez nous n'est sur le chemin. Voir [comment auto-héberger Hoard](/guides/self-host-hoard).

Le même programme, la même détection. Ce qui change, c'est à qui appartient le stockage, plus un réglage par défaut : un serveur auto-hébergé élague les anciennes versions avec le temps, sauf si vous le désactivez.

## Astuce

Lancez le jeu avec **Jouer** dans Hoard : il cherche une sauvegarde plus récente sur vos autres appareils, la récupère et n'ouvre le jeu qu'ensuite. Si vous le lancez autrement, laissez d'abord Hoard finir ; la **Collection** montre l'état de chaque jeu.

<!-- faq -->

## Questions fréquentes

### Combien de PC puis-je synchroniser ?

Trois avec l'offre gratuite, un nombre illimité avec Pro, et illimité en auto-hébergement : votre serveur, vos règles.

### Les deux machines doivent-elles être allumées en même temps ?

Non. Votre sauvegarde monte vers le serveur chaque fois que le jeu l'écrit et redescend quand l'autre machine la demande : le second PC peut rester éteint une semaine et recevoir quand même la dernière version à l'allumage.

### Et si je joue hors ligne ?

Aucun souci. Hoard note ce qui change pendant que vous jouez hors ligne et envoie la dernière sauvegarde tout seul dès que la machine retrouve une connexion.

### Est-ce que ça synchronise aussi mes mods et réglages ?

Les sauvegardes, oui. Les fichiers propres à une machine — configuration, journaux et compagnie — sont envoyés pour figurer dans la sauvegarde, mais ne sont pas réécrits par-dessus la copie d'un autre PC : un réglage graphique qui convient à votre fixe est rarement celui que veut votre portable.

### L'auto-hébergement envoie-t-il quoi que ce soit à Hoard ?

Non. En mode auto-hébergé il n'y a aucun compte chez nous ni aucune télémétrie vers nous : vos sauvegardes, vos utilisateurs et vos journaux vivent sur votre propre serveur et ne touchent jamais le nôtre.

### Puis-je quand même copier mes réglages sur l'autre PC ?

Oui. Cochez **Restaurer aussi les fichiers de réglages** en restaurant une version, ou cochez leur type dans **Types de fichiers**, sur les deux PC, pour les ramener à chaque restauration. En ligne de commande, `hoard restore --allow-ini` fait la même chose.
