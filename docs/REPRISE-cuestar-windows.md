# Reprise : optimisation de l'affichage de CueStar sous Windows

Note du 16/12/2026, écrite après la session Mac (voir `docs/REPRISE-cuestar-mac.md`). Rien de
ce qui suit n'a tourné sous Windows : le code ajouté est seulement vérifié par
`cargo check -p cuestar --target x86_64-pc-windows-msvc`.

## Principe (confirmé par l'utilisateur)

CueStar est une application plein écran qui fait elle-même toute la composition : **le système ne
doit en aucun cas avoir d'incidence sur le rendu**. Le but est une seule surface opaque envoyée
telle quelle à l'écran, sans que le compositeur du système la retouche ni la recompose.

Sur Mac, la fenêtre telle que winit la crée (ombre, fond système, image de la vue sous la vidéo)
obligeait `WindowServer` à recomposer chaque image : 5,7 % de GPU au lieu de 0,6 %. Sous Windows,
l'équivalent est **DWM** (`dwm.exe`, « Gestionnaire de fenêtrage »). Son raccourci s'appelle
**independent flip** : l'image de l'application part directement à l'écran, sans composition.

## Déjà en place

- Direct3D 11, chaîne d'affichage « flip » (`DXGI_SWAP_EFFECT_FLIP_DISCARD`, 2 images, objet
  d'attente), sur la carte qui pilote l'écran de sortie (`adapter_for(hmonitor)`),
  `screen_d3d11.rs`.
- Plein écran sans bord de winit, fenêtre toujours au premier plan, curseur caché (`on_top.rs`).

## Ajouté le 16/12/2026 (à essayer sur le PC)

