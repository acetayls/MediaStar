# Journal des modifications de la suite MediaStar

Chaque application garde aussi son propre journal (apps/jinglestar, apps/cuestar, apps/oldstar, apps/sweepstar, apps/mediastar).

## 0.0.4 (non publiée)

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
