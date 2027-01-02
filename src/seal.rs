//! Le sceau de l'élève : une légende qu'il compose avec les signes de ses leçons acquises.

use eframe::egui::{self, Align2, Key, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};
use serde::{Deserialize, Serialize};

use crate::clay::{ClayLine, Ink, Tone};
use crate::data::{Mark, Phrase, Piece, Role, data};
use crate::progress::{GODS, PREFIXES, Save, ScribeName};
use crate::session::{Env, sign_tile, speaker};
use crate::theme::{
    self, Look, body, bold, button, label, link, paragraph, phrase_job, pressed, segmented, title,
    translit_job,
};
use crate::voice::Say;

/// Les sceaux de scribes portent rarement plus de quatre lignes.
pub const MAX_LINES: usize = 4;
/// Au-delà, les signes deviennent illisibles sur le sceau.
pub const MAX_SIGNS: usize = 8;

/// Une lecture gravée, et le ou les signes qui l'écrivent.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Tile {
    pub signs: Vec<String>,
    pub reading: String,
    pub role: Role,
    /// Appartient au même mot que la lecture précédente.
    pub bound: bool,
}

pub type Legend = Vec<Vec<Tile>>;

/// Déterminatif placé avant le mot qu'il classe.
fn leads(role: Role, reading: &str) -> bool {
    role == Role::Determinative
        && !data()
            .signs
            .iter()
            .filter_map(|s| s.det.as_ref())
            .any(|(r, how)| r == reading && how.starts_with("se place après"))
}

/// Lectures enseignées d'un signe, la principale d'abord : lecture, rôle, sens.
fn choices(sign: usize) -> Vec<(String, Role, String)> {
    let s = &data().signs[sign];
    let logs = s
        .logs
        .iter()
        .map(|(r, sense)| (r.clone(), Role::Logogram, sense.clone()));
    let phons = s
        .phons
        .iter()
        .map(|r| (r.clone(), Role::Phonogram, "syllabe".to_owned()));
    let det = s
        .det
        .iter()
        .map(|(r, how)| (r.clone(), Role::Determinative, format!("muet, {how}")));
    let mut all: Vec<_> = logs.chain(phons).chain(det).collect();
    // Tri stable : seule la lecture principale change de place.
    all.sort_by_key(|c| c.0 != s.main_reading() || c.1 == Role::Determinative);
    all
}

impl Tile {
    /// Le signe dans sa lecture principale, à la suite de `before`.
    fn new(sign: usize, before: Option<&Tile>) -> Tile {
        let (reading, role, _) = choices(sign).swap_remove(0);
        Tile {
            signs: vec![data().signs[sign].id.clone()],
            bound: before.is_some_and(|b| role == Role::Phonogram || leads(b.role, &b.reading)),
            reading,
            role,
        }
    }

    fn marks(&self) -> Option<Vec<Mark>> {
        self.signs
            .iter()
            .map(|id| data().sign_by_id(id).map(Mark::Sign))
            .collect()
    }
}

/// Une ligne de la légende, prête à être dessinée et lue.
pub fn phrase(line: &[Tile]) -> Phrase {
    let mut pieces: Vec<Piece> = Vec::new();
    let mut text = String::new();
    for t in line {
        // Un signe disparu de nos données est ignoré plutôt que de tout bloquer.
        let Some(marks) = t.marks() else { continue };
        let first = pieces.is_empty();
        let bound = t.bound && !first;
        let after = t.role == Role::Determinative && !leads(t.role, &t.reading);
        let hyphen = bound && !after && pieces.last().is_some_and(|p| !leads(p.role, &p.reading));
        let space = !bound && !first;
        text += match (hyphen, space) {
            (true, _) => "-",
            (_, true) => " ",
            _ => "",
        };
        if t.role == Role::Determinative {
            text += &format!("{{{}}}", t.reading);
        } else {
            text += &t.reading;
        }
        pieces.push(Piece {
            reading: t.reading.clone(),
            role: t.role,
            marks,
            hyphen,
            space,
        });
    }
    Phrase { text, pieces }
}

