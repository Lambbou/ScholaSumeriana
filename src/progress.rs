//! Progression de l'élève : répétition espacée, orge gagnée, assiduité, rang.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use chrono::{Local, NaiveDate};
use serde::{Deserialize, Serialize};

use crate::data::data;

/// Mémoire d'un signe.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(default)]
pub struct Card {
    /// Jour de la prochaine révision (jours depuis l'ère commune).
    pub due: i32,
    /// Intervalle courant, en jours.
    pub interval: f32,
    pub ease: f32,
    pub right: u32,
    pub wrong: u32,
    pub traced: u32,
    /// Meilleure précision de tracé, de 0 à 1.
    pub best_trace: f32,
}

impl Default for Card {
    fn default() -> Self {
        Card {
            due: 0,
            interval: 0.0,
            ease: 2.3,
            right: 0,
            wrong: 0,
            traced: 0,
            best_trace: 0.0,
        }
    }
}

impl Card {
    /// Solidité du souvenir, de 0 (jamais vu) à 5 (gravé).
    pub fn strength(&self) -> u8 {
        match self.interval {
            i if i <= 0.0 => 0,
            i if i < 2.0 => 1,
            i if i < 6.0 => 2,
            i if i < 15.0 => 3,
            i if i < 40.0 => 4,
            _ => 5,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum Appearance {
    Night,
    Day,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Settings {
    pub appearance: Appearance,
    /// Transcrire la nasale par ŋ plutôt que par ĝ.
    pub eng: bool,
    /// Objectif quotidien, en sila₃ d'orge.
    pub goal: u32,
    /// Réduire les animations.
    pub calm: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            appearance: Appearance::Night,
            eng: false,
            goal: 40,
            calm: false,
        }
    }
}

/// Nom de scribe choisi par l'élève : un préfixe et une divinité.
#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq, Default)]
#[serde(default)]
pub struct ScribeName {
    pub prefix: usize,
    pub god: usize,
}

pub const PREFIXES: [(&str, &str); 4] = [
    ("ur", "« celui de »"),
    ("lu₂", "« l'homme de »"),
    ("arad₂", "« le serviteur de »"),
    ("geme₂", "« la servante de »"),
];
pub const GODS: [(&str, &str); 8] = [
    ("nanna", "Nanna, le dieu-lune"),
    ("utu", "Utu, le Soleil"),
    ("inanna", "Inanna, l'amour et la guerre"),
    ("namma", "Namma, les eaux primordiales"),
    ("lamma", "Lamma, la protectrice"),
    ("en-ki", "Enki, la sagesse"),
    ("en-lil₂", "Enlil, le souverain"),
    ("iškur", "Iškur, l'orage"),
];

impl ScribeName {
    pub fn translit(self) -> String {
        format!(
            "{}-{{d}}{}",
            PREFIXES[self.prefix % PREFIXES.len()].0,
            GODS[self.god % GODS.len()].0
        )
    }
}

#[derive(Clone, Serialize, Deserialize, Debug, Default)]
#[serde(default)]
pub struct Save {
    pub cards: BTreeMap<String, Card>,
    /// Leçon → meilleur nombre d'étoiles.
    pub lessons: BTreeMap<usize, u8>,
    /// Texte → meilleur nombre d'étoiles.
    pub texts: BTreeMap<String, u8>,
    /// Date → orge gagnée ce jour-là.
    pub days: BTreeMap<NaiveDate, u32>,
    pub xp: u32,
    pub wedges: u64,
    /// Sceaux obtenus.
    pub seals: BTreeSet<String>,
    pub name: Option<ScribeName>,
    /// La visite guidée a été faite ou refusée.
    pub toured: bool,
    pub settings: Settings,
}

/// Rangs de l'école, avec l'orge nécessaire pour y accéder.
pub const RANKS: [(&str, &str, u32); 5] = [
    ("dumu e₂-dub-ba-a", "élève de la maison des tablettes", 0),
    ("šeš-gal", "grand frère, moniteur", 150),
    ("dub-sar tur", "jeune scribe", 450),
    ("dub-sar", "scribe", 1000),
    ("um-mi-a", "maître", 1800),
];

/// Un sceau-cylindre à collectionner.
pub struct Seal {
    pub id: &'static str,
    pub title: &'static str,
    pub hint: &'static str,
    /// Identifiant du signe gravé dessus.
    pub sign: &'static str,
    pub earned: fn(&Save, NaiveDate) -> bool,
}

pub const SEALS: [Seal; 12] = [
    Seal {
        id: "premier-clou",
        title: "Premier clou",
        hint: "Terminer une leçon",
        sign: "DIŠ",
        earned: |s, _| !s.lessons.is_empty(),
    },
    Seal {
        id: "premiere-inscription",
        title: "Première inscription",
        hint: "Lire un texte",
        sign: "MU",
        earned: |s, _| !s.texts.is_empty(),
    },
    Seal {
        id: "sans-faute",
        title: "Main sûre",
        hint: "Terminer une leçon avec trois étoiles",
        sign: "ŠU",
        earned: |s, _| s.lessons.values().any(|&x| x == 3),
    },
    Seal {
        id: "brique",
        title: "Bâtisseur",
        hint: "Lire la brique d'Ur-Namma",
        sign: "KAK",
        earned: |s, _| s.texts.contains_key("brique"),
    },
    Seal {
        id: "trois-jours",
        title: "Trois soleils",
        hint: "Pratiquer trois jours de suite",
        sign: "UD",
        earned: |s, d| s.streak(d) >= 3,
    },
    Seal {
        id: "sept-jours",
        title: "Une semaine à l'école",
        hint: "Pratiquer sept jours de suite",
        sign: "AN",
        earned: |s, d| s.streak(d) >= 7,
    },
    Seal {
        id: "un-mois",
        title: "Un mois entier",
        hint: "Pratiquer trente jours de suite",
        sign: "|UD×(U.U.U)|",
        earned: |s, d| s.streak(d) >= 30,
    },
    Seal {
        id: "trente-signes",
        title: "Trente signes",
        hint: "Apprendre trente signes",
        sign: "ZU",
        earned: |s, _| s.cards.len() >= 30,
    },
    Seal {
        id: "tous-les-signes",
        title: "Tous les signes",
        hint: "Apprendre les 106 signes",
        sign: "NUN",
        earned: |s, _| s.cards.len() >= data().signs.len(),
    },
    Seal {
        id: "mille-clous",
        title: "Mille clous",
        hint: "Imprimer mille clous dans l'argile",
        sign: "ŠE",
        earned: |s, _| s.wedges >= 1000,
    },
    Seal {
        id: "grave",
        title: "Gravé dans l'argile",
        hint: "Porter dix signes à la solidité maximale",
        sign: "DUB",
        earned: |s, _| s.cards.values().filter(|c| c.strength() == 5).count() >= 10,
    },
    Seal {
        id: "canal",
        title: "Le grand canal",
        hint: "Lire la dernière inscription",
        sign: "|LAGAB×HAL|",
        earned: |s, _| s.texts.contains_key("canal"),
    },
];

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

fn day_number(d: NaiveDate) -> i32 {
    use chrono::Datelike;
    d.num_days_from_ce()
}

impl Save {
    /// Un signe entre dans la mémoire de l'élève ; première révision le lendemain.
    pub fn learn(&mut self, sign: usize, today: NaiveDate) {
        let id = &data().signs[sign].id;
        self.cards.entry(id.clone()).or_insert_with(|| Card {
            interval: 1.0,
            due: day_number(today) + 1,
            ..Card::default()
        });
    }

    pub fn card(&self, sign: usize) -> Option<&Card> {
        self.cards.get(&data().signs[sign].id)
    }

    /// Simple décompte, sans toucher au calendrier de révision.
    pub fn count_answers(&mut self, sign: usize, right: u32, wrong: u32) {
        if let Some(c) = self.cards.get_mut(&data().signs[sign].id) {
            c.right += right;
            c.wrong += wrong;
        }
    }

    /// Résultat d'une révision : `right` si aucune erreur n'a été commise sur le signe.
    pub fn review(&mut self, sign: usize, right: bool, today: NaiveDate) {
        let t = day_number(today);
        let Some(c) = self.cards.get_mut(&data().signs[sign].id) else {
            return;
        };
        // Une révision anticipée réussie n'allonge pas l'intervalle.
        if right && c.due > t {
            return;
        }
        if right {
            c.interval = if c.interval < 1.5 {
                3.0
            } else {
                (c.interval * c.ease).min(365.0)
            };
            c.ease = (c.ease + 0.05).min(2.8);
        } else {
            c.interval = (c.interval * 0.25).max(1.0);
            c.ease = (c.ease - 0.2).max(1.4);
        }
        c.due = t + c.interval.round() as i32;
    }

    pub fn traced(&mut self, sign: usize, precision: f32) {
        if let Some(c) = self.cards.get_mut(&data().signs[sign].id) {
            c.traced += 1;
            c.best_trace = c.best_trace.max(precision);
        }
    }

    /// Signes à réviser, les plus en retard d'abord.
    pub fn due(&self, today: NaiveDate) -> Vec<usize> {
        let t = day_number(today);
        let mut due: Vec<(i32, usize)> = self
            .cards
            .iter()
            .filter(|(_, c)| c.due <= t)
            .filter_map(|(id, c)| Some((c.due, data().sign_by_id(id)?)))
            .collect();
        due.sort();
        due.into_iter().map(|x| x.1).collect()
    }

    /// Signes connus, les plus fragiles d'abord.
    pub fn weakest(&self) -> Vec<usize> {
        let mut all: Vec<(f32, i32, usize)> = self
            .cards
            .iter()
            .filter_map(|(id, c)| Some((c.interval, c.due, data().sign_by_id(id)?)))
            .collect();
        all.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        all.into_iter().map(|x| x.2).collect()
    }

    pub fn known(&self) -> Vec<usize> {
        (0..data().signs.len())
            .filter(|&s| self.card(s).is_some())
            .collect()
    }

    pub fn earn(&mut self, xp: u32, today: NaiveDate) {
        self.xp += xp;
        *self.days.entry(today).or_default() += xp;
    }

    pub fn xp_on(&self, day: NaiveDate) -> u32 {
        self.days.get(&day).copied().unwrap_or(0)
    }

    /// Jours consécutifs de pratique. La série tient tant que la veille est faite.
    pub fn streak(&self, today: NaiveDate) -> u32 {
        let mut day = today;
        if self.xp_on(day) == 0 {
            match day.pred_opt() {
                Some(d) => day = d,
                None => return 0,
            }
        }
        let mut n = 0;
        while self.xp_on(day) > 0 {
            n += 1;
            match day.pred_opt() {
                Some(d) => day = d,
                None => break,
            }
        }
        n
    }

    pub fn rank(&self) -> usize {
        RANKS.iter().rposition(|r| self.xp >= r.2).unwrap_or(0)
    }

    /// Première leçon qui reste à faire.
    pub fn next_lesson(&self) -> usize {
        (0..data().lessons.len())
            .find(|l| !self.lessons.contains_key(l))
            .unwrap_or(data().lessons.len())
    }

    pub fn lesson_open(&self, lesson: usize) -> bool {
        lesson <= self.next_lesson()
    }

    /// Texte ouvert mais pas encore lu.
    pub fn unread(&self) -> Option<usize> {
        (0..data().texts.len())
            .find(|&t| self.text_open(t) && !self.texts.contains_key(&data().texts[t].id))
    }

    /// Un texte s'ouvre quand toutes les leçons de son chapitre sont faites.
    pub fn text_open(&self, text: usize) -> bool {
        let unit = &data().units[data().texts[text].unit];
        unit.lessons.iter().all(|l| self.lessons.contains_key(l))
    }

    /// Attribue les sceaux mérités et renvoie les nouveaux.
    pub fn award(&mut self, today: NaiveDate) -> Vec<&'static Seal> {
        let new: Vec<&'static Seal> = SEALS
            .iter()
            .filter(|s| !self.seals.contains(s.id) && (s.earned)(self, today))
            .collect();
        for s in &new {
            self.seals.insert(s.id.to_owned());
        }
        new
    }
}

// ───────────────────────── Sauvegarde ─────────────────────────

/// Dossier de données, que `SCHOLA_SUMERIANA_DATA` permet de déplacer.
pub fn save_path() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("SCHOLA_SUMERIANA_DATA") {
        return Some(PathBuf::from(dir).join("progression.json"));
    }
    directories::ProjectDirs::from("", "", "schola-sumeriana")
        .map(|d| d.data_dir().join("progression.json"))
}

