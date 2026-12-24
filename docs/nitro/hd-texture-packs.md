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

> Depuis le 14/12/2026, le jeu peut fabriquer lui-même ces packs à partir de la copie du joueur
> (`[textures.generate]`, même recette qu'`assemble`) : voir `hd-generation.md`.
> Repeindre un modèle en 3D (Blender, projection IA) puis revenir à un pack :
> `nitro-pack export-mesh` / `split-atlas`, voir `ai-retexture.md`.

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
scale = 8                      # facultatif : échelle de la page si ce n'est pas celle du pack
hash = "d4116cd5bff5499d"      # facultatif : empreinte de la page du jeu dont l'image est faite
```

- Chaque image doit faire exactement `scale × taille de page` de côté, PNG 8 bits (RGB, RGBA,
  gris, palette).
- Une page non citée garde la texture du jeu, agrandie texel pour texel (aussi nette qu'avant) ;
  sa normale est plate et sa rugosité maximale (aspect mat d'origine).
- Une entrée de page hors du chapitre, une image absente ou de mauvaise taille est une erreur
  explicite (le jeu devra la journaliser et garder les textures d'origine).
- Un chapitre est trouvé par son **nom** (casse indifférente), et les noms ne sont pas uniques :
  `lepano` existe dans 15 pistes et sous trois graphies (`lepano`, `LEPANO`, `Lepano`),
  `Barriere`, `bus` et `PARKCAR` dans plusieurs. Une entrée qui porte un `hash` ne remplace
  qu'une page du jeu de mêmes texels (`texture_pack::page_hash` : FNV-1a 64 bits des texels RGBA
  de la page, 16 chiffres hexadécimaux) ; une autre image du même nom, dans une autre piste ou une
  autre édition du jeu, garde ses textures au lieu d'en recevoir de fausses. Une entrée sans
  `hash` remplace la page nommée quel que soit son contenu (packs antérieurs, inchangés).
  `nitro-pack assemble` écrit le `hash` de chaque page et nomme ses fichiers
  `<chapitre>/<page>_<hash>.png` (`_n`, `_r`) : deux images homonymes ne s'écrasent pas.

Le même fichier peut aussi porter des images de l'interface (menus, cockpit du HUD) :
tables `[[picture]]` et `[[glyph_page]]`, décrites dans `interface-hd.md`.

Le placement par page plutôt que par région nommée (`murco4.TGA`…) est volontaire : les
régions ne couvrent pas toujours tout ce que les faces adressent, et une page entière laisse
l'artiste gérer les bords de tuiles (débordement de couleur pour le filtrage bilinéaire).

Pack d'interface seulement : un fichier facultatif `cockpit.toml` (`ready = true`), à côté de
`pack.toml`, dit que ses mots et pastilles de cockpit sont déjà nets et que le jeu ne doit pas les
redessiner. Voir `interface-hd.md`, « Mots et pastilles du cockpit ».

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

## Rendu en jeu (lot 3)

Statut : **implémenté, testé, vu en jeu sur captures** (14/12/2026). Pistes seulement ; la
visionneuse de pistes ne charge pas encore de pack.

### Activer un pack

Dans `nitro.toml` (dossier de sauvegarde) :

```toml
[textures]
pack = "packs/beltane-hd"   # dossier du pack (avec pack.toml), absolu ou relatif au dossier de sauvegarde
relief = 1.0                # force du relief des cartes de normales, 0 (plat) à 4
parallax = 1.0              # profondeur apparente des creux quand la vue bouge, 0 à 4
cavity = 1.0                # assombrissement des creux, 0 à 4
shine = 1.0                 # reflets sur les texels brillants, 0 à 4
detail = 1.0                # grain fin de la piste vu de près, 0 (aucun) à 4
```

Le pack vaut pour toutes les courses (solo, championnat, écran partagé, réseau) : c'est un
changement d'affichage seulement. Un pack illisible est journalisé et la course garde les
textures du jeu.

### Fonctionnement

- `apps/game/src/nitro.rs` (`track_textures`) lit le réglage, charge le pack et compose un
  atlas HD par atlas de la piste (`open_pod_nitro::track_hd_atlases`, dans l'ordre de
  `TrackScene::atlases` : la route, puis un par descripteur de décor). Un atlas dont le pack ne
  remplace aucune page reste celui du jeu.
- `open-pod-render` (`GpuTrack::upload_hd`, `HdTrack`, `HdTextures`) téléverse les atlas HD avec
  mipmaps et filtrage anisotrope ×8 (le profil « Software », au texel le plus proche, le reste).
  Les atlas qui ont des normales sont dessinés avec une variante du shader de piste compilée avec
  `#define RELIEF` : rien ne change pour les autres, ni pour `TRACK_VS`/`TRACK_FS` sans ce define.
- Le relief : la normale de la face et le repère tangent viennent des dérivées écran de la
  position et des UV (« cotangent frame ») ; aucun maillage n'est modifié. L'éclairage du jeu
  reste celui des couleurs de sommets ; le relief le module par
  `1 + relief × (dot(N_relief, œil) − dot(N_face, œil))`, borné à [0,4 ; 1,6] : 1 exactement sur
  une normale plate. La lumière du relief vient d'au-dessus de l'œil (le haut de la vue), comme
  des plafonniers du tunnel : une fissure ou un joint a un côté éclairé et un côté ombré.
- La rugosité des packs est lue mais pas encore utilisée par le rendu.
- **Texture de micro-détail** (`detail`, ajoutée le 14/12/2026) : un grain fin (bitume, béton)
  posé sur les surfaces de la piste qui ont du relief, là où même les pages HD sont agrandies à
  l'écran. L'image (512 × 512, grise) est **calculée au chargement** à partir d'un bruit qui se
  répète sans raccord (`crates/open-pod-render/src/detail.rs`) : aucune image n'est livrée ni
  tirée des données du jeu. Le shader de relief la projette selon la position dans le monde
  (projection sur trois plans, pondérée par la normale de la face), en deux échelles (2,3 et
  0,61 unité par répétition, rapport non entier pour qu'elles ne s'alignent jamais). Elle module
  la lumière, `1 + 2 × 0,3 × detail × (grain − 0,5)`, pleinement jusqu'à 3 unités de la caméra,
  puis de moins en moins jusqu'à 25 unités, où elle disparaît. Ses mipmaps tendent vers le gris
  moyen : elle ne scintille pas au loin et ne change pas la couleur moyenne. Les voitures n'en
  ont pas (la peinture n'a pas de grain), ni les pistes sans pack HD avec relief. Captures :
  `nitro-captures\hd-detail-0.png`, `-1.png`, `-2.png` (Beltane, 2560 × 1442, même instant de
  course) : le grain se voit nettement sur la route devant la voiture à 1, il est fort à 2.
  Non mesuré : le coût en images par seconde (six lectures de texture de plus par pixel de
  piste ; aucune baisse perceptible sur RTX 5070, non chiffrée).

### Comparaison des trois versions (Beltane, départ et tunnel)

Mêmes images grâce à la simulation déterministe : même commande, seul `nitro.toml` change.

```sh
open-pod --race --track BELTANE --car AV1 --difficulty easy --damage off --opponents 0 \
  --intro skipped --music off --hud hidden --drive-ticks 720 \
  --save-dir <dossier d'essai> --screenshot <sortie.png> --screenshot-every 120
```

| Version | `nitro.toml` |
| --- | --- |
| 1. Origine | sans `[textures]` |
| 2. Agrandissement ×4 de référence | `pack` = sortie de `nitro-pack reference`, lignes `normal` retirées |
| 3. Avec relief | `pack` = sortie de `nitro-pack reference` (normales devinées de la luminosité) |

Constats sur les captures du 14/12/2026 (non versionnées : images du jeu) :

- la chaîne fonctionne : pack chargé (journal `Nitro: HD textures for atlas 0 ×4: pages
  [0, 1, 2, 3, 4], with relief`), relief visible sur la chaussée ;
- en mipmaps trilinéaires seuls, la route vue en rasant devenait plus floue que l'origine ;
  le filtrage anisotrope ×8 rend la netteté de l'origine ;
- un agrandissement lissé d'une page de 256 px n'apporte **aucun détail** : le gain HD viendra
  des matériaux retravaillés (Blender / Material Maker, ou un agrandisseur dédié — à décider par
  Guillaume, éventuel coût) ; les normales devinées de la luminosité ne servent qu'à tester.

### Pack HD par agrandisseur IA local (Real-ESRGAN)

Statut : **fait et vu en jeu sur captures** (14/12/2026), avec l'accord de Guillaume.

Outil : `realesrgan-ncnn-vulkan` (Real-ESRGAN, licence BSD-3, build officiel 2022-04-24 de
xinntao/Real-ESRGAN), local, sur la carte graphique via Vulkan, gratuit. Installé hors du
dépôt dans `pod-fork/tools/realesrgan` ; il n'est ni versionné ni distribué.

```sh
nitro-pack export --track BELTANE --out work/export          # les 5 pages du jeu en PNG
realesrgan-ncnn-vulkan -i work/export/n_beltan -o work/esrgan -n realesrgan-x4plus -s 4 -f png
nitro-pack assemble --track BELTANE --from work/esrgan --out work/packs/beltane-hd
```

`assemble` relit les pages agrandies (`NN.png`) et :

- rétablit la couleur clé du jeu (noir pur des texels transparents) que l'agrandissement brouille
  (`texture_pack::keep_color_key`) ;
- dessine les normales du relief à partir du détail agrandi (`texture_pack::normals_from_detail`) :
  luminosité lissée sur `--smooth` texels agrandis (un quart de l'agrandissement), moins sa
  moyenne sur `--flatten` texels du jeu (6) pour ne pas lire les dégradés de lumière peints
  comme des pentes, gradients de Sobel, pente `--strength` par texel du jeu (6, réglé sur
  captures) : même relief quel que soit l'agrandissement ;
- met la hauteur dans l'alpha de la carte de normales (255 la surface courante, 0 les creux les
  plus profonds) et devine une rugosité de la couleur (`texture_pack::roughness_from_color` :
  métal nu clair lisse, rouille et peinture rugueuses).

Constats : les murs du tunnel (panneaux, rivets, rouille, grilles) gagnent nettement en détail ;
la chaussée reste douce de près (la page d'origine est floue), mais fissures et veinage ont un
relief visible avec la lumière d'au-dessus. Coût : 5 pages agrandies en ~4 s sur RTX 5070.

Limites : les normales sont devinées de la luminosité (un creux sombre est lu comme un creux, ce
qui est juste pour les fissures et joints, faux pour une tache sombre) ; des normales peintes
ou cuites sous Blender feraient mieux.

### Reste à vérifier

Raccords et bords d'atlas (bilinéaire entre pages voisines : prévoir une marge dans les images
HD), scintillement à vitesse réelle avec de vrais matériaux, coût mémoire (5 pages × 1024² ×
2 cartes ≈ 40 Mo pour la route de Beltane), visionneuse de pistes, une touche de bascule en
course pour comparer sans relancer.

## Relief, deuxième version (14/12/2026)

Statut : **implémenté, testé, vu sur captures** (course et visionneuse) ; à juger en mouvement.

À la demande de Guillaume (« pas ou pas assez de relief »), une couche de relief complète dans le
shader des pistes et des voitures (`#define RELIEF`), qui lit une seule carte par atlas
(`HdTextures::relief`, composée par `HdAtlas::relief_map`) : x et y de la normale, hauteur,
brillance.

- **Parallaxe** (*parallax occlusion mapping*) : le rayon de vue descend dans la hauteur, 8 à 32
  pas selon l'incidence ; les creux se décalent quand la vue bouge. Le décalage des UV vient du
  même repère tiré des dérivées écran, en vraies unités : profondeur maximale 2 cm à
  `parallax = 1`.
- **Creux assombris** (*cavity*) : jusqu'à −45 % au plus profond à `cavity = 1`.
- **Reflets** (Blinn-Phong) : sur les texels brillants, lumière au-dessus de l'œil, éteints
  avec l'éclairage du texel (phares, brouillard).
- **Normales** : comme avant, `relief`.

Un pack sans hauteur (alpha 255) ni rugosité donne exactement le relief de la première version :
pas de parallaxe, pas de creux, pas de reflet.

Échelle par chapitre : une page peut porter son `scale` (`[[page]] scale = 8`), une piste ×4 et
ses voitures ×8 tiennent dans un même pack. `assemble` l'écrit quand il complète un pack d'une
autre échelle.

Voiture ×8 : deux passes de Real-ESRGAN ×4 (×16) réduites de moitié (Lanczos) donnent des
contours plus propres qu'un ×4 direct.

```sh
realesrgan-ncnn-vulkan -i work/car-export/av1 -o work/car-esrgan -n realesrgan-x4plus -s 4 -f png
realesrgan-ncnn-vulkan -i work/car-esrgan -o work/car-x16 -n realesrgan-x4plus -s 4 -f png
ffmpeg -i work/car-x16/00.png -vf scale=iw/2:ih/2:flags=lanczos work/car-x8/00.png   # idem 01
nitro-pack assemble --car AV1 --from work/car-x8 --out work/packs/beltane-hd2
```

Visionneuse de voitures : `car-viewer --variant bv4 --car AV1 --pack <pack> [--relief …
--parallax … --cavity … --shine …] [--yaw 150 --pitch 25 --zoom 1.6]`, pour juger de près et en
tournant autour (souris).

Limites : hauteur et brillance devinées de la couleur (une tache sombre est lue comme un creux) ;
pas d'ombre portée du relief sur lui-même ; la parallaxe ne se juge qu'en mouvement.

## Voiture HD (lot 4)

Statut : **implémenté, testé, vu en jeu sur captures** (14/12/2026), voiture AV1.

Même pack, même chaîne : le chapitre d'une voiture est son nom de textures (`AV1`…), qui
s'ajoute aux pages de la piste dans le même `pack.toml` (`assemble` complète un pack existant
de même échelle, en remplaçant les pages de ce chapitre).

```sh
nitro-pack export --car AV1 --out work/car-export
realesrgan-ncnn-vulkan -i work/car-export/av1 -o work/car-esrgan -n realesrgan-x4plus -s 4 -f png
nitro-pack assemble --car AV1 --from work/car-esrgan --out work/packs/beltane-hd
```

- `apps/game/src/nitro.rs` (`HdPack::car`) compose l'atlas HD de chaque voiture de la course
  sur l'atlas de sa scène, qui peut porter la page de chrome après les siennes (agrandie, sans
  relief).
