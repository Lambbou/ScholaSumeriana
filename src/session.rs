//! Déroulement d'une séance : leçon, révision ou lecture d'un texte.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use eframe::egui::{
    self, Align2, Color32, Key, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2,
    vec2,
};

use crate::clay::{self, Clay, ClayLine, Ink, Tone};
use crate::data::{Mark, Phrase, Role, data, number_glyph};
use crate::exercise::{self, Choice, Opt, Prompt, Rng, Step};
use crate::progress::{RANKS, Save, Seal, today};
use crate::theme::{
    self, Icon, Look, Palette, blend, body, bold, button, icon, label, link, paragraph, phrase_job,
    pressed, title, translit, translit_job,
};
use crate::trace::Level;
use crate::tracing::{self, TraceState};

/// Ce dont chaque écran a besoin.
pub struct Env<'a> {
    pub save: &'a mut Save,
    pub pal: Palette,
    pub clay: &'a mut Clay,
}

impl Env<'_> {
    pub fn eng(&self) -> bool {
        self.save.settings.eng
    }
    pub fn calm(&self) -> bool {
        self.save.settings.calm
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Lesson(usize),
    Review,
    /// Entraînement : n'avance pas le calendrier des révisions.
    Practice,
    Text(usize),
}

struct Item {
    step: Step,
    /// L'étape revient après une erreur : elle ne rapporte plus rien.
    retry: bool,
    /// Ligne concernée, pour les textes.
    line: usize,
}

/// État éphémère de l'étape affichée.
#[derive(Default)]
struct Work {
    picked: Option<usize>,
    typed: String,
    trace: Option<TraceState>,
    /// Étape « associer » : signe choisi, paires trouvées, ordre des lectures.
    chosen: Option<usize>,
    /// Lecture choisie avant son signe.
    reading: Option<usize>,
    matched: Vec<usize>,
    order: Vec<usize>,
    slips: u32,
    missed: Vec<usize>,
    shake: Option<(usize, f64)>,
    slip_sign: usize,
    /// Étape « recomposer » : indices des tuiles posées.
    placed: Vec<usize>,
    /// Début de l'animation de présentation.
    since: Option<f64>,
}

#[derive(Clone, Copy, PartialEq)]
enum Verdict {
    Right,
    Wrong,
    /// Ni juste ni faux : étape passée, ou réussie après hésitation.
    Neutral,
}

struct Feedback {
    verdict: Verdict,
    title: String,
    text: String,
    stars: Option<u8>,
}

pub struct Report {
    stars: u8,
    earned: u32,
    learned: Vec<usize>,
    seals: Vec<&'static Seal>,
    rank: Option<usize>,
    streak: u32,
    since: Option<f64>,
}

enum Phase {
    Play,
    /// Résumé de la leçon.
    Recap,
    /// Lecture d'ensemble du texte déchiffré.
    Reveal,
    Report(Report),
}

pub struct Session {
    pub kind: Kind,
    queue: VecDeque<Item>,
    total: usize,
    done: usize,
    errors: u32,
    earned: u32,
    /// Signes sur lesquels une erreur a été commise.
    wrong: BTreeSet<usize>,
    /// Signes dont le tracé a été passé : ils ne comptent pas comme révisés.
    skipped: BTreeSet<usize>,
    /// Réponses et tracés, reportés dans la progression à la fin de la séance.
    answers: BTreeMap<usize, (u32, u32)>,
    traces: Vec<(usize, f32)>,
    wedges: u64,
    signs: Vec<usize>,
    work: Work,
    feedback: Option<Feedback>,
    phase: Phase,
    confirm_quit: bool,
    rng: Rng,
}

/// Hauteur de la barre qui commente une réponse.
const BAR_HEIGHT: f32 = 104.0;

/// Ce que l'écran demande à l'application.
#[derive(PartialEq)]
pub enum Next {
    Stay,
    Leave,
    /// Enchaîner sur une autre séance.
    Then(Kind),
    /// La progression a changé et doit être écrite.
    Saved,
}

struct Outcome {
    verdict: Verdict,
    title: Option<&'static str>,
    explain: String,
    about: Vec<usize>,
    stars: Option<u8>,
}

impl Outcome {
    fn answer(right: bool, explain: String, about: Vec<usize>) -> Outcome {
        Outcome {
            verdict: if right {
                Verdict::Right
            } else {
                Verdict::Wrong
            },
            title: None,
            explain,
            about,
            stars: None,
        }
    }
}

impl Session {
    fn new(kind: Kind, steps: Vec<Step>, signs: Vec<usize>, rng: Rng) -> Session {
        Session {
            kind,
            total: steps.len(),
            queue: steps
                .into_iter()
                .enumerate()
                .map(|(line, step)| Item {
                    step,
                    retry: false,
                    line,
                })
                .collect(),
            done: 0,
            errors: 0,
            earned: 0,
            wrong: BTreeSet::new(),
            skipped: BTreeSet::new(),
            answers: BTreeMap::new(),
            traces: Vec::new(),
            wedges: 0,
            signs,
            work: Work::default(),
            feedback: None,
            phase: Phase::Play,
            confirm_quit: false,
            rng,
        }
    }

    pub fn lesson(lesson: usize, save: &Save, mut rng: Rng) -> Session {
        let steps = exercise::lesson(&mut rng, lesson, save);
        Session::new(
            Kind::Lesson(lesson),
            steps,
            data().lessons[lesson].signs.clone(),
            rng,
        )
    }

    pub fn review(signs: Vec<usize>, save: &Save, practice: bool, mut rng: Rng) -> Session {
        let steps = exercise::review(&mut rng, &signs, save);
        let kind = if practice {
            Kind::Practice
        } else {
            Kind::Review
        };
        Session::new(kind, steps, signs, rng)
    }

    pub fn text(text: usize, mut rng: Rng) -> Session {
        let steps = (0..data().texts[text].lines.len())
            .map(|l| Step::Choice(exercise::line_question(&mut rng, text, l)))
            .collect();
        Session::new(Kind::Text(text), steps, Vec::new(), rng)
    }

    // ───────────── Affichage ─────────────

    pub fn show(&mut self, ui: &mut Ui, env: &mut Env) -> Next {
        let full = ui.max_rect();
        if let Phase::Report(_) = self.phase {
            return self.report(ui, full, env);
        }
        let mut next = Next::Stay;
        // Sous la demande de confirmation, plus rien ne répond.
        let asking = self.confirm_quit;
        let mut content = ui.new_child(UiBuilder::new().max_rect(full));
        if asking {
            content.disable();
        }
        let ui = &mut content;
        let top = Rect::from_min_size(full.min, vec2(full.width(), 64.0));
        if self.top_bar(ui, top, env) {
            self.confirm_quit = true;
        }
        // La place de la barre de réponse est toujours réservée, pour que rien ne
        // saute quand elle apparaît. Les étapes sans réponse occupent toute la hauteur.
        let graded = self.queue.front().is_some_and(|i| i.step.graded());
        let foot = if graded && matches!(self.phase, Phase::Play) {
            BAR_HEIGHT + 8.0
        } else {
            20.0
        };
        let area = Rect::from_min_max(
            pos2(full.left() + 32.0, top.bottom() + 4.0),
            pos2(full.right() - 32.0, full.bottom() - foot),
        );
        match self.phase {
            Phase::Recap => {
                if self.recap(ui, env) {
                    self.finish(env);
                    next = Next::Saved;
                }
            }
            Phase::Reveal => {
                if self.reveal(ui, area, env) {
                    self.finish(env);
                    next = Next::Saved;
                }
            }
            Phase::Play => {
                let locked = self.feedback.is_some();
                if let Some(out) = self.step(ui, area, env, locked) {
                    self.settle(out, env);
                    next = Next::Saved;
                }
                // La touche qui vient de valider une réponse ne doit pas aussi fermer
                // sa correction : la barre n'écoute qu'à partir de l'image suivante.
                if self.feedback.is_some() && self.feedback_bar(ui, full, env) && locked {
                    self.advance(env);
                    if matches!(self.phase, Phase::Report(_)) {
                        next = Next::Saved;
                    }
                }
            }
            Phase::Report(_) => {}
        }
        if asking {
            match quit_dialog(ui, &env.pal) {
                Some(true) => return Next::Leave,
                Some(false) => self.confirm_quit = false,
                None => {}
            }
        } else if pressed(ui, Key::Escape) {
            self.confirm_quit = true;
        }
        next
    }

