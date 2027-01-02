//! Application : navigation, sauvegarde et écran d'accueil.

use std::path::PathBuf;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2,
};

use crate::clay::{Clay, ClayLine, Ink, Tone};
use crate::data::{data, number_glyph};
use crate::exercise::Rng;
use crate::progress::{self, RANKS, SESSIONS, Save, today};
use crate::screens::{Desk, Reader, Signs, Workshop};
use crate::session::{Env, Kind, Next, Session};
use crate::theme::{
    self, Icon, Look, Palette, blend, body, bold, button, icon, label, link, title,
};
use crate::tour::{Ask, Tour};
use crate::voice::Voice;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Screen {
    Home,
    Review,
    Signs,
    Read,
    Trace,
    Scribe,
    Settings,
}

const NAV: [(Screen, Icon, &str); 7] = [
    (Screen::Home, Icon::Path, "Parcours"),
    (Screen::Review, Icon::Review, "Révision"),
    (Screen::Signs, Icon::Signs, "Signes"),
    (Screen::Read, Icon::Read, "Lectures"),
    (Screen::Trace, Icon::Trace, "Atelier"),
    (Screen::Scribe, Icon::Scribe, "Mon sceau"),
    (Screen::Settings, Icon::Gear, "Réglages"),
];

/// Ce qu'un écran demande à l'application.
pub enum Action {
    None,
    Start(Kind),
    /// Ouvrir la fiche d'un signe.
    Sign(usize),
    /// Tracer un signe à l'atelier.
    Trace(usize),
    /// Relire un texte.
    Text(usize),
    Save,
    Reset,
    /// Relancer la visite guidée.
    Tour,
    /// Ouvrir le guide de prononciation.
    Sounds,
}

pub struct App {
    save: Save,
    path: Option<PathBuf>,
    clay: Clay,
    voice: Voice,
    /// Guide de prononciation ouvert.
    guide_open: bool,
    screen: Screen,
    session: Option<Session>,
    signs: Signs,
    reader: Reader,
    workshop: Workshop,
    desk: Desk,
    /// Point de lecture ouvert depuis l'accueil.
    note: Option<usize>,
    notice: Option<String>,
    /// Change après un effacement, pour que l'accueil revienne en haut.
    generation: u32,
    tour: Tour,
    styled: Option<progress::Appearance>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> App {
        theme::install_fonts(&cc.egui_ctx);
        let app = App::open(progress::save_path());
        // La fenêtre est encore cachée : c'est le moment d'accorder sa barre de titre.
        // egui le ferait juste après l'affichage, et Windows garderait alors une barre
        // noire jusqu'à ce que la fenêtre change d'état.
        cc.egui_ctx.options_mut(|o| o.sync_window_theme = false);
        if let Some(window) = cc.winit_window() {
            window.set_theme(Some(if Palette::of(app.save.settings.appearance).night {
                winit::window::Theme::Dark
            } else {
                winit::window::Theme::Light
            }));
        }
        app
    }

    /// Ouvre la progression, ou en commence une.
    fn open(path: Option<PathBuf>) -> App {
        let (save, notice) = match &path {
            Some(p) => progress::load(p),
            None => (
                Save::default(),
                Some("Aucun dossier de données : la progression ne sera pas gardée.".to_owned()),
            ),
        };
        // Au premier démarrage, on propose de faire le tour de l'application.
        let tour = if save.toured { Tour::Off } else { Tour::Offer };
        App {
            tour,
            voice: Voice::new(path.as_deref().and_then(std::path::Path::parent)),
            guide_open: false,
            save,
            path,
            clay: Clay::default(),
            screen: Screen::Home,
            session: None,
            signs: Signs::default(),
            reader: Reader::default(),
            workshop: Workshop::default(),
            desk: Desk::default(),
            note: None,
            notice,
            generation: 0,
            styled: None,
        }
    }

    fn store(&mut self) {
        if let Some(p) = &self.path
            && let Err(e) = progress::store(p, &self.save)
        {
            self.notice = Some(format!("La progression n'a pas pu être enregistrée : {e}"));
        }
    }

