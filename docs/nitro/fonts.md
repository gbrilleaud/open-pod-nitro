# Polices : textes des menus et du HUD

Statut : **implémenté et testé** (variante D, choisie par Guillaume le 14 décembre 2026), vu en
jeu sur captures (menus et course sur Beltane, 2560×1440). Activé par défaut depuis le 24/12/2026.

## Ce qui existe dans open-pod

- Deux fichiers de polices bitmap du jeu, décodés par `open-pod-formats/src/hud/font.rs` :
  `HABILAGE.BP3` pour le HUD (pages `habille.PAG`, `polka.PAG`) et `FNT_MENU.BP3` pour les
  menus (`Gothic3.pag`, dont les rayures parasites sont effacées par
  `open-pod-data/src/glyph_stripes.rs`). Chaque police associe des caractères à des rectangles
  de pages de 256×256 texels palettisées (index 0 transparent).
- Les pages du HUD contiennent à la fois des lettres et des images : panneaux, cadrans,
  jauges. Plusieurs « polices » du HUD (`typo020` à `typo024`, `typo028` à `typo032`) sont en
  réalité des jeux d'images.
- Mise en page : `open-pod-hud/src/fonts.rs` (`HudFonts::place`) place chaque glyphe sur la
  grille 640×480 avec la largeur de sa boîte ; aucun crénage.
- Dessin : `open-pod-render/src/hud.rs` (`GpuHud`) envoie chaque page au GPU en filtrage
  **Nearest** et dessine chaque glyphe comme un quad mis à l'échelle de la fenêtre ;
  `open-pod-render/src/menu.rs` (`GpuMenu`) réutilise `GpuHud` pour les textes des menus.

**Constat important** : les libellés fixes des menus (« UN JOUEUR », « OPTIONS »,
« VOITURE », « ACCELERATION »…) ne viennent pas des polices : ils sont peints dans les images
d'écran des menus. Les polices servent aux textes variables : nom de la voiture,
statistiques, nom du joueur, valeurs d'options, records, et tout le HUD en course. Améliorer
les libellés peints demanderait d'agrandir les images d'écran, hors périmètre de ce lot.

## Variantes présentées (planches `pod-fork/nitro-captures/polices-*.png`, hors dépôt)

| | Variante | Principe | Verdict |
| --- | --- | --- | --- |
| A | Origine | pages du jeu, pixels nets | conservée, au choix |
| B | Real-ESRGAN ×4 | pages agrandies hors du jeu (modèle `realesrgan-x4plus-anime`, couleurs et couverture traitées séparément), chargées comme un pack | non retenue |
| C | Lissage par champ de distances | contours des glyphes d'origine lissés au chargement (distance signée, cœur clair et liseré lissés séparément) | non retenue |
| D | Police vectorielle | lettres, chiffres et ponctuation redessinés à partir d'une police libre | **retenue** |

Le code des variantes B et C a été retiré après le choix ; il reste dans l'historique de la
session (note de reprise dans `NITRO-PROGRESS.md`) si l'on veut le reprendre.

## Variante D : comment elle marche

`open-pod-nitro/src/fonts.rs` produit, pour chaque fichier de polices, des pages de
remplacement `scale` fois plus grandes que celles du jeu (4 par défaut, soit 1024×1024) :

1. Chaque page d'origine est agrandie au plus proche voisin : les images du HUD (panneaux,
   cadrans) gardent exactement leur dessin.