    fn top_bar(&self, ui: &mut Ui, rect: Rect, env: &Env) -> bool {
        let p = &env.pal;
        let close = Rect::from_center_size(rect.left_center() + vec2(44.0, 0.0), Vec2::splat(40.0));
        let resp = ui
            .interact(close, ui.scope_id().with("quitter"), Sense::click())
            .on_hover_text("Quitter (Échap)")
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, "Quitter la séance")
        });
        let c = if resp.hovered() { p.text } else { p.muted };
        icon(ui.painter(), Icon::Close, close.center(), 10.0, c);
        theme::focus_ring(ui, p, &resp, close, 8);

        let t = if self.total == 0 {
            1.0
        } else {
            self.done as f32 / self.total as f32
        };
        let t = ui
            .ctx()
            .animate_value_with_time(ui.scope_id().with("avancement"), t, 0.35);
        let track = Rect::from_min_max(
            pos2(close.right() + 14.0, rect.center().y - 6.0),
            pos2(rect.right() - 110.0, rect.center().y + 6.0),
        );
        theme::bar(ui.painter(), track, t, p.gold, p.raised);
        let at = pos2(rect.right() - 74.0, rect.center().y);
        icon(ui.painter(), Icon::Grain, at, 11.0, p.gold);
        ui.painter().text(
            at + vec2(18.0, 0.0),
            Align2::LEFT_CENTER,
            self.earned.to_string(),
            bold(19.0),
            p.text,
        );
        resp.clicked()
    }

    fn step(&mut self, ui: &mut Ui, area: Rect, env: &mut Env, locked: bool) -> Option<Outcome> {
        // L'étape est retirée le temps de l'affichage pour libérer `self`.
        let item = self.queue.pop_front()?;
        let mut child = ui.new_child(UiBuilder::new().max_rect(area).id_salt((
            "étape",
            self.done,
            self.errors,
        )));
        let ui = &mut child;
        let out = match &item.step {
            Step::Opening(lesson) => self.opening(ui, *lesson, env),
            Step::Note(unit) => self.note(ui, *unit, env),
            Step::Intro(sign) => self.intro(ui, area, *sign, env),
            Step::Trace { sign, level } => self.trace(ui, area, *sign, *level, env, locked),
            Step::Choice(c) => {
                if let Kind::Text(t) = self.kind {
                    let (left, right) = area.split_left_right_at_fraction(0.44);
                    text_tablet(ui, left.shrink2(vec2(8.0, 8.0)), t, Some(item.line), env);
                    self.choice(ui, right.with_min_x(right.left() + 24.0), c, env, locked)
                } else {
                    self.choice(ui, area, c, env, locked)
                }
            }
            Step::Match(pairs) => self.matching(ui, area, pairs, env, locked),
            Step::Build { word, tiles } => self.build(ui, area, *word, tiles, env, locked),
            Step::Type(sign) => self.typing(ui, area, *sign, env, locked),
        };
        self.queue.push_front(item);
        out
    }

    fn settle(&mut self, out: Outcome, env: &mut Env) {
        let Some(item) = self.queue.front() else {
            return;
        };
        if !item.step.graded() {
            self.advance(env);
            return;
        }
        let first = !item.retry;
        for &s in &out.about {
            let tally = self.answers.entry(s).or_default();
            match out.verdict {
                Verdict::Wrong => {
                    self.wrong.insert(s);
                    tally.1 += u32::from(first);
                }
                Verdict::Right => tally.0 += u32::from(first),
                Verdict::Neutral => {}
            }
        }
        let praise: &[&str] = match &item.step {
            Step::Trace { .. } => match out.stars {
                Some(3) => &["Beau tracé !", "Belle main !"],
                _ => &["Tracé terminé"],
            },
            Step::Build { .. } => &["Bien écrit !", "Exact !"],
            _ => &["Exact !", "Juste !", "Bien vu !", "Bravo !"],
        };
        match out.verdict {
            Verdict::Right if first => self.earned += out.stars.map_or(1, u32::from),
            Verdict::Wrong => self.errors += 1,
            _ => {}
        }
        self.feedback = Some(Feedback {
            verdict: out.verdict,
            title: out.title.map_or_else(
                || match out.verdict {
                    Verdict::Wrong => "Pas tout à fait".to_owned(),
                    _ => (*self.rng.pick(praise)).to_owned(),
                },
                str::to_owned,
            ),
            text: out.explain,
            stars: out.stars,
        });
    }

    fn advance(&mut self, env: &mut Env) {
        let missed = self
            .feedback
            .take()
            .is_some_and(|f| f.verdict == Verdict::Wrong);
        self.work = Work::default();
        if let Some(mut item) = self.queue.pop_front() {
            self.done += 1;
            // Une erreur : la question revient plus tard dans la séance.
            if missed && !matches!(self.kind, Kind::Text(_)) {
                item.retry = true;
                match &mut item.step {
                    Step::Choice(c) => exercise::reshuffle(&mut self.rng, c),
                    Step::Build { tiles, .. } => self.rng.shuffle(tiles),
                    _ => {}
                }
                self.total += 1;
                self.queue.push_back(item);
            }
        }
        if self.queue.is_empty() {
            match self.kind {
                Kind::Text(_) => self.phase = Phase::Reveal,
                Kind::Lesson(_) => self.phase = Phase::Recap,
                Kind::Review | Kind::Practice => self.finish(env),
            }
        }
    }

    fn finish(&mut self, env: &mut Env) {
        let day = today();
        let stars = match (self.kind, self.errors) {
            (_, 0) => 3,
            (Kind::Text(_), n) => {
                if n <= 2 {
                    2
                } else {
                    1
                }
            }
            (_, 1) => 3,
            (_, 2..=5) => 2,
            _ => 1,
        };
        let rank = env.save.rank();
        let mut learned = Vec::new();
        self.earned += 3 + 2 * u32::from(stars);
        env.save.wedges += self.wedges;
        if let Kind::Lesson(_) = self.kind {
            for &s in &self.signs {
                if env.save.card(s).is_none() {
                    learned.push(s);
                } else if self.wrong.contains(&s) {
                    // Leçon refaite : le signe hésitant revient plus tôt.
                    env.save.review(s, false, day);
                }
                env.save.learn(s, day);
            }
        }
        for (&s, &(right, wrong)) in &self.answers {
            env.save.count_answers(s, right, wrong);
        }
        for &(s, precision) in &self.traces {
            env.save.traced(s, precision);
        }
        match self.kind {
            Kind::Lesson(l) => {
                let best = env.save.lessons.entry(l).or_default();
                *best = (*best).max(stars);
            }
            Kind::Review => {
                for &s in &self.signs {
                    let wrong = self.wrong.contains(&s);
                    if wrong || !self.skipped.contains(&s) {
                        env.save.review(s, !wrong, day);
                    }
                }
            }
            Kind::Practice => {}
            Kind::Text(t) => {
                let best = env
                    .save
                    .texts
                    .entry(data().texts[t].id.clone())
                    .or_default();
                *best = (*best).max(stars);
            }
        }
        env.save.earn(self.earned, day);
        let seals = env.save.award(day);
        let new_rank = env.save.rank();
        self.phase = Phase::Report(Report {
            stars,
            earned: self.earned,
            learned,
            seals,
            rank: (new_rank > rank).then_some(new_rank),
            streak: env.save.streak(day),
            since: None,
        });
    }

    fn feedback_bar(&self, ui: &mut Ui, full: Rect, env: &Env) -> bool {
        let Some(f) = &self.feedback else {
            return false;
        };
        let p = &env.pal;
        let (color, mark) = match f.verdict {
            Verdict::Right => (p.green, Icon::Check),
            Verdict::Wrong => (p.red, Icon::Cross),
            Verdict::Neutral => (p.gold, Icon::Check),
        };
        let rect = Rect::from_min_max(pos2(full.left(), full.bottom() - BAR_HEIGHT), full.max);
        ui.painter().rect_filled(
            rect,
            0,
            blend(p.panel, color, if p.night { 0.16 } else { 0.12 }),
        );
        ui.painter().rect_filled(
            Rect::from_min_size(rect.min, vec2(rect.width(), 3.0)),
            0,
            color,
        );
        let badge = pos2(rect.left() + 62.0, rect.center().y);
        ui.painter().circle_filled(badge, 24.0, color);
        icon(ui.painter(), mark, badge, 11.0, p.bg);

        let mut text = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(
            pos2(rect.left() + 106.0, rect.top() + 16.0),
            pos2(rect.right() - 210.0, rect.bottom() - 6.0),
        )));
        text.spacing_mut().item_spacing.y = 2.0;
        text.horizontal(|ui| {
            label(ui, &f.title, title(26.0), color);
            if let Some(n) = f.stars {
                let (r, _) = ui.allocate_exact_size(vec2(84.0, 28.0), Sense::hover());
                theme::stars(ui.painter(), p, r.center(), 9.0, n);
            }
        });
        paragraph(&mut text, &f.text, 17.0, p.text, env.eng());

        let mut right = ui.new_child(
            UiBuilder::new()
                .max_rect(Rect::from_center_size(
                    pos2(rect.right() - 110.0, rect.center().y),
                    vec2(180.0, 50.0),
                ))
                .layout(egui::Layout::centered_and_justified(
                    egui::Direction::LeftToRight,
                )),
        );
        right
            .scope(|ui| button(ui, p, "Continuer", Look::Primary))
            .inner
            .clicked()
            || enter(ui)
    }

    // ───────────── Étapes ─────────────

    /// Ce que l'on va voir dans la leçon, et ce qu'on saura lire ensuite.
    fn opening(&mut self, ui: &mut Ui, lesson: usize, env: &mut Env) -> Option<Outcome> {
        let l = &data().lessons[lesson];
        let p = env.pal;
        let mut done = false;
        let width = ui.available_width().min(760.0);
        centered(ui, width, |ui| {
            ui.add_space(16.0);
            label(
                ui,
                format!("Chapitre {} · Leçon {}", l.unit + 1, l.rank + 1),
                bold(16.0),
                p.gold,
            );
            label(ui, &l.title, title(42.0), p.text);
            ui.add_space(4.0);
            egui::ScrollArea::vertical()
                .max_height(ui.available_height() - 76.0)
                .show(ui, |ui| {
                    paragraph(ui, &l.intro, 19.0, p.text, env.eng());
                    ui.add_space(14.0);
                    label(ui, "Les signes de la leçon", bold(16.0), p.gold);
                    sign_row(ui, &l.signs, env);
                    let words = new_words(lesson);
                    if !words.is_empty() {
                        ui.add_space(8.0);
                        label(ui, "Vous saurez lire", bold(16.0), p.gold);
                        let list: Vec<&str> = words
                            .iter()
                            .map(|&w| data().words[w].phrase.text.as_str())
                            .collect();
                        let mut job = translit_job(&list.join(",  "), 23.0, p.text, env.eng());
                        job.wrap.max_width = ui.available_width();
                        ui.label(job);
                    }
                });
            ui.add_space(10.0);
            done = button(ui, &p, "Commencer la leçon", Look::Primary).clicked();
        });
        (done || enter(ui)).then(passed)
    }

    /// Ce qui a été travaillé, juste avant le bilan.
    fn recap(&mut self, ui: &mut Ui, env: &mut Env) -> bool {
        let Kind::Lesson(lesson) = self.kind else {
            return true;
        };
        let l = &data().lessons[lesson];
        let p = env.pal;
        let mut done = false;
        let mut content = ui.new_child(
            UiBuilder::new().max_rect(ui.max_rect().with_min_y(ui.max_rect().top() + 68.0)),
        );
        let ui = &mut content;
        let width = (ui.available_width() - 64.0).min(760.0);
        centered(ui, width, |ui| {
            ui.add_space(12.0);
            label(ui, "En résumé", bold(16.0), p.gold);
            label(ui, &l.title, title(40.0), p.text);
            ui.add_space(4.0);
            egui::ScrollArea::vertical()
                .max_height(ui.available_height() - 84.0)
                .show(ui, |ui| {
                    sign_row(ui, &l.signs, env);
                    ui.add_space(8.0);
                    label(ui, "À retenir", bold(16.0), p.gold);
                    for point in &l.recap {
                        bullet(ui, point, env);
                    }
                    let words = new_words(lesson);
                    if !words.is_empty() {
                        ui.add_space(8.0);
                        label(ui, "Vous savez maintenant lire", bold(16.0), p.gold);
                        for &w in words.iter().take(4) {
                            let w = &data().words[w];
                            crate::screens::word_row(ui, &w.phrase, &w.fr, env);
                        }
                    }
                    let shaky: Vec<&str> = l
                        .signs
                        .iter()
                        .filter(|s| self.wrong.contains(s))
                        .map(|&s| data().signs[s].name.as_str())
                        .collect();
                    if !shaky.is_empty() {
                        ui.add_space(8.0);
                        label(ui, "À revoir", bold(16.0), p.gold);
                        let text = format!(
                            "Vous avez hésité sur {}. La révision vous y ramènera bientôt.",
                            shaky.join(", ")
                        );
                        paragraph(ui, &text, 18.0, p.text, env.eng());
                    }
                });
            ui.add_space(12.0);
            done = button(ui, &p, "Voir le bilan", Look::Primary).clicked();
        });
        done || enter(ui)
    }

    fn note(&mut self, ui: &mut Ui, unit: usize, env: &mut Env) -> Option<Outcome> {
        let u = &data().units[unit];
        let p = env.pal;
        let mut done = false;
        let width = ui.available_width().min(720.0);
        centered(ui, width, |ui| {
            ui.add_space(24.0);
            label(ui, "Point de lecture", bold(16.0), p.gold);
            label(ui, &u.note_title, title(40.0), p.text);
            ui.add_space(6.0);
            egui::ScrollArea::vertical()
                .max_height(ui.available_height() - 80.0)
                .show(ui, |ui| {
                    note_body(ui, unit, 19.0, env);
                });
            ui.add_space(12.0);
            done = button(ui, &p, "J'ai compris", Look::Primary).clicked();
        });
        (done || enter(ui)).then(passed)
    }

    fn intro(&mut self, ui: &mut Ui, area: Rect, sign: usize, env: &mut Env) -> Option<Outcome> {
        let p = env.pal;
        let s = &data().signs[sign];
        let width = area.width().min(1040.0);
        let area = Rect::from_center_size(area.center(), vec2(width, area.height()));
        let (left, right) = area.split_left_right_at_fraction(0.5);
        let now = ui.input(|i| i.time);
        let since = *self.work.since.get_or_insert(now);

        let board = left.shrink2(vec2(12.0, 40.0));
        let tablet = tracing::tablet_rect(board, &s.glyph);
        writing(ui, tablet, sign, since, env);
        let again = ui
            .interact(tablet, ui.scope_id().with("revoir"), Sense::click())
            .on_hover_text("Revoir le tracé")
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if again.clicked() {
            self.work.since = Some(now);
        }

        let mut done = false;
        let mut ui = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(
            pos2(right.left() + 24.0, tablet.top().min(area.bottom() - 480.0)),
            pos2(right.right(), right.bottom() - 16.0),
        )));
        let ui = &mut ui;
        let known = env.save.card(sign).is_some();
        let kicker = if known { "Rappel" } else { "Nouveau signe" };
        label(ui, kicker, bold(16.0), p.gold);
        label(
            ui,
            theme::convention(&s.name, env.eng()),
            title(48.0),
            p.text,
        );
        egui::ScrollArea::vertical()
            .max_height(ui.available_height() - 70.0)
            .show(ui, |ui| {
                sign_values(ui, sign, env);
                ui.add_space(8.0);
                paragraph(ui, &s.story, 18.0, p.text, env.eng());
            });
        ui.add_space(8.0);
        done |= button(ui, &p, "À moi de tracer", Look::Primary).clicked();
        (done || enter(ui)).then(passed)
    }

    fn trace(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        sign: usize,
        level: Level,
        env: &mut Env,
        locked: bool,
    ) -> Option<Outcome> {
        let p = env.pal;
        let s = &data().signs[sign];
        let calm = env.calm();
        let st = self
            .work
            .trace
            .get_or_insert_with(|| TraceState::new(sign, level));
        let ask = match level {
            Level::Guided => "Tracez le signe",
            Level::Faint => "Repassez le signe",
            Level::Memory => "Tracez de mémoire",
        };
        heading(ui, ask, &p);
        ui.vertical_centered(|ui| {
            let sense = s.main_sense().unwrap_or("syllabe");
            ui.label(theme::gloss_job(
                s.main_reading(),
                sense,
                26.0,
                p.log,
                p.muted,
                env.eng(),
            ));
        });
        let top = ui.min_rect().bottom() + 10.0;
        let board = Rect::from_min_max(pos2(area.left(), top), area.max);
        let tablet = tracing::tablet_rect(board, &s.glyph);
        let before = st.count().0;
        let finished = if locked {
            env.clay
                .tablet(ui.painter(), tablet, sign as u32, Tone::Fresh);
            let made = st.finished();
            clay::glyph(
                ui.painter(),
                &s.glyph,
                tracing::placement(&s.glyph, tablet),
                if made {
                    Ink::on(Tone::Fresh)
                } else {
                    Ink::Flat(theme::rgb(70, 34, 18).gamma_multiply(0.3))
                },
            );
            false
        } else {
            tracing::canvas(ui, tablet, st, env.clay, &p, calm)
        };
        self.wedges += (st.count().0 - before) as u64;
        let mut below = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(
            pos2(area.left(), area.bottom() + 12.0),
            pos2(area.right(), area.bottom() + BAR_HEIGHT),
        )));
        if !locked {
            tracing::caption(&mut below, st, &p);
            let skip = below
                .vertical_centered(|ui| link(ui, &p, "Passer ce tracé"))
                .inner
                .clicked();
            if skip {
                self.skipped.insert(sign);
                return Some(Outcome {
                    verdict: Verdict::Neutral,
                    title: Some("Tracé passé"),
                    explain: "Vous pourrez y revenir à l'atelier.".to_owned(),
                    about: Vec::new(),
                    stars: None,
                });
            }
        }
        finished.then(|| {
            self.traces.push((sign, st.precision()));
            let stars = st.stars();
            Outcome {
                verdict: Verdict::Right,
                title: None,
                explain: format!(
                    "Précision : {} %. {}",
                    (st.precision() * 100.0).round(),
                    match stars {
                        3 => "Une main de scribe.",
                        2 => "Le geste vient bien.",
                        _ => "Le signe est lisible, le geste s'affinera.",
                    }
                ),
                about: Vec::new(),
                stars: Some(stars),
            }
        })
    }

    fn choice(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        c: &Choice,
        env: &mut Env,
        locked: bool,
    ) -> Option<Outcome> {
        let p = env.pal;
        let compact = matches!(self.kind, Kind::Text(_));
        let mut ui = ui.new_child(UiBuilder::new().max_rect(area));
        let ui = &mut ui;
        heading(ui, c.ask, &p);
        let top = ui.min_rect().bottom() + 12.0;

        let signs = matches!(c.options[0], Opt::Sign(_));
        let columns = if signs {
            c.options.len()
        } else if compact || c.options.len() == 3 {
            1
        } else {
            2
        };
        let rows = c.options.len().div_ceil(columns);
        let gap = 14.0;
        let row_h = if signs {
            (area.height() * 0.30).clamp(110.0, 168.0)
        } else if compact {
            54.0
        } else {
            62.0
        };
        let grid_w = if signs {
            (area.width()).min(c.options.len() as f32 * 210.0)
        } else if compact {
            area.width()
        } else {
            area.width().min(if columns == 1 { 460.0 } else { 820.0 })
        };
        let grid_h = rows as f32 * row_h + (rows - 1) as f32 * gap;
        let board = Rect::from_min_max(
            pos2(area.left(), top),
            pos2(area.right(), area.bottom() - grid_h - 28.0),
        );
        prompt(ui, board, &c.prompt, env);

        let grid = Rect::from_min_size(
            pos2(area.center().x - grid_w / 2.0, board.bottom() + 24.0),
            vec2(grid_w, grid_h),
        );
        let cell = vec2(
            (grid_w - gap * (columns - 1) as f32) / columns as f32,
            row_h,
        );
        let mut picked = None;
        for (i, o) in c.options.iter().enumerate() {
            let (r, k) = (i / columns, i % columns);
            let rect = Rect::from_min_size(
                grid.min + vec2(k as f32 * (cell.x + gap), r as f32 * (cell.y + gap)),
                cell,
            );
            let state = match self.work.picked {
                None => Mood::Open,
                Some(_) if i == c.answer => Mood::Right,
                Some(x) if x == i => Mood::Wrong,
                Some(_) => Mood::Off,
            };
            if option(ui, rect, i, o, state, env) && !locked {
                picked = Some(i);
            }
        }
        if !locked && let Some(i) = theme::digit(ui).filter(|i| *i < c.options.len()) {
            picked = Some(i);
        }
        if self.work.picked.is_some() {
            return None;
        }
        picked.map(|i| {
            self.work.picked = Some(i);
            Outcome::answer(i == c.answer, c.explain.clone(), c.about.clone())
        })
    }

    fn matching(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        pairs: &[(usize, String)],
        env: &mut Env,
        locked: bool,
    ) -> Option<Outcome> {
        let p = env.pal;
        let now = ui.input(|i| i.time);
        heading(ui, "Associez chaque signe à sa lecture", &p);
        if self.work.order.is_empty() {
            self.work.order = (0..pairs.len()).collect();
            self.rng.shuffle(&mut self.work.order);
        }
        let under = ui.min_rect().bottom() + 24.0;
        let gap = 18.0;
        let n = pairs.len() as f32;
        let w = ((area.width().min(900.0) - gap * (n - 1.0)) / n).min(200.0);
        let left = area.center().x - (w * n + gap * (n - 1.0)) / 2.0;
        let tile_h = ((area.bottom() - under) * 0.5).clamp(120.0, 180.0);
        let block = tile_h + 40.0 + 62.0 + 44.0;
        let top = under + ((area.bottom() - under - block) * 0.5).max(0.0);
        let shake = |i: usize, st: &Work| match st.shake {
            Some((j, t)) if i == j && now - t < 0.35 => {
                ((now - t) * 50.0).sin() as f32 * 5.0 * (1.0 - (now - t) as f32 / 0.35)
            }
            _ => 0.0,
        };
        // Les deux moitiés d'une paire fausse rougissent un instant.
        let slipped = |i: usize, st: &Work, reading: bool| {
            st.shake
                .is_some_and(|(j, t)| now - t < 0.6 && i == if reading { j } else { st.slip_sign })
        };
        for (i, (sign, _)) in pairs.iter().enumerate() {
            let rect = Rect::from_min_size(pos2(left + i as f32 * (w + gap), top), vec2(w, tile_h));
            let state = if self.work.matched.contains(&i) {
                Mood::Right
            } else if self.work.chosen == Some(i) {
                Mood::Chosen
            } else if slipped(i, &self.work, false) {
                Mood::Slip
            } else {
                Mood::Open
            };
            let clicked = option(ui, rect, 100 + i, &Opt::Sign(*sign), state, env);
            if clicked && !locked && state != Mood::Right {
                self.work.chosen = Some(i);
            }
        }
        let order = self.work.order.clone();
        let mut finished = false;
        for (k, &i) in order.iter().enumerate() {
            let dx = shake(i, &self.work);
            let rect = Rect::from_min_size(
                pos2(left + k as f32 * (w + gap) + dx, top + tile_h + 40.0),
                vec2(w, 62.0),
            );
            let state = if self.work.matched.contains(&i) {
                Mood::Right
            } else if self.work.reading == Some(i) {
                Mood::Chosen
            } else if slipped(i, &self.work, true) {
                Mood::Slip
            } else {
                Mood::Open
            };
            let clicked = option(
                ui,
                rect,
                200 + i,
                &Opt::Translit(pairs[i].1.clone()),
                state,
                env,
            );
            if clicked && !locked && state != Mood::Right {
                self.work.reading = Some(i);
            }
        }
        // On peut commencer par le signe ou par la lecture.
        if let (Some(c), Some(i)) = (self.work.chosen, self.work.reading) {
            self.work.chosen = None;
            self.work.reading = None;
            if c == i {
                self.work.matched.push(i);
                finished = self.work.matched.len() == pairs.len();
            } else {
                self.work.slips += 1;
                self.work.shake = Some((i, now));
                self.work.slip_sign = c;
                self.wrong.insert(pairs[c].0);
                if !self.work.missed.contains(&pairs[c].0) {
                    self.work.missed.push(pairs[c].0);
                }
            }
        }
        if self.work.shake.is_some_and(|s| now - s.1 < 0.7) {
            ui.ctx().request_repaint();
        }
        if !locked && self.work.matched.is_empty() {
            ui.painter().text(
                pos2(area.center().x, top + tile_h + 132.0),
                Align2::CENTER_CENTER,
                "Touchez un signe, puis sa lecture.",
                body(17.0),
                p.muted,
            );
        }
        if !finished {
            return None;
        }
        let missed = std::mem::take(&mut self.work.missed);
        if missed.is_empty() {
            return Some(Outcome::answer(
                true,
                "Toutes les paires du premier coup.".to_owned(),
                Vec::new(),
            ));
        }
        // Les signes hésitants sont redemandés avant la fin de la séance.
        self.errors += 1;
        let known: Vec<usize> = pairs.iter().map(|x| x.0).collect();
        let names: Vec<&str> = missed
            .iter()
            .map(|&s| data().signs[s].name.as_str())
            .collect();
        let explain = format!("À revoir dans un instant : {}.", names.join(", "));
        for s in missed {
            let c = exercise::sign_to_reading(&mut self.rng, s, &known);
            self.queue.push_back(Item {
                step: Step::Choice(c),
                retry: true,
                line: 0,
            });
            self.total += 1;
        }
        Some(Outcome {
            verdict: Verdict::Neutral,
            title: Some("Paires retrouvées"),
            explain,
            about: Vec::new(),
            stars: None,
        })
    }

    fn build(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        word: usize,
        tiles: &[usize],
        env: &mut Env,
        locked: bool,
    ) -> Option<Outcome> {
        let p = env.pal;
        let w = &data().words[word];
        let goal = w.phrase.signs();
        heading(ui, "Écrivez ce mot, signe après signe", &p);
        ui.vertical_centered(|ui| {
            ui.label(translit_job(&w.phrase.text, 34.0, p.text, env.eng()));
            label(ui, &w.fr, body(19.0), p.muted);
        });
        let under = ui.min_rect().bottom() + 20.0;
        let h = (area.height() * 0.24).clamp(100.0, 140.0);
        let block = h + 20.0 + 34.0 + 108.0 + 56.0;
        let top = under + ((area.bottom() - under - block) * 0.4).max(0.0);
        let strip_w = (goal.len() as f32 * 130.0 + 60.0).min(area.width());
        let strip = Rect::from_min_size(
            pos2(area.center().x - strip_w / 2.0, top),
            vec2(strip_w, h + 20.0),
        );
        env.clay
            .tablet(ui.painter(), strip, word as u32, Tone::Fresh);
        let slot = (strip_w - 50.0) / goal.len() as f32;
        for (i, &wanted) in goal.iter().enumerate() {
            let r = Rect::from_min_size(
                pos2(strip.left() + 25.0 + i as f32 * slot, strip.top()),
                vec2(slot, strip.height()),
            );
            if let Some(&t) = self.work.placed.get(i) {
                let s = tiles[t];
                let bad = locked && s != wanted;
                let ink = if bad {
                    Ink::Flat(theme::rgb(160, 40, 24))
                } else {
                    Ink::on(Tone::Fresh)
                };
                clay::glyph_in(
                    ui.painter(),
                    clay::sign_glyph(s),
                    r.shrink2(vec2(10.0, 30.0)),
                    ink,
                );
            } else {
                ui.painter().hline(
                    r.shrink(14.0).x_range(),
                    r.bottom() - 26.0,
                    Stroke::new(2.0, theme::rgb(120, 78, 46).gamma_multiply(0.6)),
                );
            }
        }
        let n = tiles.len() as f32;
        let gap = 12.0;
        let tw = ((area.width().min(960.0) - gap * (n - 1.0)) / n).min(136.0);
        let left = area.center().x - (tw * n + gap * (n - 1.0)) / 2.0;
        let made: Vec<usize> = self.work.placed.iter().map(|&i| tiles[i]).collect();
        if locked && made != goal {
            // La correction : le mot juste, sous la tentative.
            let line = ClayLine::fitted(&w.phrase, 86.0, area.width() - 80.0);
            let size = vec2(line.width + 60.0, 112.0);
            let right =
                Rect::from_center_size(pos2(area.center().x, strip.bottom() + 34.0 + 56.0), size);
            env.clay.tablet(ui.painter(), right, 1, Tone::Fresh);
            ui.painter().rect_stroke(
                right.expand(3.0),
                20,
                Stroke::new(4.0, p.green),
                StrokeKind::Outside,
            );
            line.paint(
                ui.painter(),
                pos2(right.left() + 30.0, right.center().y - line.height / 2.0),
                |_| Ink::on(Tone::Fresh),
            );
            return None;
        }
        let digit = theme::digit(ui);
        for (i, &s) in tiles.iter().enumerate() {
            let rect = Rect::from_min_size(
                pos2(left + i as f32 * (tw + gap), strip.bottom() + 34.0),
                vec2(tw, 108.0),
            );
            let used = self.work.placed.contains(&i);
            let mood = if used { Mood::Off } else { Mood::Open };
            let by_key = digit == Some(i);
            if (option(ui, rect, i, &Opt::Sign(s), mood, env) || by_key)
                && !used
                && !locked
                && self.work.placed.len() < goal.len()
            {
                self.work.placed.push(i);
            }
        }
        let mut below = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(
            pos2(area.left(), strip.bottom() + 156.0),
            vec2(area.width(), 40.0),
        )));
        if !locked
            && !self.work.placed.is_empty()
            && self.work.placed.len() < goal.len()
            && (pressed(ui, Key::Backspace)
                || below
                    .vertical_centered(|ui| link(ui, &p, "Effacer le dernier signe"))
                    .inner
                    .clicked())
        {
            self.work.placed.pop();
        }
        if locked || self.work.placed.len() < goal.len() {
            return None;
        }
        let made: Vec<usize> = self.work.placed.iter().map(|&i| tiles[i]).collect();
        let names: Vec<&str> = goal
            .iter()
            .map(|&s| data().signs[s].name.as_str())
            .collect();
        let right = made == goal;
        let explain = match &w.note {
            Some(n) if right => n.clone(),
            _ => format!("Dans l'ordre : {}.", names.join(", ")),
        };
        Some(Outcome::answer(right, explain, goal))
    }

    fn typing(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        sign: usize,
        env: &mut Env,
        locked: bool,
    ) -> Option<Outcome> {
        let p = env.pal;
        let s = &data().signs[sign];
        heading(ui, "Écrivez une lecture de ce signe", &p);
        let top = ui.min_rect().bottom() + 12.0;
        let board = Rect::from_min_max(
            pos2(area.left(), top),
            pos2(area.right(), area.bottom() - 170.0),
        );
        prompt(ui, board, &Prompt::Sign(sign), env);
        let mut submit = false;
        let mut below = ui.new_child(UiBuilder::new().max_rect(Rect::from_center_size(
            pos2(area.center().x, board.bottom() + 90.0),
            vec2(460.0, 150.0),
        )));
        below.vertical_centered(|ui| {
            let field = ui.add_enabled(
                !locked,
                egui::TextEdit::singleline(&mut self.work.typed)
                    .font(translit(28.0))
                    .align(Align2::CENTER_CENTER)
                    .margin(vec2(12.0, 8.0))
                    .desired_width(320.0)
                    .hint_text("lecture"),
            );
            submit |= field.lost_focus() && pressed(ui, Key::Enter);
            // Le champ reprend toujours la main si rien d'autre ne l'a.
            let idle = !submit || self.work.typed.trim().is_empty();
            if !locked && ui.is_enabled() && idle && ui.memory(|m| m.focused().is_none()) {
                field.request_focus();
            }
            label(
                ui,
                "š : sh ou sz   ·   ĝ : g ou j   ·   ḫ : h   ·   indices facultatifs",
                body(15.0),
                p.muted,
            );
            if !locked {
                submit |= button(ui, &p, "Vérifier", Look::Primary).clicked();
            }
        });
        if locked || !submit || self.work.typed.trim().is_empty() {
            return None;
        }
        Some(Outcome::answer(
            exercise::typed_right(sign, &self.work.typed),
            format!("{} se lit : {}.", s.name, s.readings().join(", ")),
            vec![sign],
        ))
    }

    // ───────────── Fin de séance ─────────────

    fn reveal(&mut self, ui: &mut Ui, area: Rect, env: &mut Env) -> bool {
        let Kind::Text(t) = self.kind else {
            return true;
        };
        let p = env.pal;
        let text = &data().texts[t];
        let (left, right) = area.split_left_right_at_fraction(0.52);
        text_tablet(ui, left.shrink(8.0), t, None, env);
        let mut ui = ui.new_child(
            UiBuilder::new().max_rect(right.shrink2(vec2(24.0, 24.0)).with_max_x(right.right())),
        );
        let ui = &mut ui;
        label(ui, "Vous venez de lire", bold(16.0), p.gold);
        label(ui, &text.title, title(38.0), p.text);
        ui.add_space(4.0);
        let mut done = false;
        egui::ScrollArea::vertical()
            .max_height(ui.available_height() - 76.0)
            .show(ui, |ui| {
                paragraph(ui, &format!("« {} »", text.full), 21.0, p.text, env.eng());
                ui.add_space(10.0);
                paragraph(ui, &text.context, 17.0, p.muted, env.eng());
                label(
                    ui,
                    format!("{} · {}", text.kind, text.source),
                    body(15.0),
                    p.muted,
                );
            });
        ui.add_space(12.0);
        done |= button(ui, &p, "Terminer la lecture", Look::Primary).clicked();
        done || enter(ui)
    }

    fn report(&mut self, ui: &mut Ui, full: Rect, env: &mut Env) -> Next {
        let p = env.pal;
        let kind = self.kind;
        let Phase::Report(r) = &mut self.phase else {
            return Next::Stay;
        };
        let now = ui.input(|i| i.time);
        let age = (now - *r.since.get_or_insert(now)) as f32;
        if !env.calm() && age < 3.6 {
            falling_grain(ui, full, age, &p);
            ui.ctx().request_repaint();
        }
        let mut leave = false;
        let mut then = None;
        let onward = match kind {
            Kind::Lesson(_) | Kind::Text(_) => env
                .save
                .unread()
                .map(|t| (Kind::Text(t), "Déchiffrer une tablette"))
                .or_else(|| {
                    let l = env.save.next_lesson();
                    (l < data().lessons.len()).then_some((Kind::Lesson(l), "Leçon suivante"))
                }),
            _ => None,
        };
        egui::ScrollArea::vertical().show(ui, |ui| {
            let height = 400.0
                + if r.learned.is_empty() { 0.0 } else { 150.0 }
                + 74.0 * (r.seals.len() + usize::from(r.rank.is_some())) as f32;
            ui.add_space(((full.height() - height) * 0.45).max(28.0));
            ui.vertical_centered(|ui| {
                let head = match kind {
                    Kind::Lesson(_) => "Leçon terminée",
                    Kind::Review => "Révision terminée",
                    Kind::Practice => "Entraînement terminé",
                    Kind::Text(_) => "Tablette déchiffrée",
                };
                label(ui, head, title(50.0), p.text);
                let (rect, _) = ui.allocate_exact_size(vec2(260.0, 84.0), Sense::hover());
                theme::stars(ui.painter(), &p, rect.center(), 30.0, r.stars);
                ui.add_space(6.0);
                let (rect, _) = ui.allocate_exact_size(vec2(520.0, 64.0), Sense::hover());
                let c = rect.center();
                icon(
                    ui.painter(),
                    Icon::Grain,
                    c - vec2(170.0, 0.0),
                    17.0,
                    p.gold,
                );
                theme::stat(
                    ui.painter(),
                    &p,
                    c - vec2(140.0, 0.0),
                    &format!("+ {}", r.earned),
                    "sila₃ d'orge",
                );
                icon(ui.painter(), Icon::Sun, c + vec2(66.0, 0.0), 17.0, p.gold);
                theme::stat(
                    ui.painter(),
                    &p,
                    c + vec2(96.0, 0.0),
                    &r.streak.to_string(),
                    if r.streak > 1 {
                        "jours de suite"
                    } else {
                        "jour de pratique"
                    },
                );
                if !r.learned.is_empty() {
                    ui.add_space(20.0);
                    label(ui, "Signes appris", bold(16.0), p.gold);
                    let n = r.learned.len() as f32;
                    let (rect, _) =
                        ui.allocate_exact_size(vec2(n * 132.0 - 12.0, 104.0), Sense::hover());
                    for (i, &s) in r.learned.iter().enumerate() {
                        let tile = Rect::from_min_size(
                            rect.min + vec2(i as f32 * 132.0, 0.0),
                            vec2(120.0, 100.0),
                        );
                        sign_tile(ui, tile, s, Tone::Fresh, env);
                    }
                }
                if let Some(rank) = r.rank {
                    ui.add_space(14.0);
                    award(ui, &p, "Nouveau rang", |ui| {
                        ui.label(translit_job(RANKS[rank].0, 24.0, p.text, env.eng()));
                        label(ui, RANKS[rank].1, body(17.0), p.muted);
                    });
                }
                for s in &r.seals {
                    ui.add_space(14.0);
                    award(ui, &p, "Nouveau sceau", |ui| {
                        label(ui, s.title, title(24.0), p.text);
                        label(ui, s.hint, body(16.0), p.muted);
                    });
                }
                ui.add_space(26.0);
                match onward {
                    Some((k, name)) => {
                        let text = ui.painter().layout_no_wrap(
                            format!("{name}Terminer"),
                            bold(18.0),
                            p.text,
                        );
                        // Deux boutons, leurs marges et l'espace entre eux.
                        let w = text.size().x + 2.0 * 44.0 + 10.0;
                        ui.allocate_ui(vec2(w, 54.0), |ui| {
                            ui.horizontal(|ui| {
                                then = button(ui, &p, name, Look::Primary).clicked().then_some(k);
                                leave = button(ui, &p, "Terminer", Look::Quiet).clicked();
                            });
                        });
                    }
                    None => leave = button(ui, &p, "Terminer", Look::Primary).clicked(),
                }
                ui.add_space(20.0);
            });
        });
        // Un court délai évite de quitter avec la touche qui a clos la question.
        if leave || age > 0.4 && (enter(ui) || pressed(ui, Key::Escape)) {
            Next::Leave
        } else if let Some(k) = then {
            Next::Then(k)
        } else {
            Next::Stay
        }
    }
}

