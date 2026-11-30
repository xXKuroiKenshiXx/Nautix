//! Small reusable widgets (buttons, toggles, grouped setting rows) and layout helpers.

use crate::ui::icons::{self, Glyph};
use crate::ui::theme::{bold, Palette};
use eframe::egui::{self, Align, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, Vec2};

pub fn tool_button(ui: &mut egui::Ui, pal: &Palette, r: Rect, g: Glyph, enabled: bool, id: &str) -> egui::Response {
    let resp = ui.interact(r, ui.id().with(id), if enabled { Sense::click() } else { Sense::hover() });
    if enabled && resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(r, CornerRadius::same(6), pal.pressed);
    } else if enabled && resp.hovered() {
        ui.painter().rect_filled(r, CornerRadius::same(6), pal.hover);
    }
    icons::glyph(ui.painter(), r.center(), g, if enabled { pal.text } else { pal.text_faint });
    resp
}

pub fn pill_button(ui: &mut egui::Ui, pal: &Palette, label: &str, primary: bool) -> egui::Response {
    let font = FontId::proportional(13.5);
    let w = text_width(ui, label, &font) + 28.0;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w.max(76.0), 28.0), Sense::click());
    let (bg, fg) = if primary {
        (if resp.hovered() { pal.accent_hover } else { pal.accent }, Color32::WHITE)
    } else {
        (if resp.hovered() { pal.pressed } else { pal.field }, pal.text)
    };
    ui.painter().rect_filled(r, CornerRadius::same(6), bg);
    ui.painter().text(r.center(), Align2::CENTER_CENTER, label, font, fg);
    resp
}

/// iOS / macOS style switch.
pub fn toggle(ui: &mut egui::Ui, pal: &Palette, on: &mut bool) -> egui::Response {
    let (r, mut resp) = ui.allocate_exact_size(Vec2::new(38.0, 22.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.12);
    let off = if pal.dark { Color32::from_gray(80) } else { Color32::from_gray(214) };
    let bg = lerp_color(off, pal.accent, t);
    ui.painter().rect_filled(r, CornerRadius::same(11), bg);
    let x = egui::lerp(r.left() + 11.0..=r.right() - 11.0, t);
    ui.painter().circle_filled(Pos2::new(x, r.center().y + 0.5), 9.5, Color32::from_black_alpha(40));
    ui.painter().circle_filled(Pos2::new(x, r.center().y), 9.0, Color32::WHITE);
    resp
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// Text segmented control. Returns true when the value changed.
pub fn segmented<T: PartialEq + Copy>(ui: &mut egui::Ui, pal: &Palette, value: &mut T, options: &[(T, &str)]) -> bool {
    let font = FontId::proportional(12.5);
    let widths: Vec<f32> = options.iter().map(|(_, l)| text_width(ui, l, &font) + 22.0).collect();
    let total: f32 = widths.iter().sum::<f32>() + 4.0;
    let (r, _) = ui.allocate_exact_size(Vec2::new(total, 26.0), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::same(7), pal.field);
    let mut x = r.left() + 2.0;
    let mut changed = false;
    for (i, ((v, label), w)) in options.iter().zip(&widths).enumerate() {
        let seg = Rect::from_min_size(Pos2::new(x, r.top() + 2.0), Vec2::new(*w, r.height() - 4.0));
        let resp = ui.interact(seg, ui.id().with(("seg", i, label)), Sense::click());
        let active = *value == *v;
        if active {
            ui.painter().rect_filled(seg.translate(Vec2::new(0.0, 0.5)), CornerRadius::same(5), Color32::from_black_alpha(28));
            ui.painter().rect_filled(seg, CornerRadius::same(5), pal.segment_on);
        } else if resp.hovered() {
            ui.painter().rect_filled(seg, CornerRadius::same(5), pal.hover);
        }
        ui.painter().text(seg.center(), Align2::CENTER_CENTER, *label, if active { bold(12.5) } else { font.clone() }, pal.text);
        if resp.clicked() && !active {
            *value = *v;
            changed = true;
        }
        x += w;
    }
    changed
}

/// A rounded group of setting rows (macOS System Settings style).
pub fn group(ui: &mut egui::Ui, pal: &Palette, title: Option<&str>, add: impl FnOnce(&mut egui::Ui)) {
    if let Some(t) = title {
        ui.add_space(6.0);
        ui.label(egui::RichText::new(t).font(bold(12.0)).color(pal.text_dim));
        ui.add_space(2.0);
    }
    egui::Frame::new()
        .fill(pal.group)
        .corner_radius(CornerRadius::same(10))
        .stroke(Stroke::new(1.0_f32, pal.separator))
        .inner_margin(egui::Margin::symmetric(12, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            add(ui);
        });
    ui.add_space(10.0);
}

/// One row: label (+ optional description) on the left, control on the right.
pub fn row(ui: &mut egui::Ui, pal: &Palette, label: &str, desc: Option<&str>, control: impl FnOnce(&mut egui::Ui)) {
    let h = if desc.is_some() { 48.0 } else { 38.0 };
    let w = ui.available_width();
    // The control is laid out first (from the right); the text wraps in the space left,
    // so a long description can never run underneath the control.
    ui.allocate_ui_with_layout(Vec2::new(w, h), egui::Layout::right_to_left(Align::Center), |ui| {
        ui.set_min_height(h);
        control(ui);
        ui.add_space(12.0);
        ui.with_layout(egui::Layout::left_to_right(Align::Center), |ui| {
            ui.vertical(|ui| {
                ui.add_space(6.0);
                ui.add(egui::Label::new(egui::RichText::new(label).size(13.0)).wrap());
                if let Some(d) = desc {
                    ui.add(egui::Label::new(egui::RichText::new(d).size(11.0).color(pal.text_dim)).wrap());
                }
                ui.add_space(6.0);
            });
        });
    });
}

pub fn row_separator(ui: &mut egui::Ui, pal: &Palette) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().line_segment([r.left_center(), r.right_center()], Stroke::new(1.0_f32, pal.separator));
}

/// Sidebar section title ("Favorites", "Locations").
pub fn section_header(ui: &mut egui::Ui, pal: &Palette, text: &str) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
    ui.painter().text(Pos2::new(r.left() + 18.0, r.bottom() - 6.0), Align2::LEFT_BOTTOM, text, bold(11.0), pal.text_dim);
}