/// Découpe une expression connue en lectures. `None` si elle contient un nombre.
fn tiles(phrase: &Phrase) -> Option<Vec<Tile>> {
    phrase
        .pieces
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let signs = p
                .marks
                .iter()
                .map(|m| match m {
                    Mark::Sign(s) => Some(data().signs[*s].id.clone()),
                    Mark::Number { .. } => None,
                })
                .collect::<Option<Vec<_>>>()?;
            Some(Tile {
                signs,
                reading: p.reading.clone(),
                role: p.role,
                bound: i > 0 && !p.space,
            })
        })
        .collect()
}

fn count(line: &[Tile]) -> usize {
    line.iter().map(|t| t.signs.len()).sum()
}

/// Légende débarrassée de ses lignes vides et des signes inconnus.
fn tidy(legend: &Legend) -> Legend {
    legend
        .iter()
        .map(|l| {
            l.iter()
                .filter(|t| t.marks().is_some_and(|m| !m.is_empty()))
                .cloned()
                .collect::<Vec<_>>()
        })
        .filter(|l| !l.is_empty())
        .take(MAX_LINES)
        .collect()
}

/// Ce que l'élève peut écrire : l'expression et son sens.
fn readable(save: &Save, all: impl Iterator<Item = (Phrase, String)>) -> Vec<(Phrase, String)> {
    let signs = save.acquired_signs();
    all.filter(|(p, _)| {
        let own = p.signs();
        !own.is_empty()
            && own.len() <= MAX_SIGNS
            && own.iter().all(|s| signs.contains(s))
            && tiles(p).is_some()
    })
    .collect()
}

/// Mots que les signes acquis permettent d'écrire, les derniers appris d'abord.
fn known_words(save: &Save) -> Vec<(Phrase, String)> {
    let words = data().words.iter().rev();
    readable(save, words.map(|w| (w.phrase.clone(), w.fr.clone())))
}

/// Noms de scribes que les signes acquis permettent d'écrire.
fn known_names(save: &Save) -> Vec<(Phrase, String)> {
    let names = (0..PREFIXES.len()).flat_map(|prefix| {
        (0..GODS.len()).map(move |god| {
            let p = crate::data::parse(&ScribeName { prefix, god }.translit());
            (p, format!("{} {}", PREFIXES[prefix].1, GODS[god].1))
        })
    });
    readable(save, names)
}