    fn start(&mut self, kind: Kind) {
        let rng = Rng::from_clock();
        // Sans sortie audio, on ne pose pas de question d'écoute.
        let voice = self.save.settings.voice && self.voice.ready();
        self.voice.stop();
        self.session = match kind {
            Kind::Lesson(l) => Some(Session::lesson(l, &self.save, voice, rng)),
            Kind::Text(t) => Some(Session::text(t, rng)),
            Kind::Review => {
                let mut due = self.save.due(today());
                due.truncate(12);
                (!due.is_empty()).then(|| Session::review(due, &self.save, false, voice, rng))
            }
            Kind::Practice => {
                let mut weak = self.save.weakest();
                weak.truncate(8);
                (!weak.is_empty()).then(|| Session::review(weak, &self.save, true, voice, rng))
            }
        };
    }

    fn act(&mut self, action: Action) {
        match action {
            Action::None => {}
            Action::Start(kind) => self.start(kind),
            Action::Sign(s) => {
                self.go(Screen::Signs);
                self.signs.open(s);
            }
            Action::Trace(s) => {
                self.go(Screen::Trace);
                self.workshop.pick(s);
            }
            Action::Text(t) => {
                self.go(Screen::Read);
                self.reader.open(t);
            }
            Action::Save => {
                if !self.save.settings.voice {
                    self.voice.stop();
                }
                self.store();
            }
            Action::Sounds => self.guide_open = true,
            Action::Tour => {
                self.note = None;
                let ask = self.tour.start();
                self.guide(ask);
            }
            Action::Reset => {
                if let Some(p) = &self.path
                    && let Err(e) = progress::back_up(p)
                {
                    // Sans copie de secours, on n'efface rien.
                    self.notice = Some(format!("Progression conservée : copie impossible ({e})."));
                    return;
                }
                self.generation += 1;
                self.desk = Desk::default();
                let settings = self.save.settings.clone();
                self.save = Save {
                    settings,
                    toured: true,
                    ..Save::default()
                };
                self.store();
                self.go(Screen::Home);
            }
        }
    }

    /// Applique ce que demande la visite guidée.
    fn guide(&mut self, ask: Ask) {
        match ask {
            Ask::Nothing => {}
            Ask::Show(s) => {
                if s == Screen::Home && self.screen != s {
                    self.generation += 1;
                }
                self.go(s);
            }
            Ask::Close | Ask::Begin => {
                self.save.toured = true;
                self.store();
                self.go(Screen::Home);
                if ask == Ask::Begin {
                    self.start(Kind::Lesson(0));
                }
            }
        }
    }

    fn go(&mut self, s: Screen) {
        self.voice.stop();
        self.screen = s;
    }

    fn sidebar(&mut self, ui: &mut Ui, pal: &Palette) {
        let due = self.save.due(today()).len();
        ui.add_space(14.0);
        ui.vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for (screen, ic, name) in NAV {
                if screen == Screen::Settings {
                    // Les réglages restent en bas de la barre.
                    ui.add_space((ui.available_height() - 84.0).max(0.0));
                }
                let (rect, resp) = ui.allocate_exact_size(vec2(88.0, 72.0), Sense::click());
                crate::tour::mark(ui, name, rect);
                let on = self.screen == screen;
                resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, name));
                let hover = ui.ctx().animate_bool(resp.id, resp.hovered() || on);
                ui.painter()
                    .rect_filled(rect, 12, pal.raised.gamma_multiply(hover));
                let color = if on {
                    pal.gold
                } else {
                    blend(pal.muted, pal.text, hover)
                };
                icon(
                    ui.painter(),
                    ic,
                    rect.center() - vec2(0.0, 11.0),
                    12.0,
                    color,
                );
                ui.painter().text(
                    rect.center() + vec2(0.0, 20.0),
                    Align2::CENTER_CENTER,
                    name,
                    bold(14.5),
                    if on { pal.text } else { color },
                );
                if screen == Screen::Review && due > 0 {
                    let c = rect.center() + vec2(18.0, -22.0);
                    ui.painter().circle_filled(c, 10.5, pal.red);
                    ui.painter()
                        .text(c, Align2::CENTER_CENTER, due.min(99), bold(13.0), pal.bg);
                }
                theme::focus_ring(ui, pal, &resp, rect, 12);
                if resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    self.go(screen);
                }
            }
        });
    }
}

impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        Palette::of(self.save.settings.appearance)
            .bg
            .to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.store();
    }
}

