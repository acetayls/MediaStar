# Liste de tests : pptStar et CueStar Extended

Branche `extended`. Case cochée `[x]` = déjà vérifié par un test automatique ou un essai sur le
vrai moteur (Windows) ; `[ ]` = **à faire à la main**. Les essais Mac sont aussi dans
`docs/EXTENDED-MAC.md`.

Matériel utile : une caméra ou un second PC NDI, un boîtier/pupitre DMX ou un logiciel qui reçoit
Art-Net/sACN (QLC+, sACNView, Art-Net Monitor), un boîtier Enttec DMX USB Pro, un second écran,
PowerPoint sur PC et sur Mac, un Mac, la console OSC (Companion, TouchOSC…).

## 0. Avant de commencer

- [x] `cargo test -p star-ndi -p star-dmx -p pptstar -p cuestar-extended` : tout passe (Windows).
- [x] `cargo check --target aarch64-apple-darwin` de pptstar et cuestar-extended : compile.
- [ ] Mac : le workflow `build-extended-mac` (Actions > Run workflow) réussit, l'archive se lance.
- [ ] CueStar et CueStar Extended ouverts **en même temps** sur le même PC : pas de conflit
      (réglages, ports OSC 9000/9010, source NDI de sortie différente).

## 1. pptStar (l'agent PowerPoint)

### 1.1 Lancement et diagnostic
- [x] `pptstar --check` : NDI, capture d'écran, PowerPoint (Windows : PowerPoint absent sur le PC de
      développement, donc cette ligne n'a été vue qu'en erreur).
- [ ] Avec PowerPoint installé : `pptstar --check` annonce PowerPoint trouvé.
- [x] `pptstar --list-monitors` liste les écrans.
- [ ] `--monitor N` capture bien l'écran choisi (comparer avec la source NDI dans NDI Studio Monitor).
- [x] Source NDI « pptStar » visible sur le réseau uniquement quand quelqu'un la regarde
      (`ndi_loop` capture seulement s'il y a au moins une connexion).
- [ ] `--no-ndi`, `--local`, `--port`, `--name` : chacun fait ce qu'il dit.

### 1.2 Pilotage de PowerPoint (Windows)
- [ ] `/pptstar/open <chemin .pptx>` ouvre le fichier ; chemin avec espaces et accents.
- [ ] `start` lance le diaporama **plein écran sur l'écran capturé** (pas sur l'écran de la régie).
- [ ] `next`, `prev`, `first`, `last`, `goto <n>` : bonnes diapositives, animations comprises.
- [ ] `stop` quitte le diaporama sans fermer PowerPoint ; `start` le relance.
- [ ] Retour d'état OSC (`/subscribe`) : `connected`, `running`, `slide`, `total`, `file`, `error`.
- [ ] PowerPoint déjà ouvert avec un autre fichier : pptStar s'y attache sans le fermer.
- [ ] Fichier introuvable, ou PowerPoint fermé brusquement : message d'erreur, pas de plantage,
      reprise au `open` suivant.
- [ ] Diaporama de 100+ diapositives : `goto` instantané.

### 1.3 Pilotage de PowerPoint (Mac)
- [ ] Première utilisation : macOS demande l'autorisation « Automatisation » (PowerPoint) et
      « Enregistrement de l'écran » ; accordées, tout marche après relance.
- [ ] Mêmes essais que 1.2 (open, start, next, prev, first, last, goto, stop, retour d'état).
- [ ] Capture : l'image NDI n'est pas noire (sinon : permission d'enregistrement d'écran).
- [ ] Mac Retina : taille NDI correcte (pas de ×2 inattendu).

### 1.4 Image NDI
- [x] Boucle capture → NDI : reçue par `star-ndi` (test automatique).
- [ ] 1920×1080 à 30 i/s : débit stable, pas d'à-coups (voir l'indicateur de NDI Monitor).
- [ ] Écran virtuel (driver installé par vos soins) : le diaporama y tourne, l'écran de la régie
      reste libre.
- [ ] Changer la résolution de l'écran capturé en cours de route : la source se rétablit.

