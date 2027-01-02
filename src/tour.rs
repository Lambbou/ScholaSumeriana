//! Accueil du premier démarrage et visite guidée de l'application.

use eframe::egui::{self, Color32, CornerRadius, Id, Key, Rect, Sense, Stroke, Ui, pos2, vec2};

use crate::app::Screen;
use crate::theme::{Look, Palette, body, bold, button, label, link, title};

/// Une étape : un endroit à montrer et ce qu'on en dit.
struct Stop {
    /// Nom donné à l'endroit par [`mark`].
    spot: &'static str,
    screen: Screen,
    title: &'static str,
    text: &'static str,
}

const STOPS: [Stop; 9] = [
    Stop {
        spot: "suite",
        screen: Screen::Home,
        title: "Toujours savoir quoi faire",
        text: "Ce bandeau propose la suite : la prochaine leçon, ou une tablette à déchiffrer quand un chapitre est terminé. En cas de doute, commencez par lui.",
    },
    Stop {
        spot: "chapitre",
        screen: Screen::Home,
        title: "Le parcours",
        text: "Onze chapitres se suivent. Dans chacun, les tablettes claires sont des leçons de trois ou quatre signes, et les tablettes rouges, des textes à lire. Une leçon se travaille trois jours différents avant d'ouvrir la suivante : c'est le temps qu'il faut pour retenir.",
    },
    Stop {
        spot: "journee",
        screen: Screen::Home,
        title: "La ration du jour",
        text: "Les scribes étaient payés en orge : vous aussi. Chaque bonne réponse et chaque tracé rapportent des sila₃. Quelques minutes par jour suffisent à garder votre série.",
    },
    Stop {
        spot: "Révision",
        screen: Screen::Review,
        title: "La révision",
        text: "Un signe appris revient ici au moment où il commence à s'effacer. Une pastille rouge vous indique combien vous attendent.",
    },
    Stop {
        spot: "Signes",
        screen: Screen::Signs,
        title: "Les signes",
        text: "Le catalogue des 106 signes. Cherchez une lecture ou un sens, puis ouvrez une fiche pour voir le signe s'écrire, ses valeurs et les mots où il figure.",
    },
    Stop {
        spot: "Lectures",
        screen: Screen::Read,
        title: "La salle de lecture",
        text: "Vos textes déchiffrés, à relire. Passez la souris sur un signe de la tablette : une bulle vous dit comment il se lit et quel rôle il joue.",
    },
    Stop {
        spot: "Atelier",
        screen: Screen::Trace,
        title: "L'atelier",
        text: "Pour s'exercer au tracé : glissez de la tête du clou vers sa pointe, ou touchez simplement l'argile pour un crochet. En « argile libre », l'atelier cherche à quel signe ressemble votre dessin.",
    },
    Stop {
        spot: "Mon sceau",
        screen: Screen::Scribe,
        title: "Votre sceau",
        text: "Choisissez votre nom de scribe, puis composez vous-même votre sceau avec les signes de vos leçons acquises. Suivez aussi votre rang, vos journées et les sceaux gagnés.",
    },
    Stop {
        spot: "Réglages",
        screen: Screen::Settings,
        title: "Les réglages",
        text: "Thème de nuit ou de jour, ration quotidienne, transcription, animations. Vous pourrez y relancer cette visite quand vous voudrez.",
    },
];

/// Retient où se trouve un élément que la visite peut montrer.
pub fn mark(ui: &Ui, spot: &str, rect: Rect) {
    ui.data_mut(|d| d.insert_temp(Id::unique(("visite", spot.to_owned())), rect));
}

fn spot(ctx: &egui::Context, name: &str) -> Option<Rect> {
    ctx.data(|d| d.get_temp(Id::unique(("visite", name.to_owned()))))
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Tour {
    #[default]
    Off,
    /// La visite est proposée.
    Offer,
    /// Étape en cours.
    At(usize),
}

/// Ce que la visite demande à l'application.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ask {
    Nothing,
    /// Afficher l'écran de l'étape.
    Show(Screen),
    /// La visite est finie ou refusée.
    Close,
    /// Finie, et l'on commence la première leçon.
    Begin,
}

impl Tour {
    pub fn active(self) -> bool {
        self != Tour::Off
    }

    /// Avance ou recule ; hors des étapes, la visite s'arrête.
    fn go(&mut self, step: usize) -> Ask {
        match STOPS.get(step) {
            Some(s) => {
                *self = Tour::At(step);
                Ask::Show(s.screen)
            }
            None => {
                *self = Tour::Off;
                Ask::Close
            }
        }
    }

    /// Étape suivante ; la dernière peut enchaîner sur la première leçon.
    fn forward(&mut self, from: usize, first_lesson: bool) -> Ask {
        match self.go(from + 1) {
            Ask::Close if first_lesson => Ask::Begin,
            ask => ask,
        }
    }

    pub fn start(&mut self) -> Ask {
        self.go(0)
    }

