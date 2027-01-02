# Schola Sumeriana

Une application de bureau, en Rust, pour apprendre à lire et à tracer le cunéiforme sumérien. En français.

![Le parcours](docs/parcours.png)

On commence par un clou vertical. Au bout du troisième chapitre, on lit en entier une brique estampillée d'Ur-Namma, roi d'Ur vers 2100 av. J.-C. ; au bout du onzième, l'inscription qui raconte le creusement de son grand canal.

## Ce qu'on y trouve

- **106 signes** en 11 chapitres, avec leurs valeurs logographiques, phonétiques et déterminatives, leur origine et les signes à ne pas confondre.
- **Le tracé, clou par clou.** On pose la tête du clou et on glisse jusqu'à la pointe ; on appuie simplement pour un crochet. Trois niveaux : guidé, estompé, de mémoire. À la souris, au pavé tactile ou au stylet.
- **19 textes.** Le premier est un exercice, les 18 autres sont authentiques et référencés au CDLI : briques, sceaux de scribes, dédicaces, reçus d'orge.
- **Une voix** : chaque signe, mot et texte s'écoute, avec le mot en cours illuminé. Des exercices demandent de reconnaître un son ou de lire à voix haute. Voir [docs/voix.md](docs/voix.md).
- **Trois jours par leçon** : une leçon se travaille trois jours différents avant d'ouvrir la suivante. Les deuxième et troisième séances se font de mémoire, et deux reprises sont proposées dans les deux semaines qui suivent.
- **Un guide à chaque pas** : une visite de l'application au premier démarrage, puis, pour chaque leçon, une présentation de ce qu'on va voir et un résumé de ce qu'il faut retenir.
- **La révision espacée.** Chaque signe revient au moment où il commence à s'effacer.
- **Un atelier** pour s'exercer librement. En « argile libre », l'application reconnaît le signe que vous dessinez.
- **De quoi tenir dans la durée** : une ration quotidienne d'orge, des séries de jours, les rangs de l'école de scribes et douze sceaux-cylindres à gagner.
- **Votre propre sceau de scribe**, à composer ligne par ligne avec les signes de vos leçons acquises. Chaque leçon acquise enrichit la palette, et l'application lit le résultat à voix haute.

| | |
|---|---|
| ![Tracer un signe](docs/tracer.png) | ![Lire une brique](docs/lire.png) |

## Installer

Il faut [Rust](https://rustup.rs) 1.95 ou plus récent. La première compilation prend quelques minutes.

### Linux

```bash
./packaging/linux/install.sh
```

Le script installe le programme avec `cargo`, puis l'ajoute au menu des applications. Si la compilation réclame des bibliothèques système (Debian, Ubuntu) :

```bash
sudo apt install build-essential pkg-config libasound2-dev libxkbcommon-x11-0 libwayland-client0
```

### Windows

L'installeur est un simple `.exe`, en français, qui ne demande pas de droits d'administrateur. Pour le produire, il faut Rust et [NSIS 3](https://nsis.sourceforge.io) (`winget install NSIS.NSIS`) :

```powershell
powershell -ExecutionPolicy Bypass -File packaging\windows\build.ps1
```

On peut aussi le construire depuis Linux, avec les paquets `nsis` et `gcc-mingw-w64-x86-64` et la cible Rust `x86_64-pc-windows-gnu` :

```bash
./packaging/windows/build.sh
```

L'installeur se trouve ensuite dans `target/`. Il n'est pas signé : au premier lancement, Windows peut afficher un avertissement, que l'on passe par « Informations complémentaires », puis « Exécuter quand même ». La désinstallation conserve votre progression.

### macOS

```bash
cargo install --locked --path .
```

Lancez ensuite `schola-sumeriana`.

### Sans installer

```bash
cargo run --release
```

## Votre progression

Elle est enregistrée dans un seul fichier, `progression.json`, sur votre machine ; l'application n'utilise pas le réseau.

| Système | Dossier |
|---|---|
| Linux | `~/.local/share/schola-sumeriana/` |
| macOS | `~/Library/Application Support/schola-sumeriana/` |
| Windows | `%APPDATA%\schola-sumeriana\data\` |

La variable d'environnement `SCHOLA_SUMERIANA_DATA` permet de choisir un autre dossier.

## Choix savants

- **Forme des signes** : celle de Noto Sans Cuneiform, proche des formes de la fin du IIIe millénaire. Une vraie tablette s'en écarte selon l'époque, le lieu et la main.
- **Ordre des clous** : l'ordre proposé (de gauche à droite et de haut en bas) est une commodité d'apprentissage, pas une reconstitution. L'application accepte les clous dans n'importe quel ordre.
- **Translittération** : š, ĝ (ou ŋ, au choix) et ḫ. Les textes suivent le corpus cité, avec *kala-ga* pour KAL.GA.
- **Traductions et notices** : rédigées par une IA et confrontées aux sources ci-dessous, mais pas relues par un sumérologue. Pour un usage universitaire, reportez-vous aux éditions.

## Pour contribuer

Tout le contenu se trouve dans `data/`, en TOML : signes, mots, textes, chapitres, ouvertures et résumés des leçons. Les tests vérifient que chaque lecture est attestée dans l'Oracc Sign List, qu'aucun texte n'emploie un signe non encore enseigné et que chaque signe peut être tracé.

```bash
cargo test
```

`tools/traces/` contient les scripts qui ont décomposé les signes en clous.

## Sources et licences

Le code est sous licence MIT.

- Valeurs des signes : [Oracc Sign List](https://github.com/oracc/osl), CC0.
- Textes : [MTAAC Gold Corpus](https://github.com/cdli-gh/mtaac_gold_corpus), CC0, en partie dérivé d'[ETCSRI](http://oracc.museum.upenn.edu/etcsri/) (G. Zólyomi, B. Tanos, S. Sövegjártó).
- Tracés : dérivés de [Noto Sans Cuneiform](https://github.com/notofonts/cuneiform), SIL Open Font License 1.1. `data/strokes.json` reste sous cette licence.
- Voix : sons produits avec la voix Piper [cy_GB-bu_tts-medium](https://huggingface.co/rhasspy/piper-voices), entraînée sur les corpus de l'unité des technologies de la langue de l'université de Bangor (techiaith), licence CC-BY. Ce modèle a été affiné à partir de la voix anglaise « lessac », dont le corpus d'origine a ses propres conditions : à vérifier avant tout usage commercial.
- Polices : Noto Sans Cuneiform, Gentium Plus, Alegreya Sans et Cormorant Garamond, SIL Open Font License 1.1. Les licences sont dans `assets/fonts/`.
