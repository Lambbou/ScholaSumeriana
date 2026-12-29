"""Fabrique les sons de l'application : plusieurs prises de chacun, on garde la meilleure.

    cargo run -- --lister-sons > sons.tsv
    python3 fabrique.py sons.tsv ../../assets/voix [son…]
"""
import itertools, json, os, sys
from multiprocessing import get_context
import numpy as np, soundfile as sf

from jury import TIMBRES, formants, juger
from synthese import Voix

VOIX, LOCUTEUR = 'cy_GB-bu_tts-medium', 3
CONSONNES = {'ĝ': 'ŋ', 'ḫ': 'x', 'š': 'ʃ', 'g': 'ɡ', 'y': 'j'}


def fichier(son):
    """Nom de fichier sans caractère spécial ; doit suivre `voice::file_name`."""
    return son.replace('š', 'sz').replace('ĝ', 'j').replace('ḫ', 'x') + '.ogg'


def transcriptions(syllabes):
    """Variantes API : accent sur l'avant-dernière syllabe, voyelle accentuée longue ou brève."""
    if syllabes == ['e']:
        yield from ('ˈɛː', 'ˈeː')   # plus ouvert, pour bien l'opposer à « i »
        return
    accent = max(0, len(syllabes) - 2)
    for longue, brefs in itertools.product((True, False), ({'e': 'ɛ', 'i': 'i', 'u': 'u'}, {'e': 'e', 'i': 'ɪ', 'u': 'ʊ'})):
        api = ''
        for i, s in enumerate(syllabes):
            for c in s:
                if c not in 'aeiu':
                    api += CONSONNES.get(c, c)
                elif i != accent:
                    api += brefs.get(c, c)
                elif longue:
                    api += 'ˈ' + {'a': 'ɑ', 'e': 'e', 'i': 'i', 'u': 'u'}[c] + 'ː'
                else:
                    api += 'ˈ' + brefs.get(c, c)
        yield api


# Plus long silence toléré dans un mot, en centièmes de seconde.
TROU = 8


def energie(a, sr):
    pas = int(sr * .01)
    return np.array([np.sqrt(np.mean(a[i:i + pas] ** 2)) for i in range(0, len(a) - pas + 1, pas)])


