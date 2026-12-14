# Aide d'OldStar

OldStar transforme une vieille tablette ou un vieux téléphone en télécommande, sans rien
installer dessus : le PC qui fait tourner OldStar sert une page web sur le réseau local, et la
tablette l'ouvre dans son navigateur. Depuis cette page, on pilote une console **Yamaha CL/QL**
ou **Midas M32 / Behringer X32**, les boutons de **CueStar** et de **JingleStar**, et on voit
(et touche) des **fenêtres du PC**, comme Lake Controller. La console est facultative : sans elle,
OldStar ne propose que les onglets Applis et Fenêtres.

## Prise en main

1. Lancez OldStar sur le PC. Au premier lancement, Windows demande d'autoriser OldStar dans le
   pare-feu : acceptez, sinon les tablettes ne pourront pas le joindre.
2. Branchez la tablette sur le même réseau (Wi-Fi) que le PC.
3. Sur la tablette, ouvrez le navigateur et tapez l'adresse affichée en grand dans l'onglet
   **Connexion** (par exemple `http://192.168.1.20:8080/`), ou scannez le **QR code**.
4. En haut à droite de la page, **En ligne** (vert) indique que la tablette parle au PC.
5. Dans **Paramètres** (engrenage), choisissez la langue, la console (ou **Aucune**) et son adresse IP,
   puis **Enregistrer**.

Astuce : dans Safari, **Partager → Sur l'écran d'accueil** ajoute OldStar comme une appli ; elle
s'ouvre alors en plein écran, sans barre d'adresse.

