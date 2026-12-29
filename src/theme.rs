//! Couleurs, polices et petits éléments d'interface dessinés à la main.
//!
//! La palette vient de l'« Étendard d'Ur » : lapis-lazuli, coquille, cornaline, or.

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Key,
    Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};

use crate::data::{Phrase, Role};
use crate::progress::Appearance;

pub const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub night: bool,
    pub bg: Color32,
    pub panel: Color32,
    pub raised: Color32,
    pub line: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub gold: Color32,
    pub lapis: Color32,
    pub red: Color32,
    pub green: Color32,
    pub log: Color32,
    pub phon: Color32,
    pub det: Color32,
    /// Bouton principal : fond et texte.
    pub primary: Color32,
    pub on_primary: Color32,
}

impl Palette {
    pub fn of(a: Appearance) -> Palette {
        match a {
            Appearance::Night => Palette {
                night: true,
                bg: rgb(13, 23, 45),
                panel: rgb(20, 34, 63),
                raised: rgb(29, 47, 84),
                line: rgb(48, 70, 114),
                text: rgb(243, 236, 221),
                muted: rgb(170, 183, 207),
                gold: rgb(232, 186, 88),
                lapis: rgb(104, 150, 232),
                red: rgb(236, 124, 92),
                green: rgb(112, 200, 160),
                log: rgb(240, 200, 112),
                phon: rgb(126, 208, 172),
                det: rgb(244, 146, 118),
                primary: rgb(243, 236, 221),
                on_primary: rgb(16, 28, 54),
            },
            Appearance::Day => Palette {
                night: false,
                bg: rgb(228, 232, 238),
                panel: rgb(247, 248, 250),
                raised: rgb(255, 255, 255),
                line: rgb(194, 203, 217),
                text: rgb(20, 34, 63),
                muted: rgb(83, 98, 126),
                gold: rgb(150, 98, 8),
                lapis: rgb(32, 80, 168),
                red: rgb(176, 62, 34),
                green: rgb(18, 112, 78),
                log: rgb(136, 86, 0),
                phon: rgb(14, 106, 80),
                det: rgb(172, 58, 32),
                primary: rgb(32, 64, 130),
                on_primary: rgb(255, 255, 255),
            },
        }
    }

    pub fn role(&self, r: Role) -> Color32 {
        match r {
            Role::Logogram | Role::Number => self.log,
            Role::Phonogram => self.phon,
            Role::Determinative => self.det,
        }
    }
}

/// Mélange linéaire de deux couleurs.
pub fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t.clamp(0.0, 1.0))
}

// ───────────────────────── Polices ─────────────────────────

pub fn title(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("titre".into()))
}
pub fn body(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("gras".into()))
}
pub fn translit(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("translitteration".into()))
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut f = FontDefinitions::empty();
    let mut add = |name: &str, bytes: &'static [u8]| {
        f.font_data
            .insert(name.to_owned(), FontData::from_static(bytes).into());
    };
    add(
        "alegreya",
        include_bytes!("../assets/fonts/AlegreyaSans-Regular.ttf"),
    );
    add(
        "alegreya-gras",
        include_bytes!("../assets/fonts/AlegreyaSans-Bold.ttf"),
    );
    add(
        "cormorant",
        include_bytes!("../assets/fonts/CormorantGaramond-SemiBold.ttf"),
    );
    add(
        "gentium",
        include_bytes!("../assets/fonts/GentiumPlus-Italic.ttf"),
    );
    add(
        "cuneiforme",
        include_bytes!("../assets/fonts/NotoSansCuneiform-Regular.ttf"),
    );
    let mut family = |fam: FontFamily, main: &str| {
        let mut list = vec![main.to_owned()];
        for n in ["gentium", "alegreya", "cuneiforme"] {
            if n != main {
                list.push(n.to_owned());
            }
        }
        f.families.insert(fam, list);
    };
    family(FontFamily::Proportional, "alegreya");
    family(FontFamily::Monospace, "alegreya");
    family(FontFamily::Name("gras".into()), "alegreya-gras");
    family(FontFamily::Name("titre".into()), "cormorant");
    family(FontFamily::Name("translitteration".into()), "gentium");
    ctx.set_fonts(f);
}

