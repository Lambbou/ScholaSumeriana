//! Contenu pédagogique : signes, mots, textes, chapitres.
//!
//! Les fichiers de `data/` sont embarqués dans le binaire et analysés une seule
//! fois au démarrage. Les tests vérifient leur cohérence, y compris l'accord des
//! lectures avec l'Oracc Sign List.

use std::collections::HashMap;
use std::sync::LazyLock;

use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};
use serde::{Deserialize, Serialize};

/// Haut de la boîte cadratin, dans les unités de la police d'origine.
const EM_TOP: f32 = 850.0;
/// Hauteur de la boîte dans laquelle tous les signes s'inscrivent.
pub const EM_HEIGHT: f32 = 1200.0;

/// Une empreinte de calame. Coordonnées en unités cadratin, y vers le bas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wedge {
    /// Clou : les deux coins de la tête, puis la pointe.
    Nail { a: Pos2, b: Pos2, tip: Pos2 },
    /// Crochet (Winkelhaken) : sommet, creux, et les deux extrémités.
    Hook {
        apex: Pos2,
        notch: Pos2,
        up: Pos2,
        down: Pos2,
    },
}

impl Wedge {
    /// Point où le calame se pose.
    pub fn head(&self) -> Pos2 {
        match *self {
            Wedge::Nail { a, b, .. } => a + (b - a) * 0.5,
            Wedge::Hook { apex, notch, .. } => apex + (notch - apex) * 0.45,
        }
    }

    /// Point où le calame quitte l'argile.
    pub fn tail(&self) -> Pos2 {
        match *self {
            Wedge::Nail { tip, .. } => tip,
            Wedge::Hook { apex, notch, .. } => apex + (notch - apex) * 1.6,
        }
    }

    pub fn width(&self) -> f32 {
        match *self {
            Wedge::Nail { a, b, .. } => (b - a).length(),
            Wedge::Hook { up, down, .. } => (up - down).length(),
        }
    }

    pub fn length(&self) -> f32 {
        (self.tail() - self.head()).length()
    }

    /// Vrai si l'empreinte se fait d'un simple appui, sans traîner le calame.
    pub fn is_press(&self) -> bool {
        match self {
            Wedge::Hook { .. } => true,
            Wedge::Nail { .. } => self.length() < self.width() * 1.05,
        }
    }

    pub fn points(&self) -> Vec<Pos2> {
        match *self {
            Wedge::Nail { a, b, tip } => vec![a, b, tip],
            Wedge::Hook {
                apex,
                notch,
                up,
                down,
            } => vec![apex, notch, up, down],
        }
    }

    pub fn map(&self, f: impl Fn(Pos2) -> Pos2) -> Wedge {
        match *self {
            Wedge::Nail { a, b, tip } => Wedge::Nail {
                a: f(a),
                b: f(b),
                tip: f(tip),
            },
            Wedge::Hook {
                apex,
                notch,
                up,
                down,
            } => Wedge::Hook {
                apex: f(apex),
                notch: f(notch),
                up: f(up),
                down: f(down),
            },
        }
    }

    /// Clou construit à partir d'un geste.
    pub fn nail(head: Pos2, tip: Pos2, width: f32) -> Wedge {
        let dir = (tip - head).normalized();
        let side = vec2(dir.y, -dir.x) * width * 0.5;
        Wedge::Nail {
            a: head + side,
            b: head - side,
            tip,
        }
    }

    /// Crochet construit à partir d'un appui, de demi-hauteur `size`.
    pub fn hook(at: Pos2, size: f32) -> Wedge {
        let apex = at - vec2(size * 0.24, 0.0);
        Wedge::Hook {
            apex,
            notch: apex + vec2(size * 0.52, 0.0),
            up: apex + vec2(size, -size),
            down: apex + vec2(size, size),
        }
    }
}

