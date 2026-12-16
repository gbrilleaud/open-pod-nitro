# Ciels des pistes (skybox) — étude et ciel de pack

Lot `feature/nitro-skyboxes` (14/12/2026), sur `feature/nitro-essai`.

## 1. Comment le jeu dessine le ciel aujourd'hui

Tout est dans le fichier de piste (`.BL4` / `.BL3`), section principale, trois éléments
(`crates/open-pod-formats/src/track/world.rs`, rendu `crates/open-pod-mesh/src/sky.rs` et
`crates/open-pod-render/src/sky.rs`) :

| Élément | Données | Projection |
| --- | --- | --- |
| **Plan du ciel** (`Sky`) | une page de texture (128 × 128 en BL4, 256 en BL3), hauteur du plan, `zoom`, vent, ombrage par distance (`gouraudStart`, `gouraudIntensity`) | un plan horizontal au-dessus de l'œil, calculé pixel par pixel. Deux modes : **monde** (texture fixée au sol, répétée tous les 4096 unités au zoom 13, qui dérive avec le vent) ou **centré** (bit `0x10` : texture centrée au-dessus de l'œil, et soleil + reflet d'objectif). Le jeu d'origine coupe le plan sous 10,5° d'élévation ; le style « étendu » (3dfx/optimisé) le prolonge jusqu'à l'horizon en fondu vers sa couleur moyenne. |
| **Panorama** (`Background`) | une page 256 × 256 qui range une bande de 1024 × 64 texels (4 bandes de 256 en BL4), et deux élévations (tangentes) | un cylindre autour de l'œil : la bande fait le tour complet de l'horizon, entre ses deux élévations ; l'index 0 est transparent (le ciel passe derrière). |
| **Fond** | — | noir partout ailleurs (`bgColor` jamais lu). |

Le ciel ne connaît pas les tunnels : il est dessiné en premier, sans profondeur, et la géométrie
le recouvre. Dans un tunnel ou une piste couverte, on ne le voit que par les ouvertures.

Inventaire (`nitro-pack skies`, résultats complets hors dépôt dans
`pod-fork/nitro-work/skyboxes/skies-{gold,platinum}.tsv`) :

- POD Gold, 33 pistes : 24 ciels « monde », 5 « centrés + soleil » (BABELWEB, CANYON,
  DOWNTOWN, TEST, VEITLAND), 3 sans ciel (COCOON, MINE, PIPELINE : pistes fermées) ; 10 pistes
  ont un panorama.
- POD Platinum, 79 pistes : mêmes mécanismes ; ARCANE reprend les paramètres et les noms du
  ciel et du panorama de BELTANE (`Nbeltsky`, `Beltfnt3`), mais pas les images : nuages rouges
  sur fond noir, piste en gris (homonymes, comme pour les textures) ; HEAVEN, HIVE sans ciel.
- BELTANE : ciel « monde » à 809 unités, vent 45, assombri très légèrement avec la distance,
  panorama de montagnes et de bâtiments de 7,9° à 24,5° d'élévation. Le départ est sous une
  halle ; le ciel se voit surtout dans la seconde moitié du tour.

Captures « avant » (hors dépôt) : `pod-fork/nitro-work/skyboxes/cap/study-orig.png`
(BELTANE, ARCANE, VEITLAND, CANYON, MINE), `long/sheet.png` (tour de BELTANE en pilote auto).

## 2. Proposition retenue

Une entrée `[[sky]]` dans `pack.toml`, par piste, qui remplace le plan du ciel par une image
**équirectangulaire** (format des HDRI : largeur = 2 × hauteur, horizon à mi-hauteur) :

```toml
[[sky]]
track = "BELTANE"             # nom de fichier de la piste, casse indifférente
picture = "skies/beltane.png" # PNG 8 bits, de 256 à 8192 de large, largeur = 2 × hauteur
yaw = 0.0                     # degrés de rotation, sens horaire vu de dessus
panorama = true               # garder la bande de décor du jeu devant l'image
brightness = 1.0              # facteur sur les couleurs
```

- Le pack choisi dans `nitro.toml` (`[textures] pack`) porte les ciels. Pour les garder à part,
  un pack de ciels seuls (`[[sky]]` sans `[[page]]`) se choisit dans `[skies] pack` : il marche
  avec n'importe quel pack de textures, et pour une piste son ciel passe avant celui du pack de
  textures. Une piste sans `[[sky]]` garde son ciel d'origine ; sans pack, le jeu est inchangé.
- **Équirectangulaire plutôt que cubemap** : un seul fichier, le format de toutes les
  bibliothèques HDRI (Poly Haven, ambientCG) ; le shader échantillonne sans couture (niveau de
  mipmap calculé sur la longitude continue). Une cubemap se convertit en équirectangulaire
  avec n'importe quel outil ; l'inverse n'apporterait rien ici.
