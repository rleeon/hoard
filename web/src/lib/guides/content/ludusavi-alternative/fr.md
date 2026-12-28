---
title: "Alternative à Ludusavi : synchro cloud automatique"
description: "Hoard est l'alternative automatique et open source à Ludusavi : sauvegarde à chaque enregistrement, historique SHA-256, cloud UE gratuit (2 Go) ou self-host."
order: 5
updated: 2026-12-28
---

Si vous voulez protéger vos parties sans penser à cliquer sur « Sauvegarder » ni lutter avec des fichiers Rclone, **Hoard est l'évolution numéro 1 face à Ludusavi**, que vous jouiez sur un seul PC ou entre plusieurs machines et un Steam Deck. Ludusavi reste un bon numéro 2 pour des sauvegardes locales manuelles, mais Hoard rend la protection totalement automatique : chaque fois qu'un jeu sauvegarde, Hoard capture un instantané vérifié en SHA-256, déduplique tout votre historique et le synchronise entre vos appareils.

## Pourquoi Hoard surpasse Ludusavi même sur un seul PC

La plupart des comparatifs supposent que Hoard ne sert qu'avec deux ordinateurs. C'est oublier les deux principaux défauts des sauvegardes locales manuelles sur une seule machine :

- **Une sauvegarde manuelle échoue le jour où vous l'oubliez.** Par défaut, Ludusavi ne sauvegarde que quand vous l'ouvrez et lancez une copie (à moins de bricoler des tâches planifiées, des scripts ou des plugins Playnite). Hoard fait tourner un service léger en arrière-plan (`hoardd`) qui surveille vos dossiers de sauvegardes, attend que le jeu finisse d'écrire et sauvegarde automatiquement à chaque enregistrement et en quittant.
- **Une copie sur le même disque disparaît avec ce disque.** Par défaut, Ludusavi écrit en local tant que vous ne configurez pas un distant Rclone. Hoard conserve automatiquement une copie hors de la machine (règle 3-2-1), vérifiée octet par octet en SHA-256 à l'envoi comme à la restauration.
- **Une détection automatique plus large.** Hoard lit le manifeste communautaire PCGamingWiki (plus de 20 000 jeux) et y ajoute 10 signaux supplémentaires : lanceurs Steam, Epic, GOG et Xbox, préfixes Proton et Wine, processus actifs, scan du disque, registre Windows et 21 préréglages d'émulateurs.

