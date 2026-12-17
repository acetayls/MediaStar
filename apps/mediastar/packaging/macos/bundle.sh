#!/usr/bin/env bash
# Construit MediaStar.app (avec libmpv et ses dépendances) et MediaStar-<version>-macos-<arch>.dmg.
# À lancer sur macOS, depuis n'importe où, après
#   cargo rustc --release -p mediastar --lib --crate-type cdylib --target <cible>
# (libmediastar.dylib : tout le code, partagé par MediaStar et les trois modules ; chaque paquet
# n'a qu'un lanceur de quelques Ko, voir launcher.c) :
#   apps/mediastar/packaging/macos/bundle.sh aarch64-apple-darwin dist
#
# libmpv et libmediainfo viennent de Homebrew (`brew install mpv libmediainfo dylibbundler`),
# ou d'un autre préfixe donné par DEPS_PREFIX (MacPorts sur Mac Intel :
# `sudo port install mpv mediainfolib dylibbundler`, DEPS_PREFIX=/opt/local) :
# ils sont copiés dans Contents/Frameworks avec toutes leurs
# bibliothèques, chemins réécrits en @loader_path.
#
# Signature et notarisation, si ces variables sont définies (sinon signature ad hoc,
# et Gatekeeper demande une confirmation au premier lancement) :
# (création du compte, du certificat et des secrets GitHub : voir apps/cuestar/packaging/macos/SIGNATURE.md)
#   MACOS_SIGN_IDENTITY   « Developer ID Application: … (TEAMID) », certificat dans le trousseau
#   APPLE_ID, APPLE_TEAM_ID, APPLE_APP_PASSWORD   compte développeur et mot de passe d'app,
#                         pour notariser le .dmg avec notarytool
set -euo pipefail

TARGET="${1:-aarch64-apple-darwin}"
OUT="${2:-dist}"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"          # apps/mediastar
WORKSPACE="$(cd "$ROOT/../.." && pwd)"     # racine du dépôt MediaStar (dossier target/)
VERSION="$(grep -m1 '^version' "$ROOT/Cargo.toml" | cut -d'"' -f2)"
case "$TARGET" in
  x86_64-*) ARCH=intel ;;
  aarch64-*) ARCH=apple-silicon ;;
  *) ARCH="$TARGET" ;;
esac

BIN="$WORKSPACE/target/$TARGET/release/libmediastar.dylib"
[ -f "$BIN" ] || BIN="$WORKSPACE/target/release/libmediastar.dylib"
[ -f "$BIN" ] || { echo "libmediastar.dylib introuvable (lancer cargo rustc --release -p mediastar --lib --crate-type cdylib --target $TARGET)"; exit 1; }

if [ -n "${DEPS_PREFIX:-}" ]; then
  # Homebrew ne fournit plus de paquets compilés pour les Mac Intel : MacPorts, par exemple.
  BREW="$DEPS_PREFIX"
  LIBMPV="$DEPS_PREFIX/lib/libmpv.2.dylib"
  LIBMI="$DEPS_PREFIX/lib/libmediainfo.0.dylib"
else
  BREW="$(brew --prefix)"
  LIBMPV="$(brew --prefix mpv)/lib/libmpv.2.dylib"
  LIBMI="$(brew --prefix libmediainfo)/lib/libmediainfo.0.dylib"
fi
[ -f "$LIBMPV" ] || { echo "libmpv introuvable : $LIBMPV (brew install mpv)"; exit 1; }
[ -f "$LIBMI" ] || { echo "libmediainfo introuvable : $LIBMI (brew install libmediainfo)"; exit 1; }
command -v dylibbundler >/dev/null || { echo "dylibbundler absent (brew install dylibbundler)"; exit 1; }

# L'architecture de libmpv doit être celle de MediaStar (Homebrew ne fournit que celle de la machine).
BIN_ARCH="$(lipo -archs "$BIN")"
MPV_ARCH="$(lipo -archs "$LIBMPV")"
[ "$BIN_ARCH" = "$MPV_ARCH" ] || { echo "Architectures différentes : mediastar $BIN_ARCH, libmpv $MPV_ARCH"; exit 1; }

mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
APP="$OUT/MediaStar.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$APP/Contents/Frameworks"
cp "$ROOT/assets/icons/mediastar.icns" "$APP/Contents/Resources/MediaStar.icns"
printf 'APPL????' > "$APP/Contents/PkgInfo"
mkdir -p "$APP/Contents/Resources/licences"
cp "$WORKSPACE/apps/cuestar/packaging/licences/"* "$APP/Contents/Resources/licences/"
cp "$HERE/../LICENCES.txt" "$APP/Contents/Resources/licences/"

# libmediastar, libmpv, libmediainfo et leurs dépendances dans Contents/Frameworks
FW="$APP/Contents/Frameworks"
cp "$BIN" "$FW/libmediastar.dylib"
chmod u+w "$FW/libmediastar.dylib"
install_name_tool -id "@rpath/libmediastar.dylib" "$FW/libmediastar.dylib"
for f in "$LIBMPV" "$LIBMI"; do
  n="$(basename "$f")"
  cp "$f" "$FW/$n"
  chmod u+w "$FW/$n"
  install_name_tool -id "@rpath/$n" "$FW/$n"
