#!/usr/bin/env bash
# Construit CueStar-<version>-linux-x86_64.AppImage, avec libmpv, libmediainfo et leurs dépendances.
# À lancer sur Linux après `cargo build --release -p cuestar` :
#   apps/cuestar/packaging/linux/appimage.sh dist
# Il faut libmediainfo installé (paquet libmediainfo0v5) et une libmpv 0.38 ou plus récente :
# celle compilée par build-libmpv.sh, donnée par LIBMPV=<chemin de libmpv.so.2> (à défaut, celle
# du système, trop ancienne sur Ubuntu 22.04 et 24.04). linuxdeploy est téléchargé s'il manque.
# Construire sur une distribution ancienne (Ubuntu 22.04) pour que l'AppImage tourne partout.
# Sortie NDI : libndi.so.6 et le contrat de licence du NDI SDK, copiés du NDI SDK for Linux
# (lib/x86_64-linux-gnu et dossier du SDK) dans ndi/ à la racine du dépôt (ou NDI_LIB=<chemin>) ;
# sans eux, l'AppImage est faite sans NDI.
set -euo pipefail

OUT="${1:-dist}"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"          # apps/cuestar
WORKSPACE="$(cd "$ROOT/../.." && pwd)"     # racine du dépôt MediaStar
VERSION="$(grep -m1 '^version' "$ROOT/Cargo.toml" | cut -d'"' -f2)"
BIN="$WORKSPACE/target/release/cuestar"
[ -x "$BIN" ] || { echo "Binaire introuvable : $BIN (lancer cargo build --release -p cuestar)"; exit 1; }

# libmpv chargé à l'exécution : linuxdeploy ne le voit pas, on le lui donne.
LIBMPV="${LIBMPV:-$(ldconfig -p | awk '/libmpv\.so\.[12] /{print $NF; exit}')}"
[ -n "$LIBMPV" ] && [ -f "$LIBMPV" ] || { echo "libmpv introuvable (lancer build-libmpv.sh et donner LIBMPV=…/libmpv.so.2)"; exit 1; }
LIBMPV="$(cd "$(dirname "$LIBMPV")" && pwd)/$(basename "$LIBMPV")"
echo "libmpv : $LIBMPV"
LIBMI="$(ldconfig -p | awk '/libmediainfo\.so\.0 /{print $NF; exit}')"
[ -n "$LIBMI" ] || { echo "libmediainfo introuvable (apt install libmediainfo0v5)"; exit 1; }
echo "libmediainfo : $LIBMI"

mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
TOOLS="$OUT/.outils"
mkdir -p "$TOOLS"
LINUXDEPLOY="$(command -v linuxdeploy-x86_64.AppImage || true)"
if [ -z "$LINUXDEPLOY" ]; then
  LINUXDEPLOY="$TOOLS/linuxdeploy-x86_64.AppImage"
  [ -x "$LINUXDEPLOY" ] || {
    curl -fsSL -o "$LINUXDEPLOY" https://github.com/linuxdeploy/linuxdeploy/releases/download/continuous/linuxdeploy-x86_64.AppImage
    chmod +x "$LINUXDEPLOY"
  }
fi
# Pas de FUSE dans les conteneurs ni sur les runners : l'AppImage de linuxdeploy s'extrait.
export APPIMAGE_EXTRACT_AND_RUN=1

APPDIR="$OUT/CueStar.AppDir"
rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/share/doc/cuestar/licences"
cp "$HERE/../licences/"* "$APPDIR/usr/share/doc/cuestar/licences/"
# Versions exactes de la libmpv compilée (mpv, FFmpeg, libplacebo…), à côté des licences.
if [ -f "$(dirname "$LIBMPV")/mpv-build.txt" ]; then
  cp "$(dirname "$LIBMPV")/mpv-build.txt" "$APPDIR/usr/share/doc/cuestar/licences/"
fi

# Bibliothèque NDI (facultative), avec son contrat de licence.
NDI_ARGS=()
NDI_LIB="${NDI_LIB:-$WORKSPACE/ndi/libndi.so.6}"
if [ -f "$NDI_LIB" ]; then
  NDI_DIR="$(dirname "$NDI_LIB")"
  if find "$NDI_DIR" -maxdepth 1 -type f \( -iname '*licen*' -o -iname '*eula*' \) | grep -q .; then
    # Sous le nom que CueStar cherche (libndi.so.6), même si le SDK la livre en libndi.so.6.x.y.
    mkdir -p "$APPDIR/usr/lib" "$APPDIR/usr/share/doc/cuestar/licences/NDI"
    cp -L "$NDI_LIB" "$APPDIR/usr/lib/libndi.so.6"
    find "$NDI_DIR" -maxdepth 1 -type f \( -iname '*licen*' -o -iname '*eula*' \) -exec cp {} "$APPDIR/usr/share/doc/cuestar/licences/NDI/" \;
    NDI_ARGS=(--library "$APPDIR/usr/lib/libndi.so.6")
    echo "NDI livré : $NDI_LIB"
  else
    echo "Bibliothèque NDI ignorée : contrat de licence du NDI SDK absent dans $NDI_DIR"
  fi
else
  echo "Pas de bibliothèque NDI ($NDI_LIB) : AppImage sans NDI"
fi

cd "$OUT"
LDAI_OUTPUT="CueStar-$VERSION-linux-x86_64.AppImage" \
LINUXDEPLOY_OUTPUT_VERSION="$VERSION" \
"$LINUXDEPLOY" --appdir "$APPDIR" \
  --executable "$BIN" \
  --library "$LIBMPV" \
  --library "$LIBMI" \
  "${NDI_ARGS[@]}" \
  --desktop-file "$HERE/cuestar.desktop" \
  --icon-file "$ROOT/assets/icons/cuestar-256.png" \
  --icon-filename cuestar \
  --output appimage
echo "Créé : $OUT/CueStar-$VERSION-linux-x86_64.AppImage"
