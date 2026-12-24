# Interface HD : images des menus et cockpit en course

Statut : **implémenté, testé, pack généré et vu en jeu sur captures** (14/12/2026, POD Gold GOG,
2560×1440). Désactivé par défaut. Branche `feature/nitro-menus-hud`. Troisième pack « Qwen »
(repeint, couleurs du jeu) le 20/12/2026 : voir plus bas.

## Ce que le jeu dessine, et comment

| Élément | Nature | Source | Traitement Nitro |
| --- | --- | --- | --- |
| Fonds et boutons des menus, libellés fixes (« UN JOUEUR », « OPTIONS »…), aperçus des pistes et voitures, écran de chargement | **images** RGB opaques | fichiers `.IMG` de `BINARY/MIMG` (un dossier par langue + aperçus), `open_pod_formats::picture` | remplacées par le pack (`[[picture]]`) |
| Cockpit en course : panneaux, cadrans, jauges de vitesse et de rapport, **silhouette de la voiture et marques de dégâts**, pastilles de la carte, chiffres et lettres du HUD | **pages de glyphes** palettisées, index 0 transparent | `HABILAGE.BP3` (pages `habille.PAG` 0 à 3, `polka.PAG` 0) | remplacées par le pack (`[[glyph_page]]`), alpha refait à part |
| Textes variables des menus (nom de voiture, stats, records) | pages de glyphes | `FNT_MENU.BP3` (`Gothic3.pag` 0 à 2) | idem ; la police vectorielle (`docs/nitro/fonts.md`) peut se dessiner par-dessus |
| Tracé de la carte en course | **traits** en code (`GpuHud::draw`, `draw_line_ex`, épaisseur = 1 pixel de la grille 640×480) | lignes de conduite de la piste | inchangé (voir Limites) |
| Jauge du nitro | **rectangles** en code (`apps/game/src/nitro.rs`) | — | inchangée : déjà tracée à la résolution de la fenêtre |
| Teintes et lignes des graphes des menus | rectangles en code (`GpuMenu::draw`) | — | inchangés |

Tout est placé sur la grille 640×480 du jeu, agrandie à la fenêtre (`layout`, `layout_placement`).
Une image HD est dessinée **au même endroit et à la même taille** : seul le nombre de texels
change (rectangle source multiplié par le rapport de taille). Les rectangles et traits codés
sont déjà nets à toute résolution (alignés sur les axes) ; le flou constaté par Guillaume venait
des images, agrandies texel pour texel.

## Format du pack

Le même `pack.toml` que les textures (`docs/nitro/hd-texture-packs.md`), avec deux tables de
plus ; un même dossier peut porter pistes, voitures et interface.

```toml
name = "Interface x4 (realesrgan-x4plus-anime)"
scale = 4

[[picture]]                         # une image de menu
hash = "48bd6f98f10f804e"           # empreinte de l'image du jeu (largeur, hauteur, pixels RGB)
width = 640                         # taille de l'image du jeu
height = 480
image = "pictures/48bd6f98f10f804e.png"   # scale × la taille, opaque
source = "French/0.img #6"          # facultatif, pour les humains
# scale = 2                         # facultatif, si ce n'est pas celle du pack

[[glyph_page]]                      # une page de police (HUD ou menus)
chapter = "habille.PAG"             # chapitre, tel que le fichier le nomme (casse indifférente)
page = 0
hash = "…"                          # facultatif : empreinte RGBA de la page du jeu
image = "glyphs/hud_habille_pag_00.png"   # scale × 256, RGBA, transparent hors dessin
```

- Une image de menu est trouvée par **son empreinte seule** : les écrans existent dans un dossier
  par langue et plusieurs fichiers partagent des images (792 images distinctes pour 84 fichiers
  dans POD Gold GOG). Une image absente du pack garde celle du jeu.
- Une page de police avec `hash` ne remplace qu'une page de mêmes texels (autre édition du jeu :
  page d'origine gardée).
- Une image de mauvaise taille ou illisible est journalisée ; l'image du jeu reste.
- Filtrage : images HD en trilinéaire (mipmaps, car presque toujours réduites : ×4 dessiné à
  ×2,25 en 1080p, ×3 en 1440p) ; images du jeu au plus proche, comme avant.

