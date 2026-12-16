# Pistes et voitures de POD « Platinum » dans Open-Pod Nitro

Statut (14/12/2026) :

- **Testé** : les 45 pistes et 43 voitures ajoutées par Platinum se chargent dans Open-Pod Nitro :
  listes des menus, aperçus, sons, course (avec l'IA, dans les deux sens), écran d'échange de
  voitures, visionneuse de voitures.
- **Corrigé** : une seule incompatibilité, un blocage au chargement de `NEWSANCE` (normalisation
  d'un vecteur nul, voir plus bas), corrigé dans `open-pod-math` sans effet sur le contenu
  d'origine.
- **Ajouté** : tests unitaires synthétiques (`x87`, `track_list`, `car_list`) ; ce document ; un
  pack HD des ajouts (hors dépôt).
- **Non fait** : ce que Platinum apporte par son exécutable modifié (voir *Limites*).

Aucun fichier de Platinum, ni aucune image ou pack qui en dérive, n'entre dans le dépôt : la
licence de ces créations de fans n'est pas claire. Le joueur copie lui-même les fichiers de sa
propre installation.

## Ce qu'est Platinum (audit en lecture seule)

Installation portable diffusée par la communauté (serveur Discord de POD, dépôts « Syroot » sur
GitLab), datée du 1er novembre 2026, fondée sur **POD Gold + Extended Time, version 3dfx GS1** :

- `podx3dfx.exe` d'origine (1997), un `glide2x.dll` (adaptateur 3dfx) et **PodKit**, une DLL
  intermédiaire (`avifil32.dll`) qui corrige le jeu en mémoire au lancement (`PodKit.log` liste
  une quarantaine de correctifs : CD émulé, résolutions HD, fantômes, service en ligne GS1…) ;
- `cdpatcher/` : l'outil d'installation de pistes et voitures supplémentaires de l'époque, rendu
  portable ;
- un dossier `data/` au format du jeu, **fichiers 3dfx seulement** (`.BL4`, `.BV4`, `CHROME.CH4`),
  noms en minuscules ; textes dans les cinq langues.

Ce n'est donc pas un autre moteur : ce sont des données au format de POD, et un exécutable
d'origine corrigé.

### Ce que Platinum ajoute (par rapport à la copie GOG)

| Catégorie | Nombre | Fichiers | Taille |
| --- | --- | --- | --- |
| Pistes | 45 | `binary/circuits/<piste>.bl4` | 1,2 à 8,5 Mo |
| Voitures | 43 | `binary/voitures/<voiture>.bv4` | 80 à 245 Ko |
| Aperçus des menus | 88 | `binary/mimg/<piste ou voiture>.img` (un par piste et par voiture) | |
| Sons | 88 | `binary/resson/<piste ou voiture>.meg` (un par piste et par voiture) | |

- Pistes : 10 pistes « OEM » converties (`ALDEROEM`, `BURROEM`, `CANYOEM`, `CITYOEM`, `DOWNTOEM`,
  `GALOEM`, `HQOEM`, `PLANTOEM`, `POMPOEM`, `SEWEROEM`), `ARCADE`, et des pistes de fans
  (`ANTIPOD`, `ARCANE`, `AZTEC`, `BEACH`, `BENDER`, `COLONY`, `DISCOVER`, `DOWN`, `EARTH`,
  `ECOCOON`, `EISCAVE`, `ENNEADE`, `ESCAPE`, `EVEREST`, `FALLEN`, `FOREST`, `FORGETIT`, `HEAVEN`,
  `HELLWAY`, `HIVE`, `ICEBERG`, `NADIR`, `NATURA`, `NEWSANCE`, `NIGHT`, `PARC`, `RAYWAY`,
  `REDCAVE`, `REDNIGHT`, `SLIMEPIT`, `TRON`, `TWYLITE`, `VGER`, `ZION`).
- Voitures : `ADEO`, `AKIR6`, `AKIR7`, `AKURA`, `ATLAS`, `BABOSS`, `BANANA`, `BAT`, `BRETON`,
  `CATAMAX`, `CROW`, `DALTON`, `DARKSMIL`, `DELOREAN`, `DEUCH`, `EAGLE`, `ECLYPSE`, `ED`, `F1`,
  `F2`, `F3`, `FUEGO`, `HOMARD`, `IRX`, `KAIZER`, `LAGOON`, `LOCUST`, `LORIS`, `MIRAGE`, `NOCTE`,
  `ONYX`, `PANTHER`, `PIRATE`, `RAZOR`, `RM667`, `SHARK`, `STEALTH`, `STINGER`, `STOCK`, `TURD`,
  `TWIN`, `WITCH`, `XIRA`.

### Comment Platinum les déclare

Exactement comme le jeu et son CD patcher, sans format nouveau :

- `binary/scripts/circuits.bin` : **77 pistes** (32 dans le GOG), mêmes enregistrements de 0x8C
  octets (XOR 0x50) ; toutes affichées et avec sens inverse. Le chargeur du jeu en lit au plus 96.
- `binary/scripts/voiture2.bin` : **51 voitures bonus** (8 dans le GOG), mêmes enregistrements de
  0x80 octets (XOR 0x68) : les 8 bonus d'origine puis les 43 ajoutées.
- `voitures.bin` et `voireset.bin` sont ceux du jeu : les 8 voitures de course restent celles
  d'origine ; les voitures ajoutées s'obtiennent par l'écran d'échange (« Remplacer »), comme les
  voitures bonus du jeu.
- Aucun fichier texte ni dictionnaire ne nomme les pistes : le nom affiché vient de
  `circuits.bin`, celui des voitures de `voiture2.bin`.

### Ce que Platinum modifie dans le contenu d'origine (hors périmètre)

Non repris dans la procédure ci-dessous, mais à connaître :

- 7 pistes d'origine retouchées, de même nom (`POMPEII`, `ROAD70`, `SPIN`, `WEST`, `BABELWEB`,
  `FACTORY`, `MAGNETIC`) : corrections de fans (IA, sens inverse, visuels) ;
- `betamnu.bin` (menus) et `fnt_menu.bp3` (police des menus) modifiés, `habihd.bin` ajouté (HUD
  des résolutions HD de PodKit) ;
- dictionnaires des cinq langues, dossiers d'écrans par langue dans `mimg` ; films retirés.

### Formats

Tous les fichiers ajoutés sont au format d'origine : PBDF chiffré, mêmes en-têtes et mêmes
chapitres de textures (pages de 256 texels pour les routes, 128 pour les décors et les voitures).
Les 45 pistes et 43 voitures s'analysent avec les analyseurs actuels, et leurs scènes se
construisent (balayage complet le 14/12/2026). Certaines pistes de fans sont atypiques mais
valides : très peu de secteurs (`ANTIPOD` 7, `EARTH` 6, `NATURA` 6), jusqu'à 30 pages de route
(`FORGETIT`), 25 (`ARCADE`, `NEWSANCE`).

## Ce qui fonctionne dans Open-Pod Nitro

Essais du 14/12/2026 sur un dossier combiné (DATA GOG + ajouts Platinum, hors dépôt), Windows 11 :

| Essai | Résultat |
| --- | --- |
| Analyse et maillage des 45 pistes et 43 voitures (BV4/BL4) | tous réussis |
| Aperçu `.img` et banque de sons `.meg` de chaque ajout | tous trouvés |
| Course de 10 s, 7 adversaires IA, sur chacune des 45 pistes, sens normal | 45/45 sans erreur |
| idem en sens inverse (`--direction mirrored`) | 45/45 sans erreur |
| Course complète (1 tour d'`ANTIPOD`, `DELOREAN`, 3 adversaires) | arrivée, classement affiché |
| Course avec `DELOREAN`, `BANANA`, `F1` sur Beltane | sans erreur |
| Menu des pistes (77 pistes, 5 pages de 16, aperçus) | correct |
| Écran d'échange de voitures (51 bonus) | correct |
| `car-viewer --variant bv4 --car BANANA` | correct |

Aucun analyseur de fichier n'a eu besoin d'être corrigé. Deux tests unitaires synthétiques fixent
le comportement attendu pour de telles installations :
`track_list::reads_an_add_on_list_up_to_the_loader_s_limit` et
`car_list::reads_and_writes_a_long_add_on_list` (`open-pod-formats`).

### Correctif : `NEWSANCE` bloquait le chargement de la course

Constat : la course sur `NEWSANCE` (sens normal comme inverse) restait figée après le chargement,
sans erreur. Cause : en construisant le monde de collision (`CollisionWorld::from_track`), la
normale « générée » de chaque quadrilatère se calcule sur deux arêtes normalisées ; un
quadrilatère de cette piste a deux coins confondus, donc une arête nulle, et
`FixedVec3::normalize` (`open-pod-math/src/x87.rs`), qui agrandit par paliers un vecteur trop
petit avant de le normaliser, bouclait sans fin sur un vecteur nul.

Correctif : un vecteur nul reste nul (sortie immédiate). Tout autre vecteur suit exactement le
calcul d'avant : aucune piste d'origine n'atteint ce cas (elle bloquerait), les traces de
référence bit à bit restent vertes, le déterminisme et le réseau ne changent pas pour le contenu
d'origine. La normale générée d'un tel quadrilatère dégénéré est alors nulle, comme le code le
prévoyait déjà pour une normale trop petite. Le comportement de l'exécutable d'origine sur ce cas
n'est pas connu (Platinum le fait tourner ; PodKit ou une différence de calcul x87 peut
l'expliquer) : c'est une robustesse du portage, documentée comme telle. Tests :
`x87::tests::a_zero_vector_normalizes_to_zero`, `small_and_large_vectors_become_unit`.

## Installer les ajouts de Platinum pour Open-Pod Nitro

Ne jamais modifier l'installation GOG ni celle de Platinum : travailler sur une **copie** du
dossier DATA, et lancer Nitro avec `--data` (ou `OPEN_POD_DATA_DIR`) sur cette copie.

1. Copier tout le dossier `DATA` du jeu (par exemple `H:\GOG Games\POD GOLD\DATA`) vers un
   nouveau dossier, par exemple `D:\POD-Nitro\DATA`.
2. Depuis `platinum\data\binary`, copier dans la copie :
   - `circuits\*.bl4` absents de `DATA\BINARY\CIRCUITS` → `DATA\BINARY\CIRCUITS` (45 fichiers) ;
   - `voitures\*.bv4` absents de `DATA\BINARY\VOITURES` → `DATA\BINARY\VOITURES` (43 fichiers) ;
   - pour chacun de ces 88 noms, `mimg\<nom>.img` → `DATA\BINARY\MIMG` et `resson\<nom>.meg` →
     `DATA\BINARY\RESSON` ;
   - `scripts\circuits.bin` et `scripts\voiture2.bin` → `DATA\BINARY\SCRIPTS` (ils remplacent
     ceux de la copie, pas ceux du jeu).
3. Lancer `open-pod --data D:\POD-Nitro\DATA`.

La même chose en PowerShell (Windows, où les noms de fichiers ne tiennent pas compte de la
casse) ; `$plat` et `$data` sont à adapter :

```powershell
$plat = 'H:\POD_SETUPS\platinum_installed\data\binary'
$data = 'D:\POD-Nitro\DATA\BINARY'   # une COPIE du DATA du jeu
$added = @()
foreach ($kind in @(@('circuits', 'CIRCUITS', '*.bl4'), @('voitures', 'VOITURES', '*.bv4'))) {
  foreach ($f in Get-ChildItem (Join-Path $plat $kind[0]) -Filter $kind[2]) {
    if (-not (Test-Path (Join-Path (Join-Path $data $kind[1]) $f.Name))) {
      Copy-Item $f.FullName (Join-Path $data $kind[1]); $added += $f.BaseName
    }
  }
}
foreach ($name in $added) {
  Copy-Item (Join-Path $plat "mimg\$name.img") (Join-Path $data 'MIMG')
  Copy-Item (Join-Path $plat "resson\$name.meg") (Join-Path $data 'RESSON')
}
Copy-Item (Join-Path $plat 'scripts\circuits.bin'), (Join-Path $plat 'scripts\voiture2.bin') (Join-Path $data 'SCRIPTS') -Force
"$($added.Count) pistes et voitures ajoutées"
```

Les voitures ajoutées apparaissent dans l'écran d'échange de voitures ; une voiture échangée est
mémorisée dans le dossier de sauvegarde de Nitro (`VOITURES.BIN`, `VOITURE2.BIN`). Si ces fichiers
disparaissent ensuite du DATA, Nitro revient aux listes livrées (comportement existant).

## Limites

- **Ce que fait PodKit n'est pas repris** : caméra des fantômes, fantômes enrichis, raccourcis
  `Ctrl+…`, service en ligne GS1, cadence de 92 images/s, résolutions HD (Nitro a les siennes),
  brouillard 3dfx, correctifs de mémoire de l'exécutable d'origine. Ce sont des modifications de
  `podx3dfx.exe` en mémoire, pas des données ; Nitro, réécrit, n'en a pas besoin pour charger les
  pistes et voitures. Les éventuelles fonctions utiles seraient des lots à part.
- **Réseau** : l'empreinte des données comparée entre machines (`GameData::network_digest`) couvre
  toutes les pistes et voitures du DATA. Deux machines doivent avoir les mêmes ajouts pour jouer
  ensemble ; aucune compatibilité avec le service GS1 de Platinum n'est visée ni vérifiée.
- **Records** : Platinum ne fournit pas de tables de records pour la plupart des pistes ajoutées ;
  Nitro démarre alors sans record (comportement existant). L'enregistrement de nouveaux records
  sur une piste ajoutée n'a pas été vérifié.
- **Version 3dfx seulement** : pas de `.bl3` ni `.bv3`. Le style « Software » de Nitro n'est donc
  pas disponible pour ces pistes et voitures (comme pour la copie GOG).
- **Pistes d'origine retouchées** : si l'on copie aussi les 7 pistes modifiées par Platinum, elles
  remplacent celles du jeu (traces de référence et empreinte réseau changent). Non recommandé
  sans raison.
- Le chargeur lit au plus 96 pistes dans `circuits.bin`, comme l'original.

## Textures HD des ajouts

Voir la section « Pack HD des ajouts de POD Platinum » de `hd-texture-packs.md`.
