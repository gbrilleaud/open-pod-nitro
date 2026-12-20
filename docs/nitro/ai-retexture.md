# Retexturage 3D par projection multi-vues (essai, 14/12/2026)

Objectif : repeindre une voiture ou un morceau de piste de POD avec une IA qui *voit* le modèle
en 3D (Blender + un module de projection relié à ComfyUI), plutôt que d'agrandir les pages
d'origine une à une. Les textures obtenues reviennent dans le jeu sous forme d'un pack HD
ordinaire (`pack.toml`, entrées `[[page]]`, `[textures] pack` dans `nitro.toml`).

Tout ce qui sort de ces commandes vient des données de la copie du joueur (géométrie, pages,
images dérivées) : usage local uniquement, jamais dans Git, une release ou un service en ligne.

Le guide pas à pas (installations, scène Blender, invites, bake) n'est pas versionné : il vit à
côté des données de travail, `pod-fork/nitro-work/ai-retexture-guide.md`.

## Commandes `nitro-pack`

```sh
# 1. La voiture (carrosserie intacte et roues) ou un tronçon de piste en OBJ :
nitro-pack export-mesh --car AV1 --out work/av1-mesh
nitro-pack export-mesh --track BELTANE --sectors 0-12 --out work/beltane-start
nitro-pack export-mesh --track BELTANE --atlas 3 --out work/beltane-deco3   # une décoration

# 2. Peindre dans Blender, puis « baker » sur la carte UV de l'OBJ, dans <stem>_pages_x4.png.

# 3. Recouper l'image cuite en pages, puis faire le pack comme d'habitude :
nitro-pack split-atlas --layout work/av1-mesh --image work/av1-baked.png --out work/av1-pages
nitro-pack assemble --car AV1 --from work/av1-pages --out work/packs/av1-ia
```

`export-mesh` écrit dans `--out` :

| Fichier | Contenu |
| --- | --- |
| `<stem>.obj`, `<stem>.mtl` | La géométrie (repère du rendu : Y en haut ; l'import OBJ de Blender la remet en Z), sommets soudés, matériaux `pod_pages` (faces texturées) et `pod_plain` (faces de couleur unie). |
| `<stem>_pages.png` | Les pages du chapitre en grille (la plus carrée possible), à la taille du jeu. C'est l'image sur laquelle pointent les coordonnées UV de l'OBJ. |
| `<stem>_pages_x4.png` | La même, agrandie (`--bake-scale`, 4 par défaut) : l'image dans laquelle baker. Les texels que le bake ne touche pas gardent les pages d'origine. |
| `<stem>_uv.png` | Le fil des triangles texturés sur cette image : quels texels le modèle peint et où des faces se les partagent. |
| `mesh.toml` | La grille, le chapitre et, par page, `covered` (texels peints), `shared` (peints par plusieurs faces) et `shared_baked` (encore partagés une fois les objets `_shared` écartés). |

`split-atlas` découpe une image cuite de n'importe quelle taille (rééchantillonnage bilinéaire
ou moyenne de boîte) en `NN.png` de `taille de page × --scale` (2, 4 ou 8 ; par défaut le
`--bake-scale` de l'export), seulement les pages que le modèle peint, sauf `--all-pages`.
`assemble --from` les lit tels quels : couleur clé du jeu rétablie, normales et rugosité tirées
du détail, empreinte `hash` par page.

## Comment les coordonnées sont construites

- Les maillages viennent des scènes du rendu (`open_pod_mesh::VehicleScene`, `TrackScene`) :
  exactement les triangles que le jeu dessine, avec leurs coordonnées dans l'atlas empilé. Les
  faces adressent les texels d'une page de 256 × 256 au centre (`+ 0,5`), quelle que soit la
  taille stockée (128 pour les voitures BV4) : `TextureAtlas::uv`.
- Chaque page reçoit une case d'une grille ; la coordonnée est déplacée dans sa case (V vers le
  haut, convention OBJ). Pages inutilisées : cases noires, non recoupées.
- Voiture : les six pièces de carrosserie intactes et les quatre roues à leur place. Les
  carrosseries abîmées et les modèles simplifiés utilisent les mêmes pages : peindre la
  carrosserie intacte les peint tous.