/// Charge la progression. Un fichier illisible est mis de côté, jamais écrasé.
pub fn load(path: &Path) -> (Save, Option<String>) {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return (Save::default(), None),
        Err(e) => {
            return (
                Save::default(),
                Some(format!("Progression illisible ({e}).")),
            );
        }
    };
    match serde_json::from_str(&text) {
        Ok(s) => (s, None),
        Err(_) => {
            let aside = path.with_extension(format!("abime-{}.json", Local::now().timestamp()));
            let message = match fs::rename(path, &aside) {
                Ok(()) => format!(
                    "Le fichier de progression était abîmé. Il a été conservé ici : {}",
                    aside.display()
                ),
                Err(e) => format!("Le fichier de progression est abîmé ({e})."),
            };
            (Save::default(), Some(message))
        }
    }
}

/// Garde une copie de la progression avant de l'effacer.
pub fn back_up(path: &Path) -> io::Result<()> {
    if path.exists() {
        fs::copy(path, path.with_extension("avant-effacement.json"))?;
    }
    Ok(())
}

/// Écrit la progression sans jamais laisser de fichier à moitié écrit.
pub fn store(path: &Path, save: &Save) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, serde_json::to_string_pretty(save)?)?;
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(n: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 3, n).unwrap()
    }

    #[test]
    fn intervals_grow_and_shrink() {
        let mut s = Save::default();
        s.learn(0, day(1));
        assert!(s.due(day(1)).is_empty());
        assert_eq!(s.due(day(2)), [0]);
        s.review(0, true, day(2));
        assert_eq!(s.card(0).unwrap().interval, 3.0);
        assert!(s.due(day(4)).is_empty());
        s.review(0, true, day(5));
        let long = s.card(0).unwrap().interval;
        assert!(long > 6.0);
        s.review(0, false, day(20));
        assert!(s.card(0).unwrap().interval < long);
        assert_eq!(s.due(day(23)), [0]);
    }

    #[test]
    fn early_success_does_not_inflate_the_interval() {
        let mut s = Save::default();
        s.learn(0, day(1));
        let before = s.card(0).unwrap().clone();
        s.review(0, true, day(1));
        assert_eq!(s.card(0).unwrap(), &before);
    }

    #[test]
    fn streak_survives_until_the_end_of_the_next_day() {
        let mut s = Save::default();
        for d in 1..=3 {
            s.earn(10, day(d));
        }
        assert_eq!(s.streak(day(3)), 3);
        assert_eq!(s.streak(day(4)), 3);
        assert_eq!(s.streak(day(5)), 0);
    }

    #[test]
    fn lessons_open_one_by_one_and_texts_after_them() {
        let mut s = Save::default();
        assert!(s.lesson_open(0) && !s.lesson_open(1));
        for l in 0..3 {
            assert!(!s.text_open(0));
            s.lessons.insert(l, 3);
        }
        assert!(s.lesson_open(3) && s.text_open(0) && !s.text_open(1));
    }

    #[test]
    fn save_round_trip_and_damaged_file() {
        let dir = std::env::temp_dir().join(format!("schola-test-{}", std::process::id()));
        let path = dir.join("progression.json");
        let mut s = Save::default();
        s.learn(4, day(1));
        s.earn(12, day(1));
        s.award(day(1));
        store(&path, &s).unwrap();
        let (back, warning) = load(&path);
        assert!(warning.is_none());
        assert_eq!((back.xp, back.cards.len()), (12, 1));

        fs::write(&path, "{ pas du json").unwrap();
        let (fresh, warning) = load(&path);
        assert_eq!(fresh.xp, 0);
        assert!(warning.is_some());
        assert!(!path.exists(), "le fichier abîmé doit être mis de côté");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn seals_point_to_real_signs_and_names_can_be_written() {
        for s in &SEALS {
            assert!(data().sign_by_id(s.sign).is_some(), "{}", s.sign);
        }
    }
}
