"""Note une prise avec le reconnaisseur de phonèmes Allosaurus.

La note est la vraisemblance (CTC) de la suite de sons voulue, rapportée à la meilleure
interprétation possible, par son. 0 : c'est ce que l'on entend le mieux ; au-dessous
de -2 environ, au moins un son est douteux.
"""
import pickle, types, warnings
import numpy as np, torch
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


def noter(ecoute, suites):
    """Note plusieurs suites de sons de même longueur sur une même écoute."""
    e = torch.stack([ecoute[:, 0]] + [torch.logsumexp(ecoute[:, classes[k]], 1) for k in ordre], 1)
    n = len(suites[0])
    if len(e) < 2 * n + 1:
        return np.full(len(suites), -99.)
    cibles = torch.tensor([[ordre.index(s) + 1 for s in suite] for suite in suites])
    vraisemblances = -torch.nn.functional.ctc_loss(
        e[:, None].expand(-1, len(suites), -1), cibles, torch.full((len(suites),), len(e)),
        torch.full((len(suites),), n), reduction='none')
    mieux = torch.max(e.max(1).values, ecoute.max(1).values).sum()
    return ((vraisemblances - mieux) / n).numpy()


# Sons qu'on pourrait entendre à la place d'un autre.
VOISINS = {'š': 'sz', 's': 'šz', 'ĝ': 'nmg', 'ḫ': 'gkš', 'p': 'bt', 'b': 'pd', 't': 'dp', 'd': 'tb', 'k': 'gt',
           'g': 'kd', 'r': 'ln', 'l': 'rn', 'm': 'nb', 'n': 'ml', 'z': 'sd', 'a': 'eu', 'e': 'ia', 'i': 'eu', 'u': 'ia'}


def juger(audio, frequence, son):
    """Note, puis avance sur le voisin le plus proche (négative : on entendrait plutôt lui)."""
    rivaux = [son[:i] + v + son[i + 1:] for i, c in enumerate(son) for v in VOISINS.get(c, '')]
    notes, pires = [], []
    for marge in (2400, 3170):   # deux cadrages, pour lisser le hasard du découpage
        n = noter(ecouter(audio, frequence, marge), [son] + rivaux)
        avances = (n[0] - n[1:]) * len(son)
        k = int(np.argmin(avances))
        notes.append(n[0])
        pires.append((float(avances[k]), rivaux[k]))
    return float(np.mean(notes)), *min(pires)