- Piste : les secteurs de route (atlas 0) ou une décoration (`--atlas K`, numérotation de
  `catalog`), sans les faces miroir 3dfx ; `--sectors` limite à un tronçon (les décorations
  mobiles, hors secteur, ne viennent qu'avec toute la piste).

## La limite de fond : POD partage ses texels

POD ne « déplie » pas ses modèles : il plaque des tuiles entières, et beaucoup de faces
affichent la même tuile. Mesuré sur les données GOG :

| Export | Pages peintes | Texels partagés | Après écart des `_shared` |
| --- | --- | --- | --- |
| AV1 (187 faces) | 1 / 2 | 12 800 / 12 800 | 6 656 |
| BAKAR (186 faces) | 1 / 2 | 12 288 / 16 384 | 9 216 |
| Beltane, secteurs 0-12 (470 faces) | 5 / 5 | presque tous | page 0 : 1 ; pages 1-4 : 80 à 100 % |
| Beltane, toute la route | 5 / 5 | 100 % | — |

Conséquences :

- Une projection 3D ne peut pas donner à chaque endroit du modèle une peinture propre : le jeu
  n'a qu'une image par tuile. La moitié gauche d'une voiture reprend les texels de la moitié
  droite, les quatre roues une seule image, et une tuile de route sert sur toute la piste.
- `export-mesh` range donc, parmi les triangles qui peignent *exactement* les mêmes texels, le
  plus grand dans sa pièce et les autres dans un objet `<pièce>_shared`. Dans Blender on projette
  sur tout (l'IA voit la voiture entière), mais on ne bake que les objets sans `_shared` : chaque
  tuile est cuite depuis un seul endroit. Les recouvrements partiels restants
  (`shared_baked`) se résolvent au bake par la dernière face écrite.
- Il faut donc des invites symétriques et des matières « de tuile » (métal peint, rouille,
  panneaux) plutôt que des motifs qui dépendent de la position (un numéro sur une portière
  apparaîtrait aussi, inversé, de l'autre côté).
- Donner à chaque face sa propre zone de texture demanderait de changer les coordonnées des
  faces dans le moteur (nouveau format de maillage) : hors périmètre, non engagé.
- Pour la route, la projection 3D n'apporte presque rien face à la voie 2D (ComfyUI tuile par
  tuile, `pod-fork/nitro-work/comfyui-guide.md`). Elle reste intéressante pour les voitures et
  certaines décorations.

## Points d'intégration et maintenance

- Code : `apps/nitro-pack/src/mesh_export.rs` (nouveau module), sous-commandes dans
  `apps/nitro-pack/src/main.rs`. Aucune modification des crates amont : lecture seule de
  `open_pod_mesh::{VehicleScene, TrackScene, TextureAtlas}`.
- Dépendances : `glam` et `serde`, déjà dans le workspace.

## Vérifications

- Tests unitaires (`cargo test -p nitro-pack`) : grille, passage des coordonnées de l'atlas
  empilé à la grille, image de grille et découpe exacte, découpe d'un bake de taille quelconque,
  soudure des sommets, comptage des texels partagés (règle haut-gauche), objets `_shared`,
  image de fil, lecture de `--sectors` et de `mesh.toml`.
- Essai réel (données GOG) : export d'AV1, de BAKAR, de Beltane entière et des secteurs 0-12 ;
  les images de fil tombent exactement sur les tuiles ; aller-retour `split-atlas` →
  `assemble` sur l'image de bake non modifiée : pack valide (1 page AV1, 5 pages `N_BELTAN`).
- **Non vérifié** : import réel dans Blender, projection et bake (Blender, le module de
  projection et un ControlNet de profondeur ne sont pas installés sur ce poste) ; le pack issu
  d'une vraie peinture IA n'a donc pas été vu en jeu. Linux et macOS non essayés.

# Voitures retexturées par Qwen-Image, tuile par tuile (17/12/2026)

Méthode retenue après l'essai sur AV1 (16/12/2026) et appliquée à toutes les voitures de POD Gold
et POD Platinum : chaque image logique d'une page (une « tuile ») passe en img2img dans
Qwen-Image (ComfyUI), puis la page recomposée devient une page ×8 d'un pack ordinaire. Les
scripts du lot, les images et les journaux vivent hors dépôt (`pod-fork/nitro-work/cars-qwen/`) :
ils dérivent des données du joueur.

## Outils `nitro-pack` ajoutés

```sh
# Les triangles texturés de la voiture, tous états de dégâts et roues compris :
nitro-pack export-mesh --car AV1 --faces work/av1-faces.tsv --out work/av1-mesh
# Pack avec une rugosité « par matière » (acier nu brillant, rouille et peinture mates) :
nitro-pack assemble --car AV1 --from work/av1-qwen-x8 --roughness material --out work/pack
```

- `export-mesh --faces FICHIER` (avec `--car`) : une ligne par triangle texturé, colonnes
  `part page x0 y0 x1 y1 x2 y2` (coins en texels de la page, y vers le bas). `part` vaut
  `body_<pièce>_<Intact|Damaged|Wrecked>` ou `wheel_<roue>`. Contrairement à l'OBJ, il couvre
  les carrosseries abîmées, donc la page des dégâts.
- `assemble --roughness color|material` : `color` (défaut, comportement d'avant) rend brillants
  les texels clairs et peu saturés ; `material`
  (`open_pod_nitro::texture_pack::roughness_from_material`) devine la matière : métal nu (peu
  saturé) brillant, d'autant plus qu'il est clair ; rouille (orange à brun, saturée) mate ;
  peinture (autres couleurs saturées) presque mate ; quasi-noir mat. Fait pour les pages riches
  en détails d'un retexturage IA, où `color` rend presque tout mat.

## Chaîne (scripts hors dépôt)

1. `tiles.py` : les rectangles UV de chaque page, fusionnés quand ils se recouvrent (les deux
   triangles d'un quad, les secteurs d'une roue) ; genre `wheel` / `body` ; pour chaque tuile
   peinte seulement par des pièces abîmées, sa jumelle intacte (même taille, au moins la moitié
   des texels identiques), où qu'elle soit dans le chapitre.
2. `batch.py prep` : pages Real-ESRGAN ×8 du pack `pod-hd` (déjà faites, identiques à celle de
   l'essai AV1), agrandies en page de travail ×16 (2048) ; découpes : une tuile, ou plusieurs
   petites tuiles du même genre regroupées jusqu'à 64 texels, avec 3 texels de contexte et au
   moins 32 texels (512 px).
3. `batch.py run` : Qwen-Image 2512 GGUF Q8, sans LoRA, 30 pas, cfg 4, euler/simple, graine
   tirée du nom de la découpe ; débruitage 0.55 par défaut, 0.35 pour les tuiles de logos, de
   chiffres et de textes et pour les voitures dessinées (`cars.json`). Une dérive grossière
   (écart de couleur > 0.07 ou corrélation < 0.3 à l'échelle de 3 texels) relance à 0.35, puis
   avec une autre graine. Tuiles abîmées jumelées : l'entrée est la tuile intacte déjà refaite là
   où les deux pages du jeu sont identiques, la tuile abîmée ailleurs ; le résultat ne garde le
   nouveau que là où elles diffèrent : la voiture abîmée reste la même voiture.
4. `batch.py build` : page 2048 réduite en ×8 (Lanczos), puis `assemble --roughness material`.

## Reflets de l'environnement (étude, non fait)

Aujourd'hui le reflet est un éclat spéculaire de la lumière au-dessus de l'œil
(`reliefAt`, `crates/open-pod-render/src/track.rs`), dosé par la brillance de la carte (alpha de
la carte de relief) et `shine`. Refléter le ciel sur la carrosserie demanderait :

- une texture de ciel liée au shader des voitures (le shader de relief est partagé avec la
  piste ; raylib n'a plus de place libre évidente hors des cartes de matériau inutilisées) et un
  uniforme pour ne l'activer que sur les voitures ;
- l'image équirectangulaire du ciel de pack (`GpuSky::picture`) ou, avec le ciel dynamique, un
  rendu du ciel dans une cubemap basse résolution à chaque changement d'heure ;
- dans `reliefAt`, `reflect(-eye, bumped)` passé en coordonnées monde, échantillonné et mêlé
  selon `gloss × Fresnel` ;
- de vérifier la parité avec le rendu Glide/logiciel et le rétroviseur.

Ce n'est pas un petit changement (shader commun, liaison de texture dans `gpu.rs` et
`sky.rs`) : proposé pour un lot dédié, non engagé.
