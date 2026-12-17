# Journal des modifications

## 0.0.6 (17 décembre 2026)

### Nouveautés

- **Mode Show** : bouton **🔒 SHOW** dans la barre du haut. Un clic verrouille tout ce qui
  modifie le projet pendant le spectacle (ajout, retrait et réordonnancement des cues,
  glisser-déposer, renommages, réglages des cues, du Diaporama et de la Présentation, cadrages,
  Nouveau, Ouvrir, Préférences, Télécommandes, sortie du plein écran) ; GO, pause, arrêt,
  NOIR, navigation, Monitoring, panneau Texte, texte des cues Texte et pilotage OSC, MIDI,
  consoles et Companion restent actifs. Un cadre rouge entoure la fenêtre. En sortir demande une
  confirmation (un clic, Entrée ne suffit pas), et en mode Show Entrée ne quitte plus CueStar.
  Adresse OSC `/cuestar/show` (1, 0, ou sans valeur pour basculer), avec l'état dans le retour
  d'état et OSCQuery.
- **Reprendre le show après un arrêt inattendu** (Préférences → Système, décochée par défaut) :
  après un plantage ou une coupure en mode Show, CueStar repart directement sur la dernière
  session, en mode Show, sortie rouverte au noir et Cuelist sur son cue en attente, sans rien
  relancer.
- **Cues incomplets signalés dans la conduite et le Diaporama** : un cue ou un média dont le
  fichier est introuvable (déplacé, supprimé, disque débranché ; image de fond d'un cue Texte),
  ou dont l'écran de sortie ou la sortie son choisis dans les Préférences sont absents,
  s'affiche en rouge avec un triangle d'alerte (en liste comme en vignettes) ; le survol dit ce
  qui manque. Vérifié toutes les 2 secondes, sans
  ralentir la régie : le signalement s'efface tout seul quand le fichier ou l'appareil revient.
- **Nouvelles adresses OSC** pour les nouveautés de la 0.0.5 (et pour Companion) :
  `/cuestar/ndi/on` allume, coupe ou bascule la sortie NDI (refusé si la bibliothèque NDI est
  introuvable) ; `/cuestar/diaporama/hide <n°> [0|1]` masque ou réaffiche un média du
  Diaporama, comme le clic droit ; `/cuestar/cuelist/text <n°> <texte>` change le texte d'un cue
  Texte, à l'écran tout de suite s'il est à l'antenne. Le retour d'état et OSCQuery donnent en
  plus le média NEXT du Diaporama et le temps avant lui (`diaporama/next_name`,
  `diaporama/next_in`), la page NEXT de la Présentation (`presentation/next_page`), l'état de la
  sortie NDI et le nombre de récepteurs connectés (`ndi/on`, `ndi/receivers`).
- **GO BACK** : un GO parti trop tôt s'annule. Le bouton **GO BACK**, sous le GO (ou la touche
  **Retour arrière**), arrête avec un court fondu au noir (image et son, 0,5 s) ce que le dernier
  GO a lancé et remet ce cue en attente : le GO suivant le relance comme si de rien n'était. Le
  bouton s'éteint quand il n'y a rien à annuler (un seul GO BACK par GO). Il reste permis en
  mode Show. Adresse OSC `/cuestar/cuelist/goback`, action **Cuelist : GO BACK** pour le MIDI et
  les consoles, et dans le module Companion.

- **Égaliseur : grave et aigu en shelf ou en cloche** (comme dans JingleStar). Une ligne
  **Type** sous les réglages fait passer chacune des deux bandes extrêmes du plateau (shelf) à
  une cloche paramétrique. Les projets existants restent en shelf.
- **Mire stéréo** (Préférences → Mires de test) : une voix annonce « Son à gauche », « Son à
  droite », « Son à gauche et à droite », puis une musique joue du côté annoncé, par étapes de
  8 s ; l'enceinte qui doit sonner s'allume à l'écran. Voix de synthèse libre (Piper, voix
  « gilles », CC0) et musique composée pour CueStar, embarquées en boucles légères.

### Améliorations et corrections

- **Média illisible signalé dans la barre d'état** : un fichier abîmé ou d'un format non pris en
  charge n'est plus sauté en silence au GO, le message s'affiche aussi dans la barre du bas.
- **Mires de synchro 24 et 30 i/s** en plus de 25, 50 et 60 ; mire stéréo : la moitié concernée
  s'allume en vert à l'écran et son enceinte émet des ondes.
- **Barre du haut** : les onglets Cuelist, Diaporama et Présentation sont collés au projet, à
  gauche, au lieu d'être centrés ; le regroupement des fenêtres dans un menu n'arrive plus qu'en
  dessous de 1 200 px de large (avant 1 300). Fenêtre étroite, les onglets ne disparaissent plus :
  leur place est réservée, c'est le nom du projet qui se raccourcit (puis le bouton Enregistrer
  qui est coupé) en premier.
- **Nouveau projet et Présentation** : un PDF encore en attente de réouverture n'est plus rouvert
  après « Nouveau projet » ; la Présentation repart vide.
- **Bouton « Ouvrir » après une fermeture de la sortie** : quand la sortie a été fermée (Échap puis
  fermeture de sa fenêtre), le bouton Plein écran de la pastille Sortie devient « Ouvrir » et la
  rouvre en plein écran, avec le cue en cours remis à l'écran. Avant, il restait grisé et il fallait
  « Relancer la sortie » dans la barre du bas.
- **Mires de synchro redessinées** : cadran gradué d'une marque par image et aiguille qui en
  fait le tour en une seconde, flash rouge et bip de 1 kHz à −12 dBFS ensemble sur la première
  image de chaque seconde (silence le reste du temps), timecode et compteur d'images, triangles
  au milieu des bords pour voir un recadrage. Plus de police à fournir : les chiffres sont
  dessinés en segments, la mire est donc complète aussi sur Mac (le FFmpeg embarqué n'a pas de
  texte). Calculée sur place à la taille et à la cadence de la sortie, elle reste légère : le
  décor est dessiné une fois, seules l'aiguille et les chiffres bougent.

