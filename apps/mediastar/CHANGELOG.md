# Journal des modifications

## 0.0.6 (17 décembre 2026)

### Nouveautés

- **Fenêtre « À propos »** : bouton à côté de « Mise à jour ». C'est une vraie fenêtre du système,
  qui s'ouvre près de l'accueil et que l'on peut déplacer ailleurs (autre écran). Elle présente les
  trois applis (nom et phrase d'accroche de la page du projet), l'auteur et les remerciements, puis
  les liens : page du projet, téléchargements, nouveautés, code source, signaler un problème,
  contact (Discussions GitHub). Elle donne aussi la version, le numéro de build et la licence.
- **Plugins VST3 dans JingleStar** : 4 par module et 2 par jingle ou par cue, dans un processus
  à part (voir le journal de JingleStar). Les plugins tournent aussi depuis MediaStar.

### Améliorations et corrections

- **macOS : l'accueil ne plante plus en se fermant** après le lancement de JingleStar ou CueStar
  sur les Mac à Touch Bar (« MediaStar a quitté de manière imprévue »). La fenêtre est d'abord
  masquée, puis fermée un instant après.
- **macOS : version minimale et Mac Intel.** Les paquets Apple Silicon demandent macOS 15 minimum
  (leurs bibliothèques viennent de Homebrew sur un runner macOS 15). Le Mac Intel n'est plus
  construit par GitHub : le `.dmg` Intel se fait à la main sur un Mac sous macOS 13
  (`docs/BUILD-MAC-INTEL-MANUEL.md`).
- **macOS, taille du paquet** : le code de MediaStar n'est plus copié quatre fois (une par module
  pour les icônes du Dock). Il tient dans `libmediastar.dylib`, et chaque paquet de module n'a
  qu'un lanceur de quelques Ko. Le .dmg passe d'environ 93 Mo à environ 49 Mo ; les
  trois icônes restent dans le Dock. Windows et Linux ne changent pas.
- **macOS, Dock** : rouvrir JingleStar, CueStar ou OldStar depuis son icône gardée dans le Dock
  (ou depuis le Finder) ouvre bien ce module, et non plus l'accueil de MediaStar.
- **Démarrage de l'accueil** : les erreurs de création de fenêtre sont consignées dans le journal.
- **Accueil** : la version de chaque appli n'apparaît plus sous sa tuile, ni celle de MediaStar en
  bas de l'accueil : la version et le numéro de build sont dans la fenêtre « À propos ».
- **Licences** : le dossier licences du paquet contient maintenant le texte complet de la licence de chaque bibliothèque et des polices ; le code source de libmpv, FFmpeg et de leurs dépendances (GPL) est publié à côté du paquet, sur la page de téléchargement.

## 0.0.5 (13 décembre 2026)

### Nouveautés

- **L'accueil peut se fermer après l'ouverture d'une appli** : case **Fermer l'accueil après
  l'ouverture d'une appli** en bas de l'accueil (retenue d'un lancement à l'autre). Cochée par
  défaut sous macOS, pour ne pas garder une icône de plus dans le Dock ; décochée sous Windows et
  Linux. L'appli ouverte continue normalement.

### Améliorations et corrections

- **Paquet macOS Intel** : libmpv et MediaInfo viennent maintenant de MacPorts, Homebrew ne
  fournissant plus de bibliothèques compilées pour les Mac Intel (le paquet Intel ne se
  construisait plus). macOS 15 minimum, comme avant.

## 0.0.4 (6 décembre 2026)

### Mise à jour

- **Recherche d'une nouvelle version au lancement**, en tâche de fond et sans rien dire hors
  ligne, au plus toutes les 12 h tant qu'il n'y a rien de nouveau. Se désactive dans la fenêtre
  **Mise à jour** de l'accueil, qui permet aussi de vérifier à la demande.
- **Version X disponible** : un bouton jaune dans la barre du haut ouvre les notes de la
  nouvelle version ; rien n'est téléchargé sans un clic sur **Télécharger**.
- Le fichier de votre système est téléchargé (avec progression et Annuler), sa taille et son
  empreinte SHA-256 sont vérifiées, puis **Quitter MediaStar et installer** : installeur sous
  Windows, `.dmg` ouvert sous macOS, AppImage remplacée en place sous Linux. Un
  avertissement rappelle de ne pas installer pendant un spectacle si des modules sont ouverts.
- La version portable (zip) et les builds de développement renvoient à la page de la release.

### Modules

- **SweepStar n'est plus dans MediaStar** : l'accueil propose JingleStar, CueStar et OldStar
  (OldStar centré sur la seconde rangée). SweepStar continue dans son propre dépôt. MediaStar ne
  demande plus l'accès au micro sous macOS (seul SweepStar s'en servait).

### Icône

- **Icône à trois applis** : JingleStar, CueStar et OldStar gardent leur place, l'étoile de
  MediaStar prend la case de SweepStar sur une tuile orange. Même dessin pour le logo de la barre
  du haut.

### Fiabilité (audit de la suite)

- **Mise à jour plus sûre** : empreinte SHA-256 obligatoire, revérifiée juste avant le
  lancement de l'installeur (le fichier reste verrouillé en écriture) ; HTTPS seulement,
  redirections comprises ; installeur lancé sans passer par `cmd`. Anciens téléchargements
  retirés. Une horloge revenue en arrière ne bloque plus la vérification.
