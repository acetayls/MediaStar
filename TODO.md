# À faire

## Mise à jour depuis GitHub (MediaStar)

Dépôt public `acetayls/MediaStar`. MediaStar embarque JingleStar, CueStar, SweepStar et OldStar :
une seule mise à jour pour tout. À ne rien coder pendant un show.

- **Tags à suivre** : `mediastar-vX.Y.Z` uniquement (le dépôt a aussi `cuestar-v…`,
  `jinglestar-v…` et `v0.1.x`, à ignorer). Ignorer les préversions. Dernier tag : `mediastar-v0.0.3`.
- **Vérification** : au démarrage, en tâche de fond, au plus une fois par jour, et à la demande
  (réglages). `GET https://api.github.com/repos/acetayls/MediaStar/releases` ; silencieuse hors
  ligne ; désactivable. Comparer à la version de `Cargo.toml`.
- **Prévenir** : pastille « Version X disponible » ; **afficher le changelog (notes de la release)
  avant de choisir Télécharger**.
- **Télécharger** le fichier de la même plateforme dans un dossier temporaire (progression,
  Annuler) :
  - Windows : installeur `.exe` (pas le `.zip`) ;
  - macOS : `MediaStar-<version>-macos-intel.dmg` ou `…-macos-apple-silicon.dmg` ;
  - Linux : `MediaStar-<version>-linux-x86_64.AppImage`.
- **Confirmer** une fois le téléchargement fini : « Quitter MediaStar et installer ? », puis quitter
  et lancer l'installeur (Windows : remplace la version ; macOS : ouvre le .dmg ; Linux : enregistre
  l'AppImage à côté de l'ancien).
- **Garde-fous** : vérifier la taille (et le SHA-256 s'il est publié dans la release), prévenir si
  une lecture est en cours, ne jamais lancer de vérification ni de téléchargement sans l'accord de
  l'utilisateur pendant un show.
- Vérifier le nom exact de l'installeur Windows produit par `build-mediastar.yml` avant de coder.

## OldStar : DM3

- EQ des mix (4 bandes `Mix/PEQ/*`, HPF/LPF ON) et gain de préampli (`IO:Current/InCh/HAGain`,
  0–64 dB) : pas encore faits. Pas de commande 48 V. Étendre la liste fermée d'ordres.
- Vérifier sur la vraie DM3 le master et les groupes de mute.

## JingleStar

- On ne peut pas changer les jingles de place.
- Réfléchir à un mode exclusif des jingles (lancer un jingle arrête les autres du module).

## SweepStar

- L'IR n'est pas très visible.
- Les mesures peuvent-elles naviguer entre Sweep et Transfert ?