impl App {
    fn draw(&mut self, ui: &mut Ui) {
        let pal = Palette::of(self.save.settings.appearance);
        if self.styled != Some(self.save.settings.appearance) {
            if self.styled.is_some() {
                let theme = if pal.night {
                    egui::SystemTheme::Dark
                } else {
                    egui::SystemTheme::Light
                };
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::SetTheme(theme));
            }
            theme::install_style(ui.ctx(), &pal);
            self.styled = Some(self.save.settings.appearance);
        }
        self.voice.set_volume(self.save.settings.volume);
        if let Some(problem) = self.voice.take_problem() {
            self.notice = Some(problem);
        }
        if self.voice.busy() {
            // Le mot illuminé suit la voix.
            ui.ctx().request_repaint();
        }
        let plain = egui::Frame::new().fill(pal.bg);
        if let Some(mut session) = self.session.take() {
            let next = egui::CentralPanel::default()
                .frame(plain)
                .show(ui, |ui| {
                    session.show(
                        ui,
                        &mut Env {
                            save: &mut self.save,
                            pal,
                            clay: &mut self.clay,
                            voice: &mut self.voice,
                        },
                    )
                })
                .inner;
            match next {
                Next::Stay => self.session = Some(session),
                Next::Saved => {
                    self.store();
                    self.session = Some(session);
                }
                Next::Leave => {
                    self.voice.stop();
                    self.store();
                }
                Next::Then(kind) => {
                    self.store();
                    self.start(kind);
                }
            }
            return;
        }
        if self.tour.active() {
            let first = self.save.lessons.is_empty();
            let ask = self.tour.keys(ui.ctx(), first);
            self.guide(ask);
        }
        egui::Panel::left("navigation")
            .exact_size(108.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(pal.panel))
            .show(ui, |ui| self.sidebar(ui, &pal));
        let action = egui::CentralPanel::default()
            .frame(plain)
            .show(ui, |ui| {
                let mut env = Env {
                    save: &mut self.save,
                    pal,
                    clay: &mut self.clay,
                    voice: &mut self.voice,
                };
                if let Some(n) = &self.notice
                    && notice(ui, &pal, n)
                {
                    self.notice = None;
                }
                if self.guide_open && guide(ui, &mut env) {
                    self.guide_open = false;
                }
                match self.screen {
                    Screen::Home => home(ui, &mut env, self.generation, &mut self.note),
                    Screen::Review => crate::screens::review(ui, &mut env),
                    Screen::Signs => self.signs.show(ui, &mut env),
                    Screen::Read => self.reader.show(ui, &mut env),
                    Screen::Trace => self.workshop.show(ui, &mut env),
                    Screen::Scribe => self.desk.show(ui, &mut env),
                    Screen::Settings => crate::screens::settings(ui, &mut env),
                }
            })
            .inner;
        self.act(action);
        let first = self.save.lessons.is_empty();
        let ask = self.tour.show(ui.ctx(), &pal, first);
        self.guide(ask);
    }
}

fn notice(ui: &mut Ui, pal: &Palette, text: &str) -> bool {
    egui::Frame::new()
        .fill(blend(pal.panel, pal.red, 0.2))
        .inner_margin(egui::Margin::symmetric(24, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                label(ui, text, body(16.0), pal.text);
                link(ui, pal, "Fermer").clicked()
            })
            .inner
        })
        .inner
}

/// Guide de prononciation, dans une fenêtre. Vrai quand on la ferme.
fn guide(ui: &Ui, env: &mut Env) -> bool {
    let pal = env.pal;
    let modal = egui::Modal::new(egui::Id::unique("guide-des-sons"))
        .frame(
            egui::Frame::new()
                .fill(pal.panel)
                .stroke(Stroke::new(1.0, pal.line))
                .corner_radius(14)
                .inner_margin(28),
        )
        .show(ui.ctx(), |ui| {
            ui.set_width(760.0);
            label(ui, "Prononcer le sumérien", title(34.0), pal.text);
            egui::ScrollArea::vertical()
                .max_height(ui.ctx().content_rect().height() * 0.66)
                .show(ui, |ui| crate::session::sound_guide(ui, env));
            ui.add_space(8.0);
            button(ui, &pal, "Fermer", Look::Primary).clicked()
        });
    modal.inner || modal.should_close()
}