- L'avertissement « modules ouverts » vaut aussi pour un JingleStar ou un CueStar lancé hors de
  l'accueil.
- Liens des notes de version et des aides : `http(s)` seulement.
- **Sessions jamais supprimées sur une erreur de lecture** (fichier pris un instant par un
  antivirus ou une synchronisation) ; une copie de sauvegarde par jour au lieu d'une par
  lancement ; enregistrement : copie `.bak` puis remplacement, le fichier existe à tout instant.
- Réglages machine illisibles : copiés à côté avant d'être remplacés.
- Fenêtre flottante dont l'écran a été débranché : rouverte à sa place par défaut.
- Journal et trace des plantages pour l'accueil.

## 0.0.3 — 2 décembre 2026

### Interface

- **Barre du haut** : la même que dans les autres applis de la suite (56 px, commandes de 40 px
  cadrées).

## 0.0.2 — 26 novembre 2026

### Nouvelle numérotation

- **Toutes les applis de la suite repartent du même numéro de version** : MediaStar, JingleStar,
  CueStar, OldStar et SweepStar sortent ensemble en 0.0.2, publiées dans la même release
  MediaStar. Chaque appli garde son exécutable et son propre journal des modifications.
- **JingleStar passe de la 0.1.4 à la 0.0.2** : ce n'est pas un retour en arrière. Cette
  version contient tout ce qui était dans la 0.1.4 publiée, plus les nouveautés de son journal.

### Modules

- Les nouveautés de chaque module sont détaillées dans son journal : CueStar 0.0.2 (transitions
  Pousser, Volet, Iris, Zoom… dans la Cuelist, le Diaporama et la Présentation, points
  d'entrée et de sortie à l'image près), JingleStar 0.0.2 (boucle d'un morceau ou d'un cue,
  pilotage OSC depuis OldStar et Companion), OldStar 0.0.2 (micros HF), SweepStar 0.0.2
  (transfert en direct, sonomètre).

### Nouveautés

- **OldStar : suivi des micros HF** : nouvel onglet **Micros** sur la tablette, une carte par
  micro avec son nom, sa fréquence, la pile, la HF des deux antennes, le niveau audio et les
  alertes (pile faible, HF faible, saturation, interférence…). Récepteurs Sennheiser EM 300/500 G3
  et EM 2000/2050, Shure Axient Digital AD4D et AD4Q, à ajouter dans **Paramètres → Micros HF**.
  Essai sans matériel : `mediastar --old --simulateur-micros`.

- **Module Stream Deck (Bitfocus Companion)** joint à la release : `MediaStar-Companion-<version>.tgz`,
  à importer dans Companion pour piloter JingleStar et CueStar depuis un Stream Deck (marche à
  suivre dans le README du dépôt).

## 0.0.1 — 12/11/2026

- **Nouvel exécutable MediaStar** : il regroupe JingleStar, CueStar, OldStar et SweepStar. Chaque module
  s'ouvre dans sa propre fenêtre et son propre processus ; l'accueil reste ouvert pour en lancer
  un autre (JingleStar et CueStar en même temps, par exemple). Si un module ne peut pas être
  lancé, l'accueil le dit.
- **Accueil composé comme l'icône** : quatre tuiles en carré sur fond dégradé, chacune avec son
  bandeau de couleur, son symbole, une phrase sur ce que fait le module et sa version (JingleStar
  en bleu, CueStar en vert, OldStar en violet, SweepStar en turquoise). Un clic sur la tuile
  lance le module ; au survol, la tuile s'éclaire d'un liseré de sa couleur qui suit
  exactement son contour, bandeau du titre compris.
- **SweepStar** dans l'accueil : la mesure acoustique se lance comme les autres modules
  (`mediastar --sweep` en ligne de commande).
- **OldStar** dans l'accueil : la télécommande web pour « vieille » tablette se lance comme les
  autres modules. En ligne de commande, `mediastar --old` accepte les mêmes options qu'OldStar
  (par exemple `mediastar --old --simulateur`).
- **Barre du haut commune à la suite** : logo et nom de MediaStar, comme dans les autres
  applis ; la version de MediaStar et la version de build sont en petit au pied de l'accueil.
- **Anglais ou français** : l'accueil est en anglais par défaut ; le choix English / Français,
  à droite de la barre du haut, est retenu pour les lancements suivants.
- Toutes les versions sont affichées précédées d'un « v » (v0.1.4…).
- Les exécutables JingleStar, CueStar, OldStar et SweepStar restent disponibles séparément, avec leurs
  propres numéros de version.
- **Paquets prêts pour Windows, Mac et Linux** : installeur et version portable pour Windows, une
  image disque pour chaque type de Mac (Intel, ou Apple Silicon : M1, M2…) et une AppImage
  pour Linux (à rendre exécutable, puis à lancer). Lecteur vidéo et
  MediaInfo sont inclus, il n'y a rien d'autre à installer. Comme l'appli n'est pas encore
  signée par Apple, l'image disque contient un LISEZ-MOI qui explique comment l'ouvrir la
  première fois (clic droit > Ouvrir, ou « Ouvrir quand même » dans Confidentialité et
  sécurité sous macOS 15). MediaStar demande l'accès au micro pour SweepStar.
- **Icône MediaStar définitive** : quatre tuiles autour d'une étoile, pour l'exécutable, la
  fenêtre, le paquet macOS et le raccourci Linux.
