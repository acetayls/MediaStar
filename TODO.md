# À faire

Une ligne par idée ou travail en attente ; on la retire une fois faite.

## Général

- **Mac Intel** : compatible avec le macOS le plus ancien possible. Pistes : Rust accepte 10.12
  sur Intel ; wgpu/Metal demande environ 10.13 (sinon passer en glow) ; compiler les
  bibliothèques vidéo de CueStar avec un `MACOSX_DEPLOYMENT_TARGET` bas.
- **Licences livrées avec MediaStar** : `crates-rust.txt` ne liste que les crates de CueStar.
  Y ajouter celles de JingleStar, d'OldStar et de la mise à jour (ureq, rustls, ring,
  webpki-roots, sha2) : `apps/cuestar/packaging/licences-crates.py` à étendre à `mediastar`.
- **Capture de l'accueil** (`docs/captures/mediastar.png`) : à refaire, elle montre encore la
  tuile SweepStar.

## MediaStar : mise à jour

- Essayer de bout en bout avec une vraie release (installeur Windows, `.dmg`, AppImage) : le
  code est prêt et testé contre GitHub, mais jamais lancé avec une version plus récente publiée.

## JingleStar

- On ne peut pas changer les jingles de place.
- Module GO : notes par cue (texte affiché sous le cue en attente).
- Module GO : option « GO arrête les cues en cours » pour les enchaînements francs.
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
