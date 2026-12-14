# Développer MediaStar

Les applications de la suite et leurs briques communes, dans un seul dépôt (workspace Cargo).

| Dossier | Contenu | Releases |
| --- | --- | --- |
| [`apps/jinglestar`](../apps/jinglestar) | JingleStar, lecteur de jingles et de playlists multi-sorties | tags `jinglestar-vX.Y.Z` |
| [`apps/cuestar`](../apps/cuestar) | CueStar, diffusion vidéo sur écran de sortie | tags `cuestar-vX.Y.Z` |
| [`apps/oldstar`](../apps/oldstar) | OldStar, télécommande web pour vieilles tablettes | dans MediaStar |
| [`apps/mediastar`](../apps/mediastar) | MediaStar, l'exécutable qui regroupe les trois | tags `mediastar-vX.Y.Z` |
| [`companion/mediastar`](../companion/mediastar) | Module Bitfocus Companion (Node.js) pour JingleStar et CueStar | suit MediaStar |
| [`crates/star-core`](../crates/star-core) | Sans interface : chemins de l'appli, journal, enregistrement sûr des projets et de la session, préférences, langue, EQ, réglages de son | aucune, suit le dépôt |
| [`crates/star-ui`](../crates/star-ui) | Interface egui : thème, barre du haut, widgets, aide, EQ, éditeur de son, panneau Texte, boîtes de fichiers | aucune, suit le dépôt |
| [`crates/star-remote`](../crates/star-remote) | Télécommandes : MIDI, consoles Yamaha et Midas, correspondances et mode apprendre, serveur OSC / OSCQuery / mDNS ; option `ui` pour la fenêtre Télécommandes | aucune, suit le dépôt |
| [`crates/star-pdf`](../crates/star-pdf) | Rendu des PDF en images, pour le module Présentation de CueStar | aucune, suit le dépôt |
| [`crates/star-build`](../crates/star-build) | `build.rs` commun : version git, date, icône Windows | aucune, suit le dépôt |

Les crates communes ne connaissent pas les applis : chaque appli garde ses adresses OSC, ses
actions et le format de ses fichiers, que des tests de format (`tests/fixtures`) protègent.
Chaque appli est aussi une bibliothèque (`run`, `VERSION`) que l'exécutable MediaStar lance
dans un processus par module ; les exécutables séparés restent construits.

Seuls les tags `mediastar-vX.Y.Z` restent : les anciens tags de JingleStar (`v0.1.x`,
`jinglestar-v0.1.x`), numérotés au-dessus de MediaStar, ont été supprimés le 05/12/2026, et
`cuestar-v0.0.1` (CueStar seul, avant MediaStar) le 06/12/2026.

SweepStar (mesure acoustique) a quitté la suite après MediaStar 0.0.3 : il vit dans son propre
dépôt, `acetayls/SweepStar`, avec son moteur de mesure (`star-measure`). Il y utilise
`star-core`, `star-ui` et `star-build` en dépendance git, figées sur un commit de ce dépôt :
garder leur API stable, ou mettre à jour SweepStar en même temps.

## Construire

Installer Rust : <https://rustup.rs> (Windows : avec les « Build Tools for Visual Studio » C++ ;
Linux : `sudo apt install libasound2-dev libxkbcommon-dev libgtk-3-dev`).

```sh
cargo run --release -p mediastar
cargo run --release -p jinglestar
cargo run --release -p cuestar
cargo run --release -p oldstar
cargo test --workspace
```

Tests comme sur un ordinateur réglé en français (virgule décimale), pour vérifier que projets,
préférences et réglages OSC s'écrivent et se relisent à l'identique quelle que soit la langue
du système (Linux, macOS ; Linux : `sudo locale-gen fr_FR.UTF-8` une fois) :

```sh
tools/essai-locale/tests-fr.sh
```

Toutes les applications partagent la même version d'egui, fixée dans le `Cargo.toml` racine
(`[workspace.dependencies]`). CueStar charge libmpv et MediaInfo à l'exécution : voir
[`apps/cuestar/README.md`](../apps/cuestar/README.md) et
[`apps/mediastar/README.md`](../apps/mediastar/README.md). ASIO sous Windows et autres
détails : [`apps/jinglestar/README.md`](../apps/jinglestar/README.md).

## Publier une version

La suite sort d'un bloc, sous le tag `mediastar-vX.Y.Z`. Pour synchroniser les numéros de version
des quatre applications et du module Companion, puis mettre à jour `Cargo.lock` sans toucher aux
versions des dépendances :

```sh
python tools/release.py sync-suite X.Y.Z
```

Pour une release séparée de JingleStar ou CueStar, synchroniser seulement l'application :

```sh
python tools/release.py sync-app jinglestar X.Y.Z
python tools/release.py sync-app cuestar X.Y.Z
```

Mettre ensuite à jour les sections correspondantes des `CHANGELOG.md`, committer et pousser.
Avant de construire ou publier, le workflow vérifie automatiquement que le tag, les manifests,
`Cargo.lock` et les entrées de changelog concordent. Les workflows de release restent déclenchés
à la demande ; `build-mediastar.yml` crée la release suite et les paquets (Windows, macOS, Linux,
Companion).

La mise à jour intégrée à MediaStar suit ces tags et attend les noms de fichiers produits par ce
workflow : voir [`apps/mediastar/README.md`](../apps/mediastar/README.md#mise-à-jour). Une release
publiée est proposée à tous les utilisateurs : ne pas publier de version non essayée.

Pour essayer la mise à jour sans rien publier : compiler MediaStar avec une version plus ancienne
que la dernière release (`version` de `apps/mediastar/Cargo.toml`, dans un worktree jetable), et
poser l'exe dans un dossier avec une copie de `unins000.exe` (sans lui, MediaStar ne propose que
la page de la release). Lancé de là, il trouve la release publiée, vérifie l'empreinte et lance
l'installeur, qui remet la version publiée dans `Program Files`. « Vérifier maintenant » passe
outre le délai de 12 h.

`release.toml` (cargo-release) sert aux versions séparées de JingleStar et CueStar (tags
`jinglestar-v…`, `cuestar-v…`, workflows `build.yml` et `build-cuestar.yml`) ; il pousse commit
et tag (`push = true`).

## Conventions

- Messages de commit préfixés par l'appli : `JingleStar : …`, `CueStar : …`, `MediaStar : …`.
- Chaque appli tient son `CHANGELOG.md`, écrit pour l'utilisateur ; le `CHANGELOG.md` racine
  résume chaque version de MediaStar.
- Les idées et travaux à venir sont dans [`TODO.md`](../TODO.md) ; on retire une ligne une fois faite.
