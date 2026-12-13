# Open-Pod Nitro — Journal de développement et point de reprise

Ce fichier trace l'avancement des lots Nitro, les tests réellement exécutés, les limites et
les reprises entre sessions. Règles permanentes : `CLAUDE.md`. Périmètre fonctionnel :
`ROADMAP-NITRO.md`.

Légende des statuts : **implémenté** (code écrit), **testé** (tests automatiques exécutés et
verts), **non testé** (écrit mais pas exécuté), **bloqué** (en attente d'une décision ou d'un
outil).

---

## 1. État des lieux (session du 13 décembre 2026)

### Dépôt et branches

| Référence | Révision | Remarque |
| --- | --- | --- |
| `upstream/main` | `b4ab0cb` (Version 1.2.6) | révision upstream de départ |
| `origin/upstream-sync` | `b4ab0cb` | miroir strict, conforme |
| `origin/develop`, `origin/recette`, `origin/main` | `b4ab0cb` | aucun commit Nitro à l'origine |
| `upstream/develop` | `b4ab0cb` | |
| `upstream/oem-adapter` | `859839b` | branche amont non suivie par Nitro (adaptation OEM) |

- Remotes vérifiés : `origin` = `gbrilleaud/open-pod-nitro`, `upstream` = `wberger/open-pod`.
- Arbre de travail initial propre sur `develop`, hormis `CLAUDE.md` et `ROADMAP-NITRO.md` non
  suivis (déposés par Guillaume, versionnés tels quels dans le lot socle).

### Architecture constatée

Workspace Cargo (Rust 2024, `rust-version` 1.92, CI en 1.99.1), 15 crates et 3 applications
(voir la section *Layout* du README). Frontières utiles pour Nitro :

- `open-pod-physics` : simulation à pas fixe, bit à bit avec l'original, sans dépendance
  graphique. Testable sans données.
- `open-pod-mesh` : géométrie et atlas de textures indépendants du rendu. Testable sans GPU.
- `open-pod-hud`, `open-pod-frame`, `open-pod-menu` : HUD et menus sous forme de listes de
  tracés, testables sans GPU.
- `open-pod-input` : liaisons touches/manettes et `controls.toml`.
- `open-pod-render` : seul adaptateur raylib (GPU, shaders, caméras).
- `apps/game`, `apps/car-viewer`, `apps/track-viewer` : binaires raylib.

### CI héritée (`.github/workflows`)

- `ci.yml` : sur tout push hors `main` et sur PR — fmt, clippy `-D warnings`, tests Linux,
  tests Windows (compilés en MinGW), macOS, `cargo deny`.
- `release.yml` : **sur push vers `main`**, construit les paquets et crée une release GitHub
  taguée `v<version>` avec le titre « open-pod ». Risque : toute promotion vers `origin/main`
  publierait une release Nitro sous le nom open-pod. À adapter dans un lot dédié avant la
  première promotion en `main` (non fait, hors jalon Beltane).

### Baseline de compilation et de tests (Windows 11, MSVC, rustc 1.99.1)

| Contrôle | Résultat |
| --- | --- |
| `cargo fmt --all --check` | OK |
| `cargo test` sur les 12 crates sans dépendance native, sans données | **696 réussis, 0 échec** |
| idem avec `OPEN_POD_DATA_DIR` = POD Gold GOG (FR, 3dfx seul) | 678 réussis, **18 échecs environnementaux** (voir ci-dessous) |
| `open-pod-render`, `open-pod-video`, `apps/*` | **non compilables sur ce poste** (voir blocage B1) |
| `cargo clippy` | non exécuté sur le workspace complet (même blocage) |

Les 18 échecs avec données réelles sont attendus pour cette copie du jeu : la copie GOG
française ne contient que les fichiers 3dfx (`.BL4`, `.BV4`, `CHROME.CH4`) ; les tests exigent
aussi la variante Software (`.BL3`, `.BV3`, `CHROME.CH3`, 143 fichiers PBDF au lieu de 79) et
les textes anglais (`RACE RESULTS`, `RANKING`, `Player 1`). Aucune des copies trouvées sur le
poste ne contient la variante Software.

### Blocages

- **B1 — chaîne native Windows incomplète.** `raylib-sys` et `ffmpeg-sys-next` exécutent
  `bindgen`, qui exige `libclang.dll` (absent du poste ; Visual Studio 2022 n'a que
  `clang-format`/`clang-tidy`). `ffmpeg-sys-next` exige aussi les en-têtes et bibliothèques
  d'import FFmpeg 9.1 (`FFMPEG_DIR`). CMake est disponible dans Visual Studio
  (`Common7/IDE/CommonExtensions/Microsoft/CMake`). La WSL Ubuntu 24.04 présente a
  `clang`, `cmake` et `cargo` mais pas `libclang-dev`, `libudev-dev`, `libgl1-mesa-dev` ni
  FFmpeg. Installer ces outils demande l'accord de Guillaume (CLAUDE.md §7.2). Conséquence :
  les points d'intégration raylib et `apps/game` ne peuvent être ni compilés ni lancés ici.

---

## 2. Plan du jalon Beltane

Décomposition du premier jalon de `ROADMAP-NITRO.md` (tronçon de piste HD, voiture HD avec
relief, nitro de rattrapage solo) en lots, dans l'ordre de dépendance. Branches empilées :
chaque branche part de la précédente ; les fusionner dans `develop` dans cet ordre.