### Activer

Dans `nitro.toml` (dossier de sauvegarde), indépendamment du pack des pistes :

```toml
[interface]
pack = "C:/Users/gbril/Documents/pod-fork/nitro-work/packs/ui-hd/anime"   # absolu ou relatif au dossier de sauvegarde
```

Sans `[interface]`, rien ne change. Le réglage vaut au prochain chargement des menus (démarrage)
ou de la course. Avec `[fonts] style = "vector"`, la police vectorielle redessine ses lettres
par-dessus les pages du pack (les panneaux et cadrans restent ceux du pack).

### Mots et pastilles du cockpit, redessinés par le jeu (24/12/2026)

L'unité de vitesse, le mot du rapport, les pastilles du classement, les
segments du compte-tours et les voitures du radar sont des images d'une dizaine
de texels de haut : tout agrandisseur les rend baveuses. Avec un pack, le jeu les redessine au
chargement de la course (`crates/open-pod-nitro/src/cockpit.rs`), **quel que soit le pack** : tout
est lu sur les images d'origine, jamais sur celles du pack.

| Dessin | Glyphes | Avec `style = "vector"` | Avec `style = "original"` |
| --- | --- | --- | --- |
| « KMH », « MPH » (anglais) | `typo024` 0xA3, 0xA5 ; à demi-taille `typo028` 0xB5, 0xB6 | police vectorielle | image du pack |
| « Gear », « Rapport », « Gang », « Marcha », « Marcia » | `typo024` 0xA6, 0xA7, 0xAB, 0xAC, 0xB1 ; `typo028` 0xBE, 0xBC, 0xB9, 0xBB, 0xBD | police vectorielle | image du pack |
| Pastilles bleue, orange, rouge, verte | `` ` `` de `typo020` à `typo023` | bouton en relief | bouton en relief |
| Segments du compte-tours, vert, orange, rouge | `$` de `typo021` à `typo023` ; à demi-taille `typo030` à `typo032` | touche en relief | touche en relief |
| Voitures du radar, 4 couleurs × 8 caps | `(!?,".&%` de `typo029` à `typo032` | tracé net | tracé net |

- **Cadre** : mots et pastilles sont des glyphes à part, transparents autour, posés sur les
  panneaux. Leur case est vidée puis redessinée ; le cadre du pack n'est pas touché.
- **Mots** : hauteur des lettres d'origine, réduite si le mot devient plus large qu'elles ; même
  centre ; teintes claire et sombre les plus fréquentes de tous ces mots réunis (un petit mot seul
  a trop peu de texels pour en donner une sûre).
- **Pastilles** : boutons d'arcade en relief, éclairés d'en haut à gauche (dessus plus clair de ce
  côté, reflet doux, tranche sombre en bas, anneau de métal, petite ombre). Teinte vive d'origine,
  centre et surface d'origine, le même rayon pour les quatre. Formes larges seulement : la pastille
  fait une trentaine de pixels à 1440p, moitié moins à quatre joueurs.
- **Compte-tours** : seul le dessin du segment change (arêtes claires en haut et à gauche, sombres
  en bas et à droite, sur fond sombre). Nombre de segments, seuils et places viennent toujours de
  `HABI.BIN` et de `open-pod-hud`. Le cinquième segment passe en partie sous le cadre, comme avant.
- **Voitures du radar** : une seule forme (cadre de 16 × 7 texels et habitacle), tournée par huitième
  de tour ; l'habitacle garde sa place, qui dit le cap. Centre de l'image d'origine ; teinte vive
  de l'habitacle et teinte claire du cadre d'origine, sans le côté sombre du cadre.
- Sans pack, rien ne change.

**Qui décide.** Dans `nitro.toml`, le joueur :

```toml
[interface]
redraw_cockpit = false   # true : redessinés ; false : ceux du pack
```

À côté de `pack.toml`, l'auteur d'un pack dont les mots et pastilles sont déjà nets, dans un
fichier facultatif `cockpit.toml` :

```toml
ready = true
```

Le réglage du joueur, s'il est écrit, l'emporte. Sinon le jeu redessine, sauf si le pack se dit
prêt. Cette déclaration n'est pas une clé de `pack.toml` : `Manifest` refuse les clés inconnues
(`deny_unknown_fields`), une version du jeu antérieure rejetterait donc le pack entier. Elle ignore
en revanche un fichier de plus. `redraw_cockpit`, lui, est refusé par ces versions, comme tout
nouveau réglage de `nitro.toml`.

### Transparence du HUD (pas de halo)

Les pages du HUD sont transparentes autour des dessins (index 0, noir). Agrandies telles quelles,
le noir déborde sur les contours (halo sombre) et l'agrandisseur invente des fantômes dans le
transparent. La chaîne :

1. `interface-export` écrit chaque page avec ses texels transparents **colorés par leurs voisins**
   (`ui_pack::bleed`, 16 passes) et, à part, **sa couverture en gris** (`ui_pack::alpha_mask`).
2. Real-ESRGAN agrandit les deux.
3. `interface-assemble` refait l'alpha (`ui_pack::with_alpha`) : la couverture agrandie, raidie
   autour de 50 % (`--sharpness`, 2 par défaut : bord net mais lissé), forcée à 0 là où le texel
   du jeu et ses 8 voisins sont transparents (pas de fantôme hors du dessin) et à 255 là où ils
   sont tous dessinés (pas de trou). Les couleurs saignées restent sous l'alpha : le filtrage
   bilinéaire ne ramène pas de noir sur les bords.

## L'outil `nitro-pack`

```sh
nitro-pack --data DATA interface-export --out work/export
# Real-ESRGAN sur work/export/{pictures,glyphs,glyph-alpha}, un lot par taille d'image (voir piège)
nitro-pack interface-assemble --export work/export --from work/x4 --scale 4 --out packs/ui-hd/anime
```

- `interface-export` (données du jeu) : `pictures/<hash>.png` (chaque image distincte de tous les
  `.IMG`), `glyphs/` et `glyph-alpha/` (`hud_…` et `menu_…`), `interface.toml` (gabarit des
  entrées). `PRGS.IMG` et `PRGS512.IMG` ne sont pas au format des menus : ignorés (journalisés).
- `interface-assemble` (fichiers seuls, sans données) : vérifie les tailles, **écarte toute image
  agrandie qui s'écarte de l'originale** une fois réduite (écart moyen des couleurs >
  `--max-deviation`, 0,08 par défaut ; `ui_pack::deviation`) : elle garde alors l'image du jeu ;
  une couverture agrandie défaillante cède la place à celle du jeu lissée. Un `pack.toml` déjà là
  garde ses pages de pistes et voitures.

**Pièges Real-ESRGAN** (`realesrgan-ncnn-vulkan`, build 2022-04-24), constatés sur les 792
images de menus, chacun produisant du bruit ou des morceaux d'autres images :

1. **une entrée RGBA** (même entièrement opaque) : l'alpha est agrandi à part et beaucoup de
   petites images (boutons de 202×32, icônes de 9×9) sortent en bruit, même seules ;
   `interface-export` écrit donc des PNG **RGB** (`png_io::write_png_rgb`) ;
2. **un dossier qui mélange des tailles** (`-i dossier -o dossier`) : la plupart des sorties sont
   fausses, même en RGB et avec `-j 1:1:1`. Le script hors dépôt
   `pod-fork/nitro-work/ui-hd-work/esrgan.sh` range les images par taille (191 tailles) et lance
   un lot par taille.

Le contrôle d'écart d'`interface-assemble` reste en garde-fou. Les packs des pistes et voitures
(pages RGB de même taille par chapitre) ne sont pas concernés.

## Packs générés (hors dépôt, images dérivées du jeu : ni versionnées ni distribuées)

`C:\Users\gbril\Documents\pod-fork\nitro-work\packs\ui-hd\` :

| Dossier | Modèle Real-ESRGAN | Contenu |
| --- | --- | --- |
| `anime/` | `realesrgan-x4plus-anime` | 777 images de menus sur 792, 8 pages de glyphes sur 8, 217 Mo |
| `x4plus/` | `realesrgan-x4plus` | 781 images sur 792, 8 pages sur 8, 259 Mo |

Images écartées par le contrôle d'écart (gardent celle du jeu) : surtout des icônes de 9×9 et
11×12 (boutons radio, pastilles) que Real-ESRGAN rend noires, et quelques petites images
contrastées. Écart médian des images retenues : 0,03.

Génération (RTX 5070) : export 4 s ; Real-ESRGAN par taille 296 s (`anime`) et 538 s (`x4plus`),
surtout l'initialisation Vulkan de chacun des 191 lots ; `interface-assemble` ~5 s.

Décision de Guillaume (14/12/2026) : **garder les deux**, sans modèle par défaut ; on choisit en
pointant `[interface] pack` vers `anime/` ou `x4plus/`.

## Pack Qwen : interface repeinte, couleurs du jeu (20/12/2026)

Statut : **généré, installé et vu en jeu sur captures** (menus 0, 3 et 24, course sur Beltane,
2560×1440). Pas encore vu en mouvement par Guillaume. Troisième pack, à côté des deux packs
ESRGAN, qui sont gardés : `nitro-work\packs\ui-qwen\qwen` (209 Mo, 777 images sur 792, 8 pages
sur 8), installé dans `POD-Nitro\NITRO\INTERFACE\qwen`.

Méthode (scripts hors dépôt `nitro-work\ui-qwen-work\` : `ui_qwen.py`, `textmask.py`,
`keep.json`) :

- **Point de départ** : la sortie Real-ESRGAN `anime`, repeinte par Qwen-Image 2512 (GGUF Q8,
  ComfyUI local) en img2img. Denoise : cockpit 0,45, fonds 0,45, boutons 0,4, images 0,35.
- **Verrou de couleur** : `sortie = qwen − flou(qwen) + flou(esrgan)`, avec un flou gaussien de
  1,5 texel du jeu. Les couleurs et les aplats restent ceux du jeu ; Qwen n'apporte que le
  détail (rouille, vis, rivets, soudures, plaques).
- **Écritures protégées** : Qwen réécrit tout texte en charabia, même à faible denoise. Ces
  zones gardent donc l'image ESRGAN :
  - plaques claires des boutons ;
  - encre rouge, verte et orange, cette dernière seulement sur fond sombre (sinon la rouille y
    passe) ;
  - traits clairs sur fond sombre ;
  - écrans noirs ;
  - boîtes manuelles (`keep.json` : titres, logo, petites lignes du cockpit) ;
  - pour le cockpit, le masque `glyph-text` exporté par `nitro-pack interface-export` (boîtes
    des lettres et chiffres des polices qui écrivent ; `ui_pack::text_masks`).
- **Boutons** : 466 petites images, que Qwen gère mal seules (moins de 512 px, formats
  allongés). Elles sont regroupées dans 26 planches de 1280², sur fond noir et espacées de
  24 px, puis redécoupées. Un essai sans Qwen redécoupe à l'identique (écart 0).
- **Non repeints** : icônes minuscules, écrans presque noirs, portraits des pilotes et pages
  des polices. Ils gardent l'ESRGAN `anime`. `interface-assemble` a écarté deux boutons repeints
  (écart > 0,08) : ils ont repris leur version ESRGAN.

Coût : 149 travaux Qwen (4 pages de cockpit, 34 fonds, 26 planches, 85 images), environ 3 min
chacun sur RTX 5070, soit ~7 h.

Constats (captures `nitro-captures\ui-qwen-*.png`) :

- **Cockpit** : cadres en laiton avec vis et usinage, chiffres et lettres intacts, sans halo.
- **Menus** : plus de matière (fissures, rivets, plaques soudées). Les libellés restent
  identiques à ceux du pack ESRGAN.
- **Aperçus des voitures** : plus de détail, mais Qwen invente parfois de petits décors (numéros
  sur la carrosserie).
- **Cartes des circuits** : presque inchangées (le tracé vert est protégé).

## Pack Qwen, textes en police vectorielle (23/12/2026)

Statut : **pack d'essai généré, vu en jeu sur captures** (menus 0, 10, 13, 16 et 24, 2560×1440).
Non installé ; à juger par Guillaume. `nitro-work\packs\ui-qwen\qwen-texte-vectoriel`
(785 images sur 792, 8 pages sur 8), à côté du pack `qwen`, qui n'est pas modifié.

Pourquoi : les libellés peints dans les images étaient agrandis par ESRGAN, qui les déforme
(« CHAMPIONNAT NORMAL » devenait illisible). Aucun changement du code du jeu : tout est dans le pack.

Méthode (scripts hors dépôt `nitro-work\ui-vector-work\`, processeur seul, environ 1 min) :

- **Libellés** : 494 images relues sur l'original agrandi (`labels.py`), 30 fonds
  (`bglabels.py`), dont l'aide F1. Place et hauteur mesurées sur l'original (`fitall.py`,
  `fitbg.py`), puis une seule hauteur de lettre par menu et par famille de taille (`even.py`).
- **Effacement** (`render.py`) : l'encre est comblée depuis ses bords sur l'image d'origine, puis
  agrandie, avec un grain de même force que le reste de la plaque HD.
- **Écriture** : Saira SemiCondensed (déjà dans Nitro), dans la largeur d'origine, avec la
  couleur d'origine ; encres sombres foncées, états grisés gardés pâles mais nets.
- **Assemblage** : `--max-deviation 0.2` au lieu de 0,08, car une autre police s'écarte forcément
  de l'image du jeu. Les images que le pack `qwen` écartait et qui n'ont pas été refaites
  restent écartées.

Laissés tels quels : titres décoratifs (« MENU PRINCIPAL », « OPTIONS »…), « F1 = AIDE », tableaux
de temps en lettres découpées, bouton japonais du fond graphique. Les « Joueur 1/2 » et les
commandes (« Accélérer »…) perdent leur police manuscrite.

## Pack Qwen, texte uniforme (23/12/2026)

Statut : **pack généré, vu en jeu sur captures** (les 26 menus ouvrables par `--menu`,
2560×1440). Non installé ; à juger par Guillaume. `nitro-work\packs\ui-qwen\qwen-texte-uniforme`
(785 images sur 792, 8 pages sur 8), à côté de `qwen-texte-vectoriel`, qui n'est pas modifié.

Pourquoi : dans `qwen-texte-vectoriel`, chaque libellé suivait la largeur de l'original ; taille,
étirement et espacement changeaient d'un bouton à l'autre. Règle unique ici, sans changement du
code du jeu :

- **Lettrage** : Saira SemiCondensed SemiBold, jamais étirée, même épaississement (7/400 em),
  espace ajouté entre lettres de 0,05 × la hauteur des capitales.
- **Trois tailles** (hauteur des capitales, en points 640×480) : 7,5 pour tous les boutons
  courants ; 11,5 pour les messages d'avertissement, les commandes, « Joueur 1/2 », TOUR et
  TOTAL des tableaux, les numéros des menus 18 et 40, « F1 = AIDE » ; 6,5 pour les écrans réseau,
  l'aide F1, le menu 54, les statistiques et les petites cases de chiffres.
- La taille 7,5 vient du libellé le plus long pour sa plaque (« RETOUR MENU CONTRE LA MONTRE »).
- **Place** : centre de la plaque de l'état relâché ; état enfoncé décalé de (1, 2) points
  partout, sauf les petites cases du menu 17, vers le bas seulement ; rangées et colonnes
  voisines recalées ; texte du fond au même endroit que l'image du bouton.
- **Ajoutés** (jamais réécrits avant) : fonds des menus 32 et 51 restants, panneaux du menu 30,
  « F1 = AIDE », en-têtes et lignes des tableaux 6, 7 et 35, numéros du menu 40, « COM », bouton
  japonais du fond graphique, 64 étiquettes manuscrites de circuits.
- **Laissés** : grands titres décoratifs, tampons des fonds, logos Dolby et MAXi Sound.

Contrôle (`controle.py`, encre remesurée sur les images finies) : 593 images, 983 textes, une
seule graisse, un seul espacement, aucun étirement. Une exception, le « 13 » enfoncé du menu 17 :
le bord droit du chiffre se confond avec l'ombre de la plaque, la mesure est trop courte de
1,04 point pour un seuil de 1 ; lettrage identique aux autres.

Limites : textes plus petits qu'avant sur les plaques larges ; la plupart des états enfoncés, les états grisés et les écrans
sans données non vus en jeu (planches d'images seulement).

### Variante « grand » (23/12/2026)

Statut : **pack généré, 26 menus vus en jeu sur captures**, à installer à la demande de Guillaume.
`nitro-work\packs\ui-qwen\qwen-texte-uniforme-grand` (785 images sur 792, 8 pages sur 8). Même
lettrage que ci-dessus ; seule la taille change :

- **Boutons courants, en-têtes et lignes de tableaux : 9,25 points** au lieu de 7,5. C'est le
  plafond commun : « MENU PRECEDENT » (six menus) remplit alors sa plaque ; 10 à 11 points
  débordent aussi de « MULTI JOUEURS », « CHAMPIONNAT PERSONNALISE » et « OPTIONS GRAPHIQUES ».
- **Restent à 7,5** : menus 32 et 51 (libellés trop longs), étiquettes de circuits, « COM », cases
  de chiffres des menus 17 et 53. Restent à 6,5 : écrans réseau, aide F1, menu 54.
- **Enfoncés réduits à 7,5** : 13 images dont la plaque enfoncée, plus étroite, ne contient pas
  le libellé à 9,25 (MULTI JOUEURS, OPTIONS GRAPHIQUES, MENU PRECEDENT, MENU PRINCIPAL du menu 16,
  CHARGER du menu 26, NOUVEAU du menu 40, ANSWER, GAME SERVICE). Vus sur les images, pas en jeu.

Contrôle : 593 images, 983 textes, même exception unique (« 13 » enfoncé du menu 17).

### Textes dynamiques : proposition, non faite

Noms, temps et valeurs (« J o u e u r  1 ») gardent les largeurs de la police du jeu :
`HudFont::measure` et `HudFonts::place` (`crates/open-pod-hud/src/fonts.rs`) avancent de la
largeur de la boîte du glyphe, et Saira, plus étroite, y est centrée. Proposition : une table
d'avances facultative par police, remplie par `open-pod-nitro` en style `vector`, que ces deux
fonctions lisent (centrages et colonnes suivent). Sans table : comportement amont. Menus
seulement, chiffres de largeur égale pour garder les temps alignés. À vérifier : avances
entières sur la grille 640×480, donc arrondi jusqu'à un demi-point par lettre.

## Résultats et captures

Captures hors dépôt (images du jeu) dans `C:\Users\gbril\Documents\pod-fork\nitro-captures\`,
course sur Beltane (AV1, 3 adversaires, dégâts globaux, 900 pas) et menus, en 2560×1440 :

| Fichier | Contenu |
| --- | --- |
| `ui-hd-cockpit-origine-anime-x4plus-animevectoriel.png` | cockpit (vitesse, rapport, jauges ; panneau des dégâts et carte), 4 versions côte à côte |
| `ui-hd-cockpit-zoom-compteur.png`, `ui-hd-cockpit-zoom-degats.png` | zooms ×2 au plus proche |
| `ui-hd-course-2560x1440-{orig,anime,x4plus,anime-vector}.png` | images entières |
| `ui-hd-menu-principal-…`, `ui-hd-menu-voiture-…`, `ui-hd-menu-3-…` | menus 0, 24 et 3, origine / anime / x4plus |
| `ui-hd-menu{0,24}-2560x1440-{orig,anime,x4plus}.png` | menus entiers |

Constats (vus sur captures, pas en mouvement) :

- Journal : `interface pack glyph pages: habille.PAG 0…3, polka.PAG 0` en course, `Gothic3.pag
  0…2` et `792 menu pictures` aux menus ; aucun avertissement.
- **Cockpit** : panneaux, vis, cadres et chiffres du compteur et du rapport nettement plus nets,
  contours lisses, **sans halo** autour des dessins transparents ; mise en page identique au
  pixel près. La silhouette bleue de la voiture (traits droits de 1 texel) change peu : elle
  était déjà nette, agrandie au plus proche.
- **Menus** : libellés peints (« UN JOUEUR », « MULTI JOUEURS », « VOITURE ») nets à 1440p ;
  `anime` lisse beaucoup la rouille et les textures (aspect peint), `x4plus` garde plus de grain
  mais un peu de bruit. **Choix subjectif laissé à Guillaume** : les deux packs restent
  disponibles.
- `anime` + police vectorielle : panneaux du pack, chiffres redessinés.

## Points d'intégration au code amont

- `crates/open-pod-render/src/menu.rs` : type `HdPictures` (fonction qui donne l'image HD d'une
  `Picture`), paramètre de plus à `GpuMenu::upload_with` (déjà propre à Nitro) ; chaque image
  garde sa taille du jeu et son rapport de texels (`Sprite`). Sans pack : comportement amont.
- `crates/open-pod-render/src/hud.rs` : inchangé (`GlyphPages` existait pour les polices).
- `apps/game/src/nitro.rs` : `hd_pictures`, `interface_pack`, `glyph_pages` (pack puis police) ;
  `apps/game/src/menus.rs` : un argument.
- `crates/open-pod-nitro` : `ui_pack.rs` (format, empreintes, saignement, alpha, écart),
  `texture_pack.rs` (`Manifest::pictures`, `Manifest::glyph_pages`, `TexturePack::root`,
  erreur `PictureSize`, `Fnv`), `fonts.rs` (`font_pages_on`), `cockpit.rs` (mots, pastilles, compte-tours, radar),
  `config.rs` (`[interface]`).
- `apps/nitro-pack/src/interface.rs` : les deux sous-commandes.

Purement visuel : rien ne touche la simulation, le réseau, les replays ni les fantômes.

## Tests

- Sans données : empreinte d'image, saignement, alpha borné au dessin, écart (bruit / agrandi),
  lecture d'un pack d'images par empreinte (taille fausse = erreur), `[interface]` dans
  `nitro.toml`.
- Avec données (`OPEN_POD_DATA_DIR`) : page du pack sous la police d'origine et sous la police
  vectorielle (y compris page de 2048 ramenée à 1024), correspondance des pages par empreinte ;
  mots (cinq langues, deux unités, deux tailles), pastilles, segments et voitures du radar (habitacle à sa
  place d'origine) redessinés, rien d'autre de changé.

## Validation manuelle

1. `[interface] pack = ".../packs/ui-hd/anime"`, lancer le jeu : menus (principal, choix de la
   voiture et de la piste, options, records), écran de chargement.
2. Course : cockpit (vitesse, rapport, jauges), silhouette et marques de dégâts (avec dégâts),
   carte, classement ; écran partagé (HUD à demi-taille).
3. Refaire avec `x4plus`, puis sans `[interface]` : rendu identique à open-pod.

## Bords des dessins agrandis

Le filtrage lisse lisait un demi-texel au-delà de la case d'un dessin et ramenait la couleur de son
voisin sur la page : fins traits d'un pixel au bord des panneaux du HUD, légers cadres autour de
lettres, avec ou sans pack. `open-pod-render/src/hud.rs` (`clamped`) dessine donc chaque glyphe
d'une page agrandie en neuf morceaux, dont les bords répètent les derniers texels propres au
glyphe. Mêmes places et mêmes tailles ; les pages d'origine, non lissées, se dessinent comme avant.
Les textes des menus passent par le même code.

## Limites

- Les images sont devinées par un agrandisseur : textes peints plus nets mais parfois arrondis,
  textures rouillées lissées ; à juger par Guillaume.
- Tracé de la carte non lissé (traits aliasés, comme l'original) ; un lissage demanderait du MSAA
  ou des traits antialiasés : non fait (petit, et hors des plaintes).
- Mémoire : une image de fond 640×480 en ×4 occupe ~26 Mo de texture avec mipmaps ; les aperçus
  de pistes et voitures (chargés au démarrage des menus) sont agrandis aussi.
- Non vérifié : autres langues que le français (mêmes empreintes attendues pour les images
  communes, les autres images de leur dossier sont aussi dans l'export), POD Platinum, Linux et
  macOS.
