# Aide de CueStar

CueStar envoie des vidéos, des images et des sons sur un écran de sortie (vidéoprojecteur,
écran de scène, régie vidéo). La régie, où vous travaillez, et la **sortie**, qui affiche
l'image, tournent dans deux programmes séparés : une régie qui rame ne retarde aucune image.

Trois modules se partagent l'écran : la **Cuelist** (une conduite de médias lancés au GO, qui
peuvent s'enchaîner tout seuls), le **Diaporama** (un dossier de photos et de vidéos) et la
**Présentation** (un PDF). Le
panneau **Texte** s'affiche à côté pour garder la conduite écrite sous les yeux.

## Prise en main

1. Au lancement, la sortie s'ouvre en plein écran sur le deuxième écran (dans une fenêtre s'il
   n'y en a qu'un). La barre du bas indique **Sortie : 1920×1080 @ 60.00 Hz** quand elle est prête.
   En haut à droite, la pastille **Sortie** est verte quand la sortie tourne (avec le nom de son
   écran) et rouge sinon. Son bouton **Plein écran** met la sortie en plein écran ou dans une
   fenêtre (une confirmation est demandée pour quitter le plein écran).
2. Dans la **Cuelist**, cliquez sur **Ajouter des médias** ou glissez des fichiers sur la liste.
3. Double-cliquez sur un cue, ou mettez-le en attente d'un clic et appuyez sur **Espace** (GO).
4. Le bouton rouge **NOIR** pose un noir par-dessus l'image (la lecture continue dessous) ;
   un second clic fait revenir l'image. **Échap** arrête la lecture : écran noir.
5. Clic droit sur un cue → **Réglages…** pour régler sa rotation, son entrée, sa sortie, ses
   fondus au noir, son volume et son égaliseur.

Au lancement, CueStar propose d'**ouvrir le dernier projet**, de créer un **nouveau projet** ou
d'**ouvrir un projet…** (Entrée = premier choix). Si la dernière séance n'avait pas été
enregistrée, **Reprendre les modifications non enregistrées** la retrouve telle que vous l'avez
laissée. **Enregistrer** écrit le projet dans un fichier `.cuestar` ; à la fermeture, CueStar
propose d'enregistrer le projet s'il a été modifié.

Formats lus : vidéos (MP4, MOV, MKV, AVI, WebM, MXF, MPEG, TS, WMV…), images (JPEG, PNG, BMP,
GIF, TIFF, WebP) et sons (MP3, WAV, FLAC, AAC/M4A, OGG). Le décodage passe par libmpv.

## L'écran

### Barre du haut

| Élément | Rôle |
|---|---|
| Nom du projet | Menu : Nouveau, Ouvrir, Enregistrer sous, Renommer |
| **Enregistrer** | Enregistre le projet (**Ctrl+S**) |
| **Cuelist**, **Diaporama**, **Présentation** | Change de module ; celui qui ne s'affiche plus continue de jouer |
| **? Aide** | Ouvre cette aide (**F1**) |
| **Préférences** | Fenêtre en onglets : écran et moteur de sortie, audio, mires de test, mapping 4 coins |
| **Monitoring** | Fenêtre flottante qui montre l'image envoyée sur la sortie ; **Mapping actif** la montre déformée comme sur l'écran (CURRENT reste toujours droit) |
| **Télécommandes** | OSC, MIDI, consoles Yamaha et Midas, correspondances, raccourcis |
| **🔒 SHOW** | Mode Show : l'édition est verrouillée pendant le spectacle, voir [Mode Show](#mode-show) |
| **NOIR** | Noir par-dessus l'image, la lecture continue dessous ; recliquer fait revenir l'image (le bouton clignote tant que le noir est posé). **Échap** arrête la lecture |

### Barre du bas

- **Sortie** : voyant vert quand l'image passe par libmpv, orange quand libmpv manque (la
  sortie affiche alors une mire), rouge quand la sortie est arrêtée (**Relancer la sortie**).
- Version de mpv et décodeur en cours (GPU ou CPU).
- **Images perdues / retardées** : images que la sortie n'a pas pu afficher à temps, cumulées
  sur tous les médias depuis la dernière remise à zéro. Le détail s'affiche au survol. Pour
  repartir de zéro : le bouton **↺**, un clic droit sur le compteur → **Remettre à zéro**,
  l'adresse OSC `output/drops/reset` ou une télécommande.
- **Média** : images par seconde du fichier affiché (le réglage « FPS de sortie » ne les change
  pas). **Sortie** : fréquence de l'écran de sortie ; « demandé 25 » quand l'écran est sur une
  autre valeur que celle choisie (un multiple comme 50 Hz, ou un changement refusé : survol).
- Charge du processeur et du GPU.

