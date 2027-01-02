//! Lecture à voix haute : joue les sons embarqués et dit où l'on en est.
//!
//! Chaque son est un petit fichier de `assets/voix`, nommé d'après ce qu'on entend.
//! Un fichier du même nom placé dans le dossier `voix` de l'utilisateur le remplace :
//! c'est ainsi qu'on peut substituer une voix humaine à la voix de synthèse.

use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use rodio::buffer::SamplesBuffer;
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Source};

use crate::data::Phrase;
use crate::phonetics;

include!(concat!(env!("OUT_DIR"), "/voix.rs"));

/// Fréquence des sons embarqués ; les autres y sont ramenés.
const RATE: u32 = 22_050;
/// Silences, en secondes.
const BETWEEN_WORDS: f32 = 0.10;
const BETWEEN_SIGNS: f32 = 0.22;
const BETWEEN_LINES: f32 = 0.45;
const REPEAT: f32 = 0.6;

/// Un son à jouer et le repère rendu pendant qu'on l'entend.
#[derive(Clone, Debug)]
pub struct Cue {
    pub sound: String,
    pub mark: usize,
    /// Silence qui suit, en secondes.
    pub rest: f32,
}

/// Ce que l'on fait entendre à l'issue d'une question.
#[derive(Clone, Debug)]
pub enum Say {
    Sound(String),
    /// Plusieurs lectures, l'une après l'autre.
    List(Vec<String>),
    Phrase(Phrase),
}

struct Output {
    /// Gardé en vie : le lâcher coupe le son.
    _sink: MixerDeviceSink,
    player: Player,
}

struct Track {
    owner: u64,
    started: Instant,
    /// Début, fin et repère de chaque son.
    spans: Vec<(f32, f32, usize)>,
}

#[derive(Default)]
pub struct Voice {
    output: Option<Output>,
    /// La sortie audio n'a pas pu s'ouvrir : on n'insiste pas.
    failed: bool,
    problem: Option<String>,
    volume: f32,
    track: Option<Track>,
    cache: HashMap<String, Option<Arc<[f32]>>>,
    /// Dossier de sons personnels.
    own: Option<PathBuf>,
}

/// Nom de fichier d'un son, sans caractère spécial.
pub fn file_name(sound: &str) -> String {
    sound.replace('š', "sz").replace('ĝ', "j").replace('ḫ', "x")
}

fn decode(bytes: Vec<u8>) -> Option<Vec<f32>> {
    let source = Decoder::new(Cursor::new(bytes)).ok()?;
    let channels = usize::from(source.channels().get());
    let rate = source.sample_rate().get();
    let all: Vec<f32> = source.collect();
    let mono: Vec<f32> = all
        .chunks(channels)
        .map(|c| c.iter().sum::<f32>() / c.len() as f32)
        .collect();
    if rate == RATE || mono.is_empty() {
        return Some(mono);
    }
    // Rééchantillonnage linéaire, suffisant pour la parole.
    let ratio = rate as f32 / RATE as f32;
    let len = (mono.len() as f32 / ratio) as usize;
    Some(
        (0..len)
            .map(|i| {
                let x = i as f32 * ratio;
                let k = x as usize;
                let next = mono[(k + 1).min(mono.len() - 1)];
                mono[k] + (next - mono[k]) * x.fract()
            })
            .collect(),
    )
}

/// Son embarqué.
fn built_in(sound: &str) -> Option<&'static [u8]> {
    CLIPS
        .binary_search_by(|c| c.0.cmp(&file_name(sound)))
        .ok()
        .map(|i| CLIPS[i].1)
}

impl Voice {
    pub fn new(data_dir: Option<&Path>) -> Voice {
        Voice {
            volume: 1.0,
            own: data_dir.map(|d| d.join("voix")),
            ..Voice::default()
        }
    }

    /// Message à montrer une fois si le son ne marche pas.
    pub fn take_problem(&mut self) -> Option<String> {
        self.problem.take()
    }

    /// Ouvre la sortie audio ; faux si la machine n'en a pas.
    pub fn ready(&mut self) -> bool {
        self.open()
    }

    /// Voix sans sortie audio, pour les tests.
    #[cfg(test)]
    pub fn silent() -> Voice {
        Voice {
            failed: true,
            ..Voice::default()
        }
    }

    pub fn set_volume(&mut self, volume: f32) {
        if self.volume == volume {
            return;
        }
        self.volume = volume;
        if let Some(o) = &self.output {
            o.player.set_volume(volume);
        }
    }

    fn samples(&mut self, sound: &str) -> Option<Arc<[f32]>> {
        if let Some(known) = self.cache.get(sound) {
            return known.clone();
        }
        let name = file_name(sound);
        let own = self.own.as_ref().and_then(|dir| {
            ["ogg", "wav"]
                .iter()
                .find_map(|ext| std::fs::read(dir.join(format!("{name}.{ext}"))).ok())
        });
        let clip = own
            .and_then(decode)
            .or_else(|| decode(built_in(sound)?.to_vec()))
            .map(Arc::from);
        self.cache.insert(sound.to_owned(), clip.clone());
        clip
    }

