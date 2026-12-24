# Étude : lancer de rayons (ray tracing) et éclairage d'aspect « ray tracing »

Statut : **étude, avec un petit prototype dans raylib** (14/12/2026, branche
`feature/nitro-raytracing-study`, créée depuis `feature/nitro-essai`). Phase 1 faite (§5.1) ; phase 7, ombres
par lancer de rayons en GL 4.3 facultatif, faite le 16/12/2026 sur `feature/nitro-rt-gl43` (§5.2).

Rappel de cadre (`CLAUDE.md`) : aucun changement de moteur ni d'API graphique sans la validation
de Guillaume. Tout ce qui sort de raylib/OpenGL (Vulkan RT, DXR, wgpu, Bevy, moteur maison) n'est
ici qu'une **proposition chiffrée**. Aucun téléchargement, aucune dépense.

Légende : **mesuré** = exécuté sur cette machine ; **estimé** = jugement d'ingénierie, non vérifié.

---

## 1. État des lieux

### 1.1 Comment le rendu dessine pistes et voitures

Le rendu est raylib 6 (crate `raylib = "6"`, `raylib-sys` construit par défaut en
**OpenGL 3.3 core**), dans `crates/open-pod-render`.

- **Piste** (`track.rs`, `GpuTrack`) : la `TrackScene` (`open-pod-mesh`) est découpée en modèles
  de moins de 65 535 sommets, un atlas de textures par chapitre, un seul shader de piste
  (`TRACK_VS` / `TRACK_FS`) et sa variante `RELIEF` pour les atlas qui ont une carte de relief
  d'un pack HD. Les faces miroir (3dfx) ont leur propre shader (`MIRROR_VS/FS`).
- **Voitures** (`gpu.rs`, `GpuScene`) : un modèle par pièce, même shader que la piste (ou le
  shader relief si le pack HD a des normales ; `GHOST_FS` pour les fantômes), ombres portées
  comme polygones assombrissants (`SHADOW_FS`), pas de carte d'ombre.
- Ciel (`sky.rs`), halo du soleil (`flare.rs`), traces de pneus et fumée (`GpuSkidMarks`,
  `GpuSmoke`), particules du nitro (`particles.rs`) : passes à part, en mélange.

Ce rendu est **direct (forward), une passe**, sans tampon G, sans rendu dans une texture
intermédiaire pour la vue de course (le rétroviseur est un second rendu de la scène). Il n'y a
donc aujourd'hui ni tampon de profondeur lisible par un shader, ni tampon de normales : tout
effet « écran » (SSAO, SSR, bloom) demande d'abord une cible de rendu intermédiaire.

### 1.2 D'où vient la lumière

1. **Lumière des sommets, cuite dans les fichiers de piste.** Chaque sommet de route porte un
   indice de lumière (tables 16 bits du jeu, `open_pod_mesh::build_lit_mesh`) ; le shader le
   reçoit en couleur de sommet `s` (1 = la couleur peinte, jusqu'à 2 = blanchie). C'est
   l'essentiel de l'ambiance des circuits : tunnels sombres, zones éclairées sous les lampes.
2. **Lumière peinte dans les textures** : ombres, taches de lumière, néons dessinés.
3. **Sources lumineuses du fichier de piste (`.lum`)** — *constat de cette étude, contraire à
   l'hypothèse de départ « aucune source réelle »* : `track.lighting`
   (`open_pod_formats::track::TrackLighting`) contient une direction de lumière (le « soleil »),
   un ambiant des objets, un niveau « tunnel » des voitures, une liste globale et **une liste de
   lumières par secteur** : sphère, cylindre ou cône, position, axe, rayon, intensité,
   décroissance (`open_pod_mesh::light_source`). Le jeu s'en sert pour éclairer **les décors et
   les voitures** (`CarLighting`, par sommet, à chaque tick), jamais la route, déjà cuite.
   Mesuré avec le nouvel outil `nitro-pack lights` (§3.3) sur Beltane (BL4) :

   ```text
   ambient 5000, tunnel level 1000, direction [0.707, 0.0, -0.707]
     18 lumières, toutes des cônes vers le bas (axe [0, -1, 0]), demi-angle 62,8°,
     rayon 11,4 (2 à 15,2), intensité 1,07 à 1,55 × la lumière normale, hauteur y ≈ 29 à 34,
     secteurs 0 à 6 (dont 0 et 6 dans le tunnel) et 65, 66.
   ```

   Ce sont des plafonniers : la piste a donc déjà une **liste de lampes authored**, utilisable
   comme point de départ du placement.
4. **Phares** (`headlights_glsl`, `MAX_HEADLIGHTS = 8`) : cônes dynamiques, évalués **par pixel**
   dans le shader de piste (le jeu d'origine le faisait par sommet). C'est déjà un petit
   éclairage dynamique « forward » : le prototype de cette étude s'y greffe.
5. **Shader de relief Nitro** (`RELIEF`) : normales du pack HD, parallaxe, cavité, brillance
   spéculaire, grain de détail (`detail.rs`). Sa lumière est **fictive** : elle vient « d'au-dessus
   de l'œil » (`light = normalize(eye + (0, 1.5, 0))`, en espace vue) et ne fait que moduler la
   lumière cuite (`shade` autour de 1). Elle donne du relief, pas de direction réelle.
6. Brouillard de course (assombrit vers le noir), éclair de réparation (`glow`).

Conséquence pour tout « ray tracing » : la géométrie de POD est basse (quelques milliers de
triangles par secteur), l'éclairage d'origine est cuit et non physique, et il n'y a **pas de
matériaux** (ni albédo séparé de la lumière, ni rugosité, sauf dans les packs HD). Un rendu
physique « honnête » demanderait de décuire la lumière des textures : hors de portée. Le gain
réaliste est **d'ajouter** de la lumière directionnelle crédible (lampes qui éclairent vraiment
le relief, reflets, ombres de contact) par-dessus l'éclairage d'origine.

### 1.3 Carte graphique de cette machine (mesuré, lecture seule)

| Source | Résultat |
| --- | --- |
| `nvidia-smi` | `NVIDIA GeForce RTX 5070, 621.47, 12227 MiB`, compute capability `12.0` (Blackwell) |
| `dxdiag /t` | `Card name: NVIDIA GeForce RTX 5070`, `Dedicated Memory: 11943 MB`, `Driver Version: 32.0.16.2147`, `DDI Version: 12`, `Feature Levels: 12_2,12_1,…`, `Driver Model: WDDM 3.2` |
| `vulkaninfo` (1.4.357) | `VK_KHR_acceleration_structure`, `VK_KHR_ray_query`, `VK_KHR_ray_tracing_pipeline`, `maxRayRecursionDepth = 31` |
| Système | Windows 11 Pro 26300, Ryzen 9 5900X, 64 Go, écran 2560 × 1440 |

Le niveau de fonctionnalités 12_2 implique DirectX Raytracing 1.1 (DXR 1.1 fait partie de
DX12 Ultimate) ; je ne l'ai pas interrogé directement (pas d'outil D3D12 installé).
**Conclusion : la machine de Guillaume sait faire du ray tracing matériel**, en Vulkan comme en
DX12. Ce n'est pas le cas de tous les joueurs : toute option RT doit rester facultative, avec un
rendu de repli identique à l'actuel (GPU sans RT, macOS, Linux avec pilotes libres anciens).

