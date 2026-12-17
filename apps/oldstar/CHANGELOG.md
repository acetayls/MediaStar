# Journal des modifications

## 0.0.6 (17 décembre 2026)

### Nouveautés

- **Onglet Companion sur la tablette** : l'émulateur web de Bitfocus Companion
  (`http://adresse:8000/emulator`) s'affiche dans OldStar, dans son propre onglet : la tablette ou
  l'iPad sert de pad Companion sans quitter la page. Il reste chargé quand on passe d'un onglet à
  l'autre. Boutons **Recharger** et **Ouvrir à part** (autre onglet du navigateur). Dans les
  Paramètres d'OldStar : case pour afficher l'onglet (cochée par défaut), adresse de Companion
  (vide : le PC d'OldStar) et port (8000).

### Améliorations et corrections

- **Console Yamaha CL/QL : vu-mètres des voies et des mix** : OldStar s'abonne à `MIXER:Current/Mix/PostOn`
  (adresse relevée sur une QL1, firmware V5.91a) et lit les valeurs en hexadécimal, comme la
  console les envoie. Avant, il demandait des adresses que la console ne connaît pas et rien ne
  bougeait. Les anciens réglages sont remplacés au chargement s'ils n'ont pas été modifiés. Les
  vu-mètres des voies d'entrée passent par le flux de CL/QL Editor (TCP 50000), que la console
  envoie sans session ; OldStar le lit en plus de la connexion texte (QL1 essayée, voie 1 à
  -12 dB et voie 2 à -24 dB).
- **M32 : vu-mètre du stéréo** sur la colonne ST, et **vu-mètres des bus corrigés**. Ils étaient
  lus dans `/meters/1` (indices 48 à 63), qui ne contient en fait que les voies puis les réductions
  de gain du gate et du compresseur (1.0 = aucune) : les 16 bus restaient à ~99 %. OldStar
  s'abonne maintenant aussi à `/meters/2` (49 valeurs relevées sur une M32R fw 4.13 : bus 1 à 16,
  matrices 1 à 6, main L et R aux indices 22 et 23, mono 24). Le stéréo prend le plus fort des
  deux côtés. Le simulateur M32 envoie les deux relevés. Vérifié sur la M32 avec un vrai signal (15/12/2026).
- **Vu-mètres à zones fixes** (toutes les consoles) : le vert occupe le bas, l'orange la zone de
  70 à 88 % et le rouge le haut de l'échelle, quel que soit le niveau instantané (avant, tout le
  remplissage changeait de couleur d'un coup).
