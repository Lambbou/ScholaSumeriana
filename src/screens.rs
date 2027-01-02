//! Écrans hors séance : révision, signes, lectures, atelier, sceau personnel.

use chrono::{Datelike, Days};
use eframe::egui::{
    self, Align2, Color32, Mesh, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2,
    vec2,
};

use crate::app::Action;
use crate::clay::{self, ClayLine, Ink, Tone};
use crate::data::{Phrase, Wedge, data};
use crate::progress::{Appearance, GODS, PREFIXES, RANKS, SEALS, today};
use crate::seal::{self, Bench, Done};
use crate::session::{
    Env, Kind, centered, listen_to_text, phrase_label, piece_bubble, sign_tile, sign_values,
    speaker, speaker_at, text_tablet, writing,
};
use crate::theme::{
    self, Icon, Look, Palette, body, bold, button, icon, label, link, paragraph, segmented, title,
    translit_job,
};
use crate::trace::{self, Level};
use crate::tracing::{self, TraceState};
use crate::voice::Say;

fn page_title(ui: &mut Ui, pal: &Palette, s: &str) {
    ui.add_space(22.0);
    label(ui, s, title(42.0), pal.text);
}

// ───────────────────────── Révision ─────────────────────────

pub fn review(ui: &mut Ui, env: &mut Env) -> Action {
    let pal = env.pal;
    let mut action = Action::None;
    let due = env.save.due(today());
    let known = env.save.cards.len();
    egui::ScrollArea::vertical().id_salt("revision")
        .auto_shrink(false)
        .show(ui, |ui| {
            let width = (ui.available_width() - 56.0).min(1000.0);
            centered(ui, width, |ui| {
                page_title(ui, &pal, "Révision");
                if known == 0 {
                    paragraph(
                        ui,
                        "Rien à réviser pour l'instant. Les signes de votre première leçon reviendront ici dès demain.",
                        18.0,
                        pal.muted,
                        env.eng(),
                    );
                    ui.add_space(12.0);
                    if button(ui, &pal, "Aller à la première leçon", Look::Primary).clicked() {
                        action = Action::Start(Kind::Lesson(0));
                    }
                    return;
                }
                let intro = match due.len() {
                    0 => "Tout est frais dans votre mémoire. Les signes reviennent d'eux-mêmes au bon moment ; vous pouvez aussi reprendre les plus fragiles.".to_owned(),
                    1 => "Un signe commence à s'effacer. Ravivez-le.".to_owned(),
                    n => format!("{n} signes commencent à s'effacer. Ravivez-les, douze au plus par séance."),
                };
                paragraph(ui, &intro, 18.0, pal.muted, env.eng());
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if !due.is_empty() && button(ui, &pal, "Réviser", Look::Primary).clicked() {
                        action = Action::Start(Kind::Review);
                    }
                    if button(ui, &pal, "Revoir les plus fragiles", Look::Quiet).clicked() {
                        action = Action::Start(Kind::Practice);
                    }
                });
                let again = env.save.follow_ups(today());
                if !again.is_empty() {
                    ui.add_space(20.0);
                    label(ui, "Leçons à consolider", bold(16.0), pal.gold);
                    label(
                        ui,
                        "Acquises en trois jours, elles gagnent à être reprises une fois par semaine, deux semaines de suite.",
                        body(16.5),
                        pal.muted,
                    );
                    for l in again {
                        let lesson = &data().lessons[l];
                        ui.horizontal(|ui| {
                            if button(ui, &pal, "Reprendre", Look::Quiet).clicked() {
                                action = Action::Start(Kind::Lesson(l));
                            }
                            label(
                                ui,
                                format!(
                                    "{} · chapitre {}, leçon {}",
                                    lesson.title,
                                    lesson.unit + 1,
                                    lesson.rank + 1
                                ),
                                body(18.0),
                                pal.text,
                            );
                        });
                    }
                }
                ui.add_space(22.0);
                let show = if due.is_empty() { env.save.weakest() } else { due };
                label(
                    ui,
                    if env.save.due(today()).is_empty() { "Du plus fragile au plus solide" } else { "À raviver" },
                    bold(16.0),
                    pal.gold,
                );
                if let Some(s) = grid(ui, env, &show, None) {
                    action = Action::Sign(s);
                }
                ui.add_space(30.0);
            });
        });
    action
}

/// Grille de signes ; les inconnus sont en argile terne.
fn grid(ui: &mut Ui, env: &mut Env, signs: &[usize], current: Option<usize>) -> Option<usize> {
    let pal = env.pal;
    let gap = 12.0;
    // Un chapitre compte neuf signes : on évite d'en laisser un seul à la ligne.
    let nine = (ui.available_width() + gap) / 9.0 - gap;
    let tile = vec2(if nine >= 88.0 { nine.min(104.0) } else { 100.0 }, 84.0);
    let per_row = (((ui.available_width() + gap + 0.5) / (tile.x + gap)).floor() as usize).max(1);
    let mut picked = None;
    for row in signs.chunks(per_row) {
        let (line, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), tile.y + 30.0), Sense::hover());
        if !ui.is_rect_visible(line) {
            continue;
        }
        for (i, &s) in row.iter().enumerate() {
            let sign = &data().signs[s];
            let rect = Rect::from_min_size(line.min + vec2(i as f32 * (tile.x + gap), 4.0), tile);
            let resp = ui.interact(rect, ui.scope_id().with(("signe", s)), Sense::click());
            resp.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Signe {}", sign.name))
            });
            let hover = ui.ctx().animate_bool(resp.id, resp.hovered());
            let strength = env.save.card(s).map(|c| c.strength());
            let known = strength.is_some();
            let tone = if known { Tone::Fresh } else { Tone::Dull };
            sign_tile(ui, rect.translate(vec2(0.0, -2.0 * hover)), s, tone, env);
            if current == Some(s) {
                ui.painter().rect_stroke(
                    rect.expand(3.0),
                    16,
                    Stroke::new(2.5, pal.gold),
                    StrokeKind::Outside,
                );
            }
            theme::focus_ring(ui, &pal, &resp, rect, 14);
            let g = ui.painter().layout_job(translit_job(
                sign.main_reading(),
                17.0,
                if known { pal.text } else { pal.muted },
                env.eng(),
            ));
            let y = rect.bottom() + 12.0;
            let total = g.size().x + if known { 46.0 } else { 0.0 };
            let x = rect.center().x - total / 2.0;
            let gx = g.size().x;
            ui.painter()
                .galley(pos2(x, y - g.size().y / 2.0), g, pal.text);
            if let Some(n) = strength {
                strength_dots(ui.painter(), &pal, pos2(x + gx + 10.0, y + 1.0), n);
            }
            if resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                picked = Some(s);
            }
        }
    }
    picked
}

