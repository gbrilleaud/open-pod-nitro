# Textures HD fabriquées par le jeu (`[textures.generate]`)

Statut (14/12/2026, branche `feature/nitro-hd-generate`) : **implémenté, testé, essayé en jeu**
sur Beltane avec AV1 et deux adversaires (BAKAR, DOPPLE), Windows 11, RTX 5070, POD Gold GOG
(fichiers 3dfx). Désactivé par défaut. Deuxième lot du même jour, sur décision de Guillaume :
outil livré dans les paquets, génération en tâche de fond pendant les menus, bouton des options,
priorité page par page du pack fait main.

## Pourquoi

Les pages agrandies d'un pack HD dérivent des images d'Ubisoft : elles ne peuvent aller ni dans
le dépôt ni dans une release. Le jeu les fabrique donc lui-même, sur la machine du joueur, à
partir de **sa** copie de POD, avec un agrandisseur que le joueur fournit. Nitro ne distribue
que le code (la recette). Les pistes et voitures ajoutées par le joueur (POD Platinum compris)
sont prises automatiquement : le cache est indexé par l'empreinte de chaque page, pas par une
liste fixe.

## Fonctionnement

- **Quand** : au chargement d'une course, sur l'écran de chargement, pour la piste (route et
  décors) et les voitures affichées (joueurs et adversaires ; pas les fantômes). Une ligne
  indique l'avancement (`Textures HD 5 / 11 (45 %) Esc`). **Échap** (ou la fermeture de la
  fenêtre) arrête : la course démarre avec ce qui est prêt, le reste sera fait à la course
  suivante. Sans les menus (`--race`), un écran noir porte la même ligne.
- **Jamais pendant la course** : tout est fait avant le premier pas de simulation ; le rendu
  n'attend rien en course. La simulation, les replays et le réseau ne sont pas touchés (seuls
  les atlas envoyés à la carte graphique changent ; en réseau, chaque machine fait les siens).
- **Cache** : `<dossier de sauvegarde>/hd-cache/<modèle>-r<recette>/`, un pack ordinaire
  (`pack.toml` + `pages/<empreinte>_x<échelle>.png`, `_n` normales et hauteur, `_r` rugosité),
  une image par page différente du jeu, partagée par tous les chapitres qui la portent (les 22
  `lepano`). Changer de modèle ou de recette donne un autre dossier, jamais un mélange. Le
  dossier peut être supprimé : le jeu le refait. Un `LISEZMOI.txt` rappelle de ne pas le publier.
- **Reprise** : les pages sont faites par lots de 12 ; chaque lot écrit ses images (fichier
  temporaire renommé, la couleur en dernier) puis le manifeste (même principe) avant le suivant.
  Une interruption, même brutale, perd au plus un lot ; une image à moitié écrite est refaite.
- **Recette** : celle de `nitro-pack assemble`, désormais partagée (`hd_generate::page_pictures`) :
  pistes ×4 en une passe de Real-ESRGAN ; voitures ×8 en deux passes ×4 réduites de moitié
  (Lanczos 3, en Rust : plus besoin de FFmpeg) ; couleur clé rétablie, normales et hauteur tirées
  du détail, rugosité devinée de la couleur, calculées en Rust en parallèle.
- **Pendant les menus** : avec `enabled = true`, une génération de tout le jeu (toutes les pistes
  et voitures des fichiers du style graphique choisi) démarre seule, sur un fil à part, dès que
  les menus s'affichent ; les menus ne l'attendent jamais. Au départ d'une course, elle s'arrête
  (ce qui est fait reste) : l'écran de chargement fait ce qui manque à la piste et aux voitures
  de la course, puis la génération reprend au retour dans les menus. Elle s'arrête aussi à la
  fermeture du jeu, sans laisser l'outil tourner.