- **Changement de console à chaud** : passer de Yamaha à M32 (ou à « aucune ») dans les réglages prend effet tout de suite, sans relancer OldStar. Les valeurs de l'ancienne console sont oubliées et la page se recharge.
- **Consoles CL/QL, protocole de base** (relevé sur une QL1) : onglet **DCA** (16 faders, ON et
  noms), **groupes de mute** (8 boutons, avec leurs noms), nom des voies, mix et DCA **à la
  couleur de la console**, et dans le détail d'une voie : touche **CUE**, **gain de préampli**
  (-6 à +66 dB), **pan** et **seuils** du gate et du compresseur. La QL1 est réglée sur ses
  32 voies mono (ses entrées stéréo ont d'autres adresses, pas encore affichées).
- **QL1 : l'EQ n'est plus proposé** : la console ne le donne pas par le réseau (ni EQ ni coupe-bas
  dans ses 257 paramètres) ; la page n'affiche plus que les envois, comme pour la DM3.
- **Console : le fader stéréo (ST) reste toujours à droite**, dans une colonne fixe : il ne défile
  plus avec les voies et reste visible quel que soit l'endroit où on est dans la rangée.
  Il s'affiche aussi sur les consoles CL/QL (avant, seulement la DM3).

## 0.0.5 (13 décembre 2026)

### Nouveautés

- **Aide : schéma d'installation type** (nouvelle section) : PC en filaire sur le réseau Dante,
  adaptateur USB-Ethernet vers la console, Wi-Fi diffusé par le PC, tablette sans appli.

### Améliorations et corrections

- **Un seul OldStar à la fois**, comme CueStar et JingleStar : un second lancement (double-clic,
  exe et accueil MediaStar en même temps) affiche « OldStar est déjà ouvert » et se referme. Les
  lancements d'essai (simulateurs, `--port`, `--console`) ne sont pas concernés.
- **Aide et Paramètres se referment au second clic** sur leur bouton de la barre du haut
  (avant, le clic ramenait seulement la fenêtre devant).
- **Aide** : le texte suit la largeur de la fenêtre (il était coupé à droite en la rétrécissant,
  et limité à une colonne étroite en l'agrandissant).

## 0.0.4 (6 décembre 2026)

### Console Yamaha

- **Yamaha DM3** : préréglage DM3 (16 voies, 6 mix) et préréglages QL1, QL5, CL1, CL3, CL5.
  En mode **Détecté** (par défaut), le nombre de voies et de mix suit le modèle annoncé par la
  console.
- **Plus de vu-mètres ni d'EQ proposés sur la DM3**, ni de commandes pour eux : sa spécification
  OSC/RCP (docs/DM3_osc_specs_v100_en.pdf) n'en contient pas (faders, ON, panoramiques, envois,
  noms, couleurs, liens, groupes de mute, scènes). OldStar ne leur envoie plus rien (la DM3
  répondait `UnknownAddress`), le détail d'une voie ne garde que les envois, avec une note.
- **Fader général (stéréo) et groupes de mute** de la DM3 dans l'onglet Console : le master
  est au bout de la rangée des voies, les groupes de mute sont une barre de boutons (rouge =
  groupe actif) avec leur nom de la console. Adresses prises dans la spécification de la DM3.
- **Liste fermée d'ordres vers la console Yamaha** : le serveur ne transmet plus que les
  adresses connues, avec numéros de voie et valeurs dans leurs limites (fader de -327,68 à
  +10 dB, ON 0/1) ; tout le reste est refusé et noté dans le journal.
- **Faders plus proches de la console** : graduation 10, 5, 0 (repère ambre), 5, 10, 20, 30, 40,
  50, 60, ∞ dB le long de la rainure (aux positions de la courbe du fader), repères intermédiaires,
  rainure sombre et bouchon sombre avec son trait blanc central, qui passe sur la graduation.
  Affichage seulement : rien de plus n'est envoyé à la console.

### Micros HF

- **Nouvel onglet « Micros HF » dans la fenêtre du PC** : un bloc par récepteur réglé, même
  s'il n'a jamais répondu, avec la marque, l'adresse et le port, un voyant, la raison de l'état
  (« injoignable (…) », « connecté », « liaison perdue (…) », « adresse invalide »…) et depuis
  combien de temps. Dessous, une ligne par voie : nom, fréquence, pile, RF A/B, audio, mute et
  alertes.
- **Shure : la liaison ne tombe plus quand le récepteur se tait.** Un récepteur au repos peut
  rester silencieux plus de 4 s ; OldStar le déclarait alors perdu et se reconnectait aussitôt,
  ce que l'AD4D refusait (erreur 10061). Il est maintenant interrogé toutes les 2 s, déclaré
  perdu après 10 s sans réponse seulement, et OldStar attend 6 s avant de se reconnecter.
- **Plusieurs récepteurs : plus de faux « hors ligne » après Enregistrer.** Les anciennes
  liaisons, encore en train de s'arrêter, écrivaient leur état sur la position d'un autre
  récepteur de la nouvelle liste. Elles n'écrivent plus rien, et un nouvel enregistrement
  n'est plus affiché comme une perte de liaison.
- **Courbes sur la tablette** : chaque micro de l'onglet Micros a une timeline avec la pile,
  l'antenne A, l'antenne B et l'audio, sur 5, 15 ou 30 minutes au choix. Le PC enregistre un
  point par seconde (30 minutes gardées, même quand la tablette n'est pas sur l'onglet) et la
  page lit la suite toutes les 2 s (`GET /mics/history`). L'historique repart de zéro quand on
  enregistre les réglages.
- Le journal garde les premiers messages envoyés par un récepteur Shure et la raison d'une perte.
- **Couleur de fond par micro**, réglée **dans l'onglet Micros HF du PC** (colonne « Couleur » de
  chaque voie : `+` pour en choisir une, ✕ pour la retirer). Elle colore la carte du micro sur la
  tablette (textes sombres sur fond clair) et le nom dans l'onglet du PC. Une alerte grave repasse
  la carte en rouge. Changer une couleur ne coupe aucune liaison.