/// Dessin d'un signe : ses empreintes, dans l'ordre de tracé conseillé.
#[derive(Clone, Debug)]
pub struct Glyph {
    pub wedges: Vec<Wedge>,
    pub bounds: Rect,
}

impl Glyph {
    pub fn new(wedges: Vec<Wedge>) -> Glyph {
        let bounds = Rect::from_points(
            &wedges
                .iter()
                .flat_map(|w| w.points())
                .collect::<Vec<Pos2>>(),
        );
        Glyph { wedges, bounds }
    }

    /// Plus grande dimension du signe.
    pub fn size(&self) -> f32 {
        self.bounds.width().max(self.bounds.height())
    }
}

#[derive(Debug)]
pub struct Sign {
    pub id: String,
    pub name: String,
    main: String,
    pub logs: Vec<(String, String)>,
    pub phons: Vec<String>,
    pub det: Option<(String, String)>,
    pub story: String,
    pub similar: Vec<usize>,
    /// Caractère Unicode.
    pub char: String,
    /// Toutes les valeurs attestées dans l'OSL.
    pub values: Vec<String>,
    pub glyph: Glyph,
    /// Numéro global de la leçon qui l'enseigne.
    pub lesson: usize,
}

impl Sign {
    /// Lecture de référence : celle que l'on demande en premier.
    pub fn main_reading(&self) -> &str {
        &self.main
    }

    /// Sens de la lecture de référence ; `None` si elle ne note qu'un son.
    pub fn main_sense(&self) -> Option<&str> {
        self.logs
            .iter()
            .find(|l| l.0 == self.main)
            .map(|l| l.1.as_str())
    }

    /// Lectures enseignées, sans doublon.
    pub fn readings(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for r in self
            .logs
            .iter()
            .map(|l| l.0.as_str())
            .chain(self.phons.iter().map(String::as_str))
        {
            if !out.contains(&r) {
                out.push(r);
            }
        }
        out
    }

    /// Le signe peut-il se lire `reading`, d'après nos données ou d'après l'OSL ?
    pub fn can_read(&self, reading: &str) -> bool {
        self.readings().contains(&reading) || self.values.iter().any(|v| v == reading)
    }
}

/// Rôle d'un signe dans un mot.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
pub enum Role {
    Logogram,
    Phonogram,
    Determinative,
    Number,
}

impl Role {
    pub fn label(self) -> &'static str {
        match self {
            Role::Logogram => "logogramme",
            Role::Phonogram => "phonogramme",
            Role::Determinative => "déterminatif",
            Role::Number => "nombre",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Sign(usize),
    /// Nombre écrit avec des clous, verticaux ou horizontaux.
    Number {
        value: u32,
        horizontal: bool,
    },
}

/// Une lecture et le ou les signes qui l'écrivent.
#[derive(Clone, Debug)]
pub struct Piece {
    pub reading: String,
    pub role: Role,
    pub marks: Vec<Mark>,
    /// Un trait d'union précède cette lecture dans la translittération.
    pub hyphen: bool,
    /// Un espace précède cette lecture.
    pub space: bool,
}

/// Suite de mots translittérés, avec leur analyse.
#[derive(Clone, Debug)]
pub struct Phrase {
    pub text: String,
    pub pieces: Vec<Piece>,
}

impl Phrase {
    pub fn signs(&self) -> Vec<usize> {
        self.marks()
            .filter_map(|m| match m {
                Mark::Sign(s) => Some(*s),
                Mark::Number { .. } => None,
            })
            .collect()
    }

