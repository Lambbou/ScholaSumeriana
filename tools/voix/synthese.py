"""Voix Piper (VITS) pilotée directement par phonèmes, sans passer par une langue."""
import glob, json
import numpy as np, onnxruntime as ort


class Voix:
    def __init__(self, dossier, locuteur=None):
        fichier = glob.glob(dossier + '/*.onnx')[0]
        self.config = json.load(open(fichier + '.json'))
        self.symboles = self.config['phoneme_id_map']
        self.locuteur = locuteur
        self.frequence = self.config['audio']['sample_rate']
        options = ort.SessionOptions()
        options.intra_op_num_threads = 1
        self.modele = ort.InferenceSession(fichier, options, providers=['CPUExecutionProvider'])

    def dire(self, api, lenteur=1.2, bruit=.5, bruit_duree=.5):
        ids = self.symboles['^'] + self.symboles['_']
        for p in api:
            ids = ids + self.symboles[p] + self.symboles['_']
        ids = ids + self.symboles['$']
        entree = {'input': np.array([ids], np.int64), 'input_lengths': np.array([len(ids)], np.int64),
                  'scales': np.array([bruit, lenteur, bruit_duree], np.float32)}
        if self.locuteur is not None:
            entree['sid'] = np.array([self.locuteur], np.int64)
        return self.modele.run(None, entree)[0].squeeze()