fn passed() -> Outcome {
    Outcome::answer(true, String::new(), Vec::new())
}

/// Mots que les signes d'une leçon permettent de lire.
fn new_words(lesson: usize) -> Vec<usize> {
    (0..data().words.len())
        .filter(|&w| data().words[w].lesson == lesson)
        .collect()
}

/// Les signes d'une leçon, chacun sur sa tablette, avec sa lecture et son sens.
fn sign_row(ui: &mut Ui, signs: &[usize], env: &mut Env) {
    let p = env.pal;
    let gap = 18.0;
    let n = signs.len() as f32;
    let w = ((ui.available_width() - gap * (n - 1.0)) / n).min(236.0);
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 104.0), Sense::hover());
    for (i, &s) in signs.iter().enumerate() {
        let sign = &data().signs[s];
        let cell = Rect::from_min_size(row.min + vec2(i as f32 * (w + gap), 4.0), vec2(w, 96.0));
        let tile = Rect::from_min_size(cell.min, vec2(104.0, 84.0));
        sign_tile(ui, tile, s, Tone::Fresh, env);
        let mut c = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(
            pos2(tile.right() + 12.0, cell.top() + 8.0),
            cell.max,
        )));
        c.spacing_mut().item_spacing.y = 0.0;
        let role = if sign.main_sense().is_some() {
            p.log
        } else {
            p.phon
        };
        c.label(translit_job(sign.main_reading(), 25.0, role, env.eng()));
        label(
            &mut c,
            sign.main_sense().unwrap_or("syllabe"),
            body(14.5),
            p.muted,
        );
    }
}

