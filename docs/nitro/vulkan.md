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

### 1.2 Points d'intégration dans les sources d'Open-Pod

| Fichier | Ce qui change |
| --- | --- |
| `Cargo.toml` | une ligne dans `[workspace.lints.rust]` : le nom `nitro-vulkan` est connu |
| `crates/open-pod-render/src/{bloom,dynamic_sky,gpu,pack_sky,sky}.rs` | des constantes de shaders visibles dans la crate, pour le test |
| `crates/open-pod-render/src/lib.rs` | le test qui passe tous les shaders dans la chaîne Vulkan |

### 1.3 Dépendances ajoutées

Toutes sur crates.io, licences compatibles avec la GPL-3.0 :

| Crate | Rôle | Licence |
| --- | --- | --- |
| `naga` 31 | traduire les shaders (déjà tirée par wgpu) | MIT ou Apache-2.0 |
| `cpal` 0.18 | sortie son | Apache-2.0 |
| `arboard` 3 | presse-papiers | MIT ou Apache-2.0 |
| `wgpu` 31, `winit` 0.30, `pollster`, `bytemuck` | déjà là depuis l'essai | MIT, Apache-2.0, Zlib |

La police de raylib (`font.rs`) est copiée de raylib, licence zlib, avec sa mention.