- **Pas de HDR** : le jeu affiche en 8 bits ; une HDRI (`.hdr`, `.exr`) se convertit d'abord en
  PNG (tonemapping), par exemple (essayé avec ffmpeg 9.1) :

  ```sh
  ffmpeg -i ciel_4k.hdr -frames:v 1 -vf "exposure=exposure=1,zscale=tin=linear:t=linear:npl=100:pin=bt709:p=bt709:min=gbr:m=gbr,format=gbrpf32le,tonemap=hable:desat=0,zscale=t=iec61966-2-1:m=bt709:p=bt709:r=full,format=rgb24" ciel.png
  ```

  ou en prenant l'aperçu « tonemapped » proposé par le site.
- **Une vraie photo de ciel veut `panorama = false`** : la bande de montagnes du jeu n'est pas
  posée sur un sol ; devant une photo, on voit le ciel sous elle et elle semble flotter.
- **L'original agrandi comme ciel par défaut** : `nitro-pack sky` calcule l'image
  équirectangulaire du ciel du jeu (plan + panorama, mêmes formules que le rendu, style
  étendu), à partir des pages d'origine ou de pages agrandies par Real-ESRGAN. On garde ainsi
  l'aspect du jeu, en plus fin. Ces images viennent de la copie du joueur : usage local,
  jamais versionnées ni redistribuées.
- Le soleil et son reflet d'objectif restent ceux du jeu (direction de la lumière de la
  piste). `nitro-pack skies` donne la position `u,v` du soleil dans l'image : tourner l'image
  (`yaw`) pour aligner son propre soleil.

Correspondance image ↔ direction (`open_pod_nitro::sky_pack::equirect_uv`) : la colonne du
milieu regarde l'axe +x de la piste, les colonnes tournent dans le sens horaire vu de dessus
(comme on tourne à droite), la ligne du haut est le zénith.

### Fabriquer le ciel d'origine agrandi

```sh
nitro-pack sky --track BELTANE --out sky-beltane            # sky.png, sky-3x3.png, panorama.png, equirect.png, sky.toml
realesrgan-ncnn-vulkan -i sky-beltane/sky-3x3.png  -o x4/sky-3x3.png  -n realesrgan-x4plus -s 4
realesrgan-ncnn-vulkan -i sky-beltane/panorama.png -o x4/panorama.png -n realesrgan-x4plus -s 4
nitro-pack sky --track BELTANE --from x4 --with-panorama --out sky-beltane-hd
# copier sky-beltane-hd/equirect.png dans le pack (skies/beltane.png) et coller sky.toml dans pack.toml
```

- `sky-3x3.png` : la page du ciel répétée 3 × 3. La page se répète dans le ciel ; agrandie seule,
  ses bords ne se raccordent plus (couture visible). `--from` reprend le tiers central.
- `--with-panorama` met la bande de décor dans l'image (agrandie elle aussi) ; l'entrée écrite
  a alors `panorama = false`. Sans, la bande du jeu reste dessinée devant (`panorama = true`).

## 3. Sources d'images et licences

Vérifié sur la page de licence de chaque source le 14/12/2026, sauf mention « non vérifié ».
« Livrable » = on peut mettre le fichier dans une release publique de Nitro (GPL-3.0, avec les
crédits demandés).

