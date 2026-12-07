# Manuel d'utilisation de whatSnap

[whatSnap](https://github.com/aryanchoudharypro/whatSnap) est un client WhatsApp natif pour Windows, pensé pour le clavier et conçu pour les utilisateurs de lecteurs d'écran. Il s'associe au compte WhatsApp de votre téléphone, comme WhatsApp Web et WhatsApp pour Windows. Il n'utilise pas de navigateur.

whatSnap est en cours de développement. Ses fonctionnalités sont testées avec un vrai compte WhatsApp.

Dans ce manuel, les noms des menus, boutons et options sont ceux de l'interface en français. Les touches sont écrites comme sur un clavier français : `Maj` pour Shift, `Entrée`, `Échap`, `Retour arrière` et `Suppr`.

## Avertissement
whatSnap est un client non officiel. Il n'est ni créé, ni pris en charge, ni approuvé par WhatsApp ou Meta, et il n'a aucun lien avec eux.

Utiliser un client tiers peut aller à l'encontre des conditions d'utilisation de WhatsApp. WhatsApp pourrait limiter, suspendre ou bannir un compte qui l'utilise, à tout moment et sans prévenir. Les développeurs de whatSnap ne peuvent pas annuler cela.

Vous utilisez whatSnap à vos propres risques. Si vous ne pouvez pas vous permettre de perdre votre compte WhatsApp, n'utilisez pas whatSnap avec ce compte. whatSnap est fourni tel quel, sans aucune garantie. Ses auteurs et contributeurs ne sont pas responsables de ce qui peut arriver à votre compte, à vos données ou à votre appareil du fait de son utilisation, y compris les restrictions, les bannissements et les messages perdus.

## Configuration requise
- Windows 10 ou 11, sur x64 ou arm64.
- WhatsApp sur votre téléphone. whatSnap est un appareil associé : il vous faut un téléphone avec WhatsApp pour l'associer la première fois.

## Fonctionnalités principales
- Une interface native, avec des contrôles qui fonctionnent bien avec les lecteurs d'écran. whatSnap annonce les changements au moment où ils se produisent : nouveaux messages, saisie en cours, état de la connexion, etc. La liste des messages est un contrôle personnalisé qui utilise [AccessKit](https://accesskit.dev). Votre lecteur d'écran lit le texte complet de chaque message.
- Les discussions, groupes, communautés, chaînes, statuts, messages importants, discussions archivées et l'historique des appels.
- Les messages, avec :
  - Les réponses, transferts, modifications, suppressions, réactions et messages importants.
  - Les photos, vidéos, fichiers audio, documents, contacts (ouvrez un contact qu'on vous envoie pour lui écrire ou l'enregistrer), stickers et l'envoi de médias à vue unique. Comme sur WhatsApp Web, les messages à vue unique que vous recevez ne peuvent être ouverts que sur votre téléphone.
  - Les messages vocaux, que vous pouvez mettre en pause pendant l'enregistrement. whatSnap peut en retirer le bruit de fond.
  - Les sondages, quiz et évènements. Les sondages peuvent se terminer à une heure choisie, masquer qui a voté et voir leur question modifiée, quand WhatsApp active ces fonctions pour votre compte.
  - Les stickers sonores, les morceaux de musique partagés, et les messages récents qu'un membre partage avec vous quand il vous ajoute à un groupe.
  - Les mentions, aperçus de liens et messages éphémères.
  - Les réponses de Meta AI. whatSnap les affiche en texte brut, sans les symboles Markdown, et annonce une réponse dès que Meta AI a fini de l'écrire.
- Les appels vocaux et vidéo, en discussion individuelle et en groupe :
  - Répondre à un appel ou le refuser depuis n'importe quel programme, avec un raccourci global.
  - Le partage d'écran. Vous pouvez aussi garder votre caméra allumée pendant le partage.
  - L'annulation d'écho et la suppression du bruit. Le son de vos haut-parleurs ou celui qui s'échappe de votre casque, comme la voix de l'autre personne ou votre lecteur d'écran, est retiré de ce qu'envoie votre micro, tout comme le bruit de fond.
  - Lever la main, envoyer des réactions, ajouter des personnes, et couper le micro de participants ou les retirer dans les appels de groupe.
  - Les liens d'appel. Créez un lien, ou rejoignez un appel à partir d'un lien.
  - Rejoindre un appel de groupe déjà en cours.
  - whatSnap se reconnecte tout seul si votre réseau coupe pendant un appel.
- Plusieurs comptes WhatsApp dans une seule fenêtre. Chaque compte reste connecté et vous avertit, et vous passez de l'un à l'autre avec `Ctrl+Maj+A`.
- Une visionneuse de statuts et un lecteur vidéo intégrés.
- Les émojis et les stickers, y compris la boutique de stickers de WhatsApp et vos stickers favoris.
- La vérification orthographique dans le champ de message, avec le correcteur de Windows.
- Les listes de discussions et les filtres, le verrouillage des discussions, la sourdine, l'épinglage, l'archivage, l'exportation et le signalement.
- Des paramètres synchronisés avec WhatsApp Web et WhatsApp pour Windows.
- Des raccourcis clavier modifiables.
- Une icône dans la zone de notification, les notifications Windows, et un son pour chaque type d'évènement.
- Les liens `whatsapp://` et les pages `wa.me` s'ouvrent dans whatSnap.
- L'envoi de fichiers à whatSnap depuis l'Explorateur de fichiers ou depuis le menu Partager de Windows.

## Installation
Téléchargez la version de développement (Development Build) de whatSnap sur la [page des versions](https://github.com/aryanchoudharypro/whatSnap/releases). Elle contient chaque modification dès qu'elle est faite.

La version contient ces fichiers :

- `whatSnap_setup.exe` installe whatSnap. Le programme d'installation peut ajouter une icône sur le bureau, et ajouter whatSnap au menu Partager de Windows.
- `whatSnap.zip` est la version portable. Décompressez-la dans un dossier, puis lancez `whatSnap.exe`. Gardez le dossier `backend` à côté de `whatSnap.exe`.
- `whatSnap_setup-arm64.exe` et `whatSnap-arm64.zip` sont les mêmes fichiers pour les ordinateurs Windows sur ARM.

## Mises à jour
whatSnap vérifie s'il existe une nouvelle version au démarrage. S'il en trouve une, il affiche les nouveautés et vous demande si vous voulez mettre à jour. Si vous acceptez, whatSnap télécharge la mise à jour, se ferme, l'installe et redémarre. Vous n'avez pas besoin d'associer à nouveau votre téléphone.

Pour vérifier vous-même, utilisez `Aide -> Rechercher des mises à jour...`. Pour désactiver la vérification au démarrage, utilisez l'onglet Général des paramètres. Depuis la version 0.2.0, whatSnap se met toujours à jour vers la version de développement la plus récente ; il n'y a pas de canal stable à choisir.

whatSnap n'installe une mise à jour que si sa signature est correcte. Une copie portable met à jour les fichiers de son propre dossier. Une copie installée lance le nouveau programme d'installation.

## Indicateurs du serveur
WhatsApp active les nouvelles fonctionnalités compte par compte, grâce à des indicateurs que son serveur envoie à chaque appareil associé. Pour les voir, utilisez `Aide -> Exporter les indicateurs du serveur...` et choisissez où enregistrer le fichier texte. Le fichier liste d'abord les indicateurs qui diffèrent des valeurs par défaut de WhatsApp Web, pour que les fonctionnalités reçues en avance par votre compte ressortent. Viennent ensuite les indicateurs que WhatsApp Web ne connaît pas encore, puis ceux qui correspondent aux valeurs par défaut.

whatSnap suit ces indicateurs comme WhatsApp Web. Quand WhatsApp les active pour votre compte, vous obtenez :

- Jusqu'à 4 messages épinglés dans une discussion au lieu de 3, et un choix `N'expire jamais` quand vous épinglez.
- `@all` dans les groupes, pour mentionner tout le monde. Tapez `@` et choisissez `Tout le monde (@all)`. Dans un grand groupe, seuls les admins peuvent le faire. Dans un groupe en sourdine, `Mettre en sourdine les mentions @all`, dans le menu contextuel de la liste des discussions, empêche `@all` de vous avertir.
- Les étiquettes de membre à côté du nom de l'expéditeur dans les groupes, par exemple `Ana (Organisatrice)`.
- L'heure de fin des sondages et le masquage du nom des votants. Voir Sondages ci-dessous.
- Les stickers sonores. Un sticker sonore se lit `Sticker sonore`, et `Jouer le son`, dans son menu d'actions, joue son son trois fois, comme le fait WhatsApp.
- La programmation de photos et de vidéos. Voir Messages programmés ci-dessous.
- Les statuts des chaînes que vous suivez, dans la section Statut.
- Les thèmes de discussion. Le thème d'une discussion venant de WhatsApp colore vos propres messages et le fond de la discussion. Les lecteurs d'écran lisent la discussion comme avant.

## Associer votre téléphone
Au premier démarrage, whatSnap vous demande d'associer votre téléphone. Il y a deux façons de le faire :

- Avec un numéro de téléphone. Sélectionnez votre pays (la liste commence sur le pays défini dans Windows), saisissez votre numéro de téléphone et appuyez sur `Continuer`. whatSnap affiche un code d'association. Sur votre téléphone, ouvrez WhatsApp, allez dans `Appareils connectés`, choisissez `Connecter un appareil`, puis `Connecter avec le numéro de téléphone à la place`, et saisissez le code.
- Avec un QR code. Appuyez sur `Se connecter avec un QR code`. Sur votre téléphone, ouvrez WhatsApp, allez dans `Appareils connectés`, choisissez `Connecter un appareil` et scannez le code. Le code change tout seul régulièrement. Au bout de quelques minutes, il s'arrête, et un bouton `Recharger le QR code` vous en donne un nouveau. `Échap` revient au numéro de téléphone.

Une fois l'association faite, whatSnap récupère vos discussions récentes depuis votre téléphone. Cela peut prendre quelques minutes.

Pendant ce temps, la barre d'état indique `synchronisation des anciens messages` et la progression, par exemple `45 % effectué`, comme WhatsApp Web. Gardez WhatsApp ouvert sur votre téléphone jusqu'à la fin. Si votre téléphone n'envoie plus rien pendant deux minutes, la barre d'état indique `synchronisation en pause. Ouvrez WhatsApp sur votre téléphone pour continuer la synchronisation.` Quand whatSnap démarre après être resté fermé un moment, la barre d'état affiche `téléchargement des messages` et la part de ce que vous avez manqué qui est déjà arrivée.

Pour dissocier cet ordinateur, utilisez `Compte -> Se déconnecter`. Cette commande n'a pas de raccourci, pour que vous ne puissiez pas vous déconnecter par erreur.

## Plusieurs comptes
Vous pouvez associer plusieurs comptes WhatsApp, par exemple un numéro personnel et un numéro professionnel. Utilisez `Compte -> Comptes...` (`Ctrl+Maj+A`). La liste `Comptes associés` affiche chaque compte avec son nom et son numéro, indique lequel est affiché, et combien de discussions non lues ont les autres.

- Pour afficher un autre compte, sélectionnez-le et appuyez sur `Entrée`, ou appuyez sur `Basculer`. Le bouton `Basculer` n'apparaît que si le compte sélectionné n'est pas celui affiché. La fenêtre se vide puis se remplit avec les discussions de ce compte. Les brouillons non envoyés restent avec leur compte.
- Pour ajouter un compte, appuyez sur `Ajouter un compte...`. whatSnap affiche la fenêtre de connexion, et vous associez le nouveau téléphone comme le premier. Si vous fermez plutôt la fenêtre de connexion, whatSnap revient au compte que vous utilisiez.
- Pour donner à un compte votre propre nom, par exemple Travail, appuyez sur `Renommer...`. Laissez le nom vide pour utiliser le nom WhatsApp du compte.
- Pour choisir comment un compte vous avertit quand un autre est affiché, appuyez sur `Notifications...`. Pour les messages, choisissez notification et son, notification seule, son seul, ou désactivé. Pour les appels, choisissez de basculer sur le compte et de sonner, une notification seule, ou désactivé. Les réglages de notification propres à chaque discussion restent pris en compte, et le compte affiché utilise toujours les réglages normaux.
- Pour retirer un compte, appuyez sur `Retirer...`. whatSnap le déconnecte de WhatsApp, il disparaît donc aussi des appareils connectés de votre téléphone, et whatSnap supprime ses messages et médias de cet ordinateur. Votre téléphone conserve ses discussions. Vous ne pouvez pas retirer le seul compte ; utilisez pour cela `Compte -> Se déconnecter`.

Tous les comptes restent connectés tant que whatSnap tourne, pas seulement celui affiché. Un message reçu sur un autre compte joue son son et affiche une notification avec le nom du compte entre crochets après le nom de la discussion, selon les mêmes réglages de notification. Sélectionner la notification bascule sur ce compte et ouvre la discussion. `Marquer comme lu` dans la notification marque la discussion comme lue sans changer de compte. Quand un autre compte reçoit un appel, whatSnap bascule dessus et sonne, pour que vous puissiez répondre normalement. Pendant un appel ou pendant l'enregistrement d'un message vocal, whatSnap ne bascule pas : une notification indique qui appelle quel compte.

Avec plusieurs comptes, le titre de la fenêtre commence par le nom du compte affiché. Quand les autres comptes ont des discussions non lues, le titre de la fenêtre et l'icône de la zone de notification en indiquent aussi le nombre, par exemple `2 discussions non lues dans d'autres comptes`. Les discussions en sourdine et archivées ne comptent pas, pas plus que les comptes dont les notifications de message sont désactivées.

## Disposition de la fenêtre principale
La fenêtre principale a trois parties :

- La liste Navigation principale affiche les sections de whatSnap : Discussions, Statut, Messages importants, Discussions archivées, Communautés, Chaînes et Appels.
- La liste de la section en cours, par exemple vos discussions. Au-dessus se trouvent le champ de recherche (`Rechercher ou démarrer une nouvelle discussion` dans Discussions), la liste `Filtres` et le bouton `Nouvelle discussion`.
- La discussion ouverte. Elle contient la liste Messages et le champ de message.

Utilisez `Tab` et `Maj+Tab` pour passer d'un contrôle à l'autre. Utilisez `Alt+1` à `Alt+7` pour aller à une section depuis n'importe où. Ces raccourcis figurent dans le menu Aller.

Pour changer l'ordre des sections, sélectionnez une section dans la liste Navigation principale et appuyez sur `Ctrl+Maj+Flèche gauche` ou `Ctrl+Maj+Flèche droite`. Le menu Aller suit le même ordre. Les raccourcis `Alt` restent attachés à leur section.

## Sections

| Section | Raccourci | Ce qu'elle affiche |
|---|---|---|
| Discussions | `Alt+1` | Vos discussions et vos groupes. |
| Appels | `Alt+2` | Vos appels récents. Une partie `En cours`, en haut, liste l'appel dans lequel vous êtes (appuyez sur `Entrée` dessus pour faire revenir la fenêtre d'appel) et les appels de groupe que vous pouvez encore rejoindre. |
| Statut | `Alt+3` | Les statuts de vos contacts, et les vôtres. |
| Messages importants | `Alt+4` | Les messages que vous avez marqués comme importants, dans toutes les discussions. |
| Discussions archivées | `Alt+5` | Les discussions que vous avez archivées. |

Une discussion archivée sort des archives quand un nouveau message arrive, sauf si `Garder les discussions archivées` est activé dans les paramètres de WhatsApp sur votre téléphone. whatSnap suit le réglage de votre téléphone, comme WhatsApp Web.
| Communautés | `Alt+6` | Vos communautés et leurs groupes. |
| Chaînes | `Alt+7` | Les chaînes que vous suivez. |

## Discussions

### La liste des discussions
Chaque discussion de la liste affiche son nom, le nombre de messages non lus et le dernier message. Un groupe indique aussi combien de ses messages non lus vous mentionnent, mentionnent tout le monde ou vous répondent, par exemple « 3 messages non lus, 1 mention ». Quand vous quittez une discussion en laissant du texte non envoyé, la discussion affiche « Brouillon : » suivi de ce texte à la place du dernier message, comme sur WhatsApp Web, jusqu'à ce que vous l'envoyiez, le supprimiez ou que de nouveaux messages arrivent. Appuyez sur `Entrée` pour ouvrir une discussion. Appuyez sur la touche Applications ou sur `Maj+F10` pour ouvrir le menu d'actions d'une discussion. Ce menu contient les éléments suivants, quand ils s'appliquent à la discussion :

- `Infos du contact`, ou `Infos de la chaîne` pour une chaîne. `Infos de la chaîne` affiche les détails de la chaîne sans l'ouvrir, elle n'est donc pas marquée comme lue.
- `Épingler la discussion` ou `Désépingler la discussion`. Une discussion archivée n'a pas `Épingler la discussion` ; épingler une discussion la sort des archives, et archiver une discussion la désépingle, comme sur WhatsApp Web.
- `Archiver la discussion` ou `Désarchiver la discussion`
- `Verrouiller la discussion` ou `Déverrouiller la discussion`
- `Marquer comme lu` ou `Marquer comme non lu`
- `Ajouter aux favoris` ou `Retirer des favoris`
- `Ajouter à une liste...`
- `Exporter la discussion...` et `Exporter le texte seul (Markdown)...`
- `Quitter le groupe...`
- `Effacer la discussion...`
- `Signaler...`
- `Bloquer le contact...` ou `Débloquer le contact`
- `Supprimer la discussion...`
- `Mettre en sourdine` ou `Rétablir les notifications`
- `Paramètres de notification...`

### Recherche et filtres
Saisissez du texte dans le champ `Rechercher ou démarrer une nouvelle discussion` pour trouver des discussions, des contacts et des messages. Appuyez sur `Ctrl+/` pour aller à ce champ depuis n'importe où. Comme sur WhatsApp Web :

- Une discussion est trouvée par son nom ou le nom du groupe, le nom WhatsApp ou le nom d'entreprise de la personne, son numéro de téléphone, ou « Me » pour votre propre discussion. Les majuscules et les accents ne comptent pas, et si vous saisissez plusieurs mots, chaque mot doit figurer dans le même nom, dans n'importe quel ordre. Le texte des messages, le dernier message et les brouillons ne permettent pas de trouver une discussion.
- Avec le filtre `Toutes les discussions`, les résultats ont jusqu'à trois parties, chacune avec un titre : `Discussions`, y compris les discussions archivées, puis les `Contacts` avec qui vous n'avez pas encore de discussion, puis les `Messages` qui contiennent ce que vous avez saisi, du plus récent au plus ancien. La recherche dans les messages se lance quand vous arrêtez de taper, si vous avez saisi au moins deux lettres ou un émoji. Quand vous atteignez le dernier message trouvé, whatSnap en charge d'autres. Appuyez sur `Entrée` sur un message pour ouvrir sa discussion à ce message.
- Avec un autre filtre, seules les discussions de ce filtre sont recherchées, et le champ porte son nom, par exemple `Rechercher dans les discussions non lues`.
- Dans le champ, `Entrée` ouvre le premier résultat, et `Flèche bas` à la fin du texte va au premier résultat. `Flèche haut` sur le premier résultat revient au champ. `Échap` efface la recherche, garde le filtre et va à la liste des discussions. Après avoir fermé une discussion ouverte depuis une recherche, `Échap` dans la liste des discussions efface la recherche et affiche la liste complète.

Quand vous saisissez un numéro de téléphone qui ne correspond à aucune de vos discussions ni à aucun de vos contacts, whatSnap interroge WhatsApp dès que vous arrêtez de taper, comme WhatsApp Web. Si ce numéro a WhatsApp, il apparaît sous `Pas dans vos contacts`, avec le nom WhatsApp de la personne quand whatSnap le connaît. Appuyez sur `Entrée` dessus pour ouvrir une discussion. Sinon, la liste indique que ce numéro n'est pas sur WhatsApp.

Quand rien n'est trouvé, la liste indique « Aucune discussion, aucun contact ni aucun message trouvé ». Quand un filtre ne contient aucune discussion, la liste l'indique, par exemple « Aucune discussion non lue ».

La liste `Filtres` n'affiche que certaines discussions : Toutes les discussions, Non lues, Favoris, Groupes, et vos propres listes de discussions. Pour créer, renommer ou supprimer des listes, utilisez `Discussions -> Gérer les listes...`. Vos listes de discussions sont synchronisées avec votre téléphone.

### Nouvelles discussions et nouveaux groupes
- `Ctrl+N` démarre une nouvelle discussion. Vous pouvez choisir un contact ou saisir un numéro de téléphone. Si WhatsApp a activé les noms d'utilisateur pour votre compte, vous pouvez aussi taper `@nomdutilisateur`, ou `@nomdutilisateur:clé` pour une personne qui utilise une clé de nom d'utilisateur. Si elle a besoin d'une clé que vous n'avez pas tapée, appuyez sur `Entrée` sur la ligne et saisissez-la.
- `Ctrl+Maj+N` crée un nouveau groupe.
- `Discussions -> Nouvelle communauté...` crée une nouvelle communauté.

### Discussions verrouillées
Une discussion verrouillée n'apparaît pas dans la liste des discussions. Quand vous avez des discussions verrouillées, un bouton `Discussions verrouillées` apparaît sous `Nouvelle discussion`. Appuyez dessus et saisissez votre code secret pour les afficher.

Tant que les discussions verrouillées sont affichées, le titre indique `Discussions verrouillées` et le champ de recherche ne cherche que parmi elles. `Échap` dans une discussion verrouillée ouverte revient aux discussions verrouillées, et `Échap` à cet endroit les verrouille à nouveau. Déverrouiller la dernière discussion verrouillée revient à la liste des discussions. Les discussions verrouillées ne comptent pas dans le nombre de non lus de l'icône de la zone de notification tant qu'elles sont verrouillées.

Si vous avez activé `Masquer les discussions verrouillées` dans WhatsApp sur votre téléphone, le bouton `Discussions verrouillées` reste masqué. Saisissez votre code secret dans le champ de recherche de la liste des discussions : whatSnap annonce `Discussions verrouillées disponibles.` et le bouton apparaît. Appuyez sur `Entrée` dans le champ de recherche ou sur le bouton pour les ouvrir.

Pour que le bouton reste visible malgré tout, activez `Toujours afficher le bouton Discussions verrouillées, même quand les discussions verrouillées sont masquées sur le téléphone` dans Paramètres, Verrouillage des discussions. Cette option est désactivée au départ, comme sur WhatsApp Web. Le bouton demande toujours votre code secret.

Si vous transférez un message, ou envoyez des fichiers ou du texte à un contact dont la discussion est verrouillée, whatSnap vous demande d'abord votre code secret et n'envoie qu'une fois le code correct, comme WhatsApp sur le téléphone.

Pour verrouiller des discussions ou les ouvrir sur cet ordinateur, votre téléphone doit avoir un code secret. Définissez-le dans WhatsApp sur votre téléphone, dans `Paramètres > Confidentialité > Verrouillage des discussions > Code secret`.

Dans Paramètres, Verrouillage des discussions, `Reverrouiller les discussions après une inactivité de` reverrouille les discussions verrouillées affichées après ce délai sans appui sur une touche. Ce réglage vaut `Jamais` au départ.

`Reverrouiller les discussions quand whatSnap est réduit ou masqué` les reverrouille dès que vous réduisez whatSnap ou le masquez dans la zone de notification. Cette option est désactivée au départ.

`Notifier les messages des discussions verrouillées tant qu'elles sont verrouillées` est activé au départ ; un message d'une discussion verrouillée affiche alors seulement « 1 nouveau message », sans le nom ni le texte. Désactivez cette option pour n'avoir ni son ni notification des discussions verrouillées tant qu'elles le sont.

### Notifications d'une discussion
`Paramètres de notification...`, dans le menu d'actions d'une discussion, ouvre une fenêtre avec ces réglages :

- `À la réception d'un message` : `Comme défini dans les Paramètres`, `Notification et son`, `Notification seule, sans son`, `Son seul, sans notification` ou `Désactivé sur cet ordinateur`. Ce réglage ne modifie que cet ordinateur, pas votre téléphone.
- `Tonalité de notification` : le son de cette discussion. `Par défaut` utilise la tonalité des messages ou des groupes définie dans les Paramètres. Vous pouvez aussi choisir `Alerte 1` à `Alerte 10`, `Fichier son personnalisé`, ou `Aucun` pour ne pas avoir de son. Chaque tonalité est jouée quand vous la choisissez. La tonalité est partagée avec WhatsApp pour Windows et WhatsApp Web sur vos autres ordinateurs, de la même façon que WhatsApp la partage. Un fichier son personnalisé reste sur cet ordinateur.
- `Sonnerie` : la sonnerie des appels de cette discussion. `Par défaut` utilise la sonnerie d'appel ou d'appel de groupe définie dans les Paramètres. Vous pouvez aussi choisir `WhatsApp`, une sonnerie de Windows, `Fichier son personnalisé`, ou `Aucun` pour une sonnerie silencieuse. Ce réglage reste sur cet ordinateur.
- Après avoir choisi `Fichier son personnalisé`, appuyez sur Tab pour atteindre le bouton `Choisir le fichier...` et choisissez un fichier son, par exemple un fichier MP3 ou WAV. Une fois le fichier choisi, le bouton affiche son nom.
- `Masquer le contenu des messages` : les notifications de cette discussion n'affichent pas le contenu du message.

Pour une discussion archivée, `Alertes des archives` définit comment la discussion vous avertit des nouveaux messages.

## La discussion ouverte
La discussion ouverte contient ces contrôles, dans cet ordre :

- Les boutons du haut : `Données de la conversation`, `Rechercher dans la conversation`, `Appel` et `Appel vidéo`. Quand un appel de groupe est en cours, un bouton `Rejoindre l'appel` apparaît aussi.
- La liste Messages.
- Les boutons du message sélectionné, comme `Lire le message vocal`, `Ouvrir`, `Enregistrer sous` et `Télécharger`.
- Les liens du message sélectionné, jusqu'à cinq, les uns après les autres. Un lien accompagné d'un aperçu lit d'abord le titre et la description de l'aperçu, puis le lien, par exemple `Titre de la vidéo. Description de la vidéo. https://youtu.be/... lien`. Les liens du message auquel on répond sont ignorés. Entrée ouvre un lien : les liens WhatsApp dans whatSnap, les autres dans votre navigateur. Entrée sur un message contenant plusieurs liens vous laisse toujours en choisir un, et les choix se lisent de la même façon. Si l'un de ces contrôles a le focus quand il disparaît, par exemple quand un message vocal se termine ou que le message est supprimé, le focus revient à la liste Messages.
- Le bouton `Émojis et stickers`.
- Le champ de message, nommé `Écrire un message à` suivi du nom de la discussion (`Écrire un message au groupe` suivi de son nom pour un groupe), pour que vous sachiez à qui vous écrivez.
- Les boutons `Joindre un fichier`, `Envoyer le message` et `Enregistrer un message vocal`.

Les boutons qui ont un raccourci l'annoncent après leur nom et leur rôle, comme les éléments de menu, par exemple `Enregistrer un message vocal bouton Ctrl+Maj+R`, et l'affichent dans leur info-bulle. Le titre de la fenêtre commence par le nom de la discussion ouverte.

Quand vous ouvrez une discussion, vous êtes dans la liste Messages. Pour arriver plutôt dans le champ de message, comme sur WhatsApp Web, activez `Ouvrir les discussions dans le champ de message plutôt que dans la liste des messages` dans l'onglet Discussions des paramètres. Une discussion ouverte depuis un résultat de recherche ou un lien va toujours au message concerné.

Appuyez sur `Alt+Maj+A` pour appeler la discussion ouverte, ou sur `Alt+Maj+V` pour un appel vidéo. Dans un groupe où un appel est en cours, ces deux raccourcis rejoignent l'appel. Appuyez sur `Alt+M` pour aller à la liste Messages. Appuyez sur `Alt+E` pour aller au champ de message, et à nouveau sur `Alt+E` pour revenir là où vous étiez. Appuyez sur `Alt+T` pour entendre l'état de la discussion, par exemple en ligne ou en train d'écrire. Appuyez sur `Alt+L` pour activer ou désactiver la lecture à voix haute des nouveaux messages dans la discussion ouverte. Appuyez sur `Alt+I` pour ouvrir les informations de la discussion. Appuyez sur `Échap` pour fermer la discussion.

### La liste des messages
Le message le plus récent est en bas. Quand vous remontez, whatSnap charge les messages plus anciens. Des lignes de date entre les messages indiquent le début de chaque jour. À la souris, pendant que vous lisez des messages plus anciens, le jour s'affiche en haut de la liste, et un bouton rond en bas à droite va au message le plus récent, avec le nombre de nouveaux messages arrivés entre-temps. Au clavier, `Fin` fait la même chose.

| Touche | Action |
|---|---|
| `Flèche haut` et `Flèche bas` | Se déplacer d'un message. |
| `Page précédente` et `Page suivante` | Se déplacer d'une page, ou du nombre de messages choisi dans `Page précédente et Page suivante dans la liste des discussions et la liste des messages se déplacent de`, dans l'onglet Discussions des paramètres. |
| `Début` | Aller au message le plus ancien de la discussion. |
| `Fin` | Aller au message le plus récent. |
| `Entrée` | Lire un message vocal. Sur un appel, rappeler ou rejoindre l'appel. Sur une fiche contact, l'ouvrir. Sur une position, l'ouvrir dans Google Maps. |
| `Espace` | Lire ou mettre en pause un message vocal. |
| `Maj+Espace` | Arrêter le message vocal en cours de lecture ou en pause. |
| `Maj+Entrée` | Afficher le texte complet du message dans une fenêtre. |
| `Flèche gauche` | Sur une réponse, lire le message auquel elle répond. |
| `Flèche gauche` deux fois | Sur une réponse, aller au message auquel elle répond. Quand la réponse cite un message d'une autre discussion, par exemple une réponse privée à un message de groupe, whatSnap ouvre cette discussion au message cité, comme WhatsApp Web. |
| `Flèche droite` | Sur un message qui a des réponses, lire la réponse suivante. |
| `Flèche droite` deux fois | Aller à la réponse suivante au message sélectionné. Après être allé à un message cité avec `Flèche gauche` deux fois, cela vous ramène à la réponse. |
| `T` | Annoncer uniquement l'état et l'heure du message, par exemple « Lu, envoyé à 10:42 ». |
| `R` | Répondre. |
| `E` | Modifier votre message. |
| `S` | Marquer comme important ou retirer des importants. |
| `F` | Transférer. |
| `V` | Voter à un sondage, ou répondre à un évènement. |
| `Suppr` | Supprimer. |
| `Alt+Maj+R` | Réagir, ou voir qui a réagi. |
| `Ctrl+1` à `Ctrl+0` | Réagir avec l'une de vos 10 réactions rapides. Appuyez à nouveau pour retirer la réaction. |
| `Ctrl+C` | Copier le texte ou le fichier du message. |
| `Ctrl+V` | Envoyer les fichiers que vous avez copiés, ou une capture d'écran ou une image que vous avez copiée. |
| `Ctrl+Espace` | Activer ou désactiver le mode sélection. |
| Touche `Applications` ou `Maj+F10` | Ouvrir le menu d'actions du message. |

Partout dans une discussion ouverte, `Alt+Maj+1` lit le message le plus récent, `Alt+Maj+2` celui d'avant, et ainsi de suite jusqu'à `Alt+Maj+0` pour le 10e plus récent, sans déplacer le curseur dans la liste des messages. Appuyez deux fois rapidement sur la même touche pour ouvrir ce message dans la fenêtre `Afficher le texte du message`. Si les messages les plus récents ne sont pas chargés parce que vous êtes remonté dans la discussion, appuyez d'abord sur `Fin` dans la liste des messages.

Si `Taper une lettre dans la liste des messages commence un message` est activé dans les paramètres, taper une lettre, un chiffre ou un signe de ponctuation dans la liste vous amène dans le champ de message avec ce caractère. Les touches-lettres de la liste nécessitent alors `Alt` : `Alt+R` répond, `Alt+F` transfère, `Alt+S` marque comme important, `Alt+V` vote et `Alt+J` recule. `Alt+E`, `Alt+L` et `Alt+T` restent `Aller au champ de message` et `Lire à voix haute les nouveaux messages` ; pour modifier, avancer ou entendre l'état depuis la liste, attribuez donc d'autres touches à ces actions dans `Raccourcis clavier...`.

Pendant la lecture d'un message vocal, `Flèche gauche` et `J` reculent de 5 secondes, `Flèche droite` et `L` avancent de 5 secondes. Pour reculer et avancer d'une autre durée, de 2 secondes à 1 minute, utilisez `Reculer et avancer dans les messages vocaux de` dans l'onglet Discussions des paramètres. Quand le message est en pause, ces touches ne font rien, il reste donc en pause. Pour changer la vitesse, appuyez sur `[` pour ralentir ou `]` pour accélérer, ou utilisez le bouton de vitesse. Son nom est la vitesse actuelle, par exemple `1.0x`. Comme sur WhatsApp Web, la vitesse choisie est conservée pour tous les messages vocaux.

Pour arrêter un message vocal, appuyez sur `Maj+Espace`. La prochaine fois que vous le lirez, il repartira du début. Quand vous fermez la discussion ou en ouvrez une autre, le message vocal s'arrête aussi.

Le menu d'actions d'un message contient ces éléments, quand ils s'appliquent au message : `Copier`, `Copier le lien`, `Répondre`, `Répondre en privé`, `Transférer...`, `Modifier`, `Supprimer`, `Réagir...` (ou `Réactions...` quand vous ne pouvez pas réagir), `Marquer comme important` ou `Retirer des importants`, `Réessayer l'envoi`, `Redemander`, `Enregistrer le message vocal...`, `Infos du message`, `Copier toutes les photos`, `Copier le numéro`, `Écrire au numéro`, `Écrire au contact`, `Voir le contact...`, `Télécharger le contact...`, `Ouvrir dans Maps`, `Jouer le son`, `Modifier la question du sondage...` et `Signaler...`. `Copier le lien` copie un lien du message, et demande lequel s'il y en a plusieurs. Quand vous réagissez, whatSnap annonce « Réaction avec » suivi de l'émoji, ou « Réaction retirée ». Dans un groupe, un sous-menu pour l'expéditeur vous permet de lui écrire ou de l'appeler. Dans une chaîne, un sous-menu permet d'épingler une publication, ou de voir qui a réagi ou voté.

### Réactions
Un message qui a des réactions les lit après son texte. Dans un groupe avec 4 réactions ou plus, il lit combien de personnes ont réagi avec chaque émoji, par exemple « réactions : 👍 3 dont vous, ❤️ 2 ». Sinon, il lit chaque personne, par exemple « Amir a réagi avec 👍 ». Dans les deux cas, il en lit 5 au maximum, puis « et 3 autres réactions ». `Comment les réactions sont lues dans les discussions`, dans l'onglet Discussions des paramètres, permet de toujours utiliser le décompte, ou toujours les noms.

Quand le message sélectionné a des réactions, un bouton `Voir les réactions` suit la liste des messages dans l'ordre de tabulation. Il ouvre la liste des personnes qui ont réagi.

`Alt+Maj+R`, ou `Réagir...` dans le menu d'actions, ouvre la fenêtre des réactions. Quand personne n'a encore réagi, elle contient un champ `Rechercher un émoji` et une liste `Réactions` avec vos réactions rapides en premier, puis les émojis utilisés récemment. Dans la liste, `Entrée` réagit avec l'émoji sélectionné, les chiffres `1` à `0` réagissent avec vos réactions rapides, et `Suppr` retire votre réaction. Choisir l'émoji avec lequel vous avez déjà réagi le retire aussi. Quand des personnes ont réagi, la fenêtre a deux onglets, `Réagir` et `Qui a réagi` ; `Ctrl+Tab` passe de l'un à l'autre. `Qui a réagi` liste chaque personne avec son émoji et le moment de sa réaction, et `Filtrer par réaction` n'affiche qu'un seul émoji. Sur votre propre ligne, `Suppr` retire votre réaction.

`Ctrl+1` à `Ctrl+0` dans la liste des messages réagissent avec vos réactions rapides sans ouvrir la fenêtre. Pour les choisir, utilisez `Personnaliser les réactions rapides (Ctrl+1 à Ctrl+0)...` dans l'onglet Discussions des paramètres.

### Positions
Une position affiche le nom du lieu et son adresse quand elle les a. Appuyez sur `Entrée` dessus, ou utilisez `Ouvrir dans Maps` dans son menu d'actions, pour l'ouvrir dans Google Maps, comme sur WhatsApp Web. Comme sur WhatsApp Web, une position en direct ne peut être suivie que sur votre téléphone ; whatSnap ouvre l'endroit où le partage a commencé.

### Fiches contact
Quand quelqu'un vous envoie un contact, le message se lit `Contact :` suivi du nom. Appuyez sur `Entrée` dessus pour ouvrir la fenêtre `Voir le contact`. Un message contenant plusieurs contacts ouvre la liste de tous ces contacts, chaque nom étant suivi de sa place dans la liste, par exemple `(2 sur 3)`.

Un contact qui n'a qu'un nom et un numéro tient sur une seule ligne. Sinon, la liste affiche le nom et la fonction, chaque numéro WhatsApp, puis les adresses e-mail, les adresses du domicile et du travail, les autres numéros de téléphone, l'anniversaire, le surnom et les autres comptes, comme WhatsApp Web. Les boutons agissent sur l'élément sélectionné :

- `Écrire` ouvre une discussion avec la personne. Sur le nom, il utilise son numéro WhatsApp. Si le contact en a plusieurs, il demande lequel.
- `Envoyer un e-mail` ouvre votre application de messagerie sur une adresse e-mail. `Ouvrir dans Maps` ouvre une adresse dans Google Maps.
- `Copier` copie le numéro, l'adresse ou le nom sélectionné.
- `Enregistrer le contact` ouvre le formulaire de contact avec le nom et le numéro déjà remplis, pour que vous puissiez enregistrer la personne dans vos contacts. Si elle est déjà enregistrée, le bouton devient `Modifier le contact`. Le contact doit comporter un numéro WhatsApp.
- `Voir l'entreprise` apparaît pour un contact d'entreprise. Il ouvre la discussion et les infos de l'entreprise.
- `Ajouter au groupe` apparaît dans un groupe dont vous êtes admin, si la personne n'en est pas encore membre. Il demande confirmation avant de l'ajouter. Quand WhatsApp active cette fonction pour votre compte, il demande ensuite s'il faut aussi lui envoyer les messages récents du groupe.

Seuls les numéros que le téléphone de l'expéditeur a marqués comme numéros WhatsApp peuvent recevoir un message, comme sur WhatsApp Web. Les autres numéros sont seulement listés.

Le menu d'actions d'une fiche contact contient `Écrire au contact`, `Voir le contact...` et `Télécharger le contact...`, qui enregistre le contact dans un fichier `.vcf`. Si whatSnap ne parvient pas à lire un contact, il propose de le télécharger pour que vous puissiez l'ouvrir avec une autre application.

### Mode sélection
En mode sélection, `Espace` sélectionne ou désélectionne un message. whatSnap annonce « Mode sélection » quand vous y entrez, puis « 1 message sélectionné », « 2 messages sélectionnés », etc. chaque fois que vous sélectionnez ou désélectionnez un message. Une barre indique combien de messages vous avez sélectionnés, avec les boutons `Supprimer` et `Annuler`. Pour quitter le mode sélection, appuyez sur `Ctrl+Espace` ou `Échap`. `Échap` fonctionne aussi sur les boutons de la barre.

Les photos et vidéos envoyées en album apparaissent comme un seul élément, tout comme quatre photos ou vidéos sans légende ou plus, envoyées à la suite par une même personne à moins de dix minutes d'intervalle, comme sur WhatsApp Web. Un album se présente ainsi : `Album : 4 photos`, avec les réactions à toutes ses photos. Appuyez sur Entrée dessus, ou utilisez `Ouvrir l'album`, pour lister les éléments sous la forme `Photo 2 sur 4`. Dans cette liste, Flèche haut et Flèche bas passent d'un élément à l'autre, Entrée ouvre l'élément (ou le télécharge), `Enregistrer sous...` l'enregistre, et Échap revient à la liste des messages.

### Écrire des messages
Saisissez votre message dans le champ de message. Si `Entrée pour envoyer` est activé dans les paramètres, `Entrée` envoie le message et `Maj+Entrée` commence une nouvelle ligne. Si cette option est désactivée, utilisez le bouton `Envoyer le message`. whatSnap ne vous relit pas vos propres messages quand vous les envoyez.

Les nouveaux messages de la discussion ouverte sont lus à voix haute. Pour arrêter cela dans toutes les discussions, désactivez `Lire à voix haute les nouveaux messages dans la discussion ouverte` dans l'onglet Notifications des paramètres. Pour le modifier dans une seule discussion, utilisez les paramètres de notification de cette discussion, ou appuyez sur `Alt+L` dans celle-ci. Les messages que vous envoyez vous-même ne sont pas lus, sauf si vous activez `Lire aussi à voix haute vos propres messages envoyés` ; ils sont alors lus une fois envoyés.

- Pour répondre, appuyez sur `R` sur un message. La réponse s'affiche au-dessus du champ de message. Pour la retirer, utilisez `Retirer la citation` ou appuyez sur `Échap`.
- Pour répondre à un message de groupe dans une discussion privée avec la personne qui l'a envoyé, choisissez `Répondre en privé` dans le menu d'actions du message. whatSnap ouvre votre discussion avec cette personne et commence une réponse qui cite le message du groupe, comme WhatsApp Web. Elle voit la citation, et de quel groupe elle vient. `Répondre en privé` n'est pas proposé pour vos propres messages. Dans le groupe d'annonces d'une communauté, il n'est proposé que pour les personnes de vos contacts, sauf si vous êtes admin de la communauté.
- Pour modifier, appuyez sur `E` sur votre message. Dans le champ de message vide, `Flèche haut` modifie votre dernier message, comme WhatsApp sur téléphone et sur Windows. Seul votre tout dernier message peut être modifié de cette façon, et seulement tant que WhatsApp permet encore de le modifier. Pour désactiver cela, utilisez `Flèche haut dans un champ de message vide modifie votre dernier message` dans l'onglet Discussions des paramètres. Pour arrêter la modification, appuyez sur `Échap` ou utilisez `Annuler la modification`.
- Pour mentionner quelqu'un dans un groupe, tapez `@` puis les premières lettres de son nom.
- Quand vous tapez un lien, whatSnap affiche son aperçu au-dessus du champ de message dès que vous arrêtez de taper, comme WhatsApp Web. Appuyez sur `Maj+Tab` dans le champ de message pour l'atteindre : il lit « Aperçu du lien : », le titre et la description, puis « Retirer ». Appuyez dessus pour envoyer le message sans l'aperçu. Le champ de message s'agrandit pendant la saisie, jusqu'à six lignes.
- `Alt+Maj+E` ouvre le panneau des émojis. `Alt+Maj+S` ouvre les stickers. Dans le panneau des émojis, `Flèche bas` dans le champ de recherche va aux résultats.
- Pour trouver un émoji pendant la saisie, comme sur WhatsApp Web, tapez `:` puis au moins deux lettres de son nom anglais, par exemple `:smi`. Vous pouvez taper plusieurs mots, séparés par une espace, par exemple `:white cane`. Une liste de 10 émojis au maximum apparaît sous le champ de message. Utilisez `Flèche haut` et `Flèche bas` pour choisir, et `Entrée` ou `Tab` pour l'insérer. `Échap` ferme la liste.
- Pour mettre en forme du texte comme sur WhatsApp Web, sélectionnez-le et appuyez sur `Ctrl+B` pour le gras, `Ctrl+I` pour l'italique, `Ctrl+Maj+X` pour le barré, ou `Ctrl+Maj+I` pour le code en ligne. Appuyez à nouveau sur les mêmes touches pour retirer la mise en forme. Sans sélection, ces touches insèrent les deux marques avec le curseur entre elles. whatSnap écrit les marques propres à WhatsApp, comme `*gras*` et `_italique_`, que tout le monde voit mises en forme.

### Vérification orthographique
whatSnap utilise le correcteur orthographique de Windows. Appuyez sur `F7` pour sélectionner le mot mal orthographié suivant et entendre ses suggestions. Appuyez sur la touche Applications sur un mot mal orthographié pour voir ses suggestions, `Ajouter au dictionnaire` et `Ignorer`. Pour être averti quand vous tapez un mot mal orthographié, activez `Annoncer quand un mot saisi est mal orthographié` dans les paramètres.

### Remplacer le texte par des émojis
Quand ce réglage est activé, whatSnap transforme certains textes en émoji pendant la saisie, par exemple `:-)` ou `(y)`. Appuyez sur `Retour arrière` juste après pour revenir au texte. Pour la liste complète, utilisez `Remplacer le texte par des émojis : voir l'aide...` dans l'onglet Discussions des paramètres.