fn strength_dots(painter: &egui::Painter, pal: &Palette, at: Pos2, n: u8) {
    for i in 0..5u8 {
        let c = at + vec2(i as f32 * 8.0, 0.0);
        if i < n {
            painter.circle_filled(c, 2.8, pal.gold);
        } else {
            painter.circle_stroke(c, 2.4, Stroke::new(1.0, pal.muted));
        }
    }
}

// ───────────────────────── Signes ─────────────────────────

#[derive(Default)]
pub struct Signs {
    query: String,
    current: Option<usize>,
    since: f64,
    restart: bool,
}

/// Forme simplifiée pour la recherche : sans accents savants ni indices.
fn plain(s: &str) -> String {
    s.to_lowercase()
        .replace("sz", "s")
        .replace("sh", "s")
        .replace('œ', "oe")
        .replace('j', "g")
        .chars()
        .filter_map(|c| match c {
            'š' => Some('s'),
            'ĝ' | 'ŋ' => Some('g'),
            'ḫ' => Some('h'),
            'é' | 'è' | 'ê' => Some('e'),
            'à' | 'â' => Some('a'),
            'î' | 'ï' => Some('i'),
            'ô' => Some('o'),
            'û' | 'ù' => Some('u'),
            'ç' => Some('c'),
            '₀'..='₉' | '0'..='9' => None,
            c => Some(c),
        })
        .collect()
}

pub fn search(query: &str) -> Vec<usize> {
    let q = plain(query.trim());
    let mut hits: Vec<(u8, usize)> = data()
        .signs
        .iter()
        .enumerate()
        .filter_map(|(i, s)| {
            if q.is_empty() {
                return Some((0, i));
            }
            let readings = s.readings();
            let score = if readings.iter().any(|r| plain(r) == q) {
                0
            } else if readings.iter().any(|r| plain(r).starts_with(&q))
                || plain(&s.name).contains(&q)
            {
                1
            } else if s.logs.iter().any(|l| plain(&l.1).contains(&q)) {
                2
            } else if q.chars().count() > 1 && s.values.iter().any(|v| plain(v) == q) {
                3
            } else {
                return None;
            };
            Some((score, i))
        })
        .collect();
    hits.sort();
    hits.into_iter().map(|h| h.1).collect()
}

impl Signs {
    pub fn open(&mut self, sign: usize) {
        self.current = Some(sign);
        self.restart = true;
    }

    pub fn show(&mut self, ui: &mut Ui, env: &mut Env) -> Action {
        let pal = env.pal;
        let mut action = Action::None;
        if self.restart {
            self.since = ui.input(|i| i.time);
            self.restart = false;
        }
        if let Some(s) = self.current {
            egui::Panel::right("fiche")
                .exact_size((ui.available_width() * 0.42).clamp(320.0, 430.0))
                .resizable(false)
                .show_separator_line(false)
                .frame(
                    egui::Frame::new()
                        .fill(pal.panel)
                        .inner_margin(egui::Margin::symmetric(24, 18)),
                )
                .show(ui, |ui| self.sheet(ui, s, env, &mut action));
        }
        egui::ScrollArea::vertical().id_salt("signes")
            .auto_shrink(false)
            .show(ui, |ui| {
                let width = (ui.available_width() - 56.0).min(1000.0);
                centered(ui, width, |ui| {
                    page_title(ui, &pal, "Les signes");
                    label(
                        ui,
                        format!(
                            "{} appris sur {}. Tous peuvent être consultés.",
                            env.save.cards.len(),
                            data().signs.len()
                        ),
                        body(17.0),
                        pal.muted,
                    );
                    ui.add_space(6.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.query)
                            .font(body(18.0))
                            .margin(vec2(12.0, 8.0))
                            .desired_width(360.0)
                            .hint_text("Chercher une lecture ou un sens"),
                    );
                    if link(ui, &pal, "Guide de prononciation").clicked() {
                        action = Action::Sounds;
                    }
                    ui.add_space(8.0);
                    let hits = search(&self.query);
                    let mut picked = None;
                    if hits.is_empty() {
                        label(
                            ui,
                            "Aucun signe ne correspond. Essayez une lecture comme « lugal » ou un sens comme « eau ».",
                            body(17.0),
                            pal.muted,
                        );
                    } else if self.query.trim().is_empty() {
                        for u in &data().units {
                            ui.add_space(8.0);
                            label(ui, &u.title, title(25.0), pal.text);
                            let own: Vec<usize> = u
                                .lessons
                                .iter()
                                .flat_map(|&l| data().lessons[l].signs.iter().copied())
                                .collect();
                            picked = picked.or(grid(ui, env, &own, self.current));
                        }
                    } else {
                        picked = grid(ui, env, &hits, self.current);
                    }
                    if let Some(s) = picked {
                        self.open(s);
                    }
                    ui.add_space(30.0);
                });
            });
        action
    }

    /// Fiche détaillée d'un signe.
    fn sheet(&mut self, ui: &mut Ui, sign: usize, env: &mut Env, action: &mut Action) {
        let pal = env.pal;
        let s = &data().signs[sign];
        let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
        ui.painter().text(
            head.left_center(),
            Align2::LEFT_CENTER,
            theme::convention(&s.name, env.eng()),
            title(34.0),
            pal.text,
        );
        let x = Rect::from_center_size(head.right_center() - vec2(14.0, 0.0), Vec2::splat(32.0));
        let close = ui
            .interact(x, ui.scope_id().with("fermer-fiche"), Sense::click())
            .on_hover_text("Fermer la fiche")
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        close
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Fermer la fiche"));
        icon(ui.painter(), Icon::Close, x.center(), 8.0, pal.muted);
        if close.clicked() {
            self.current = None;
        }
        egui::ScrollArea::vertical()
            .id_salt("fiche")
            .show(ui, |ui| {
                let (area, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 218.0), Sense::hover());
                let tablet = tracing::tablet_rect(area.shrink(8.0), &s.glyph);
                writing(ui, tablet, sign, self.since, env);
                if ui
                    .interact(tablet, ui.scope_id().with("rejouer"), Sense::click())
                    .on_hover_text("Revoir le tracé")
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    self.since = ui.input(|i| i.time);
                }
                ui.horizontal(|ui| {
                    if button(ui, &pal, "Tracer", Look::Quiet).clicked() {
                        *action = Action::Trace(sign);
                    }
                    if let Some(c) = env.save.card(sign) {
                        let (r, _) = ui.allocate_exact_size(vec2(150.0, 46.0), Sense::hover());
                        strength_dots(
                            ui.painter(),
                            &pal,
                            r.left_center() + vec2(8.0, -9.0),
                            c.strength(),
                        );
                        ui.painter().text(
                            r.left_center() + vec2(4.0, 11.0),
                            Align2::LEFT_CENTER,
                            format!("{} justes, {} fautes", c.right, c.wrong),
                            body(15.0),
                            pal.muted,
                        );
                    }
                });
                ui.add_space(6.0);
                sign_values(ui, sign, env);
                ui.add_space(6.0);
                paragraph(ui, &s.story, 17.0, pal.text, env.eng());

                let words: Vec<usize> = (0..data().words.len())
                    .filter(|&w| data().words[w].phrase.signs().contains(&sign))
                    .take(8)
                    .collect();
                if !words.is_empty() {
                    ui.add_space(10.0);
                    label(ui, "Dans les mots", bold(16.0), pal.gold);
                    for w in words {
                        let w = &data().words[w];
                        word_row(ui, &w.phrase, &w.fr, env);
                    }
                }
                if !s.similar.is_empty() {
                    ui.add_space(10.0);
                    label(ui, "À ne pas confondre avec", bold(16.0), pal.gold);
                    if let Some(o) = grid(ui, env, &s.similar, None) {
                        self.open(o);
                    }
                }
                ui.add_space(10.0);
                label(
                    ui,
                    "Toutes les valeurs (Oracc Sign List)",
                    bold(16.0),
                    pal.gold,
                );
                paragraph(ui, &s.values.join(", "), 14.5, pal.muted, env.eng());
                let code = s.char.chars().next().map_or(0, |c| c as u32);
                label(
                    ui,
                    format!(
                        "Unicode U+{code:X} · {} clous · chapitre {}",
                        s.glyph.wedges.len(),
                        data().lessons[s.lesson].unit + 1
                    ),
                    body(14.5),
                    pal.muted,
                );
                ui.add_space(16.0);
            });
    }
}