- **Windows : images répétées sautées.** Quand la vidéo est calée sur l'écran (« Sur l'écran »,
  mélange ou interpolation), mpv livre une image par rafraîchissement, même pour un média à
  30 i/s sur 60 Hz. CueStar ne dessine, ne compose ni ne présente plus les images répétées : il
  attend le rafraîchissement suivant (`WaitForVBlank`) et garde l'image à l'écran. Sur un média
  à 30 i/s : 30 présentations par seconde au lieu de 60, CPU du lecteur divisé par deux environ,
  aucune image perdue ni en retard, sortie toujours en « Independent Flip ». Les minuteries du
  processus de sortie passent à 1 ms (fondus et attentes de la boucle d'affichage).
- **macOS : sortie en Metal, fenêtre nue.** La sortie ne passe plus par la surface OpenGL
  « à l'ancienne » d'AppKit : l'image est composée dans une IOSurface, puis présentée par une couche
  Metal (`CAMetalLayer`) calée sur les rafraîchissements réels de l'écran (CVDisplayLink), dans une
  fenêtre sans ombre ni fond système, que le pavage de macOS, Stage Manager et les notifications ne
  touchent pas. Mesuré sur un Mac M1 Max (écran 144 Hz, média à 30 i/s) : `WindowServer` de 20 % à
  1 % de GPU, lecture à la bonne vitesse (0,999) et 2 à 4 images en retard en 15 s au lieu d'environ
  160. Validé à l'œil le 16 décembre (fluidité, couleurs, fondus, touche F, clavier). Les
  réglages d'essai de l'affichage, qui servaient aux comparaisons, ont été retirés.
- **macOS : images répétées sautées.** Le calage sur l'écran donne à mpv une image par
  rafraîchissement (145 par seconde pour un média à 24 i/s). Quand mpv annonce qu'une image
  reproduit la précédente, elle n'est plus dessinée ni affichée ; mpv est quand même averti de
  chaque image, sa vitesse ne change pas. Sans effet pendant une transition, un réglage, le
  Monitoring (vignette due) ou la sortie NDI. Au banc : environ 30 images affichées et 110 sautées
  par seconde pour un média à 30 i/s.
- Variables d'essai macOS (diagnostic, gardées pour cette version) : `CUESTAR_MAC_CALAYER=1`
  (couche CALayer au lieu de Metal), `CUESTAR_MAC_GRILLE=1` (grille régulière au lieu de
  CVDisplayLink), `CUESTAR_MAC_SANS_SAUT=1`, `CUESTAR_MAC_MAIN=1`, `CUESTAR_MAC_SANS_ESPACE=1`,
  `CUESTAR_GL_LEGACY=1` (ancien affichage) et `CUESTAR_GL_FINISH=1`.
- `CUESTAR_DEBUG=1` : les statistiques du moteur de sortie s'affichent dans le terminal (rendus, images reçues, affichages, images sautées, avance maximale).

- **macOS** : l'image ne se fige plus quand « Interpolation lisse » est décochée (média 24 i/s sur écran 144 Hz) : la vidéo est toujours calée sur l'écran, sans changer sa vitesse quand la cadence tombe juste.

- **Diagnostic de la sortie** : une configuration JSON absente ou invalide est signalée dans le
  journal au lieu de démarrer silencieusement avec une configuration par défaut.

- **Égaliseur en symboles** : les boutons des bandes dessinent leur forme (coupe-bas, plateau,
  cloche) au lieu de leur nom, de même pour le choix shelf ou cloche ; le survol donne le nom.
- **Courbe de l'égaliseur** : le coupe-bas actif fait plonger la courbe vers le bas du graphe
  sous sa fréquence, au lieu de s'aplatir en bas de l'échelle.
- **Aperçu NEXT cadré comme la sortie** : dans le Diaporama, la Présentation et la Cuelist,
  l'aperçu NEXT montre le média suivant avec son cadrage (ajustement, taille, position et
  rognage, réglés pour le média ou pour tout le module), comme il partira à l'écran. L'aperçu
  CURRENT montrait déjà l'image de la sortie.
- **Licences** : le dossier licences du paquet contient maintenant le texte complet de la licence de chaque bibliothèque et des polices ; le code source de libmpv, FFmpeg et de leurs dépendances (GPL) est publié à côté du paquet, sur la page de téléchargement.
- **macOS : thème sombre forcé** : sur un Mac en mode clair, boutons et fonds de texte
  s'affichaient en blanc (egui passait au thème clair après le démarrage). L'interface reste
  sombre quel que soit le réglage du système.
- **macOS : NDI Tools trouvé** : la bibliothèque NDI est cherchée aussi dans les plugins que
  NDI Tools installe dans `/Library` (CoreMediaIO, Audio, Adobe), pas seulement dans le SDK.
- **macOS : un nom et une icône par module dans le Dock** (JingleStar, CueStar, OldStar au lieu
  de « MediaStar » partout) : chaque module a son paquet dans `MediaStar.app/Contents/Helpers`,
  lancé par l'accueil. macOS redemandera les autorisations (réseau local, capture d'écran) pour
  chaque module.
- **macOS : % GPU** dans la barre d'état (lu avec `ioreg`).
- **Retrait d'une mire** : le média qui jouait avant la mire repart (du début) au lieu de
  laisser la sortie arrêtée.

## 0.0.5 (13 décembre 2026)

> **macOS : non testé.** Les paquets macOS de cette version n'ont pas été essayés sur un Mac.

### Nouveautés

- **Sortie NDI** : nouvel onglet **NDI** dans les Préférences. Cochez **Envoyer l'image de la
  sortie en NDI** : l'image de la sortie part aussi sur le réseau local, et les mélangeurs, OBS,
  vMix ou moniteurs NDI la voient comme une source (« MACHINE (CueStar) », nom modifiable).
  **Taille** : celle de la sortie, ou personnalisée en pixels (largeur × hauteur, sans
  déformation, bandes noires au besoin). **Cadence** : celle de la sortie (60 i/s au plus) ou
  une cadence choisie de 23,976 à 60 i/s, tenue exactement. **Mapping 4 coins** appliqué ou non
  à l'image NDI. Sans le son. L'image n'est copiée que si un récepteur est connecté : sans
  récepteur, la sortie ne travaille pas plus. Il faut installer **NDI Tools** (gratuit, sur
  ndi.video) : la bibliothèque NDI n'est pas livrée avec CueStar ; sans elle, CueStar marche
  comme avant et l'onglet le dit. Pas disponible avec l'affichage de secours.
