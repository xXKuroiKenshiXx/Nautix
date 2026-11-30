//! Vector icons: SF-Symbols-like line glyphs, macOS-like folders/documents, drives.
//! All drawn at runtime — no image assets, so they are crisp at any scale.

use crate::core::fsops::Entry;
use crate::ui::theme::{bold, Palette};
use eframe::egui::{self, Align2, Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Glyph {
    Back,
    Forward,
    Chevron,
    Search,
    Icons,
    List,
    Gallery,
    More,
    Gear,
    Home,
    Desktop,
    Document,
    Download,
    Music,
    Picture,
    Video,
    Drive,
    Computer,
    Brush,
    Bolt,
    Shield,
    Info,
    Close,
    /// Selection mode off / on (toolbar), and the tick inside check badges.
    Check,
    CheckOn,
    Tick,
}

fn at(c: Pos2, s: f32, x: f32, y: f32) -> Pos2 {
    Pos2::new(c.x + x * s, c.y + y * s)
}

/// Draws a ~16pt line glyph centred at `c`.
pub fn glyph(p: &Painter, c: Pos2, g: Glyph, color: Color32) {
    glyph_scaled(p, c, g, color, 1.0);
}

pub fn glyph_scaled(p: &Painter, c: Pos2, g: Glyph, color: Color32, s: f32) {
    let st = Stroke::new(1.5 * s.max(1.0), color);
    let pt = |x: f32, y: f32| at(c, s, x, y);
    let line = |pts: Vec<Pos2>| {
        p.add(Shape::line(pts, st));
    };
    let rect = |x0: f32, y0: f32, x1: f32, y1: f32, r: f32| {
        p.rect_stroke(Rect::from_min_max(pt(x0, y0), pt(x1, y1)), CornerRadius::same((r * s) as u8), st, StrokeKind::Middle);
    };
    match g {
        Glyph::Back => line(vec![pt(3.5, -7.0), pt(-3.5, 0.0), pt(3.5, 7.0)]),
        Glyph::Forward => line(vec![pt(-3.5, -7.0), pt(3.5, 0.0), pt(-3.5, 7.0)]),
        Glyph::Chevron => line(vec![pt(-2.0, -4.0), pt(2.0, 0.0), pt(-2.0, 4.0)]),
        Glyph::Check | Glyph::CheckOn => {
            let tick = vec![pt(-3.5, 0.2), pt(-1.0, 2.8), pt(3.8, -2.6)];
            if g == Glyph::CheckOn {
                // Filled disc; the tick takes the opposite brightness so it stays visible.
                p.circle_filled(c, 8.0 * s, color);
                let light = color.r() as u32 + color.g() as u32 + color.b() as u32 > 384;
                let tick_color = if light { Color32::BLACK } else { Color32::WHITE };
                p.add(Shape::line(tick, Stroke::new(1.6 * s.max(1.0), tick_color)));
            } else {
                p.circle_stroke(c, 8.0 * s, st);
                line(tick);
            }
        }
        Glyph::Tick => {
            p.add(Shape::line(vec![pt(-4.5, 0.3), pt(-1.3, 3.6), pt(4.8, -3.2)], Stroke::new(2.2 * s.max(1.0), color)));
        }
        Glyph::Close => {
            line(vec![pt(-5.0, -5.0), pt(5.0, 5.0)]);
            line(vec![pt(5.0, -5.0), pt(-5.0, 5.0)]);
        }
        Glyph::Search => {
            p.circle_stroke(pt(-1.5, -1.5), 5.0 * s, st);
            line(vec![pt(2.3, 2.3), pt(6.5, 6.5)]);
        }
        Glyph::Icons => {
            for (x, y) in [(-6.5, -6.5), (1.0, -6.5), (-6.5, 1.0), (1.0, 1.0)] {
                rect(x, y, x + 5.5, y + 5.5, 1.0);
            }
        }
        Glyph::List => {
            for y in [-5.0, 0.0, 5.0] {
                p.circle_filled(pt(-6.0, y), 1.1 * s, color);
                line(vec![pt(-3.0, y), pt(7.0, y)]);
            }
        }
        Glyph::Gallery => {
            rect(-7.0, -6.5, 7.0, 2.5, 2.0);
            for x in [-6.0, -1.5, 3.0] {
                p.rect_filled(Rect::from_min_max(pt(x, 4.5), pt(x + 3.2, 7.0)), CornerRadius::same(1), color);
            }
        }
        Glyph::More => {
            p.circle_stroke(c, 8.0 * s, st);
            for x in [-3.5, 0.0, 3.5] {
                p.circle_filled(pt(x, 0.0), 1.2 * s, color);
            }
        }
        Glyph::Gear => {
            p.circle_stroke(c, 2.6 * s, st);
            p.circle_stroke(c, 5.3 * s, st);
            for i in 0..8 {
                let (sn, cs) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                line(vec![pt(cs * 5.3, sn * 5.3), pt(cs * 7.6, sn * 7.6)]);
            }
        }
        Glyph::Home => {
            line(vec![pt(-7.5, -0.5), pt(0.0, -7.5), pt(7.5, -0.5)]);
            line(vec![pt(-5.5, -2.5), pt(-5.5, 7.0), pt(5.5, 7.0), pt(5.5, -2.5)]);
            p.rect_filled(Rect::from_min_max(pt(-1.8, 2.0), pt(1.8, 7.0)), CornerRadius::same(1), color);
        }
        Glyph::Desktop | Glyph::Computer => {
            rect(-7.5, -6.5, 7.5, 4.0, 2.0);
            line(vec![pt(-3.5, 7.0), pt(3.5, 7.0)]);
            line(vec![pt(0.0, 4.0), pt(0.0, 7.0)]);
            if g == Glyph::Computer {
                p.rect_filled(Rect::from_min_max(pt(-5.0, -4.0), pt(5.0, 1.5)), CornerRadius::same(1), color.gamma_multiply(0.35));
            }
        }
        Glyph::Document => {
            line(vec![pt(-5.0, -7.5), pt(2.0, -7.5), pt(5.5, -4.0), pt(5.5, 7.5), pt(-5.0, 7.5), pt(-5.0, -7.5)]);
            line(vec![pt(-2.2, -0.5), pt(2.7, -0.5)]);
            line(vec![pt(-2.2, 3.0), pt(2.7, 3.0)]);
        }
        Glyph::Download => {
            p.circle_stroke(c, 7.5 * s, st);
            line(vec![pt(0.0, -4.0), pt(0.0, 3.5)]);
            line(vec![pt(-3.2, 0.5), pt(0.0, 3.7), pt(3.2, 0.5)]);
        }
        Glyph::Music => {
            p.circle_filled(pt(-3.5, 4.5), 2.6 * s, color);
            p.circle_filled(pt(4.5, 2.8), 2.6 * s, color);
            line(vec![pt(-1.0, 4.5), pt(-1.0, -6.0), pt(7.0, -7.5), pt(7.0, 2.8)]);
        }
        Glyph::Picture => {
            rect(-7.5, -6.0, 7.5, 6.0, 2.0);
            line(vec![pt(-6.5, 4.5), pt(-2.0, 0.0), pt(1.5, 3.0), pt(3.5, 1.0), pt(6.5, 4.5)]);
            p.circle_filled(pt(3.0, -2.5), 1.4 * s, color);
        }
        Glyph::Video => {
            rect(-7.5, -5.0, 3.5, 5.0, 2.0);
            line(vec![pt(3.5, -1.5), pt(7.5, -4.0), pt(7.5, 4.0), pt(3.5, 1.5)]);
        }
        Glyph::Drive => {
            rect(-7.5, -4.5, 7.5, 4.5, 2.0);
            p.circle_filled(pt(4.5, 0.0), 1.2 * s, color);
        }
        Glyph::Brush => {
            p.circle_stroke(c, 7.0 * s, st);
            p.add(Shape::convex_polygon(
                (0..=16)
                    .map(|i| {
                        let a = std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 16.0;
                        pt(a.cos() * 7.0, a.sin() * 7.0)
                    })
                    .collect(),
                color,
                Stroke::NONE,
            ));
        }
        Glyph::Bolt => {
            p.add(Shape::convex_polygon(vec![pt(1.5, -8.0), pt(-5.0, 1.0), pt(0.5, 1.0)], color, Stroke::NONE));
            p.add(Shape::convex_polygon(vec![pt(-0.5, -1.0), pt(5.0, -1.0), pt(-1.5, 8.0)], color, Stroke::NONE));
        }
        Glyph::Shield => {
            line(vec![pt(0.0, -7.5), pt(6.0, -5.0), pt(5.5, 1.5), pt(0.0, 7.5), pt(-5.5, 1.5), pt(-6.0, -5.0), pt(0.0, -7.5)]);
            line(vec![pt(-2.5, 0.0), pt(-0.5, 2.5), pt(3.0, -2.5)]);
        }
        Glyph::Info => {
            p.circle_stroke(c, 7.5 * s, st);
            p.circle_filled(pt(0.0, -3.6), 1.1 * s, color);
            line(vec![pt(0.0, -0.8), pt(0.0, 4.5)]);
        }
    }
}

fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (c.a() as f32 * a) as u8)
}