pub fn word_row(ui: &mut Ui, phrase: &Phrase, fr: &str, env: &mut Env) {
    let pal = env.pal;
    let line = ClayLine::fitted(phrase, 34.0, 130.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
    line.paint(
        ui.painter(),
        pos2(rect.left(), rect.center().y - line.height / 2.0),
        |it| Ink::Flat(pal.role(phrase.pieces[it.piece].role)),
    );
    let mut c = ui.new_child(UiBuilder::new().max_rect(rect.with_min_x(rect.left() + 142.0)));
    c.spacing_mut().item_spacing.y = 0.0;
    phrase_label(&mut c, phrase, 18.0, env);
    let g = c
        .painter()
        .layout(fr.to_owned(), body(14.5), pal.muted, c.available_width());
    let at = c.cursor().min;
    c.painter().galley(at, g, pal.muted);
    let button = Rect::from_center_size(
        pos2(
            rect.right().min(rect.left() + 520.0) - 20.0,
            rect.center().y,
        ),
        Vec2::splat(34.0),
    );
    speaker_at(ui, button, env, &phrase.text, &Say::Phrase(phrase.clone()));
}

// ───────────────────────── Lectures ─────────────────────────

pub struct Reader {
    current: Option<usize>,
    translit: bool,
    french: bool,
}

impl Default for Reader {
    fn default() -> Self {
        Reader {
            current: None,
            translit: true,
            french: true,
        }
    }
}

impl Reader {
    pub fn open(&mut self, text: usize) {
        self.current = Some(text);
    }

    pub fn show(&mut self, ui: &mut Ui, env: &mut Env) -> Action {
        match self.current {
            Some(t) => self.read(ui, t, env),
            None => self.list(ui, env),
        }
    }

    fn list(&mut self, ui: &mut Ui, env: &mut Env) -> Action {
        let pal = env.pal;
        let mut action = Action::None;
        egui::ScrollArea::vertical()
            .id_salt("lectures")
            .auto_shrink(false)
            .show(ui, |ui| {
                let width = (ui.available_width() - 56.0).min(1000.0);
                centered(ui, width, |ui| {
                    page_title(ui, &pal, "Salle de lecture");
                    label(
                        ui,
                        format!(
                            "{} textes déchiffrés sur {}. Sauf le premier, tous sont authentiques.",
                            env.save.texts.len(),
                            data().texts.len()
                        ),
                        body(17.0),
                        pal.muted,
                    );
                    ui.add_space(12.0);
                    for (i, t) in data().texts.iter().enumerate() {
                        let open = env.save.text_open(i);
                        let read = env.save.texts.get(&t.id).copied();
                        let (rect, resp) = ui.allocate_exact_size(
                            vec2(ui.available_width(), 74.0),
                            if open { Sense::click() } else { Sense::hover() },
                        );
                        resp.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::Button, open, &t.title)
                        });
                        let hover = ui.ctx().animate_bool(resp.id, open && resp.hovered());
                        ui.painter().rect_filled(
                            rect,
                            12,
                            theme::blend(pal.panel, pal.raised, hover),
                        );
                        theme::focus_ring(ui, &pal, &resp, rect, 12);
                        let c = pos2(rect.left() + 38.0, rect.center().y);
                        if open {
                            let line = ClayLine::fitted(&t.lines[0].phrase, 40.0, 150.0);
                            line.paint(
                                ui.painter(),
                                pos2(rect.left() + 22.0, c.y - line.height / 2.0),
                                |_| Ink::Flat(pal.gold),
                            );
                        } else {
                            icon(ui.painter(), Icon::Lock, c, 9.0, pal.muted);
                        }
                        let x = rect.left() + 196.0;
                        ui.painter().text(
                            pos2(x, c.y - 11.0),
                            Align2::LEFT_CENTER,
                            &t.title,
                            title(24.0),
                            if open { pal.text } else { pal.muted },
                        );
                        ui.painter().text(
                            pos2(x, c.y + 15.0),
                            Align2::LEFT_CENTER,
                            format!("Chapitre {} · {} · {}", t.unit + 1, t.kind, t.source),
                            body(15.5),
                            pal.muted,
                        );
                        if let Some(n) = read {
                            theme::stars(
                                ui.painter(),
                                &pal,
                                pos2(rect.right() - 54.0, c.y),
                                8.0,
                                n,
                            );
                        }
                        if open && read.is_none() {
                            ui.painter().text(
                                pos2(rect.right() - 22.0, c.y),
                                Align2::RIGHT_CENTER,
                                "À déchiffrer",
                                bold(16.0),
                                pal.gold,
                            );
                        }
                        if resp
                            .on_hover_cursor(if open {
                                egui::CursorIcon::PointingHand
                            } else {
                                egui::CursorIcon::Default
                            })
                            .clicked()
                        {
                            if read.is_some() {
                                self.open(i);
                            } else {
                                action = Action::Start(Kind::Text(i));
                            }
                        }
                    }
                    ui.add_space(30.0);
                });
            });
        action
    }

    fn read(&mut self, ui: &mut Ui, text: usize, env: &mut Env) -> Action {
        let pal = env.pal;
        let t = &data().texts[text];
        let mut action = Action::None;
        let full = ui.available_rect_before_wrap();
        let head =
            Rect::from_min_size(full.min + vec2(28.0, 14.0), vec2(full.width() - 56.0, 88.0));
        let mut c = ui.new_child(UiBuilder::new().max_rect(head));
        c.spacing_mut().item_spacing.y = 0.0;
        c.horizontal(|ui| {
            if link(ui, &pal, "Toutes les lectures").clicked() {
                self.current = None;
            }
            label(
                ui,
                format!("{} · {}", t.kind, t.source),
                body(15.5),
                pal.muted,
            );
        });
        label(&mut c, &t.title, title(38.0), pal.text);
        let area = Rect::from_min_max(
            pos2(full.left() + 20.0, head.bottom() + 6.0),
            full.max - vec2(20.0, 16.0),
        );
        let (left, right) = area.split_left_right_at_fraction(0.5);
        if let Some((line, piece, at)) = text_tablet(ui, left.shrink(6.0), text, None, env) {
            piece_bubble(ui, &t.lines[line].phrase, piece, at, env);
        }
        let mut c = ui.new_child(
            UiBuilder::new().max_rect(right.with_min_x(right.left() + 22.0).shrink(6.0)),
        );
        let ui = &mut c;
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.translit, "Translittération");
            ui.checkbox(&mut self.french, "Traduction");
        });
        egui::ScrollArea::vertical()
            .id_salt("lecture")
            .auto_shrink(false)
            .max_height(ui.available_height() - 64.0)
            .show(ui, |ui| {
                for (i, l) in t.lines.iter().enumerate() {
                    ui.horizontal_top(|ui| {
                        ui.add_sized(
                            vec2(24.0, 24.0),
                            egui::Label::new(
                                egui::RichText::new((i + 1).to_string())
                                    .font(bold(15.0))
                                    .color(pal.muted),
                            ),
                        );
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            if self.translit {
                                ui.horizontal(|ui| {
                                    speaker(ui, env, i, &Say::Phrase(l.phrase.clone()));
                                    phrase_label(ui, &l.phrase, 22.0, env);
                                });
                            }
                            if self.french {
                                paragraph(ui, &l.fr, 17.0, pal.text, env.eng());
                                if let Some(n) = &l.note {
                                    paragraph(ui, n, 15.0, pal.muted, env.eng());
                                }
                            }
                            if !self.translit && !self.french {
                                label(ui, "…", body(17.0), pal.muted);
                            }
                        });
                    });
                    ui.add_space(4.0);
                }
                if self.french {
                    ui.separator();
                    paragraph(ui, &format!("« {} »", t.full), 18.5, pal.text, env.eng());
                }
                paragraph(ui, &t.context, 16.0, pal.muted, env.eng());
                legend(ui, &pal);
            });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            listen_to_text(ui, text, env);
            if button(ui, &pal, "Redéchiffrer", Look::Quiet).clicked() {
                action = Action::Start(Kind::Text(text));
            }
        });
        action
    }
}

