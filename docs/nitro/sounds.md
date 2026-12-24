# Bruitages de Nitro

Statut : implémenté et testé hors du jeu le 17/12/2026 (`feature/nitro-sounds`). Écouté en WAV
seulement, **pas encore entendu en course**.

## Ce qu'on entend

| Son | Quand | Où |
| --- | --- | --- |
| « pfiiiuuuu » (gaz du NOS) | le tick où le nitro de rattrapage part (course solo, championnat) | au centre, comme la voiture du joueur |
| choc sourd (3 variantes × 3 forces) | chaque choc qui fait des étincelles (vitesse de rapprochement ≥ `HIT_FROM`, 1,5 m/s) | au point de contact |
| raclement en boucle | tant qu'un frottement fait son flux d'étincelles (glissement ≥ `SCRAPE_FROM`, 4 m/s), coupures de ≤ `SCRAPE_GAP` ticks comprises | au point de contact, suit le frottement |

- Le choc est plus fort quand il est dur (0,2 à 1, saturé 12 m/s au-delà du seuil). Il est aussi
  plus grave et plus long (`crack_tier`) : léger sous 4,5 m/s, moyen jusqu'à 10,5 m/s, fort
  au-delà. Sa hauteur varie de ±8 %, assez peu pour que le boum reste grave. Un même contact ne
  rejoue qu'après 8 ticks, ou s'il est 1,5 fois plus fort.
- Pas de saturation dans les carambolages : au plus 3 chocs par tick (les plus forts),
  chacun à 1/√n quand ils partent ensemble, et au plus 5 chocs lancés dans la dernière
  demi-seconde.
- Le Dolby du mixeur limite la voie arrière à 100–7000 Hz : les chocs n'y vont pas (`rear` à 0),
  pour garder leur grave quand ils sont derrière la caméra.
- Le raclement monte en volume et en hauteur avec la vitesse de glissement (saturé 30 m/s
  au-delà du seuil). Une voiture contre les murs fait un seul raclement (toutes ses parties
  ensemble), une paire de voitures en fait un autre. Au plus 4 raclements à la fois. Pendant une
  coupure, il baisse de 40 % par tick puis s'arrête.

## Fabrication

`crates/open-pod-nitro/src/sounds.rs` : synthèse à 44,1 kHz, à partir d'un bruit xorshift à graine
fixe et de filtres d'état (SVF trapézoïdal). Aucun enregistrement, rien du jeu original : pas de
question de licence. Les mêmes échantillons sont produits sur chaque machine.

- NOS (1,5 s) : un coup sourd à 70 Hz et une bouffée d'air à l'ouverture, puis un souffle passe-bande
  dont la fréquence descend de 7,9 kHz à 900 Hz (« fiii » vers « uuu »). Il est soutenu par de l'air
  aigu, un corps grave et un sifflement faible qui descend aussi.
- Choc, conception A « sourd » (`Design::Thud`, retenue le 23/12/2026 à la demande de Guillaume :
  « un truc qui ferait résonner mon caisson de basses ») :
  - une sinusoïde qui descend en 35 ms de 2,6 fois sa hauteur vers 40 à 53 Hz (plus grave quand
    le choc est fort) et sonne 0,1 à 0,18 s de constante de temps ;
  - son octave (80 à 110 Hz), pour les petites enceintes, et un coup de bruit filtré sous 160 Hz ;
  - au-dessus : un clic court, net, pour rester calé sur l'image, puis trois modes de métal
    (420 à 1250 Hz) et des grains de débris, assourdis sous 2,5 kHz.
  - `bass` multiplie toute la partie grave (sinus, octave, coup filtré). L'échelle est celle de
    `bass = 1` (le défaut est 2 depuis le 24/12/2026), donc moins de grave rend le son plus discret, pas plus fort ailleurs ; au-delà, la
    crête est limitée à 0,95. Un passe-haut à 18 Hz retire toute composante continue.
- Deux autres conceptions restent dans le code pour comparer (`write_wavs`) : B « carrosserie »
  (boum à 45 Hz, choc à 130 Hz, tôle froissée) et C « grondement » (sub à 36 Hz et bruit grave,
  plus lointain).
- Raclement (boucle de 1,2 s) : un bruit passe-bande errant autour de 2,6 kHz, rendu rugueux, avec
  un crépitement d'environ 90 grains par seconde, un léger crissement à 3,3 kHz et un grondement.
  La fin est fondue dans le début (puissance constante, 0,15 s) : la boucle n'a pas de raccord.