    fn open(&mut self) -> bool {
        if self.output.is_some() {
            return true;
        }
        if self.failed {
            return false;
        }
        match DeviceSinkBuilder::open_default_sink() {
            Ok(mut sink) => {
                sink.log_on_drop(false);
                let player = Player::connect_new(sink.mixer());
                player.set_volume(self.volume);
                self.output = Some(Output {
                    _sink: sink,
                    player,
                });
                true
            }
            Err(e) => {
                self.failed = true;
                self.problem = Some(format!(
                    "Aucune sortie audio n'a pu être ouverte ({e}). La lecture à voix haute est muette."
                ));
                false
            }
        }
    }

    /// Joue une suite de sons ; elle remplace ce qui était en cours.
    pub fn play(&mut self, owner: u64, cues: &[Cue]) {
        self.stop();
        let mut mix: Vec<f32> = Vec::new();
        let mut spans = Vec::new();
        let seconds = |n: usize| n as f32 / RATE as f32;
        for c in cues {
            let Some(clip) = self.samples(&c.sound) else {
                continue;
            };
            let start = seconds(mix.len());
            mix.extend_from_slice(&clip);
            spans.push((start, seconds(mix.len()), c.mark));
            mix.resize(mix.len() + (c.rest * RATE as f32) as usize, 0.0);
        }
        if spans.is_empty() || !self.open() {
            return;
        }
        if let (Some(o), Some(rate), Some(one)) = (
            &self.output,
            std::num::NonZero::new(RATE),
            std::num::NonZero::new(1),
        ) {
            o.player.append(SamplesBuffer::new(one, rate, mix));
            o.player.play();
        }
        self.track = Some(Track {
            owner,
            started: Instant::now(),
            spans,
        });
    }

    pub fn stop(&mut self) {
        self.track = None;
        if let Some(o) = &self.output {
            o.player.clear();
        }
    }

    pub fn sound(&mut self, owner: u64, sound: &str) {
        let cue = Cue {
            sound: sound.to_owned(),
            mark: 0,
            rest: 0.0,
        };
        self.play(owner, &[cue]);
    }

    /// Dit une phrase, mot après mot. Les repères sont les rangs des mots.
    pub fn phrase(&mut self, owner: u64, phrase: &Phrase) {
        self.play(owner, &phrase_cues(phrase, 0));
    }

    pub fn say(&mut self, owner: u64, what: &Say) {
        match what {
            Say::Sound(s) => self.sound(owner, s),
            Say::List(all) => {
                let cues: Vec<Cue> = all
                    .iter()
                    .enumerate()
                    .map(|(mark, s)| Cue {
                        sound: s.clone(),
                        mark,
                        rest: BETWEEN_LINES,
                    })
                    .collect();
                self.play(owner, &cues);
            }
            Say::Phrase(p) => self.phrase(owner, p),
        }
    }

    /// Repère du son que l'on entend, si la lecture appartient à `owner`.
    pub fn now(&self, owner: u64) -> Option<usize> {
        let t = self.track.as_ref().filter(|t| t.owner == owner)?;
        let x = t.started.elapsed().as_secs_f32();
        let end = t.spans.last()?.1;
        if x > end {
            return None;
        }
        // Pendant un silence, on reste sur le son précédent.
        t.spans.iter().rev().find(|s| s.0 <= x).map(|s| s.2)
    }

    pub fn busy(&self) -> bool {
        self.track
            .as_ref()
            .is_some_and(|t| self.now(t.owner).is_some())
    }
}

/// Écart entre les repères de deux lignes d'un même texte.
pub const LINE_STEP: usize = 1000;

/// Les mots d'une phrase, repérés à partir de `base`.
pub fn phrase_cues(phrase: &Phrase, base: usize) -> Vec<Cue> {
    let spelling = phonetics::spelling(phrase);
    let mut all = Vec::new();
    for (i, w) in phonetics::words(phrase).iter().enumerate() {
        let parts: Vec<&str> = if built_in(&w.sound).is_some() {
            vec![&w.sound]
        } else {
            // Mot composé par l'élève, sans enregistrement : on le dit signe à signe.
            spelling
                .iter()
                .filter(|s| w.pieces.contains(&s.pieces[0]))
                .map(|s| s.sound.as_str())
                .collect()
        };
        all.extend(parts.into_iter().map(|s| Cue {
            sound: s.to_owned(),
            mark: base + i,
            rest: BETWEEN_WORDS,
        }));
    }
    all
}

/// Un texte entier ; la ligne `l`, mot `m`, a pour repère `l * LINE_STEP + m`.
pub fn text_cues<'a>(lines: impl Iterator<Item = &'a Phrase>) -> Vec<Cue> {
    let mut all = Vec::new();
    for (l, p) in lines.enumerate() {
        let mut line = phrase_cues(p, l * LINE_STEP);
        if let Some(last) = line.last_mut() {
            last.rest = BETWEEN_LINES;
        }
        all.extend(line);
    }
    all
}

/// Repère du mot entier, à la fin d'un mot épelé.
pub const WHOLE: usize = usize::MAX;