### 1.5 Dans CueStar Extended
- [ ] La source « pptStar » apparaît dans **Ajouter des médias > Une source NDI** et passe à l'écran.

## 2. CueStar Extended : bases et compatibilité

- [x] Ouvre les projets CueStar 0.0.1 et 0.0.2 (fixtures) et les réécrit identiques.
- [x] Un projet sans fonction Extended s'enregistre **sans** champ en plus (`ext`, `actions`, `control`).
- [ ] Un vrai projet de spectacle CueStar ouvert, joué en entier : même comportement que dans CueStar.
- [ ] Projet enregistré dans Extended, rouvert dans CueStar : s'ouvre (sans groupes) et se joue.
- [ ] Projet avec groupe de cues rouvert dans CueStar : **échec attendu**, le message est lisible.
- [ ] Ports OSC 9010/9011, Companion branché sur ces ports : les boutons habituels marchent.
- [ ] Sauvegarde automatique et récupération après plantage : couches, timers, actions reviennent.
- [ ] Mode Show : les fenêtres Extended ne restent pas ouvertes ; les cues jouent.

## 3. Entrée NDI

- [x] Source NDI → cue → image à l'écran (essai moteur : rouge, vert, bleu vus).
- [x] La connexion lente (1 à 4 s) ne fige pas la sortie.
- [ ] Menu « Une source NDI » : liste à jour, source qui disparaît puis revient.
- [ ] Vraie caméra NDI 1080p50 : fluidité, synchro, pas de dérive sur 30 minutes.
- [ ] **Latence** : mesurer (chronomètre filmé) ; noter la valeur.
- [ ] Source avec transparence (alpha) : le fond est bien opaque/noir, pas de bords.
- [ ] Transitions (fondu, coupe) vers et depuis une source NDI ; cadrage ; mapping ; sortie NDI
      du moteur (re-diffusion).
- [ ] Source qui s'arrête en cours de cue : la sortie reste stable (image figée ou noir), pas de plantage.
- [ ] Source qui change de résolution : le cue doit être relancé (limite connue) ; vérifier que rien ne plante.
- [ ] Mac : même essai (bibliothèque NDI trouvée ? voir EXTENDED-MAC.md).
- [ ] Anciennes versions de libmpv (< 0.38) : la source se charge (branche sans index « -1 »).

## 4. Couches d'habillage

### 4.1 Création et affichage
- [x] Couche image publique posée par-dessus l'image (essai moteur).
- [x] Couche « Retour » **invisible** sur le public (essai moteur).
- [x] Masquer rend l'image intacte (essai moteur).
- [x] Fondu : opacité intermédiaire au milieu du fondu (test automatique).
- [ ] PNG avec transparence (dégradé, ombre portée) : bords propres, pas de liseré noir.
- [ ] Image plus grande/petite que le cadre : centrée, proportions gardées.
- [ ] Texte : multi-lignes, gras, couleur, accents, emoji ; texte très long (ne déborde pas).
- [ ] Cadre x, y, largeur, hauteur : valeurs extrêmes (0 %, 100 %) sans plantage.
- [ ] Opacité 0 à 100 % ; fondu 0 s à 30 s.
- [ ] Plusieurs couches empilées : l'ordre de la liste est l'ordre d'empilement (la dernière dessus).
- [ ] Couches et **mapping 4 coins** : l'habillage suit la déformation.
- [ ] Couches et **fondu au noir / noir** de la sortie : l'habillage ne passe pas au noir (voulu) ;
      vérifier que c'est bien ce que vous attendez en spectacle.
- [ ] Couches pendant une transition entre deux cues : pas de clignotement.
- [ ] Sortie en 4K : pas de ralentissement visible (image refaite seulement quand elle change).
- [ ] Couche « Posée à l'ouverture » : visible dès l'ouverture du projet et du moteur.
- [ ] Sortie relancée (Préférences, plantage simulé) : couches et timers reviennent dans le même état.
- [ ] Supprimer une couche : les actions des cues qui la visaient disparaissent, les autres suivent.
- [ ] Mac / OpenGL : tout ce qui précède (chemin GL jamais exécuté).
- [ ] Windows, autre carte graphique (Intel, AMD) : idem.

