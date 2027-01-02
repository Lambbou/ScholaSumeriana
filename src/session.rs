//! Déroulement d'une séance : leçon, révision ou lecture d'un texte.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use eframe::egui::{
    self, Align2, Color32, Key, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2,
    vec2,
};

use crate::clay::{self, Clay, ClayLine, Ink, Tone};
use crate::data::{Mark, Phrase, Role, data, number_glyph};
use crate::exercise::{self, Choice, Opt, Prompt, Rng, Step};
use crate::phonetics;
use crate::progress::{RANKS, SESSIONS, Save, Seal, today};
use crate::theme::{
    self, Icon, Look, Palette, blend, body, bold, button, icon, label, link, paragraph, phrase_job,
    pressed, title, translit, translit_job,
};
use crate::trace::Level;
use crate::tracing::{self, TraceState};
use crate::voice::{self, Say, Voice};

/// Ce dont chaque écran a besoin.
pub struct Env<'a> {
    pub save: &'a mut Save,
    pub pal: Palette,
    pub clay: &'a mut Clay,
    pub voice: &'a mut Voice,
}

impl Env<'_> {
    pub fn eng(&self) -> bool {
        self.save.settings.eng
    }
    /// Fait entendre `what`, si la voix est active.
    pub fn say(&mut self, owner: u64, what: &Say) {
        if self.save.settings.voice {
            self.voice.say(owner, what);
        }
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
    /// Aide à l'écoute demandée.
    helped: bool,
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

/// Où en est la leçon que l'on vient de travailler.
struct Standing {
    sessions: usize,
    /// Déjà travaillée plus tôt dans la journée.
    again: bool,
    acquired: bool,
    /// Elle était acquise avant cette séance.
    before: bool,
}

pub struct Report {
    stars: u8,
    earned: u32,
    learned: Vec<usize>,
    standing: Option<Standing>,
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
    /// Dernière chose dite, que la barre d'espace répète.
    said: Option<Say>,
    /// Étape dont le son d'ouverture a déjà été joué.
    announced: Option<usize>,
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
    say: Option<Say>,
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
            say: None,
        }
    }

    fn saying(mut self, what: Option<Say>) -> Outcome {
        self.say = what;
        self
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
            said: None,
            announced: None,
        }
    }

    pub fn lesson(lesson: usize, save: &Save, voice: bool, mut rng: Rng) -> Session {
        // La première fois, on découvre ; ensuite, on se souvient.
        let done = save.sessions(lesson);
        let known = data().lessons[lesson]
            .signs
            .iter()
            .all(|&s| save.card(s).is_some());
        let steps = if known && save.lessons.contains_key(&lesson) {
            let session = done + usize::from(!save.worked_on(lesson, today()));
            exercise::return_to(&mut rng, lesson, session.max(2), save, voice)
        } else {
            exercise::lesson(&mut rng, lesson, save, voice)
        };
        Session::new(
            Kind::Lesson(lesson),
            steps,
            data().lessons[lesson].signs.clone(),
            rng,
        )
    }

    pub fn review(
        signs: Vec<usize>,
        save: &Save,
        practice: bool,
        voice: bool,
        mut rng: Rng,
    ) -> Session {
        let steps = exercise::review(&mut rng, &signs, save, voice);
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

    // ───────────── Voix ─────────────

    fn say(&mut self, env: &mut Env, what: Say) {
        env.say(SESSION_VOICE, &what);
        self.said = Some(what);
    }

    /// Joue une seule fois le son qui accompagne l'arrivée d'une étape.
    fn announce(&mut self, env: &mut Env, what: Say, always: bool) {
        if self.announced != Some(self.done) {
            self.announced = Some(self.done);
            if always || env.save.settings.auto_voice {
                self.say(env, what);
            } else {
                self.said = Some(what);
            }
        }
    }

    /// Retire de la séance tout ce qui demande d'écouter.
    fn go_silent(&mut self) {
        let before = self.queue.len();
        self.queue.retain(|i| !i.step.needs_voice());
        self.total -= before - self.queue.len();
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
        } else if pressed(ui, Key::Space)
            && ui.memory(|m| m.focused().is_none())
            && let Some(what) = self.said.clone()
        {
            env.say(SESSION_VOICE, &what);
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
            Step::Return { lesson, session } => self.returning(ui, *lesson, *session, env),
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
            Step::Sounds => self.sounds(ui, env),
            Step::Aloud(word) => self.aloud(ui, area, *word, item.retry, env),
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
        if let Some(what) = out.say.clone() {
            self.said = Some(what.clone());
            if env.save.settings.auto_voice {
                env.say(SESSION_VOICE, &what);
            }
        }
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
        self.said = None;
        env.voice.stop();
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
        let mut standing = None;
        self.earned += 3 + 2 * u32::from(stars);
        env.save.wedges += self.wedges;
        if let Kind::Lesson(_) = self.kind {
            for &s in &self.signs {
                let wrong = self.wrong.contains(&s);
                if env.save.card(s).is_none() {
                    learned.push(s);
                } else if wrong || !self.skipped.contains(&s) {
                    // Une reprise vaut révision : le signe n'est pas redemandé deux fois.
                    env.save.review(s, !wrong, day);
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
                let before = env.save.acquired(l);
                let again = env.save.worked_on(l, day);
                env.save.log_lesson(l, day);
                standing = Some(Standing {
                    sessions: env.save.sessions(l),
                    again,
                    acquired: env.save.acquired(l),
                    before,
                });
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
            standing,
            seals,
            rank: (new_rank > rank).then_some(new_rank),
            streak: env.save.streak(day),
            since: None,
        });
    }

    fn feedback_bar(&self, ui: &mut Ui, full: Rect, env: &mut Env) -> bool {
        let Some(f) = &self.feedback else {
            return false;
        };
        let p = &env.pal.clone();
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
            pos2(rect.right() - 262.0, rect.bottom() - 6.0),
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
        if env.save.settings.voice
            && let Some(what) = &self.said
        {
            let at = Rect::from_center_size(
                pos2(rect.right() - 232.0, rect.center().y),
                Vec2::splat(42.0),
            );
            speaker_at(ui, at, env, "correction", what);
        }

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

    /// Guide de prononciation.
    fn sounds(&mut self, ui: &mut Ui, env: &mut Env) -> Option<Outcome> {
        let p = env.pal;
        let mut done = false;
        let width = ui.available_width().min(760.0);
        centered(ui, width, |ui| {
            ui.add_space(12.0);
            label(ui, "À voix haute", bold(16.0), p.gold);
            label(ui, "Prononcer le sumérien", title(40.0), p.text);
            ui.add_space(4.0);
            egui::ScrollArea::vertical()
                .max_height(ui.available_height() - 76.0)
                .show(ui, |ui| sound_guide(ui, env));
            ui.add_space(10.0);
            done = button(ui, &p, "J'ai compris", Look::Primary).clicked();
        });
        (done || enter(ui)).then(passed)
    }

    /// L'élève lit d'abord seul, puis écoute le modèle et se juge lui-même.
    fn aloud(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        word: usize,
        retry: bool,
        env: &mut Env,
    ) -> Option<Outcome> {
        let p = env.pal;
        let w = &data().words[word];
        heading(ui, "Lisez ce mot à voix haute", &p);
        let top = ui.min_rect().bottom() + 24.0;
        let heard = self.work.picked.is_some();
        let board = Rect::from_min_max(
            pos2(area.left(), top),
            pos2(area.right(), (top + 230.0).min(area.bottom() - 220.0)),
        );
        let mark = env.voice.now(SPELLING_VOICE);
        spoken_word(ui, board, &w.phrase, mark, env);
        let mut c = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(
            pos2(area.left(), board.bottom() + 20.0),
            area.max,
        )));
        let ui = &mut c;
        if !heard {
            let mut listen = false;
            ui.vertical_centered(|ui| {
                label(
                    ui,
                    "Prononcez-le, puis écoutez : signe après signe, et enfin d'un trait.",
                    body(18.0),
                    p.muted,
                );
                ui.add_space(12.0);
                listen = button(ui, &p, "Écouter le modèle", Look::Primary).clicked();
            });
            if listen || enter(ui) {
                self.work.picked = Some(0);
                spell(env, &w.phrase);
            }
            return None;
        }
        let mut verdict = None;
        ui.vertical_centered(|ui| {
            ui.label(phrase_job(&w.phrase, 32.0, &p, env.eng()));
            label(ui, pronunciation(&w.phrase, env.eng()), body(20.0), p.text);
            label(ui, &w.fr, body(17.0), p.muted);
        });
        ui.add_space(12.0);
        let widths = 418.0;
        ui.horizontal(|ui| {
            ui.add_space(((area.width() - widths) / 2.0).max(0.0));
            if button(ui, &p, "J'avais bien lu", Look::Primary).clicked() {
                verdict = Some(true);
            }
            if button(ui, &p, "À retravailler", Look::Quiet).clicked() {
                verdict = Some(false);
            }
            if button(ui, &p, "Réécouter", Look::Quiet).clicked() {
                spell(env, &w.phrase);
            }
        });
        if pressed(ui, Key::Space) && ui.memory(|m| m.focused().is_none()) {
            spell(env, &w.phrase);
        }
        if verdict.is_none() && enter(ui) {
            verdict = Some(true);
        }
        let good = verdict?;
        if !retry {
            self.earned += 1;
            if !good {
                // Le mot revient une fois avant la fin de la séance.
                self.queue.push_back(Item {
                    step: Step::Aloud(word),
                    retry: true,
                    line: 0,
                });
                self.total += 1;
            }
        }
        Some(passed())
    }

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

    /// Ouverture d'une séance de reprise. On ne montre pas les réponses.
    fn returning(
        &mut self,
        ui: &mut Ui,
        lesson: usize,
        session: usize,
        env: &mut Env,
    ) -> Option<Outcome> {
        let l = &data().lessons[lesson];
        let p = env.pal;
        let text = match session {
            2 => {
                "Vous avez découvert ces signes lors d'une première séance. Cette fois, plus de présentation : retrouvez-les par vous-même. L'effort de s'en souvenir est justement ce qui les ancre, alors prenez le temps de chercher avant de répondre."
            }
            3 => {
                "Troisième séance. Vous écrirez les lectures au clavier et tracerez les signes de mémoire. À la fin, la leçon sera acquise et la suivante s'ouvrira."
            }
            _ => {
                "Cette leçon est acquise. Une reprise, une ou deux semaines plus tard, suffit à l'installer durablement."
            }
        };
        let mut done = false;
        let width = ui.available_width().min(720.0);
        centered(ui, width, |ui| {
            ui.add_space(36.0);
            label(
                ui,
                format!("Chapitre {} · Leçon {}", l.unit + 1, l.rank + 1),
                bold(16.0),
                p.gold,
            );
            label(ui, &l.title, title(42.0), p.text);
            ui.add_space(4.0);
            if session <= SESSIONS {
                let (r, _) = ui.allocate_exact_size(vec2(260.0, 34.0), Sense::hover());
                sessions_mark(
                    ui.painter(),
                    &p,
                    r.left_center() + vec2(8.0, 0.0),
                    session - 1,
                );
                ui.painter().text(
                    r.left_center() + vec2(70.0, 0.0),
                    Align2::LEFT_CENTER,
                    format!("Séance {session} sur {SESSIONS}"),
                    bold(17.0),
                    p.text,
                );
                ui.add_space(6.0);
            }
            paragraph(ui, text, 19.0, p.text, env.eng());
            ui.add_space(16.0);
            done = button(ui, &p, "Commencer la séance", Look::Primary).clicked();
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
        self.announce(env, exercise::sign_sound(sign), false);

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
                    say: None,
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
                say: Some(exercise::sign_sound(sign)),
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
        if let Prompt::Sound(what) = &c.prompt {
            self.announce(env, what.clone(), true);
        }

        let signs = matches!(c.options[0], Opt::Sign(_));
        let words = matches!(c.options[0], Opt::Word(_));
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
        } else if words {
            96.0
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
        if let Prompt::Sound(what) = &c.prompt
            && !locked
        {
            let mut aid = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(
                pos2(area.left(), board.bottom() - 92.0),
                vec2(area.width(), 60.0),
            )));
            let help = aid
                .vertical_centered(|ui| {
                    if self.work.helped {
                        let text = format!("On entend à peu près « {} »", heard(what));
                        label(ui, text, body(20.0), p.text);
                    }
                    let name = if self.work.helped {
                        "Répéter encore"
                    } else {
                        "Aide : répéter"
                    };
                    link(ui, &p, name)
                })
                .inner;
            if help.clicked() {
                self.work.helped = true;
                env.voice.play(SESSION_VOICE, &voice::help_cues(what));
            }
            let mut corner = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(
                pos2(area.left(), board.bottom() - 28.0),
                vec2(area.width(), 28.0),
            )));
            if corner
                .vertical_centered(|ui| link(ui, &p, "Je ne peux pas écouter"))
                .inner
                .clicked()
            {
                self.go_silent();
                return Some(Outcome {
                    verdict: Verdict::Neutral,
                    title: Some("Sans le son"),
                    explain: "Les questions d'écoute sont retirées de cette séance.".to_owned(),
                    about: Vec::new(),
                    stars: None,
                    say: None,
                });
            }
        }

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
            Outcome::answer(i == c.answer, c.explain.clone(), c.about.clone()).saying(c.say.clone())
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
                let sound = crate::phonetics::reading(&pairs[i].1);
                env.say(SESSION_VOICE, &Say::Sound(sound));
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
            say: None,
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
        Some(Outcome::answer(right, explain, goal).saying(Some(Say::Phrase(w.phrase.clone()))))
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
        Some(
            Outcome::answer(
                exercise::typed_right(sign, &self.work.typed),
                format!("{} se lit : {}.", s.name, s.readings().join(", ")),
                vec![sign],
            )
            .saying(Some(exercise::sign_sound(sign))),
        )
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
        ui.horizontal(|ui| {
            done |= button(ui, &p, "Terminer la lecture", Look::Primary).clicked();
            listen_to_text(ui, t, env);
        });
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
                    // Une leçon déjà faite aujourd'hui attendra demain.
                    let l = env.save.next_lesson();
                    (l < data().lessons.len() && !env.save.worked_on(l, today()))
                        .then_some((Kind::Lesson(l), "Leçon suivante"))
                }),
            _ => None,
        };
        egui::ScrollArea::vertical().show(ui, |ui| {
            let height = 400.0
                + if r.learned.is_empty() { 0.0 } else { 150.0 }
                + if r.standing.is_some() { 96.0 } else { 0.0 }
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
                if let Some(s) = &r.standing {
                    ui.add_space(16.0);
                    standing_card(ui, &p, s);
                }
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

/// Propriétaires des lectures à voix haute, pour savoir laquelle est en cours.
const SESSION_VOICE: u64 = 1;
const SPELLING_VOICE: u64 = 2;
pub const TEXT_VOICE: u64 = 3;

/// Épelle un mot, puis le dit.
fn spell(env: &mut Env, phrase: &Phrase) {
    if env.save.settings.voice {
        env.voice.play(SPELLING_VOICE, &voice::spelled_cues(phrase));
    }
}

/// Transcription à la française de ce que l'on fait entendre.
fn heard(what: &Say) -> String {
    let all: Vec<String> = match what {
        Say::Sound(s) => vec![s.clone()],
        Say::List(all) => all.clone(),
        Say::Phrase(p) => phonetics::words(p).into_iter().map(|w| w.sound).collect(),
    };
    let all: Vec<String> = all.iter().map(|s| phonetics::french(s)).collect();
    all.join(" ")
}

/// « Se prononce lu·ga·la·ni ».
pub fn pronunciation(phrase: &Phrase, eng: bool) -> String {
    let words: Vec<String> = phonetics::words(phrase)
        .iter()
        .map(|w| phonetics::syllables(&w.sound).join("·"))
        .collect();
    theme::convention(&format!("Se prononce {}", words.join("  ")), eng)
}

/// Mot en grand sur l'argile ; le signe que l'on entend s'illumine.
fn spoken_word(ui: &Ui, board: Rect, phrase: &Phrase, mark: Option<usize>, env: &mut Env) {
    let h = (board.height() - 44.0).clamp(40.0, 150.0);
    let line = ClayLine::fitted(phrase, h, board.width() - 90.0);
    let tablet =
        Rect::from_center_size(board.center(), vec2(line.width + 80.0, line.height + 44.0));
    env.clay
        .tablet(ui.painter(), tablet, phrase.text.len() as u32, Tone::Fresh);
    let at = pos2(tablet.left() + 40.0, tablet.center().y - line.height / 2.0);
    line.paint(ui.painter(), at, |it| {
        let silent = phrase.pieces[it.piece].role == Role::Determinative;
        match mark {
            Some(voice::WHOLE) if !silent => Ink::Flat(theme::rgb(28, 62, 140)),
            Some(m) if m == it.piece => Ink::Flat(theme::rgb(28, 62, 140)),
            _ => Ink::on(Tone::Fresh),
        }
    });
}

/// Bouton « écouter ». Absent si la voix est coupée.
pub fn speaker(ui: &mut Ui, env: &mut Env, key: impl egui::AsIdSalt, what: &Say) {
    if !env.save.settings.voice {
        return;
    }
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
    speaker_at(ui, rect, env, key, what);
}

/// Bouton « écouter » à un endroit précis.
pub fn speaker_at(ui: &Ui, rect: Rect, env: &mut Env, key: impl egui::AsIdSalt, what: &Say) {
    if !env.save.settings.voice {
        return;
    }
    let p = env.pal;
    let id = ui.scope_id().with("écouter").with(key);
    let owner = id.value();
    let resp = ui
        .interact(rect, id, Sense::click())
        .on_hover_text("Écouter")
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Écouter"));
    let playing = env.voice.now(owner).is_some();
    if resp.hovered() || playing {
        ui.painter()
            .circle_filled(rect.center(), rect.width() * 0.5, p.raised);
    }
    let color = match (playing, resp.hovered()) {
        (true, _) => p.gold,
        (_, true) => p.text,
        _ => p.lapis,
    };
    icon(
        ui.painter(),
        Icon::Speaker,
        rect.center(),
        rect.width() * 0.27,
        color,
    );
    theme::focus_ring(ui, &p, &resp, rect, 16);
    if resp.clicked() {
        env.say(owner, what);
    }
}

/// Comment lire les lettres de la translittération, exemples à l'appui.
pub fn sound_guide(ui: &mut Ui, env: &mut Env) {
    let p = env.pal;
    for (letter, how, reading, sense) in [
        ("š", "comme « ch » dans « chat »", "šeš", "frère"),
        (
            "ĝ",
            "comme « ng » dans « camping », même en début de mot",
            "ĝeš",
            "bois",
        ),
        (
            "ḫ",
            "raclé, comme « ch » dans l'allemand « Bach » ou la jota espagnole",
            "ḫu",
            "oiseau",
        ),
        ("u", "« ou », jamais « u »", "utu", "soleil"),
        ("e", "« é » ou « è »", "ke₄", "marque grammaticale"),
        ("g", "toujours dur, comme dans « gué »", "gi", "roseau"),
        ("r", "roulé, du bout de la langue", "ur", "chien"),
        (
            "an, en, in",
            "sans nasaliser : « anne », « enne », « inne »",
            "an",
            "ciel",
        ),
    ] {
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
        let y = row.center().y;
        let put = |x: f32, job: egui::text::LayoutJob| {
            let g = ui.painter().layout_job(job);
            ui.painter()
                .galley(pos2(row.left() + x, y - g.size().y / 2.0), g, p.text);
        };
        put(0.0, translit_job(letter, 25.0, p.gold, env.eng()));
        put(118.0, theme::rich_job(how, 17.0, p.text, 420.0, env.eng()));
        put(
            row.width() - 176.0,
            theme::gloss_job(reading, sense, 21.0, p.log, p.muted, env.eng()),
        );
        let at = Rect::from_center_size(pos2(row.right() - 198.0, y), Vec2::splat(32.0));
        speaker_at(
            ui,
            at,
            env,
            letter,
            &Say::Sound(phonetics::reading(reading)),
        );
    }
    ui.add_space(8.0);
    for text in [
        "Les indices et les déterminatifs sont muets : on écrit {d}utu, on dit « outou ». Les signes d'un même mot se lient, et une consonne écrite deux fois ne s'entend qu'une : lugal-a-ni se dit lugalani, kal-la se dit kala.",
        "Cette prononciation est la convention des sumérologues. Les sons du sumérien se reconstituent surtout à travers l'akkadien, et la place de l'accent est inconnue. La voix que vous entendez est une voix de synthèse.",
    ] {
        paragraph(ui, text, 17.0, p.muted, env.eng());
        ui.add_space(4.0);
    }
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

/// Trois clous, pleins pour les séances faites.
pub fn sessions_mark(painter: &egui::Painter, p: &Palette, at: Pos2, done: usize) {
    let mut mesh = egui::Mesh::default();
    for i in 0..SESSIONS {
        let x = at.x + i as f32 * 17.0;
        let nail = crate::data::Wedge::nail(pos2(x, at.y - 10.0), pos2(x, at.y + 11.0), 12.0);
        let color = if i < done {
            p.gold
        } else {
            p.muted.gamma_multiply(0.35)
        };
        clay::press(&mut mesh, &nail, Ink::Flat(color));
    }
    painter.add(mesh);
}

/// Avancement de la leçon : combien de séances, et quand revenir.
fn standing_card(ui: &mut Ui, p: &Palette, s: &Standing) {
    let (head, text) = if s.acquired && !s.before {
        (
            "Leçon acquise".to_owned(),
            "Trois jours de travail : la leçon suivante est ouverte et vous pouvez graver ces signes sur votre sceau. Deux courtes reprises vous seront proposées dans les deux semaines qui viennent.",
        )
    } else if s.acquired {
        (
            "Leçon consolidée".to_owned(),
            "Chaque reprise espacée la grave un peu plus profondément.",
        )
    } else if s.again {
        (
            format!("Séance {} sur {SESSIONS}", s.sessions),
            "Vous aviez déjà travaillé cette leçon aujourd'hui : c'est un bon entraînement, mais la séance suivante compte à partir de demain.",
        )
    } else if s.sessions + 1 == SESSIONS {
        (
            format!("Séance {} sur {SESSIONS}", s.sessions),
            "Encore une séance, un autre jour, et la leçon suivante s'ouvrira.",
        )
    } else {
        (
            format!("Séance {} sur {SESSIONS}", s.sessions),
            "Revenez demain : une leçon se travaille trois jours différents avant d'ouvrir la suivante.",
        )
    };
    egui::Frame::new()
        .fill(p.panel)
        .corner_radius(12)
        .inner_margin(egui::Margin::symmetric(22, 12))
        .show(ui, |ui| {
            ui.set_width(520.0);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(66.0, 50.0), Sense::hover());
                sessions_mark(
                    ui.painter(),
                    p,
                    r.left_center() + vec2(10.0, 0.0),
                    if s.acquired { SESSIONS } else { s.sessions },
                );
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    label(ui, head, bold(18.0), p.text);
                    label(ui, text, body(16.0), p.muted);
                });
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
pub fn sign_values(ui: &mut Ui, sign: usize, env: &mut Env) {
    let p = env.pal;
    let s = &data().signs[sign];
    let mut row = |reading: &str, sense: String, role: Role, say: Option<Say>| {
        ui.horizontal(|ui| {
            if let Some(what) = say {
                speaker(ui, env, (reading, role), &what);
            } else if env.save.settings.voice {
                // Un déterminatif est muet : on garde seulement l'alignement.
                ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
            }
            let mut job = theme::gloss_job(reading, &sense, 27.0, p.role(role), p.text, env.eng());
            job.wrap.max_width = ui.available_width();
            ui.label(job).on_hover_text(role.label());
        });
    };
    for (r, sense) in &s.logs {
        let say = Say::Sound(phonetics::reading(r));
        row(r, sense.clone(), Role::Logogram, Some(say));
    }
    let sounds: Vec<&str> = s.phons.iter().map(String::as_str).collect();
    if !sounds.is_empty() {
        let what = if sounds.len() > 1 {
            "syllabes"
        } else {
            "syllabe"
        };
        let say = Say::List(sounds.iter().map(|r| phonetics::reading(r)).collect());
        row(
            &sounds.join(", "),
            what.to_owned(),
            Role::Phonogram,
            Some(say),
        );
    }
    if let Some((r, how)) = &s.det {
        row(
            &format!("{{{r}}}"),
            format!("déterminatif : {how}"),
            Role::Determinative,
            None,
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
            // Pendant la lecture, le mot que l'on entend s'illumine.
            let spoken: Vec<usize> = env
                .voice
                .now(SESSION_VOICE)
                .and_then(|m| phonetics::words(phrase).into_iter().nth(m))
                .map(|w| w.pieces)
                .unwrap_or_default();
            line.paint(ui.painter(), at, |it| {
                if *focus == Some(it.piece) || focus.is_none() && spoken.contains(&it.piece) {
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
        Prompt::Sound(what) => {
            // Un grand bouton rond ; la barre d'espace fait de même.
            let c = board.center() - vec2(0.0, 44.0);
            let r = (board.height() * 0.24).clamp(40.0, 74.0);
            let playing = env.voice.now(SESSION_VOICE).is_some();
            let rect = Rect::from_center_size(c, Vec2::splat(r * 2.0));
            let resp = ui
                .interact(rect, ui.scope_id().with("réécouter"), Sense::click())
                .on_hover_text("Réécouter (Espace)")
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Réécouter"));
            ui.painter().circle_filled(c, r, p.panel);
            let ring = if playing { p.gold } else { p.lapis };
            ui.painter().circle_stroke(c, r, Stroke::new(3.0, ring));
            icon(ui.painter(), Icon::Speaker, c, r * 0.42, ring);
            if resp.clicked() {
                env.say(SESSION_VOICE, what);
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
        Opt::Word(_) => format!("Mot {}", index % 100 + 1),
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
    if let Opt::Word(w) = o {
        word_option(ui, rect, index, *w, mood, border, env);
        theme::focus_ring(ui, &p, &resp, rect, 12);
        return resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked();
    }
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
                    Opt::Sign(_) | Opt::Word(_) => unreachable!(),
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

/// Réponse écrite en cunéiforme, sur sa propre tablette.
fn word_option(
    ui: &Ui,
    rect: Rect,
    index: usize,
    word: usize,
    mood: Mood,
    border: Color32,
    env: &mut Env,
) {
    let tone = if mood == Mood::Off {
        Tone::Dull
    } else {
        Tone::Fresh
    };
    env.clay
        .tablet(ui.painter(), rect, index as u32 + word as u32, tone);
    let phrase = &data().words[word].phrase;
    let line = ClayLine::fitted(phrase, rect.height() - 26.0, rect.width() - 90.0);
    let at = pos2(
        rect.center().x - line.width / 2.0 + 12.0,
        rect.center().y - line.height / 2.0,
    );
    line.paint(ui.painter(), at, |_| Ink::on(tone));
    ui.painter().text(
        pos2(rect.left() + 24.0, rect.center().y),
        Align2::CENTER_CENTER,
        index + 1,
        bold(15.0),
        theme::rgb(84, 48, 28),
    );
    if mood != Mood::Off {
        let w = if mood == Mood::Open { 1.5 } else { 4.0 };
        ui.painter().rect_stroke(
            rect.expand(2.0),
            18,
            Stroke::new(w, border),
            StrokeKind::Outside,
        );
    }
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
        // Mot que l'on entend, pendant la lecture suivie.
        let spoken: Vec<usize> = env
            .voice
            .now(TEXT_VOICE)
            .filter(|m| m / voice::LINE_STEP == i)
            .and_then(|m| {
                phonetics::words(&t.lines[i].phrase)
                    .into_iter()
                    .nth(m % voice::LINE_STEP)
            })
            .map(|w| w.pieces)
            .unwrap_or_default();
        line.paint(ui.painter(), at, |it| {
            if focus == Some(it.piece) || spoken.contains(&it.piece) {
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

/// Bouton qui lance ou arrête la lecture suivie d'un texte.
pub fn listen_to_text(ui: &mut Ui, text: usize, env: &mut Env) {
    if !env.save.settings.voice {
        return;
    }
    let playing = env.voice.now(TEXT_VOICE).is_some();
    let name = if playing {
        "Arrêter la lecture"
    } else {
        "Écouter le texte"
    };
    if button(ui, &env.pal, name, Look::Quiet).clicked() {
        if playing {
            env.voice.stop();
        } else {
            let lines = data().texts[text].lines.iter().map(|l| &l.phrase);
            env.voice.play(TEXT_VOICE, &voice::text_cues(lines));
        }
    }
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
        voice: Voice,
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
                save.logs.entry(l).or_default().earlier = true;
                for &s in &data().lessons[l].signs {
                    save.learn(s, today());
                }
            }
            Bot {
                ctx,
                clay: Clay::default(),
                voice: Voice::silent(),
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
                        voice: &mut self.voice,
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
                // Écouter, puis se dire satisfait.
                Step::Aloud(_) => {
                    self.frame(session, typed(Key::Enter));
                    self.frame(session, typed(Key::Enter));
                }
                Step::Opening(_)
                | Step::Return { .. }
                | Step::Note(_)
                | Step::Intro(_)
                | Step::Sounds => {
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
            let session = Session::lesson(lesson, &bot.save, true, Rng::new(lesson as u64 + 1));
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
    fn a_lesson_opens_the_next_after_three_days() {
        let mut bot = Bot::new(0);
        let first = Session::lesson(0, &bot.save, true, Rng::new(5));
        assert!(matches!(first.queue[0].step, Step::Opening(0)));
        bot.play(first, false);
        assert_eq!((bot.save.sessions(0), bot.save.next_lesson()), (1, 0));

        // Le même jour, on peut s'entraîner, mais cela ne compte pas deux fois.
        let again = Session::lesson(0, &bot.save, true, Rng::new(6));
        assert!(matches!(
            again.queue[0].step,
            Step::Return { session: 2, .. }
        ));
        bot.play(again, false);
        assert_eq!((bot.save.sessions(0), bot.save.next_lesson()), (1, 0));

        // Deux autres jours, simulés en vieillissant le journal.
        for n in 2..=3 {
            let log = bot.save.logs.get_mut(&0).unwrap();
            log.days = log.days.iter().filter_map(|d| d.pred_opt()).collect();
            let next = Session::lesson(0, &bot.save, false, Rng::new(n));
            bot.play(next, false);
            assert_eq!(bot.save.sessions(0), n as usize);
        }
        assert!(bot.save.acquired(0));
        assert_eq!(bot.save.next_lesson(), 1);
    }

    #[test]
    fn a_missed_question_comes_back() {
        let mut bot = Bot::new(1);
        let session = Session::lesson(1, &bot.save, false, Rng::new(9));
        let steps = session.total;
        let end = bot.play(session, true);
        assert_eq!((end.errors, end.total), (1, steps + 1));
    }

    #[test]
    fn reviews_and_texts_can_be_finished() {
        let mut bot = Bot::new(34);
        for seed in 1..4 {
            let signs: Vec<usize> = (0..12).map(|i| (i * 7 + seed * 5) % 106).collect();
            let session = Session::review(signs, &bot.save, false, true, Rng::new(seed as u64));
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
        let mut session = Session::lesson(0, &bot.save, true, Rng::new(1));
        bot.frame(&mut session, vec![]);
        bot.frame(&mut session, typed(Key::Escape));
        assert!(session.confirm_quit);
        // Entrée referme le dialogue, sans faire avancer la leçon.
        bot.frame(&mut session, typed(Key::Enter));
        assert!(!session.confirm_quit);
        assert_eq!(session.done, 0);
    }
}