    pub fn marks(&self) -> impl Iterator<Item = &Mark> {
        self.pieces.iter().flat_map(|p| p.marks.iter())
    }
}

#[derive(Debug)]
pub struct Word {
    pub phrase: Phrase,
    pub fr: String,
    pub note: Option<String>,
    pub lesson: usize,
}

#[derive(Debug)]
pub struct Line {
    pub phrase: Phrase,
    pub fr: String,
    pub note: Option<String>,
}

#[derive(Debug)]
pub struct Text {
    pub id: String,
    pub unit: usize,
    pub title: String,
    pub kind: String,
    pub source: String,
    pub context: String,
    pub full: String,
    pub lines: Vec<Line>,
}

#[derive(Debug)]
pub struct Unit {
    pub title: String,
    pub subtitle: String,
    pub note_title: String,
    pub note: String,
    /// Numéros globaux des leçons.
    pub lessons: Vec<usize>,
    pub texts: Vec<usize>,
}

#[derive(Debug)]
pub struct Lesson {
    pub unit: usize,
    /// Rang dans le chapitre.
    pub rank: usize,
    pub signs: Vec<usize>,
    pub title: String,
    /// Présentation affichée avant le premier signe.
    pub intro: String,
    /// Points à retenir, affichés à la fin.
    pub recap: Vec<String>,
}

pub struct Data {
    pub signs: Vec<Sign>,
    pub words: Vec<Word>,
    pub texts: Vec<Text>,
    pub units: Vec<Unit>,
    pub lessons: Vec<Lesson>,
}

static LOADED: LazyLock<(Data, Table)> = LazyLock::new(|| {
    let raw = Raw::load();
    let table = Table::new(&raw);
    (table.finish(raw), table)
});

/// Analyse une translittération composée des lectures enseignées.
pub fn parse(translit: &str) -> Phrase {
    LOADED.1.phrase(translit)
}

pub fn data() -> &'static Data {
    &LOADED.0
}

// ───────────────────────── Fichiers bruts ─────────────────────────

#[derive(Deserialize)]
struct RawSign {
    id: String,
    name: String,
    main: Option<String>,
    logs: Vec<(String, String)>,
    phons: Vec<String>,
    det: Option<(String, String)>,
    story: String,
    similar: Vec<String>,
}
#[derive(Deserialize)]
struct RawSigns {
    sign: Vec<RawSign>,
}
#[derive(Deserialize)]
struct RawCompound {
    r: String,
    s: Vec<String>,
}
#[derive(Deserialize)]
struct RawWord {
    t: String,
    fr: String,
    note: Option<String>,
    kinds: Option<String>,
}
#[derive(Deserialize)]
struct RawWords {
    compound: Vec<RawCompound>,
    word: Vec<RawWord>,
}
#[derive(Deserialize)]
struct RawLine {
    t: String,
    fr: String,
    note: Option<String>,
}
#[derive(Deserialize)]
struct RawText {
    id: String,
    unit: usize,
    title: String,
    kind: String,
    source: String,
    context: String,
    full: String,
    lines: Vec<RawLine>,
}
#[derive(Deserialize)]
struct RawTexts {
    text: Vec<RawText>,
}
#[derive(Deserialize)]
struct RawUnit {
    title: String,
    subtitle: String,
    lessons: Vec<Vec<String>>,
    note_title: String,
    note: String,
}
#[derive(Deserialize)]
struct RawUnits {
    unit: Vec<RawUnit>,
}
#[derive(Deserialize)]
struct RawLesson {
    title: String,
    intro: String,
    recap: Vec<String>,
}
#[derive(Deserialize)]
struct RawLessons {
    lesson: Vec<RawLesson>,
}
#[derive(Deserialize)]
struct RawGlyph {
    k: Vec<Vec<serde_json::Value>>,
}
#[derive(Deserialize)]
struct RawOsl {
    g: String,
    v: Vec<String>,
}

struct Raw {
    signs: Vec<RawSign>,
    words: RawWords,
    texts: Vec<RawText>,
    units: Vec<RawUnit>,
    lessons: Vec<RawLesson>,
    strokes: HashMap<String, RawGlyph>,
    osl: HashMap<String, RawOsl>,
}

