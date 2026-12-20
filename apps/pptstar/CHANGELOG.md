# Journal des modifications

## 0.0.1 (20 décembre 2026, non publié)

Première version, indépendante de MediaStar (branche `extended`).

### Nouveautés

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

### Limites connues

- Pas d'écran virtuel intégré : choisir un écran physique, ou installer un pilote d'affichage
  virtuel et le désigner avec `--monitor`.
- Pas d'interface graphique : application en ligne de commande.
- Sur Mac, PowerPoint ne laisse pas choisir l'écran du diaporama par script.
