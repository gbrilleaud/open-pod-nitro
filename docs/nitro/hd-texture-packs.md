# Packs de textures HD (jalon Beltane, `ROADMAP-NITRO.md` §1)

Statut :

- **Testé** : format de pack, lecture des PNG, composition des atlas HD (couleur, normales,
  rugosité), outil `nitro-pack` (export des pages, repérage du tunnel, pack de test) sur les
  données réelles de Beltane.
- **À faire, bloqué** (B1 de `NITRO-PROGRESS.md`) : chargement du pack par le jeu et les
  visionneuses, shader de normales, comparaison des trois versions dans le tunnel, captures.
- **Aucune ressource HD définitive** : seul un pack de *test* généré localement existe (voir
  plus bas). Les ressources libres citées par la roadmap (ambientCG, Poly Haven, Kenney) n'ont
  pas été téléchargées : un téléchargement demande l'accord de Guillaume, et leur adaptation aux
  pages de POD est un travail d'artiste (Blender, Material Maker).

## Comment le jeu adresse ses textures

Une face de POD désigne une **page** de texture de son **chapitre** et quatre coins en texels.
`open-pod-mesh` empile les pages d'un chapitre en une colonne (l'atlas, plus une bande blanche
de 4 lignes) ; les UV sont normalisées sur cet atlas. Un atlas `k` fois plus grand, rangé de la
même façon, garde donc **exactement les mêmes UV** : un pack remplace des pages entières, sans
toucher aux maillages.

Pour Beltane (fichiers 3dfx `BELTANE.BL4`), le chapitre de la route s'appelle `N_BELTAN` :
5 pages de 256 × 256 texels. `nitro-pack tunnel` trouve les secteurs de route aux balises
« Tunnel Entree / Tunnel Sortie » (secteurs 0, 6, 7, 69, 78) ; ils utilisent les 5 pages. La
page 3 porte notamment des murs et gaines de tunnel (`tu-muB`, `tu-muH`, `gaineH`, `MurH2`…).

## Format d'un pack

Un dossier contenant `pack.toml` et ses images :

```toml
name = "Beltane, tunnel"
scale = 4                      # 1, 2, 4 ou 8 : pages HD de 4 × 256 = 1024 texels

[[page]]
chapter = "N_BELTAN"           # nom du chapitre (casse indifférente), cf. nitro-pack chapters
page = 3                       # page du chapitre, depuis 0
color = "n_beltan/03.png"      # facultatif : couleur
normal = "n_beltan/03_n.png"   # facultatif : normales en espace tangent, convention OpenGL (vert vers le haut)
roughness = "n_beltan/03_r.png" # facultatif : rugosité dans le canal rouge (gardée pour le rendu à venir)
```

- Chaque image doit faire exactement `scale × taille de page` de côté, PNG 8 bits (RGB, RGBA,
  gris, palette).
- Une page non citée garde la texture du jeu, agrandie texel pour texel (aussi nette qu'avant) ;
  sa normale est plate et sa rugosité maximale (aspect mat d'origine).
- Une entrée de page hors du chapitre, une image absente ou de mauvaise taille est une erreur
  explicite (le jeu devra la journaliser et garder les textures d'origine).

Le placement par page plutôt que par région nommée (`murco4.TGA`…) est volontaire : les
régions ne couvrent pas toujours tout ce que les faces adressent, et une page entière laisse
l'artiste gérer les bords de tuiles (débordement de couleur pour le filtrage bilinéaire).

## L'outil `nitro-pack`

Sans raylib, il compile partout. Les sorties proviennent de **la copie du jeu du joueur** :
elles ne doivent être ni versionnées, ni publiées, ni redistribuées (un `LISEZMOI.txt` le
rappelle dans chaque dossier écrit). Écrire hors du dépôt.

```sh
cargo run -p nitro-pack -- chapters --track BELTANE           # chapitres, pages, régions nommées
cargo run -p nitro-pack -- tunnel --track BELTANE             # secteurs et pages du tunnel
cargo run -p nitro-pack -- export --track BELTANE --out DIR   # pages en PNG + pack.template.toml
cargo run -p nitro-pack -- reference --track BELTANE --pages 3 --scale 4 --out DIR
```

`--variant bl3` prend les fichiers Software, `--data` ou `OPEN_POD_DATA_DIR` le dossier DATA.

`reference` écrit un **pack de test** : la page agrandie en bilinéaire (« agrandissement HD de
référence » de la roadmap) et des normales devinées de la luminosité (la peinture devient du
relief : utile pour tester le shader, pas un matériau final).

### Les trois versions à comparer dans le tunnel

| Version | Source |
| --- | --- |
| 1. Texture d'origine | aucun pack |
| 2. Agrandissement HD de référence | `nitro-pack reference … --strength 0` (normales quasi plates) ou un upscale fait à la main |
| 3. Matériau HD réinterprété avec relief | images de l'artiste : couleur, normales et, pour le métal ou le mouillé, rugosité |

Chaîne de travail proposée : `export` → reprise de chaque page dans Blender / Material Maker en
gardant la hauteur comme source → export couleur + normales (+ rugosité) à la taille HD →
`pack.toml`.

## Rendu à venir (lot 3, conception)

Points d'intégration identifiés, à coder une fois la chaîne native disponible :

1. **Chargement** : un réglage `[textures] pack = "<dossier>"` dans `nitro.toml` (et une option
   `--texture-pack`) ; `TexturePack::load` puis `hd_atlas(chapitre, atlas)` pour la route
   (`TrackScene.atlases[0]`) et les chapitres de décor, à l'endroit où `GpuTrack::upload`
   téléverse les atlas (`open-pod-render/src/track.rs`). Les UV ne changent pas.
2. **Shader** : variante de `TRACK_VS`/`TRACK_FS` qui lit `vertexNormal` (déjà dans les tampons)
   et la carte de normales liée à `MATERIAL_MAP_NORMAL`. Pas de tangentes à ajouter aux
   maillages : le repère tangent se calcule par pixel à partir des dérivées écran de la
   position et des UV (méthode du « cotangent frame »), ce qui évite de toucher `TriMesh`,
   `GpuModel::upload` et le découpage des maillages. L'éclairage du jeu reste précalculé dans
   les couleurs de sommets ; le relief module cette lumière par le rapport
   `dot(N_relief, L) / dot(N_géométrique, L)`, borné, avec `L` la direction de lumière de la
   piste (ou la caméra dans le tunnel). Garder `centroid` sur `fragTexCoord` (test amont).
3. **Comparaison** : une touche de la visionneuse de pistes (et un code en course) fait défiler
   origine / pack A / pack B au même endroit, sous la même lumière ; captures via
   `--screenshot` du jeu (`--race --track BELTANE --drive-ticks N --screenshot …`).
4. **Vérifications** : raccords et bords d'atlas (bilinéaire entre pages voisines — prévoir une
   marge dans les images HD), scintillement à vitesse réelle (activer les mipmaps pour les
   atlas HD, aujourd'hui réservés au ciel), coût mémoire (5 pages × 1024² × 3 cartes ≈ 60 Mo
   RGBA pour la route de Beltane).

La voiture HD (lot 4) reprend la même chaîne sur l'atlas d'une voiture (`VehicleScene.atlas`,
un chapitre par voiture), avec la salissure sur une couche séparée de la peinture.