| Source | Licence | Livrable dans une release ? | Conditions |
| --- | --- | --- | --- |
| Poly Haven (HDRI) | CC0 | **oui** | aucune ; crédit apprécié. Logos et rendus du site exclus. <https://polyhaven.com/license> |
| ambientCG (HDRI, ciels) | CC0 1.0 | **oui** (« raw files in … a video game ») | aucune ; crédit suggéré. <https://docs.ambientcg.com/license/> |
| Solar System Scope (Voie lactée, étoiles, planètes) | CC BY 4.0 | **oui** | crédit obligatoire. <https://www.solarsystemscope.com/textures/> |
| ESO (panoramas de la Voie lactée…) | CC BY 4.0 sauf mention contraire sur l'image | **oui**, image par image | crédit exact et visible (ex. écran de crédits), pas de logo ni d'approbation. <https://www.eso.org/public/copyright/> |
| NASA (images) | pas de copyright aux États-Unis en général | **oui**, sauf image de tiers | citer la NASA, pas d'insigne ni d'approbation. <https://www.nasa.gov/nasa-brand-center/images-and-media/> |
| NASA SVS Deep Star Maps | aucune licence sur la page ; crédit « NASA/Goddard Space Flight Center Scientific Visualization Studio » (+ ESA/Gaia/DPAC) | **à confirmer** (page « Reproduction Guidelines » non lue) | <https://svs.gsfc.nasa.gov/4851> |
| ESA, carte du ciel Gaia | CC BY-SA 3.0 IGO ou licence ESA ; usage commercial interdit sans accord écrit | **non** (sans accord ESA) | <https://www.esa.int/terms-and-conditions/terms-and-conditions-for-images-and-videos> |
| OpenGameArt (skyboxes) | licence choisie par l'auteur, asset par asset (CC0, CC-BY, CC-BY-SA, GPL, OGA-BY) | selon l'asset ; CC0/CC-BY/GPL compatibles | **non vérifié** (page FAQ en 403) : lire la licence de chaque asset |
| Humus (cubemaps d'Emil Persson) | CC BY 3.0 selon le site (de mémoire) | probablement oui avec crédit | **non vérifié** (page protégée par un contrôle anti-robot) |
| sIBL Archive (HDR Labs) | CC BY-NC-SA 3.0 (de mémoire) | **non** si NC confirmé | **non vérifié** (page introuvable) |
| HDRMaps (HDRI gratuites) | licence propre, redistribution des fichiers bruts interdite (de mémoire) | **non** | **non vérifié** (page introuvable) |
| Ciel d'origine agrandi (Real-ESRGAN) | données de POD (Ubisoft) | **non, jamais** | usage local uniquement, comme les packs de textures |

Recommandation : pour un ciel livré avec Nitro, Poly Haven ou ambientCG (CC0, aucune
condition) ; pour l'espace (SPECIAL, pistes de nuit), Solar System Scope ou ESO avec crédit.
Rien n'a été téléchargé : chaque téléchargement attend l'accord de Guillaume.

## 4. Mise en œuvre (version minimale)

- `crates/open-pod-nitro/src/sky_pack.rs` : `SkyEntry` (`[[sky]]`), `TexturePack::sky`,
  `layered_sky`, `equirect_uv` / `equirect_direction`, `bake_original` (ciel du jeu en image
  équirectangulaire). Champ `skies` du `Manifest`, erreur `PackError::SkySize`.
- `crates/open-pod-render/src/pack_sky.rs` : shader et boîte autour de l'œil ;
  `GpuSky::use_picture`, crochet étroit dans `sky.rs` (champ `picture`, dessiné avant le
  panorama ; le plan est retiré).
- `apps/game` : `HdPack::use_sky`, appelé par `Graphics::upload` (qui reçoit maintenant le
  `RaceSetup` pour connaître la piste).
- `apps/nitro-pack/src/sky.rs` : commandes `skies` et `sky`.

Impact amont : `open-pod-render/src/sky.rs` gagne un champ et quatre lignes de dessin ; la
simulation n'est pas touchée (pur rendu, aucun effet sur déterminisme, replays ou réseau).

## 5. Validation

Captures hors dépôt, `pod-fork/nitro-work/skyboxes/after/compare.png` : BELTANE en pilote
auto, ticks 3600, 3900, 4200 ; colonnes : jeu d'origine, ciel synthétique de test (dégradé,
soleil, grille tous les 30° : lignes droites, aucune couture, panorama du jeu devant), ciel
d'origine agrandi ×4 (même allure, nuages plus fins : `zoom-3900.png`).

Vraie HDRI, `after/hdri-compare3.png` (ticks 3600 et 3900) : « Kloofendal 48d Partly Cloudy
(Pure Sky) » de Poly Haven (CC0), fichier 4k `.hdr` converti par la commande ffmpeg du § 3 ;
colonnes : jeu d'origine, HDRI avec `panorama = true` (la bande du jeu flotte au-dessus des
nuages), HDRI avec `panorama = false` (propre). L'image n'est pas dans le dépôt.

## 6. Limites et non vérifié

- Un ciel « monde » devient fixe à l'infini : plus de dérive avec le vent ni de déplacement
  des nuages quand la voiture avance ; le motif ne correspond donc pas exactement à celui du
  jeu à un endroit donné.
- Les paliers d'assombrissement du jeu (31 niveaux) se voient en bandes dans l'image calculée,
  comme en jeu.
- L'aperçu de piste des menus garde le ciel d'origine.
- Essayé aussi sur ARCANE (Platinum, `after/arcane-compare.png`, ciel de test avec `yaw = 90`).
- Non essayé : écran partagé, style « Software », les autres pistes Platinum, Linux et macOS.
- Le soleil du jeu reste où le jeu le met, pas sur celui de la photo (à orienter avec `yaw`).
- Le panorama BL3 (rangé de côté) n'est pas pris agrandi par `nitro-pack sky --from`.