### 4.2 Pas encore fait
- [ ] Vidéo avec transparence en couche : **non développé**.

## 5. Timers

- [x] Compte à rebours, arrêt, reprise, zéro signalé une seule fois, remise à zéro (tests).
- [x] Formats : 01:05, 1:02:05 (chronomètre), HH:MM:SS (heure).
- [x] Texte rouge sous le seuil (test).
- [ ] Compte à rebours affiché en couche « Retour » : avance seconde par seconde, sans saccade.
- [ ] Chronomètre ; heure du jour (fuseau et heure d'été corrects, **Windows et Mac**).
- [ ] « GO à zéro » : le cue en attente part à zéro, une seule fois ; rien ne part si le timer
      est arrêté avant zéro.
- [ ] Même timer affiché sur public **et** retour : valeurs identiques.
- [ ] Timer en marche pendant la fermeture/relance de la sortie : reprend à la bonne valeur.
- [ ] Timer lancé par un cue, arrêté par OSC, remis à zéro par un autre cue.
- [ ] Longue durée (2 h) : pas de dérive par rapport à une horloge.

## 6. Écran de retour

- [ ] Onglet Retour > Ouvrir : fenêtre avec l'image du public (retour image du moteur).
- [ ] Déplacer la fenêtre sur le second écran ; double clic ou F11 : plein écran ; refaire : sortie
      du plein écran.
- [ ] Couches « Retour » et « Les deux » visibles ; couches « Public » absentes du retour.
- [ ] Le timer du retour avance en direct.
- [ ] Fermer/rouvrir la fenêtre ; relancer CueStar : la fenêtre se repose au même endroit.
- [ ] Image du retour : retard acceptable (c'est une vignette envoyée par le moteur, max 640 px de
      large : **vérifier la netteté en plein écran sur un grand moniteur** ; si insuffisant, il
      faudra une vignette plus grande).
- [ ] Fermer l'écran de retour n'arrête rien côté public.
- [ ] Une seule liste de cues pilote les deux écrans (aucun réglage double).

## 7. Groupes et cues de contrôle

- [x] « Groupe : avec le cue suivant » : un GO lance les cues liés ; seul le média du dernier
      arrive à l'écran (test).
- [x] Les actions de tous les cues du groupe partent ensemble (test).
- [x] Cue de contrôle : aucune commande envoyée à la sortie, le cue en cours reste (test).
- [ ] Affichage dans la liste : repérer visuellement les groupes et les cues de contrôle
      (**pas de marque spéciale dans la liste pour l'instant** : à juger à l'usage).
- [ ] Groupe de 3 cues avec un cue de contrôle au milieu.
- [ ] Groupe à la fin de la liste ; liste en boucle ; groupe dont le dernier cue enchaîne (`Continue`).
- [ ] GO BACK après un groupe : tout le groupe revient en attente ? (**comportement non défini :
      seul le premier cue du groupe est remis en attente**, à valider).
- [ ] Déplacer, copier, supprimer des cues d'un groupe : le lien suit le cue (`WithNext` est dans le cue).
- [ ] Double appui sur GO : protection habituelle.

## 8. Actions de cue

- [x] Délais, annulation par Arrêter / GO BACK (tests).
- [ ] Éditeur d'actions : ajout, suppression, changement de type, valeurs aux limites.
- [ ] Action avec délai 30 s puis Arrêter : ne part pas.
- [ ] Action « couche » vers une couche supprimée ou inexistante : ignorée sans plantage.
- [ ] Action « timer » vers un timer inexistant : idem.
- [ ] Cue de contrôle avec 10 actions simultanées : toutes partent.
- [ ] Copier/coller de cue (et de cue entre projets) : actions conservées.

## 9. Sortie DMX

### 9.1 Réseau
- [x] Paquets Art-Net et sACN conformes (octets comparés au protocole) ; fondu ; envoi en boucle locale.
- [ ] Art-Net : un récepteur réel (nœud, QLC+) reçoit les bonnes valeurs ; univers 0 et > 0 ;
      adresse IP précise **et** diffusion générale.
- [ ] sACN : sACNView reçoit ; multidiffusion **et** adresse précise ; priorité/nom de source corrects.
- [ ] Plusieurs univers CueStar vers plusieurs sorties (Art-Net + sACN en même temps).
- [ ] Réseau avec plusieurs cartes (Wi-Fi + Ethernet) : le paquet sort par la bonne carte.
- [ ] Pare-feu Windows / macOS : message clair quand l'envoi est bloqué.

### 9.2 USB
- [ ] Enttec DMX USB Pro : détection dans « Détectés », envoi, projecteur réel qui réagit.
- [ ] Boîtier débranché pendant l'envoi : erreur affichée, reprise au rebranchement.
- [ ] Mac : nom de port `/dev/cu.usbserial-…`.
- [ ] Boîtiers non Enttec (OpenDMX, DMXKing) : à noter, **non pris en charge** pour l'instant.

### 9.3 Fonctions
- [ ] Fenêtre DMX : essai canal par canal, couleur RVB, noir général.
- [ ] Action « valeurs » avec fondu 0, 1, 10 s : courbe linéaire, pas de saut au début.
- [ ] Action « couleur » RVB, RVBW (blanc extrait), gradateur 1 canal.
- [ ] Deux fondus qui se chevauchent sur le même canal : le plus récent gagne, sans saut.
- [ ] Noir général pendant un fondu.
- [ ] 512 canaux × 8 univers à 30 i/s : charge CPU/réseau raisonnable.
- [ ] Changer la configuration en direct : pas de coupure sur les sorties inchangées.
- [ ] Après fermeture de CueStar : les projecteurs gardent ou perdent leur état (à noter : le
      noir n'est **pas** envoyé à la fermeture).

## 10. OSC

- [x] `timer/<n>/start|stop|set`, `layer/<n>/show|hide`, `layer/<n> 0|1`, numéros invalides ignorés (test).
- [x] OSCQuery décrit `dmx/blackout`, `layer/1..8`, `timer/1..4`.
- [ ] Depuis Companion / TouchOSC : tous les messages de la liste ci-dessous.
  `timer/1/start`, `timer/1/stop`, `timer/1/reset`, `timer/1/set 90`, `layer/2/show 1.5`,
  `layer/2/hide`, `layer/2 1`, `dmx/1/12 255 2`, `dmx/blackout 3`.
- [ ] Les adresses CueStar d'origine (`cuelist/go`, `noir`, …) marchent toujours.
- [ ] Retour d'état (`/subscribe`) : **pas de retour pour timers/couches/DMX pour l'instant**.
- [ ] Valeurs hors limites (`dmx/1/9999`, `timer/1/set -5`, texte à la place d'un nombre) : ignorées.

## 11. Robustesse

- [ ] Ouvrir/fermer 50 fois la fenêtre Extended : pas de fuite visible.
- [ ] Spectacle de 2 h avec couches, timers, DMX et NDI : mémoire et CPU stables.
- [ ] Débrancher l'écran de sortie pendant que les couches sont posées, rebrancher.
- [ ] Verrouillage de session Windows / veille de l'écran.
- [ ] Mauvais chemin d'image de couche : couche vide, pas de plantage, pas de boucle de lecture disque.
- [ ] Projet avec 200 cues, 30 couches, 10 timers.

## 12. Ce qui n'a pas été vérifié du tout (à garder en tête)

- Aucun essai **sur Mac** (pptStar, Extended, chemin OpenGL des couches, NDI).
- Aucun essai avec **PowerPoint réel** (ni Windows, ni Mac) : le pilotage COM et AppleScript est
  écrit d'après la documentation, vérifié seulement sur un objet COM de test.
- Aucun essai avec **matériel DMX** (réseau ou USB) : seuls les paquets sont vérifiés.
- Fenêtres de la régie (Extended, retour, éditeur d'actions) : compilent et suivent les mêmes
  modèles que le reste, mais **jamais ouvertes à l'écran** pendant ce travail.
- Latence NDI en entrée non mesurée.
