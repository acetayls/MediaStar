/* Met le processus en français (virgule décimale) avant main(), pour les tests de
 * tests-fr.sh. Rust n'utilise pas la locale C, mais les bibliothèques C chargées par les
 * applis (mpv, fontconfig, ALSA…) oui : un nombre écrit ou relu par elles avec une
 * virgule se verrait ici. Arrête tout si la locale n'est pas installée, pour qu'un test
 * « réussi » ne soit jamais un test fait en anglais par erreur.
 * Les programmes lancés par les tests (ffmpeg, xrandr…) ne la reçoivent pas : ils gardent
 * leur propre comportement, avec LANG/LC_ALL en français, comme sur un vrai PC. */
#include <locale.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

__attribute__((constructor)) static void mediastar_locale_fr(void) {
    const char *want = getenv("MEDIASTAR_LOCALE");
    if (!want || !*want) want = "fr_FR.UTF-8";
    if (!setlocale(LC_ALL, want)) {
        fprintf(stderr, "essai-locale : locale %s absente (Linux : locale-gen %s)\n", want, want);
        exit(97);
    }
    unsetenv("LD_PRELOAD");
    unsetenv("DYLD_INSERT_LIBRARIES");
    char buf[16];
    snprintf(buf, sizeof buf, "%.1f", 0.5);
    if (strcmp(buf, "0,5") != 0) {
        fprintf(stderr, "essai-locale : %s n'écrit pas 0,5 mais %s\n", want, buf);
        exit(97);
    }
}