---

## 2. Options, de la moins chère à la plus profonde

Les coûts de performance sont des **estimations** pour 2560 × 1440 sur la RTX 5070, sauf mention.
La scène de POD est minuscule pour une carte moderne : le jeu tourne aujourd'hui à des centaines
d'images par seconde ; le budget réel est donc large, et le facteur limitant est **le travail**,
pas le GPU.

### 2.a Dans raylib / OpenGL 3.3 (aucun changement de moteur)

| Option | Travail | Risque | Gain visuel attendu | Coût GPU (estimé) |
| --- | --- | --- | --- | --- |
| **A1. Lumières placées dynamiques** (point, spot) dans le shader de piste, éclairant le relief HD | **Prototype fait** (§4). Version complète : 3 à 5 j (fichier par pack, voitures éclairées, réglages, tests) | Faible : même mécanisme que les phares ; désactivable | Moyen à fort **avec un pack HD** (les normales prennent enfin une vraie direction ; reflets sous les lampes) ; faible sans relief | < 0,3 ms pour 16 lampes en forward (boucle par pixel) |
| **A2. Forward+ / clustered** (centaines de lampes, liste par tuile) | 5 à 8 j : nécessite des tampons de lumières ; en GL 3.3 sans SSBO, passer par une texture de données (UBO/TBO) | Moyen | Seulement utile au-delà de ~32 lampes visibles ; POD n'en a pas besoin (Beltane : 18 lampes sur toute la piste) | ~0,5 ms |
| **A3. Cartes d'ombres** (soleil en cascade ; projecteurs) | Soleil : 4 à 6 j (passe de profondeur, matrices, filtrage PCF, réglage du biais sur la géométrie de POD). Lampes ponctuelles (cubemaps) : +4 j | Moyen : acné, fuites aux joints de secteurs, cohérence avec les ombres cuites ; les ombres de voitures du jeu (polygones) doivent être gardées pour le mode d'origine | **Fort pour les voitures** (ombre réelle sur la route et les murs) ; modéré pour la piste (ses ombres sont déjà peintes) | 1 à 2 ms (2 cascades 2048²) |
| **A4. SSAO** (occlusion ambiante écran) | 3 à 4 j : rendu dans une cible (couleur + profondeur), passe AO, flou, composition. raylib a `RenderTexture` mais pas de profondeur lisible par défaut : `rlgl` le permet | Faible à moyen : halos, bruit ; s'ajoute à l'AO déjà cuite des textures | Moyen : contact voiture/sol, coins des tunnels | 0,5 à 1 ms (demi-résolution) |
| **A5. SSR** (reflets écran) | 4 à 6 j, après A4 (même cible + normales) | Moyen : reflets qui disparaissent en bord d'écran, peu crédibles sur une route sèche | Faible à moyen ; joli sur sol mouillé ou métal, rares dans POD | 1 à 2 ms |
| **A6. Bloom** sur les lampes du tunnel et les néons | 2 à 3 j : cible HDR (RGBA16F), seuil, flou en cascade, composition ; masque d'émission à fournir (textures émissives des packs, ou texels très clairs) | Faible ; désactivable | **Fort pour l'impression « moderne »** dans le tunnel, pour peu de travail | 0,3 à 0,6 ms |
| **A7. Lightmap / GI précalculée hors ligne** à partir des lampes placées | 8 à 15 j : UV2 uniques (la piste réutilise ses pages en mosaïque), baker CPU (ou Blender/Cycles via export), format de stockage par pack, gestion des secteurs animés | Moyen à fort : coutures, mémoire, la lumière cuite d'origine à mélanger ; outillage | **Le plus « ray tracé » à l'œil** pour un circuit statique (ombres douces, rebonds de couleur) ; coût nul en jeu | ~0 (une lecture de texture) |
| Variante légère de A7 : **lumière des sommets recalculée** (AO + lampes par lancer de rayons CPU sur les sommets, au chargement ou dans `nitro-pack`) | 3 à 5 j ; ne touche que la couleur de sommet déjà gérée | Faible | Moyen : la route est faite de grands triangles, donc l'ombre est grossière ; bien sur les décors fins | 0 en jeu |

### 2.b Hybride : rayons en compute shader (GL 4.3) contre un BVH de la piste

- **Principe** : construire sur le CPU un BVH des triangles de la piste (statique, chargé une
  fois ; ~50 000 à 150 000 triangles pour un circuit, à vérifier piste par piste — **mesuré
  ensuite : 5 428 sur Beltane**, §5.2), l'envoyer dans
  un SSBO, et lancer **quelques rayons par pixel** dans un compute shader (ou directement dans
  le shader de fragments) pour : ombres des lampes placées (1 rayon par lampe proche), AO à
  courte portée (2 à 4 rayons), éventuellement reflets nets sur surfaces brillantes.
- **Faisabilité dans raylib** : `raylib-sys 6` a une fonctionnalité `opengl_43` (vérifié dans son
  `Cargo.toml`) qui donne `rlLoadComputeShaderProgram`, les SSBO (`rlLoadShaderBuffer`) et
  `rlComputeShaderDispatch`. Il faut donc **changer la cible GL de 3.3 à 4.3** : ce n'est pas un
  changement de moteur, mais c'est un changement de plate-forme minimale, **et macOS est bloqué
  en OpenGL 4.1** (pas de compute shaders) : l'option doit rester facultative, avec repli 3.3.
  À faire valider par Guillaume avant tout code.
- **Travail** : 10 à 20 j (BVH et sa sérialisation, traversée GLSL, débruitage temporel ou
  spatial, rendu dans des cibles intermédiaires, objets animés exclus ou BVH de second niveau,
  voitures en boîtes englobantes).
- **Risque** : moyen à fort ; bruit et débruitage sont le vrai chantier ; pilotes GL 4.3 inégaux
  (Intel ancien) ; maintenance d'un traceur maison.
- **Gain** : ombres exactes des plafonniers dans le tunnel, AO de contact ; visuellement proche
  du RT matériel pour une scène aussi simple.
- **Coût** (estimé) : traversée logicielle sur RTX 5070 ~0,5 à 2 Grayons/s ; 1 rayon d'ombre + 2
  d'AO par pixel en 1440p ≈ 11 Mrayons par image ⇒ 5 à 20 ms à pleine résolution, 1,5 à 5 ms en
  demi-résolution avec accumulation temporelle.

### 2.c Ray tracing matériel : Vulkan RT, DXR, wgpu, migration — **changement de moteur**

raylib n'a ni backend Vulkan ni DX12 : le RT matériel impose de **remplacer le rendu** (pas la
simulation) — c'est une migration de moteur graphique, soumise à l'accord de Guillaume.