// ───────────────────────── Accueil ─────────────────────────

fn home(ui: &mut Ui, env: &mut Env, generation: u32, note: &mut Option<usize>) -> Action {
    let mut action = Action::None;
    let pal = env.pal;
    egui::ScrollArea::vertical()
        .id_salt(("parcours", generation))
        .auto_shrink(false)
        .show(ui, |ui| {
            let width = (ui.available_width() - 56.0).min(1080.0);
            crate::session::centered(ui, width, |ui| {
                ui.add_space(24.0);
                hero(ui, env, &mut action);
                ui.add_space(26.0);
                for u in 0..data().units.len() {
                    register(ui, env, u, note, &mut action);
                }
                ui.add_space(40.0);
            });
        });
    if let Some(u) = *note {
        let unit = &data().units[u];
        let modal = egui::Modal::new(egui::Id::unique("point-de-lecture"))
            .frame(
                egui::Frame::new()
                    .fill(pal.panel)
                    .stroke(Stroke::new(1.0, pal.line))
                    .corner_radius(14)
                    .inner_margin(28),
            )
            .show(ui.ctx(), |ui| {
                ui.set_width(600.0_f32.min(ui.ctx().content_rect().width() - 100.0));
                label(ui, "Point de lecture", bold(16.0), pal.gold);
                label(ui, &unit.note_title, title(34.0), pal.text);
                egui::ScrollArea::vertical()
                    .max_height(ui.ctx().content_rect().height() * 0.55)
                    .show(ui, |ui| {
                        crate::session::note_body(ui, u, 18.0, env);
                    });
                ui.add_space(8.0);
                button(ui, &pal, "Fermer", Look::Primary).clicked()
            });
        if modal.inner || modal.should_close() {
            *note = None;
        }
    }
    action
}