pub fn install_style(ctx: &egui::Context, p: &Palette) {
    let theme = if p.night {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    };
    ctx.set_theme(theme);
    let mut v = theme.default_visuals();
    v.panel_fill = p.bg;
    v.window_fill = p.panel;
    v.window_stroke = Stroke::new(1.0, p.line);
    v.extreme_bg_color = p.raised;
    v.override_text_color = Some(p.text);
    v.selection.bg_fill = p.lapis.gamma_multiply(0.45);
    v.selection.stroke = Stroke::new(1.0, p.text);
    v.widgets.inactive.bg_fill = p.raised;
    v.widgets.inactive.weak_bg_fill = p.raised;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, p.line);
    v.widgets.hovered.bg_stroke = Stroke::new(1.5, p.lapis);
    v.widgets.active.bg_stroke = Stroke::new(1.5, p.lapis);
    ctx.set_visuals_of(theme, v);
    ctx.all_styles_mut(|s| {
        s.interaction.selectable_labels = false;
        s.spacing.item_spacing = vec2(10.0, 8.0);
        // La molette fait aussi défiler les bandes horizontales.
        s.always_scroll_the_only_direction = true;
        s.spacing.scroll = egui::style::ScrollStyle::thin();
        for (k, size) in [
            (egui::TextStyle::Body, 17.0),
            (egui::TextStyle::Button, 17.0),
            (egui::TextStyle::Small, 14.0),
        ] {
            s.text_styles.insert(k, body(size));
        }
    });
}

// ───────────────────────── Translittération ─────────────────────────

/// Interligne des translittérations, plus serré que celui de la police.
const LINE: f32 = 1.3;

/// Adapte une translittération à la convention choisie.
pub fn convention(s: &str, eng: bool) -> String {
    if eng {
        s.replace('ĝ', "ŋ").replace('Ĝ', "Ŋ")
    } else {
        s.to_owned()
    }
}

/// Écrit une translittération, déterminatifs en exposant. Les accolades du texte
/// source marquent les déterminatifs ; `color` les teinte tous de la même façon.
pub fn translit_job(s: &str, size: f32, color: Color32, eng: bool) -> LayoutJob {
    let s = convention(s, eng);
    let mut job = LayoutJob::default();
    let mut push = |t: &str, small: bool| {
        if t.is_empty() {
            return;
        }
        job.append(
            t,
            0.0,
            TextFormat {
                font_id: translit(if small { size * 0.62 } else { size }),
                color,
                line_height: Some(size * if small { 0.72 } else { LINE }),
                valign: if small {
                    egui::Align::TOP
                } else {
                    egui::Align::Center
                },
                ..Default::default()
            },
        );
    };
    let mut rest = s.as_str();
    while let Some(i) = rest.find('{') {
        push(&rest[..i], false);
        let end = rest[i..].find('}').map_or(rest.len(), |e| i + e);
        push(&rest[i + 1..end], true);
        rest = rest.get(end + 1..).unwrap_or("");
    }
    push(rest, false);
    job
}

/// Une lecture suivie de son sens, sur la même ligne.
pub fn gloss_job(
    reading: &str,
    sense: &str,
    size: f32,
    color: Color32,
    sense_color: Color32,
    eng: bool,
) -> LayoutJob {
    let mut job = translit_job(reading, size, color, eng);
    job.append(
        &typography(sense),
        size * 0.5,
        TextFormat {
            font_id: body(size * 0.68),
            color: sense_color,
            // Ligne plus basse que la rangée : les deux corps partagent leur ligne de base.
            line_height: Some(size),
            valign: egui::Align::BOTTOM,
            ..Default::default()
        },
    );
    job
}

/// Translittération où chaque lecture prend la couleur de son rôle.
pub fn phrase_job(p: &Phrase, size: f32, pal: &Palette, eng: bool) -> LayoutJob {
    let mut job = LayoutJob::default();
    for piece in &p.pieces {
        let sep = match (piece.space, piece.hyphen) {
            (true, _) => "  ",
            (_, true) => "-",
            _ => "",
        };
        if !sep.is_empty() {
            job.append(
                sep,
                0.0,
                TextFormat {
                    font_id: translit(size),
                    color: pal.muted,
                    line_height: Some(size * LINE),
                    valign: egui::Align::Center,
                    ..Default::default()
                },
            );
        }
        let small = piece.role == Role::Determinative;
        job.append(
            &convention(&piece.reading, eng),
            0.0,
            TextFormat {
                font_id: translit(if small { size * 0.62 } else { size }),
                color: pal.role(piece.role),
                line_height: Some(size * if small { 0.72 } else { LINE }),
                valign: if small {
                    egui::Align::TOP
                } else {
                    egui::Align::Center
                },
                ..Default::default()
            },
        );
    }
    job
}