pub fn side_row(ui: &mut egui::Ui, pal: &Palette, glyph: Glyph, label: &str, active: bool) -> egui::Response {
    side_row_with(ui, pal, glyph, label, active, Sense::click(), false)
}

/// Sidebar row; `sense` can include dragging, `lifted` dims the row being dragged.
pub fn side_row_with(
    ui: &mut egui::Ui,
    pal: &Palette,
    glyph: Glyph,
    label: &str,
    active: bool,
    sense: Sense,
    lifted: bool,
) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), sense);
    if lifted {
        ui.painter().rect_filled(r.shrink2(Vec2::new(10.0, 1.0)), CornerRadius::same(6), pal.pressed);
    }
    let rr = r.shrink2(Vec2::new(10.0, 1.0));
    if active {
        ui.painter().rect_filled(rr, CornerRadius::same(6), pal.side_active);
    } else if resp.hovered() {
        ui.painter().rect_filled(rr, CornerRadius::same(6), pal.hover);
    }
    icons::glyph(ui.painter(), Pos2::new(rr.left() + 16.0, rr.center().y), glyph, pal.accent);
    let font = FontId::proportional(13.0);
    let text = elide(ui, label, rr.width() - 44.0, &font);
    ui.painter().text(Pos2::new(rr.left() + 34.0, rr.center().y), Align2::LEFT_CENTER, text, font, pal.text);
    resp
}

pub fn text_width(ui: &egui::Ui, text: &str, font: &FontId) -> f32 {
    ui.fonts(|f| f.layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE).size().x)
}

/// Shortens `text` with "…" so it fits in `max_w`.
pub fn elide(ui: &egui::Ui, text: &str, max_w: f32, font: &FontId) -> String {
    if text_width(ui, text, font) <= max_w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let s: String = chars[..mid].iter().collect::<String>() + "…";
        if text_width(ui, &s, font) <= max_w {
            lo = mid
        } else {
            hi = mid - 1
        }
    }
    chars[..lo].iter().collect::<String>() + "…"
}

/// UV rect that crops an image to fill `frame` (CSS `object-fit: cover`).
pub fn cover_uv(img: Vec2, frame: Vec2) -> Rect {
    let (ia, fa) = (img.x / img.y.max(1.0), frame.x / frame.y.max(1.0));
    if ia > fa {
        let w = fa / ia;
        Rect::from_min_max(Pos2::new((1.0 - w) / 2.0, 0.0), Pos2::new((1.0 + w) / 2.0, 1.0))
    } else {
        let h = ia / fa;
        Rect::from_min_max(Pos2::new(0.0, (1.0 - h) / 2.0), Pos2::new(1.0, (1.0 + h) / 2.0))
    }
}

/// Size that fits `img` inside `frame` keeping aspect (CSS `object-fit: contain`).
pub fn contain(img: Vec2, frame: Vec2) -> Vec2 {
    img * (frame.x / img.x.max(1.0)).min(frame.y / img.y.max(1.0))
}

pub const FULL_UV: Rect = Rect { min: Pos2 { x: 0.0, y: 0.0 }, max: Pos2 { x: 1.0, y: 1.0 } };