/// Sens des mots reconnus dans une ligne.
fn meaning(line: &[Tile]) -> String {
    let mut words: Vec<Vec<Tile>> = Vec::new();
    for t in line {
        match words.last_mut() {
            Some(w) if t.bound => w.push(t.clone()),
            _ => words.push(vec![t.clone()]),
        }
    }
    let whole = phrase(line).text;
    if let Some(w) = data().words.iter().find(|w| w.phrase.text == whole) {
        return w.fr.clone();
    }
    words
        .iter()
        .filter_map(|w| {
            let text = phrase(w).text;
            let known = data().words.iter().find(|k| k.phrase.text == text);
            let sense = known.map(|k| k.fr.clone()).or_else(|| {
                // Un signe seul : son sens, sans les variantes.
                let [t] = w.as_slice() else { return None };
                let s = data().sign_by_id(t.signs.first()?)?;
                let all = &data().signs[s].logs;
                let sense = all.iter().find(|l| l.0 == t.reading)?;
                Some(sense.1.split(';').next()?.trim().to_owned())
            })?;
            Some(format!("{text} « {sense} »"))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Ce qu'on a touché sur le sceau.
#[derive(Clone, Copy, PartialEq)]
enum Hit {
    Line(usize),
    Tile(usize, usize),
}

/// Le champ du sceau et ses lignes. `chosen` : ligne en cours et lecture choisie.
/// `reveal` va de 0 à 1 pendant que le cylindre roule.
fn field(
    ui: &Ui,
    env: &mut Env,
    tablet: Rect,
    lines: &[Phrase],
    chosen: Option<(usize, Option<usize>)>,
    reveal: f32,
) -> Option<Hit> {
    env.clay.tablet(ui.painter(), tablet, 4, Tone::Fresh);
    // Le sceau laisse un champ en creux, bordé d'un filet.
    let field = tablet.shrink2(vec2(26.0, 24.0));
    let edge = field.left() + field.width() * reveal;
    let painter = ui.painter().with_clip_rect(
        ui.clip_rect()
            .intersect(field.expand(3.0).with_max_x(edge + 3.0 * reveal)),
    );
    painter.rect_filled(field, 4, theme::rgb(120, 76, 44).gamma_multiply(0.28));
    painter.rect_stroke(
        field,
        4,
        Stroke::new(1.5, theme::rgb(255, 236, 206).gamma_multiply(0.35)),
        StrokeKind::Outside,
    );
    let n = lines.len().max(1);
    let h = field.height() / n.max(2) as f32;
    let top = field.center().y - h * n as f32 / 2.0;
    let mut hit = None;
    for (i, p) in lines.iter().enumerate() {
        let row = Rect::from_min_size(
            pos2(field.left(), top + i as f32 * h),
            vec2(field.width(), h),
        );
        if i > 0 {
            painter.hline(
                field.x_range(),
                row.top(),
                Stroke::new(1.5, theme::rgb(90, 50, 28).gamma_multiply(0.5)),
            );
        }
        let here = chosen.is_some_and(|c| c.0 == i);
        if here {
            painter.rect_filled(
                row.shrink(2.0),
                4,
                theme::rgb(255, 240, 200).gamma_multiply(0.30),
            );
        }
        let line = ClayLine::fitted(p, h * 0.8, field.width() - 24.0);
        let at = pos2(
            field.center().x - line.width / 2.0,
            row.center().y - line.height / 2.0,
        );
        let picked = chosen.filter(|_| here).and_then(|c| c.1);
        line.paint(&painter, at, |it| {
            if picked == Some(it.piece) {
                Ink::Flat(theme::rgb(28, 62, 140))
            } else {
                Ink::on(Tone::Fresh)
            }
        });
        if chosen.is_none() {
            continue;
        }
        let id = ui.scope_id().with(("ligne du sceau", i));
        let resp = ui
            .interact(row, id, Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Ligne {}", i + 1))
        });
        if p.pieces.is_empty() {
            painter.text(
                row.center(),
                Align2::CENTER_CENTER,
                "ligne vide",
                body(15.0),
                theme::rgb(90, 50, 28),
            );
        }
        if resp.clicked() {
            let q = resp.interact_pointer_pos();
            let tile = line
                .items
                .iter()
                .find(|it| q.is_some_and(|q| line.rect_of(it, at).contains(q)));
            hit = Some(tile.map_or(Hit::Line(i), |it| Hit::Tile(i, it.piece)));
        }
    }
    if reveal < 1.0 {
        let roll = Rect::from_center_size(
            pos2(edge, field.center().y),
            vec2(46.0, field.height() + 26.0),
        );
        crate::screens::cylinder(ui.painter(), roll, true, &env.pal);
    }
    hit
}

/// Empreinte non modifiable, pour l'écran du sceau.
pub fn imprint(ui: &Ui, env: &mut Env, tablet: Rect, lines: &[Phrase], reveal: f32) {
    field(ui, env, tablet, lines, None, reveal);
}

/// Ce que l'élève décide sur l'établi.
pub enum Done {
    /// Il continue.
    No,
    Cancel,
    /// Il grave cette légende.
    Engrave(Legend),
}

/// Ce que montre la palette.
#[derive(Clone, Copy, PartialEq, Debug, Hash)]
enum Shelf {
    Signs,
    Words,
    Names,
}

/// L'établi du graveur.
pub struct Bench {
    lines: Legend,
    line: usize,
    /// Lecture choisie dans la ligne ; on ajoute après elle.
    at: Option<usize>,
    shelf: Shelf,
}

impl Bench {
    /// Repart du sceau actuel, ou d'une ligne vierge.
    pub fn new(legend: &Legend) -> Bench {
        let mut lines = tidy(legend);
        if lines.is_empty() {
            lines.push(Vec::new());
        }
        Bench {
            lines,
            line: 0,
            at: None,
            shelf: Shelf::Signs,
        }
    }

    /// Ajoute des lectures après celle qui est choisie, ou en fin de ligne.
    /// Renvoie faux si la ligne est pleine.
    fn add(&mut self, new: Vec<Tile>) -> bool {
        let line = &mut self.lines[self.line];
        let extra = count(&new);
        if new.is_empty() || count(line) + extra > MAX_SIGNS {
            return false;
        }
        let at = self.at.map_or(line.len(), |k| (k + 1).min(line.len()));
        let n = new.len();
        line.splice(at..at, new);
        // À la fin de la ligne, rien n'est choisi : on continue d'écrire à la suite.
        self.at = (at + n < line.len()).then_some(at + n - 1);
        true
    }

    fn add_sign(&mut self, sign: usize) -> bool {
        let line = &self.lines[self.line];
        let before = match self.at {
            Some(k) => line.get(k),
            None => line.last(),
        };
        let mut tile = Tile::new(sign, before);
        // Un mot connu se forme de lui-même : dub puis sar donnent dub-sar, « scribe ».
        let end = self.at.map_or(line.len(), |k| (k + 1).min(line.len()));
        let start = (0..end).rev().find(|&k| k == 0 || !line[k].bound);
        if let Some(start) = start {
            let mut word = line[start..end].to_vec();
            word.push(Tile {
                bound: true,
                ..tile.clone()
            });
            let text = phrase(&word).text;
            tile.bound |= data().words.iter().any(|w| w.phrase.text == text);
        }
        self.add(vec![tile])
    }

    fn remove(&mut self) {
        let line = &mut self.lines[self.line];
        let Some(k) = self.at.or(line.len().checked_sub(1)) else {
            return;
        };
        if k < line.len() {
            line.remove(k);
        }
        self.at = self.at.and_then(|k| k.checked_sub(1));
    }

    fn shift(&mut self, right: bool) {
        let line = &mut self.lines[self.line];
        let Some(k) = self.at else { return };
        let to = if right {
            Some(k + 1).filter(|t| *t < line.len())
        } else {
            k.checked_sub(1)
        };
        if let Some(to) = to {
            line.swap(k, to);
            self.at = Some(to);
        }
    }

    pub fn show(&mut self, ui: &mut Ui, env: &mut Env) -> Done {
        let pal = env.pal;
        let mut done = Done::No;
        let full = ui.max_rect().shrink2(vec2(28.0, 18.0));
        let head = Rect::from_min_size(full.min, vec2(full.width(), 58.0));
        let mut c = ui.new_child(UiBuilder::new().max_rect(head));
        label(&mut c, "Composer mon sceau", title(38.0), pal.text);
        let mut c = ui.new_child(
            UiBuilder::new()
                .max_rect(head)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        let ready = tidy(&self.lines);
        if !ready.is_empty() && button(&mut c, &pal, "Graver ce sceau", Look::Primary).clicked() {
            done = Done::Engrave(ready);
        }
        if button(&mut c, &pal, "Annuler", Look::Quiet).clicked() {
            done = Done::Cancel;
        }
        let area = full.with_min_y(head.bottom() + 10.0);
        let split = (area.width() * 0.46).clamp(360.0, 470.0);
        let left = area.with_max_x(area.left() + split);
        let right = area.with_min_x(left.right() + 26.0);
        let mut c = ui.new_child(UiBuilder::new().max_rect(left).id_salt("établi"));
        egui::ScrollArea::vertical()
            .id_salt("établi")
            .auto_shrink(false)
            .show(&mut c, |ui| self.work(ui, env));
        let mut c = ui.new_child(UiBuilder::new().max_rect(right).id_salt("casse"));
        self.palette(&mut c, env);

        if ui.memory(|m| m.focused().is_none()) {
            let last = self.lines[self.line].len().checked_sub(1);
            if pressed(ui, Key::Backspace) || pressed(ui, Key::Delete) {
                self.remove();
            } else if pressed(ui, Key::ArrowLeft) {
                self.at = self.at.map(|k| k.saturating_sub(1)).or(last);
            } else if pressed(ui, Key::ArrowRight) {
                self.at = self.at.map(|k| k + 1).filter(|k| Some(*k) <= last);
            }
        }
        done
    }

    /// Le sceau, la lecture choisie et ce que dit la légende.
    fn work(&mut self, ui: &mut Ui, env: &mut Env) {
        let pal = env.pal;
        let width = ui.available_width() - 12.0;
        let phrases: Vec<Phrase> = self.lines.iter().map(|l| phrase(l)).collect();
        let (tablet, _) = ui.allocate_exact_size(vec2(width, 262.0), Sense::hover());
        match field(ui, env, tablet, &phrases, Some((self.line, self.at)), 1.0) {
            Some(Hit::Line(i)) => (self.line, self.at) = (i, None),
            Some(Hit::Tile(i, k)) => {
                let again = (self.line, self.at) == (i, Some(k));
                (self.line, self.at) = (i, (!again).then_some(k));
            }
            None => {}
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 20.0;
            if self.lines.len() < MAX_LINES && link(ui, &pal, "Ajouter une ligne").clicked() {
                self.lines.insert(self.line + 1, Vec::new());
                (self.line, self.at) = (self.line + 1, None);
            }
            if self.lines.len() > 1 && link(ui, &pal, "Retirer cette ligne").clicked() {
                self.lines.remove(self.line);
                (self.line, self.at) = (self.line.min(self.lines.len() - 1), None);
            }
            if !self.lines[self.line].is_empty() && link(ui, &pal, "Effacer un signe").clicked() {
                self.remove();
            }
        });
        ui.add_space(6.0);
        match self.at {
            Some(k) if k < self.lines[self.line].len() => self.chosen(ui, env, k),
            _ => {
                let text = if phrases.iter().all(|p| p.pieces.is_empty()) {
                    "Touchez un signe à droite pour le graver. Un sceau de scribe porte souvent un nom, puis un métier, puis « fils de » suivi du nom du père."
                } else {
                    "Touchez un signe du sceau pour choisir sa lecture ou le déplacer."
                };
                paragraph(ui, text, 16.0, pal.muted, env.eng());
            }
        }
        if phrases.iter().all(|p| p.pieces.is_empty()) {
            return;
        }
        ui.add_space(10.0);
        label(ui, "Ce que dit votre sceau", bold(16.0), pal.gold);
        for (i, (p, l)) in phrases.iter().zip(&self.lines).enumerate() {
            if p.pieces.is_empty() {
                continue;
            }
            ui.horizontal(|ui| {
                speaker(ui, env, ("ligne gravée", i), &Say::Phrase(p.clone()));
                let mut job = phrase_job(p, 24.0, &pal, env.eng());
                job.wrap.max_width = ui.available_width();
                ui.label(job);
            });
            let sense = meaning(l);
            if !sense.is_empty() {
                paragraph(ui, &sense, 15.5, pal.muted, env.eng());
            }
        }
    }

    /// Réglages de la lecture choisie.
    fn chosen(&mut self, ui: &mut Ui, env: &mut Env, k: usize) {
        let pal = env.pal;
        let tile = &mut self.lines[self.line][k];
        // Un groupe de signes n'a qu'une lecture ; un signe seul peut en avoir plusieurs.
        let all = match tile.signs.as_slice() {
            [id] => data().sign_by_id(id).map(choices).unwrap_or_default(),
            _ => Vec::new(),
        };
        let now = all
            .iter()
            .position(|c| c.0 == tile.reading && c.1 == tile.role);
        let names: Vec<String> = all
            .iter()
            .map(|(raw, role, _)| {
                let r = theme::convention(raw, env.eng());
                match role {
                    Role::Determinative => format!("{{{r}}}"),
                    // La même lecture sert de mot et de simple son : on les distingue.
                    Role::Phonogram if all.iter().any(|c| c.0 == *raw && c.1 != *role) => {
                        format!("{r} (son)")
                    }
                    _ => r,
                }
            })
            .collect();
        label(ui, "Lecture de ce signe", bold(16.0), pal.gold);
        if all.is_empty() {
            ui.label(translit_job(&tile.reading, 24.0, pal.text, env.eng()));
        } else {
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            ui.horizontal_wrapped(|ui| {
                // Une valeur hors liste ne sélectionne rien.
                if let Some(i) = segmented(ui, &pal, &names, now.unwrap_or(usize::MAX)) {
                    tile.reading = all[i].0.clone();
                    tile.role = all[i].1;
                }
            });
            if let Some(c) = now.and_then(|i| all.get(i)) {
                let text = format!("{} : {}", c.1.label(), c.2);
                paragraph(ui, &text, 15.5, pal.muted, env.eng());
            }
        }
        if k > 0 {
            ui.checkbox(&mut tile.bound, "Même mot que le signe précédent");
        }
        let last = self.lines[self.line].len() - 1;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 20.0;
            if k > 0 && link(ui, &pal, "Vers la gauche").clicked() {
                self.shift(false);
            }
            if k < last && link(ui, &pal, "Vers la droite").clicked() {
                self.shift(true);
            }
            if link(ui, &pal, "Terminé").clicked() {
                self.at = None;
            }
        });
    }

    /// Signes et mots disponibles.
    fn palette(&mut self, ui: &mut Ui, env: &mut Env) {
        let pal = env.pal;
        let signs = env.save.acquired_signs();
        let full = count(&self.lines[self.line]) >= MAX_SIGNS;
        ui.horizontal(|ui| {
            let tabs = ["Mes signes", "Mots", "Noms de scribe"];
            if let Some(i) = segmented(ui, &pal, &tabs, self.shelf as usize) {
                self.shelf = [Shelf::Signs, Shelf::Words, Shelf::Names][i];
            }
        });
        let text = if full {
            format!("Cette ligne est pleine : {MAX_SIGNS} signes au plus.")
        } else if self.shelf != Shelf::Signs {
            "Ce que vos signes permettent déjà d'écrire.".to_owned()
        } else {
            format!(
                "{} signes, ceux de vos leçons acquises. Chaque leçon acquise en ajoute.",
                signs.len()
            )
        };
        label(ui, text, body(15.5), if full { pal.red } else { pal.muted });
        ui.add_space(4.0);
        egui::ScrollArea::vertical()
            .id_salt(("casse", self.shelf))
            .auto_shrink(false)
            .show(ui, |ui| {
                match self.shelf {
                    Shelf::Signs => self.sign_grid(ui, env, &signs),
                    Shelf::Words => self.word_list(ui, env, known_words(env.save)),
                    Shelf::Names => self.word_list(ui, env, known_names(env.save)),
                }
                ui.add_space(20.0);
            });
    }

    fn sign_grid(&mut self, ui: &mut Ui, env: &mut Env, signs: &[usize]) {
        let pal = env.pal;
        let (size, gap) = (vec2(76.0, 62.0), 10.0);
        let per_row = (((ui.available_width() + gap) / (size.x + gap)) as usize).max(1);
        // Les derniers chapitres d'abord : on vient souvent y prendre un signe nouveau.
        for (u, unit) in data().units.iter().enumerate().rev() {
            let own: Vec<usize> = signs
                .iter()
                .copied()
                .filter(|&s| data().lessons[data().signs[s].lesson].unit == u)
                .collect();
            if own.is_empty() {
                continue;
            }
            label(ui, &unit.title, bold(16.0), pal.gold);
            for row in own.chunks(per_row) {
                let (line, _) = ui
                    .allocate_exact_size(vec2(ui.available_width(), size.y + 24.0), Sense::hover());
                if !ui.is_rect_visible(line) {
                    continue;
                }
                for (i, &s) in row.iter().enumerate() {
                    let sign = &data().signs[s];
                    let at = line.min + vec2(i as f32 * (size.x + gap), 2.0);
                    let rect = Rect::from_min_size(at, size);
                    let id = ui.scope_id().with(("graver", s));
                    let resp = ui
                        .interact(rect, id, Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    resp.widget_info(|| {
                        let name = format!("Graver {}", sign.name);
                        egui::WidgetInfo::labeled(egui::Role::Button, true, name)
                    });
                    let lift = ui.ctx().animate_bool(resp.id, resp.hovered());
                    let r = rect.translate(vec2(0.0, -2.0 * lift));
                    sign_tile(ui, r, s, Tone::Fresh, env);
                    theme::focus_ring(ui, &pal, &resp, r, 10);
                    let job = translit_job(sign.main_reading(), 16.0, pal.text, env.eng());
                    let g = ui.painter().layout_job(job);
                    let under = pos2(rect.center().x - g.size().x / 2.0, rect.bottom() + 1.0);
                    ui.painter().galley(under, g, pal.text);
                    if let Some(sense) = sign.main_sense() {
                        resp.clone().on_hover_text(sense);
                    }
                    if resp.clicked() && self.add_sign(s) && env.save.settings.auto_voice {
                        env.say(5, &crate::exercise::sign_sound(s));
                    }
                }
            }
            ui.add_space(6.0);
        }
    }

    fn word_list(&mut self, ui: &mut Ui, env: &mut Env, list: Vec<(Phrase, String)>) {
        let pal = env.pal;
        if list.is_empty() {
            let text = "Rien encore : il faudra quelques leçons acquises de plus.";
            paragraph(ui, text, 16.0, pal.muted, env.eng());
        }
        for (p, fr) in list {
            let (rect, resp) =
                ui.allocate_exact_size(vec2(ui.available_width(), 50.0), Sense::click());
            if !ui.is_rect_visible(rect) {
                continue;
            }
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            resp.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Graver {}", p.text))
            });
            if resp.hovered() {
                ui.painter().rect_filled(rect, 8, pal.panel);
            }
            theme::focus_ring(ui, &pal, &resp, rect, 8);
            let line = ClayLine::fitted(&p, 32.0, 132.0);
            line.paint(
                ui.painter(),
                pos2(rect.left() + 8.0, rect.center().y - line.height / 2.0),
                |it| Ink::Flat(pal.role(p.pieces[it.piece].role)),
            );
            let x = rect.left() + 152.0;
            let g = ui
                .painter()
                .layout_job(phrase_job(&p, 18.0, &pal, env.eng()));
            ui.painter().galley(pos2(x, rect.top() + 3.0), g, pal.text);
            let room = Rect::from_min_max(pos2(x, rect.top()), rect.max);
            ui.painter()
                .with_clip_rect(room.intersect(ui.clip_rect()))
                .text(
                    pos2(x, rect.bottom() - 5.0),
                    Align2::LEFT_BOTTOM,
                    theme::convention(&fr, env.eng()),
                    body(14.0),
                    pal.muted,
                );
            if resp.clicked()
                && let Some(t) = tiles(&p)
                && self.add(t)
                && env.save.settings.auto_voice
            {
                env.say(5, &Say::Phrase(p));
            }
        }
    }
}

