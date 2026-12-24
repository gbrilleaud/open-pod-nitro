# Chocs : étincelles et débris

Statut (16 décembre 2026) : **implémenté et testé** (tests automatiques), **vu en course** sur
un premier réglage. **Variante C retenue** par Guillaume le 16 décembre 2026, avec la consigne
d'aller plus loin (« Michael Bay ») : elle est devenue le défaut et a été poussée (plus
d'étincelles et d'éclats, éclair sur les chocs durs). Les deux derniers réglages ont été écrits
sans lancer le jeu, à la demande de Guillaume (poste occupé) : **non revus en course**.

`ROADMAP-NITRO.md` §3, première partie : des étincelles et des débris au point de contact entre
deux voitures ou contre un mur, modulés selon le choc ; la déformation de carrosserie est
inchangée ; un frottement prolongé donne un effet continu.

## Ce que la physique sait déjà

- **Contre un mur** (`open-pod-physics/src/walls.rs`) : à chaque tick, `Car::contacts` teste la
  sphère de chaque pièce (4 roues + point du châssis) contre les faces de mur proches. Une pièce
  qui y entre garde sa profondeur, la normale du mur et le rebond (`Part::col_depth`,
  `col_normal`, `col_bounce`) jusqu'au tick suivant, où `wall_impulses` en tire l'impulsion et les
  dégâts. Le rebond d'un mur (`WALL_BOUNCE`, 1,1) est le seul au-dessus de 1 : la route
  (châssis qui touche le sol, 0,3) et les faces trop raides pour les roues (1,0) restent en
  dessous.
- **Entre voitures** (`collide.rs`) : `collide_all`, après les ticks de toutes les voitures,
  cherche le recouvrement des boîtes de chaque paire : point de contact, normale A → B,
  profondeur. Il pousse ensuite les voitures de part et d'autre : le contact n'existe plus
  après lui.
- **Durée d'un frottement** : rien ne la compte dans la physique. Constaté en course : contre
  un mur, le contact revient à chaque tick tant que la voiture longe le mur (69 ticks à
  240 km/h sur BELTANE) ; entre voitures, de 1 à 120 ticks, parfois avec des trous d'un tick.

## Exposition en lecture seule

`open-pod-physics/src/touch.rs` (module Nitro, seul ajout dans la crate avec la visibilité
`pub(crate)` de `WALL_BOUNCE`) :

- `Car::wall_touches()` : les pièces contre un mur après le tick, chacune un `Touch` ;
- `car_touch(a, b)` : le contact de deux voitures tel que `collide` le trouverait, à appeler
  **avant** `collide_all`.

