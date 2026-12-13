# Particules : fumée et flamme du nitro, étincelles et débris des chocs

Statut : **conception**, rien n'est implémenté. Demande de Guillaume du 13 décembre 2026
(`ROADMAP-NITRO.md` §2) ; les étincelles et débris des chocs sont prévus au §3.

## Ce qui existe dans open-pod

- **Fumée des pneus** (`open-pod-physics/src/smoke.rs`, rendu `GpuSmoke` dans
  `open-pod-render/src/gpu.rs`) : reproduction exacte du jeu de 1997. Des anneaux de sommets
  en virgule fixe, émis au contact des roues qui dérapent, qui s'écartent et pâlissent ; dessinés
  en mélange additif après les voitures. Cette fumée fait partie de l'état de la voiture
  (`Car::smoke`), elle est donc calculée au pas de la simulation.
- Pas d'étincelles, de débris ni de flamme.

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

Les trois ne diffèrent que par les réglages des recettes ; la variante retenue sera la valeur
par défaut, les autres restent possibles via `nitro.toml`.

## Coût et performances

Quelques centaines de particules à l'écran au plus (nitro ~200, gros choc ~60), un seul appel
de dessin par mode de mélange. Négligeable devant la piste ; à mesurer avec les textures HD
actives (roadmap §5).
