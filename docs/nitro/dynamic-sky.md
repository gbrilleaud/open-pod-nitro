# Ciel dynamique (procédural et animé)

Lot `claude/nitro-dynamic-sky-e9c622` (16-17/12/2026), sur `feature/nitro-skyboxes`.
Exemple ci-dessous : les valeurs intégrées de BELTANE (seconde couche de nuages).
Feuille de route : § 4 « Ciels, météo et projections » (ciels propres à chaque circuit,
nuages étranges, gros orages, tempêtes anormales inspirées des émissions de *S.T.A.L.K.E.R.*).

C'est une alternative légère aux ciels de pack (`docs/nitro/skies.md`). Ces derniers sont des
images équirectangulaires, jusqu'à 8192 × 4096. Ici, aucune image : un shader calcule le ciel
pixel par pixel à partir de quelques dizaines de nombres par piste.

## 1. Choisir le ciel d'une piste (`nitro.toml`)

```toml
[skies]
pack = "../NITRO/SKIES"      # facultatif : un pack de ciels (images)
mode = "pack"                # toutes les pistes : "original", "pack" ou "dynamic"
dynamic = "dynamic-skies"    # dossier des réglages du joueur (relatif au dossier de sauvegarde)

[skies.tracks]               # par piste (nom de fichier, casse indifférente), avant `mode`
BELTANE = "dynamic"
ARCADE = "pack"
POMPEII = "original"
```

- `"pack"` (défaut) : l'image d'un pack si un pack en a une pour la piste, sinon le ciel du jeu.
  C'est exactement le comportement d'avant ce lot. Sans pack, le jeu est donc inchangé.
- `"original"` : le ciel du jeu, même si un pack a une image.
- `"dynamic"` : le ciel dynamique, même si un pack a une image.

Une piste prend un seul de ces ciels, jamais deux. Le réglage est relu à chaque course.

## 2. Les réglages d'une piste

Chaque piste a son fichier `crates/open-pod-nitro/dynamic-skies/<PISTE>.toml`, compilé dans le
programme : 78 pistes, les 33 de POD Gold et 45 de Platinum. Pour modifier une piste, le joueur
crée `dynamic-skies/<PISTE>.toml` dans le dossier de sauvegarde avec les seules clés à changer.
Les autres clés restent celles de la piste. Une piste sans fichier intégré (piste ajoutée)
prend les valeurs par défaut.

Une clé inconnue ou une couleur mal écrite rend le fichier du joueur illisible : le jeu le
signale dans le journal et garde le fichier intégré. Une valeur hors bornes reprend sa valeur
par défaut (journal).

```toml
panorama = true            # garder devant le ciel la bande de décor du jeu (montagnes...)
animation_speed = 1.0      # allure des nuages (0 : immobiles)

[gradient]                 # couleurs du ciel, "#rrggbb"
zenith = "#070c1d"         # au zénith
middle = "#080c1a"         # vers 30° de hauteur
horizon = "#0d101c"        # juste au-dessus de l'horizon
ground = "#05060a"         # sous l'horizon (rarement visible)

[sun]                      # soleil ou lune
visible = false            # le disque (le halo reste)
azimuth = 180.0            # degrés depuis l'axe +x de la piste, sens horaire vu de dessus
elevation = 45.0           # degrés au-dessus de l'horizon
color = "#dce4f0"
size = 1.5                 # rayon du disque, degrés
glow = 0.4                 # force du halo (0 à 2)

[[clouds]]                 # une ou deux couches, la plus haute d'abord
coverage = 0.33            # part du ciel couverte (0 à 1)
density = 0.83             # opacité des nuages les plus épais (0 à 1)
scale = 0.79               # nuages par hauteur de couche : plus grand, nuages plus petits
speed = 0.1                # hauteurs de couche par seconde
wind = 315.0               # direction de la dérive, degrés (comme azimuth)
color = "#1e409a"          # partie éclairée
shade = "#0b1740"          # partie épaisse

[haze]
color = "#1f191b"          # brume le long de l'horizon
amount = 0.35              # 0 à 1

[stars]
density = 0.6              # 0 (aucune) à 1
brightness = 1.0           # 0 à 2

[events]                   # orages et émissions
kind = "none"              # "none", "storm" (orage) ou "emission"
every = 180.0              # secondes d'une tranche : au plus un événement par tranche
chance = 0.5               # probabilité d'un événement dans une tranche
duration = 60.0            # durée d'un événement, secondes (au plus `every`)
intensity = 1.0            # 0 à 1
color = "#6a1208"          # couleur du ciel au plus fort
glow = "#ff6a1a"           # lueur des nuages par en dessous (émission), éclairs (orage)
lightning = 10.0           # éclairs par minute au plus fort
pulse = 4.0                # secondes entre deux pulsations de la lueur (émission)

[creatures]                # créatures volantes lointaines, silhouettes au-dessus de l'horizon
count = 3                  # 0 à 8
color = "#040508"
size = 0.6                 # envergure, degrés
speed = 1.0                # allure : planent, battent des ailes de temps en temps
```