fn vgrad(p: &Painter, r: Rect, top: Color32, bottom: Color32) {
    let mut m = egui::Mesh::default();
    m.colored_vertex(r.left_top(), top);
    m.colored_vertex(r.right_top(), top);
    m.colored_vertex(r.left_bottom(), bottom);
    m.colored_vertex(r.right_bottom(), bottom);
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 2, 3);
    p.add(Shape::mesh(m));
}

/// macOS-style folder; `emblem` embosses a symbol (Desktop, Downloads…).
pub fn folder(p: &Painter, rect: Rect, a: f32, emblem: Option<Glyph>) {
    let k = rect.width() / 64.0;
    let cr = |v: f32| CornerRadius::same((v * k).round().clamp(1.0, 255.0) as u8);
    let back = alpha(Color32::from_rgb(84, 166, 232), a);
    let front_top = alpha(Color32::from_rgb(138, 201, 248), a);
    let front_bot = alpha(Color32::from_rgb(104, 182, 240), a);
    let body = Rect::from_min_max(
        Pos2::new(rect.left() + 3.0 * k, rect.top() + 14.0 * k),
        Pos2::new(rect.right() - 3.0 * k, rect.bottom() - 8.0 * k),
    );
    p.rect_filled(Rect::from_min_size(Pos2::new(body.left(), body.top() - 4.0 * k), Vec2::new(24.0 * k, 10.0 * k)), cr(3.0), back);
    p.rect_filled(body, cr(4.5), back);
    let paper = Rect::from_min_max(body.min + Vec2::new(4.0 * k, 3.5 * k), Pos2::new(body.right() - 4.0 * k, body.bottom() - 4.0 * k));
    p.rect_filled(paper, cr(2.0), alpha(Color32::from_rgb(250, 250, 252), a));
    let front = Rect::from_min_max(Pos2::new(body.left(), body.top() + 8.0 * k), body.max);
    p.rect_filled(front, cr(4.5), front_bot);
    let core_bottom = front.bottom() - 4.5 * k;
    vgrad(p, Rect::from_min_max(Pos2::new(front.left(), front.top() + 1.0), Pos2::new(front.right(), core_bottom)), front_top, front_bot);
    p.rect_filled(Rect::from_min_max(front.min, Pos2::new(front.right(), front.top() + 4.5 * k)), cr(4.5), front_top);
    p.line_segment(
        [Pos2::new(front.left() + 3.0 * k, front.top() + 0.6), Pos2::new(front.right() - 3.0 * k, front.top() + 0.6)],
        Stroke::new((0.9 * k).max(0.6), alpha(Color32::from_white_alpha(150), a)),
    );
    if let Some(g) = emblem.filter(|_| rect.width() >= 40.0) {
        glyph_scaled(p, front.center() + Vec2::new(0.0, k), g, alpha(Color32::from_rgb(58, 138, 210), a), (k * 1.15).max(0.8));
    }
}

