"""Fabrique les sons de l'application : plusieurs prises de chacun, on garde la meilleure.

    cargo run -- --lister-sons > sons.tsv
    python3 fabrique.py sons.tsv ../../assets/voix [son…]
"""
import itertools, json, os, sys
from multiprocessing import get_context
import numpy as np, soundfile as sf

VOIX, LOCUTEUR = 'cy_GB-bu_tts-medium', 3
SEUIL = -0.4   # au-dessous, on fait d'autres prises
CONSONNES = {'ĝ': 'ŋ', 'ḫ': 'x', 'š': 'ʃ', 'g': 'ɡ', 'y': 'j'}


def fichier(son):
    """Nom de fichier sans caractère spécial ; doit suivre `voice::file_name`."""
    return son.replace('š', 'sz').replace('ĝ', 'j').replace('ḫ', 'x') + '.ogg'


def transcriptions(syllabes):
    """Variantes API : accent sur l'avant-dernière syllabe, voyelle accentuée longue ou brève."""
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


def tailler(a, sr):
    """Retire les silences, adoucit les bords et égalise le volume."""
    pas = int(sr * .01)
    e = np.array([np.sqrt(np.mean(a[i:i + pas] ** 2)) for i in range(0, len(a) - pas, pas)])
    fort = np.nonzero(e > e.max() * .008)[0]
    a = a[max(0, (fort[0] - 4) * pas):(fort[-1] + 8) * pas].copy()
    entree, sortie = int(sr * .006), int(sr * .04)
    a[:entree] *= np.linspace(0, 1, entree)
    a[-sortie:] *= np.linspace(1, 0, sortie) ** 2
    voise = e[e > e.max() * .2]
    a *= .11 / np.sqrt(np.mean(voise ** 2))
    return a * min(1, .89 / np.abs(a).max())


def travail(ligne):
    from jury import juger
    from synthese import Voix
    global voix
    if 'voix' not in globals():
        voix = Voix(VOIX, LOCUTEUR)
    son, syllabes = ligne
    prises = []
    for tour in range(6):
        for api in dict.fromkeys(transcriptions(syllabes)):
            for bruit, duree, lenteur in ((.35, .3, 1.25), (.55, .55, 1.2), (.67, .75, 1.15)):
                a = voix.dire(api + '.', lenteur, bruit, duree)
                if np.abs(a).max() > .02:
                    # On juge le son tel qu'il sera livré.
                    a = tailler(a, voix.frequence)
                    note, avance, rival = juger(a, voix.frequence, son)
                    prises.append((note + min(avance, 1.5), note, avance, rival, api, a))
        if tour and max(p[0] for p in prises) > SEUIL + 1:
            break
    prises.sort(key=lambda p: -p[0])
    _, note, avance, rival, api, a = prises[0]
    return son, note, avance, rival, api, len(prises), a, voix.frequence


if __name__ == '__main__':
    table, sortie, choix = sys.argv[1], sys.argv[2], sys.argv[3:]
    lignes = [l.rstrip('\n').split('\t') for l in open(table, encoding='utf8')]
    lignes = [(s, c.split('·')) for s, c in lignes if not choix or s in choix]
    os.makedirs(sortie, exist_ok=True)
    rapport = {}
    with get_context('spawn').Pool() as p:
        for son, note, avance, rival, api, n, a, sr in p.imap_unordered(travail, lignes):
            sf.write(f'{sortie}/{fichier(son)}', a.astype(np.float32), sr, format='OGG', subtype='VORBIS')
            rapport[son] = [round(note, 2), round(avance, 2), rival, api, round(len(a) / sr, 2), n]
            print(f'{len(rapport)}/{len(lignes)} {son} {api} note {note:.2f} avance {avance:.2f} ({rival})', flush=True)
    json.dump(dict(sorted(rapport.items(), key=lambda x: x[1][1])), open('rapport.json', 'w'), ensure_ascii=False, indent=0)
