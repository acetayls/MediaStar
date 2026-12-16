# Reprise : CueStar sur Mac (affichage et GPU)

Note écrite le 15/12/2026 pour reprendre le travail dans une autre session. Version en cours :
**0.0.6**, rien n'est publié.

## Le problème de départ

Sur un Mac M1 Max (écran externe 1080p à 144 Hz, média H.264 1080p à 24 i/s), CueStar occupait
trop le GPU : `WindowServer` à 20 % (IINA, même libmpv : 3,7 %), les deux processus `cuestar` à
environ 10 % chacun, et l'image saccadait (une douzaine d'images « en retard » par seconde sur 24).
Le décodage n'y est pour rien (VideoToolbox ou CPU, même coût) ; ni le monitoring ni le NDI non
plus ; ni la fréquence de l'écran ni le mode fenêtre. Le coût est dans la **présentation** : un
échantillon (`sample`) montrait `flushBuffer` → `NSCGLSurface synchronize` à chaque image.

## Ce qui est fait (tout est poussé sur `main`)

- Gel de l'image avec l'interpolation décochée : corrigé (`display-resample` forcé sur macOS,
  `features.rs`, commit `43214c4`).
- **Affichage par couche** (`apps/cuestar/src/output/mac_layer.rs`, utilisé par `screen_gl.rs`) :
  composition dans trois IOSurface (textures rectangulaires liées par `CGLTexImageIOSurface2D`),
  présentées par `CALayer.contents` sous `CATransaction`. Image retournée dans le shader
  (uniforme `vflip`). Espace colorimétrique de l'écran posé sur les IOSurface, fenêtre et couche
  racine opaques. Résultat mesuré par l'utilisateur : lecture à la bonne vitesse, **plus aucune
  image perdue ou en retard** dans la barre du bas.
