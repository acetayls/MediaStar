# Journal des modifications de la suite MediaStar

Chaque application garde aussi son propre journal (apps/jinglestar, apps/cuestar, apps/oldstar, apps/mediastar).

## 0.0.6 (17 décembre 2026)

### Nouveautés

- **JingleStar : plugins VST3** (Windows, macOS, Linux). 4 plugins par module (bouton **FX**) et
  2 par jingle ou par cue (dans son éditeur, sous l'égaliseur), choisis dans un menu (Récents,
  Par type, Par éditeur, Rechercher). Ils tournent dans un processus à part : si l'un d'eux
  plante, le son continue sans effets et les plugins sont relancés avec leurs réglages. Retard
  ajouté d'environ 10 ms, seulement sur les modules qui ont des plugins. Barre du bas : charge
  audio avec son pic, plugins actifs et CPU des plugins.
- **JingleStar et CueStar : mode Show.** Bouton **🔒 SHOW** dans la barre du haut : l'édition est
  verrouillée pendant le spectacle, GO, arrêts, volumes, textes et télécommandes restent actifs ;
  sortie du mode avec confirmation ; adresses OSC `/jinglestar/show` et `/cuestar/show`. Option
  (décochée par défaut) pour reprendre le show après un arrêt inattendu, sans rien relancer.
- **JingleStar et CueStar : GO BACK.** Annule un GO parti trop tôt : ce qu'il a lancé s'arrête
  avec un court fondu et son cue revient en attente. Bouton à côté du GO, touche Retour arrière,
  adresses OSC `goback`, action pour le MIDI, les consoles et Companion.
- **OldStar : onglet Companion** sur la tablette (émulateur web de Bitfocus Companion).
- **MediaStar : fenêtre « À propos »** (bouton à côté de « Mise à jour »). Une vraie fenêtre, que
  l'on peut sortir de l'accueil : les trois applis avec leur phrase d'accroche, l'auteur et les
  remerciements, puis les liens (page du projet, téléchargements, nouveautés, code source,
  signaler un problème, contact par les Discussions GitHub). La version n'est plus affichée en
  bas de l'accueil : elle est dans cette fenêtre.

### Améliorations et corrections

- **MediaStar, macOS : l'accueil ne plante plus en se fermant** après le lancement de JingleStar
  ou CueStar sur les Mac à Touch Bar (« MediaStar a quitté de manière imprévue »). La fenêtre est
  d'abord masquée, puis fermée un instant après.
- **Développement** : CI sur push et pull request pour le formatage, les tests du workspace et
  Clippy ; suppression de la crate PowerPoint autonome, qui n'était plus utilisée. Les outils de
  release synchronisent maintenant les versions et vérifient tags, `Cargo.lock` et changelogs.
- **Fiabilité** : les erreurs de démarrage de l'accueil MediaStar et les configurations de sortie
  CueStar absentes ou invalides sont désormais consignées au lieu d'être ignorées ou remplacées
  silencieusement par les valeurs par défaut.
- **Égaliseur** : le coupe-bas actif fait plonger la courbe sous sa fréquence (JingleStar, CueStar).
- **Licences** : chaque paquet livre le texte complet des licences des bibliothèques et des polices utilisées ; JingleStar seul pour Windows est livré en zip (programme et dossier licences) ; le code source de libmpv, FFmpeg et de leurs dépendances (GPL) est publié à côté des paquets CueStar et MediaStar. Fichier LICENSE (MIT) à la racine du dépôt.
- **CueStar sous Windows : affichage plus économe.** Avec le calage sur l'écran, les images que
  mpv annonce répétées ne sont plus dessinées ni présentées (30 présentations par seconde au lieu
  de 60 pour un média à 30 i/s sur 60 Hz, CPU du lecteur divisé par deux environ, aucune image
  en retard). La sortie reste en « Independent Flip » (aucune recomposition par Windows), et les
  minuteries du processus de sortie passent à 1 ms. Le banc `tools/banc-windows` mesure tout cela.
- **CueStar sous macOS : sortie en Metal**, fenêtre nue (ni ombre ni fond système), attente du
  rafraîchissement corrigée : le GPU de `WindowServer` passe de 20 à 1 % et la lecture ne perd
  plus d'image. Validé à l'œil sur un Mac le 16 décembre.
- **JingleStar : boutons Assign de la M32.** Un appui sur un bouton Assign compte comme un appui
  de télécommande.
- **JingleStar : réglages de l'audit.** Échap arrête les playlists par défaut (nouveaux réglages), le fondu enchaîné ne dépasse plus la durée des morceaux, noms de jingles et libellés adaptés aux petites tailles de fenêtre.
- **CueStar : média illisible** signalé dans la barre d'état au lieu d'être sauté en silence ; mires de synchro 24 et 30 i/s, mire stéréo avec la moitié active en vert.
- **JingleStar : 2 modules au départ.** Un nouveau projet, comme le premier lancement, s'ouvre
  avec une Playlist (module 1) et des Jingles (module 2). Avant : Jingles et Playlist pour
  « Nouveau », un seul module au premier lancement.