/// Paragraphe précédé d'un petit clou.
fn bullet(ui: &mut Ui, text: &str, env: &Env) {
    let p = env.pal;
    ui.horizontal_top(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
        let mut mesh = egui::Mesh::default();
        let y = r.center().y + 1.0;
        let nail = crate::data::Wedge::nail(pos2(r.left() + 2.0, y), pos2(r.right() - 2.0, y), 9.0);
        clay::press(&mut mesh, &nail, Ink::Flat(p.gold));
        ui.painter().add(mesh);
        paragraph(ui, text, 18.0, p.text, env.eng());
    });
}

/// Texte d'un point de lecture. Le premier montre les trois rôles sur des exemples.
pub fn note_body(ui: &mut Ui, unit: usize, size: f32, env: &Env) {
    let p = env.pal;
    paragraph(ui, &data().units[unit].note, size, p.text, env.eng());
    if unit != 0 {
        return;
    }
    ui.add_space(12.0);
    for (word, roles) in [
        ("an", vec![Role::Logogram]),
        ("mu-ni", vec![Role::Logogram, Role::Phonogram]),
        ("{d}utu", vec![Role::Determinative, Role::Logogram]),
    ] {
        let phrase = crate::data::parse(word);
        let line = ClayLine::new(&phrase, 52.0);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::hover());
        line.paint(ui.painter(), rect.left_top(), |it| {
            Ink::Flat(p.role(phrase.pieces[it.piece].role))
        });
        let g = ui
            .painter()
            .layout_job(phrase_job(&phrase, 26.0, &p, env.eng()));
        ui.painter().galley(
            pos2(rect.left() + 170.0, rect.center().y - g.size().y / 2.0),
            g,
            p.text,
        );
        let mut x = rect.left() + 270.0;
        for (i, r) in roles.iter().enumerate() {
            let text = if i > 0 {
                format!("+  {}", r.label())
            } else {
                r.label().to_owned()
            };
            let g = ui.painter().layout_no_wrap(text, bold(16.0), p.role(*r));
            let w = g.size().x;
            ui.painter()
                .galley(pos2(x, rect.center().y - g.size().y / 2.0), g, p.role(*r));
            x += w + 10.0;
        }
    }
}

