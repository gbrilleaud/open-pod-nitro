# Bruitages de Nitro

Statut : implémenté et testé hors du jeu le 17/12/2026 (`feature/nitro-sounds`). Écouté en WAV
seulement, **pas encore entendu en course**.

## Ce qu'on entend

| Son | Quand | Où |
| --- | --- | --- |
| « pfiiiuuuu » (gaz du NOS) | le tick où le nitro de rattrapage part (course solo, championnat) | au centre, comme la voiture du joueur |
| « crack » (3 variantes) | chaque choc qui fait des étincelles (vitesse de rapprochement ≥ `HIT_FROM`, 1,5 m/s) | au point de contact |
| raclement en boucle | tant qu'un frottement fait son flux d'étincelles (glissement ≥ `SCRAPE_FROM`, 4 m/s), coupures de ≤ `SCRAPE_GAP` ticks comprises | au point de contact, suit le frottement |

- Le crack est plus fort quand le choc est dur (0,2 à 1, saturé 12 m/s au-delà du seuil). Sa
  hauteur varie de ±12 %. Un même contact ne recraque qu'après 8 ticks, ou s'il est 1,5 fois plus
  fort. Au plus 3 cracks par tick, les plus forts.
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
- Crack (0,4 s) : un clic, une salve de bruit aigu, cinq modes de métal frappé (1,1 à 7,2 kHz,
  décalés selon la variante), un coup sourd et quelques grains de débris.
- Raclement (boucle de 1,2 s) : un bruit passe-bande errant autour de 2,6 kHz, rendu rugueux, avec
  un crépitement d'environ 90 grains par seconde, un léger crissement à 3,3 kHz et un grondement.
  La fin est fondue dans le début (puissance constante, 0,15 s) : la boucle n'a pas de raccord.

Le mixeur fait entrer chaque nouvelle voix en fondu sur 1/60 s. Les sons ponctuels commencent donc
par 18 ms de silence, pour que le clic du crack reste net.

Pour écouter les sons sans le jeu :

```bash
NITRO_SOUNDS_DIR=chemin/vers/dossier cargo test -p open-pod-nitro write_wavs -- --ignored
```

Le test écrit `nitro-nos.wav`, `crack-1..3.wav` et `frottement-3s.wav` (trois tours de la boucle).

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
