//! Composition des leçons, des révisions et des lectures.

use std::collections::HashSet;

use crate::data::{Mark, Phrase, Role, data};
use crate::phonetics;
use crate::progress::Save;
use crate::trace::Level;
use crate::voice::Say;

/// Petit générateur pseudo-aléatoire (xorshift64*), suffisant pour mélanger.
#[derive(Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub fn from_clock() -> Rng {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64);
        Rng::new(t)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Entier uniforme dans `0..n` (`n` non nul).
    pub fn below(&mut self, n: usize) -> usize {
        ((self.next() >> 33) as usize) % n
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }

    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            items.swap(i, self.below(i + 1));
        }
    }
}

#[derive(Clone, Debug)]
pub enum Prompt {
    Sign(usize),
    /// Mot ou ligne ; `focus` met un signe en valeur.
    Phrase {
        phrase: Phrase,
        focus: Option<usize>,
    },
    /// Lecture écrite en translittération, avec son sens éventuel.
    Reading {
        text: String,
        sense: Option<String>,
    },
    /// Sens en français.
    Sense(String),
    Number(u32),
    /// Son à reconnaître.
    Sound(Say),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Opt {
    Sign(usize),
    /// Mot écrit en cunéiforme.
    Word(usize),
    Translit(String),
    Text(String),
}

/// Question à choix.
#[derive(Clone, Debug)]
pub struct Choice {
    pub ask: &'static str,
    pub prompt: Prompt,
    pub options: Vec<Opt>,
    pub answer: usize,
    /// Signes dont la question teste la connaissance.
    pub about: Vec<usize>,
    /// Phrase affichée après la réponse.
    pub explain: String,
    /// Ce que l'on fait entendre après la réponse.
    pub say: Option<Say>,
}

#[derive(Clone, Debug)]
pub enum Step {
    /// Présentation d'une leçon.
    Opening(usize),
    /// Reprise d'une leçon déjà vue ; `session` est le rang de la séance.
    Return {
        lesson: usize,
        session: usize,
    },
    /// Point de lecture d'un chapitre.
    Note(usize),
    /// Présentation d'un signe nouveau.
    Intro(usize),
    Trace {
        sign: usize,
        level: Level,
    },
    Choice(Choice),
    /// Associer chaque signe à sa lecture.
    Match(Vec<(usize, String)>),
    /// Recomposer un mot, signe après signe.
    Build {
        word: usize,
        tiles: Vec<usize>,
    },
    /// Taper la lecture d'un signe au clavier.
    Type(usize),
    /// Guide de prononciation.
    Sounds,
    /// Lire un mot à voix haute, puis se comparer au modèle.
    Aloud(usize),
}

impl Step {
    /// Une étape notée peut être réussie ou ratée.
    pub fn graded(&self) -> bool {
        !matches!(
            self,
            Step::Opening(_)
                | Step::Return { .. }
                | Step::Note(_)
                | Step::Intro(_)
                | Step::Sounds
                | Step::Aloud(_)
        )
    }

