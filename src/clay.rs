//! Rendu de l'argile : tablettes et empreintes de calame en relief.

use std::collections::HashMap;

use eframe::egui::{
    self, Color32, ColorImage, Mesh, Painter, Pos2, Rect, TextureHandle, TextureOptions, Vec2,
    pos2, vec2,
};

use crate::data::{EM_HEIGHT, Glyph, Phrase, Wedge, mark_glyph};
use crate::theme::{blend, rgb};

/// Teintes d'argile.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Tone {
    /// Argile fraîche.
    Fresh,
    /// Argile cuite, plus rouge.
    Baked,
    /// Argile terne, pour ce qui est encore fermé.
    Dull,
}

impl Tone {
    pub fn color(self) -> Color32 {
        match self {
            Tone::Fresh => rgb(205, 164, 118),
            Tone::Baked => rgb(196, 128, 88),
            Tone::Dull => rgb(112, 112, 122),
        }
    }
}

/// Direction de la lumière : en haut à gauche, comme sur les photos de tablettes.
const LIGHT: [f32; 3] = [-0.52, -0.60, 0.61];

// ───────────────────────── Tablettes ─────────────────────────

#[derive(Default)]
pub struct Clay {
    cache: HashMap<(u32, u32, u32, Tone), TextureHandle>,
}

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1)
        ^ (y as u32).wrapping_mul(0x85EB_CA77)
        ^ seed.wrapping_mul(0xC2B2_AE3D);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    ((h ^ (h >> 15)) & 0xFFFF) as f32 / 65535.0
}

fn noise(x: f32, y: f32, seed: u32) -> f32 {
    let (xi, yi) = (x.floor(), y.floor());
    let smooth = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let (u, v) = (smooth(x - xi), smooth(y - yi));
    let h = |dx: i32, dy: i32| hash(xi as i32 + dx, yi as i32 + dy, seed);
    let top = h(0, 0) + (h(1, 0) - h(0, 0)) * u;
    let bottom = h(0, 1) + (h(1, 1) - h(0, 1)) * u;
    top + (bottom - top) * v
}