Le mixeur fait entrer chaque nouvelle voix en fondu sur 1/60 s. Les sons ponctuels commencent donc
par 18 ms de silence, pour que le clic du crack reste net.

Pour écouter les sons sans le jeu :

```bash
NITRO_SOUNDS_DIR=chemin/vers/dossier cargo test -p open-pod-nitro write_wavs -- --ignored
```

Le test écrit `nitro-nos.wav`, `frottement-3s.wav` (trois tours de la boucle),
`impact-{A-sourd,B-carrosserie,C-grondement}-{1-leger,2-moyen,3-fort}.wav` et le choc retenu, fort,
avec `bass` à 0 et à 2.

Mesures du 23/12/2026 (filtres de Butterworth d'ordre 4, sur les WAV ; **non écouté**, aucune
oreille dans la boucle) :

| Son | Durée | Énergie < 120 Hz | 80–150 Hz | > 2 kHz dans les 30 premières ms |
| --- | --- | --- | --- | --- |
| ancien crack (3 variantes) | 0,42 s | 20 à 25 % | 5 à 8 % | 41 % |
| A sourd, léger / moyen / fort | 0,45 / 0,57 / 0,69 s | 50 / 68 / 82 % | 19 / 14 / 8 % | 5 / 2 / 2 % |
| B carrosserie, léger / moyen / fort | 0,52 / 0,66 / 0,79 s | 45 / 64 / 74 % | | 5 / 3 / 3 % |
| C grondement, léger / moyen / fort | 0,59 / 0,74 / 0,89 s | 80 / 85 / 88 % | | 3 / 1 / 1 % |
| A fort, `bass` 0 / 2 | 0,69 s | 1 / 82 % (crête 0,29 / 0,95) | | 45 / 1 % |

Le pic arrive 6 à 12 ms après le début, sous la durée d'une image. Le son retombe à −20 dB de sa
crête en 0,19 à 0,35 s, selon la force. Le raclement n'a que 1 % de son énergie sous 120 Hz : il
ne recouvre pas le boum.

## Intégration au jeu

- `apps/game/src/nitro_sounds.rs` : `NitroSounds` fait les `Sample` du mixeur et transforme les
  `Cue` en `Command` (Start, Update, Stop). Les voix sont placées comme celles du directeur du jeu :
  auditeur le plus proche, volume selon la distance, panoramique, arrière pour le Dolby. Leurs
  numéros partent de 2^62, loin de ceux du directeur, qui comptent depuis 1.
- `apps/game/src/audio.rs` : `RaceAudio` garde ses auditeurs du tick et une `Option<NitroSounds>`.
  `nitro_tick` est appelé après `update`, et `drain` enchaîne ses commandes après celles du jeu.
- `apps/game/src/impacts.rs` : `RaceImpacts::heard` donne les contacts du tick, regroupés pour le son
  (une voiture contre les murs, une paire de voitures).
- `apps/game/src/nitro.rs` : `SoloNitro::fired` signale le tick où le nitro démarre (front montant).
- `session.rs` (`update_audio`, ticks joués une première fois seulement) et `race_loop.rs`
  (création avec l'audio de la course).

Le mixeur, le directeur et les banques de sons d'open-pod ne changent pas. La pause et la fin de
course coupent ces voix comme les autres, et le volume des effets du menu s'y applique.

## Réglages

```toml
[sounds]
enabled = true   # false : les sons du jeu seulement
nitro = 1.0      # 0 (muet) à 2
impacts = 1.0    # 0 (muet) à 2
```

Relu à chaque course. Les sons des chocs dépendent des étincelles : avec `[impacts] enabled = false`,
il n'y a ni crack ni raclement.

## Simulation, réseau, replays

Rien n'est lu par la simulation. Les sons des chocs ne sont produits que lors du premier passage
d'un tick (pas lors des retours en arrière du réseau). En écran partagé, chaque son est entendu
depuis la caméra la plus proche, comme les sons du jeu.

## Limites

- Les niveaux (`CRACK_LEVEL`, `GRIND_LEVEL`, `NOS_LEVEL`) sont estimés sur l'échelle du jeu, pas
  encore réglés à l'oreille en course.
- Pas de Doppler sur ces sons.
- Le NOS ne se place pas dans l'espace : le nitro n'existe que pour le joueur 1, que la caméra suit.