**Les créatures** sont imaginaires : des silhouettes en V, entre 5° et 14° au-dessus de
l'horizon. Elles dérivent lentement et battent des ailes par moments. Le shader les dessine
sans image ; leur trajet ne dépend que du temps. Leur couleur vient de l'horizon assombri : sur
un ciel de nuit, elles se voient à peine. Aucun sprite généré ni téléchargé : ComfyUI était
occupé, et des silhouettes procédurales ne coûtent ni mémoire ni licence.

**Une émission** : le ciel vire au rouge, sombre au zénith, avec une bande brûlante à
l'horizon. Les nuages s'épaississent et tourbillonnent, éclairés par en dessous d'une lueur
orange qui pulse de plus en plus vite. Les éclairs tombent : deux coups rapprochés, une
lueur sur les nuages vers l'impact, un trait brisé sous les nuages.
**Un orage** : la couverture et l'opacité montent, le ciel s'assombrit, éclairs bleutés.
Un événement monte sur son premier cinquième et retombe sur son dernier quart. La première
tranche de la course attend au moins un quart de tranche : on ne part jamais dans l'orage.

Pour voir tout de suite une émission sur BELTANE, `dynamic-skies/BELTANE.toml` dans le dossier
de sauvegarde :

```toml
[events]
kind = "emission"
every = 120.0
duration = 100.0
chance = 1.0
lightning = 20.0
```

## 3. D'où viennent les valeurs intégrées

`nitro-pack dynamic-skies --out DOSSIER [--origin "POD Gold"] [--replace]` lit chaque piste de la
copie du joueur et dérive ses réglages de son propre ciel (`open_pod_nitro::dynamic_sky::derive`) :

- **dégradé** : le ciel du jeu calculé en image équirectangulaire 256 × 128 (`bake_original`,
  mêmes formules que le rendu, assombrissement avec la distance compris), moyenné entre 60° et
  90° (zénith), entre 25° et 40° (milieu) et entre 11° et 16° (horizon). Ces moyennes mêlent
  nuages et ciel. Elles sont donc ramenées à la partie sombre de la page (5 à 30 % des texels
  par luminance), le ciel entre les nuages ;
- **nuages** : couleur des texels les plus clairs de la page (93 à 100 %), ombre entre sombre et
  clair. La couverture est la part des texels au-dessus du milieu, entre 0,15 et 0,85.
  L'opacité vient du contraste. La taille est quatre nuages par répétition de la page du jeu,
  rapportée à la hauteur du plan. La vitesse est la moitié de la dérive du jeu, bornée à 0,1 :
  celle du jeu file très vite au zénith. La direction est celle du jeu (45° des axes POD).
  Une seconde couche, plus haute, plus fine et plus lente, reprend les mêmes tons ;
- **brume** : la couleur de l'horizon, mêlée à 30 % à la couleur moyenne du panorama ;
- **soleil** : la direction du soleil du jeu si la piste en montre un (disque visible), sinon
  la direction de sa lumière (disque caché, halo seulement). Hauteur bornée entre 8° et 75° ;
