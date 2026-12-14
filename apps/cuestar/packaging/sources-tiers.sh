#!/usr/bin/env bash
# Rassemble le code source des bibliothèques sous GPL/LGPL livrées dans les paquets CueStar et
# MediaStar (libmpv, FFmpeg et leurs dépendances), dans une archive publiée à côté des paquets
# sur la page de la release. C'est ce que demande la GPL (v3, art. 6 d) pour un programme
# distribué en téléchargement : donner accès au code source correspondant, au même endroit.
#
#   sources-tiers.sh linux   <mpv-build.txt> <AppDir>            <archive.tar.xz>
#   sources-tiers.sh windows <mpv-build.txt> <libmpv-2.dll>      <archive.tar.xz>
#   sources-tiers.sh macos   homebrew|macports                  <archive.tar.xz>
#
# linux   : sources exactes de la libmpv compilée par linux/build-libmpv.sh (commits relevés
#           dans mpv-build.txt), script de compilation, et sources Ubuntu des autres
#           bibliothèques copiées dans usr/lib de l'AppImage.
# windows : build de shinchiro (nom de l'archive dans mpv-build.txt) : mpv au commit du build,
#           FFmpeg au commit inscrit dans la DLL, scripts de mpv-winbuild-cmake à la date du build
#           et sources de chacune de ses dépendances à cette date (ou à la version qu'il fixe).
# macos   : sources Homebrew (ou MacPorts sur Mac Intel) de mpv, libmediainfo et de toutes leurs
#           dépendances installées.
# Une dépendance introuvable n'arrête pas l'archive : elle est notée dans MANQUANTS.txt.
set -uo pipefail

OS="${1:?linux|windows|macos}"
HERE="$(cd "$(dirname "$0")" && pwd)"
WORK="$(mktemp -d)"
SRC="$WORK/sources"
mkdir -p "$SRC"
MANQUE="$SRC/MANQUANTS.txt"
: > "$MANQUE"

# Copie d'un dépôt git à un commit (ou un tag), sans l'historique, sous-modules compris.
git_at() { # nom url ref
  local nom="$1" url="$2" ref="$3" d="$WORK/git/$1"
  echo "== $nom @ $ref"
  rm -rf "$d"
  if git clone -q --filter=blob:none --no-checkout "$url" "$d" \
    && git -C "$d" -c advice.detachedHead=false checkout -q "$ref" \
    && git -C "$d" submodule -q update --init --recursive --depth 1; then
    mkdir -p "$SRC/$nom"
    tar -C "$d" --exclude=.git -cf - . | tar -C "$SRC/$nom" -xf -
    echo "$nom : $url @ $(git -C "$d" rev-parse HEAD)" >> "$SRC/VERSIONS.txt"
  else
    echo "$nom : $url @ $ref" >> "$MANQUE"
  fi
  rm -rf "$d"
}

# Dernier commit d'un dépôt avant une date (AAAA-MM-JJ, fin de journée), sur une branche donnée
# (par défaut celle du dépôt) ; un tag est rendu tel quel.
rev_before() { # url date [branche ou tag]
  local d="$WORK/rev" ref="${3:-HEAD}"
  rm -rf "$d"
  git clone -q --filter=blob:none --no-checkout "$1" "$d" 2>/dev/null || return 1
  if [ "$ref" != HEAD ] && ! git -C "$d" rev-parse -q --verify "refs/remotes/origin/$ref" >/dev/null; then
    echo "$ref"; return 0
  fi
  [ "$ref" = HEAD ] || ref="origin/$ref"
  git -C "$d" rev-list -1 --before="$2 23:59:59" "$ref"
}

