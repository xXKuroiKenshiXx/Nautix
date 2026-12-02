//! Colours, fonts and egui style (Finder-like light / dark).

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color32,
    pub sidebar: Color32,
    pub toolbar: Color32,
    pub field: Color32,
    pub segment_on: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    pub text_faint: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub icon_sel: Color32,
    pub hover: Color32,
    pub pressed: Color32,
    pub side_active: Color32,
    pub stripe: Color32,
    pub border: Color32,
    pub separator: Color32,
    pub dialog: Color32,
    /// Background of grouped rows in Settings.
    pub group: Color32,
    pub card: Color32,
    pub error: Color32,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

impl Palette {
    pub fn new(dark: bool, accent: [u8; 3]) -> Self {
        let a = rgb(accent[0], accent[1], accent[2]);
        let darker = |v: u8| (v as f32 * 0.86) as u8;
        let accent_hover = rgb(darker(accent[0]), darker(accent[1]), darker(accent[2]));
        if dark {
            Palette {
                dark,
                bg: rgb(30, 30, 30),
                sidebar: rgb(40, 40, 42),
                toolbar: rgb(36, 36, 37),
                field: rgb(54, 54, 56),
                segment_on: rgb(92, 92, 95),
                text: rgb(236, 236, 238),
                text_dim: rgb(152, 152, 157),
                text_faint: rgb(92, 92, 96),
                accent: a,
                accent_hover,
                icon_sel: Color32::from_white_alpha(26),
                hover: Color32::from_white_alpha(14),
                pressed: Color32::from_white_alpha(28),
                side_active: Color32::from_white_alpha(24),
                stripe: rgb(37, 37, 38),
                border: Color32::from_black_alpha(160),
                separator: Color32::from_black_alpha(110),
                dialog: rgb(34, 34, 36),
                group: rgb(48, 48, 50),
                card: rgb(44, 44, 46),
                error: rgb(255, 105, 97),
            }
        } else {
            Palette {
                dark,
                bg: rgb(255, 255, 255),
                sidebar: rgb(236, 236, 238),
                toolbar: rgb(250, 250, 250),
                field: rgb(229, 229, 232),
                segment_on: rgb(255, 255, 255),
                text: rgb(29, 29, 31),
                text_dim: rgb(134, 134, 139),
                text_faint: rgb(190, 190, 195),
                accent: a,
                accent_hover,
                icon_sel: Color32::from_black_alpha(18),
                hover: Color32::from_black_alpha(10),
                pressed: Color32::from_black_alpha(22),
                side_active: Color32::from_black_alpha(20),
                stripe: rgb(244, 245, 245),
                border: Color32::from_black_alpha(55),
                separator: Color32::from_black_alpha(22),
                dialog: rgb(242, 242, 245),
                group: rgb(255, 255, 255),
                card: rgb(242, 242, 244),
                error: rgb(215, 0, 21),
            }
        }
    }
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

fn read_first(paths: &[&str]) -> Option<Vec<u8>> {
    paths.iter().find_map(|p| std::fs::read(p).ok())
}

/// Uses the platform UI font (Segoe UI / Adwaita Sans / Cantarell / Noto…), with a bold face.
/// Font files read from disk (can be done on a background thread at startup).
pub struct FontBytes {
    regular: Option<Vec<u8>>,
    semibold: Option<Vec<u8>>,
}

pub fn read_fonts() -> FontBytes {
    let regular = read_first(&[
        "C:\\Windows\\Fonts\\segoeui.ttf",
        "/usr/share/fonts/adwaita-sans-fonts/AdwaitaSans-Regular.ttf",
        "/usr/share/fonts/opentype/inter/Inter-Regular.otf",
        "/usr/share/fonts/opentype/cantarell/Cantarell-Regular.otf",
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ]);
    let semibold = read_first(&[
        "C:\\Windows\\Fonts\\seguisb.ttf",
        "C:\\Windows\\Fonts\\segoeuib.ttf",
        "/usr/share/fonts/opentype/inter/Inter-SemiBold.otf",
        "/usr/share/fonts/opentype/cantarell/Cantarell-Bold.otf",
        "/usr/share/fonts/truetype/noto/NotoSans-SemiBold.ttf",
        "/usr/share/fonts/noto/NotoSans-SemiBold.ttf",
        "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    ]);
    FontBytes { regular, semibold }
}

pub fn install_fonts(ctx: &egui::Context, bytes: FontBytes) {
    let FontBytes { regular, semibold } = bytes;
    let mut fonts = FontDefinitions::default();
    let mut prop = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    if let Some(bytes) = regular {
        fonts.font_data.insert("ui".into(), Arc::new(FontData::from_owned(bytes)));
        prop.insert(0, "ui".into());
        fonts.families.insert(FontFamily::Proportional, prop.clone());
    }
    let mut bold_family = prop;
    if let Some(bytes) = semibold {
        fonts.font_data.insert("ui-bold".into(), Arc::new(FontData::from_owned(bytes)));
        bold_family.insert(0, "ui-bold".into());
    }
    fonts.families.insert(FontFamily::Name("bold".into()), bold_family);
    ctx.set_fonts(fonts);
}

pub fn apply_style(ctx: &egui::Context, pal: &Palette) {
    let mut style = (*ctx.style()).clone();
    style.visuals = if pal.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    let v = &mut style.visuals;
    v.selection.bg_fill = pal.accent.gamma_multiply(0.45);
    v.selection.stroke = Stroke::new(1.0_f32, pal.text);
    v.hyperlink_color = pal.accent;
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = pal.dialog;
    v.extreme_bg_color = pal.field;
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(8);
    v.window_stroke = Stroke::new(1.0_f32, pal.separator);
    v.window_shadow = egui::Shadow { offset: [0, 10], blur: 30, spread: 0, color: Color32::from_black_alpha(70) };
    v.popup_shadow = egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(55) };
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open, &mut v.widgets.noninteractive] {
        w.corner_radius = CornerRadius::same(6);
    }
    v.widgets.inactive.weak_bg_fill = pal.field;
    v.widgets.inactive.bg_fill = pal.field;
    v.widgets.inactive.bg_stroke = Stroke::NONE;
    v.widgets.hovered.weak_bg_fill = pal.pressed;
    v.widgets.hovered.bg_fill = pal.pressed;
    v.widgets.hovered.bg_stroke = Stroke::NONE;
    v.widgets.active.weak_bg_fill = pal.accent;
    v.widgets.active.bg_stroke = Stroke::NONE;
    v.widgets.open.weak_bg_fill = pal.pressed;
    v.slider_trailing_fill = true;
    v.override_text_color = Some(pal.text);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.menu_margin = egui::Margin::same(5);
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.slider_width = 160.0;
    style.interaction.tooltip_delay = 0.6;
    style.text_styles.insert(TextStyle::Body, FontId::proportional(13.5));
    style.text_styles.insert(TextStyle::Button, FontId::proportional(13.5));
    style.text_styles.insert(TextStyle::Small, FontId::proportional(11.5));
    ctx.set_style(style);
}
