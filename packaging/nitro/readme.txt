================================================================================
 OPEN-POD NITRO : MODE D'EMPLOI
================================================================================

Open-Pod Nitro est une variante communautaire d'Open-Pod, la réimplémentation
libre de POD (Planet of Death, Ubisoft, 1997). Elle ajoute des textures HD avec
relief, un nitro de rattrapage, une police nette et la prise en charge des
voitures et pistes ajoutées par les fans (POD Platinum). Sans ces options,
c'est le jeu d'Open-Pod, au plus près de l'original.

Ce n'est pas un produit Ubisoft. Les données du jeu (pistes, voitures, sons,
textures) viennent de VOTRE copie de POD : elles ne sont jamais fournies avec
Nitro. Les textures HD sont fabriquées à partir d'elles, sur votre machine.

Base : Open-Pod 1.3.0. En réseau, toutes les machines doivent avoir la même
version : 1.3.0 ne joue pas avec 1.2.6 ni plus ancien. Nouveautés d'Open-Pod
1.3.0 : course de démonstration après deux minutes sans rien toucher au menu
principal (une touche l'arrête), voitures reflétées dans les sols miroirs,
traces de pneus et fumée des adversaires, classement à jour dès un dépassement.

Code source : https://github.com/gbrilleaud/open-pod-nitro (licence GPL-3.0).


--------------------------------------------------------------------------------
 1. LANCER LE JEU
--------------------------------------------------------------------------------

Double-cliquez sur « Lancer POD-Nitro.cmd ».

Il lance open-pod.exe avec :
  --data     DATA     les données du jeu (une copie, jamais l'installation GOG)
  --save-dir SAVES    les réglages, records, fantômes et le nitro.toml de Nitro

Le dossier SAVES est propre à Nitro : il ne touche pas aux réglages ni aux
records d'une autre installation d'Open-Pod (%APPDATA%\open-pod).

Contenu du dossier :
  open-pod.exe, *.dll     le jeu et la bibliothèque vidéo FFmpeg
  open-pod-gl43.exe       le jeu en OpenGL 4.3 (chapitre 6 bis), s'il est là
  open-pod-vulkan.exe     le jeu en Vulkan (chapitre 6 bis), s'il est là
  DATA\                   copie des données de POD (+ ajouts Platinum)
  SAVES\                  réglages, records, nitro.toml
  NITRO\TEXTURES\         packs de textures HD faits à la main
  NITRO\INTERFACE\        packs d'interface HD (menus et tableau de bord)
  NITRO\MUSIC\            vos musiques (chapitre 4 quinquies) ; à créer vous-même
  realesrgan\             l'agrandisseur IA Real-ESRGAN (textures HD faites par
                          le jeu) et ses licences
  Lancer POD-Nitro.cmd    le lanceur
  readme.txt              ce fichier

Options utiles du programme (dans un terminal, depuis ce dossier) :
  .\open-pod.exe --help                    toutes les options
  .\open-pod.exe --race --track BELTANE --car AV1
                                           course directe, sans les menus


--------------------------------------------------------------------------------
 2. COMMANDES
--------------------------------------------------------------------------------

                         Joueur 1        Joueur 2
  Accélérer, freiner     Haut, Bas       I, K
  Tourner                Gauche, Droite  J, L
  Rapport +, -           A, Z            U, O
  Caméra suivante        F2              Inser
  … à la manette         Y ou Back       Y ou Back (chacun la sienne)
  NITRO                  Espace          Entrée
  NITRO à la manette     B               B (chacun la sienne)

  Échap / Start manette  pause
  F11 / clic stick droit afficher ou masquer les images par seconde
  Retour arrière         remettre la voiture sur la piste
  F3 à F9                éléments du tableau de bord (compte-tours, cadran,
                         radar, dégâts + jauge nitro, classement, temps, carte)
  Ctrl+Y                 recommencer la course
  Ctrl+E, Ctrl+R         regarder un autre pilote
  F1 (menus)             aide des touches

Les touches se changent dans Options > Commandes ; celle du nitro dans
SAVES\nitro.toml (section [boost], ligne key, et key_player2 pour le joueur 2),
et son bouton de manette ligne pad_button, le même pour les deux (par exemple pad_button = "Y" ; "none" pour aucun).

À trois ou quatre sur le même écran : Multi Joueurs, puis appuyez plusieurs
fois sur SPLIT (2 joueurs, 3, 4, puis éteint ; le nombre s'affiche à côté).
Chacun choisit ensuite sa voiture, OK passant au joueur suivant. Course simple
et championnat ; en réseau, deux joueurs par machine au plus.
Pour lancer une course tout de suite : ligne de commande --race --players 4
(ou 3), avec la même voiture pour tous.
Les joueurs 3 et 4 conduisent sans réglage avec la 3e et la 4e manette Xbox
branchée : RT accélérer, LT freiner, stick gauche tourner, RB / LB rapports,
B nitro, Y ou Back caméra. Pour changer : sections [player3] et [player4] de
SAVES\controls.toml, comme [player1] ci-dessous.

Manette Xbox 360 : aucune commande de conduite n'est liée à la manette par
défaut ; liez-les dans Options > Commandes (par exemple gâchettes RT / LT
pour accélérer / freiner, stick gauche pour tourner, LB / RB pour les
rapports). B est réservé au nitro : si vous le liez à une commande de
conduite, il reste à la conduite et ne déclenche plus le nitro. Y (ou Back)
passe à la caméra suivante, Start met en pause. De même, Y lié à une commande
de conduite, ou choisi pour le nitro (pad_button = "Y"), ne change plus de
caméra ; Back le fait toujours, sauf si vous le donnez au compteur d'images.

Compteur d'images par seconde : F11, ou un clic du stick droit (RS). Select
(Back) change déjà de caméra ; pour qu'il commande le compteur, écrivez dans
SAVES\nitro.toml une section [fps] avec la ligne pad_button = "Back" : Y
continue alors de changer de caméra. Un bouton lié à la conduite ou au nitro
garde cet usage.

Régler les manettes à la main : fichier SAVES\controls.toml, une section par
joueur. Fermez le jeu avant de le modifier (l'écran Commandes le réécrit).

  [player1]
  accelerate = { pad_button = { pad = "0000…0000#1", button = "RT" } }
  brake      = { pad_button = { pad = "0000…0000#1", button = "LT" } }
  turn_left  = { pad_axis = { pad = "0000…0000#1", axis = "Left stick X",
                 direction = "negative" } }      (sur une seule ligne)

  - pad : 32 chiffres (le modèle ; que des zéros pour une manette Xbox sous
    Windows), puis #1 pour la 1re manette branchée, #2 pour la 2e.
  - Actions : accelerate, brake, turn_left, turn_right, gear_up, gear_down.
  - Boutons : A, B, X, Y, LB, RB, LT, RT, LS, RS, Up, Down, Left, Right.
  - Axes : "Left stick X", "Left stick Y", "Right stick X", "Right stick Y" ;
    direction "negative" (gauche, bas) ou "positive" (droite, haut).
  - Au clavier : accelerate = { key = "Up" }
  - Une seule commande par action. Supprimer le fichier remet le clavier.

Les caméras, dans l'ordre : arrière haute, avant (sans la voiture), CAPOT,
arrière basse. La vue capot est posée devant le pare-brise et montre l'avant
de la carrosserie ; sa place est calculée pour chaque voiture. En écran
partagé horizontal, chaque vue est moins haute : on n'y voit qu'une mince
bande du capot. La dernière caméra utilisée est gardée pour la course
suivante (SAVES\settings.toml, camera = "hood" pour le capot).


--------------------------------------------------------------------------------
 3. LE NITRO DE RATTRAPAGE
--------------------------------------------------------------------------------

En course simple et en championnat, à un joueur ou à deux en écran partagé
(pas en contre-la-montre ni en réseau). À deux, chacun a sa jauge et son
nitro.

  - La jauge est à droite de l'indicateur de dégâts (F6).
  - Elle se remplit dès le départ, même sans dégât. Avec damage_threshold = 10,
    il faut d'abord 10 % de dégâts.
  - Couleurs : grise = verrouillée, ambre = se remplit, cyan qui clignote =
    prête, blanche = nitro en cours.
  - Jauge pleine : Espace (joueur 2 : Entrée), ou B à la manette. La voiture reçoit un coup de pied (+35 km/h d'un
    coup), puis pendant 2 s une poussée (+25 km/h par seconde) et +50 % de
    couple moteur. Elle peut dépasser sa vitesse de pointe. Flamme et fumée
    sortent de l'échappement, avec un « pfiiiuuuu » de bouteille de gaz
    ([sounds] nitro = 0 le coupe).
  - Une course faite avec le nitro n'entre pas dans les records.

Tout se règle dans SAVES\nitro.toml, section [boost] : voir le chapitre 6.
Pour un nitro très marqué, essayez par exemple :
  kick_kmh = 60.0
  thrust_kmh_per_s = 60.0
  boost_seconds = 3.0
Pour l'essayer tout de suite : charge_seconds = 0.5.


--------------------------------------------------------------------------------
 4. TEXTURES HD ET RELIEF
--------------------------------------------------------------------------------

Les textures de POD (256 x 256) sont agrandies 4 fois (pistes) ou 8 fois
(voitures) par une IA (Real-ESRGAN), et reçoivent un relief : creux et bosses
éclairés, profondeur qui bouge avec la vue (parallaxe), fonds de creux
assombris, reflets sur les surfaces brillantes.

Un « pack » de textures HD est un dossier avec un fichier pack.toml et des
images. Il se choisit dans SAVES\nitro.toml :

  [textures]
  pack = "../NITRO/TEXTURES/pod-platinum-hd"

Le chemin est absolu, ou relatif au dossier SAVES (« ../ » remonte d'un
dossier). Packs installés dans NITRO\TEXTURES :
  pod-hd              tout POD Gold (55 jeux de textures)
  platinum-hd         les ajouts de POD Platinum seuls
  pod-platinum-hd     les deux réunis (utilise les deux dossiers ci-dessus :
                      les garder ensemble)

Une piste ou une voiture absente du pack garde ses textures d'origine.
La voiture en 3D des menus (choix de la voiture) prend aussi celles du pack.
Sans ligne « pack », c'est le jeu d'origine.

Force des effets (de 0 = coupé à 4 ; 1 = réglage prévu, au-delà de 2 l'effet
devient vite exagéré) :
  relief    creux et bosses éclairés
  parallax  profondeur des creux quand la vue bouge
  cavity    assombrissement des creux
  shine     reflets
  detail    grain fin (bitume, béton) sur la piste vue de près ; ne touche
            que les pistes d'un pack HD, pas les voitures

Fabriquer ou refaire un pack : outil nitro-pack (voir docs/nitro/
hd-texture-packs.md dans le code source). Pour des pages retouchées par une
IA (voitures repeintes), nitro-pack assemble --roughness material devine les
reflets d'après la matière : acier nu brillant, rouille et peinture mates.

Ciel d'une piste : un pack peut aussi remplacer le ciel d'une piste par une
image panoramique (format des « HDRI », 2 fois plus large que haute, horizon
au milieu, en PNG). Dans le pack.toml du pack :

  [[sky]]
  track = "BELTANE"
  picture = "skies/beltane.png"
  panorama = true      # garder devant l'image les montagnes et bâtiments du jeu

Réglages facultatifs : yaw (degrés, tourne l'image), brightness (1 = tel
quel). Les autres pistes gardent leur ciel. Le soleil et son reflet restent
ceux du jeu. Avec une vraie photo de ciel, mettre panorama = false : sinon
les montagnes du jeu semblent flotter au-dessus des nuages. Fabriquer le
ciel d'origine en plus fin : nitro-pack sky (voir docs/nitro/skies.md dans
le code source).

Pack de ciels à part : un pack qui ne contient que des [[sky]] (avec name et
scale = 1, sans [[page]]) se choisit dans nitro.toml, indépendamment du pack
de textures :

  [skies]
  pack = "../NITRO/SKIES"

Ses ciels passent avant ceux du pack de textures ; une piste qu'il n'a pas
garde celui du pack de textures, sinon celui du jeu.

Ciel dynamique : au lieu d'une image, un ciel calculé en direct, sans image
à charger, donc bien plus léger qu'un ciel de pack. Il a des nuages qui
dérivent, un dégradé, le soleil, des étoiles et une brume. Certaines
pistes ont aussi des orages, ou des « émissions » à la S.T.A.L.K.E.R. :
ciel rouge, lueur orange qui pulse sous les nuages, éclairs. Les couleurs
de chaque piste reprennent celles de son ciel d'origine. Dans nitro.toml :

  [skies]
  mode = "dynamic"     # toutes les pistes ("pack" par défaut, ou "original")

  [skies.tracks]       # ou piste par piste
  BELTANE = "dynamic"
  ARCADE = "pack"

Bande de décor (les montagnes et immeubles en silhouette autour de
l'horizon) : un pack peut la remplacer par une version HD, dans son
pack.toml :

  [[panorama]]
  track = "BELTANE"
  picture = "panoramas/beltane.png"   # 8192 x 512, avec transparence
  hash = "3d99ca1b1074bb47"           # facultatif (voir nitro-pack panoramas)

Elle se voit devant tous les ciels qui gardent la bande. Sans bande HD, la
bande du jeu est dessinée avec une crête lissée au lieu de marches
d'escalier. Dans nitro.toml, [skies] : panorama_hd = false pour garder la
bande du jeu, panorama_smooth = false pour la garder en blocs comme avant.
Fabriquer les bandes : nitro-pack panoramas puis panorama-assemble (voir
docs/nitro/skies.md dans le code source).

Une piste prend un seul ciel : celui du jeu ("original"), l'image d'un pack
("pack" : s'il y en a une, sinon celui du jeu) ou le ciel dynamique.
Pour retoucher une piste, créer SAVES\dynamic-skies\BELTANE.toml (dossier
de sauvegarde) avec seulement les réglages à changer, par exemple :

  [events]
  kind = "emission"    # "none", "storm" (orage) ou "emission"
  every = 120.0        # au plus une émission toutes les 120 s...
  chance = 1.0         # ... à coup sûr
  duration = 100.0

Tous les réglages (couleurs, nuages, soleil, étoiles, événements) :
docs/nitro/dynamic-sky.md dans le code source.


--------------------------------------------------------------------------------
 4 bis. TEXTURES HD FABRIQUÉES PAR LE JEU
--------------------------------------------------------------------------------

Le jeu peut fabriquer lui-même ses textures HD à partir de votre copie de POD,
avec l'agrandisseur Real-ESRGAN livré dans le dossier realesrgan\ (il faut
une carte graphique compatible Vulkan).

Pour l'activer, au choix :
  - Options > Graphismes : bouton « GENERER LES TEXTURES HD » (à gauche de
    RETOUR). Il écrit lui-même la ligne ci-dessous dans nitro.toml ;
  - ou dans SAVES\nitro.toml :
      [textures.generate]
      enabled = true

Ensuite :
  - Dans les menus, tout le jeu est agrandi en tâche de fond (environ 260
    images, une dizaine de minutes, plus la première fois sur une nouvelle
    machine). Les menus restent utilisables. Le bouton affiche l'avancement
    (« TEXTURES HD 40 % (ARRETER) ») ; un appui arrête ou reprend.
  - Au chargement d'une course, ce qui manque à cette course est fait tout de
    suite (« Textures HD x / y » à l'écran, une vingtaine de secondes).
    Échap reporte à plus tard : la course part avec les textures d'origine.
  - Lancer une course arrête la tâche de fond ; elle reprend au retour dans
    les menus. Rien n'est jamais refait : tout va dans un cache
    (SAVES\hd-cache\), qui reprend où il en était même après un arrêt brutal.
  - Les pistes et voitures ajoutées (Platinum...) sont prises automatiquement.

Pack fait main ET textures fabriquées : le pack de [textures] pack = ... passe
toujours en premier, page par page ; le jeu ne fabrique que ce que le pack ne
couvre pas. On peut donc garder un pack retouché à la main pour quelques
pistes et laisser le jeu faire le reste.

Réglages de la section [textures.generate] (tous facultatifs) :
  enabled = false               true : génération active
  tool = "..."                  chemin de realesrgan-ncnn-vulkan.exe (ou de son
                                dossier) s'il n'est pas dans realesrgan\
  model = "realesrgan-x4plus"   modèle d'IA (fichiers models\<nom>.param/.bin
                                à côté du programme)
  cache = "hd-cache"            dossier du cache, relatif à SAVES
  gpu = 0                       numéro de la carte graphique (sinon : auto)

Sans l'outil ou sans Vulkan : un message dans le journal, et le jeu garde ses
textures d'origine (le bouton affiche « TEXTURES HD, OUTIL ABSENT »).

Préparer tout d'avance en ligne de commande (code source) :
  nitro-pack generate --all


--------------------------------------------------------------------------------
 4 ter. INTERFACE HD : MENUS ET TABLEAU DE BORD
--------------------------------------------------------------------------------

Les images des menus (fonds, boutons, libellés comme « UN JOUEUR » ou
« OPTIONS », aperçus des pistes et des voitures, écran de chargement) et le
tableau de bord en course (panneaux, cadrans, vitesse, rapport, silhouette de
la voiture et marques de dégâts) peuvent être remplacés par des versions
4 fois plus fines, agrandies par Real-ESRGAN à partir de VOTRE copie du jeu.
Seule la netteté change : tout reste à la même place et à la même taille.

Désactivé par défaut. Pour l'activer, dans SAVES\nitro.toml :

  [interface]
  pack = "../NITRO/INTERFACE/x4plus"

  pack   dossier du pack d'interface (celui qui contient pack.toml), chemin
         absolu ou relatif au dossier SAVES. Sans cette ligne : images
         d'origine. Indépendant de [textures] pack (pistes et voitures).

Deux variantes existent (fabriquées sur le poste de développement, dans
nitro-work\packs\ui-hd) :
  x4plus   modèle realesrgan-x4plus : plus de grain, un peu de bruit
           (celle installée ici)
  anime    modèle realesrgan-x4plus-anime : contours et textes très propres,
           rouille et textures lissées (aspect peint)

Le réglage prend effet au prochain lancement du jeu (menus) ou à la prochaine
course (tableau de bord). Avec [fonts] style = "vector", la police nette se
dessine par-dessus les panneaux du pack.

Mots et pastilles du tableau de bord : avec un pack, le jeu redessine
lui-même ce que l'agrandissement rend baveux :
  - l'unité de vitesse (« KMH », « MPH » en anglais) et le mot du rapport
    (« Rapport », « Gear », « Gang », « Marcha », « Marcia »), dans la police
    nette ; avec [fonts] style = "original", ils restent ceux du pack ;
  - les quatre pastilles du classement (bleue, orange, rouge, verte), en
    boutons en relief aux couleurs du jeu ;
  - les segments du compte-tours (vert, orange, rouge), en relief aussi ;
  - les petites voitures du radar, en tracé net.
Ces trois derniers le sont quel que soit le réglage de [fonts].

  [interface]
  redraw_cockpit = false

  redraw_cockpit   true : le jeu les redessine ; false : ceux du pack.
                   Sans cette ligne : true, sauf si le pack se dit prêt.

Auteur d'un pack : rien à faire. Si vos mots et pastilles sont déjà nets,
posez à côté de pack.toml un fichier cockpit.toml contenant : ready = true
Le jeu n'y touchera pas, sauf si le joueur a écrit redraw_cockpit = true.

Fabriquer un pack d'interface (code source, docs/nitro/interface-hd.md) :
nitro-pack interface-export, Real-ESRGAN lot par lot, puis
nitro-pack interface-assemble. Le jeu ne le fabrique pas encore tout seul.

Limites :
  - les images sont devinées par une IA : textes nets mais parfois arrondis ;
  - quelques très petites icônes (boutons ronds de 9 x 9 pixels) gardent
    leur image d'origine ;
  - le tracé de la carte en course reste celui d'origine ;
  - environ 220 à 260 Mo sur le disque par variante ;
  - vu uniquement sur POD Gold en français, en solo ; écran partagé, autres
    langues et pistes Platinum non vérifiés.


--------------------------------------------------------------------------------
 4 quater. ÉTINCELLES ET DÉBRIS DES CHOCS
--------------------------------------------------------------------------------

Quand une voiture tape un mur ou une autre voiture, une gerbe d'étincelles
part du point de contact : plus le choc est dur, plus elle est fournie et
rapide. Au-delà d'environ 30 km/h, des débris et un peu de poussière
s'ajoutent. Tant qu'une voiture frotte le long d'un mur ou d'une autre
voiture, les étincelles sortent en continu. La déformation de la carrosserie
reste celle du jeu.

Actif dans toutes les courses (solo, championnat, écran partagé, réseau).
Purement visuel : la conduite, les dégâts et les records ne changent pas.

Réglages dans SAVES\nitro.toml (relus à chaque course) :

  [impacts]
  enabled = true      false : pas d'étincelles ni de débris
  intensity = 4.0     nombre de particules, de 0 (aucune) à 4
  style = "trails"    "shards" : étincelles, éclats de métal rougeoyants qui
                                 rebondissent, éclair sur les gros chocs
                      "short"  : étincelles courtes et vives, plus sobre
                      "trails" : étincelles longues, en traînées

Trop chargé ? intensity = 1.0 calme le jeu sans changer le style.

Bruitages : un choc sourd à chaque impact (un petit coup pour un contact
léger, un boum profond qui fait travailler le caisson de basses pour un gros
choc) et un raclement continu pendant les
frottements, en même temps que les étincelles ; un « pfiiiuuuu » de bouteille
de gaz quand le nitro part (chapitre 3). Sons fabriqués par le jeu, au volume
des effets du menu. Réglages :

  [sounds]
  enabled = true      false : les sons du jeu seulement
  nitro = 1.0         volume du nitro, de 0 (muet) à 2
  impacts = 1.0       volume des chocs et frottements, de 0 (muet) à 2
  bass = 2.0          grave des chocs, de 0 (aucun) à 2 (plus de boum)


--------------------------------------------------------------------------------
 4 quinquies. VOS MUSIQUES, CIRCUIT PAR CIRCUIT
--------------------------------------------------------------------------------

Chaque circuit peut avoir sa musique : vos propres fichiers mp3 (ou ogg, opus,
flac, m4a, wav). Nitro n'en fournit aucune.

Le plus simple, sans aucun réglage :
  1. Dans ce dossier (celui de open-pod.exe), ouvrez NITRO et créez-y un
     dossier MUSIC.
  2. Copiez-y un mp3 et donnez-lui le nom du circuit : BELTANE.mp3
  3. Lancez une course sur Beltane : votre musique joue.

Pour garder le nom de vos fichiers, ou une musique pour plusieurs circuits,
ouvrez SAVES\nitro.toml avec le Bloc-notes et ajoutez à la fin :

  [music]
  default = "Ma musique.mp3"      # les circuits sans musique à eux

  [music.tracks]
  BELTANE = "Été à Rio.mp3"       # circuit = fichier de NITRO\MUSIC
  ZED = { file = "Fort.mp3", volume = 0.6 }   # morceau trop fort
  ARCADE = "original"             # garder la musique du jeu ici

Le volume d'un morceau va de 0 (muet) à 4 ; 1 = tel quel. Il s'ajoute au
volume de la musique du menu Options, qui règle tout.

Bon à savoir :
  - Ordre : la ligne du circuit, sinon le fichier à son nom, sinon default,
    sinon la musique du jeu (Track02.mp3 à côté de DATA, si elle y est).
  - La musique part avec la course, recommence à la fin du morceau, attend
    pendant la pause. Relu à chaque course : pas besoin de relancer le jeu,
    sauf pour voir apparaître le volume de la musique dans les Options si le
    jeu n'avait encore aucune musique.
  - Fichier absent ou illisible : la musique du jeu joue à la place, et le
    journal le dit.
  - Tout couper : enabled = false sous [music] (retour à la musique du jeu).
  - Un autre dossier : folder = "D:/Musiques/POD" sous [music]. Écrivez les
    chemins avec des / et non des \.
  - Une seule section [music] et une seule [music.tracks] dans le fichier.

Noms des circuits de POD Gold :
  ALDERON AZTHEC BABELWEB BANK BELTANE BURROW CANYON CITY COCOON DOWNTOWN
  FACTORY GALLERIA HQ LAKE LOON MAGNETIC MEGAPOL MINE NUKE PARKING PIPELINE
  PLANT21 POMPEII ROAD70 ROC SEWER SKYRACE SPECIAL SPIN TEST VEITLAND WEST ZED

Ajoutés par POD Platinum :
  ALDEROEM ANTIPOD ARCADE ARCANE AZTEC BEACH BENDER BURROEM CANYOEM CITYOEM
  COLONY DISCOVER DOWN DOWNTOEM EARTH ECOCOON EISCAVE ENNEADE ESCAPE EVEREST
  FALLEN FOREST FORGETIT GALOEM HEAVEN HELLWAY HIVE HQOEM ICEBERG NADIR NATURA
  NEWSANCE NIGHT PARC PLANTOEM POMPOEM RAYWAY REDCAVE REDNIGHT SEWEROEM
  SLIMEPIT TRON TWYLITE VGER ZION


--------------------------------------------------------------------------------
 5. VOITURES ET PISTES DE POD PLATINUM
--------------------------------------------------------------------------------

POD Platinum (communauté Discord de POD) ajoute 45 pistes et 43 voitures,
aux formats d'origine. Nitro les charge si on les copie dans DATA :
  - pistes   : DATA\BINARY\CIRCUITS\*.bl4
  - voitures : DATA\BINARY\VOITURES\*.bv4
  - leurs aperçus DATA\BINARY\MIMG\*.img et sons DATA\BINARY\RESSON\*.meg
  - DATA\BINARY\SCRIPTS\circuits.bin et voiture2.bin de Platinum
    (ils déclarent les pistes et voitures ajoutées)

Les pistes ajoutées apparaissent dans le choix des pistes. Les voitures
ajoutées s'obtiennent comme les voitures bonus : écran d'échange (Remplacer).
Pour leurs textures HD : pack pod-platinum-hd.

Ne copiez jamais dans l'installation GOG : seulement dans ce DATA, qui est
une copie. Les fonctions propres à l'exécutable modifié de Platinum (PodKit)
ne sont pas reprises.


--------------------------------------------------------------------------------
 6. LE FICHIER SAVES\nitro.toml
--------------------------------------------------------------------------------

Tous les réglages de Nitro, commentés ligne par ligne dans le fichier
lui-même. Toutes les lignes sont facultatives (une ligne absente = valeur par
défaut). Les nombres à virgule s'écrivent avec un point : 2.5.

  [boost]     le nitro     : enabled, key, pad_button, damage_threshold,
                             charge_without_damage, charge_seconds,
                             reference_kmh, boost_seconds, kick_kmh,
                             thrust_kmh_per_s, torque_gain
  [textures]  textures HD  : pack, relief, parallax, cavity, shine,
                             detail
  [textures.generate]      : enabled, tool, model, cache, gpu (chapitre 4 bis)
  [interface] interface HD : pack, redraw_cockpit (chapitre 4 ter)
  [lighting]  lampes placées : enabled, intensity (0 à 4), cars, shadows,
                             built_in, game_lights, file, shapes,
                             shapes_key ; les lampes d'une piste
                             viennent de file (un fichier, ou un dossier de
                             <PISTE>.toml), sinon du pack de [textures]
                             (lights/<PISTE>.toml), sinon de celui fourni
                             avec Nitro (built_in : 52 pistes), sinon du
                             jeu lui-même (game_lights : 7 pistes de POD
                             Gold en ont, dont Beltane, Zed et Galleria) ;
                             F10 en course (shapes_key) enlève les
                             textures : les formes et la lumière seules ;
                             shadows (ombres par lancer de rayons) ne marche
                             qu'en OpenGL 4.3 ou en Vulkan ([render],
                             chapitre 6 bis) ;
                             en OpenGL 3.3 il est sans effet
  [bloom]     halo lumineux : enabled, intensity (0 à 4), threshold (0.3
                             à 1), everywhere ; un halo autour des
                             lumières vives (néons, plafonniers) ; par
                             défaut seulement dans les tunnels et les vues
                             très sombres (everywhere = true : partout)
  [skies]     ciels        : pack, mode, dynamic, panorama_hd,
                             panorama_smooth, [skies.tracks] (chap. 4)
  [fonts]     police       : style ("original" ou "vector"), scale (2 à 8)
  [impacts]   chocs        : enabled, intensity, style (chapitre 4 quater)
  [sounds]    bruitages    : enabled, nitro, impacts (chapitre 4 quater)
  [music]     musiques     : enabled, folder, default, [music.tracks]
                             (chapitre 4 quinquies)
  [fps]       compteur     : shown (affiché au départ), key (F11),
                             pad_button ("RS", clic du stick droit ;
                             "Back" pour Select ; "none" pour aucun)
  [render]    moteur       : engine ("opengl" ou "vulkan"), opengl ("3.3" ou
                             "4.3"), hardware_rays, chapitre 6 bis

[boost], [textures], [lighting], [bloom], [impacts], [sounds], [music] et [skies] sont relus à chaque course (revenir au menu et
repartir suffit). [fonts] et [interface] (menus) : relancer le jeu.

Une valeur hors bornes est remplacée par sa valeur par défaut. Une clé mal
écrite ou inconnue, ou une section qu'une version plus ancienne du jeu ne
connaît pas, fait ignorer sa section seule (valeurs par défaut) ; les autres
sections restent prises en compte. Si un réglage semble ignoré, vérifiez
l'orthographe et le journal du jeu.

Modèle complet commenté : docs/nitro/nitro.toml.example dans le code source.


--------------------------------------------------------------------------------
 6 bis. OPENGL 3.3, OPENGL 4.3 OU VULKAN
--------------------------------------------------------------------------------

Le jeu existe en trois programmes, côte à côte dans ce dossier :
  open-pod.exe        OpenGL 3.3, comme Open-Pod : toutes les cartes graphiques
  open-pod-gl43.exe   OpenGL 4.3 : en plus, les ombres des lampes placées
                      ([lighting] shadows : murs, piliers et toits portent
                      leur ombre sous les plafonniers)
  open-pod-vulkan.exe Vulkan (bibliothèque wgpu), le nouveau moteur : la même
                      image, les ombres des lampes comprises

On lance toujours open-pod.exe (le lanceur le fait). Le choix se fait dans
SAVES\nitro.toml :

  [render]
  engine = "vulkan"       Vulkan ; "opengl" (par défaut) : OpenGL
  opengl = "4.3"          OpenGL 4.3 ; "3.3" (par défaut) : OpenGL 3.3
  hardware_rays = true    en Vulkan, expérimental : les ombres des lampes par
                          les unités de lancer de rayons de la carte, si elle
                          en a ; même image. false (par défaut) : par calcul

open-pod.exe passe alors la main à l'autre programme, avec les mêmes options
et le même dossier, et attend qu'il se ferme (deux open-pod dans le
gestionnaire des tâches : c'est normal). Si ce programme manque, ne démarre
pas, ou si la carte graphique ou son pilote n'a pas ce qu'il lui faut,
open-pod.exe le dit dans le journal et continue : de Vulkan à l'OpenGL de la
ligne opengl, d'OpenGL 4.3 à 3.3. Lu au lancement : relancer le jeu après un
changement.

Lancés directement, open-pod-gl43.exe dessine toujours en OpenGL 4.3 et
open-pod-vulkan.exe toujours en Vulkan (ils le signalent dans le journal si
nitro.toml demande autre chose). Portable à deux cartes graphiques : le choix
de la carte fait dans les paramètres graphiques de Windows vaut pour un
programme ; le refaire pour chacun.


--------------------------------------------------------------------------------
 7. POLICE NETTE
--------------------------------------------------------------------------------

  [fonts]
  style = "vector"

redessine les textes des menus et du tableau de bord avec une police
vectorielle (Saira, licence libre OFL), aux mêmes places et couleurs.
Les libellés peints dans les images des menus (« UN JOUEUR »...) ne changent
pas : ce sont des images. Avec un pack d'interface, « KMH » et « Rapport »
sont redessinés aussi (chapitre 4 ter).


--------------------------------------------------------------------------------
 8. METTRE À JOUR CETTE INSTALLATION
--------------------------------------------------------------------------------

Le script nitro-work\installer-pod-nitro.ps1 (poste de développement)
recompile le jeu et recopie le programme, Real-ESRGAN et ce fichier. Il
garde DATA, SAVES (votre nitro.toml et le cache HD) et NITRO :

  powershell -ExecutionPolicy Bypass -File installer-pod-nitro.ps1


--------------------------------------------------------------------------------
 9. LIMITES CONNUES
--------------------------------------------------------------------------------

  - Nitro : course simple et championnat à un joueur seulement.
  - Textures HD : certaines chaussées restent floues ou rayées, des taches de
    peinture sont lues comme des creux.
  - Textures fabriquées : la licence des poids du modèle realesrgan-x4plus
    reste à confirmer auprès de son auteur avant une diffusion publique.
  - Ciel de pack : immobile (plus de nuages qui dérivent), seulement en
    course (l'aperçu des menus garde le ciel d'origine).
  - Ciel dynamique : seulement en course ; les éclairs n'éclairent pas la
    piste ; pas encore de pluie ni de tonnerre.
  - Bande de décor HD ou lissée : seulement en course (l'aperçu des menus
    garde la bande du jeu).
  - Testé sous Windows seulement pour l'instant.