`Touch` : point, normale (de l'obstacle vers la voiture), vitesse d'approche (m/s, 0 si la
voiture s'éloigne), glissement le long de l'obstacle (m/s), vitesse du point de contact. Ces
fonctions prennent les voitures par référence partagée et ne font que relire l'état : la
simulation, les replays, les fantômes et le réseau sont ceux d'open-pod, bit à bit. Le calcul
de `car_touch` refait celui de `collide` (28 paires à 8 voitures : négligeable).

## Effet

`open-pod-nitro/src/impacts.rs`, sur le moteur de particules partagé avec le nitro :

| | Déclenchement | Nombre (intensité 1) | Direction |
| --- | --- | --- | --- |
| Gerbe d'un choc | approche > 1,5 m/s | 6 par m/s au-delà, 140 au plus ; vitesse ×0,6 à ×2,5 | hors de l'obstacle, vers le haut, un peu dans le sens du glissement |
| Débris + poussière | approche > 8 m/s (≈ 30 km/h) | 2,5 par m/s au-delà, 35 au plus ; poussière : un tiers | vers le haut et hors de l'obstacle ; ils retombent et rebondissent |
| Éclair (style C) | approche > 8 m/s | 1, 2 à 25 m/s, 3 à 50 m/s | lueur blanc-orangé de 3 unités au contact, 6 à 9 ticks |
| Flux d'un frottement | glissement > 4 m/s (≈ 15 km/h) | 0,3 par tick par m/s, 18 par tick au plus | bas le long de l'obstacle, vers le haut, traîne derrière le contact |

Style C : en plus, 0,6 éclat rougeoyant par étincelle (gerbe et flux), qui vit 1 à 1,6 s,
tombe et rebondit en refroidissant.

- Les particules héritent du mouvement du contact le long du mur (pas de la vitesse qui entre
  dans le mur) ; celles qui partiraient dans l'obstacle sont renvoyées.
- Entre deux voitures, la moitié part de chaque côté.
- Un frottement (même pièce, même paire) continue à travers des trous de 6 ticks au plus ; les
  fractions de particules sont reportées d'un tick à l'autre.
- Les particules avancent au tick de la simulation, pas à l'image ; un tick rejoué par le
  réseau (rollback) n'émet ni n'avance rien.

Moteur : `Recipe` gagne `streak` (étincelle dessinée en traînée de 4 sprites le long de sa
vitesse) et `bounce` (rebond sur un sol plat sous le point d'émission) ; `Particles` gagne
`burst_scaled` et `reflect_since`. Le nitro garde ses recettes (`streak` 0, pas de rebond).

## Variantes

| Style (`nitro.toml`) | Variante | Aspect |
| --- | --- | --- |
| `short` | A | étincelles courtes et vives, rondes |
| `trails` (**défaut** depuis le 24/12/2026, à l'intensité 4) | B | moins d'étincelles, plus longues, dessinées en traînées |
| `shards` (premier défaut) | C | étincelles à courte traînée, éclats de métal incandescents qui tombent et rebondissent, éclair sur les chocs durs |

Toutes ajoutent les mêmes débris et la même poussière sur un choc dur. Captures (premier réglage,
hors dépôt, `pod-fork/nitro-captures/chocs-*-reglage1.png`) : 4 vues du même instant, en haut
à gauche sans effet, en haut à droite A, en bas à gauche B, en bas à droite C. Frottement à
240 km/h contre le mur droit, choc frontal à 57 m/s, 30 ticks après le choc.

Constats sur ce premier réglage : étincelles visibles mais petites ; sur la bordure jaune et le
mur clair, le mélange additif les fait presque disparaître ; débris sombres invisibles sur le sol
sombre ; la gerbe du choc partait derrière la voiture. Le réglage actuel (non revu en course)
agrandit les sprites, allonge les vies, relève la gerbe et éclaircit les débris.

## Réglages

```toml
[impacts]
enabled = true     # false : pas d'étincelles ni de débris
intensity = 4.0    # nombre de particules, 0 à 4
style = "trails"   # "trails" (défaut), "shards" ou "short"
```

Relu à chaque course. Toutes les courses, y compris écran partagé, championnat et réseau : les
particules sont dessinées dans chaque vue. Les records ne sont pas touchés.

## Coût

Au plus 375 particules vivantes vues en course avec le premier réglage de C ; le réglage
poussé en lance à peu près deux fois plus, d'où un plafond relevé à 2 048 (au-delà, une gerbe
perd ses dernières particules). Un appel de dessin par mode de mélange et par vue, comme le nitro. Le coût en
temps d'image n'a **pas** été mesuré (les captures passent par `--drive-ticks`, qui ne mesure
pas l'image) ; à vérifier avec `frame_stats`, surtout en écran partagé.

## Limites

- Le châssis qui racle le sol (atterrissage, bosse) ne fait pas d'étincelles : seuls les murs
  et les voitures.
- Le point de contact d'un mur est au bord de la sphère d'une roue ou du châssis, à hauteur de
  son centre, pas sur la carrosserie.
- Les débris rebondissent sur un sol plat supposé 0,4 sous le contact, pas sur la vraie piste.
- Pas de son nouveau : le choc garde le son d'open-pod.