### Envoyer des fichiers
Appuyez sur `Joindre un fichier`, ou sur `Alt+A` comme sur WhatsApp Web, pour ouvrir un menu :

- `Document` : envoyer n'importe quel fichier en tant que document. Les photos gardent leur qualité maximale.
- `Photos et vidéos`
- `Audio` : envoyer des fichiers audio à écouter dans la discussion.
- `Contact`
- `Sondage` : créer un sondage ou un quiz.
- `Évènement`
- `Sticker`

Avant l'envoi, vous pouvez ajouter une légende et d'autres fichiers. Pour envoyer une photo ou une vidéo qui ne pourra être ouverte qu'une fois, cochez `Vue unique`. Avec une seule photo ou vidéo, `Programmer...` l'envoie plus tard, quand WhatsApp permet à votre compte de programmer des photos et des vidéos.

### Sondages
`Joindre un fichier -> Sondage` ouvre la fenêtre `Créer un sondage`. Saisissez la question et les options, une par ligne. `Autoriser plusieurs réponses` est activé par défaut. `Quiz` crée un quiz avec une seule bonne réponse. Quand WhatsApp les active pour votre compte, deux autres choix apparaissent, sauf dans les chaînes et les quiz :

- `Masquer le nom des votants` : les gens voient le nombre de votes, mais pas qui a voté.
- `Fin :` arrête le sondage après 1 heure, 8 heures, 24 heures, 3 jours ou 7 jours. Dans une discussion avec des messages éphémères, le sondage doit se terminer avant de disparaître.