def desherber(a, sr):
    """Coupe les silences du début et de la fin, et raccourcit en fondu ceux du milieu."""
    pas, e = int(sr * .01), energie(a, sr)
    e = e / e.max()
    net = np.nonzero(e > .08)[0]
    debut, fin = net[0], net[-1]
    while debut > 0 and net[0] - debut < 25 and e[debut - 1] > .015:
        debut -= 1
    while fin < len(e) - 1 and e[fin + 1] > .012:
        fin += 1
    a, e = a[max(0, debut - 1) * pas:(fin + 3) * pas], e[max(0, debut - 1):fin + 3]
    morceaux, reprise, k = [], 0, 0
    while k < len(e):
        n = k
        while n < len(e) and e[n] < .035:
            n += 1
        if n - k > TROU and k > 0 and n < len(e):
            morceaux.append(a[reprise * pas:(k + TROU // 2 + 1) * pas])
            reprise = n - TROU // 2
        k = max(n, k + 1)
    morceaux.append(a[reprise * pas:])
    out = morceaux[0]
    for m in morceaux[1:]:
        f = np.linspace(0, 1, pas)
        out = np.concatenate([out[:-pas], out[-pas:] * (1 - f) + m[:pas] * f, m[pas:]])
    return out.copy()


def parole(a, sr):
    """Durée réellement audible, en secondes."""
    e = energie(a, sr)
    return float(np.count_nonzero(e > .2 * e.max()) * .01)


def tailler(a, sr):
    """Retire les silences, relève les syllabes faibles, adoucit les bords et égalise le volume."""
    a, pas = desherber(a, sr), int(sr * .01)
    e = energie(a, sr)
    lisse = np.convolve(np.pad(e, 3, 'edge'), np.ones(7) / 7, 'valid') / e.max()
    gain = np.where(lisse > .04, np.clip(lisse, .2, 1) ** -.4, 1.)
    a *= np.interp(np.arange(len(a)), (np.arange(len(gain)) + .5) * pas, gain)
    entree, sortie = int(sr * .006), int(sr * .05)
    a[:entree] *= np.linspace(0, 1, entree)
    a[-sortie:] *= np.linspace(1, 0, sortie) ** 2
    voise = e[e > e.max() * .2]
    a *= .11 / np.sqrt(np.mean(voise ** 2))
    return a * min(1, .89 / np.abs(a).max())


# Lenteurs essayées et durée minimale de parole, selon le nombre de syllabes. Un son bref ne laisse
# rien à quoi se raccrocher : plus il est court, plus on le tient.
ALLURES = {1: ((1.7, 2.1, 2.5), .34), 2: ((1.5, 1.8, 2.1), .5), 3: ((1.4, 1.6, 1.8), .66)}
LONG = ((1.35, 1.5, 1.65), .8)


def defauts(a, sr, son, syllabes, note, voisin, manque, niveau):
    """Ce qui disqualifie une prise, même bien notée."""
    out = []
    minimum = ALLURES.get(len(syllabes), LONG)[1]
    if parole(a, sr) < (.5 if len(son) == 1 else minimum):
        out.append('bref')
    if len(a) / sr > 1.1 + .22 * len(syllabes):
        out.append('long')
    if niveau < .3:
        out.append('voyelle étouffée')
    # Le jury distingue mal les consonnes finales : on ne s'alarme que si l'écart est net.
    finale = son[-1] not in 'aeiu' and manque[1] == son[:-1]
    if manque[0] < (-4 if finale else -.5):
        out.append('son avalé')
    if note < -2:
        out.append('douteux')
    if son in TIMBRES:
        f1, f2 = formants(a, sr)
        b = TIMBRES[son]
        if not (b[0] <= f1 <= b[1] and b[2] <= f2 <= b[3]):
            out.append('timbre')
        elif 'douteux' in out or 'son avalé' in out:
            # Le jury reconnaît mal une voyelle seule : son timbre mesuré suffit.
            out = [d for d in out if d not in ('douteux', 'son avalé')]
    return out


def travail(ligne):
    global voix
    if 'voix' not in globals():
        voix = Voix(VOIX, LOCUTEUR)
    son, syllabes = ligne
    prises, frein = [], float(os.environ.get('FREIN', 1))   # au-delà de 1, plus lent
    for tour in range(5):
        for api in dict.fromkeys(transcriptions(syllabes)):
            for lenteur, (bruit, duree) in zip(ALLURES.get(len(syllabes), LONG)[0], ((.35, .3), (.5, .4), (.6, .6))):
                a = voix.dire(api + '.', lenteur * frein, bruit, duree)
                if np.abs(a).max() > .02:
                    # On juge le son tel qu'il sera livré.
                    a = tailler(a, voix.frequence)
                    verdict = juger(a, voix.frequence, son)
                    note, voisin, manque, niveau = verdict
                    mal = defauts(a, voix.frequence, son, syllabes, *verdict)
                    valeur = note + min(voisin[0], 1.5) + min(manque[0], 1.5) + min(niveau, .6)
                    prises.append((-len(mal), valeur, api, a, verdict, mal))
        if sum(p[0] == 0 and p[1] > 1 for p in prises) >= 2:
            break
        if sum('bref' in p[5] for p in prises) > len(prises) / 2:
            frein *= 1.25
    prises.sort(key=lambda p: p[:2])
    _, _, api, a, verdict, mal = prises[-1]
    return son, verdict, mal, api, len(prises), a, voix.frequence


if __name__ == '__main__':
    table, sortie, choix = sys.argv[1], sys.argv[2], sys.argv[3:]
    lignes = [l.rstrip('\n').split('\t') for l in open(table, encoding='utf8')]
    lignes = [(s, c.split('·')) for s, c in lignes if not choix or s in choix]
    os.makedirs(sortie, exist_ok=True)
    rapport = {}
    with get_context('spawn').Pool() as p:
        for son, (note, voisin, manque, niveau), mal, api, n, a, sr in p.imap_unordered(travail, lignes):
            sf.write(f'{sortie}/{fichier(son)}', a.astype(np.float32), sr, format='OGG', subtype='VORBIS')
            rapport[son] = {'note': round(note, 2), 'voisin': [voisin[1], round(voisin[0], 2)],
                            'amputé': [manque[1], round(manque[0], 2)], 'niveau': round(niveau, 2),
                            'durée': round(len(a) / sr, 2), 'parole': round(parole(a, sr), 2), 'prises': n, 'api': api, 'défauts': mal}
            print(f'{len(rapport)}/{len(lignes)}', son, rapport[son], flush=True)
    lignes = [f'{json.dumps(s, ensure_ascii=False)}: {json.dumps(r, ensure_ascii=False)}' for s, r in sorted(rapport.items())]
    open('rapport.json', 'w').write('{\n' + ',\n'.join(lignes) + '\n}\n')
