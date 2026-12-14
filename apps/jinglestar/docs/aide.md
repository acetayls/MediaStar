# Aide de JingleStar

JingleStar lance des jingles et des playlists sur une ou plusieurs sorties audio. L'écran est
découpé en **modules** (1 à 4) : chacun est soit une grille de 12 jingles, soit une playlist,
avec son propre volume, son égaliseur et sa paire de sorties.

## Prise en main

1. Au premier lancement, un seul module en mode **Jingles** est affiché.
2. Cliquez sur un bouton vide : une fenêtre propose de choisir un fichier son. Vous pouvez aussi
   **glisser-déposer** un ou plusieurs fichiers sur un bouton (plusieurs fichiers remplissent les
   boutons suivants).
3. Cliquez sur un bouton rempli pour lancer le son, cliquez à nouveau pour l'arrêter.
4. **Échap** ou le bouton rouge **TOUT ARRÊTER** coupe tous les sons.
5. Vérifiez la sortie audio dans la barre du bas. Pour en changer : **Préférences → Audio**.
6. À droite de la barre du bas, **● Tout est chargé** (vert) indique que tous les sons des jingles
   et des cues sont décodés en mémoire et partiront instantanément. Pendant le chargement, le voyant
   est orange et compte les sons prêts ; **⚠** (rouge) signale un fichier introuvable ou illisible
   (son nom s'affiche au survol). À côté, la mémoire occupée par les sons décodés (environ 23 Mo
   par minute de son).

Au lancement, JingleStar propose d'**ouvrir le dernier projet**, de créer un **nouveau projet**
ou d'**ouvrir un projet…** (Entrée = premier choix). Si la dernière séance n'avait pas été
enregistrée, **Reprendre les modifications non enregistrées** la retrouve telle que vous l'avez
laissée. À la fermeture, JingleStar propose d'enregistrer le projet s'il a été modifié.

Formats lus : WAV, AIFF, MP3, FLAC, OGG/Vorbis, AAC/M4A.

## L'écran

### Barre du haut

