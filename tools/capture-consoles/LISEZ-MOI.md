# Capture des consoles, sans Wireshark

Pour qu'OldStar contrôle plus de paramètres : relier chaque geste (sur la console ou dans
l'éditeur du constructeur) au message qui passe sur le réseau. Méthode et nommage des fichiers :
`docs/tests/2026-12-15-consoles.md`.

| Outil | Quand | Comment |
|---|---|---|
| `ecoute.py` | Yamaha (RCP) et Midas M32 / X32 : gestes **sur la console** | se connecte comme OldStar, ne fait que lire, note tout ce que la console envoie |
| `capture.bat` | Tout le reste, surtout **l'éditeur du constructeur** (CL/QL Editor, M32-Edit, Wireless Workbench, WSM, Lake Controller) et les protocoles inconnus | capture Windows intégrée (pktmon), puis décodage en texte |
| `decode.py` | Relire une capture (`.pcapng` de pktmon ou Wireshark, `.pcap` de `tcpdump` sur Mac) | appelé tout seul par `capture.bat` |

Il faut Python 3 (déjà là pour la recette de CueStar) et Windows 10 version 2004 ou plus récent.

## capture.bat

1. Lancer l'éditeur du constructeur **sur ce PC** (pktmon voit le trafic de ce PC seulement).
2. Double-cliquer sur `capture.bat`, accepter les droits administrateur.
3. Répondre : appareil (`yamaha-QL5-fw5.1`), IP de l'appareil, source (`facade`, `editeur`…), paramètre (`gain-preampli`).
4. Attendre 5 s, puis faire les gestes ; après chacun, taper ce qu'on a fait + Entrée (repère horodaté). `fin` arrête.
5. Résultat dans `Documents\captures-consoles\<date>\` : `<nom>.pcapng`, `<nom>.reperes.txt`,
   et `<nom>.txt` = la capture lisible, repères intercalés, avec à la fin la liste des adresses
   vues et des valeurs prises.

Sans double-clic : `capture.bat -Appareil yamaha-QL5-fw5.1 -IP 192.168.0.128 -Source editeur -Parametre gain-preampli`.

Si la fenêtre se ferme d'un coup avec la capture en cours : `pktmon stop` dans une invite administrateur.

## ecoute.py

```sh
python tools/capture-consoles/ecoute.py yamaha <IP> <fichier.txt> [--inventaire]
python tools/capture-consoles/ecoute.py m32    <IP> <fichier.txt>
```

Taper un repère + Entrée pendant l'écoute ; Ctrl+C arrête. `--inventaire` demande en plus à la
Yamaha la liste de ses paramètres.

## Sur Mac

`sudo tcpdump -i en0 -w <nom>.pcap host <IP>` (intégré à macOS), puis
`python3 decode.py <nom>.pcap`. Les repères se notent à la main.