- **Ordre des récepteurs** : boutons ▲ ▼ au-dessus de chaque récepteur dans l'onglet Micros HF
  du PC ; l'ordre est enregistré et c'est aussi celui de la tablette.
- **Un cadre complet par récepteur sur la tablette** : en-tête (marque, modèle, adresse, voyant
  vert, orange ou rouge selon les voies en ligne) et, dedans, une carte par voie.

### JingleStar sur la tablette

- **Nouvel onglet « JingleStar »** (le précédent « Applis » devient « CueStar » : la carte
  JingleStar n'y est plus). Un bloc par module actif de JingleStar, **avec les mêmes symboles,
  couleurs et disposition que dans JingleStar** :
  - **pad de jingles** en grille de **3 colonnes sur 4 lignes** (12 emplacements), couleur sombre au
    repos et vive en lecture, cadre vert, barre d'avancement avec temps écoulé et restant ; un
    toucher lance ou arrête le jingle ;
  - **playlist** : précédent, GO, pause, stop, suivant (symboles dessinés comme ceux de
    JingleStar), puis les interrupteurs Aléatoire et Tout boucler avec leur voyant ;
  - **conduite GO** : cue en attente (SUIVANT), grand GO, puis Précédent, Pause (devient
    Reprendre), Arrêter et Suivant.
  Chaque module a son bouton Stop, et **Tout arrêter** est en haut.
- OldStar lit l'état de JingleStar par OSCQuery (port OSC + 1, soit 8001 par défaut) et lui envoie
  les ordres en OSC, sans rien changer à JingleStar. Il faut y activer OSC et OSCQuery
  (Télécommandes → OSC). Les adresses envoyées sont fabriquées par OldStar d'après une liste
  fermée, jamais prises telles quelles dans la page.

### Point d'accès Wi-Fi

- **Le PC peut créer son propre réseau Wi-Fi pour les tablettes**, sans routeur : bouton
  **Démarrer le point d'accès** dans Connexion, QR code **Rejoindre ce Wi-Fi** à scanner avec la
  tablette, adresse de la page mise à jour toute seule. Nom, mot de passe, 2,4 GHz pour les
  vieilles tablettes, démarrage au lancement et arrêt à la fermeture dans les Paramètres.
- Windows : Point d'accès mobile de Windows (il faut une connexion à partager, même sans
  Internet). Linux : NetworkManager. macOS : Apple ne le permet pas à une appli, le bouton ouvre
  Réglages > Partage.

### Interface

- **Paramètres derrière un engrenage**, comme dans CueStar : ils s'ouvrent dans une fenêtre à
  part. La barre du haut garde les onglets Connexion et Journal.

### Fiabilité (audit de la suite)

- **Réglages jamais perdus** : `oldstar.json` est écrit par fichier temporaire puis renommé,
  l'ancien gardé en `.bak` ; un fichier illisible est mis de côté et la copie reprise, au lieu
  d'être remplacé par les valeurs par défaut (console, récepteurs, mot de passe Wi-Fi).
- **Essais à part** : avec un simulateur, les faux micros, `--port` ou `--console`, ce qui est
  enregistré va dans `oldstar-essai.json` ; l'adresse de la vraie console reste.
- **Liste fermée M32** comme pour les Yamaha (voies, bus, bandes, envois dans les limites ;
  noms de 12 caractères au plus). Elle suit la console dont la liaison tourne vraiment ; aucune
  valeur avec un caractère de contrôle n'est transmise.
- **Un enregistrement ne relance que les liaisons concernées** : cocher une option du point
  d'accès ne coupe plus la console ni les récepteurs HF.
- Un ordre refusé ou perdu (console coupée) rend à la tablette la vraie valeur.
- Glisser interrompu (Wi-Fi coupé) : le bouton de la souris est relâché après 8 s.
- Serveur de la page : lignes de 8 Ko et 128 connexions au plus.
- « load » répétés par la page : plus de file sans fin vers la console ; M32 : les ordres
  passent même quand la console envoie beaucoup.
- EQ et coupe-bas Yamaha : adresses et valeurs contrôlées.
- Retours d'état acceptés de l'appli ou de la console seulement (adresse et port).
- Lecture OSCQuery de JingleStar bornée ; point d'accès : un démarrage ou un arrêt n'est plus
  perdu ; fenêtre d'une appli figée : pas de capture.