/// Rappel du code des couleurs.
fn legend(ui: &mut Ui, pal: &Palette) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        for (c, s) in [
            (pal.log, "logogramme"),
            (pal.phon, "phonogramme"),
            (pal.det, "déterminatif"),
        ] {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
            ui.painter().circle_filled(r.center(), 5.0, c);
            label(ui, s, body(15.0), pal.muted);
        }
    });
}

// ───────────────────────── Atelier ─────────────────────────

pub struct Workshop {
    free: bool,
    level: Level,
    sign: usize,
    state: Option<TraceState>,
    /// Précision et étoiles du dernier signe achevé.
    result: Option<(f32, u8)>,
    drawn: Vec<Wedge>,
    press: Option<Pos2>,
    /// La bande doit montrer le signe choisi ailleurs.
    reveal: bool,
}

impl Default for Workshop {
    fn default() -> Self {
        Workshop {
            free: false,
            level: Level::Guided,
            sign: 0,
            state: None,
            result: None,
            drawn: Vec::new(),
            press: None,
            reveal: false,
        }
    }
}

impl Workshop {
    pub fn pick(&mut self, sign: usize) {
        self.free = false;
        self.sign = sign;
        self.state = None;
        self.result = None;
        self.reveal = true;
    }

    pub fn show(&mut self, ui: &mut Ui, env: &mut Env) -> Action {
        let pal = env.pal;
        let full = ui.available_rect_before_wrap().shrink2(vec2(28.0, 0.0));
        let mut c = ui.new_child(UiBuilder::new().max_rect(full));
        let ui = &mut c;
        page_title(ui, &pal, "L'atelier");
        if let Some(i) = segmented(
            ui,
            &pal,
            &["Tracer un signe", "Argile libre"],
            usize::from(self.free),
        ) {
            self.free = i == 1;
        }
        ui.add_space(6.0);
        if self.free {
            self.free_clay(ui, full, env)
        } else {
            self.exercise(ui, full, env)
        }
    }