- **OldStar : consoles** : vu-mètres des voies et des mix des Yamaha CL/QL, vu-mètres des bus et du stéréo
  de la M32 corrigés, onglet DCA, groupes de mute et touche CUE des CL/QL, fader stéréo fixe à
  droite, changement de console sans relancer.
- **JingleStar et CueStar : égaliseur.** Grave et aigu en shelf ou en cloche (ligne **Type**) ;
  boutons des bandes en symboles ; dans JingleStar, l'égaliseur du module s'ouvre aussi hors mode
  édition.

## 0.0.5 (13 décembre 2026)

> **macOS : non testé.** Les paquets macOS de cette version n'ont pas été essayés sur un Mac.

### Nouveautés

- CueStar :
  - Sortie NDI : l'image de la sortie envoyée aussi sur le réseau (Préférences > NDI), à la
    taille de la sortie ou en X × Y, à sa cadence ou à une cadence choisie, avec ou sans le
    mapping 4 coins. Il faut installer NDI Tools (gratuit, ndi.video).
  - Cue Texte : un texte mis en forme (titre, nom d'un intervenant…) envoyé à l'écran comme une
    photo : police, taille, couleur, contour, ombre, fond de couleur ou image de fond, aperçu.
  - Cadrage : par média dans le Diaporama, par diapositive dans la Présentation (clic droit),
    ajustement global « Personnalisé… » (taille, position, rognage), réglage en % ou en pixels,
    aperçu en direct.
  - Temps en min:s ou en timecode HH:MM:SS:FF (Préférences > Système).
  - Option « Garder cette fréquence en fermant la sortie » (décochée) ; une vidéo dont la
    cadence ne tombe pas juste sur l'écran est signalée en orange dans la Cuelist.
- MediaStar : l'accueil peut se fermer après l'ouverture d'une appli (case en bas de l'accueil,
  cochée par défaut sous macOS).
- JingleStar : ordre des morceaux d'une playlist modifiable par glisser ; retombée des vumètres
  réglable dans les Préférences ; confirmation avant de quitter.
- OldStar : schéma d'installation (réseau Dante, adaptateur vers la console, Wi-Fi du PC) dans
  l'aide (français et anglais) et dans le README.

### Améliorations et corrections

- CueStar :
  - Aperçu NEXT dans le Diaporama et la Présentation ; dans le Diaporama, barre du temps avant
    le média suivant (hachurée en passage manuel, orange en pause).
  - Diaporama : masquer un média (clic droit).
  - La présentation (PDF, diapositive) est enregistrée avec le projet ; le panneau Texte a un
    contenu propre à chaque onglet.
  - Interface anglaise complète.
  - Fenêtre Monitoring : case « Mapping actif ».
  - Journal : images perdues / retardées avec ce qui se passait en même temps.
  - CURRENT toujours montré droit, sans le mapping 4 coins ; image du Monitoring plus nette ;
    rognage plus régulier.
  - Le double-clic sur un média du Diaporama le lance même si la Cuelist avait la sortie.
  - Barres de lecture fluides ; défilement plus fluide (vignettes fabriquées quelques-unes à
    la fois).
  - FPS : média et sortie séparés dans la barre du bas ; la liste « FPS de sortie » ne montre
    que les fréquences proposées par l'écran.
  - Préférences > Vidéo : section « Avancé » avec bouton « Par défaut ».
  - Barre du bas réglée par les niveaux cochés du journal (sans Info ni Debug d'origine).
  - Mapping 4 coins : confirmation avant « Réinitialiser… », positions en pixels appliquées
    avec « Appliquer ».
  - Préférences, Aide, Télécommandes et Monitoring se referment d'un second clic sur leur
    bouton.
  - Après une relance de la sortie, l'image revient ; la lecture passe en priorité ;
    confirmation avant de quitter et avant de retirer de la conduite le cue en cours.
- JingleStar : vumètres plus fluides ; le GO de la Cuelist ne change plus de place ; en mode
  édition, déplacer un jingle et cliquer dessus remarchent ; Aide et Préférences se referment
  d'un second clic sur leur bouton.
- OldStar : Aide et Paramètres se referment d'un second clic sur leur bouton.
- Aide de JingleStar, CueStar et OldStar : le texte suit la largeur de la fenêtre.

## 0.0.4 (6 décembre 2026)

- **MediaStar**
  - Mise à jour intégrée : au lancement, il regarde s'il existe une nouvelle version (au plus
    toutes les 12 h, désactivable). Le bouton **Version X disponible** montre les nouveautés
    avant tout téléchargement ; le fichier est vérifié (taille, SHA-256) puis installé après
    confirmation.
  - SweepStar quitte la suite : MediaStar ne contient plus que JingleStar, CueStar et OldStar.
    SweepStar continue dans son propre dépôt, avec ses propres versions ; installer une nouvelle
    version de MediaStar retire donc SweepStar (les mesures enregistrées dans Documents restent).
  - Nouvelle icône à trois applis (l'étoile prend la place de SweepStar).
- **JingleStar**
  - Jingle exclusif : à son lancement, il arrête les autres jingles du module.
  - Bouton « −4 s avant la fin de la boucle » dans l'éditeur, pour entendre le raccord.
  - Les jingles changent de place par glisser-déposer en mode édition.
  - Cuelist : note par cue, affichée sous le cue en attente ; option « arrête les autres cues au
    lancement », cue par cue.
  - Vumètres à l'échelle des crête-mètres pro : un son très faible ne remplit plus le bas de la
    barre.
  - Une playlist s'enchaîne et s'arrête de nouveau après l'ouverture d'un projet.
  - Glisser-déposer limité aux sons lisibles ; indication « Entrée : premier choix » retirée.
- **CueStar**
  - Aperçu CURRENT / NEXT dans tous les modules, barre latérale Aperçu + Texte à languettes.
  - La sortie ne s'ouvre qu'une fois le projet choisi : plus d'écran noir à l'accueil.
  - Glisser-déposer limité aux fichiers lisibles.
- **OldStar**
  - Console Yamaha DM3 : plus de vu-mètres ni d'EQ proposés (la DM3 n'en a pas par ce
    protocole), fader général et groupes de mute ajoutés, liste fermée d'ordres envoyés à la
    console ; faders plus proches de ceux de la console.
  - Micros HF : onglet dans la fenêtre du PC (état de chaque récepteur et de ses voies), couleur,
    ordre et cadre par récepteur ; liaison Shure plus robuste (récepteur silencieux, plusieurs
    récepteurs).
  - Nouvel onglet JingleStar sur la tablette (pads, playlist, conduite GO).
  - Point d'accès Wi-Fi du PC pour les tablettes.
