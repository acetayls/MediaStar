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

### pptStar : piloter PowerPoint sur un autre ordinateur

Idée de Pierrick (16/12/2026). Aujourd'hui la Présentation de CueStar ne lit que des PDF : les
animations et les transitions de PowerPoint sont perdues. **pptStar** serait une petite appli de
la suite, installée sur l'ordinateur qui a PowerPoint (le même PC que CueStar, ou un autre sur le
réseau), qui fait deux choses :

1. **Piloter PowerPoint** : ouvrir, lancer le diaporama, diapo suivante, précédente, aller à N,
   première, dernière, arrêter, et renvoyer l'état (diapo courante, total, en cours).
2. **Envoyer l'image du diaporama en NDI** vers CueStar : le diaporama du 2e PC arrive dans CueStar
   comme n'importe quel média, avec le cadrage, les fondus, le noir et le monitoring.

**Windows : COM PowerPoint.** La voie propre : les animations et transitions sont natives, et on
connaît la diapo courante. Appels `SlideShowWindow.View` (Next, Previous, GotoSlide),
`Presentations.Open`, `SlideShowSettings.Run`, en liaison tardive (`IDispatch`, crate `windows`),
dans un fil COM dédié. Il faut PowerPoint installé et une session interactive ; le choix de l'écran
du diaporama se fait avec `SlideShowSettings`.

**Sur Mac, COM n'existe pas** (c'est une technologie Windows). Il faudrait un pilote à part :
AppleScript vers PowerPoint pour Mac (dictionnaire limité, appels lents à mesurer, autorisation
« Automatisation » à donner dans Réglages Système), ou le même principe vers Keynote. À essayer
sur un Mac avant de promettre quoi que ce soit. Sans PowerPoint ni COM, le repli est la
simulation de touches (fenêtre au premier plan obligatoire, pas de retour d'état) ou l'export PDF
qui existe déjà.

**Réseau.** pptStar écoute de l'OSC, avec le serveur commun de `star-remote` (OSC, OSCQuery, mDNS) :
mêmes adresses que CueStar (`presentation/next|prev|first|last`) plus `goto` et le retour d'état.
Réseau privé voulu, pas d'authentification. Côté CueStar, un cue « Présentation distante » qui
envoie de l'OSC vers pptStar (champ optionnel du cue, comme le cue Texte), et les mêmes actions
pour Companion et le MIDI. Cela demande un émetteur OSC général dans `star-remote`, qui sert aussi
aux cues « OSC sortant » de la Cuelist façon QLab. Avec l'adresse `127.0.0.1`, pptStar couvre aussi
PowerPoint sur le même PC.

**Image en NDI.** pptStar capture la fenêtre du diaporama (Windows Graphics Capture ou capture
d'écran, ScreenCaptureKit sur Mac : pistes à vérifier) et l'envoie comme source NDI ; CueStar la
reçoit avec le cue **« Source NDI »** déjà décidé ci-dessus. Les deux idées se complètent : NDI
affiche, OSC pilote. NDI Tools doit être installé sur les deux ordinateurs, et il faut compter de
2 à 6 images de latence.

**Ordre conseillé** : (1) pptStar minimal sur Windows, COM et OSC, essayé en local ; (2) émetteur
OSC dans `star-remote` et cue « Présentation distante » ; (3) cue « Source NDI » puis capture et
envoi NDI par pptStar ; (4) Mac plus tard. Ordre de grandeur, à confirmer : 10 à 14 jours pour
pptStar, le cue et l'OSC, puis 5 à 8 jours pour le NDI en entrée de CueStar.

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