Quand un sondage est terminé, `V` annonce « Ce sondage est terminé. ». Les sondages envoyés par d'autres personnes indiquent quand ils se terminent, et les options ajoutées par d'autres personnes sont listées avec le nom de qui les a ajoutées. Pendant 15 minutes après l'envoi d'un sondage, `Modifier la question du sondage...`, dans son menu d'actions, change la question pour tout le monde, quand WhatsApp permet à votre compte de modifier les sondages.

Vous pouvez aussi faire glisser des fichiers depuis l'Explorateur de fichiers sur la discussion ouverte, ou les coller avec `Ctrl+V` dans le champ de message ou dans la liste Messages. Une capture d'écran (`Impr écran` ou `Windows+Maj+S`) ou une image copiée avec « Copier l'image » se colle de la même façon, en PNG nommé d'après la date et l'heure. Quand vous copiez du texte accompagné d'une image de lui-même, comme le fait Word, `Ctrl+V` colle le texte.

### Messages vocaux

| Touche | Action |
|---|---|
| `Ctrl+Maj+R` | Démarrer l'enregistrement. |
| `Alt+P` | Mettre en pause ou reprendre l'enregistrement. |
| `Alt+Maj+P` | Pendant que l'enregistrement est en pause, lire ou mettre en pause ce que vous avez déjà enregistré. |
| `Alt+D` ou `Échap` | Abandonner l'enregistrement. |
| `Ctrl+Entrée` | Envoyer le message vocal. |