- `open-pod-render` (`GpuScene::upload_hd`) téléverse l'atlas HD et dessine les faces avec le
  shader de relief (le même que la piste, `#define RELIEF`), réglé par le même `relief`. Les
  ombres et les fantômes restent sans relief ; l'éclairage par sommet du jeu est inchangé.
- Les deux pages d'AV1 portent aussi ses panneaux abîmés : les états de dégâts profitent du
  pack sans travail de plus.

Non vérifié : le chrome de `DURAL` avec un pack, les autres voitures (même commande avec
`--car`), la visionneuse de voitures et le menu (ils ne chargent pas de pack), la salissure sur
une couche séparée (prévue par la feuille de route, non faite : les pages agrandies gardent la
salissure peinte).

## Pack HD de tout le jeu (lot 5)

Statut : **pack complet généré, chargé sans erreur, vu sur captures** (14/12/2026, POD Gold GOG,
fichiers 3dfx). Branche `feature/nitro-hd-all`.

### Inventaire (`nitro-pack catalog`)

`catalog` parcourt toutes les pistes (la route puis chaque décor, numérotés comme les atlas de la
scène) et toutes les voitures, et écrit une ligne par chapitre (TSV : `track`/`car`, fichier,
numéro d'atlas, chapitre, pages, taille, empreintes des pages), puis les noms que portent des
images différentes.

| Contenu | Chapitres | Pages | Agrandissement |
| --- | --- | --- | --- |
| Routes des 33 pistes (dont `TEST`) | 33 | 225 de 256² | ×4 (1024²) |
| Décors (`lepano`, `Barriere`, `bus`, `PARKCAR`, `AZTCDEC`, `CRUNCH`) | 6 différents, 52 atlas | 6 de 128² | ×4 (512²) |
| Voitures (16) | 16 | 32 de 128² | ×8 (1024²) |
| **Total** | **55 différents** | **263** | |

Collisions de noms : 85 atlas ne portent que 55 noms (casse ignorée), mais dans cette copie
chaque nom désigne **une seule image** (les 22 `lepano`/`LEPANO`/`Lepano` ont les mêmes
texels). Aucune collision réelle donc ; l'empreinte par page (`hash`, voir « Format ») protège
quand même contre une autre édition (POD Platinum…) ou des homonymes futurs, sans casser les
packs existants. `export` et `assemble` acceptent `--atlas K` (numéro de `catalog`) pour
désigner un décor sans ambiguïté.

### Génération

Script hors dépôt `pod-fork/nitro-work/hd-all/make-pod-hd.sh` (bash, Git Bash sous Windows) :
`catalog` → une tâche par image différente (nom + empreintes) → `export` → Real-ESRGAN
(`realesrgan-x4plus`, `-s 4`) ; pour les voitures deuxième passe ×4 puis FFmpeg Lanczos ÷2 →
`assemble` dans un seul pack, pistes d'abord (échelle du pack ×4, voitures `scale = 8` par page).
Le cœur de la boucle :

```sh
nitro-pack catalog > catalog.tsv                     # puis une tâche par (nom, empreintes)
# piste T, atlas K, chapitre C (fichiers en minuscules, non alphanumériques en _) :
nitro-pack export --track T --atlas K --out export/T-K
realesrgan-ncnn-vulkan -i export/T-K/<c> -o x4/T-K -n realesrgan-x4plus -s 4 -f png
nitro-pack assemble --track T --atlas K --from x4/T-K --out packs/pod-hd
# voiture V :
nitro-pack export --car V --out export/V
realesrgan-ncnn-vulkan -i export/V/<c> -o x4/V -n realesrgan-x4plus -s 4 -f png
realesrgan-ncnn-vulkan -i x4/V -o x16/V -n realesrgan-x4plus -s 4 -f png
ffmpeg -i x16/V/NN.png -vf scale=iw/2:ih/2:flags=lanczos x8/V/NN.png   # chaque page
nitro-pack assemble --car V --from x8/V --out packs/pod-hd
```

Utilisation : `make-pod-hd.sh <nitro-pack.exe> <DATA> <dossier de travail> <dossier du pack>`
(refuse un dossier qui contient déjà un pack). Résultat sur RTX 5070 : **263 pages en 754 s**
(export 12 s, Real-ESRGAN + FFmpeg 510 s, `assemble` 208 s ; la première passe de Real-ESRGAN
prend ~3 min de plus le temps de préparer ses shaders Vulkan), **922 Mo** sur disque.

### Vérifications

Script hors dépôt `pod-fork/nitro-work/hd-all/captures.sh` : 8 pistes (ALDERON, CITY, MINE,
SEWER, SKYRACE, PARKING, MEGAPOL, ROAD70) en course, AV1, 720 pas, sans puis avec le pack, et 8
voitures dans `car-viewer` (ALIEN, ARAKN, SABER, TRUCK, DOPPLE, HLRAZOR, SHIVAN, BUFFO), côte à
côte dans `pod-fork/nitro-captures/pod-hd` (non versionnées : images du jeu).

- Journal : chaque atlas de chaque piste essayée (route et décors) et chaque voiture trouvent
  leurs pages (`HD textures for atlas k ×4: pages [...], with relief`, `car AV1 ×8`) ; aucun
  avertissement de pack ni de shader.
- Bien : murs, structures, panneaux et décors gagnent nettement en détail sur toutes les pistes
  vues ; les voitures ×8 sont nettes de près (rivets, grilles, logos, jantes).
- **Moins bien** :
  - chaussées dont la page d'origine est floue ou étirée (CITY, ALDERON, PARKING) : Real-ESRGAN
    y invente des traînées en « coups de pinceau » que le relief et les reflets rendent
    brillantes, comme une surface mouillée ou brossée ; le marquage au sol devient dentelé ;
  - peintures unies tachées (marquage jaune de SKYRACE, carrosserie jaune de TRUCK) : les taches
    deviennent des creux, l'aspect « papier froissé » ;
  - à juger par Guillaume en mouvement (scintillement possible des traînées).
  Pistes d'amélioration (non faites) : relief et reflets plus faibles ou nuls pour les pages de
  route (réglage par page dans le pack ou `--strength` par chapitre), un modèle Real-ESRGAN moins
  inventif pour les surfaces floues, ou garder la route d'origine agrandie et ne remplacer que
  les murs.
- Coût : chaque course compose ses atlas HD au chargement (route ×4 : 7 à 9 pages de 1024²,
  couleur + carte de relief ≈ 60 Mo de texture avec mipmaps ; ~30 Mo par voiture ×8 avec son
  chrome). Non mesuré : temps de chargement et mémoire avec 7 adversaires de voitures
  différentes.

Non vérifié : les 25 autres pistes en jeu (même journal attendu, catalogue complet), les
fichiers Software (`--variant bl3`, absents de cette copie), écran partagé et réseau avec ce
pack.

## Pack HD des ajouts de POD Platinum

Statut : **pack généré, chargé sans erreur, vu sur captures** (14/12/2026). Branche
`feature/nitro-platinum`, sur `feature/nitro-hd-all`. Les pistes et voitures elles-mêmes :
`platinum.md`.

Même chaîne que le pack de tout le jeu, appliquée seulement aux images que Platinum ajoute :
`catalog` sur le DATA combiné (GOG + ajouts) et sur le DATA GOG, puis une tâche par
(nom de chapitre, empreintes des pages) absente du GOG. Les chapitres identiques à ceux du jeu
(`AZTEC` de Platinum = `AZTEC` d'`AZTHEC`, `lepano`, `Barriere`…) restent au pack du jeu, qui les
trouve par leur empreinte.

| Contenu | Chapitres | Pages | Agrandissement |
| --- | --- | --- | --- |
| Routes de 44 pistes (sauf `AZTEC`, déjà dans le jeu) | 44 | 452 de 256² (444 entrées : 8 pages `RESKIN` identiques entre pistes) | ×4 |
| Décors propres à Platinum | 18 | 30 de 128² | ×4 |
| Voitures (`AKIR6` et `DALTON` partagent leur chapitre) | 42 | 78 de 128² | ×8 |
| **Total** | **104** | **552 entrées**, 1,9 Go | |

Scripts hors dépôt : `pod-fork/nitro-work/platinum-hd-work/make-platinum-hd.sh` (tâches dans
`jobs.tsv`) et `captures.sh`. Pack : `pod-fork/nitro-work/packs/platinum-hd`. Real-ESRGAN et
`assemble` ~9 min sur RTX 5070, plus ~25 min d'agrandissement des routes et voitures.

**Homonymes** : Platinum réutilise des noms du jeu pour d'autres images (`N_BELTAN` d'`ARCANE`
≠ celui de `BELTANE`, `CANYON` de `TWYLITE`, `COCOON` de `HIVE`) et entre ses propres pistes
(`RESKIN` dans 9 pistes, `TUMBLE1`, deux `ICEBERG` et deux `GHOST` dans une même piste). Grâce au
`hash` de chaque entrée, vérifié en course : avec le pack Platinum seul, `BELTANE` garde ses
textures d'origine ; avec le pack réuni, `BELTANE` et `ARCANE` reçoivent chacune leurs pages.

### Activer le pack

Le jeu charge **un** pack. Trois choix dans `nitro.toml` (dossier de sauvegarde) :

```toml
[textures]
pack = "<pod-fork>/nitro-work/packs/pod-platinum-hd"  # jeu + Platinum (chemin absolu)
# pack = ".../packs/platinum-hd"   # ajouts Platinum seuls
# pack = ".../packs/pod-hd"        # jeu d'origine seul
```

`pod-platinum-hd` ne contient qu'un `pack.toml` qui réunit les entrées des deux packs, avec des
chemins `../pod-hd/…` et `../platinum-hd/…` (aucune image copiée). Pour le refaire : concaténer
les `[[page]]` des deux `pack.toml` en préfixant `color`, `normal` et `roughness` du dossier
d'origine. Autre possibilité : `nitro-pack assemble … --out` sur une copie de `pod-hd`, qui y
ajoute les pages.

### Captures (`pod-fork/nitro-captures`, non versionnées)

`platinum-arcane-race.png`, `platinum-zion-race.png` (sans pack à gauche, avec à droite, AV1,
720 pas en pilote automatique) ; `platinum-car-delorean.png`, `platinum-car-panther.png`
(`car-viewer --pack`, sans puis avec).

- Journal : `HD textures for atlas 0 ×4: pages [0, 1, 2, 3, 4]` (ARCANE), atlas 0 et 1 (ZION),
  `HD textures for DELOREAN ×8`, `PANTHER ×8` ; aucun avertissement.
- Bien : murs, néons et panneaux d'ARCANE, chaussée granuleuse de ZION, voitures nettes (lignes
  de carrosserie, jantes, plaque de la DELOREAN).
- Mêmes réserves que pour le jeu : relief deviné de la luminosité, traînées possibles sur les
  chaussées floues, à juger en mouvement. Les 104 chapitres n'ont pas tous été regardés.

## Ciels

Un pack peut aussi remplacer le ciel d'une piste par une image équirectangulaire : entrées
`[[sky]]` de `pack.toml`, commandes `nitro-pack skies` et `nitro-pack sky`. Voir
[skies.md](skies.md).
