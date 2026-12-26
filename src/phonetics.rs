//! De la translittération à ce qui se prononce.
//!
//! La translittération montre l'écriture ; la lecture à voix haute s'en écarte :
//! les déterminatifs sont muets, les indices aussi, et les signes d'un même mot
//! se lient. On suit ici l'usage courant des sumérologues, qui est une convention :
//! la prononciation réelle n'est connue qu'à travers l'akkadien.

use crate::data::{Data, Mark, Phrase, Piece, Role, data};

/// Lecture débarrassée de ses indices : `lu₂` → `lu`.
fn plain(reading: &str) -> String {
    reading
        .chars()
        .filter(|c| !matches!(c, '₀'..='₉' | 'ₓ' | '(' | ')' | '0'..='9' | '!'))
        .collect()
}

fn is_vowel(c: char) -> bool {
    matches!(c, 'a' | 'e' | 'i' | 'u')
}

/// Ajoute une lecture à la suite d'un mot, en liant les deux.
///
/// L'écriture répète souvent un son d'un signe à l'autre (`kal-la`, `a-ab-ba`)
/// sans qu'on l'entende deux fois : deux lettres égales n'en font qu'une.
fn bind(word: &mut String, next: &str) {
    for c in next.chars() {
        if !word.ends_with(c) {
            word.push(c);
        }
    }
}

/// Ce que l'on prononce pour une lecture ; rien pour un déterminatif.
fn piece_sound(p: &Piece) -> Option<String> {
    match (p.role, p.marks.first()) {
        (Role::Determinative, _) => None,
        (Role::Number, Some(Mark::Number { value, horizontal })) => Some(
            match (value, horizontal) {
                (10, _) => "u",
                (1, true) => "aš",
                (1, false) => "diš",
                // « Six » se dit aš₃.
                (6, _) => "aš",
                _ => return None,
            }
            .to_owned(),
        ),
        _ => Some(simplify(&plain(&p.reading))),
    }
}

fn simplify(s: &str) -> String {
    let mut out = String::new();
    bind(&mut out, s);
    out
}

/// Prononciation d'une lecture isolée, par exemple `diĝir`.
pub fn reading(r: &str) -> String {
    simplify(&plain(r))
}

/// Un mot prononcé et les lectures (indices dans `Phrase::pieces`) qui l'écrivent.
#[derive(Clone, Debug, PartialEq)]
pub struct Spoken {
    pub sound: String,
    pub pieces: Vec<usize>,
}

/// Écritures qui ne se lisent pas comme elles s'épellent.
const READ_OTHERWISE: &[(&str, &str)] = &[
    // Un nom akkadien écrit par un mot sumérien.
    ("diritum", "watartum"),
];

/// Les mots d'une phrase, tels qu'on les dit.
pub fn words(phrase: &Phrase) -> Vec<Spoken> {
    let mut out: Vec<Spoken> = Vec::new();
    for (i, p) in phrase.pieces.iter().enumerate() {
        if p.space || out.is_empty() {
            out.push(Spoken {
                sound: String::new(),
                pieces: Vec::new(),
            });
        }
        let Some(word) = out.last_mut() else {
            continue;
        };
        word.pieces.push(i);
        if let Some(s) = piece_sound(p) {
            // Entre les deux a de a-a « père », on entend un y.
            if s == "a" && word.sound == "a" {
                word.sound = "aya".to_owned();
            } else {
                bind(&mut word.sound, &s);
            }
        }
    }
    out.retain(|w| !w.sound.is_empty());
    for w in &mut out {
        if let Some((_, real)) = READ_OTHERWISE.iter().find(|x| x.0 == w.sound) {
            w.sound = (*real).to_owned();
        }
    }
    out
}

/// Lectures d'un mot, une à une, pour l'épeler.
pub fn spelling(phrase: &Phrase) -> Vec<Spoken> {
    phrase
        .pieces
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            Some(Spoken {
                sound: piece_sound(p)?,
                pieces: vec![i],
            })
        })
        .collect()
}