pub fn ext_style(ext: &str) -> (Color32, &'static str) {
    match ext {
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "svg" | "ico" | "tif" | "tiff" | "heic" | "avif" | "psd" => {
            (Color32::from_rgb(175, 82, 222), "IMG")
        }
        "mp4" | "mkv" | "avi" | "mov" | "webm" | "wmv" | "flv" | "m4v" => (Color32::from_rgb(255, 59, 48), "VIDEO"),
        "mp3" | "flac" | "wav" | "ogg" | "m4a" | "aac" | "opus" | "wma" => (Color32::from_rgb(255, 45, 85), "AUDIO"),
        "zip" | "rar" | "7z" | "tar" | "gz" | "xz" | "bz2" | "zst" | "iso" => (Color32::from_rgb(162, 132, 94), "ZIP"),
        "pdf" => (Color32::from_rgb(255, 59, 48), "PDF"),
        "doc" | "docx" | "odt" | "rtf" => (Color32::from_rgb(0, 122, 255), "DOC"),
        "xls" | "xlsx" | "ods" | "csv" => (Color32::from_rgb(52, 199, 89), "XLS"),
        "ppt" | "pptx" | "odp" => (Color32::from_rgb(255, 149, 0), "PPT"),
        "exe" | "msi" | "bat" | "cmd" | "ps1" | "sh" | "appimage" | "deb" | "rpm" | "apk" | "lnk" => {
            (Color32::from_rgb(99, 99, 102), "EXEC")
        }
        "ttf" | "otf" | "woff" | "woff2" => (Color32::from_rgb(142, 142, 147), "Aa"),
        "rs" | "py" | "js" | "ts" | "tsx" | "jsx" | "c" | "h" | "cpp" | "hpp" | "cs" | "go" | "java" | "kt" | "lua" | "rb" | "php"
        | "html" | "css" | "json" | "toml" | "yaml" | "yml" | "xml" => (Color32::from_rgb(88, 86, 214), ""),
        _ => (Color32::from_rgb(142, 142, 147), ""),
    }
}