/// Entrée, sauf si un élément de l'interface l'attend.
fn enter(ui: &Ui) -> bool {
    pressed(ui, Key::Enter) && ui.memory(|m| m.focused().is_none())
}

fn heading(ui: &mut Ui, s: &str, p: &Palette) {
    ui.add_space(8.0);
    ui.vertical_centered(|ui| label(ui, s, title(32.0), p.text));
}

pub fn centered(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui)) {
    let r = ui.available_rect_before_wrap();
    let rect = Rect::from_min_max(
        pos2(r.center().x - width / 2.0, r.top()),
        pos2(r.center().x + width / 2.0, r.bottom()),
    );
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect));
    add(&mut child);
    ui.advance_cursor_after_rect(child.min_rect());
}

fn award(ui: &mut Ui, p: &Palette, kind: &str, add: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(p.panel)
        .stroke(Stroke::new(1.0, p.gold))
        .corner_radius(12)
        .inner_margin(egui::Margin::symmetric(22, 10))
        .show(ui, |ui| {
            ui.set_width(420.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.vertical_centered(|ui| {
                label(ui, kind, bold(15.0), p.gold);
                add(ui);
            });
        });
}

/// Pluie de grains d'orge, la solde du scribe.
fn falling_grain(ui: &Ui, full: Rect, age: f32, p: &Palette) {
    let mut rng = Rng::new(42);
    for _ in 0..46 {
        let x = full.left() + rng.below(1000) as f32 / 1000.0 * full.width();
        let start = rng.below(1000) as f32 / 1000.0 * 1.2;
        let speed = 240.0 + rng.below(220) as f32;
        let spin = rng.below(100) as f32 / 100.0 * 6.0;
        let t = age - start;
        let y = full.top() - 20.0 + t * speed;
        if t < 0.0 || y > full.bottom() + 20.0 {
            continue;
        }
        let a = spin + t * 2.5;
        let (u, v) = (vec2(a.cos(), a.sin()), vec2(-a.sin(), a.cos()));
        let c = pos2(x + (t * 3.0 + spin).sin() * 14.0, y);
        let pts = (0..10)
            .map(|i| {
                let k = i as f32 / 10.0 * std::f32::consts::TAU;
                c + u * k.cos() * 8.0 + v * k.sin() * 3.4
            })
            .collect();
        ui.painter().add(egui::Shape::convex_polygon(
            pts,
            p.gold.gamma_multiply((3.6 - age).clamp(0.0, 1.0) * 0.85),
            Stroke::NONE,
        ));
    }
}

fn quit_dialog(ui: &Ui, p: &Palette) -> Option<bool> {
    let mut answer = None;
    let modal = egui::Modal::new(egui::Id::unique("quitter-seance"))
        .frame(
            egui::Frame::new()
                .fill(p.panel)
                .stroke(Stroke::new(1.0, p.line))
                .corner_radius(14)
                .inner_margin(26),
        )
        .show(ui.ctx(), |ui| {
            ui.set_width(400.0);
            label(ui, "Quitter la séance ?", title(30.0), p.text);
            label(
                ui,
                "Ce que vous avez fait depuis le début de cette séance ne sera pas compté.",
                body(17.0),
                p.muted,
            );
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if button(ui, p, "Continuer la séance", Look::Primary).clicked() {
                    answer = Some(false);
                }
                if button(ui, p, "Quitter", Look::Quiet).clicked() {
                    answer = Some(true);
                }
            });
        });
    if answer.is_none() && (modal.should_close() || ui.input(|i| i.key_pressed(Key::Enter))) {
        answer = Some(false);
    }
    answer
}