impl Raw {
    fn load() -> Raw {
        let signs: RawSigns =
            toml::from_str(include_str!("../data/signs.toml")).expect("signs.toml");
        let words: RawWords =
            toml::from_str(include_str!("../data/words.toml")).expect("words.toml");
        let texts: RawTexts =
            toml::from_str(include_str!("../data/texts.toml")).expect("texts.toml");
        let units: RawUnits =
            toml::from_str(include_str!("../data/units.toml")).expect("units.toml");
        let lessons: RawLessons =
            toml::from_str(include_str!("../data/lessons.toml")).expect("lessons.toml");
        Raw {
            lessons: lessons.lesson,
            signs: signs.sign,
            words,
            texts: texts.text,
            units: units.unit,
            strokes: serde_json::from_str(include_str!("../data/strokes.json"))
                .expect("strokes.json"),
            osl: serde_json::from_str(include_str!("../data/osl.json")).expect("osl.json"),
        }
    }
}

fn parse_glyph(raw: &RawGlyph) -> Glyph {
    let wedges = raw
        .k
        .iter()
        .map(|k| {
            let n: Vec<f32> = k[1..]
                .iter()
                .map(|v| v.as_f64().expect("coordonnée") as f32)
                .collect();
            let p = |i: usize| pos2(n[2 * i], EM_TOP - n[2 * i + 1]);
            match k[0].as_str() {
                Some("w") => Wedge::Nail {
                    a: p(0),
                    b: p(1),
                    tip: p(2),
                },
                _ => {
                    let (up, down) = if p(2).y < p(3).y {
                        (p(2), p(3))
                    } else {
                        (p(3), p(2))
                    };
                    Wedge::Hook {
                        apex: p(0),
                        notch: p(1),
                        up,
                        down,
                    }
                }
            }
        })
        .collect();
    Glyph::new(wedges)
}

// ───────────────────────── Translittération ─────────────────────────

/// Lectures qui, à l'intérieur d'un mot, notent un son ou une marque grammaticale.
const SOUND_INSIDE: &[&str] = &[
    "a", "ni", "na", "ma", "ga", "ra", "la", "la₂", "ke₄", "ka", "ta", "še₃", "bi", "e", "da",
    "zu", "ba", "su", "ĝir₂", "ri", "nu", "ḫu", "u₂", "kam", "al", "tum", "i", "li", "us₂", "lam₂",
];
/// Lectures qui notent un son en tête d'un mot de plusieurs signes.
const SOUND_FIRST: &[&str] = &["in", "mu", "ba", "i₃", "bi₂", "ḫe₂", "ḫu", "pu", "a", "da"];

struct Table {
    ids: HashMap<String, usize>,
    /// lecture → signes
    readings: HashMap<String, Vec<usize>>,
    /// translittération → rôles
    kinds: HashMap<String, Vec<Role>>,
}

impl Table {
    fn new(raw: &Raw) -> Table {
        let ids: HashMap<String, usize> = raw
            .signs
            .iter()
            .enumerate()
            .map(|(i, s)| (s.id.clone(), i))
            .collect();
        let mut readings: HashMap<String, Vec<usize>> = HashMap::new();
        for c in &raw.words.compound {
            readings.insert(c.r.clone(), c.s.iter().map(|s| ids[s]).collect());
        }
        for (i, s) in raw.signs.iter().enumerate() {
            for r in s.logs.iter().map(|l| &l.0).chain(&s.phons) {
                readings.entry(r.clone()).or_insert_with(|| vec![i]);
            }
        }
        let kinds = raw
            .words
            .word
            .iter()
            .filter_map(|w| {
                let k = w.kinds.as_ref()?;
                Some((
                    w.t.clone(),
                    k.chars()
                        .map(|c| match c {
                            'L' => Role::Logogram,
                            'P' => Role::Phonogram,
                            _ => Role::Determinative,
                        })
                        .collect(),
                ))
            })
            .collect();
        Table {
            ids,
            readings,
            kinds,
        }
    }