- **étoiles** : si le ciel est sombre (luminance < 0,12) ;
- **événements** : une émission si le ciel est nettement rouge (rouge > 2 × vert et > 2 × bleu,
  13 pistes : ALDERON, ARCANE, ARCADE, MAGNETIC, NUKE, PARKING, ROAD70, ROC, SEWER…) ; un orage
  si le ciel est gris, peu saturé et assez sombre (9 pistes : BABELWEB, MEGAPOL, VEITLAND,
  ZED…) ; rien sinon (56 pistes). La clé `kind` suffit à changer cela.
- **créatures** : trois par piste à ciel, couleur de l'horizon à 30 % ;
- pistes fermées sans ciel (COCOON, MINE, PIPELINE, HEAVEN, HIVE) : un ciel sombre et neutre,
  au cas où il se verrait par une ouverture.

Les fichiers ne contiennent que des nombres : aucune image ni donnée du jeu n'est versionnée.
Les pistes de Gold ont été écrites depuis Gold, puis celles que seul Platinum a. POMPEII est la
seule piste commune dont les valeurs diffèrent entre les deux éditions : la couleur de la
brume, celle du panorama de Platinum. Le fichier garde celle de Gold.

Le test `crates/open-pod-nitro/tests/dynamic_skies.rs` refait la dérivation sur la copie de
`OPEN_POD_DATA_DIR` et la compare aux fichiers intégrés : il passe avec Gold et avec Platinum.

## 4. Rendu

`crates/open-pod-render/src/dynamic_sky.rs` : un seul shader de fragment sur la boîte autour de
l'œil que le ciel de pack utilise déjà (sans profondeur, dessinée en premier) :

- dégradé à trois couleurs selon la hauteur (zénith, ~30°, horizon), sol sous l'horizon ;
- deux couches de nuages : bruit fractal (fbm, 5 octaves) sur un plan au-dessus de l'œil,
  aplati vers l'horizon, qui dérive avec le vent ; bords éclairés côté soleil ;
- halo et disque du soleil, étoiles scintillantes (grille de cellules, une étoile par cellule
  tirée au hasard), brume à l'horizon ;
- événements : l'émission tord le domaine du bruit (les nuages bouillonnent), assombrit, rougit,
  ajoute la lueur par en dessous et la bande de l'horizon ; l'éclair est un trait dont la
  position latérale suit un bruit le long de la hauteur, et un éclat sur les nuages vers lui.

Le panorama du jeu (montagnes, bâtiments) reste dessiné devant si `panorama = true`. Le reflet
d'objectif du jeu reste celui du soleil de la piste ; le disque dynamique est placé au même
endroit par la dérivation, mais pas si le joueur change `azimuth`/`elevation`.

### Points d'intégration (amont)

| Fichier | Changement |
| --- | --- |
| `crates/open-pod-render/src/sky.rs` | un champ `dynamic` dans `GpuSky`, trois lignes dans `draw` |
| `crates/open-pod-render/src/gpu.rs` | `GpuModel::set_shader` (modèle sans texture) |
| `crates/open-pod-render/src/lib.rs` | le module et ses types |
| `apps/game/src/nitro.rs` (Nitro) | `HdPack::use_sky` choisit original, pack ou dynamique |

`race_render.rs`, la boucle de course et la simulation ne changent pas : l'appel
`hd.use_sky(...)` du lot des ciels de pack sert de crochet.

## 5. Temps, déterminisme et synchronisation en ligne (plus tard)

Rendu seulement. L'horloge du ciel est celle du rendu de la course : le paramètre `seconds`
de `GpuSky::draw`, temps réel écoulé depuis le départ, pauses retirées. Elle ne dépend donc
pas du nombre d'images par seconde. Le ciel ne lit ni n'écrit rien de la simulation : aucun
effet sur la physique, le déterminisme, les fantômes, les replays ni le réseau.