- `on_top::bare` (appelé par `window.rs` à l'entrée et à la sortie du plein écran) : sur la sortie
  plein écran, DWM ne met ni coins arrondis, ni bordure colorée, ni fond Mica ou acrylique, ni
  cadre ni ombre, ni animation d'apparition. Les réglages du système reviennent en mode fenêtre
  (touche F), sauf les animations, qui restent coupées. Feature `Win32_Graphics_Dwm` ajoutée dans
  `apps/cuestar/Cargo.toml`.
- `on_top::no_throttle` (appelé une fois dans `output::run`) : le processus de sortie n'est jamais
  bridé par l'économie d'énergie de Windows 11 (EcoQoS), et la résolution de minuterie qu'il
  demande est respectée même quand sa fenêtre est cachée.
- Scripts Lua intégrés de mpv coupés (`window.rs`, commun à tous les systèmes) : 6 fils par
  lecteur en moins, environ 1 point de CPU gagné sur Mac.

**À vérifier d'abord** : la sortie s'affiche normalement. Ensuite, la touche F passe en fenêtre
normale, avec cadre, ombre et coins, puis revient en plein écran nu. Enfin, Échap et Espace
marchent toujours.

## À mesurer et suivre, par ordre d'importance

### 1. La sortie est-elle en « independent flip » ?

C'est l'équivalent exact du gain du Mac. Outil : **PresentMon** (gratuit, Intel, en ligne de
commande ou avec interface).

```
PresentMon.exe --process_name cuestar.exe
```

La colonne « PresentMode » doit indiquer **« Hardware: Independent Flip »**, ou « Hardware
Composed: Independent Flip » avec les plans de superposition. « Composed: Flip » veut dire que DWM
recompose chaque image : il faut alors chercher ce qui l'en empêche.
- Une fenêtre ou un élément par-dessus la sortie, même minuscule : bannière, indicateur
  d'enregistrement, superposition d'un logiciel de carte graphique (Nvidia, AMD, Xbox Game Bar).
- La fenêtre ne couvre pas exactement l'écran, ou elle est transparente.
- Le rappel « toujours au premier plan » de `on_top.rs` (`SetWindowPos` toutes les 500 ms) :
  vérifier qu'il ne fait pas retomber en composition à chaque rappel.
- La mise à l'échelle de l'écran : taille de la chaîne différente de la résolution de l'écran.

Mesure du coût : dans le Gestionnaire des tâches, onglet Détails, ajouter la colonne « GPU », puis
comparer **`dwm.exe` au repos et pendant la lecture**. L'écart doit être presque nul, comme
`WindowServer` sur Mac après correction.

### 2. Ne plus composer les images répétées (le plus gros gain probable)

Avec `video-sync=display-resample`, mpv livre une image **par rafraîchissement** : 144 par seconde
sur un écran à 144 Hz, même pour une vidéo à 25 ou 30 i/s. Sur Mac, les images répétées
(`FRAME_INFO_REPEAT`) sont sautées sans être dessinées, composées ni présentées : environ 110
images sur 140 par seconde (voir `skip_repeats`, `skip_deck` et `wait_vsync` dans `screen.rs` et
`screen_gl.rs`). Sous Windows, `skip_repeats` vaut encore `false` (valeur par défaut,
`screen.rs`) : **CueStar dessine, compose et présente les ~144 images par seconde**.

Pour le faire sous Windows (`screen_d3d11.rs`) :
- `skip_repeats` → `true` ;
- `skip_deck` : `mpv_render_context_render` avec `RENDER_PARAM_SKIP_RENDERING` (comme
  `screen_gl.rs`) ;
- `wait_vsync` : attendre le prochain rafraîchissement sans présenter, par exemple avec
  `IDXGIOutput::WaitForVBlank` sur la sortie de l'écran, ou `DCompositionWaitForCompositorClock`
  (Windows 11). Sans présentation, l'objet d'attente de la chaîne ne se déclenche plus.

**Le piège corrigé sur Mac, à ne pas refaire** : l'attente doit repartir aussitôt si le
rafraîchissement est déjà passé pendant le travail. Elle ne doit pas oublier d'abord les
rafraîchissements passés pour attendre le suivant. Sinon, chaque image qui déborde fait perdre une
période entière. mpv avance d'une image par rafraîchissement annoncé, donc la lecture ralentit :
sur Mac, vitesse 0,975 et ~50 images en retard en 15 s, contre 0,999 et 2 à 4 une fois corrigé
(`Vsync::wait` dans `mac_layer.rs`).

À mesurer avant et après : GPU de `cuestar.exe` et de `dwm.exe`, statistiques de `CUESTAR_DEBUG=1`
(« affichages » ≈ fréquence de la vidéo, « sautées » ≈ le reste), vitesse de lecture, images en
retard.

### 3. Retards et vitesse de lecture

Vérifier avec `CUESTAR_DEBUG=1` et la barre du bas de la régie : images perdues et en retard
(`vo-delayed-frame-count`), vitesse sur un média **sans son**. C'est là qu'une erreur de calage se
voit : avec le son, c'est l'horloge du son qui mène. On vise une vitesse de 1,000 et presque
aucun retard.

### 4. Minuteries

La boucle d'affichage (`screen.rs`) attend aussi par `Condvar::wait_timeout`, quand aucune image
n'est due, et les fondus réveillent la boucle principale toutes les 8 ms (`about_to_wait`).
Sous Windows, ces attentes ont par défaut une granularité d'environ 15,6 ms. Vérifier en mesure
si ça provoque des retards, surtout pendant les fondus. Si oui, `timeBeginPeriod(1)` dans
`no_throttle` (le réglage EcoQoS posé garantit qu'il sera respecté), ou une minuterie haute
résolution.

### 5. Ce que Windows 11 peut encore ajouter à l'image

Selon le principe, rien ne doit modifier l'image de CueStar. À vérifier sur le PC de spectacle :
- **Auto HDR** (Paramètres > Système > Écran > HDR) : il vise les jeux DirectX 11/12 en plein
  écran ; vérifier qu'il ne s'applique pas à CueStar. Sinon, le désactiver pour l'appli dans la
  Xbox Game Bar, ou globalement.
- **Gestion automatique des couleurs** (ACM, Windows 11) : elle convertit les couleurs selon le
  profil de l'écran. CueStar présente du `B8G8R8A8_UNORM` sans espace colorimétrique déclaré
  (sRGB implicite). Comparer les couleurs avec et sans ACM.
- **Night Light, HDR de l'écran, filtres de couleur d'accessibilité** : réglages globaux, à
  couper sur la machine de spectacle (procédure d'installation, pas du code).
- **Notifications** : les bannières passent au-dessus des fenêtres « toujours au premier plan ».
  Windows 11 active « Ne pas déranger » quand une appli est en plein écran, si le réglage est
  coché (Paramètres > Système > Notifications). À vérifier avec la sortie de CueStar, qui est une
  fenêtre sans bord et pas un plein écran exclusif.
- **Optimisations des jeux en fenêtre** (Paramètres > Écran > Graphiques) : sans effet attendu,
  la chaîne est déjà en « flip ».
- **PC portable à deux GPU** : la carte est choisie selon l'écran de sortie. Vérifier dans
  Paramètres > Graphiques que Windows n'impose pas une autre carte à `cuestar.exe`.

### 6. Banc de mesure Windows (optionnel)

`tools/banc-mac/banc.py` peut servir de modèle. Il faudrait remplacer les relevés :
- GPU par processus : compteurs « GPU Engine(*)\Utilization Percentage » par PID
  (`typeperf` ou `Get-Counter`) ;
- CPU : `psutil` ou les compteurs « Process » ;
- présentation : PresentMon en CSV.

Le pilotage de `cuestar --output` par stdin/stdout reste le même.

## Fait le 16/12/2026 (mesuré avec `tools/banc-windows/banc.py`)

Média : bbb_sunflower 1080p 30 i/s ; écran de sortie 1080p à 60 Hz ; RTX 4070 ; 15 s par essai.

- **Point 1** : la sortie est déjà en « Hardware Composed: Independent Flip » pour 100 % des
  images (PresentMon 2.6.1), avant comme après. `dwm.exe` reste à moins de 1 % de GPU.
- **Point 2** : `skip_repeats`, `skip_deck` et `wait_vsync` (`WaitForVBlank`) dans
  `screen_d3d11.rs`. Deux pièges rencontrés :
  - l'objet d'attente de la chaîne DXGI est un sémaphore : attendre sans présenter (image
    sautée) vide le jeton et chaque image suivante attend 100 ms. `wait_ready` est donc appelé
    seulement quand une image sera présentée (`screen.rs`) ;
  - après une image présentée, la boucle signalait à mpv un rafraîchissement qui n'avait pas
    eu lieu (170 images en retard en 15 s). `pace_after_present` attend aussi le rafraîchissement
    dans ce cas, seulement sous Direct3D et seulement quand mpv annonce des images répétées.
- **Résultat** (calage sur l'écran) : présentations 59,7 → 29,8 par seconde, retards 1 → 0,
  vitesse 1,000, CPU du lecteur 13,7 % → 3 à 6 %. Sans calage sur l'écran (synchro sur le son,
  le cas par défaut), il n'y a pas d'image répétée : rien ne change.
- **Point 4** : `timeBeginPeriod(1)` dans `no_throttle`. Effet pendant les fondus non mesuré.
- **Comparaison avec mpv 0.42** (GPU de l'appli + `dwm.exe`) : CueStar 10,7 % ; mpv décodage
  GPU 13,7 % ; mpv rendu léger 16,1 % ; mpv calé sur l'écran 29,8 % (CueStar 11,1 %). mpv est
  en « Composed: Flip » (recomposé par `dwm.exe`), CueStar en Independent Flip.
- **Point 5** : filtres de couleur non configurés, aucune préférence GPU imposée à CueStar.
  Auto HDR, gestion automatique des couleurs, Night Light et notifications restent à contrôler
  sur le PC de spectacle.

**Reste** : essai à 144 Hz (le gain y sera plus grand), essai avec des fondus, compilation sur
Mac et Linux du code partagé de `screen.rs` (la méthode ajoutée a une valeur par défaut).