    fn exercise(&mut self, ui: &mut Ui, full: Rect, env: &mut Env) -> Action {
        let pal = env.pal;
        let s = &data().signs[self.sign];
        let levels = [Level::Guided, Level::Faint, Level::Memory];
        ui.horizontal(|ui| {
            let mut job = theme::gloss_job(
                s.main_reading(),
                s.main_sense().unwrap_or("syllabe"),
                28.0,
                pal.log,
                pal.text,
                env.eng(),
            );
            job.wrap.max_width = (full.width() - 370.0).max(200.0);
            ui.label(job);
            speaker(ui, env, "atelier", &crate::exercise::sign_sound(self.sign));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let at = levels.iter().position(|l| *l == self.level).unwrap_or(0);
                if let Some(i) = segmented(ui, &pal, &levels.map(Level::label), at) {
                    self.level = levels[i];
                    self.state = None;
                    self.result = None;
                }
            });
        });
        let top = ui.min_rect().bottom() + 8.0;
        let strip_h = 104.0;
        let board = Rect::from_min_max(
            pos2(full.left(), top),
            pos2(full.right(), full.bottom() - strip_h - 84.0),
        );
        let tablet = tracing::tablet_rect(board, &s.glyph);
        let calm = env.calm();
        let level = self.level;
        let sign = self.sign;
        let st = self
            .state
            .get_or_insert_with(|| TraceState::new(sign, level));
        let before = st.count().0;
        if self.result.is_none() {
            if tracing::canvas(ui, tablet, st, env.clay, &pal, calm) {
                self.result = Some((st.precision(), st.stars()));
                let what = crate::exercise::sign_sound(sign);
                if env.save.settings.auto_voice && env.save.settings.voice {
                    env.voice.say(4, &what);
                }
                env.save.traced(sign, st.precision());
            }
        } else {
            env.clay
                .tablet(ui.painter(), tablet, sign as u32, Tone::Fresh);
            clay::glyph(
                ui.painter(),
                &s.glyph,
                tracing::placement(&s.glyph, tablet),
                Ink::on(Tone::Fresh),
            );
        }
        env.save.wedges += (st.count().0 - before) as u64;
        let mut foot = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(
            pos2(full.left(), board.bottom() + 10.0),
            vec2(full.width(), 60.0),
        )));
        if let Some((precision, stars)) = self.result {
            foot.horizontal(|ui| {
                ui.add_space(((full.width() - 560.0) / 2.0).max(0.0));
                let (r, _) = ui.allocate_exact_size(vec2(100.0, 46.0), Sense::hover());
                theme::stars(ui.painter(), &pal, r.center(), 12.0, stars);
                let (r, _) = ui.allocate_exact_size(vec2(130.0, 46.0), Sense::hover());
                ui.painter().text(
                    r.left_center(),
                    Align2::LEFT_CENTER,
                    format!("Précision {} %", (precision * 100.0).round()),
                    bold(17.0),
                    pal.text,
                );
                if button(ui, &pal, "Recommencer", Look::Quiet).clicked() {
                    self.state = None;
                    self.result = None;
                }
                if button(ui, &pal, "Signe suivant", Look::Primary).clicked() {
                    let known = env.save.known();
                    let next = known
                        .iter()
                        .copied()
                        .find(|&k| k > sign)
                        .or(known.first().copied())
                        .unwrap_or((sign + 1) % data().signs.len());
                    self.pick(next);
                }
            });
        } else {
            tracing::caption(&mut foot, st, &pal);
        }
        // Bande de choix des signes.
        let strip = Rect::from_min_max(
            pos2(full.left(), full.bottom() - strip_h),
            full.max - vec2(0.0, 6.0),
        );
        let mut c = ui.new_child(UiBuilder::new().max_rect(strip));
        let mut chosen = None;
        egui::ScrollArea::horizontal()
            .id_salt("bande")
            .auto_shrink(false)
            .show(&mut c, |ui| {
                ui.horizontal(|ui| {
                    for i in 0..data().signs.len() {
                        let (r, resp) = ui.allocate_exact_size(vec2(92.0, 74.0), Sense::click());
                        resp.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::Role::Button,
                                true,
                                format!("Tracer {}", data().signs[i].name),
                            )
                        });
                        if ui.is_rect_visible(r) {
                            let known = env.save.card(i).is_some();
                            let tone = if known { Tone::Fresh } else { Tone::Dull };
                            // De mémoire, le modèle ne doit pas rester sous les yeux.
                            if i == sign && level == Level::Memory && self.result.is_none() {
                                env.clay.tablet(ui.painter(), r.shrink(4.0), i as u32, tone);
                                ui.painter().text(
                                    r.center(),
                                    Align2::CENTER_CENTER,
                                    "?",
                                    title(34.0),
                                    theme::rgb(90, 50, 28),
                                );
                            } else {
                                sign_tile(ui, r.shrink(4.0), i, tone, env);
                            }
                            if i == sign {
                                ui.painter().rect_stroke(
                                    r.shrink(2.0),
                                    14,
                                    Stroke::new(2.5, pal.gold),
                                    StrokeKind::Outside,
                                );
                            }
                            theme::focus_ring(ui, &pal, &resp, r, 12);
                        }
                        if i == sign && self.reveal {
                            resp.scroll_to_me(Some(egui::Align::Center));
                            self.reveal = false;
                        }
                        if resp
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            chosen = Some(i);
                        }
                    }
                });
            });
        if let Some(i) = chosen {
            self.pick(i);
        }
        Action::None
    }

    fn free_clay(&mut self, ui: &mut Ui, full: Rect, env: &mut Env) -> Action {
        let pal = env.pal;
        let mut action = Action::None;
        label(
            ui,
            "Glissez pour un clou, touchez pour un crochet. L'atelier cherche à quel signe ressemble votre dessin.",
            body(17.0),
            pal.muted,
        );
        let top = ui.min_rect().bottom() + 10.0;
        let side = 232.0;
        let board = Rect::from_min_max(
            pos2(full.left(), top),
            pos2(full.right() - side - 24.0, full.bottom() - 76.0),
        );
        env.clay.tablet(ui.painter(), board, 3, Tone::Fresh);
        let resp = ui
            .interact(board, ui.scope_id().with("argile-libre"), Sense::drag())
            .on_hover_cursor(egui::CursorIcon::Crosshair);
        let mut mesh = Mesh::default();
        for w in &self.drawn {
            clay::press(&mut mesh, w, Ink::on(Tone::Fresh));
        }
        for (from, to) in tracing::gestures(ui, board, &mut self.press) {
            let w = tracing::gesture_wedge(from, to.clamp(board.min, board.max));
            clay::press(&mut mesh, &w, Ink::on(Tone::Fresh));
            self.drawn.push(w);
            env.save.wedges += 1;
        }
        let undo = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::Z);
        if ui.input_mut(|i| i.consume_shortcut(&undo)) {
            self.drawn.pop();
        }
        let pointer = ui
            .input(|i| i.pointer.latest_pos())
            .map(|p| p.clamp(board.min, board.max));
        if let (Some(from), Some(to)) = (self.press, pointer) {
            clay::press(
                &mut mesh,
                &tracing::gesture_wedge(from, to),
                Ink::Pressed {
                    clay: Tone::Fresh.color(),
                    depth: 0.75,
                },
            );
        }
        let painter = ui.painter_at(board);
        painter.add(mesh);
        if let Some(p) = pointer.filter(|_| resp.hovered() || resp.dragged()) {
            tracing::stylus(ui.painter(), p, &pal);
        }

        let mut foot = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(
            pos2(full.left(), board.bottom() + 14.0),
            vec2(full.width(), 54.0),
        )));
        foot.add_enabled_ui(!self.drawn.is_empty(), |ui| {
            ui.horizontal(|ui| {
                if button(ui, &pal, "Annuler le dernier", Look::Quiet).clicked() {
                    self.drawn.pop();
                }
                if button(ui, &pal, "Lisser l'argile", Look::Quiet).clicked() {
                    self.drawn.clear();
                }
            });
        });

        let col = Rect::from_min_max(pos2(full.right() - side, top), full.max);
        let mut c = ui.new_child(UiBuilder::new().max_rect(col));
        label(&mut c, "Votre dessin évoque", bold(16.0), pal.gold);
        if self.drawn.is_empty() {
            label(
                &mut c,
                "Tracez un signe entier : trois propositions apparaîtront ici.",
                body(16.5),
                pal.muted,
            );
            return action;
        }
        for (s, distance) in trace::recognize(&self.drawn, 3) {
            let sign = &data().signs[s];
            let (r, resp) = c.allocate_exact_size(vec2(side, 92.0), Sense::click());
            resp.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::Role::Button,
                    true,
                    format!("Proposition : {}", sign.name),
                )
            });
            let hover = c.ctx().animate_bool(resp.id, resp.hovered());
            c.painter()
                .rect_filled(r, 12, theme::blend(pal.panel, pal.raised, hover));
            theme::focus_ring(&c, &pal, &resp, r, 12);
            let tile = Rect::from_min_size(r.min + vec2(8.0, 9.0), vec2(92.0, 74.0));
            sign_tile(&c, tile, s, Tone::Fresh, env);
            let g =
                c.painter()
                    .layout_job(translit_job(sign.main_reading(), 23.0, pal.log, env.eng()));
            c.painter()
                .galley(pos2(r.left() + 112.0, r.top() + 14.0), g, pal.log);
            c.painter().text(
                pos2(r.left() + 112.0, r.top() + 62.0),
                Align2::LEFT_CENTER,
                match distance {
                    d if d < 0.14 => "très proche",
                    d if d < 0.26 => "proche",
                    _ => "lointain",
                },
                body(14.0),
                pal.muted,
            );
            if resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                action = Action::Sign(s);
            }
        }
        action
    }
}