    fn phrase(&self, source: &str) -> Phrase {
        let mut pieces: Vec<Piece> = Vec::new();
        for (w, word) in source.split(' ').enumerate() {
            let start = pieces.len();
            let mut hyphen = false;
            let mut rest = word;
            while !rest.is_empty() {
                if let Some(r) = rest.strip_prefix('-') {
                    hyphen = true;
                    rest = r;
                    continue;
                }
                let (reading, det, next) = if let Some(r) = rest.strip_prefix('{') {
                    let end = r.find('}').expect("accolade fermante");
                    (&r[..end], true, &r[end + 1..])
                } else {
                    let end = rest.find(['-', '{']).unwrap_or(rest.len());
                    (&rest[..end], false, &rest[end..])
                };
                pieces.push(self.piece(reading, det, hyphen, source));
                hyphen = false;
                rest = next;
            }
            let count = pieces[start..]
                .iter()
                .filter(|p| p.role != Role::Determinative)
                .count();
            let mut rank = 0;
            for p in &mut pieces[start..] {
                if p.role != Role::Logogram {
                    continue;
                }
                let r = p.reading.as_str();
                let sound = count > 1
                    && if rank == 0 {
                        SOUND_FIRST.contains(&r)
                    } else {
                        SOUND_INSIDE.contains(&r)
                    };
                if sound {
                    p.role = Role::Phonogram;
                }
                if let Some(forced) = p.reading.strip_suffix('!') {
                    p.reading = forced.to_owned();
                }
                rank += 1;
            }
            pieces[start].space = w > 0;
            if let Some(kinds) = self.kinds.get(word) {
                Self::apply(&mut pieces[start..], kinds);
            }
        }
        if let Some(kinds) = self.kinds.get(source) {
            Self::apply(&mut pieces, kinds);
        }
        Phrase {
            text: source.replace('!', ""),
            pieces,
        }
    }

    fn apply(pieces: &mut [Piece], kinds: &[Role]) {
        assert_eq!(pieces.len(), kinds.len(), "rôles : {pieces:?}");
        for (p, k) in pieces.iter_mut().zip(kinds) {
            p.role = *k;
        }
    }

    fn piece(&self, reading: &str, det: bool, hyphen: bool, source: &str) -> Piece {
        let make = |role, marks| Piece {
            reading: reading.to_owned(),
            role,
            marks,
            hyphen,
            space: false,
        };
        if det {
            let sign = match reading {
                "d" => self.ids["AN"],
                "ki" => self.ids["KI"],
                other => self.readings[other][0],
            };
            return make(Role::Determinative, vec![Mark::Sign(sign)]);
        }
        if let Some((n, unit)) = reading.strip_suffix(')').and_then(|r| r.split_once('(')) {
            let n: u32 = n.parse().expect("nombre");
            let mark = match unit {
                "u" => Mark::Number {
                    value: n * 10,
                    horizontal: false,
                },
                "aš" => Mark::Number {
                    value: n,
                    horizontal: true,
                },
                _ => Mark::Number {
                    value: n,
                    horizontal: false,
                },
            };
            return make(Role::Number, vec![mark]);
        }
        let key = reading.trim_end_matches('!');
        let signs = self
            .readings
            .get(key)
            .unwrap_or_else(|| panic!("lecture inconnue « {key} » dans « {source} »"));
        make(
            Role::Logogram,
            signs.iter().map(|&s| Mark::Sign(s)).collect(),
        )
    }