/// Bandeau d'accueil : la suite du parcours, et la journée en cours.
fn hero(ui: &mut Ui, env: &mut Env, action: &mut Action) {
    let pal = env.pal;
    let day = today();
    let next = env.save.next_lesson();
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 232.0), Sense::hover());
    let (left, right) = rect.split_left_right_at_fraction(0.63);
    let left = left.with_max_x(left.right() - 9.0);
    let right = right.with_min_x(right.left() + 9.0);

    crate::tour::mark(ui, "suite", left);
    crate::tour::mark(ui, "journee", right);

    // ── À faire ensuite
    let r = CornerRadius::same(16);
    ui.painter().rect_filled(left, r, pal.panel);
    // Un texte du chapitre précédent passe avant la leçon suivante.
    let text = env.save.unread();
    let due = env.save.due(day).len();
    // La leçon en cours a déjà été travaillée aujourd'hui : la suite est pour demain.
    let resting = next < data().lessons.len() && env.save.worked_on(next, day);
    let follow_up = env.save.follow_ups(day).first().copied();
    let (kicker, head, sub, go, kind) = if let Some(t) = text {
        let x = &data().texts[t];
        (
            format!("Chapitre {} · Lecture", x.unit + 1),
            x.title.clone(),
            format!("{} · {} lignes", x.kind, x.lines.len()),
            "Déchiffrer",
            Some(Kind::Text(t)),
        )
    } else if resting || next >= data().lessons.len() && follow_up.is_some() {
        // Rien de neuf aujourd'hui : on consolide, on révise ou on s'exerce.
        let (go, kind) = match follow_up {
            Some(l) => ("Consolider", Kind::Lesson(l)),
            None if due > 0 => ("Réviser", Kind::Review),
            None => ("S'entraîner", Kind::Practice),
        };
        let sub = match (follow_up, due) {
            (Some(l), _) => format!(
                "En attendant, une reprise de « {} » est la bienvenue.",
                data().lessons[l].title
            ),
            (None, 0) => {
                "En attendant, vous pouvez reprendre vos signes les plus fragiles.".to_owned()
            }
            (None, _) => "En attendant, quelques signes demandent à être ravivés.".to_owned(),
        };
        if resting {
            let l = &data().lessons[next];
            (
                format!(
                    "{} · séance {} sur {SESSIONS} faite",
                    l.title,
                    env.save.sessions(next)
                ),
                "La suite demain".to_owned(),
                sub,
                go,
                Some(kind),
            )
        } else {
            (
                "Parcours achevé".to_owned(),
                "Pour ne rien oublier".to_owned(),
                sub,
                go,
                Some(kind),
            )
        }
    } else if next < data().lessons.len() {
        let l = &data().lessons[next];
        let u = &data().units[l.unit];
        let done = env.save.sessions(next);
        (
            format!("Chapitre {} · Leçon {}", l.unit + 1, l.rank + 1),
            l.title.clone(),
            if done > 0 {
                format!(
                    "Séance {} sur {SESSIONS} : retrouvez ces signes de mémoire.",
                    done + 1
                )
            } else {
                u.title.clone()
            },
            match (next, done) {
                (0, 0) => "Commencer",
                (_, 0) => "Continuer",
                _ => "Reprendre la leçon",
            },
            Some(Kind::Lesson(next)),
        )
    } else {
        (
            "Parcours achevé".to_owned(),
            "Vous avez tout appris".to_owned(),
            "Continuez à réviser pour garder les signes en mémoire.".to_owned(),
            "S'entraîner",
            Some(Kind::Practice),
        )
    };
    // Trois signes de la leçon, sur une tablette.
    let art_w = (left.width() * 0.36).clamp(186.0, 236.0);
    let art = Rect::from_center_size(
        pos2(left.right() - 24.0 - art_w / 2.0, left.center().y),
        vec2(art_w, 160.0),
    );
    let inner = art_w - 36.0;
    env.clay
        .tablet(ui.painter(), art, next as u32 + 2, Tone::Fresh);
    if let Some(t) = text {
        let lines = &data().texts[t].lines;
        let n = lines.len().min(3);
        let h = 124.0 / n as f32;
        for (i, l) in lines.iter().take(n).enumerate() {
            let line = ClayLine::fitted(&l.phrase, h * 0.86, inner);
            let at = pos2(
                art.left() + 18.0,
                art.top() + 18.0 + i as f32 * h + (h - line.height) / 2.0,
            );
            line.paint(ui.painter(), at, |_| Ink::on(Tone::Fresh));
        }
    } else if next < data().lessons.len() {
        let signs = &data().lessons[next].signs;
        let w = inner / signs.len() as f32;
        for (i, &s) in signs.iter().enumerate() {
            let cell = Rect::from_min_size(
                pos2(art.left() + 18.0 + i as f32 * w, art.top() + 34.0),
                vec2(w, 92.0),
            );
            crate::clay::glyph_in(
                ui.painter(),
                crate::clay::sign_glyph(s),
                cell.shrink2(vec2(6.0, 4.0)),
                Ink::on(Tone::Fresh),
            );
        }
    } else {
        crate::clay::glyph_in(
            ui.painter(),
            crate::clay::sign_glyph(data().sign_by_id("DUB").unwrap_or(0)),
            art.shrink(34.0),
            Ink::on(Tone::Fresh),
        );
    }
    let mut c = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(
        left.min + vec2(28.0, 26.0),
        pos2(art.left() - 14.0, left.bottom() - 16.0),
    )));
    c.spacing_mut().item_spacing.y = 5.0;
    label(&mut c, kicker, bold(16.0), pal.gold);
    // Le titre se réduit pour tenir sur deux lignes au plus.
    let mut size = 38.0;
    let room = c.available_width();
    while size > 24.0
        && c.painter()
            .layout(head.clone(), title(size), pal.text, room)
            .rows
            .len()
            > if size > 32.0 { 1 } else { 2 }
    {
        size -= 2.0;
    }
    label(&mut c, head, title(size), pal.text);
    label(&mut c, sub, body(17.0), pal.muted);
    let mut c = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(
        pos2(left.left() + 28.0, left.bottom() - 74.0),
        pos2(art.left(), left.bottom()),
    )));
    if button(&mut c, &pal, go, Look::Primary).clicked()
        && let Some(k) = kind
    {
        *action = Action::Start(k);
    }

    // ── Aujourd'hui
    ui.painter().rect_filled(right, r, pal.panel);
    let goal = env.save.settings.goal;
    let xp = env.save.xp_on(day);
    let c = pos2(right.left() + 74.0, right.top() + 78.0);
    theme::ring(
        ui.painter(),
        c,
        44.0,
        8.0,
        xp as f32 / goal as f32,
        pal.gold,
        pal.raised,
    );
    icon(ui.painter(), Icon::Grain, c, 17.0, pal.gold);
    let x = c.x + 66.0;
    ui.painter().text(
        pos2(x, c.y - 10.0),
        Align2::LEFT_CENTER,
        format!("{xp} / {goal}"),
        bold(27.0),
        pal.text,
    );
    ui.painter().text(
        pos2(x, c.y + 16.0),
        Align2::LEFT_CENTER,
        if xp >= goal {
            "ration du jour gagnée"
        } else {
            "sila₃ d'orge aujourd'hui"
        },
        body(16.0),
        pal.muted,
    );
    let streak = env.save.streak(day);
    let y = right.top() + 160.0;
    icon(
        ui.painter(),
        Icon::Sun,
        pos2(right.left() + 44.0, y),
        12.0,
        if streak > 0 { pal.gold } else { pal.muted },
    );
    ui.painter().text(
        pos2(right.left() + 66.0, y),
        Align2::LEFT_CENTER,
        match streak {
            0 => "Aucune série en cours".to_owned(),
            1 => "1 jour de pratique".to_owned(),
            n => format!("{n} jours de suite"),
        },
        bold(17.0),
        pal.text,
    );
    let mut below = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(
        pos2(right.left() + 30.0, y + 20.0),
        right.max - vec2(10.0, 6.0),
    )));
    let again = follow_up.filter(|_| !resting);
    if again.is_none() && due == 0 {
        let rank = RANKS[env.save.rank()];
        let mut job = theme::gloss_job(rank.0, rank.1, 20.0, pal.text, pal.muted, env.eng());
        job.wrap.max_width = below.available_width();
        below.label(job);
    }
    below.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 22.0;
        if due > 0 {
            let s = if due > 1 { "s" } else { "" };
            if link(ui, &pal, &format!("Réviser {due} signe{s}")).clicked() {
                *action = Action::Start(Kind::Review);
            }
        }
        if let Some(l) = again
            && link(ui, &pal, "Consolider une leçon")
                .on_hover_text(&data().lessons[l].title)
                .clicked()
        {
            *action = Action::Start(Kind::Lesson(l));
        }
    });
}