| Voie | État (au 14/12/2026) | Travail | Risque |
| --- | --- | --- | --- |
| **Vulkan RT direct** (`ash`) | Mûr ; la RTX 5070 expose les trois extensions (§1.3) | Très élevé : 2 à 4 mois pour réécrire `open-pod-render` (fenêtre, swapchain, textures, shaders, HUD, menus) + le RT | Fort ; tout le rendu à revalider face au jeu d'origine |
| **DXR** (`windows`/D3D12) | Mûr, Windows seulement | Comme Vulkan, et perte de Linux/macOS | Fort ; contraire au §6 (plates-formes) |
| **wgpu** | Ray queries **expérimentales** (`Features::EXPERIMENTAL_RAY_QUERY`, BLAS/TLAS), pipelines RT pas encore livrés, API « sujette à changement » selon la doc wgpu ; backends Vulkan et DX12 | Élevé : 6 à 10 semaines pour porter le rendu sur wgpu, puis ombres/AO/reflets en ray query avec repli sans RT | Moyen à fort : API instable ; mais wgpu garde Linux/Windows/macOS pour le rendu de base |
| **Bevy** (Solari, GI temps réel en ray tracing, expérimental) | Bevy est un moteur complet ECS ; Solari exige un GPU RT | Très élevé : réécrire boucle, entrées, audio, menus, HUD dans l'ECS | Très fort : divergence maximale avec Open-Pod amont, contraire au §5 |
| **Moteur maison** | — | Le plus élevé | Le plus fort |

Gain visuel du RT matériel : ombres douces exactes, reflets, GI à un rebond — **mais sur une
géométrie de 1997 et des textures dont la lumière est déjà peinte**. L'essentiel de ce gain est
atteignable par A1 + A3 + A6 + A7 (et 2.b au besoin) sans quitter raylib.

---

## 3. Lumières placées à la main

### 3.1 Format proposé : `lights.toml` (implémenté pour le prototype)

Un fichier par piste **dans le pack HD** de `[textures]` : `lights/<PISTE>.toml` (par exemple
`lights/BELTANE.toml`), ou le fichier désigné par `[lighting] file` dans `nitro.toml` (phase 1,
§5.1). Module :
`crates/open-pod-nitro/src/lights.rs` (lecture, contrôle, écriture, tests).

```toml
track = "BELTANE"          # la piste visée ; ignoré sur une autre

[[light]]
kind = "spot"              # "point" (défaut) ou "spot"
position = [-1781.1, 30.3, -67.0]   # espace du rendu : Y en haut ; POD (x, y, z) -> (x, z, -y)
color = [1.0, 0.85, 0.6]   # 0 à 1, défaut blanc
intensity = 1.4            # 1 = ajoute une fois la lumière normale au centre ; défaut 1
radius = 11.4              # portée, en unités (~ mètres)
direction = [0.0, -1.0, 0.0]        # spot : axe
angle = 62.8               # spot : demi-angle en degrés
sector = 0                 # secteur de route : la lampe ne brille que si ce secteur est dessiné
note = "plafonnier, secteur 0"      # libre
```

Choix : clés inconnues refusées (comme `nitro.toml`), lumière sans rayon ou intensité positive
écartée avec un avertissement. `sector` (phase 1) éteint la lampe quand son secteur n'est pas
dessiné depuis celui de la vue, comme le jeu le fait pour ses lumières ; sans `sector`, la lampe
brille toujours. Pour la suite : `kind = "area"` (néon rectangulaire, pour le bloom et la
lightmap), `emissive = true` (sert de masque de bloom), `shadows = true`.

### 3.2 Moyens de placement

1. **Reprise des lumières du jeu** (fait : `nitro-pack lights --track BELTANE --out lights.toml`,
   et depuis le 18/12/2026 automatique sur toutes les pistes qui en ont, §5.4). Gratuit, exact
   pour les plafonniers ; mais seules 7 pistes de POD Gold sur 29 en gardent, et hors de
   Beltane ce sont surtout de larges zones faites pour éclairer les voitures.
2. **Devinette depuis les textures** : repérer les texels très clairs ou les pages « néon /
   lampe » (noms de pages, par exemple Beltane page 3 du tunnel) et poser une lumière au
   barycentre de chaque face émissive, décalée selon sa normale. 2 à 3 j dans `nitro-pack`.
   Bruyant : à relire à la main.
3. **Mode éditeur dans la visionneuse de pistes** (`apps/track-viewer`, caméra libre déjà
   présente) : poser/déplacer une lampe sous le réticule, régler couleur/portée au clavier,
   aperçu immédiat (le shader du prototype suffit), enregistrer `lights.toml`. 4 à 6 j.
4. **Export Blender** : exporter la piste (OBJ/glTF) et réimporter les lumières d'une scène
   Blender par un petit script Python. Utile si une lightmap Cycles est décidée (A7). 3 à 4 j,
   plus l'apprentissage côté auteur.

### 3.3 Effort pour Beltane (estimé)

- Reprendre les 18 lampes du jeu, colorer et régler : **0,5 j** (fait en partie pour le
  prototype).
