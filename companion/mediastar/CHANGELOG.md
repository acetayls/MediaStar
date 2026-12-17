# Module Companion MediaStar : journal des modifications

## 0.0.6 (17 décembre 2026)

### Nouveautés

- **GO BACK** (il faut JingleStar ou CueStar 0.0.6) : annule le dernier GO d'une Cuelist (ce
  qu'il a lancé s'arrête en fondu, son cue revient en attente). Actions **GO BACK (first GO
  module)** et **Cue list: GO BACK** pour JingleStar, choix **GO BACK** dans **Cue list:
  transport** pour CueStar ; boutons tout prêts **GO BACK** (orange) à côté des GO.
- **CueStar : nouveautés de la 0.0.5 pilotables** (il faut CueStar 0.0.6) : actions **Sortie
  NDI : marche / arrêt / bascule**, **Diaporama : masquer / réafficher le média n°** et
  **Cuelist : texte du cue Texte n°** (variables acceptées, `\n` pour aller à la ligne).
  Variables `slide_next` (média NEXT du diaporama), `slide_next_in` (temps avant lui),
  `pres_next` (page que « suivante » affichera), `ndi_on` et `ndi_receivers` (récepteurs NDI
  connectés), retour « Sortie NDI allumée ». Boutons tout prêts : **NDI** (vert quand la sortie
  NDI est allumée, nombre de récepteurs) ; le bouton **NEXT** du diaporama affiche le média
  suivant et le temps avant lui ; **page suivante** de la Présentation affiche aussi la page NEXT.
- **Prêt pour la boutique de modules de Companion** : le module s'appelle désormais
  `mediastar-suite` (nom imposé par Bitfocus, sous la forme fabricant-produit) et apparaît comme
  « MediaStar (JingleStar, CueStar) ». Les connexions créées avec l'ancien module `mediastar`
  sont reprises automatiquement. Le paquet à importer devient `mediastar-suite-<version>.tgz`.

## 0.0.5 (13 décembre 2026)

- Pas de changement : version alignée sur celle de la suite.

## 0.0.4 (6 décembre 2026)

- **« Ajuster le volume » n'envoie plus rien si le volume actuel est inconnu** (OSCQuery coupé,
  emplacement vide) : il partait de 0 dB, et un −1 dB sur un module à −25 dB l'envoyait à
  −1 dB. Un avertissement est noté dans le journal du module.

## 0.0.3 (2 décembre 2026)

- **CueStar : boutons de la Présentation** : nouvelle catégorie de boutons tout prêts (LANCER
  depuis la première page, depuis la page sélectionnée, page suivante avec « page / total »,
  précédente, première, dernière, écran noir, arrêt) et actions correspondantes, dont « aller à
  la page n° ». Le bouton de lancement et la page suivante passent au vert quand une page est à
  l'écran.
- **CueStar : le bouton lecture/pause du diaporama a sa propre couleur** : vert quand le
  diaporama tourne, orange en pause. Il ne change plus la couleur du bouton lecture/pause de la
  Cuelist, qui ne suit plus que la pause de la Cuelist.
- **CueStar : la pause du diaporama lancé depuis Companion répond** (correction faite dans
  CueStar : le diaporama se figeait quand un cue de la Cuelist était prêt à partir).
- CueStar : réglage « passage manuel » du diaporama ajouté à l'action des réglages.
- Variables CueStar : page à l'écran et nombre de pages de la Présentation, module qui tient la
  sortie.
- Les boutons de la Présentation et la pause séparée demandent un CueStar plus récent que la
  0.0.2 ; avec la 0.0.2, le bouton de la Cuelist ignore déjà la pause d'un diaporama en cours.

## 0.0.2 (26 novembre 2026)

- Premier module Bitfocus Companion pour piloter JingleStar et CueStar depuis Companion ou un Stream Deck.
- Une connexion par appli : JingleStar ou CueStar, adresse du PC, ports OSC et OSCQuery, préfixe.
- JingleStar : arrêt général, GO, volume et mode des modules, jingles (lancer, arrêter, basculer, volume), playlist (lecture, morceau n°, pause, suivant, précédent, aléatoire, boucle), cuelist (GO, cue suivant ou précédent, cue n° en attente, pause).
- CueStar : noir, transport de la cuelist, cue en attente, aller au cue, boucle, transition ; transport et réglages du diaporama.
- Boutons qui reflètent l'état : couleur du jingle (vive quand il joue), nom et temps restant, titre du morceau, cue en attente, pause, noir.
- Boutons tout prêts (presets) : grille de 12 jingles par module, transport playlist, GO avec le nom du cue, transport CueStar.
- Compatible avec Companion 4.0 à 5.1.
- Boutons tout prêts : textes (PLAY, PAUSE, STOP, PREV, NEXT) à la place des symboles que Companion n'affiche pas.
- Boutons tout prêts : un retour d'état (pause, lecture…) ne fait plus disparaître le texte du bouton (le bouton lecture/pause de CueStar devenait vide en pause).
- Barre d'avancement en bas des boutons : jingle, morceau de la playlist, cue qui sonne, média de CueStar (feedback « Progress bar », couleur et hauteur réglables), ajoutée aux boutons tout prêts.
