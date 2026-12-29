# Fabrication des sons

Ces scripts ne servent qu'à refaire les sons de `assets/voix`. L'application n'en a pas besoin.

1. `cargo run -- --lister-sons > sons.tsv` écrit la liste des sons nécessaires, avec leur découpage en syllabes.
2. `synthese.py` prononce une suite de phonèmes (API) avec la voix Piper `cy_GB-bu_tts-medium`. C'est une voix galloise : le gallois possède d'origine les sons ŋ (ĝ), χ (ḫ), ʃ (š) et le r roulé, y compris en début de mot. Le modèle est à télécharger et à placer dans `tools/voix/cy_GB-bu_tts-medium/`.
3. `jury.py` fait écouter chaque prise à [Allosaurus](https://github.com/xinjli/allosaurus), un reconnaisseur de phonèmes indépendant des langues. Il mesure si l'on entend bien le son voulu plutôt qu'un voisin (*bi* et *pi*) ou qu'une forme amputée (*dumu* et *du*), et le niveau de chaque voyelle. Pour une voyelle isolée, il vérifie aussi le timbre par les formants.
4. `python3 fabrique.py sons.tsv sortie [son…]` fait jusqu'à 60 prises par son et garde la meilleure. Une prise trop brève, une voyelle étouffée ou une syllabe avalée la disqualifient. Plus un son est court, plus il est dit lentement. Compter une vingtaine de minutes pour tout refaire.

5. `python3 refaire.py retouches.json sortie secondes` insiste sur quelques sons récalcitrants : transcriptions choisies à la main, centaines de prises, et recherche des cassures et des trous. Il écrit les trois meilleures prises de chacun, à départager à l'oreille.

`rapport.json` donne les mesures de chaque son retenu : `note` (0 : parfait), `voisin` et `amputé` (la forme concurrente et l'avance sur elle), `niveau` de la voyelle la plus faible, `parole` (durée audible, en secondes) `défauts`, et `oreille` quand quelqu'un a écouté le son. Un son qui a des défauts est à réécouter en priorité. Le jury distingue mal les occlusives sonores des sourdes et les consonnes finales : l'oreille humaine a le dernier mot.

Paquets Python : `numpy scipy soundfile onnxruntime torch allosaurus`.