- **Nom du projet** : en grand à gauche (● = modifications non enregistrées ; le chemin du fichier au survol). **Double-clic** pour le renommer : Entrée valide, Échap annule. Le nom est enregistré dans le projet, le fichier garde le sien ; un nom vide affiche le nom du fichier.
- **▾** à côté du nom : **Nouveau**, **Ouvrir…**, **Enregistrer sous…** et **Renommer le projet**.
- **+ Module** (à droite, + orange) : ajoute un module à la fin (4 au maximum). Le compteur indique le nombre de modules.
- Les modules sont côte à côte sur une rangée. **Glissez la séparation** entre deux modules pour régler leur largeur ; un **double-clic** sur une séparation remet toutes les largeurs à égalité. Les largeurs sont enregistrées avec le projet.
- **Nouveau** (menu ▾) : projet vierge avec un module **Jingles** et un module **Playlist**. Un second clic sur **Remplacer le projet ?** confirme (**Annuler** sinon) ; les préférences (audio, télécommandes, langue) sont gardées. Enregistrez d'abord le projet en cours si vous voulez le retrouver.
- **Ouvrir…** / **Enregistrer sous…** (menu ▾) : ouvre ou enregistre un projet (fichier `.jinglestar`).
- **Télécommandes** : une fenêtre à onglets, un par protocole (**OSC**, **MIDI**, **Yamaha**, **Midas M32 / X32**), plus **Assignations** (mode apprendre) et **Raccourcis** (la liste des touches). Voir [Pilotage MIDI](#pilotage-midi), [Pilotage depuis une console Yamaha](#pilotage-depuis-une-console-yamaha) et [Pilotage depuis une Midas M32 / Behringer X32](#pilotage-depuis-une-midas-m32--behringer-x32).
- **⚙ Préférences** : audio, langue et anti-veille.
- **? Aide** (touche **F1**) : ce manuel. Le champ **🔍 Rechercher** en haut (ou **Ctrl+F**) n'affiche que les passages qui contiennent les mots tapés, sans tenir compte des accents ni des majuscules ; **✕** revient au sommaire.
- **🔒 SHOW** : mode Show, l'édition est verrouillée pendant le spectacle. Voir [Mode Show](#mode-show).
- **■ TOUT ARRÊTER** : arrête tous les sons de tous les modules (touche **Échap**).

### Barre du bas

Elle affiche la sortie audio en service (pilote, périphérique, nombre de canaux, fréquence
d'échantillonnage) avec un voyant vert, ou un voyant rouge s'il n'y a aucune sortie. Les erreurs
et les messages (projet enregistré, fichier illisible…) s'y affichent aussi.

À droite : l'état des sons (« Tout est chargé », sons illisibles), un ⚠ orange pour les sons à
vérifier (fichier abîmé ou tronqué, son très long : survolez-le pour la liste) et la mémoire
occupée, en rouge au-delà du seuil d'alerte des Préférences. Quand des sons sont introuvables,
**Rechercher…** les cherche par nom de fichier dans un dossier et ses sous-dossiers.

**Sortie audio perdue** (carte son débranchée, pilote arrêté) : un bandeau rouge l'annonce en haut
de la fenêtre et JingleStar se reconnecte tout seul au même périphérique dès qu'il revient (essai
toutes les 2 s, ou tout de suite avec **Reconnecter**). Les sons en cours au moment de la coupure
sont arrêtés. Si l'interface choisie est absente au lancement, un bandeau orange indique la sortie
de secours utilisée ; JingleStar repasse sur l'interface dès qu'elle est branchée et que rien ne joue.

## Les modules

Chaque module a, de haut en bas :

- son **numéro** et son **nom** ;
- le choix de **sortie** (paire stéréo 1-2, 3-4…) ;
- le bouton **EQ** (égaliseur du module) ;
- le bouton **✏** (mode édition) ;
- à côté du nom, le type du module en petites capitales : **JINGLES**, **PLAYLIST**, **CUELIST** ou **TEXTE** ;
- à droite, le **fader** de volume (-∞ à +10 dB) avec des repères à +3, 0 et -6 dB et sa valeur en dB en dessous, le **vumètre** stéréo et le bouton **■** qui arrête le module.

Le cadre du module devient vert quand un son y joue.

- **Volume** : glissez le fader. Un **double-clic** sur le fader le remet à 0 dB ; un **clic sur la valeur en dB** permet de la taper au clavier (Entrée valide, Échap annule). Un nombre tapé sans signe est négatif : `6` donne -6 dB ; tapez `+3` pour monter au-dessus de 0 dB. Les touches **+** et **−** montent et baissent le volume de 1 dB quand la souris est sur le fader (ou après un clic dessus).
- **Changer de type** : passez en mode édition (✏), choisissez **Jingles**, **Playlist**, **Cuelist** ou **Texte** dans le menu **Type**, puis cliquez sur **Valider** (**Annuler** sinon). Le type ne peut pas changer par erreur pendant le spectacle. Si le module joue, un avertissement rouge prévient que le son sera coupé. Les jingles, la playlist, la conduite et le texte sont conservés : on les retrouve en revenant au type d'avant.
- **Renommer** : **double-clic sur le nom** du module, tapez le nouveau nom puis Entrée (Échap annule). En mode édition (✏), le nom est aussi modifiable directement.
- **Module Texte** : un grand champ libre pour écrire sa conduite, sauvegardé avec le projet. Échap y arrête quand même les jingles ; la barre d'espace y tape un espace (pas de GO).
  - **Mise en forme** : sélectionnez du texte puis cliquez sur **G**, **I**, **S**, **B** (barré) ou une pastille de couleur (rouge, bleu, vert, rose), ou utilisez Ctrl+B / Ctrl+I / Ctrl+U. Les boutons des styles du texte sélectionné (ou sous le curseur) s'allument. Un second clic retire le style. Sans sélection, le style s'applique au mot sous le curseur. On ne voit que le texte mis en forme : les balises enregistrées dans le projet (`{b}`, `{i}`, `{u}`, `{s}`, `{rouge}`, `{bleu}`, `{vert}`, `{rose}`, refermées par `{/b}`, `{/rouge}`…) restent invisibles. Le curseur les traverse : aux limites d'un style, une flèche peut demander un appui de plus.
  - **Zoom** : les boutons **−** et **+** de la barre d'outils réduisent ou agrandissent le texte (de 60 % à 300 %). Le zoom est enregistré avec le projet.
  - **Importer…** ajoute un fichier texte (.txt, .md) à la fin de la conduite.
- **Supprimer** : en mode édition, cliquez sur **🗑** puis confirmez avec **Supprimer ?**. Les modules suivants remontent d'un rang. Le dernier module restant ne peut pas être supprimé.

### Mode édition (✏)

Le crayon bascule le module entre le mode **lecture** et le mode **édition** :

- en lecture, un clic sur un jingle le lance ou l'arrête ;
- en édition, un clic sur un jingle ouvre son éditeur (et propose un fichier si le bouton est vide), le nom du module devient modifiable, et le bouton **🗑** apparaît ; en mode Playlist, les réglages de transition et d'équilibrage du niveau sont aussi affichés.

En fermant l'éditeur d'un jingle (**✓ Terminé** ou la croix), le module repasse en mode lecture.

## Les jingles

Un module en mode **Jingles** offre 12 boutons (3 colonnes, 4 rangées). Chaque bouton montre son
numéro, le nom du son, sa couleur et sa durée. Pendant la lecture, une barre de progression
indique le temps écoulé et le temps restant ; un jingle en boucle affiche **BOUCLE** à la place du
temps restant. Au repos, le bouton est de sa couleur, assombrie ; le jingle qui joue prend sa couleur vive, avec un texte foncé, et un cadre vert épais. Pendant un fondu de sortie (arrêt en fondu ou fondu de fin), une **diagonale orange** descend sur le bouton, la barre devient orange et **FONDU** remplace le temps restant. Le volume du jingle est affiché en haut à droite (en orange s'il n'est pas à
0 dB). Des repères complètent le bouton : en haut à gauche, après le numéro, un badge orange **⟲** pour un jingle en boucle, **EXCL** pour un jingle exclusif et **EQ** si son égaliseur est actif ; **…** pendant le chargement du son et
**⚠** si le fichier est introuvable ou illisible.

- **Clic** : lance le son depuis son point de début ; un second clic l'arrête avec son fondu de sortie (limité à 1 s pour un jingle joué une fois, complet pour un jingle en boucle ; une boucle arrêtée pendant son intro, avant d'avoir atteint la boucle, coupe tout de suite).
- Plusieurs jingles d'un même module peuvent jouer en même temps, sauf un jingle **exclusif** : à son lancement, il arrête les autres jingles du module (voir [Éditer un jingle](#éditer-un-jingle)).
- **Clic droit** : menu **Choisir un fichier…**, **Éditer…** (ouvre l'éditeur sans passer en mode édition) et **Vider**.
- **Glisser-déposer** un fichier sur un bouton remplace son son ; plusieurs fichiers remplissent les boutons suivants du module.
- **Changer un jingle de place** : en mode édition (✏), glissez-le sur un autre bouton, du même module ou d'un autre. Sur un bouton vide, il s'y déplace ; sur un jingle, les deux échangent leur place. Le son, ses réglages et son raccourci clavier suivent le jingle ; les assignations OSC, MIDI et console restent attachées au bouton.

### Éditer un jingle

Ouvrez l'éditeur par le mode édition (✏ puis clic sur le bouton) ou par **clic droit → Éditer…**.

- **Nom** : le texte affiché sur le bouton (par défaut, le nom du fichier).
- **Fichier** : **Changer…** pour choisir un autre son.
- **Volume** : de -40 à +10 dB, par pas de 0,5 dB.
- **Lecture** : **Une fois** ou **En boucle**.
- **Fondus** : durée du fondu d'**entrée** et de **sortie**, de 0 à 30 s.
  - Joué **une fois** : le son monte au départ et descend avant sa fin. Arrêté avant la fin, il s'éteint avec son fondu de sortie, limité à 1 s.
  - **En boucle** : le fondu d'entrée ne joue qu'au premier départ, pas à chaque tour. Le fondu de sortie ne sert qu'à l'arrêt, et en entier : c'est ainsi qu'on fait disparaître lentement un fond sonore. Arrêté pendant l'intro (avant le début de la boucle), il coupe tout de suite.
  - **Échap**, **TOUT ARRÊTER** et le **■** du module coupent toujours en 1 s au plus.
- **Exclusif** : à son lancement, le jingle arrête les autres jingles du module, chacun avec son fondu de sortie. Pour des groupes séparés, utilisez plusieurs modules.
- **Couleur** : 8 couleurs au choix.
- **Écouter / Stop** : le gros bouton vert en haut de l'éditeur, pour tester le son.
- **Vider l'emplacement** : retire le son du bouton.
- **✓ Terminé** : ferme l'éditeur.

Les changements s'appliquent immédiatement, même pendant la lecture. Si la fenêtre est plus haute que l'écran, une barre de défilement apparaît à droite.

### Forme d'onde, début, fin et boucle

L'éditeur affiche la forme d'onde du son avec des poignées à faire glisser, façon QLab :

- poignée **verte** (en bas) : **début** de la lecture ;
- poignée **rouge** (en bas) : **fin** de la lecture ;
- traits **orange** (en haut), en mode boucle : **début** et **fin de la boucle**.

Les **fondus** d'entrée et de sortie se règlent avec les **carrés blancs** dans la bande au-dessus
de la forme d'onde : glissez-les vers l'intérieur pour allonger le fondu. La durée s'affiche à côté
et la forme d'onde est dessinée **atténuée** sur toute la durée du fondu, comme on l'entendra, avec en
transparence le son d'origine (en boucle, le fondu de sortie ne sert qu'à l'arrêt et se règle
dans le champ).

**Zoom** : la molette (ou Ctrl + molette, ou le pincement du pavé tactile) zoome autour du
pointeur ; le défilement horizontal ou un glisser hors des poignées déplace la vue ; un double-clic
ou **Tout afficher** revient au son entier. Zoomé, une **barre de défilement** sous la forme d'onde
montre la partie visible : glissez-la pour vous promener dans le son, ou cliquez à côté pour y aller.

