# Outils des mires de test de CueStar

Les mires générées (Préférences → Mires de test) sont des graphes **lavfi** que mpv calcule en
direct, à la taille et à la cadence de la sortie. Le code est dans
`apps/cuestar/src/mires.rs` (synchro et stéréo) et `apps/cuestar/src/protocol.rs`
(`PatternKind::lavfi` : barres SMPTE, mire animée, grille, couleurs).

## Principes

- **Pas de `drawtext`** : le FFmpeg de Homebrew embarqué sur Mac est compilé sans libfreetype et
  refuserait tout le graphe. Les chiffres sont des afficheurs 7 segments faits de `drawbox`
  (`segments`, `digit`, `number` dans `mires.rs`) : même rendu sur Mac, Windows et Linux.
- **Mire stéréo** : écran coupé en deux. Chaque moitié est calculée une fois, allumée (aplat
  vert, enceinte blanche) et éteinte ; la droite est le miroir (`hflip`) de la gauche. Les trois
  ondes sont de petites images posées par `overlay`, qui apparaissent l'une après l'autre à
  chaque seconde du côté qui joue.
- **Légèreté** : ce qui ne bouge pas est calculé une seule fois (`trim=end_frame=1` puis
  `loop`), y compris le décor `geq` (cadran, graduations, triangles). L'aiguille est une chaîne
  de petits disques déplacés par `overlay` (pas de `rotate`, qui coûtait un cœur à 60 i/s). Le
  flash n'est posé que sur l'image 0 de chaque seconde (`overlay` avec `enable`).
- **Son de la mire stéréo** : deux boucles embarquées (`apps/cuestar/assets/mires/`), lues par
  `amovie` (`asetpts=N/SR/TB` garde des temps continus d'une boucle à l'autre), mélangées et
  aiguillées gauche / droite / les deux par `aeval`. Elles sont écrites dans le cache de CueStar
  au premier usage (`asset_path`).

Coût mesuré (Mac Apple Silicon, 1080p) : synchro 25 i/s ≈ 17 % d'un cœur, 60 i/s ≈ 33 %,
stéréo ≈ 29 % (dont 24 % pour l'image).

## Voir et écouter une mire sans écran : `rendu-libmpv.py`

Rend un graphe lavfi par la libmpv livrée avec MediaStar (aucune installation) : images PNG
(`vo=image`) et son WAV (`ao=pcm`).

    python3 tools/mires/rendu-libmpv.py "<graphe>" /tmp/rendu 2

Pour obtenir le graphe exact produit par CueStar, l'écrire depuis un test (par exemple
`std::fs::write(..., mires::sync_graph(1920, 1080, 25))`). Avec ffmpeg installé, le test
`tests_mire::sync_graph_runs` (protocol.rs) vérifie que chaque graphe est accepté.

## Musique de la mire stéréo

Composée en une expression du temps (`music()` dans `mires.rs`, boucle de 32 s sur Do – La m –
Fa – Sol à 120 à la noire), rendue une fois dans `assets/mires/musique-stereo.m4a`. Après une
modification de `music()` (ffmpeg requis) :

    cargo test -p cuestar --lib regenerer_musique -- --ignored

## Voix de la mire stéréo

`assets/mires/voix-stereo.m4a` : piste de 24 s, « Son à gauche » à 0,2 s, « Son à droite » à
8,2 s, « Son à gauche et à droite » à 16,2 s. Voix « gilles » de Piper (modèle
`fr_FR-gilles-low`, données sous licence CC0). Pour la refaire :

1. Installer Piper dans un environnement isolé : `python3 -m venv piper-venv &&
   piper-venv/bin/pip install piper-tts`.
2. Télécharger `fr_FR-gilles-low.onnx` et `.onnx.json` depuis
   https://huggingface.co/rhasspy/piper-voices (dossier `fr/fr_FR/gilles/low`).
3. Générer chaque phrase : `echo "Son à gauche." | piper-venv/bin/piper -m
   fr_FR-gilles-low.onnx -f g0.wav` (de même g1, g2).
4. Les placer à 0,2 / 8,2 / 16,2 s dans 24 s de silence (16 kHz mono), puis compresser :
   `afconvert -f m4af -d aac -b 48000 voix.wav voix-stereo.m4a` (ou ffmpeg `-c:a aac`).

Autres voix françaises de Piper : siwis et mls (CC BY 4.0, citer la source), upmc (CC BY-SA) ;
tom est sous AGPL (à éviter).
