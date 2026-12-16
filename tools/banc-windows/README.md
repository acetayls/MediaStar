# Banc d'affichage CueStar sur Windows

Mesure ce que coûte l'affichage de la sortie de CueStar (`cuestar.exe --output`, plein écran sur
l'écran de sortie) : GPU et CPU de CueStar et de `dwm.exe`, images affichées et sautées par seconde,
pertes, retards, vitesse de lecture, et, avec PresentMon, le mode de présentation
(« Independent Flip » ou « Composed: Flip »). Modèle : `tools/banc-mac`. Contexte et pistes :
`docs/REPRISE-cuestar-windows.md`.

```
python tools/banc-windows/banc.py --nom avant        # repos + CueStar actuel, 20 s chacun
python tools/banc-windows/banc.py --nom apres        # après les modifications : comparer les rapports
python tools/banc-windows/banc.py --liste
python tools/banc-windows/banc.py --exe E:/autre/cuestar.exe --medias "C:/Videos/*.mp4" --duree 30 --repetitions 3
```

- Média par défaut : `~/Desktop/bbb_sunflower_1080p_30fps_normal.mp4` (`--medias` pour d'autres).
- `libmpv-2.dll` : cherchée à côté de l'exe, sinon dans `C:\Program Files\MediaStar` (`--libmpv`).
- Ne pas toucher au PC pendant les mesures. Pas de CueStar ouvert en même temps.
- PresentMon : `winget install Intel.PresentMon.Console`, puis lancer le banc depuis une console
  **administrateur** (sinon PresentMon ne voit rien).
- GPU = moteur le plus chargé du processus, comme le Gestionnaire des tâches (compteurs
  « GPU Engine »). CPU en % d'un cœur (`Win32_Process`, lisible même pour `dwm.exe`).
- Résultats dans `resultats/<date>-<nom>/` (ignoré par git) : `rapport.md`, `mesures.jsonl`, un
  journal par essai (`CUESTAR_DEBUG=1`).