Appareils pris en charge : iOS 9 et plus (iPad 2, iPad 3, iPad mini 1, iPhone 4S, iPod touch 5)
et Android 4.4 et plus (navigateur d'origine ou Chrome).

## Installation type

Le PC de régie est en filaire sur le réseau Dante (switch), et relié au port **NETWORK** de la
console par un adaptateur USB-Ethernet. Il diffuse lui-même le Wi-Fi des tablettes avec son
point d'accès (onglet **Connexion**) : les tablettes le rejoignent en scannant le QR code, puis
ouvrent la page dans leur navigateur, sans rien installer.

![PC sur le réseau Dante et sur la console, tablette sur le Wi-Fi du PC](../../../docs/schemas/oldstar-installation.png)

Le câble Dante donne aussi à Windows la connexion à partager : le point d'accès mobile démarre
même sans Internet. Dans **Paramètres → Console**, l'adresse IP de la console est celle du
réseau de l'adaptateur.

## La fenêtre du PC

### Barre du haut

| Élément | Rôle |
|---|---|
| **Connexion** | Adresse à taper sur la tablette, QR code, état de la console et des appareils |
| **Journal** | Tous les messages d'OldStar, horodatés |
| Engrenage | **Paramètres**, dans une fenêtre à part : langue, port de la page, console, micros HF, point d'accès Wi-Fi |
| Livre | Ouvre cette aide (touche **F1**) |
| **Quitter** | Arrête OldStar |

Fermer la fenêtre arrête OldStar : les tablettes passent alors **Hors ligne**.

### Connexion

- L'adresse à taper sur la tablette, en grand, et son **QR code**.
- **Copier l'adresse** et **Ouvrir la page sur ce PC** (pour vérifier la page sans tablette).
- **Carte réseau** : si le PC en a plusieurs (Wi-Fi, câble, carte virtuelle…), choisissez celle
  du réseau de la tablette. **Actualiser les adresses** après avoir branché un câble.
- L'état de la console (connectée ou hors ligne, modèle) et le nombre d'appareils connectés.
- **Point d'accès Wi-Fi de ce PC** : sans routeur, le PC crée lui-même un réseau Wi-Fi pour
  les tablettes. **Démarrer le point d'accès**, puis scannez le QR code **Rejoindre ce Wi-Fi**
  avec la tablette (iOS 11 et Android 10 et plus ; sinon tapez le nom et le mot de passe
  affichés). L'adresse de la page passe sur ce réseau toute seule.
  - **Windows** : utilise le **Point d'accès mobile** de Windows. Il faut une connexion à
    partager (câble Ethernet ou Wi-Fi), même sans Internet ; sans aucune connexion, Windows
    refuse. Le PC prend en général l'adresse 192.168.137.1.
  - **Linux** : NetworkManager crée le réseau (pas besoin d'autre connexion). La carte Wi-Fi
    quitte en général le réseau auquel elle était connectée. Adresse du PC : 10.42.0.1.
  - **macOS** : Apple ne laisse pas une appli créer un point d'accès. Le bouton ouvre
    **Réglages > Partage > Partage Internet**, à régler à la main (il faut aussi une autre
    connexion à partager).

### Journal

Démarrage, adresses, appareils qui se connectent, console, erreurs, touchers reçus. **Copier**
met tout le journal dans le presse-papiers (utile pour signaler un problème), **Effacer** le
vide. Il est aussi écrit dans `oldstar.log`, dans le dossier de réglages.

### Paramètres

L'engrenage de la barre du haut ouvre les paramètres dans une fenêtre à part.

| Réglage | Rôle |
|---|---|
| Langue | Anglais ou français, pour cette fenêtre et pour la page de la tablette |
| Port de la page | Port HTTP de la page (8080 par défaut) |
| Console | **Aucune**, Yamaha CL/QL/DM3 ou Midas M32 / X32 |
| Adresse IP et port | Où joindre la console |
| Modèle (Yamaha) | **Détecté** : voies et mix pris du modèle annoncé par la console ; ou un préréglage (QL1, QL5, CL1, CL3, CL5, **DM3** : 16 voies et 6 mix) ; ou **Personnalisé** |
| Fenêtres du PC | La page peut afficher n'importe quelle fenêtre ouverte, ou seulement les raccourcis |
| Micros HF | Récepteurs suivis dans l'onglet Micros : marque, adresse IP, port (0 = habituel), case pour l'activer |
| Companion | Onglet **Companion** sur la page, adresse du PC de Companion (vide : ce PC) et port de son interface web (8000 par défaut) |
| Point d'accès Wi-Fi | Nom du réseau, mot de passe (8 caractères au moins), 2,4 GHz (vieilles tablettes), démarrage au lancement, arrêt à la fermeture, carte Wi-Fi (Linux) |

La langue s'applique dès qu'on **Enregistre** : les pages ouvertes sur les tablettes se
rechargent dans la nouvelle langue. Le port et le choix de la console prennent effet au
lancement suivant ; une nouvelle adresse de console est prise aussitôt. Tout est enregistré dans `oldstar.json`, dans le dossier de
réglages d'OldStar (le chemin est rappelé en bas de la fenêtre).

DM3 : sur la console, **SETUP > NETWORK**, choisissez **For Mixer Control** et une adresse IP
fixe. Ses 2 entrées stéréo ne sont pas affichées. L'EQ, le HPF et les vu-mètres n'ont pas encore
été essayés sur une vraie DM3.

## Sur la tablette

### Bandeau du haut

Les onglets **Console** (absent quand la console est **Aucune**), **Micros** (s'il y a des
récepteurs dans les réglages), **Applis**, **Fenêtres**, **Companion** (s'il est coché dans les
Paramètres) et **Aide**, puis l'état de la liaison :

| Voyant | Signification |
|---|---|
| **En ligne** (vert) | Liaison en temps réel |
| **En ligne (lent)** (vert) | Le réseau ou le navigateur bloque le temps réel : liaison plus lente qui passe partout |
| **Connexion…** (jaune) | Recherche du PC |
| **Hors ligne** (rouge) | PC injoignable ; la page se reconnecte seule et reprend où elle en était |

Sur un très petit écran, l'état se réduit à sa pastille de couleur.

L'onglet **Companion** affiche l'émulateur web de Bitfocus Companion : la tablette devient un
pad Companion. Il reste chargé quand on change d'onglet. **Recharger** le relance ;
**Ouvrir à part** l'ouvre dans un autre onglet du navigateur (utile si la page reste vide).

### Console

- Une tranche par voie d'entrée, ou par mix (bouton **Entrées / Mix**) : nom, vu-mètre, fader,
  valeur en dB et bouton **ON**. Les tranches défilent de gauche à droite.
- Le fader se déplace en glissant le doigt depuis n'importe où sur la tranche : le poser ne fait
  pas sauter le niveau. Sa course suit celle d'un fader de console (−∞ en bas, 0 dB aux trois
  quarts, +10 dB en haut).
- **EQ / Envois** ouvre le détail d'une voie : courbe de l'égaliseur, points des bandes à faire
  glisser (fréquence et gain), encodeurs **GAIN**, **FREQ** et **Q** à tourner en glissant le
  doigt vers le haut ou le bas, type des bandes LOW et HIGH, **HPF**, **EQ ON** et **FLAT**.
  En dessous, les envois vers chaque mix avec leur bouton ON.
- **SENDS ON FADER** : choisissez un mix (un bus sur la M32) ; les faders et les ON règlent
  alors l'envoi de chaque voie vers ce mix. Un bandeau jaune rappelle le mode ; **Retour aux
  faders** revient aux faders principaux.
- Ce qui change sur la console ou sur une autre tablette s'affiche aussitôt. Les vu-mètres ne
  tournent que quand l'onglet Console est affiché, pour ménager le Wi-Fi et la batterie.

### Micros

Une carte par micro HF, mise à jour plusieurs fois par seconde :

- le nom de la voie, sa fréquence, la marque et le modèle du récepteur ;
- la **pile** (cinq barres, et le temps restant sur Shure ou le pourcentage sur Sennheiser) ;
- la **HF** des antennes A et B (l'antenne active en gras ; en dBm sur Shure) ;
- le niveau **audio** (barre verte, rouge près de la saturation, trait jaune pour la crête) ;
- **MUTE** quand la sortie du récepteur est coupée ;
- les alertes en rouge : pile faible, HF faible, saturation, interférence, émetteur coupé,
  erreur de chiffrement. Une alerte grave (pile, HF, interférence, chiffrement) ou un récepteur
  hors ligne passe la carte en rouge ; une voie sans émetteur allumé est grisée.

Récepteurs pris en charge : **Sennheiser** EM 300/500 G3 et EM 2000/2050 (réseau en face
arrière, micrologiciel 1.7.0 ou plus ; l'EM 100 G3 n'a pas de réseau et ne peut pas être suivi),
et **Shure** Axient Digital AD4D et AD4Q. Ajoutez-les dans **Paramètres → Micros HF** avec leur
adresse IP ; ils doivent être sur le même réseau que le PC. Le récepteur Shure reçoit OldStar
comme un système de contrôle (AMX, Crestron) : normalement rien à régler dessus.

### Applis

Les boutons de CueStar et de JingleStar (GO, Stop, Pause, cue précédent ou suivant, Noir…), en
grand. Le voyant vert indique que l'appli répond. Pour CueStar : le cue en attente, le média à
l'écran et le temps restant. Pour JingleStar : le cue en attente, son temps restant et le
morceau ; les boutons de cues agissent sur la première Cuelist du projet, celui de playlist sur
la première playlist. Dans JingleStar, activez d'abord le pilotage OSC (**Télécommandes → OSC**,
port 8000) ; si OldStar tourne sur un autre PC, mettez l'adresse IP de celui de JingleStar dans
`oldstar.json`.

### Fenêtres

- Choisissez un **raccourci** (Lake Controller, éditeur CL/QL, zones agrandies) ou n'importe
  quelle fenêtre ouverte du PC (**Actualiser** pour mettre la liste à jour). Une fenêtre
  réduite dans la barre des tâches ne peut pas s'afficher : elle est signalée.
- Toucher l'image clique dans la fenêtre : appui court = clic, deux appuis rapprochés =
  double-clic, appui long = clic droit, glisser = glisser-déposer. Glisser à **deux doigts**
  fait défiler (molette sur un PC).
- **Clic : premier plan** (vrais clics souris, la fenêtre passe devant) ou **Clic :
  arrière-plan** (la fenêtre reçoit le clic sans passer devant). Certaines applis ignorent les
  clics en arrière-plan : passez alors au premier plan.
- **Taille réelle / Ajuster** : image à sa taille, ou ajustée à l'écran. **Plein écran** ne
  laisse que l'image ; la **✕** dans le coin en sort.
- **◀ Fermer**, toujours en haut, revient à la liste (touche Échap sur un PC).

La capture des fenêtres marche sous Windows et sous macOS (pas sous Linux). Sur Mac, il faut
autoriser OldStar deux fois, dans **Réglages Système › Confidentialité et sécurité** :
**Enregistrement de l'écran** pour voir les fenêtres (puis relancer OldStar), et
**Accessibilité** pour que les touchers cliquent. macOS les demande au premier usage.

### Aide

Cette aide, lisible sur la tablette.

## Essai sans console

- `oldstar --simulateur` lance une fausse Yamaha QL1 sur le PC et s'y connecte (faders qui
  bougent seuls, vu-mètres factices).
