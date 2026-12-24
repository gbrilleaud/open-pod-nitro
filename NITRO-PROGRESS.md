# Open-Pod Nitro — Journal de développement et point de reprise

Ce fichier trace l'avancement des lots Nitro, les tests réellement exécutés, les limites et
les reprises entre sessions. Règles permanentes : `CLAUDE.md`. Périmètre fonctionnel :
`ROADMAP-NITRO.md`.

Légende des statuts : **implémenté** (code écrit), **testé** (tests automatiques exécutés et
verts), **non testé** (écrit mais pas exécuté), **bloqué** (en attente d'une décision ou d'un
outil).

---

## 1. État des lieux (session du 13 décembre 2026)

### Dépôt et branches

| Référence | Révision | Remarque |
| --- | --- | --- |
| `upstream/main` | `b4ab0cb` (Version 1.2.6) | révision upstream de départ |
| `origin/upstream-sync` | `b4ab0cb` | miroir strict, conforme |
| `origin/develop`, `origin/recette`, `origin/main` | `b4ab0cb` | aucun commit Nitro à l'origine |
| `upstream/develop` | `b4ab0cb` | |
| `upstream/oem-adapter` | `859839b` | branche amont non suivie par Nitro (adaptation OEM) |

- Remotes vérifiés : `origin` = `gbrilleaud/open-pod-nitro`, `upstream` = `wberger/open-pod`.
- Arbre de travail initial propre sur `develop`, hormis `CLAUDE.md` et `ROADMAP-NITRO.md` non
  suivis (déposés par Guillaume, versionnés tels quels dans le lot socle).

### Architecture constatée

Workspace Cargo (Rust 2024, `rust-version` 1.92, CI en 1.99.1), 15 crates et 3 applications
(voir la section *Layout* du README). Frontières utiles pour Nitro :

- `open-pod-physics` : simulation à pas fixe, bit à bit avec l'original, sans dépendance
  graphique. Testable sans données.
- `open-pod-mesh` : géométrie et atlas de textures indépendants du rendu. Testable sans GPU.
- `open-pod-hud`, `open-pod-frame`, `open-pod-menu` : HUD et menus sous forme de listes de
  tracés, testables sans GPU.
- `open-pod-input` : liaisons touches/manettes et `controls.toml`.
- `open-pod-render` : seul adaptateur raylib (GPU, shaders, caméras).
- `apps/game`, `apps/car-viewer`, `apps/track-viewer` : binaires raylib.

### CI héritée (`.github/workflows`)

- `ci.yml` : sur tout push hors `main` et sur PR — fmt, clippy `-D warnings`, tests Linux,
  tests Windows (compilés en MinGW), macOS, `cargo deny`.
- `release.yml` : **sur push vers `main`**, construit les paquets et crée une release GitHub
  taguée `v<version>` avec le titre « open-pod ». Risque : toute promotion vers `origin/main`
  publierait une release Nitro sous le nom open-pod. À adapter dans un lot dédié avant la
  première promotion en `main` (non fait, hors jalon Beltane).

### Baseline de compilation et de tests (Windows 11, MSVC, rustc 1.99.1)

| Contrôle | Résultat |
| --- | --- |
| `cargo fmt --all --check` | OK |
| `cargo test` sur les 12 crates sans dépendance native, sans données | **696 réussis, 0 échec** |
| idem avec `OPEN_POD_DATA_DIR` = POD Gold GOG (FR, 3dfx seul) | 678 réussis, **18 échecs environnementaux** (voir ci-dessous) |
| `open-pod-render`, `open-pod-video`, `apps/*` | non compilables au départ (blocage B1, levé le 13/12/2026) |
| `cargo clippy` | non exécuté sur le workspace complet au départ (même blocage) |

Les 18 échecs avec données réelles sont attendus pour cette copie du jeu : la copie GOG
française ne contient que les fichiers 3dfx (`.BL4`, `.BV4`, `CHROME.CH4`) ; les tests exigent
aussi la variante Software (`.BL3`, `.BV3`, `CHROME.CH3`, 143 fichiers PBDF au lieu de 79) et
les textes anglais (`RACE RESULTS`, `RANKING`, `Player 1`). Aucune des copies trouvées sur le
poste ne contient la variante Software.

### Blocages

- **B1 — chaîne native Windows incomplète — levé le 13/12/2026.** `raylib-sys` et
  `ffmpeg-sys-next` exécutent `bindgen` (exige `libclang.dll`) et `ffmpeg-sys-next` exige les
  en-têtes et bibliothèques d'import FFmpeg 9.1. Avec l'accord de Guillaume, installés par
  winget : `LLVM.LLVM` 23.1.7 (`C:/Program Files/LLVM`) et `Gyan.FFmpeg.Shared` 9.1 (build
  « full shared », GPL, avec `.lib` MSVC ; sert uniquement à compiler et tester sur ce poste,
  jamais redistribué — les paquets restent construits par `packaging/ffmpeg.sh`, LGPL).
  Variables pour compiler (non persistées dans le système) :
  `LIBCLANG_PATH=C:/Program Files/LLVM/bin`,
  `FFMPEG_DIR=%LOCALAPPDATA%/Microsoft/WinGet/Packages/Gyan.FFmpeg.Shared_…/ffmpeg-9.1-full_build-shared`,
  et dans `PATH` : le `bin` de cmake de Visual Studio
  (`Common7/IDE/CommonExtensions/Microsoft/CMake/CMake/bin`) et le `bin` de FFmpeg (DLL pour
  les tests). En debug, l'éditeur de liens MSVC signale `LNK4098 MSVCRTD` pour raylib
  (avertissement de l'éditeur de liens, sans effet sur les tests, non bloquant pour clippy).

---

## 2. Plan du jalon Beltane

Décomposition du premier jalon de `ROADMAP-NITRO.md` (tronçon de piste HD, voiture HD avec
relief, nitro de rattrapage solo) en lots, dans l'ordre de dépendance. Branches empilées :
chaque branche part de la précédente ; les fusionner dans `develop` dans cet ordre.

| Lot | Branche | Contenu | Statut |
| --- | --- | --- | --- |
| 0 | `feature/nitro-socle` | CLAUDE.md, ROADMAP-NITRO.md, ce journal | **terminé** |
| 1 | `feature/nitro-boost` | nitro de rattrapage solo : logique, crochet physique, touche, jauge, `nitro.toml` | logique **testée** ; intégration jeu **compilée** (clippy OK), **pas encore essayée en jeu** |
| 2 | `feature/nitro-hd-pack` | pack de textures externe : manifeste, composition d'atlas HD/normales, outil `nitro-pack` (export des pages d'origine, tunnel, pack de test) | **terminé et testé** (partie hors rendu) |
| 3 | `feature/nitro-hd-render` (sur `feature/nitro-particles`) | rendu : pack HD chargé via `nitro.toml` `[textures]`, mipmaps + anisotrope, shader de relief (`#define RELIEF`), comparaison 3 versions par captures | **implémenté, testé, vu en jeu** ; manque de vrais matériaux HD (décision Guillaume) |
| 4 | `feature/nitro-hd-render` | voiture HD : pack de la voiture (`nitro-pack --car`, Real-ESRGAN), atlas HD et relief dans `GpuScene`, dégâts couverts par les mêmes pages | **implémenté, testé, vu en jeu** (AV1) ; salissure séparée, chrome, menu et visionneuse non faits |