Vous pouvez aussi utiliser les boutons `Enregistrer un message vocal`, `Mettre l'enregistrement en pause`, `Lire l'aperçu`, `Envoyer le message vocal` et `Abandonner le message vocal`. Si vous ouvrez une autre discussion pendant l'enregistrement, celui-ci est abandonné. Cochez `Vue unique` avant l'envoi pour l'envoyer comme message vocal à écoute unique.

### Autres actions sur la discussion
Le menu Conversation propose d'autres actions pour la discussion ouverte. Il n'affiche que celles qui s'appliquent à cette discussion. Quand la liste des discussions a le focus, les raccourcis de `Mettre en sourdine`, `Archiver la discussion`, `Épingler la discussion`, `Verrouiller la discussion` et `Marquer comme non lu` agissent sur la discussion où vous êtes dans la liste, comme sur WhatsApp Web :

- `Rechercher dans la discussion` (`Ctrl+Maj+F`). `Échap` ferme la recherche et revient à la liste Messages.
- `Aller à la date...` : demande une date au format année-mois-jour, par exemple `2026-03-27`, et va au premier message de ce jour ou d'après. Une date postérieure au dernier message va au plus récent.
- `Messages épinglés...`, sauf dans les listes de diffusion.
- `Catalogue business...`, uniquement dans une discussion avec une entreprise.
- `Programmer un message...` (`Ctrl+Maj+T`) et `Messages programmés...` (`Ctrl+Maj+K`), dans une discussion avec une personne ou un groupe. Voir Messages programmés ci-dessous.
- `Mettre en sourdine` (`Ctrl+Maj+M`)
- `Archiver la discussion` (`Ctrl+Maj+E`)
- `Épingler la discussion` (`Ctrl+Maj+P`)
- `Verrouiller la discussion` (`Ctrl+L`)
- `Marquer comme non lu` (`Ctrl+Maj+U`)
- `Messages éphémères...`, sauf dans les chaînes.
- `Confidentialité avancée de la discussion...`, sauf dans les chaînes et les listes de diffusion.
- `Signaler...`, sauf dans les chaînes et les listes de diffusion.
- `Bloquer ou débloquer le contact`, uniquement dans une discussion avec une personne.
- `Marquer comme important` (`Alt+8`)