Ce que montre la barre du bas dépend des niveaux cochés dans l'onglet **Log** des Préférences :
sans Info ni Debug (réglage d'origine), l'état de la sortie, les messages et les alertes
(images perdues dès qu'il y en a). **Info** ajoute images perdues / retardées, images par
seconde et charge CPU / GPU ; **Debug** ajoute le décodage, la version de mpv et le délai
GO → image. Le journal note toujours (niveau Debug) chaque perte ou retard d'image, avec le
média et l'endroit où il en était.

## La Cuelist

Une conduite de cues : chacun est un média (vidéo, image, son), ou du **noir**. Le cue **en
attente** part au GO. Elle remplace l'ancien Lecteur : un projet qui avait une playlist dans le
Lecteur la retrouve à la suite de la conduite, en cues enchaînés, avec sa transition.

- **Ajouter des médias** : des fichiers, un dossier, **Un cue Noir** (coupe l'image avec la
  transition du cue) ou **Un cue Texte** (voir [Le cue Texte](#le-cue-texte)). On peut aussi
  glisser des fichiers et des dossiers sur la liste.
- **GO** (ou **Espace**) lance le cue en attente et met le suivant en attente. Si le cue en
  cours est en pause, le GO le reprend.
- **GO BACK** (sous le GO, ou **Retour arrière**) annule un GO parti trop tôt : ce que la Cuelist
  passe s'arrête avec un court fondu au noir (0,5 s) et le cue lancé par le dernier GO revient en
  attente. Le GO suivant le relance comme si de rien n'était. Un seul GO BACK par GO ; il ne coupe
  pas un diaporama ou une présentation lancés depuis leur onglet. Permis en mode Show.
- **⏮ / ⏭** (ou **Flèche Haut / Bas**) changent le cue en attente sans le lancer.
- **Pause** (ou **P**) suspend et reprend le cue qui joue. **■ Arrêter** arrête la Cuelist et
  coupe l'image si c'est elle qui passe (un diaporama ou une présentation lancés depuis leur onglet
  continuent).
- Clic sur un cue : le met en attente. Double-clic : le lance. Glisser un cue change l'ordre.

### Le média en cours

Le cadre du haut montre le cue à l'antenne : son nom, sa **durée**, le temps écoulé, une barre
de lecture (cliquez ou glissez pour aller ailleurs dans le média) et le temps restant. Il passe
en ambre en pause, et indique **FIN DU MÉDIA** quand un cue arrêté au bout garde sa dernière
image : le GO lance alors le cue en attente.

### Enchaîner, boucler

- La flèche orange au début d'une ligne : à la fin de ce cue, le suivant **part tout seul**. La
  barre grise : à la fin, on attend le GO, avec la dernière image à l'écran ou le noir selon le
  réglage **À la fin** du cue (**Garder la dernière image** ou **Passer au noir**).
- L'icône de boucle au bout d'une ligne fait tourner le cue **en boucle**. Si on la décoche
  pendant qu'il joue, le passage en cours va jusqu'au bout, puis le cue enchaîne sur le suivant
  ou s'arrête sur sa dernière image, selon sa flèche.
- **Boucler la conduite** : après le dernier cue, le premier repart (ou attend le GO).
- **Transition du cue en attente** : choisie dans le menu (voir [Transitions](#transitions)),
  avec sa durée en secondes. Chaque cue garde la sienne ; **À tous** la donne à toute la
  conduite.

### Cues incomplets

Un cue qui ne pourra pas partir comme prévu est **signalé en rouge dans la conduite**, avec un
triangle d'alerte devant son nom : son **média est introuvable** (fichier déplacé, supprimé ou
disque débranché ; pour un cue Texte, son image de fond), ou l'**écran de sortie** ou la
**sortie son** choisis dans les Préférences sont absents. Le survol de la ligne dit ce qui
manque. Les médias du Diaporama sont signalés de la même façon, en liste comme en vignettes. La présence des fichiers est vérifiée toutes les 2 secondes : un disque rebranché ou
un fichier remis en place efface le signalement tout seul.

### Transitions

Le même menu sert dans la Cuelist, le Diaporama et la Présentation. La durée se règle en
secondes ; selon le type, on choisit aussi le sens du mouvement ou la couleur.

| Transition | Effet |
|---|---|
| **Coupe** | Passage direct au média suivant |
| **Fondu enchaîné** | Le média suivant apparaît pendant que le précédent disparaît |
| **Fondu au noir** | Fondu au noir, puis fondu d'ouverture : le média suivant démarre au noir |
| **Fondu par une couleur** | L'image passe par une couleur (blanc par défaut), puis le suivant en sort |
| **Pousser** | Le média suivant pousse le précédent hors de l'écran (gauche, droite, haut, bas) |
| **Couvrir** | Le média suivant glisse par-dessus le précédent |
| **Découvrir** | Le média précédent glisse hors de l'écran et découvre le suivant |
| **Volet** | Un bord adouci balaie l'écran, dans le sens choisi |
| **Iris** | Un cercle s'ouvre depuis le centre |
| **Zoom** | Le média précédent avance en s'effaçant, le suivant arrive derrière |

Les transitions qui mélangent deux images (toutes sauf Coupe et Fondu au noir) demandent
l'affichage normal de la sortie ; avec l'affichage de secours (un seul lecteur), elles passent
par le noir. Le son suit en fondu enchaîné.

### Aperçu : CURRENT et NEXT

La colonne de droite montre en haut **CURRENT** (cadre rouge) : l'image qui part réellement sur
la sortie, avec le nom du média et son temps restant. Elle reste affichée dans la Cuelist, le
Diaporama et la Présentation. Dans la Présentation, **NEXT** montre la diapositive que
« suivante » affichera. Dans le Diaporama, **NEXT** (cadre vert) montre le média suivant,
avec entre les deux la barre du temps restant (voir [Le Diaporama](#le-diaporama)). Dans la
Cuelist, **NEXT** (cadre vert) montre en dessous le cue
qui partira au prochain GO, tourné comme sur la sortie. On s'y
promène sans toucher à la sortie : cliquez ou glissez sur la barre sous l'image, **▶** lit
l'aperçu (sans le son), **⏮ / ⏭** avancent ou reculent d'une image (les appuis rapides ne se
perdent pas). Le temps s'affiche à l'image près, en timecode (heures:minutes:secondes:image). Une fois la bonne
image trouvée, **[ Entrée ici** ou **Sortie ici ]** y cale le point d'entrée ou de sortie du
cue. Les repères d'entrée et de sortie sont dessinés sur la barre. **Aperçu** (en haut de la
conduite) ou sa croix le masquent, la languette « APERÇU » à droite le rouvre depuis n'importe
quel module ; son bord gauche se tire pour régler sa largeur. Le panneau **Texte** se place à
sa droite, au bord de la fenêtre.

Sous l'aperçu, **REMARQUES** : un commentaire libre pour le cue en attente (top, consigne,
réglage…), jamais à l'antenne. Il s'affiche aussi en gris après le nom du cue dans la conduite,
en entier au survol, et se modifie aussi dans les réglages du cue.

La **transition** réglée sous le GO et le cue en attente est celle d'**entrée** du cue en attente : elle joue quand
ce cue part. Après le GO, ces boutons règlent donc le cue suivant. Un cue qui a son propre
fondu d'entrée (dans ses réglages) part toujours du noir, quelle que soit la transition ; c'est
signalé à côté.

### Clic droit sur un cue

| Commande | Effet |
|---|---|
| **Lancer maintenant** | Lance le cue |
| **Réglages…** | Ouvre les réglages du cue (voir [Éditer un élément](#éditer-un-élément)) |
| **Informations sur le fichier…** | Détail du fichier, comme MediaInfo (voir [Informations sur le fichier](#informations-sur-le-fichier)) |
| **Renommer…** | Change le nom du cue (Entrée pour valider) |
| **Retirer de la conduite** | Enlève le cue (confirmation demandée pour le cue en cours de lecture) |

Un cue réglé (rotation, points, fondus, son) porte la marque **✎**.

## Éditer un élément

Clic droit sur un cue → **Réglages…**. En haut : son nom, ses **remarques**, son média, sa
**transition d'entrée** et ce qui se passe **à la fin** (attendre le GO, ou enchaîner sur le cue suivant). Le reste reprend la
fenêtre d'un jingle de JingleStar. Les réglages sont enregistrés avec le projet.

- **Rotation** : 0°, 90°, 180° ou 270°, dans le sens des aiguilles d'une montre, pour ce fichier
  seulement (une vidéo tournée en portrait, un écran posé de côté). L'aperçu tourne aussi.
- **Volume** du son de l'élément, en dB, et lecture **une fois** ou **en boucle**.
- **Fondus au noir** : durée du fondu d'entrée (depuis le noir) et du fondu de sortie (vers le
  noir), en secondes, image et son ensemble.
- **Frise** : les vignettes du média sur toute sa durée, chacune posée à l'instant qu'elle
  montre et dessinée une seule fois. Au zoom avant, comme dans un logiciel de montage, la frise
  se découpe en cases calées sur les images du film, chacune avec son image exacte (elles
  arrivent juste après qu'on a fini de zoomer ou de se déplacer) ; tout près, une case par image.
  Les poignées **entrée** et **sortie**
  se glissent pour couper le début et la fin ; les fondus se voient en voile sur la frise.
  Pendant le glissement, l'aperçu montre l'image exacte à cet endroit.
- **Aperçu** : la même navigation que l'aperçu du cue en attente, avec **[ Entrée ici** et
  **Sortie ici ]**, pour caler un point à l'image près. Au clavier (hors saisie de texte) :
  **← / →** image par image, **Maj + ← / →** une seconde, **K** lecture / pause, **I** pose
  l'entrée et **O** la sortie sur l'image affichée. Frise, aperçu et points sont dans le volet
  **Points d'entrée et de sortie**, fermé au départ ; les raccourcis marchent volet replié.
- **Points** : entrée, sortie et boucle en timecode HH:MM:SS:II (image calée sur la
  cadence du fichier) ; les fondus restent en secondes. On peut aussi taper MM:SS ou des secondes, puis Entrée.
- **Égaliseur** : coupe-bas (12 ou 24 dB/oct), grave, deux bandes en cloche, aigu, comme dans
  JingleStar ; le grave et l'aigu sont en shelf ou en cloche (ligne **Type**). La forme d'onde du son s'affiche derrière la courbe.
- Si le cue est à l'antenne, volume, égaliseur, fondus, boucle et rotation changent tout de
  suite, sans couper l'image.

### Images fixes

Pour une image, l'éditeur propose la **durée d'affichage** : **Jusqu'au média suivant** (l'image
reste jusqu'au prochain GO) ou **Pendant** un nombre de secondes, après quoi le cue est fini
(et enchaîne s'il est réglé ainsi).
Le fondu de sortie d'une image demande une durée d'affichage.

### Le cue Texte

**Ajouter des médias → Un cue Texte** ajoute un texte mis en forme (un titre, le nom d'un
intervenant…) et ouvre ses réglages. Dans la conduite, il porte la marque **Aa**.

- **Texte** : une ou plusieurs lignes (Entrée passe à la ligne). Le nom du cue suit la première
  ligne tant qu'on ne l'a pas changé.
- **Police** (celles installées sur l'ordinateur), **G** gras, **I** italique.
- **Taille** en % de la hauteur de l'écran : le même réglage donne le même rendu en 720p, 1080p
  ou 4K. Un texte trop long pour la place est réduit jusqu'à tenir.
- **Couleur**, **Contour** (épaisseur et couleur), **Ombre**.
- **Alignement** : gauche, centre ou droite, et en haut, au milieu ou en bas de l'écran ;
  **Marge** autour du texte et **Interligne**.
- **Fond** : une couleur (noir d'origine) et, si on veut, une **Image de fond…**, agrandie pour
  couvrir l'écran.
- **Aperçu** : le rendu, en petit, au fil des réglages.

CueStar dessine le texte en une image à la définition de l'écran de sortie : le cue part comme une
photo, avec sa transition, sa durée d'affichage, ses fondus et sa suite. Si le cue est à
l'antenne, le texte modifié y passe tout de suite, sans transition. Le texte est enregistré avec
le projet ; l'image de fond est un média comme les autres (**Relocaliser…** la retrouve).

## Informations sur le fichier

Clic droit sur un cue → **Informations sur le fichier…**. La fenêtre
détaille le conteneur, chaque piste vidéo, audio et de sous-titres : codec, profil, débit,
résolution, cadence, balayage, espace et plage de couleurs, canaux, échantillonnage, langue,
métadonnées.

- **Rechercher** filtre les lignes (par exemple « bit rate » ou « HDR »).
- **Tout afficher** passe à la vue complète de MediaInfo : tous les champs, sous toutes leurs
  formes.
- **Copier** met le rapport dans le presse-papiers, en texte, pour l'envoyer à un technicien.

Le rapport vient de la bibliothèque MediaInfo quand elle est installée (`MediaInfo.dll` dans le
dossier `mpv` de CueStar sous Windows). Sans elle, CueStar affiche ce que libmpv sait du fichier.
La lecture du fichier se fait dans un programme à part : un fichier abîmé ne fait pas planter
la régie.

## Le Diaporama

Lit un dossier de photos et de vidéos.

- **Dossier** : le dossier à lire ; **Relire** prend en compte les fichiers ajoutés ou retirés.
- **Inclure les sous-dossiers**, **Durée des photos** (ou **Passage manuel** : chaque photo
  reste jusqu'à « suivant »), **Ajustement** (image entière avec bandes
  noires, remplir l'écran en recadrant, automatique, ou **Personnalisé…** : taille, position
  et rognage communs à tous les médias) et **Vidéos avec le son** (lues en
  entier).
- **Transition** : passage d'une photo au média suivant, choisie dans le menu (voir
  [Transitions](#transitions)), jusqu'à la moitié de la durée des photos. Après une vidéo, le
  passage reste une coupe. Un projet d'avant (« Fondu entre photos ») garde son fondu enchaîné.
- **Liste / Vignettes** (au-dessus des médias) : la liste des fichiers, ou leurs vignettes.
  Double-clic sur un média pour y sauter (hors ordre aléatoire).
- **Espace** lance ou met en pause, **← / →** passent au média précédent / suivant.
- **Clic droit** sur un média → **Masquer la diapositive** : il reste dans la liste (barré,
  « masqué ») mais n'est pas lu ; **Réafficher la diapositive** le remet. Effet immédiat,
  même pendant la lecture. Le même menu donne le **Cadrage** du média (image entière, remplir,
  automatique, ou comme le diaporama) et **Taille, position, rognage…** : une fenêtre pour
  agrandir ou réduire l'image (25 à 400 %), la décaler et rogner ses bords (45 % au plus de
  chaque côté). Le réglage s'applique tout de suite si le média est à l'écran.
- **Aléatoire** remélange à chaque tour, **Tout boucler** reprend au début.
- **Aperçu** (colonne de droite) : **CURRENT** (rouge) ce qui est à l'écran, **NEXT** (vert) le
  média suivant (« Fin du diaporama » sur le dernier, sans boucle), et entre les deux une barre
  du temps avant le suivant. Vidéo : son temps restant. **Passage manuel** : pas de décompte,
  la barre est hachurée (« MANUEL : en attente de « suivant » »). En pause, la barre s'arrête.

Les changements s'appliquent tout de suite, sans relancer le diaporama.

## La Présentation

Diffuse un **PDF** sur la sortie, une page par diapositive : CueStar dessine lui-même chaque
page à la résolution de la sortie. Une présentation PowerPoint s'exporte en PDF (dans
PowerPoint : Fichier > Exporter > PDF) ; les fichiers PowerPoint ne sont plus lus directement.

- **Choisir…** ou glissez un PDF ; **Relire** reprend le fichier après une modification. Le
  PDF et la diapositive sélectionnée sont enregistrés avec le projet et reviennent à son
  ouverture.
- Les **vignettes** montrent toutes les diapositives : clic pour sélectionner, double-clic pour
  l'afficher sur la sortie. **Taille** (curseur, **+ / −**, ou **Ctrl + molette** sur la liste)
  les agrandit pour mieux les lire.
- **LANCER** affiche la diapositive sélectionnée, puis **SUIVANTE** (**Espace** ou **→**) et
  **←** passent d'une diapositive à l'autre ; **Aller à** saute à un numéro. La suivante est
  préparée d'avance.
- **Transition** : passage d'une page à la suivante, choisie dans le menu (voir
  [Transitions](#transitions)). Elle est enregistrée avec le projet.
- **Image noire à la fin** : après la dernière diapositive, **SUIVANTE** passe au noir (avec la
  transition) au lieu de rester sur la dernière page ; **←** y revient.
- **Ajustement** : image entière, remplir, auto, ou **Personnalisé…** (taille, position,
  rognage communs), comme dans le Diaporama. **Clic droit** sur une vignette : cadrage propre à
  la diapositive (ajustement, **Taille, position, rognage…**). Appliqué tout de suite à la
  diapositive à l'écran et enregistré avec le projet.
- **Échap** met au noir ; **LANCER** réaffiche la diapositive.
- **B** ou **point** : écran noir, puis retour à la diapositive. **F5** lance depuis la première
  diapositive, **Maj+F5** depuis la diapositive sélectionnée ; **Début** et **Fin** vont à la
  première et à la dernière.

**Télécommande de présentation** (type télécommande PowerPoint) : elle marche telle quelle, sans
réglage. **Page suivante / précédente**, le bouton écran noir et F5 sont reconnus dans tous les
onglets dès qu'une présentation est à l'écran, et aussi quand la fenêtre de sortie a le focus.

## Le panneau Texte

La conduite écrite, tout à droite de la fenêtre (après l'aperçu). Sa croix le ferme ; la languette « ◀ TEXTE » au bord droit le rouvre : gras, italique, souligné, barré, couleurs,
taille. **Importer…** reprend un texte existant. Chaque onglet (Cuelist, Diaporama,
Présentation) a son propre texte : le panneau montre celui de l'onglet affiché (son nom est à
côté de « TEXTE »). Les trois sont enregistrés avec le projet.

## Sortie vidéo et son

**Préférences** ouvre les réglages de la sortie, en onglets (Écran et moteur, Audio, Mires de
test, Mapping 4 coins) :

- **Écran de sortie** : automatique (premier écran secondaire) ou un écran précis. Le plein
  écran se règle avec le bouton **Plein écran** de la pastille Sortie, en haut à droite.
- **FPS de sortie** : l'écran de sortie passe sur cette fréquence à l'ouverture de la sortie
  (Windows, macOS, Linux X11), après **Appliquer** (la sortie se relance, et ce qui passait
  revient à l'écran). La liste ne montre que les fréquences que l'écran choisi propose (si on
  les connaît). Dans la Cuelist, une vidéo dont la cadence ne tombe pas
  juste sur l'écran affiche ses images par seconde en orange. Sous **Wayland** (KDE, GNOME…), le système ne le permet pas à
  une application : la fréquence se règle dans les paramètres d'affichage du système, ou en
  ouvrant une session X11. Les Préférences le disent à la place du choix.
- **Garder cette fréquence en fermant la sortie** (décoché d'origine) : l'écran reste sur le FPS
  de sortie quand la sortie se ferme, sans le noir de resynchronisation (2 à 4 s selon l'écran).
- **Avancé** (section repliable) : décodage, rendu, synchro de l'image et interpolation.
  **Par défaut** remet ces réglages aux valeurs conseillées.
- **Décodage** : automatique, GPU ou CPU. **Rendu de secours** et **Rendu léger** pour une
  petite machine.
- **Synchro de l'image** : **Mélange d'images** (conseillé, choisi d'office) fait comme
  Automatique, et quand la cadence de la vidéo ne tombe pas juste sur celle de l'écran (24 i/s
  sur 60 Hz), il fond les deux images voisines au lieu d'en répéter une : le mouvement reste
  régulier. Il n'agit pas quand les cadences correspondent, ni sur les mires de test (pour ne
  pas fausser la mesure). Les autres choix : **Automatique, sans mélange**, **Sur le son**,
  **Sur l'écran (vitesse ajustée)**. **Interpolation** force le mélange dans tous les cas.
- **Sortie audio** : carte son, HDMI de l'écran de sortie, interface Dante… et son volume.
- **Mires de test** : barres SMPTE, mire animée, synchro 24, 25, 30, 50 et 60 i/s (cadran
  gradué d'une marque par image, aiguille qui fait un tour par seconde, flash rouge et bip de
  1 kHz à −12 dBFS sur la première image de chaque seconde, timecode et compteur d'images),
  stéréo (une voix annonce « son à gauche », « son à droite », « son à gauche et à droite », puis
  une musique joue de ce côté ; à l'écran, la moitié concernée s'allume en vert et son enceinte
  émet des ondes), grille, blanc, gris.
- **Mapping 4 coins** : déplacez les coins de l'image pour la caler sur une surface ; flèches
  = 1 pixel, Maj + flèches = 10 pixels sur la poignée choisie. Tant que l'onglet est ouvert, la
  sortie montre les poignées numérotées, le contour de l'image et, en option, une grille qui suit
  la déformation ; tout disparaît en quittant l'onglet. **Points intermédiaires** ajoute un point
  au milieu de chaque bord et au centre (grille 3 × 3) pour courber l'image, comme le mesh warp
  de Resolume ou MadMapper ; un coin déplacé emmène ses points. **Bord adouci** fond le contour
  sur quelques pixels (3 par défaut) : plus de crénelage sur les bords en biais. L'image ne
  peut jamais se retourner ni se croiser : un déplacement qui la replierait est refusé.
  Les positions en pixels, à droite du quadrillage, se tapent puis s'appliquent avec
  **Appliquer** (ou Entrée) ; **Réinitialiser…** demande confirmation.

Les changements qui demandent de relancer la sortie l'annoncent : l'écran passe au noir un
instant.

### Sortie NDI

L'onglet **NDI** des Préférences envoie aussi l'image de la sortie sur le réseau local, en
**NDI** : un mélangeur vidéo, OBS, vMix, un moniteur ou un autre ordinateur la reçoivent comme
une source, sans câble vidéo. Tout se règle à chaud, sans relancer la sortie.

- **Envoyer l'image de la sortie en NDI** : la source apparaît sur le réseau sous le nom
  « MACHINE (CueStar) ».
- **Nom de la source** : à changer s'il y a plusieurs CueStar sur le réseau.
- **Taille de l'image** : **Celle de la sortie** (la définition de l'écran de sortie) ou
  **Personnalisée**, en pixels (largeur × hauteur, ou une taille courante dans la liste).
  L'image de la sortie y est mise à l'échelle sans être déformée : si les proportions
  diffèrent, des bandes noires complètent l'image.
- **Cadence** : **Celle de la sortie** (une image NDI par image affichée, 60 par seconde au
  plus) ou une cadence choisie (23,976 à 60 i/s). Avec une cadence choisie, CueStar envoie
  exactement ce nombre d'images par seconde, avec la dernière image de la sortie (répétée si
  l'écran va moins vite) : prenez celle du mélangeur ou de l'enregistrement (25 ou 50 i/s en
  Europe).
- **Mapping 4 coins** : coché, l'image NDI est déformée comme sur l'écran de sortie (si un
  autre projecteur la reçoit) ; décoché, elle part droite, comme CURRENT. Les repères du
  réglage n'y sont jamais.
- **État** : nom vu par les récepteurs, taille et cadence envoyées, nombre de récepteurs.

L'image NDI part sans le son. Elle n'est copiée que lorsqu'un récepteur est connecté. La sortie
NDI ne marche pas avec l'affichage de secours.

Il faut installer **NDI Tools** (gratuit) depuis **ndi.video** (lien dans l'onglet NDI), puis
relancer CueStar : la bibliothèque NDI n'est pas livrée avec CueStar. Sans elle, CueStar marche
comme avant et l'onglet l'indique.

NDI® is a registered trademark of Vizrt NDI AB.

## Mode Show

Pendant le spectacle, le **mode Show** verrouille tout ce qui pourrait abîmer la conduite par un
clic malheureux. Le bouton **🔒 SHOW** de la barre du haut y entre d'un clic ; il passe alors au
rouge et un **cadre rouge** entoure la fenêtre. Pour en sortir, recliquez : la question
« Quitter le mode Show ? » demande un clic sur **Quitter le mode Show** (Entrée ne suffit pas,
Échap ou **Rester en Show** annule). La sortie et la lecture continuent dans les deux sens.

**Ce qui reste actif** : GO, pause, arrêt, cue suivant ou précédent, mise en attente,
**Lancer maintenant**, Boucler la conduite, lecture du Diaporama (précédent, suivant, Aléatoire,
Tout boucler), navigation de la Présentation (Aller à, suivante, précédente, télécommande),
**NOIR**, Échap, Monitoring, passage de la sortie **en** plein écran, le panneau **Texte** et le
**texte des cues Texte** (Réglages… du cue Texte), Enregistrer (Ctrl+S), Aide, et tout le
pilotage OSC, MIDI, consoles et Companion.

**Ce qui est verrouillé** : ajout et retrait de cues, glisser-déposer de fichiers et
réordonnancement, renommage, réglages des cues médias et Noir, transition du cue en attente,
dossier et réglages du Diaporama, masquage et cadrage des médias, fichier et réglages de la
Présentation, cadrage des diapositives, nom du projet, Nouveau, Ouvrir, Enregistrer sous,
**Préférences**, **Télécommandes**, et la sortie de la sortie du plein écran (bouton et touche F).

En quittant CueStar en mode Show, la question « Quitter CueStar ? » le rappelle, et Entrée ne
quitte pas : il faut cliquer sur **Quitter**.

**Reprendre le show après un arrêt inattendu** (Préférences → Système, décochée par défaut) : si
CueStar s'arrête brutalement en mode Show (plantage, coupure de courant), le lancement suivant
saute l'écran d'accueil, rouvre la dernière session en mode Show, rouvre la sortie et remet la
Cuelist sur son cue en attente. **Rien ne se relance tout seul** : l'écran reste noir jusqu'au
prochain GO ; un bandeau le signale. Une fermeture normale, même en mode Show, n'entraîne pas de
reprise.

## Projets et sauvegarde

- **Au lancement** : Ouvrir le dernier projet, Nouveau projet ou Ouvrir un projet… La session
  (listes, réglages, texte) est aussi gardée en continu : si elle a des modifications non
  enregistrées, **Reprendre les modifications non enregistrées** la retrouve.
- **À la fermeture** : si le projet a été modifié, CueStar demande « Enregistrer les
  modifications ? » (Enregistrer, Ne pas enregistrer, Annuler).
- **Ctrl+S** enregistre le projet, **Ctrl+Maj+S** l'enregistre ailleurs, **Ctrl+O** en ouvre
  un, **Ctrl+N** repart d'un projet vierge (après confirmation).
- Si des médias ont été déplacés, un bandeau le signale : **Relocaliser…** les cherche par leur
  nom dans un dossier.
- Les préférences de la machine (écran de sortie, décodage, son, télécommandes) ne voyagent pas
  avec le projet.

## Pilotage OSC

CueStar se pilote à distance en OSC (QLab, TouchOSC, Chataigne, Companion, un script…), avec les
mêmes réglages que JingleStar.

### Activer

Le pilotage OSC est **activé d'office**, à l'écoute du réseau, avec OSCQuery et l'annonce
mDNS : Companion (ou une autre régie) trouve CueStar et lit son état sans réglage. Dans
**Télécommandes**, onglet **OSC**, on peut le couper ou changer les options, puis cliquer sur
**Appliquer** :

| Réglage | Par défaut | Rôle |
|---|---|---|
| Accès | Réseau | **Local** : seulement depuis ce PC ; **Réseau** : depuis les autres machines |
| Port (UDP) | 9000 | Port sur lequel CueStar reçoit les commandes |
| Préfixe | `/cuestar` | Début de toutes les adresses |
| OSCQuery | activé, port 9001 | Serveur HTTP qui décrit les adresses et l'état courant |
| Découverte | activée | Annonce en mDNS / Bonjour pour être trouvé automatiquement |
| Nom annoncé | CueStar | Nom visible sur le réseau |

Une fois appliqué, la fenêtre affiche l'adresse IP et les ports en écoute, ou l'erreur si un
port est déjà pris, puis le dernier message reçu.

### Adresses

Les numéros commencent à 1. Les adresses sont données avec le préfixe par défaut ; les adresses
du Diaporama d'origine (`/diaporama/…`) sont aussi acceptées, comme celles de l'ancien Lecteur
(`/cuestar/lecteur/…`), servies par la Cuelist.

| Adresse | Argument | Effet |
|---|---|---|
| `/cuestar/show` | — ou int (0, 1) | Mode Show : sans valeur il bascule, 1 l'active, 0 le quitte (sans confirmation) ; l'état est dans le retour d'état (`show`) |
| `/cuestar/noir` | — ou int (0, 1) | Noir par-dessus l'image : sans valeur il bascule, 1 le pose, 0 fait revenir l'image |
| `/cuestar/output/drops/reset` | — | Remet à zéro le compteur d'images perdues et retardées |
| `/cuestar/ndi/on` | — ou bool | Sortie NDI : sans valeur elle bascule, 1 l'allume, 0 la coupe (comme la case des Préférences ; refusé, avec un message au journal, si la bibliothèque NDI est introuvable) |
| `/cuestar/cuelist/goto` | int | Lance tout de suite le cue n° |
| `/cuestar/cuelist/loop` | bool | Boucler la conduite |
| `/cuestar/cuelist/transition` | `cut`, `fade`, `black`, `dip`, `push`, `cover`, `uncover`, `wipe`, `iris` ou `zoom`, puis float (s) | Transition du cue en attente et durée |
| `/cuestar/cuelist/go` | — | Lance le cue en attente (ou reprend) |
| `/cuestar/cuelist/goback` | — | GO BACK : arrête en fondu ce que le dernier GO a lancé et remet ce cue en attente |
| `/cuestar/cuelist/play`, `pause`, `toggle`, `stop` | — | Transport de la Cuelist |
| `/cuestar/cuelist/next`, `prev` | — | Cue en attente suivant / précédent |
| `/cuestar/cuelist/standby` | int | Met le cue n° en attente |
| `/cuestar/cuelist/text` | int, puis string | Remplace le texte du cue Texte n° (à l'écran tout de suite s'il est à l'antenne) ; ignoré, avec un message au journal, si ce n'est pas un cue Texte |
| `/cuestar/diaporama/play`, `pause`, `toggle`, `stop` | — | Transport du Diaporama |
| `/cuestar/diaporama/next`, `prev` | — | Média suivant / précédent |
| `/cuestar/diaporama/goto` | int | Média n° |
| `/cuestar/diaporama/hide` | int, puis bool facultatif | Masque (1) ou réaffiche (0) le média n° de la liste, médias masqués compris, comme le clic droit ; sans 2e valeur : bascule |
| `/cuestar/diaporama/settings/shuffle`, `loop`, `recursive`, `video_sound`, `manual` | bool | Réglages du Diaporama (`manual` : passage manuel) |
| `/cuestar/diaporama/settings/photo_duration` | float (1 à 60 s) | Durée des photos |
| `/cuestar/diaporama/settings/fit` | `contain`, `cover` ou `auto` | Ajustement |
| `/cuestar/diaporama/settings/transition` | mêmes noms que `cuelist/transition`, puis float (s) | Transition entre photos et durée |
| `/cuestar/diaporama/settings/folder` | string | Dossier à lire |
| `/cuestar/presentation/start`, `start_here` | — | Lance la Présentation depuis la première page, ou depuis la page sélectionnée |
| `/cuestar/presentation/next`, `prev`, `first`, `last` | — | Page suivante, précédente, première, dernière |
| `/cuestar/presentation/goto` | int | Page n° |
| `/cuestar/presentation/black` | — | Écran noir, ou retour à la page |
| `/cuestar/presentation/stop` | — | Arrête la Présentation (noir) |

- Les déclencheurs partent sans argument ou avec une valeur non nulle : un bouton qui envoie 1 à
  l'appui puis 0 au relâché ne déclenche qu'une fois.
- Les booléens acceptent `T`/`F`, un entier ou un float (≥ 0,5 = vrai), ou `true`/`false`/`on`/`off`.
- Les paquets groupés (bundles) sont acceptés.

### Retour d'état

`/cuestar/subscribe` (argument : port de réponse, facultatif) abonne l'expéditeur pendant 5 s :
à renouveler toutes les 2 à 3 s. CueStar lui renvoie `media`, `paused`, `time`, `remaining`,
`lecteur/playing`, `cuelist/standby`, `cuelist/standby_name`, `cuelist/paused` (la Cuelist est en
pause), `diaporama/index`, `diaporama/paused` (le Diaporama est en pause), `diaporama/next_name`
(nom du média NEXT, vide s'il n'y en a pas), `diaporama/next_in` (secondes avant le média suivant,
-1 en passage manuel ou arrêté), `presentation/index` (page à l'écran), `presentation/next_page`
(page que « suivante » affichera, 0 : noir de fin ou fin), `ndi/on` (sortie NDI demandée),
`ndi/receivers` (récepteurs NDI connectés) et `owner` (module qui tient la sortie : `cuelist`, `diaporama`, `presentation`).
`paused` reste la pause de la sortie, quel que soit le module.

### OSCQuery

- `http://<ip>:9001/` renvoie l'arborescence des adresses en JSON (types, accès, plages et
  valeurs courantes).
- `http://<ip>:9001/?HOST_INFO` renvoie les informations du serveur.
- `http://<ip>:9001/<chemin>?VALUE` renvoie la valeur d'un nœud.

En lecture seule, on y trouve aussi le média à l'écran, la position, le temps restant, le nombre
d'éléments et de cues, l'élément en cours, le nom et les remarques du cue en attente
(`cuelist/standby_comment`) et le dernier cue lancé (`cuelist/running`).

### Exemple

```
oscsend localhost 9000 /cuestar/cuelist/goto i 3
oscsend localhost 9000 /cuestar/cuelist/go
oscsend localhost 9000 /cuestar/cuelist/transition sf black 1.5
curl http://localhost:9001/cuestar/cuelist/standby_name?VALUE
```

## Pilotage MIDI et consoles

**Télécommandes** relie des contrôleurs MIDI, une console Yamaha ou une Midas M32 / Behringer
X32 aux actions de CueStar, comme dans JingleStar :

1. Branchez la source dans l'onglet **MIDI**, **Yamaha** ou **Midas M32 / X32**.
2. Dans **Correspondances**, ajoutez une ligne, choisissez l'action, cliquez sur **Apprendre** puis
   touchez la note, le contrôleur ou la touche de la console.

Actions disponibles : GO, GO BACK, cue suivant, précédent, pause, arrêt, lancer le cue n° (selon la
valeur reçue) et boucler la conduite pour la Cuelist ; lancer, pause, arrêt, suivant, précédent
pour le Diaporama ; **Noir** ; remise à zéro du compteur d'images perdues. Les correspondances
de l'ancien Lecteur déjà enregistrées agissent sur la Cuelist.

## Raccourcis clavier et souris

La liste des touches est aussi dans **Télécommandes → Raccourcis**. Les touches seules
n'agissent pas pendant la saisie d'un texte.

| Action | Raccourci |
|---|---|
| Noir : couper la sortie | **Échap** |
| Fenêtre de sortie (quand elle a le clavier) : quitter le plein écran | **Échap** ou **F** deux fois en moins de 1,5 s |
| Ouvrir ou fermer l'aide | **F1** |
| GO de la Cuelist ; lancer / pause du Diaporama | **Espace** |
| GO BACK de la Cuelist (annuler le dernier GO) | **Retour arrière** |
| Pause / reprise de la Cuelist | **P** |
| Cue précédent / suivant en attente | **Flèche Haut / Bas** |
| Média précédent / suivant du Diaporama | **Flèche Gauche / Droite** |
| Enregistrer / Enregistrer sous | **Ctrl+S** / **Ctrl+Maj+S** |
| Ouvrir un projet | **Ctrl+O** |
| Nouveau projet | **Ctrl+N** |
| Texte : gras / italique / souligné | **Ctrl+B** / **Ctrl+I** / **Ctrl+U** |
| Réglages d'un cue, informations sur le fichier | Clic droit sur le cue |
| Lancer un cue | Double-clic |
| Se déplacer dans l'aperçu | Clic ou glisser sur la barre sous l'image |
| Réglages d'un cue : image précédente / suivante | **Flèche Gauche / Droite** |
| Réglages d'un cue : une seconde avant / après | **Maj + Flèche Gauche / Droite** |
| Réglages d'un cue : lecture / pause de l'aperçu | **K** |
| Réglages d'un cue : entrée / sortie sur l'image affichée | **I** / **O** |
| Présentation : taille des vignettes | **Ctrl + molette** |
| Rechercher dans l'aide | Ctrl+F dans la fenêtre d'aide |

## En cas de problème

- **La sortie affiche une mire au lieu des médias** : libmpv est introuvable. Posez
  `libmpv-2.dll` à côté de CueStar ou dans son dossier `mpv`, puis relancez.
- **Sortie arrêtée** (voyant rouge) : **Relancer la sortie** dans la barre du bas.
- **Images perdues ou retardées qui montent** : essayez le décodage **GPU**, le **Rendu léger**
  ou **Adapter la fréquence de l'écran à la vidéo** dans **Préférences** ; **Informations sur
  le fichier** montre si le média est très lourd (débit, résolution, 10 bits).
- **Pas de son** : choisissez la carte dans **Préférences → Audio**.
- **Médias introuvables** : **Relocaliser…** dans le bandeau.
- **Un comportement étrange ou un plantage** : le journal `cuestar.log`, dans le dossier de
  configuration, garde les erreurs et la trace des plantages.
- **L'OSC ne répond pas** : vérifiez que le pilotage est activé et appliqué, l'accès (Local ou
  Réseau), le port, le préfixe des adresses, et que le pare-feu laisse passer le port UDP.
