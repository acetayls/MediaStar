# Journal des modifications

## 0.0.6 (17 décembre 2026)

### Nouveautés

- **Boutons Assign de la M32 / X32** : un appui sur un bouton de la section Assign (`/-stat/userpar/NN/value`) déclenche l'assignation apprise, une fois par appui. Avant, l'apprentissage le captait mais l'appui n'était jamais reconnu. Essayé sur la M32 (15/12/2026).
- **Plugins VST3 sur les modules** : bouton **FX** dans l'en-tête du module, toujours visible
  à côté du bouton **EQ** (aussi hors mode édition),
  4 slots de plugins traités avant l'égaliseur et le volume du module. Choix du plugin dans un
  menu (Récents, Par type, Par éditeur, Rechercher…), sa fenêtre s'ouvre tout de suite au premier
  plan (**Éditer** la ramène devant), **BYPASS** sans clic, ordre modifiable ;
  les réglages sont enregistrés dans le projet. Windows, macOS et Linux.
  Les plugins de chaque module tournent dans un processus à part : si l'un d'eux plante ou se
  bloque, le module continue de jouer sans effets et les plugins sont relancés tout seuls avec
  leurs réglages (arrêt après 3 plantages en une minute, bouton **Relancer**). Retard ajouté :
  environ 10 ms, seulement sur les modules qui ont des plugins. En mode Show, la liste des
  plugins est verrouillée ; BYPASS et fenêtres des plugins restent accessibles.
- **Plugins VST3 sur les jingles et les cues** : 2 slots par jingle et par cue, dans leur
  éditeur, sous l'égaliseur. Traités après l'égaliseur du son, avant les plugins du module ;
  les queues de réverb et d'écho continuent après la fin du son. Étiquette **FX** sur la case
  du jingle et dans la liste des cues.
- **Charge audio et plugins dans la barre du bas** : charge audio de JingleStar avec son pic
  sur 5 s (orange dès 70 %, rouge à 100 % : au-delà, le son craque), nombre de plugins actifs
  et CPU des plugins. Au survol : le détail par module (plugins actifs, CPU et pic, retard).
- **Mode Show** : bouton **🔒 SHOW** dans la barre du haut. Un clic verrouille tout ce qui
  modifie le projet pendant le spectacle (mode édition, ajout et retrait de jingles, morceaux,
  cues et modules, glisser-déposer, menus du clic droit, renommages, Nouveau, Ouvrir,
  Préférences, Télécommandes) ; jingles, GO, pause, arrêts, faders, modules Texte et pilotage
  OSC, MIDI, consoles et Companion restent actifs. Un cadre rouge entoure la fenêtre. En sortir
  demande une confirmation (un clic, Entrée ne suffit pas), et en mode Show Entrée ne quitte plus
  JingleStar. Adresse OSC `/jinglestar/show` (1, 0, ou sans valeur pour basculer), avec l'état
  renvoyé aux abonnés et dans OSCQuery.
- **Reprendre le show après un arrêt inattendu** (Préférences → Système, décochée par défaut) :
  après un plantage ou une coupure en mode Show, JingleStar repart directement sur la dernière
  session, en mode Show, chaque Cuelist sur son cue en attente, sans rien relancer.
- **Sons incomplets signalés dans les listes** : un jingle, un cue de la Cuelist ou un morceau
  de playlist dont le fichier est introuvable (déplacé, supprimé, disque débranché) ou illisible,
  s'affiche en rouge avec un triangle d'alerte ; le survol dit ce qui manque. Un problème de sortie
  audio ne colore pas les médias en rouge. Le signalement s'efface tout seul quand le fichier revient.
- **GO BACK** dans les Cuelist : un GO parti trop tôt s'annule. Le bouton **GO BACK**, à droite
  du GO (ou la touche **Retour arrière** pour la première Cuelist), arrête avec un fondu court
  (0,5 s) ce que le dernier GO a lancé, y compris ce qui a enchaîné depuis, et remet ce cue en
  attente : le GO suivant le relance comme si de rien n'était. Les cues lancés avant ce GO
  continuent. Un seul GO BACK par GO ; permis en mode Show. Adresses OSC `/jinglestar/goback` et
  `/jinglestar/module/<m>/goback`, action **Cuelist : GO BACK** pour le MIDI et les consoles, et
  dans le module Companion. Un jingle qui avait déjà la touche Retour arrière la garde.
