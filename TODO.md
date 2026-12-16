# À faire

Une ligne par idée ou travail en attente ; on la retire une fois faite.

## Général

- **Mac Intel** : compatible avec le macOS le plus ancien possible. Pistes : Rust accepte 10.12
  sur Intel ; wgpu/Metal demande environ 10.13 (sinon passer en glow) ; compiler les
  bibliothèques vidéo de CueStar avec un `MACOSX_DEPLOYMENT_TARGET` bas.

## MediaStar : mise à jour

- Essayer de bout en bout le `.dmg` (macOS) et l'AppImage (Linux). Windows essayé le 6 décembre
  2026 (copie « 0.0.3 » mise à jour vers la 0.0.4 publiée, voir docs/DEVELOPPEMENT.md).

## Module Companion

- **Boutique de modules Companion** (pas urgent, quand il y aura de la demande) : le module est
  déjà aux règles Bitfocus (commit 2cff7ff). Reste à faire : valider le nom `mediastar-suite`,
  mettre le mainteneur dans le manifest, demander le dépôt sur developer.bitfocus.io, pousser,
  taguer, soumettre. Marche à suivre : docs/companion-boutique.md.

## JingleStar

- À vérifier sur le vrai matériel :
  - console QL5 : écoute stricte (aucun octet envoyé), touches ON, faders et rappels de scène ;
  - un fader de console à 0 dB donne bien 0 dB dans JingleStar ;
  - rendu ASIO 24 bits (Windows, `--features asio`) : bit-transparence à 0 dB, pas de craquements
    avec un petit buffer ;
  - latence ressentie du GO et des jingles sur une vraie carte son ;
  - glisser-déposer sous Windows et macOS (position du curseur lue par GetCursorPos et CoreGraphics).

## CueStar

- **Mac : affichage et GPU de CueStar** (en cours, 15/12) : voir `docs/REPRISE-cuestar-mac.md`
  (état, mesures, ce qui reste à valider sur Mac, dernier build sans diagnostics).
- **Windows : affichage de CueStar** (16/12, fait en grande partie) : images répétées sautées,
  mesures avant/après dans `docs/REPRISE-cuestar-windows.md`, banc `tools/banc-windows/`. Reste :
  essai sur un écran à 144 Hz et avec des fondus ; sur le PC de spectacle, contrôler Auto HDR, la
  gestion automatique des couleurs, Night Light et les notifications.
- **Couche par-dessus l'image** : un logo, un habillage, un PNG ou une vidéo avec transparence,
  posé au-dessus du cue qui passe. Le moteur mélange déjà deux lecteurs pour les transitions.
- Plus tard, pas urgent : cues de contrôle (attente, OSC/MIDI sortant, groupe), timecode
  LTC/MTC en entrée, deuxième sortie.
- Sortie NDI seule (12/12, reporté par Pierrick) : pouvoir sortir uniquement en NDI, sans écran
  ni fenêtre de rendu, monitoring gardé. Fenêtre invisible, rythme pris sur la cadence NDI
  (plus la synchro verticale), taille = celle choisie pour NDI ; choix « Écran : aucun (NDI
  seul) » dans Préférences > Sortie. Environ 1 jour ; essai réel sur les 3 OS (fenêtre cachée
  sur macOS/Linux) et recette moteur.

- **Piloter un deuxième ordinateur avec PowerPoint** (15/12, idée de Pierrick) : réfléchir à la
  façon de contrôler PowerPoint depuis CueStar quand il tourne sur un autre PC. Pistes à comparer :
  petit agent installé sur le 2e PC qui reçoit de l'OSC et pilote PowerPoint (COM/AppleScript :
  diapo suivante, précédente, aller à N, lancer/arrêter) ; ou simulation de touches ; image du 2e PC
  récupérée en NDI (cue « Source NDI », voir docs/EVOLUTIONS.md). À trancher avant de coder.

- **Intégration DMX** (15/12, idée de Pierrick) : réfléchir à du DMX piloté par les cues, par
  exemple un mode « salle de cinéma » : lumières éteintes puis vidéo lancée, et inversement à la
  fin. Pistes à comparer : cue de contrôle « Lumière » (scène ou niveaux de canaux, avec fondu)
  dans la cuelist ; sortie Art-Net / sACN depuis CueStar (réseau, sans matériel de plus) ou
  interface USB DMX ; ou envoi OSC vers une console ou un logiciel lumière existant (déjà
  prévu avec les cues de contrôle). À trancher : ordre et délai entre lumière et vidéo (lumière
  d'abord, vidéo après le fondu), et quoi faire à l'arrêt ou à l'erreur (rallumer).

## OldStar : plus de paramètres

- Décoder les captures des consoles du 15/12 (méthode : docs/tests/2026-12-15-consoles.md, outil
  tools/capture-consoles/ecoute.py) et étendre les ordres d'OldStar aux paramètres retenus.

## OldStar : DM3

- EQ des mix (4 bandes `Mix/PEQ/*`, HPF/LPF ON) et gain de préampli (`IO:Current/InCh/HAGain`,
  0–64 dB) : pas encore faits. Pas de commande 48 V. Étendre la liste fermée d'ordres.
- Vérifier sur la vraie DM3 le master et les groupes de mute.
