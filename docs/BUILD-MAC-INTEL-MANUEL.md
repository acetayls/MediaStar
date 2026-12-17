# Construire MediaStar pour Mac Intel à la main (macOS 13 Ventura)

Pourquoi : le runner GitHub `macos-15-intel` produit un paquet qui exige **macOS 15** (ses
bibliothèques, MacPorts compris, sont compilées pour le 15). Un Mac de 2017 sous Ventura 13.7.8
compile avec une cible 13, donc le `.dmg` obtenu s'ouvre sur les Mac Intel restés en macOS 13.

Le `.dmg` s'envoie ensuite à la main sur la release GitHub (même nom que celui du CI, pour que la
mise à jour intégrée à MediaStar le trouve). À refaire à chaque version.

## 0. Une fois pour toutes sur le Mac

1. **Xcode 15.2 complet** (le port `mpv` de MacPorts refuse les seuls outils en ligne de commande,
   et Xcode 13 est trop ancien pour macOS 13) : télécharger `Xcode_15.2.xip` sur
   https://developer.apple.com/download/all/ (compte Apple gratuit), le mettre dans Applications,
   puis `sudo xcode-select -s /Applications/Xcode.app` et `sudo xcodebuild -license accept`.
   Xcode 15.2 est le plus récent qui tourne sous macOS 13.
2. **Rust** : `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`, puis ouvrir un
   nouveau terminal. Vérifier `rustc -vV` : `host: x86_64-apple-darwin`.
3. **MacPorts** (pas Homebrew : sur Ventura il n'a plus de paquets précompilés, tout se
   recompile pendant des heures) : installer le `.pkg` « Ventura » de https://www.macports.org/install.php,
   puis, dans un nouveau terminal :

   ```sh
   sudo port selfupdate
   sudo port install mpv mediainfolib dylibbundler
   port installed mpv mediainfolib
   ```

