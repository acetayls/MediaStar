# Évolutions possibles

Idées d'évolution de la suite MediaStar, surtout CueStar. Une idée réalisée passe dans le
CHANGELOG de l'appli et sort de ce fichier. Les points en attente plus courts restent dans
`TODO.md`.

Déjà réalisé et retiré d'ici : cue Texte et sortie NDI (CueStar 0.0.5), leurs adresses OSC
(0.0.6), découpage des gros fichiers (refactor, lots 1 à 7).

## Décidé, à faire (CueStar)

- **NDI en entrée** : un cue « Source NDI » (caméra, autre PC). mpv ne lit pas le NDI : les images
  sont reçues par CueStar et passées au moteur de sortie. Comme pour la sortie, la bibliothèque
  NDI n'est pas livrée : l'utilisateur installe NDI Tools.

## Plus tard

### Couche par-dessus l'image

Logo, habillage, PNG ou vidéo avec transparence (ProRes 4444, HAP Alpha) posé au-dessus du cue
qui passe, avec sa propre transition. Le moteur mélange déjà deux lecteurs pour les transitions.

### Cuelist façon QLab

- Cues de contrôle : attente (avant ou après un cue), envoi OSC ou MIDI (piloter JingleStar, une
  console), groupe qui lance plusieurs cues ensemble.
- Timecode LTC/MTC en entrée pour caler les cues sur une bande son.

### Sorties

- Deuxième sortie (deux écrans différents), à faire après la couche superposée.

## Hors cible

### CueStar de secours sur deux PC

Étude complète : `etude-spare/cuestar-spare.md` dans les fichiers du projet (11/12/2026).
Recommandation : un miroir main/backup façon QLab, par étapes utilisables seules.

1. Commande « aller au cue N à t secondes » et secours manuel à chaud (1 à 2 j).
2. Liaison main → backup en OSC/UDP (commandes + état 4 fois par seconde), battement de cœur,
   le backup suit et recale sa position, devient maître après environ 1 s sans nouvelles
   (3 à 4 j).
3. Companion qui envoie aux deux et montre qui est maître, pilotage d'une matrice vidéo en
   option (2 j).

Limites : pas de genlock, quelques images d'écart à la bascule (invisible avec un switch à frame
sync). Un média qui fait planter le main fera aussi planter le backup.

### Autres

DMX et lumière, timeline façon Millumin, interactivité (Kinect, capteurs).

### Lecture HAP accélérée

Les fichiers HAP sont faits pour que la carte graphique décompresse l'image (textures DXT) :
très légers pour le processeur, même en 4K ou à plusieurs. Aujourd'hui ffmpeg les décode sur le
processeur. Envoyer directement les textures à la carte graphique dans le moteur de sortie
(D3D11, OpenGL, et Metal sur macOS).
