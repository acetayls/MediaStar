#!/usr/bin/env bash
# Lance les tests du dépôt comme sur un ordinateur réglé en français (virgule décimale),
# pour vérifier que projets, préférences, réglages OSC et télécommande s'écrivent et se
# relisent à l'identique quelle que soit la langue du système.
#
#   tools/essai-locale/tests-fr.sh                 # tout le dépôt
#   tools/essai-locale/tests-fr.sh -p cuestar      # une appli (arguments passés à cargo test)
#
# Linux et macOS. Chaque binaire de test démarre avec la locale C du processus en français
# (bibliothèque préchargée locale_fr.c) et LANG/LC_ALL en français, transmis aux programmes
# lancés par les applis (ffmpeg, xrandr…). Windows : la locale C d'un programme y reste « C »
# quel que soit le réglage régional ; `cargo test` sur un Windows en français suffit.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
loc="${MEDIASTAR_LOCALE:-fr_FR.UTF-8}"
target="${CARGO_TARGET_DIR:-$here/../../target}"
mkdir -p "$target/essai-locale"
case "$(uname -s)" in
    Darwin) lib="$target/essai-locale/locale_fr.dylib"; cc -dynamiclib -o "$lib" "$here/locale_fr.c"; preload=DYLD_INSERT_LIBRARIES ;;
    *)      lib="$target/essai-locale/locale_fr.so";    cc -shared -fPIC -o "$lib" "$here/locale_fr.c"; preload=LD_PRELOAD ;;
esac
# Vérifie la locale avant de lancer cargo (sinon chaque test s'arrêterait avec le code 97).
env "$preload=$lib" MEDIASTAR_LOCALE="$loc" true
# La bibliothèque n'est donnée qu'aux binaires de test (runner), pas à cargo ni au compilateur.
runner_var="CARGO_TARGET_$(rustc -vV | sed -n 's/^host: //p' | tr 'a-z-' 'A-Z_')_RUNNER"
export "$runner_var=env $preload=$lib MEDIASTAR_LOCALE=$loc"
export LANG="$loc" LC_ALL="$loc"
echo "Tests sous $loc (0.5 s'écrit 0,5 en C dans chaque binaire de test)"
if [ $# -eq 0 ]; then set -- --workspace; fi
exec cargo test "$@"