Pendant la lecture (bouton du jingle ou **Écouter**), un **clic dans la forme d'onde**, hors des
poignées, fait repartir la lecture à cet endroit, avec un micro-fondu sans clic.

Les parties exclues sont assombries et les fondus sont dessinés en rampe. Le début et la fin se
saisissent dans la moitié basse de la forme d'onde, les points de boucle dans la moitié haute : on
peut ainsi les séparer même s'ils sont superposés.

Sous la forme d'onde, les champs **Début**, **Boucle → …** et **Fin** permettent de saisir les
points au centième de seconde. **Réinitialiser les points** revient au son entier.

En boucle, le bouton **⟲ −4 s avant la fin de la boucle**, au-dessus de la forme d'onde, lance la
lecture 4 s avant la fin de la boucle (même à l'arrêt) : on entend tout de suite le raccord, pour
régler les points sans attendre que tout le son défile.

En boucle, le son joue du début jusqu'à la fin de la boucle, repart au début de la boucle, et ainsi
de suite jusqu'à ce qu'on l'arrête.

### Égaliseur du jingle

En bas de l'éditeur, la section **Égaliseur** (dépliable) règle un égaliseur propre à ce jingle.
Elle s'affiche en orange avec la mention « actif » quand il modifie le son. Voir
[L'égaliseur](#légaliseur).

## La playlist

Un module en mode **Playlist** lit une liste de fichiers audio : un dossier entier, trié par nom,
ou des fichiers choisis un par un.

- **Ajouter** (+ orange) :
  - **Des fichiers…** ou **Un dossier…** : ajoute les sons à la fin de la liste en cours ;
  - **Ouvrir un dossier (remplace la liste)…** : la liste devient le contenu du dossier.
  Vous pouvez aussi glisser des fichiers ou un dossier sur la playlist.
- **⟳** : relit le dossier (après y avoir ajouté ou retiré des fichiers).
- **🗑 Vider** : retire tous les morceaux, après confirmation (**Vider ?** pour confirmer, **Annuler** sinon). Les fichiers ne sont pas effacés.
- Le cadre du haut affiche le morceau en cours, une barre de progression, le temps écoulé et le temps restant.

### Transport

- **⏮** / **⏭** : morceau précédent / suivant (la lecture continue si elle était en cours).
- **▶ GO** : lance la lecture au morceau sélectionné, ou au premier. En pause, reprend la lecture. Après un **■**, relance le morceau arrêté depuis le début ; quand la liste est finie, repart du premier morceau. Le son est préparé à l'avance : le départ est immédiat.
- **⏸** : pause. Le morceau s'éteint en 10 ms et reprend exactement au même endroit, sans clic, avec ⏸ ou GO. Le bouton reste allumé en ambre et « EN PAUSE » s'affiche tant que la pause dure.
- **■** : arrête la playlist.
- **Barre de lecture** : un clic ou un glisser déplace la lecture dans le morceau en cours (appliqué au relâché, avec un micro-fondu pour éviter les clics).
- **Clic** sur un morceau : le sélectionne (à l'arrêt). **Double-clic** : le lance immédiatement.
- **Changer l'ordre** : glissez un morceau à sa nouvelle place dans la liste (un trait indique où il
  arrive). Le morceau en cours continue ; le suivant est celui du nouvel ordre. Une liste tirée
  d'un dossier devient une liste libre : **⟳** ne la relit plus.
- **Gain d'un morceau** : la valeur en dB à droite de chaque morceau se règle à la main par un
  **clic** (Entrée valide, Échap annule). Un gain manuel s'affiche en bleu et remplace
  l'équilibrage automatique ; le morceau en cours le prend tout de suite. Clic droit sur le morceau →
  **Revenir au gain automatique**.

### Options

Les morceaux s'enchaînent toujours automatiquement. Un voyant ambre indique les options actives.

- **Aléatoire** : ordre de lecture au hasard, sans répéter un morceau avant d'avoir joué toute la liste.
- **Tout boucler** : reprend au début à la fin de la liste.

### Transition

La ligne **Transition** propose :

- **Fin de fichier** : le morceau suivant démarre exactement à la fin du précédent, sans blanc ;
- **Fondu enchaîné** : le suivant démarre en fondu pendant que le précédent s'efface, sur une durée réglable de 0,5 à 20 s (3 s par défaut).

### Équilibrage du niveau

Pour que tous les morceaux sonnent au même niveau, cochez **Équilibrer le niveau** sous la
transition. La cible et le mode de mesure se règlent en mode édition (✏). Chaque morceau est mesuré en arrière-plan, puis lu avec le gain qui l'amène à la cible.
Les fichiers ne sont jamais modifiés.

- **Mode de mesure** : **Sonie (LUFS)** (sonie intégrée ITU-R BS.1770 / EBU R128, le plus proche de l'oreille), **Crête**, **Crête vraie** (dBTP) ou **RMS**.
- **Cible** : le niveau visé. Par défaut -16 LUFS ; repères : -23 LUFS pour la radio et la télévision (EBU R128), -14 à -16 LUFS pour le streaming et la sonorisation.
- **Max** (activé par défaut, -1 dBTP) : si le gain ferait dépasser ce plafond de crête vraie à un morceau, son gain est réduit pour ne jamais saturer.

Le gain appliqué s'affiche à droite de chaque morceau et à côté du morceau en cours : en gris
normalement, en **orange** s'il a été réduit par le plafond, **…** pendant la mesure, **—** pour un
morceau muet ou trop court (gain inchangé), **⚠** si la mesure a échoué. Au survol, une infobulle
donne les mesures détaillées (sonie, crête, crête vraie, RMS). Pendant les mesures, un indicateur
affiche leur avancement. Les mesures sont gardées en mémoire et refaites seulement si le fichier
change.

Hors mode édition, une ligne **Équilibrage** rappelle le réglage en cours.

## La Cuelist (conduite)

Le mode **Cuelist** suit une conduite de spectacle, à la façon de QLab : une liste ordonnée de sons
(les **cues**) que l'on lance un par un.

- **Ajouter des sons** : bouton **Ajouter des sons…** (+ orange), ou glissez des fichiers ou des dossiers sur la
  conduite. Un morceau de playlist peut aussi y être glissé, à l'endroit voulu.
- **EN COURS** : le cadre vert, en haut, suit le dernier cue lancé qui joue encore : son nom,
  le temps écoulé, une barre de progression et le temps restant. Un **clic dans la barre** fait sauter la lecture à cet endroit.
  Quand rien ne joue, le cadre reste là, grisé : le bouton GO ne change jamais de place et reste
  sous la souris d'un cue à l'autre.
- **SUIVANT** : le cadre ambre affiche le cue que le prochain GO va lancer (le cue « en attente »), sa **note** s'il en a une (« top comédien »…), et le cue qui suit. Il s'intitule **ENCHAÎNÉ** quand ce cue partira tout seul à la fin du précédent.
  Dans la liste, il est surligné et marqué ▶.
- **GO** (ou la **barre d'espace**) : lance le cue en attente et met le suivant en attente.
  Les cues lancés continuent de jouer ensemble jusqu'à leur fin. Le délai anti double-GO des
  préférences protège aussi ce bouton. Après le dernier cue, le cadre affiche **Fin de la
  conduite** et GO s'éteint.
- **GO BACK** (à droite du GO, ou **Retour arrière** pour la première Cuelist) : annule un GO parti
  trop tôt. Ce que le dernier GO a lancé (et ce qui a enchaîné depuis) s'arrête avec un fondu
  court (0,5 s), et ce cue revient en attente ; le GO suivant le relance comme si de rien n'était.
  Les cues lancés avant ce GO continuent. Un seul GO BACK par GO ; permis en mode Show. Un jingle
  qui avait déjà la touche Retour arrière comme raccourci la garde.
- **Pause** (ou la touche **P**) : met en pause les cues qui sonnent, sans perdre leur place ; le cadre affiche
  **EN PAUSE**. **P** ou **GO** reprend (GO reprend puis lance le cue en attente). Un enchaînement attend la reprise.
- **Précédent** / **Suivant** (ou les **flèches Haut / Bas**) : déplacent le cue en attente sans rien lancer. Un **clic** sur un
  cue le met en attente ; un **double-clic** fait GO sur ce cue (il part, et le suivant passe en attente).
- **Arrêter** : arrête tous les cues de la conduite ; le cue en attente ne change pas. Pendant
  qu'un cue joue, sa ligne se remplit en vert, affiche le temps restant et un bouton **■** qui
  n'arrête que lui.
- **Enchaîner ou arrêter** : la petite pastille à côté du numéro d'un cue. **Flèche noire sur fond orange** :
  à la fin du cue, le suivant part tout seul et le cue en attente avance. **Trait gris dans une case** : à la fin, on
  attend le prochain GO. Un clic bascule de l'un à l'autre. Un cue arrêté à la main (■, Arrêter,
  Échap) n'enchaîne pas.
- **Réglages d'un cue** : **clic droit → Réglages…**, ou double-clic sur le cue en mode édition (✏). La fenêtre
  est celle d'un jingle : volume, fondus d'entrée et de sortie, points de début et de fin sur la
  forme d'onde (clic dans la forme d'onde pendant la lecture pour s'y déplacer), égaliseur, et le
  choix **À la fin : Arrêter / Enchaîner**. **Au lancement : Arrête les autres cues du module**
  coupe les cues qui jouent encore (avec leur fondu de sortie) quand celui-ci part, pour un
  enchaînement franc. **Note** : un texte de conduite, affiché sous le cue en attente (deux
  lignes réservées dès qu'un cue de la conduite en a une, le texte entier au survol). Sur la
  ligne, des badges signalent un égaliseur actif (**EQ**), l'arrêt des autres cues (**EXCL**) et
  une note (**NOTE**).
- **Volume** : un **clic** sur la valeur en dB d’un cue permet de la taper (Entrée valide ; sans signe, la valeur est négative).
- **Ordre** : glissez un cue vers le haut ou le bas (en mode édition, attrapez-le par son numéro) ; un trait bleu
  montre où il sera posé, et la liste défile toute seule près des bords. Le
  cue en attente reste le même son.
- **Clic droit** sur un cue : **Lancer maintenant** (sans changer le cue en attente), **Réglages…**, **Mettre en
  attente**, **Retirer de la conduite**.
- En **mode édition** (✏), les noms des cues se modifient directement et **🗑** vide la conduite.

La barre d'espace pilote la première Cuelist de l'écran (sauf pendant la saisie d'un texte).
Les télécommandes ont les actions **Cuelist : GO**, **Cuelist : GO BACK**, **Cuelist : cue suivant** et **Cuelist :
cue précédent**, et l'OSC les adresses `go`, `goback` et `cue/…` (voir [Pilotage OSC](#pilotage-osc)).

## L'égaliseur

Chaque jingle et chaque module ont leur égaliseur. Celui du module s'applique à tout ce que le
module joue (jingles et playlist), après celui du jingle.

- **Égaliseur du module** : bouton **EQ** dans l'en-tête du module, en mode édition ou non (aussi en mode Show) ; il est orange quand l'égaliseur est actif.
- **Égaliseur du jingle** : section **Égaliseur** de l'éditeur du jingle.

Il comporte cinq bandes :

| Bande | Réglages |
|---|---|
| Coupe-bas | fréquence, pente 12 ou 24 dB/oct |
| Shelf grave | fréquence, gain, Q, forme shelf ou cloche |
| Param. 1 | fréquence, gain, Q |
| Param. 2 | fréquence, gain, Q |
| Shelf aigu | fréquence, gain, Q, forme shelf ou cloche |

Le gain va de -18 à +18 dB, la fréquence de 20 Hz à 20 kHz, le Q de 0,1 à 18.

Les bandes grave et aigu sont des plateaux (**shelf**) : elles montent ou baissent tout ce qui
est sous (grave) ou au-dessus (aigu) de leur fréquence. La ligne **Type** les fait passer en
**Cloche**, comme les bandes paramétriques : seule la zone autour de la fréquence change, le Q
réglant sa largeur. Le symbole du bouton de la bande passe alors du plateau à la cloche.

Sur la courbe, le coupe-bas actif fait plonger la réponse vers le bas du graphe sous sa
fréquence.

### À la souris, sur la courbe

- **Glisser un point** : déplace la fréquence (horizontalement) et le gain (verticalement), avec un léger cran à 0 dB.
- **Molette** sur un point : élargit ou resserre la bande (Q).
- **Double-clic** sur un point : active ou désactive la bande.

### Avec les champs

Sous la courbe, chaque bande a un bouton qui dessine sa forme (coupe-bas, plateau ou cloche ; 1 et 2
pour les bandes paramétriques ; le survol donne son nom) : un clic l'active ou la désactive. Viennent
ensuite les champs **Fréq.**, **Gain**
et **Q / pente** à glisser ou à saisir (plus **Type** pour le grave et l'aigu). Un clic (ou double-clic) sur une valeur permet de la taper au clavier : Entrée valide, Échap annule. Modifier une
valeur active la bande.

- **Égaliseur actif** : interrupteur général. Décoché, le son passe sans traitement mais les réglages sont gardés (la courbe reste visible, estompée).
- **Réinitialiser** : revient à un égaliseur neutre.

## Les plugins VST3

Chaque module peut passer par **4 plugins VST3** (réverb, compresseur, limiteur…), traités dans
l'ordre, avant l'égaliseur et le volume du module.

- **Ouvrir** : bouton **FX** dans l'en-tête du module, à côté du bouton **EQ**, en mode édition
  ou non. Orange quand le module a des plugins, rouge s'ils sont arrêtés après des plantages.
- **Ajouter… / Changer…** : menu de choix du plugin : **Récents**, **Par type** (réverbe,
  dynamique, égaliseur…), **Par éditeur**, ou **Rechercher…** (recherche par nom). La fenêtre du
  plugin s'ouvre aussitôt, au premier plan. Au premier choix, JingleStar cherche les
  plugins installés dans les dossiers VST3 du système (Windows : `C:\Program Files\Common Files\VST3` ;
  macOS : `/Library/Audio/Plug-Ins/VST3` et `~/Library/Audio/Plug-Ins/VST3` ; Linux : `~/.vst3`,
  `/usr/lib/vst3`). Le bouton ↻ relance la recherche après l'installation d'un plugin.
- **Éditer** : ouvre la fenêtre du plugin, ou la ramène au premier plan. Ses réglages sont enregistrés avec le projet.
- **BYPASS** : le son passe sans ce plugin, avec un court fondu ; le plugin reste chargé.
- **▲ ▼** : ordre de traitement ; **corbeille** : retire le plugin.

**Sécurité en spectacle.** Les plugins de chaque module tournent dans un **processus à part**.
Si un plugin plante ou se bloque, JingleStar ne s'arrête pas et le module continue de jouer,
**sans effets**, en quelques millisecondes ; les plugins sont relancés tout seuls avec leurs
réglages. Après 3 plantages en une minute, ils restent arrêtés : la fenêtre **FX** l'indique en
rouge, avec un bouton **Relancer**.

**Retard.** Le passage par les plugins retarde le son du module d'environ 10 ms (plus la latence
propre de certains plugins, affichée dans la fenêtre). Les modules sans plugin ne sont pas retardés.

**Mode Show** : les plugins ne peuvent être ni ajoutés, ni changés, ni retirés ; BYPASS et les
fenêtres des plugins restent accessibles.

Un plugin absent sur un autre ordinateur est signalé par ⚠ : le son passe sans lui, et ses
réglages sont gardés pour le jour où il sera installé.

**Plugins d'un jingle ou d'un cue.** Chaque jingle et chaque cue a aussi **2 slots** de plugins,
dans son éditeur, sous l'**Égaliseur**. Ils traitent ce son seul, après son égaliseur et avant
les plugins du module ; les queues de réverb et d'écho continuent après la fin du son. Une
étiquette **FX** le signale sur la case du jingle et dans la liste des cues. Ces plugins
tournent dans le processus du module, avec le même retard d'environ 10 ms.

**Barre du bas.** « Audio 12 % · pic 30 % » : temps de calcul de JingleStar rapporté à la durée
du son, et son pic sur 5 s (orange dès 70 %, rouge à 100 % : au-delà, le son craque ; augmentez
alors la taille de buffer dans les Préférences). « FX 3 · CPU 8 % » : plugins actifs (chargés et
non contournés) et charge de leurs processus. Au survol, le détail par module avec le retard ajouté.

VST est une marque déposée de Steinberg Media Technologies GmbH.

## Le routage des sorties

Chaque module sort sur une **paire stéréo** : 1-2, 3-4, 5-6… Le choix se fait dans le menu
**Sortie** de l'en-tête du module.

- Avec une carte son stéréo, seule la paire 1-2 existe : tous les modules y sont mixés.
- Avec une carte multicanal, donnez une paire différente à chaque module pour un multipiste (par exemple, jingles sur 1-2 et musique d'ambiance sur 3-4).
- Si la paire choisie n'existe pas sur le périphérique en service (carte débranchée, autre carte choisie), le menu affiche **⚠ Sortie x-y → 1-2** en orange : le module sort alors sur 1-2, et retrouvera sa paire quand elle sera de nouveau disponible.

### Sons incomplets

Un jingle, un cue de la Cuelist ou un morceau de playlist qui ne pourra pas sonner est
**signalé en rouge** (triangle d'alerte sur le bouton du jingle, ligne rouge dans les listes) :
son **fichier est introuvable** (déplacé, supprimé, disque débranché) ou illisible. Un problème de
**sortie son** (aucune carte son ouverte, carte choisie absente, ou paire de sorties du module
au-delà des voies de la carte) est signalé séparément et ne colore pas les médias en rouge.
Le survol d'un média rouge dit ce qui manque. Les fichiers sont vérifiés toutes les 5 secondes :
un disque rebranché efface le signalement tout seul.

## Les préférences

**⚙ Préférences** ouvre la fenêtre des réglages. Les réglages **Audio** prennent effet
avec **Appliquer**, qui ferme aussi la fenêtre ; la langue et l'anti-veille s'appliquent tout de suite.

### Audio

- **Pilote** : WASAPI (Windows), CoreAudio (macOS), ALSA (Linux), ou ASIO si JingleStar a été compilé avec cette option. « Par défaut » prend le pilote du système.
- **Périphérique** : la sortie à utiliser, avec son nombre de canaux. ★ marque la sortie par défaut du système.
- **Taille de buffer** : Automatique, ou de 64 à 2048 échantillons. Plus petit = moins de latence, mais plus de risque de craquements.
- **Rafraîchir la liste** : relit les pilotes et périphériques (après avoir branché une carte).

Appliquer un changement audio rouvre le périphérique, ce qui interrompt les sons en cours. Si
rien n'a changé dans l'audio, la lecture n'est pas interrompue.

### Système

- **Langue** : Français ou English. L'interface et cette aide changent immédiatement.
- **Retombée des vumètres** : **Rapide** (30 dB/s, par défaut), **Normale** (20 dB/s) ou
  **Lente** (12 dB/s, comme les crête-mètres numériques, calme). Vaut aussi pour les niveaux
  envoyés par OSC.
- **Alerte mémoire au-delà de** : seuil (en Mo) au-delà duquel la mémoire des sons s'affiche en rouge dans la barre du bas (0 = jamais). Jingles et cues sont gardés entiers en mémoire ; les longs morceaux vont mieux dans une playlist.
- **Empêcher la mise en veille pendant la lecture** : tant qu'un son joue (ou est en pause), l'ordinateur et l'écran ne se mettent pas en veille. Sous Windows, JingleStar le demande au système (visible avec `powercfg /requests`) ; sous macOS, par une assertion d'alimentation (visible avec `pmset -g assertions`). Un portable qu'on referme se met quand même en veille.

En bas de la fenêtre, la **version de build** (version, commit et date de compilation) permet de
vérifier quelle mise à jour est installée ; un clic la copie.

## Mode Show

Pendant le spectacle, le **mode Show** verrouille tout ce qui pourrait abîmer la conduite par un
clic malheureux. Le bouton **🔒 SHOW** de la barre du haut y entre d'un clic ; il passe alors au
rouge et un **cadre rouge** entoure la fenêtre. Pour en sortir, recliquez : la question
« Quitter le mode Show ? » demande un clic sur **Quitter le mode Show** (Entrée ne suffit pas,
Échap ou **Rester en Show** annule). La lecture continue dans les deux sens.

**Ce qui reste actif** : jingles, GO, pause, cue suivant ou précédent, lecture et arrêt des
playlists (avec Aléatoire et Tout boucler), **TOUT ARRÊTER**, Échap, faders des modules,
raccourcis clavier des jingles, modules **Texte** (toujours modifiables), Enregistrer (Ctrl+S),
Aide, et tout le pilotage OSC, MIDI, consoles et Companion.

**Ce qui est verrouillé** : mode édition (✏, remplacé par un cadenas), + Module, renommages,
choix d'un son, volume d'un jingle, menus du clic droit (sauf **Lire**, **Lancer maintenant** et
**Mettre en attente**), glisser-déposer de fichiers et réordonnancement, ajout, retrait et vidage
de jingles, de morceaux et de cues, réglages des cues, transition et équilibrage des playlists,
sortie d'un module, largeur des modules, Nouveau, Ouvrir, Enregistrer sous, **Préférences** et
**Télécommandes**. Par OSC, le changement de type de module est refusé.

En quittant JingleStar en mode Show, la question « Quitter JingleStar ? » le rappelle, et Entrée
ne quitte pas : il faut cliquer sur **Quitter**.

**Reprendre le show après un arrêt inattendu** (Préférences → Système, décochée par défaut) : si
JingleStar s'arrête brutalement en mode Show (plantage, coupure de courant), le lancement suivant
saute l'écran d'accueil, rouvre la dernière session en mode Show et remet chaque Cuelist sur son
cue en attente. **Rien ne se relance tout seul** ; un bandeau le signale. Une fermeture normale,
même en mode Show, n'entraîne pas de reprise.

## Projets et sauvegarde

- **Au lancement** : Ouvrir le dernier projet, Nouveau projet ou Ouvrir un projet… La session est aussi **enregistrée automatiquement** : si elle a des modifications non enregistrées (fermeture sans enregistrer, arrêt brutal), **Reprendre les modifications non enregistrées** la retrouve (modules, jingles, playlists).
- **À la fermeture** : si le projet a été modifié, JingleStar demande « Enregistrer les modifications ? » (Enregistrer, Ne pas enregistrer, Annuler).
- **Enregistrer** (Ctrl+S) enregistre dans le projet ouvert ; un point (●) signale des modifications pas encore enregistrées. Sans projet ouvert, il demande où l'enregistrer.
- **Enregistrer sous…** crée un fichier `.jinglestar` (un projet), pour garder plusieurs configurations.
- **Ouvrir…** charge un projet : tous les sons sont arrêtés, puis le projet remplace la session en cours. La carte son, les préférences et les télécommandes restent celles de cet ordinateur (gardées à part, dans `machine.json`).

Un projet garde le **chemin** des fichiers son, pas les sons eux-mêmes. Si un son est introuvable :

- à l'ouverture d'un projet copié depuis un autre ordinateur, JingleStar cherche chaque son à la
  même place par rapport au fichier projet (gardez le projet dans le dossier du spectacle) ;
- **Rechercher…** dans la barre du bas cherche les sons manquants dans un dossier, par nom ;
- un disque rebranché est vu tout seul (nouvel essai toutes les 5 s), et un fichier remplacé sur
  le disque est relu ;
- sinon, rechoisissez le fichier (**Changer…** ou clic droit → **Choisir un fichier…**).

**Sécurité de la session** : chaque sauvegarde est écrite puis forcée sur le disque avant de
remplacer l'ancienne, gardée en `session.json.bak`. Au lancement, une copie datée part dans le
dossier `sauvegardes` (les 5 dernières). Une session illisible n'est jamais écrasée : elle est mise
de côté (`session-illisible-<date>.json`), la copie de secours est chargée et un bandeau le
signale. Ces fichiers et le journal `jinglestar.log` (erreurs, plantages) sont dans le dossier de
configuration : `%APPDATA%\acetayls\JingleStar\config` sous Windows.

## Pilotage OSC

JingleStar se pilote à distance en OSC (par exemple depuis QLab, TouchOSC, Chataigne, une surface
de contrôle ou un script).

### Activer

Dans **Télécommandes**, section **OSC** en haut de la fenêtre, cochez **Activer le pilotage OSC**, réglez les options puis cliquez sur
**Appliquer** :

| Réglage | Par défaut | Rôle |
|---|---|---|
| Port UDP (réception) | 8000 | Port sur lequel JingleStar reçoit les commandes |
| Préfixe des adresses | `/jinglestar` | Début de toutes les adresses (peut être vide) |
| OSCQuery | activé, port 8001 | Serveur HTTP qui décrit les commandes disponibles |
| Découverte réseau | activée | Annonce en mDNS / Bonjour pour être trouvé automatiquement |
| Nom annoncé | JingleStar | Nom visible sur le réseau |

Une fois appliqué, les préférences affichent l'adresse IP et les ports en écoute, ou l'erreur si
un port est déjà pris.

### Adresses

Les numéros de module (1 à 4), de jingle (1 à 12) et de morceau commencent à 1. Les adresses sont
données avec le préfixe par défaut.

| Adresse | Argument | Effet |
|---|---|---|
| `/jinglestar/stop_all` | — | Arrête tout |
| `/jinglestar/show` | — ou int (0, 1) | Mode Show : sans valeur il bascule, 1 l'active, 0 le quitte (sans confirmation) ; l'état est renvoyé aux abonnés (`/jinglestar/show`) |
| `/jinglestar/module/<m>/stop` | — | Arrête le module |
| `/jinglestar/module/<m>/volume` | float, dB (-60 à +10) | Volume du module |
| `/jinglestar/module/<m>/mode` | `jingle`, `playlist`, `text` ou `go` | Change le mode du module |
| `/jinglestar/module/<m>/jingle/<j>/play` | — | Lance le jingle depuis le début (le relance s'il joue) |
| `/jinglestar/module/<m>/jingle/<j>/stop` | — | Arrête le jingle |
| `/jinglestar/module/<m>/jingle/<j>/toggle` | — | Lance ou arrête, comme un clic |
| `/jinglestar/module/<m>/jingle/<j>/volume` | float, dB (-40 à +10) | Volume du jingle |
| `/jinglestar/module/<m>/playlist/play` | — ou int | Lecture (au morceau sélectionné, ou au morceau n°) |
| `/jinglestar/module/<m>/playlist/track` | int | Lance le morceau n° |
| `/jinglestar/module/<m>/playlist/stop` | — | Arrête la playlist |
| `/jinglestar/module/<m>/playlist/pause` | — | Pause / reprise |
| `/jinglestar/module/<m>/playlist/paused` | bool | Met en pause (1) ou reprend (0) |
| `/jinglestar/module/<m>/playlist/next` | — | Morceau suivant |
| `/jinglestar/module/<m>/playlist/previous` | — | Morceau précédent |
| `/jinglestar/module/<m>/playlist/shuffle` | bool | Aléatoire |
| `/jinglestar/module/<m>/playlist/loop` | bool | Boucle sur la liste |
| `/jinglestar/go` | — | GO de la première Cuelist |
| `/jinglestar/module/<m>/go` | — | GO : lance le cue en attente, passe au suivant |
| `/jinglestar/goback`, `/jinglestar/module/<m>/goback` | — | GO BACK : arrête en fondu ce que le dernier GO a lancé, remet ce cue en attente |
| `/jinglestar/module/<m>/cue/next` | — | Cue suivant en attente |
| `/jinglestar/module/<m>/cue/previous` | — | Cue précédent en attente |
| `/jinglestar/module/<m>/cue/standby` | int | Met le cue n° en attente |
| `/jinglestar/module/<m>/cue/pause` | — | Pause / reprise des cues qui sonnent |
| `/jinglestar/module/<m>/cue/paused` | bool | Met en pause (vrai) ou reprend (faux) |
| `/jinglestar/cue/next`, `/jinglestar/cue/previous`, `/jinglestar/cue/pause` | — | Comme `module/<m>/cue/…`, sur la première Cuelist |
| `/jinglestar/playlist/<action>` | comme ci-dessus | Comme `module/<m>/playlist/…`, sur la première playlist |

- Les déclencheurs (`play`, `stop`, `toggle`, `next`…) partent sans argument ou avec une valeur non nulle : un bouton qui envoie 1 à l'appui puis 0 au relâché ne déclenche qu'une fois.
- Les booléens acceptent `T`/`F`, un entier ou un float (≥ 0,5 = vrai), ou `true`/`false`/`on`/`off`.
- **Bitfocus Companion / Stream Deck** : un module prêt à l'emploi se trouve dans le dossier `companion/` du dépôt (voir son README). OSCQuery publie aussi, pour les touches, la couleur et le temps restant de chaque jingle, le titre et le temps restant du morceau, le nom et le temps restant du cue qui sonne, et l'avancement (`progress`, de 0 à 1) de chacun. `/jinglestar/subscribe` abonne l'expéditeur pendant 5 s aux niveaux des modules (`/jinglestar/module/<m>/meter`, dB gauche et droite, environ 20 fois par seconde) et à l'état de la première Cuelist et de la première playlist (`cue/name`, `cue/playing_name`, `cue/remaining`, `playlist/title`, `playlist/remaining`, temps en secondes, -1 quand rien ne joue) : à renouveler toutes les 2 à 3 s.
- Les commandes de jingle n'agissent que sur un module en mode Jingles, celles de playlist sur un module en mode Playlist. Les paquets groupés (bundles) sont acceptés.

### OSCQuery

- `http://<ip>:8001/` renvoie l'arborescence des commandes en JSON (types, accès, plages et valeurs courantes).
- `http://<ip>:8001/?HOST_INFO` renvoie les informations du serveur.
- `http://<ip>:8001/<chemin>?VALUE` renvoie la valeur d'un nœud.

L'arborescence suit l'état du projet : nombre de modules, mode de chacun, nom des jingles. En
lecture seule, on y trouve aussi `name`, `jingle/<j>/name`, `jingle/<j>/playing`,
`playlist/playing` et `playlist/tracks`. Le service est annoncé en `_oscjson._tcp` et `_osc._udp` :
Chataigne, TouchOSC, Vezér ou Ossia Score le trouvent seuls. Les notifications en direct
(WebSocket `LISTEN`) ne sont pas proposées : les clients relisent les valeurs en HTTP.

### Exemple

```
oscsend localhost 8000 /jinglestar/module/1/jingle/3/play
oscsend localhost 8000 /jinglestar/module/2/volume f -6
curl http://localhost:8001/jinglestar/module/2/volume?VALUE
```

## Pilotage MIDI

JingleStar se pilote avec un clavier, un contrôleur à pads ou à faders, ou la sortie MIDI d'une
console (par exemple une Yamaha QL avec une interface USB-MIDI). Les notes, les CC et les
program change déclenchent les mêmes actions que l'OSC.

### Brancher

Cliquez sur **Télécommandes** dans la barre du haut, cochez **Activer l'entrée MIDI** et
choisissez le port (ou « Premier port disponible »). Les réglages s'appliquent tout de suite.
Si le contrôleur est débranché, JingleStar le reconnecte seul quand il revient ; **⟳** relit la
liste des ports.

### Apprendre une assignation

1. Cliquez sur **＋ Ajouter et apprendre** : une ligne apparaît, en attente.
2. Appuyez sur la touche, le pad, ou bougez le fader du contrôleur : il est affecté à la ligne.
3. Choisissez l'action, le module et, pour un jingle, son numéro.

**Apprendre** sur une ligne existante la réaffecte. Le bouton **✏** à côté de la valeur apprise
permet de la corriger à la main : type (note, CC, program change, touche ou scène de console),
canal, numéro de note ou de contrôle, voie de console. On peut ainsi créer une assignation sans
avoir le contrôleur sous la main.

 Une nouvelle ligne reprend l'action de la
précédente au jingle suivant : pour un pad de 12 touches, enchaînez **＋ Ajouter et apprendre**
puis la touche suivante. **Dernier message reçu** montre ce qui arrive, pour vérifier un
branchement.

### Comment les messages agissent

| Message | Boutons (lancer, arrêter, suivant…) | Volumes | Aléatoire, boucle | Morceau n° |
|---|---|---|---|---|
| Note | à l'appui (le relâché est ignoré) | vélocité | bascule | — |
| CC | quand la valeur passe à 64 ou plus | 0 → minimum, 127 → maximum | 64 ou plus = activé | valeur |
| Program change | à chaque message | — | bascule | numéro du program |

Pour **Playlist : morceau n°** sur un program change, tous les program change du canal appris
choisissent le morceau : program 1 → morceau 1, program 2 → morceau 2…

Les actions de jingle sont ignorées si le module est en mode playlist, et inversement.

### Reprise en douceur des volumes

Un fader (console ou contrôleur MIDI) affecté à un volume ne prend la main qu'une fois arrivé au
volume actuel de JingleStar, à 1 dB près ou en le franchissant : pas de saut de volume si les
deux ne sont pas au même endroit. Tant que ce n'est pas le cas, la ligne de l'assignation
affiche **amener le fader à … dB**. Si le volume est ensuite changé à la souris ou en OSC, le
fader doit le rejoindre de nouveau.

## Pilotage depuis une console Yamaha

JingleStar écoute directement une console Yamaha sur le réseau (QL, CL, TF, DM7, Rivage), sans
matériel en plus : branchez l'ordinateur sur le même réseau que la console. JingleStar ne fait
qu'**écouter** les changements de la console ; il ne modifie jamais rien sur celle-ci (voir
[Console en exploitation](#console-en-exploitation)).

### Se connecter

Dans **Télécommandes**, section **Console Yamaha (réseau)**, saisissez l'**IP** de la console
(réglée sur la console dans SETUP → NETWORK), laissez le port **49280** et cliquez sur
**Connecter**. Si la console est éteinte ou débranchée, JingleStar retente seul toutes les
quelques secondes. La ligne **Reçu** montre le dernier message envoyé par la console et depuis
combien de temps.

### Console en exploitation

JingleStar n'écrit **aucun octet** vers une console Yamaha : il ouvre la connexion et ne fait que
lire. Aucune commande n'existe dans JingleStar pour ces consoles, ni modification (`set`, rappel
de scène…) ni même demande d'information.

Avant de brancher l'ordinateur sur le réseau d'une console en service, donnez-lui une adresse IP
libre de ce réseau (une adresse déjà prise par la console, une tablette ou un rack perturberait
leur liaison) et branchez-le sur le port réseau de contrôle, jamais sur les ports Dante.

### Ce qui peut déclencher une action

- **Touche ON d'un canal** : chaque appui bascule le ON et déclenche l'action. Un canal libre
  (entrée inutilisée, par exemple placée dans une banque de faders personnalisée) devient ainsi
  un bouton. Si votre console permet d'affecter une touche **USER DEFINED** au ON de ce canal,
  cette touche devient un bouton de JingleStar.
- **Fader** : règle un volume de module (donc aussi celui de la playlist d'un module en mode
  playlist) ou de jingle. Le niveau en dB affiché sur la console est repris tel quel : 0 dB sur
  la console = 0 dB dans JingleStar, la courbe du fader Yamaha est donc respectée ; -∞ donne le
  minimum. Pour un bouton (lancer, arrêter…), l'action part quand le fader quitte -∞.
- **Rappel de scène** : déclenche l'action de la scène apprise. Avec **Playlist : morceau n°**,
  toute scène rappelée lance le morceau du même numéro.

Pour les options de playlist (aléatoire, boucle), le ON d'un canal impose l'état :
ON allumé = option activée.

### Apprendre

Comme en MIDI : **＋ Ajouter et apprendre**, puis appuyez sur le ON, bougez le fader ou rappelez la
scène sur la console. Le déclencheur s'affiche, par exemple **QL · InCh/Fader/On 32** (touche ON
du canal 32) ou **Console · Scène 12**.

## Pilotage depuis une Midas M32 / Behringer X32

JingleStar écoute aussi les consoles Midas M32 et Behringer X32 sur le réseau (OSC, port UDP
**10023**), avec le même tableau d'assignations et le même mode apprendre.

### Se connecter

Dans **Télécommandes**, section **Console Midas M32 / Behringer X32**, saisissez l'**IP** de la
console (SETUP → Network sur la console), laissez le port **10023** et cliquez sur **Connecter**.
Le modèle s'affiche dès que la console répond, et la ligne **Reçu** montre son dernier message.

### Ce qui est envoyé à la console

Contrairement aux Yamaha, la M32 n'envoie ses changements qu'aux clients qui s'y abonnent, et
l'abonnement dure 10 secondes. Une écoute sans aucun envoi est donc impossible. JingleStar
envoie uniquement :

- `/xremote` toutes les 8 secondes : l'abonnement aux changements ;
- `/info` en même temps : le nom du modèle et la version.

Ces deux requêtes n'ont aucun argument et ne modifient rien sur la console. JingleStar ne
contient aucune autre commande pour la M32. Comme pour les Yamaha, donnez à l'ordinateur une
adresse IP libre sur le réseau de la console.

### Ce qui peut déclencher une action

- **Touche MUTE d'un canal, d'un bus ou d'un DCA** (paramètre `…/mix/on`) : chaque appui
  déclenche l'action, comme le ON des Yamaha. Les **groupes de mute** (`/config/mute/1` à 6)
  marchent de la même façon. Un canal libre devient ainsi un bouton.
- **Fader** : règle un volume. La position est convertie en dB selon la loi de la M32
  (0 dB sur la console = 0 dB dans JingleStar), avec la reprise en douceur.
- **Rappel de scène** : déclenche l'action de la scène apprise ; avec **Playlist : morceau n°**,
  la scène 1 lance le morceau 1, etc.

Le déclencheur appris s'affiche par exemple **M32 · ch/05/mix/on** (touche MUTE du canal 5).

## Raccourcis clavier et souris

La liste des touches est aussi dans **Télécommandes → Raccourcis**.

| Action | Raccourci |
|---|---|
| Tout arrêter | **Échap** (sauf pendant la saisie d'un texte) |
| Ouvrir ou fermer l'aide | **F1** |
| Enregistrer / Enregistrer sous | **Ctrl+S** / **Ctrl+Maj+S** |
| Ouvrir un projet | **Ctrl+O** |
| Fermer le projet (projet vierge, après confirmation) | **Ctrl+W** ou **Ctrl+N** |
| GO de la première Cuelist | **Espace** (sauf pendant la saisie d'un texte) |
| GO BACK de la première Cuelist (annuler le dernier GO) | **Retour arrière** (sauf pendant la saisie d'un texte) |
| Pause / reprise de la première Cuelist | **P** (sauf pendant la saisie d'un texte) |
| Cue précédent / suivant en attente, sans le lancer | **Flèche Haut / Bas** (sauf pendant la saisie d'un texte) |
| Changer l'ordre de la conduite | Glisser un cue (par son numéro en mode édition) |
| Changer l'ordre d'une playlist | Glisser un morceau dans la liste |
| Lancer / arrêter un jingle | Clic sur le bouton (mode lecture), ou son raccourci clavier |
| Donner un raccourci à un jingle | Éditeur du jingle → **Raccourci** → **Choisir…**, puis la touche (refusée si elle est déjà prise) |
| Menu d'un jingle | Clic droit sur le bouton |
| Remplir des boutons | Glisser-déposer un ou plusieurs fichiers |
| Ajouter à une playlist | Glisser-déposer des fichiers ou un dossier sur la playlist |
| Lancer un morceau de la playlist | Double-clic sur le morceau |
| Volume du module à 0 dB | Double-clic sur le fader |
| Monter / baisser le volume d'un module de 1 dB | **+** / **−** (pavé numérique ou clavier) avec la souris sur le fader, ou après un clic dessus (les flèches ne le bougent pas) |
| Taper une valeur en dB (fader, jingle, morceau) | Clic sur la valeur, puis Entrée (Échap annule) ; sans signe = négatif |
| Largeur des modules | Glisser la séparation ; double-clic pour égaliser |
| Rechercher dans l'aide | Ctrl+F dans la fenêtre d'aide |
| Renommer un module | Double-clic sur son nom |
| Zoomer sur la forme d'onde | Molette, glisser pour se déplacer, double-clic pour tout afficher |
| Se déplacer dans un morceau de playlist | Clic ou glisser sur la barre de lecture |
| Largeur (Q) d'une bande d'EQ | Molette sur le point de la courbe |
| Activer / désactiver une bande d'EQ | Double-clic sur le point de la courbe |
| Valeur précise dans un champ numérique | Clic sur le champ, saisie au clavier, puis Entrée (ou glisser pour ajuster) |

## En cas de problème

- **Aucune sortie audio** (voyant rouge) : ouvrez **Préférences → Audio**, choisissez un périphérique, cliquez sur **Rafraîchir la liste** si besoin, puis **Appliquer** (qui rouvre toujours une sortie en panne).
- **Sortie audio perdue** (bandeau rouge) : rebranchez l'interface, JingleStar se reconnecte seul ; **Reconnecter** force un essai.
- **Un comportement étrange ou un plantage** : le journal `jinglestar.log`, dans le dossier de configuration, garde les erreurs et la trace des plantages.
- **Craquements** : augmentez la **taille de buffer** (512 ou 1024 échantillons).
- **Un bouton affiche une erreur** : le fichier a été déplacé, renommé, ou son format n'est pas lu. Rechoisissez le fichier.
- **Un module ne sort pas où il faut** : vérifiez son menu **Sortie** ; un ⚠ orange signale une paire absente de la carte en service.
- **L'OSC ne répond pas** : vérifiez que le pilotage est activé et appliqué, que le port affiché correspond à celui de l'émetteur, le préfixe des adresses, et que le pare-feu laisse passer le port UDP.