- **Bouton des options** : *Options → Graphismes*, en bas à gauche, à gauche de RETOUR. Il
  affiche l'état : `GENERER LES TEXTURES HD`, `TEXTURES HD 42 % (ARRETER)`,
  `TEXTURES HD 42 % (REPRENDRE)`, `TEXTURES HD PRETES`, `TEXTURES HD, OUTIL ABSENT` (en anglais
  hors français : `MAKE THE HD TEXTURES`, `HD TEXTURES 42 % (STOP)`…). Appuyer lance la
  génération de tout le jeu, ou l'arrête si elle tourne (elle ne repart alors plus seule pendant
  cette partie ; un nouvel appui la reprend). S'il était désactivé, l'appui active
  `[textures.generate] enabled = true` dans `nitro.toml` (le reste du fichier est gardé tel quel)
  et pour la partie en cours. Après un échec de l'outil, l'appui le recherche à nouveau.
- **Avec un pack fait main** : un `pack` réglé dans `[textures]` prime **page par page** sur le
  cache (`texture_pack::layered_hd_atlas`, test `an_earlier_pack_keeps_its_pages_over_a_later_one`) :
  ses pages restent, le cache remplit les autres pages du même chapitre et ne fabrique que
  celles-là. Si le pack fait main a une autre échelle pour un chapitre, les pages du cache de ce
  chapitre sont laissées de côté.
- **Repli** : outil ou modèle introuvable, échec de l'outil (pas de carte ou de pilote Vulkan),
  image inattendue : un avertissement clair dans le journal, la course garde les textures du jeu
  pour ce qui manque, et l'outil n'est plus relancé jusqu'à la fin de la partie.

## Réglages (`nitro.toml`, dossier de sauvegarde)

```toml
[textures.generate]
enabled = true                      # désactivé par défaut
tool = "C:/outils/realesrgan"       # le programme realesrgan-ncnn-vulkan, ou son dossier
model = "realesrgan-x4plus"         # défaut ; cherché dans le dossier models à côté du programme
cache = "hd-cache"                  # défaut ; absolu ou relatif au dossier de sauvegarde
gpu = 0                             # facultatif : la carte graphique, numérotée par l'outil
```

L'outil est cherché d'abord à l'endroit indiqué par `tool` (s'il y est), puis à côté du
programme du jeu, puis dans son sous-dossier `realesrgan` (là où les paquets le livrent). Les
réglages du relief (`relief`, `parallax`, `cavity`, `shine`) restent ceux de `[textures]`.

Pour tout préparer d'avance (hors jeu) :

```sh
nitro-pack generate --all --cache <dossier de sauvegarde>/hd-cache --tool <dossier de l'outil>
nitro-pack generate --track BELTANE --car AV1,ARAKN --cache …
```

## Mesures (RTX 5070, binaire release)

| Essai | Résultat |
| --- | --- |
| 1er lancement, Beltane + AV1, BAKAR, DOPPLE (5 pages de route, 6 de voitures) | 11 images en **23,2 s** (15,1 s à un autre essai), course complète 38 s au lieu de 14 s |
| 2e lancement, même course | rien à faire ; course 14,8 s contre 14,0 s sans HD (lecture du cache) |
| Arrêt brutal du jeu pendant la génération, puis relance | 5 images gardées (1er lot), les 6 autres faites au lancement suivant |
| `tool` vers un fichier absent | avertissement, aucun fichier écrit, course aux textures d'origine |
| Cache de cette course | 33 Mo |

Les pages de route produites sont **identiques octet pour octet** à celles du pack fait à la
main (`nitro-work/packs/pod-hd`) ; les pages de voiture en diffèrent à peine (PSNR ≈ 60 dB : seule
la réduction de moitié, maison au lieu de FFmpeg). Captures (non versionnées) :
`pod-fork/nitro-captures/hd-gen-beltane.png` (sans HD à gauche, générée à droite),
`hd-gen-run1.png`, `hd-gen-run2.png`, `hd-gen-resumed.png`, `hd-gen-notool.png`, `hd-gen-off.png`.

Estimation pour tout le jeu, d'après le lot 5 : ~263 pages en ~10 min sur cette carte.

## Moteur d'agrandissement : choix

**(a) Piloter `realesrgan-ncnn-vulkan` — retenu et implémenté.** Programme portable (Windows,
Linux, macOS), sur toute carte Vulkan, aucune dépendance Rust ajoutée. Nitro le lance
(`std::process`), sans fenêtre console, journal dans le dossier de travail, arrêt propre sur
Échap. Le trait `hd_generate::Upscaler` isole l'outil (un faux agrandisseur sert aux tests).