- Attente du rafraîchissement dans `present` (grille régulière à la fréquence de l'écran,
  `next_tick`). Sans elle la vidéo se lisait trop vite (mpv mesurait mal l'écran).
- **Images répétées sautées** (commit `e956c7a`, build `mediastar-mac-20261215-1526`) : voir
  ci-dessous, **non encore essayé**.
- Tests automatiques `mac_layer` (macOS seulement, étape « diagnostic » du workflow
  `.github/workflows/build-mediastar-mac.yml`, `continue-on-error`, journal en artefact
  `diagnostic-affichage-macos`). Ils se sautent si GitHub n'a pas de contexte OpenGL.

## Dernières mesures de l'utilisateur (avant le saut des images répétées)

- `WindowServer` **40 %**, GPU total 60 %, CPU 17 % : pire qu'avant (20 %).
- Statistiques (`CUESTAR_DEBUG=1`) : `rendus [0,144]`, `images reçues [10,145]`, **affichages 145**,
  identiques avec et sans interpolation. Donc mpv livre une image **par rafraîchissement**
  (calage `display-resample`) et on dessine, compose et présente les 145 : c'est ce qui coûte.
- Ligne du journal confirmée : « Affichage macOS : couche et IOSurface ».

## Saut des images répétées (build 1526) : validé au banc

Dans `screen.rs`, les images marquées `FRAME_INFO_REPEAT` sont sautées (`SKIP_RENDERING`), sans
composer ni présenter. Au banc (voir plus bas) : affichages ≈ 30, sautées ≈ 110 par seconde sur un
média à 30 i/s, `WindowServer` 25 % → 5,5 % de GPU. `CUESTAR_MAC_SANS_SAUT=1` désactive.

## Session du 15 au 16/12/2026, sur un Mac de développement (fusionné dans `main`)

Mac M1 Max, macOS 26.5, écran externe VG279 1080p 144 Hz. Rust installé en local : on compile
et on mesure directement sur le Mac (`. ~/.cargo/env; cargo build --release -p cuestar`,
`target/Frameworks` → lien vers `/Applications/MediaStar.app/Contents/Frameworks`). La cible
`x86_64-pc-windows-msvc` est installée : `cargo check -p cuestar --target x86_64-pc-windows-msvc`
vérifie le code Windows (compilation seulement, rien n'a tourné sous Windows).

### Banc de mesure automatique : `tools/banc-mac`

`banc.py` lance l'une après l'autre des variantes (CueStar réel avec ses variables d'essai, et un
prototype Swift `proto/proto.swift` : CALayer, Metal, AVSampleBufferDisplayLayer, AVPlayer) et
relève chaque seconde GPU/CPU de `WindowServer`, du lecteur et du décodeur VideoToolbox (`ioreg`
AGXDeviceUserClient, `ps`). Rapport dans `tools/banc-mac/resultats/<date>/rapport.md`. Voir son
`README.md`. Mesurer Mac réveillé, **déverrouillé**, sans y toucher : le banc lance `caffeinate`,
mais l'écran de verrouillage et l'économiseur jouent un fond animé (WallpaperAerialsExtension,
décodeur VideoToolbox) qui fausse tout (repos à 8 % GPU / 40 % CPU pour `WindowServer`). Les
mesures de `resultats/20261216-0001` et après sont faussées ainsi.

### Fait dans le code

Mac (mesuré) :
- **Présentation Metal par défaut** (`mac_layer.rs`) : `CAMetalLayer`, l'IOSurface composée est
  copiée (blit) dans le drawable puis `presentDrawable`. `CUESTAR_MAC_CALAYER=1` revient à la
  CALayer. Espace colorimétrique de l'écran posé sur la couche (sans lui, `WindowServer` convertit :
  2,3 % de GPU au lieu de 0,6 %).
- **CVDisplayLink** : l'attente se cale sur les vrais rafraîchissements de l'écran de la fenêtre.
  `CUESTAR_MAC_GRILLE=1` revient à la grille régulière (nettement moins bonne : ~100 retards).
- **Attente du rafraîchissement corrigée** (`Vsync::wait`) : elle oubliait d'abord les signaux
  déjà arrivés, donc chaque image qui débordait sur un rafraîchissement en perdait un entier. mpv
  (`display-resample`) avance d'une image par rafraîchissement annoncé : la lecture ralentissait
  (vitesse 0,975, ~50 retards en 15 s). Maintenant : vitesse 0,999, 2 à 4 retards, comme le
  prototype.
- **Fenêtre de sortie placée par `NSWindow setFrame:`** (`on_top.rs`, `mac_cover`) : elle était
  décalée de 30 points vers le bas.
- **Fenêtre nettoyée** (`mac_layer.rs`, `attach`) : pas d'ombre, fond noir, vue winit qui ne
  dessine rien (`layerContentsRedrawPolicy` jamais, `contents` vidé, fond noir). Gros gain :
  `WindowServer` 5,7 % → 0,6 % de GPU (ombre seule : 3,3 points). La fenêtre de winit avait une
  ombre, le fond système et une image plein écran de la vue sous la vidéo : `WindowServer`
  recomposait tout à chaque image au lieu d'envoyer la surface telle quelle à l'écran.
- **Plus rien du système sur la sortie** (`on_top.rs`, `mac_cover`) : style sans bord pur (ni
  redimensionnement par les bords, ni Cmd + M), pas d'animation d'apparition, jamais rangée par le
  pavage de macOS 15 ni par Stage Manager, visible avec une app en plein écran. Avec un écran
  dédié (plusieurs écrans), niveau « bouclier » (`CGShieldingWindowLevel`) : notifications, volume,
  Centre de contrôle ne passent plus devant l'image ; un seul écran : niveau 101 comme avant.
- **Processus de sortie jamais ralenti** (`on_top::no_throttle`, appelé dans `run`) : ni App Nap
  ni regroupement des minuteries (`NSProcessInfo beginActivity`, latence critique). La veille
  reste réglée par l'option de la régie.
- **Scripts intégrés de mpv coupés** (`window.rs`) : `load-scripts=no` ne vise que ceux de
  l'utilisateur ; stats, console, select, positioning, commands, context_menu… tournaient dans
  chaque lecteur (12 fils Lua). ~1 point de CPU en moins.
- `CUESTAR_MAC_SYNC` (essai de synchro sur le son) retiré : sans effet.

Windows (compilé, **pas essayé**) :
- `on_top::bare` : DWM sans coins arrondis, bordure, fond Mica/acrylique, ombre ni cadre, ni
  animations sur la sortie plein écran ; réglages du système rendus en mode fenêtre (touche F).
  Feature `Win32_Graphics_Dwm` ajoutée dans `apps/cuestar/Cargo.toml`.
- `on_top::no_throttle` : jamais bridé par EcoQoS, résolution de minuterie respectée.

### Mesures propres (boucle logo Talents71, 30 i/s, écran 144 Hz, 15 s)

| Version | WindowServer GPU | Lecteur CPU | Retards | Vitesse |
|---|---|---|---|---|
| Repos | 0,7 à 1,2 % | — | — | — |
| Build 1526 (CALayer, grille) | 5,5 % | ~15 % | ~160 /20 s | 0,92 |
| Metal + CVDisplayLink, fenêtre winit telle quelle | 5,7 % | 19 % | 45–120 | 0,95–0,98 |
| … sans l'ombre seulement | 2,4 % | 20 % | 48 | 0,98 |
| … fenêtre nettoyée | 0,6 % | 20 % | 45–52 | 0,975 |
| … + attente corrigée | 0,7 % | 20,5 % | 2–4 | 0,999 |
| **… + scripts mpv coupés (actuel)** | **1,0 %** (repos 1,0) | **19,3 %** | **3** | **0,999** |
| Prototype Swift Metal | 0,4–1,7 % | 16–17 % | 2–12 | 0,993–0,998 |

Écart restant avec le prototype (~1,5 point de GPU, ~3 de CPU) : la passe de composition de
CueStar (mapping, fondus, deux lecteurs) et le second lecteur mpv. C'est le travail de CueStar :
la contourner dans le cas simple ajouterait un chemin à part pour presque rien. Pas fait.

### Choix faits

- **Garder `display-resample`** (calage sur l'écran) : la synchro sur le son ne gagnerait que ~2
  points de CPU au prototype, et le calage donne la meilleure fluidité quelle que soit la
  fréquence de l'écran. Avec l'attente corrigée, la vitesse est juste.
- **Metal + CVDisplayLink + fenêtre nue** : le chemin par défaut.

## Principe confirmé par l'utilisateur

CueStar est une application plein écran qui fait elle-même toute la composition : **le système ne
doit en aucun cas avoir d'incidence sur le rendu**. Aucune ombre, aucun fond, aucun effet du
système sur la fenêtre de sortie, sur toutes les plateformes. Le but est une seule surface opaque
envoyée telle quelle à l'écran.

## Reste à faire

1. ~~Validation à l'œil sur le Mac~~ : **validée par l'utilisateur le 16/12/2026** (fluidité,
   couleurs, fondus, touche F, clavier sur la sortie).
2. **Windows** (détail dans `docs/REPRISE-cuestar-windows.md`) : essayer la sortie (coins, bordure, animations, touche F) ; vérifier dans PresentMon
   que la sortie est en « Hardware: Independent Flip ». L'erreur d'attente du Mac n'existe pas
   dans `screen_d3d11.rs` (DXGI cale sur l'écran par son objet d'attente), mais Windows compose et
   présente encore les ~144 images/s, répétitions comprises (`skip_repeats` faux) : piste
   d'économie, à mesurer sur le PC (il faudrait alors une attente du rafraîchissement dans
   `wait_vsync`, par exemple `IDXGIOutput::WaitForVBlank`).
3. Puis retirer les variables d'essai : `CUESTAR_MAC_CALAYER`, `CUESTAR_MAC_GRILLE`,
   `CUESTAR_MAC_SANS_SAUT`, `CUESTAR_MAC_MAIN`, `CUESTAR_MAC_SANS_ESPACE`, `CUESTAR_GL_FINISH`,
   `CUESTAR_GL_LEGACY` (voir « Dernier build » ci-dessous). Écartées : quitter mpv
   (AVFoundation) ; `vo=gpu-next`/MoltenVK ; `CAOpenGLLayer` ; AVSampleBufferDisplayLayer
   (`WindowServer` ~29 % CPU).
4. Fusionné dans `main` et poussé le 16/12/2026 (branche `cuestar-mac-metal`). Pas encore de
   build `.dmg` (tag `mediastar-mac-AAAAMMJJ-HHMM`). Fichiers : `apps/cuestar/`
   (Cargo.toml, output/mac_layer.rs, on_top.rs, screen_gl.rs, window.rs, mod.rs),
   `docs/REPRISE-cuestar-mac.md`, `docs/REPRISE-cuestar-windows.md`, `tools/banc-mac/` (sans `resultats/` ni `build/`).

## Dernier build, sans les diagnostics

Quand l'affichage est validé : retirer l'ancien chemin (`CUESTAR_GL_LEGACY` et tout ce qui va
avec dans `screen_gl.rs`), les variables d'essai ci-dessus, l'étape « Tests de l'affichage
macOS » et l'artefact de diagnostic du workflow ; garder `CUESTAR_DEBUG` si l'utilisateur le veut.
Puis `cargo check -p cuestar --target aarch64-apple-darwin --tests`, tag
`mediastar-mac-AAAAMMJJ-HHMM`, et l'utilisateur télécharge le `.dmg` sur la page Actions de
GitHub.

## Pratique

- Le code macOS se compile sur GitHub ou sur le Mac de développement ; depuis Windows :
  `cargo check -p cuestar --target aarch64-apple-darwin --tests` (~100 s, à lancer en arrière-plan).
- Le journal de CueStar est en **UTC** (voulu, ne pas changer) : sur le Mac de l'utilisateur,
  l'heure locale = journal + 1 h en hiver.
- Lancer sur Mac avec les statistiques :
  `CUESTAR_DEBUG=1 /Applications/MediaStar.app/Contents/Helpers/CueStar.app/Contents/MacOS/cuestar`
- Ne pas `git add -A` : `docs/*.pdf`, `tools/yamaha_probe.py`, `yamaha_probe.txt` sont à
  l'utilisateur. Ne pas lancer `cargo build --release` pendant qu'`oldstar.exe` tourne. Compiler
  seulement l'application concernée (`-p jinglestar`, pas `mediastar`).
- Le workflow « CI » échoue sur le formatage de `apps/jinglestar/src/ui/modules.rs` (sans lien
  avec CueStar) : à reformater si l'utilisateur le demande.

## Autres sujets ouverts

- **JingleStar / M32** : les boutons Assign (`/-stat/userpar/NN/value`) comptent maintenant comme
  des appuis (commit `6651998`), **essayé et validé sur la M32 le 15/12/2026**. Les encodeurs de la
  section Assign passent sans doute par les mêmes adresses : un encodeur tourné depuis 0 pourrait
  déclencher (non vérifié).
- **OldStar** : vu-mètres de la M32 (stéréo, bus) validés avec un vrai signal le 15/12/2026.
  Restent : entrées stéréo de la QL1 non affichées ; vu-mètres de mix Yamaha (SysEx) en attente.
- **Linux** : le code partagé `screen_gl.rs` a changé (uniforme `vflip`) ; la compilation Linux n'a
  pas pu être vérifiée depuis Windows (il manque `pkg-config`). Vérifier sur GitHub ou sur une
  machine Linux.
