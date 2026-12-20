# Journal des modifications

## 0.0.1 (20 décembre 2026, non publié)

Première version, indépendante de MediaStar (branche `extended`) : copie de CueStar 0.0.6 sous
sa propre identité, pour y ajouter des fonctions sans toucher à CueStar.

### Nouveautés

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

### À venir

Couches d'habillage (PNG, vidéo avec transparence) avec destination public ou
retour, timer, groupes de cues, sortie DMX (Art-Net, sACN, USB), écran de retour.

### Dans le dépôt

- Nouvelle crate `star-ndi` (envoi, recherche et réception NDI), utilisée par pptStar et par
  Extended ; CueStar garde son propre code NDI.