case "$OS" in
linux)
  INFO="${2:?mpv-build.txt}"; APPDIR="${3:?AppDir}"; OUT="${4:?archive}"
  cp "$INFO" "$SRC/"
  cp "$HERE/linux/build-libmpv.sh" "$SRC/"
  hash_of() { grep -m1 "^$1" "$INFO" | grep -oE '[0-9a-f]{40}' | head -1; }
  ref_of() { grep -m1 "^$1" "$INFO" | sed 's/^[^:]*: *//' | cut -d' ' -f1; }
  git_at mpv-build https://github.com/mpv-player/mpv-build.git master
  git_at mpv https://github.com/mpv-player/mpv.git "$(hash_of mpv)"
  git_at ffmpeg https://github.com/FFmpeg/FFmpeg.git "$(hash_of ffmpeg)"
  git_at libplacebo https://code.videolan.org/videolan/libplacebo.git "$(hash_of libplacebo)"
  git_at libass https://github.com/libass/libass.git "$(hash_of libass)"
  git_at dav1d https://code.videolan.org/videolan/dav1d.git "$(ref_of dav1d)"
  git_at nv-codec-headers https://github.com/FFmpeg/nv-codec-headers.git "$(ref_of nv-codec-headers)"
  # Autres bibliothèques de l'AppImage : sources des paquets Ubuntu dont elles viennent.
  sudo sed -i 's/^# *deb-src/deb-src/' /etc/apt/sources.list 2>/dev/null
  grep -q '^deb-src' /etc/apt/sources.list || sed 's/^deb /deb-src /' /etc/apt/sources.list \
    | sudo tee /etc/apt/sources.list.d/sources-tiers.list >/dev/null
  sudo apt-get update -qq
  mkdir -p "$SRC/ubuntu"
  for f in "$APPDIR"/usr/lib/*.so*; do
    b="$(basename "$f")"
    case "$b" in libmpv.so*) continue ;; esac
    p="$(dpkg -S "*/$b" 2>/dev/null | head -1 | cut -d: -f1)"
    [ -n "$p" ] || { echo "$b : paquet Ubuntu inconnu" >> "$MANQUE"; continue; }
    s="$(dpkg-query -W -f='${source:Package}' "$p" 2>/dev/null)"
    echo "$b : $p (source $s)" >> "$SRC/ubuntu/PAQUETS.txt"
    echo "$s"
  done | sort -u | while read -r s; do
    (cd "$SRC/ubuntu" && apt-get source -qq --download-only "$s") || echo "ubuntu $s" >> "$MANQUE"
  done
  ;;