// ───────────────────────── Sceau personnel ─────────────────────────

/// L'écran du sceau, et l'établi où on le compose.
#[derive(Default)]
pub struct Desk {
    bench: Option<Bench>,
    /// Début du déroulé du cylindre, juste après la gravure.
    rolled: Option<f64>,
}

impl Desk {
    pub fn show(&mut self, ui: &mut Ui, env: &mut Env) -> Action {
        let Some(bench) = &mut self.bench else {
            return self.scribe(ui, env);
        };
        match bench.show(ui, env) {
            Done::No => Action::None,
            Done::Cancel => {
                self.bench = None;
                Action::None
            }
            Done::Engrave(legend) => {
                self.bench = None;
                self.rolled = (!env.calm()).then(|| ui.input(|i| i.time));
                env.save.legend = legend;
                Action::Save
            }
        }
    }

    fn scribe(&mut self, ui: &mut Ui, env: &mut Env) -> Action {
        let pal = env.pal;
        let mut action = Action::None;
        egui::ScrollArea::vertical()
            .id_salt("sceau")
            .auto_shrink(false)
            .show(ui, |ui| {
                let width = (ui.available_width() - 56.0).min(1000.0);
                centered(ui, width, |ui| {
                    page_title(ui, &pal, "Mon sceau");
                    let reveal = self.reveal(ui);
                    my_seal(ui, env, reveal, &mut action);
                    ui.add_space(12.0);
                    if seal::invitation(ui, env) {
                        self.bench = Some(Bench::new(&env.save.legend));
                    }
                    ui.add_space(22.0);
                    rank_bar(ui, env);
                    ui.add_space(26.0);
                    label(ui, "Mes journées", title(28.0), pal.text);
                    calendar(ui, env);
                    ui.add_space(26.0);
                    label(ui, "Collection de sceaux", title(28.0), pal.text);
                    seals(ui, env);
                    ui.add_space(40.0);
                });
            });
        action
    }

    /// Avancement du cylindre qui roule sur l'argile, de 0 à 1.
    fn reveal(&mut self, ui: &Ui) -> f32 {
        let Some(start) = self.rolled else { return 1.0 };
        let t = ((ui.input(|i| i.time) - start) / 1.6) as f32;
        if t >= 1.0 {
            self.rolled = None;
            return 1.0;
        }
        ui.ctx().request_repaint();
        // Départ et arrivée en douceur.
        t * t * (3.0 - 2.0 * t)
    }
}

/// Empreinte du sceau de l'élève : la légende qu'il a composée, ou son nom et son rang.
fn my_seal(ui: &mut Ui, env: &mut Env, reveal: f32, action: &mut Action) {
    let pal = env.pal;
    let mut name = env.save.name.unwrap_or_default();
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 214.0), Sense::hover());
    let tablet = Rect::from_min_size(rect.min + vec2(0.0, 6.0), vec2(330.0, 200.0));
    let legend: Vec<Phrase> = env.save.legend.iter().map(|l| seal::phrase(l)).collect();
    if !legend.is_empty() {
        seal::imprint(ui, env, tablet, &legend, reveal);
        let side = rect
            .with_min_x(tablet.right() + 30.0)
            .shrink2(vec2(0.0, 8.0));
        let mut c = ui.new_child(UiBuilder::new().max_rect(side));
        for (i, p) in legend.iter().enumerate() {
            c.horizontal(|ui| {
                speaker(ui, env, ("mon sceau", i), &Say::Phrase(p.clone()));
                phrase_label(ui, p, 27.0, env);
            });
        }
        counts(&mut c, env);
        if link(&mut c, &pal, "Reprendre le nom proposé par l'école").clicked() {
            env.save.legend.clear();
            *action = Action::Save;
        }
        return;
    }
    // Le rang suit l'avancement. Faute de connaître MI, le maître garde « scribe ».
    let rank = RANKS[env.save.rank().min(3)].0;
    let lines = [name.translit(), rank.to_owned()].map(|t| crate::data::parse(&t));
    seal::imprint(ui, env, tablet, &lines, reveal);
    let mut c = ui.new_child(
        UiBuilder::new().max_rect(
            rect.with_min_x(tablet.right() + 30.0)
                .shrink2(vec2(0.0, 8.0)),
        ),
    );
    c.horizontal(|ui| {
        ui.label(translit_job(&name.translit(), 34.0, pal.text, env.eng()));
        let what = Say::Phrase(crate::data::parse(&name.translit()));
        speaker(ui, env, "mon nom", &what);
    });
    label(
        &mut c,
        "Choisissez votre nom de scribe : une appartenance, puis une divinité.",
        body(16.5),
        pal.muted,
    );
    let mut changed = false;
    c.horizontal(|ui| {
        changed |= combo(ui, "prefixe", &PREFIXES, &mut name.prefix, env.eng());
        changed |= combo(ui, "dieu", &GODS, &mut name.god, env.eng());
    });
    if changed {
        env.save.name = Some(name);
        *action = Action::Save;
    }
    counts(&mut c, env);
}

