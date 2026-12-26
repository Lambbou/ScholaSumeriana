//! Tablette interactive : l'élève imprime les clous d'un signe à la souris,
//! au stylet ou au doigt.

use eframe::egui::{self, Align2, Color32, Mesh, Pos2, Rect, Sense, Shape, Stroke, Ui, vec2};

use crate::clay::{self, Clay, Fit, Ink, Tone};
use crate::data::{Glyph, Wedge};
use crate::theme::{Palette, blend, body, rgb};
use crate::trace::{self, Level, Miss, judge};

pub struct TraceState {
    pub sign: usize,
    pub level: Level,
    done: Vec<bool>,
    /// Instant de chaque empreinte réussie, pour l'animer.
    stamp: Vec<f64>,
    precision: f32,
    pub errors: u32,
    /// Erreurs depuis la dernière réussite : au-delà de deux, on aide.
    row: u32,
    press: Option<Pos2>,
    /// Dernier geste manqué, qui s'efface.
    ghost: Option<(Wedge, f64)>,
    pub message: Option<Miss>,
    /// Dernier emplacement de la tablette, pour les tests.
    #[cfg(test)]
    pub area: Option<Rect>,
}

impl TraceState {
    pub fn new(sign: usize, level: Level) -> TraceState {
        let n = clay::sign_glyph(sign).wedges.len();
        TraceState {
            sign,
            level,
            done: vec![false; n],
            stamp: vec![0.0; n],
            precision: 0.0,
            errors: 0,
            row: 0,
            press: None,
            ghost: None,
            message: None,
            #[cfg(test)]
            area: None,
        }
    }

    pub fn finished(&self) -> bool {
        self.done.iter().all(|&d| d)
    }

    pub fn precision(&self) -> f32 {
        let n = self.done.iter().filter(|&&d| d).count();
        if n == 0 {
            0.0
        } else {
            self.precision / n as f32
        }
    }

    pub fn stars(&self) -> u8 {
        trace::stars(self.precision(), self.errors)
    }

    pub fn count(&self) -> (usize, usize) {
        (self.done.iter().filter(|&&d| d).count(), self.done.len())
    }

    fn next(&self) -> Option<usize> {
        self.done.iter().position(|&d| !d)
    }
}

/// Largeur de tête d'un clou dessiné librement, selon sa longueur.
pub fn free_width(length: f32) -> f32 {
    (length * 0.30).clamp(20.0, 64.0)
}

/// Place d'un signe sur sa tablette.
pub fn placement(g: &Glyph, tablet: Rect) -> Fit {
    let margin = (tablet.height() * 0.14).max(26.0);
    // Un signe très simple ne doit pas devenir énorme.
    let limit = (tablet.height() / 1150.0).max(0.12);
    Fit::center(g.bounds, tablet.shrink(margin), limit)
}

