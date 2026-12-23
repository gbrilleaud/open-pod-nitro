# Essai : un 3e exécutable « tout Rust » (wgpu + winit)

Lot `feature/nitro-wgpu-essai` (21/12/2026), créé depuis `develop`. Statut : **essai (spike)**,
rien n'est fusionné. Rappel de cadre (`CLAUDE.md`) : aucun changement de moteur sans la
validation de Guillaume ; ce document sert à cette décision.

Légende : **mesuré** = exécuté sur cette machine (RTX 5070, Windows 11) ; **estimé** = jugement
d'ingénierie, non vérifié.

## 1. Ce qui a été fait

Nouvel exécutable `apps/wgpu-viewer`, binaire **`open-pod-wgpu`** (~1 300 lignes de Rust et
~250 de WGSL) : il affiche **un circuit POD texturé** dans une fenêtre winit, avec une caméra
libre, par **wgpu 31** (Vulkan par défaut sous Windows, DX12 ou OpenGL au choix par
`WGPU_BACKEND`), sans raylib ni aucune bibliothèque C pour le rendu.

```text
open-pod-wgpu --data H:/POD_RUST/POD-Nitro/DATA --track ALDERON \
    --pack H:/POD_RUST/POD-Nitro/NITRO/TEXTURES/pod-platinum-hd \
    --skies H:/POD_RUST/POD-Nitro/NITRO/SKIES
```

Souris (glisser) pour regarder, ZQSD/WASD (touches physiques, donc les deux claviers) et
flèches pour avancer, E/Q monter/descendre, Maj ×5, Alt ×0,2, molette ; T vue de dessus,
R départ, L ombrage par les normales en plus de la lumière du jeu, K ciel, P position de la
caméra, Échap quitte. Options : `--overview`, `--variant bl3|bl4`, `--screenshot F.png`,
`--bench S` (S secondes sans synchro verticale, puis fps dans le journal), `--no-vsync`,
`--test-scene` (sans données), `--rt-probe` (§1.3).

### 1.1 Réutilisation (rien n'est dupliqué)

Tout ce qui lit et convertit les données est pris tel quel aux crates du jeu :

| Besoin | Crate réutilisée |
| --- | --- |
| trouver DATA, lister et lire les pistes | `open-pod-data` (`locate_data_dir`, `GameData`) |
| maillages, atlas, couleurs de sommet, grille de départ | `open-pod-mesh` (`TrackScene::from_track`, `TrackMarkers`) |
| textures HD du pack, ciel du pack, ciel du jeu cuit en image | `open-pod-nitro` (`track_hd_atlases`, `TexturePack::sky`, `bake_original`) |
| écrire le PNG de `--screenshot` | `open-pod-nitro::png_io` |

Deux morceaux « pur calcul » vivaient dans `open-pod-render` (la crate raylib) ; ils sont
**déplacés dans `open-pod-mesh`**, sans changer le comportement de raylib :

- `FlyCamera` (caméra libre) → `open_pod_mesh::FlyCamera`. `open-pod-render` la réexporte et
  garde la conversion raylib dans un petit trait `ToCamera3D` (une ligne d'import en plus dans
  `track-viewer`).
- `bvh` (la hiérarchie de boîtes des ombres lancées, GL 4.3) → `open_pod_mesh::bvh`,
  réexporté par `open-pod-render` (`open_pod_render::bvh` existe toujours).

`open-pod-mesh` ne dépendait déjà pas de raylib : aucune « feature » n'a été nécessaire.

### 1.2 Le rendu

- **Un seul tampon de sommets et un d'indices pour tout le circuit** (indices 32 bits) et un
  appel de dessin par atlas : 1 à 4 appels par piste, là où raylib découpe en modèles de
  65 535 sommets au plus (indices 16 bits).
- **Shader WGSL** (`track.wgsl`) : portage de l'essentiel de `TRACK_FS` — clé de couleur (noir
  transparent), pointillé du logiciel, tables d'ombrage du rendu logiciel et partage
  alpha/gris de Glide. **Le rendu est quasi identique à celui de raylib** à la même position
  (captures `alderon-raylib-jeu.png` / `alderon-wgpu-jeu.png`). En plus : touche L, un
  éclairage de base par la normale (lambert) par-dessus la lumière cuite.
