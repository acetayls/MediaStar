# MediaStar

Un seul exécutable qui regroupe **JingleStar** (jingles, playlists), **CueStar** (diffusion
vidéo) et **OldStar** (télécommande web pour tablette). L'accueil lance chaque module dans son
propre processus ; on peut en ouvrir plusieurs. Les exe `jinglestar`, `cuestar` et `oldstar`
restent construits à part.

```bash
cargo run -p mediastar               # accueil
cargo run -p mediastar -- --jingle   # JingleStar directement
cargo run -p mediastar -- --cue      # CueStar directement
cargo run -p mediastar -- --old      # OldStar directement
```

## Mise à jour

`src/update.rs`. Au lancement de l'accueil (au plus toutes les 12 h tant qu'il n'y a rien de
nouveau, désactivable dans la fenêtre **Mise à jour**), MediaStar lit
`https://api.github.com/repos/acetayls/MediaStar/releases`. Seuls les tags `mediastar-vX.Y.Z`
comptent, sans brouillons ni préversions. S'il y a plus récent, le bouton **Version X
disponible** montre les notes de la release ; **Télécharger** prend le fichier de la plateforme
dans le dossier temporaire et vérifie sa taille et son SHA-256 (publiés par GitHub). Puis
**Quitter MediaStar et installer** : installeur Windows (droits d'administrateur, il ferme les
modules ouverts), `.dmg` ouvert sous macOS, AppImage posée à côté de l'ancienne et lancée sous
Linux. Une copie qui ne peut pas se remplacer (zip portable, build de développement) renvoie à
la page de la release.

Fichiers attendus, tels que les produit `build-mediastar.yml` (ne pas les renommer) :
`MediaStar-<version>-windows-x64-setup.exe`, `MediaStar-<version>-macos-apple-silicon.dmg`,
`MediaStar-<version>-macos-intel.dmg`, `MediaStar-<version>-linux-x86_64.AppImage`.

Essais contre le vrai GitHub : `cargo test -p mediastar -- --ignored` (recherche, puis
téléchargement de l'installeur Windows avec contrôle du SHA-256).

Fonction ASIO de JingleStar sous Windows : `--features asio` (voir `apps/jinglestar/README.md`).

## Ce qu'il faut à côté de l'exe

CueStar charge libmpv et MediaInfo à l'exécution ; il les cherche à côté de l'exe (puis dans
`mpv/`), donc à côté de `mediastar` exactement comme à côté de `cuestar`. Sans libmpv, la sortie
CueStar démarre sur la mire ; JingleStar n'a besoin de rien.

| Système | À poser à côté de l'exe | Comme dans |
|---|---|---|
| Windows | `libmpv-2.dll` (build « mpv-dev » de shinchiro) et `MediaInfo.dll` (DLL x64 de mediaarea.net) | `packaging/windows/package.ps1` |
| macOS | `libmpv.2.dylib` et `libmediainfo.0.dylib` (Homebrew) avec leurs dépendances, dans `MediaStar.app/Contents/Frameworks` (dylibbundler) | `packaging/macos/bundle.sh` |
| Linux | `libmpv.so.2` (0.38 ou plus, `build-libmpv.sh`) et `libmediainfo.so.0`, dans `../lib` de l'AppImage ou installées sur le système | `packaging/linux/appimage.sh` (libmpv : `apps/cuestar/packaging/linux/build-libmpv.sh`) |

Paquets : workflow `.github/workflows/build-mediastar.yml` (à la demande) : installeur et zip
portable Windows, un `.dmg` Apple Silicon et une AppImage Linux x86_64. Le `.dmg` Intel est construit à la main
(`docs/BUILD-MAC-INTEL-MANUEL.md`). Tant que l'app n'est pas
notarisée, le `.dmg` contient `LISEZ-MOI - Ouvrir MediaStar.txt` (passer Gatekeeper : clic
droit > Ouvrir, « Ouvrir quand même » sous macOS 15, ou `xattr -dr com.apple.quarantine`).
Licences livrées : celles de CueStar (`apps/cuestar/packaging/licences`) et `packaging/LICENCES.txt`.
Fichier de bureau Linux : `packaging/linux/mediastar.desktop`.

Icônes : `assets/icons` (ico, icns, png 1024, png 256 et png de fenêtre), rendues depuis les SVG
de `assets/logo` : `mediastar-icone-app.svg` pour les grandes tailles, `mediastar-icone-petite.svg`
pour l'icône de fenêtre et l'ICO de 16 à 64 px.
