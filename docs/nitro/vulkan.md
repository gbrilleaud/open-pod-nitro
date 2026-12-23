# Open-Pod Nitro sur Vulkan

Lot `feature/nitro-vulkan`, commencé le 22/12/2026 à la demande de Guillaume, sur la base de
`feature/nitro-wgpu-essai` ([l'essai](wgpu-essai.md)). Un 3e exécutable, **`open-pod-vulkan`**,
à côté des deux exe raylib, qui ne changent pas.

Légende : **mesuré** = exécuté sur cette machine (RTX 5070, Windows 11) ; **non testé** = écrit,
pas exécuté.

## 1. Le choix d'architecture

Trois voies étaient possibles :

| Voie | Pour | Contre |
| --- | --- | --- |
| Réécrire le rendu (une 2e `open-pod-render`) | code moderne, taillé pour Vulkan | chaque shader, chaque écran existe deux fois ; toute évolution, d'Open-Pod ou de Nitro, est à refaire |
| Un trait « moteur » que raylib et wgpu implémentent | un seul jeu | tout `open-pod-render` et `apps/game` à réécrire autour du trait : une divergence énorme avec l'amont |
| **Une crate qui a l'API de raylib, sur wgpu** | **les mêmes sources se compilent deux fois ; rien à refaire** | il faut reproduire raylib au détail près |

La troisième est retenue. `crates/open-pod-raylib-wgpu` réécrit la part de l'API de raylib-rs 6
qu'Open-Pod utilise, sur **wgpu 31** (Vulkan), **winit** (fenêtre, clavier, souris) et **cpal**
(son). Deux paquets, qui ne sont chacun qu'un `Cargo.toml`, compilent alors les sources
existantes en l'appelant `raylib` :

```text
crates/open-pod-render/src ─┬─ open-pod-render       + raylib                ─▶ open-pod, open-pod-gl43
                            └─ open-pod-render-wgpu  + open-pod-raylib-wgpu ─┐
apps/game/src ──────────────┬─ open-pod                                      │
                            └─ open-pod-vulkan  ◀─────────────────────────────┘
```

Ce que ça donne :

- Une correction d'Open-Pod ou une nouveauté de Nitro dans le rendu, les menus ou la course
  arrive dans les trois exe sans travail de portage.
- Les shaders restent ceux du jeu, en GLSL : `naga` (le traducteur de wgpu) les lit au
  lancement. Le traducteur (`glsl.rs`) réécrit seulement ce que Vulkan demande : les uniformes
  dans un bloc, les textures séparées de leur échantillonneur, les numéros d'entrées et sorties.
- Si une fusion amont se sert d'une fonction de raylib absente de la crate, la compilation le
  dit, avec son nom.

### 1.1 Ce que la crate reproduit de raylib

- **L'ordre des tracés.** raylib garde les formes 2D et les panneaux dans un lot, vidé à des
  moments précis (changement de mode, de shader, de mélange…), alors que les maillages partent
  tout de suite. La crate suit les mêmes règles (`core_state.rs`).
- **Le sens des images.** OpenGL compte les lignes depuis le bas. Les images gardent ce sens en
  mémoire et ne sont retournées qu'à l'affichage : `gl_FragCoord`, `dFdy`, les cadres de
  l'écran partagé et du rétroviseur gardent leur sens d'origine.
- **Les réglages** : filtres et niveaux de texture, profondeur, faces cachées, mélanges,
  anticrénelage 4×, cadence des images, touches vues une image.
- **Le son.** Même file de deux blocs, même niveau : raylib joue un flux centré à 0,6875 de sa
  force (sa loi de panoramique), la crate aussi.
- **Le plein écran** garde l'écran allumé, comme GLFW (Windows seulement) : une course à la
  manette ne touche ni clavier ni souris.

### 1.2 Points d'intégration dans les sources d'Open-Pod

| Fichier | Ce qui change |
| --- | --- |
| `Cargo.toml` | une ligne dans `[workspace.lints.rust]` : le nom `nitro-vulkan` est connu |
| `crates/open-pod-render/src/{bloom,dynamic_sky,gpu,pack_sky,sky}.rs` | des constantes de shaders visibles dans la crate, pour le test |
| `crates/open-pod-render/src/lib.rs` | les tests qui passent tous les shaders dans la chaîne Vulkan |
| `crates/open-pod-render/src/rt.rs` (Nitro) | la scène des rayons matériels, sous `nitro-vulkan` |
| `apps/game/src/opengl.rs` (Nitro) | le relais vers `open-pod-vulkan` (§3) |
| `apps/game/src/race_render.rs` | le texte du message « pas d'ombres de lampes » |
| `crates/open-pod-nitro/src/config.rs` (Nitro) | `[render] engine` et `hardware_rays` |

### 1.3 Dépendances ajoutées

Toutes sur crates.io, licences compatibles avec la GPL-3.0 :

| Crate | Rôle | Licence |
| --- | --- | --- |
| `naga` 31 | traduire les shaders (déjà tirée par wgpu) | MIT ou Apache-2.0 |
| `cpal` 0.18 | sortie son | Apache-2.0 |
| `arboard` 3 | presse-papiers | MIT ou Apache-2.0 |
| `wgpu` 31, `winit` 0.30, `pollster`, `bytemuck` | déjà là depuis l'essai | MIT, Apache-2.0, Zlib |

La police de raylib (`font.rs`) est copiée de raylib, licence zlib, avec sa mention.

## 2. Fabriquer et lancer

```bash
cargo build --release -p open-pod-vulkan      # target/release/open-pod-vulkan
packaging/nitro/build-opengl.sh               # les trois exe, dans target/nitro-opengl
```

Il faut ce que demande `open-pod` (FFmpeg, libclang), plus rien : ni CMake, ni raylib, ni SDK
Vulkan. `open-pod-vulkan` a les options d'`open-pod`. La variable `WGPU_BACKEND` (`dx12`, `gl`,
`metal`) essaie un autre moteur de wgpu ; seul `vulkan`, le défaut, est vérifié.

Les tests qui dessinent sont ignorés par défaut, faute de carte graphique en CI :

```bash
cargo test -p open-pod-render --test bloom_gpu -- --ignored     # raylib
cargo test -p open-pod-render-wgpu -- --ignored                 # Vulkan
```

`cargo test --workspace` passe déjà tous les shaders du jeu dans `naga`, puis dans les
vérifications de wgpu, sur sa carte factice (`the_shaders_make_pipelines`).

## 3. Le choix du moteur

```toml
[render]
engine = "opengl"        # "vulkan"
opengl = "3.3"           # "4.3"
hardware_rays = false    # en Vulkan : §4
```

`open-pod` lit cette section avant d'ouvrir sa fenêtre et passe la main au bon exécutable
(`apps/game/src/opengl.rs`), avec les mêmes options :

```text
engine = "vulkan" ─▶ open-pod-vulkan ─ absent, ou pas de Vulkan ─┐
                                                                 ▼
engine = "opengl" ─────────────────────────────────▶ opengl = "4.3" ─▶ open-pod-gl43 ─ absent,
                                                     opengl = "3.3"         │      pas de 4.3
                                                          ▼                 ▼
                                                     open-pod, en OpenGL 3.3
```

Chaque repli laisse une ligne dans le journal. Un exécutable qui ne peut pas ouvrir sa fenêtre
sort avec le code 75, ce qui le distingue d'une partie terminée. Lancés directement,
`open-pod-gl43` et `open-pod-vulkan` ne passent la main à personne.

Une version de Nitro antérieure ne connaît pas `engine` : elle ignore alors toute la section
`[render]` et reste en OpenGL 3.3.

## 4. Les ombres des lampes

`[lighting] shadows` les commande, comme en OpenGL 4.3.

- **Par calcul (défaut).** Le shader du jeu parcourt le BVH du circuit, tel quel.
- **Par la carte (`hardware_rays = true`).** wgpu dit cette partie expérimentale, d'où le
  réglage coupé. Les triangles du circuit vont dans une structure d'accélération, et la fonction
  `shadowRay` du shader est remplacée par un *ray query*. `naga` ne sait pas lire de ray query en
  GLSL : la remplaçante est écrite en WGSL et greffée dans le shader déjà lu
  (`glsl.rs`, `trace_in_hardware`). Un test vérifie que le `shadowRay` du jeu n'a pas changé de
  forme. Sans unités de lancer de rayons, ou avec trop de triangles, le BVH reste en service.

## 5. Où en est le portage

| Étape | État |
| --- | --- |
| 1. Piste (brume, phares, lampes, relief, détail, sens miroir, objets animés, panneau, éclat du soleil) | fait, comparé |
| 2. Voitures (pièces, chromes, ombres, dégâts, traces, fumée, particules) | fait, comparé ; **fantômes** : leur shader dessine sur la carte, mais pas vus en course |
| 3. Ciels (jeu, packs, dynamique), halo, rétroviseur, écran partagé | fait, comparé |
| 4. Menus, HUD, polices, images HD, fondus, vidéos | fait, comparé (15 menus) |
| 5. Fenêtre, clavier, souris, son, plein écran | fait, essayé ; **manette** : détectée, conduite pas essayée ; **presse-papiers** : pas essayé |
| 6. Partie complète | fait : menus, 3 tours de Beltane, classement, records, menu principal |
| 7. Ombres des lampes | fait, par calcul et par la carte |
| 8. Choix du moteur | fait, 8 cas de relais essayés |

### 5.1 Comparaisons

Même course, même tick, les deux moteurs, images de 1600 × 900. L'écart est la moyenne des
différences par canal, sur 255.

| | Beltane | Alderon | Zed | Roc |
| --- | --- | --- | --- | --- |
| Jeu d'origine | 0,26 | 0,31 | 0,24 | 0,24 |
| Pack HD | 0,48 | 0,51 | 0,36 | 0,34 |

Le reste est du bruit de bord : Vulkan retourne l'image, donc les échantillons de
l'anticrénelage 4× se placent autrement, et l'agrandissement du tableau de bord arrondit
certaines lignes d'un pixel dans l'autre sens. Mesurés de même au tick 180 : écran partagé 0,89, sens miroir 0,38, ciel dynamique de
Pompeii 0,54 à 0,74, halo partout 0,44 à 0,74 (tick 120). Au-delà de 1, les images relues
montraient deux instants différents (caméra, voyants, nuages), pas un défaut.

Sur un tour complet de Beltane au pilote automatique, les deux moteurs ont la même simulation :
75 ticks de choc contre un mur, 172 contre une voiture, 1 286 particules au plus.

### 5.2 Mesures

RTX 5070, 1600 × 900, sans synchro, un moteur à la fois, ComfyUI ouvert mais inactif. Images
par seconde, médiane de 5 secondes de course :

| | Beltane | Alderon | Zed | Roc |
| --- | --- | --- | --- | --- |
| Jeu d'origine, OpenGL 4.3 | 1 091 | 1 152 | 1 104 | 1 134 |
| Jeu d'origine, Vulkan | **1 760** | **1 790** | **1 624** | **1 446** |
| Pack HD, OpenGL 4.3 | 1 088 | 1 246 | 1 106 | **1 130** |
| Pack HD, Vulkan | **1 686** | **1 751** | **1 581** | 1 047 |

OpenGL est limité par le processeur (0,85 ms de tracés par image, contre 0,1 en Vulkan), Vulkan
par la carte. Roc en HD est le seul cas où Vulkan est derrière, de 7 % ; cause non cherchée.

Les ombres des lampes, sur un tour de Beltane en HD avec halo et 18 lampes (médiane de 82
secondes) : OpenGL 4.3, 1 026 images par seconde ; Vulkan par calcul, 1 572 ; Vulkan par les
rayons de la carte, 1 572. Même image des deux façons.

Son, crête moyenne sur 6 secondes de course : 0,317 en Vulkan, 0,319 en OpenGL ; aucun bloc en
retard.

## 6. Limites et points qui résistent

- **Écran éteint par Windows, synchro activée** : le pilote NVIDIA ne rend alors que 4 images
  par seconde en Vulkan (OpenGL, lui, ne se synchronise plus). La course garde sa vitesse. En
  plein écran, le jeu empêche l'extinction.
- **Premières images d'une course** : une pointe d'une vingtaine de millisecondes, le temps de
  fabriquer les pipelines (OpenGL en a une de 70 à 90 ms).
- **Plein écran exclusif** : comme avec raylib, il prend la taille de l'écran, pas celle du
  réglage `resolution`. En Vulkan c'est une fenêtre sans bord sur tout l'écran.
- **F12** : raylib écrit de lui-même `screenshot000.png` dans le dossier courant. La version
  Vulkan ne le fait pas ; les captures du jeu (code `SCRSHOTS`, puis F12) marchent.
- **Rayons matériels** : expérimentaux dans wgpu, et sans gain mesurable ici (§5.2).
- **Même rendu, même lumière** : ce moteur ne change pas l'image. Il ouvre la porte à des effets
  qu'OpenGL 3.3 ne permet pas, à décider ensuite.

Non testé : Linux et macOS (la crate est écrite pour, `keep_screen_on` n'agit que sous Windows),
cartes AMD et Intel, conduite à la manette, presse-papiers, réseau local et internet, moteurs `dx12`, `gl` et
`metal` de wgpu.

## 7. À surveiller aux fusions avec Open-Pod

- Une fonction de raylib qu'Open-Pod n'utilisait pas encore : `open-pod-vulkan` ne compile plus,
  l'ajouter dans `crates/open-pod-raylib-wgpu`.
- Une dépendance ou une option ajoutée à `apps/game/Cargo.toml` ou à
  `crates/open-pod-render/Cargo.toml` : la reporter dans `apps/game-vulkan` et
  `crates/open-pod-render-wgpu`, et `crates/open-pod-device-wgpu` pour la sortie audio.
- Un nouveau shader : l'ajouter à la liste de `vulkan_tests` (`open-pod-render/src/lib.rs`).
- Un changement de `shadowRay` (`rt.rs`) : un test le signale, `SHADOW_RAY` (`glsl.rs`) est à
  revoir.