Les événements sont une **fonction pure** `moment(events, seed, seconds)` : pas d'état, même
résultat pour la même graine et le même instant, dans n'importe quel ordre (test
`events_depend_only_on_seed_and_time`). Aujourd'hui la graine est `track_seed(piste)` (FNV-1a
du nom). Deux joueurs sur la même piste avec les mêmes réglages ont donc le même calendrier
d'émissions, décalé seulement par leurs horloges de rendu.

**Crochet prévu pour la synchronisation (non implémenté)** :

1. l'hôte d'une session tire une graine de ciel et l'envoie avec la configuration de la course,
   avec ses réglages de ciel, son fichier `<PISTE>.toml` effectif, pour que tous dessinent le
   même ciel ;
2. chaque machine appelle `moment` avec cette graine et le **temps de course**
   (`tick × TICK_DT`, commun à tous), au lieu de son horloge de rendu ;
3. les nuages suivent le même temps : `cloudTime = temps de course × animation_speed`.

Rien d'autre n'est à échanger pendant la course : un événement découle du temps. Il faudra
vérifier que le temps de course est bien le même sur toutes les machines : pause, reprise,
retard du réseau.

## 6. Mémoire (mesurée)

Protocole : Windows 11, build `dev` (optimisé, avec symboles). Une course de 4200 ticks en
pilote automatique, sans adversaire, avec une capture tous les 300 ticks. Toutes les 0,5 s, on
relève les octets privés du processus et le compteur Windows « GPU Process Memory / Dedicated
Usage » ; on garde les crêtes. Script hors dépôt :
`pod-fork/nitro-work/dynamic-sky/race-mem.ps1`, résultats dans `mem.tsv`.

| Piste | Ciel | Mémoire privée (crête) | Mémoire vidéo dédiée (crête) |
| --- | --- | --- | --- |
| BELTANE | original | 316 à 320 Mo | 188 Mo |
| BELTANE | pack, 4096 × 2048 | 378 Mo (+58) | 231 Mo (+43) |
| BELTANE | dynamique | 319 Mo (+3) | 189 Mo (+1) |
| POMPEII | original | 323 Mo | 191 Mo |
| POMPEII | pack, **8192 × 4096** | 591 Mo (**+268**) | 360 Mo (**+169**) |
| POMPEII | dynamique | 321 Mo (±0) | 191 Mo (±0) |
| ARCADE (Platinum) | original | 365 à 367 Mo | 197 Mo |
| ARCADE | pack, 5632 × 2816 | 451 à 463 Mo (+86 à +96) | 277 Mo (+80) |
| ARCADE | dynamique | 365 à 367 Mo (±2) | 198 Mo (+1) |

Une première mesure du ciel dynamique sur BELTANE avait donné 369 Mo privés. Refaite, elle
donne 319 Mo : c'était un écart isolé. Les écarts de ± 5 Mo d'une course à l'autre sont du
bruit.

Le ciel dynamique ne coûte donc rien de mesurable : pas de texture, un shader et une boîte de
24 sommets. Un ciel de pack coûte sa texture en mémoire vidéo. En 8192 × 4096, c'est
128 Mio de pixels plus les mipmaps, soit environ 171 Mio : on mesure +169 Mo. Il coûte aussi
son décodage en mémoire centrale (+268 Mo de crête), image décompressée et copie de travail
comprises. Sur ces trois pistes, la crête vidéo de la course entière passe de 191 à 360 Mo
avec un ciel 8K, et reste à 191 Mo avec le ciel dynamique.

## 7. Limites et non vérifié

- Testé en course sous Windows, style « étendu » (3dfx), un seul joueur. Non essayé : écran
  partagé (chaque vue dessine le même ciel, sans coût de mémoire de plus), style « Software »,
  Linux, macOS, carte graphique faible : le shader calcule une dizaine d'octaves de bruit par
  pixel de ciel.
- L'aperçu de piste des menus garde le ciel d'origine.
- Les couleurs sont fidèles au ciel du jeu en moyenne ; la forme des nuages ne l'est pas
  (bruit procédural, pas l'image du jeu).
- Les éclairs n'éclairent que le ciel, pas la piste ni les voitures.
- Pas de son de tonnerre ni de pluie : la météo (§ 4 de la feuille de route) reste à faire.