**(b) Bibliothèque intégrée — proposée, non faite.** Deux voies :

- liaisons ncnn en Rust : compiler ncnn (C++) avec Vulkan et glslang dans la chaîne Cargo,
  sur les trois plateformes de la CI : lourd, fragile, beaucoup de code tiers ;
- `ort` (ONNX Runtime) avec DirectML/CUDA/CoreML : grosse bibliothèque native téléchargée à la
  compilation, accélération différente par plateforme, et modèles à convertir en ONNX.

Gain réel : pas d'exécutable à côté du jeu. Coût : une nouvelle grosse dépendance native, que
`CLAUDE.md` réserve à l'accord de Guillaume. Recommandation : garder (a) ; ne reconsidérer (b)
que si la redistribution de l'outil pose problème.

## Outil livré dans les paquets (décision de Guillaume, 14/12/2026)

L'outil n'est **jamais versionné** : les scripts de packaging le copient, au moment de la
construction, depuis le build officiel décompressé pour la plateforme du paquet
(`realesrgan-ncnn-vulkan-20220424-windows.zip`, `-ubuntu.zip`, `-macos.zip`, release v0.2.5.0 de
`xinntao/Real-ESRGAN`), désigné par une variable d'environnement :

```sh
NITRO_REALESRGAN_DIR=/chemin/realesrgan-ncnn-vulkan-20220424-windows packaging/windows/build.sh
# NITRO_REALESRGAN_MODEL=realesrgan-x4plus (défaut) ; NITRO_REALESRGAN_REQUIRED=1 : erreur si absent
```

| Paquet | Outil | Licences |
| --- | --- | --- |
| Windows (`packaging/windows/build.sh`) | `open-pod/realesrgan/` : `realesrgan-ncnn-vulkan.exe`, `vcomp140.dll`, `models/realesrgan-x4plus.{param,bin}` | `open-pod/licenses/realesrgan/` |
| AppImage et archive Linux (`packaging/appimage/build.sh`) | `usr/bin/realesrgan/` (archive : `open-pod/realesrgan/`) | `usr/share/licenses/realesrgan/` (archive : `licenses/realesrgan/`) |
| macOS (`packaging/macos/build.sh`) | `Contents/MacOS/realesrgan/`, signé ad hoc avec le reste | `Contents/Resources/licenses/realesrgan/` |

Fonction commune : `packaging/realesrgan/ship.sh` (`ship_realesrgan`) ; seul le modèle utilisé est
copié (33 Mo). Sans `NITRO_REALESRGAN_DIR`, le paquet est construit sans l'outil (avertissement) ;
le jeu garde alors ses textures sauf si le joueur en apporte un. Licences versionnées dans
`packaging/realesrgan/licenses/` et résumées dans `NOTICE` :

| Composant | Licence | Fichier |
| --- | --- | --- |
| `realesrgan-ncnn-vulkan` (Xintao Wang, 2021), avec realsr-ncnn-vulkan (nihui, 2019) | MIT ×2 | `realesrgan-ncnn-vulkan.txt` (texte du dépôt) |
| ncnn (Tencent, 2017), lié dans le programme | BSD-3-Clause, parties zlib et BSD-2 | `ncnn.txt` (texte du dépôt) |
| Real-ESRGAN et le modèle `realesrgan-x4plus` | BSD-3-Clause pour le code ; **licence des poids non établie** (aucune mention dans le dépôt), supposée la même, à confirmer auprès de l'auteur (Guillaume en a connaissance) | `Real-ESRGAN.txt` |
| `vcomp140.dll` (OpenMP de Microsoft) | code distribuable de Visual Studio : présent sur ce poste dans `VC\Redist\MSVC\14.44.35112\x64\Microsoft.VC143.OpenMP`, que la page de redistribution de VS 2022 autorise (tout `VC\redist` sauf `debug_nonredist`) | `README.txt` |
| `vcomp140d.dll` (OpenMP debug) | **non redistribuable** (dans `debug_nonredist`) : jamais copiée | — |