- **Atlas en tableau de textures** (une couche par page). Les atlas HD empilent leurs pages à
  la verticale : ×4 ou ×8, un atlas de 30 pages dépasse la limite de taille des textures de
  DX12 (16 384) et de WebGPU (8 192), alors que l'OpenGL de NVIDIA (32 768) l'acceptait. En
  couches, une page fait 2 048 au plus. Effet de bord heureux : les mipmaps et le filtrage ne
  débordent plus d'une page sur la voisine (raylib mélange les bords de pages).
- Mipmaps calculées sur le processeur (wgpu n'en génère pas), anisotropie ×8 pour le HD,
  bilinéaire (3dfx) ou au plus proche (logiciel) pour les textures du jeu, comme raylib.
- **Profondeur inversée** (1 devant, 0 à l'infini, projection infinie) : pas de plan lointain à
  régler, pas de scintillement sur une piste de plusieurs milliers d'unités. MSAA ×4.
- **Ciel** (bonus a) : image équirectangulaire du pack (`[[sky]]`), sinon le ciel du jeu
  (plan + panorama) **cuit en image** par `bake_original`, dessiné sur un triangle plein écran
  (`sky.wgsl`, portage de `PACK_SKY_FS`, même gestion de la couture).

Non porté dans l'essai (le reste de `GpuTrack`) : brouillard et plan lointain de la vue de
course, phares, lampes placées et leurs ombres, relief/parallaxe/détail des packs HD, faces
miroir 3dfx, objets animés, panneau « wrong way », reflet du soleil, bloom.

### 1.3 Navigateur et lancer de rayons (bonus b et c)

- **wasm32-unknown-unknown : ça compile** (`cargo clippy -p wgpu-viewer --target
  wasm32-unknown-unknown -- -D warnings` propre). Le même `Renderer` sert ; `web.rs` ouvre la
  fenêtre dans un `<canvas>`, crée le GPU en asynchrone (`spawn_local` → événement winit),
  WebGPU si le navigateur l'a, sinon WebGL2 (feature `webgl` de wgpu). Dans le navigateur il
  montre la **scène de test** (`--test-scene` en natif) : il n'a pas les fichiers du jeu.
  **Lancé dans un navigateur** (Chromium du panneau de l'application, **WebGPU**, mesuré) :
  `cargo build --release --target wasm32-unknown-unknown -p wgpu-viewer`, puis
  `wasm-bindgen --target web` (`wasm-bindgen-cli` 0.2.130, même version que le `Cargo.lock`),
  une page de quatre lignes qui appelle `init()`, un serveur statique local : la scène s'affiche,
  la caméra répond (`navigateur-webgpu-scene-test.jpg`). Poids : 5,0 Mo de wasm (sans
  `wasm-opt`) + 146 Ko de JS. Repli WebGL2 compilé mais **non essayé**.
- **Ombres RT en WGSL : portables.** `rt_probe.wgsl` est le `shadowRay` du shader GL 4.3
  traduit ligne à ligne en compute shader, sur **le même BVH** (`gpu_nodes` /
  `gpu_triangles`). `--rt-probe` tire 1 048 576 rayons d'ombre au hasard et compare 20 000
  d'entre eux au parcours CPU (`Bvh::occluded`) — **mesuré** :

  | Piste | Triangles / nœuds / profondeur | GPU (meilleur de 4) | CPU, 1 fil | Écarts |
  | --- | --- | --- | --- | --- |
  | ALDERON | 6 890 / 7 077 / 19 | 1,50 ms, ~700 Mrayons/s | 2,7 Mrayons/s | 1 / 20 165 |
  | BELTANE | 5 428 / 5 535 / 17 | 1,43 ms, ~730 Mrayons/s | 2,7 Mrayons/s | 2 / 20 165 |

  Les 1–2 écarts sont des rayons rasants (arrondi flottant différent GPU/CPU), comme entre le
  GLSL et le CPU. Le passage au WGSL ne coûte rien de fond : `floatBitsToInt` → `bitcast`,
  `?:` → `select`. Limite : WebGL2 n'a ni compute ni tampons de stockage ; ces ombres
  resteraient réservées à WebGPU et au natif (comme aujourd'hui à GL 4.3).
- Un test (`shaders_are_valid_wgsl`) analyse et valide les trois shaders avec naga, sans GPU :
  une erreur de WGSL casse `cargo test`, pas le lancement.

## 2. Captures et performances

Captures **hors dépôt** (elles montrent les textures du jeu) dans
`C:\Users\gbril\Documents\pod-fork\nitro-captures\wgpu-essai\` :

| Fichier | Contenu |
| --- | --- |
| `alderon-raylib-jeu.png`, `alderon-wgpu-jeu.png` | même vue, raylib (track-viewer) puis wgpu : quasi identiques |
| `alderon-hd-depart.png`, `alderon-hd-dessus.png` | pack HD `pod-platinum-hd`, ciel Qwen du pack ; vue de dessus de tout le circuit |
| `beltane-jeu.png`, `beltane-hd.png` | textures du jeu puis HD ×4 (le ciel du pack par l'ouverture) |
| `pompeii-hd-ciel.png`, `arcade-hd-ciel.png` | ciels du pack en extérieur |
| `test-scene.png` | la scène de test en natif |
| `navigateur-webgpu-scene-test.jpg` | la même, en wasm dans le navigateur (WebGPU) |

Performances, **mesurées** (`--bench`, 1280 × 800, MSAA ×4, sans synchro verticale, pendant
qu'une passe ComfyUI occupait le GPU à ~80 % et 11 Go de ses 12) :

| Piste, vue | Vulkan | DX12 | OpenGL (wgpu) |
| --- | --- | --- | --- |
| ALDERON HD + ciel, départ | 2 765 fps (0,36 ms) | 1 691 fps (0,59 ms) | 875 fps (1,14 ms) |
| ALDERON HD + ciel, dessus | 2 665 fps (0,38 ms) | | |
| ARCADE HD + ciel (36 913 triangles), départ | 2 944 fps (0,34 ms) | | |

Les mesures varient d'une exécution à l'autre avec la charge de ComfyUI (ALDERON départ :
2 765 puis 3 451 fps). Chargement (lecture, conversion, HD, cuisson du ciel) : 0,4–0,8 s.
Pas de comparaison chiffrée avec raylib : `track-viewer` est bridé à 60 fps. Ces chiffres ne disent pas grand-chose du
jeu complet (voitures, phares, bloom…), seulement que wgpu n'ajoute pas de coût visible : la
scène d'un circuit POD est minuscule pour une carte actuelle.

## 3. Ce qui a coûté

- **Les changements d'API de wgpu** (version 31, sortie récente) : `Option` dans les listes de
  bind groups et de tampons de sommets, `queue.present(frame)`, `get_mapped_range` faillible,
  `texture_binding_view_dimension`, `multiview_mask`… et glam 0.34 qui range `look_to` et
  `perspective` dans `glam::camera`. Une douzaine d'erreurs, vite corrigées, mais wgpu casse
  son API à chaque version majeure (environ tous les 3 mois) : à prévoir à chaque mise à jour.
- **La limite de taille des textures** (§1.2) : l'empilement vertical des atlas HD n'est pas
  portable ; le tableau de couches l'est, et le shader recalcule page et dérivées.
- **WGSL n'est pas GLSL** : mots réservés (`from`), pas d'opérateur ternaire, `discard` et
  dérivées à placer en contrôle uniforme. D'où le test naga. Une vingtaine de shaders GLSL
  sont à traduire pour le jeu complet (`open-pod-render`), dont les gros `TRACK_FS` (relief,
  lampes, ombres) et le ciel dynamique.
- Le reste a été simple : les données sont déjà « plates » (`TriMesh`, `RgbaImage`) et
  séparées de raylib, ce qui est le vrai gain du découpage actuel des crates.

L'essai a pris une session de travail, pas une à deux semaines : le chiffrage ci-dessous en
tient compte, mais l'essai n'a couvert que la partie facile (géométrie fixe, un shader).

## 4. Estimation révisée de la migration complète (**estimé**)

Ce qui touche raylib aujourd'hui : `open-pod-render` (~5 800 lignes, ~20 shaders GLSL),
15 fichiers de `apps/game` (~8 100 lignes, surtout fenêtre, affichage 2D, entrées), la sortie
son (`AudioOutput`, flux raylib) ; le presse-papiers et les modes d'affichage passent aussi
par raylib. Les ~60 000 autres lignes (physique, formats, menus, HUD, réseau, Nitro) ne
bougent pas.

| Lot | Contenu | Estimation |
| --- | --- | --- |
| Piste complète | brouillard, phares, lampes placées, relief HD, faces miroir, objets animés, panneau, reflet du soleil | 1,5–2 sem. |
| Voitures | pièces, chrome, fantômes, ombres portées, dégâts, traces et fumée, particules | 1,5–2 sem. |
| Ciels et effets | plan + panorama d'origine en temps réel, ciel dynamique, bloom, rétroviseur, écran partagé | 1–1,5 sem. |
| Ombres RT | portage du `shadowRay` (fait ici) dans le shader de piste, tampons de stockage | 2–3 j |
| 2D : menus, HUD | un « batcher » de quads texturés (les pages de glyphes et images existent déjà) | 1–1,5 sem. |
| Fenêtre, entrées, son | winit (clavier/souris, plein écran, modes), gilrs inchangé, `cpal` à la place du flux raylib (le mixeur `open-pod-audio` est déjà à nous), presse-papiers (`arboard`) | 1 sem. |
| Vidéos | FFmpeg reste en natif ; seul l'envoi des images change | 1–2 j |
| Parité et recette | comparaisons de captures, Linux et macOS (Metal), réglages | 1–2 sem. |
| **Total natif** (Windows, Linux, macOS) | | **8–11 semaines** |

**Version navigateur**, en plus, après la version native (**estimé** 4–6 semaines) :

- **Données** : pas de système de fichiers ; le joueur choisirait son dossier DATA (API File
  System Access, Chrome/Edge) ou le déposerait, copie en IndexedDB. Les fichiers du jeu ne
  peuvent pas être servis par nous. 1–2 sem.
- **Boucle asynchrone** : pas de blocage dans le navigateur ; chargements, menus et course à
  découper en étapes ; fils (son, génération HD) → AudioWorklet, Web Workers. 1–2 sem.
- **Vidéos** : FFmpeg (C) ne compile pas en wasm sans gros travail ; vidéos réencodées et
  jouées par `<video>`, ou absentes. 0,5–1 sem.
- **Hors d'atteinte raisonnable** : le multijoueur en ligne (iroh/tokio : pas de sockets UDP
  dans un navigateur, il faudrait WebRTC/WebTransport), la génération HD (Real-ESRGAN, Python),
  les ombres RT sous WebGL2. Solo et écran partagé seulement.
- Taille et chargement : textures HD de plusieurs centaines de Mo à charger depuis le disque
  du joueur ; WebGPU (Chrome, Edge, Safari 26, Firefox 141+ sous Windows) sinon WebGL2.

## 5. Recommandation

**GO conditionnel, par étapes, sans arrêter raylib.** L'essai montre que la piste est sans
risque technique : rendu fidèle, perfs largement suffisantes sur les trois API natives,
WGSL suffisant pour le lancer de rayons (portable là où raylib demandait GL 4.3, que macOS n'a
pas), compilation wasm et premier affichage dans le navigateur acquis. Le gros du coût est
du portage régulier de shaders et de
dessin 2D, pas de l'inconnu.

Proposition, chaque étape décidée sur pièces :

1. **Étape 1 (2–3 sem.)** : une crate `open-pod-wgpu-render` qui reproduit l'API de
   `open-pod-render` pour la piste et les voitures, le `track-viewer` et le `car-viewer` en
   wgpu à parité de captures. Critère d'arrêt : un écart visuel qu'on ne sait pas reproduire.
2. **Étape 2 (5–8 sem.)** : le jeu complet en 3e exe `open-pod-wgpu`, raylib restant la
   référence jusqu'à la parité ; ensuite seulement, décider de retirer raylib (ce qui
   supprimerait aussi les deux exécutables OpenGL 3.3/4.3 et le choix `[render] opengl`).
3. **Étape 3 (4–6 sem., optionnelle)** : le navigateur, en solo, données fournies par le
   joueur, sans vidéos ni en ligne dans un premier temps.

À ne pas faire : viser le navigateur d'abord (il hérite de tout le travail natif plus ses
propres contraintes), ou migrer en une seule fois sans garder raylib comme référence.