fn counts(ui: &mut Ui, env: &Env) {
    ui.add_space(4.0);
    label(
        ui,
        format!(
            "{} signes appris · {} textes lus · {} clous imprimés",
            env.save.cards.len(),
            env.save.texts.len(),
            env.save.wedges
        ),
        body(16.5),
        env.pal.muted,
    );
}

fn combo(ui: &mut Ui, id: &str, items: &[(&str, &str)], at: &mut usize, eng: bool) -> bool {
    let before = *at;
    let show = |i: usize| match items[i] {
        // Le nom du dieu figure déjà dans sa description.
        (_, text) if !text.starts_with('«') => theme::convention(text, eng),
        (prefix, text) => format!("{prefix}-  {text}"),
    };
    egui::ComboBox::from_id_salt(id)
        .selected_text(show(before % items.len()))
        .width(230.0)
        .show_ui(ui, |ui| {
            for i in 0..items.len() {
                ui.selectable_value(at, i, show(i));
            }
        });
    *at != before
}

fn rank_bar(ui: &mut Ui, env: &Env) {
    let pal = env.pal;
    let rank = env.save.rank();
    let xp = env.save.xp;
    ui.horizontal(|ui| {
        ui.label(translit_job(RANKS[rank].0, 27.0, pal.gold, env.eng()));
        label(ui, RANKS[rank].1, body(18.0), pal.text);
    });
    let (rect, _) =
        ui.allocate_exact_size(vec2(ui.available_width().min(640.0), 12.0), Sense::hover());
    let (t, text) = match RANKS.get(rank + 1) {
        Some(n) => (
            (xp - RANKS[rank].2) as f32 / (n.2 - RANKS[rank].2) as f32,
            format!(
                "{xp} sila₃ d'orge. Encore {} pour devenir {}.",
                n.2 - xp,
                n.1
            ),
        ),
        None => (
            1.0,
            format!("{xp} sila₃ d'orge. Vous avez atteint le plus haut rang de l'école."),
        ),
    };
    theme::bar(ui.painter(), rect, t, pal.gold, pal.raised);
    label(ui, text, body(16.0), pal.muted);
}

/// Les seize dernières semaines, un carré par jour.
fn calendar(ui: &mut Ui, env: &Env) {
    let pal = env.pal;
    let day = today();
    let weeks = 16u64;
    let cell = 19.0;
    let (rect, resp) = ui.allocate_exact_size(
        vec2(weeks as f32 * cell + 70.0, 7.0 * cell + 6.0),
        Sense::hover(),
    );
    let offset = u64::from(day.weekday().num_days_from_monday());
    let Some(first) = day.checked_sub_days(Days::new((weeks - 1) * 7 + offset)) else {
        return;
    };
    for (i, n) in [(0, "lun."), (2, "mer."), (4, "ven."), (6, "dim.")] {
        ui.painter().text(
            rect.min + vec2(0.0, i as f32 * cell + 8.0),
            Align2::LEFT_CENTER,
            n,
            body(13.0),
            pal.muted,
        );
    }
    let goal = env.save.settings.goal.max(1) as f32;
    let mouse = resp.hover_pos();
    let mut tip = None;
    for d in first.iter_days().take_while(|d| *d <= day) {
        let k = (d - first).num_days();
        let c = rect.min
            + vec2(
                44.0 + (k / 7) as f32 * cell + 8.0,
                (k % 7) as f32 * cell + 8.0,
            );
        let r = Rect::from_center_size(c, Vec2::splat(cell - 4.0));
        let xp = env.save.xp_on(d);
        let fill = if xp == 0 {
            pal.raised
        } else {
            theme::blend(
                pal.raised,
                pal.gold,
                0.35 + 0.65 * (xp as f32 / goal).min(1.0),
            )
        };
        ui.painter().rect_filled(r, 3, fill);
        if d == day {
            ui.painter()
                .rect_stroke(r, 3, Stroke::new(1.5, pal.text), StrokeKind::Outside);
        }
        if mouse.is_some_and(|m| r.expand(2.0).contains(m)) {
            tip = Some(format!("{} : {xp} sila₃", d.format("%d/%m/%Y")));
        }
    }
    if let Some(t) = tip {
        resp.on_hover_text_at_pointer(t);
    }
}

fn seals(ui: &mut Ui, env: &mut Env) {
    let pal = env.pal;
    let w = 226.0;
    let gap = 14.0;
    let per_row = (((ui.available_width() + gap) / (w + gap)).floor() as usize).max(1);
    for row in SEALS.chunks(per_row) {
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 96.0), Sense::hover());
        for (i, s) in row.iter().enumerate() {
            let r = Rect::from_min_size(line.min + vec2(i as f32 * (w + gap), 0.0), vec2(w, 92.0));
            let got = env.save.seals.contains(s.id);
            ui.painter().rect_filled(r, 12, pal.panel);
            let stone =
                Rect::from_center_size(pos2(r.left() + 40.0, r.center().y), vec2(44.0, 66.0));
            cylinder(ui.painter(), stone, got, &pal);
            if let Some(g) = data().sign_by_id(s.sign) {
                clay::glyph_in(
                    ui.painter(),
                    clay::sign_glyph(g),
                    stone.shrink2(vec2(7.0, 17.0)),
                    Ink::Flat(if got {
                        theme::rgb(240, 224, 190)
                    } else {
                        pal.muted.gamma_multiply(0.45)
                    }),
                );
            }
            let mut c = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(
                pos2(r.left() + 76.0, r.top() + 14.0),
                r.max - vec2(8.0, 6.0),
            )));
            c.spacing_mut().item_spacing.y = 1.0;
            label(
                &mut c,
                s.title,
                bold(16.5),
                if got { pal.text } else { pal.muted },
            );
            label(&mut c, s.hint, body(14.5), pal.muted);
        }
    }
}