/// macOS-style document: white sheet, folded corner, extension label.
pub fn document(p: &Painter, rect: Rect, e: &Entry, pal: &Palette, a: f32) {
    let k = rect.height() / 64.0;
    let page = Rect::from_center_size(rect.center(), Vec2::new(46.0 * k, 60.0 * k));
    let fold = 13.0 * k;
    let hair = Stroke::new((0.7 * k).max(0.6), alpha(Color32::from_black_alpha(55), a));
    p.rect_filled(
        page.translate(Vec2::new(0.0, 0.8 * k)),
        CornerRadius::same((2.5 * k) as u8),
        alpha(Color32::from_black_alpha(if pal.dark { 90 } else { 30 }), a),
    );
    let pts = vec![
        page.left_top(),
        Pos2::new(page.right() - fold, page.top()),
        Pos2::new(page.right(), page.top() + fold),
        page.right_bottom(),
        page.left_bottom(),
    ];
    p.add(Shape::convex_polygon(pts.clone(), alpha(Color32::WHITE, a), Stroke::NONE));
    let mut closed = pts.clone();
    closed.push(pts[0]);
    p.add(Shape::line(closed, hair));
    p.add(Shape::convex_polygon(
        vec![
            Pos2::new(page.right() - fold, page.top()),
            Pos2::new(page.right(), page.top() + fold),
            Pos2::new(page.right() - fold, page.top() + fold),
        ],
        alpha(Color32::from_rgb(222, 222, 226), a),
        hair,
    ));
    let (color, label) = ext_style(&e.ext);
    if rect.height() < 36.0 {
        p.rect_filled(
            Rect::from_min_size(Pos2::new(page.left() + 3.0 * k, page.bottom() - 18.0 * k), Vec2::new(page.width() - 6.0 * k, 9.0 * k)),
            CornerRadius::same(1),
            alpha(color, a * 0.85),
        );
        return;
    }
    if label.is_empty() {
        for i in 0..5 {
            let y = page.top() + (20.0 + i as f32 * 6.0) * k;
            let w = if i == 4 { 0.55 } else { 0.78 };
            p.line_segment(
                [Pos2::new(page.left() + 6.0 * k, y), Pos2::new(page.left() + 6.0 * k + (page.width() - 12.0 * k) * w, y)],
                Stroke::new(1.6 * k, alpha(Color32::from_black_alpha(26), a)),
            );
        }
    }
    let text: String = if label.is_empty() { e.ext.to_uppercase() } else { label.to_string() };
    if !text.is_empty() {
        p.text(
            Pos2::new(page.center().x, page.bottom() - 9.0 * k),
            Align2::CENTER_CENTER,
            text.chars().take(5).collect::<String>(),
            bold((9.5 * k).max(7.0)),
            alpha(color, a),
        );
    }
}