- Une erreur interne de l'affichage ne coupe plus les liaisons.

## 0.0.3 — 2 décembre 2026

### Interface

- **Barre du haut plus lisible** (la même dans toutes les applis de la suite) : 56 px de haut,
  toutes les commandes en 40 px avec un cadre visible. Onglet actif en jaune plein, texte noir,
  les autres en texte clair. Onglets au centre de la barre ; Aide en icône cadrée.

## 0.0.2 — 26 novembre 2026

Première version d'OldStar : une télécommande qui s'ouvre dans le navigateur d'une vieille
tablette ou d'un vieux téléphone, sans rien installer dessus. Le PC qui fait tourner OldStar sert
la page sur le réseau local.

### Nouvelle numérotation

- **Toutes les applis de la suite repartent du même numéro de version** : MediaStar, JingleStar,
  CueStar, OldStar et SweepStar sortent ensemble en 0.0.2, publiées dans la même release
  MediaStar. Chaque appli garde son exécutable et son propre journal des modifications.

### Barre du haut

- **Barre du haut commune à la suite** : logo d'OldStar, nom (« Star » en jaune) et onglets
  Connexion, Journal, Paramètres en contrôle segmenté, aux mêmes tailles que dans les autres
  applis.

### Micros HF

- Nouvel onglet **Micros** sur la tablette : une carte par micro HF avec son nom, sa fréquence,
  la pile (barres, temps restant ou pourcentage), la HF des deux antennes, le niveau audio avec
  sa crête, le mute et les alertes (pile faible, HF faible, saturation, interférence, émetteur
  coupé, chiffrement). Une alerte grave ou un récepteur hors ligne passe la carte en rouge.
- Récepteurs **Sennheiser** EM 300/500 G3 et EM 2000/2050, et **Shure** Axient Digital AD4D et
  AD4Q, à ajouter dans **Paramètres → Micros HF** (marque, adresse IP). L'EM 100 G3 n'a pas de
  prise réseau : il ne peut pas être suivi.
- Sur le PC, l'onglet Connexion indique combien de micros sont en ligne et lesquels sont en
  alerte.
- Essai sans matériel : `oldstar --simulateur-micros` (un faux EM 2000 et un faux AD4D).

### Langue et console facultative

- **OldStar en anglais ou en français**, au choix dans **Paramètres → Langue** : fenêtre du PC,
  page de la tablette (onglets, boutons, messages) et aide. Anglais par défaut. Le changement
  s'applique dès l'enregistrement ; les tablettes connectées se rechargent seules dans la
  nouvelle langue. Les libellés par défaut des boutons CueStar et JingleStar et des raccourcis
  de fenêtres suivent la langue ; ceux modifiés à la main restent tels quels. Le Journal reste
  en français. `--lang en` ou `--lang fr` choisit la langue pour un lancement.
- **Aucune console** : nouveau choix dans **Paramètres → Console**, pour n'utiliser que les
  onglets Applis et Fenêtres. OldStar ne cherche alors aucune console et l'onglet Console
  disparaît de la tablette. Aussi au lancement : `--console aucune`.

### Aide

- **Aide** complète d'OldStar, en français et en anglais : prise en main, fenêtre du PC, page de
  la tablette onglet par onglet, essai sans console, en cas de problème.
- Sur le PC : bouton **Aide** (livre) dans la barre du haut, ou touche **F1**. La version
  d'OldStar (« OldStar v0.0.1 ») est dans le titre de la fenêtre d'aide et en haut à droite.
- Sur la tablette : onglet **Aide**, avec la même aide et la version d'OldStar. Sur les très
  petits écrans (iPhone 4S), l'état de la liaison se réduit à sa pastille de couleur pour
  laisser la place aux quatre onglets.

### Sur le PC

- **Fenêtre OldStar** : l'adresse à taper sur la tablette, en grand, avec son **QR code** à
  scanner ; le choix de la carte réseau s'il y en a plusieurs ; l'état de la console
  (connectée ou non, modèle) et le nombre d'appareils connectés ; boutons **Copier
  l'adresse** et **Ouvrir la page sur ce PC**. Fermer la fenêtre arrête OldStar.
- Onglet **Journal** : tous les messages d'OldStar (démarrage, adresses, appareils qui se
  connectent, console, erreurs, touchers reçus), horodatés, avec **Copier** et **Effacer**.
  Ils sont aussi écrits dans `oldstar.log`, dans le dossier de réglages.