/// Petit cylindre de lapis, terne tant qu'il n'est pas gagné.
pub fn cylinder(painter: &egui::Painter, r: Rect, got: bool, pal: &Palette) {
    let base = if got {
        theme::rgb(38, 78, 158)
    } else {
        pal.raised
    };
    let mut mesh = Mesh::default();
    let n = 12;
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let x = r.left() + r.width() * t;
        // Éclairage d'un cylindre éclairé par la gauche.
        let l = (1.0 - (t - 0.32).abs() * 1.7).clamp(-0.6, 1.0);
        let c = if l > 0.0 {
            theme::blend(base, Color32::WHITE, l * 0.22)
        } else {
            theme::blend(base, Color32::BLACK, -l * 0.7)
        };
        mesh.colored_vertex(pos2(x, r.top()), c);
        mesh.colored_vertex(pos2(x, r.bottom()), c);
        if i > 0 {
            let k = (i as u32 - 1) * 2;
            mesh.add_triangle(k, k + 1, k + 2);
            mesh.add_triangle(k + 1, k + 3, k + 2);
        }
    }
    painter.add(mesh);
    let cap = if got {
        theme::rgb(222, 178, 84)
    } else {
        pal.line
    };
    for y in [r.top(), r.bottom() - 5.0] {
        painter.rect_filled(
            Rect::from_min_size(pos2(r.left() - 2.0, y), vec2(r.width() + 4.0, 5.0)),
            2,
            cap,
        );
    }
}

pub fn settings(ui: &mut Ui, env: &mut Env) -> Action {
    let pal = env.pal;
    let mut action = Action::None;
    egui::ScrollArea::vertical()
        .id_salt("reglages")
        .auto_shrink(false)
        .show(ui, |ui| {
            let width = (ui.available_width() - 56.0).min(1000.0);
            centered(ui, width, |ui| {
                page_title(ui, &pal, "Réglages");
                ui.add_space(10.0);
                choices(ui, env, &mut action);
                ui.add_space(30.0);
            });
        });
    action
}

fn choices(ui: &mut Ui, env: &mut Env, action: &mut Action) {
    let pal = env.pal;
    let mut changed = false;
    let s = &mut env.save.settings;
    let mut row = |ui: &mut Ui, name: &str, items: &[&str], at: usize| -> Option<usize> {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(250.0, 36.0), Sense::hover());
            ui.painter().text(
                r.left_center(),
                Align2::LEFT_CENTER,
                name,
                body(17.5),
                pal.text,
            );
            let hit = segmented(ui, &pal, items, at);
            changed |= hit.is_some();
            hit
        })
        .inner
    };
    if let Some(i) = row(
        ui,
        "Apparence",
        &["Nuit de lapis", "Jour"],
        usize::from(s.appearance == Appearance::Day),
    ) {
        s.appearance = [Appearance::Night, Appearance::Day][i];
    }
    if let Some(i) = row(
        ui,
        "Transcrire le son « ng »",
        &["ĝ", "ŋ"],
        usize::from(s.eng),
    ) {
        s.eng = i == 1;
    }
    const GOALS: [u32; 3] = [20, 40, 80];
    let at = GOALS.iter().position(|g| *g == s.goal).unwrap_or(1);
    if let Some(i) = row(
        ui,
        "Ration quotidienne",
        &["20 sila₃", "40 sila₃", "80 sila₃"],
        at,
    ) {
        s.goal = GOALS[i];
    }
    if let Some(i) = row(
        ui,
        "Animations",
        &["Complètes", "Réduites"],
        usize::from(s.calm),
    ) {
        s.calm = i == 1;
    }
    if let Some(i) = row(
        ui,
        "Lecture à voix haute",
        &["Activée", "Coupée"],
        usize::from(!s.voice),
    ) {
        s.voice = i == 0;
    }
    if s.voice {
        if let Some(i) = row(
            ui,
            "Lecture automatique",
            &["Oui", "Non"],
            usize::from(!s.auto_voice),
        ) {
            s.auto_voice = i == 0;
        }
        const VOLUMES: [f32; 3] = [0.35, 0.65, 1.0];
        let at = VOLUMES.iter().position(|v| *v == s.volume).unwrap_or(1);
        if let Some(i) = row(ui, "Volume", &["Doux", "Moyen", "Fort"], at) {
            s.volume = VOLUMES[i];
        }
    }
    if changed {
        *action = Action::Save;
    }
    ui.add_space(8.0);
    if link(ui, &pal, "Guide de prononciation").clicked() {
        *action = Action::Sounds;
    }
    if link(ui, &pal, "Revoir la visite guidée").clicked() {
        *action = Action::Tour;
    }
    let id = egui::Id::unique("confirmer-effacement");
    let asking: bool = ui.data(|d| d.get_temp(id).unwrap_or(false));
    if asking {
        label(
            ui,
            "Effacer toute la progression ? Signes, étoiles et sceaux repartiront de zéro. Une copie du fichier actuel sera gardée à côté.",
            body(17.0),
            pal.red,
        );
        ui.horizontal(|ui| {
            if button(ui, &pal, "Garder ma progression", Look::Quiet).clicked() {
                ui.data_mut(|d| d.insert_temp(id, false));
            }
            if button(ui, &pal, "Tout effacer", Look::Danger).clicked() {
                ui.data_mut(|d| d.insert_temp(id, false));
                *action = Action::Reset;
            }
        });
    } else if link(ui, &pal, "Recommencer depuis le début").clicked() {
        ui.data_mut(|d| d.insert_temp(id, true));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_finds_readings_meanings_and_rare_values() {
        let first = |q: &str| search(q).first().map(|&s| data().signs[s].id.as_str());
        assert_eq!(first("lugal"), Some("LUGAL"));
        for spelling in ["szesz", "shesh", "ses", "šeš"] {
            assert_eq!(first(spelling), Some("ŠEŠ"));
        }
        assert_eq!(first("coeur"), Some("ŠA₃"));
        assert_eq!(first("eau"), Some("A"));
        assert_eq!(first("dingir"), Some("AN"));
        assert_eq!(search("").len(), data().signs.len());
        assert!(search("xyzzy").is_empty());
    }

    #[test]
    fn ranks_can_be_engraved() {
        for r in &RANKS[..4] {
            assert!(!crate::data::parse(r.0).signs().is_empty());
        }
    }

    #[test]
    fn every_scribe_name_can_be_written() {
        for prefix in 0..PREFIXES.len() {
            for god in 0..GODS.len() {
                let n = crate::progress::ScribeName { prefix, god };
                assert!(crate::data::parse(&n.translit()).signs().len() >= 3);
            }
        }
    }
}