/// Paragraphe centré ou aligné à gauche, avec les `{d}` convertis en exposants.
pub fn rich_job(s: &str, size: f32, color: Color32, width: f32, eng: bool) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    let s = typography(&convention(s, eng));
    let mut rest = s.as_str();
    while let Some(i) = rest.find('{') {
        job.append(&rest[..i], 0.0, TextFormat::simple(body(size), color));
        let end = rest[i..].find('}').map_or(rest.len(), |e| i + e);
        job.append(
            &rest[i + 1..end],
            0.0,
            TextFormat {
                font_id: body(size * 0.65),
                color,
                valign: egui::Align::TOP,
                ..Default::default()
            },
        );
        rest = rest.get(end + 1..).unwrap_or("");
    }
    job.append(rest, 0.0, TextFormat::simple(body(size), color));
    job
}

/// Texte dans l'interface.
pub fn label(ui: &mut Ui, s: impl Into<String>, font: FontId, color: Color32) -> Response {
    ui.label(
        egui::RichText::new(typography(&s.into()))
            .font(font)
            .color(color),
    )
}

pub fn paragraph(ui: &mut Ui, s: &str, size: f32, color: Color32, eng: bool) -> Response {
    let job = rich_job(s, size, color, ui.available_width(), eng);
    ui.label(job)
}

// ───────────────────────── Boutons ─────────────────────────

#[derive(Clone, Copy, PartialEq)]
pub enum Look {
    Primary,
    Quiet,
    Danger,
}

pub fn button(ui: &mut Ui, p: &Palette, text: &str, look: Look) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), bold(18.0), Color32::PLACEHOLDER);
    let size = vec2(galley.size().x + 44.0, 46.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, text.to_owned()));
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hover = ui.ctx().animate_bool(resp.id, resp.hovered());
    let down = resp.is_pointer_button_down_on();
    let (fill, fg) = match look {
        Look::Primary => (p.primary, p.on_primary),
        Look::Quiet => (p.raised, p.text),
        Look::Danger => (p.red, p.bg),
    };
    let r = rect.translate(vec2(0.0, if down { 2.0 } else { 0.0 }));
    let radius = CornerRadius::same(10);
    if !down {
        // Une tranche plus sombre, comme l'épaisseur d'une incrustation.
        ui.painter().rect_filled(
            rect.translate(vec2(0.0, 3.0)),
            radius,
            blend(fill, Color32::BLACK, if p.night { 0.45 } else { 0.22 }),
        );
    }
    let lift = blend(
        fill,
        if look == Look::Quiet {
            p.lapis
        } else {
            Color32::WHITE
        },
        hover * 0.18,
    );
    ui.painter().rect_filled(r, radius, lift);
    if look == Look::Quiet {
        ui.painter().rect_stroke(
            r,
            radius,
            Stroke::new(1.0, blend(p.line, p.lapis, hover)),
            StrokeKind::Inside,
        );
    }
    focus_ring(ui, p, &resp, r, 10);
    ui.painter()
        .galley(r.center() - galley.size() * 0.5, galley, fg);
    resp
}

/// Bouton discret, texte seul.
pub fn link(ui: &mut Ui, p: &Palette, text: &str) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), bold(16.0), Color32::PLACEHOLDER);
    let (rect, resp) = ui.allocate_exact_size(galley.size() + vec2(0.0, 12.0), Sense::click());
    let enabled = ui.is_enabled();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, enabled, text.to_owned()));
    let color = if resp.hovered() { p.text } else { p.lapis };
    focus_ring(ui, p, &resp, rect, 6);
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, color);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn focus_ring(ui: &Ui, p: &Palette, resp: &Response, rect: Rect, radius: u8) {
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(3.0),
            CornerRadius::same(radius + 3),
            Stroke::new(2.0, p.lapis),
            StrokeKind::Outside,
        );
    }
}