- Onglet **Paramètres** : port de la page, console (Yamaha ou M32) et son adresse IP, choix
  libre des fenêtres. Le port et le type de console prennent effet au lancement suivant.
- Les réglages sont dans `oldstar.json`, créé au premier lancement dans le dossier de
  réglages d'OldStar. Au premier lancement, Windows demande d'autoriser OldStar dans le
  pare-feu : il faut accepter pour que les tablettes le joignent.
- `oldstar --sans-fenetre` : sans fenêtre, le journal s'affiche dans la console.
- **Essai sans console** : `oldstar --simulateur` lance une fausse QL1 sur le PC et s'y
  connecte (faders qui bougent tout seuls, vu-mètres factices).
- **Icône OldStar** sur l'exécutable, la fenêtre et la barre des tâches, et sur la page web
  (onglet du navigateur, et icône de l'écran d'accueil quand on ajoute la page sur l'iPad).
- Un seul fichier exécutable, sans DLL à côté ; fonctionne sous Windows, macOS et Linux
  (la capture des fenêtres marche sous Windows et macOS).

### Appareils pris en charge

- **iOS 9 et plus** sur iPad 2, iPad 3, iPad mini 1, iPhone 4S et iPod touch 5 (Safari), et
  **Android 4.4 et plus** (navigateur d'origine ou Chrome). Autrement dit, la plupart des
  appareils sortis depuis 2011.
- Ajoutée à l'écran d'accueil (« Sur l'écran d'accueil » dans Safari), la page s'ouvre en plein
  écran comme une appli, sans barre d'adresse.
- Les boutons réagissent dès qu'on lève le doigt, sans le petit délai habituel des pages web sur
  tablette ; la page ne rebondit plus quand on la fait glisser, seules les listes défilent.
- La liaison avec le PC passe en temps réel. Si le réseau ou un vieux navigateur la bloque,
  OldStar bascule tout seul sur une liaison plus lente mais qui passe partout (« En ligne
  (lent) » en haut à droite). Après une coupure du Wi-Fi, la page se reconnecte seule et
  reprend là où elle en était.

### Onglet Console (Yamaha CL/QL)

- Une tranche par voie d'entrée, ou par mix (bouton **Entrées / Mix**) : nom de la voie,
  vu-mètre, fader, valeur en dB et bouton **ON**. Les tranches défilent de gauche à droite.
- Le fader se déplace en glissant le doigt depuis n'importe où sur la tranche : le poser ne fait
  pas sauter le niveau. Sa course suit celle d'un fader de console (−∞ en bas, 0 dB aux trois
  quarts, +10 dB en haut).
- **EQ / Envois** ouvre le détail d'une voie. L'égaliseur ressemble à l'écran d'une CL/QL :
  courbe de réponse dessinée, points des bandes à faire glisser sur la courbe (fréquence et
  gain), et pour chaque bande LOW / LOW-MID / HIGH-MID / HIGH des encodeurs **GAIN**, **FREQ**
  et **Q** qu'on tourne en glissant le doigt vers le haut ou le bas. LOW en cloche ou en
  plateau, HIGH en cloche, en plateau ou en coupe-haut (LPF) ; **HPF** séparé (ON et
  fréquence) ; **EQ ON** et **FLAT** (tous les gains à 0). Plages de la console : gain
  ±18 dB, fréquence 20 Hz – 20 kHz, Q 0,10 – 16. Sous l'égaliseur, les niveaux des envois vers
  chaque mix avec leur bouton ON.
- **SENDS ON FADER** : on choisit un mix (un bus sur la M32), et les faders et les ON des tranches règlent alors
  l'envoi de chaque voie vers ce mix. Un bandeau jaune rappelle le mode et le mix ; **Retour
  aux faders** revient aux faders principaux.
- Les changements faits sur la console ou par une autre tablette s'affichent aussitôt. Les
  vu-mètres ne tournent que quand l'onglet Console est affiché, pour ménager le Wi-Fi et la
  batterie.

### Console Midas M32 / Behringer X32

- OldStar pilote aussi une **M32** (ou une X32), au choix de la Yamaha dans les réglages
  (`console`, ou `--console m32` au lancement). L'onglet Console marche pareil : tranches,
  faders, ON, noms, vu-mètres, égaliseur 4 bandes avec types de bande et HPF, envois vers les
  16 bus et Sends on Fader. 32 voies et 16 bus par défaut (réglables).
- **Essai sans console** : `oldstar --simulateur-m32` lance une fausse M32 sur le PC (OSC,
  port UDP 10023) et s'y connecte.

### Onglet Applis

- Les boutons de CueStar et de JingleStar (GO, Stop, Pause, cue précédent ou suivant, Noir…),
  en grand ; le voyant vert indique que l'appli répond. Pour CueStar, le nom du cue en attente,
  le média à l'écran et le temps restant.
- **JingleStar se pilote vraiment** : les boutons Cue préc., Cue suiv., Pause cues et
  Playlist ▶/❚❚ visent désormais la première Cuelist et la première playlist du projet
  JingleStar, où qu'elles soient (avant : modules 1 et 2 seulement, sans effet sur un projet
  neuf). Le voyant passe au vert quand JingleStar répond, et la carte affiche le cue en attente,
  son temps restant et le morceau. Les réglages déjà enregistrés sont repris d'eux-mêmes, sauf
  les boutons modifiés à la main. Dans JingleStar, le pilotage OSC doit être activé
  (**Télécommandes → OSC**, port 8000).

