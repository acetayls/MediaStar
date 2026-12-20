# Journal des modifications

## 0.0.1 (20 décembre 2026, non publié)

Première version, indépendante de MediaStar (branche `extended`).

### Nouveautés

- **Windows : écran virtuel** par le pilote d'affichage indirect « Virtual Display Driver »
  (licence MIT, signé par la SignPath Foundation, version 26.12.3), fourni dans
  `packaging/windows/idd/` et installé par l'installeur (`pptstar.iss`, tâche cochée par défaut ;
  retiré à la désinstallation). Dans pptStar : « Utiliser l'écran virtuel » choisit le moniteur du
  pilote ; sans pilote, « Installer l'écran virtuel… » le met en place (autorisation
  administrateur). En ligne de commande : `pptstar --idd install|remove|status`. Le moniteur
  reste présent dans Windows une fois le pilote installé (1920×1080, réglable dans
  `C:\VirtualDisplayDriver\vdd_settings.xml`). Essayé sur un PC Windows 11 : installation, détection du moniteur (nom de la carte « Virtual Display Driver ») et capture 1920×1080 à 57 images/s ; PowerPoint dessus pas encore essayé.
- **Windows, comme sur Mac** : PowerPoint déjà ouvert est repéré tout de suite (« PowerPoint
  répond » avant toute commande) ; « Lancer » rouvre la dernière présentation ouverte par pptStar
  si PowerPoint n'en a plus ; **le son de PowerPoint part en NDI** avec l'image (capture WASAPI
  limitée au processus POWERPNT.EXE, Windows 10 2004 minimum : ouverture et fermeture essayées,
  son réel pas encore essayé avec PowerPoint).
- **Icône** au format MediaStar : un écran sur son pied sur la tuile orange PowerPoint
  (générée par `tools/icones/pptstar_icone.py`).
- **Pilotage de PowerPoint en OSC** (préfixe `/pptstar`, port 9100, OSCQuery 9101, mDNS) :
  `open`, `start [n]`, `stop`, `next` (étape d'animation puis diapo), `prev`, `first`, `last`,
  `goto n`. Retour d'état aux abonnés (`/pptstar/subscribe`) : `connected`, `running`, `slide`,
  `total`, `file`, `error`.
- **Windows** : PowerPoint par COM en liaison tardive (toutes versions d'Office). Les appels
  COM sont vérifiés sur un objet Windows de test ; **pas encore essayés sur PowerPoint**.
- **macOS** : pilotage par AppleScript. Compile ; **jamais essayé sur un Mac**.
- **Image du diaporama en NDI** : l'écran choisi (`--monitor N`, `--list-monitors`) est capturé
  (GDI sous Windows, CoreGraphics sous macOS) et envoyé comme source NDI « pptStar », seulement
  quand un récepteur est connecté. Chaîne capture, envoi puis réception vérifiée sur Windows.
- **`--check`** : autodiagnostic (NDI, capture de l'écran, PowerPoint), pour l'essai sur un Mac.
- Options : `--port`, `--name`, `--monitor`, `--fps`, `--local`, `--no-ndi`.

### Fenêtre et écran virtuel (macOS)

- **Fenêtre** (charte des applis Star) : état de PowerPoint, ouvrir une présentation, Lancer,
  Arrêter, Précédent, Suivant, première, dernière, aller à la diapo n ; choix de l'écran avec
  aperçu de ce qui part en NDI ; journal. `--sans-fenetre` garde le mode terminal.
- **Écran virtuel** sans pilote (`CGVirtualDisplay`, API privée d'Apple) : boutons « Lancer /
  Arrêter l'écran virtuel » ou `--virtuel [LxH]` (par défaut HD 1920×1080 ; résolution au choix dans la fenêtre). Il est
  étendu à droite du bureau ; le diaporama s'y place seul au lancement (PowerPoint met l'écran en
  recopie au démarrage du diaporama : pptStar le rétablit puis déplace la fenêtre par System
  Events, autorisation Accessibilité du Terminal).
- **Capture** : ScreenCaptureKit quand `CGDisplayCreateImage` ne rend rien (écran virtuel) ; la
  capture suit la taille réelle de l'image (écrans Retina).
- Essayé sur Mac avec PowerPoint et un fichier de 4 diapos à transitions.

### Son (macOS)

- Le son de PowerPoint part dans la même source NDI que l'image (48 kHz, stéréo), seulement quand
  un récepteur est connecté et que PowerPoint répond. Flux ScreenCaptureKit limité à l'application
  PowerPoint (macOS 13 et plus) : le son continue de sortir sur les haut-parleurs du Mac.
- `star-ndi` : `Sender::send_audio` (envoi) et `Receiver::capture_audio` (réception, pour les essais).
- Essayé avec un son de remplacement (`PPTSTAR_AUDIO_APP=*` capte tout le son du Mac, ou l'identifiant
  d'une autre application) : paquets NDI reçus avec le signal. **Pas encore essayé avec un vrai
  PowerPoint qui joue une vidéo ou un son.**

### Limites connues

- Pas d'écran virtuel intégré : choisir un écran physique, ou installer un pilote d'affichage
  virtuel et le désigner avec `--monitor`.
- Son : macOS seulement pour l'instant ; pas de synchronisation image/son contrôlée (l'image est
  capturée image par image, le son en flux continu : un décalage est possible, à mesurer).
- Écran virtuel : macOS seulement (API privée d'Apple, peut changer d'une version à l'autre) ;
  sous Windows, installer un pilote d'affichage virtuel.
- Le script `run slide show` échoue en mode présentateur (erreur -32192) : « Lancer » clique donc
  le menu Diaporama > Mode Présentateur (Accessibilité requise).
- Sur Mac, PowerPoint ne laisse pas choisir l'écran du diaporama par script.