- **Fiabilité (audit de la suite)**
  - JingleStar : une playlist en fondu enchaîné ne s'arrête plus après le 2e morceau ; un GO
    pendant la réouverture de la carte son n'est plus perdu ; Espace maintenu ne relance plus
    le GO.
  - CueStar : la régie continue fenêtre réduite et la Cuelist enchaîne hors de son onglet ;
    sortie plantée relancée, sortie figée signalée ; Échap sur la sortie, deux fois pour
    quitter le plein écran.
  - Une seule fenêtre de JingleStar et de CueStar à la fois ; une erreur interne de l'affichage
    ne coupe plus ni le son ni la sortie.
  - Mise à jour : empreinte obligatoire et revérifiée avant l'installation, HTTPS seulement.
  - Sessions et réglages jamais perdus sur une erreur de lecture ou une coupure de courant.
  - OldStar : liste fermée aussi pour la M32, réglages écrits sans risque, liaisons relancées
    seulement quand leurs réglages changent.
  - Companion : « Ajuster le volume » ne saute plus à 0 dB quand l'état est inconnu.

## 0.0.3 — 2 décembre 2026

- **Toutes les applis en 0.0.3** dans la même release : MediaStar, JingleStar, CueStar, OldStar,
  SweepStar et le module Companion.
- **Barre du haut commune plus lisible** dans toutes les applis (56 px, commandes de 40 px
  cadrées, onglet actif en jaune).
- **JingleStar et CueStar : écran d'accueil et question à la fermeture** (ouvrir le dernier
  projet, reprendre les modifications non enregistrées, enregistrer avant de quitter).
- **CueStar** : NOIR réversible, arrêt par module, passage manuel du diaporama, pause du
  diaporama corrigée, Présentation pilotable en OSC, corrections macOS (blocage au lancement
  d'une vidéo, écran étendu, une seule icône dans le Dock). Voir apps/cuestar/CHANGELOG.md.
- **Module Companion 0.0.3** : boutons de la Présentation de CueStar, couleur propre au
  lecture/pause du diaporama.

## 0.0.2 — 26 novembre 2026

### Nouvelle numérotation

- **Toutes les applis repartent du même numéro de version** : MediaStar, JingleStar, CueStar,
  OldStar et SweepStar sortent ensemble en 0.0.2 dans la même release. JingleStar passe de la
  0.1.4 à la 0.0.2 (tout le contenu de la 0.1.4 y est). Chaque appli garde son exécutable et
  son journal.

### Suite

- **README refait pour les utilisateurs** : à quoi sert chaque appli, ses avantages, où la
  télécharger et comment l'installer sur Windows, macOS et Linux, avec un lien vers l'aide de
  chacune. La partie développeur est dans docs/DEVELOPPEMENT.md.
- **Module Stream Deck (Bitfocus Companion)** joint à la release MediaStar
  (`MediaStar-Companion-<version>.tgz`), avec la marche à suivre pour l'importer dans le README.

### SweepStar

- SweepStar : nouvelle appli de mesure acoustique (0.0.2) : sweep et réponse
  impulsionnelle, délai en ms et en mètres, RTA, générateur de bruits et playlist de
  soundcheck. Voir apps/sweepstar/CHANGELOG.md.