    fn finish(&self, mut raw: Raw) -> Data {
        let mut lessons = Vec::new();
        let mut units = Vec::new();
        let mut place = vec![0; raw.signs.len()];
        for (u, r) in raw.units.iter().enumerate() {
            let mut own = Vec::new();
            for (rank, l) in r.lessons.iter().enumerate() {
                let signs: Vec<usize> = l.iter().map(|s| self.ids[s]).collect();
                for &s in &signs {
                    place[s] = lessons.len();
                }
                own.push(lessons.len());
                let words = &raw.lessons[lessons.len()];
                lessons.push(Lesson {
                    unit: u,
                    rank,
                    signs,
                    title: words.title.clone(),
                    intro: words.intro.clone(),
                    recap: words.recap.clone(),
                });
            }
            units.push(Unit {
                title: r.title.clone(),
                subtitle: r.subtitle.clone(),
                note_title: r.note_title.clone(),
                note: r.note.trim().to_owned(),
                lessons: own,
                texts: raw
                    .texts
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| t.unit == u + 1)
                    .map(|(i, _)| i)
                    .collect(),
            });
        }
        let lesson_of = |p: &Phrase| {
            p.signs()
                .iter()
                .map(|&s| place[s])
                .max()
                .unwrap_or_default()
        };
        let mut words: Vec<Word> = raw
            .words
            .word
            .iter()
            .map(|w| {
                let phrase = self.phrase(&w.t);
                Word {
                    lesson: lesson_of(&phrase),
                    phrase,
                    fr: w.fr.clone(),
                    note: w.note.clone(),
                }
            })
            .collect();
        words.sort_by_key(|w| w.lesson);
        let texts = raw
            .texts
            .iter()
            .map(|t| Text {
                id: t.id.clone(),
                unit: t.unit - 1,
                title: t.title.clone(),
                kind: t.kind.clone(),
                source: t.source.clone(),
                context: t.context.clone(),
                full: t.full.clone(),
                lines: t
                    .lines
                    .iter()
                    .map(|l| Line {
                        phrase: self.phrase(&l.t),
                        fr: l.fr.clone(),
                        note: l.note.clone(),
                    })
                    .collect(),
            })
            .collect();
        let signs = std::mem::take(&mut raw.signs)
            .into_iter()
            .enumerate()
            .map(|(i, s)| {
                let osl = raw.osl.remove(&s.id).expect("signe absent de l'OSL");
                Sign {
                    similar: s.similar.iter().map(|x| self.ids[x]).collect(),
                    glyph: parse_glyph(&raw.strokes[&s.id]),
                    char: osl.g,
                    values: osl.v,
                    lesson: place[i],
                    main: s
                        .main
                        .or(s.logs.first().map(|l| l.0.clone()))
                        .or(s.phons.first().cloned())
                        .expect("signe sans lecture"),
                    id: s.id,
                    name: s.name,
                    logs: s.logs,
                    phons: s.phons,
                    det: s.det,
                    story: s.story,
                }
            })
            .collect();
        Data {
            signs,
            words,
            texts,
            units,
            lessons,
        }
    }
}

impl Data {
    pub fn sign_by_id(&self, id: &str) -> Option<usize> {
        self.signs.iter().position(|s| s.id == id)
    }

    /// Sens d'une lecture, pour les bulles d'aide de la salle de lecture.
    pub fn gloss(&self, piece: &Piece) -> String {
        if let [Mark::Sign(s)] = piece.marks[..] {
            let sign = &self.signs[s];
            return match piece.role {
                Role::Determinative => sign.det.as_ref().map(|d| d.1.clone()).unwrap_or_default(),
                Role::Logogram => sign
                    .logs
                    .iter()
                    .find(|l| l.0 == piece.reading)
                    .map(|l| l.1.clone())
                    .unwrap_or_default(),
                _ => suffix_gloss(&piece.reading).to_owned(),
            };
        }
        self.words
            .iter()
            .find(|w| {
                let own: Vec<&Piece> = w
                    .phrase
                    .pieces
                    .iter()
                    .filter(|p| p.role != Role::Determinative)
                    .collect();
                own.len() == 1 && own[0].reading == piece.reading
            })
            .map(|w| w.fr.clone())
            .unwrap_or_default()
    }
}

