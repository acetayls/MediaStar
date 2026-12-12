# Journal des modifications de la suite MediaStar

Chaque application garde aussi son propre journal (apps/jinglestar, apps/cuestar, apps/oldstar, apps/mediastar).

## 0.0.5 (non publiée)

> **macOS : non testé.** Les paquets macOS de cette version n'ont pas été essayés sur un Mac.

- JingleStar : ordre des morceaux d'une playlist modifiable par glisser ; vumètres plus fluides, retombée réglable ;
  le GO de la Cuelist ne change plus de place.
- Aide de JingleStar, CueStar et OldStar : le texte suit la largeur de la fenêtre.
- CueStar :
  - Sortie NDI : l'image de la sortie envoyée aussi sur le réseau (Préférences > NDI), à la
    taille de la sortie ou en X × Y, à sa cadence ou à une cadence choisie, avec ou sans le
    mapping 4 coins. Il faut installer NDI Tools (gratuit, ndi.video).
  - Aperçu NEXT dans le Diaporama et la Présentation ; CURRENT toujours montré droit, sans le
    mapping 4 coins ; fenêtre Monitoring avec la case « Mapping actif » et image plus nette.
  - Cadrage : par média dans le Diaporama, par diapositive dans la Présentation (clic droit),
    ajustement global « Personnalisé… » (taille, position, rognage), réglage en % ou en pixels,
    aperçu en direct ; rognage plus régulier.
  - Diaporama : masquer un média (clic droit) ; le double-clic sur un média lance le diaporama
    même si la Cuelist avait la sortie.
  - La présentation (PDF, diapositive) est enregistrée avec le projet ; le panneau Texte a un
    contenu propre à chaque onglet.
  - Temps en min:s ou en timecode HH:MM:SS:FF (Préférences > Système) ; barres de lecture
    fluides ; défilement plus fluide (vignettes fabriquées quelques-unes à la fois).
  - Préférences > Vidéo : section « Avancé » avec bouton « Par défaut » ; option « Garder cette
    fréquence en fermant la sortie » (décochée).
  - Journal : images perdues / retardées avec ce qui se passait en même temps ; interface
    anglaise complète ; Préférences, Aide, Télécommandes et Monitoring se referment d'un second
    clic sur leur bouton.
  - Aussi : après une relance de la sortie, l'image revient ; FPS du média et de la sortie
    séparés dans la barre du bas ; la lecture passe en priorité ; confirmation avant de quitter.
- Schéma d'installation d'OldStar (réseau Dante, adaptateur vers la console, Wi-Fi du PC), dans
  le README et dans l'aide d'OldStar (français et anglais).

## 0.0.4 (6 décembre 2026)

- **MediaStar**
  - Mise à jour intégrée : au lancement, il regarde s'il existe une nouvelle version (au plus
    toutes les 12 h, désactivable). Le bouton **Version X disponible** montre les nouveautés
    avant tout téléchargement ; le fichier est vérifié (taille, SHA-256) puis installé après
    confirmation.
  - SweepStar quitte la suite : MediaStar ne contient plus que JingleStar, CueStar et OldStar.
    SweepStar continue dans son propre dépôt, avec ses propres versions ; installer une nouvelle
    version de MediaStar retire donc SweepStar (les mesures enregistrées dans Documents restent).
  - Nouvelle icône à trois applis (l'étoile prend la place de SweepStar).
- **JingleStar**
  - Jingle exclusif : à son lancement, il arrête les autres jingles du module.
  - Bouton « −4 s avant la fin de la boucle » dans l'éditeur, pour entendre le raccord.
  - Les jingles changent de place par glisser-déposer en mode édition.
  - Cuelist : note par cue, affichée sous le cue en attente ; option « arrête les autres cues au
    lancement », cue par cue.
  - Vumètres à l'échelle des crête-mètres pro : un son très faible ne remplit plus le bas de la
    barre.
  - Une playlist s'enchaîne et s'arrête de nouveau après l'ouverture d'un projet.
  - Glisser-déposer limité aux sons lisibles ; indication « Entrée : premier choix » retirée.
- **CueStar**
  - Aperçu CURRENT / NEXT dans tous les modules, barre latérale Aperçu + Texte à languettes.
  - La sortie ne s'ouvre qu'une fois le projet choisi : plus d'écran noir à l'accueil.
  - Glisser-déposer limité aux fichiers lisibles.
- **OldStar**
  - Console Yamaha DM3 : plus de vu-mètres ni d'EQ proposés (la DM3 n'en a pas par ce
    protocole), fader général et groupes de mute ajoutés, liste fermée d'ordres envoyés à la
    console ; faders plus proches de ceux de la console.
  - Micros HF : onglet dans la fenêtre du PC (état de chaque récepteur et de ses voies), couleur,
    ordre et cadre par récepteur ; liaison Shure plus robuste (récepteur silencieux, plusieurs
    récepteurs).
  - Nouvel onglet JingleStar sur la tablette (pads, playlist, conduite GO).
  - Point d'accès Wi-Fi du PC pour les tablettes.