- **Cue Texte** : **Ajouter des médias → Un cue Texte** affiche un texte mis en forme (titre,
  nom d'un intervenant…) : police, taille en % de l'écran, gras, italique, couleur, contour,
  ombre, alignement, marge, interligne, fond de couleur ou image de fond, avec un aperçu dans
  ses réglages. Le texte est dessiné à la définition de l'écran de sortie et part comme une
  photo (transition, durée d'affichage, fondus, enchaînement). Modifié pendant qu'il est à
  l'antenne, il change tout de suite à l'écran. Un texte trop long est réduit pour tenir.
- **Diaporama : cadrage par média** : clic droit sur un média → **Cadrage** : image entière,
  remplir l'écran, automatique, ou comme le diaporama (réglage « Ajustement »). **Taille,
  position, rognage…** ouvre une fenêtre pour agrandir ou réduire l'image (25 à 400 %), la
  décaler et couper ses bords (jusqu'à 45 % de chaque côté). Le cadrage choisi est rappelé dans
  la liste (ou sur la vignette), s'applique tout de suite si le média est à l'écran, et est
  gardé dans le projet.
- **Présentation : cadrage par diapositive** : clic droit sur une vignette → ajustement propre
  ou comme la présentation, et **Taille, position, rognage…**, comme pour un média du
  Diaporama. Rappelé sur la vignette, appliqué tout de suite à la diapositive à l'écran, gardé
  dans le projet (et oublié quand on ouvre un autre PDF).
- **Ajustement « Personnalisé… »** : dans le Diaporama et la Présentation, le menu
  **Ajustement** propose, après image entière / remplir / auto, **Personnalisé…** : taille,
  position et rognage communs à tous les éléments qui n'ont pas leur propre cadrage.
- **Cadrage en pixels** : **Unités % / px** en haut de la fenêtre de cadrage. En pixels, la
  position se règle en pixels de l'écran de sortie et le rognage en pixels de l'image d'origine ;
  la taille affichée de l'image est indiquée à côté de « Taille ». Le choix est gardé.
- **Diaporama : CURRENT, NEXT et temps restant** : l'aperçu de droite montre aussi **NEXT**
  (cadre vert), le média qui passera ensuite, même au changement de tour en ordre aléatoire.
  Entre CURRENT et NEXT, une barre montre le temps avant le suivant (« AVANT LA FIN » sur le
  dernier média). Une vidéo y montre son temps restant. En **passage manuel**, il n'y a pas de
  décompte : la barre est hachurée et indique « MANUEL : en attente de « suivant » ». En pause,
  elle s'arrête et passe en orange. Diaporama arrêté : NEXT montre le premier média (ou
  « Ordre aléatoire : tiré au lancement »).
- **Présentation : NEXT** : la colonne d'aperçu montre aussi, dans l'onglet Présentation, la
  diapositive que « suivante » affichera (ou « Noir de fin », « Fin de la présentation »).
  CURRENT et NEXT sont donc là dans la Cuelist, le Diaporama et la Présentation.
- **Diaporama : NEXT aussi dans l'onglet** : sous le média en cours, la ligne « NEXT » donne le
  média suivant, même quand l'aperçu de droite est masqué.
- **Diaporama : masquer une diapositive** : clic droit sur un média (liste ou vignettes) →
  **Masquer la diapositive**. Il reste dans la liste, barré et grisé (« masqué »), mais il est
  sauté à la lecture, tout de suite si le diaporama tourne (masqué pendant qu'il est à l'écran :
  on passe au suivant). **Réafficher la diapositive** le remet. Les médias masqués sont
  gardés dans le projet.
- **Présentation enregistrée avec le projet** : le PDF ouvert et la diapositive sélectionnée sont
  gardés dans le projet (avec la transition, le noir de fin et le cadrage) et reviennent à
  l'ouverture du projet ou au relancement de CueStar. Un PDF déplacé est signalé comme les
  autres médias introuvables (**Relocaliser…**).
- **Texte par onglet** : le panneau Texte a un contenu propre à la Cuelist, au Diaporama et à
  la Présentation ; il change avec l'onglet (son nom est affiché à côté de « TEXTE »). Les trois
  textes sont enregistrés avec le projet ; un ancien projet garde son texte dans la Cuelist.
- **Temps en timecode** : Préférences > Système > **Affichage des temps** : **min:s** (1:23,
  comme avant) ou **HH:MM:SS:FF** (heures, minutes, secondes et image, à la cadence du média).
  Cela vaut pour les temps de la Cuelist, du Diaporama, de l'aperçu et du monitoring.
- **Interface en anglais complète** : en anglais, les textes restés en français sont traduits
  (Cuelist, Diaporama, Présentation, cadrage, Préférences et sa partie Avancé, journal,
  monitoring, télécommandes, raccourcis, transitions, mires, messages de la barre du bas). Les
  messages venus du moteur de sortie et le journal restent en français.
- **Monitoring : « Mapping actif »** : case dans la fenêtre Monitoring pour voir la sortie
  déformée par le mapping 4 coins, comme sur l'écran, ou droite. CURRENT reste toujours droit.
- **Journal : images perdues / retardées** : au niveau Debug, chaque perte ou retard d'image est
  noté avec le média et l'endroit où il en était (une ligne par seconde au plus), ce qui se
  passait en même temps (transition, chargement, préparation du suivant, retour image,
  vignettes, rendu du PDF…), les images par seconde du média et la fréquence de l'écran, et la
  charge CPU / GPU. Ces lignes restent en français, même interface en anglais.
- **Garder la fréquence en fermant la sortie** : nouvelle case sous « FPS de sortie », décochée
  d'origine. Cochée, l'écran reste sur le FPS de sortie à la fermeture (pas de noir de
  resynchronisation).
- **Cuelist : cadence des vidéos** : une vidéo dont les images par seconde ne tombent pas
  exactement sur la fréquence de l'écran de sortie affiche sa cadence dans la conduite, avec une
  explication au survol : **en orange** si le mouvement peut saccader (29,97 i/s sur 50 Hz),
  **en gris** si elle est presque juste et que CueStar recale sa vitesse (23,98 i/s sur 120 Hz :
  vitesse ajustée de 0,1 %). Avant, ces cadences presque justes n'étaient pas montrées.

### Améliorations et corrections

- **Média abîmé : plus affiché « en cours » alors que rien ne passe.** Un média que la sortie ne
  peut pas lire (fichier abîmé, format non pris en charge), y compris un fichier qui s'ouvre
  mais dont rien ne se décode (avant : écran noir, aucune erreur, cue affiché en lecture), est
  maintenant signalé : message dans la barre d'état et ligne « Média illisible » dans l'onglet
  Log, cue marqué en rouge dans la conduite et le Diaporama (le survol dit « Média illisible »),
  dès sa préparation en attente. Si un cue passait avant le GO, il reste à l'écran et redevient
  le cue **EN COURS** ; sinon la sortie est au noir et plus rien n'est affiché en lecture. Le
  signalement tombe au prochain essai de lecture du fichier (s'il a été remplacé entre-temps).
- **Paquet macOS Intel** : libmpv et MediaInfo viennent maintenant de MacPorts, Homebrew ne
  fournissant plus de bibliothèques compilées pour les Mac Intel (le paquet Intel ne se
  construisait plus). macOS 15 minimum, comme avant.
- **Second clic pour fermer** : les boutons **Préférences**, **Aide**, **Télécommandes** et
  **Monitoring** referment leur fenêtre si elle est déjà ouverte (avant, ils la ramenaient
  seulement devant).
- **Diaporama : double-clic qui lance** : un double-clic sur un média le met à l'écran même
  quand le diaporama ne tournait pas (par exemple pendant qu'un cue de la Cuelist passait) : le
  diaporama démarre directement sur ce média. Avant, il ne se passait rien. L'adresse OSC
  `diaporama/goto` fait de même. La Présentation et la Cuelist n'avaient pas ce problème.
- **Barres de lecture fluides** : la position du média arrivait 10 fois par seconde et la
  barre avançait par à-coups. Entre deux positions, elle avance maintenant à l'horloge, et la
  fenêtre se redessine environ 60 fois par seconde pendant la lecture (Cuelist, Diaporama,
  aperçu, monitoring). Rien ne change en pause ou au repos.
- **Défilement plus fluide** : les vignettes sont fabriquées quelques-unes à la fois (celles
  qu'on regarde d'abord) au lieu de toutes en même temps, ce qui faisait saccader la fenêtre en
  faisant défiler un grand dossier.
- **Sortie relancée : l'image revient** : après **Relancer la sortie**, un **Appliquer** des
  réglages du moteur (FPS de sortie…) ou une sortie relancée après un plantage, ce qui passait
  revient à l'écran au lieu du noir : le cue de la Cuelist à l'endroit où il en était (en pause
  s'il l'était), le Diaporama sur le même média, la diapositive de la Présentation, et le NOIR
  s'il était mis.
- **FPS plus clairs** : la barre du bas sépare **Média** (images par seconde du fichier, que le
  réglage ne change pas) et **Sortie** (fréquence de l'écran de sortie, qui suit « FPS de
  sortie »). Si l'écran n'a pas pu passer sur la valeur demandée, ou est passé sur un multiple
  (50 Hz pour 25), c'est indiqué (« demandé 25 »). Dans les Préférences, un FPS choisi mais pas
  encore appliqué est signalé.
- **Barre du bas selon les niveaux du journal** : les niveaux cochés dans l'onglet Log sont
  gardés et règlent aussi la barre du bas. Sans Info ni Debug (réglage d'origine, y compris à
  la première installation) : l'état de la sortie, les messages et les alertes seulement
  (images perdues dès qu'il y en a, erreurs, libmpv absent). **Info** ajoute images perdues /
  retardées, images par seconde (média et sortie) et charge CPU / GPU ; **Debug** ajoute le
  décodage, la version de mpv et le délai GO → image.
- **Cuelist : retirer le cue qui passe** : « Retirer de la conduite » sur le cue en cours de
  lecture demande confirmation (il continue à l'écran, mais sort de la conduite).
- **La lecture passe en premier** : le moteur de sortie tourne avec une priorité au-dessus de
  la normale (Windows ; macOS et Linux quand le système le permet), et les tâches de fond
  (vignettes, informations sur un fichier) passent en priorité basse, processeur et disque,
  l'aperçu muet juste en dessous de la normale. Importer un dossier ou parcourir des médias
  pendant la lecture ne lui prend plus de ressources.
- **FPS de sortie : seulement ce que l'écran propose** : la liste ne montre que les fréquences
  que l'écran de sortie choisi accepte à sa définition actuelle (Windows, macOS, Linux X11). Si
  on ne les connaît pas, la liste habituelle reste. Une valeur enregistrée que l'écran ne
  propose pas est marquée « pas proposé ». Sous Wayland, rien ne change : la fréquence se règle
  dans le système.
- **Confirmation avant de quitter** : fermer CueStar demande « Quitter CueStar ? » (en
  précisant si un média passe à l'écran). Avec des modifications non enregistrées, la question
  « Enregistrer les modifications ? » sert de confirmation.
- **`cargo run --release` retrouve libmpv** : depuis la 0.0.4, un build release lancé depuis
  `target/` ne cherchait plus le dossier `mpv/` du projet (« libmpv absent », mire à la place
  de la lecture). Il le retrouve, seulement quand l'exe est dans le `target/` d'un projet
  Cargo ; une version livrée cherche toujours libmpv à côté de l'exe seulement.
- **CURRENT sans le mapping** : l'aperçu CURRENT (et la fenêtre Monitoring) montre l'image
  droite, telle que le média la donne, même quand le mapping 4 coins déforme la sortie (la
  première version enlevait la grille et les repères mais gardait la déformation des 4 coins).
  Avec l'affichage de secours (mpv seul), la déformation est maintenant défaite sur la capture.
- **Rognage plus régulier** : les premiers pour cent de rognage se comportaient mal (le
  rognage était reposé en boucle, et avec un mpv ancien recalculé sur l'image déjà rognée).
  Il est maintenant posé une fois, au pixel pair près.
- **Monitoring plus net** : la vignette du retour image est réduite en moyennant les pixels
  qu'elle couvre au lieu d'en lire un sur trois (moins de crénelage), sans coût pour l'image de
  la sortie.
- **Préférences > Vidéo : section « Avancé »** : décodage, rendu de secours, rendu léger, synchro
  de l'image et interpolation sont rangés dans une section repliable, avec un bouton **Par
  défaut** qui remet les réglages conseillés. Le long texte d'explication de la synchro sous la
  liste est retiré (il reste au survol).
- **Fenêtre de cadrage** : un aperçu montre en direct l'image cadrée sur l'écran de sortie, et
  les choix d'ajustement sont en colonne (« Automatique » ne chevauche plus « Taille »).
- **Mapping 4 coins** : **Réinitialiser…** demande confirmation avant de remettre l'image droite.
  Les positions des poignées en pixels sont à droite du quadrillage (en dessous si la fenêtre
  est étroite) ; une valeur tapée ne déforme plus l'image chiffre par chiffre : elle s'applique
  avec **Appliquer** (ou Entrée), **Annuler** revient aux positions actuelles. Glisser une
  poignée ou les flèches restent immédiats.
- **Aide** : le texte suit la largeur de la fenêtre (il était coupé à droite en la rétrécissant,
  et limité à une colonne étroite en l'agrandissant).
- **Cue Texte : la régie ne se fige plus** : les images des cues Texte sont dessinées à part
  (ouverture du projet, texte modifié, définition de l'écran de sortie changée), de même que
  l'aperçu des réglages : la saisie reste fluide, même avec une photo lourde en fond (relue une
  seule fois). Un GO donné pendant qu'une image se dessine la lance dès qu'elle est prête.
- **Cue Texte : cache rangé** : les images de plus de 14 jours sont effacées ; sous Linux et
  macOS, chaque compte a son propre dossier (un second compte pouvait garder l'ancien texte).
  Une image de fond très allongée n'est plus agrandie en entier avant d'être recadrée.
- **Cue Texte : un seul aperçu** : les réglages d'un cue Texte montraient deux aperçus ; il ne
  reste que celui des médias, le même que pour une image. Les réglages tiennent sur moins de
  lignes (police, couleur et taille ensemble ; contour et ombre ; marge et interligne).
- **NDI : le nouveau nom de la source est pris en compte** dès la fin de la saisie (avant, il
  ne l'était qu'après un autre réglage).
- **NDI : la source ne disparaît plus** chez les récepteurs quand on change la taille de
  l'image ou que la fenêtre de sortie est refaite ; décochée puis recochée, elle attend que
  l'ancienne soit partie (plus de « (2) » ni de coupure).
- **NDI : la sortie est ménagée** : 60 images par seconde au plus (écran 120 Hz : une image sur
  deux, 144 Hz : une sur trois), et une image que le réseau n'a pas encore prise n'est plus
  recopiée.
- **NDI sous macOS et Linux** : le nom de la machine affiché dans les Préférences est le bon ;
  au repos, l'image NDI et le retour image partent sans attendre le prochain affichage.
- **NDI : message plus juste** : « NDI n'est pas installé » seulement si la bibliothèque est
  introuvable ; sinon « NDI n'a pas pu démarrer », avec le détail au survol.
- **Sécurité (Windows)** : la bibliothèque NDI n'est plus cherchée par son seul nom (dossier
  courant, PATH), seulement dans les dossiers du NDI Runtime ou du SDK et à côté de CueStar.

## 0.0.4 (6 décembre 2026)

### Aperçu

- **CURRENT et NEXT** : la colonne d'aperçu montre en haut **CURRENT**, cadre rouge, l'image qui
  part vraiment sur la sortie (avec le nom du média et son temps restant), et en dessous
  **NEXT**, cadre vert, le cue en attente (il remplace le titre « EN ATTENTE »). Plus besoin
  d'ouvrir la fenêtre Monitoring pour voir ce qui sort.
- **Aperçu dans tous les modules** : l'aperçu reste tout à droite dans la Cuelist, le Diaporama
  et la Présentation, avec les vignettes sur toute sa largeur (la colonne défile si la hauteur
  manque). CURRENT est visible partout ; NEXT ne s'affiche que dans la Cuelist. On le masque
  par sa croix ou le bouton **Aperçu** de la conduite.
- **Barre latérale** : l'Aperçu puis le Texte tout à droite, côte à côte, chacun avec sa
  largeur. Un panneau fermé par sa croix laisse une languette au bord droit (« ◀ APERÇU » en
  haut, « ◀ TEXTE » en dessous) qui le rouvre. Le bouton Texte de la barre du haut est retiré.

### Sortie

- **Pas d'écran noir à l'accueil** : la sortie ne s'ouvre plus au lancement, seulement une fois
  le projet choisi (dernier projet, Ouvrir…, ou reprise des modifications).
- **Nouveau projet** : la sortie reste fermée jusqu'au clic sur **Plein écran** (pastille
  « Sortie fermée »), qui l'ouvre directement en plein écran. Rien de noir n'apparaît sur
  l'écran de sortie avant.

### Divers

- **Seuls les fichiers lisibles sont acceptés** : les fichiers cachés (nom commençant par un
  point, comme les `._photo.jpg` et `.DS_Store` laissés par macOS sur une clé ou un disque),
  les fichiers vides ou illisibles et les fichiers de métadonnées macOS sont écartés, dans la
  Cuelist, le Diaporama (dossiers cachés compris) et la Présentation. Le Diaporama les compte
  dans « fichier ignoré ».
- **Accueil** : la mention « Entrée : premier choix » n'est plus affichée sous les boutons (Entrée ouvre
  toujours le premier choix). Même chose dans JingleStar.

### Fiabilité (audit de la suite)

- **Régie réduite dans la barre des tâches : tout continue.** GO par OSC ou Companion,
  enchaînements, sauvegarde de la session : rien ne s'exécutait avant la restauration de la
  fenêtre.
- **La Cuelist enchaîne même quand un autre onglet est affiché** (Diaporama, Présentation).
- **Sortie plantée : relancée d'elle-même**, avec une alerte (trois fois en deux minutes au
  plus). **Sortie figée** (plus de signe de vie depuis 4 s) : alerte avec « Relancer la
  sortie ». Pilote graphique perdu (plantage, mise à jour, écran rebranché) : la sortie se
  relance au lieu de rester figée.
- **Une seule régie à la fois** : le second lancement affiche « déjà ouvert ».
- **Échap avec un menu ouvert** ferme le menu sans mettre la sortie au noir.
- **Fenêtre de sortie** (quand elle a le clavier) : Échap ou F, **deux fois** en moins de 1,5 s,
  pour quitter le plein écran ; un appui effleuré montrait le bureau au public.
- Coupe après un fondu de sortie : l'image fondue ne revient plus en plein en attendant le
  nouveau média.
- Espace et P maintenus ne relancent plus le GO ni la pause (Cuelist, Diaporama).
- Le retour image (aperçu CURRENT) se reconnecte après avoir été masqué.
- Une commande que la sortie ne sait pas lire est signalée, et la régie ne lui envoie plus de
  valeur non finie (un cue pouvait ne pas partir sans message).
- Une erreur interne de l'affichage ne ferme plus la régie : bandeau, détails au journal.
- Sauvegarde automatique ratée (disque plein, antivirus) : signalée et réessayée.
- Diaporama dont aucun média n'est lisible : arrêté avec une erreur.
- OSC : « Appliquer » ne démarre plus un serveur par défaut au passage ; NaN refusés ;
  `/cuestar/noir on|off` obéit au lieu de basculer ; paquet piégé sans effet.
- mpv : ni configuration, ni scripts, ni youtube-dl. Version livrée : libmpv cherchée à côté de
  l'exe seulement.
- Mire : police trouvée même si le nom d'utilisateur Windows contient une apostrophe.
- Présentation : un fichier qui fait planter le rendu est refusé sans bloquer les suivants ;
  images de plus de 30 jours retirées du cache.

## 0.0.3 — 2 décembre 2026

### Ouverture et fermeture

- **Écran d'accueil au lancement** : « Ouvrir le dernier projet » (avec son nom), « Nouveau
  projet » ou « Ouvrir un projet… ». Entrée choisit le premier. Si la dernière séance n'avait pas
  été enregistrée (fermeture sans enregistrer, arrêt brutal), un lien « Reprendre les
  modifications non enregistrées » la retrouve telle qu'elle était.
- **Question à la fermeture** : si le projet a des modifications non enregistrées, CueStar
  demande « Enregistrer les modifications ? » avec Enregistrer, Ne pas enregistrer ou Annuler.
  Enregistrer un projet sans titre ouvre d'abord « Enregistrer sous » ; l'annuler laisse
  CueStar ouvert.
- Même écran et même question dans JingleStar.

### macOS

- **Plus de blocage au lancement d'une vidéo** : la sortie restait noire, CueStar se figeait et
  il fallait le forcer à quitter. C'est corrigé (l'affichage attendait une réponse qui ne
  pouvait pas venir).
- **Écran étendu** : la sortie couvre l'écran choisi sans passer par le plein écran de macOS.
  Les autres écrans restent visibles (plus de noir partout), pas d'animation ni de bureau à part,
  et la sortie passe devant la barre des menus et le Dock de son écran.
- **Une seule icône CueStar dans le Dock** : la sortie, l'aperçu, la lecture des infos et les
  vignettes n'y ajoutent plus chacun leur icône.

### Régie

- **NOIR réversible** : le bouton NOIR pose un noir par-dessus l'image, comme un calque au-dessus
  des médias ; la lecture continue dessous. Un second clic fait revenir l'image telle qu'elle est
  à ce moment-là. Tant que le noir est posé, le bouton clignote (« NOIR ACTIF ») et ce qu'on lance
  reste dessous. **Échap** arrête toujours la lecture. En OSC, `/cuestar/noir` bascule le noir,
  `1` le pose et `0` le retire.
- **Arrêter n'arrête que son onglet** : le bouton Arrêter de la Cuelist, du Diaporama ou de la
  Présentation ne coupe l'image que si c'est ce module qui passe à l'écran. Arrêter la Cuelist ne
  coupe plus un diaporama lancé depuis son onglet, et inversement.
- **Cuelist** : l'aperçu du cue en attente masqué laisse une languette « APERÇU » à droite pour
  le rouvrir.
- **Barre du haut plus lisible** (la même dans toutes les applis de la suite) : trois zones (le projet à gauche, les onglets au centre, la
  sortie et les réglages à droite), toutes les commandes en 40 px avec un cadre visible. Onglet
  actif en jaune plein, les autres en texte clair. La pastille **Sortie** est verte quand la
  sortie tourne, avec le nom de son écran, rouge sinon, et contient le bouton Plein écran.
  Monitoring garde son nom ; Télécommandes, Préférences et Aide passent en icônes cadrées, avec
  leur nom en infobulle. En fenêtre étroite, ces quatre fenêtres se regroupent dans « Menu ».
- **GO plus compact** : il passe à droite du cue en attente (170 × 96 px au lieu de toute la
  largeur), on voit ce qui part et on appuie au même endroit. La carte « À l'antenne » tient en
  deux lignes, temps écoulé et restant sur la ligne du titre. Les boutons Précédent, Pause,
  Arrêter et Suivant sont un peu plus hauts.

### Diaporama

- **Passage manuel** : case à côté de la durée des photos. Chaque photo reste affichée jusqu'à
  « suivant » (bouton, flèche, télécommande ou OSC `diaporama/settings/manual`). Les vidéos vont
  toujours jusqu'au bout. Enregistré avec le projet.
- **La pause du diaporama répond toujours** : quand un cue de la Cuelist était prêt à partir et
  que le diaporama avait une transition (fondu enchaîné, pousser…), le diaporama se figeait sur
  la 2e photo et la pause ne répondait plus, ni depuis Companion ni depuis la régie. C'est
  corrigé.

### Pilotage à distance (OSC, Companion)

- **Présentation pilotable en OSC** : `presentation/start` (depuis la première page),
  `start_here` (depuis la page sélectionnée), `next`, `prev`, `first`, `last`, `goto <n>`,
  `black` (écran noir ou retour à la page) et `stop`. L'état publie la page à l'écran
  (`presentation/index`) et le nombre de pages (`presentation/count`).
- **Pause de chaque module** : l'état publie `cuelist/paused` et `diaporama/paused` à part, et
  `owner` (le module qui tient la sortie). Un bouton Companion de la Cuelist ne change plus de
  couleur quand on met le diaporama en pause.

### Sortie

- **Le monitoring suit la sortie jusqu'au bout** : la dernière image (le noir après un arrêt,
  l'image mise en pause) n'est plus perdue quand la régie ou la carte graphique étaient occupées ;
  la fenêtre Monitoring ne reste plus sur une image dépassée.
- **Monitoring moins gourmand** : le retour image de la régie est limité à 30 images par
  seconde (au lieu de 60), ce qui allège la carte graphique et le processeur sans différence
  visible dans cette petite fenêtre.

## 0.0.2 — 26 novembre 2026

### Nouvelle numérotation

- **Toutes les applis de la suite repartent du même numéro de version** : MediaStar, JingleStar,
  CueStar, OldStar et SweepStar sortent ensemble en 0.0.2, publiées dans la même release
  MediaStar. Chaque appli garde son exécutable et son propre journal des modifications.

### Retours des essais sous Linux (KDE, Wayland)

- **Caler un point d'entrée ou de sortie à l'image près** : l'aperçu ne saute plus en arrière
  pendant qu'on cherche une image, et les appuis rapides sur image précédente / suivante ne se
  perdent plus (chaque pas part de l'image du précédent). Le temps s'affiche à l'image près.
  Nouveaux boutons **[ Entrée ici** et **Sortie ici ]** sous l'aperçu (du cue en attente et des
  réglages du cue) : le point se cale sur l'image affichée. Dans les réglages du cue, au clavier :
  ← → image par image, Maj + ← → une seconde, K lecture / pause, I et O pour l'entrée et la
  sortie. En glissant une poignée de la frise, l'aperçu montre l'image exacte.
- **Transitions Coupe, Noir et Fondu** : la transition réglée sous le GO est maintenant
  présentée comme celle d'**entrée** du cue en attente (elle joue quand ce cue part ; après le GO,
  les boutons règlent le cue suivant). Un cue qui a son propre fondu d'entrée part toujours du
  noir : c'est désormais signalé à côté de la transition. Un fondu enchaîné après un cue terminé
  par un fondu au noir ne fait plus réapparaître d'un coup sa dernière image : le cue suivant
  monte depuis le noir.
- **Plus de plantage en recliquant sur « Choisir… »** (Diaporama, Présentation, ajout de médias
  et « Changer… » de la Cuelist) : la boîte de choix s'ouvre sans figer CueStar, qui continue de
  se dessiner et d'être piloté ; le bouton attend la fermeture de la boîte.
- **Fréquence de l'écran sous Wayland** : le système ne laisse pas une application la changer.
  Les Préférences le disent clairement à la place du choix « FPS de sortie », avec où la régler
  (paramètres d'affichage de KDE ou GNOME, ou session X11).

### Transitions (Cuelist, Diaporama, Présentation)

- **Nouvelles transitions**, dans un menu commun aux trois modules : Coupe, Fondu enchaîné,
  Fondu au noir, **Fondu par une couleur** (blanc par défaut, couleur au choix), **Pousser**,
  **Couvrir**, **Découvrir** et **Volet** (vers la gauche, la droite, le haut ou le bas),
  **Iris** et **Zoom**. Durée en secondes. Avec l'affichage de secours de la sortie, celles qui
  mélangent deux images passent par le noir.
- **Diaporama** : le réglage « Fondu entre photos » devient ce menu de transition. Les projets
  existants gardent leur fondu enchaîné, de la même durée.
- **Présentation** : même menu entre les pages, et option **Image noire à la fin** (après la
  dernière page, « suivante » passe au noir avec la transition). Ces réglages sont maintenant
  enregistrés avec le projet.
- **OSC** : `cuelist/transition` accepte les nouveaux noms (`dip`, `push`, `cover`, `uncover`,
  `wipe`, `iris`, `zoom`) ; nouvelle adresse `diaporama/settings/transition`.

### Cuelist

- **Points d'édition en timecode** : dans les réglages du cue, l'entrée, la sortie et les points
  de boucle s'affichent et se saisissent en HH:MM:SS:II (heures, minutes, secondes, image),
  images calées sur la cadence du fichier ; le temps sous l'aperçu aussi. On peut toujours taper
  MM:SS ou des secondes. Les **fondus restent en secondes**.
- **Volet « Points d'entrée et de sortie » fermé par défaut** : les raccourcis clavier (← →,
  K, I, O) marchent aussi volet replié.
- **Frise à la bonne place** : chaque vignette commence exactement à l'instant qu'elle montre,
  au zoom comme avec la rotation (plus de vignettes réparties côte à côte sans lien avec le
  temps). Chaque image n'est dessinée qu'**une fois**. Au zoom avant, comme dans un logiciel de
  montage, la frise se découpe en cases calées sur les images du film, chacune avec son image
  exacte ; tout près, une case par image. Ces images ne sont lues qu'une fois la vue posée et
  seulement pour la partie visible, et gardées pour les retours en arrière.
- **Réglages du cue réorganisés** : la lecture (une fois ou en boucle) suit la transition
  d'entrée ; l'aperçu est centré ; la barre de déplacement (verte entre l'entrée et la sortie)
  passe sous la frise ; l'entrée et son fondu, la boucle, la sortie et son fondu sont rassemblés,
  en timecode **HH:MM:SS:II** (on peut aussi taper MM:SS ou des secondes), avec les boutons
  **[ Entrée ici** et **Sortie ici ]** ; le volume, plus large, est juste au-dessus de
  l'égaliseur. La frise et les points sont dans un volet **Points d'entrée et de sortie** qu'on
  peut replier, comme l'égaliseur (les raccourcis clavier restent actifs).
- **Réglages du cue, suite** : le volume passe tout en haut, avant les volets ; l'aperçu a aussi
  son volet repliable ; un trait sépare chaque volet (Aperçu, Points d'entrée et de sortie,
  Égaliseur). « Réinitialiser les points » enlève aussi les fondus.
- **Cue en attente** : plus de boutons Entrée ici / Sortie ici sous son aperçu, et la barre de
  lecture ne couvre que la partie jouée du cue (de son entrée à sa sortie), temps compté depuis
  l'entrée.
- **Rotation : l'aperçu montre ce que verra la salle**. Une vidéo tournée par son fichier (vidéo
  de téléphone, par exemple) apparaissait de travers dans l'aperçu alors que la sortie était
  droite ; l'aperçu applique maintenant la même rotation que la sortie. La rotation réglée dans le
  cue s'y ajoute, sur l'aperçu, sur les vignettes de la frise et sur la sortie.
- **Points calés sur les images** : l'entrée, la sortie et la boucle tombent toujours au début
  d'une image, qu'on glisse une poignée, tape un timecode ou utilise Entrée ici / Sortie ici.
- **Remarques par cue** : un commentaire libre pour chaque cue (top, consigne, réglage…), jamais
  à l'antenne. Volet **REMARQUES** sous l'aperçu du cue en attente, champ dans les réglages du
  cue, et rappel en gris après le nom dans la conduite (en entier au survol). Enregistré avec le
  projet.

### Diaporama

- **Fondu entre photos** : fondu enchaîné réglable quand une photo laisse la place au média
  suivant (sinon : coupe, comme avant).
- **Vue en vignettes** : bouton **Liste / Vignettes** au-dessus des médias ; double-clic sur une
  vignette pour y sauter.

### Présentation

- **PDF seulement** : PowerPoint n'est plus lu (sans ses animations ni ses transitions, il
  n'avait pas d'intérêt). Exportez la présentation en PDF ; un fichier PowerPoint déposé est
  refusé avec ce conseil.
- **Zoom des vignettes** : curseur **Taille**, boutons **+ / −** ou **Ctrl + molette** sur la
  liste ; les vignettes sont redessinées plus nettes quand elles grandissent.

### Pilotage OSC

- **OSC et OSCQuery allumés d'office** : écoute du réseau, OSCQuery (port 9001) et annonce mDNS
  sont activés par défaut, pour que Companion trouve CueStar et lise son état sans réglage. Les
  réglages d'une version précédente passent une fois à ces valeurs ; on peut ensuite tout couper
  dans Télécommandes → OSC.
- **OSCQuery plus complet** : remarques du cue en attente (`cuelist/standby_comment`) et dernier
  cue lancé (`cuelist/running`), aussi envoyés aux abonnés ; `cuelist/loop` donne bien l'état du
  bouclage de la conduite.

### Barre du haut

- **Barre du haut commune à la suite** : logo et nom « CueStar » (« Star » en jaune) avant le nom
  du projet ; onglets Cuelist, Diaporama, Présentation en contrôle segmenté, Texte à côté.
  Aide, Télécommandes et Préférences deviennent des boutons à icône seule (livre, télécommande,
  engrenage), avec leur nom en infobulle. Fenêtre étroite : le logo seul. La version est
  maintenant affichée dans la fenêtre d'aide.

### Fenêtres

- **Fenêtre de projet** : au premier lancement, elle s'ouvre centrée sur l'écran principal (la
  sortie plein écran prend le premier écran secondaire, ou une fenêtre s'il n'y a qu'un écran).
  Ensuite, sa position et sa taille sont retenues d'un lancement à l'autre, et ramenées sur un
  écran présent si celui d'avant est débranché.
- **Fenêtres flottantes** (Préférences, Monitoring, Télécommandes, Aide, édition d'un cue,
  Informations) : chacune se rouvre là où elle a été fermée, sur le même écran et à la même
  taille, y compris au lancement suivant et avec des écrans à des échelles différentes.
- **Bouton « Plein écran »** dans la barre du haut, juste avant Préférences : il met la sortie en
  plein écran ou dans une fenêtre, sans toucher à la lecture. L'activer est immédiat ; le
  désactiver demande une confirmation, pour éviter un clic malheureux en plein spectacle. Le
  choix est retenu pour le lancement suivant et remplace la case « Sortie dans une fenêtre »
  des Préférences.
- **Fermeture de CueStar** : la sortie se ferme avec l'appli et ne laisse plus l'écran de sortie
  noir. Sa fenêtre disparaît et l'écran retrouve sa fréquence dès la fermeture ; si le moteur se
  bloque en libérant la vidéo, il s'arrête quand même au bout de deux secondes, et la régie ne
  se fige plus à l'attendre (avant, Windows finissait par les fermer de force).

### Téléchargements

- **AppImage Linux** : les bibliothèques dont dépend libmpv (VA-API, VDPAU, PulseAudio, X11,
  Wayland, polices…) sont toujours embarquées dans le paquet, y compris quand libmpv est reprise
  du cache de compilation.
- **Aussi dans MediaStar** : CueStar peut désormais s'ouvrir depuis l'accueil du nouvel
  exécutable MediaStar, qui regroupe JingleStar et CueStar. L'exécutable CueStar seul reste
  disponible, avec sa propre version.

## 0.0.1 — 11 novembre 2026

Première version de CueStar : diffusion de vidéos, d'images et de sons sur un écran de sortie,
dans la charte de JingleStar.

### Modules

- **Lecteur** : une playlist façon JingleStar (boucle, aléatoire, transitions **Coupe**,
  **Noir** et **Fondu enchaîné**), avec un **aperçu SUIVANT** redimensionnable, masquable et
  navigable.
- **Diaporama** : un dossier de photos et de vidéos (sous-dossiers, durée, ajustement, son des
  vidéos, aléatoire, boucle), réglages appliqués à chaud, transport avec les boutons de la
  playlist JingleStar.
- **Présentation** (nouveau) : diffuse un fichier PowerPoint **.pptx** sur la sortie, sans
  PowerPoint. Vignettes des diapositives, **LANCER** / **SUIVANTE** / précédente / **Aller à**,
  diapositives masquées sautées, transition au choix, **Relire** après une modification. Les
  diapositives sont dessinées par CueStar à la résolution de la sortie (textes, puces, formes,
  images, tableaux, SmartArt, graphiques simples) et la suivante est préparée d'avance.
  Ouvre aussi les **PDF** (une page = une diapositive). **Télécommandes de présentation**
  reconnues (Page suivante / précédente, écran noir B ou point, F5 et Maj+F5), dans tous les
  onglets et depuis la fenêtre de sortie.
- **Cuelist** façon JingleStar : GO, cue en attente, enchaîner, boucle, transition, cue Noir,
  glisser-déposer.
- **Panneau Texte** de JingleStar à côté des modules, enregistré dans le projet.

### Éditer un élément

- Clic droit **Éditer…** sur un élément du Lecteur ou un cue : frise de vignettes avec poignées
  d'entrée et de sortie, boucle, **fondus au noir** d'entrée et de sortie, volume, **EQ** de
  JingleStar, durée d'affichage d'une image fixe. Les réglages sont appliqués par la sortie,
  l'EQ à chaud.
- Clic droit **Informations sur le fichier…** (Lecteur et Cuelist) : rapport **MediaInfo**
  complet, ou ce que libmpv sait du fichier si MediaInfo manque.

### Sortie

- La sortie tourne dans un **processus séparé** : une régie qui rame ne retarde aucune image.
- **Sortie composée par CueStar** (Direct3D 11 sous Windows, OpenGL sous macOS et Linux) avec
  deux lecteurs : fondu enchaîné image et son, fondu au noir, **mapping 4 coins**. Affichage de
  secours si l'API de rendu de mpv manque.
- **Cue préparé d'avance** : le cue en attente de la Cuelist est ouvert sur le lecteur libre,
  arrêté sur sa première image ; au GO, elle part vers l'écran en 10 à 50 ms (90 à 330 ms sans
  préparation, mesuré au banc). L'image précédente reste jusqu'à la première image du suivant.
- Un cue **Continuer** garde sa dernière image jusqu'au cue suivant, sans passer par le noir.
- Barre du bas : temps **GO → image** du dernier chargement, mesuré par la sortie.
- Cadence automatique : synchro audio quand l'écran tombe juste (30 i/s sur 60 Hz) et pour la
  4K, où le recalage de vitesse perdait des images (HEVC, ProRes).
- **Préférences** (anciennement « Video output ») en onglets : **Vidéo** (écran, décodage,
  **FPS**, calage des images, interpolation, adaptation de la fréquence de l'écran,
  **empêcher la mise en veille**), **Audio** (carte, volume, **délai de sortie** en ms, images
  ou mètres), **Mires de test**, **Mapping 4 coins**.
- **FPS** : l'écran de sortie est forcé sur la fréquence choisie (24 à 144 Hz) et la retrouve en
  quittant, sous Windows, macOS et Linux X11 (sous Wayland, message invitant à la régler dans
  le système).
- **Mires de synchro 25 et 60 i/s** : timecode, mouvement, images perdues (carrés 1/2 à 1/5),
  bip 1 kHz calé sur une image, son continu 440 Hz, zones de sécurité, recadrage, proportions.
- **Monitoring** : fenêtre flottante avec le retour de l'image de sortie, fps, CPU et GPU.
- Compteur d'**images perdues et retardées** cumulé sur tous les médias, avec remise à zéro
  (clic droit, bouton, OSC `output/drops/reset`).
- Moteur de sortie fiabilisé (audit du 10 novembre 2026, essais dans `tools/essai-moteur`) :
  - décocher la boucle d'un cue qui a un point de sortie n'arrête plus la sortie ;
  - le **fondu de sortie** d'une vidéo se fait de nouveau ;
  - un fichier **absent ou illisible** est signalé, et le cue précédent reste à l'écran ;
  - plus d'écran noir ni d'image d'un autre cue après une navigation rapide suivie d'un GO ;
  - le **retour image** suit toujours le dernier changement ; en affichage de secours, il montre
    ce qui est à l'écran (rotation, fondus, noir en fin de média) ;
  - Linux : chargement des médias aussi avec une libmpv antérieure à la 0.38.

### Télécommandes

- **OSC** (préfixe `/cuestar`, `/diaporama/…` accepté) avec **OSCQuery**, annonce **mDNS** et
  retour d'état (média, temps restant, cue en attente…) pour Companion. La liste des adresses
  est dans l'aide, plus dans la fenêtre, comme dans JingleStar.
- **MIDI**, consoles **Yamaha** et **Midas M32 / X32**, assignations avec mode apprendre,
  raccourcis clavier : les mêmes écrans que JingleStar.

### Projets et interface

- Projet **.cuestar** comme JingleStar : session, sauvegarde sûre, médias retrouvés s'ils ont
  bougé ; journal de la régie et de la sortie.
- Interface en **français ou en anglais** (choix gardé sur la machine).
- **Manuel** français et anglais (**F1**, bouton **? Aide**), dans sa propre fenêtre : on peut le
  déplacer hors de la régie, sur un autre écran par exemple.
- **Une fenêtre flottante passée derrière revient devant** : si Préférences, Monitoring,
  Télécommandes ou Aide est déjà ouverte mais cachée derrière la régie (ou réduite), un nouveau
  clic sur son bouton (ou dans le menu) la ramène au premier plan. On la ferme avec sa croix (l'aide
  aussi avec **F1**). De même, **Réglages…** ou **Informations sur le fichier…** sur un cue dont la
  fenêtre est déjà ouverte la ramène devant.
- Cuelist : **avancement du cue en cours bien visible**, avec une barre verte pleine en bas de la
  ligne et une tête de lecture par-dessus le nom.
- Icône CueStar plus lisible en grand comme en petit.

### Téléchargements

- Paquets prêts à l'emploi, avec **libmpv** et **MediaInfo** embarqués : installeur et zip
  portable **Windows**, **.dmg macOS** (Intel et Apple Silicon), **AppImage Linux**. Les licences
  (CueStar, mpv, FFmpeg, MediaInfo, bibliothèques Rust) sont livrées dans chaque paquet.
