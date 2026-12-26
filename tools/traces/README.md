# Extraction des clous

`data/strokes.json` décrit chaque signe clou par clou. Ces scripts l'ont produit à partir des contours de Noto Sans Cuneiform, dans laquelle les clous sont fusionnés.

Il faut Python 3 avec `numpy` et `shapely`, et deux sources à placer dans ce dossier :

```bash
git clone --depth 1 https://github.com/notofonts/cuneiform noto-src
```

```bash
mkdir -p osl && curl -L https://raw.githubusercontent.com/oracc/osl/master/00lib/osl.asl -o osl/osl.asl
```

Puis :

```bash
python3 ajuste.py
```

```bash
python3 exporte.py
```

- `ajuste.py` retrouve les clous de chaque signe de `plan.py` (une à deux minutes).
- `exporte.py` applique les corrections de `retouches.py`, ordonne les clous et réécrit `data/strokes.json`.

Pour ajouter un signe, inscrivez-le dans `plan.py`, relancez les deux scripts, puis complétez `data/signs.toml`, `data/units.toml` et `data/osl.json`. Les indices de `retouches.py` renvoient à l'ordre des clous trouvés par `ajuste.py` : ils sont à revoir si l'algorithme change.

Format d'une empreinte, en unités de la police (y vers le haut) :

- `["w", ax, ay, bx, by, tx, ty]` : un clou, avec les deux coins de la tête et la pointe ;
- `["h", sx, sy, cx, cy, ux, uy, vx, vy]` : un crochet, avec le sommet, le creux et les deux extrémités.