// ───────────────────────── Éléments partagés ─────────────────────────

/// Le signe s'écrit clou après clou, puis recommence.
pub fn writing(ui: &Ui, tablet: Rect, sign: usize, since: f64, env: &mut Env) {
    let g = clay::sign_glyph(sign);
    env.clay
        .tablet(ui.painter(), tablet, sign as u32, Tone::Fresh);
    let fit = tracing::placement(g, tablet);
    let n = g.wedges.len() as f32;
    let rate = (n / 2.6).clamp(2.2, 6.0);
    let t = if env.calm() {
        n
    } else {
        (ui.input(|i| i.time) - since) as f32 * rate
    };
    clay::glyph_progress(ui.painter(), g, fit, Tone::Fresh, t);
    if t < n {
        if let Some(w) = g.wedges.get(t as usize) {
            let k = t.fract();
            let at = fit.screen(w.head() + (w.tail() - w.head()) * k);
            tracing::stylus(ui.painter(), at, &env.pal);
        }
        ui.ctx().request_repaint();
    }
}

/// Liste des valeurs enseignées d'un signe, colorées selon leur rôle.
pub fn sign_values(ui: &mut Ui, sign: usize, env: &Env) {
    let p = &env.pal;
    let s = &data().signs[sign];
    let mut row = |reading: &str, sense: String, role: Role| {
        ui.horizontal(|ui| {
            let mut job = theme::gloss_job(reading, &sense, 27.0, p.role(role), p.text, env.eng());
            job.wrap.max_width = ui.available_width();
            ui.label(job).on_hover_text(role.label());
        });
    };
    for (r, sense) in &s.logs {
        row(r, sense.clone(), Role::Logogram);
    }
    let sounds: Vec<&str> = s.phons.iter().map(String::as_str).collect();
    if !sounds.is_empty() {
        let what = if sounds.len() > 1 {
            "syllabes"
        } else {
            "syllabe"
        };
        row(&sounds.join(", "), what.to_owned(), Role::Phonogram);
    }
    if let Some((r, how)) = &s.det {
        row(
            &format!("{{{r}}}"),
            format!("déterminatif : {how}"),
            Role::Determinative,
        );
    }
}

/// Petite tablette portant un signe.
pub fn sign_tile(ui: &Ui, rect: Rect, sign: usize, tone: Tone, env: &mut Env) {
    env.clay.tablet(ui.painter(), rect, sign as u32, tone);
    clay::glyph_in(
        ui.painter(),
        clay::sign_glyph(sign),
        rect.shrink2(vec2(rect.width() * 0.16, rect.height() * 0.2)),
        Ink::on(tone),
    );
}

