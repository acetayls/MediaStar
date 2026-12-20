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

### À venir

Entrée NDI, couches d'habillage (PNG, vidéo avec transparence) avec destination public ou
retour, timer, groupes de cues, sortie DMX (Art-Net, sACN, USB), écran de retour.

### Dans le dépôt

- Nouvelle crate `star-ndi` (envoi, recherche et réception NDI), utilisée par pptStar et par
  Extended ; CueStar garde son propre code NDI.