/// Image d'une tablette bombée, bords arrondis et grain d'argile.
fn tablet_image(w: usize, h: usize, seed: u32, tone: Tone, unit: f32) -> ColorImage {
    let (wf, hf) = (w as f32, h as f32);
    let short = wf.min(hf);
    let radius = (short * 0.16).min(26.0 * unit);
    let edge = (short * 0.20).min(26.0 * unit).max(2.0);
    let base = tone.color();
    let mut pixels = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            // Contour légèrement irrégulier.
            let wobble = (noise(px / (34.0 * unit), py / (34.0 * unit), seed) - 0.5) * 2.4 * unit;
            let qx = (px - wf / 2.0).abs() - (wf / 2.0 - radius - 1.5 * unit);
            let qy = (py - hf / 2.0).abs() - (hf / 2.0 - radius - 1.5 * unit);
            let outside = vec2(qx.max(0.0), qy.max(0.0)).length();
            let d = radius - outside - qx.max(qy).min(0.0) + wobble;
            let alpha = (d + 0.5).clamp(0.0, 1.0);
            if alpha <= 0.0 {
                pixels.push(Color32::TRANSPARENT);
                continue;
            }
            // Pente du bord, dirigée vers l'extérieur.
            let slope = (1.0 - d / edge).clamp(0.0, 1.0);
            let slope = slope * slope;
            let (sx, sy) = ((px - wf / 2.0).signum(), (py - hf / 2.0).signum());
            let dir = if qx > 0.0 && qy > 0.0 {
                vec2(qx * sx, qy * sy).normalized()
            } else if qx > qy {
                vec2(sx, 0.0)
            } else {
                vec2(0.0, sy)
            };
            let bump = |f: f32, k: u32, turn: f32| {
                let (sin, cos) = turn.sin_cos();
                let (u, v) = (
                    (px * cos - py * sin) / (f * unit),
                    (px * sin + py * cos) / (f * unit),
                );
                let e = 1.0 / (f * unit);
                let du = noise(u + e, v, seed + k) - noise(u - e, v, seed + k);
                let dv = noise(u, v + e, seed + k) - noise(u, v - e, seed + k);
                vec2(du * cos + dv * sin, dv * cos - du * sin) * unit
            };
            // Deux échelles d'ondulation, tournées l'une par rapport à l'autre
            // pour ne laisser voir aucun quadrillage.
            let relief = bump(46.0, 1, 0.5) * 3.4 + bump(13.0, 2, 1.1) * 0.42;
            let n = [
                dir.x * slope * 1.1 - relief.x,
                dir.y * slope * 1.1 - relief.y,
                1.0,
            ];
            let len = (n[0] * n[0] + n[1] * n[1] + 1.0).sqrt();
            let lit = (n[0] * LIGHT[0] + n[1] * LIGHT[1] + n[2] * LIGHT[2]) / len;
            let grain = noise(px / (1.6 * unit), py / (1.6 * unit), seed + 3) - 0.5;
            let patch = noise(px / (90.0 * unit), py / (90.0 * unit), seed + 4) - 0.5;
            let mut k = 1.0 + (lit - LIGHT[2]) * 0.95 + grain * 0.045 + patch * 0.07;
            // Quelques inclusions sombres.
            if hash(
                x as i32 / (2.0 * unit).max(1.0) as i32,
                y as i32 / (2.0 * unit).max(1.0) as i32,
                seed + 9,
            ) > 0.9992
            {
                k *= 0.78;
            }
            let c = |v: u8| (v as f32 * k).clamp(0.0, 255.0) as u8;
            let a = (alpha * 255.0) as u8;
            pixels.push(Color32::from_rgba_unmultiplied(
                c(base.r()),
                c(base.g()),
                c(base.b()),
                a,
            ));
        }
    }
    ColorImage::new([w, h], pixels)
}

impl Clay {
    /// Dessine une tablette d'argile et son ombre portée.
    pub fn tablet(&mut self, painter: &Painter, rect: Rect, seed: u32, tone: Tone) {
        let unit = painter.pixels_per_point();
        // Les tailles sont arrondies pour réutiliser les textures.
        let q = |v: f32| ((v / 16.0).ceil() * 16.0).max(16.0);
        let (w, h) = (q(rect.width()), q(rect.height()));
        let seed = seed % 6;
        let key = ((w * unit) as u32, (h * unit) as u32, seed, tone);
        if !self.cache.contains_key(&key) {
            if self.cache.len() > 160 {
                self.cache.clear();
            }
            let image = tablet_image(key.0 as usize, key.1 as usize, seed * 17 + 5, tone, unit);
            let name = format!("argile-{key:?}");
            let tex = painter
                .ctx()
                .load_texture(name, image, TextureOptions::LINEAR);
            self.cache.insert(key, tex);
        }
        let shadow = egui::Shadow {
            offset: [0, (rect.height() * 0.03).clamp(2.0, 10.0) as i8],
            blur: (rect.height() * 0.10).clamp(6.0, 34.0) as u8,
            spread: 0,
            color: Color32::from_black_alpha(90),
        };
        let r = (rect.width().min(rect.height()) * 0.16).min(26.0);
        painter.add(shadow.as_shape(rect.shrink(1.0), r));
        let tex = &self.cache[&key];
        painter.image(
            tex.id(),
            rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }
}

// ───────────────────────── Empreintes ─────────────────────────

/// Passage du repère d'un signe à l'écran.
#[derive(Clone, Copy, Debug)]
pub struct Fit {
    pub origin: Pos2,
    pub scale: f32,
}

impl Fit {
    /// Centre le dessin dans `rect` sans dépasser `max_scale`.
    pub fn center(bounds: Rect, rect: Rect, max_scale: f32) -> Fit {
        let scale = (rect.width() / bounds.width().max(1.0))
            .min(rect.height() / bounds.height().max(1.0))
            .min(max_scale);
        Fit {
            origin: rect.center() - bounds.center().to_vec2() * scale,
            scale,
        }
    }