- **Égaliseur : grave et aigu en shelf ou en cloche**. Une ligne **Type** sous les réglages
  fait passer chacune des deux bandes extrêmes du plateau (shelf) à une cloche paramétrique,
  avec la même fréquence, le même gain et le même Q. Les projets existants restent en shelf.
- **Égaliseur du module réglable hors mode édition** : le bouton **EQ** de l'en-tête du module
  est toujours là (orange quand l'égaliseur est actif) et ouvre l'égaliseur sans passer en mode
  édition, aussi en mode Show.

### Améliorations et corrections

- **Échap arrête les playlists par défaut** : l'option des Préférences est maintenant cochée pour
  un nouveau réglage (les préférences déjà enregistrées ne changent pas).
- **Fondu enchaîné limité à la durée des morceaux** : il ne dépasse plus celle du morceau qui
  finit ni du suivant, les morceaux très courts ne se chevauchent plus.
- **Petites tailles de fenêtre** : noms de jingles trop longs coupés avec « … » au lieu de
  déborder, « 0.0 dB » masqué sur les pads très étroits, libellés Aléatoire / Tout boucler
  abrégés et mot « GO » retiré quand le bouton de la playlist est trop étroit.
- **Deux modules au départ** : un nouveau projet, comme le premier lancement, s'ouvre avec une
  **Playlist** (module 1) et des **Jingles** (module 2). Avant : Jingles puis Playlist pour
  « Nouveau », un seul module au premier lancement. Les projets et sessions existants ne changent
  pas.
- **Type du module** : en mode édition, le choix Jingle, Playlist, Cuelist ou Texte se fait dans l'en-tête du module, juste à droite du crayon, au lieu d'une ligne en dessous.
- **Licences** : JingleStar est livré avec ses licences (MIT, texte complet des licences des bibliothèques et des polices) ; sous Windows, le téléchargement devient un zip (programme et dossier licences).
- **Égaliseur en symboles** : les boutons des bandes dessinent leur forme (coupe-bas, plateau,
  cloche) au lieu de leur nom, de même pour le choix shelf ou cloche ; le survol donne le nom.
- **Courbe de l'égaliseur** : le coupe-bas actif fait maintenant plonger la courbe vers le bas
  du graphe sous sa fréquence, comme sur un vrai égaliseur, au lieu de s'aplatir en bas de
  l'échelle.

## 0.0.5 (13 décembre 2026)

### Nouveautés

- **Playlist : changer l'ordre des morceaux** en les glissant dans la liste. Le morceau en cours
  continue, le suivant suit le nouvel ordre.
- **Vumètres plus fluides** : affichage à 60 images par seconde pendant la lecture, montée
  légèrement adoucie. **Préférences → Retombée des vumètres** : Rapide (30 dB/s, par défaut),
  Normale (20 dB/s) ou Lente (12 dB/s, comme les crête-mètres IEC). Les niveaux envoyés par OSC
  suivent.
- **Quitter demande confirmation**, même quand il n'y a rien à enregistrer (la question
  « Enregistrer ? » ne s'affichait alors pas) : fenêtre « Quitter JingleStar ? », comme dans
  CueStar, avec un encadré d'avertissement si un son joue encore. Entrée quitte, Échap annule ;
  aucun raccourci (espace, Échap…) ne part pendant la question.

### Améliorations et corrections

- **Aide et Préférences se referment au second clic** sur leur bouton de la barre du haut
  (avant, le clic ramenait seulement la fenêtre devant). Le bouton Préférences reste allumé
  tant que la fenêtre est ouverte. Fermer ainsi les Préférences abandonne, comme la croix,
  les changements non appliqués.
- **Mode édition : déplacer un jingle et cliquer dessus remarchent.** La zone de glisser
  recouvrait le bouton et prenait tous les clics (sélection, menu du clic droit) ; un simple
  clic comptait comme un glisser sur lui-même ; et le jingle lâché sur un autre bouton était
  perdu en route (rien ne se passait).
- **Cuelist : le bouton GO ne change plus de place.** Le cadre EN COURS reste affiché (grisé)
  quand rien ne joue, et la note du cue en attente a toujours deux lignes réservées dès qu'un
  cue en a une : la souris reste sur le GO d'un cue à l'autre.
- **Aide** : le texte suit la largeur de la fenêtre (il était coupé à droite en la rétrécissant,
  et limité à une colonne étroite en l'agrandissant).
- **Anti-veille** : la raison donnée au système pendant la lecture (« Lecture audio en cours ») suit
  la langue de l'interface.

## 0.0.4 (6 décembre 2026)

### Jingles

- **Jingle exclusif.** Une case « Exclusif » dans l'éditeur d'un jingle : à son lancement, il arrête
  les autres jingles du module, chacun avec son fondu de sortie. Une pastille « EXCL » le
  signale sur son bouton. Pour des groupes séparés, on utilise plusieurs modules.
- **Bouton « −4 s avant la fin de la boucle »** au-dessus de la forme d'onde, pour un son en
  boucle (jingles et cues GO) : la lecture part 4 s avant la fin de la boucle, pour entendre
  le raccord. Il lance aussi le son s'il est à l'arrêt, et la boucle garde ses points.
- **Changer un jingle de place** : en mode édition, glisser un jingle sur un autre bouton (du même
  module ou d'un autre) l'y déplace, ou échange les deux s'il est occupé. Le son, ses réglages et
  son raccourci suivent le jingle ; les assignations OSC, MIDI et console restent sur le bouton.

### Cuelist

- **Note par cue** : un texte de conduite (« top comédien »…) dans les réglages du cue, affiché
  en gros sous le cue en attente. Badge **NOTE** sur la ligne.
- **« Arrête les autres cues du module » au lancement**, réglé cue par cue : les cues qui jouent
  encore s'arrêtent avec leur fondu de sortie quand celui-ci part. Badge **EXCL** sur la ligne.
- Clic dans la forme d'onde d'un cue arrêté : il part de cet endroit (il repartait du début).

### Playlist

- **Une playlist s'enchaîne et s'arrête de nouveau après l'ouverture d'un projet.** En ouvrant
  un projet, les playlists retombaient sur l'emplacement 0 (un pad de jingles) au lieu de leurs
  emplacements réservés : le morceau était entendu, mais il n'y avait ni enchaînement à la fin
  du morceau, ni arrêt par le bouton à côté de GO (celui sous le fader marchait), et un morceau
  pouvait couper le pad 1 du même module. Les projets enregistrés ne sont pas modifiés.

### Vumètres

- **Échelle des crête-mètres pro (IEC 60268-18).** L'échelle était linéaire en dB de −60 à 0 :
  un son presque inaudible (−50 dB) remplissait déjà un sixième de la barre. Le bas est
  maintenant tassé (−40 dB à 15 %, rien sous −70 dB) et le haut étiré (−20 dB à mi-hauteur).
  Graduations à −6, −10, −20, −30 et −40 dB.

### Divers

- **Seuls les sons lisibles sont acceptés** quand on glisse des fichiers ou des dossiers sur
  un jingle, une conduite GO ou la playlist. Les fichiers cachés laissés par macOS sur les clés
  et disques (`._son.wav`, `.DS_Store`) et les dossiers cachés sont ignorés, ainsi que les
  fichiers vides, abîmés ou d'un autre type, même avec une extension audio. Un message indique
  combien de fichiers ont été écartés. Un dossier de playlist ne liste plus les fichiers cachés.
- **Accueil** : l'indication « Entrée : premier choix » n'est plus affichée sous les boutons. La touche Entrée
  ouvre toujours le premier choix.

### Fiabilité (audit de la suite)

- **Playlist en fondu enchaîné : elle ne s'arrête plus après le 2e morceau.** Le morceau suivant,
  préparé pendant le fondu, était jeté à la fin du fondu de sortie.
- **Espace ou P maintenus** ne relancent plus le GO ni la pause (répétition du clavier).
- **Un GO pendant la réouverture de la carte son n'est plus perdu** (ni le cue sauté) : jingles,
  cues et playlists lancés à ce moment partent dès la sortie ouverte.
- **Une seule fenêtre JingleStar à la fois** : un double-clic sur la tuile en ouvrait deux qui
  écrivaient la même session ; le second lancement affiche « déjà ouvert ».
- **Une erreur interne de l'affichage ne coupe plus le son** : l'appli continue avec un bandeau,
  le journal a les détails.
- Un clic dans la forme d'onde d'un jingle en cours de chargement garde sa position.
- Deux cues lancés très vite ne prennent plus le même emplacement.
- Un son modifié sur le disque (synchronisation Dropbox, NAS) reste jouable dans son ancienne
  version pendant son décodage.
- Les dates des fichiers sont relevées en tâche de fond : un disque USB en veille ne retarde
  plus un GO MIDI ou OSC.
- OSC : un paquet piégé (paquets groupés emboîtés des milliers de fois) ne fait plus planter
  l'appli.

## 0.0.3 — 2 décembre 2026

### Interface

- **Barre du haut plus lisible** (la même dans toutes les applis de la suite) : 56 px de haut,
  toutes les commandes en 40 px avec un cadre visible. Onglet actif en jaune plein, texte noir,
  les autres en texte clair. Préférences, Télécommandes et Aide en icônes cadrées (nom en
  infobulle), Enregistrer en jaune quand il y a des modifications.

### Ouverture et fermeture

- **Écran d'accueil au lancement** : « Ouvrir le dernier projet » (avec son nom), « Nouveau
  projet » ou « Ouvrir un projet… ». Entrée choisit le premier. Si la dernière séance n'avait pas
  été enregistrée (fermeture sans enregistrer, arrêt brutal), un lien « Reprendre les
  modifications non enregistrées » la retrouve telle qu'elle était.
- **Question à la fermeture** : si le projet a des modifications non enregistrées, JingleStar
  demande « Enregistrer les modifications ? » avec Enregistrer, Ne pas enregistrer ou Annuler.
  Enregistrer un projet sans titre ouvre d'abord « Enregistrer sous » ; l'annuler laisse
  JingleStar ouvert.
- Même écran et même question dans CueStar.

### macOS

- **Glisser-déposer depuis le Finder** : le son arrive sur l'emplacement, la Cuelist ou la
  playlist qui est sous le curseur. Avant, macOS ne donnait pas la position du curseur pendant
  le glisser et le fichier pouvait tomber à côté ou nulle part (même correction que sous Windows).

## 0.0.2 — 26 novembre 2026

### Nouvelle numérotation

- **Toutes les applis de la suite repartent du même numéro de version** : MediaStar, JingleStar,
  CueStar, OldStar et SweepStar sortent ensemble en 0.0.2, publiées dans la même release
  MediaStar. Chaque appli garde son exécutable et son propre journal des modifications.
- **JingleStar passe de la 0.1.4 à la 0.0.2** : ce n'est pas un retour en arrière. Cette
  version contient tout ce qui était dans la 0.1.4 publiée, plus les nouveautés ci-dessous.

### Pilotage OSC

- **Adresses sans numéro de module** : `/jinglestar/cue/next`, `cue/previous`, `cue/pause`,
  `cue/standby` agissent sur la première Cuelist, `/jinglestar/playlist/play`, `stop`, `pause`,
  `next`, `previous`, `track`, `shuffle`, `loop` sur la première playlist, comme `/jinglestar/go`.
  Une télécommande (OldStar, Companion…) marche ainsi quel que soit l'ordre des modules.
- **Retour d'état pour les abonnés** : en plus des niveaux, `/jinglestar/subscribe` envoie le nom
  du cue en attente (`cue/name`), du cue qui sonne (`cue/playing_name`), leur temps restant
  (`cue/remaining`), le titre et le temps restant du morceau (`playlist/title`,
  `playlist/remaining`). OldStar s'en sert pour son voyant et sa carte JingleStar.
- Une commande sans module du bon mode (GO sans Cuelist, par exemple) l'explique dans la barre
  d'état (« aucun module en mode Cuelist ») au lieu d'un simple « commande ignorée ».

### Barre du haut

- **Barre du haut commune à la suite** : logo et nom « JingleStar » (« Star » en jaune) avant
  le nom du projet, comme dans CueStar, SweepStar et OldStar. Aide, Télécommandes et Préférences
  deviennent des boutons à icône seule (livre, télécommande, engrenage), avec leur nom en
  infobulle. La version est maintenant affichée dans la fenêtre d'aide.

### Faders

- **Touches + et −** : elles montent et baissent aussi le volume du module de 1 dB quand la
  souris est simplement sur le fader (plus besoin de cliquer dessus), avec le pavé numérique
  comme avec le clavier principal.
- **Repères -6, 0 et +3 plus lisibles** : valeurs plus grandes et plus claires (0 dB en blanc), le
  fader étant légèrement décalé pour leur laisser la place.

### Module Texte

- Le **zoom du texte** est enregistré avec le projet, pour chaque module Texte.

### Télécommandes

- Les actions s'appellent **Cuelist : GO**, **Cuelist : cue suivant**, **Cuelist : cue
  précédent** et **Cuelist : pause / reprise** (au lieu de « Conduite »), comme le module Cuelist.
- Les « correspondances » s'appellent désormais **assignations** (onglet, aide, messages).

### Fenêtres flottantes

- **Aide** et **Télécommandes** s'ouvrent désormais dans leur propre fenêtre, comme les
  Préférences : on peut les déplacer hors de JingleStar (sur un autre écran par exemple) et les
  garder ouvertes pendant le spectacle.
- **Une fenêtre passée derrière revient devant** : si Préférences, Aide ou Télécommandes est
  déjà ouverte mais cachée derrière la fenêtre principale (ou réduite), un nouveau clic sur son
  bouton la ramène au premier plan. On la ferme avec sa croix (l'aide aussi avec **F1**).
- Rouvrir les Préférences de cette façon garde les réglages en cours de saisie.
- Le bouton **Préférences** reste allumé tant que la fenêtre est ouverte, comme Aide et
  Télécommandes.

### Playlist

- **Lire un morceau en boucle**, comme dans CueStar : chaque morceau a son bouton boucle à droite
  de la liste (ou « Lire en boucle » dans son menu clic droit). Un morceau en boucle se répète
  jusqu'à Stop, Suivant ou le lancement d'un autre morceau ; « BOUCLE » remplace le temps restant.
  Décocher la boucle pendant la lecture laisse le morceau aller au bout, puis la playlist enchaîne
  normalement. Réglage enregistré avec le projet.

### Cuelist

- **Lire un cue en boucle** : bouton boucle à droite de chaque cue, ou « En boucle » dans ses
  réglages (avec les points de boucle de la forme d'onde, comme un jingle). Le cue tourne jusqu'à
  son arrêt (bouton Arrêter du cue ou Stop), pendant que les GO suivants lancent les autres cues ;
  il n'enchaîne donc pas. Décocher la boucle pendant la lecture le laisse aller au bout, puis
  il enchaîne s'il est réglé ainsi.
- **Avancement du cue en cours bien visible** : une barre verte pleine en bas de la ligne et une
  tête de lecture qui avance, par-dessus le nom du cue. En mode édition, le cadre du nom ne cache
  plus l'avancement.

### Icône

- **Icône plus lisible** : en grand (Dock, barre des tâches, installeur), le pad central de la
  grille est agrandi avec un liseré sombre et porte le casque ; en petit (64 px et moins, titre
  de fenêtre), un pad orange plein cadre avec le casque en grand.

### Icônes de l'interface

- **Icônes alignées et toujours affichées** : les symboles des boutons et des barres (⚙ Préférences,
  ✏ mode édition, 🗑, ✓ Terminé, ⟳, ■ TOUT ARRÊTER, ●, ⚠, ⓘ, ▾…) sont désormais dessinés par
  l'application et centrés sur leur texte. Avant, la plupart manquaient dans la police : Windows
  les prenait dans une autre police, plus grande ou décalée, ou ne les affichait pas.
- Le **+** des boutons « Ajouter » et les repères « début » / « fin » de boucle de l'éditeur de
  son sont alignés de la même façon.
- Dans l'**aide**, les symboles cités dans le texte (⚙, ✏, 🗑, ⏸, ⏮ / ⏭…) s'affichent avec les
  mêmes icônes que dans l'interface.
- Les flèches et symboles restants (→, ↑ / ↓, ★, ♪) viennent d'une petite police intégrée, à la
  taille du texte.

### Coulisses

- JingleStar vit désormais dans le dépôt **MediaStar**, à côté de CueStar ; ses releases portent
  les tags `jinglestar-vX.Y.Z`.
- Une grande partie du code est **partagée avec CueStar** (crates `star-core`, `star-ui`,
  `star-remote`, `star-build`) : journal, enregistrement sûr, session, préférences, langue, EQ,
  thème et widgets, aide, panneau Texte, télécommandes MIDI / Yamaha / Midas et serveur OSC
  (OSCQuery, mDNS). Rien ne change à l'usage : des tests relisent et réécrivent à l'identique
  les projets et les préférences de la 0.1.4, et les adresses OSC sont les mêmes.

## 0.1.3 — 3 novembre 2026

### Téléchargements

- Version publiée sur GitHub (Releases) pour **Mac Intel**, **Mac Apple Silicon** (fichiers .dmg)
  et **Windows 64 bits** (fichier .exe).

### Interface

- Le crayon (mode édition) de chaque module est placé juste à droite de son type (JINGLES,
  PLAYLIST, CUELIST, TEXTE), au lieu du bord droit de l'en-tête.
- **Nouvelle barre du haut** : le nom du projet en grand à gauche, sans mention « Projet » (avec ● s'il y a des
  modifications non enregistrées, le chemin du fichier au survol), à côté du logo réduit à son
  icône. Le menu **▾** à côté du nom regroupe Nouveau, Ouvrir et Enregistrer sous. Le bouton
  **+ Module** passe à droite, avec les Préférences. Le nom du projet est aussi dans le titre de
  la fenêtre.
- **Nom du projet modifiable** : double-clic sur le nom (ou ▾ → Renommer le projet), comme pour
  un module. Il est enregistré dans le projet, sans renommer le fichier ; vide, c'est le nom du
  fichier qui s'affiche.
- La barre d'espace ne lance plus de GO pendant qu'on écrit dans un module Texte (ni dans aucun
  autre champ de saisie) : elle tape un espace.
- **Raccourcis de fichier habituels** : Ctrl+O (ouvrir), Ctrl+Maj+S (enregistrer sous),
  Ctrl+W ou Ctrl+N (fermer le projet : projet vierge, après confirmation), en plus de Ctrl+S.
- **Télécommandes en onglets** : OSC, MIDI, Yamaha, Midas M32 / X32, Assignations et
  **Raccourcis** (la liste de toutes les touches), au lieu d'une longue page à faire défiler.
- **Raccourci clavier par jingle** : dans l'éditeur d'un jingle, ligne « Raccourci » →
  **Choisir…** puis la touche voulue (avec Ctrl, Alt, Maj si on veut). Si la touche est déjà prise
  par JingleStar ou par un autre jingle, un message le dit et elle n'est pas attribuée. Le
  raccourci lance le jingle (ou l'arrête), sauf pendant la saisie d'un texte. La liste est dans
  Télécommandes → Raccourcis.
- **Faders** : après un clic sur un fader, **+** et **−** montent ou baissent son volume de 1 dB.
  Les flèches ne bougent plus le volume (elles servent à la Cuelist).

### Playlist

- **Suivant en aléatoire** : le bouton (et la télécommande) lance un morceau au hasard, celui que
  la fin du morceau aurait enchaîné, au lieu du suivant dans l'ordre. **Précédent** revient au
  morceau joué juste avant.
- La barre de lecture n'est plus coupée dans un module étroit : un titre long est raccourci
  (complet au survol), et le gain s'efface s'il manque la place pour le temps restant.

### Télécommandes

- **Assignations plus claires** : à côté du numéro de module s'affiche son nom, ou un ⚠ si
  l'assignation ne fera rien (module absent du projet, ou dans un autre mode que l'action,
  par exemple un jingle visé dans un module passé en Playlist). Un jingle visé sur un
  emplacement vide est signalé aussi.
- Le volume d'un jingle et les options aléatoire / boucle d'une playlist ne changent plus à
  distance quand le module n'est pas dans le bon mode, comme les autres actions.
- Raccourcis clavier : la liste indique les jingles **inactifs** (module hors mode Jingles), et
  le refus d'une touche déjà prise par un tel jingle dit où l'effacer.

### Module Texte

- **Mise en forme** : gras, italique, souligné, barré et surlignage en 4 couleurs (rouge, bleu,
  vert, rose), depuis une barre d'outils au-dessus du texte ou avec Ctrl+B / Ctrl+I / Ctrl+U.
  Un second clic retire le style. Sans sélection, le style s'applique au mot sous le curseur.
  Les boutons des styles du texte sélectionné (ou sous le curseur) s'allument. On ne voit que
  le texte mis en forme, jamais de balise.
- **Zoom du texte** : boutons **−** et **+** dans la barre d'outils (de 60 % à 300 %).
- **Importer…** : ajoute un fichier texte (.txt, .md) à la suite de la conduite.

### Cuelist

- **Pause** (bouton entre Précédent et Arrêter, ou touche **P**) : suspend les cues qui sonnent
  sans perdre leur place ; « EN PAUSE » s'affiche. P ou GO reprend (GO reprend puis lance le cue
  en attente). Un enchaînement attend la reprise.
- **Flèches Haut / Bas** : choisissent le cue en attente sans le lancer ; la liste défile pour
  le garder visible.
- **Glisser-déposer fiable** pour changer l'ordre, vers le haut comme vers le bas, y compris en
  mode édition : on attrape le cue par son numéro (poignée), une ligne montre où il va, et la
  liste défile toute seule près des bords.
- P et les flèches sont inactifs pendant la saisie d'un texte.

### Mémoire

- Un son retiré d'un module (ou remplacé par un autre fichier) libère sa mémoire dans les
  5 secondes, au lieu d'y rester jusqu'à la réouverture du projet. Un son en train de jouer va
  jusqu'au bout.
- **Sons longs lus depuis le disque** : au-delà de 30 secondes, un son n'est plus gardé en
  entier en mémoire. Ses 10 premières secondes, son point d'entrée et son début de boucle restent
  prêts pour un départ instantané ; la suite est lue depuis le disque pendant la lecture, avec
  5 secondes d'avance. La mémoire occupée baisse fortement (environ 4 Mo par morceau au lieu de
  23 Mo par minute). Le son, les boucles, les fondus et les déplacements ne changent pas.
- Si le disque ne suit pas (disque lent, clé USB débranchée), la barre d'état indique
  « Lecture disque en retard » avec la durée de silence. Préférez un SSD interne pour les shows.
- Un point d'entrée ou un début de boucle déplacé (éditeur, OSC, télécommande) est prêt en
  mémoire tout de suite, au lieu d'attendre jusqu'à 5 secondes.

### Fichiers audio

- **Plus de silence d'encodage** au début et à la fin des MP3 (étiquette LAME), des Ogg Vorbis et
  des AAC/M4A (étiquette iTunes) : le son part dès la première image utile, et les morceaux
  s'enchaînent sans blanc. Un en-tête de MP3 incohérent est ignoré pour ne jamais couper de son.

### Companion (Stream Deck)

- **Module Bitfocus Companion** (dossier `companion/`) : pilote JingleStar depuis un Stream Deck
  ou toute surface Companion. Actions pour les jingles, playlists, cuelist, volumes (fixe ou
  +/−) et « Tout arrêter » ; touches qui s'allument selon l'état (jingle qui joue, playlist en
  lecture ou en pause, aléatoire, boucle, cue qui sonne) ; variables (noms, cue en attente,
  numéro du morceau) ; presets prêts à glisser pour chaque module du projet ouvert.
  Il suffit d'activer OSC et OSCQuery dans les préférences de JingleStar.
- Les touches reprennent la **couleur des jingles** et affichent un **compte à rebours** (jingle,
  morceau, cue qui sonne), avec le titre du morceau et le nom du cue en cours. Elles passent à
  l'orange dans les dernières secondes.
- **Pause de la Cuelist à distance** : nouvelles commandes OSC `cue/pause` et `cue/paused`, et
  action « Conduite : pause / reprise » pour les télécommandes MIDI et les consoles.
- **Barre de lecture** sur les touches : elle avance en bas de la touche du jingle, du morceau
  ou du cue qui sonne. L'état est rafraîchi 10 fois par seconde.
- **Vumètres sur le Stream Deck** : une touche par module affiche son niveau gauche et droite
  (vert, jaune, rouge), en entier ou en bande sur le bord d'une touche. JingleStar envoie les
  niveaux environ 20 fois par seconde au module Companion, sans réglage à faire.

## 0.1.2 — 26 octobre 2026

Version de fiabilité : corrections des audits de code (Sonnet et Opus) du 26 octobre 2026.
Le détail technique, et ce qui reste volontairement de côté, est dans
[`docs/audit-notes.md`](docs/audit-notes.md).

### Carte son

- **Reconnexion automatique** : si la carte son est débranchée ou si le pilote s'arrête, un
  bandeau rouge l'annonce en haut de la fenêtre et JingleStar retente toutes les 2 s, sur le même
  périphérique seulement (jamais de bascule vers les haut-parleurs de l'ordinateur). Le bouton
  **Reconnecter** force un essai. Les sons en cours au moment de la coupure sont arrêtés.
- **Interface absente au lancement** : un bandeau orange indique la sortie de secours utilisée,
  et JingleStar repasse sur l'interface dès qu'elle est branchée et que rien ne joue.
- **« Appliquer »** dans les Préférences rouvre une sortie en panne, même sans changer de réglage.
- L'ouverture de la carte son ne fige plus l'interface (pilotes ASIO ou WASAPI lents).
- Les commandes audio perdues pendant une panne sont signalées.

### Session et projets

- **Session jamais perdue** : une session illisible n'est plus remplacée par un projet vierge.
  Elle est mise de côté (`session-illisible-<date>.json`), la copie de secours
  (`session.json.bak`) est chargée et un bandeau le signale. Une session contenant des valeurs
  invalides (écrites par la 0.1.1) est réparée.
- Chaque sauvegarde est forcée sur le disque avant de remplacer la précédente (plus de fichier
  vide après une coupure de courant). Une copie datée est gardée à chaque lancement (les 5
  dernières, dossier `sauvegardes`).
- **Bouton « Enregistrer »** (Ctrl+S) : enregistre dans le projet ouvert ; un ● signale des
  modifications non enregistrées. Le projet ouvert est retenu d'un lancement à l'autre.
- **Préférences de la machine à part** (`machine.json`) : ouvrir un projet venu d'un autre
  ordinateur ne change plus la carte son, les préférences ni les télécommandes.
- **Sons introuvables** :
  - à l'ouverture d'un projet copié ailleurs, les sons sont cherchés à la même place par
    rapport au fichier projet ;
  - bouton **Rechercher…** dans la barre du bas : cherche les sons manquants dans un dossier
    et ses sous-dossiers, par nom de fichier ;
  - un disque rebranché est vu tout seul, et un fichier remplacé sur le disque est relu.

### Lecture

- **Cues « Enchaîner »** : le cue suivant part à l'échantillon près, sans blanc, même quand
  l'interface est occupée.
- **Pilotage indépendant de l'affichage** : GO MIDI, OSC, consoles et enchaînements continuent
  quand une fenêtre « Ouvrir… » est ouverte, ou quand on déplace ou réduit la fenêtre.
  Les boîtes de dialogue de fichiers ne bloquent plus rien.
- **Playlist** : une liste dont aucun morceau n'est lisible (clé USB retirée, boucle activée)
  s'arrête avec un message au lieu de réessayer sans fin. Retirer, ajouter un morceau ou relire
  le dossier pendant la lecture garde le bon morceau suivant.
- Les sons attendus tout de suite (clic, GO, départ de playlist) passent devant les
  préchargements.

### Son

- Fichiers **multicanaux** (5.1…) : tous les canaux sont mixés en stéréo (centre et arrières
  compris) au lieu de garder seulement les canaux 1 et 2.
- Fichiers **abîmés ou tronqués** : signalés par un ⚠ orange dans la barre du bas.
- Sortie **16 bits** : dither ajouté (fins de fondu plus propres).
- Mesure de niveau identique quel que soit le chemin de chargement.

### Robustesse

- Un volume non numérique (« nan » reçu par OSC, fichier modifié à la main) est refusé : il ne
  peut plus rendre une sortie muette ni rendre la session illisible. Les volumes sont bornés.
- Un fichier qui fait planter le décodeur donne une simple erreur ; les autres sons continuent
  de se charger.
- **Journal** `jinglestar.log` (erreurs, plantages) dans le dossier de configuration :
  `%APPDATA%\acetayls\JingleStar\config` sous Windows.
- Moins de mémoire au chargement des sons ; seuil d'**alerte mémoire** réglable dans les
  Préférences ; un jingle ou un cue de plus de 20 minutes est signalé.
- Changer les réglages d'une console Yamaha ou M32, ou quitter, ne fige plus l'interface.

### Divers

- La compilation GitHub Actions ne part plus qu'à la demande (builds faits en local).
- 112 tests automatiques (16 nouveaux : contrôleur, projet, mixeur, décodeur).
