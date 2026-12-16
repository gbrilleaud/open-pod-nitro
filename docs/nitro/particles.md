# Particules : fumée et flamme du nitro, étincelles et débris des chocs

Statut : **moteur et effet du nitro implémentés** (variante C, choisie par Guillaume le
13 décembre 2026), testés et vus en jeu sur une capture ; réglage fin à valider par Guillaume.
Étincelles et débris des chocs (`ROADMAP-NITRO.md` §3) : implémentés sur le même moteur, voir
`docs/nitro/impacts.md`.

## Ce qui existe dans open-pod

- **Fumée des pneus** (`open-pod-physics/src/smoke.rs`, rendu `GpuSmoke` dans
  `open-pod-render/src/gpu.rs`) : reproduction exacte du jeu de 1997. Des anneaux de sommets
  en virgule fixe, émis au contact des roues qui dérapent, qui s'écartent et pâlissent ; dessinés
  en mélange additif après les voitures. Cette fumée fait partie de l'état de la voiture
  (`Car::smoke`), elle est donc calculée au pas de la simulation.
- Pas d'étincelles, de débris ni de flamme (Nitro les ajoute).

On ne touche pas à la fumée des pneus : elle est fidèle à l'original et vérifiée par des traces
bit à bit.

## Principe proposé

Un petit moteur de particules **purement visuel**, partagé par tous les effets Nitro :

- **Une particule** : position, vitesse, âge, durée de vie, taille au début et à la fin,
  couleur et opacité qui s'éteignent avec l'âge, rotation éventuelle.
- **Une recette** (preset) décrit un effet : nombre de particules par tick, durée de vie, cône
  et vitesse d'éjection, gravité (négative pour la fumée qui monte), freinage dans l'air,
  couleur, forme et mode de mélange.
- **Un émetteur** : une recette, un point et une direction dans le repère de la voiture
  (l'échappement pour le nitro, le point de contact pour un choc).
- **Quatre formes** suffisent : bouffée ronde et douce (fumée, poussière), lueur additive
  (flamme), trait étiré le long de la vitesse (étincelle), petit éclat qui tourne et rebondit
  (débris).

Chaque effet est une combinaison de recettes sur le même moteur :

| Effet | Recettes |
| --- | --- |
| Nitro | fumée + flamme (+ quelques étincelles en variante B) |
| Choc contre un mur ou une voiture | étincelles + débris + poussière, nombre et direction selon la force et la normale du choc |
| Frottement prolongé | étincelles en continu au point de contact |
| Projections météo (§4, plus tard) | mêmes formes, recettes eau, boue, neige |

## Où le mettre

- La logique (particules, recettes, avance d'un tick) va dans la crate `open-pod-nitro`, sans
  raylib, en `f32`, avec son propre générateur aléatoire graine fixe : testable comme le reste.
- Le dessin va dans `open-pod-render` : un tampon de quads orientés vers la caméra, mis à jour
  à chaque image, dessiné après les voitures comme la fumée des pneus (additif pour la flamme
  et les étincelles, alpha pour la fumée et les débris), sans écrire la profondeur.
- Les émetteurs sont alimentés depuis `apps/game` : le nitro lit l'état du boost
  (`SoloNitro`), les chocs liront les événements de collision déjà calculés par la physique.

## Déterminisme, réseau, records

Les particules ne sont **jamais** lues par la simulation : elles n'ont aucun effet sur la
trajectoire, les replays, le réseau ni les fantômes. Elles avancent au rythme des ticks de la
simulation (pas de l'image), donc l'effet a la même allure à 30 ou 144 images par seconde.

## Variantes à choisir (maquettes montrées le 13/12/2026)

- **A, discrète** : traînée de fumée grise fine, petite flamme bleue. Proche du style 1997.
- **B, arcade** : grosses bouffées sombres, flamme orange qui vacille, quelques étincelles.
- **C, postcombustion** : cône de flamme bleu-blanc plus long, fumée claire qui se dissipe vite.

Les trois ne diffèrent que par les réglages des recettes. **C est retenue** :
`NITRO_FLAME` et `NITRO_SMOKE` dans `crates/open-pod-nitro/src/particles.rs`. Les recettes ne
sont pas (encore) réglables dans `nitro.toml`.

## Implémentation

- `open-pod-nitro::particles` : `Particles` (particules vivantes, générateur xorshift à graine
  fixe, plafond `MAX_PARTICLES` = 2 048 par moteur, relevé pour les chocs), `Recipe`, `Emitter` (émission continue, fractions de
  particule reportées d'un tick à l'autre, vitesse de l'émetteur déduite de son déplacement),
  `exhaust` (milieu de l'essieu arrière, reculé d'un rayon de roue et relevé d'un demi : les
  voitures POD n'ont pas d'échappement dans leurs données).
- `open-pod-render::GpuParticles` : une texture ronde dégradée de 64², des billboards raylib,
  profondeur testée sans écriture, mélange alpha puis additif.
- `apps/game` : `SoloNitro::step` émet pendant la poussée et fait avancer les particules à
  chaque tick ; `Graphics::draw_view` les dessine après la fumée des pneus. Les voitures
  dessinées sont interpolées entre les deux derniers ticks : les particules, émises avant le
  dernier, sont dessinées un tick en arrière pour rester collées à la voiture.

Recettes de la variante C (unités ≈ mètres, vitesses par tick de ~1/60 s) :

| | Flamme (additive) | Fumée (alpha) |
| --- | --- | --- |
| par tick | 8 | 3 |
| vie (ticks) | 10–15 | 30–45 |
| vitesse de jet | 0,12–0,20 | 0,04–0,08 |
| demi-angle du cône | 0,12 rad | 0,5 rad |
| vitesse héritée de la voiture | 100 % | 50 % |
| taille début → fin | 0,8 → 0,15 | 0,5 → 2,2 |
| couleur | blanc bleuté → bleu | gris clair |
| opacité initiale | 1 | 0,5 |

## Coût et performances

Quelques centaines de particules à l'écran au plus (nitro ~200, gros choc ~60), un seul appel
de dessin par mode de mélange. Négligeable devant la piste ; à mesurer avec les textures HD
actives (roadmap §5).