/// Place le bouton du sceau à côté d'un conseil.
pub fn invitation(ui: &mut Ui, env: &Env) -> bool {
    let pal = env.pal;
    let n = env.save.acquired_signs().len();
    if n == 0 {
        label(
            ui,
            "Dès votre première leçon acquise, vous pourrez composer vous-même votre sceau avec vos signes.",
            body(16.5),
            pal.muted,
        );
        return false;
    }
    let name = if env.save.legend.is_empty() {
        "Composer mon sceau"
    } else {
        "Modifier mon sceau"
    };
    ui.horizontal(|ui| {
        let clicked = button(ui, &pal, name, Look::Primary).clicked();
        ui.add_space(8.0);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
        ui.painter().text(
            r.left_center(),
            Align2::LEFT_CENTER,
            format!("{n} signes acquis à votre disposition. Chaque leçon acquise en ajoute."),
            body(16.5),
            pal.muted,
        );
        clicked
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progress::today;

    fn id(s: &str) -> usize {
        data().sign_by_id(s).unwrap()
    }

    /// Élève ayant acquis les `n` premières leçons.
    fn pupil(n: usize) -> Save {
        let mut s = Save::default();
        for l in 0..n {
            s.logs.entry(l).or_default().earlier = true;
        }
        s
    }

    #[test]
    fn known_words_survive_the_round_trip() {
        // Découpés puis recomposés, tous nos mots gardent leur écriture et leurs rôles.
        for w in &data().words {
            let Some(t) = tiles(&w.phrase) else { continue };
            let back = phrase(&t);
            assert_eq!(back.text, w.phrase.text);
            for (a, b) in back.pieces.iter().zip(&w.phrase.pieces) {
                assert_eq!(
                    (a.hyphen, a.space, a.role, &a.marks),
                    (b.hyphen, b.space, b.role, &b.marks),
                    "{}",
                    w.phrase.text
                );
            }
        }
    }

    #[test]
    fn only_acquired_signs_can_be_engraved() {
        assert!(pupil(0).acquired_signs().is_empty() && known_words(&pupil(0)).is_empty());
        let mut s = pupil(2);
        let before = s.acquired_signs();
        assert!(before.contains(&id("AN")) && !before.contains(&id("LUGAL")));
        // Une leçon commencée mais pas encore acquise n'apporte rien.
        s.log_lesson(2, today());
        assert_eq!(s.acquired_signs(), before);
        for n in 1..data().lessons.len() {
            let s = pupil(n);
            let signs = s.acquired_signs();
            for (p, _) in known_words(&s).into_iter().chain(known_names(&s)) {
                assert!(p.signs().iter().all(|x| signs.contains(x)), "{}", p.text);
            }
        }
    }

    #[test]
    fn composing_reads_like_sumerian() {
        let mut b = Bench::new(&Vec::new());
        // ur, puis le déterminatif divin et Utu.
        for s in ["UR", "AN", "UD"] {
            assert!(b.add_sign(id(s)));
        }
        let set = |t: &mut Tile, r: &str, role| (t.reading, t.role) = (r.to_owned(), role);
        set(&mut b.lines[0][1], "d", Role::Determinative);
        b.lines[0][1].bound = true;
        set(&mut b.lines[0][2], "utu", Role::Logogram);
        b.lines[0][2].bound = true;
        assert_eq!(phrase(&b.lines[0]).text, "ur-{d}utu");
        // La ligne a une limite, et l'effacement part de la fin.
        while b.add_sign(id("A")) {}
        assert_eq!(count(&b.lines[0]), MAX_SIGNS);
        b.remove();
        assert_eq!(count(&b.lines[0]), MAX_SIGNS - 1);
    }

    #[test]
    fn known_words_bind_by_themselves() {
        let mut b = Bench::new(&Vec::new());
        for s in ["TUR", "DUB", "SAR"] {
            b.add_sign(id(s));
        }
        assert_eq!(phrase(&b.lines[0]).text, "dumu dub-sar");
        assert!(meaning(&b.lines[0]).contains("dub-sar « scribe"));
    }

    #[test]
    fn selection_drives_insertion_and_moves() {
        let mut b = Bench::new(&Vec::new());
        for s in ["LUGAL", "AN"] {
            b.add_sign(id(s));
        }
        b.at = Some(0);
        b.add_sign(id("KI"));
        let order =
            |b: &Bench| -> Vec<String> { b.lines[0].iter().map(|t| t.signs[0].clone()).collect() };
        assert_eq!(order(&b), ["LUGAL", "KI", "AN"]);
        assert_eq!(b.at, Some(1));
        b.shift(false);
        assert_eq!(order(&b), ["KI", "LUGAL", "AN"]);
        b.shift(false);
        assert_eq!(b.at, Some(0));
        b.remove();
        assert_eq!(order(&b), ["LUGAL", "AN"]);
    }

    #[test]
    fn legend_is_kept_and_unknown_signs_are_harmless() {
        let mut s = pupil(6);
        let word = tiles(&crate::data::parse("lugal-a-ni")).unwrap();
        s.legend = vec![word.clone(), Vec::new()];
        let back: Save = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.legend, s.legend);
        assert_eq!(tidy(&back.legend), [word]);
        let ghost = Tile {
            signs: vec!["PERDU".to_owned()],
            reading: "x".to_owned(),
            role: Role::Logogram,
            bound: false,
        };
        assert!(phrase(std::slice::from_ref(&ghost)).pieces.is_empty());
        assert!(tidy(&vec![vec![ghost]]).is_empty());
    }
}