fn prompt(ui: &Ui, board: Rect, what: &Prompt, env: &mut Env) {
    let p = env.pal;
    match what {
        Prompt::Sign(s) => {
            let g = clay::sign_glyph(*s);
            let h = board.height().min(300.0);
            let area = Rect::from_center_size(board.center(), vec2(board.width(), h));
            let tablet = tracing::tablet_rect(area, g);
            sign_tile(ui, tablet, *s, Tone::Fresh, env);
        }
        Prompt::Number(v) => {
            let g = number_glyph(*v, false);
            let h = board.height().min(240.0);
            let area = Rect::from_center_size(board.center(), vec2(board.width(), h));
            let tablet = tracing::tablet_rect(area, &g);
            env.clay.tablet(ui.painter(), tablet, *v, Tone::Fresh);
            clay::glyph_in(
                ui.painter(),
                &g,
                tablet.shrink(tablet.height() * 0.2),
                Ink::on(Tone::Fresh),
            );
        }
        Prompt::Phrase { phrase, focus } => {
            let h = (board.height() - 40.0).clamp(40.0, 150.0);
            let line = ClayLine::fitted(phrase, h, board.width() - 90.0);
            let size = vec2(line.width + 80.0, (line.height + 44.0).min(board.height()));
            let tablet = Rect::from_center_size(board.center(), size);
            env.clay
                .tablet(ui.painter(), tablet, phrase.text.len() as u32, Tone::Fresh);
            let at = pos2(tablet.left() + 40.0, tablet.center().y - line.height / 2.0);
            line.paint(ui.painter(), at, |it| {
                if *focus == Some(it.piece) {
                    Ink::Flat(theme::rgb(28, 62, 140))
                } else {
                    Ink::on(Tone::Fresh)
                }
            });
        }
        Prompt::Reading { text, sense } => {
            let big = ui
                .painter()
                .layout_job(translit_job(text, 74.0, p.log, env.eng()));
            let c = board.center();
            let lift = if sense.is_some() { 18.0 } else { 0.0 };
            ui.painter().galley(
                pos2(c.x - big.size().x / 2.0, c.y - big.size().y / 2.0 - lift),
                big,
                p.text,
            );
            if let Some(s) = sense {
                ui.painter().text(
                    c + vec2(0.0, 42.0),
                    Align2::CENTER_CENTER,
                    s,
                    body(21.0),
                    p.text,
                );
            }
        }
        Prompt::Sense(s) => {
            let g = ui
                .painter()
                .layout(s.clone(), title(46.0), p.text, board.width() * 0.9);
            ui.painter()
                .galley(board.center() - g.size() / 2.0, g, p.text);
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Mood {
    Open,
    Chosen,
    Right,
    Wrong,
    /// Fausse association, le temps d'un signal.
    Slip,
    Off,
}

/// Une réponse possible. Renvoie vrai si on la choisit.
fn option(ui: &mut Ui, rect: Rect, index: usize, o: &Opt, mood: Mood, env: &mut Env) -> bool {
    let p = env.pal;
    let name = match o {
        Opt::Sign(s) => format!("Signe {} ({})", index % 100 + 1, data().signs[*s].id),
        Opt::Translit(t) | Opt::Text(t) => t.clone(),
    };
    let sense = if matches!(mood, Mood::Open | Mood::Chosen | Mood::Slip) {
        Sense::click()
    } else {
        Sense::hover()
    };
    let resp = ui.interact(rect, ui.scope_id().with(("choix", index)), sense);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name.clone()));
    let hover = ui
        .ctx()
        .animate_bool(resp.id, resp.hovered() && mood == Mood::Open);
    let border = match mood {
        Mood::Open => blend(p.line, p.lapis, hover),
        Mood::Chosen => p.gold,
        Mood::Right => p.green,
        Mood::Wrong | Mood::Slip => p.red,
        Mood::Off => p.line,
    };
    let rect = rect.translate(vec2(0.0, -2.0 * hover));
    match o {
        Opt::Sign(s) => {
            let tone = if mood == Mood::Off {
                Tone::Dull
            } else {
                Tone::Fresh
            };
            sign_tile(ui, rect, *s, tone, env);
            if mood != Mood::Off && (mood != Mood::Open || hover > 0.0) {
                let w = if mood == Mood::Open { 2.0 * hover } else { 4.0 };
                ui.painter().rect_stroke(
                    rect.expand(3.0),
                    20,
                    Stroke::new(w, border),
                    StrokeKind::Outside,
                );
            }
            if index < 100 && mood == Mood::Open {
                ui.painter().text(
                    pos2(rect.center().x, rect.bottom() + 13.0),
                    Align2::CENTER_CENTER,
                    index + 1,
                    bold(14.0),
                    p.muted,
                );
            }
        }
        _ => {
            let fill = match mood {
                Mood::Right => blend(p.panel, p.green, 0.22),
                Mood::Wrong | Mood::Slip => blend(p.panel, p.red, 0.22),
                Mood::Off => p.bg,
                _ => blend(p.panel, p.raised, hover),
            };
            let w = if matches!(mood, Mood::Right | Mood::Wrong) {
                2.0
            } else {
                1.0
            };
            ui.painter()
                .rect(rect, 12, fill, Stroke::new(w, border), StrokeKind::Inside);
            let color = if mood == Mood::Off { p.muted } else { p.text };
            let room = rect.width() - if index < 100 { 72.0 } else { 20.0 };
            let make = |size: f32| {
                let mut job = match o {
                    Opt::Translit(t) => translit_job(t, size * 1.15, color, env.eng()),
                    Opt::Text(t) => theme::rich_job(t, size, color, room, env.eng()),
                    Opt::Sign(_) => unreachable!(),
                };
                job.wrap.max_width = room;
                job.halign = egui::Align::Center;
                ui.painter().layout_job(job)
            };
            // On réduit le corps si le texte ne tient pas.
            let mut size = 20.0;
            let mut g = make(size);
            while g.size().y > rect.height() - 10.0 && size > 13.0 {
                size -= 1.0;
                g = make(size);
            }
            let dx = if index < 100 { 12.0 } else { 0.0 };
            let at = pos2(rect.center().x + dx, rect.center().y - g.size().y / 2.0);
            ui.painter().galley(at, g, color);
            if index < 100 {
                let k = Rect::from_center_size(
                    pos2(rect.left() + 27.0, rect.center().y),
                    Vec2::splat(24.0),
                );
                ui.painter()
                    .rect_stroke(k, 6, Stroke::new(1.0, p.line), StrokeKind::Inside);
                ui.painter().text(
                    k.center(),
                    Align2::CENTER_CENTER,
                    index + 1,
                    bold(14.0),
                    p.muted,
                );
            }
        }
    }
    theme::focus_ring(ui, &p, &resp, rect, 12);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// Tablette d'un texte entier. `current` : ligne en cours de déchiffrement.
/// Renvoie la lecture survolée, avec sa ligne et son emplacement.
pub fn text_tablet(
    ui: &mut Ui,
    area: Rect,
    text: usize,
    current: Option<usize>,
    env: &mut Env,
) -> Option<(usize, usize, Rect)> {
    let t = &data().texts[text];
    let n = t.lines.len() as f32;
    let pad = 26.0;
    let row = ((area.height() - pad * 2.0) / n).min(96.0);
    let h = row * 0.84;
    let inner = area.width() - 2.0 * pad - 10.0;
    let lines: Vec<ClayLine> = t
        .lines
        .iter()
        .map(|l| ClayLine::fitted(&l.phrase, h, inner))
        .collect();
    let widest = lines.iter().map(|l| l.width).fold(180.0, f32::max);
    let tablet = Rect::from_center_size(
        area.center(),
        vec2(widest + 2.0 * pad + 10.0, row * n + pad * 2.0),
    );
    let tone = if t.kind.contains("Brique") {
        Tone::Baked
    } else {
        Tone::Fresh
    };
    env.clay.tablet(ui.painter(), tablet, text as u32, tone);
    let groove = theme::rgb(90, 50, 28).gamma_multiply(0.45);
    let shine = theme::rgb(255, 236, 206).gamma_multiply(0.35);
    let pointer = ui.input(|i| i.pointer.hover_pos());
    let mut hovered = None;
    for (i, line) in lines.iter().enumerate() {
        let y = tablet.top() + pad + i as f32 * row;
        let band = Rect::from_min_size(
            pos2(tablet.left() + 12.0, y),
            vec2(tablet.width() - 24.0, row),
        );
        if current == Some(i) {
            ui.painter()
                .rect_filled(band, 6, theme::rgb(255, 240, 200).gamma_multiply(0.30));
            ui.painter().rect_stroke(
                band,
                6,
                Stroke::new(2.0, theme::rgb(36, 72, 150)),
                StrokeKind::Inside,
            );
        }
        // Lignes tracées par le scribe entre les cases.
        if i > 0 {
            let x = band.shrink2(vec2(6.0, 0.0)).x_range();
            ui.painter().hline(x, y, Stroke::new(1.4, groove));
            ui.painter().hline(x, y + 1.4, Stroke::new(1.0, shine));
        }
        let at: Pos2 = pos2(tablet.left() + pad, y + (row - line.height) / 2.0);
        let mut focus = None;
        if current.is_none()
            && let Some(q) = pointer
        {
            for it in &line.items {
                let r = line.rect_of(it, at);
                if r.contains(q) && ui.rect_contains_pointer(r) {
                    focus = Some(it.piece);
                }
            }
        }
        let dim = current.is_some_and(|c| i > c);
        line.paint(ui.painter(), at, |it| {
            if focus == Some(it.piece) {
                Ink::Flat(theme::rgb(28, 62, 140))
            } else {
                Ink::Pressed {
                    clay: tone.color(),
                    depth: if dim { 0.55 } else { 1.0 },
                }
            }
        });
        if let Some(piece) = focus {
            let r = line
                .items
                .iter()
                .filter(|it| it.piece == piece)
                .map(|it| line.rect_of(it, at))
                .reduce(|a, b| a.union(b))
                .unwrap_or(band);
            hovered = Some((i, piece, r));
        }
    }
    hovered
}

/// Bulle d'explication d'une lecture.
pub fn piece_bubble(ui: &Ui, phrase: &Phrase, piece: usize, at: Rect, env: &Env) {
    let p = env.pal;
    let q = &phrase.pieces[piece];
    egui::Area::new(egui::Id::unique("bulle-lecture"))
        .order(egui::Order::Tooltip)
        .fixed_pos(at.center_bottom() + vec2(-110.0, 8.0))
        .constrain(true)
        .interactable(false)
        .show(ui.ctx(), |ui| {
            egui::Frame::new()
                .fill(p.panel)
                .stroke(Stroke::new(1.0, p.line))
                .corner_radius(10)
                .inner_margin(egui::Margin::symmetric(16, 10))
                .shadow(egui::Shadow {
                    offset: [0, 4],
                    blur: 16,
                    spread: 0,
                    color: Color32::from_black_alpha(90),
                })
                .show(ui, |ui| {
                    ui.set_max_width(280.0);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let names: Vec<String> = q
                        .marks
                        .iter()
                        .map(|m| match m {
                            Mark::Sign(s) => data().signs[*s].name.clone(),
                            Mark::Number { value, .. } => value.to_string(),
                        })
                        .collect();
                    ui.label(translit_job(&q.reading, 26.0, p.role(q.role), env.eng()));
                    label(
                        ui,
                        theme::convention(
                            &format!("{} · {}", names.join(" + "), q.role.label()),
                            env.eng(),
                        ),
                        body(14.5),
                        p.muted,
                    );
                    let gloss = data().gloss(q);
                    if !gloss.is_empty() {
                        paragraph(ui, &exercise::capitalize(&gloss), 16.5, p.text, env.eng());
                    }
                });
        });
}

/// Ligne translittérée en couleurs.
pub fn phrase_label(ui: &mut Ui, phrase: &Phrase, size: f32, env: &Env) {
    ui.label(phrase_job(phrase, size, &env.pal, env.eng()));
}

#[cfg(test)]
mod tests {
    //! Un élève virtuel joue des séances entières à travers l'interface.
    use super::*;
    use crate::progress::Settings;
    use crate::trace::ideal_gesture;
    use eframe::egui::{Event, Modifiers, PointerButton, RawInput};

    struct Bot {
        ctx: egui::Context,
        clay: Clay,
        save: Save,
        time: f64,
    }

    fn typed(key: Key) -> Vec<Event> {
        [true, false]
            .map(|pressed| Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            })
            .to_vec()
    }

    fn number(n: usize) -> Key {
        Key::from_name(&n.to_string()).unwrap()
    }

    impl Bot {
        fn new(lessons_done: usize) -> Bot {
            let ctx = egui::Context::default();
            theme::install_fonts(&ctx);
            let mut save = Save {
                settings: Settings {
                    calm: true,
                    ..Settings::default()
                },
                ..Save::default()
            };
            for l in 0..lessons_done {
                save.lessons.insert(l, 3);
                for &s in &data().lessons[l].signs {
                    save.learn(s, today());
                }
            }
            Bot {
                ctx,
                clay: Clay::default(),
                save,
                time: 0.0,
            }
        }

        fn frame(&mut self, session: &mut Session, events: Vec<Event>) -> Next {
            self.time += 0.5;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 680.0))),
                time: Some(self.time),
                events,
                ..RawInput::default()
            };
            let mut next = Next::Stay;
            let pal = Palette::of(self.save.settings.appearance);
            let mut output = self.ctx.clone().run_ui(input, |ui| {
                next = session.show(
                    ui,
                    &mut Env {
                        save: &mut self.save,
                        pal,
                        clay: &mut self.clay,
                    },
                );
            });
            // Sans écran, les textures ne servent à rien.
            output.textures_delta.clear();
            next
        }

        /// Fait ce qu'il faut pour réussir l'étape ; rate la première question si `slip`.
        fn answer(&mut self, session: &mut Session, slip: bool) {
            match session.queue.front().unwrap().step.clone() {
                Step::Opening(_) | Step::Note(_) | Step::Intro(_) => {
                    self.frame(session, typed(Key::Enter));
                }
                Step::Choice(c) => {
                    let n = if slip {
                        (c.answer + 1) % c.options.len()
                    } else {
                        c.answer
                    };
                    self.frame(session, typed(number(n + 1)));
                }
                Step::Type(s) => {
                    session.work.typed = data().signs[s].main_reading().to_owned();
                    self.frame(session, typed(Key::Enter));
                }
                Step::Match(pairs) => {
                    for i in 0..pairs.len() {
                        session.work.chosen = Some(i);
                        session.work.reading = Some(i);
                        self.frame(session, vec![]);
                    }
                }
                Step::Build { word, tiles } => {
                    let mut left: Vec<Option<usize>> = tiles.into_iter().map(Some).collect();
                    for s in data().words[word].phrase.signs() {
                        let i = left.iter().position(|t| *t == Some(s)).unwrap();
                        left[i] = None;
                        self.frame(session, typed(number(i + 1)));
                    }
                }
                Step::Trace { sign, .. } => {
                    let g = clay::sign_glyph(sign);
                    for w in &g.wedges {
                        let area = session.work.trace.as_ref().unwrap().area.unwrap();
                        let fit = tracing::placement(g, area);
                        let (from, to) = ideal_gesture(w);
                        // Appui et relâchement dans la même image, le cas le plus dur.
                        let click = |pos, pressed| Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        };
                        let (from, to) = (fit.screen(from), fit.screen(to));
                        self.frame(
                            session,
                            vec![
                                Event::PointerMoved(from),
                                click(from, true),
                                Event::PointerMoved(to),
                                click(to, false),
                            ],
                        );
                    }
                }
            }
        }

        fn play(&mut self, mut session: Session, mut slip: bool) -> Session {
            for _ in 0..400 {
                self.frame(&mut session, vec![]);
                match session.phase {
                    Phase::Report(_) => return session,
                    Phase::Reveal | Phase::Recap => {
                        self.frame(&mut session, typed(Key::Enter));
                    }
                    Phase::Play => {
                        let graded = session.queue.front().unwrap().step.graded();
                        let choice = matches!(session.queue.front().unwrap().step, Step::Choice(_));
                        let done = session.done;
                        self.answer(&mut session, slip && choice);
                        if !graded {
                            continue;
                        }
                        // La correction reste à l'écran tant qu'on ne l'a pas lue.
                        let f = session.feedback.as_ref().expect("correction affichée");
                        let wrong = f.verdict == Verdict::Wrong;
                        assert_eq!(wrong, slip && choice, "{}", f.text);
                        assert!(!f.text.is_empty());
                        assert_eq!(session.done, done);
                        slip &= !choice;
                        self.frame(&mut session, typed(Key::Enter));
                        assert_eq!(session.done, done + 1);
                    }
                }
            }
            panic!("séance interminable")
        }
    }

    #[test]
    fn a_perfect_lesson_teaches_its_signs() {
        for lesson in [0, 4, 33] {
            let mut bot = Bot::new(lesson);
            let session = Session::lesson(lesson, &bot.save, Rng::new(lesson as u64 + 1));
            let end = bot.play(session, false);
            assert_eq!(end.errors, 0);
            assert_eq!(bot.save.lessons[&lesson], 3);
            assert!(bot.save.xp > 25);
            for &s in &data().lessons[lesson].signs {
                let c = bot.save.card(s).unwrap();
                assert!(c.right > 0 && c.wrong == 0 && c.traced > 0 && c.best_trace > 0.8);
            }
        }
    }

    #[test]
    fn a_missed_question_comes_back() {
        let mut bot = Bot::new(1);
        let session = Session::lesson(1, &bot.save, Rng::new(9));
        let steps = session.total;
        let end = bot.play(session, true);
        assert_eq!((end.errors, end.total), (1, steps + 1));
    }

    #[test]
    fn reviews_and_texts_can_be_finished() {
        let mut bot = Bot::new(34);
        for seed in 1..4 {
            let signs: Vec<usize> = (0..12).map(|i| (i * 7 + seed * 5) % 106).collect();
            let session = Session::review(signs, &bot.save, false, Rng::new(seed as u64));
            bot.play(session, false);
        }
        for text in [0, 14, 18] {
            bot.play(Session::text(text, Rng::new(3)), false);
            assert_eq!(bot.save.texts[&data().texts[text].id], 3);
        }
    }

    #[test]
    fn nothing_answers_under_the_quit_dialog() {
        let mut bot = Bot::new(0);
        let mut session = Session::lesson(0, &bot.save, Rng::new(1));
        bot.frame(&mut session, vec![]);
        bot.frame(&mut session, typed(Key::Escape));
        assert!(session.confirm_quit);
        // Entrée referme le dialogue, sans faire avancer la leçon.
        bot.frame(&mut session, typed(Key::Enter));
        assert!(!session.confirm_quit);
        assert_eq!(session.done, 0);
    }
}