La copie de `vcomp140.dll` vient du zip officiel (le script Windows tourne sous Linux, sans
Visual Studio) ; c'est le même runtime redistribuable. Non vérifié : les licences de libwebp,
stb et dirent que cite le README de l'outil (BSD et MIT selon leurs dépôts, non relues) ; les
builds Linux et macOS de l'outil (non essayés : seul Windows l'a été). Les scripts de packaging
n'ont pas été exécutés (Linux/macOS, MinGW) : seule la fonction `ship_realesrgan` a été essayée
sur ce poste avec le build Windows, et le jeu lancé depuis le dossier qu'elle produit trouve
l'outil sans réglage.

Compatibilité : MIT et BSD-3 se distribuent à côté d'un jeu GPL-3.0 (programme séparé, lancé
comme outil). La clause 3 de BSD interdit de se servir du nom des auteurs pour promouvoir Nitro.

## Points d'intégration (maintenance upstream)

- `crates/open-pod-nitro/src/hd_generate.rs` : tout le mécanisme (sans raylib, testé sans GPU).
- `crates/open-pod-nitro/src/config.rs` : `GenerateSettings` dans `TextureSettings`.
- `apps/nitro-pack/src/main.rs` : `assemble` utilise la recette partagée ; commande `generate`.
- `crates/open-pod-nitro/src/texture_pack.rs` : `layered_hd_atlas`, `layered_track_hd_atlases`
  (plusieurs packs page par page ; `hd_atlas` en est le cas d'un seul pack).
- `apps/game/src/nitro.rs` : `hd_pack` (packs empilés, génération sur un fil à part),
  `race_hd_pack`, `generation_screen`, `draw_note`, recherche de l'outil.
- `apps/game/src/nitro_background.rs` : la génération des menus et le bouton.
- `packaging/realesrgan/` : licences et `ship.sh` ; une ligne par script de packaging.
- Cœur amont touché : `apps/game/src/race_loop.rs` (1 ligne, l'appel), `apps/game/src/menus.rs`
  (`draw_loading_note`, et une ligne par image des menus : `nitro_background::menu_frame`),
  `apps/game/src/main.rs` (3 lignes), `crates/open-pod-menu/src/graphics.rs` (le bouton : une
  option de plus, cachée tant que le jeu ne lui donne pas de texte, `FrontEnd::set_hd_label`,
  `FrontEnd::take_hd_press` ; l'écran d'open-pod est inchangé sans Nitro).

## Limites et vérifications restantes

- Essayé en jeu : génération seule pendant les menus (263 images à faire pour tout le jeu, reprise
  au lancement suivant : 239 restantes), outil trouvé dans `realesrgan/` à côté de l'exécutable,
  bouton affiché et à jour (captures `hd-gen-options.png`, outil absent, et
  `hd-gen-options-running.png`, génération en cours).
- Non essayé en jeu (aucune saisie automatique possible ici) : l'appui sur le bouton (couvert par
  le test des menus et celui de l'écriture de `nitro.toml`), une course lancée depuis les menus
  pendant la génération, l'écran de chargement réel avec Échap ; écran partagé, réseau, Linux et
  macOS, une machine sans Vulkan (simulée par un outil absent), les fichiers Software (`bl3`).
- La première passe de Real-ESRGAN d'une machine peut prendre ~3 min de plus (préparation de ses
  shaders Vulkan, constat du lot 5) : le premier chargement paraîtra long ; Échap reste possible.
- Un arrêt brutal du jeu laisse l'outil finir seul son lot (quelques secondes) ; son dossier de
  travail est vidé au lancement suivant.
- Mêmes réserves de rendu que le pack fait à la main (chaussées floues aux traînées brillantes,
  taches lues comme des creux : voir `hd-texture-packs.md`, lot 5) : la recette est la même.
- La génération des menus suit le style graphique au moment où elle démarre ; changer de style
  ne la relance qu'après la fin ou un arrêt.
- Le cache grossit avec les pistes jouées (~900 Mo pour tout le jeu, ~1,9 Go de plus avec
  Platinum) ; rien ne le purge.
