---
title: "Synchroniser ses sauvegardes entre Steam Deck et PC"
description: "Synchronisez automatiquement les sauvegardes du Steam Deck et du PC, jeux hors Steam, émulateurs et jeux sans Steam Cloud compris. Étapes, chemins, pièges."
order: 10
updated: 2026-12-28
---

Pour les jeux Steam compatibles Steam Cloud, votre Deck et votre PC partagent déjà les sauvegardes. Tout le reste a besoin d'un coup de main : les jeux dont le développeur n'a jamais activé Steam Cloud, les jeux Epic et GOG lancés avec Heroic, les émulateurs et tout ce que vous avez ajouté comme jeu non-Steam. Hoard s'occupe de tout cela automatiquement. Chaque fois qu'un jeu enregistre sur une machine, il sauvegarde la partie, et l'autre machine la récupère, avec chaque version précédente conservée au cas où quelque chose tourne mal.

## Ce que Steam Cloud fait déjà sur le Deck

Si un jeu gère Steam Cloud, Steam envoie la sauvegarde quand vous quittez et la télécharge quand vous lancez le jeu sur une autre machine. La page du magasin indique si un jeu en dispose, et vous pouvez la désactiver jeu par jeu dans **Propriétés → Général**.

Les trous sont toujours les mêmes :

- **Les jeux qui ne l'ont pas.** C'est le choix du développeur, jeu par jeu, et beaucoup de jeux PC ne l'ont jamais activé.
- **Tout ce qui est hors de Steam.** Heroic, Lutris, les émulateurs, un jeu installé à la main.
- **Aucun retour en arrière.** Steam garde la sauvegarde actuelle, pas un historique. Si une sauvegarde abîmée se synchronise, la bonne disparaît sur les deux machines.

Plus de détails dans le guide [alternative à Steam Cloud](/guides/steam-cloud-alternative).

## Où le Deck range vos sauvegardes

Le Deck lance les jeux Windows avec Proton, donc le même jeu ne sauvegarde pas au même endroit que sur votre PC :

