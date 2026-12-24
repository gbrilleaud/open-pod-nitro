# Nitro de rattrapage (jalon Beltane, `ROADMAP-NITRO.md` §2)

Statut : **logique implémentée et testée** ; **intégration au jeu écrite mais non compilée ni
jouée** sur le poste de développement (blocage B1 de `NITRO-PROGRESS.md`).

## Comportement

- Uniquement en **course simple ou championnat à un joueur** (championnat ajouté le
  16/12/2026, à la demande de Guillaume) : sans écran partagé, hors réseau, hors
  contre-la-montre et hors essai de réglages. Partout ailleurs, la course est
  celle d'open-pod.
- La jauge part **vide**. Elle se remplit, au pas de la simulation, dès le départ :
  le seuil de dégâts `damage_threshold` vaut 0 depuis le 24/12/2026, à la demande de Guillaume (10 %
  avant). Avec un seuil plus haut, il faut l'atteindre ; si les dégâts redescendent dessous
  (zone de réparation, `GARAG`), la charge s'arrête mais reste acquise.
- Durée de charge complète : 8 s pour une vitesse de pointe de 300 km/h, proportionnelle à la
  vitesse de pointe de la voiture avec son réglage de départ (6,4 s à 240 km/h, 9,6 s à 360).
- Jauge pleine + touche nitro (**Espace** par défaut) : un coup de pied de +35 km/h d'un coup (15 avant le 24/12/2026),
  puis pendant 2 s une poussée de 25 km/h par seconde qui ne passe pas par le moteur (elle
  continue au-delà de la vitesse de pointe) et +50 % de couple moteur en traction ; ensuite la
  jauge repart de zéro. Une pression avant que la jauge soit pleine ne fait rien. Pendant la
  poussée, en marche avant, le moteur ne freine plus (sinon, au-delà de la vitesse de pointe, le
  moteur en surrégime retiendrait la voiture) ; au point mort et en marche arrière, rien ne
  change.
- Pourquoi la poussée et le coup de pied (14/12/2026) : le seul surplus de couple ne se sentait
  pas. Près de la vitesse de pointe, la courbe du moteur ne donne presque plus rien, et 50 % de
  presque rien reste presque rien. La poussée passe par les roues au sol (couple = force ×
  rayon, comme la traction), sinon les pneus ramèneraient la caisse à la vitesse des roues ; à
  basse vitesse, quand le moteur prend déjà toute l'adhérence, elle fait surtout patiner. Le coup
  de pied s'ajoute directement à la vitesse de la caisse, roues au sol.
- Courses **sans dégâts** (facile, dégâts « off ») : rien ne peut franchir un seuil de dégâts ;
  par défaut la jauge se remplit alors dès le départ (`charge_without_damage`).
- Les temps d'une course avec nitro **ne sont pas enregistrés** dans les records (même mécanisme
  que le code `RACE`).
- La jauge s'affiche à droite de l'indicateur de dégâts (F6) et suit sa visibilité : gris =
  verrouillée, ambre = en charge, cyan clignotant = prête, blanc = poussée en cours.

## Réglages : `nitro.toml`

Fichier séparé dans le dossier de sauvegarde, à côté de `settings.toml` (les fichiers d'open-pod
refusent les clés inconnues : y ajouter une clé Nitro ferait retomber une build open-pod
partageant le dossier sur ses valeurs par défaut). Toutes les clés sont facultatives ; un
fichier absent donne les valeurs par défaut ; une valeur hors bornes est remplacée par sa valeur
par défaut avec un avertissement dans le journal.

```toml
[boost]
enabled = true               # false : courses d'open-pod
damage_threshold = 0         # % de dégâts à partir duquel la jauge se remplit (0–100 ; 0 : dès le départ)
charge_without_damage = true # course sans dégâts : remplissage dès le départ
charge_seconds = 8.0         # charge complète à reference_kmh…
reference_kmh = 300.0        # …proportionnelle à la vitesse de pointe de la voiture
boost_seconds = 2.0          # durée de la poussée
torque_gain = 0.5            # +50 % de couple en traction (0–4)
thrust_kmh_per_s = 25.0      # poussée hors moteur, km/h par seconde de nitro (0–200)
kick_kmh = 35.0              # coup de pied au déclenchement, km/h (0–200)
key = "Space"                # nom de touche comme dans controls.toml (pas une touche réservée)
pad_button = "B"             # bouton de manette, noms de controls.toml ; "none" : aucun
```

Un fichier complet et commenté, à copier dans le dossier de sauvegarde :
[`nitro.toml.example`](nitro.toml.example).

