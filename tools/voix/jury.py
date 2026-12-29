"""Note une prise avec le reconnaisseur de phonèmes Allosaurus.

La note est la vraisemblance (CTC) de la suite de sons voulue, rapportée à la meilleure
interprétation possible, par son. 0 : c'est ce que l'on entend le mieux ; au-dessous
de -2 environ, au moins un son est douteux.
"""
import pickle, types, warnings
import numpy as np, torch
from scipy.linalg import solve_toeplitz
from scipy.signal import resample_poly

warnings.filterwarnings('ignore')
torch.set_num_threads(1)

# Le modèle est dans un ancien format qui pourrait exécuter du code à la lecture :
# on n'accepte que des tableaux de nombres.
PERMIS = {('collections', 'OrderedDict'), ('torch._utils', '_rebuild_tensor_v2'), ('torch._utils', '_rebuild_tensor')}


class Lecteur(pickle.Unpickler):
    def find_class(self, module, nom):
        if (module, nom) in PERMIS or (module in ('torch', 'torch.storage') and nom.endswith('Storage')):
            return super().find_class(module, nom)
        raise pickle.UnpicklingError(f'refusé : {module}.{nom}')


restreint = types.ModuleType('pickle')
restreint.__dict__.update({k: getattr(pickle, k) for k in dir(pickle) if not k.startswith('__')})
restreint.Unpickler = Lecteur
restreint.load = lambda f, **k: Lecteur(f, **k).load()
charger = torch.load
torch.load = lambda chemin, map_location=None, **k: charger(
    chemin, map_location=map_location, weights_only=False, pickle_module=restreint)

from allosaurus.app import read_recognizer
from allosaurus.audio import Audio
from allosaurus.am.utils import move_to_tensor

oreille = read_recognizer()
numero = {u: i for i, u in oreille.lm.inventory.unit.id_to_unit.items()}

# Nuances acceptées pour chaque son.
SONS = {
    'a': 'a aː ä æ ɐ ɑ ɑ̱ ɒ ʌ ɐ̞ ã ă', 'e': 'e eː e̞ ɛ ə œ ø', 'i': 'i iː I i̞ ɪ i̥ y ij',
    'u': 'u uː ʊ o oː o̞ ʉ̞ ɯ ɯ̟ ɔ uə', 'b': 'b b̥ bʲ bʷ bː b̤ b̞ ɓ', 'p': 'p pʰ pː pʲ pʷ p̚',
    'd': 'd d̥ d̪ dː dʲ ɗ d̯', 't': 't tʰ t̪ t̪ʰ tː tʲ t̚', 'g': 'g ɡ ɡ̥ gː gʲ gʷ ɡʲ ɡ̤ ɣ',
    'k': 'k kʰ kː kʲ kʷ k̟ʲ', 'ĝ': 'ŋ ŋ̟ ɴ ŋ͡m ɲ', 'ḫ': 'x χ x̟ʲ ç kx h ʁ ʁ̝ hʷ çj', 'š': 'ʃ ʂ ɕ ɕː ʃʲː',
    's': 's s̪ sʲ sː sʼ', 'z': 'z z̪ zʲ', 'l': 'l l̪ lː lʲ ɫ', 'r': 'r ɾ rː ɾʲ ɾj ɾ̠ ɹ ɹ̩ ɻ ʀ ɽ',
    'm': 'm mʲ mː mʷ mʲj', 'n': 'n n̪ nː nʲ n̺ ɳ nj', 'y': 'j ʝ i̯', 'w': 'w ɰ u͡w ʋ',
}
classes = {k: [numero[x] for x in v.split() if x in numero] for k, v in SONS.items()}
ordre = list(classes)


def ecouter(audio, frequence, marge=2400):
    a = resample_poly(audio, 160, round(frequence / 100))
    a = np.concatenate([np.zeros(marge), a / max(1e-6, np.abs(a).max()) * .6, np.zeros(marge)])
    traits = oreille.pm.compute(Audio((a * 32767).astype(np.int16), 16000))
    x, n = move_to_tensor([traits[None], np.array([traits.shape[0]], np.int32)], -1)
    with torch.no_grad():
        return torch.log_softmax(torch.as_tensor(oreille.am(x, n)[0]), -1)


def reduire(ecoute):
    """Probabilités du silence puis de chaque son de l'application."""
    return torch.stack([ecoute[:, 0]] + [torch.logsumexp(ecoute[:, classes[k]], 1) for k in ordre], 1)


def noter(ecoute, suites):
    """Vraisemblance de plusieurs suites de sons, rapportée à la meilleure interprétation."""
    e, longueurs = reduire(ecoute), torch.tensor([len(s) for s in suites])
    if len(e) < 2 * longueurs.max() + 1:
        return np.full(len(suites), -99.)
    cibles = torch.zeros(len(suites), int(longueurs.max()), dtype=torch.long)
    for k, suite in enumerate(suites):
        cibles[k, :len(suite)] = torch.tensor([ordre.index(s) + 1 for s in suite])
    vraisemblances = -torch.nn.functional.ctc_loss(
        e[:, None].expand(-1, len(suites), -1), cibles, torch.full((len(suites),), len(e)), longueurs, reduction='none')
    return (vraisemblances - torch.max(e.max(1).values, ecoute.max(1).values).sum()).numpy()