/// Explication des marques grammaticales les plus fréquentes.
fn suffix_gloss(reading: &str) -> &'static str {
    match reading {
        "ni" => "son, sa (personne ou dieu)",
        "bi" => "son, sa (chose ou animal)",
        "zu" => "ton, ta",
        "ke₄" => "génitif + ergatif : « de… », et c'est lui qui agit",
        "še₃" => "vers, pour",
        "ta" => "depuis, de la part de",
        "kam" => "c'est celui de…",
        "mu" | "in" | "i₃" | "bi₂" => "préfixe du verbe",
        "ba" => {
            "syllabe « ba » ; en tête d'un verbe, préfixe ; après un nom, « son, sa » + génitif"
        }
        "ka" => "syllabe « ka » ; en fin de groupe, génitif + « dans, à »",
        "e" => "syllabe « e » ; après un nom, marque de celui qui agit",
        "ḫe₂" => "préfixe du souhait : « que… ! »",
        "da" => "prolonge le mot précédent ; ou « avec »",
        "ra" => "prolonge le mot précédent ; ou « à, pour »",
        "na" => "syllabe « na » ; dans un verbe : pour lui, pour elle",
        "a" => "syllabe « a » ; en fin de verbe, marque la relative",
        "ma" | "ga" | "la" | "la₂" => "prolonge le mot précédent (souvent le génitif)",
        _ => "note un son",
    }
}

// ───────────────────────── Nombres ─────────────────────────

/// Dessine un nombre de 1 à 599 en numération sexagésimale.
pub fn number_glyph(value: u32, horizontal: bool) -> Glyph {
    let mut wedges = Vec::new();
    let mut x = 60.0;
    let units = |wedges: &mut Vec<Wedge>, x: &mut f32, n: u32| {
        if n == 0 {
            return;
        }
        let rows = n.div_ceil(3);
        let columns = n.min(3);
        let h = 860.0 / rows as f32;
        for i in 0..n {
            let (r, c) = (i / 3, i % 3);
            if horizontal {
                let y = 170.0 + h * (r as f32 + 0.5);
                let x0 = *x + c as f32 * 400.0;
                wedges.push(Wedge::nail(pos2(x0, y), pos2(x0 + 380.0, y), 170.0));
            } else {
                let y = 130.0 + h * r as f32;
                let x0 = *x + 85.0 + c as f32 * 190.0;
                wedges.push(Wedge::nail(pos2(x0, y), pos2(x0, y + h * 0.95), 160.0));
            }
        }
        *x += columns as f32 * if horizontal { 400.0 } else { 190.0 } + 50.0;
    };
    let sixties = value / 60;
    units(&mut wedges, &mut x, sixties);
    if sixties > 0 {
        x += 130.0;
    }
    let tens = value % 60 / 10;
    if tens > 0 {
        // Un à trois crochets sur une ligne, au-delà sur deux.
        let (rows, size) = if tens > 3 { (2, 200.0) } else { (1, 300.0) };
        let first = if rows == 2 { 3 } else { tens };
        for i in 0..tens {
            let (r, c) = if i < first { (0, i) } else { (1, i - first) };
            let y = if rows == 2 {
                360.0 + r as f32 * 480.0
            } else {
                600.0
            };
            let at: Vec2 = vec2(x + size * 0.24 + c as f32 * size * 0.85, y);
            wedges.push(Wedge::hook(at.to_pos2(), size));
        }
        x += first as f32 * size * 0.85 + size * 0.35;
    }
    units(&mut wedges, &mut x, value % 10);
    Glyph::new(wedges)
}

