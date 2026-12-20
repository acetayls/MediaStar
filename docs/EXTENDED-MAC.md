# Essayer pptStar et CueStar Extended sur Mac

Rien de tout cela n'a encore tourné sur un Mac : seule la compilation pour macOS est vérifiée
(`cargo check --target aarch64-apple-darwin`). Cette page sert de feuille d'essai.

## Obtenir les programmes

**Compiler sur le Mac** (Rust : <https://rustup.rs>, puis `brew install mpv libmediainfo`) :

```sh
git clone <dépôt> && cd MediaStar && git checkout extended
cargo run --release -p pptstar -- --check
cargo run --release -p cuestar-extended
```

**Ou** lancer le workflow « Build Extended (macOS) » (Actions, à la main) et télécharger
l'artefact `extended-macos-arm64` (Apple Silicon ; Mac Intel : compiler sur place). Les binaires
ne sont pas signés : `xattr -d com.apple.quarantine pptstar cuestar-extended` avant de les lancer.

## Réglages à accorder

- **NDI** : installer NDI Tools (ndi.video) ; pptStar cherche `libndi.dylib` dans les plugins de
  NDI Tools et dans le NDI SDK.
- **Enregistrement de l'écran** : Réglages Système > Confidentialité et sécurité > Enregistrement
  de l'écran, cocher le Terminal (ou l'appli qui lance pptStar). Sans cela, la capture ne montre
  que le fond d'écran.
- **Automatisation** : la première commande demande d'autoriser le Terminal à piloter
  « Microsoft PowerPoint » ; accepter.

## Feuille d'essai pptStar

1. `pptstar --check` : trois lignes (NDI, capture de l'écran, PowerPoint). Les trois doivent être
   « OK » ; noter ce qui ne l'est pas. PowerPoint doit être lancé, avec une présentation ouverte.
2. `pptstar --list-monitors` puis `pptstar --monitor 0` : dans NDI Studio Monitor (NDI Tools), la
   source « pptStar » doit apparaître et montrer l'écran choisi.
3. Envoyer de l'OSC (Companion, ou `oscsend` : `brew install liblo`) vers le port 9100 :
   `/pptstar/open "/chemin/vers/fichier.pptx"`, `/pptstar/start`, `/pptstar/next`, `/pptstar/prev`,
   `/pptstar/goto 3`, `/pptstar/stop`. Le Terminal affiche chaque commande reçue et les erreurs
   de PowerPoint.
4. Les noms des commandes AppleScript (`go to next slide`, `run slide show`, `exit slide show`…)
   viennent du dictionnaire de PowerPoint et sont **à vérifier** : si l'une échoue, le message
   d'erreur de PowerPoint s'affiche ; le noter. Script de la commande dans `src/ppt/mac.rs`.
5. Animations : sur une diapo animée, `next` doit jouer l'étape suivante avant de changer de diapo.

## À savoir

- La capture lit l'écran entier (`CGDisplayCreateImage`, déprécié par Apple mais présent) ; sur
  un écran Retina l'image NDI a la taille en pixels réels. Si la capture est trop lente ou
  refusée par une version récente de macOS, la suite est ScreenCaptureKit.
- PowerPoint pour Mac ne permet pas de choisir l'écran du diaporama par script : pptStar le laisse
  où PowerPoint le met (Diaporama > Configurer le diaporama). Choisir l'écran à capturer avec
  `--monitor`.
- CueStar Extended utilise pour l'instant le même code que CueStar (copie, 0.0.1). Mêmes réserves
  que CueStar sur Mac.