    /// Traite les touches avant que les écrans, dessous, ne les voient.
    pub fn keys(&mut self, ctx: &egui::Context, first_lesson: bool) -> Ask {
        let hit = |k: Key| ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
        let (next, back, quit) = (
            hit(Key::Enter) | hit(Key::ArrowRight),
            hit(Key::ArrowLeft),
            hit(Key::Escape),
        );
        match *self {
            Tour::Off => Ask::Nothing,
            _ if quit => self.go(STOPS.len()),
            Tour::Offer if next => self.start(),
            Tour::At(i) if next => self.forward(i, first_lesson),
            Tour::At(i) if back && i > 0 => self.go(i - 1),
            _ => Ask::Nothing,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, p: &Palette, first_lesson: bool) -> Ask {
        match *self {
            Tour::Off => Ask::Nothing,
            Tour::Offer => self.offer(ctx, p),
            Tour::At(i) => self.stop(ctx, p, i, first_lesson),
        }
    }

    fn offer(&mut self, ctx: &egui::Context, p: &Palette) -> Ask {
        let mut ask = Ask::Nothing;
        egui::Modal::new(Id::unique("bienvenue"))
            .frame(card(p))
            .show(ctx, |ui| {
                ui.set_width(460.0);
                label(ui, "Bienvenue", bold(16.0), p.gold);
                label(ui, "À l'école des scribes", title(38.0), p.text);
                ui.add_space(4.0);
                label(
                    ui,
                    "Ici, vous apprendrez à lire et à tracer les signes sumériens, trois par trois, jusqu'à déchiffrer de vraies inscriptions vieilles de quatre mille ans.",
                    body(18.0),
                    p.text,
                );
                ui.add_space(4.0);
                label(
                    ui,
                    "Voulez-vous faire le tour du propriétaire ? Cela prend une minute.",
                    body(18.0),
                    p.muted,
                );
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if button(ui, p, "Faire la visite", Look::Primary).clicked() {
                        ask = self.start();
                    }
                    if button(ui, p, "Explorer seul", Look::Quiet).clicked() {
                        ask = self.go(STOPS.len());
                    }
                });
            });
        ask
    }

    fn stop(&mut self, ctx: &egui::Context, p: &Palette, i: usize, first_lesson: bool) -> Ask {
        let stop = &STOPS[i];
        let full = ctx.content_rect();
        // L'endroit n'est connu qu'une fois l'écran affiché.
        let Some(target) = spot(ctx, stop.spot) else {
            ctx.request_repaint();
            return Ask::Nothing;
        };
        let hole = target.expand(6.0).intersect(full);

        // Voile sur tout l'écran, percé à l'endroit montré. Il capte les clics.
        egui::Area::new(Id::unique("visite-voile"))
            .order(egui::Order::Foreground)
            .fixed_pos(full.min)
            .show(ctx, |ui| {
                ui.allocate_rect(full, Sense::click_and_drag());
                let dim = Color32::from_black_alpha(if p.night { 135 } else { 105 });
                for r in [
                    Rect::from_min_max(full.min, pos2(full.right(), hole.top())),
                    Rect::from_min_max(pos2(full.left(), hole.bottom()), full.max),
                    Rect::from_min_max(
                        pos2(full.left(), hole.top()),
                        pos2(hole.left(), hole.bottom()),
                    ),
                    Rect::from_min_max(
                        pos2(hole.right(), hole.top()),
                        pos2(full.right(), hole.bottom()),
                    ),
                ] {
                    ui.painter().rect_filled(r, 0, dim);
                }
                ui.painter().rect_stroke(
                    hole,
                    CornerRadius::same(14),
                    Stroke::new(3.0, p.gold),
                    egui::StrokeKind::Middle,
                );
            });

        // La bulle : à droite d'un élément étroit, sinon au-dessous ou au-dessus.
        let gap = 18.0;
        let width = 400.0;
        let (at, pivot) = if hole.right() + gap + width < full.right() && hole.width() < 200.0 {
            (hole.right_top() + vec2(gap, 0.0), egui::Align2::LEFT_TOP)
        } else if hole.bottom() + 270.0 < full.bottom() {
            (hole.left_bottom() + vec2(0.0, gap), egui::Align2::LEFT_TOP)
        } else {
            (hole.left_top() - vec2(0.0, gap), egui::Align2::LEFT_BOTTOM)
        };
        let last = i + 1 == STOPS.len();
        let mut ask = Ask::Nothing;
        egui::Area::new(Id::unique("visite-bulle").with(i))
            .order(egui::Order::Tooltip)
            .fixed_pos(at)
            .pivot(pivot)
            .constrain_to(full.shrink(12.0))
            .show(ctx, |ui| {
                card(p).show(ui, |ui| {
                    ui.set_width(width - 52.0);
                    ui.spacing_mut().item_spacing.y = 6.0;
                    label(
                        ui,
                        format!("Visite · {} sur {}", i + 1, STOPS.len()),
                        bold(15.0),
                        p.gold,
                    );
                    label(ui, stop.title, title(28.0), p.text);
                    label(ui, stop.text, body(17.0), p.text);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let next = match (last, first_lesson) {
                            (false, _) => "Suivant",
                            (true, true) => "Première leçon",
                            (true, false) => "Terminer",
                        };
                        if button(ui, p, next, Look::Primary).clicked() {
                            ask = self.forward(i, first_lesson);
                        }
                        if i > 0 && link(ui, p, "Précédent").clicked() {
                            ask = self.go(i - 1);
                        }
                        if !last && link(ui, p, "Quitter la visite").clicked() {
                            ask = self.go(STOPS.len());
                        }
                    });
                });
            });
        ask
    }
}

fn card(p: &Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.panel)
        .stroke(Stroke::new(1.0, p.line))
        .corner_radius(14)
        .inner_margin(26)
        .shadow(egui::Shadow {
            offset: [0, 6],
            blur: 24,
            spread: 0,
            color: Color32::from_black_alpha(110),
        })
}