- **Fiabilité (audit de la suite)**
  - JingleStar : une playlist en fondu enchaîné ne s'arrête plus après le 2e morceau ; un GO
    pendant la réouverture de la carte son n'est plus perdu ; Espace maintenu ne relance plus
    le GO.
  - CueStar : la régie continue fenêtre réduite et la Cuelist enchaîne hors de son onglet ;
    sortie plantée relancée, sortie figée signalée ; Échap sur la sortie, deux fois pour
    quitter le plein écran.
  - Une seule fenêtre de JingleStar et de CueStar à la fois ; une erreur interne de l'affichage
    ne coupe plus ni le son ni la sortie.
  - Mise à jour : empreinte obligatoire et revérifiée avant l'installation, HTTPS seulement.
  - Sessions et réglages jamais perdus sur une erreur de lecture ou une coupure de courant.
  - OldStar : liste fermée aussi pour la M32, réglages écrits sans risque, liaisons relancées
    seulement quand leurs réglages changent.
  - Companion : « Ajuster le volume » ne saute plus à 0 dB quand l'état est inconnu.

## 0.0.3 — 2 décembre 2026

- **Toutes les applis en 0.0.3** dans la même release : MediaStar, JingleStar, CueStar, OldStar,
  SweepStar et le module Companion.
- **Barre du haut commune plus lisible** dans toutes les applis (56 px, commandes de 40 px
  cadrées, onglet actif en jaune).
- **JingleStar et CueStar : écran d'accueil et question à la fermeture** (ouvrir le dernier
  projet, reprendre les modifications non enregistrées, enregistrer avant de quitter).
- **CueStar** : NOIR réversible, arrêt par module, passage manuel du diaporama, pause du
  diaporama corrigée, Présentation pilotable en OSC, corrections macOS (blocage au lancement
  d'une vidéo, écran étendu, une seule icône dans le Dock). Voir apps/cuestar/CHANGELOG.md.
- **Module Companion 0.0.3** : boutons de la Présentation de CueStar, couleur propre au
  lecture/pause du diaporama.

## 0.0.2 — 26 novembre 2026

### Nouvelle numérotation

- **Toutes les applis repartent du même numéro de version** : MediaStar, JingleStar, CueStar,
  OldStar et SweepStar sortent ensemble en 0.0.2 dans la même release. JingleStar passe de la
  0.1.4 à la 0.0.2 (tout le contenu de la 0.1.4 y est). Chaque appli garde son exécutable et
  son journal.

### Suite

- **README refait pour les utilisateurs** : à quoi sert chaque appli, ses avantages, où la
  télécharger et comment l'installer sur Windows, macOS et Linux, avec un lien vers l'aide de
  chacune. La partie développeur est dans docs/DEVELOPPEMENT.md.
- **Module Stream Deck (Bitfocus Companion)** joint à la release MediaStar
  (`MediaStar-Companion-<version>.tgz`), avec la marche à suivre pour l'importer dans le README.

### SweepStar

- SweepStar : nouvelle appli de mesure acoustique (0.0.2) : sweep et réponse
  impulsionnelle, délai en ms et en mètres, RTA, générateur de bruits et playlist de
  soundcheck. Voir apps/sweepstar/CHANGELOG.md.