### Messages programmés
Comme sur WhatsApp Web, vous pouvez écrire un message maintenant et le faire envoyer plus tard par WhatsApp. Les serveurs de WhatsApp l'envoient à l'heure choisie, même si whatSnap ou votre ordinateur est éteint. Cela fonctionne dans les discussions avec une personne et dans les groupes.

- `Conversation -> Programmer un message...` (`Ctrl+Maj+T`) ouvre la fenêtre `Programmer le message`. Le champ `Message` contient d'abord ce que vous avez saisi dans le champ de message. Choisissez la `Date`, l'`Heure` et la `Minute`. L'heure proposée au départ est celle que suggère WhatsApp Web. L'heure doit être au moins 10 minutes après maintenant et au plus 14 jours plus tard, sauf si WhatsApp fixe d'autres limites pour votre compte. Appuyez sur `Programmer le message`. Le champ de message est vidé, comme après un envoi, et la discussion affiche « Vous avez programmé un message ».
- `Conversation -> Messages programmés...` (`Ctrl+Maj+K`) liste les messages programmés de la discussion, avec la date d'envoi de chacun. Sélectionnez-en un et utilisez `Envoyer maintenant`, `Supprimer` (ou la touche `Suppr`) pour annuler sa programmation, ou `Copier le texte`. Un message dont l'envoi a échoué indique `Non envoyé`.
- Une discussion peut avoir jusqu'à 30 messages programmés en attente. Dans les groupes, les personnes qui rejoignent le groupe après la programmation d'un message ne le recevront pas.
- Les messages que d'autres personnes programment apparaissent dans la discussion quand WhatsApp les envoie.
- Si WhatsApp permet à votre compte de programmer des photos et des vidéos, joignez une photo ou une vidéo et appuyez sur `Programmer...` dans la fenêtre de pièce jointe. La légende est facultative.
- Si WhatsApp n'a pas activé la programmation pour votre compte, whatSnap l'indique, et masque les éléments de menu quand WhatsApp signale que la fonctionnalité est désactivée.

### Onglet Vue d'ensemble
Infos du contact (`Alt+I` dans une discussion individuelle) et Infos du groupe s'ouvrent tous deux sur un onglet `Vue d'ensemble`, le premier onglet, comme la page d'infos de WhatsApp Web. Dans un groupe, il commence par les champs `Nom du groupe` et `Description du groupe`, un bouton `Enregistrer le nom et la description`, et les boutons `Changer la photo du groupe...` et `Supprimer la photo du groupe...`. Si seuls les admins peuvent modifier les infos du groupe et que vous n'êtes pas admin, les deux champs sont en lecture seule et les boutons sont masqués. Viennent ensuite un court résumé de la discussion et uniquement les éléments qui s'appliquent à cette discussion :

- `Coordonnées du contact...` (une personne seulement) : ouvre une fenêtre avec son nom, son numéro de téléphone, ses infos et les boutons `Appel vocal`, `Appel vidéo`, `Modifier le contact` et `Supprimer le contact`.
- `Verrouiller cette discussion` : un interrupteur pour verrouiller la discussion.
- `Discussion restreinte (modifiée sur votre téléphone)` : affiché uniquement quand la discussion est restreinte. Comme sur WhatsApp Web, il est toujours grisé, car seul votre téléphone peut le modifier.
- `Paramètres de notification...`, `Messages éphémères...` (sauf dans les chaînes) et `Confidentialité avancée de la discussion...` (sauf dans les chaînes et les listes de diffusion).
- `Messages importants` : va à la liste des messages importants.
- `Exporter la discussion...`, `Effacer la discussion...`, `Bloquer le contact...` ou `Débloquer le contact` (une personne seulement), `Signaler...` et `Supprimer la discussion...`.

Les thèmes de discussion ne sont pas encore disponibles dans whatSnap.

### Infos du groupe
Appuyez sur `Alt+I` dans un groupe pour ouvrir ses informations. L'onglet Membres contient un champ de recherche, la liste des membres et, si vous êtes admin, les boutons `Ajouter un membre`, `Lien d'invitation...` et `Demandes d'adhésion...`, puis `Voir les changements de membres` pour tout le monde. Ce dernier liste, du plus récent au plus ancien, qui a rejoint, quitté, été ajouté ou été retiré. Appuyez sur `Entrée`, sur la touche Applications ou sur `Maj+F10` sur un membre pour ouvrir son menu. Comme sur WhatsApp Web, le menu n'affiche que les éléments qui s'appliquent à ce membre :

- `Écrire à` suivi du nom du membre, pour ouvrir votre discussion avec lui.
- `Infos du contact`, pour voir ses infos, l'appeler ou l'enregistrer.
- `Ajouter aux contacts`, quand il n'est pas dans vos contacts.
- `Nommer admin du groupe`, quand vous êtes admin et qu'il ne l'est pas. whatSnap demande d'abord confirmation.
- `Retirer`, quand vous êtes admin. La personne qui a créé le groupe ne peut pas être retirée. whatSnap demande d'abord confirmation.
- `Retirer des admins`, quand vous êtes admin et qu'il l'est aussi, sauf s'il s'agit de la personne qui a créé le groupe.
- `Vérifier le code de sécurité`, pour tout le monde sauf vous. Il affiche les 60 chiffres à comparer avec ceux de son téléphone, et un QR code que son téléphone peut scanner. `Copier le code` copie les chiffres.
- `Envoyer l'historique des messages`, pour une personne arrivée dans les 30 derniers jours qui ne l'a pas encore reçu, quand vous êtes admin ou que le groupe permet à tous les membres de partager l'historique. Il lui envoie jusqu'à 100 messages des 30 jours précédant son arrivée. whatSnap demande d'abord confirmation et vous indique combien de messages elle recevra.
- `Modifier l'étiquette de membre`, sur votre propre nom. Il va au champ `Votre étiquette dans ce groupe`.

