---
title: "Comment restaurer une ancienne sauvegarde"
description: "Sauvegarde corrompue, mod cassé ou choix regretté ? Revenez à une version antérieure de votre partie, pas à pas, sans perdre l'état actuel."
order: 3
updated: 2026-12-28
---

Une mauvaise décision en jeu, un fichier corrompu ou un mod qui casse tout — parfois, il faut juste revenir en arrière. Comme Hoard conserve un historique complet des versions de chaque sauvegarde, en restaurer une plus ancienne prend quelques secondes. Et comme cet historique vit sur le serveur et que toutes vos machines le partagent, vous pouvez revenir en arrière depuis n'importe quel PC ou Steam Deck, pas seulement celui où le problème est survenu.

## Restaurer une version précédente

1. Ouvrez **Hoard** et allez au jeu dans votre **Collection**.
2. Ouvrez son onglet **Versions**. Vous verrez chaque sauvegarde avec sa date et sa taille.
3. Choisissez la version voulue et cliquez sur **Restaurer**.
4. Hoard réécrit cet instantané dans le dossier de sauvegarde du jeu. Votre sauvegarde actuelle est d'abord sauvegardée, la restauration est donc réversible.

## Restaurer sur un PC neuf ou réinstallé

1. Installez Hoard et connectez-vous avec votre compte.
2. Installez le jeu, puis cherchez-le dans la **Collection**, qui montre aussi ce que vous avez dans le cloud. S'il indique **Cloud**, appuyez sur **Associer** pour le relier à son dossier sur ce PC.
3. Restaurez la dernière version, ou une plus ancienne, et continuez à jouer.

Comme Hoard localise les dossiers de sauvegarde grâce au manifeste communautaire PCGamingWiki (plus de 20 000 jeux) plus la détection des lanceurs et de Proton/Wine, il sait où placer une sauvegarde restaurée même sur une installation neuve, sans chercher le chemin à la main.

## Quand une sauvegarde est corrompue ou qu'un mod l'a cassée

Un jeu qui plante au chargement, un mod qui a réécrit ce qu'il ne fallait pas, une sauvegarde automatique tombée en plein milieu d'une écriture : le remède est le même. Ouvrez les **Versions** du jeu, choisissez la dernière version d'avant le problème et restaurez-la. Les dates et les tailles suffisent en général à repérer le moment où ça a dérapé — une chute brutale de taille indique souvent une sauvegarde tronquée.

Si vous ne savez pas laquelle est la bonne, restaurez la candidate la plus probable et vérifiez en jeu. Recommencer ne coûte rien, puisque la version que vous venez de remplacer a été conservée elle aussi.

## Ce que fait réellement une restauration

Trois choses à savoir, car ce sont elles qui rendent l'essai sans risque :

1. **Votre sauvegarde actuelle est capturée d'abord.** La restauration est réversible : ce que vous avez remplacé devient une version de l'historique comme une autre.
2. **Seul ce qui manque est téléchargé.** Les fichiers déjà présents avec le bon contenu sont réutilisés tels quels : restaurer une grosse sauvegarde après une petite modification déplace quelques mégaoctets, pas tout le dossier.
3. **Les fichiers propres à cette machine ne sont pas touchés.** La configuration et les journaux voisins de la sauvegarde sont sauvegardés, mais pas réécrits par-dessus vos copies locales : vos touches et vos réglages graphiques survivent à une restauration venue d'un autre PC.

## Restaurer sans passer par nos serveurs

Si vous faites tourner votre propre `hoard-server`, les restaurations fonctionnent exactement pareil, sauf que les versions viennent de votre machine et non de la nôtre. Aucun compte chez nous, aucune télémétrie vers nous, rien qui passe par nos serveurs. Voir [comment auto-héberger Hoard](/guides/self-host-hoard).

## Astuce

Les restaurations ne sont jamais destructrices : la sauvegarde remplacée est d'abord capturée comme nouvelle version, vous pouvez donc toujours annuler une restauration en restaurant l'entrée précédente. Passer de sauvegardes locales manuelles à Hoard ajoute la capture automatique à chaque sauvegarde plus un historique versionné vérifié par SHA-256 hors de la machine, depuis lequel restaurer même après une panne de disque.

<!-- faq -->

## Questions fréquentes

### Une restauration écrase-t-elle ma progression actuelle ?

Seulement après que votre sauvegarde actuelle a été capturée comme nouvelle version. Si vous restaurez la mauvaise, restaurez l'entrée précédente et vous revoilà au point de départ.

### Jusqu'où remonte l'historique ?

Sur Hoard One, jusqu'au début : aucune offre n'a de limite de versions. La seule limite est celle que vous fixez vous-même, **Versions à garder** dans **Paramètres → Versions**, et même elle ne supprime jamais la version la plus récente d'un jeu ni celles que vous avez protégées avec le bouclier. Un serveur auto-hébergé élague par défaut les anciennes versions : l'historique récent reste complet et l'ancien devient plus clairsemé. Vous pouvez le désactiver dans sa configuration pour tout garder.

### Puis-je restaurer sur un PC où le jeu n'est pas encore installé ?

Installez d'abord le jeu pour que son dossier de sauvegarde existe, puis restaurez. Hoard sait où chaque jeu attend ses sauvegardes et écrit l'instantané au bon endroit, sans chasse au chemin.

### Est-ce que ça marche entre Windows et un Steam Deck ?

Oui. Le même jeu range sa sauvegarde à des endroits différents sur chacun — sur le Deck, dans le préfixe Proton — et Hoard écrit la version restaurée là où cette machine l'attend.

### Une restauration est-elle différente sur un serveur auto-hébergé ?

À peine. Même application, même restauration en un clic. La différence, c'est jusqu'où vous pouvez remonter : par défaut, un serveur auto-hébergé élague les anciennes versions avec le temps, ce que vous pouvez désactiver dans sa configuration.