- Compléter le tunnel (néons et gaines de la page 3 qui n'ont pas de lampe dans le fichier) et
  quelques accents hors tunnel avec le mode éditeur : **1 j** une fois l'éditeur fait.
- Validation en course (captures avant/après aux mêmes ticks, simulation déterministe) : 0,5 j.

---

## 4. Prototype réalisé (dans raylib, OpenGL 3.3)

### 4.1 Ce qui a été codé

| Fichier | Contenu |
| --- | --- |
| `crates/open-pod-nitro/src/lights.rs` | format `lights.toml` (§3.1), lecture contrôlée, écriture, conversion d'une lumière du jeu (`PlacedLight::from_pod`), 4 tests |
| `apps/nitro-pack/src/main.rs` | commande `lights` : liste les lumières de la piste (ambiant, niveau tunnel, direction, chaque lampe avec son secteur, marquée « tunnel » si besoin) et écrit un `lights.toml` |
| `crates/open-pod-render/src/track.rs` | bloc GLSL `placed_lamps_glsl` (16 lampes point/spot max, décroissance `(1 − d²/r²)²`, cône adouci, `N·L` + reflet spéculaire selon la brillance du pack) ajouté à `TRACK_FS` ; `PlacedLamp`, `GpuTrack::set_placed_lamps`, `nearest_placed_lamps` |
| `apps/game/src/nitro.rs`, `race_loop.rs`, `race_render.rs` | lecture du fichier de la piste courante (prototype : variable `OPEN_POD_NITRO_LIGHTS`, remplacée en phase 1 par le pack et `[lighting]`, §5.1) ; à chaque vue, les 16 lampes les plus proches de l'œil (portée 150 unités) |

Fonctionnement : la contribution des lampes s'ajoute à la lumière `s` du sommet, exactement là où
s'ajoutent déjà les phares, donc après la lumière cuite et avant le brouillard. Avec un pack HD,
la normale **bosselée** du relief (repassée de l'espace vue à l'espace monde) et sa brillance
sont utilisées : les fissures et joints sont éclairés **depuis la lampe réelle**, plus seulement
« d'au-dessus de l'œil ». Sans relief, la normale de la face (dérivées écran). Profil 3dfx :
même ajout dans l'α puis le gris, comme les phares.

Limites assumées du prototype : **pas d'ombres** (une lampe derrière un mur l'éclaire aussi :
d'où le placement à la main) ; voitures, décors miroir et objets animés non éclairés par les
lampes placées (les voitures gardent la lumière `.lum` du jeu, qui vient des mêmes lampes) ;
16 lampes par vue ; lecture par variable d'environnement seulement, aucun réglage dans
`nitro.toml`. Sans la variable : `placedCount = 0`, rendu identique.

### 4.2 Essai réel (mesuré)

Commande (simulation déterministe, mêmes images à chaque tick ; seule la variable change), pack
`beltane-hd` (Real-ESRGAN + relief) dans un dossier de sauvegarde d'essai isolé :

```sh
open-pod --race --track BELTANE --car AV1 --difficulty easy --damage off --opponents 0 \
  --intro skipped --music off --hud hidden --drive-ticks 900 --screenshot-every 60 \
  --save-dir <essai> --screenshot <sortie.png>
# puis la même avec OPEN_POD_NITRO_LIGHTS=<lights.toml> (prototype ; phase 1 : [lighting], §5.1)
```

Trois versions : **origine** (sans lampes) ; **lampes du jeu** (les 18 cônes de
`nitro-pack lights`, teinte chaude `[1.0, 0.8, 0.55]`) ; **réglée** (mêmes lampes, portée ×2,
intensité ×1,5). Journal : `Nitro: 18 placed lights on BELTANE`, aucune erreur de shader.

Mesure d'écart abandonnée : j'ai comparé les images par PSNR (ffmpeg), mais deux courses
**identiques** (mêmes lampes) donnent 36 dB au tick 780 : les captures ne sont pas identiques au
pixel près d'une course à l'autre (la vue est interpolée entre deux ticks selon le temps réel).
Les écarts avant/après de 36 à 49 dB aux ticks 540 à 840 ne prouvent donc rien. La comparaison
est visuelle seulement ; une comparaison chiffrée demanderait des captures à pas fixe
(interpolation figée), à ajouter au mode `--screenshot-every`.

Constat visuel : **non valable, retiré (16/12/2026)**. Ces courses n'approchaient d'aucune lampe :
sans `--autopilot`, la voiture roule tout droit et bute contre un mur vers x ≈ 1 008, alors que
les 18 lampes sont à x ≈ −1 740 à −2 010 (constat de la phase 7, §5.2). Aucune lampe n'était à
moins de 150 unités de la caméra, donc aucune n'était envoyée au shader : les « flaques de
lumière chaude » et le relief « éclairé vers la lampe » que j'avais cru voir n'étaient que les
écarts d'interpolation entre deux courses. Le premier essai réel des lampes en course est celui
de la phase 7 (`--autopilot --drive-ticks 5100`, lampes à portée aux ticks ≈ 4 260 à 5 040).

Non mesuré : le coût en images par seconde (build de débogage, pas de mesure de temps GPU ;
estimation < 0,3 ms pour 16 lampes). Non testé : profil logiciel (MMX), écran partagé,
rétroviseur (il reprend les lampes de la dernière vue), autres pistes, Linux et macOS.

---

## 5. Recommandation et feuille de route par phases

**Recommandation : rester dans raylib/OpenGL et viser un éclairage « d'aspect ray tracing »**
par couches indépendantes et désactivables, en commençant par ce qui sert le jalon Beltane (le
tunnel HD). Ne pas migrer vers Vulkan/wgpu/Bevy maintenant : coût de plusieurs mois, divergence
avec Open-Pod amont, pour un gain marginal sur une géométrie de 1997. Réexaminer le RT matériel
seulement si wgpu stabilise ses ray queries **et** si Nitro décide un jour de porter tout son
rendu (décision de Guillaume).

| Phase | Contenu | Effort (estimé) | Dépend de |
| --- | --- | --- | --- |
| **0** (fait) | Étude ; `nitro-pack lights` ; prototype de lampes placées par pixel | — | — |
| **1** (fait, §5.1) | Lampes placées propres : `lights.toml` dans le pack HD de la piste, réglage `[lighting]` dans `nitro.toml` (activé, intensité globale), voitures éclairées par les mêmes lampes, lampes par secteur visible, tests | 3 à 5 j | validation des captures du prototype |
| **2** (fait, §5.3) | Bloom du tunnel (fait en LDR avec un seuil, sans cible RGBA16F ni masque émissif : voir §5.3) | 2 à 3 j | phase 1 (lampes « émissives ») |
| **1 bis** (fait, §5.4) | Lampes du jeu sur toutes les pistes sans fichier (`[lighting] game_lights`), lampes recopiées d'une autre piste écartées, `file` en dossier, `nitro-pack lights --all` | 1 j | phase 1 |
| **3** | Ombre du soleil en cascade pour les voitures (et option pour la piste) ; les ombres polygonales d'origine restent en mode classique | 4 à 6 j | — |
| **4** | Mode éditeur de lampes dans la visionneuse ; lampes complètes sur Beltane | 4 à 6 j + 1 j | phase 1 |
| **5** | SSAO de contact | 3 à 4 j | cible intermédiaire de la phase 2 |
| **6** (option) | Lumière cuite hors ligne : recalcul des couleurs de sommets, puis lightmap si besoin (`nitro-pack bake`) | 3 à 15 j | phases 1 et 4 |
| **7** (option, **accord de Guillaume le 14/12/2026** ; ombres faites le 16/12/2026, §5.2) | GL 4.3 facultatif : ombres et AO par rayons en compute contre un BVH de piste | 10 à 20 j | décision de Guillaume (plate-forme minimale) |
| **7 bis** (fait, §5.5) | Choix d'OpenGL dans `nitro.toml` (`[render] opengl`) : `open-pod` (3.3) passe la main à `open-pod-gl43` (4.3), retour en 3.3 sans lui ; script des deux exe | 1 j | phase 7 |
| **8** (proposition seulement) | Portage du rendu sur wgpu avec ray queries | 2 à 3 mois | décision de Guillaume ; wgpu RT stabilisé |

Points d'intégration avec l'amont (pour les fusions) : le shader de piste (`TRACK_FS`, bloc
`placed_lamps_glsl` à part), `GpuTrack::set_placed_lamps`, `Graphics::relight_track` dans
`race_render.rs` (qui regroupe le `relight` amont et les lampes), un appel dans `race_loop.rs`
(et un `#[allow(clippy::too_many_lines)]` sur `run_race`, dépassée d'une ligne) ; le reste vit dans `open-pod-nitro` et
`nitro-pack`. Sans `lights.toml`, `placedCount = 0` : rendu identique à l'actuel.

Simulation : aucun impact. Tout est graphique ; physique, IA, replays et réseau ne lisent rien de
ces lampes (les lumières des voitures du jeu, `CarLighting`, sont inchangées).

### 5.1 Phase 1 réalisée (14/12/2026)

| Fichier | Contenu |
| --- | --- |
| `crates/open-pod-nitro/src/lights.rs` | `sector` par lampe ; `pack_file` : `lights/<PISTE>.toml` dans un pack ; 5 tests |
| `crates/open-pod-nitro/src/config.rs` | `[lighting]` : `enabled` (vrai), `intensity` (1, de 0 à 4), `cars` (vrai), `file` (facultatif) ; 1 test |
| `crates/open-pod-render/src/placed.rs` (nouveau) | `PlacedLamp` (avec `sector`), `light_at` (même formule que le shader, sans reflet, pour les voitures), `shines_in`, `nearest_placed_lamps`, envoi des uniformes ; 4 tests. Sorti de `track.rs` : l'amont n'y voit plus que le bloc GLSL et `set_placed_lamps` |
| `apps/game/src/nitro.rs` | `placed_lamps(data, hd, piste)` : `[lighting] file`, sinon le premier pack de la course qui a `lights/<PISTE>.toml` ; intensité globale appliquée ; la variable `OPEN_POD_NITRO_LIGHTS` du prototype est retirée |
| `apps/game/src/race_render.rs` | par vue, seules les lampes des secteurs dessinés depuis le secteur de la vue ; voitures : la lumière des lampes (en gris, un coin de voiture n'a qu'un indice de lumière) s'ajoute par sommet à celle du jeu et aux phares, lampes filtrées par le secteur de la voiture |
| `nitro-pack lights` | écrit le secteur de chaque lampe |
| `docs/nitro/nitro.toml.example`, `packaging/nitro/readme.txt` | section `[lighting]` |

Essai réel (14/12/2026, même commande qu'au §4.2, pack `beltane-hd` **copié** dans un dossier
d'essai avec `lights/BELTANE.toml` = les 18 lampes du jeu en teinte chaude, portée ×2,
intensité ×1,5) : trois courses, `[lighting] enabled = false` ; lampes du pack ; `[lighting]
file` = les lampes du jeu brutes avec `intensity = 2`. Journal : `18 placed lights on BELTANE
from …/pack/lights/BELTANE.toml` puis `… from …/game-lights.toml`, aucune erreur de shader. Aux
ticks 600 à 780 l'écart est **faible à l'œil** (zone déjà presque saturée par la lumière cuite,
cf. §4.2) ; l'éclairage des voitures n'est pas discernable sur ces captures : il est en place et
couvert par des tests unitaires de la formule, **non validé visuellement**.

Non testé : écran partagé, rétroviseur, profil logiciel, autres pistes, Linux/macOS, coût en
images par seconde. Simulation inchangée (rien de physique ne lit ces lampes).

### 5.2 Phase 7 réalisée : ombres des lampes placées par lancer de rayons, GL 4.3 facultatif (16/12/2026)

Branche `feature/nitro-rt-gl43` (depuis `feature/nitro-raytracing-study`, 0acdb97).

**Choix de la cible GL 4.3 : une feature cargo, pas un choix à l'exécution.** Dans raylib la
version de GL est fixée à la compilation de la bibliothèque C (`OPENGL_VERSION` de CMake, que
`raylib-sys` règle par ses features `opengl_33` / `opengl_43`) : `rlGetVersion()` est une
constante et la fenêtre demande cette version à GLFW. Un seul binaire ne peut donc pas choisir
entre 3.3 et 4.3 sans une seconde copie de raylib. D'où une feature `nitro-gl43` (crate
`open-pod-render`, relayée par `open-pod`) qui active `raylib/opengl_43`. Le build par défaut
reste en GL 3.3. Une version « Nitro RT » serait un **second paquet**, à côté du paquet
ordinaire, pour les machines GL 4.3 (Windows et Linux ; **pas macOS**, bloqué en 4.1).

```sh
cargo build -p open-pod --features nitro-gl43   # jeu avec ombres ; sans la feature : GL 3.3
```

| Fichier | Contenu |
| --- | --- |
| `crates/open-pod-render/src/bvh.rs` (nouveau) | BVH CPU des triangles fixes : construction SAH par paquets (12 par axe, feuilles ≤ 4), parcours CPU identique à celui du shader (`occluded`, `nearest`), aplatissement std430 (nœud = 2 `vec4`, triangle = 3 `vec4` : sommet + deux arêtes), `track_triangles(scene)` ; 5 tests (rayon/triangle, parcours = force brute sur 3 000 triangles et 2 000 rayons, mur et plafond, tableaux plats, cas vides et dégénérés). Rust pur, compilé et testé dans les deux configurations |
| `crates/open-pod-render/src/rt.rs` (nouveau) | `TrackRt` : construit et envoie le BVH dans deux SSBO (`rlLoadShaderBuffer`, liaisons 0 et 1) **seulement si les ombres sont demandées** ; sources des shaders en GLSL 4.30 avec `#define NITRO_RT` ; repli sur le shader 3.30 si la variante 4.30 ne compile pas ; `shadows_supported()` ; 2 tests. Sans la feature, tout est inerte |
| `crates/open-pod-render/src/track.rs` | bloc `#ifdef NITRO_RT` dans `placed_lamps_glsl` (SSBO, `slabT`, `hitTriangle`, `shadowRay` à pile de 48) ; `placedLamps` reçoit la normale de face pour décaler le départ du rayon ; `GpuTrack::set_placed_shadows` ; `half` (réservé en GLSL 4.30) renommé `halfway` dans le shader de relief |
| `crates/open-pod-nitro/src/config.rs` | `[lighting] shadows` (vrai par défaut ; sans effet en GL 3.3) |
| `apps/game` | feature `nitro-gl43` ; `Graphics::set_placed_lamps` allume les ombres et le journalise |

**Rendu.** Dans le shader de fragments de la piste (pas de passe compute : un rayon par lampe et
par pixel suffit et il faut le résultat là où la lampe est sommée), pour chaque lampe qui
éclaire le pixel (dans sa portée, son cône, du bon côté de la normale), **un rayon d'ombre** du
point (décalé de 0,04 unité selon la normale de face, du côté de la lampe) vers la lampe, arrêté
0,3 unité avant elle (une lampe encastrée dans son plafond ne se cache pas derrière lui).
Premier triangle touché : la lampe n'éclaire pas. Ombres **dures et exactes**, déterministes :
**aucun bruit, donc aucun débruitage** (le « vrai chantier » redouté au §2.b ne se pose pas pour
des lampes ponctuelles). Pénombre douce : non faite (il faudrait plusieurs rayons vers une lampe
étendue, donc du bruit et un débruitage).

**Ce qui est dans le BVH** : les couches route et décor de la `TrackScene`. **Exclus** : objets
animés, décors mobiles, faces animées, panneau « mauvais sens », faces miroir 3dfx, faces à clé
de couleur et pointillées (grilles, feuillages : la lumière passe entre leurs texels ; elles
feraient des ombres pleines). Les voitures ne sont ni dans le BVH ni ombrées par lui (elles
gardent l'éclairage par sommet de la phase 1).

**Mesures (Windows 11, RTX 5070, build `dev` optimisé, 2560 × 1442, `--no-vsync`)** :

| | Mesuré |
| --- | --- |
| BVH de Beltane | **5 428 triangles** (et non 50 000 à 150 000), 5 535 nœuds, profondeur 17, 0,4 Mo, construit en 2 à 4 ms |
| Coût en course, zone des lampes (ticks 4 260 à 5 040, jusqu'à 13 lampes à portée) | 0,651 ms par image avec ombres contre 0,592 ms sans : **+0,06 ms** (1 536 contre 1 689 i/s) |
| Tour entier | 0,607 contre 0,600 ms (+0,007 ms) |

Le coût est environ 100 fois sous l'estimation du §2.b (5 à 20 ms) : un seul rayon par lampe et
seulement sur les pixels qu'elle éclaire, et une scène 10 à 30 fois plus petite que prévu. Le
temps GPU n'a pas été mesuré par requêtes de minuterie (non exposées par raylib) : c'est l'écart
de temps d'image, à quelques pour cent de bruit près d'une course à l'autre.

**Essai réel.** Le pack `beltane-hd` de la phase 1 (déjà copié, avec la version réglée de
`lights/BELTANE.toml` : teinte [1.0, 0.8, 0.55], portée ×2, intensité ×1,5) recopié dans un
dossier d'essai ; deux dossiers de sauvegarde isolés, `[lighting] shadows = true` puis `false`,
même binaire `nitro-gl43`. Journal : `BVH of 5428 track triangles…`, `placed light shadows on
(ray-traced)`, aucune erreur de shader (le premier essai a échoué sur `half`, mot réservé en
GLSL 4.30 : le repli 3.30 a fonctionné, sans ombres, comme prévu).

**Constat important sur les essais précédents.** La commande de référence des §4.2 et §5.1
(`--drive-ticks 900` sans `--autopilot`) tient l'accélérateur tout droit : la voiture part de
(350, 75, −40) et s'arrête contre un mur vers x ≈ 1 008. Les 18 lampes de Beltane sont à
x ≈ −1 740 à −2 010, plus loin dans le tour : **aucune lampe n'était à portée de la caméra
(150 unités) dans ces essais**, ce qui explique l'écart « faible à l'œil » noté au §5.1 bien
plus que la saturation de la lumière cuite. Commande qui atteint le tunnel des lampes :

```sh
open-pod --race --track BELTANE --car AV1 --difficulty easy --damage off --opponents 0 \
  --intro skipped --music off --hud hidden --autopilot --drive-ticks 5100 \
  --screenshot-every 60 --save-dir <essai> --screenshot <sortie.png>
# lampes à portée aux ticks ≈ 4 260 à 5 040 (tunnel sombre des secteurs 0 à 6, 65, 66)
```

Constat visuel (captures du 16/12/2026, non versionnées : images du jeu ;
`pod-fork/nitro-captures/rt-gl43-*.png`, gauche sans ombres, droite avec) :

- tick 4 500 : sans ombres, une lampe de l'autre côté du mur dessine une flaque jaune **sur le
  mur intérieur du tunnel** ; avec les ombres elle disparaît, et la flaque de la route prend une
  limite d'ombre franche ;
- ticks 4 680 et 4 740 : la lumière qui « traversait » les murs vers les salles voisines et le
  fond du tunnel disparaît ; les bords des flaques suivent les arêtes des murs ;
- pas d'acné ni de « peter-panning » visibles sur les images fixes ; non vérifié en mouvement à
  l'écran.

Le build par défaut (GL 3.3) a été relancé sur la commande à 900 ticks : journal « placed
light shadows need the OpenGL 4.3 build », images des ticks 120 et 300 (voiture arrêtée) à
61 et 68 dB de PSNR de celles de la phase 1 (même pack, même fichier) : identiques à l'œil, et
pas au bit près à cause de l'interpolation (§4.2).

**Non fait** : AO de contact par rayons (prévue « si le temps le permet » : elle demanderait
plusieurs rayons par pixel, donc bruit, accumulation temporelle et cibles intermédiaires ; à
traiter avec la SSAO de la phase 5 ou comme lot à part) ; ombres sur les voitures (le BVH CPU
permettrait un rayon par lampe et par voiture à chaque tick, sans GL 4.3) ; pénombre ;
rétroviseur et écran partagé non vérifiés (ils passent par le même shader) ; profil logiciel ;
autres pistes ; Linux (GL 4.3 attendu sur pilotes récents, non testé) ; macOS **exclu**
(GL 4.1) ; paquet de distribution « Nitro RT » (non fait : la CI et `release.yml` ne
construisent que le build par défaut).

**Simulation** : aucun impact (rendu seul ; physique, IA, replays et réseau inchangés). Les
deux builds sont compatibles en réseau sur ce point puisque rien de simulé ne change, mais
**la compatibilité réseau inter-builds n'a pas été testée**.

Points d'intégration avec l'amont : `TRACK_FS` (bloc `#ifdef NITRO_RT` dans
`placed_lamps_glsl`, argument `face` de `placedLamps`, `faceNormal` dans `main`, `halfway`),
`load_track_shader` (passe par `rt::load_track_program`), un champ `rt` et
`set_placed_shadows` dans `GpuTrack`, un `#[allow(clippy::too_many_lines)]` sur `upload_hd`
(une ligne de trop). Le reste vit dans `bvh.rs` et `rt.rs`.

### 5.3 Phase 2 réalisée : bloom du tunnel (18/12/2026, `feature/nitro-bloom`)

| Fichier | Contenu |
| --- | --- |
| `crates/open-pod-nitro/src/bloom.rs` (nouveau) | `[bloom]` : `enabled` (vrai), `intensity` (1, de 0 à 4), `threshold` (0,75, de 0,3 à 1), `everywhere` (faux) ; 3 tests |
| `crates/open-pod-nitro/src/config.rs` | la section `[bloom]` dans `NitroConfig` |
| `crates/open-pod-render/src/bloom.rs` (nouveau) | `GpuBloom` : copie de l'image de la fenêtre après les vues (`rlBlitFramebuffer`, ce qui résout le MSAA 4×), extraction des parties claires (seuil à genou doux sur le canal le plus clair), chaîne de flou « dual filter » sur 6 niveaux (de la demi-taille à 1/64), ajout sur chaque vue en mélange additif ; 2 tests |
| `apps/game/src/nitro.rs`, `race_loop.rs`, `race_render.rs` | `bloom_look` (lecture de `[bloom]`), `Graphics::set_bloom`, `draw_bloom` entre les vues (rétroviseur compris) et le HUD ; fondu de 0,6 s par vue selon `in_tunnel` de la voiture regardée |

Choix, au regard du plan initial (« cible RGBA16F, masque émissif ») :

- **Pas de rendu de la scène dans une texture.** La fenêtre a un MSAA 4× ; raylib ne sait pas
  créer de render texture multi-échantillonnée. La scène est donc dessinée comme avant, puis
  copiée : l'antialiasing est gardé et le chemin de rendu amont n'est pas touché.
- **LDR et seuil plutôt que HDR et masque émissif.** Le shader de piste borne déjà sa sortie
  à 1 et aucun pack ne fournit de carte d'émission : les sources du halo sont les pixels les
  plus clairs de l'image (néons, plafonniers, dalles lumineuses, flaques des lampes placées).
- **Seulement dans les tunnels, par défaut.** En plein jour, un halo sur tout ce qui est blanc
  délaverait l'image. Le poids d'une vue est le plus grand de deux termes : son fondu
  « tunnel » (0 à 1 en 0,6 s selon `Car::in_tunnel`, posé par les balises de tunnel du
  circuit) et l'obscurité de la vue (luminance moyenne sous 0,07 : plein halo ; au-dessus de
  0,13 : aucun). La moyenne vient du plus petit niveau de la chaîne, dont l'alpha porte la
  luminance de l'image, sans mipmaps (raylib journalise leur création à chaque appel).
  `everywhere = true` met le halo partout.

Essai réel (18/12/2026, Beltane, `--autopilot --drive-ticks 5100`, sauvegardes d'essai copiées
de `POD-Nitro-rt`, lampes placées actives) : journal `bloom at 1 from 0.75, in tunnels and dark
views`, pas d'erreur de shader. Captures avant/après (hors dépôt,
`pod-fork/nitro-captures/bloom-*.png`) : dans le tunnel (ticks 4 500 à 4 860), les dalles
lumineuses et les plafonniers débordent en halo sur les murs et la route, et les flaques des
lampes placées rayonnent doucement. Hors tunnel (tick 3 000, néons du passage couvert), l'image
est inchangée, comme voulu.

**Coût mesuré** (build release `nitro-gl43`, 2560 × 1442, `--no-vsync --frame-stats on`, même
course) : 1,63 ms par image avec bloom contre 1,30 ms sans sur le tour (613 contre 767 i/s),
1,76 contre 1,37 ms dans le tunnel : **+0,33 à +0,39 ms**. Les passes de flou tournent aussi
hors tunnel (le poids de l'obscurité se calcule sur le GPU) ; `enabled = false` les supprime.

Non testé : écran partagé (le code compose vue par vue), profil logiciel, autres pistes (les
pistes de nuit devraient prendre le halo par le terme d'obscurité), Linux, fenêtre
redimensionnée en course (les textures sont refaites à la nouvelle taille ; non essayé),
écran HiDPI. Simulation inchangée.

Points d'intégration avec l'amont : un appel `draw_bloom` avant `hud.draw` dans
`Graphics::draw` (et un `#[allow(clippy::too_many_lines)]`, une ligne de trop), deux champs
et `set_bloom` dans `Graphics`, une ligne dans `run_race` ; le reste vit dans les deux
`bloom.rs`.

### 5.4 Lampes du jeu sur toutes les pistes (18/12/2026, `feature/nitro-lights-all`)

| Fichier | Contenu |
| --- | --- |
| `crates/open-pod-nitro/src/lights.rs` | `LightsFile::from_track` : les lampes du fichier de piste du jeu, réglées (`PlacedLight::tuned`), moins celles écartées (`LeftOut`) ; `folder_file` ; 6 tests de plus |
| `crates/open-pod-nitro/src/config.rs` | `[lighting] game_lights` (vrai) ; `file` peut nommer un dossier de `<PISTE>.toml` |
| `apps/game/src/nitro.rs`, `race_loop.rs` | `placed_lamps` prend la piste chargée : premier fichier valable pour la piste parmi `file` puis les packs (un fichier d'une autre piste est passé, plus bloquant), sinon les lampes du jeu |
| `nitro-pack lights` | écrit les lampes telles que le jeu les place, signale celles écartées ; `--all --out DOSSIER` pour toutes les pistes |

**Inventaire** (`nitro-pack lights --all`, données GOG + Platinum) : 12 pistes de POD Gold sur
29 ont des lampes dans leur fichier ; 17 n'en ont aucune. Plusieurs fichiers de lampes ont
été **recopiés d'une piste à l'autre** : Road 70 et Skyrace ont exactement les 3 lampes de
Bank, Zed a 3 lampes de West, Azthec et Babelweb des cônes « par défaut » (portée 50,
intensité 1) loin de tout. Le jeu ne s'en sert que pour éclairer les voitures : on ne le voyait
pas. Une lampe placée, elle, éclairerait le décor qui se trouve là.

**Règles retenues** :

- **Écartée si hors de portée** : une lampe de secteur qui ne peut pas atteindre la boîte de la
  géométrie de son secteur ni celle d'un secteur visible depuis lui (écart à la boîte ≥ sa
  portée du jeu). Écarte toutes les copies citées ci-dessus, aucune lampe de Beltane.
- **Réglage** : teinte chaude `[1.0, 0.8, 0.55]`, intensité ×1,5 plafonnée à 3, portée ×2
  pour un cône (plafonnier de Beltane : réglage validé en phase 1, inchangé). Une sphère ou un
  cylindre (les lampes « de zone » du jeu) ne double sa portée que jusqu'à 20 unités ; au-delà
  de 16 unités pour une sphère, de 32 pour un cône, l'intensité baisse comme le carré de la
  portée (ce qu'une lampe éclaire au total ne dépasse pas celui d'une lampe de cette taille).
- **Écartée si trop faible** : moins de 0,2 fois la lumière normale une fois réglée (chaque
  lampe en vue coûte un rayon d'ombre par pixel).

Résultat : **7 pistes de POD Gold** gardent des lampes (Beltane 18, Zed 10, Galleria 9, Roc 4,
Sewer 4, Bank 3, West 1) ; Platinum : Arcane 18, Forest 26, Tron 26, Discover 3, Magnetic 1.

**Essai réel** (18/12/2026, build release `nitro-gl43`, pilote automatique 6 600 ticks, une
capture tous les 90 ticks, `[bloom]` coupé, sauvegardes d'essai jetables, captures hors dépôt
`pod-fork/nitro-captures/lampes-jeu-*.png`) :

- Premier réglage (celui de Beltane pour toutes les lampes) : **Roc noyée** (ses sphères de 30
  à 90 unités, doublées, couvraient toute la route d'un blanc jaunâtre) ; Zed et Galleria
  acceptables. D'où la règle des sphères ci-dessus.
- Réglage final : Roc garde son ambiance sombre avec une flaque chaude discrète ; Zed, un
  voile chaud léger dans ses couloirs ; Galleria (premier réglage), un voile chaud sur le haut
  des murs de la galerie ; Bank et Sewer : **pas de différence visible** (route déjà claire ;
  lampes de Sewer trop hautes au-dessus du départ). Journal : lampes écartées comptées par
  cause, `no placed lights on VEITLAND`, `on ROAD70`. `[lighting] file` en dossier essayé
  (Beltane depuis `LIGHTS/BELTANE.toml`, Zed depuis ses lampes du jeu).
- Les deux courses d'une paire ne capturent pas exactement les mêmes ticks (l'enregistrement
  des PNG décale la boucle) : comparaisons à l'œil, pas au pixel. Une course s'est arrêtée
  seule au tick 3 960 (sans message de fin, comme celle notée au §5.2 ; cause inconnue) et a
  été refaite.

**Constat** : hors de Beltane, les lampes du jeu donnent peu ; elles n'étaient pas faites pour
la route. Le vrai gain sur les autres pistes passera par des lampes posées à la main (phase 4,
éditeur) ou devinées depuis les textures lumineuses (§3.2, moyen 2).

Non testé : West, Galleria et les pistes Platinum avec le réglage final, en jouant à la main,
écran partagé, Linux. Simulation inchangée.

Points d'intégration avec l'amont : l'appel de `placed_lamps` dans `run_race` reçoit la piste
chargée (une ligne de plus) ; le reste vit dans les fichiers Nitro.

### 5.5 OpenGL 3.3 ou 4.3 depuis `nitro.toml` (20/12/2026, `feature/nitro-opengl-choice`)

raylib choisit son OpenGL à la compilation (§5.2) : un même exe ne peut pas dessiner tantôt en
3.3, tantôt en 4.3. D'où **deux exe côte à côte** et un relais au démarrage, demandés par
Guillaume (« quitte à avoir deux exécutables »).

| Fichier | Contenu |
| --- | --- |
| `crates/open-pod-nitro/src/config.rs` | `[render] opengl = "3.3"` (défaut) ou `"4.3"` (avec ou sans guillemets) ; `RenderSettings::load` lit cette seule section, avant le jeu ; 2 tests |
| `apps/game/src/opengl.rs` (nouveau) | `hand_over` : le relais ; `window` : la fenêtre, avec le cas « pas d'OpenGL 4.3 » ; 5 tests |
| `apps/game/src/main.rs` | deux lignes : `opengl::hand_over` juste après la recherche du dossier de sauvegarde (avant le choix des données et la fenêtre), `opengl::window` au lieu de `builder.build()` |
| `packaging/nitro/build-opengl.sh` | construit `open-pod` et `open-pod-gl43` dans `target/nitro-opengl` |

**Fonctionnement** :

- `open-pod` (3.3) lit `[render]`. Pour `"4.3"`, si `open-pod-gl43` est à côté de lui, il le
  lance avec les mêmes arguments et le même dossier de travail, attend sa fin et se termine
  avec son code de sortie. Il attend plutôt que de quitter tout de suite : la console et le
  journal restent les mêmes, et il peut reprendre la main.
- **Retour en 3.3**, avec une ligne d'avertissement dans le journal : `open-pod-gl43` absent,
  impossible à lancer (erreur au lancement, DLL manquante sous Windows), ou sorti avec le code
  75. C'est ce que fait `open-pod-gl43` quand raylib ne peut pas créer sa fenêtre en 4.3 :
  raylib panique, `opengl::window` rattrape la panique, l'écrit dans le journal et sort avec 75.
- **Pas de boucle** : `open-pod-gl43` ne lance jamais rien. Lancé directement avec `"3.3"`, il
  le signale et dessine en 4.3. La variable `OPEN_POD_NITRO_HANDED_OVER`, posée pour le
  programme relancé, empêche aussi un exe 3.3 renommé `open-pod-gl43` de relancer à son tour.
- Sans `nitro.toml` ou sans `[render]` : 3.3, comme Open-Pod.

**Construire les deux exe** : `bash packaging/nitro/build-opengl.sh` (Git Bash ou Linux ; les
arguments passent aux deux `cargo build`). Les deux builds partagent le même dossier `target`.
Cargo y garde à part les crates compilées avec et sans `nitro-gl43`, donc après la première
fois chaque build ne coûte qu'une édition de liens (12 s ici). Un dossier `target/gl43` à part
échoue sous Windows : les chemins de CMake pour raylib y dépassent 260 caractères
(`FileTracker : error FTK1011`).

**Essais** (20/12/2026, exe release construits par le script, dossiers d'essai jetables, course
directe sur Beltane de 60 ticks) :

| Cas | Journal | Sortie |
| --- | --- | --- |
| `open-pod`, sans `nitro.toml` | `OpenGL 3.3` ; ombres : « need OpenGL 4.3 » | 0 |
| `open-pod`, `"4.3"`, les deux exe | « the game goes on in …open-pod-gl43.exe », `OpenGL 4.3`, `placed light shadows on (ray-traced)` | 0 |
| `open-pod`, `4.3` sans guillemets, exe 4.3 absent | avertissement « is not there: OpenGL 3.3 » | 0 |
| `open-pod-gl43` lancé directement, `"3.3"` | avertissement, reste en 4.3, ombres actives | 0 |
| faux `open-pod-gl43` qui sort avec 75 | « no OpenGL 4.3 on this machine: OpenGL 3.3 », la course se fait en 3.3 | 0 |
| faux `open-pod-gl43` qui sort avec 7 | code transmis | 7 |
| exe 3.3 renommé `open-pod-gl43` | un seul relais, puis « run as the OpenGL 4.3 build, but this program is a 3.3 one » | 0 |

Le faux exe affiche ce qu'il reçoit : tous les arguments, le dossier de travail d'origine et
`OPEN_POD_NITRO_HANDED_OVER=1`.

**Non testé** : une vraie machine sans OpenGL 4.3 (le chemin `opengl::window` → code 75 n'a
pas tourné pour de bon), le lanceur `.cmd`, le passage par les menus, Linux, le zip Windows
croisé (`packaging/windows/build.sh`, amont, inchangé : il ne livre que `open-pod.exe`).
Portable à deux cartes graphiques : le choix de la carte fait dans les paramètres de Windows
vaut pour un exe ; le refaire pour `open-pod-gl43.exe`. La simulation est inchangée.

Points d'intégration avec l'amont : deux lignes dans `main` (un appel, une fenêtre), un module
Nitro, une section de `nitro.toml`.

### 5.6 Lampes peintes et vue « formes » (24/12/2026, `feature/nitro-lights-shapes`)

Demande de Guillaume : des fichiers de lampes pour les pistes, avec un effet qui se voie, et une vue
sans textures comme dans la vidéo du path tracing de Quake 2 (août 2017, vers 5 min 11 s).

**Fichiers de lampes fournis** (`crates/open-pod-nitro/track-lights/<PISTE>.toml`, 52 pistes sur 77,
compilés dans le jeu comme les ciels dynamiques ; des nombres seulement). Ordre : `[lighting] file`,
puis le pack, puis eux (`built_in`), puis les lampes du jeu (`game_lights`). Un fichier fourni contient
aussi les lampes du jeu retenues au §5.4. Fabrication, en deux temps :

1. `nitro-pack lights --all --find --out <dossier>` (`lamp_finder.rs`) cherche dans les pages de texture
   les taches petites, compactes, très claires sur fond sombre, et place une lumière partout où une face
   en montre le milieu : à 1,8 unité de la face, à moins de 22 unités des trajectoires, 14 unités au
   moins entre deux lampes, d'autant moins forte que le secteur est déjà clair.
2. L'outil prend aussi de la rouille, des bandes peintes, de la neige. Les 586 motifs trouvés ont été
   regardés un par un (18 au plus par piste, les plus fréquents) ; les 279 images gardées sont dans
   `track-lights/pictures.txt`, et `--pictures track-lights/pictures.txt` ne place que celles-là. Pour
   corriger une piste : retirer ou ajouter une ligne, relancer
   `nitro-pack lights --all --find --pictures .../pictures.txt --out .../track-lights`.

Les 25 autres pistes n'ont pas de motif retenu : rien ne change pour elles.

**Vue « formes »** (`[lighting] shapes`, touche `shapes_key`, F10) : `shapes_glsl` dans `track.rs`. Piste,
décors, voitures en un seul blanc, éclairés par un ciel uniforme et les lampes ; ni image du ciel, ni
reflet de soleil, ni halo ; les textures à trous gardent leurs trous. En OpenGL 4.3 et en Vulkan, 12
rayons courts par pixel dans le BVH de la piste mesurent la part de ciel visible. En OpenGL 3.3, la
lumière peinte du jeu en tient lieu. Les voitures n'ont pas de rayons et n'en arrêtent pas ; fumée,
étincelles et HUD ne changent pas.

Mesuré sur Arcane en 4.3 (RTX de cette machine, occupée en même temps par ComfyUI, sans limite
d'images) : 1 500 à 1 680 images/s avec les lampes du jeu, 290 à 1 190 avec celles fournies, 71 à 119
dans la vue « formes » (un creux à 35).

Points d'intégration avec l'amont : un bloc dans `TRACK_FS` et `MIRROR_FS`, `GpuTrack::set_shapes`,
`GpuScene::set_shapes`, quatre conditions dans `race_render.rs`, la touche dans `race_loop.rs`.

## Sources externes

- Documentation wgpu, extension ray tracing : <https://wgpu.rs/doc/wgpu/documentation/extensions/ray_tracing/index.html>
- PR wgpu de 2024 sur le ray tracing (travaux prévus) : <https://github.com/gfx-rs/wgpu/pull/6291>
