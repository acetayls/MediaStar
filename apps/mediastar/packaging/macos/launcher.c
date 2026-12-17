// Lanceur de MediaStar.app et des paquets de module (Contents/Helpers/<Nom>.app).
// Chaque paquet a son propre exécutable, que macOS identifie par son chemin : c'est ce qui donne
// à JingleStar, CueStar et OldStar leur nom et leur icône dans le Dock. Ces exécutables ne
// contiennent rien : ils chargent libmediastar.dylib (Contents/Frameworks de MediaStar.app,
// partagée) et appellent son point d'entrée. Le module est choisi par le nom de l'exécutable
// (jinglestar, cuestar, oldstar ; mediastar pour l'accueil), que la bibliothèque lit dans argv[0].
// Compilé par bundle.sh : -lmediastar, avec le @rpath qui mène à Contents/Frameworks.
extern void mediastar_main(void);

int main(void) {
    mediastar_main();
    return 0;
}