def situer(ecoute, son):
    """Instant de chaque son, entre 0 et 1, par alignement forcé (Viterbi)."""
    e = reduire(ecoute).numpy()
    suite = [0]
    for s in son:
        suite += [ordre.index(s) + 1, 0]
    c = np.array(suite)
    # On reste sur place, on avance d'un cran, ou l'on saute le silence entre deux sons différents.
    saut = np.array([k > 1 and c[k] > 0 and c[k] != c[k - 2] for k in range(len(c))])
    v = np.where(np.arange(len(c)) < 2, e[0, c], -np.inf)
    d = np.zeros((len(e), len(c)), int)
    for t in range(1, len(e)):
        choix = np.stack([v, np.r_[-np.inf, v[:-1]], np.where(saut, np.r_[-np.inf, -np.inf, v[:-2]], -np.inf)])
        recul = choix.argmax(0)
        d[t] = np.arange(len(c)) - recul
        v = choix.max(0) + e[t, c]
    k, passages = len(suite) - 1, {}
    if v[k - 1] > v[k]:
        k -= 1
    for t in range(len(e) - 1, -1, -1):
        passages.setdefault(k, []).append(t)
        k = d[t, k]
    return [(np.mean(passages.get(2 * n + 1, [0])) + .5) / len(e) for n in range(len(son))]


# Sons qu'on pourrait entendre à la place d'un autre.
VOISINS = {'š': 'sz', 's': 'šz', 'ĝ': 'nmg', 'ḫ': 'gkš', 'p': 'bt', 'b': 'pd', 't': 'dp', 'd': 'tb', 'k': 'gt',
           'g': 'kd', 'r': 'ln', 'l': 'rn', 'm': 'nb', 'n': 'ml', 'z': 'sd', 'a': 'eu', 'e': 'ia', 'i': 'eu', 'u': 'ia'}


def amputes(son):
    """Le même son privé d'une lettre ou de deux : une syllabe a pu être avalée."""
    return sorted({son[:i] + son[i + n:] for n in (1, 2) for i in range(len(son) - n + 1)} - {''})


def niveaux(audio, frequence, son, ecoute, marge):
    """Niveau de chaque voyelle, rapporté à la plus forte."""
    duree = len(audio) / frequence + 2 * marge / 16000
    pas = int(frequence * .01)
    energie = np.array([np.sqrt(np.mean(audio[i:i + 2 * pas] ** 2)) for i in range(0, len(audio) - 2 * pas, pas)])
    out = []
    for c, x in zip(son, situer(ecoute, son)):
        if c in 'aeiu':
            t = int((x * duree - marge / 16000) * 100)
            out.append(float(energie[max(0, t - 4):max(1, t + 5)].max(initial=0) / energie.max()))
    return out


def formants(audio, frequence):
    """Deux premiers formants, par prédiction linéaire : le timbre d'une voyelle tenue."""
    a, n, out = resample_poly(audio, 10000, frequence), 300, []
    a = np.append(a[0], a[1:] - .97 * a[:-1])
    trames = [a[i:i + n] for i in range(0, len(a) - n, 100)]
    fort = max(np.sum(x ** 2) for x in trames)
    for x in trames:
        if np.sum(x ** 2) < .2 * fort:
            continue
        x = x * np.hamming(n)
        r = np.correlate(x, x, 'full')[n - 1:n + 12]
        r[0] *= 1.0001
        racines = np.roots(np.r_[1, -solve_toeplitz(r[:12], r[1:13])])
        f = sorted(np.angle(z) * 5000 / np.pi for z in racines if z.imag > 0 and -np.log(abs(z)) * 10000 / np.pi < 450)
        f = [v for v in f if v > 180]
        if len(f) > 1:
            out.append(f[:2])
    return np.median(out, 0) if out else np.zeros(2)


# Domaine attendu (F1, F2, en hertz) de chaque voyelle isolée, pour cette voix d'homme.
TIMBRES = {'a': (640, 780, 1080, 1350), 'e': (440, 620, 1850, 2150), 'i': (250, 385, 2080, 2500), 'u': (250, 400, 600, 930)}


def juger(audio, frequence, son):
    """Note par son ; avance sur le voisin le plus proche ; avance sur les formes amputées ; niveau de la voyelle la plus faible."""
    rivaux = [son[:i] + v + son[i + 1:] for i, c in enumerate(son) for v in VOISINS.get(c, '')]
    courts = amputes(son)
    notes, voisins, manques, niveau = [], [], [], []
    for marge in (2400, 3170):   # deux cadrages, pour lisser le hasard du découpage
        e = ecouter(audio, frequence, marge)
        n = noter(e, [son] + rivaux + courts)
        ecarts, r = n[0] - n[1:], len(rivaux)
        notes.append(n[0] / len(son))
        voisins.append((float(ecarts[:r].min()), rivaux[int(ecarts[:r].argmin())]))
        manques.append((float(ecarts[r:].min()), courts[int(ecarts[r:].argmin())]) if courts else (9., ''))
        niveau.append(min(niveaux(audio, frequence, son, e, marge), default=0.))
    return float(np.mean(notes)), min(voisins), min(manques), min(niveau)