    /// L'étape n'a de sens que si l'on entend la voix.
    pub fn needs_voice(&self) -> bool {
        match self {
            Step::Aloud(_) => true,
            Step::Choice(c) => matches!(c.prompt, Prompt::Sound(_)),
            _ => false,
        }
    }
}

// ───────────────────────── Distracteurs ─────────────────────────

/// Signes proposés comme mauvaises réponses : d'abord ceux qui se ressemblent,
/// puis d'autres signes déjà vus, puis n'importe lesquels.
fn rivals(rng: &mut Rng, sign: usize, known: &[usize]) -> Vec<usize> {
    let mut alike = data().signs[sign].similar.clone();
    rng.shuffle(&mut alike);
    alike.truncate(2);
    let mut seen = known.to_vec();
    rng.shuffle(&mut seen);
    // Au tout début, on puise parmi les signes des leçons suivantes.
    let mut others: Vec<usize> = (0..data().signs.len()).collect();
    others.sort_by_key(|&o| o.abs_diff(sign));
    let near = others.len().min(14);
    rng.shuffle(&mut others[..near]);
    let mut out = Vec::new();
    for s in alike.into_iter().chain(seen).chain(others) {
        if s != sign && !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

/// Mots porteurs de sens d'une glose, pour écarter les distracteurs ambigus.
fn keywords(s: &str) -> HashSet<String> {
    s.split(|c: char| !c.is_alphabetic())
        .filter(|w| w.chars().count() > 3)
        .map(str::to_lowercase)
        .collect()
}

fn ambiguous(a: &str, b: &str) -> bool {
    // « un, 1 » et « un, 1 (mesures de grain) » disent la même chose.
    let core = |s: &str| {
        s.split(['(', ';'])
            .next()
            .unwrap_or(s)
            .trim()
            .to_lowercase()
    };
    core(a) == core(b) || !keywords(a).is_disjoint(&keywords(b))
}

/// Mélange la bonne réponse avec les distracteurs et repère sa place.
fn mix(rng: &mut Rng, right: Opt, wrong: Vec<Opt>) -> (Vec<Opt>, usize) {
    let mut options = vec![right.clone()];
    for w in wrong {
        if !options.contains(&w) && options.len() < 4 {
            options.push(w);
        }
    }
    rng.shuffle(&mut options);
    let answer = options.iter().position(|o| *o == right).unwrap_or(0);
    (options, answer)
}

/// « AN : an, “ciel ; le dieu An” ».
fn describe(sign: usize) -> String {
    let s = &data().signs[sign];
    match s.main_sense() {
        Some(sense) => format!("{} se lit {}, « {sense} ».", s.name, s.main_reading()),
        None => match s.logs.first() {
            Some((r, sense)) => format!(
                "{} note la syllabe « {} ». On le lit aussi {r}, « {sense} ».",
                s.name,
                s.main_reading()
            ),
            None => format!("{} note la syllabe « {} ».", s.name, s.main_reading()),
        },
    }
}

// ───────────────────────── Questions ─────────────────────────

pub fn sign_to_reading(rng: &mut Rng, sign: usize, known: &[usize]) -> Choice {
    let s = &data().signs[sign];
    let right = s.main_reading().to_owned();
    let wrong = rivals(rng, sign, known)
        .into_iter()
        .map(|r| data().signs[r].main_reading())
        .filter(|r| !s.can_read(r) && !sounds_like(sign, &phonetics::reading(r)))
        .map(|r| Opt::Translit(r.to_owned()))
        .collect();
    let (options, answer) = mix(rng, Opt::Translit(right), wrong);
    Choice {
        ask: "Comment se lit ce signe ?",
        prompt: Prompt::Sign(sign),
        options,
        answer,
        about: vec![sign],
        explain: describe(sign),
        say: Some(sign_sound(sign)),
    }
}

/// `None` si la lecture de référence du signe ne note qu'un son.
pub fn sign_to_sense(rng: &mut Rng, sign: usize, known: &[usize]) -> Option<Choice> {
    let s = &data().signs[sign];
    let right = s.main_sense()?.to_owned();
    let wrong = rivals(rng, sign, known)
        .into_iter()
        .filter_map(|r| data().signs[r].main_sense())
        .filter(|x| s.logs.iter().all(|l| !ambiguous(&l.1, x)))
        .map(|x| Opt::Text(x.to_owned()))
        .collect();
    let (options, answer) = mix(rng, Opt::Text(right), wrong);
    Some(Choice {
        ask: "Que signifie ce signe ?",
        prompt: Prompt::Sign(sign),
        options,
        answer,
        about: vec![sign],
        explain: describe(sign),
        say: Some(sign_sound(sign)),
    })
}

pub fn reading_to_sign(rng: &mut Rng, sign: usize, known: &[usize]) -> Choice {
    let s = &data().signs[sign];
    let readings = s.readings();
    let reading = (*rng.pick(&readings)).to_owned();
    let sound = phonetics::reading(&reading);
    let sense = s.logs.iter().find(|l| l.0 == reading).map(|l| l.1.clone());
    let wrong = rivals(rng, sign, known)
        .into_iter()
        .filter(|&r| !data().signs[r].can_read(&reading) && !sounds_like(r, &sound))
        .map(Opt::Sign)
        .collect();
    let (options, answer) = mix(rng, Opt::Sign(sign), wrong);
    Choice {
        ask: "Quel signe se lit ainsi ?",
        explain: match &sense {
            Some(x) => format!("{reading} « {x} » s'écrit avec le signe {}.", s.name),
            None => format!("La syllabe « {reading} » s'écrit avec le signe {}.", s.name),
        },
        prompt: Prompt::Reading {
            text: reading,
            sense,
        },
        options,
        answer,
        about: vec![sign],
        say: Some(Say::Sound(sound)),
    }
}

pub fn sense_to_sign(rng: &mut Rng, sign: usize, known: &[usize]) -> Option<Choice> {
    let s = &data().signs[sign];
    let sense = s.main_sense()?.to_owned();
    let wrong = rivals(rng, sign, known)
        .into_iter()
        .filter(|&r| {
            data().signs[r]
                .logs
                .iter()
                .all(|l| !ambiguous(&l.1, &sense))
        })
        .map(Opt::Sign)
        .collect();
    let (options, answer) = mix(rng, Opt::Sign(sign), wrong);
    Some(Choice {
        ask: "Quel signe écrit ce mot ?",
        prompt: Prompt::Sense(sense),
        options,
        answer,
        about: vec![sign],
        explain: describe(sign),
        say: Some(sign_sound(sign)),
    })
}

/// Quel rôle joue tel signe dans tel mot ?
pub fn role_question(rng: &mut Rng, word: usize) -> Option<Choice> {
    let w = &data().words[word];
    // Une lecture écrite d'un seul signe, de préférence autre que logographique.
    let mut candidates: Vec<usize> = (0..w.phrase.pieces.len())
        .filter(|&i| w.phrase.pieces[i].marks.len() == 1)
        .collect();
    if candidates.len() < 2 && w.phrase.pieces.len() < 2 {
        return None;
    }
    let telling: Vec<usize> = candidates
        .iter()
        .copied()
        .filter(|&i| w.phrase.pieces[i].role != Role::Logogram)
        .collect();
    if !telling.is_empty() && rng.below(4) != 0 {
        candidates = telling;
    }
    if candidates.is_empty() {
        return None;
    }
    let i = *rng.pick(&candidates);
    let piece = &w.phrase.pieces[i];
    let Mark::Sign(sign) = piece.marks[0] else {
        return None;
    };
    let roles = [Role::Logogram, Role::Phonogram, Role::Determinative];
    let explain = match piece.role {
        Role::Determinative => format!(
            "Déterminatif : {} n'est pas prononcé, il {}.",
            data().signs[sign].name,
            data().gloss(piece)
        ),
        Role::Phonogram => format!(
            "Phonogramme : il note le son « {} ». {} : {}.",
            piece.reading, w.phrase.text, w.fr
        ),
        _ => format!(
            "Logogramme : il écrit le mot {} « {} ».",
            piece.reading,
            data().gloss(piece)
        ),
    };
    Some(Choice {
        ask: "Quel rôle joue le signe en couleur ?",
        prompt: Prompt::Phrase {
            phrase: w.phrase.clone(),
            focus: Some(i),
        },
        options: roles
            .iter()
            .map(|r| Opt::Text(capitalize(r.label())))
            .collect(),
        answer: roles.iter().position(|r| *r == piece.role)?,
        about: vec![sign],
        explain,
        say: Some(Say::Phrase(w.phrase.clone())),
    })
}

pub fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// Mots dont tous les signes sont connus à la fin de la leçon `lesson`.
fn words_until(lesson: usize) -> Vec<usize> {
    (0..data().words.len())
        .filter(|&w| data().words[w].lesson <= lesson)
        .collect()
}

fn word_explain(word: usize) -> String {
    let w = &data().words[word];
    match &w.note {
        Some(n) => format!("{} : {}. {n}", w.phrase.text, w.fr),
        None => format!("{} : {}.", w.phrase.text, w.fr),
    }
}

pub fn word_to_sense(rng: &mut Rng, word: usize) -> Choice {
    let w = &data().words[word];
    let mut pool: Vec<usize> = words_until(w.lesson + 4);
    rng.shuffle(&mut pool);
    let wrong = pool
        .into_iter()
        .filter(|&o| !ambiguous(&data().words[o].fr, &w.fr))
        .map(|o| Opt::Text(data().words[o].fr.clone()))
        .collect();
    let (options, answer) = mix(rng, Opt::Text(w.fr.clone()), wrong);
    Choice {
        ask: "Que veut dire ce mot ?",
        prompt: Prompt::Phrase {
            phrase: w.phrase.clone(),
            focus: None,
        },
        options,
        answer,
        about: w.phrase.signs(),
        explain: word_explain(word),
        say: Some(Say::Phrase(w.phrase.clone())),
    }
}

pub fn word_to_translit(rng: &mut Rng, word: usize) -> Choice {
    let w = &data().words[word];
    let mut pool: Vec<usize> = words_until(w.lesson + 4);
    rng.shuffle(&mut pool);
    // Les mots qui partagent des signes font les meilleurs pièges.
    let own = w.phrase.signs();
    pool.sort_by_key(|&o| {
        std::cmp::Reverse(
            data().words[o]
                .phrase
                .signs()
                .iter()
                .filter(|s| own.contains(s))
                .count(),
        )
    });
    let wrong = pool
        .into_iter()
        .filter(|&o| {
            let p = &data().words[o].phrase;
            p.signs() != own && phonetics::phrase(p) != phonetics::phrase(&w.phrase)
        })
        .map(|o| Opt::Translit(data().words[o].phrase.text.clone()))
        .collect();
    let (options, answer) = mix(rng, Opt::Translit(w.phrase.text.clone()), wrong);
    Choice {
        ask: "Comment se lit ce mot ?",
        prompt: Prompt::Phrase {
            phrase: w.phrase.clone(),
            focus: None,
        },
        options,
        answer,
        about: own,
        explain: word_explain(word),
        say: Some(Say::Phrase(w.phrase.clone())),
    }
}

/// `None` si le mot n'a qu'un signe.
pub fn build_word(rng: &mut Rng, word: usize, known: &[usize]) -> Option<Step> {
    let signs = data().words[word].phrase.signs();
    if signs.len() < 2 {
        return None;
    }
    let mut tiles = signs.clone();
    let extra = if signs.len() > 4 { 1 } else { 2 };
    let decoys: Vec<usize> = rivals(rng, *rng.clone().pick(&signs), known)
        .into_iter()
        .filter(|s| !signs.contains(s))
        .take(extra)
        .collect();
    tiles.extend(decoys);
    rng.shuffle(&mut tiles);
    Some(Step::Build { word, tiles })
}

/// Une lecture enseignée du signe se prononce-t-elle `sound` ? À l'oreille, `u` et
/// `u₄` ne font qu'un : on ne les oppose jamais.
fn sounds_like(sign: usize, sound: &str) -> bool {
    data().signs[sign]
        .readings()
        .into_iter()
        .any(|v| phonetics::reading(v) == sound)
}

/// Lecture de référence d'un signe, telle qu'on l'entend.
pub fn sign_sound(sign: usize) -> Say {
    Say::Sound(phonetics::reading(data().signs[sign].main_reading()))
}

/// Écouter une lecture, retrouver son signe.
pub fn sound_to_sign(rng: &mut Rng, sign: usize, known: &[usize]) -> Choice {
    let sound = phonetics::reading(data().signs[sign].main_reading());
    // On écarte tout homophone, même rare, et tout signe dont une lecture enseignée est
    // trop proche.
    let near = |r: usize| {
        let s = &data().signs[r];
        s.values.iter().any(|v| phonetics::reading(v) == sound)
            || s.readings()
                .iter()
                .any(|v| !phonetics::clearly_apart(&phonetics::reading(v), &sound))
    };
    let wrong = rivals(rng, sign, known)
        .into_iter()
        .filter(|&r| !near(r))
        .map(Opt::Sign)
        .collect();
    let (options, answer) = mix(rng, Opt::Sign(sign), wrong);
    Choice {
        ask: "Quel signe entendez-vous ?",
        prompt: Prompt::Sound(sign_sound(sign)),
        options,
        answer,
        about: vec![sign],
        explain: describe(sign),
        say: Some(sign_sound(sign)),
    }
}

/// Écouter un mot, retrouver son écriture.
pub fn sound_to_word(rng: &mut Rng, word: usize) -> Choice {
    let w = &data().words[word];
    let sound = phonetics::phrase(&w.phrase);
    let mut pool = words_until(w.lesson.max(5));
    rng.shuffle(&mut pool);
    // Des mots de longueur voisine, pour qu'il faille vraiment écouter.
    let length = w.phrase.signs().len();
    pool.sort_by_key(|&o| data().words[o].phrase.signs().len().abs_diff(length));
    let wrong = pool
        .into_iter()
        .filter(|&o| phonetics::clearly_apart(&phonetics::phrase(&data().words[o].phrase), &sound))
        .map(Opt::Word)
        .collect();
    let (options, answer) = mix(rng, Opt::Word(word), wrong);
    Choice {
        ask: "Quel mot entendez-vous ?",
        prompt: Prompt::Sound(Say::Phrase(w.phrase.clone())),
        options,
        answer,
        about: w.phrase.signs(),
        explain: word_explain(word),
        say: Some(Say::Phrase(w.phrase.clone())),
    }
}

pub fn number_question(rng: &mut Rng, max: u32) -> Choice {
    let value = 2 + rng.below(max as usize - 1) as u32;
    // Erreurs plausibles : dizaines et unités confondues, un clou de trop, base 100.
    let (t, u) = (value % 60 / 10, value % 10);
    let mut wrong: Vec<u32> = vec![
        u * 10 + t,
        value + 1,
        value + 10,
        value.saturating_sub(1),
        value.saturating_sub(10),
        value + 2,
    ];
    if value > 60 {
        wrong.insert(0, value / 60 * 100 + value % 60);
        wrong.insert(1, value / 60 * 10 + value % 60);
    }
    wrong.retain(|&w| w > 0 && w != value);
    let start = usize::from(value > 60) * 2;
    rng.shuffle(&mut wrong[start..]);
    let (options, answer) = mix(
        rng,
        Opt::Text(value.to_string()),
        wrong
            .into_iter()
            .map(|w| Opt::Text(w.to_string()))
            .collect(),
    );
    let mut parts = Vec::new();
    if value >= 60 {
        parts.push(format!("{} × 60", value / 60));
    }
    if t > 0 {
        parts.push(format!("{t} × 10"));
    }
    let explain_unit = value < 10;
    if u > 0 {
        parts.push(u.to_string());
    }
    Choice {
        ask: "Quel est ce nombre ?",
        prompt: Prompt::Number(value),
        options,
        answer,
        about: Vec::new(),
        explain: if explain_unit {
            format!("{value} clous verticaux, donc {value}.")
        } else {
            format!("{} = {value}.", parts.join(" + "))
        },
        say: None,
    }
}

// ───────────────────────── Réponses au clavier ─────────────────────────

/// Uniformise une lecture tapée : sz, sh → š ; g, j, ŋ → ĝ ; h → ḫ ; indices ignorés.
fn fold(s: &str) -> String {
    let s = s.trim().to_lowercase();
    let s = s.replace("sz", "š").replace("sh", "š");
    s.chars()
        .filter_map(|c| match c {
            'ĝ' | 'ŋ' | 'j' => Some('g'),
            'ḫ' => Some('h'),
            '₀'..='₉' | 'ₓ' | '0'..='9' => None,
            c if c.is_alphabetic() => Some(c),
            _ => None,
        })
        .collect()
}

pub fn typed_right(sign: usize, typed: &str) -> bool {
    let t = fold(typed);
    !t.is_empty() && data().signs[sign].readings().iter().any(|r| fold(r) == t)
}

// ───────────────────────── Séances ─────────────────────────

fn pairs(rng: &mut Rng, first: &[usize], known: &[usize], count: usize) -> Step {
    let mut pool = first.to_vec();
    let mut more: Vec<usize> = known
        .iter()
        .copied()
        .filter(|s| !first.contains(s))
        .collect();
    rng.shuffle(&mut more);
    pool.extend(more);
    let mut out: Vec<(usize, String)> = Vec::new();
    for s in pool {
        let r = data().signs[s].main_reading();
        // Chaque lecture ne doit convenir qu'à un seul des signes présents.
        let clash = out.iter().any(|(o, or)| {
            let fits = |sign: usize, reading: &str| {
                data().signs[sign].can_read(reading)
                    || sounds_like(sign, &phonetics::reading(reading))
            };
            fits(*o, r) || fits(s, or)
        });
        if !clash && out.len() < count {
            out.push((s, r.to_owned()));
        }
    }
    Step::Match(out)
}

/// `voice` : la voix est active, on peut poser des questions d'écoute.
pub fn lesson(rng: &mut Rng, lesson: usize, save: &Save, voice: bool) -> Vec<Step> {
    let l = &data().lessons[lesson];
    let unit = &data().units[l.unit];
    let mut known = save.known();
    let mut steps = vec![Step::Opening(lesson)];
    let note_at = if l.unit == 0 {
        1
    } else {
        unit.lessons.len() - 1
    };
    // Chaque signe est redemandé une fois le suivant présenté, et non aussitôt.
    let mut pending = None;
    for &s in &l.signs {
        steps.push(Step::Intro(s));
        steps.push(Step::Trace {
            sign: s,
            level: Level::Guided,
        });
        if let Some(before) = pending.replace(s) {
            steps.push(Step::Choice(sign_to_reading(rng, before, &known)));
        }
        if !known.contains(&s) {
            known.push(s);
        }
    }
    if let Some(last) = pending {
        steps.push(Step::Choice(sign_to_reading(rng, last, &known)));
    }
    // Le point de lecture arrive entre la découverte et les exercices. Le premier
    // présente les trois rôles d'un signe, dès que paraissent les déterminatifs ;
    // les autres accompagnent la dernière leçon de leur chapitre.
    if l.rank == note_at {
        steps.push(Step::Note(l.unit));
    }
    if lesson == 0 {
        steps.push(Step::Sounds);
    }

    let mut practice = Vec::new();
    let by_ear = *rng.pick(&l.signs);
    for &s in &l.signs {
        practice.push(Step::Choice(if voice && s == by_ear {
            sound_to_sign(rng, s, &known)
        } else {
            reading_to_sign(rng, s, &known)
        }));
        if let Some(c) = sign_to_sense(rng, s, &known) {
            practice.push(Step::Choice(c));
        }
    }
    let mut new_words: Vec<usize> = (0..data().words.len())
        .filter(|&w| data().words[w].lesson == lesson)
        .collect();
    rng.shuffle(&mut new_words);
    for (i, &w) in new_words.iter().take(4).enumerate() {
        let step = match i % 2 {
            0 => Step::Choice(word_to_sense(rng, w)),
            _ => build_word(rng, w, &known).unwrap_or(Step::Choice(word_to_sense(rng, w))),
        };
        practice.push(step);
    }
    if voice {
        // Le mot le plus long est le plus intéressant à dire.
        if let Some(&w) = new_words
            .iter()
            .max_by_key(|&&w| data().words[w].phrase.pieces.len())
        {
            practice.push(Step::Aloud(w));
        }
        if new_words.len() > 1 {
            let w = *rng.pick(&new_words);
            practice.push(Step::Choice(sound_to_word(rng, w)));
        }
    }
    if let Some(c) = new_words.iter().find_map(|&w| role_question(rng, w)) {
        practice.push(Step::Choice(c));
    }
    match (l.unit, l.rank) {
        (0, 0) => {
            practice.push(Step::Choice(number_question(rng, 19)));
            practice.push(Step::Choice(number_question(rng, 39)));
        }
        (7, _) => practice.push(Step::Choice(number_question(rng, 199))),
        _ => {}
    }
    rng.shuffle(&mut practice);

    let goal = if known.len() >= 4 { 4 } else { known.len() };
    steps.push(pairs(rng, &l.signs, &known, goal));
    steps.extend(practice);

    // On finit par la main : le signe le plus court de mémoire, les autres estompés.
    let mut by_size = l.signs.clone();
    by_size.sort_by_key(|&s| data().signs[s].glyph.wedges.len());
    for (i, &s) in by_size.iter().enumerate() {
        if i == 0 {
            steps.push(Step::Trace {
                sign: s,
                level: Level::Memory,
            });
        } else if data().signs[s].glyph.wedges.len() <= 10 {
            steps.push(Step::Trace {
                sign: s,
                level: Level::Faint,
            });
        }
    }
    steps
}

/// Deuxième séance d'une leçon et suivantes : plus de présentation ni de modèle,
/// l'élève retrouve lui-même ce qu'il a vu. C'est l'effort de rappel qui ancre.
pub fn return_to(
    rng: &mut Rng,
    lesson: usize,
    session: usize,
    save: &Save,
    voice: bool,
) -> Vec<Step> {
    let l = &data().lessons[lesson];
    let known = save.known();
    let second = session <= 2;
    let mut practice = Vec::new();
    for &s in &l.signs {
        practice.push(if second {
            Step::Choice(sign_to_reading(rng, s, &known))
        } else {
            Step::Type(s)
        });
        practice.push(Step::Trace {
            sign: s,
            // Les signes les plus chargés gardent une trace à la deuxième séance.
            level: if second && data().signs[s].glyph.wedges.len() > 8 {
                Level::Faint
            } else {
                Level::Memory
            },
        });
        if voice {
            practice.push(Step::Choice(sound_to_sign(rng, s, &known)));
        } else {
            practice.push(Step::Choice(reading_to_sign(rng, s, &known)));
        }
        if let Some(c) = sense_to_sign(rng, s, &known) {
            practice.push(Step::Choice(c));
        }
    }
    // Les mots de la leçon, complétés par des mots plus anciens qui en reprennent les signes.
    let mut words: Vec<usize> = (0..data().words.len())
        .filter(|&w| data().words[w].lesson == lesson)
        .collect();
    rng.shuffle(&mut words);
    let mut older: Vec<usize> = (0..data().words.len())
        .filter(|&w| {
            let word = &data().words[w];
            word.lesson < lesson && word.phrase.signs().iter().any(|s| l.signs.contains(s))
        })
        .collect();
    rng.shuffle(&mut older);
    words.extend(older);
    for (i, &w) in words.iter().take(5).enumerate() {
        let step = match (i + session) % 4 {
            0 => Step::Choice(word_to_translit(rng, w)),
            1 if voice => Step::Aloud(w),
            2 if voice => Step::Choice(sound_to_word(rng, w)),
            _ => build_word(rng, w, &known).unwrap_or(Step::Choice(word_to_sense(rng, w))),
        };
        practice.push(step);
    }
    if l.unit == 0 || l.unit == 7 {
        practice.push(Step::Choice(number_question(
            rng,
            if l.unit == 0 { 59 } else { 199 },
        )));
    }
    rng.shuffle(&mut practice);
    let mut steps = vec![Step::Return { lesson, session }];
    steps.push(pairs(rng, &l.signs, &known, 4.min(known.len())));
    steps.extend(practice);
    steps
}

/// Révision des signes donnés ; l'exercice durcit avec la solidité du souvenir.
pub fn review(rng: &mut Rng, signs: &[usize], save: &Save, voice: bool) -> Vec<Step> {
    let known = save.known();
    let mut steps = Vec::new();
    for &s in signs {
        let strength = save.card(s).map_or(0, |c| c.strength());
        let small = data().signs[s].glyph.wedges.len() <= 9;
        let step = match (strength, rng.below(4)) {
            (0..=1, 0) if voice => Step::Choice(sound_to_sign(rng, s, &known)),
            (0..=1, 0) => Step::Choice(reading_to_sign(rng, s, &known)),
            (0..=1, 1) => sign_to_sense(rng, s, &known).map_or(Step::Type(s), Step::Choice),
            (0..=1, 2) if small => Step::Trace {
                sign: s,
                level: Level::Faint,
            },
            (0..=1, _) => Step::Choice(sign_to_reading(rng, s, &known)),
            (_, 0) => Step::Type(s),
            (_, 1) if small => Step::Trace {
                sign: s,
                level: Level::Memory,
            },
            (_, 2) => sense_to_sign(rng, s, &known).map_or(Step::Type(s), Step::Choice),
            _ if voice && rng.below(2) == 0 => Step::Choice(sound_to_sign(rng, s, &known)),
            _ => Step::Choice(reading_to_sign(rng, s, &known)),
        };
        steps.push(step);
    }
    // Quelques mots déjà lisibles, choisis parmi ceux qui contiennent ces signes.
    let mut words: Vec<usize> = (0..data().words.len())
        .filter(|&w| {
            let own = data().words[w].phrase.signs();
            own.iter().all(|s| known.contains(s)) && own.iter().any(|s| signs.contains(s))
        })
        .collect();
    rng.shuffle(&mut words);
    for (i, &w) in words.iter().take(signs.len().div_ceil(3)).enumerate() {
        let step = match i % 4 {
            0 => Step::Choice(word_to_translit(rng, w)),
            1 => build_word(rng, w, &known).unwrap_or(Step::Choice(word_to_sense(rng, w))),
            2 => role_question(rng, w)
                .map_or_else(|| Step::Choice(word_to_sense(rng, w)), Step::Choice),
            _ => Step::Choice(word_to_sense(rng, w)),
        };
        steps.push(step);
    }
    if voice && let Some(&w) = words.last() {
        steps.push(Step::Aloud(w));
        let w = *rng.pick(&words);
        steps.push(Step::Choice(sound_to_word(rng, w)));
    }
    if signs.len() >= 6 {
        steps.push(Step::Choice(number_question(
            rng,
            if known.len() > 60 { 199 } else { 59 },
        )));
    }
    rng.shuffle(&mut steps);
    if signs.len() >= 4 {
        steps.insert(0, pairs(rng, &signs[..4], &known, 4));
    }
    steps
}

/// Question sur la ligne `line` d'un texte : lecture et sens en alternance.
pub fn line_question(rng: &mut Rng, text: usize, line: usize) -> Choice {
    let t = &data().texts[text];
    let l = &t.lines[line];
    let last = *data().units[t.unit].lessons.last().unwrap_or(&0);
    let mut words = words_until(last);
    rng.shuffle(&mut words);
    let sense = line % 2 == 1;
    let mut wrong = Vec::new();
    let mut others: Vec<&crate::data::Line> = t
        .lines
        .iter()
        .chain(
            data()
                .texts
                .iter()
                .filter(|o| o.unit <= t.unit)
                .flat_map(|o| &o.lines),
        )
        .collect();
    rng.shuffle(&mut others);
    // Des lignes de longueur voisine, pour qu'on ne puisse pas éliminer à l'œil.
    others.sort_by_key(|o| {
        if sense {
            o.fr.chars().count().abs_diff(l.fr.chars().count()) / 6
        } else {
            o.phrase.signs().len().abs_diff(l.phrase.signs().len())
        }
    });
    for o in others {
        if o.phrase.text == l.phrase.text {
            continue;
        }
        if sense {
            let clean = clean_gloss(&o.fr);
            if !ambiguous(&clean, &clean_gloss(&l.fr)) {
                wrong.push(Opt::Text(clean));
            }
        } else {
            wrong.push(Opt::Translit(o.phrase.text.clone()));
        }
    }
    for w in words {
        let w = &data().words[w];
        if sense {
            if !ambiguous(&w.fr, &l.fr) {
                wrong.push(Opt::Text(capitalize(&w.fr)));
            }
        } else if w.phrase.text != l.phrase.text {
            wrong.push(Opt::Translit(w.phrase.text.clone()));
        }
    }
    let right = if sense {
        Opt::Text(clean_gloss(&l.fr))
    } else {
        Opt::Translit(l.phrase.text.clone())
    };
    let (options, answer) = mix(rng, right, wrong);
    Choice {
        ask: if sense {
            "Que veut dire cette ligne ?"
        } else {
            "Comment se lit cette ligne ?"
        },
        prompt: Prompt::Phrase {
            phrase: l.phrase.clone(),
            focus: None,
        },
        options,
        answer,
        about: l.phrase.signs(),
        explain: format!(
            "{} : {}. {}",
            l.phrase.text,
            clean_gloss(&l.fr),
            l.note.as_deref().unwrap_or_default()
        ),
        say: Some(Say::Phrase(l.phrase.clone())),
    }
}

/// Traduction d'une ligne sans la ponctuation qui la relie aux autres.
fn clean_gloss(s: &str) -> String {
    capitalize(s.trim_end_matches([',', ':', ';', '.', ' ', '\u{a0}']))
}

/// Redistribue les réponses d'une question qui revient.
pub fn reshuffle(rng: &mut Rng, c: &mut Choice) {
    let right = c.options[c.answer].clone();
    rng.shuffle(&mut c.options);
    c.answer = c.options.iter().position(|o| *o == right).unwrap_or(0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progress::today;

    fn check(c: &Choice) {
        assert!((3..=4).contains(&c.options.len()), "{c:?}");
        assert!(c.answer < c.options.len());
        for (i, a) in c.options.iter().enumerate() {
            for b in &c.options[i + 1..] {
                assert_ne!(a, b, "{c:?}");
            }
        }
        // Aucun distracteur ne doit être défendable.
        let right = c.about.first().copied();
        for (i, o) in c.options.iter().enumerate() {
            if i == c.answer {
                continue;
            }
            match (&c.prompt, o) {
                (Prompt::Reading { text, .. }, Opt::Sign(s)) => {
                    assert!(!data().signs[*s].can_read(text), "{c:?}");
                    assert!(!sounds_like(*s, &phonetics::reading(text)), "{c:?}");
                }
                (Prompt::Sound(Say::Sound(x)), Opt::Sign(s)) => {
                    for r in data().signs[*s].readings() {
                        let r = phonetics::reading(r);
                        assert!(phonetics::clearly_apart(&r, x), "{r} {c:?}");
                    }
                }
                (Prompt::Sound(Say::Phrase(p)), Opt::Word(w)) => {
                    let other = phonetics::phrase(&data().words[*w].phrase);
                    let sound = phonetics::phrase(p);
                    assert!(phonetics::clearly_apart(&sound, &other), "{c:?}");
                }
                (Prompt::Sign(s), Opt::Translit(r)) => {
                    assert!(!data().signs[*s].can_read(r), "{c:?}");
                    assert!(!sounds_like(*s, &phonetics::reading(r)), "{c:?}");
                }
                _ => assert!(right.is_some() || matches!(c.prompt, Prompt::Number(_))),
            }
        }
    }

    fn check_steps(steps: &[Step]) {
        for s in steps {
            match s {
                Step::Choice(c) => check(c),
                Step::Match(p) => {
                    assert!(p.len() >= 3);
                    for (i, (s, r)) in p.iter().enumerate() {
                        for (j, (o, _)) in p.iter().enumerate() {
                            let fits = data().signs[*o].can_read(r)
                                || sounds_like(*o, &phonetics::reading(r));
                            assert_eq!(fits, i == j, "{s} {r}");
                        }
                    }
                }
                Step::Build { word, tiles } => {
                    let mut t = tiles.clone();
                    for s in data().words[*word].phrase.signs() {
                        let i = t.iter().position(|x| *x == s).expect("tuile absente");
                        t.remove(i);
                    }
                    assert!(!t.is_empty());
                }
                _ => {}
            }
        }
    }

    #[test]
    fn whole_course_is_playable() {
        for seed in 1..8 {
            let mut rng = Rng::new(seed);
            let mut save = Save::default();
            for l in 0..data().lessons.len() {
                let voice = seed % 2 == 0;
                let steps = lesson(&mut rng, l, &save, voice);
                assert_eq!(voice, steps.iter().any(Step::needs_voice));
                check_steps(&steps);
                assert!(
                    (13..=38).contains(&steps.len()),
                    "leçon {l} : {}",
                    steps.len()
                );
                for &s in &data().lessons[l].signs {
                    save.learn(s, today());
                }
                for session in 2..=4 {
                    let again = return_to(&mut rng, l, session, &save, voice);
                    check_steps(&again);
                    assert!(
                        (11..=26).contains(&again.len()),
                        "reprise {l} : {}",
                        again.len()
                    );
                }
                let mut pool = save.known();
                rng.shuffle(&mut pool);
                pool.truncate(12);
                check_steps(&review(&mut rng, &pool, &save, voice));
            }
        }
    }

    #[test]
    fn near_synonyms_are_never_opposed() {
        let id = |s: &str| data().sign_by_id(s).unwrap();
        let sense = |s: &str| data().signs[id(s)].main_sense().unwrap();
        assert!(ambiguous(sense("DIŠ"), sense("AŠ")));
        assert!(!ambiguous(sense("LUGAL"), sense("TUR")));
    }

    #[test]
    fn every_text_line_has_a_question() {
        for seed in 1..8 {
            let mut rng = Rng::new(seed);
            for (i, t) in data().texts.iter().enumerate() {
                for l in 0..t.lines.len() {
                    let c = line_question(&mut rng, i, l);
                    assert_eq!(c.options.len(), 4, "{c:?}");
                }
            }
        }
    }

    #[test]
    fn typed_answers_are_forgiving_but_not_wrong() {
        let id = |s: &str| data().sign_by_id(s).unwrap();
        assert!(typed_right(id("LU₂"), "lu2"));
        assert!(typed_right(id("LU₂"), " Lu "));
        assert!(typed_right(id("AN"), "dingir") || typed_right(id("AN"), "digir"));
        assert!(typed_right(id("ŠEŠ"), "szesz"));
        assert!(typed_right(id("ŠEŠ"), "shesh"));
        assert!(!typed_right(id("ŠEŠ"), "ses"));
        assert!(!typed_right(id("LU₂"), ""));
        assert!(!typed_right(id("LU₂"), "2"));
        assert!(!typed_right(id("E₂"), "a"));
    }

    #[test]
    fn numbers_are_read_in_base_sixty() {
        let mut rng = Rng::new(3);
        for _ in 0..300 {
            let c = number_question(&mut rng, 199);
            let Prompt::Number(v) = c.prompt else {
                panic!()
            };
            assert_eq!(c.options[c.answer], Opt::Text(v.to_string()));
            check(&c);
        }
    }
}