/// Prononciation d'une phrase, mots séparés par des espaces.
pub fn phrase(phrase: &Phrase) -> String {
    let all: Vec<String> = words(phrase).into_iter().map(|w| w.sound).collect();
    all.join(" ")
}

/// Découpe en syllabes : `lugal` → `lu·gal`.
pub fn syllables(sound: &str) -> Vec<String> {
    let c: Vec<char> = sound.chars().collect();
    let mut out: Vec<String> = Vec::new();
    let mut start = 0;
    let vowels: Vec<usize> = (0..c.len()).filter(|&i| is_vowel(c[i])).collect();
    for pair in vowels.windows(2) {
        // Une seule consonne ouvre la syllabe suivante ; les autres ferment celle-ci.
        let cut = if pair[1] - pair[0] == 1 {
            pair[1]
        } else {
            pair[1] - 1
        };
        out.push(c[start..cut].iter().collect());
        start = cut;
    }
    out.push(c[start..].iter().collect());
    out
}

/// Tous les sons dont l'application a besoin, sans doublon.
pub fn inventory(d: &Data) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for s in &d.signs {
        all.extend(s.readings().into_iter().map(reading));
    }
    let names = crate::progress::PREFIXES.iter().flat_map(|p| {
        crate::progress::GODS
            .iter()
            .map(|g| crate::data::parse(&format!("{}-{{d}}{}", p.0, g.0)))
    });
    let phrases: Vec<Phrase> = d
        .words
        .iter()
        .map(|w| w.phrase.clone())
        .chain(
            d.texts
                .iter()
                .flat_map(|t| t.lines.iter().map(|l| l.phrase.clone())),
        )
        .chain(names)
        .collect();
    for p in &phrases {
        all.extend(words(p).into_iter().map(|w| w.sound));
        all.extend(spelling(p).into_iter().map(|w| w.sound));
    }
    all.sort();
    all.dedup();
    all
}

/// Table des sons, à l'usage du script qui fabrique les voix.
pub fn listing() -> String {
    inventory(data())
        .iter()
        .map(|s| format!("{s}\t{}\n", syllables(s).join("·")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::parse;

    fn say(t: &str) -> String {
        phrase(&parse(t))
    }

    #[test]
    fn silent_signs_and_linking() {
        assert_eq!(say("{d}utu"), "utu");
        assert_eq!(say("lugal-a-ni"), "lugalani");
        assert_eq!(say("uri₅{ki}-ma"), "urima");
        assert_eq!(say("nita kala-ga"), "nita kalaga");
        assert_eq!(say("{d}en-lil₂-la₂"), "enlila");
        assert_eq!(say("a-ab-ba"), "aba");
        assert_eq!(say("a-a"), "aya");
        assert_eq!(say("in-du₃-a"), "indua");
        assert_eq!(say("lu₂-diĝir-ra"), "ludiĝira");
        assert_eq!(say("1(u) še gur lugal"), "u še gur lugal");
        assert_eq!(say("e₂-a-ni"), "eani");
        assert_eq!(say("diri-tum"), "watartum");
    }

    #[test]
    fn words_keep_track_of_their_signs() {
        let w = words(&parse("lugal uri₅{ki}-ma"));
        assert_eq!(w.len(), 2);
        assert_eq!(w[1].pieces, [1, 2, 3]);
    }

    #[test]
    fn syllable_cuts() {
        for (s, cut) in [
            ("lugal", "lu·gal"),
            ("diĝir", "di·ĝir"),
            ("namtilaniše", "nam·ti·la·ni·še"),
            ("eani", "e·a·ni"),
            ("enlil", "en·lil"),
            ("še", "še"),
        ] {
            assert_eq!(syllables(s).join("·"), cut);
        }
    }

    #[test]
    fn only_known_letters_are_spoken() {
        for s in inventory(data()) {
            assert!(
                s.chars().all(|c| "abdegĝḫiklmnprsštuwyz".contains(c)),
                "{s}"
            );
        }
    }
}