pub fn mark_glyph(mark: &Mark) -> Glyph {
    match mark {
        Mark::Sign(s) => data().signs[*s].glyph.clone(),
        Mark::Number { value, horizontal } => number_glyph(*value, *horizontal),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_loads() {
        let d = data();
        assert_eq!(d.signs.len(), 106);
        assert_eq!(d.units.len(), 11);
        assert_eq!(d.lessons.iter().map(|l| l.signs.len()).sum::<usize>(), 106);
        assert!(d.units.iter().all(|u| !u.texts.is_empty()));
        // Une ouverture et un résumé par leçon, ni plus ni moins.
        assert_eq!(Raw::load().lessons.len(), d.lessons.len());
        assert!(d.lessons.iter().all(|l| (1..=3).contains(&l.recap.len())));
    }

    #[test]
    fn readings_are_attested_in_the_osl() {
        for s in &data().signs {
            for r in s.readings() {
                assert!(
                    s.values.iter().any(|v| v == r),
                    "{} ne se lit pas {r}",
                    s.id
                );
            }
        }
    }

    #[test]
    fn the_main_reading_is_taught() {
        for s in &data().signs {
            assert!(s.readings().contains(&s.main_reading()), "{}", s.id);
        }
    }

    #[test]
    fn a_taught_reading_belongs_to_one_sign() {
        let d = data();
        let mut seen: HashMap<&str, &str> = HashMap::new();
        for s in &d.signs {
            for r in s.readings() {
                if let Some(other) = seen.insert(r, &s.id) {
                    panic!("{r} : {other} et {}", s.id);
                }
            }
        }
    }

    #[test]
    fn texts_only_use_signs_already_taught() {
        let d = data();
        for t in &d.texts {
            let last = *d.units[t.unit].lessons.last().unwrap();
            for l in &t.lines {
                let taught = l.phrase.signs().iter().map(|&s| d.signs[s].lesson).max();
                assert!(taught <= Some(last), "{} : {}", t.id, l.phrase.text);
            }
        }
    }

    #[test]
    fn compounds_and_roles() {
        let d = data();
        let find = |t: &str| &d.words.iter().find(|w| w.phrase.text == t).unwrap().phrase;
        let ids = |p: &Phrase| -> Vec<String> {
            p.signs().iter().map(|&s| d.signs[s].id.clone()).collect()
        };
        assert_eq!(ids(find("{d}nanna")), ["AN", "ŠEŠ", "KI"]);
        assert_eq!(ids(find("uri₅{ki}-ma")), ["ŠEŠ", "AB", "KI", "MA"]);
        assert_eq!(ids(find("{d}suen")), ["AN", "EN", "ZU"]);
        let p = find("mu-na-du₃");
        let roles: Vec<Role> = p.pieces.iter().map(|x| x.role).collect();
        assert_eq!(roles, [Role::Phonogram, Role::Phonogram, Role::Logogram]);
        assert_eq!(find("lugal-a-ni").pieces[2].role, Role::Phonogram);
        assert_eq!(find("{d}utu").pieces[0].role, Role::Determinative);
    }

    #[test]
    fn every_piece_is_glossed() {
        let d = data();
        for t in &d.texts {
            for l in &t.lines {
                for p in &l.phrase.pieces {
                    if p.role != Role::Number {
                        assert!(
                            !d.gloss(p).is_empty(),
                            "{} dans {}",
                            p.reading,
                            l.phrase.text
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn glyphs_are_well_formed() {
        for s in &data().signs {
            let g = &s.glyph;
            assert!((1..=18).contains(&g.wedges.len()), "{}", s.id);
            // Quelques signes hauts débordent légèrement du cadratin.
            assert!(g.bounds.min.y >= -200.0, "{}", s.id);
            assert!(g.bounds.max.y <= EM_HEIGHT + 140.0, "{}", s.id);
            for w in &g.wedges {
                assert!(w.length() > 30.0, "{} : empreinte trop courte", s.id);
            }
        }
    }

    #[test]
    fn numbers_have_the_right_wedge_count() {
        assert_eq!(number_glyph(23, false).wedges.len(), 5);
        assert_eq!(number_glyph(59, false).wedges.len(), 14);
        assert_eq!(number_glyph(75, false).wedges.len(), 1 + 1 + 5);
        assert_eq!(number_glyph(6, true).wedges.len(), 6);
    }
}
