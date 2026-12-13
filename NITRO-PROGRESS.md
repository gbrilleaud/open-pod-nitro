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

Décomposition du premier jalon de `ROADMAP-NITRO.md` en lots, dans l'ordre de dépendance.

| Lot | Branche | Contenu | Statut |
| --- | --- | --- | --- |
| 0 | `feature/nitro-socle` | CLAUDE.md, ROADMAP-NITRO.md, ce journal | en cours |

(Les lots suivants sont détaillés au fil de l'avancement.)

---

## 3. Point de reprise

- Branche courante : `feature/nitro-socle` (depuis `develop` à `b4ab0cb`).
- Prochaine étape : voir le tableau du plan.