| Lot | Branche | Contenu | Statut |
| --- | --- | --- | --- |
| 0 | `feature/nitro-socle` | CLAUDE.md, ROADMAP-NITRO.md, ce journal | **terminé** |
| 1 | `feature/nitro-boost` | nitro de rattrapage solo : logique, crochet physique, touche, jauge, `nitro.toml` | logique **testée** ; intégration jeu **non compilée** (B1) |
| 2 | `feature/nitro-hd-pack` | pack de textures externe : manifeste, composition d'atlas HD/normales, outil `nitro-pack` (export des pages d'origine, tunnel, pack de test) | **terminé et testé** (partie hors rendu) |
| 3 | à créer | rendu : atlas HD et shader de normales (piste Beltane, tunnel) | **bloqué** (B1 : rien de graphique ne compile ici) |
| 4 | à créer | voiture HD : même chaîne sur l'atlas d'une voiture, états de dégâts, salissure séparée | après le lot 3 |

Hors jalon, noté pour plus tard : CI/release Nitro (le `release.yml` hérité publierait une
release « open-pod » sur un push vers `main`), liaison manette de la touche nitro, variante
« vitesse de pointe après dégâts ».

### Lot 1 — nitro de rattrapage

Documentation : `docs/nitro/catch-up-nitro.md` (comportement, réglages, points d'intégration,
déterminisme, scénarios de validation manuelle).

Commits : `96be625` (crate `open-pod-nitro`, crochet physique, tests), `5970f64` (intégration
jeu, `Hud::damage_place`, `layout_placement`).

Tests exécutés le 13/12/2026 :

| Commande | Résultat |
| --- | --- |
| `cargo fmt --all --check` | OK |
| `cargo clippy -p open-pod-nitro -p open-pod-physics -p open-pod-hud -p open-pod-input --all-targets -- -D warnings` | OK, aucun avertissement |
| `cargo test` sur les 13 crates compilables (12 amont + `open-pod-nitro`), sans données | **716 réussis, 0 échec** |
| idem avec `OPEN_POD_DATA_DIR` (GOG FR, 3dfx) | 698 réussis, 18 échecs : **exactement les 18 de la baseline** (environnement) |
| traces bit à bit `original_trace`, `collisions`, `objects` avec données | vertes |
| `open-pod-physics --test nitro` (données) | AV1/BELTANE 125,0 → 136,6 km/h après 3 s avec +50 % |
| `open-pod-nitro --test beltane` (données) | +7 m en 4 s ; voiture intacte identique au bit près |

Non testé : compilation et clippy de `open-pod-render` et `apps/game`, essai en jeu.

### Lot 2 — packs de textures HD (partie hors rendu)

Documentation : `docs/nitro/hd-texture-packs.md` (format, outil, trois versions à comparer,
conception du rendu du lot 3).

Commit : `af6900a`. Nouvelle dépendance : `png` 0.18 (MIT/Apache-2.0, Rust pur ; entraîne
`flate2`, `fdeflate`, `miniz_oxide`, `crc32fast`, `bitflags`, toutes sous licences admises par
`deny.toml`). `cargo deny` n'a pas été exécuté (outil absent du poste).

Tests exécutés le 13/12/2026 :

| Commande | Résultat |
| --- | --- |
| `cargo test -p open-pod-nitro` sans données | 24 tests unitaires réussis |
| idem avec données | + 2 tests Beltane réussis (dont composition d'un atlas HD réel de `N_BELTAN`) |
| `cargo clippy -p open-pod-nitro -p nitro-pack --all-targets -- -D warnings` | OK |
| `nitro-pack chapters / tunnel / export / reference` sur Beltane (BL4) | OK : 5 pages 256², secteurs du tunnel 0, 6, 7, 69, 78 ; carte de normales de test vérifiée visuellement |

Ressources : aucune ressource HD définitive. Le pack de test est dérivé localement des
données du jeu (non versionné, non redistribuable). Les packs libres de la roadmap n'ont pas
été téléchargés (accord requis).

---

## 3. Point de reprise

- Branche courante : `feature/nitro-hd-pack`, empilée sur `feature/nitro-boost`, elle-même sur
  `feature/nitro-socle` (depuis `develop` à `b4ab0cb`). Rien n'est poussé sur `origin`.
- Commits Nitro : `841b2a3` (socle), `96be625` + `5970f64` + `04f129c` (nitro), `af6900a` +
  le commit de documentation du lot 2.
- Pour les tests avec données sur ce poste :
  `OPEN_POD_DATA_DIR="H:/GOG Games/POD GOLD/DATA" cargo test -p <crate>`.
- **Décision attendue de Guillaume (B1)** : autoriser l'installation de libclang (LLVM) et la
  mise à disposition des bibliothèques de développement FFmpeg 9.1 pour MSVC, ou l'installation
  des paquets de développement dans la WSL Ubuntu, ou l'envoi d'une branche Nitro sur `origin`
  pour que la CI compile. Sans l'un d'eux, aucune partie graphique ne peut être vérifiée.
- Une fois B1 levé, dans l'ordre :
  1. `cargo clippy --workspace --all-targets -- -D warnings` puis `cargo test --workspace` ;
     corriger l'intégration du lot 1 si besoin ;
  2. validation manuelle du nitro (`docs/nitro/catch-up-nitro.md`) ;
  3. lot 3 : chargement du pack et shader de normales (conception dans
     `docs/nitro/hd-texture-packs.md`), comparaison des trois versions dans le tunnel, captures ;
  4. lot 4 : voiture HD.
