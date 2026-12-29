"""Beaucoup de prises pour quelques sons récalcitrants, notées sur toutes les confusions possibles.

    python3 refaire.py retouches.json sortie secondes

`retouches.json` donne pour chaque son les transcriptions à essayer ; « | » sépare des
morceaux prononcés à part puis liés. Les trois meilleures prises sont écrites en WAV,
à départager à l'oreille.
"""
import itertools, json, os, sys, time
from multiprocessing import get_context
import numpy as np, soundfile as sf
from scipy.signal import butter, sosfiltfilt

import fabrique as F
from jury import VOISINS, amputes, ecouter, niveaux, noter
from synthese import Voix


def mesure(a, sr):
    """Plus long trou interne (ms), et plus forte cassure dans les aigus."""
    p = int(sr * .005)
    e = np.array([np.sqrt((a[i:i + p] ** 2).mean()) for i in range(0, len(a) - p, p)])
    fort = np.flatnonzero(e > .08 * e.max())
    trou = plus = 0
    for k in range(fort[0], fort[-1]):
        trou = trou + 1 if e[k] < .03 * e.max() else 0
        plus = max(plus, trou)
    h, q = sosfiltfilt(butter(4, 5000, 'high', fs=sr, output='sos'), a), int(sr * .001)
    h = np.array([np.abs(h[i:i + q]).max() for i in range(0, len(h) - q, q)])
    autour = np.array([np.median(h[max(0, i - 12):i + 13]) for i in range(len(h))])
    return plus * 5, round(float((h / (autour + .004)).max()), 1)


def valeur(a, sr, son, parole):
    rivaux = [son[:i] + v + son[i + 1:] for i, c in enumerate(son) for v in VOISINS.get(c, '')] + amputes(son)
    # Sons parasites : une occlusive ou une voyelle de trop.
    rivaux += [son[:i] + x + son[i:] for i in range(1, len(son)) for x in 'tka' if son[i - 1] != x != son[i]]
    notes, ecarts, niveau = [], [], []
    for marge in (2400, 3170):
        e = ecouter(a, sr, marge)
        n = noter(e, [son] + rivaux)
        notes.append(n[0] / len(son)), ecarts.append(n[0] - n[1:]), niveau.append(min(niveaux(a, sr, son, e, marge)))
    d = np.minimum(*ecarts)
    trou, cassure = mesure(a, sr)
    p = F.parole(a, sr)
    v = (np.mean(notes) * 2 - np.clip(1 - d, 0, 4).sum() * .5 - max(0, trou - 90) / 30 - max(0, cassure - 2)
         - max(0, parole - p) * 8 - max(0, .35 - min(niveau)) * 6)
    return float(v), {'pire': [rivaux[int(d.argmin())], round(float(d.min()), 2)], 'trou': trou, 'cassure': cassure,
                      'parole': round(p, 2), 'niveau': round(min(niveau), 2)}


def lier(parties, sr):
    """Met bout à bout, en fondu, des morceaux prononcés séparément."""
    out, n = np.zeros(0), int(sr * .03)
    for x in parties:
        x = F.desherber(x, sr)
        x = x / np.sqrt(np.mean(x ** 2))
        x[:n // 3] *= np.linspace(0, 1, n // 3)
        x[-n:] *= np.linspace(1, 0, n)
        debut = max(0, len(out) - n // 2)
        somme = np.zeros(debut + len(x))
        somme[:len(out)] += out
        somme[debut:] += x
        out = somme
    return out


def prise(t):
    global voix
    if 'voix' not in globals():
        voix = Voix(F.VOIX, F.LOCUTEUR)
    son, api, lenteur, bruit, duree, parole = t
    a = F.tailler(lier([voix.dire(x + '.', lenteur, bruit, duree) for x in api.split('|')], voix.frequence), voix.frequence)
    v, r = valeur(a, voix.frequence, son, parole)
    return son, v, r, api, round(lenteur, 2), a


if __name__ == '__main__':
    sons, sortie, secondes = json.load(open(sys.argv[1], encoding='utf8')), sys.argv[2], float(sys.argv[3])
    os.makedirs(sortie, exist_ok=True)
    fin, hasard, prises = time.time() + secondes, np.random.default_rng(), {s: [] for s in sons}

    def essais():
        while time.time() < fin:
            for s, m in sons.items():
                for api in m['api']:
                    yield s, api, hasard.uniform(*m['lenteur']), hasard.uniform(.2, .65), hasard.uniform(.15, .6), m['parole']

    suite = essais()
    with get_context('spawn').Pool() as p:
        while lot := list(itertools.islice(suite, 64)):
            for s, *r in p.imap_unordered(prise, lot, chunksize=2):
                prises[s].append(r)
    for s, liste in prises.items():
        liste.sort(key=lambda r: -r[0])
        print(s, len(liste), 'prises')
        for k, (v, r, api, lenteur, a) in enumerate(liste[:3]):
            print('  ', k, round(v, 1), r, api, lenteur)
            sf.write(f'{sortie}/{F.fichier(s)[:-4]}.{k}.wav', a, 22050)