/// Choix exclusif entre quelques libellés courts.
pub fn segmented(ui: &mut Ui, p: &Palette, labels: &[&str], current: usize) -> Option<usize> {
    let mut picked = None;
    let width: f32 = labels
        .iter()
        .map(|l| {
            let g = ui
                .painter()
                .layout_no_wrap((*l).to_owned(), bold(15.0), Color32::PLACEHOLDER);
            g.size().x + 30.0
        })
        .sum();
    // Toujours de gauche à droite, même dans une rangée alignée à droite.
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    ui.allocate_ui_with_layout(vec2(width, 36.0), layout, |ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (i, l) in labels.iter().enumerate() {
            let on = i == current;
            let galley =
                ui.painter()
                    .layout_no_wrap((*l).to_owned(), bold(15.0), Color32::PLACEHOLDER);
            let (rect, resp) =
                ui.allocate_exact_size(vec2(galley.size().x + 26.0, 34.0), Sense::click());
            resp.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, (*l).to_owned())
            });
            let fill = if on {
                p.lapis.gamma_multiply(if p.night { 0.45 } else { 0.18 })
            } else if resp.hovered() {
                p.raised
            } else {
                p.panel
            };
            ui.painter().rect(
                rect,
                8,
                fill,
                Stroke::new(1.0, if on { p.lapis } else { p.line }),
                StrokeKind::Inside,
            );
            focus_ring(ui, p, &resp, rect, 8);
            ui.painter().galley(
                rect.center() - galley.size() * 0.5,
                galley,
                if on { p.text } else { p.muted },
            );
            if resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                picked = Some(i);
            }
        }
    });
    picked
}

/// Touche enfoncée, si cette partie de l'interface est active.
pub fn pressed(ui: &Ui, key: Key) -> bool {
    ui.is_enabled() && ui.input(|i| i.key_pressed(key))
}

/// Chiffre tapé, reconnu à la place de la touche : sur un clavier AZERTY, la
/// rangée du haut donne les chiffres sans qu'on ait à appuyer sur Maj.
pub fn digit(ui: &Ui) -> Option<usize> {
    const DIGITS: [Key; 8] = [
        Key::Num1,
        Key::Num2,
        Key::Num3,
        Key::Num4,
        Key::Num5,
        Key::Num6,
        Key::Num7,
        Key::Num8,
    ];
    if !ui.is_enabled() {
        return None;
    }
    ui.input(|i| {
        i.events.iter().find_map(|e| match e {
            egui::Event::Key {
                key,
                physical_key,
                pressed: true,
                repeat: false,
                ..
            } => DIGITS
                .iter()
                .position(|d| d == key || Some(*d) == *physical_key),
            _ => None,
        })
    })
}

/// Espaces insécables de la typographie française.
pub fn typography(s: &str) -> String {
    let mut s = s.replace("« ", "«\u{a0}").replace(" »", "\u{a0}»");
    for mark in [":", ";", "?", "!", "%"] {
        s = s.replace(&format!(" {mark}"), &format!("\u{a0}{mark}"));
    }
    s
}

// ───────────────────────── Ornements ─────────────────────────

/// Frise de triangles opposés, comme la bordure de l'Étendard d'Ur.
pub fn mosaic(painter: &Painter, p: &Palette, rect: Rect) {
    let (lapis, shell, red) = if p.night {
        (rgb(44, 80, 158), rgb(214, 204, 184), rgb(168, 72, 48))
    } else {
        (rgb(44, 86, 170), rgb(250, 246, 236), rgb(180, 78, 52))
    };
    painter.rect_filled(rect, 0, lapis);
    let h = rect.height();
    let n = (rect.width() / (h * 1.7)).round().max(1.0);
    let w = rect.width() / n;
    for i in 0..n as u32 {
        let x = rect.left() + i as f32 * w;
        let triangle = |half: f32, top: f32, c: Color32| {
            painter.add(Shape::convex_polygon(
                vec![
                    pos2(x + w * (0.5 - half), rect.bottom()),
                    pos2(x + w * 0.5, rect.top() + h * top),
                    pos2(x + w * (0.5 + half), rect.bottom()),
                ],
                c,
                Stroke::NONE,
            ));
        };
        triangle(0.5, 0.0, shell);
        triangle(0.22, 0.46, red);
    }
}