## Appels
Pour appeler, ouvrez une discussion et utilisez `Appel` ou `Appel vidéo`. Vous pouvez aussi appeler depuis la section Appels, ou appuyer sur `Entrée` sur un appel dans la liste Messages.

Quand vous appelez quelqu'un, la fenêtre d'appel affiche le nom de la personne appelée et son numéro de téléphone, si whatSnap le connaît. En dessous, elle indique où en est l'appel, comme WhatsApp : `Appel en cours...` jusqu'à ce que son téléphone reçoive l'appel, puis `Sonnerie en cours...`, et `Connexion...` quand la personne répond.

Quand un appel arrive, la fenêtre d'appel s'ouvre et whatSnap joue la sonnerie. Appuyez sur `Alt+Maj+Y` pour répondre, ou sur `Alt+Maj+N` pour refuser. Ces deux raccourcis fonctionnent depuis tous les programmes, mais seulement pendant qu'un appel sonne. Si un autre programme utilise l'un d'eux, whatSnap vous le signale. `Ignorer` (ou `Échap`) ferme la fenêtre d'appel et coupe la sonnerie, mais l'appel continue de sonner : une barre en haut de la fenêtre principale propose alors `Ouvrir la fenêtre d'appel`, `Répondre` et `Refuser`. Quand un appel se termine, la fenêtre d'appel reste ouverte avec `Rappeler` et `Fermer`.

Si quelqu'un appelle alors que vous êtes déjà en appel, l'appel n'est pas refusé : whatSnap annonce qui appelle et joue la tonalité d'appel en attente (deux bips courts). La fenêtre d'appel affiche alors `Raccrocher et répondre` et `Refuser l'appel en attente`, et `Alt+Maj+Y` et `Alt+Maj+N` font la même chose. Si votre appel en cours se termine d'abord, l'appel en attente sonne comme un appel normal. Si l'appelant abandonne, whatSnap vous signale que vous l'avez manqué. Un seul appel peut être en attente ; un troisième appelant entend que vous êtes occupé.

La fenêtre d'appel contient ces boutons :

- `Couper le micro`
- `Activer la caméra`
- `Partager l'écran`
- `Réglages des appareils`
- `Ajouter un participant`
- `Lever la main`
- `Réagir...`
- `Raccrocher`

Dans la fenêtre d'appel, `Ctrl+Maj+V` allume ou éteint la caméra, `Ctrl+Maj+S` démarre ou arrête le partage d'écran, `Ctrl+Maj+M` coupe ou réactive votre micro, et `Ctrl+Maj+D` ouvre ou ferme les réglages des appareils. Dans un appel avec une entreprise qui a un menu téléphonique, taper un chiffre, `*` ou `#` dans la fenêtre d'appel appuie sur cette touche du menu. Dans Paramètres, Entrées et sorties : `Couper le micro par défaut quand vous passez ou rejoignez un appel` commence chaque appel micro coupé ; `Désactiver tout traitement du son pendant les appels` envoie votre micro tel quel et lit l'autre personne sans amélioration (le réglage prend effet immédiatement, y compris pendant un appel, et Annuler ou Échap l'annule) ; `Envoyer en stéréo pendant les appels (expérimental)` sépare la gauche et la droite quand vous partagez le son de votre écran, ou avec un micro stéréo quand tout traitement du son est désactivé (seuls les autres utilisateurs de whatSnap l'entendent en stéréo ; les applications de WhatsApp le lisent en mono) ; et `Afficher les contacts fréquents dans l'onglet Appels` masque ou affiche cette liste. Quand vous partagez votre écran avec son son, celui-ci est baissé pendant que vous parlez, comme le fait WhatsApp, pour qu'on vous entende par-dessus. Dans la fenêtre principale et dans la fenêtre d'appel, `Ctrl+M` coupe ou réactive votre micro, et `Ctrl+W` met fin à l'appel.

Dans un appel de groupe, la liste Participants indique qui est dans l'appel, et signale quand quelqu'un a le micro coupé. Comme dans WhatsApp, tout participant à un appel de groupe peut utiliser `Couper le micro de` pour couper le micro de la personne sélectionnée ; le bouton est grisé si son micro est déjà coupé. `Retirer` n'apparaît que dans un appel lancé depuis un lien d'appel que vous avez créé ou dont vous êtes admin. Quand vous sélectionnez une personne qui n'est pas dans l'appel, par exemple parce qu'elle l'a manqué ou refusé, `Faire sonner` l'appelle à nouveau. Tant qu'elle sonne encore, le même bouton devient `Arrêter de faire sonner` et arrête de la faire sonner. Dans un appel lancé depuis un lien d'appel que vous avez créé, `Approuver les nouveaux participants` fait attendre les personnes jusqu'à ce que vous les fassiez entrer. Utilisez `Faire entrer` et `Ne pas faire entrer` pour chacune. Vous pouvez aussi choisir votre micro, votre haut-parleur et votre caméra dans la fenêtre d'appel.

### Supprimer des appels
Dans la section Appels, sélectionnez un appel sous Appels récents et appuyez sur `Suppr`, ou ouvrez son menu contextuel et choisissez `Supprimer l'appel`. Pour supprimer tous vos appels, choisissez `Effacer le journal d'appels...` dans ce même menu. whatSnap supprime un appel de la même façon que WhatsApp Web, l'appel est donc aussi supprimé sur vos autres appareils associés.

### Liens d'appel
- `Appels -> Créer un lien d'appel...` crée un lien que n'importe qui peut utiliser pour rejoindre un appel. Dans la fenêtre Lien d'appel, `Approuver les nouveaux participants` fait attendre les personnes jusqu'à ce que vous les fassiez entrer, comme sur WhatsApp Web.
- `Appels -> Rejoindre un appel par lien...` rejoint un appel à partir d'un lien.
- Comme sur WhatsApp Web, vous recevez une notification quand quelqu'un rejoint un appel par votre lien, ou attend que vous le fassiez entrer.

