# Fabrication des sons

Ces scripts ne servent qu'à refaire les sons de `assets/voix`. L'application n'en a pas besoin.

1. `cargo run -- --lister-sons > sons.tsv` écrit la liste des sons nécessaires, avec leur découpage en syllabes.
2. `synthese.py` prononce une suite de phonèmes (API) avec la voix Piper `cy_GB-bu_tts-medium`. C'est une voix galloise : le gallois possède d'origine les sons ŋ (ĝ), χ (ḫ), ʃ (š) et le r roulé, y compris en début de mot. Le modèle est à télécharger et à placer dans `tools/voix/cy_GB-bu_tts-medium/`.
3. `jury.py` fait écouter chaque prise à [Allosaurus](https://github.com/xinjli/allosaurus), un reconnaisseur de phonèmes indépendant des langues, et mesure si l'on entend bien ce qu'on voulait plutôt qu'un son voisin.
4. `python3 fabrique.py sons.tsv sortie [son…]` fait jusqu'à 72 prises par son et garde la meilleure.
5. `python3 choix.py sons.tsv serie1 serie2 sortie` départage deux séries.

`rapport.json` donne, pour chaque son retenu, sa note (0 : parfait), son avance sur le voisin le plus proche et ce voisin. Une avance négative signale un son à réécouter en priorité. C'est surtout le cas des occlusives sonores (*d* entendu *t*, *g* entendu *k*).

Paquets Python : `numpy scipy soundfile onnxruntime torch allosaurus`.
