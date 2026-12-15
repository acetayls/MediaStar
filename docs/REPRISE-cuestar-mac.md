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

## Ce qui vient d'être écrit et reste à valider (build 1526)

Dans `screen.rs`, si `g.skip_repeats()` (macOS avec couche), qu'aucune transition ni réglage ni
NDI ni vignette due, et que toutes les images dues sont marquées `FRAME_INFO_REPEAT` (4) par mpv :
`skip_deck` appelle `mpv_render_context_render` avec `SKIP_RENDERING` (13), puis `wait_vsync`, puis
`report_swap`, sans composer ni présenter. Statistiques : champ « sautées ».
**À vérifier sur Mac** : (1) vitesse de lecture toujours normale (c'est ce qui s'est déjà cassé) ;
(2) « affichages ≈ 24, sautées ≈ 120 » ; (3) `WindowServer` et les deux `cuestar` sous 20 % ;
(4) images perdues toujours à zéro. Si « sautées » reste à 0, mpv ne marque pas ces images
`REPEAT` : il faudra une autre approche (voir les pistes). `CUESTAR_MAC_SANS_SAUT=1` désactive.

## Pistes si ça ne suffit pas

1. `CVDisplayLink` pour donner à l'attente les vrais instants de rafraîchissement (au lieu de la
   grille régulière).
2. Passer la présentation en Metal (`CAMetalLayer`, mpv reste en OpenGL dans les IOSurface).
   Plusieurs jours ; à garder en dernier recours.
3. Variables d'essai déjà en place : `CUESTAR_MAC_MAIN=1` (contenu de la couche posé par le fil
   principal), `CUESTAR_MAC_SANS_ESPACE=1`, `CUESTAR_GL_FINISH=1`, `CUESTAR_GL_LEGACY=1`.
4. Écartées : quitter mpv (AVFoundation) ; `vo=gpu-next`/MoltenVK ; `CAOpenGLLayer`.

## Dernier build, sans les diagnostics

Quand l'affichage est validé : retirer l'ancien chemin (`CUESTAR_GL_LEGACY` et tout ce qui va
avec dans `screen_gl.rs`), les variables d'essai ci-dessus, l'étape « Tests de l'affichage
macOS » et l'artefact de diagnostic du workflow ; garder `CUESTAR_DEBUG` si l'utilisateur le veut.
Puis `cargo check -p cuestar --target aarch64-apple-darwin --tests`, tag
`mediastar-mac-AAAAMMJJ-HHMM`, et l'utilisateur télécharge le `.dmg` sur la page Actions de
GitHub.

## Pratique

- Le code macOS ne se compile pour de bon que sur GitHub ; depuis Windows :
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