2. Les polices qui écrivent du texte, c'est-à-dire celles qui ont les dix chiffres
   (`typo025`, `typo026`, `typo027`, `typo040`, `Typo041` à `Typo043`), voient leurs lettres,
   chiffres et ponctuations redessinés dans la boîte d'origine :
   - hauteur des capitales et ligne de base lues sur les glyphes d'origine (médianes) ;
   - glyphe centré horizontalement sur l'encre d'origine, comprimé s'il déborde de la boîte ;
     la ponctuation est centrée verticalement sur l'encre d'origine (le `"` des secondes du HUD
     a une boîte à peine plus haute que lui) ;
   - couleurs de la police d'origine : teinte claire la plus fréquente pour le remplissage,
     teinte sombre la plus fréquente pour un liseré d'un texel d'origine (absent si la police
     n'a pas de teinte sombre, comme le vert de `Typo041`).
3. `open-pod-render` dessine ces pages en filtrage trilinéaire (mipmaps), le rectangle source
   multiplié par le rapport de taille. La mise en page, les largeurs et les espacements
   restent ceux du jeu.

Les pages sont calculées au chargement des menus et de chaque course (environ 1 s en debug sur
ce poste pour les deux fichiers). Mémoire GPU : 8 pages de 1024² RGBA avec mipmaps, environ
45 Mo à `scale = 4`.

### La police : Saira Semi Condensed SemiBold

- Fichier : `crates/open-pod-nitro/fonts/SairaSemiCondensed-SemiBold.ttf`, intégré au binaire
  (`include_bytes!`), non modifié. Source : dépôt `google/fonts`, dossier
  `ofl/sairasemicondensed`.
- Licence : SIL Open Font License 1.1 (`crates/open-pod-nitro/fonts/OFL.txt`), qui autorise
  la redistribution et l'intégration dans un logiciel, y compris GPL, à condition de joindre
  la licence. « Saira » est un nom réservé : une version modifiée devrait changer de nom. Les
  scripts de packaging copient la licence dans `licenses/saira/` et `NOTICE` la mentionne.
- Pourquoi elle : sept polices OFL comparées sur les mêmes mots que les glyphes de POD
  (Archivo Narrow, Asap Condensed, Encode Sans Condensed, Fira Sans Condensed, PT Sans Narrow,
  Saira Semi Condensed, Signika). Saira est étroite comme les glyphes de POD (dont les boîtes
  sont étroites), a un « g » à une boucle et un « t » simple comme eux, et une allure
  technique qui convient à un jeu de course. La graisse SemiBold garde des traits lisibles
  avec le liseré sur les petites tailles du HUD.
- Rastérisation : crate `ab_glyph` 0.2 (Apache-2.0, Rust pur ; dépendances `ab_glyph_rasterizer`,
  `owned_ttf_parser`, `ttf-parser`, MIT/Apache-2.0).

## Réglage (`nitro.toml`, dans le dossier de sauvegarde)

```toml
[fonts]
style = "vector"   # par défaut ; "original" : polices du jeu telles quelles
scale = 4          # taille des pages par rapport à celles du jeu, de 2 à 8
```

`scale = 4` reste net jusqu'à un écran de 1920 pixels de haut (l'interface 640×480 y est
agrandie 4 fois) ; au-delà, monter à 6 ou 8 (plus de mémoire, chargement plus long). Une valeur
hors limites revient à 4 avec un avertissement dans le journal. Le réglage s'applique au
prochain chargement des menus ou de la course.

## Points d'intégration au code amont

- `open-pod-render/src/hud.rs` : type `GlyphPages`, fonction `GpuHud::upload_with` ;
  `GpuHud::upload` l'appelle sans remplacement (comportement d'origine). Le rectangle source
  des glyphes est multiplié par la taille relative de la page (1 pour celles du jeu).
- `open-pod-render/src/menu.rs` : `GpuMenu::upload_with`, même principe.
- `apps/game/src/hud.rs` et `apps/game/src/menus.rs` : une ligne chacun pour obtenir les pages
  (`crate::nitro::glyph_pages`) et appeler `upload_with`.
- `packaging/*/build.sh` : copie de la licence de la police ; `NOTICE` : mention de la police.

Rien ne touche la simulation, le réseau, les replays ni les fantômes : c'est purement visuel.

## Tests

- `open-pod-nitro` (sans données) : réglages par défaut et hors limites, lecture de `[fonts]`
  et refus d'une valeur inconnue, couleurs et liseré d'un glyphe redessiné.
- `open-pod-nitro --test fonts` (avec `OPEN_POD_DATA_DIR`) : toutes les pages des deux fichiers
  reviennent en 1024², la lettre `R` de `typo027` change, un texel d'un panneau du HUD reste
  identique.

## Validation manuelle

1. Mettre `[fonts]` / `style = "vector"` dans `nitro.toml`, lancer le jeu.
2. Choix de la voiture : nom, statistiques, nom du joueur.
3. Course : classement, chronos (signes `'` et `"`), tours, vitesse et rapport.
4. Écran partagé : textes à demi-taille du HUD.
5. Records et résultats : longues listes de noms et de temps.
6. Remettre `style = "original"` : rendu identique à open-pod.

Limites : le dessin des lettres n'est plus celui de POD (choix assumé) ; les caractères absents
de la police ou hors lettres, chiffres et ponctuation courante gardent l'image du jeu ; les
libellés peints dans les images de menus ne changent pas (voir `interface-hd.md` : un pack
d'interface les agrandit, et la police vectorielle se dessine alors par-dessus ses pages).