Pour isoler les essais Nitro d'une installation open-pod existante, lancer avec
`--save-dir <dossier>` ou `OPEN_POD_SAVE_DIR`.

### Vitesse de pointe de référence

La « vitesse de pointe avec le réglage de départ » est la vitesse à laquelle le moteur atteint
son régime maximal (1000 rad/s) en dernier rapport : `max_rpm × rayon moyen des roues / rapport
du dernier rapport` (`Car::geared_top_speed`). Elle découle de la valeur « vitesse » du réglage et
de la difficulté ; pour un réglage de vitesse *s* en difficile elle vaut 1,6 × (150 + *s*/2)
km/h. La traînée peut limiter la vitesse réellement atteinte en dessous. Exemple mesuré : AV1 en
normal, 284 km/h, charge complète en 450 ticks (7,6 s).

Variante « vitesse de pointe après dégâts » (roadmap, à comparer) : **non implémentée**. Dans
le portage, les dégâts n'altèrent ni le moteur ni les rapports ; la vitesse de pointe après
dégâts devrait être définie (mesure en course ? effet de l'usure des pneus ?) avant d'être
codée.

## Architecture et points d'intégration amont

| Où | Quoi | Taille |
| --- | --- | --- |
| `crates/open-pod-nitro` (nouvelle crate) | logique de charge/poussée (`boost.rs`), `nitro.toml` (`config.rs`), géométrie de la jauge (`gauge.rs`) | Nitro uniquement |
| `open-pod-physics/src/car.rs` | champs `Car::drive_boost`, `thrust_boost`, `kick_boost` (zéro par défaut) | +12 lignes |
| `open-pod-physics/src/tick.rs` | `take_kick()` après `update_wheel_frames`, `boosted_drive` après `engine_torque`, `add_thrust` après `split_torque` | +4 lignes |
| `open-pod-physics/src/nitro.rs` | `boosted_drive`, `add_thrust`, `take_kick`, `geared_top_speed` | nouveau fichier |
| `open-pod-hud/src/hud.rs` | `Hud::damage_place` + `DamagePlace` (boîte de l'indicateur de dégâts) | +40 lignes |
| `open-pod-render/src/hud.rs` | `layout_placement` (enveloppe publique de `placement`) | +8 lignes |
| `apps/game/src/nitro.rs` | `SoloNitro` : activation solo, touche, pas de simulation, dessin | nouveau fichier |
| `apps/game/src/session.rs` | champ `Session::nitro`, pas nitro avant le tick du joueur 1 | +9 lignes |
| `apps/game/src/race_loop.rs` | création dans `new_session`, verrou des records, lecture de la touche | +8 lignes |
| `apps/game/src/hud.rs` | dessin de la jauge après le HUD de la vue | +7 lignes |
| `crates/open-pod-nitro/src/particles.rs` | moteur de particules, recettes flamme et fumée, position de l'échappement | Nitro uniquement |
| `open-pod-render/src/particles.rs` | `GpuParticles` : sprites ronds face à la caméra | nouveau fichier |
| `apps/game/src/race_render.rs` | téléversement de `GpuParticles`, dessin après la fumée des pneus | +8 lignes |
| `apps/game/src/session.rs` | `Session::blend` (position entre deux ticks) | +5 lignes |

Choix autonomes :

- **Touche fixe hors du menu Commandes.** Le menu de commandes reproduit l'écran original à six
  lignes et `controls.toml` refuse les clés inconnues ; ajouter une septième action aurait touché
  le menu, le format de fichier et cassé la lecture du fichier par open-pod. La touche se règle
  dans `nitro.toml`, comme le bouton de manette (`pad_button`, B par défaut, sur toute manette
  connectée). Un bouton lié à la conduite de cette manette dans `controls.toml` reste à la
  conduite : le nitro l'ignore sur cette manette. Back (caméra) et Start (pause) sont refusés.
  Lecture par `Pads::pads_pressed` (`apps/game/src/pads.rs`), le même relevé gilrs que les
  commandes, gâchettes comprises (franchissement de mi-course).
- **État hors de `Car`.** La nitro n'existe qu'en solo, sans rollback réseau : l'état vit dans la
  session de jeu, la physique ne reçoit qu'un coefficient par tick.
- **Activation à pleine charge seulement**, plus lisible et plus simple à régler qu'une
  consommation partielle.

## Déterminisme, multijoueur, records, fantômes

- `drive_boost`, `thrust_boost` et `kick_boost` à 0 laissent le tick identique bit à bit à l'original : vérifié par
  `original_trace.rs`, `collisions.rs`, `objects.rs` (inchangés et verts avec les données) et
  par `no_boost_is_the_original_tick`.
- La charge avance en entiers, un incrément par tick : une même course avec les mêmes entrées
  donne le même résultat.
- Réseau : nitro jamais créée (`setup.network`), aucune donnée ajoutée au protocole.
- Fantômes et contre-la-montre : nitro jamais créée (`RunKind::Race` seulement), fantômes non
  touchés.
- Records : verrouillés dès que la nitro est active dans la course.

## Tests

Exécutés (Windows, MSVC, rustc 1.99.1), voir `NITRO-PROGRESS.md` pour les résultats exacts :

- `open-pod-nitro` (unitaires, sans données) : seuil de dégâts, temps de charge 8 / 6,4 / 9,6 s,
  déclenchement unique à pleine charge, durée de poussée, mode sans dégâts, arrêt de charge
  après réparation, lecture/écriture/validation de `nitro.toml`, géométrie de la jauge.
- `open-pod-physics/tests/nitro.rs` : tick inchangé sans poussée ; vitesse de pointe géométrique
  conforme à la formule du réglage ; avec données, AV1 sur BELTANE à 125,0 km/h après 3 s pleins
  gaz contre 136,6 km/h avec +50 % ; poussée de 5 m/s² : 140,9 km/h après 3 s (adhérence
  saturée), 283,9 contre 243,5 km/h après 6 s ; 12 m/s² pendant 6 s : 361,6 km/h, au-delà des
  283,7 km/h de vitesse de pointe ; coup de pied de 5 m/s : +18 km/h en deux ticks.
- `open-pod-nitro/tests/beltane.rs` (données) : course complète AV1 sur BELTANE endommagée au
  tiers, charge courte, la nitro se déclenche et fait gagner 7 m en 4 s ; une voiture intacte
  ne charge jamais et roule au bit près comme sans nitro.
- `open-pod-hud/tests/nitro.rs` (données) : `damage_place` correspond au tracé de l'indicateur
  (boîte 49 × 65 à (569, 288), côté droit, moitié basse).

- Effet visuel (`particles.rs`, 6 tests unitaires ; `beltane.rs` avec données) : cône et
  vitesses des jets, fin de vie, fumée qui monte, ralentit, grossit et pâlit, fractions et vitesse
  de l'émetteur, ordre de dessin, plafond de 1 024 particules (2 048 depuis les chocs) ; sur BELTANE, l'échappement est
  derrière la voiture, la flamme la suit (~1,5 unité) et la fumée traîne derrière (~7 unités).

Compilation, clippy et tests de tout le workspace : OK depuis la levée du blocage B1.

**Capture en jeu** (13/12/2026, Beltane, AV1, `--race --drive-ticks 900 --screenshot-every 60`,
Espace envoyé par script, `nitro.toml` d'essai `charge_seconds = 0.5`, `boost_seconds = 4`) : la
jauge s'affiche bien à droite de l'indicateur (cyan quand pleine, blanche pendant la poussée) ;
la flamme bleu-blanc et la traînée de fumée claire sortent à l'arrière pendant la poussée. Les
captures contiennent des images du jeu : non versionnées.

## Validation manuelle à faire

1. `open-pod --race --track BELTANE --damage local --save-dir <dossier d'essai>` : la jauge
   apparaît à droite de l'indicateur de dégâts et se remplit dès le départ, voiture intacte.
2. Avec `damage_threshold = 10`, heurter un mur jusqu'à dépasser 10 % : la jauge passe à l'ambre et se remplit ; Espace avant
   le plein ne fait rien ; au plein, cyan clignotant ; Espace : blanc, accélération nette 2 s.
3. F6 masque la jauge avec l'indicateur ; Ctrl+E (regarder un autre pilote) la masque.
4. Écran partagé, réseau, contre-la-montre : pas de jauge, comportement open-pod. Championnat à
   un joueur : jauge et nitro comme en course simple.
5. Les records du circuit ne changent pas après une course avec nitro.
6. **Scénarios de réglage** (roadmap) : gain réel en sortie de virage (chronométrer le secteur
   avec et sans poussée), seuil (5, 10, 25 %), durée (1, 2, 3 s), et surtout **choc volontaire** :
   comparer le temps au tour d'un pilote qui percute un mur tôt pour débloquer la jauge à celui
   d'un tour propre. Si le choc volontaire paie, relever le seuil ou réduire `torque_gain`.