pub fn file_icon(p: &Painter, rect: Rect, e: &Entry, pal: &Palette, dim: bool, emblem: Option<Glyph>) {
    let a = if dim || e.hidden { 0.5 } else { 1.0 };
    if e.is_dir {
        folder(p, rect, a, emblem);
    } else {
        document(p, rect, e, pal, a);
    }
}

/// Hard-drive icon for "This PC" (metal body with an activity light; system drive gets a badge).
pub fn disk(p: &Painter, rect: Rect, system: bool, removable: bool) {
    let k = rect.width() / 48.0;
    let body = Rect::from_center_size(rect.center() + Vec2::new(0.0, 4.0 * k), Vec2::new(44.0 * k, 22.0 * k));
    let top = if removable { Color32::from_rgb(120, 170, 230) } else { Color32::from_rgb(214, 216, 222) };
    let bottom = if removable { Color32::from_rgb(70, 125, 200) } else { Color32::from_rgb(160, 163, 172) };
    p.rect_filled(body.translate(Vec2::new(0.0, 1.0 * k)), CornerRadius::same((5.0 * k) as u8), Color32::from_black_alpha(45));
    p.rect_filled(body, CornerRadius::same((5.0 * k) as u8), bottom);
    vgrad(p, body.shrink2(Vec2::new(0.0, 4.0 * k)), top, bottom);
    p.rect_filled(Rect::from_min_max(body.min, Pos2::new(body.right(), body.top() + 6.0 * k)), CornerRadius::same((5.0 * k) as u8), top);
    p.line_segment(
        [Pos2::new(body.left() + 4.0 * k, body.bottom() - 7.0 * k), Pos2::new(body.right() - 14.0 * k, body.bottom() - 7.0 * k)],
        Stroke::new(1.0 * k, Color32::from_black_alpha(50)),
    );
    p.circle_filled(Pos2::new(body.right() - 7.0 * k, body.bottom() - 7.0 * k), 2.0 * k, Color32::from_rgb(52, 199, 89));
    if system {
        let r = Rect::from_min_size(Pos2::new(body.left() + 4.0 * k, body.top() - 9.0 * k), Vec2::splat(12.0 * k));
        let half = r.width() / 2.0 - 0.6 * k;
        let blue = Color32::from_rgb(0, 120, 215);
        for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            p.rect_filled(
                Rect::from_min_size(r.min + Vec2::new(dx * (half + 1.2 * k), dy * (half + 1.2 * k)), Vec2::splat(half)),
                CornerRadius::same(1),
                blue,
            );
        }
    }
}

pub fn window_icon() -> egui::IconData {
    const N: usize = 64;
    egui::IconData { rgba: crate::logo::logo_rgba(N), width: N as u32, height: N as u32 }
}
