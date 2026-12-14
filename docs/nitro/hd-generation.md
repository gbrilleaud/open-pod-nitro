# Textures HD fabriquées par le jeu (`[textures.generate]`)

Statut (14/12/2026, branche `feature/nitro-hd-generate`) : **implémenté, testé, essayé en jeu**
sur Beltane avec AV1 et deux adversaires (BAKAR, DOPPLE), Windows 11, RTX 5070, POD Gold GOG
(fichiers 3dfx). Désactivé par défaut.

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
- **Avec un pack** : un `pack` réglé dans `[textures]` garde ses pages (il est servi en premier) ;
  le cache ne fabrique que les pages qu'il n'a pas.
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

Sans `tool`, l'outil est cherché à côté du programme du jeu, puis dans son sous-dossier
`realesrgan`. Les réglages du relief (`relief`, `parallax`, `cavity`, `shine`) restent ceux de
`[textures]`.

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

## Licences, si l'outil est un jour fourni avec les releases (question ouverte)

Aujourd'hui l'outil n'est **ni versionné ni distribué** : le joueur l'installe (build officiel
`realesrgan-ncnn-vulkan-20220424-windows.zip`, lien dans le README de
`xinntao/Real-ESRGAN-ncnn-vulkan`). Vérifié sur les dépôts le 14/12/2026 :

| Composant | Licence | À fournir avec le binaire |
| --- | --- | --- |
| `realesrgan-ncnn-vulkan` (Xintao Wang, 2021) | MIT | son `LICENSE`, qui contient aussi le MIT de realsr-ncnn-vulkan (nihui, 2019) |
| ncnn (Tencent, 2017), lié dans le programme | BSD-3-Clause, avec parties zlib et BSD-2 | `LICENSE.txt` de ncnn (avis et clauses reproduits dans la documentation) |
| libwebp, stb, dirent (cités par le README de l'outil) | BSD / domaine public-MIT / MIT (non vérifiés ici) | leurs avis |
| Modèles `realesrgan-x4plus` (`.param`/`.bin`) | **non établie** : le dépôt Real-ESRGAN est BSD-3-Clause pour le code, sans mention pour les poids | à confirmer auprès de l'auteur avant toute redistribution |
| `vcomp140.dll` (OpenMP de Microsoft) | redistribuable Visual C++, sous réserve de la liste REDIST | à vérifier ; ou exiger le « Visual C++ Redistributable » |
| `vcomp140d.dll` (version debug) | **non redistribuable** (Microsoft) | ne jamais l'inclure |

Compatibilité : MIT et BSD-3 se distribuent à côté d'un jeu GPL-3.0 (programme séparé, lancé
comme outil). La clause 3 de BSD interdit de se servir du nom de l'auteur pour promouvoir Nitro.
Il faudrait ajouter ces textes au `NOTICE` et aux scripts de packaging, pour Windows, Linux et
macOS (trois builds différents de l'outil). **Décision à prendre par Guillaume.**

## Points d'intégration (maintenance upstream)

- `crates/open-pod-nitro/src/hd_generate.rs` : tout le mécanisme (sans raylib, testé sans GPU).
- `crates/open-pod-nitro/src/config.rs` : `GenerateSettings` dans `TextureSettings`.
- `apps/nitro-pack/src/main.rs` : `assemble` utilise la recette partagée ; commande `generate`.
- `apps/game/src/nitro.rs` : `hd_pack` (plusieurs packs, génération sur un fil à part),
  `race_hd_pack`, `generation_screen`, `draw_note`.
- Cœur amont touché : `apps/game/src/race_loop.rs` (1 ligne, l'appel), `apps/game/src/menus.rs`
  (`draw_loading_note` : l'écran de chargement avec une ligne de texte).

## Limites et vérifications restantes

- Non essayé : avec les menus (écran de chargement réel et touche Échap ; testés seulement par la
  ligne sur écran noir de `--race` et l'arrêt brutal), écran partagé, réseau, Linux et macOS, une
  machine sans Vulkan (simulée par un outil absent), les fichiers Software (`bl3`).
- La première passe de Real-ESRGAN d'une machine peut prendre ~3 min de plus (préparation de ses
  shaders Vulkan, constat du lot 5) : le premier chargement paraîtra long ; Échap reste possible.
- Un arrêt brutal du jeu laisse l'outil finir seul son lot (quelques secondes) ; son dossier de
  travail est vidé au lancement suivant.
- Mêmes réserves de rendu que le pack fait à la main (chaussées floues aux traînées brillantes,
  taches lues comme des creux : voir `hd-texture-packs.md`, lot 5) : la recette est la même.
- Pas encore de génération en tâche de fond pendant les menus, ni de bouton « Générer les
  textures HD » dans les options (le menu des options appartient au lot des menus en cours) ;
  `nitro-pack generate --all` en tient lieu.
- Le cache grossit avec les pistes jouées (~900 Mo pour tout le jeu, ~1,9 Go de plus avec
  Platinum) ; rien ne le purge.