- `oldstar --simulateur-m32` fait de même avec une fausse M32.
- `oldstar --simulateur-micros` ajoute un faux récepteur Sennheiser et un faux Shure AD4D à deux
  voies pour essayer l'onglet Micros (ils ne sont enregistrés que si on enregistre les
  Paramètres pendant l'essai).
- `oldstar --console aucune` démarre sans console, `oldstar --lang fr` (ou `en`) choisit la
  langue pour ce lancement.
- `oldstar --sans-fenetre` tourne sans fenêtre ; le journal s'affiche dans la console.

## En cas de problème

| Symptôme | À vérifier |
|---|---|
| La tablette n'ouvre pas la page | Même réseau que le PC ? Bonne carte réseau dans **Connexion** ? OldStar autorisé dans le pare-feu ? |
| **Hors ligne** sur la tablette | OldStar tourne-t-il encore ? Le Wi-Fi de la tablette est-il en veille ? |
| Console **hors ligne** | Adresse IP et port dans **Paramètres** ; la console est-elle sur le même réseau ? |
| Pas d'onglet Micros | Aucun récepteur coché dans **Paramètres → Micros HF** |
| Récepteur hors ligne | Bonne adresse IP ? Même réseau ? Sur Sennheiser, réseau activé dans le menu et micrologiciel 1.7.0 ou plus |
| Point d'accès refusé (Windows) | Aucune connexion à partager : branchez un câble Ethernet ou connectez le Wi-Fi à un réseau. Wi-Fi coupé ? |
| Pas d'onglet Console | La console est sur **Aucune** dans **Paramètres** |
| Une fenêtre reste noire | Elle est réduite dans la barre des tâches (ou le Dock) : rouvrez-la sur le PC. Sur Mac : autorisation Enregistrement de l'écran |
| Les touchers ne font rien | Essayez **Clic : premier plan**. Sur Mac : autorisation Accessibilité |

Le **Journal** dit presque toujours ce qui se passe.
