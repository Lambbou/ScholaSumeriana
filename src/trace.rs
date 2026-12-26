//! Jugement des gestes de tracé, et reconnaissance d'un signe dessiné librement.

#[cfg(test)]
use eframe::egui::vec2;
use eframe::egui::{Pos2, Rect, pos2};

use crate::data::{Glyph, Wedge, data};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    /// Le modèle est visible et le prochain clou est montré.
    Guided,
    /// Seule une trace légère reste visible.
    Faint,
    /// De mémoire.
    Memory,
}

impl Level {
    pub fn label(self) -> &'static str {
        match self {
            Level::Guided => "Guidé",
            Level::Faint => "Estompé",
            Level::Memory => "De mémoire",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Miss {
    /// Un simple appui là où il fallait un clou.
    TooShort,
    /// Le geste va de la pointe vers la tête.
    Backwards,
    /// Bon départ, mauvaise direction.
    Direction,
    /// Rien n'est attendu à cet endroit.
    Place,
    /// Il ne reste que des crochets, qui se font d'un appui.
    Press,
}

impl Miss {
    pub fn hint(self) -> &'static str {
        match self {
            Miss::TooShort => "Posez la tête du clou, puis glissez jusqu'à la pointe.",
            Miss::Backwards => "À l'envers : partez de la tête, large, vers la pointe.",
            Miss::Direction => "Bon départ, mais le clou part dans une autre direction.",
            Miss::Place => "Aucun clou ne commence ici.",
            Miss::Press => "Un crochet se fait d'un simple appui, au creux de l'angle.",
        }
    }
}

/// Écart, en unités du signe, sous lequel un geste est un simple appui.
fn press_limit(glyph: &Glyph) -> f32 {
    glyph.size() * 0.045
}

/// Cherche l'empreinte encore à faire qui correspond le mieux au geste.
///
/// Les positions sont dans le repère du signe ; `tolerance` est la distance
/// admise autour de la tête. Renvoie l'indice et la précision, de 0 à 1.
pub fn judge(
    glyph: &Glyph,
    done: &[bool],
    from: Pos2,
    to: Pos2,
    tolerance: f32,
) -> Result<(usize, f32), Miss> {
    let gesture = to - from;
    let short = gesture.length() < press_limit(glyph);
    let mut best: Option<(f32, usize, f32)> = None;
    let mut miss = (f32::MAX, Miss::Place);
    let mut note = |distance: f32, m: Miss| {
        if distance < miss.0 {
            miss = (distance, m);
        }
    };
    for (i, w) in glyph.wedges.iter().enumerate() {
        if done[i] {
            continue;
        }
        let off = (from - w.head()).length();
        if w.is_press() {
            // On accepte aussi de suivre une branche du crochet.
            let near = w
                .points()
                .iter()
                .map(|p| (from - *p).length() + tolerance * 0.35)
                .fold(off, f32::min);
            let off = near;
            if off <= tolerance * 1.2 && gesture.length() < w.width() * 1.3 {
                let precision = 1.0 - 0.5 * (off / tolerance).min(1.0);
                // À distance égale, un appui franc désigne plutôt un crochet.
                let cost = off / tolerance + if short { 0.0 } else { 0.5 };
                if best.is_none_or(|b| cost < b.0) {
                    best = Some((cost, i, precision));
                }
            } else {
                note(off, Miss::Place);
            }
            continue;
        }
        if short {
            if off <= tolerance {
                note(off, Miss::TooShort);
            }
            continue;
        }
        let axis = w.tail() - w.head();
        let cos = (gesture.normalized().dot(axis.normalized())).clamp(-1.0, 1.0);
        let angle = cos.acos().to_degrees();
        let end = (to - w.tail()).length();
        if off <= tolerance {
            let ratio = gesture.length() / axis.length();
            if angle <= 32.0 && (0.4..=1.9).contains(&ratio) || end <= tolerance * 0.8 {
                let precision = 1.0
                    - 0.4 * (off / tolerance)
                    - 0.3 * (angle / 32.0).min(1.0)
                    - 0.2 * (ratio.ln().abs() / 0.7).min(1.0);
                let cost = off / tolerance + angle / 32.0 + ratio.ln().abs() * 0.5;
                if best.is_none_or(|b| cost < b.0) {
                    best = Some((cost, i, precision.clamp(0.1, 1.0)));
                }
            } else {
                note(off, Miss::Direction);
            }
        } else if (from - w.tail()).length() <= tolerance && (to - w.head()).length() <= tolerance {
            note(0.0, Miss::Backwards);
        }
    }
    let only_presses = glyph
        .wedges
        .iter()
        .zip(done)
        .all(|(w, d)| *d || w.is_press());
    if only_presses {
        miss.1 = Miss::Press;
    }
    best.map(|b| (b.1, b.2)).ok_or(miss.1)
}

/// Tolérance autour des têtes, en unités du signe. `scale` : points par unité.
pub fn tolerance(glyph: &Glyph, level: Level, scale: f32) -> f32 {
    let share = match level {
        Level::Guided => 0.10,
        Level::Faint => 0.12,
        Level::Memory => 0.17,
    };
    (glyph.size() * share).max(22.0 / scale)
}

/// Étoiles accordées à un tracé.
pub fn stars(precision: f32, errors: u32) -> u8 {
    match (precision, errors) {
        (p, 0) if p >= 0.7 => 3,
        (p, e) if p >= 0.5 && e <= 2 => 2,
        _ => 1,
    }
}

// ───────────────────────── Reconnaissance ─────────────────────────

/// Ramène un point dans un cadre carré de côté 1, centré.
fn normalized(p: Pos2, bounds: Rect) -> Pos2 {
    let side = bounds.width().max(bounds.height()).max(1.0);
    let d = p - bounds.center();
    pos2(d.x / side, d.y / side)
}

fn distance(drawn: &[Wedge], model: &Glyph) -> f32 {
    let bounds = Rect::from_points(&drawn.iter().flat_map(|w| w.points()).collect::<Vec<_>>());
    let feature = |w: &Wedge, b: Rect| {
        (
            normalized(w.head(), b),
            normalized(w.tail(), b),
            w.is_press(),
        )
    };
    let a: Vec<_> = drawn.iter().map(|w| feature(w, bounds)).collect();
    let mut b: Vec<_> = model
        .wedges
        .iter()
        .map(|w| feature(w, model.bounds))
        .collect();
    let gap = a.len().abs_diff(b.len()) as f32;
    let mut total = 0.0;
    for x in &a {
        let cost = |y: &(Pos2, Pos2, bool)| {
            (x.0 - y.0).length() + 0.6 * (x.1 - y.1).length() + if x.2 == y.2 { 0.0 } else { 0.25 }
        };
        let Some((i, c)) = b
            .iter()
            .map(cost)
            .enumerate()
            .min_by(|p, q| p.1.total_cmp(&q.1))
        else {
            break;
        };
        total += c;
        b.swap_remove(i);
    }
    (total + 0.45 * gap) / a.len().max(model.wedges.len()) as f32
}

/// Signes ressemblant le plus au dessin, du meilleur au moins bon.
/// La valeur associée est la distance : plus elle est petite, mieux c'est.
pub fn recognize(drawn: &[Wedge], count: usize) -> Vec<(usize, f32)> {
    if drawn.is_empty() {
        return Vec::new();
    }
    let mut all: Vec<(usize, f32)> = data()
        .signs
        .iter()
        .enumerate()
        .map(|(i, s)| (i, distance(drawn, &s.glyph)))
        .collect();
    all.sort_by(|a, b| a.1.total_cmp(&b.1));
    all.truncate(count);
    all
}

/// Geste idéal d'une empreinte.
#[cfg(test)]
pub fn ideal_gesture(w: &Wedge) -> (Pos2, Pos2) {
    if w.is_press() {
        (w.head(), w.head() + vec2(1.0, 0.0))
    } else {
        (w.head(), w.tail())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Trace chaque signe dans l'ordre avec un geste décalé de `jitter`.
    fn play(level: Level, jitter: f32) {
        for s in &data().signs {
            let g = &s.glyph;
            let tol = tolerance(g, level, 0.4);
            let mut done = vec![false; g.wedges.len()];
            for (i, w) in g.wedges.iter().enumerate() {
                let (from, to) = ideal_gesture(w);
                let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
                let d = vec2(sign, 1.0) * jitter * g.size();
                let (hit, _) = judge(g, &done, from + d, to + d, tol)
                    .unwrap_or_else(|m| panic!("{} clou {i} : {m:?}", s.id));
                assert!(!done[hit]);
                done[hit] = true;
            }
            assert!(done.iter().all(|&d| d));
        }
    }

    #[test]
    fn every_sign_can_be_traced() {
        play(Level::Guided, 0.0);
        play(Level::Faint, 0.0);
        play(Level::Memory, 0.0);
    }

    #[test]
    fn a_shaky_hand_still_succeeds() {
        play(Level::Guided, 0.015);
        play(Level::Memory, 0.02);
    }

    #[test]
    fn a_perfect_gesture_is_precise() {
        let g = &data().signs[data().sign_by_id("AN").unwrap()].glyph;
        let (from, to) = ideal_gesture(&g.wedges[0]);
        let (i, p) = judge(g, &[false; 4], from, to, tolerance(g, Level::Guided, 0.4)).unwrap();
        assert_eq!(i, 0);
        assert!(p > 0.95);
    }

    #[test]
    fn mistakes_are_explained() {
        let g = &data().signs[data().sign_by_id("DIŠ").unwrap()].glyph;
        let w = &g.wedges[0];
        let tol = tolerance(g, Level::Guided, 0.4);
        let try_it = |from, to| judge(g, &[false], from, to, tol).unwrap_err();
        assert_eq!(try_it(w.tail(), w.head()), Miss::Backwards);
        assert_eq!(try_it(w.head(), w.head()), Miss::TooShort);
        assert_eq!(
            try_it(w.head(), w.head() + vec2(w.length(), 0.0)),
            Miss::Direction
        );
        assert_eq!(
            try_it(w.head() + vec2(900.0, 0.0), w.tail() + vec2(900.0, 0.0)),
            Miss::Place
        );
    }

    #[test]
    fn a_hook_accepts_a_tap_or_a_stroke_along_its_arm() {
        let g = &data().signs[data().sign_by_id("U").unwrap()].glyph;
        let Wedge::Hook {
            apex,
            notch,
            up,
            down,
        } = g.wedges[0]
        else {
            panic!("U est un crochet")
        };
        let tol = tolerance(g, Level::Guided, 0.4);
        for (from, to) in [
            (apex, apex),
            (notch, notch),
            (apex, up),
            (up, apex),
            (apex, down),
        ] {
            assert!(judge(g, &[false], from, to, tol).is_ok(), "{from:?} {to:?}");
        }
        let far = apex + vec2(900.0, 0.0);
        assert_eq!(judge(g, &[false], far, far, tol), Err(Miss::Press));
    }

    #[test]
    fn a_carefully_drawn_sign_is_recognized() {
        for (i, s) in data().signs.iter().enumerate() {
            // Même dessin, déplacé et agrandi.
            let drawn: Vec<Wedge> = s
                .glyph
                .wedges
                .iter()
                .map(|w| w.map(|p| pos2(p.x * 0.4 + 120.0, p.y * 0.4 - 30.0)))
                .collect();
            assert_eq!(recognize(&drawn, 1)[0].0, i, "{}", s.id);
        }
    }
}
