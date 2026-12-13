# Module Companion MediaStar

Module [Bitfocus Companion](https://bitfocus.io/companion) qui pilote JingleStar et CueStar par leur OSC, avec l'état lu par OSCQuery. Le Stream Deck passe par Companion.

## Installer dans Companion (sans Node.js)

1. Construire le paquet (voir plus bas) ou prendre `mediastar-suite-<version>.tgz`.
2. Companion 4 : page **Modules**, **Import module package**, choisir le `.tgz`.
3. **Connections**, ajouter « MediaStar », choisir l'appli, l'adresse du PC.

Le module vise l'API 1.12 de Companion (Node 22) : Companion 4.0 à 5.1 (tableau de compatibilité dans le README de `@companion-module/base`). La 1.15 n'est pas reconnue par Companion 5.1. Ne pas monter `@companion-module/base` sans vérifier la version de Companion utilisée.

## Développer

Le module suit les règles de Bitfocus : **yarn 4** (par corepack, livré avec Node), pas de `package-lock.json`.

```
cd companion/mediastar
corepack enable          # une fois (yarn 4, version fixée dans package.json)
yarn install
yarn test                # essais contre de fausses applis (sans Companion)
yarn format              # mise en forme (prettier, règles Bitfocus)
yarn companion-module-check
yarn package             # crée mediastar-suite-<version>.tgz
```

Identifiant du module : `mediastar-suite` (l'ancien `mediastar` est dans `legacyIds` : les connexions déjà créées passent au nouveau sans rien refaire).

## Boutique Companion

Le module est prévu pour le dépôt `bitfocus/companion-module-mediastar-suite` (l'identifiant du manifest doit être le nom du dépôt sans `companion-module-`). Ce dossier en est la source : on y pousse son contenu, puis une version se soumet dans le portail développeur Bitfocus. Marche à suivre : `docs/companion-boutique.md` à la racine de MediaStar.

Pour un essai direct : dans Companion, **Settings**, **Developer modules path** vers le dossier `companion/` du dépôt (après `yarn install`), le module apparaît comme module de développement.

## Dans les applis

- Activer OSC et OSCQuery dans les préférences (télécommandes).
- CueStar sur un autre PC : autoriser l'accès réseau.

Adresses : `apps/jinglestar/src/osc.rs` et `apps/cuestar/src/osc.rs`. Si elles changent, mettre à jour `src/jinglestar.js` ou `src/cuestar.js` et `test/fake-apps.js`.