done
dylibbundler --overwrite-files --bundle-deps --no-codesign \
  --fix-file "$FW/libmpv.2.dylib" \
  --fix-file "$FW/libmediainfo.0.dylib" \
  --dest-dir "$FW" --install-path "@loader_path/" \
  --search-path "$BREW/lib"
# Aucune dépendance ne doit encore pointer vers Homebrew (ni MacPorts).
if otool -L "$FW"/*.dylib | grep -E "^\s+($BREW|/usr/local/(opt|Cellar)|/opt/homebrew|/opt/local)"; then
  echo "Des bibliothèques pointent encore vers $BREW"; exit 1
fi

# Version minimale de macOS : la plus haute exigée par les bibliothèques embarquées.
MINOS="${MACOSX_DEPLOYMENT_TARGET:-11.0}"
for f in "$FW"/*.dylib; do
  m="$(vtool -show-build "$f" 2>/dev/null | awk '/minos/{print $2; exit}')"
  [ -n "$m" ] && [ "$(printf '%s\n%s\n' "$MINOS" "$m" | sort -V | tail -1)" = "$m" ] && MINOS="$m"
done
sed -e "s/@VERSION@/$VERSION/g" -e "s/@MINOS@/$MINOS/g" "$HERE/Info.plist" > "$APP/Contents/Info.plist"
echo "macOS minimum : $MINOS"

# Lanceurs (launcher.c) : MediaStar et un paquet par module dans Contents/Helpers. Sans ces
# paquets, JingleStar, CueStar et OldStar s'appelleraient tous « MediaStar » dans le Dock.
# Chaque lanceur charge libmediastar.dylib de Contents/Frameworks du paquet principal.
LAUNCH=(clang -Os -target "${TARGET%%-*}-apple-macos$MINOS" "$HERE/launcher.c" -L "$FW" -lmediastar)
"${LAUNCH[@]}" -Wl,-rpath,@executable_path/../Frameworks -o "$APP/Contents/MacOS/mediastar"
strip -x "$APP/Contents/MacOS/mediastar"
for m in "JingleStar:jinglestar" "CueStar:cuestar" "OldStar:oldstar"; do
  NAME="${m%%:*}"; EXE="${m##*:}"
  MAPP="$APP/Contents/Helpers/$NAME.app"
  mkdir -p "$MAPP/Contents/MacOS" "$MAPP/Contents/Resources"
  "${LAUNCH[@]}" -Wl,-rpath,@executable_path/../../../../Frameworks -o "$MAPP/Contents/MacOS/$EXE"
  strip -x "$MAPP/Contents/MacOS/$EXE"
  cp "$WORKSPACE/apps/$EXE/assets/icons/$EXE.icns" "$MAPP/Contents/Resources/$NAME.icns"
  printf 'APPL????' > "$MAPP/Contents/PkgInfo"
  sed -e "s/@NAME@/$NAME/g" -e "s/@EXE@/$EXE/g" -e "s/@VERSION@/$VERSION/g" -e "s/@MINOS@/$MINOS/g"     "$HERE/Module-Info.plist" > "$MAPP/Contents/Info.plist"
done

# Signature : chaque bibliothèque, puis chaque module, puis l'application (pas de --deep,
# déconseillé par Apple).
IDENTITY="${MACOS_SIGN_IDENTITY:--}"
SIGN=(codesign --force --sign "$IDENTITY")
[ "$IDENTITY" != "-" ] && SIGN+=(--options runtime --timestamp)
for f in "$FW"/*.dylib; do "${SIGN[@]}" "$f"; done
for MAPP in "$APP"/Contents/Helpers/*.app; do
  "${SIGN[@]}" --entitlements "$HERE/entitlements.plist" "$MAPP"
done
"${SIGN[@]}" --entitlements "$HERE/entitlements.plist" "$APP"
codesign --verify --deep --strict --verbose=2 "$APP"

# Image disque avec raccourci vers /Applications
STAGE="$(mktemp -d)"
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
# Version non notarisée : mode d'emploi pour passer Gatekeeper (voir apps/cuestar/packaging/macos/SIGNATURE.md).
NOTARISE=0
[ "$IDENTITY" != "-" ] && [ -n "${APPLE_ID:-}" ] && [ -n "${APPLE_TEAM_ID:-}" ] && [ -n "${APPLE_APP_PASSWORD:-}" ] && NOTARISE=1
[ "$NOTARISE" = 1 ] || cp "$HERE/LISEZ-MOI - Ouvrir MediaStar.txt" "$STAGE/"
DMG="$OUT/MediaStar-$VERSION-macos-$ARCH.dmg"
rm -f "$DMG"
hdiutil create -volname "MediaStar" -srcfolder "$STAGE" -ov -format UDZO "$DMG"

if [ "$IDENTITY" != "-" ]; then
  codesign --force --sign "$IDENTITY" --timestamp "$DMG"
  if [ "$NOTARISE" = 1 ]; then
    xcrun notarytool submit "$DMG" --apple-id "$APPLE_ID" --team-id "$APPLE_TEAM_ID" \
      --password "$APPLE_APP_PASSWORD" --wait
    xcrun stapler staple "$DMG"
    spctl --assess --type open --context context:primary-signature --verbose=2 "$DMG"
  else
    echo "Signé sans notarisation (APPLE_ID, APPLE_TEAM_ID ou APPLE_APP_PASSWORD manquant)"
  fi
fi
echo "Créé : $DMG"