pub fn star(painter: &Painter, c: Pos2, r: f32, fill: Color32, stroke: Stroke) {
    // Étoile à huit branches, celle d'Inanna.
    let points: Vec<Pos2> = (0..16)
        .map(|i| {
            let a = i as f32 * std::f32::consts::TAU / 16.0 - std::f32::consts::FRAC_PI_2;
            let k = if i % 2 == 0 { r } else { r * 0.52 };
            c + vec2(a.cos(), a.sin()) * k
        })
        .collect();
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(c, fill);
    for q in &points {
        mesh.colored_vertex(*q, fill);
    }
    for i in 0..16u32 {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % 16);
    }
    painter.add(mesh);
    // Le contour, même invisible, adoucit les bords de l'aplat.
    let edge = if stroke.width > 0.0 {
        stroke
    } else {
        Stroke::new(1.0, fill)
    };
    painter.add(Shape::closed_line(points, edge));
}

pub fn stars(painter: &Painter, p: &Palette, center: Pos2, r: f32, count: u8) {
    for i in 0..3u8 {
        let c = center + vec2((i as f32 - 1.0) * r * 2.5, 0.0);
        if i < count {
            star(painter, c, r, p.gold, Stroke::NONE);
        } else {
            star(
                painter,
                c,
                r,
                Color32::TRANSPARENT,
                Stroke::new(1.2, p.muted),
            );
        }
    }
}

/// Anneau de progression.
pub fn ring(painter: &Painter, c: Pos2, r: f32, width: f32, t: f32, on: Color32, off: Color32) {
    painter.circle_stroke(c, r, Stroke::new(width, off));
    let n = 72;
    let k = (t.clamp(0.0, 1.0) * n as f32) as usize;
    if k > 0 {
        let pts = (0..=k)
            .map(|i| {
                let a = i as f32 / n as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                c + vec2(a.cos(), a.sin()) * r
            })
            .collect();
        painter.line(pts, Stroke::new(width, on));
    }
}