## Statut
La section Statut affiche les statuts de vos contacts, une ligne par personne, comme WhatsApp Web. Vos propres statuts viennent en premier, sous `Mon statut`. Viennent ensuite les titres `Récents` (les personnes dont vous n'avez pas encore vu les statuts), `Vu` et `En sourdine`. Une ligne indique combien de statuts la personne a publiés, combien sont nouveaux, et l'heure du plus récent. Une personne qui n'a qu'un statut affiche ce statut, comme avant.

Appuyez sur `Entrée` sur une ligne pour ouvrir la visionneuse de statuts. Elle commence au premier statut de cette personne que vous n'avez pas vu, et lit les statuts les uns après les autres. Après le dernier statut d'une personne, elle continue avec la personne suivante dans la même partie de la liste. `Mon statut` ne lit que vos propres statuts.

| Touche | Action |
|---|---|
| `Flèche gauche` | Aller au statut précédent. |
| `Flèche droite` | Aller au statut suivant. |
| `Espace` | Mettre en pause ou reprendre. |
| `H` | Aimer le statut avec un cœur, ou retirer votre « J'aime ». `Alt+L` fait la même chose. |
| `Échap` | Fermer la visionneuse. |

Dans la visionneuse, vous pouvez aimer, répondre, réagir, ouvrir la discussion et mettre la personne en sourdine. `J'aime` envoie un cœur vert que seule la personne qui a publié le statut voit, comme le bouton J'aime de WhatsApp Web. Les autres émojis envoient une réponse dans la discussion avec la personne. Pour vos propres statuts, vous pouvez voir qui les a vus et les supprimer. Le menu contextuel d'une ligne propose les mêmes actions. Sur `Mon statut`, si vous avez plusieurs statuts, `Vu par...` et `Supprimer...` vous demandent de quel statut il s'agit.

Quand WhatsApp active les statuts de chaînes pour votre compte, les statuts des chaînes que vous suivez viennent après les personnes, une ligne par chaîne, avec `(chaîne)` après son nom. Ils affichent leur texte et leurs légendes.

Pour publier un statut, utilisez `Publier un statut...` et choisissez texte, photo ou vidéo, ou vocal, ou utilisez `Publier un statut photo ou vidéo...`. Un statut vocal s'enregistre dans sa propre fenêtre : appuyez sur `Enregistrer`, parlez jusqu'à 30 secondes, appuyez sur `Arrêter`, choisissez une couleur de fond si vous le souhaitez, puis `Publier le statut` (ou `Ctrl+Entrée`). WhatsApp Web ne peut pas publier de statuts vocaux, whatSnap les envoie donc comme le fait le téléphone.

## Chaînes et communautés
- La section Chaînes affiche les chaînes que vous suivez. Utilisez `Trouver des chaînes...` pour rechercher des chaînes, et `Créer une chaîne...` pour créer la vôtre.
- La section Communautés affiche vos communautés. Ouvrez les informations d'une communauté pour voir ses groupes et les rejoindre.

## Lecteur vidéo
Les vidéos et la visionneuse de statuts utilisent le lecteur vidéo de whatSnap. Ces touches fonctionnent dans le lecteur :

| Touche | Action |
|---|---|
| `K` ou `Espace` | Lire ou mettre en pause. |
| `J` | Reculer de 10 secondes. |
| `L` | Avancer de 10 secondes. |
| `M` | Couper ou rétablir le son. |
| `T` | Annoncer la position actuelle. |

Sur le curseur Position, les flèches déplacent de 5 secondes, `Page précédente` et `Page suivante` de 30 secondes, et `Début` et `Fin` vont au début ou à la fin. Sur le curseur Volume, les flèches changent le volume de 10 %.

## Connexion
whatSnap vous avertit quand il perd la connexion à WhatsApp, et quand il se reconnecte. Pour essayer de vous connecter immédiatement, appuyez sur `F5` (`Compte -> Reconnecter maintenant`).

## Visibilité de la fenêtre et zone de notification
- Quand `Afficher une icône dans la zone de notification` est activé, fermer la fenêtre masque whatSnap dans la zone de notification. whatSnap continue de recevoir les messages et les appels.
- L'icône de la zone de notification indique le nombre de messages non lus. Son menu contient deux éléments :
  - `Ouvrir whatSnap`
  - `Quitter`
- Une seule copie de whatSnap peut tourner. Si vous le relancez, la copie déjà ouverte passe au premier plan.

## Paramètres
Pour ouvrir les paramètres, appuyez sur `Ctrl+,` (`Compte -> Paramètres...`). Certains paramètres sont synchronisés avec WhatsApp sur votre téléphone et sur vos autres appareils associés. Vous ne pouvez pas les modifier tant que whatSnap ne les a pas reçus de WhatsApp.

Les paramètres ont neuf onglets : Général, Compte et profil, Confidentialité, Discussions, Notifications, Personnalisation, Accessibilité, Entrées et sorties, et Stockage et médias. Chaque onglet regroupe ses réglages sous de courts titres.

### Onglet Général
- `Lancer whatSnap au démarrage de Windows` : whatSnap démarre alors en arrière-plan sans ouvrir sa fenêtre. Il se connecte, se synchronise et vous avertit comme d'habitude ; ouvrez-le depuis l'icône de la zone de notification ou en relançant whatSnap.
- `Afficher une icône dans la zone de notification ; la fermeture réduit l'application dans cette zone`
- `Démarrer avec la fenêtre agrandie`
- `Rechercher des mises à jour au démarrage de whatSnap`
- `Journal détaillé du backend, pour diagnostiquer les problèmes de connexion` : le changement prend effet au prochain démarrage de whatSnap.
- `Raccourcis clavier...`
- `Ajouter whatSnap au menu Partager de Windows...`
- `Sauvegarder les paramètres...`, `Restaurer les paramètres...` et `Rétablir tous les paramètres par défaut...`

### Onglet Compte et profil
- `Changer la photo de profil...` et `Supprimer la photo de profil...`
- `Nom affiché`
- `Infos`, avec `Effacer les infos après`.
- `Numéro de téléphone`
- `Nom d'utilisateur` : affiché dès que WhatsApp active les noms d'utilisateur pour votre compte. `Créer un nom d'utilisateur...` ou `Modifier le nom d'utilisateur...` vérifie chaque nom pendant la saisie et indique s'il est libre. `Supprimer le nom d'utilisateur...` le supprime. `Ajouter une clé de nom d'utilisateur...`, `Modifier la clé de nom d'utilisateur...` et `Supprimer la clé de nom d'utilisateur...` définissent la clé dont ont besoin les personnes qui n'ont pas votre numéro pour vous écrire par nom d'utilisateur. Un nom d'utilisateur réservé, ou lié à un compte associé, ne peut être modifié que sur votre téléphone. Les personnes qui n'ont pas enregistré votre numéro voient votre nom d'utilisateur à sa place, et les noms d'utilisateur de vos contacts apparaissent de la même façon dans les discussions, les infos des contacts et les listes de membres des groupes.
- `Afficher les notifications de sécurité` : indiquer dans la discussion quand le code de sécurité d'un contact change.
- `Comptes associés` : vos comptes, avec `Basculer`, `Ajouter un compte...`, `Renommer...`, `Notifications...` et `Retirer...`. Voir [Plusieurs comptes](#plusieurs-comptes).
- `Déconnecter le compte actif...` : déconnecte de WhatsApp sur cet ordinateur le compte affiché, comme `Compte -> Se déconnecter`. Une confirmation est d'abord demandée.

### Onglet Confidentialité
- `Durée par défaut des messages pour les nouvelles discussions`
- `Qui peut voir ma dernière connexion`
- `Qui peut voir quand je suis en ligne`
- `Qui peut voir ma photo de profil`
- `Qui peut voir mes infos (À propos)`
- `Confirmations de lecture` : quand cette option est désactivée, vous n'envoyez ni ne recevez de confirmations de lecture. Dans les groupes, elles sont toujours envoyées.
- `Choisir qui peut voir mes statuts...`
- `Qui peut m'ajouter à des groupes`
- `Mettre en silence les appels inconnus`
- `Protéger l'adresse IP pendant les appels` : les appels passent toujours par les serveurs de WhatsApp, pour que l'autre personne ne puisse pas voir votre adresse IP. C'est le même interrupteur que sur votre téléphone et sur WhatsApp Web.
- Verrouillage des discussions : `Reverrouiller les discussions après une inactivité de`, `Reverrouiller les discussions quand whatSnap est réduit ou masqué`, `Notifier les messages des discussions verrouillées tant qu'elles sont verrouillées` et `Toujours afficher le bouton Discussions verrouillées, même quand les discussions verrouillées sont masquées sur le téléphone`.
- `Désactiver les aperçus de liens` : les liens que vous envoyez partent sans aperçu, sur tous vos appareils.
- `Gérer les contacts bloqués...` : la même liste que `Contacts bloqués...` dans le menu. Elle s'ouvre par-dessus les paramètres.

Les choix des réglages « Qui peut » sont Tout le monde, Mes contacts, Mes contacts sauf... et Personne. Quand vous choisissez Mes contacts sauf..., utilisez le bouton situé en dessous pour choisir les contacts.

### Onglet Discussions
- `Entrée pour envoyer`
- `Masquer les numéros dans les groupes` : quand une personne d'un groupe n'a ni nom enregistré ni nom de profil WhatsApp, whatSnap annonce `Membre inconnu` au lieu de lire son numéro de téléphone. Les messages, les réponses, la liste des discussions et les notifications suivent ce réglage. Il est désactivé par défaut. Les personnes qui ont un nom de profil affichent toujours ce nom.
- `Taper une lettre dans la liste des messages commence un message` : les touches-lettres de la liste Messages nécessitent alors `Alt`.
- `Garder ma position dans la liste des messages au lieu d'aller au message le plus récent` : quand vous envoyez ou supprimez un message, la liste reste là où vous étiez. Quand vous quittez une discussion puis la rouvrez, whatSnap revient au message où vous étiez, sauf si vous étiez sur le message le plus récent ou si de nouveaux messages sont arrivés depuis, auquel cas vous allez toujours au premier non lu. Les positions sont mémorisées jusqu'à la fermeture de whatSnap.
- `Page précédente et Page suivante dans la liste des discussions et la liste des messages se déplacent de` : un écran (par défaut), ou 5, 10, 20 ou 50 éléments.
- `Ouvrir les discussions dans le champ de message plutôt que dans la liste des messages` : désactivé par défaut.
- `Flèche haut dans un champ de message vide modifie votre dernier message` : activé par défaut.
- `Remplacer le texte par des émojis pendant la saisie`, et `Remplacer le texte par des émojis : voir l'aide...` pour la liste complète.
- `Appuyez sur Ctrl+1 à Ctrl+0 sur un message pour réagir avec vos réactions rapides` : activé par défaut.
- `Afficher un bouton Voir les réactions après les messages dans l'ordre de tabulation` : activé par défaut.
- `Annoncer les réactions reçues dans la discussion ouverte` : activé par défaut.
- `Comment les réactions sont lues dans les discussions` : décompte dans les groupes avec 4 réactions ou plus (par défaut), toujours le décompte, ou toujours chaque personne.
- `Personnaliser les réactions rapides (Ctrl+1 à Ctrl+0)...` : choisir l'émoji de chaque touche.
- `Lire automatiquement le message vocal suivant`
- `Vitesse de lecture par défaut`
- `Reculer et avancer dans les messages vocaux de` : de 2 secondes à 1 minute. 5 secondes par défaut.
- `Vérifier l'orthographe dans le champ de message`
- `Annoncer quand un mot saisi est mal orthographié`
- `Lire automatiquement le statut suivant`
- Nouvelle discussion et contacts : `Masquer les numéros des contacts enregistrés`, `Afficher les infos (statut) du contact dans Nouvelle discussion`, `Vérifier automatiquement sur WhatsApp les numéros non enregistrés pendant la saisie` et `Afficher d'abord les discussions récentes dans Nouvelle discussion`.

### Onglet Notifications
- `Notifications de message`
- `Afficher les aperçus` : afficher le texte du message dans les notifications.
- `Notifications de réaction`
- `Sons entrants`
- `Tonalité de notification des messages` : `Par défaut`, `Alerte 1` à `Alerte 10`, ou `Fichier son personnalisé`. Chaque tonalité est jouée quand vous la choisissez. Pour un fichier personnalisé, appuyez sur Tab pour atteindre le bouton `Choisir le fichier de tonalité des messages` qui suit. Une tonalité personnalisée est jouée pendant 10 secondes au maximum et n'est pas partagée avec vos autres ordinateurs.
- `Sons sortants`
- `Notifications de groupe`
- `Sons de groupe`
- `Tonalité de notification des groupes`
- `Notifications d'appel`
- `Sons d'appel entrant` : jouer la sonnerie pour les appels entrants.
- `Sonnerie d'appel` et `Sonnerie d'appel de groupe` : `WhatsApp`, les sonneries fournies avec Windows (`Windows Ring 1` à `10` et `Windows Alarm 1` à `10`), ou `Fichier son personnalisé`, avec un bouton `Choisir le fichier...` après chacune. La sonnerie se répète jusqu'à ce que vous répondiez ou que l'appel s'arrête. Un court extrait est joué quand vous en choisissez une.
- `Aucun son de message quand le mode Ne pas déranger de Windows, un jeu en plein écran ou une présentation est actif`

La façon dont les comptes non affichés vous avertissent se règle pour chaque compte dans la fenêtre Comptes.

### Onglet Personnalisation
- `Choisir le thème` : Paramètre système, Clair ou Sombre. Paramètre système suit le mode clair ou sombre de Windows. Quand le contraste élevé de Windows est activé, whatSnap utilise ses couleurs à la place. Si vous activez ou désactivez le contraste élevé pendant que whatSnap est ouvert, il propose de redémarrer pour que ses couleurs suivent ce réglage.
- `Choisir la langue`
- `Format de l'heure`
- `Afficher les contacts fréquents dans l'onglet Appels`
- `Afficher un bouton pour écrire à Meta AI dans Nouvelle discussion`
- `Modèle du titre de la fenêtre` et `Modèle de la liste des discussions`. Voir Modèles ci-dessous.
- `Rétablir les modèles par défaut`

#### Modèles
Les modèles définissent ce qu'affichent le titre de la fenêtre et chaque ligne de la liste des discussions, et dans quel ordre. Ils utilisent la syntaxe [Jinja2](https://jinja.palletsprojects.com/en/stable/templates/), comme ceux de Fedra.

- Modifiez les champs `Modèle du titre de la fenêtre` et `Modèle de la liste des discussions`.
- Pour revenir aux modèles intégrés pour les deux, choisissez `Rétablir les modèles par défaut`.

whatSnap applique le modèle de la liste des discussions à chaque discussion chaque fois que la liste change, et le modèle du titre de la fenêtre chaque fois que le titre change. Si un modèle contient une erreur de syntaxe, `OK` indique laquelle et garde les Paramètres ouverts. Si vous videz un champ, le modèle intégré est utilisé.

##### Variables disponibles

| Variable | Valeur |
|---|---|
| `{{ name }}` | Nom de la discussion. Modèle de la liste des discussions uniquement. |
| `{{ tags }}` | Étiquettes de la discussion, par exemple `[Épinglé] [En sourdine]`, ou vide. Modèle de la liste des discussions uniquement. |
| `{{ unread }}` | Par exemple `2 messages non lus, 1 mention`, ou vide. Modèle de la liste des discussions uniquement. |
| `{{ time }}` | Heure du dernier message, par exemple `10:02` ou `Hier`, ou vide. Modèle de la liste des discussions uniquement. |
| `{{ message }}` | Le dernier message, avec `Vous :` ou le nom de l'expéditeur dans un groupe, ou votre brouillon sous la forme `Brouillon :` suivi de son texte, ou vide. Modèle de la liste des discussions uniquement. |
| `{{ app }}` | Nom de l'application, `whatSnap`. Modèle du titre de la fenêtre uniquement. |
| `{{ chat }}` | Nom de la discussion ouverte, ou vide. Modèle du titre de la fenêtre uniquement. |
| `{{ account }}` | Nom du compte affiché quand vous en utilisez plusieurs, ou vide. Modèle du titre de la fenêtre uniquement. |
| `{{ unread_elsewhere }}` | Par exemple `3 discussions non lues dans d'autres comptes`, ou vide. Modèle du titre de la fenêtre uniquement. |

Les noms des variables restent en anglais : ce sont ceux que vous devez taper dans les modèles.

##### Conditions

Pour n'afficher un texte que si une variable n'est pas vide, utilisez un bloc `{% if %}` :

```
{% if unread %}, {{ unread }}{% endif %}
```

##### Modèles intégrés

Liste des discussions :

```
{{ name }}{% if tags %} {{ tags }}{% endif %}{% if unread %} | {{ unread }}{% endif %}{% if time %} | {{ time }}{% endif %}{% if message %} | {{ message }}{% endif %}
```

Titre de la fenêtre :

```
{% if chat %}{{ chat }} - {% endif %}{% if account %}{{ account }} - {% endif %}{{ app }}{% if unread_elsewhere %} - {{ unread_elsewhere }}{% endif %}
```

##### Exemples

Le nom de la discussion, puis le dernier message, puis l'heure :

```
{{ name }}{% if message %}, {{ message }}{% endif %}{% if time %}, {{ time }}{% endif %}{% if unread %}, {{ unread }}{% endif %}
```

Un titre de fenêtre sans la discussion ouverte :

```
{% if account %}{{ account }} - {% endif %}{{ app }}{% if unread_elsewhere %} - {{ unread_elsewhere }}{% endif %}
```

### Onglet Accessibilité
- `Lire les messages à voix haute dans la discussion ouverte` : chaque discussion peut modifier ce réglage dans ses paramètres de notification, ou avec `Alt+L`.
- `Annoncer quand quelqu'un écrit`
- `Annoncer quand quelqu'un enregistre un message vocal`

### Onglet Entrées et sorties
- `Microphone (appels et notes vocales)`
- `Nettoyer les messages vocaux` : retirer le bruit de fond et égaliser le volume, comme WhatsApp Web.
- `Envoyer les messages vocaux en stéréo` : garder en stéréo l'enregistrement d'un micro stéréo. Désactivé par défaut, car les iPhone risquent de ne pas lire les messages vocaux en stéréo.
- `Caméra (appels vidéo)`
- `Haut-parleur pour les alertes et les messages vocaux` : utilisé pour les sons de notification, les tonalités de message et les messages vocaux.
- `Haut-parleur pour les appels`, avec `Tester le haut-parleur d'appel`.
- `Couper le micro par défaut quand vous passez ou rejoignez un appel`
- `Désactiver tout traitement du son pendant les appels`
- `Envoyer en stéréo pendant les appels (expérimental)`
- `Expérimental : garder la caméra allumée pendant le partage d'écran` : le changement prend effet au prochain appel.

### Onglet Stockage et médias
- `Télécharger automatiquement les photos`
- `Télécharger automatiquement les fichiers audio`
- `Télécharger automatiquement les vidéos`
- `Télécharger automatiquement les documents`
- Les messages vocaux sont toujours téléchargés. Les autres médias ne se téléchargent automatiquement que pour les contacts et les discussions dans lesquelles vous avez écrit.
- `Qualité de téléchargement des photos et vidéos envoyées en HD` : Qualité standard ou Qualité HD. On peut vous envoyer une photo ou une vidéo en HD ; avec Qualité HD, whatSnap télécharge la copie HD au lieu de la copie standard.
- `Qualité d'envoi des médias` : Qualité standard ou Qualité HD.
- `Ouvrir le dossier du cache des médias...` et `Vider le cache des médias...`

## Raccourcis clavier
Vous pouvez modifier les raccourcis des tableaux ci-dessous avec `Raccourcis clavier...` dans l'onglet Général des paramètres. La fenêtre a un onglet pour chaque menu, et un onglet Messages pour les touches de la liste Messages. Vous pouvez définir un nouveau raccourci, supprimer un raccourci ou rétablir celui par défaut.

### Touches fixes
Ces touches ne peuvent pas être modifiées :

- `Tab` et `Maj+Tab` : passer d'un contrôle à l'autre.
- `Flèche haut`, `Flèche bas`, `Page précédente`, `Page suivante`, `Début` et `Fin` : se déplacer dans une liste.
- `Entrée` : ouvrir l'élément sélectionné.
- `Échap` : dans le champ de recherche de la liste des discussions, effacer la recherche. Dans la liste des discussions avec une recherche encore active, l'effacer. Dans la recherche de la discussion ouverte, fermer la recherche. Pendant que vous répondez à un message, retirer la citation. Sinon, fermer la discussion ou fermer une fenêtre.
- `Ctrl+C` et `Ctrl+V` : copier et coller.
- `Maj+F10` ou la touche Applications : ouvrir le menu d'actions.
- `Ctrl+Maj+Flèche gauche` et `Ctrl+Maj+Flèche droite` : déplacer une section dans la liste Navigation principale.

### Raccourcis par défaut

| Action | Menu | Par défaut |
|---|---|---|
| Paramètres... | Compte | `Ctrl+,` |
| Comptes... | Compte | `Ctrl+Maj+A` |
| Reconnecter maintenant | Compte | `F5` |
| Discussions | Aller | `Alt+1` |
| Appels | Aller | `Alt+2` |
| Statut | Aller | `Alt+3` |
| Messages importants | Aller | `Alt+4` |
| Discussions archivées | Aller | `Alt+5` |
| Communautés | Aller | `Alt+6` |
| Chaînes | Aller | `Alt+7` |
| Nouvelle discussion | Discussions | `Ctrl+N` |
| Nouveau groupe | Discussions | `Ctrl+Maj+N` |
| Rechercher | Discussions | `Ctrl+/` |
| Infos de la discussion | Conversation | `Alt+I` |
| Appel vocal | Conversation | `Alt+Maj+A` |
| Appel vidéo | Conversation | `Alt+Maj+V` |
| Joindre un fichier | Conversation | `Alt+A` |
| Aller au champ de message | Conversation | `Alt+E` |
| Aller à la liste des messages | Conversation | `Alt+M` |
| Annoncer l'état de la discussion | Conversation | `Alt+T` |
| Lire à voix haute les nouveaux messages | Conversation | `Alt+L` |
| Émoji... | Conversation | `Alt+Maj+E` |
| Stickers... | Conversation | `Alt+Maj+S` |
| Faute d'orthographe suivante | Conversation | `F7` |
| Rechercher dans la discussion | Conversation | `Ctrl+Maj+F` |
| Programmer un message... | Conversation | `Ctrl+Maj+T` |
| Messages programmés... | Conversation | `Ctrl+Maj+K` |
| Mettre en sourdine | Conversation | `Ctrl+Maj+M` |
| Archiver la discussion | Conversation | `Ctrl+Maj+E` |
| Épingler la discussion | Conversation | `Ctrl+Maj+P` |
| Verrouiller la discussion | Conversation | `Ctrl+L` |
| Marquer comme non lu | Conversation | `Ctrl+Maj+U` |
| Marquer comme important | Conversation | `Alt+8` |
| Démarrer l'enregistrement | Aucun | `Ctrl+Maj+R` |
| Mettre l'enregistrement en pause | Aucun | `Alt+P` |
| Lire ou mettre en pause l'aperçu vocal | Aucun | `Alt+Maj+P` |
| Abandonner l'enregistrement vocal | Aucun | `Alt+D` |
| Envoyer le message vocal | Aucun | `Ctrl+Entrée` |
| Activer ou couper le micro | Appels | `Ctrl+M` |
| Raccrocher | Appels | `Ctrl+W` |
| Répondre à l'appel entrant | Appels, global | `Alt+Maj+Y` |
| Refuser l'appel entrant | Appels, global | `Alt+Maj+N` |
| Annoncer uniquement l'état et l'heure | Messages | `T` |
| Répondre | Messages | `R` |
| Modifier | Messages | `E` |
| Marquer ou retirer comme important | Messages | `S` |
| Transférer | Messages | `F` |
| Voter au sondage | Messages | `V` |
| Supprimer | Messages | `Suppr` |
| Message vocal : reculer | Messages | `J` |
| Message vocal : avancer | Messages | `L` |
| Message vocal : arrêter | Messages | `Maj+Espace` |
| Message vocal : plus lent | Messages | `[` |
| Message vocal : plus rapide | Messages | `]` |
| Activer ou désactiver le mode sélection | Messages | `Ctrl+Espace` |
| Afficher le texte du message | Messages | `Maj+Entrée` |
| Lire le message le plus récent à Lire le 10e message le plus récent | Conversation | `Alt+Maj+1` à `Alt+Maj+9`, et `Alt+Maj+0` pour le 10e |

Les touches de la liste Messages ne fonctionnent que quand la liste a le focus. Elles demandent exactement les bons modificateurs. Par exemple, `R` répond, mais `Ctrl+R` ne le fait pas.

## Envoyer des fichiers à whatSnap
- Dans l'Explorateur de fichiers, sélectionnez des fichiers, puis utilisez `Envoyer vers -> whatSnap`. whatSnap vous demande à quelles discussions les envoyer. Vous pouvez choisir jusqu'à 5 discussions et ajouter une légende.
- Pour utiliser le menu Partager de Windows, choisissez `Ajouter whatSnap au menu Partager de Windows...` dans l'onglet Général des paramètres, ou cochez cette tâche dans le programme d'installation. Un administrateur doit l'approuver une seule fois.

## Liens
whatSnap ouvre les liens `whatsapp://`, comme les boutons « Partager sur WhatsApp » des pages web, et les pages `wa.me`. Si une autre application, comme WhatsApp pour Windows, ouvre aussi ces liens, choisissez whatSnap dans `Paramètres -> Applications -> Applications par défaut` de Windows.

## Dossier des données
- whatSnap conserve votre session, vos messages, vos médias et vos paramètres dans `%LOCALAPPDATA%\whatSnap`.
- Les paramètres se trouvent dans `settings.json`. Ils sont les mêmes pour tous les comptes.
- Chaque compte ajouté après le premier a son propre dossier dans `accounts`, avec sa propre session, ses messages et ses médias. Tous les comptes partagent le dossier `logs`. La liste des comptes se trouve dans `accounts.json`.
- Les journaux se trouvent dans le dossier `logs`. whatSnap conserve les journaux de la session actuelle et de la précédente. Si vous signalez un problème, envoyez ces journaux avant de relancer whatSnap.

Quand vous désinstallez whatSnap, le programme de désinstallation vous demande si vous voulez supprimer vos données. Il ne supprime que les fichiers créés par whatSnap. Les fichiers que vous avez enregistrés dans d'autres dossiers, comme Téléchargements, restent en place.
