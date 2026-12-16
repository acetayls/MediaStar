# Banc d'affichage CueStar sur macOS

Compare, avec le même média et sur le même écran, toutes les façons envisagées de mettre à l'écran
les images de mpv, et mesure ce que chacune coûte à `WindowServer` et au lecteur, et si la lecture
reste juste. Il sert à décider du chemin d'affichage de CueStar sur Mac (voir
`docs/REPRISE-cuestar-mac.md`).

Deux familles de variantes :

- **`cs-…` : CueStar réel** (`cuestar --output`, le moteur de sortie piloté comme par la régie),
  avec ses variables d'essai : ancien chemin, couche avec ou sans saut des images répétées, fil
  principal, `glFinish`, espace colorimétrique, synchro sur le son, interpolation, secours.
- **`p-…` : prototype** `proto/proto.swift`. mpv y rend en OpenGL dans une IOSurface, comme
  dans CueStar, sans la passe de composition. Seule change la présentation : `CALayer` (chemin
  actuel), `CAMetalLayer` (Metal) ou `AVSampleBufferDisplayLayer`, chacune calée sur l'écran
  (CVDisplayLink, images répétées sautées) ou sur le son. `p-avplayer` lit le fichier avec
  AVFoundation, sans mpv : c'est le plancher de ce que macOS sait faire.

## Préparer

```sh
cargo build --release -p cuestar
ln -sfn /Applications/MediaStar.app/Contents/Frameworks target/Frameworks   # libmpv du MediaStar installé
tools/banc-mac/build.sh                                                      # prototype (swiftc, sans Xcode)
```

## Lancer

```sh
python3 tools/banc-mac/banc.py                     # toutes les variantes, 2 médias, ~20 min
python3 tools/banc-mac/banc.py --liste
python3 tools/banc-mac/banc.py --variantes repos,cs-couche,p-metal --duree 30 --repetitions 3
python3 tools/banc-mac/banc.py --medias "~/Desktop/TestCuestar/MEDIAS/TROPHEES/*fhd*.mp4"
```

L'écran de sortie est le premier écran qui n'est pas celui du Mac. **Ne pas toucher au Mac
pendant les mesures** : tout ce qui bouge à l'écran compte dans `WindowServer`.

Résultats dans `tools/banc-mac/resultats/<date>/` : `rapport.md` (un tableau par média),
`mesures.jsonl` (chaque essai) et le journal de chaque essai (`CUESTAR_DEBUG` pour CueStar,
une ligne par seconde pour le prototype).

## Ce qui est mesuré

| Colonne | Source |
| --- | --- |
| WindowServer / Lecteur GPU % | `accumulatedGPUTime` des clients du pilote graphique (`ioreg -c AGXDeviceUserClient`), par processus : la colonne « % GPU » du Moniteur d'activité |
| WindowServer / Lecteur CPU % | temps CPU de `ps`, en % d'un cœur |
| GPU total % | `Device Utilization %` d'`ioreg` (tout le GPU) |
| Affichées/s, sautées/s | statistiques du lecteur (`CUESTAR_DEBUG` ou prototype) |
| Pertes, retards | `frame-drop-count`, `vo-delayed-frame-count` de mpv pendant la mesure |
| Vitesse | avance du média / temps écoulé : 1,000 attendu, l'écart montre une lecture trop rapide ou trop lente |

Le prototype lance seul ses propres essais :

```sh
tools/banc-mac/build/proto --media=<fichier> --mode=metal --sync=vsync --skip=1 --secs=20
```