pub fn bar(painter: &Painter, rect: Rect, t: f32, on: Color32, off: Color32) {
    let r = (rect.height() * 0.5) as u8;
    painter.rect_filled(rect, r, off);
    let mut fill = rect;
    fill.set_width((rect.width() * t.clamp(0.0, 1.0)).max(rect.height()));
    if t > 0.0 {
        painter.rect_filled(fill, r, on);
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Icon {
    Path,
    Review,
    Signs,
    Read,
    Trace,
    Scribe,
    Close,
    Lock,
    Check,
    Cross,
    Grain,
    Sun,
    Gear,
    Speaker,
}

/// Pictogrammes dessinés au trait, dans un carré de côté 2 centré sur `c`.
pub fn icon(painter: &Painter, kind: Icon, c: Pos2, r: f32, color: Color32) {
    let s = Stroke::new((r * 0.16).max(1.4), color);
    let p = |x: f32, y: f32| c + vec2(x, y) * r;
    let line = |pts: &[(f32, f32)]| {
        painter.line(pts.iter().map(|q| p(q.0, q.1)).collect(), s);
    };
    match kind {
        // Ziggurat.
        Icon::Path => line(&[
            (-1.0, 0.8),
            (-1.0, 0.25),
            (-0.62, 0.25),
            (-0.62, -0.25),
            (-0.26, -0.25),
            (-0.26, -0.75),
            (0.26, -0.75),
            (0.26, -0.25),
            (0.62, -0.25),
            (0.62, 0.25),
            (1.0, 0.25),
            (1.0, 0.8),
            (-1.0, 0.8),
        ]),
        Icon::Review => {
            let arc = |from: f32, to: f32| {
                (0..=14)
                    .map(|i| {
                        let a = from + (to - from) * i as f32 / 14.0;
                        p(a.cos() * 0.8, a.sin() * 0.8)
                    })
                    .collect::<Vec<_>>()
            };
            painter.line(arc(-2.6, 0.2), s);
            painter.line(arc(0.54, 3.34), s);
            line(&[(0.42, -0.1), (0.8, 0.22), (1.06, -0.2)]);
            line(&[(-0.42, 0.1), (-0.8, -0.22), (-1.06, 0.2)]);
        }
        Icon::Signs => {
            for (x, y) in [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)] {
                painter.rect_stroke(
                    Rect::from_center_size(p(x, y), Vec2::splat(r * 0.72)),
                    2,
                    s,
                    StrokeKind::Middle,
                );
            }
        }
        // Tablette et ses lignes.
        Icon::Read => {
            painter.rect_stroke(
                Rect::from_center_size(c, vec2(r * 1.5, r * 1.9)),
                (r * 0.35) as u8,
                s,
                StrokeKind::Middle,
            );
            for y in [-0.45, 0.0, 0.45] {
                line(&[(-0.42, y), (0.42, y)]);
            }
        }
        // Calame posé sur un clou.
        Icon::Trace => {
            line(&[
                (-0.1, 0.35),
                (0.7, -0.9),
                (0.98, -0.7),
                (0.2, 0.55),
                (-0.1, 0.35),
            ]);
            line(&[(-0.95, 0.35), (-0.95, 0.95), (-0.05, 0.65), (-0.95, 0.35)]);
        }
        Icon::Scribe => {
            painter.circle_stroke(p(0.0, -0.42), r * 0.42, s);
            line(&[
                (-0.8, 0.9),
                (-0.68, 0.42),
                (-0.3, 0.2),
                (0.3, 0.2),
                (0.68, 0.42),
                (0.8, 0.9),
            ]);
        }
        Icon::Close | Icon::Cross => {
            line(&[(-0.65, -0.65), (0.65, 0.65)]);
            line(&[(0.65, -0.65), (-0.65, 0.65)]);
        }
        Icon::Lock => {
            painter.rect_filled(
                Rect::from_min_max(p(-0.65, -0.1), p(0.65, 0.85)),
                (r * 0.2) as u8,
                color,
            );
            let arc = (0..=12)
                .map(|i| {
                    let a = std::f32::consts::PI * (1.0 + i as f32 / 12.0);
                    p(a.cos() * 0.42, a.sin() * 0.55 - 0.2)
                })
                .collect();
            painter.line(arc, s);
        }
        Icon::Check => line(&[(-0.75, 0.05), (-0.2, 0.6), (0.8, -0.6)]),
        // Épi d'orge.
        Icon::Grain => {
            line(&[(0.0, 1.0), (0.0, -0.4)]);
            let grain = |x: f32, y: f32, tilt: f32| {
                let pts = (0..10)
                    .map(|i| {
                        let a = i as f32 / 10.0 * std::f32::consts::TAU;
                        let (u, v) = (a.cos() * 0.17, a.sin() * 0.34);
                        p(
                            x + u * tilt.cos() - v * tilt.sin(),
                            y + u * tilt.sin() + v * tilt.cos(),
                        )
                    })
                    .collect();
                painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
            };
            grain(0.0, -0.72, 0.0);
            for (y, k) in [(-0.35, 1.0), (0.1, 1.0), (0.52, 1.0)] {
                grain(-0.3 * k, y, -0.5);
                grain(0.3 * k, y, 0.5);
            }
        }
        Icon::Speaker => {
            painter.add(Shape::convex_polygon(
                vec![p(-0.95, -0.3), p(-0.5, -0.3), p(-0.5, 0.3), p(-0.95, 0.3)],
                color,
                Stroke::NONE,
            ));
            painter.add(Shape::convex_polygon(
                vec![
                    p(-0.55, -0.3),
                    p(-0.02, -0.75),
                    p(-0.02, 0.75),
                    p(-0.55, 0.3),
                ],
                color,
                Stroke::NONE,
            ));
            for k in [0.42, 0.8] {
                let arc = (0..=8)
                    .map(|i| {
                        let a = -0.8 + 1.6 * i as f32 / 8.0;
                        p(0.1 + a.cos() * k, a.sin() * k)
                    })
                    .collect();
                painter.line(arc, s);
            }
        }
        Icon::Gear => {
            painter.circle_stroke(c, r * 0.62, s);
            painter.circle_stroke(c, r * 0.22, s);
            for i in 0..8 {
                let a = (i as f32 + 0.5) * std::f32::consts::TAU / 8.0;
                let d = vec2(a.cos(), a.sin());
                painter.line_segment([c + d * r * 0.66, c + d * r * 0.96], s);
            }
        }
        Icon::Sun => {
            painter.circle_filled(c, r * 0.42, color);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let d = vec2(a.cos(), a.sin());
                painter.line_segment([c + d * r * 0.64, c + d * r], s);
            }
        }
    }
}

/// Une grandeur et son libellé, sur deux lignes.
pub fn stat(painter: &Painter, p: &Palette, at: Pos2, value: &str, caption: &str) {
    painter.text(at, Align2::LEFT_BOTTOM, value, bold(28.0), p.text);
    painter.text(
        at + vec2(0.0, 1.0),
        Align2::LEFT_TOP,
        caption,
        body(14.5),
        p.muted,
    );
}