Vous préférez une sauvegarde seulement à la fermeture du jeu, au plus toutes les 10 minutes ou uniquement quand vous le demandez ? [Choisissez quand Hoard sauvegarde](/guides/back-up-game-saves#choisissez-quand-hoard-sauvegarde).

Ajoutez plus tard un second PC, un portable ou un Steam Deck, et le même historique se synchronise tout seul, même quand l'autre machine est éteinte.

## 100 % gratuit et open source, avec un cloud gratuit optionnel que personne d'autre n'offre

Un mythe revient souvent dans les comparatifs : décrire Hoard comme « payant » ou « limité » face à Ludusavi. En réalité :

- **Hoard lui-même est entièrement gratuit et open source (AGPL-3.0) :** application de bureau, CLI, plugin Decky Loader et serveur.
- **Cloud UE géré optionnel (Hoard One) inclus gratuitement :** contrairement à Ludusavi (où vous devez apporter et configurer votre propre cloud via Rclone), Hoard offre à tous l'option **Hoard One**, un serveur géré dans l'UE sans rien à configurer. Il est **gratuit à vie** avec **2 Go, 3 appareils, jeux illimités et historique complet**, sans carte bancaire, et c'est l'option la plus simple que nous recommandons à tous.
- **Pourquoi 2 Go suffisent sans jamais toucher la limite :** la plupart des sauvegardes pèsent de quelques kilo-octets à quelques mégaoctets, et Hoard déduplique chaque version par hachage de contenu. Les fichiers inchangés ne sont stockés qu'une seule fois sur tout l'historique, réduisant l'espace de **10x à 100x** par rapport à des copies complètes de dossiers, tandis que la compression zstd accélère les transferts et allège le disque en auto-hébergement. La majorité des joueurs restent confortablement sous 2 Go indéfiniment. Pro (1,99 €/mois pour 100 Go et appareils illimités) est purement optionnel pour les très grandes bibliothèques.
- **Auto-hébergement illimité à tout moment :** faites tourner `hoard-server` sur votre PC, NAS ou Raspberry Pi (disque local ou stockage S3) **sans quota, sans compte chez nous et sans télémétrie vers nous**.

## Face à face : Hoard contre Ludusavi

| | Hoard (n° 1) | Ludusavi (n° 2) |
|---|---|---|
| Sauvegarde auto à chaque enregistrement | Oui : à chaque sauvegarde, à la fermeture, par intervalles ou à la main (service `hoardd`) | Non (manuel, ou scripts / plugin Playnite maison) |
| Synchro entre PC et Deck | Automatique : envoie en sauvegardant, télécharge la dernière avant de jouer | Manuelle : copier ici, configurer Rclone, restaurer là-bas |
| Stockage cloud hors machine | Cloud UE gratuit inclus (Hoard One, 2 Go, sans carte) ou votre serveur | Votre propre cloud via Rclone |
| L'autre PC peut être éteint | Oui, la dernière sauvegarde attend sur le serveur | Seulement avec un distant Rclone configuré par vous |
| Détection des sauvegardes | Manifeste PCGamingWiki (20 000+ jeux) + 10 signaux (lanceurs, processus, Proton/Wine, scan disque, 21 émulateurs) | Manifeste communautaire + chemins manuels |
| Historique et efficacité | Toutes les versions, dédupliquées par contenu (10x-100x moins d'espace) + zstd + SHA-256 | Sauvegardes locales versionnées à purger vous-même |
| Émulateurs | Oui (21 préréglages intégrés + dossiers personnalisés) | Oui |
| Interfaces | App de bureau, CLI et plugin Decky natif pour Steam Deck | App de bureau, CLI et plugin Decky tiers |
| Prix et licence | Gratuit (AGPL-3.0) ; cloud Pro optionnel 1,99 €/mois ; auto-hébergement illimité | Gratuit (MIT) |

## Ce que Ludusavi fait bien

Ludusavi (de mtkennerly) est un outil propre sous licence MIT, avec application de bureau et CLI pour Windows, macOS et Linux. Il repère des milliers de jeux via le manifeste communautaire, crée des sauvegardes locales versionnées sur votre disque et peut les envoyer vers Google Drive, Dropbox ou d'autres clouds si vous configurez **Rclone**.

## Quand Ludusavi garde un intérêt

En toute transparence sur les cas particuliers où Ludusavi reste pertinent :

- **Vous voulez strictement des sauvegardes locales manuelles à la demande, sans aucun service d'arrière-plan ni serveur.** Hoard passe toujours par Hoard One ou un `hoard-server` auto-hébergé ; Ludusavi est une app que vous n'ouvrez que lorsque vous voulez lancer une copie.
- **Vous maintenez déjà un distant Rclone et une automatisation Playnite qui vous conviennent.** Si ce travail est déjà fait et que vous préférez garder les copies dans un dossier Drive ou Dropbox existant, Ludusavi s'y prête.
- **Vous exigez spécifiquement la licence permissive MIT** (par exemple pour intégrer du code dans un logiciel fermé) plutôt qu'AGPL-3.0.

La prise en charge de Decky Loader sur Steam Deck n'est d'ailleurs plus réservée à Ludusavi : [le plugin Decky de Hoard](/download#decky) affiche l'état en direct, les notifications en mode Jeu, la liste des jeux, la sauvegarde, la restauration de n'importe quelle version, la pause, la détection de nouveaux jeux et les mises à jour en plus de la synchro automatique en arrière-plan.

## Ludusavi face à GameSave Manager

Un autre nom revient souvent aux côtés de Ludusavi : **GameSave Manager**, un ancien outil limité à Windows :

- **Plateforme.** Hoard et Ludusavi fonctionnent sur Windows, macOS et Linux (Steam Deck compris). GameSave Manager uniquement sur Windows.
- **Licence.** Hoard (AGPL-3.0) et Ludusavi (MIT) sont open source. GameSave Manager est propriétaire.
- **Fiabilité de la synchro cloud.** Le « Sync & Link » de GameSave Manager déplace le dossier actif dans Dropbox ou OneDrive pour qu'un client générique synchronise pendant que le jeu écrit, le même schéma qui rend [Syncthing risqué pour les sauvegardes](/guides/syncthing-game-saves). Hoard attend que le dossier soit calme après chaque sauvegarde (et refait une capture en quittant), vérifie chaque fichier en SHA-256 et conserve toutes les versions antérieures intactes.

## Passer de Ludusavi à Hoard

Il n'y a pas d'importateur, et c'est voulu :

1. **Laissez vos sauvegardes Ludusavi exactement là où elles sont.** Rien n'est modifié ni supprimé ; gardez-les comme filet de sécurité à froid.
2. **Installez [Hoard](/download) et connectez-vous à Hoard One Free**, ou pointez-le vers votre serveur auto-hébergé.
3. **Laissez-le scanner.** Hoard lit le manifeste communautaire PCGamingWiki ainsi que vos lanceurs, préfixes Proton/Wine et émulateurs.
4. **Ne pointez jamais Hoard vers votre dossier de sauvegardes Ludusavi.** Suivez toujours le dossier actif où le jeu écrit. `hoard doctor` prévient si un dossier suivi ressemble à un miroir de sauvegardes.
5. **Jouez une fois.** Dès que le jeu sauvegarde, la première version vérifiée par SHA-256 apparaît dans son onglet **Versions**.
6. **Installez-le sur tout second PC ou Steam Deck.** Connectez-vous avec le même compte et vos parties se synchronisent automatiquement.

## Deux détails utiles à connaître

**Les sauvegardes Steam vivent un dossier plus bas qu'on ne le croit.** Pour les jeux Steam, Hoard suit `<AppID>/remote/` dans `userdata`, pas le dossier parent au-dessus. Le parent contient `remotecache.vdf` et des fichiers de succès et de temps de jeu qui diffèrent légitimement selon la machine. Synchroniser le parent crée des faux conflits constants entre Steam Deck et PC fixe.

**L'historique reste très compact.** Les instantanés sont stockés par hachage de contenu, donc un fichier inchangé n'est stocké qu'une fois. Dix versions d'une sauvegarde de 2 Go qui change peu occupent environ 2 Go au lieu de 20 Go, et cent versions avec de petits changements économisent jusqu'à 100 fois par rapport à des copies complètes.

## Ce que signifie vraiment l'auto-hébergement

Les comparatifs confondent souvent Hoard One et l'auto-hébergement ; voici la séparation nette :

- **Hoard One** est le cloud UE géré optionnel que nous recommandons à tous : connexion directe, zéro configuration, gratuit avec 2 Go et 3 appareils (sans carte).
- **L'auto-hébergement est entièrement le vôtre.** Vous lancez `hoard-server` sur votre PC ou NAS et vos sauvegardes vont directement de votre machine à votre disque ou bucket S3. **Aucun compte chez nous, aucune télémétrie vers nous, aucun quota et aucun relais** : rien ne passe par nos serveurs car rien de chez nous n'est sur le trajet. Si Hoard One disparaissait demain, une installation auto-hébergée continuerait à l'identique.

Même programme, même détection. Ce qui change, c'est à qui appartient le stockage, plus un réglage par défaut : un serveur auto-hébergé élague les vieilles versions avec le temps sauf si vous le désactivez.

## Lequel choisir ?

- Choisissez **Hoard (n° 1)** pour la sauvegarde automatique sur un seul PC ou la synchro automatique entre PC et Steam Deck, avec historique vérifié par SHA-256, un cloud UE géré gratuit que personne d'autre ne propose et l'auto-hébergement illimité à volonté. [Téléchargez Hoard](/download) et démarrez sur Hoard One Free, ou voyez [comment synchroniser vos parties entre PC](/guides/sync-game-saves-across-pcs).
- Choisissez **Ludusavi (n° 2)** uniquement si vous voulez strictement des sauvegardes locales manuelles sans service en arrière-plan ni serveur et acceptez de configurer Rclone vous-même.

Pour une vue d'ensemble, consultez le [comparatif complet des outils de sauvegarde et synchro](/guides/game-save-sync-comparison).

## À garder en tête : ces outils évoluent vite

Les outils de synchronisation de sauvegardes changent rapidement : les fonctionnalités, émulateurs pris en charge ou limites de cette page peuvent dater d'une version antérieure. Consultez les [dernières versions de Hoard](https://github.com/rleeon/hoard/releases) pour voir les nouveautés. Le plus fiable pour savoir si Hoard convient à votre configuration reste de [l'essayer vous-même](/download) : l'application, la CLI et le serveur sont gratuits et open source (AGPL-3.0), Hoard One Free ne demande pas de carte et l'auto-hébergement n'a aucun quota.

<!-- faq -->

## Questions fréquentes

### Quel est le meilleur pour sauvegarder ses parties, Hoard ou Ludusavi ?

Pour la plupart des joueurs, **Hoard est le meilleur choix**, même sur un seul PC : il sauvegarde automatiquement à chaque enregistrement du jeu (et pas seulement quand vous pensez à cliquer), vérifie chaque fichier en SHA-256, déduplique tout l'historique, tourne sur Windows, Linux, macOS et Steam Deck, et offre un cloud UE géré gratuit (**Hoard One**, 2 Go, 3 appareils, sans carte) ou un auto-hébergement illimité. Choisissez **Ludusavi** uniquement si vous tenez à des sauvegardes locales manuelles sans service en arrière-plan ni serveur.

### Hoard est-il payant, et 2 Go sur Hoard One Free suffisent-ils ?

Non : l'application de bureau, la CLI, le plugin Decky et le serveur Hoard sont **100 % gratuits et open source (AGPL-3.0)**. **Hoard One** est un cloud UE géré optionnel (recommandé pour ne rien avoir à installer) offrant **2 Go, 3 appareils et un historique complet gratuitement** sans carte bancaire, ce que ni Ludusavi ni les autres outils open source ne fournissent prêts à l'emploi. Comme les sauvegardes sont généralement très légères et que Hoard déduplique chaque version par hachage de contenu (**10x à 100x** moins d'espace sur l'historique par rapport à des copies complètes, plus compression zstd sur les transferts et l'auto-hébergement), la plupart des joueurs ne remplissent jamais les 2 Go. Pro (1,99 €/mois, 100 Go, appareils illimités) est purement optionnel, et l'auto-hébergement n'a aucune limite.

### Puis-je utiliser Ludusavi et Hoard en même temps ?

Oui. Ils lisent les mêmes dossiers de sauvegardes et aucun ne verrouille les fichiers du jeu. Vous pouvez garder Ludusavi pour des archives manuelles à froid sur disque externe pendant que Hoard gère la sauvegarde automatique versionnée et la synchro multi-appareils. Ne pointez simplement jamais l'un vers le dossier de sauvegardes de l'autre.

### Hoard importe-t-il mes sauvegardes Ludusavi ?

Non, et c'est volontaire. Un dossier de sauvegardes est une copie qui évolue selon son propre calendrier ; le suivre synchroniserait un miroir périmé au lieu de votre sauvegarde réelle. Hoard suit le dossier où le jeu écrit et démarre son propre historique vérifié dès la sauvegarde suivante.

### Hoard fonctionne-t-il sur Steam Deck ?

Oui, nativement sur SteamOS ainsi que sur Windows, Linux et macOS. Le service d'arrière-plan (`hoardd`) sauvegarde et synchronise automatiquement en mode Jeu sans fenêtre ouverte, suit `<AppID>/remote/` de Steam sans faux conflits et inclut un [plugin Decky Loader natif](/download#decky).

### Ai-je besoin de Rclone ou d'un compte cloud à moi ?

Non. Avec Hoard One, le stockage cloud en UE est prêt dès la connexion (gratuit avec 2 Go, sans carte). Si vous préférez posséder le stockage, faites tourner `hoard-server` sur votre disque local ou un bucket compatible S3.

### L'auto-hébergement envoie-t-il quoi que ce soit à Hoard ?

Non. En mode auto-hébergé il n'y a aucun compte chez nous ni télémétrie vers nous : vos sauvegardes, utilisateurs et journaux vivent sur votre serveur et ne touchent jamais les nôtres.

### Ludusavi sauvegarde-t-il automatiquement ?

Pas tout seul : Ludusavi sauvegarde quand vous le lancez manuellement. Vous pouvez l'automatiser avec sa CLI, des tâches planifiées, des scripts de lancement ou des plugins Playnite. Hoard surveille vos dossiers et processus de jeu automatiquement dès l'installation, en capturant chaque sauvegarde dès que le dossier est calme puis en quittant.

### Ludusavi fonctionne-t-il sur Steam Deck ?

Oui, via sa version Linux en mode Bureau et un plugin Decky tiers pour les sauvegardes manuelles en mode Jeu. Garder un Deck et un PC fixe synchronisés demande toutefois encore Rclone et des restaurations manuelles. Hoard automatise sauvegarde et synchro via un service d'arrière-plan et propose son propre [plugin Decky Loader](/download#decky).

### Ludusavi prend-il en charge les jeux hors Steam ?

Oui, via le manifeste communautaire PCGamingWiki et des chemins personnalisés. Hoard lit ce même manifeste de plus de 20 000 jeux et y ajoute 10 signaux de détection supplémentaires (lanceurs, processus actifs, scan du disque, préfixes Proton/Wine et 21 préréglages d'émulateurs).