    pub fn screen(&self, p: Pos2) -> Pos2 {
        self.origin + p.to_vec2() * self.scale
    }

    pub fn local(&self, p: Pos2) -> Pos2 {
        ((p - self.origin) / self.scale).to_pos2()
    }
}

fn bezier(a: Pos2, b: Pos2, c: Pos2, d: Pos2, t: f32) -> Pos2 {
    let u = 1.0 - t;
    let v = a.to_vec2() * (u * u * u)
        + b.to_vec2() * (3.0 * u * u * t)
        + c.to_vec2() * (3.0 * u * t * t)
        + d.to_vec2() * (t * t * t);
    v.to_pos2()
}

const STEPS: usize = 9;

/// Géométrie d'une empreinte : bandes entre un bord et le fond du sillon.
struct Relief {
    /// Chaque bande : points du bord, points du fond, profondeurs du fond.
    strips: Vec<(Vec<Pos2>, Vec<Pos2>, Vec<f32>)>,
}

fn relief(w: &Wedge) -> Relief {
    match *w {
        Wedge::Nail { a, b, tip } => {
            let mid = a + (b - a) * 0.5;
            let axis = tip - mid;
            let len = axis.length().max(1e-3);
            let u = axis / len;
            let half = (a - mid).length();
            let side = {
                let n = vec2(-u.y, u.x);
                if (a - mid).dot(n) < 0.0 { -n } else { n }
            };
            let tail = (half * 0.11).min(len * 0.05);
            let flank = |corner: Pos2, s: Vec2| -> Vec<Pos2> {
                (0..=STEPS)
                    .map(|i| {
                        bezier(
                            corner,
                            mid + u * len * 0.24 + s * half * 0.62,
                            mid + u * len * 0.56 + s * tail * 1.4,
                            tip + s * tail,
                            i as f32 / STEPS as f32,
                        )
                    })
                    .collect()
            };
            // Le point le plus profond se trouve juste derrière la tête.
            let start = (half * 0.75).min(len * 0.30);
            let floor: Vec<Pos2> = (0..=STEPS)
                .map(|i| mid + u * (start + (len - start) * i as f32 / STEPS as f32))
                .collect();
            let depth: Vec<f32> = (0..=STEPS)
                .map(|i| half * 0.95 * (1.0 - i as f32 / STEPS as f32).powf(1.15))
                .collect();
            let head: Vec<Pos2> = (0..=STEPS)
                .map(|i| {
                    let t = i as f32 / STEPS as f32;
                    a + (b - a) * t + u * half * 0.11 * 4.0 * t * (1.0 - t)
                })
                .collect();
            Relief {
                strips: vec![
                    (flank(a, side), floor.clone(), depth.clone()),
                    (flank(b, -side), floor.clone(), depth.clone()),
                    (head, vec![floor[0]; STEPS + 1], vec![depth[0]; STEPS + 1]),
                ],
            }
        }
        Wedge::Hook {
            apex,
            notch,
            up,
            down,
        } => {
            let size = (up - down).length() * 0.5;
            let deep = apex + (notch - apex) * 0.62;
            let mut strips = Vec::new();
            for end in [up, down] {
                let cap = end + vec2(size * 0.045, (notch.y - end.y).signum() * size * 0.03);
                let centre = end + (cap - end) * 0.5;
                let bow = (apex + (end - apex) * 0.5 - notch) * 0.10;
                let line = |from: Pos2, to: Pos2, b: Vec2| -> Vec<Pos2> {
                    (0..=STEPS)
                        .map(|i| {
                            let t = i as f32 / STEPS as f32;
                            from + (to - from) * t + b * 4.0 * t * (1.0 - t)
                        })
                        .collect()
                };
                let floor = line(deep, centre, bow * 0.5);
                let depth: Vec<f32> = (0..=STEPS)
                    .map(|i| size * 0.42 * (1.0 - i as f32 / STEPS as f32).powf(0.9))
                    .collect();
                strips.push((line(apex, end, -bow * 0.25), floor.clone(), depth.clone()));
                strips.push((line(notch, cap, bow), floor, depth));
            }
            Relief { strips }
        }
    }
}

/// Aspect d'une empreinte.
#[derive(Clone, Copy, Debug)]
pub enum Ink {
    /// En creux dans l'argile de cette couleur ; `depth` va de 0 à 1.
    Pressed { clay: Color32, depth: f32 },
    /// Aplat, pour les modèles à suivre et les signes hors argile.
    Flat(Color32),
}

impl Ink {
    pub fn on(tone: Tone) -> Ink {
        Ink::Pressed {
            clay: tone.color(),
            depth: 1.0,
        }
    }
}

/// Ajoute une empreinte au maillage, coordonnées écran.
pub fn press(mesh: &mut Mesh, wedge: &Wedge, ink: Ink) {
    let r = relief(wedge);
    match ink {
        Ink::Flat(color) => {
            for (edge, floor, _) in &r.strips {
                strip(mesh, edge, floor, |_, _| color);
            }
        }
        Ink::Pressed { clay, depth } => {
            let d = depth.clamp(0.0, 1.0);
            // Liseré clair du côté opposé à la lumière.
            let rim = blend(clay, rgb(255, 240, 214), 0.55).gamma_multiply(0.55 * d);
            let off = vec2(0.9, 1.1);
            for (edge, floor, _) in &r.strips {
                let e: Vec<Pos2> = edge.iter().map(|p| *p + off).collect();
                let f: Vec<Pos2> = floor.iter().map(|p| *p + off).collect();
                strip(mesh, &e, &f, |_, _| rim);
            }
            let shadow = blend(clay, rgb(44, 20, 12), 0.86);
            let bright = blend(clay, rgb(255, 232, 200), 0.36);
            for (edge, floor, z) in &r.strips {
                strip(mesh, edge, floor, |i, _| {
                    // Normale du plan passant par le bord et le fond.
                    let across = floor[i] - edge[i];
                    let w = across.length().max(0.6);
                    let steep = (z[i] * d / w).min(2.2);
                    let n = across / w * steep;
                    let len = (1.0 + n.length_sq()).sqrt();
                    let lit = (n.x * LIGHT[0] + n.y * LIGHT[1] + LIGHT[2]) / len;
                    // Le fond des creux reçoit moins de lumière ambiante.
                    let v = (lit - LIGHT[2]) * 1.25 - 0.16 * d;
                    let c = if v < 0.0 {
                        blend(clay, shadow, (-v * 1.25).min(1.0))
                    } else {
                        blend(clay, bright, (v * 1.7).min(1.0))
                    };
                    let fade = (z[i] * d / 1.6).clamp(0.25, 1.0);
                    blend(blend(clay, shadow, 0.30 * d), c, fade)
                });
            }
        }
    }
}

/// Bande de triangles entre un bord et le fond du sillon. Le bord se prolonge
/// d'un pixel transparent : c'est l'anticrénelage, sans dépendre de la carte graphique.
fn strip(mesh: &mut Mesh, edge: &[Pos2], floor: &[Pos2], color: impl Fn(usize, bool) -> Color32) {
    let base = mesh.vertices.len() as u32;
    let n = edge.len();
    for i in 0..n {
        let along = edge[(i + 1).min(n - 1)] - edge[i.saturating_sub(1)];
        let mut out = vec2(-along.y, along.x).normalized();
        if out.dot(floor[i] - edge[i]) > 0.0 {
            out = -out;
        }
        mesh.colored_vertex(edge[i] - out * 0.4, color(i, false));
        mesh.colored_vertex(floor[i], color(i, true));
        mesh.colored_vertex(edge[i] + out * 0.6, Color32::TRANSPARENT);
    }
    for i in 0..n as u32 - 1 {
        let k = base + i * 3;
        mesh.add_triangle(k, k + 1, k + 3);
        mesh.add_triangle(k + 1, k + 4, k + 3);
        mesh.add_triangle(k, k + 2, k + 3);
        mesh.add_triangle(k + 2, k + 5, k + 3);
    }
}

pub fn glyph(painter: &Painter, g: &Glyph, fit: Fit, ink: Ink) {
    let mut mesh = Mesh::default();
    for w in &g.wedges {
        press(&mut mesh, &w.map(|p| fit.screen(p)), ink);
    }
    painter.add(mesh);
}

/// Signe centré dans un rectangle.
pub fn glyph_in(painter: &Painter, g: &Glyph, rect: Rect, ink: Ink) {
    glyph(painter, g, Fit::center(g.bounds, rect, f32::MAX), ink);
}

/// Écrit un signe clou après clou. `t` compte les empreintes déjà faites.
pub fn glyph_progress(painter: &Painter, g: &Glyph, fit: Fit, tone: Tone, t: f32) {
    let mut mesh = Mesh::default();
    for (i, w) in g.wedges.iter().enumerate() {
        let k = (t - i as f32).clamp(0.0, 1.0);
        if k > 0.0 {
            press(
                &mut mesh,
                &w.map(|p| fit.screen(p)),
                Ink::Pressed {
                    clay: tone.color(),
                    depth: k,
                },
            );
        }
    }
    painter.add(mesh);
}

/// Un signe placé dans une ligne.
pub struct Placed {
    pub piece: usize,
    pub glyph: Glyph,
    /// Décalage horizontal et largeur, en points.
    pub x: f32,
    pub width: f32,
}

/// Une ligne de cunéiforme prête à dessiner.
pub struct ClayLine {
    pub items: Vec<Placed>,
    pub width: f32,
    pub height: f32,
}

impl ClayLine {
    pub fn new(phrase: &Phrase, height: f32) -> ClayLine {
        let k = height / EM_HEIGHT;
        let mut x = 0.0;
        let mut items = Vec::new();
        for (i, p) in phrase.pieces.iter().enumerate() {
            if p.space {
                x += height * 0.28;
            }
            for m in &p.marks {
                let g = mark_glyph(m);
                // Les chasses de la police sont larges : on resserre un peu.
                let width = (g.bounds.width() + 110.0) * k;
                items.push(Placed {
                    piece: i,
                    glyph: g,
                    x,
                    width,
                });
                x += width;
            }
        }
        ClayLine {
            items,
            width: x,
            height,
        }
    }