/// Affiche la tablette et traite les gestes. Renvoie vrai à l'instant où le
/// signe vient d'être achevé.
pub fn canvas(
    ui: &mut Ui,
    rect: Rect,
    st: &mut TraceState,
    clay: &mut Clay,
    pal: &Palette,
    calm: bool,
) -> bool {
    let tone = Tone::Fresh;
    let g: &Glyph = clay::sign_glyph(st.sign);
    let painter = ui.painter_at(rect.expand(30.0));
    clay.tablet(&painter, rect, st.sign as u32, tone);
    let fit = placement(g, rect);
    #[cfg(test)]
    {
        st.area = Some(rect);
    }
    let now = ui.input(|i| i.time);
    let id = ui.scope_id().with(("trace", st.sign));
    let resp = ui
        .interact(rect, id, Sense::drag())
        .on_hover_cursor(egui::CursorIcon::Crosshair);
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Canvas,
            true,
            "Tablette d'argile : tracez le signe",
        )
    });

    let help = st.row >= 2;
    let next = st.next();
    // Modèle en filigrane.
    let ghost_alpha = match st.level {
        Level::Guided => 0.24,
        Level::Faint => 0.19,
        Level::Memory => 0.0,
    };
    let mut mesh = Mesh::default();
    let shade = rgb(70, 34, 18);
    for (i, w) in g.wedges.iter().enumerate() {
        if st.done[i] {
            continue;
        }
        let lead = Some(i) == next && (st.level == Level::Guided || help);
        let alpha = if lead { 0.42 } else { ghost_alpha };
        if alpha > 0.0 {
            let color = if lead {
                rgb(36, 72, 150).gamma_multiply(alpha + 0.12)
            } else {
                shade.gamma_multiply(alpha)
            };
            clay::press(&mut mesh, &w.map(|p| fit.screen(p)), Ink::Flat(color));
        }
    }
    painter.add(mesh);
    if st.level == Level::Memory && !help && st.count().0 == 0 {
        // Un cadre discret donne seulement l'emprise du signe.
        let frame = Rect::from_min_max(fit.screen(g.bounds.min), fit.screen(g.bounds.max));
        for s in Shape::dashed_line(
            &[
                frame.left_top(),
                frame.right_top(),
                frame.right_bottom(),
                frame.left_bottom(),
                frame.left_top(),
            ],
            Stroke::new(1.0, shade.gamma_multiply(0.45)),
            6.0,
            7.0,
        ) {
            painter.add(s);
        }
    }

    // Empreintes faites.
    let mut mesh = Mesh::default();
    let mut moving = false;
    for (i, w) in g.wedges.iter().enumerate() {
        if st.done[i] {
            let k = if calm {
                1.0
            } else {
                ((now - st.stamp[i]) / 0.16).clamp(0.0, 1.0) as f32
            };
            moving |= k < 1.0;
            clay::press(
                &mut mesh,
                &w.map(|p| fit.screen(p)),
                Ink::Pressed {
                    clay: tone.color(),
                    depth: 0.35 + 0.65 * k,
                },
            );
        }
    }
    painter.add(mesh);

    // Geste manqué qui s'efface.
    if let Some((w, t0)) = st.ghost {
        let k = 1.0 - ((now - t0) / 0.7) as f32;
        if k > 0.0 {
            let mut mesh = Mesh::default();
            clay::press(
                &mut mesh,
                &w,
                Ink::Flat(rgb(170, 48, 28).gamma_multiply(0.6 * k)),
            );
            painter.add(mesh);
            moving = true;
        } else {
            st.ghost = None;
        }
    }

    // Démonstration du prochain geste.
    if let Some(i) = next
        && (st.level == Level::Guided || help)
        && st.press.is_none()
    {
        let w = &g.wedges[i];
        let (from, to) = (fit.screen(w.head()), fit.screen(w.tail()));
        let t = if calm {
            0.0
        } else {
            ((now * 0.8) % 1.0) as f32
        };
        let blue = rgb(24, 56, 130);
        if w.is_press() {
            let r = 7.0 + 12.0 * t;
            painter.circle_stroke(
                from,
                r,
                Stroke::new(2.5, blue.gamma_multiply(1.0 - t * 0.8)),
            );
            painter.circle_filled(from, 5.0, blue);
        } else {
            painter.line_segment([from, to], Stroke::new(1.5, blue.gamma_multiply(0.5)));
            painter.circle_stroke(from, 9.0, Stroke::new(2.0, blue));
            let k = (t * 1.35).min(1.0);
            let dot = from + (to - from) * k * k * (3.0 - 2.0 * k);
            painter.circle_filled(dot, 6.0, blue);
            // Petite flèche à la pointe.
            let d = (to - from).normalized();
            let n = vec2(-d.y, d.x);
            painter.add(Shape::convex_polygon(
                vec![to + d * 5.0, to - d * 6.0 + n * 5.0, to - d * 6.0 - n * 5.0],
                blue.gamma_multiply(0.8),
                Stroke::NONE,
            ));
        }
        moving |= !calm;
    }

    // Gestes.
    let mut completed = false;
    for (from, to) in gestures(ui, rect, &mut st.press) {
        moving = true;
        if st.finished() {
            break;
        }
        let tol = trace::tolerance(g, st.level, fit.scale);
        match judge(g, &st.done, fit.local(from), fit.local(to), tol) {
            Ok((i, precision)) => {
                st.done[i] = true;
                st.stamp[i] = now;
                st.precision += precision;
                st.row = 0;
                st.message = None;
                completed = st.finished();
            }
            Err(m) => {
                st.errors += 1;
                st.row += 1;
                st.message = Some(m);
                st.ghost = Some((gesture_wedge(from, to), now));
            }
        }
    }
    let pointer = ui.input(|i| i.pointer.latest_pos());
    if let (Some(from), Some(to)) = (st.press, pointer) {
        let mut mesh = Mesh::default();
        clay::press(
            &mut mesh,
            &gesture_wedge(from, to),
            Ink::Pressed {
                clay: tone.color(),
                depth: 0.75,
            },
        );
        painter.add(mesh);
        stylus(&painter, to, pal);
    } else if resp.hovered()
        && let Some(p) = pointer
    {
        stylus(&painter, p, pal);
    }
    if moving {
        ui.ctx().request_repaint();
    }
    completed
}