4. **GitHub CLI** : `sudo port install gh` (ou `brew`), puis `gh auth login` (compte avec droit
   d'écriture sur `acetayls/MediaStar`).
5. Cloner le dépôt : `git clone https://github.com/acetayls/MediaStar.git && cd MediaStar`.

Le premier `port install` peut compiler quelques paquets (plusieurs dizaines de minutes) ;
ensuite il est rapide.

## 1. Préparer la version

```sh
git checkout main && git pull
python3 tools/release.py check --tag mediastar-v0.0.6      # remplacer 0.0.6 par la version
```

Il doit répondre « versions, Cargo.lock et changelogs concordent ». Même commit que celui des
paquets Windows, Linux et Apple Silicon (celui du build GitHub) : `git rev-parse --short HEAD`
et comparer avec le commit du workflow `Build MediaStar`.

## 2. Compiler

```sh
export MACOSX_DEPLOYMENT_TARGET=13.0
export PATH=/opt/local/bin:/opt/local/sbin:$PATH
# libmediastar.dylib : tout le code, partagé par MediaStar et ses trois modules (comme le CI)
cargo rustc --release -p mediastar --lib --crate-type cdylib --target x86_64-apple-darwin
```

## 3. Fabriquer l'app et le `.dmg`

```sh
DEPS_PREFIX=/opt/local apps/mediastar/packaging/macos/bundle.sh x86_64-apple-darwin dist
```

Le script affiche `macOS minimum : 13.0` (la valeur la plus haute demandée par les
bibliothèques embarquées). **Si il affiche 14 ou plus**, ne pas continuer : une dylib a été
compilée pour une version plus récente (voir « Problèmes » plus bas).

Résultat : `dist/MediaStar-<version>-macos-intel.dmg` (nom à garder tel quel).

## 4. Vérifier avant d'envoyer

```sh
APP=dist/MediaStar.app
lipo -info "$APP/Contents/MacOS/mediastar"                      # x86_64
test -f "$APP/Contents/Frameworks/libmpv.2.dylib" && test -f "$APP/Contents/Frameworks/libmediainfo.0.dylib" && echo ok
! otool -L "$APP"/Contents/Frameworks/*.dylib | grep -E '/opt/homebrew|/usr/local/(opt|Cellar)|/opt/local' && echo "aucune dépendance externe"
for f in "$APP"/Contents/Frameworks/*.dylib "$APP/Contents/MacOS/mediastar"; do
  echo "$(vtool -show-build "$f" 2>/dev/null | awk '/minos/{print $2; exit}') $(basename $f)"
done | sort -V | tail -3                                         # le plus haut doit être 13.0
```

Puis **l'essayer pour de vrai** : ouvrir le `.dmg`, glisser MediaStar dans Applications,
clic droit → Ouvrir, lancer JingleStar, CueStar et OldStar, jouer un média dans CueStar. C'est le
seul moment où le build Intel est essayé sur une vraie machine.

## 5. Code source des bibliothèques (obligatoire, GPL)

libmpv et FFmpeg sont sous GPL : leur code source doit être téléchargeable au même endroit que le
paquet.

```sh
VERSION="$(grep -m1 '^version' apps/mediastar/Cargo.toml | cut -d'"' -f2)"
mkdir -p dist/sources
bash apps/cuestar/packaging/sources-tiers.sh macos macports \
  "dist/sources/MediaStar-$VERSION-sources-tiers-macos-intel.tar.xz"
```

Il peut être long (téléchargement des sources MacPorts). Une dépendance introuvable est notée
dans `MANQUANTS.txt` de l'archive : la lire, et la signaler si elle n'est pas vide.

## 6. Envoyer sur la release

La release `mediastar-v<version>` doit **déjà exister** (créée par le workflow `Build MediaStar` avec
le tag) : l'envoi ajoute les fichiers.

```sh
gh release view mediastar-v$VERSION --repo acetayls/MediaStar >/dev/null && echo "release trouvée"
gh release upload mediastar-v$VERSION \
  "dist/MediaStar-$VERSION-macos-intel.dmg" \
  "dist/sources/MediaStar-$VERSION-sources-tiers-macos-intel.tar.xz" \
  --repo acetayls/MediaStar
```

Pour remplacer un fichier déjà envoyé : ajouter `--clobber`.

Ensuite : vérifier sur la page de la release que les deux fichiers sont là, puis (sur le site,
branche `gh-pages`) que le lien « Mac Intel » vise bien ce nom et dire « macOS 13 minimum » pour
Intel (« macOS 15 minimum » pour Apple Silicon tant que ses bibliothèques sont en 15).

## 7. Côté dépôt (une seule fois)

À faire quand ce mode est adopté, dans un commit à part :

- retirer l'entrée `macos-15-intel` (matrice `target`, `arch`, `deps: macports`), l'étape
  « MacPorts, Mac Intel » et les options `macos-intel` des workflows `build-mediastar.yml` et
  `build-cuestar.yml`, pour que le CI ne construise plus qu'Apple Silicon ;
- garder `DEPS_PREFIX` dans `bundle.sh` et le mode `macports` de `sources-tiers.sh` : ils servent
  ici ;
- mettre dans les notes de release : « Mac Intel : construit à la main sur macOS 13 ».

## Problèmes possibles

- **« macOS minimum » plus haut que 13** : MacPorts a installé une dylib précompilée pour une
  version plus récente, ou une dépendance a été compilée avec une autre cible. Contrôler :
  `vtool -show-build /opt/local/lib/libmpv.2.dylib`. Remède : `sudo port -s upgrade --force mpv
  mediainfolib` (compile depuis les sources avec la cible de la machine), après
  `sudo port uninstall` des paquets en cause.
- **Architectures différentes** (« mediastar x86_64, libmpv arm64 ») : le Mac n'est pas Intel, ou
  MacPorts a été installé pour une autre architecture.
- **`dylibbundler` introuvable** : `export PATH=/opt/local/bin:$PATH` n'a pas été fait dans ce
  terminal.
- **`gh release upload` : release introuvable** : le workflow `Build MediaStar` n'a pas encore été
  lancé avec le tag. Cet envoi ne crée pas la release.
- **Signature** : sans compte Apple Developer, le script signe « ad hoc » et ajoute le fichier
  « LISEZ-MOI - Ouvrir MediaStar.txt » dans le `.dmg` (clic droit → Ouvrir). C'est la même chose
  que pour les autres `.dmg`.

## Garder la trace

Noter, à chaque version, dans le message de la release : la version de macOS et de MacPorts du
Mac de build (`sw_vers -productVersion`, `port version`) et le commit utilisé.