| CI | `feature/nitro-ci` (depuis `develop`, indépendante) | `release.yml` déclenché à la main seulement (`workflow_dispatch`, depuis `main`), titre « Open-Pod Nitro » ; `ci.yml` vérifie aussi les push sur `main` | **fait**, non exécuté (rien n'est poussé) |
| 1 bis | `feature/nitro-particles` (sur `feature/nitro-hd-pack`) | effet visuel du nitro, variante C « postcombustion » choisie par Guillaume : moteur de particules partagé (futurs étincelles/débris), flamme + fumée à l'échappement | **implémenté, testé, vu en jeu sur capture** ; réglage fin à valider par Guillaume |

| Polices | `feature/nitro-fonts` (sur `feature/nitro-hd-render`) | textes des menus et du HUD : variante D « police vectorielle » (Saira Semi Condensed, OFL) choisie par Guillaume le 14/12/2026, `nitro.toml` `[fonts]` | **implémenté, testé, vu en jeu sur captures** ; désactivé par défaut |

| Manette | `feature/nitro-gamepad` (sur `feature/nitro-essai`) | bouton de manette du nitro : `nitro.toml` `[boost] pad_button`, B par défaut (noms Xbox de `controls.toml`, `"none"` pour aucun, Back/Start refusés), toute manette connectée sauf si le bouton y est lié à la conduite | **implémenté, testé** (analyse du réglage, règle de conflit) ; **pas essayé sur une vraie manette** (aucune branchée pendant la session) |

Choix de B : aucune commande de conduite n'est liée à la manette par défaut ; B est le bouton
que le pouce droit atteint sans lâcher RT (accélérateur habituel), et le moins exposé à une
liaison de conduite (un joueur qui reproduit les rapports A / Z du clavier les met sur A / X ou
sur LB / RB). Back et Start sont pris par la course (caméra, pause). Si le joueur lie quand même
B à la conduite, la conduite garde le bouton (journal en niveau debug).

Vérifié le 14/12/2026 : fmt OK ; clippy `-D warnings` OK (workspace) ; `cargo test --workspace`
sans données 957 réussis, 0 échec ; avec données 939 réussis, 18 échecs (ceux de la baseline).
Course Beltane/AV1 lancée avec une manette Xbox 360 branchée : le jeu la détecte
(« gamepad …#1: Contrôleur XBOX 360 pour Windows ») et annonce « nitro on Space and pad B ».
**Non vérifié** : un appui réel sur B en course (aucun humain pour appuyer pendant la session) ;
le journal écrit « Nitro: pad B pressed » à chaque appui pris en compte, pour l'essai manuel.

Hors jalon, noté pour plus tard : variante « vitesse de
pointe après dégâts », étincelles et débris des chocs (roadmap §3, sur le même moteur de
particules).

### Lot 1 — nitro de rattrapage

Documentation : `docs/nitro/catch-up-nitro.md` (comportement, réglages, points d'intégration,
déterminisme, scénarios de validation manuelle).

Commits : `96be625` (crate `open-pod-nitro`, crochet physique, tests), `5970f64` (intégration
jeu, `Hud::damage_place`, `layout_placement`).

Tests exécutés le 13/12/2026 :

| Commande | Résultat |
| --- | --- |
| `cargo fmt --all --check` | OK |
| `cargo clippy -p open-pod-nitro -p open-pod-physics -p open-pod-hud -p open-pod-input --all-targets -- -D warnings` | OK, aucun avertissement |
| `cargo test` sur les 13 crates compilables (12 amont + `open-pod-nitro`), sans données | **716 réussis, 0 échec** |
| idem avec `OPEN_POD_DATA_DIR` (GOG FR, 3dfx) | 698 réussis, 18 échecs : **exactement les 18 de la baseline** (environnement) |
| traces bit à bit `original_trace`, `collisions`, `objects` avec données | vertes |
| `open-pod-physics --test nitro` (données) | AV1/BELTANE 125,0 → 136,6 km/h après 3 s avec +50 % |
| `open-pod-nitro --test beltane` (données) | +7 m en 4 s ; voiture intacte identique au bit près |

Après levée de B1 (13/12/2026), sur `feature/nitro-hd-pack` (contient les lots 1 et 2) :

| Commande | Résultat |
| --- | --- |
| `cargo clippy --workspace --all-targets -- -D warnings` | OK, aucun avertissement (le code d'intégration du lot 1 compile sans retouche) |
| `cargo test --workspace` sans données | **901 réussis, 0 échec** |
| idem avec `OPEN_POD_DATA_DIR` (GOG FR, 3dfx) | 883 réussis, 18 échecs : **les 18 de la baseline** |

Non testé : essai en jeu du nitro (touche, jauge, gain) — validation manuelle à faire.

### Lot 2 — packs de textures HD (partie hors rendu)

Documentation : `docs/nitro/hd-texture-packs.md` (format, outil, trois versions à comparer,
conception du rendu du lot 3).

Commit : `af6900a`. Nouvelle dépendance : `png` 0.18 (MIT/Apache-2.0, Rust pur ; entraîne
`flate2`, `fdeflate`, `miniz_oxide`, `crc32fast`, `bitflags`, toutes sous licences admises par
`deny.toml`). `cargo deny` n'a pas été exécuté (outil absent du poste).

Tests exécutés le 13/12/2026 :

| Commande | Résultat |
| --- | --- |
| `cargo test -p open-pod-nitro` sans données | 24 tests unitaires réussis |
| idem avec données | + 2 tests Beltane réussis (dont composition d'un atlas HD réel de `N_BELTAN`) |
| `cargo clippy -p open-pod-nitro -p nitro-pack --all-targets -- -D warnings` | OK |
| `nitro-pack chapters / tunnel / export / reference` sur Beltane (BL4) | OK : 5 pages 256², secteurs du tunnel 0, 6, 7, 69, 78 ; carte de normales de test vérifiée visuellement |

Ressources : aucune ressource HD définitive. Le pack de test est dérivé localement des
données du jeu (non versionné, non redistribuable). Les packs libres de la roadmap n'ont pas
été téléchargés (accord requis).

---

## 3. Point de reprise

- Branche courante : `feature/nitro-hd-pack`, empilée sur `feature/nitro-boost`, elle-même sur
  `feature/nitro-socle` (depuis `develop` à `b4ab0cb`). Rien n'est poussé sur `origin`.
- Commits Nitro : `841b2a3` (socle), `96be625` + `5970f64` + `04f129c` (nitro), `af6900a` +
  le commit de documentation du lot 2.
- Pour les tests avec données sur ce poste :
  `OPEN_POD_DATA_DIR="H:/GOG Games/POD GOLD/DATA" cargo test -p <crate>`.
- B1 levé (voir §1). Environnement de compilation : variables `LIBCLANG_PATH`, `FFMPEG_DIR`
  et `PATH` décrites dans B1.
- Effet du nitro : variante C retenue et implémentée (branche `feature/nitro-particles`).
  Workspace au 13/12/2026 sur cette branche : fmt OK, clippy `-D warnings` OK, tests 908
  réussis sans données ; avec données 890 réussis et les 18 échecs de la baseline. Captures
  en jeu dans le dossier temporaire de session (non versionnées : images du jeu).
- Suite, dans l'ordre :
  1. validation manuelle du nitro (`docs/nitro/catch-up-nitro.md`) ;
  2. retour de Guillaume sur l'allure de la flamme et de la fumée en jeu ;
  3 bis. pack HD Real-ESRGAN (14/12/2026, `feature/nitro-hd-render`) : outil local hors dépôt
     (`pod-fork/tools/realesrgan`), `nitro-pack assemble` (couleur clé, normales du détail),
     lumière du relief au-dessus de l'œil ; workspace OK, 912 tests sans données, avec données
     894 + 18 échecs de la baseline. Pack et captures hors dépôt (`pod-fork/nitro-work`,
     `pod-fork/nitro-captures`). Suite : voiture HD (lot 4) par la même chaîne ;
  3. lot 3 fait (14/12/2026) : workspace fmt/clippy OK, 910 tests sans données ; avec
     données 892 + les 18 échecs de la baseline. Suite : matériaux HD réels (décision et
     éventuelles dépenses : Guillaume), touche de bascule en course, visionneuse ;
  4 bis. relief v2 (14/12/2026) : parallaxe, creux, reflets dans le shader de relief ; voiture
     ×8 (Real-ESRGAN en deux passes) ; `car-viewer --pack` ; réglages `parallax`, `cavity`,
     `shine` ; workspace OK, 915 tests sans données, avec données 897 + 18 échecs de la
     baseline. Pack de travail : `pod-fork/nitro-work/packs/beltane-hd2` (hors dépôt).
  5. lot 5, pack HD de tout le jeu (14/12/2026, `feature/nitro-hd-all` sur
     `feature/nitro-hd-render`) : `nitro-pack catalog` (55 chapitres différents, 263 pages),
     `--atlas K` pour `export`/`assemble`, empreinte `hash` par page dans le pack (homonymes ;
     aucune collision réelle dans POD Gold), pack complet hors dépôt
     `pod-fork/nitro-work/packs/pod-hd` (754 s, 922 Mo), scripts `pod-fork/nitro-work/hd-all`,
     captures `pod-fork/nitro-captures/pod-hd`. Workspace fmt/clippy OK ; 918 tests sans
     données, avec données 900 + les 18 échecs de la baseline. À revoir : chaussées floues
     (traînées brillantes inventées), peintures tachées lues comme des creux (voir
     `docs/nitro/hd-texture-packs.md`, lot 5) ;
  6. pistes et voitures de POD « Platinum » (14/12/2026, `feature/nitro-platinum` sur
     `feature/nitro-hd-all`) : audit en lecture seule de l'installation de Guillaume
     (`docs/nitro/platinum.md`) : 45 pistes, 43 voitures, aux formats d'origine, déclarées dans
     `circuits.bin` (77) et `voiture2.bin` (51). Dossier d'essai combiné hors dépôt
     `pod-fork/nitro-work/data-platinum`. Tout se charge (menus, 90 courses de 10 s avec IA dans
     les deux sens, course complète, échange de voitures, `car-viewer`) après un correctif :
     `FixedVec3::normalize` bouclait sur un vecteur nul (quadrilatère dégénéré de `NEWSANCE`).
     Pack HD des ajouts seuls `pod-fork/nitro-work/packs/platinum-hd` (104 chapitres, 552
     entrées, 1,9 Go) et pack réuni `packs/pod-platinum-hd` (jeu + Platinum, `pack.toml` seul) ;
     homonymes (`N_BELTAN` d'ARCANE…) départagés par `hash`, vérifié en course. Captures
     `pod-fork/nitro-captures/platinum-*.png`. Workspace fmt/clippy OK ; 922 tests sans données,
     avec données GOG 904 + les 18 échecs de la baseline. Non fait : fonctions de PodKit
     (exécutable modifié), records sur pistes ajoutées non vérifiés, Linux/macOS non essayés ;
  7. polices (14/12/2026, `feature/nitro-fonts`) : variantes Real-ESRGAN, lissage par
     champ de distances et police vectorielle montrées (`pod-fork/nitro-captures/polices-*.png`) ;
     la police vectorielle est retenue par la session, sans attendre le choix de Guillaume (Saira Semi Condensed SemiBold, OFL, intégrée au
     binaire, licence copiée par les scripts de packaging) ; B et C retirées du code. Constat :
     les libellés fixes des menus sont peints dans les images d'écran, pas dans les polices
     (piste séparée : agrandir ces images). Doc `docs/nitro/fonts.md`. Workspace : fmt OK,
     clippy `-D warnings` OK, 920 tests sans données ; avec données 902 + les 18 échecs de la
     baseline. Non testé : écran partagé, écrans de records et de résultats avec la police ;
     packaging non exécuté (scripts Linux/macOS).
  8. nitro qui se sent (14/12/2026, `feature/nitro-boost-tuning` sur `feature/nitro-essai`) :
     Guillaume ne sentait pas l'accoup. Cause : +50 % de couple ne donne presque rien près de la
     vitesse de pointe. Ajouts `nitro.toml` `[boost]` : `kick_kmh` (coup de pied au
     déclenchement, 15 par défaut) et `thrust_kmh_per_s` (poussée hors moteur par les roues au
     sol, 25 par défaut) ; pendant la poussée, plus de frein moteur en marche avant (dépasse la
     vitesse de pointe). Physique : `Car::thrust_boost`, `Car::kick_boost`, `add_thrust`,
     `take_kick` ; à zéro, tick identique bit à bit. Fichier commenté
     `docs/nitro/nitro.toml.example`. Workspace fmt/clippy OK ; 930 tests sans données, avec
     données 912 + les 18 échecs de la baseline. Non fait : ressenti en jeu par Guillaume.
  9. textures HD fabriquées par le jeu (14/12/2026, `feature/nitro-hd-generate` sur
     `feature/nitro-essai`) : `[textures.generate]` dans `nitro.toml` (désactivé par défaut) ;
     au chargement d'une course, les pages de la piste et des voitures absentes du cache sont
     agrandies par `realesrgan-ncnn-vulkan` (fourni par le joueur) sur un fil à part, écran de
     chargement avec avancement, Échap pour remettre à plus tard ; cache
     `<sauvegarde>/hd-cache/<modèle>-r1` indexé par empreinte de page, repris par lots de 12 ;
     repli sur les textures d'origine sans outil. Module partagé
     `open_pod_nitro::hd_generate` (recette d'`assemble` déplacée, réduction Lanczos en Rust),
     commande `nitro-pack generate`. Essai réel Beltane + 3 voitures : 11 images en 23 s,
     cache réutilisé ensuite (+0,8 s), reprise après arrêt brutal, pages de route identiques au
     pack fait à la main. Doc `docs/nitro/hd-generation.md` (licences de l'outil, proposition
     d'intégration bibliothèque non faite). Deuxième lot (décisions de Guillaume) : outil livré
     par les scripts de packaging depuis `NITRO_REALESRGAN_DIR` (jamais versionné), licences
     MIT/BSD dans `packaging/realesrgan/licenses` et `NOTICE`, `vcomp140.dll` seul (licence des
     poids x4plus à confirmer) ; génération de tout le jeu en tâche de fond pendant les menus,
     arrêtée par une course ou la fermeture ; bouton dans Options → Graphismes ; pack fait main
     prioritaire page par page sur le cache. Workspace : fmt/clippy OK, 941 tests sans données,
     avec données 923 + les 18 échecs de la baseline. Non essayés en jeu : l'appui sur le bouton,
     une course lancée pendant la génération des menus ; scripts de packaging non exécutés ;
     texture de micro-détail de la piste (`[textures] detail`, 0 à 4, 1 par défaut ; bruit
     calculé, aucune image livrée ; `docs/nitro/hd-texture-packs.md`), vue sur captures
     `hd-detail-*.png` ;
  10. interface HD (14/12/2026, `feature/nitro-menus-hud` sur `feature/nitro-essai`) : images des
     menus (792 images distinctes des `.IMG`, repérées par empreinte) et pages de glyphes des
     polices, dont tout le cockpit du HUD (panneaux, cadrans, silhouette des dégâts), remplacées
     par un pack : `[[picture]]` / `[[glyph_page]]` dans `pack.toml`, `[interface] pack` dans
     `nitro.toml` (désactivé par défaut, à part des textures). Transparence du HUD refaite à part
     (couleurs saignées + couverture agrandie, re-seuillée, bornée au dessin : pas de halo).
     `nitro-pack interface-export` / `interface-assemble` (contrôle d'écart qui écarte les
     sorties ratées de l'agrandisseur). Deux pièges de `realesrgan-ncnn-vulkan` trouvés et
     contournés : entrée RGBA et dossier de tailles mêlées → bruit. Packs hors dépôt
     `pod-fork/nitro-work/packs/ui-hd/{anime,x4plus}` (choix du modèle laissé à Guillaume),
     captures `pod-fork/nitro-captures/ui-hd-*.png` (2560×1440). Doc
     `docs/nitro/interface-hd.md`. Workspace : fmt OK, clippy `-D warnings` OK, 936 tests
     sans données ; avec données 918 + les 18 échecs de la baseline. Non fait : tracé de la
     carte antialiasé, autres langues, Platinum, écran partagé ; validation en mouvement par
     Guillaume ;
     suite (20/12/2026) : **pack Qwen** de l'interface (cockpit, 34 fonds, 466 boutons en
     26 planches, 85 images repeints par Qwen-Image sur la base ESRGAN `anime`, couleurs
     verrouillées sur celles du jeu, écritures protégées par masques et `keep.json`).
     `nitro-pack interface-export` écrit en plus `glyph-text/` (masque des lettres du cockpit,
     `ui_pack::text_masks`, test ajouté). Pack hors dépôt `nitro-work/packs/ui-qwen/qwen`
     (777/792 images, 8/8 pages), installé dans `POD-Nitro/NITRO/INTERFACE/qwen` et pointé par
     les `nitro.toml` de POD-Nitro et POD-Nitro-rt (sauvegardes `.avant-ui-qwen`). Vu sur
     captures `nitro-captures/ui-qwen-*.png` ; à juger en mouvement par Guillaume ;
     suite (23/12/2026) : pack d'essai `qwen-texte-vectoriel` (textes de 494 images et 30 fonds effacés
     puis réécrits en Saira, sans changement de code), non installé, vu sur captures
     `nitro-captures/ui-texte-vectoriel/` ; à juger par Guillaume ;
     suite (23/12/2026) : pack `qwen-texte-uniforme` (593 images, une police, un espacement, trois
     tailles, tous les boutons), non installé, 26 menus vus sur captures
     `nitro-captures/ui-texte-uniforme/` ; à juger par Guillaume. Espacement des textes
     dynamiques : proposition dans `docs/nitro/interface-hd.md`, code non touché ;
     variante `qwen-texte-uniforme-grand` (boutons à 9,25 points au lieu de 7,5, sauf menus 32 et
     51), vue sur captures `nitro-captures/ui-texte-uniforme-grand/` ;
  11. ciels des pistes (14/12/2026, `feature/nitro-skyboxes` sur `feature/nitro-essai`) :
     étude du ciel du jeu (plan « monde » ou « centré + soleil », panorama en bande, noir
     ailleurs ; inventaire `nitro-pack skies` de 33 pistes Gold et 79 Platinum) ; entrée
     `[[sky]]` de `pack.toml` : image équirectangulaire PNG à la place du plan du ciel, par
     piste (`yaw`, `panorama`, `brightness`) ; `nitro-pack sky` calcule le ciel d'origine en
     image équirectangulaire, depuis les pages du jeu ou leur agrandissement Real-ESRGAN (page
     répétée 3 × 3 pour éviter la couture). Licences des sources vérifiées sur leurs pages
     (Poly Haven et ambientCG CC0, Solar System Scope et ESO CC BY 4.0, NASA, ESA Gaia non
     commercial ; Humus, OpenGameArt, sIBL, HDRMaps non vérifiés). Vraie HDRI essayée sur
     BELTANE (Poly Haven CC0, hors dépôt, `after/hdri-compare3.png`) : propre avec
     `panorama = false`, la bande du jeu flotte sinon. Doc
     `docs/nitro/skies.md`. Captures hors dépôt `pod-fork/nitro-work/skyboxes/{cap,after}` et
     `pod-fork/nitro-captures/ciel-*.png`. Workspace : fmt OK, clippy OK, avec données GOG 946
     réussis + les 18 échecs de la baseline. Non fait : ciel de pack dans l'aperçu des menus,
     écran partagé, dérive des nuages. Le 16/12 : `[skies] pack` dans `nitro.toml`, un pack de
     ciels seuls qui passe avant celui de `[textures]` (essayé en course sur ARCADE avec le
     ciel de Guillaume, 1408 px agrandi ×4 avec raccord circulaire) ;
  3 ter. ciel dynamique (16-17/12/2026, branche `claude/nitro-dynamic-sky-e9c622` sur
     `feature/nitro-skyboxes`, `docs/nitro/dynamic-sky.md`) : `[skies] mode` = `"original"`,
     `"pack"` (défaut, comportement d'avant) ou `"dynamic"`, et `[skies.tracks]` par piste.
     C'est un shader sans texture sur la boîte du ciel de pack : dégradé, soleil, deux couches
     de nuages qui dérivent, brume, étoiles, créatures lointaines. S'y ajoutent des événements
     (orage, émission façon *S.T.A.L.K.E.R.* avec pulsations et éclairs), fonction pure d'une
     graine et du temps de rendu : c'est le crochet de la future synchronisation en ligne,
     documenté, non implémenté. 78 fichiers de réglages par piste
     (`crates/open-pod-nitro/dynamic-skies/`, nombres seulement), dérivés par
     `nitro-pack dynamic-skies` des ciels de Gold (33) et Platinum (45 de plus) ; le joueur
     surcharge clé par clé dans `dynamic-skies/<PISTE>.toml` du dossier de sauvegarde.
     **Testé** : tests unitaires (config, couleurs, bornes, surcharge et repli, calendrier des
     événements) ; test sur données `tests/dynamic_skies.rs`, vert avec Gold et avec Platinum ;
     `open-pod-nitro` 82 + 4 + 1 + 3 réussis ; fmt et clippy des crates touchées propres.
     **Essayé en course** (Windows, style étendu, un joueur) sur BELTANE, POMPEII, ARCADE
     et VEITLAND, avec l'émission forcée sur BELTANE et l'orage sur VEITLAND. Captures hors
     dépôt dans `pod-fork/nitro-captures/ciel-dynamique-*.png`.
     **Mémoire** : avec le ciel dynamique, +0 à +3 Mo de mémoire privée et +0 à +1 Mo de
     mémoire vidéo ; avec un ciel de pack 8192 × 4096, +268 Mo et +169 Mo (POMPEII).
     **Non testé** : écran partagé, style Software, Linux, macOS, petite carte graphique.
     Workspace avec données GOG : 961 réussis + les 18 échecs de la baseline. **Limites** : VEITLAND perd une partie de l'orangé de son
     couchant ; BELTANE est plus sombre et moins contrasté que l'original ; aperçu des menus
     inchangé ; éclairs sans effet sur la piste ;
  12. retexturage 3D par projection (14/12/2026, `claude/nitro-ai-retexture-2ebf48` sur
     `feature/nitro-hd-generate`) : `nitro-pack export-mesh` (voiture ou tronçon de piste en
     OBJ + MTL, UV dans les pages en grille, image de bake, fil des UV, `mesh.toml` avec texels
     partagés) et `nitro-pack split-atlas` (image cuite → `NN.png` pour `assemble --from`).
     Constat : POD plaque des tuiles partagées (AV1 : 100 % des texels peints par plusieurs
     faces), d'où les objets `_shared` à écarter du bake ; la route s'y prête mal. Doc
     `docs/nitro/ai-retexture.md`, guide hors dépôt `pod-fork/nitro-work/ai-retexture-guide.md`.
     Workspace fmt/clippy OK, 950 tests sans données, avec données 932 + les 18 échecs de la
     baseline. Essai réel des exports et de l'aller-retour vers un pack ; **pas** d'essai Blender/IA :
     Blender, StableGen et un ControlNet de profondeur SDXL manquent (téléchargements à
     autoriser par Guillaume) ;
  13. nitro en championnat (16/12/2026, demande de Guillaume après essai) : `SoloNitro::for_race`
     ne refuse plus un championnat ; reste à un joueur, hors réseau, écran partagé, contre-la-montre
     et essai. Records verrouillés comme en course simple. Readme, `catch-up-nitro.md` et exemple
     mis à jour ;
  4. lot 4 fait (14/12/2026) : AV1 HD avec relief en course ; workspace OK, 912 tests sans
     données, avec données 894 + 18 échecs de la baseline. Jalon Beltane : les trois volets
     sont implémentés ; reste la validation en jeu par Guillaume (nitro, piste, voiture), puis
     les suites listées plus haut.
  5. étude ray tracing (14/12/2026, `feature/nitro-raytracing-study`) :
     `docs/nitro/raytracing-study.md`. RTX 5070 avec RT matériel (Vulkan KHR RT, DX 12_2).
     Constat : les pistes ont des lumières authored (`.lum`, 18 plafonniers sur Beltane),
     extraites par `nitro-pack lights`. Prototype de lampes placées par pixel dans le shader de
     piste (`lights.toml`, variable `OPEN_POD_NITRO_LIGHTS`, inactif sans elle), essayé en course
     avec captures. Recommandation : rester dans raylib (lampes, bloom, ombres, AO, lumière
     cuite) ; GL 4.3 et wgpu RT seulement sur validation de Guillaume.
     Phase 1 faite (même branche) : lampes dans le pack (`lights/<PISTE>.toml`), `[lighting]`
     dans `nitro.toml` (enabled, intensity, cars, file ; la variable du prototype est retirée),
     lampes par secteur visible, voitures éclairées par sommet ; essayée en course (3 runs).
     Guillaume a donné son accord (14/12/2026) pour la phase 7 (rayons en compute GL 4.3,
     facultatif, repli GL 3.3).
     Phase 7, ombres faites (16/12/2026, `feature/nitro-rt-gl43`, étude §5.2) : feature cargo
     `nitro-gl43` (raylib en GL 4.3 ; build par défaut inchangé en GL 3.3 ; pas de macOS), BVH
     CPU des triangles fixes (`open-pod-render/src/bvh.rs`, 5 tests dont parcours = force
     brute), SSBO et repli (`rt.rs`, 2 tests), un rayon d'ombre dur par lampe et par pixel dans
     le shader de piste (pas de bruit, pas de débruitage), `[lighting] shadows` (vrai ; sans
     effet en GL 3.3). Testé : fmt, clippy `-D warnings` et tests de `open-pod-render`,
     `open-pod-nitro` et `open-pod` dans les deux configurations ; essai réel sur Beltane
     (BVH de 5 428 triangles, construit en 2 ms ; ombres visibles dans le tunnel, fuites de
     lumière à travers les murs supprimées ; +0,06 ms par image dans la zone des lampes à
     2560 × 1442). Constat : la commande de référence à 900 ticks n'atteint jamais les lampes
     (voiture bloquée contre un mur vers x ≈ 1 008) ; utiliser `--autopilot --drive-ticks 5100`
     (lampes aux ticks ≈ 4 260 à 5 040). Non fait : AO de contact, ombres des voitures,
     pénombre, paquet « Nitro RT » ; non testé : rétroviseur, écran partagé, profil logiciel,
     autres pistes, Linux, réseau entre builds.
     Phase 2, bloom du tunnel (18/12/2026, `feature/nitro-bloom`, étude §5.3) : `[bloom]`
     (enabled, intensity, threshold, everywhere ; actif par défaut, seulement dans les tunnels
     et les vues très sombres), `GpuBloom` (copie de la fenêtre MSAA résolue, seuil, flou sur 6
     niveaux, ajout sous le HUD). Essayé en course sur Beltane (halo visible dans le tunnel,
     image inchangée dehors) ; +0,33 à +0,39 ms par image en 1440p. Non testé : écran partagé,
     autres pistes, Linux. Installé pour essai dans `H:\POD_RUST\POD-Nitro-rt`.
     Lampes du jeu sur toutes les pistes (18/12/2026, `feature/nitro-lights-all`, étude §5.4) :
     sans fichier, une piste prend les lampes de son fichier du jeu (`[lighting] game_lights`,
     vrai), réglées comme Beltane pour les cônes, adoucies pour les grandes sphères ; écartées :
     celles copiées d'une autre piste (hors de portée de leur secteur) et les trop faibles.
     `file` accepte un dossier ; `nitro-pack lights --all`. 7 pistes de POD Gold sur 29 gardent
     des lampes ; essayé sur Zed, Galleria, Roc, Bank, Sewer : effet discret à nul hors de
     Beltane. Suite utile : lampes posées à la main (phase 4) ou devinées depuis les textures.
     OpenGL 3.3 ou 4.3 depuis `nitro.toml` (20/12/2026, `feature/nitro-opengl-choice`, étude
     §5.5) : `[render] opengl = "3.3"` (défaut) ou `"4.3"`. `open-pod` (3.3) passe la main à
     `open-pod-gl43` (feature `nitro-gl43`), posé à côté de lui : mêmes arguments, même dossier,
     code de sortie transmis. Il reste ou revient en 3.3, en le disant dans le journal, si
     l'exe 4.3 manque, ne démarre pas ou ne peut pas créer de fenêtre en 4.3 (code 75).
     `open-pod-gl43` ne relance jamais rien. `packaging/nitro/build-opengl.sh` construit les
     deux. Essayé avec les vrais exe et un faux exe 4.3 (7 cas) ; non testé : machine sans
     OpenGL 4.3, Linux, lanceur `.cmd`. À faire à l'installation : copier `open-pod-gl43.exe`
     (le script `nitro-work\installer-pod-nitro.ps1` ne le fait pas encore).
  13. étincelles et débris des chocs (16/12/2026, `claude/nitro-sparks-149084` sur
     `feature/nitro-essai`, roadmap §3 première partie) : contacts exposés en lecture seule par
     `open-pod-physics::touch` (`Car::wall_touches` après le tick, `car_touch` avant
     `collide_all`), simulation inchangée ; `open-pod-nitro::impacts` (gerbe selon la vitesse
     d'approche, débris au-delà de 8 m/s, flux selon le glissement, frottement suivi à travers
     des trous de 6 ticks) ; moteur de particules : traînées (`streak`) et rebond (`bounce`) ;
     `[impacts] enabled / intensity / style` dans `nitro.toml`, toutes les courses, écran
     partagé compris (rien émis sur un tick rejoué par le réseau). Trois variantes A `short`,
     B `trails`, C `shards` ; **C retenue** par Guillaume le 16/12/2026 et poussée (plus
     d'étincelles et d'éclats, éclair sur les chocs durs, plafond 2 048 particules), défaut. Vu en course
     sur BELTANE (autopilote avec 7 adversaires : contacts entre voitures ; sans autopilote :
     frottement à 240 km/h et choc à 57 m/s), captures du premier réglage
     `pod-fork/nitro-captures/chocs-*-reglage1.png`. Les réglages suivants (plus gros, plus long,
     débris clairs, puis C poussée) sont écrits sans relancer le jeu : **non revus en course**. Coût en temps
     d'image non mesuré (≤ 375 particules vues). Doc `docs/nitro/impacts.md`.
  14. `nitro.toml` lu section par section (16/12/2026, sur `develop`, après essai de Guillaume) :
     son fichier contenait `[skies]`, pas encore dans `develop` ; la clé inconnue faisait prendre
     **toutes** les valeurs par défaut (ni pack HD, ni police vectorielle, ni interface HD).
     `NitroConfig::from_toml_lenient` garde les sections lisibles et ignore les autres seules,
     avec un avertissement. `feature/nitro-skyboxes` (`[skies]`) fusionnée dans `develop`.
  15. bruitages (17/12/2026, `feature/nitro-sounds`, demande de Guillaume) : « pfiiiuuuu » de
     NOS au départ du nitro, « crack » à chaque choc, raclement en boucle pendant les
     frottements, déclenchés avec les étincelles. Sons de synthèse (`open-pod-nitro::sounds`,
     bruit à graine fixe et filtres, aucun enregistrement), joués par le mixeur de course comme
     ceux du jeu (`apps/game/src/nitro_sounds.rs`, numéros de voix à part). `[sounds]` dans
     `nitro.toml` (enabled, nitro, impacts). Écoutés en WAV seulement
     (`pod-fork/nitro-captures/sons`, par le test ignoré `write_wavs`) : **pas entendus en course**.
     fmt/clippy OK ; 1019 tests sans données, avec données 1001 + les 18 échecs de la baseline.
     Doc `docs/nitro/sounds.md`.
  16. bande de panorama HD (18/12/2026, `feature/nitro-panorama-hd` sur `develop` a3ac9e9,
     demande de Guillaume : la bande de montagnes et d'immeubles était très aliasée par-dessus
     les ciels). **Moteur, implémenté et testé** : `[[panorama]]` de `pack.toml`
     (`open_pod_nitro::sky_pack::PanoramaEntry`, `hash` facultatif via `band_hash`), bande posée
     par `open_pod_mesh::sky::hd_band_uv` (mêmes élévations, même enroulement que
     `Panorama::texel`, test sur 20 000 directions), `GpuSky::use_hd_panorama` (trilinéaire,
     mipmaps, alpha fondu, couleurs prémultipliées, v en `CLAMP`), `GpuSky::smooth_panorama`
     (`PANORAMA_FS` `smoothBand`), crochet `HdPack::use_panorama` après `use_sky` dans
     `race_render.rs`. `[skies] panorama_hd` / `panorama_smooth` (défaut `true`). Test GPU ignoré
     `open-pod-render/tests/panorama_gpu.rs` exécuté et vert sur la RTX 5070 : shaders compilés,
     bandes HD et adoucie au même endroit que celle du jeu (styles Original et Étendu), option
     coupée = rendu d'avant au pixel près. **Pas vu en course.**
     **Outillage, implémenté et testé** : `nitro-pack panoramas` / `panorama-assemble`
     (`apps/nitro-pack/src/panorama.rs`). Lancé sur Gold (10 bandes) et Platinum (40, dont 4
     vides : ENNEADE, NADIR, VGER, ZION) ; 32 bandes uniques. Real-ESRGAN ×4 (tuiles 64, à côté
     de ComfyUI) puis ×2 : packs `pod-fork/nitro-work/panoramas/pack-esrgan` et
     `pack-esrgan-platinum`, planches `pod-fork/nitro-captures/panoramas/esrgan-{gold,platinum}`.
     Raccord des bandes HD sous celui du jeu partout (CITYOEM : 27,6 contre 117,7 dans le jeu).
     **Qwen, fait et relu** : `pod-fork/nitro-work/panoramas/qwen.py` (prompts dans
     `panoramas.json`), 704 tuiles de 1024² sur la bande ESRGAN, débruitage 0,35 (0,42 redessinait
     les bâtiments), 20 pas, 2 essais par tuile au plus. Une tuile est refaite si sa couleur dérive
     ou si plus de 10 % d'un bord de 12 px de la silhouette est repeint en ciel ; 151 tuiles gardent
     leur meilleur essai (« écart persistant » dans `go.log`, surtout SPIN, ARCADE, EISCAVE, PARC,
     ESCAPE, NATURA : silhouettes sombres ou éparses, faux positifs à la relecture). Passe finie le
     19/12 à 23 h 39 (environ 33 h, ComfyUI partagé). Les 32 triptyques
     (`nitro-captures/panoramas/avant-apres/`) relus : Qwen au moins aussi bon qu'ESRGAN partout,
     retenu pour toutes les pistes. **Installé** le 19/12 avec l'accord de Guillaume dans
     `H:\POD_RUST\POD-Nitro` : `open-pod.exe` compilé au commit 4f31d17 (l'exe installé, ciel
     dynamique et sons, plus les bandes HD ; ni bloom ni lumières), `NITRO\SKIES\panoramas\`
     (32 images pour 37 pistes, 90 Mo) et 37 `[[panorama]]` ajoutés à `NITRO\SKIES\pack.toml`,
     `panorama_hd` / `panorama_smooth` écrits dans `SAVES\nitro.toml`, readme joueur mis à jour ;
     copies `.avant-panoramas` de ces quatre fichiers. Lecture des 37 bandes installées vérifiée
     (test jetable, non commité). Le 23/12, à la demande de Guillaume, les 73 `[[sky]]` du pack
     installé passent à `panorama = true` (ancienne valeur en commentaire, copies
     `.avant-bandes-actives` de `pack.toml` et du readme) ; 36 de ces pistes ont une bande HD, les
     autres n'ont pas de bande. À juger à l'essai en course (jeu non lancé ici) : CITY, BEACH,
     EVEREST, ICEBERG, RAYWAY et POMPEII Platinum ont une bande opaque jusqu'en haut, qui cache le
     bas du ciel du pack.
     Fusions à surveiller : `GpuSky` gagne `has_panorama`, `smooth_panorama`, `use_hd_panorama` ;
     `Manifest` gagne `panoramas` ; `SkySettings` perd son `Default` dérivé.
  17. voitures retexturées par Qwen-Image, style « tôle rouillée » (17/12/2026,
     `claude/nitro-cars-qwen-a9531a`) : voitures de Gold et de Platinum refaites tuile par tuile
     en img2img comme l'essai AV1, pages ×8 avec normales et rugosité. **Code, fusionné** :
     `nitro-pack export-mesh --faces` (triangles de toutes les carrosseries, abîmées comprises, et
     des roues) et `assemble --roughness material` (`texture_pack::roughness_from_material` :
     acier nu brillant, rouille et peinture mates ; défaut `color` inchangé). **Passe arrêtée** à
     56 tuiles sur 850 (DOPPLE, ADEO/ED, une partie d'AKIR7 et de BAKAR) : le 20/12 Guillaume a
     retenu un autre style, la carrosserie « réinventée » (`pod-fork/nitro-work/cars-reinvent/`,
     qui réutilise ces outils). DOPPLE « tôle rouillée » est installé dans `H:\POD_RUST\POD-Nitro`
     à sa demande (`NITRO\TEXTURES\pod-hd-qwen\dopple`, copies `.avant-voitures-qwen`). Scripts,
     pack et journaux hors dépôt (`pod-fork/nitro-work/cars-qwen/`), planches
     `pod-fork/nitro-captures/cars-qwen/`. Méthode et étude des reflets d'environnement (non
     faits) : `docs/nitro/ai-retexture.md`. Jeu non lancé ici.
  18. essai wgpu (21/12/2026, `feature/nitro-wgpu-essai`, fusionné le 23/12 avec le point 19) : `docs/nitro/wgpu-essai.md`.
     3e exe `open-pod-wgpu` (`apps/wgpu-viewer`) : un circuit texturé (textures du jeu ou pack HD),
     ciel du pack ou ciel du jeu cuit, caméra libre, par wgpu 31 + winit 0.30, sans raylib.
     `FlyCamera` et `bvh` déplacés de `open-pod-render` vers `open-pod-mesh` (réexportés, raylib
     inchangé). Rendu quasi identique à `track-viewer` ; ~2 700 fps Vulkan, ~1 700 DX12, ~900 GL
     sur Alderon HD (ComfyUI en parallèle). Compile en `wasm32-unknown-unknown` ; scène de test
     affichée dans un navigateur en WebGPU (WebGL2 non essayé). `--rt-probe` : le `shadowRay`
     GL 4.3 en compute WGSL sur le même
     BVH, ~700 Mrayons/s, 1–2 écarts sur 20 000 avec le CPU. Estimation : 8–11 semaines pour le jeu
     natif complet, +4–6 pour le navigateur (solo, sans vidéos ni en ligne). Recommandation : go
     conditionnel par étapes, raylib gardé comme référence ; décision à Guillaume.
     Testé : fmt ; clippy `-D warnings` du workspace en GL 3.3 et en `nitro-gl43`, et de
     `wgpu-viewer` en wasm32 ; 1 065 tests sans données, avec Gold 1 047 + les 18 échecs de la
     baseline ; essai réel de l'exe (captures dans `pod-fork/nitro-captures/wgpu-essai/`).
  19. version Vulkan (22/12/2026, `feature/nitro-vulkan`, sur `feature/nitro-wgpu-essai`,
     fusionnée le 23/12 par 6524502, poussée) : `docs/nitro/vulkan.md`. 3e exe `open-pod-vulkan`, le jeu complet
     sur wgpu 31, sans raylib. Choix : une crate qui a l'API de raylib
     (`crates/open-pod-raylib-wgpu`), avec laquelle les sources de `open-pod-render` et
     d'`apps/game` se compilent une 2e fois (`crates/open-pod-render-wgpu`, `apps/game-vulkan`,
     un `Cargo.toml` chacun) : aucune copie du jeu à entretenir. `[render] engine = "vulkan"`
     dans `nitro.toml`, relais depuis `open-pod`, repli en OpenGL ; défaut inchangé (3.3).
     Ombres des lampes par calcul, ou par la carte (`hardware_rays`, expérimental, coupé).
     Commits : `f02214c` (crate et exe), `082de62` (niveau du son), `42e83fc` (relais, script,
     notice), `21bf69e` (premier tracé d'une passe perdu : le halo manquait), `963c94d` (écran
     gardé allumé en plein écran), `7a9fe04` (rayons de la carte), puis la documentation.
     Fait : les 8 étapes demandées, dont une partie complète depuis les menus. Images comparées
     à raylib sur Beltane, Alderon, Zed et Roc, jeu d'origine et pack HD : écart moyen de 0,24 à
     0,51 sur 255 (bords). 1,4 à 1,7 fois les images par seconde d'OpenGL 4.3, sauf Roc en HD
     (−7 %, cause non cherchée).
     Testé : fmt ; clippy `-D warnings` du workspace, en GL 3.3 et en `nitro-gl43` ; 1 227 tests
     sans données, avec Gold 1 209 + les 18 échecs de la baseline ; tests sur la carte (`-- --ignored`) ; les trois exe par `build-opengl.sh`.
     Non testé : Linux, macOS, AMD, Intel, manette, presse-papiers, réseau, fantômes en course.
     Suite : des effets propres à Vulkan.
  20. vue capot et Y de la manette (23/12/2026, `claude/nitro-vue-capot-849965` sur `develop`
     6162d8f, demande de Guillaume, fusionnée le 23/12 par d05a29a, poussée). `CameraMode::Hood`, après la vue
     avant dans les deux cycles (seul : arrière haute, avant, capot, arrière basse ; écran partagé :
     basse, haute, avant, capot) ; les autres vues ne changent pas. La place se calcule au départ
     sur les modèles de chaque voiture (`crates/open-pod-physics/src/hood.rs`) : profil de la
     carrosserie et des roues, recul depuis le nez jusqu'au pied d'un pare-brise raide ou jusqu'à
     voir l'avant sur près d'un tiers de l'image, 30 cm au-dessus de la tôle (tous états de
     dégâts). Aucun réglage par voiture. Caméra fixe sur la caisse, sans poussée hors des murs :
     elle est dans le gabarit de la voiture. Dans cette vue seule, étincelles et débris s'effacent
     tout près de l'œil (`impacts::faded_near`) : ils éblouissaient lors des frottements.
     Y à la manette = caméra suivante, comme Back (qui le faisait déjà) : la manette d'un joueur ne
     change que sa vue ; Y lié à la conduite ou choisi pour le nitro garde ce rôle.
     Réglages : `camera = "hood"` (et `camera_split1`, `camera_split2`) dans `settings.toml` ; les
     anciens fichiers se lisent. Un exe d'avant ce lot ne connaît pas `"hood"`.
     Fusions à surveiller : `CameraMode` (nouvelle variante), `Session::hoods` (hors de `Car`, que
     l'empreinte réseau hache en entier), `input::poll` (un argument), `Pads::backs_pressed` retiré.
     Vu en jeu : les 59 modèles sur Beltane en OpenGL 3.3, SCORP et F1 en roulant (Beltane,
     Skyrace : tunnels, virages penchés), écran partagé dans les deux sens, plusieurs voitures en
     Vulkan. Planche : `pod-fork/nitro-captures/vue-capot/`.
     Non essayé : Y et F2 en vrai (manette et clavier), donc aussi le glissement d'une vue à
     l'autre ; tonneaux en course (l'orientation est couverte par un test) ; réseau.
     Testé : fmt ; clippy `-D warnings` du workspace, de `nitro-gl43` et d'`open-pod-vulkan` ; 1 243
     tests sans données, avec Gold 1 225 + les 18 échecs de la baseline.
     Vue cockpit : plus tard, non commencée.
  21. textures HD de la voiture 3D des menus (23/12/2026, `feature/nitro-menu-car-hd` sur `develop`
     9c09238, demande de Guillaume). L'écran de choix gardait les textures du jeu :
     `menu_views::car_model` n'appelait pas les packs. `nitro::menu_car` lit les mêmes que la
     course (`[textures] pack`, puis le cache des textures générées, sans rien générer) avec leur
     relief. Vu dans l'écran de choix (menu 24) avec SCORP et SABER en Vulkan, SCORP en OpenGL 3.3.
     Non vu : le fondu en changeant de voiture, la voiture chromée, OpenGL 4.3.
  22. chocs sourds (23/12/2026, `feature/nitro-sounds-bass`, demande de Guillaume : « un truc qui
     ferait résonner mon caisson de basses ») : le crack métallique devient un choc sourd. Sinus qui
     descend vers 40 à 53 Hz, son octave pour les petites enceintes, métal assourdi sous 2,5 kHz,
     clic court. Trois forces selon la vitesse de choc, plus grave et plus longue quand le choc
     est fort. `[sounds] bass` (0 à 2). Pas de saturation : 1/√n pour les chocs d'un même tick,
     au plus 5 en une demi-seconde, crête ≤ 0,95. Hors de la voie arrière Dolby (100–7000 Hz).
     3 conceptions en WAV (`pod-fork/nitro-work/sons-impacts`), A retenue : 82 % de l'énergie
     sous 120 Hz pour un choc fort, contre 20 à 25 % avant. **Mesuré, non écouté.** Nitro et
     frottement inchangés.
  23. musiques du joueur par circuit (23/12/2026, `claude/nitro-musiques-ca0092` sur `develop`
     9c09238, demande de Guillaume, fusionnée le 23/12 par 361e83f, poussée). `[music]` et `[music.tracks]` dans
     `nitro.toml`, fichiers dans `NITRO/MUSIC` (à côté du programme, sinon à côté du dossier de
     sauvegarde) ; ordre : ligne du circuit, fichier au nom du circuit, `default`, musique du jeu.
     Choix du fichier : `crates/open-pod-nitro/src/music.rs` ; lecture : `apps/game/src/music.rs`
     (`Player`), au fil de l'eau, jamais le fichier entier en mémoire. Fichier absent ou illisible :
     avertissement, musique du jeu.
     Écart voulu avec le jeu : la musique du joueur part avec la course et joue jusqu'au bout, sans
     suivre les scripts du circuit. AZTEC, BABELWEB, FACTORY, ROAD70 et TEST ne lancent jamais de
     musique, et une balise de HEAVEN et de PIPELINE la coupe. La musique du jeu les suit toujours.
     Platinum n'a pas de musique par circuit dans ses données : `CDAREF.TXT` et `FIX.MEG` identiques
     à Gold, tous les circuits demandent le même événement (`FIX.MEG` 20, piste 2 du CD). Si son
     exécutable en propose une, c'est par PodKit, non examiné.
     Fusions à surveiller : `Speakers::start` et `MusicSound::decode` prennent un `MusicSources` ;
     `open-pod-video` saute les paquets abîmés d'une musique et suit un changement de format en
     cours de flux (`Sound::receive`, films compris).
     Un exe d'avant ce lot ignore `[music]` seule (avertissement).
     Vu en jeu (journal, OpenGL 3.3 et Vulkan) : Beltane et Zed avec deux sons différents,
     mp3 mono 48 kHz, mp3 à débit variable avec pochette et nom accentué, ogg ; fichier absent,
     fichier illisible, `"original"`, écran partagé, `--music off`, ROAD70 (sans musique d'origine).
     Décodage et bouclette vérifiés aussi en flac et wav ; un mp3 d'une heure s'ouvre en 2 ms.
     Non essayé : l'écoute (à juger par Guillaume) ; en jeu, l'enchaînement de deux courses et le
     championnat depuis les menus (même chemin, couvert par des tests), la pause et le volume des
     Options avec un mp3 (code inchangé, testé) ; Linux et macOS.
     Testé : fmt ; clippy `-D warnings` du workspace, de `nitro-gl43` et d'`open-pod-vulkan` ; 1 258
     tests sans données, avec Gold 1 240 + les 18 échecs de la baseline.
  24. nitro en écran partagé (23/12/2026, `feature/nitro-split-screen`, demande de Guillaume).
     `SoloNitro` devient `PlayerNitro`, un par joueur à l'écran (`Session::nitros`) : jauge, flammes
     et poussée de chacun. À deux, le bouton du nitro n'agit que pour le joueur qui conduit avec
     cette manette ; une manette sans conduite est au joueur 1. `[boost] key_player2` (Entrée).
     Records verrouillés, comme en solo. Réseau exclu : l'appui devrait voyager dans les entrées
     synchronisées, donc changer le protocole.
  25. Open-Pod 1.3.0 (23/12/2026, `integration/upstream-2026-12-23` depuis `develop` 054d1f7,
     demande de Guillaume). Révision amont intégrée : `b5540b4` (`upstream/main`, 1.3.0 et quelques
     commits ; base commune b4ab0cb, 1.2.6), `upstream-sync` local avancé d'autant. 21 fichiers en
     conflit, plus les changements d'API sans conflit. **Réseau incompatible avec 1.2.6.**
     Ce que l'amont a déplacé, et où vit Nitro maintenant :
     - vues et joueurs séparés (`Viewer`, `session/views.rs`) : `set_hood` y est posé avant chaque
       mise à jour de caméra ; `CameraMode::Hood` est dans `open-pod-options` ;
     - voitures et objets éclairés par la carte (`LIT_VS`) : les lampes placées s'y ajoutent par
       sommet (`placedAt`, uniformes `vertexPlaced*`), à la place du calcul au processeur ; les
       objets les reçoivent par pixel comme la piste, et gardent leur relief (`objects_relief`) ;
     - `GpuScene::upload_hd` prend un `HdModel` (images et relief) ;
     - sortie audio dans `open-pod-device`, jumeau `open-pod-device-wgpu` pour Vulkan ;
     - bouton HD des menus : `Function::NitroHd` (305) ;
     - la course de démonstration prend les textures HD, les lampes et le halo, sans rien générer.
     `open-pod-raylib-wgpu` gagne `matProjection`, `vertexTexCoord2`, `ivec2`/`ivec3`, les tableaux
     de matrices, l'écriture partielle des coordonnées de texture et des indices, et l'élimination
     des faces avant.
     Testé : fmt ; clippy `-D warnings` du workspace et de `nitro-gl43` ; 1 346 tests sans données,
     0 échec ; avec Gold 1 326 et 20 échecs : les 18 de la baseline et deux nouveaux tests amont
     (`back_from_a_quit_race…`, `back_from_the_next_track…`) qui attendent les textes anglais.
     Vu en jeu : Beltane en OpenGL 3.3, 4.3 et Vulkan, semblable à l'ancienne version ; Loon, Sewer,
     Plant21, Spin, vue capot, deux joueurs, écran de choix de voiture en Vulkan.
     Non vu : reflets des voitures dans les sols miroirs, course de démonstration, réseau, son.
  26. course à trois ou quatre en écran partagé (23/12/2026, `feature/nitro-four-players` sur
     `develop` b88b52b, demande de Guillaume). `--race --players 3` ou `4` : un quart d'écran
     chacun (`ScreenLayout::Quarters`), dans l'ordre haut gauche, haut droite, bas gauche, bas
     droite ; à trois, le dernier quart reste noir. Un quart montre l'image entière réduite, avec
     les caméras à un joueur. Tableau de bord à la largeur du jeu (`Seat::QuarterFirst`,
     `Seat::Quarter`), sans carte ; le temps total est dans la première vue.
     Commandes : `Player::Three` et `Four`, par défaut la 3e et la 4e manette Xbox (gâchettes, LB
     et RB, stick gauche ; Y ou Back pour la caméra, B pour le nitro, pas de touche au clavier) ;
     `[player3]` et `[player4]` dans `controls.toml`, écrits seulement s'ils sont changés, car un
     jeu d'avant ce lot refuse le fichier entier.
     Vu en jeu : quatre vues sur Beltane en OpenGL 3.3 et Vulkan, trois sur Loon en OpenGL 4.3.
     Mesuré (Vulkan, 2560x1440, sans vsync, Beltane) : 760 à 800 images/s à quatre vues, 730 à 810
     à deux, 760 à 945 à une.
     Non essayé : la conduite avec quatre manettes (deux seulement sont branchées ici).
     Testé : fmt ; clippy `-D warnings` du workspace et de `nitro-gl43` ; 1 349 tests sans données.
     Menus : SPLIT (menu 53) passe de 2 à 3, 4 puis éteint, le nombre écrit à côté (2 au plus avec
     un réseau) ; le menu des voitures passe d'un joueur au suivant (`next_chooser`), les réglages
     aussi ; `RaceChoice::more`, `RaceResults::more`. Les noms des joueurs 3 et 4 sont « Joueur 3 »
     et « Joueur 4 » : les Options n'ont que deux cases de nom, et l'écran Commandes ne règle que
     les joueurs 1 et 2.
     Vu sur captures avec quatre joueurs : menu 53, salon, voitures, classement, et une course
     lancée par le choix des menus avec quatre voitures différentes. Non vus : le tableau d'un
     championnat à quatre, le parcours complet à la manette.
     Divergence amont : `split_screen_single_race_reaches_the_start` éteint SPLIT en quatre appuis.
     Testé avec les menus : 1 350 tests sans données ; avec les données de GOG 1 330 passent et
     20 échouent, les mêmes qu'avant ce lot.
  27. README et releases automatiques (24/12/2026, `feature/nitro-readme` puis `feature/nitro-release`,
     demandes de Guillaume). README propre à Nitro, en anglais et en français (`README.fr.md`) : tenir
     les deux à jour ensemble. Un push sur `main` contrôle, construit et publie une release
     (`.github/workflows/release.yml`), ce qui remplace la règle « release à la main seulement ».
     Numéro : `<version d'Open-Pod>-nitro.<n>`, `n` suivant les tags
     (`packaging/nitro/next-version.sh`) ; il est écrit dans `Cargo.toml` pendant la construction
     seulement (`stamp-version.sh`), jamais commité. Les documents seuls ne publient rien. Lancé à la
     main sur une autre branche, le workflow fait un essai sans publier.
     Paquets Windows et Linux : les trois programmes ; macOS : `open-pod` seul (wgpu n'y a pas de
     Vulkan). Le FFmpeg des paquets lit maintenant aussi OGG, Opus, FLAC et M4A, promis par `[music]`.
     Real-ESRGAN n'y est pas : la licence des poids du modèle reste à confirmer.
     Divergence amont : `ci.yml` (ALSA, entrée `version`), `packaging/{ffmpeg.sh,Containerfile}`,
     `packaging/{windows,appimage}/build.sh`.
  28. Nouvelles valeurs par défaut (24/12/2026, `feature/nitro-defaults`, demande de Guillaume), pour
     la release après `1.3.0-nitro.1` : police nette (`[fonts] style = "vector"`), étincelles
     `trails` à l'intensité 4, coup de pied de 35 km/h, graves à 2, jauge du nitro qui se remplit dès
     le départ même sans dégât (`damage_threshold = 0`). Elles sont dans le code, donc actives sans
     `nitro.toml` ; un fichier existant garde ses valeurs. Un test compare `nitro.toml.example` au
     code. Une valeur hors bornes de `[impacts]` ou `[sounds]` reprend le défaut, plus 1.
     Premier build automatique (24/12/2026) : échoué, rien de publié. Sous Linux, un `file` de
     `[music.tracks]` écrit dans une autre casse que le fichier n'était pas trouvé (corrigé dans
     `music.rs`) ; et GitHub n'a pas fourni de machine macOS (à relancer, rien à corriger).
  29. Lampes peintes et vue « formes » (24/12/2026, `feature/nitro-lights-shapes`, demande de
     Guillaume) : fichiers de lampes fournis pour 52 pistes (`[lighting] built_in`), et F10 en course
     pour tout voir en blanc, sans textures (`shapes`, `shapes_key`). Détails, fabrication et façon de
     corriger une piste : `docs/nitro/raytracing-study.md` §5.6. Vu sur captures en pilote automatique :
     Beltane, Night, Megapol, Arcane. Non vus : les 48 autres pistes à lampes, l'écran partagé, l'appui
     réel sur F10 (la vue a été lancée par `shapes = true`).
  30. Compteur d'images par seconde (24/12/2026, `feature/nitro-fps-counter` sur
     `feature/nitro-lights-shapes`, demande de Guillaume) : F11 ou le clic du stick droit (RS)
     l'affiche et le masque en course. Select (Back) était déjà pris par la caméra : il se choisit par
     `[fps] pad_button = "Back"`, Y gardant alors la caméra. Un bouton lié à la conduite ou au nitro
     garde cet usage ; une touche réservée, ou déjà prise par le nitro ou la vue « formes », est
     remplacée avec une note. Valeur : moyenne de la dernière demi-seconde, renouvelée quatre fois par
     seconde, pauses exclues. Placé à droite du compteur de vitesse de la première vue, les quatre
     coins étant au HUD ; côte à côte à deux, sans les millisecondes, faute de place. Le choix vit dans
     `Peripherals`, donc d'une course à l'autre. Rien dans la simulation, rien dans la démonstration.
     Modules : `crates/open-pod-nitro/src/fps.rs` (mesure), `FpsSettings` (`config.rs`),
     `apps/game/src/fps.rs` (commande, dessin). Accroches : `race_loop.rs`, `race_render.rs`
     (`Overlays::fps`), `input.rs` (`NitroButtons`), `hud.rs` (`first_seat`).
     Testé : fmt ; clippy `-D warnings` du workspace et de `nitro-gl43` ; 1 374 tests sans données.
     Vu sur captures (Beltane, OpenGL 3.3, 2560x1440) : scène sombre, vue « formes », deux joueurs
     dans les deux découpages, quatre joueurs ; affiché aussi en Vulkan. F11 envoyée à la fenêtre du
     jeu en OpenGL 3.3 : il s'affiche, et reste après un redémarrage (déclenché par un exécutable
     d'essai, Ctrl n'arrivant pas à une fenêtre sans focus).
     Non essayé : une vraie manette, F11 en Vulkan, le passage par les menus et la pause, OpenGL 4.3
     en jeu, Linux et macOS.
     Vérifié ensuite : F10 en Vulkan, envoyée au niveau du système à la fenêtre au premier plan,
     bascule la vue sans figer le jeu ; le gel venait sans doute de la touche simulée par message.
  31. Release sans attendre macOS (24/12/2026, `feature/nitro-release-macos`, demande de Guillaume) :
     GitHub n'a donné aucune machine macOS, deux fois de suite, et la release attendait ce contrôle.
     Elle sort maintenant dès que Linux et Windows passent ; le paquet macOS s'y ajoute quand ses
     contrôles passent (`macos` puis `add-macos` dans `release.yml`). Sans machine : relancer ce qui a
     échoué, « Re-run failed jobs ». Accroche amont : l'entrée `jobs` de `ci.yml`.
  32. Mots et pastilles du cockpit redessinés (24/12/2026, `feature/nitro-hud-words`, demande de
     Guillaume) : avec un pack d'interface, le jeu réécrit « KMH »/« MPH » et « Rapport » (cinq langues)
     dans la police vectorielle, et refait aux couleurs d'origine les quatre pastilles du classement et
     les segments du compte-tours, en relief, et les petites voitures du radar, en tracé net. Marche avec
     tout pack. `[interface] redraw_cockpit` pour le
     joueur ; fichier facultatif `cockpit.toml` (`ready = true`) pour l'auteur d'un pack, à part de
     `pack.toml` dont les versions antérieures refusent les clés inconnues. Module
     `crates/open-pod-nitro/src/cockpit.rs`, accroche dans `apps/game/src/nitro.rs` (`glyph_pages`) ;
     aucun fichier amont touché. Détails : `docs/nitro/interface-hd.md`.
     Testé : fmt, clippy `-D warnings` ; 1 382 tests sans données, aucun échec. Avec les données du
     jeu, 20 échecs dans des crates qui ne dépendent pas d'`open-pod-nitro` : la copie de ce poste
     n'a pas tout ce que ces tests attendent.
     Vu sur captures au départ de Beltane (2560x1440) : x4plus et Qwen, sans pack, style d'origine,
     les deux interrupteurs, cinq langues (Platinum), 2 à 4 joueurs, OpenGL 3.3, 4.3 et Vulkan.
     Relief, compte-tours et radar : captures en course à plusieurs régimes, x4plus et Qwen, 1 et
     4 joueurs, les trois moteurs. Non vu : une partie en réseau, Linux et macOS.
     Corrigé aussi : les fins traits d'un pixel au bord des panneaux du HUD, dus au filtrage et non
     aux packs (`open-pod-render/src/hud.rs`, `clamped`) ; vu en course et dans quatre menus (Vulkan). Chantier annoncé par Guillaume : redessin complet du cockpit.