/// Un chapitre, présenté comme un registre de l'Étendard d'Ur.
fn register(
    ui: &mut Ui,
    env: &mut Env,
    unit: usize,
    note: &mut Option<usize>,
    action: &mut Action,
) {
    let pal = env.pal;
    let u = &data().units[unit];
    let open = env.save.lesson_open(u.lessons[0]);
    let (band, _) = ui.allocate_exact_size(vec2(ui.available_width(), 12.0), Sense::hover());
    let mut painter = ui.painter().clone();
    if !open {
        painter.multiply_opacity(0.35);
    }
    theme::mosaic(&painter, &pal, band);

    let width = ui.available_width();
    let tiles = u.lessons.len() + u.texts.len();
    let gap = 14.0;
    let left_w = 272.0;
    let room = width - left_w;
    // Les tablettes se resserrent un peu pour tenir sur une seule rangée.
    let fit = (room + gap) / tiles as f32 - gap;
    let tile = vec2(fit.clamp(108.0, 136.0), 96.0);
    let per_row = (((room + gap + 0.5) / (tile.x + gap)).floor() as usize).max(1);
    let rows = tiles.div_ceil(per_row);
    let row_h = tile.y + 46.0;
    let height = (rows as f32 * row_h + 30.0).max(176.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());

    if unit == 0 {
        crate::tour::mark(ui, "chapitre", rect.union(band));
    }

    // Numéro du chapitre, en chiffres cunéiformes.
    let ink = if open {
        pal.gold
    } else {
        pal.muted.gamma_multiply(0.7)
    };
    let mut c = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(
        rect.min + vec2(4.0, 20.0),
        vec2(left_w - 24.0, height - 20.0),
    )));
    c.spacing_mut().item_spacing.y = 3.0;
    let (num, _) = c.allocate_exact_size(vec2(60.0, 30.0), Sense::hover());
    let g = number_glyph(unit as u32 + 1, false);
    let fit = crate::clay::Fit::center(g.bounds, num, 0.034);
    let fit = crate::clay::Fit {
        origin: pos2(num.left() - g.bounds.left() * fit.scale, fit.origin.y),
        ..fit
    };
    crate::clay::glyph(c.painter(), &g, fit, Ink::Flat(ink));
    let text = if open { pal.text } else { pal.muted };
    label(&mut c, &u.title, title(29.0), text);
    label(&mut c, &u.subtitle, body(16.5), pal.muted);
    if open && link(&mut c, &pal, "Point de lecture").clicked() {
        *note = Some(unit);
    }

    for i in 0..tiles {
        let (r, k) = (i / per_row, i % per_row);
        let at = Rect::from_min_size(
            rect.min + vec2(left_w + k as f32 * (tile.x + gap), 20.0 + r as f32 * row_h),
            tile,
        );
        if i < u.lessons.len() {
            lesson_tile(ui, env, at, u.lessons[i], action);
        } else {
            text_tile(ui, env, at, u.texts[i - u.lessons.len()], action);
        }
    }
}