/// Gestes achevés pendant cette image, du point d'appui au point de relâchement.
///
/// On lit les événements un à un : un appui très bref, comme le « toucher pour
/// cliquer » d'un pavé tactile, peut commencer et finir dans la même image.
pub fn gestures(ui: &Ui, area: Rect, press: &mut Option<Pos2>) -> Vec<(Pos2, Pos2)> {
    let mut done = Vec::new();
    if !ui.is_enabled() {
        *press = None;
        return done;
    }
    let events = ui.input(|i| i.events.clone());
    for e in events {
        if let egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            ..
        } = e
        {
            if pressed {
                *press = area.contains(pos).then_some(pos);
            } else if let Some(from) = press.take() {
                done.push((from, pos));
            }
        }
    }
    // Un relâchement perdu, hors de la fenêtre par exemple, annule le geste.
    if !ui.input(|i| i.pointer.primary_down()) {
        *press = None;
    }
    done
}

/// Empreinte correspondant au geste en cours, coordonnées écran.
pub fn gesture_wedge(from: Pos2, to: Pos2) -> Wedge {
    let d = (to - from).length();
    if d < 12.0 {
        Wedge::hook(from, 26.0)
    } else {
        Wedge::nail(from, to, free_width(d))
    }
}

/// Calame de roseau, dont le coin touche l'argile en `p`.
pub fn stylus(painter: &egui::Painter, p: Pos2, _pal: &Palette) {
    let dir = vec2(0.55, -0.84);
    let n = vec2(0.84, 0.55);
    let (len, w) = (74.0, 6.5);
    let a = p + n * 1.0;
    let b = a + dir * 12.0;
    let c = p + dir * len;
    let reed = rgb(214, 180, 104);
    painter.add(Shape::convex_polygon(
        vec![
            p,
            b + n * w,
            c + n * w,
            c - n * w * 0.2,
            p + dir * 10.0 - n * w * 0.2,
        ],
        reed,
        Stroke::NONE,
    ));
    painter.add(Shape::convex_polygon(
        vec![
            p + dir * 16.0 + n * w * 0.35,
            p + dir * 20.0 + n * w,
            c + n * w,
            c + n * w * 0.35,
        ],
        blend(reed, Color32::BLACK, 0.28),
        Stroke::NONE,
    ));
    for k in [0.45, 0.8] {
        let q = p + dir * len * k;
        painter.line_segment(
            [q - n * w * 0.2, q + n * w],
            Stroke::new(1.5, rgb(130, 96, 44)),
        );
    }
}

/// Message d'aide sous la tablette.
pub fn caption(ui: &mut Ui, st: &TraceState, pal: &Palette) {
    let (done, total) = st.count();
    let (text, color) = match st.message {
        Some(m) => (m.hint().to_owned(), pal.red),
        None => {
            let hook = st
                .next()
                .is_some_and(|i| clay::sign_glyph(st.sign).wedges[i].is_press());
            let text = match st.level {
                Level::Guided if hook => {
                    "Un crochet : touchez simplement le point bleu.".to_owned()
                }
                Level::Guided if done == 0 => {
                    "Suivez le point bleu : de la tête du clou vers sa pointe.".to_owned()
                }
                Level::Faint if done == 0 => {
                    "Repassez sur la trace, dans l'ordre que vous voulez.".to_owned()
                }
                Level::Memory if done == 0 => {
                    "Tracez le signe de mémoire, dans le cadre.".to_owned()
                }
                _ => format!("{done} sur {total}"),
            };
            (text, pal.muted)
        }
    };
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        body(17.0),
        color,
    );
}

/// Rectangle de tablette centré, aux proportions du signe.
pub fn tablet_rect(area: Rect, g: &Glyph) -> Rect {
    let ratio = (g.bounds.width() / g.bounds.height().max(1.0)).clamp(0.9, 1.9);
    let h = area.height().min(area.width() / ratio);
    Rect::from_center_size(area.center(), vec2(h * ratio, h))
}
