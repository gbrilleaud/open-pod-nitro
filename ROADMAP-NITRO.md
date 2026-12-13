# Open-Pod Nitro — Feuille de route

Source : page ChatGPT « Feuille de route POD Gold », récupérée le 13 décembre 2026. Le nom du fork est désormais Open-Pod Nitro ; les objectifs fonctionnels ci-dessous sont conservés. Les règles permanentes de développement sont dans `CLAUDE.md`.

Le projet part d’open-pod, la réimplémentation Rust du jeu. Le premier jalon est un essai en course sur Beltane avec **un tronçon de piste HD, une voiture HD avec relief et un nitro de rattrapage**. La suite étend ce travail aux effets, à la météo, au multijoueur local et à la cinématique. [Architecture d’open-pod](https://github.com/wberger/open-pod#layout)

# 1. Textures HD pour la piste et les voitures

## Piste

- Utiliser le tunnel de Beltane pour comparer trois versions du même matériau au même endroit et sous la même lumière. Texture d’origine, agrandissement HD de référence, puis matériau HD réinterprété avec relief.
- Préparer les matériaux dans Blender et Material Maker. Démarrer avec des PNG de couleur et de normales. Garder la hauteur comme source de travail et ajouter la rugosité aux matériaux dont le rendu en bénéficie, notamment le métal et les surfaces mouillées.
- Charger les remplacements via un pack externe et un manifeste qui associe les images aux tuiles d’origine. Une entrée absente utilise la texture du jeu. Vérifier les raccords, les bords d’atlas et le scintillement à vitesse réelle. [Formats de textures POD](https://tanepiper.github.io/pod-planet-of-death/formats/textures) · [Extension POD pour Blender](https://extensions.blender.org/add-ons/io-scene-pod/) · [Exemple de shader de normales raylib](https://github.com/raysan5/raylib/blob/master/examples/shaders/shaders_normalmap_rendering.c)

## Voitures

- Donner à **chaque voiture** des textures ultra détaillées et une carte de normales. Travailler la peinture, le métal exposé, les joints de panneaux, les rivets et les rayures. Utiliser une carte de rugosité lorsque la finition doit distinguer plusieurs matériaux.
- Valider le rendu sur une voiture entière avant de décliner le parc. Partir du placement des textures sur le modèle. Vérifier les raccords entre panneaux et les zones à UV miroir. Repérer les surfaces qui demandent un placement différent pour accueillir des marquages asymétriques.
- Tester la même voiture dans la visionneuse puis en course, à plusieurs distances et dans les états intact, endommagé et détruit. Garder les salissures de course sur une couche distincte de la peinture pour que les projections évoluent pendant la partie. [Visionneuse et états de dégâts](https://github.com/wberger/open-pod#car-viewer-controls) · [Formats des voitures](https://tanepiper.github.io/pod-planet-of-death/formats/cars)

# 2. Nitro de rattrapage

- Commencer en course solo avec une jauge vide. La recharge devient disponible après un seuil de dégâts à régler. Un bouton consomme la charge pour ajouter brièvement du couple moteur. Placer la jauge près de l’indicateur de dégâts.
- Pour le premier prototype, faire évoluer la charge au pas de la simulation. Prendre la vitesse de pointe avec le réglage de départ comme référence. Une recharge complète en 8 s à 300 km/h donnerait 6,4 s à 240 km/h et 9,6 s à 360 km/h. Utiliser la vitesse de pointe après dégâts comme variante de réglage à comparer si l’on veut accentuer le rattrapage.
- Tester le seuil, la durée de poussée et le gain réel en sortie de virage. Vérifier notamment si provoquer un choc volontaire peut faire gagner du temps. [Physique, entrées et HUD d’open-pod](https://github.com/wberger/open-pod#layout)
- *Ajout de Guillaume, 13 décembre 2026.* À l’activation, émettre un nuage de fumée derrière la voiture avec une petite flamme à l’échappement. Choisir l’effet parmi plusieurs variantes présentées. Mutualiser le moteur de particules avec les étincelles et débris des chocs (section 3).

# 3. Chocs, débris et bruit des moteurs

- Déclencher des étincelles et des débris au point de contact entre deux voitures ou contre un mur. Moduler leur direction et leur quantité selon le choc. Conserver la déformation actuelle de la carrosserie et vérifier qu’un frottement prolongé produit un effet continu lisible.
- Donner une signature sonore à chaque voiture, inspirée des Harley-Davidson et des grosses motos. Faire suivre le son au régime et à l’ouverture de l’accélérateur. Commencer par deux voitures aux timbres nettement différents et écouter leurs transitions entre ralenti, accélération et décélération.

# 4. Ciels, météo et projections

- Composer des skyboxes détaillées et des ambiances propres à chaque circuit. Prévoir soleil et ciel bleu, nuages étranges, bruine, gros orages, neige et tempêtes anormales inspirées de l’ambiance des émissions de *S.T.A.L.K.E.R.* Ajouter selon le circuit des oiseaux ou des créatures extraterrestres originales.
- Au premier stade, choisir une météo au départ parmi celles du circuit. La météo agit sur le rendu et les projections. Les performances des voitures restent celles de la course sèche. Ajouter ensuite les transitions pendant la course. Une éventuelle influence sur la conduite fera l’objet d’un réglage séparé.
- Choisir les projections des roues selon le sol et la météo. Eau sur chaussée mouillée, boue, neige ou mousse verdâtre sur les zones de mousse de POD. Commencer par les marques visibles sur les carrosseries touchées, puis ajouter les traces sur la piste et les parois là où les projections retombent.
- Pour la neige, identifier ensemble les portions ouvertes et les zones abritées sous les ponts et dans les tunnels. Tester une couverture définie au départ, puis son accumulation pendant la course.

# 5. Écran partagé jusqu’à quatre joueurs

- Étendre l’écran partagé local à quatre joueurs avec une grille 2 × 2, des commandes, une caméra et un HUD par joueur.
- Tester quatre manettes et la lisibilité des jauges en course. Mesurer la fluidité avec les textures HD, les particules et la météo actives. [Écran partagé actuel](https://github.com/wberger/open-pod#multi-player)

# 6. Cinématique d’intro 4K

- Reprendre le storyboard de l’intro d’origine avec les mêmes plans, le même ordre, les mêmes cadrages, les mêmes mouvements de caméra et les mêmes trajectoires et mouvements des voitures.
- Réinterpréter les textures, les formes, les détails, l’éclairage et les projections. Prendre les courts métrages de Gossip Goblin comme référence pour la richesse des matières et l’atmosphère. Tester un plan de 5 à 10 secondes avant d’engager un budget de génération sur toute la vidéo.
- Comparer le premier plan à la référence sur le cadrage, le timing et les trajectoires. Une fois l’approche validée, monter les plans et préparer la sortie 4K. [Gossip Goblin](https://www.youtube.com/@Gossip.Goblin) · [ElevenLabs Image & Video](https://elevenlabs.io/docs/eleven-creative/playground/image-video) · [Runway Edit Studio](https://help.runwayml.com/hc/en-us/articles/51683104370451-Creating-with-Edit-Studio)

# 7. Ray tracing en jeu

- Évaluer un mode de rendu optionnel. Prototyper les reflets d’une carrosserie et d’une chaussée mouillée dans la même scène. Comparer la qualité et le temps de rendu en solo puis en écran partagé.
- Chiffrer la voie d’intégration après ce prototype. Le rendu actuel passe par raylib et OpenGL. Un chemin de ray tracing matériel demanderait d’évaluer une autre voie de rendu. Étudier les ombres et l’éclairage indirect après les reflets. [FAQ de raylib](https://github.com/raysan5/raylib/blob/master/FAQ.md) · [Ray tracing Vulkan](https://www.khronos.org/assets/uploads/apis/Vulkan-Ray-Tracing-Nov20.pdf)

# Ressources et calendrier indicatif

- **Premier lot gratuit.** Asphalte, béton et métal peint en 1K ou 2K, deux ciels HDR ou EXR et quelques sprites PNG transparents. Privilégier les fichiers sources et une licence qui permet la redistribution si le pack doit être publié. [ambientCG](https://docs.ambientcg.com/license/) · [Poly Haven](https://polyhaven.com/license) · [Kenney Particle Pack](https://kenney.nl/assets/particle-pack) · [Licence Fab](https://www.fab.com/eula)
- **2 à 4 semaines** pour le premier essai, avec un tronçon de Beltane, une première voiture HD et le nitro solo. Revoir cette estimation après le premier essai du shader et de l’atlas sur la voiture.
- **2 à 4 mois** pour une démo soignée sur un circuit et deux voitures, avec chocs, moteurs distincts, deux ambiances météo et une première salissure de carrosserie.
- **9 à 18 mois ou plus** pour la feuille de route étendue, selon le nombre de circuits et de voitures traités, la production de l’intro et la voie retenue pour le ray tracing. Ces durées sont cumulatives et supposent une personne expérimentée presque à temps plein, avec l’aide de Codex et des ressources réutilisables.

---

## Note de mise en œuvre pour Claude (ajout du 13 décembre 2026)

Les estimations ci-dessus sont celles de la feuille de route originale, pas un engagement ni une durée de travail de l'agent. Claude remplace Codex comme agent principal d'implémentation pour le moment. Commencer par l'audit et la compilation de référence puis le premier jalon Beltane ; ne pas engager de migration de moteur ou de dépenses de génération vidéo sans validation de Guillaume. Les assets indisponibles ou non redistribuables doivent être signalés ; utiliser des ressources de test autorisées, sans les présenter comme des créations définitives. Les liens de référence de la page ont été conservés sans nouvelle vérification. Maintenir `NITRO-PROGRESS.md` pour tracer les tâches, tests, limitations et reprises.