fn tile_response(ui: &Ui, rect: Rect, key: (&str, usize), open: bool, name: String) -> (bool, f32) {
    let sense = if open { Sense::click() } else { Sense::hover() };
    let resp = ui.interact(rect, ui.scope_id().with(key), sense);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, open, name.clone()));
    let hover = ui.ctx().animate_bool(resp.id, resp.hovered() && open);
    let focus = resp.has_focus();
    let clicked = if open {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(name)
            .clicked()
    } else {
        resp.on_hover_text(if key.0 == "texte" {
            "S'ouvre quand les leçons du chapitre sont acquises"
        } else {
            "S'ouvre quand la leçon précédente a été travaillée trois jours différents"
        });
        false
    };
    (clicked, if focus { 1.0 } else { hover })
}

fn lesson_tile(ui: &Ui, env: &mut Env, rect: Rect, lesson: usize, action: &mut Action) {
    let pal = env.pal;
    let l = &data().lessons[lesson];
    let open = env.save.lesson_open(lesson);
    let day = today();
    let next = lesson == env.save.next_lesson() && !env.save.worked_on(lesson, day);
    let (clicked, hover) = tile_response(
        ui,
        rect,
        ("leçon", lesson),
        open,
        format!(
            "Chapitre {}, leçon {} : {}{}",
            l.unit + 1,
            l.rank + 1,
            l.title,
            match env.save.sessions(lesson) {
                0 => String::new(),
                n if n < SESSIONS => format!(" (séance {n}/{SESSIONS} faite)"),
                _ => format!(" (acquise, {SESSIONS}/{SESSIONS})"),
            }
        ),
    );
    let r = rect.translate(vec2(0.0, -3.0 * hover));
    let tone = if open { Tone::Fresh } else { Tone::Dull };
    if next {
        ui.painter().rect_stroke(
            r.expand(5.0),
            20,
            Stroke::new(2.5, pal.gold),
            StrokeKind::Outside,
        );
    }
    env.clay.tablet(ui.painter(), r, lesson as u32, tone);
    let w = (r.width() - 20.0) / l.signs.len() as f32;
    for (i, &s) in l.signs.iter().enumerate() {
        let cell = Rect::from_min_size(
            pos2(r.left() + 10.0 + i as f32 * w, r.top() + 22.0),
            vec2(w, r.height() - 44.0),
        );
        crate::clay::glyph_in(
            ui.painter(),
            crate::clay::sign_glyph(s),
            cell.shrink2(vec2(3.0, 0.0)),
            Ink::on(tone),
        );
    }
    let c = pos2(rect.center().x, rect.bottom() + 19.0);
    match env.save.lessons.get(&lesson) {
        Some(_) if !env.save.acquired(lesson) => {
            // Séances faites, et quand revenir.
            let when = if env.save.worked_on(lesson, day) {
                "demain"
            } else {
                "à reprendre"
            };
            ui.painter().text(
                c,
                Align2::CENTER_CENTER,
                format!("{}/{SESSIONS} · {when}", env.save.sessions(lesson)),
                bold(15.0),
                if next { pal.gold } else { pal.muted },
            );
        }
        Some(_) if env.save.follow_ups(day).contains(&lesson) => {
            ui.painter().text(
                c,
                Align2::CENTER_CENTER,
                "À consolider",
                bold(15.0),
                pal.gold,
            );
        }
        Some(&n) => theme::stars(ui.painter(), &pal, c, 7.5, n),
        None if open => {
            ui.painter().text(
                c,
                Align2::CENTER_CENTER,
                format!("Leçon {}", l.rank + 1),
                bold(15.5),
                pal.text,
            );
        }
        None => icon(ui.painter(), Icon::Lock, c, 7.0, pal.muted),
    }
    if clicked {
        *action = Action::Start(Kind::Lesson(lesson));
    }
}