    /// La plus grande hauteur, au plus `height`, pour laquelle la ligne tient.
    pub fn fitted(phrase: &Phrase, height: f32, max_width: f32) -> ClayLine {
        let line = ClayLine::new(phrase, height);
        if line.width <= max_width {
            return line;
        }
        ClayLine::new(phrase, height * max_width / line.width)
    }

    pub fn rect_of(&self, item: &Placed, at: Pos2) -> Rect {
        Rect::from_min_size(at + vec2(item.x, 0.0), vec2(item.width, self.height))
    }

    pub fn paint(&self, painter: &Painter, at: Pos2, ink: impl Fn(&Placed) -> Ink) {
        let k = self.height / EM_HEIGHT;
        let mut mesh = Mesh::default();
        for it in &self.items {
            let left = it.x + 55.0 * k - it.glyph.bounds.left() * k;
            let fit = Fit {
                origin: at + vec2(left, 0.0),
                scale: k,
            };
            let ink = ink(it);
            for w in &it.glyph.wedges {
                press(&mut mesh, &w.map(|p| fit.screen(p)), ink);
            }
        }
        painter.add(mesh);
    }
}

/// Glyphe d'un signe seul, pour les vignettes.
pub fn sign_glyph(sign: usize) -> &'static Glyph {
    &crate::data::data().signs[sign].glyph
}
