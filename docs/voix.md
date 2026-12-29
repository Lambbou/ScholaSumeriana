# Lire le sumérien à voix haute

## Ce que l'on peut prononcer

Le sumérien n'a plus de locuteurs depuis environ quatre mille ans. Sa phonologie se reconstitue surtout à travers les syllabaires et les listes lexicales akkadiennes. L'application suit donc la prononciation conventionnelle des sumérologues, et le dit à l'élève :

- *š* comme « ch », *ĝ* comme « ng », *ḫ* comme le « ch » de l'allemand « Bach », *u* comme « ou », *r* roulé ;
- les indices et les déterminatifs ne se prononcent pas ;
- les signes d'un mot se lient et une lettre redoublée ne s'entend qu'une fois : *lugal-a-ni* se dit « lugalani » ;
- la place de l'accent est inconnue. La voix accentue l'avant-dernière syllabe, faute de mieux.

Ces règles sont dans `src/phonetics.rs`.

## Principe

Chaque son est un petit fichier, nommé d'après **ce que l'on entend** et non d'après le signe. Les homophones partagent donc un enregistrement, et 288 fichiers (2 Mo) couvrent tous les signes, mots et textes. Ils sont inclus dans l'exécutable : ni réseau, ni installation.

## Étapes

### 1. Voix de synthèse et exercices : fait

- Écoute des signes, des mots, des lignes et des textes entiers, avec le mot en cours illuminé.
- Lecture automatique des signes nouveaux et des réponses. Espace répète.
- « Quel signe entendez-vous ? », « Quel mot entendez-vous ? » : ni homophones (*u*, *u₄*) ni sons trop proches (*bi*, *pi* ; *u*, *ud*) parmi les réponses. Une aide répète le son, épelle le mot et en donne une transcription à la française.
- « Lisez ce mot à voix haute » : l'élève lit, écoute le mot épelé puis lié, et se juge.
- Guide de prononciation, volume, coupure du son. Sans sortie audio, les questions d'écoute ne sont pas posées.

### 2. Voix humaine

Une voix de synthèse ne vaut pas celle d'un sumérologue. Tout enregistrement déposé dans le dossier `voix`, à côté du fichier de progression, remplace le son du même nom, sans recompiler :

- format `.ogg` (Vorbis) ou `.wav` ;
- nom : la prononciation, avec `sz` pour *š*, `j` pour *ĝ* et `x` pour *ḫ* (*šeš* → `szesz.ogg`, *diĝir* → `dijir.ogg`).

`cargo run -- --lister-sons` donne la liste à enregistrer. Commencer par les sons qui ont des défauts dans `tools/voix/rapport.json`.

### 3. S'enregistrer et se comparer

Enregistrer l'élève au micro et lui faire réentendre sa lecture juste après le modèle. Aucune note automatique dans un premier temps : un reconnaisseur assez fiable alourdirait beaucoup l'application, et la norme elle-même est une convention.
