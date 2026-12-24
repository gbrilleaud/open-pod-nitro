# Open-Pod Nitro

[English](README.md) · **Français**

Open-Pod Nitro est une variante communautaire d'**[Open-Pod](https://github.com/wberger/open-pod)**,
la réimplémentation en Rust de [*POD*](https://fr.wikipedia.org/wiki/POD:_Planet_of_Death) (Planet
of Death, 1997). Le jeu reste celui d'Open-Pod. Nitro y ajoute un nitro de rattrapage, des textures
HD avec relief, des ciels dynamiques, des étincelles, vos propres musiques, l'écran partagé jusqu'à
quatre joueurs et un moteur Vulkan.

<p align="center">
  <img src="screenshots/nitro-race.jpg" alt="Une course sur ALDERON, avec des étincelles après un choc"><br>
  <em>ALDERON avec les textures HD, l'interface HD, la police nette et les nouvelles étincelles</em>
</p>

## Merci, Open-Pod

**Nitro n'existe que grâce à Open-Pod.** Un immense merci à
[Wolfgang Berger](https://github.com/wberger), son auteur, et à toutes les personnes qui y ont
contribué. La physique et l'IA fidèles, les menus, les modes de jeu, le réseau, les formats de
fichiers : tout cela est leur travail, et il est remarquable. Nitro ne fait que construire dessus.

- Pour jouer à POD au plus près de l'original, prenez
  **[Open-Pod](https://github.com/wberger/open-pod)**.
- Si ce que vous voyez ici vous plaît, allez mettre une étoile au
  [projet d'origine](https://github.com/wberger/open-pod).
- Les problèmes de Nitro se signalent [ici](https://github.com/gbrilleaud/open-pod-nitro), pas chez
  Open-Pod.

Open-Pod remercie à son tour [Nico Bendlin](https://nicode.net/) et
[Syroot](https://gitlab.com/Syroot), qui ont documenté les formats de données de POD. Nous aussi.

## Avant de commencer

- **Il faut votre propre copie de POD.** Rien du jeu original n'est fourni.
  [GOG](https://www.gog.com/game/pod_gold) et
  l'[Ubisoft Store](https://www.ubisoft.com/games/pod-gold-edition) vendent POD Gold.
- **Aucun pack HD n'est fourni non plus.** Les images HD sont tirées de celles du jeu : on ne peut
  pas les distribuer. Nitro donne les outils pour les fabriquer à partir de votre copie. Les
  captures de cette page utilisent de tels packs, faits sur place.
- Nitro n'est ni affilié aux ayants droit de POD, ni approuvé par eux ou par l'auteur d'Open-Pod.
- Comme Open-Pod, Nitro est développé avec l'aide de l'IA.

Base : Open-Pod 1.3.0. Nitro n'a été essayé que sous Windows pour l'instant, pas sous Linux ni
macOS.

## Sommaire

- [Ce que Nitro ajoute](#ce-que-nitro-ajoute)
- [Installation](#installation)
- [Commandes](#commandes)
- [Configuration : nitro.toml](#configuration--nitrotoml)
- [Compiler](#compiler)
- [Documentation](#documentation)
- [Ce qu'on peut faire avec un pack personnel](#ce-quon-peut-faire-avec-un-pack-personnel)
- [Licence et crédits](#licence-et-crédits)

Pour tout ce qui vient d'Open-Pod (modes de jeu, réseau, options de base, codes de triche,
dépannage, visionneuses), voyez le
**[README d'Open-Pod](https://github.com/wberger/open-pod#readme)** (en anglais).

## Ce que Nitro ajoute

### Nitro de rattrapage

<img src="screenshots/nitro-boost.jpg" alt="Le nitro en action, flamme et fumée à l'échappement" width="720">

Une jauge, à côté de l'indicateur de dégâts, se remplit dès le départ, même avec une
voiture intacte ; un réglage peut exiger des dégâts d'abord. Quand elle clignote en cyan, déclenchez : un coup de pied de
35 km/h, puis deux secondes de poussée et de couple en plus, avec flamme, fumée et souffle de
bouteille de gaz. La voiture peut dépasser sa vitesse de pointe.

- En course simple et en championnat, avec une jauge par joueur en écran partagé.
- Pas en contre-la-montre ni en réseau.
- Les temps d'une course où le nitro est actif ne comptent pas comme records.

### Textures HD avec relief

<img src="screenshots/nitro-hd-textures.jpg" alt="BELTANE avec les textures d'origine à gauche et les textures HD à droite">

*À gauche, les textures d'origine. À droite, les textures HD fabriquées par le jeu à partir des
mêmes données.*

Les textures HD ont des creux et bosses éclairés, une profondeur qui suit la vue, des creux
assombris et des reflets ; la force de chaque effet se règle. Il y a deux façons d'en avoir :

- **Laisser le jeu les fabriquer.** Un bouton dans *Options → Graphismes* agrandit les pistes et les
  voitures de votre copie avec
  [Real-ESRGAN](https://github.com/xinntao/Real-ESRGAN-ncnn-vulkan), en tâche de fond pendant que
  vous êtes dans les menus. Il faut une dizaine de minutes sur une RTX 5070, une seule fois. Il faut
  aussi une carte graphique Vulkan et le programme `realesrgan-ncnn-vulkan`
  ([détails](docs/nitro/hd-generation.md)).
- **Utiliser un pack.** C'est un dossier avec un `pack.toml` et des images PNG. L'outil `nitro-pack`
  exporte les pages d'origine et assemble les packs
  ([format et outils](docs/nitro/hd-texture-packs.md)).

Un pack passe toujours en premier, page par page ; les textures fabriquées comblent le reste.
L'agrandissement devine les détails : certaines routes restent floues, et de la peinture peut être
prise pour du relief.

### Interface HD et police nette

- **Interface HD :** un pack peut remplacer les images des menus et du tableau de bord par des
  versions quatre fois plus fines, aux mêmes places. Il se fabrique avec `nitro-pack` ; le jeu ne le
  fait pas encore tout seul ([guide](docs/nitro/interface-hd.md)).
- **Police nette :** les textes des menus et du tableau de bord s'affichent avec la police
  vectorielle Saira, fournie. Les libellés peints dans les images des menus ne changent pas
  ([détails](docs/nitro/fonts.md)).

### Ciels et bandes d'horizon

Un pack peut donner à chaque piste un ciel panoramique (un PNG équirectangulaire, comme les ciels
HDRI) et une version HD de la bande de montagnes et d'immeubles à l'horizon. Sans bande HD, celle du
jeu a un contour lissé au lieu de marches d'escalier. Les ciels peuvent avoir leur propre pack. Ils
remplacent le ciel du jeu en course, pas dans les aperçus des menus, et ils sont immobiles
([guide](docs/nitro/skies.md)).

### Ciels dynamiques

<img src="screenshots/nitro-dynamic-sky.jpg" alt="ALDERON sous un ciel dynamique rouge" width="720">

Une autre possibilité que les images : un ciel calculé en direct, avec des nuages qui dérivent, le
soleil, des étoiles et de la brume, aux couleurs du ciel d'origine de chaque piste. Certaines pistes
ont des orages, ou des « émissions » inspirées de *S.T.A.L.K.E.R.* : le ciel devient rouge et pulse.
Tout se règle piste par piste ([guide](docs/nitro/dynamic-sky.md)). Il n'y a pas encore de pluie ni
de bruit de tonnerre, et les éclairs n'éclairent pas la piste.

### Lampes et halo

<img src="screenshots/nitro-lamp-shadows.jpg" alt="Un tunnel sombre de BELTANE, sans ombres de lampes à gauche et avec à droite">

*Un tunnel de BELTANE : à gauche, les lampes sans ombres ; à droite, avec des ombres par lancer de
rayons.*

- **Les lampes placées** éclairent la route, les murs et les voitures. Nitro fournit un fichier de
  lampes pour 52 pistes : une lumière là où les images de la piste montrent un tube, un néon ou un
  gyrophare, à sa couleur. Vous pouvez en écrire un pour n'importe quelle piste ; le vôtre passe
  d'abord.
- **Les ombres des lampes** sont calculées par lancer de rayons. Il leur faut le programme OpenGL 4.3
  ou Vulkan.
- **La vue « formes »** (**F10** en course) enlève toutes les textures : la piste et les voitures
  deviennent blanches, éclairées par le ciel et les lampes seulement. En OpenGL 4.3 ou en Vulkan, des
  ombres douces par lancer de rayons remplissent les creux.
- **Le halo** entoure les lumières vives, par défaut seulement dans les tunnels et les vues très
  sombres.

### Étincelles et débris

Un choc fait jaillir des étincelles au point de contact, avec des débris et de la poussière s'il est
dur. Frotter un mur ou une autre voiture en produit un flux continu. Il y a trois styles, et la
quantité se règle. L'effet est purement visuel : ni la conduite ni les dégâts ne changent
([détails](docs/nitro/impacts.md)).

### Bruits de chocs et musiques personnelles

- **Bruitages :** des chocs sourds, un raclement pour les frottements et un souffle pour le nitro,
  tous fabriqués par le jeu, avec un niveau de graves réglable ([détails](docs/nitro/sounds.md)).
- **Musique :** un morceau par circuit. Créez `NITRO/MUSIC` à côté du programme et déposez-y un
  fichier au nom du circuit, par exemple `BELTANE.mp3`. Formats acceptés : MP3, OGG, Opus, FLAC, M4A
  et WAV. Nitro ne fournit aucune musique.

### Manettes

Le nitro (**B**) et la caméra suivante (**Y** ou **Back**) marchent à la manette sans aucun réglage.
Les manettes 3 et 4 sont entièrement réglées pour les joueurs 3 et 4. Pour les joueurs 1 et 2,
réglez la conduite dans *Options → Commandes*, comme dans Open-Pod ; un bouton lié à la conduite
reste à la conduite.

### Compteur d'images par seconde

**F11**, ou un clic du stick droit (**RS**), affiche ou masque le nombre d'images par seconde et la durée
d'une image, en bas à gauche, à côté de la vitesse. Il n'apparaît qu'une fois par écran, même partagé, et
reste comme vous l'avez laissé d'une course à l'autre, jusqu'à la fermeture du jeu.

**Back** (Select) change déjà de caméra. Pour le donner au compteur, mettez ceci dans `nitro.toml` ; **Y**
continue de changer de caméra :

```toml
[fps]
pad_button = "Back"
```

### Vue capot

<img src="screenshots/nitro-hood.jpg" alt="La vue capot sur CITY, sous un ciel dynamique" width="720">

Une caméra de plus, juste devant le pare-brise, avec la carrosserie en vue. Sa place est calculée
pour chaque voiture. **F2** fait défiler les caméras.

### Écran partagé jusqu'à quatre joueurs

<img src="screenshots/nitro-four-players.jpg" alt="Quatre joueurs sur BELTANE, un dans chaque quart de l'écran">

Dans *Multi Joueurs*, appuyez plusieurs fois sur **SPLIT** pour 2, 3 ou 4 joueurs. Chacun a sa
voiture, sa vue, son tableau de bord, ses commandes et son nitro, en course simple et en
championnat. À trois, le dernier quart reste noir.

- En réseau, toujours deux joueurs par machine au plus.
- Les menus ne permettent de nommer et de régler que les joueurs 1 et 2. Les joueurs 3 et 4 passent
  par `controls.toml`.
- L'affichage à quatre a été essayé, mais pas encore la conduite avec quatre vraies manettes.

### OpenGL 3.3, OpenGL 4.3 ou Vulkan

Le jeu existe en trois programmes, côte à côte. Lancez toujours `open-pod` : il passe la main à celui
que choisit `nitro.toml`, et revient à OpenGL si ce programme manque ou ne peut pas tourner.

| Programme | Moteur | Ombres des lampes |
|---|---|---|
| `open-pod` | OpenGL 3.3, comme Open-Pod (par défaut) | non |
| `open-pod-gl43` | OpenGL 4.3 (pas sur macOS) | oui |
| `open-pod-vulkan` | Vulkan, par [wgpu](https://wgpu.rs) | oui, au choix par les unités de lancer de rayons de la carte (expérimental) |

À part cela, l'image est la même. Le programme Vulkan a été essayé sur une seule carte NVIDIA ; la
conduite à la manette et le réseau n'y ont pas été essayés ([détails](docs/nitro/vulkan.md)).

### Pistes et voitures de POD Platinum

Nitro charge les 45 pistes et 43 voitures ajoutées par POD Platinum, une création de fans, si vous
les copiez depuis votre propre installation dans une **copie** de `DATA`. Elles ne sont pas fournies.
Les voitures ajoutées apparaissent dans l'écran d'échange. Les fonctions de l'exécutable modifié de
Platinum (PodKit) ne sont pas reprises ([guide d'installation](docs/nitro/platinum.md)).

## Installation

1. Créez un dossier pour Nitro et copiez-y le dossier `DATA` du jeu. Ne travaillez jamais dans votre
   installation d'origine.
2. Téléchargez le paquet de votre système dans la
   **[dernière version](https://github.com/gbrilleaud/open-pod-nitro/releases/latest)** et mettez son
   contenu à côté de `DATA` :

   | Système | Paquet | Contenu |
   |---|---|---|
   | Windows | `open-pod-nitro-windows-x86_64.zip` | les trois programmes, les DLL de FFmpeg |
   | Linux | `open-pod-nitro-linux-x86_64.tar.gz` | les trois programmes ; glibc 2.35 ou plus récente |
   | Linux | `open-pod-nitro-x86_64.AppImage` | la même chose en un seul fichier |
   | macOS | `open-pod-nitro-macos-arm64.zip` | `open-pod.app`, OpenGL 3.3 seulement ; Apple Silicon |

   Ces versions sont construites et testées automatiquement par les machines de GitHub, pas à la
   main. Vous pouvez aussi [compiler Nitro vous-même](#compiler).
3. Si vous voulez la musique de course, ajoutez `Track02.mp3` de votre copie du jeu.
4. Si vous voulez que le jeu fabrique des textures HD, décompressez `realesrgan-ncnn-vulkan`, avec
   son dossier `models`, depuis la
   [page de Real-ESRGAN](https://github.com/xinntao/Real-ESRGAN/releases/tag/v0.2.5.0) dans un dossier
   `realesrgan` à côté du programme. Avec l'AppImage ou l'application macOS, indiquez plutôt son
   chemin dans `nitro.toml` (`tool`).
5. Lancez le jeu avec un dossier de sauvegarde à lui :

```sh
open-pod --data DATA --save-dir SAVES
```

```text
POD-Nitro/
├── DATA/                 une copie des données de votre jeu
├── SAVES/                réglages, records et nitro.toml
├── NITRO/
│   ├── MUSIC/            vos musiques (facultatif)
│   ├── TEXTURES/         vos packs de textures HD (facultatif)
│   ├── INTERFACE/        vos packs d'interface HD (facultatif)
│   └── SKIES/            votre pack de ciels (facultatif)
├── realesrgan/           l'agrandisseur (facultatif)
├── Track02.mp3
└── open-pod, open-pod-gl43, open-pod-vulkan
```

Sans `--save-dir`, Nitro prend le même dossier qu'Open-Pod (`%APPDATA%\open-pod` sous Windows). Un
dossier séparé évite de mélanger les réglages et les records des deux.

En réseau, prenez la même version de Nitro et les mêmes données du jeu sur toutes les machines. Jouer
contre Open-Pod lui-même n'a pas été essayé.

## Commandes

Les touches de conduite sont [celles d'Open-Pod](https://github.com/wberger/open-pod#controls). Nitro
ajoute :

| Action | Joueur 1 | Joueur 2 | Joueurs 3 et 4 |
|---|---|---|---|
| Nitro | Espace, manette B | Entrée, manette B | manette B |
| Caméra suivante | F2, manette Y ou Back | Inser, manette Y ou Back | manette Y ou Back |
| Afficher ou masquer le compteur d'images | F11, manette RS | manette RS | manette RS |
| Conduite | à régler dans les options pour une manette | à régler dans les options pour une manette | RT / LT, stick gauche, RB / LB pour les rapports |

## Configuration : nitro.toml

Les réglages propres à Nitro sont dans `nitro.toml`, dans le dossier de sauvegarde, à côté de
`settings.toml` : donc `SAVES/nitro.toml` avec l'installation ci-dessus. Le fichier n'existe pas au
départ ; créez-le avec n'importe quel éditeur de texte. Toutes les lignes sont facultatives.

**[`docs/nitro/nitro.toml.example`](docs/nitro/nitro.toml.example)** est un fichier complet à copier,
où chaque réglage est expliqué en français.

### Un exemple court

```toml
[boost]
kick_kmh = 60.0            # un coup de pied plus fort
charge_seconds = 5.0       # une charge plus rapide

[textures]
pack = "../NITRO/TEXTURES/mon-pack"

[textures.generate]
enabled = true             # fabriquer ce qui manque au pack

[impacts]
intensity = 1.0            # moins d'étincelles

[skies]
mode = "dynamic"

[skies.tracks]
BELTANE = "original"       # une piste avec le ciel du jeu

[music]
default = "Ma musique.mp3"

[music.tracks]
ZED = { file = "Fort.mp3", volume = 0.6 }

[render]
engine = "vulkan"
```

### Bon à savoir

- Les nombres à virgule s'écrivent avec un point, et les chemins avec `/`. Un chemin relatif part du
  dossier de sauvegarde : `../` est donc le dossier au-dessus.
- Un nombre hors bornes reprend sa valeur par défaut. Une clé inconnue ou mal écrite fait ignorer
  toute sa section. Le journal signale les deux.
- La plupart des sections sont relues à chaque course. Relancez le jeu après un changement dans
  `[render]`, `[fonts]`, ou `[interface]` pour les menus.
- Les noms de pistes sont les noms de fichiers : `BELTANE`, `ZED`, `PLANT21`…

### `[boost]` : le nitro de rattrapage

| Clé | Défaut | Valeurs |
|---|---|---|
| `enabled` | `true` | |
| `key`, `key_player2` | `"Space"`, `"Enter"` | noms de touches de `controls.toml` ; pas une touche utilisée en course, et deux touches différentes |
| `pad_button` | `"B"` | `"A"`, `"X"`, `"LB"`…, ou `"none"` ; pas `"Back"` ni `"Start"` |
| `damage_threshold` | `0` | 0 à 100 : % de dégâts à partir duquel la jauge se remplit ; 0 : dès le départ |
| `charge_without_damage` | `true` | remplir dès le départ dans une course sans dégâts |
| `charge_seconds` | `8.0` | plus de 0, jusqu'à 600 : durée de charge pour une voiture de la vitesse de pointe ci-dessous |
| `reference_kmh` | `300.0` | plus de 0, jusqu'à 2000 : une voiture plus lente charge plus vite, en proportion |
| `boost_seconds` | `2.0` | plus de 0, jusqu'à 60 |
| `kick_kmh` | `35.0` | 0 à 200 : vitesse ajoutée d'un coup |
| `thrust_kmh_per_s` | `25.0` | 0 à 200 : vitesse gagnée par seconde |
| `torque_gain` | `0.5` | 0 à 4 : 0.5 donne +50 % de couple moteur |

### `[textures]` et `[textures.generate]` : textures HD

| Clé | Défaut | Valeurs |
|---|---|---|
| `pack` | aucun | dossier d'un pack de textures |
| `relief`, `parallax`, `cavity`, `shine`, `detail` | `1.0` chacun | 0 (coupé) à 4 ; au-delà de 2, vite exagéré |

| Clé de `[textures.generate]` | Défaut | Valeurs |
|---|---|---|
| `enabled` | `false` | le bouton des options graphiques l'active |
| `tool` | aucun | chemin de `realesrgan-ncnn-vulkan`, s'il n'est ni à côté du jeu ni dans `realesrgan/` |
| `model` | `"realesrgan-x4plus"` | un modèle du dossier `models` de l'outil |
| `cache` | `"hd-cache"` | dossier des résultats |
| `gpu` | automatique | numéro de la carte graphique |

### `[interface]` et `[fonts]` : menus et tableau de bord

| Clé | Défaut | Valeurs |
|---|---|---|
| `[interface] pack` | aucun | dossier d'un pack d'interface |
| `[fonts] style` | `"vector"` | `"original"` ou `"vector"` |
| `[fonts] scale` | `4` | 2 à 8 : finesse de la police nette |

### `[skies]` : ciels et horizon

| Clé | Défaut | Valeurs |
|---|---|---|
| `pack` | aucun | dossier d'un pack de ciels ; ils passent avant ceux du pack de textures |
| `mode` | `"pack"` | `"original"`, `"pack"` (le ciel du jeu si aucun pack n'en a) ou `"dynamic"` |
| `dynamic` | `"dynamic-skies"` | dossier de vos réglages de ciel dynamique, `<PISTE>.toml` |
| `panorama_hd` | `true` | prendre la bande d'horizon HD d'un pack |
| `panorama_smooth` | `true` | lisser la bande d'origine |
| `[skies.tracks]` | vide | `PISTE = "original"`, `"pack"` ou `"dynamic"` |

### `[lighting]` et `[bloom]` : lampes et halo

| Clé | Défaut | Valeurs |
|---|---|---|
| `[lighting] enabled` | `true` | |
| `[lighting] intensity` | `1.0` | 0 à 4 |
| `[lighting] cars` | `true` | éclairer aussi les voitures |
| `[lighting] shadows` | `true` | OpenGL 4.3 ou Vulkan seulement |
| `[lighting] built_in` | `true` | prendre le fichier de lampes fourni avec Nitro, si la piste en a un |
| `[lighting] game_lights` | `true` | sinon, prendre les lampes des données de la piste |
| `[lighting] shapes` | `false` | commencer les courses en vue « formes » |
| `[lighting] shapes_key` | `"F10"` | la touche de la vue « formes » |
| `[lighting] file` | aucun | un fichier de lampes, ou un dossier de `<PISTE>.toml` |
| `[bloom] enabled` | `true` | |
| `[bloom] intensity` | `1.0` | 0 à 4 |
| `[bloom] threshold` | `0.75` | 0.3 à 1 : luminosité à partir de laquelle un pixel rayonne |
| `[bloom] everywhere` | `false` | halo même en plein jour |

### `[impacts]` et `[sounds]` : chocs

| Clé | Défaut | Valeurs |
|---|---|---|
| `[impacts] enabled` | `true` | |
| `[impacts] intensity` | `4.0` | 0 à 4 : quantité de particules |
| `[impacts] style` | `"trails"` | `"shards"` (éclats), `"short"` (courtes) ou `"trails"` (traînées) |
| `[sounds] enabled` | `true` | |
| `[sounds] nitro`, `impacts`, `bass` | `1.0`, `1.0`, `2.0` | 0 (aucun) à 2 |

### `[music]` : vos musiques

| Clé | Défaut | Valeurs |
|---|---|---|
| `enabled` | `true` | |
| `folder` | `NITRO/MUSIC` | cherché à côté du programme, puis à côté du dossier de sauvegarde |
| `default` | aucun | fichier des circuits qui n'ont pas le leur |
| `[music.tracks]` | vide | `PISTE = "fichier.mp3"`, `{ file = "fichier.mp3", volume = 0.6 }` (0 à 4) ou `"original"` |

L'ordre : la ligne du circuit, un fichier au nom du circuit, `default`, puis la musique du jeu.

### `[fps]` : le compteur d'images

| Clé | Défaut | Valeurs |
|---|---|---|
| `shown` | `false` | commencer avec le compteur affiché |
| `key` | `"F11"` | la touche qui l'affiche et le masque ; pas une touche de conduite |
| `pad_button` | `"RS"` | `"Back"` (Select), `"X"`, `"LS"`…, ou `"none"` ; pas `"Start"` |

Un bouton lié à la conduite, ou choisi pour le nitro, garde cet usage.

### `[render]` : le moteur

| Clé | Défaut | Valeurs |
|---|---|---|
| `engine` | `"opengl"` | `"opengl"` ou `"vulkan"` |
| `opengl` | `"3.3"` | `"3.3"` ou `"4.3"` |
| `hardware_rays` | `false` | Vulkan seulement, expérimental : les ombres des lampes par les unités de lancer de rayons de la carte |

### Plus près d'Open-Pod

Certains ajouts sont actifs par défaut. Pour les couper :

```toml
[fonts]
style = "original"
[boost]
enabled = false
[impacts]
enabled = false
[sounds]
enabled = false
[lighting]
enabled = false
[bloom]
enabled = false
[skies]
mode = "original"
panorama_hd = false
panorama_smooth = false
```

## Compiler

Il faut la même chose que pour [Open-Pod](https://github.com/wberger/open-pod#building) : Rust 1.92
ou plus récent, CMake, un compilateur C, libclang et les bibliothèques de développement de FFmpeg 9.
Sous Linux, il faut en plus celles d'ALSA (`libasound2-dev`). Sous Windows, `LIBCLANG_PATH` désigne le
dossier `bin` de LLVM, et `FFMPEG_DIR` une version partagée de FFmpeg avec ses en-têtes.

```sh
cargo build --release -p open-pod            # OpenGL 3.3
packaging/nitro/build-opengl.sh              # les trois programmes, dans target/nitro-opengl (Git Bash sous Windows)
cargo run --release -p nitro-pack -- --help  # l'outil des packs

cargo test --workspace                       # sans les données du jeu, les tests qui en ont besoin sont sautés
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
```

La logique de Nitro est dans `crates/open-pod-nitro`, l'outil des packs dans `apps/nitro-pack` et la
couche Vulkan dans `crates/open-pod-raylib-wgpu`. Le reste suit
[l'organisation d'Open-Pod](https://github.com/wberger/open-pod#layout), pour intégrer facilement ses
nouvelles versions. Les branches de travail partent de `develop`.

Un push sur `main` lance les contrôles, construit les paquets et publie une version, numérotée
d'après celle d'Open-Pod : `1.3.0-nitro.1`, `1.3.0-nitro.2`… Le paquet macOS s'ajoute ensuite, une
fois ses propres contrôles passés. Un changement de documentation seul ne publie rien.

## Documentation

- [`packaging/nitro/readme.txt`](packaging/nitro/readme.txt) : le mode d'emploi du joueur
- [`docs/nitro/`](docs/nitro/) : un document par fonction, avec ses limites
- [`ROADMAP-NITRO.md`](ROADMAP-NITRO.md) et [`NITRO-PROGRESS.md`](NITRO-PROGRESS.md) : la feuille de
  route et le journal de développement

## Ce qu'on peut faire avec un pack personnel

Voitures et ciels refaits sur mon PC avec Qwen-Image, décors agrandis avec Real-ESRGAN. **Ces
textures ne sont pas distribuées** : Nitro permet de charger les vôtres. Voyez comment faire des
[packs de textures](docs/nitro/hd-texture-packs.md) et des [packs de ciels](docs/nitro/skies.md).

<img src="screenshots/nitro-pack-pompeii.jpg" alt="Une voiture crème et orange sur POMPEII, sous un grand ciel bleu aux nuages blancs">

<img src="screenshots/nitro-pack-alderon.jpg" alt="Une voiture sombre aux larges roues arrière sur la route bleue d'ALDERON, sous un ciel rouge profond">

<img src="screenshots/nitro-pack-city.jpg" alt="Deux voitures se touchent dans une gerbe d'étincelles sur CITY, sous un ciel orange flamboyant">

## Licence et crédits

GPL-3.0 ou ultérieure, comme Open-Pod ; voir [LICENSE](LICENSE) et [NOTICE](NOTICE).

- **[Open-Pod](https://github.com/wberger/open-pod)**, copyright (C) 2026 Wolfgang Berger : le jeu sur
  lequel Nitro est construit.
- **Saira** (SIL Open Font License), **Real-ESRGAN** et **ncnn**, **FFmpeg**, **raylib** et les crates
  Rust : leurs licences sont dans [NOTICE](NOTICE).
- *POD* et ses données appartiennent à leurs ayants droit. Utilisez votre propre copie, et ne partagez
  pas de packs faits à partir de ses images.
