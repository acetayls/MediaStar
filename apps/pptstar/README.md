# pptStar

Fenêtre de pilotage (état, commandes, écran et aperçu, écran virtuel) ; sans elle : `--sans-fenetre`.

Agent qui pilote PowerPoint en OSC et envoie l'image du diaporama en NDI (source « pptStar »).
Indépendant de MediaStar pour l'instant : aucune autre appli de la suite n'en dépend.

```sh
pptstar --list-monitors          # numérote les écrans
pptstar --monitor 1 --fps 30     # diaporama placé sur l'écran 1, envoyé en NDI
pptstar --local                  # OSC accepté depuis ce PC seulement
pptstar --virtuel                # macOS : crée un écran virtuel et y place le diaporama
pptstar --sans-fenetre           # sans fenêtre, dans le terminal
```

Options : `--port` (OSC, 9100 ; OSCQuery sur port + 1), `--name` (nom NDI et OSC), `--monitor`,
`--fps` (1 à 60, 30), `--local`, `--no-ndi`.

## OSC (préfixe `/pptstar`)

`open <chemin>`, `start [n]`, `stop`, `next` (animation ou diapo), `prev`, `first`, `last`,
`goto <n>`. Retour d'état aux abonnés (`/pptstar/subscribe`) : `connected`, `running`, `slide`,
`total`, `file`, `error`.

## État

- **Windows** : PowerPoint par COM en liaison tardive (testée sur un objet Windows, **pas encore
  sur PowerPoint** : absent du PC de développement). Capture de l'écran choisi (GDI) et envoi NDI
  essayés de bout en bout avec la vraie bibliothèque NDI.
- **macOS** : AppleScript, compile mais **jamais essayé** ; pas encore de capture d'écran
  (ScreenCaptureKit à faire), donc pas de NDI.
- **Écran virtuel** : pptStar n'en crée pas. Installer un pilote d'affichage virtuel (type Virtual
  Display Driver), le choisir avec `--monitor`. Sans lui, un écran physique (ou un bouchon HDMI).
- NDI Tools (ou le NDI Runtime) doit être installé.