fn text_tile(ui: &Ui, env: &mut Env, rect: Rect, text: usize, action: &mut Action) {
    let pal = env.pal;
    let t = &data().texts[text];
    let open = env.save.text_open(text);
    let read = env.save.texts.get(&t.id).copied();
    let (clicked, hover) = tile_response(
        ui,
        rect,
        ("texte", text),
        open,
        format!("Lecture : {}", t.title),
    );
    let r = rect.translate(vec2(0.0, -3.0 * hover));
    let tone = if open { Tone::Baked } else { Tone::Dull };
    if open && read.is_none() {
        ui.painter().rect_stroke(
            r.expand(5.0),
            20,
            Stroke::new(2.5, pal.gold),
            StrokeKind::Outside,
        );
    }
    env.clay.tablet(ui.painter(), r, text as u32 + 3, tone);
    let n = t.lines.len().min(3);
    let h = (r.height() - 22.0) / n as f32;
    for (i, l) in t.lines.iter().take(n).enumerate() {
        let line = ClayLine::fitted(&l.phrase, h * 0.82, r.width() - 26.0);
        let y = r.top() + 11.0 + i as f32 * h;
        if i > 0 {
            ui.painter().hline(
                r.shrink2(vec2(10.0, 0.0)).x_range(),
                y,
                Stroke::new(1.0, Color32::from_black_alpha(60)),
            );
        }
        line.paint(
            ui.painter(),
            pos2(r.left() + 13.0, y + (h - line.height) / 2.0),
            |_| Ink::on(tone),
        );
    }
    let c = pos2(rect.center().x, rect.bottom() + 19.0);
    match read {
        Some(n) => theme::stars(ui.painter(), &pal, c, 7.5, n),
        None if open => {
            let g = ui
                .painter()
                .layout_no_wrap("À déchiffrer".to_owned(), bold(15.5), pal.gold);
            ui.painter().galley(c - g.size() / 2.0, g, pal.gold);
        }
        None => icon(ui.painter(), Icon::Lock, c, 7.0, pal.muted),
    }
    if clicked {
        *action = if read.is_some() {
            Action::Text(text)
        } else {
            Action::Start(Kind::Text(text))
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Event, Key, Modifiers, RawInput};

    fn frame(app: &mut App, ctx: &egui::Context, key: Option<Key>) {
        let events = key
            .map(|key| Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            })
            .into_iter()
            .collect();
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1000.0, 680.0))),
            events,
            ..RawInput::default()
        };
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
    }

    #[test]
    fn the_tour_is_offered_once_and_visits_every_screen() {
        let dir = std::env::temp_dir().join(format!("schola-visite-{}", std::process::id()));
        let path = dir.join("progression.json");
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let mut app = App::open(Some(path.clone()));
        frame(&mut app, &ctx, None);
        assert_eq!(app.tour, Tour::Offer);

        let mut seen = Vec::new();
        for _ in 0..9 {
            frame(&mut app, &ctx, Some(Key::Enter));
            frame(&mut app, &ctx, None);
            assert!(app.tour.active());
            if !seen.contains(&app.screen) {
                seen.push(app.screen);
            }
        }
        assert_eq!(seen, NAV.map(|n| n.0));
        frame(&mut app, &ctx, Some(Key::Enter));
        // La visite s'achève sur la première leçon.
        assert_eq!(app.tour, Tour::Off);
        assert_eq!(app.session.unwrap().kind, Kind::Lesson(0));

        // Au démarrage suivant, elle n'est plus proposée.
        assert_eq!(App::open(Some(path)).tour, Tour::Off);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn declining_the_tour_is_remembered() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let mut app = App::open(None);
        frame(&mut app, &ctx, None);
        frame(&mut app, &ctx, Some(Key::Escape));
        assert!(app.save.toured && app.tour == Tour::Off);
    }
}