### Onglet Fenêtres

- L'image d'une fenêtre du PC, mise à jour plusieurs fois par seconde et ajustée à la place
  disponible sans faire défiler la page (bouton **Taille réelle / Ajuster**).
- **Raccourcis** en tête de liste (Lake Controller, éditeur CL/QL, zones agrandies), puis
  **n'importe quelle fenêtre ouverte du PC** (bouton **Actualiser**) ; une fenêtre réduite
  dans la barre des tâches est signalée, car elle ne peut pas s'afficher. Le choix libre se
  désactive dans `oldstar.json` (`free_windows`).
- **Lake Controller** est retrouvé quelle que soit sa version : par le nom du programme
  (`lake*.exe`), et non plus par le titre exact. Chaque raccourci peut chercher par bout de
  titre (plusieurs possibles séparés par « | »), par nom de programme (avec * et ?) et par
  dossier d'installation ; si plusieurs fenêtres conviennent, la plus grande est prise.
- L'image seule par défaut : les touchers ne cliquent dans la fenêtre qu'après **Toucher =
  clic**. Appui court = clic, deux appuis rapprochés = double-clic, appui long = clic droit,
  glisser = glisser-déposer ; boutons **Molette ▲ / ▼**.
- **Glisser** (déplacer un module dans Lake…) : toujours fait avec de vrais mouvements de
  souris, même en mode arrière-plan, et au rythme d'une main (curseur posé, bouton enfoncé et
  maintenu un instant, petits pas réguliers, pause avant de relâcher). Dans Lake, le module se
  pose ensuite d'un clic, comme à la souris. Ce rythme se règle dans
  `oldstar.json` (`drag`). Le Journal indique à la fin de chaque glisser combien de
  déplacements sont arrivés de la tablette.
- **Clic en arrière-plan** (la fenêtre reçoit le clic sans passer devant, choisi d'office
  quand la page est ouverte sur le PC lui-même) ou **au premier plan** (vrais clics souris, la
  fenêtre passe devant). Certaines applis ignorent les clics en arrière-plan (DirectX,
  certaines applis Qt ou .NET) : il faut alors le premier plan.
- Un gros bouton **◀ Fermer** reste toujours en haut, hors de l'image, et la touche Échap
  coupe les clics puis revient à la liste : on ne reste plus coincé dans une fenêtre.
- **Capture des fenêtres sur Mac** (Intel et Apple Silicon) : image des fenêtres par
  ScreenCaptureKit (macOS 14 et plus, ancienne méthode avant), clics, double-clics, clic droit,
  glisser et molette, au premier plan ou en arrière-plan. macOS demande deux autorisations au
  premier usage, dans Réglages Système › Confidentialité et sécurité : **Enregistrement de
  l'écran** (puis relancer OldStar) et **Accessibilité** ; le Journal le rappelle. Une fenêtre
  réduite dans le Dock ou posée sur un autre bureau est signalée comme réduite. Paquet
  `OldStar.app` (Intel, Apple Silicon ou universel) et image disque préparés.
- Sous Linux, pas de capture des fenêtres : l'onglet l'indique.
