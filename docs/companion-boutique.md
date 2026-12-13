# Module Companion dans la boutique Bitfocus

But : que le module MediaStar s'installe et se mette à jour depuis la page **Modules** de
Companion 4 (versions approuvées par Bitfocus, téléchargeables dès Companion 4.0).

Sources (vérifiées le 13/12/2026) : guide développeurs Bitfocus
(<https://companion.free/for-developers/module-development/>), pages *Releasing your module*,
*manifest.json*, *Licensing*, et le contrôle automatique `bitfocus/actions`
(`module-checks.yaml`) que le portail fait tourner sur chaque version soumise.

## Exigences et état du module

| Exigence Bitfocus | État dans `companion/mediastar` |
| --- | --- |
| Dépôt `companion-module-<fabricant>-<produit>`, créé par Bitfocus depuis le portail | à demander : `companion-module-mediastar-suite` |
| `id` du manifest = nom du dépôt sans `companion-module-` | `mediastar-suite` (ancien `mediastar` dans `legacyIds`) |
| `repository` / `bugs` du manifest et de `package.json` | pointent vers `bitfocus/companion-module-mediastar-suite` |
| `version` et `runtime.apiVersion` du manifest à `0.0.0` | oui (remplis au build depuis `package.json`) |
| `products` non vide, `manufacturer`, `keywords` sans répéter les noms | MediaStar ; JingleStar, CueStar |
| Licence `MIT` dans `package.json`, fichier `LICENSE` | ajouté |
| `companion/HELP.md` | présent (anglais + résumé français) |
| yarn obligatoire : `yarn.lock` présent, pas de `package-lock.json` | yarn 4.19 (corepack), `yarn.lock` généré |
| `@companion-module/tools` ≥ 2.8.0 | 2.9.1 |
| `@companion-module/base` ≥ 1.11, runtime `node22` ou `node26` | 1.12.1, `node22` (Companion 4.0 et plus) |
| Tag git `v<version>` = version de `package.json` | à créer à chaque version (`v0.0.6`…) |
| Mise en forme prettier (règles Bitfocus), contrôle `.github/workflows` | `yarn format` fait, workflow de contrôle ajouté |

Vérifié dans le conteneur : `yarn install`, `yarn test` (3/3), `yarn companion-module-check`,
`yarn package` → `mediastar-suite-0.0.6.tgz` dont le manifest a `apiVersion` 1.12.1.

On reste sur l'API 1.12 exprès : la plus large compatibilité Companion 4, et la 1.15 n'est pas
reconnue par Companion 5.1 (voir le README du module). L'API 1.x reste prise en charge par Bitfocus.

## Ce que Pierrick doit faire

1. **Choisir le nom définitif** (proposé : `mediastar-suite`). Il se discute avec l'équipe
   Bitfocus dans la demande ; s'il change, changer `id`, `repository`, `bugs` (manifest) et
   `name`, `repository` (`package.json`).
2. **Renseigner le mainteneur** dans `companion/manifest.json` (`maintainers` : nom et e-mail
   de contact ; une adresse `noreply` GitHub convient si tu ne veux pas d'e-mail public).
3. **Portail** : se connecter avec GitHub sur <https://developer.bitfocus.io/>, demander un
   dépôt (*request a repository*) nommé `mediastar-suite`. Bitfocus crée
   `github.com/bitfocus/companion-module-mediastar-suite` et t'y donne accès. Les questions vont
   sur le Slack Bitfocus, canal `#module-development`.
4. **Pousser le module dans ce dépôt** depuis `E:\GitHub\MediaStar` (garde l'historique du dossier) :
   ```
   git subtree split --prefix=companion/mediastar -b companion-boutique
   git push https://github.com/bitfocus/companion-module-mediastar-suite.git companion-boutique:main
   ```
5. **Version** : quand `package.json` dit `0.0.6` et que la 0.0.6 est prête :
   ```
   git tag v0.0.6 companion-boutique
   git push https://github.com/bitfocus/companion-module-mediastar-suite.git v0.0.6
   ```
6. **Soumettre** : portail, *My Connections*, le module, *Submit Version*, choisir `v0.0.6`
   (cocher *Is Prerelease* pour une bêta), *Submit*. Statut « Pending » : relecture par des
   bénévoles, délai variable, remarques dans le portail. Une fois approuvée, la version
   apparaît dans Companion.
7. **Versions suivantes** : monter la version dans `package.json`, CHANGELOG, puis refaire 4, 5 et 6
   (le `subtree split` redonne les mêmes commits, le push est un simple ajout).

À prévoir : le dépôt public reçoit tout l'historique du dossier `companion/mediastar`
(messages de commit en français compris). Les corrections demandées par les relecteurs se font
ici, dans `companion/mediastar`, puis on repousse.