windows)
  INFO="${2:?mpv-build.txt}"; DLL="${3:?libmpv-2.dll}"; OUT="${4:?archive}"
  NAME="$(head -1 "$INFO" | tr -d '\r')"          # mpv-dev-x86_64-20251102-git-abc1234.7z
  cp "$INFO" "$SRC/"
  DATE="$(echo "$NAME" | grep -oE '20[0-9]{6}' | head -1)"
  if [ -n "$DATE" ]; then DATE="${DATE:0:4}-${DATE:4:2}-${DATE:6:2}"; else DATE="$(date +%F)"; fi
  MPV="$(echo "$NAME" | sed -nE 's/.*-git-([0-9a-f]+).*/\1/p')"
  # Sinon, le commit de mpv inscrit dans la DLL (« mpv v0.42.0-3-g902818753 »).
  [ -n "$MPV" ] || MPV="$(grep -a -m1 -oE 'mpv v[0-9.]+-[0-9]+-g[0-9a-f]+' | sed 's/.*-g//')"
  [ -n "$MPV" ] || MPV="$(grep -a -m1 -oE 'mpv v[0-9.]+' | sed 's/^mpv //')"
  FF="$(grep -a -m1 -oE '\bN-[0-9]+-g[0-9a-f]{7,}' | sed 's/.*-g//')"
  echo "Build : $NAME (date $DATE, mpv $MPV, FFmpeg $FF)" | tee "$SRC/LISEZ-MOI-build.txt"
  WB=https://github.com/shinchiro/mpv-winbuild-cmake.git
  git_at mpv-winbuild-cmake "$WB" "$(rev_before "$WB" "$DATE")"
  git_at mpv https://github.com/mpv-player/mpv.git "$MPV"
  if [ -n "$FF" ]; then
    git_at ffmpeg https://github.com/FFmpeg/FFmpeg.git "$FF"
  else
    echo "ffmpeg : commit introuvable dans la DLL" >> "$MANQUE"
  fi
  # Chaque dépendance de mpv-winbuild-cmake : version fixée (GIT_TAG) ou état à la date du build.
  for f in "$SRC"/mpv-winbuild-cmake/packages/*.cmake; do
    nom="$(basename "$f" .cmake)"
    case "$nom" in mpv|ffmpeg) continue ;; esac
    url="$(grep -m1 -oE 'GIT_REPOSITORY +[^ )]+' "$f" | awk '{print $2}')"
    if [ -z "$url" ]; then
      # Archive téléchargée (URL) : copiée telle quelle.
      u="$(grep -m1 -oE 'URL +https?://[^ )]+' "$f" | awk '{print $2}')"
      [ -n "$u" ] || continue
      mkdir -p "$SRC/$nom"
      curl -fsSL -o "$SRC/$nom/$(basename "$u")" "$u" || echo "$nom : $u" >> "$MANQUE"
      continue
    fi
    tag="$(grep -m1 -oE 'GIT_TAG +[^ )]+' "$f" | awk '{print $2}')"
    [ "${tag#\$}" = "$tag" ] || tag=""          # variable CMake : branche par défaut
    r="$(rev_before "$url" "$DATE" "${tag:-HEAD}")" && [ -n "$r" ] && git_at "$nom" "$url" "$r" \
      || echo "$nom : $url ${tag:+($tag) }avant $DATE" >> "$MANQUE"
  done
  ;;
macos)
  MODE="${2:?homebrew|macports}"; OUT="${3:?archive}"
  if [ "$MODE" = macports ]; then
    PORT=/opt/local/bin/port
    PORTS="$( { echo mpv; echo mediainfolib; $PORT -q rdeps --no-build mpv mediainfolib; } \
      | awk '{print $1}' | sort -u)"
    $PORT installed $PORTS > "$SRC/VERSIONS.txt" 2>&1
    for p in $PORTS; do
      sudo $PORT -N -q fetch "$p" || echo "macports $p" >> "$MANQUE"
    done
    cp -R /opt/local/var/macports/distfiles "$SRC/macports-distfiles"
    mkdir -p "$SRC/macports-portfiles"
    for p in $PORTS; do
      d="$($PORT -q dir "$p" 2>/dev/null)" && [ -n "$d" ] && cp -R "$d" "$SRC/macports-portfiles/$p"
    done
  else
    FORMULES="$( { echo mpv; echo libmediainfo; brew deps --installed mpv libmediainfo; } \
      | tr ' ' '\n' | grep -v ':$' | sed '/^$/d' | sort -u)"
    brew list --versions $FORMULES > "$SRC/VERSIONS.txt"
    mkdir -p "$SRC/homebrew" "$SRC/homebrew-formules"
    for f in $FORMULES; do
      if brew fetch -q --build-from-source "$f" >/dev/null 2>&1; then
        cp "$(brew --cache --build-from-source "$f")" "$SRC/homebrew/"
      else
        echo "homebrew $f" >> "$MANQUE"
      fi
      brew cat "$f" > "$SRC/homebrew-formules/$f.rb" 2>/dev/null
    done
  fi
  ;;
*) echo "système inconnu : $OS"; exit 2 ;;
esac

cat > "$SRC/LISEZ-MOI.txt" <<TXT
Code source des bibliothèques libres livrées avec CueStar / MediaStar ($OS)
Source code of the free libraries shipped with CueStar / MediaStar ($OS)

Voir licences/TIERS.txt dans le paquet. VERSIONS.txt donne la version ou le commit de chaque
composant ; MANQUANTS.txt ce qui n'a pas pu être récupéré automatiquement (à demander sur
https://github.com/acetayls/mediastar/issues). Généré par apps/cuestar/packaging/sources-tiers.sh.
TXT

mkdir -p "$(dirname "$OUT")"
tar -C "$WORK" -cJf "$OUT" sources
echo "Archive : $OUT ($(du -h "$OUT" | cut -f1))"
[ -s "$MANQUE" ] && { echo "Manquants :"; cat "$MANQUE"; }
rm -rf "$WORK"
# GitHub refuse les fichiers de plus de 2 Gio dans une release : découper si besoin.
if [ "$(wc -c < "$OUT")" -gt 2000000000 ]; then
  split -b 1900m -d "$OUT" "$OUT.part"
  rm "$OUT"
  echo "Découpée en $(ls "$OUT".part* | wc -l) morceaux (cat $(basename "$OUT").part* > $(basename "$OUT"))"
fi
exit 0
