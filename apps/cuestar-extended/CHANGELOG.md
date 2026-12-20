# Journal des modifications

## 0.0.1 (20 décembre 2026, non publié)

Première version, indépendante de MediaStar (branche `extended`) : copie de CueStar 0.0.6 sous
sa propre identité, pour y ajouter des fonctions sans toucher à CueStar.

### Nouveautés

- **Interface** : bouton « Extended » à côté de « Ajouter un cue » ; panneau latéral « Réglage »
  (source NDI, groupe, cue de contrôle, actions) comme Aperçu et Texte ; repères de groupe, de
  contrôle et d'actions dans la liste ; résolution et cadence affichées pour un cue NDI ; cadre
  (fond) et contour réglables sur les textes et les timers.
- **Groupes (à la QLab)** : « Groupe » dans le menu *Ajouter un cue* crée un en-tête ; on glisse des
  cues dessous (entre deux membres, ou au milieu d'une ligne du groupe pour l'ajouter à la fin) ;
  l'en-tête emmène ses membres. Deux modes dans RÉGLAGE : **tous en même temps** ou **l'un après
  l'autre** (chacun à la fin du précédent). Chaque cue a une **attente avant lancement**. Un seul
  média est à l'écran à la fois (le dernier du groupe en mode « ensemble »).
- **Menu Ajouter un cue** : fichiers, dossier | vidéo, image | noir, texte | NDI, pptStar | DMX,
  audio | groupe, contrôle. **Numéro de cue** modifiable. **Panneaux latéraux** déplaçables.
- **Cue pptStar** : source NDI de pptStar + lancement du diaporama (adresse prise de la source NDI),
  le GO fait avancer les diapos (nombre de diapos réglable, puis le GO passe au cue suivant),
  télécommande ⏮ ◀ ▶ ⏭ ■ dans le panneau, voyants de connexion (pptStar répond sur son port
  OSCQuery, source NDI vue, résolution mesurée), cue de commande « Diapo suivante » et actions
  « + PowerPoint ».
- **2ème sortie** (ex-« Retour ») : son écran se choisit dans les préférences vidéo.
- **DMX** : réglages aussi dans les préférences ; console à faders (ajout et retrait de faders,
  envoi en direct) ouverte depuis un cue DMX.
- **Peut tourner en même temps que CueStar** : dossier de réglages et de session propres
  (`CueStarExtended`), verrou d'instance propre, OSC sur les ports 9010 (UDP) et 9011
  (OSCQuery) avec les mêmes adresses `/cuestar/…` que CueStar (le module Companion fonctionne),
  nom mDNS `cuestar-extended.local.`, source NDI « CueStar Extended ».
- Lit les projets CueStar (même format et même extension `.cuestar`).
- **Entrée NDI** : **Ajouter des médias > Une source NDI** liste les sources vues sur le réseau
  (caméra, autre PC, pptStar) et ajoute un cue qui la joue. La source se comporte comme un média :
  cadrage, transitions, monitoring, noir et sortie NDI du moteur marchent comme d'habitude. En
  interne, un pont reçoit les images avec la bibliothèque NDI et les sert à libmpv en vidéo brute
  sur un port local ; le chemin du cue est `ndi://<nom complet de la source>`.
  - La connexion se fait en tâche de fond (de une à quelques secondes) : le lecteur garde son
    image jusqu'à la première image de la source.
  - Essayé de bout en bout sur Windows avec le vrai moteur (`tools/essai-extended/essai_ndi_in.py`).
  - Limites : la source ne doit pas changer de taille ni de cadence en cours de route (le cue doit
    alors être relancé) ; pas d'aperçu muet ni de vignette pour une source NDI ; la durée affichée
    d'un cue NDI n'a pas de sens (flux en direct) ; latence pas encore mesurée ; essai sur Mac à faire.

- **Couches d'habillage** (menu **Extended : couches, timers, DMX**, onglet Couches) : image
  (PNG avec transparence, JPEG…), texte ou timer posés par-dessus l'image, chacun avec un cadre,
  une opacité, un fondu, et une **destination** : écran public, écran de retour, ou les deux. Les
  couches suivent l'image (mapping) et ne passent pas au noir avec le fondu au noir. Dessinées sur
  la GPU du moteur (D3D11 sous Windows, OpenGL sur Mac et Linux). Essayé de bout en bout sur
  Windows avec le vrai moteur (`tools/essai-extended/essai_couches.py`) : couche publique visible,
  couche « retour » invisible du public.
  - Pas encore : vidéo avec transparence en couche.
- **Timers** : compte à rebours, chronomètre ou heure du jour, affichés par une couche « Timer »
  (rouge sous un seuil réglable). Lancés, arrêtés, remis à zéro ou fixés par un cue ou par OSC.
  Option **GO à zéro** : le prochain cue part quand le compte à rebours arrive à zéro.
- **Écran de retour** (onglet Retour) : une fenêtre qui montre l'image envoyée au public plus les
  couches « Retour » (timer, texte…) que le public ne voit pas. Même liste de cues, deux écrans.
  Plein écran par double clic ou F11 une fois la fenêtre posée sur le bon écran.
- **Groupes de cues** : dans l'éditeur d'un cue, « Groupe : avec le cue suivant ». Un GO lance
  tout le groupe d'un coup ; seul le dernier cue à média met son image à l'écran, les actions de
  tous les cues partent.
- **Cue de contrôle** : ne touche pas à l'image ni au cue en cours, ne lance que ses actions.
- **Actions de cue** (éditeur du cue > Actions), chacune avec un délai après le GO : valeurs de
  canaux DMX brutes avec fondu, couleur RVB, RVBW ou gradateur, noir général DMX, couche montrée
  ou masquée, timer lancé, arrêté, remis à zéro ou fixé. GO BACK et Arrêter annulent les actions
  qui n'étaient pas encore parties.
- **Sortie DMX** (onglet DMX) : Art-Net, sACN (E1.31) et USB (Enttec DMX USB Pro et compatibles),
  plusieurs sorties, univers 1 à 64, 30 images par seconde, fondus. Réglages propres à
  l'ordinateur (`dmx.json`). Essai de sortie (canal, couleur, noir) dans la fenêtre. Pas de
  bibliothèque de projecteurs : des valeurs de canaux seulement.
- **OSC** (même préfixe `/cuestar`) : `timer/<n>/start|stop|reset`, `timer/<n>/set <s>`,
  `layer/<n>/show|hide [s]`, `layer/<n> <0|1>`, `dmx/<univers>/<canal> <valeur> [s]`,
  `dmx/blackout [s]`.
- Un projet qui n'utilise rien d'Extended s'enregistre comme un projet CueStar (aucun champ en
  plus) ; un projet Extended ouvert dans CueStar perd en silence les couches, timers et actions
  (champs inconnus ignorés) ; **un projet qui utilise des groupes de cues ne s'ouvre pas dans
  CueStar** (valeur de suite inconnue) : à vérifier avant de passer d'un logiciel à l'autre.

### Dans le dépôt

- Nouvelle crate `star-ndi` (envoi, recherche et réception NDI), utilisée par pptStar et par
  Extended ; CueStar garde son propre code NDI.
- Nouvelle crate `star-dmx` (Art-Net, sACN, USB ; fondus ; RVBW).
