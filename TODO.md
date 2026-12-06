# À faire

Une ligne par idée ou travail en attente ; on la retire une fois faite.

## Général

- **Mac Intel** : compatible avec le macOS le plus ancien possible. Pistes : Rust accepte 10.12
  sur Intel ; wgpu/Metal demande environ 10.13 (sinon passer en glow) ; compiler les
  bibliothèques vidéo de CueStar avec un `MACOSX_DEPLOYMENT_TARGET` bas.

## MediaStar : mise à jour

- Essayer de bout en bout le `.dmg` (macOS) et l'AppImage (Linux). Windows essayé le 6 décembre
  2026 (copie « 0.0.3 » mise à jour vers la 0.0.4 publiée, voir docs/DEVELOPPEMENT.md).

## JingleStar

- À vérifier sur le vrai matériel :
  - console QL5 : écoute stricte (aucun octet envoyé), touches ON, faders et rappels de scène ;
  - un fader de console à 0 dB donne bien 0 dB dans JingleStar ;
  - rendu ASIO 24 bits (Windows, `--features asio`) : bit-transparence à 0 dB, pas de craquements
    avec un petit buffer ;
  - latence ressentie du GO et des jingles sur une vraie carte son ;
  - glisser-déposer sous Windows et macOS (position du curseur lue par GetCursorPos et CoreGraphics).

## OldStar : DM3

- EQ des mix (4 bandes `Mix/PEQ/*`, HPF/LPF ON) et gain de préampli (`IO:Current/InCh/HAGain`,
  0–64 dB) : pas encore faits. Pas de commande 48 V. Étendre la liste fermée d'ordres.
- Vérifier sur la vraie DM3 le master et les groupes de mute.