- **Jeux Windows (Proton) :** `~/.local/share/Steam/steamapps/compatdata/<AppID>/pfx/drive_c/users/steamuser/`, suivi du chemin Windows habituel : `Documents`, `AppData/Roaming`, `AppData/Local`, `AppData/LocalLow` ou `Saved Games`. L'AppID est le nombre dans l'URL du jeu sur le magasin.
- **Jeux sur la carte microSD :** la carte a son propre `steamapps/compatdata/<AppID>`, avec la même arborescence dedans.
- **Jeux Linux natifs :** en général `~/.local/share/<jeu>` ou `~/.config/<jeu>`. Les jeux Unity utilisent `~/.config/unity3d/<Société>/<Jeu>`.
- **Heroic, Lutris et Bottles :** chacun garde un préfixe Wine par jeu, avec l'arborescence Windows sous `drive_c/users/<votre utilisateur>/` au lieu de `steamuser`.
- **Émulateurs :** EmuDeck les regroupe sous `~/Emulation/saves/`. Voir [sauvegardes d'émulateurs](/guides/back-up-emulator-saves) et [RetroArch](/guides/retroarch-save-sync).

Sur votre PC, le même jeu écrit dans `C:\Users\<vous>\...`. Deux chemins différents pour une seule sauvegarde : voilà pourquoi copier des dossiers à la main tourne mal. Hoard cherche à tous ces endroits et rattache ce qu'il trouve au bon jeu, si bien que la sauvegarde du Deck et celle du PC deviennent deux versions d'un même historique.

## Mise en place

1. Sur le Deck, passez en mode Bureau : **bouton Steam → Alimentation → Passer au bureau**.
2. Ouvrez un navigateur, allez sur [la page de téléchargement](/download) et récupérez **Hoard Setup** pour Linux. Dans le gestionnaire de fichiers, ouvrez les propriétés du fichier, autorisez son exécution comme programme, puis lancez-le.
3. Connectez-vous avec le compte que vous utilisez sur votre PC, ou pointez l'application vers votre propre serveur.
4. Ouvrez la **Collection** et vérifiez ce que Hoard a trouvé. Ajoutez ce qui manque en indiquant son dossier : un préfixe Heroic, un émulateur, un jeu installé vous-même.
5. Installez Hoard sur votre PC avec le même compte. Les mêmes jeux s'associent tout seuls.
6. Revenez en mode Jeu. Inutile de repasser en mode Bureau.
7. Optionnel : si vous utilisez Decky Loader, installez [le plugin Decky de Hoard](/download#decky) pour sauvegarder, restaurer n'importe quelle version, mettre en pause et chercher de nouveaux jeux sans quitter le mode Jeu, avec une notification à chaque envoi, restauration ou erreur.

Hoard Setup place l'application dans votre dossier personnel et le moteur de synchronisation dans un service d'arrière-plan qui démarre avec le Deck. Rien n'est écrit dans le système en lecture seule de SteamOS, donc les mises à jour du système n'y touchent pas.

## À quoi ressemble une journée normale

Vous jouez sur le PC le soir. Chaque fois que le jeu sauvegarde, Hoard envoie la sauvegarde quelques secondes plus tard, et une dernière fois quand vous quittez. Le lendemain matin, vous prenez le Deck. Dès qu'il est en ligne, Hoard voit la version plus récente et l'écrit dans le préfixe Proton. Vous lancez le jeu et vous continuez. Quand vous quittez sur le Deck, la même chose se produit dans l'autre sens. Vous préférez une sauvegarde seulement à la fermeture du jeu, au plus toutes les 10 minutes ou uniquement quand vous le demandez ? [Choisissez quand Hoard sauvegarde](/guides/back-up-game-saves#choisissez-quand-hoard-sauvegarde).

Aucune des deux machines n'a besoin d'être allumée en même temps que l'autre. La sauvegarde attend sur le serveur jusqu'à ce que l'autre la demande.

## Les pièges à connaître

### Mettre en veille n'est pas quitter

Le Deck rend très facile d'appuyer sur le bouton d'alimentation et de partir en laissant le jeu ouvert. Hoard envoie chaque sauvegarde quelques secondes après que le jeu l'a écrite, y compris pendant que vous jouez : ce que vous avez sauvegardé avant la mise en veille est donc normalement déjà sur le serveur, tant que le Deck était en ligne. Ce qu'il ne fait jamais, c'est remplacer la sauvegarde d'un jeu en cours. Sous Proton, le système présente tout jeu Windows comme Wine : Hoard cherche donc le `.exe` du jeu parmi les fichiers que Wine a chargés, et sait ainsi qu'il est toujours ouvert. Si vous mettez le Deck en veille puis jouez sur le PC, la nouvelle sauvegarde du PC attend que vous fermiez le jeu sur le Deck.

L'habitude qui évite tout cela : **quittez le jeu avant de changer de machine.** Si Proton laisse un processus mort derrière lui après la fermeture, ce qui arrive souvent, Hoard comprend que le jeu n'est plus là et continue.

### Laissez-lui quelques secondes au réveil

Quand le Deck sort de veille, le Wi-Fi met un instant à revenir, et c'est seulement ensuite que Hoard peut chercher une sauvegarde plus récente. Lancez un jeu pendant ces premières secondes et le téléchargement attendra que vous le fermiez. Laissez-lui un moment en ligne avant de jouer.

### La carte microSD

Si un jeu est sur la carte et que la carte n'est pas insérée, Hoard ne télécharge pas de sauvegarde vers un dossier qui n'existe pas. Il attend le retour de la carte.

### Les réglages restent sur chaque machine

Le Deck tourne en 1280×800 sur un GPU de console portable. Votre PC fixe, probablement pas. Hoard sauvegarde les fichiers de réglages comme `graphics.ini` avec la partie, mais ne les écrit pas par-dessus ceux de l'autre machine, donc le Deck garde les siens. Si vous voulez quand même les copier, une option le permet lors de la restauration. Plus d'infos dans [synchroniser ses sauvegardes entre plusieurs PC](/guides/sync-game-saves-across-pcs).

### Le dossier `remote` de Steam

Pour les jeux Steam, la sauvegarde se trouve dans `userdata/<UserID>/<AppID>/remote/`. Le dossier au-dessus contient aussi `remotecache.vdf` et des fichiers de temps de jeu et de succès qui doivent être différents entre le Deck et le PC. Synchronisez le dossier parent à la main et chaque lancement ressemblera à un conflit. Hoard ne suit que `remote/`.

### SteamOS sur un téléphone Android (DroidDeck)

DroidDeck fait tourner SteamOS dans une application Android. Il n'a pas de gestionnaire de services pour lancer le moteur de Hoard avec l'appareil, et il ferme tous les programmes quand vous passez du mode Bureau au mode Jeu, ou l'inverse. Hoard synchronise quand même, mais chaque mode le lance à sa façon :

- **Mode Bureau :** avec **Ouvrir la fenêtre de Hoard à l'ouverture de session** activé dans les Paramètres (c'est le cas par défaut), Hoard s'ouvre au démarrage du bureau et synchronise tant que vous y êtes.
- **Mode Jeu :** rien n'y lance Hoard tout seul. Activez Decky Loader dans DroidDeck et installez [le plugin Decky de Hoard](/download#decky) : il lance le moteur de synchronisation au démarrage du mode Jeu. Sans lui, ce que vous jouez en mode Jeu n'est envoyé que la prochaine fois que vous êtes en mode Bureau, et une sauvegarde plus récente de votre PC n'est pas récupérée avant non plus.

Si aucun navigateur ne s'ouvre à la connexion, Hoard essaie celui du téléphone et, à défaut, affiche le lien à ouvrir à la main. Le terminal marche aussi : `hoard login`.

## Steam Cloud et Hoard ensemble

Ils ne se gênent pas. Pour un jeu avec Steam Cloud, laissez Steam continuer à synchroniser. Ce que Hoard ajoute là, c'est l'historique des versions, pour qu'une sauvegarde abîmée sur une machine n'emporte pas votre progression. Pour tous les autres jeux, Hoard assure aussi la synchronisation.

## Vous utilisez Ludusavi sur le Deck ?

Ludusavi tourne aussi sur le Deck, et c'est un bon moyen de faire une copie à la main avant de tenter quelque chose de risqué. Pour amener une sauvegarde du Deck au PC avec lui, vous sauvegardez sur l'un, envoyez la copie par un distant Rclone que vous configurez, et restaurez sur l'autre, à chaque changement. Hoard fait ces trois étapes tout seul, depuis un service en arrière-plan qui continue de tourner en mode Jeu. Vous pouvez utiliser les deux. Voir [Hoard et Ludusavi comparés](/guides/ludusavi-alternative).

## Sans nos serveurs

Si vous préférez garder vos sauvegardes chez vous, lancez `hoard-server` sur votre PC ou un NAS et pointez le Deck et le PC dessus. Pas de compte chez nous, pas de télémétrie vers nous, rien ne passe par nos serveurs. Voir [comment auto-héberger Hoard](/guides/self-host-hoard).

<!-- faq -->

## Questions fréquentes

### Hoard fonctionne-t-il en mode Jeu ?

Oui. Le moteur de synchronisation est un service d'arrière-plan qui démarre avec le Deck, il sauvegarde et restaure donc sans aucune fenêtre ouverte. Le mode Bureau ne sert qu'à l'installer et à ajouter des dossiers à la main. Pour sauvegarder, restaurer une version ou chercher de nouveaux jeux depuis le mode Jeu, installez [le plugin Decky Loader de Hoard](/download#decky).

### Une mise à jour de SteamOS va-t-elle le supprimer ?

Non. Tout ce que Hoard installe se trouve dans votre dossier personnel, auquel les mises à jour de SteamOS ne touchent pas.

### Synchronise-t-il les jeux de Heroic, Lutris ou EmuDeck ?

Oui. Hoard regarde dans les préfixes de Heroic, Lutris et Bottles et dans les dossiers d'EmuDeck. Si un jeu n'est pas détecté, indiquez une fois son dossier de sauvegarde et il sera suivi comme les autres.

### Et si j'ai joué sur les deux sans synchroniser ?

Hoard n'écrase jamais à l'aveugle. Il compare les versions, garde une copie de ce qu'il remplace, et chaque version précédente reste dans l'historique. Il ne peut pas fusionner deux sessions de jeu différentes en une seule sauvegarde (rien ne le peut), mais vous pouvez choisir laquelle garder.

### Le Deck compte-t-il comme un appareil ?

Oui. L'offre gratuite couvre trois appareils, donc un PC, un portable et un Deck y tiennent. Pro et les serveurs auto-hébergés n'ont pas de limite d'appareils.

### Puis-je plutôt utiliser la version en ligne de commande sur le Deck ?

Oui. La commande `hoard` lance le même moteur sans fenêtre, ce que certains préfèrent sur une console portable. Voir [la page CLI](/cli).