/// Épelle signe après signe, puis dit le tout. Les repères sont les rangs des lectures.
pub fn spelled_cues(phrase: &Phrase) -> Vec<Cue> {
    let spelling = phonetics::spelling(phrase);
    let mut all: Vec<Cue> = Vec::new();
    if spelling.len() > 1 {
        for s in &spelling {
            all.push(Cue {
                sound: s.sound.clone(),
                mark: s.pieces[0],
                rest: BETWEEN_SIGNS,
            });
        }
        if let Some(last) = all.last_mut() {
            last.rest = BETWEEN_LINES;
        }
    }
    all.extend(
        phrase_cues(phrase, 0)
            .into_iter()
            .map(|c| Cue { mark: WHOLE, ..c }),
    );
    all
}

/// Aide à l'écoute : le son est répété posément ; un mot de plusieurs signes est
/// d'abord épelé.
pub fn help_cues(what: &Say) -> Vec<Cue> {
    let once = match what {
        Say::Sound(s) => vec![s.clone()],
        Say::List(all) => all.clone(),
        Say::Phrase(p) => {
            let mut all = spelled_cues(p);
            if all.len() > 1 {
                if let Some(last) = all.last_mut() {
                    last.rest = REPEAT;
                }
                all.extend(phrase_cues(p, 0));
                return all;
            }
            all.into_iter().map(|c| c.sound).collect()
        }
    };
    (0..3)
        .flat_map(|_| &once)
        .map(|s| Cue {
            sound: s.clone(),
            mark: 0,
            rest: REPEAT,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{data, parse};

    #[test]
    fn every_sound_is_recorded_and_audible() {
        for s in phonetics::inventory(data()) {
            let clip = built_in(&s).unwrap_or_else(|| panic!("son manquant : {s}"));
            let samples = decode(clip.to_vec()).unwrap_or_else(|| panic!("illisible : {s}"));
            let length = samples.len() as f32 / RATE as f32;
            assert!((0.15..=2.0).contains(&length), "{s} dure {length} s");
            let peak = samples.iter().fold(0.0_f32, |m, x| m.max(x.abs()));
            assert!((0.1..=1.05).contains(&peak), "{s} : crête {peak}");
        }
    }

    #[test]
    fn no_recording_is_orphaned() {
        let wanted: Vec<String> = phonetics::inventory(data())
            .iter()
            .map(|s| file_name(s))
            .collect();
        for (name, _) in CLIPS {
            assert!(wanted.iter().any(|w| w == name), "son inutile : {name}");
        }
    }

    #[test]
    fn a_word_is_spelled_then_said() {
        let c = spelled_cues(&parse("lugal-a-ni"));
        let sounds: Vec<&str> = c.iter().map(|c| c.sound.as_str()).collect();
        assert_eq!(sounds, ["lugal", "a", "ni", "lugalani"]);
        assert_eq!(c[2].mark, 2);
        assert_eq!(c[3].mark, WHOLE);
        // Un mot d'un seul signe n'est pas dit deux fois.
        assert_eq!(spelled_cues(&parse("e₂")).len(), 1);
    }

    #[test]
    fn help_repeats_what_is_short() {
        let said = |w: &Say| -> Vec<String> { help_cues(w).into_iter().map(|c| c.sound).collect() };
        assert_eq!(said(&Say::Sound("u".into())), ["u", "u", "u"]);
        assert_eq!(said(&Say::Phrase(parse("e₂"))), ["e", "e", "e"]);
        assert_eq!(
            said(&Say::Phrase(parse("lugal-a-ni"))),
            ["lugal", "a", "ni", "lugalani", "lugalani"]
        );
    }

    #[test]
    fn an_unrecorded_word_is_said_sign_by_sign() {
        let c = phrase_cues(&parse("lugal-ki an"), 0);
        let sounds: Vec<(&str, usize)> = c.iter().map(|c| (c.sound.as_str(), c.mark)).collect();
        assert_eq!(sounds, [("lugal", 0), ("ki", 0), ("an", 1)]);
    }

    #[test]
    fn a_personal_recording_takes_over() {
        let dir = std::env::temp_dir().join(format!("schola-voix-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("voix")).unwrap();
        // WAV PCM 16 bits, mono, 1000 échantillons à 44,1 kHz.
        let data: Vec<u8> = (0..1000_i16).flat_map(|i| (i * 20).to_le_bytes()).collect();
        let mut wav = b"RIFF".to_vec();
        wav.extend((36 + data.len() as u32).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16_u32.to_le_bytes());
        wav.extend([1, 0, 1, 0]);
        wav.extend(44_100_u32.to_le_bytes());
        wav.extend(88_200_u32.to_le_bytes());
        wav.extend([2, 0, 16, 0]);
        wav.extend(b"data");
        wav.extend((data.len() as u32).to_le_bytes());
        wav.extend(data);
        std::fs::write(dir.join("voix/szesz.wav"), wav).unwrap();
        let mut v = Voice::new(Some(&dir));
        let own = v.samples("šeš").unwrap();
        assert!((495..=505).contains(&own.len()), "{}", own.len());
        assert!(v.samples("lugal").unwrap().len() > 3000);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
