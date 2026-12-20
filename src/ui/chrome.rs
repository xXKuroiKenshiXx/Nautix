//! Window frame: traffic lights, drag/resize, sidebar, toolbar, path bar and status bar.

use crate::app::Shared;
use crate::core::browser::{Action, Browser, Location};
use crate::core::fsops;
use crate::core::i18n::{tr, trf};
use crate::core::settings::{ButtonStyle, Settings, View, ICON_RANGE, ROW_RANGE, THUMB_RANGE};
use crate::ui::icons::{self, Glyph};
use crate::ui::theme::{bold, Palette};
use crate::ui::widgets::{elide, section_header, side_row, side_row_with, text_width, tool_button};
use crate::ui::{PATHBAR_H, STATUS_H, TOOLBAR_H};
use eframe::egui::{self, Align, Align2, Color32, CornerRadius, FontId, Key, Pos2, Rect, Sense, Stroke, Vec2, ViewportCommand};
use std::path::PathBuf;

/// Window corner radius; square when maximized.
pub fn radius(ctx: &egui::Context, s: &Settings) -> u8 {
    let full = ctx.input(|i| i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false));
    if full || s.system_titlebar {
        0
    } else {
        s.corner_radius as u8
    }
}

fn is_maximized(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.viewport().maximized.unwrap_or(false))
}

/// Width the window buttons take for a given style.
pub fn buttons_width(style: ButtonStyle) -> f32 {
    match style {
        ButtonStyle::Mac => 76.0,
        ButtonStyle::Gnome => 104.0,
        ButtonStyle::Windows => 138.0,
    }
}

#[derive(Clone, Copy, PartialEq)]
enum WinCmd {
    Close,
    Minimize,
    Maximize,
}

fn run(ctx: &egui::Context, cmd: WinCmd) {
    ctx.send_viewport_cmd(match cmd {
        WinCmd::Close => ViewportCommand::Close,
        WinCmd::Minimize => ViewportCommand::Minimized(true),
        WinCmd::Maximize => ViewportCommand::Maximized(!is_maximized(ctx)),
    });
}

/// Minimize / maximize / close in the chosen style, laid out inside `area`.
fn window_buttons(ui: &mut egui::Ui, pal: &Palette, style: ButtonStyle, area: Rect, left: bool, radius: u8) {
    let ctx = ui.ctx().clone();
    let cy = area.center().y;
    match style {
        ButtonStyle::Mac => {
            // macOS order is always close, minimize, zoom.
            let colors = [Color32::from_rgb(255, 95, 87), Color32::from_rgb(254, 188, 46), Color32::from_rgb(40, 200, 64)];
            let cmds = [WinCmd::Close, WinCmd::Minimize, WinCmd::Maximize];
            let x0 = if left { area.left() + 22.0 } else { area.right() - 62.0 };
            let group = Rect::from_min_size(Pos2::new(x0 - 8.0, cy - 8.0), Vec2::new(60.0, 16.0));
            let hover = ui.rect_contains_pointer(group);
            for i in 0..3 {
                let c = Pos2::new(x0 + i as f32 * 20.0, cy);
                let resp = ui.interact(Rect::from_center_size(c, Vec2::splat(14.0)), ui.id().with(("wb", i)), Sense::click());
                let p = ui.painter();
                p.circle_filled(c, 6.0, colors[i]);
                p.circle_stroke(c, 6.0, Stroke::new(0.5_f32, Color32::from_black_alpha(40)));
                if hover {
                    let st = Stroke::new(1.2_f32, Color32::from_black_alpha(140));
                    let seg = |a: Vec2, b: Vec2| p.line_segment([c + a, c + b], st);
                    match cmds[i] {
                        WinCmd::Close => {
                            seg(Vec2::new(-2.5, -2.5), Vec2::new(2.5, 2.5));
                            seg(Vec2::new(2.5, -2.5), Vec2::new(-2.5, 2.5));
                        }
                        WinCmd::Minimize => {
                            seg(Vec2::new(-3.0, 0.0), Vec2::new(3.0, 0.0));
                        }
                        WinCmd::Maximize => {
                            seg(Vec2::new(-3.0, 0.0), Vec2::new(3.0, 0.0));
                            seg(Vec2::new(0.0, -3.0), Vec2::new(0.0, 3.0));
                        }
                    }
                }
                if resp.clicked() {
                    run(&ctx, cmds[i]);
                }
            }
        }
        ButtonStyle::Gnome | ButtonStyle::Windows => {
            let windows = style == ButtonStyle::Windows;
            let cmds = if left {
                [WinCmd::Close, WinCmd::Maximize, WinCmd::Minimize]
            } else {
                [WinCmd::Minimize, WinCmd::Maximize, WinCmd::Close]
            };
            let (w, h, gap) = if windows { (46.0, 32.0, 0.0) } else { (24.0, 24.0, 10.0) };
            let total = 3.0 * w + 2.0 * gap;
            let x0 =
                if left { area.left() + if windows { 0.0 } else { 14.0 } } else { area.right() - total - if windows { 0.0 } else { 14.0 } };
            let y0 = if windows { area.top() } else { cy - h / 2.0 };
            for (i, cmd) in cmds.into_iter().enumerate() {
                let r = Rect::from_min_size(Pos2::new(x0 + i as f32 * (w + gap), y0), Vec2::new(w, h));
                let resp = ui.interact(r, ui.id().with(("wb", i)), Sense::click());
                let p = ui.painter();
                let close = cmd == WinCmd::Close;
                let mut fg = pal.text;
                if windows {
                    if resp.hovered() {
                        let bg = if close { Color32::from_rgb(196, 43, 28) } else { pal.hover };
                        // Round only the outer window corner, like Windows 11.
                        let outer = if close && !left {
                            CornerRadius { ne: radius, ..CornerRadius::ZERO }
                        } else if close && left {
                            CornerRadius { nw: radius, ..CornerRadius::ZERO }
                        } else {
                            CornerRadius::ZERO
                        };
                        p.rect_filled(r, outer, bg);
                        if close {
                            fg = Color32::WHITE;
                        }
                    }
                } else {
                    p.circle_filled(r.center(), 12.0, if resp.hovered() { pal.pressed } else { pal.field });
                }
                let c = r.center();
                let st = Stroke::new(1.0_f32, fg);
                let s = if windows { 5.0 } else { 4.0 };
                match cmd {
                    WinCmd::Close => {
                        p.line_segment([c + Vec2::new(-s, -s), c + Vec2::new(s, s)], st);
                        p.line_segment([c + Vec2::new(s, -s), c + Vec2::new(-s, s)], st);
                    }
                    WinCmd::Minimize => {
                        p.line_segment([c + Vec2::new(-s, 0.5), c + Vec2::new(s, 0.5)], st);
                    }
                    WinCmd::Maximize => {
                        p.rect_stroke(Rect::from_center_size(c, Vec2::splat(s * 2.0)), CornerRadius::same(1), st, egui::StrokeKind::Middle);
                    }
                }
                if resp.clicked() {
                    run(&ctx, cmd);
                }
            }
        }
    }
}

/// Empty title-bar areas move the window; double-click toggles maximize.
fn drag_region(ui: &egui::Ui, rect: Rect, id: &str) {
    // Start the OS move on the press itself: once the OS owns the drag, egui
    // never sees the release, so waiting for egui's own drag detection made
    // every second grab fail.
    let resp = ui.interact(rect, ui.id().with(id), Sense::click());
    let (pressed, double) = ui.input(|i| {
        (i.pointer.button_pressed(egui::PointerButton::Primary), i.pointer.button_double_clicked(egui::PointerButton::Primary))
    });
    if resp.hovered() && pressed && !double {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
    if resp.hovered() && double {
        ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!is_maximized(ui.ctx())));
    }
}

/// Borderless windows have no OS resize frame, so we provide one (5 px edges).
pub fn resize_edges(ctx: &egui::Context) {
    use egui::{CursorIcon as C, ResizeDirection as D};
    if is_maximized(ctx) {
        return;
    }
    let screen = ctx.screen_rect();
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else { return };
    const M: f32 = 5.0;
    let (l, r, t, b) = (pos.x < screen.left() + M, pos.x > screen.right() - M, pos.y < screen.top() + M, pos.y > screen.bottom() - M);
    let dir = match (l, r, t, b) {
        (true, _, true, _) => (D::NorthWest, C::ResizeNorthWest),
        (_, true, true, _) => (D::NorthEast, C::ResizeNorthEast),
        (true, _, _, true) => (D::SouthWest, C::ResizeSouthWest),
        (_, true, _, true) => (D::SouthEast, C::ResizeSouthEast),
        (true, ..) => (D::West, C::ResizeWest),
        (_, true, ..) => (D::East, C::ResizeEast),
        (_, _, true, _) => (D::North, C::ResizeNorth),
        (_, _, _, true) => (D::South, C::ResizeSouth),
        _ => return,
    };
    ctx.set_cursor_icon(dir.1);
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir.0));
    }
}

// ------------------------------------------------------------------ sidebar

pub fn sidebar(ui: &mut egui::Ui, b: &mut Browser, s: &mut Shared, actions: &mut Vec<Action>, radius: u8) {
    let pal = s.pal;
    let rect = ui.max_rect();
    ui.painter().rect_filled(rect, CornerRadius { nw: radius, sw: radius, ne: 0, se: 0 }, pal.sidebar);
    ui.painter().line_segment([rect.right_top(), rect.right_bottom()], Stroke::new(1.0_f32, pal.separator));
    let top = Rect::from_min_size(rect.min, Vec2::new(rect.width(), TOOLBAR_H));
    drag_region(ui, top, "side_drag");
    if s.settings.buttons_left && !s.settings.system_titlebar {
        window_buttons(ui, &pal, s.settings.button_style, top, true, radius);
    }

    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(top.left_bottom(), rect.max)));
    egui::ScrollArea::vertical().auto_shrink([false, false]).drag_to_scroll(false).show(&mut child, |ui| {
        section_header(ui, &pal, tr("Favorites"));
        favorites(ui, b, s, actions);
        ui.add_space(8.0);
        section_header(ui, &pal, tr("Locations"));
        if side_row(ui, &pal, Glyph::Computer, tr("This PC"), b.loc == Location::Computer).clicked() {
            actions.push(Action::Navigate(Location::Computer));
        }
        if s.settings.show_drives {
            for v in &s.drives {
                let loc = Location::Dir(v.root.clone());
                let resp = side_row(ui, &pal, Glyph::Drive, &v.name, b.loc == loc);
                if resp.clicked() {
                    actions.push(Action::Navigate(loc));
                }
                file_drop_target(ui, resp.rect, &v.root, s.drag.as_deref(), &mut s.drop_target, &pal);
                place_menu(&resp, &v.root, actions);
            }
        }
        ui.add_space(10.0);
    });
}

/// Highlights `rect` as a drop target while files are being dragged over it.
pub fn file_drop_target(
    ui: &egui::Ui,
    rect: Rect,
    dir: &std::path::Path,
    drag: Option<&[std::path::PathBuf]>,
    target: &mut Option<std::path::PathBuf>,
    pal: &Palette,
) -> bool {
    let Some(paths) = drag else { return false };
    if paths.iter().any(|p| p == dir || dir.starts_with(p)) {
        return false;
    }
    let over = ui.ctx().pointer_latest_pos().is_some_and(|p| rect.contains(p) && ui.clip_rect().contains(p));
    if over {
        *target = Some(dir.to_path_buf());
        ui.painter().rect_stroke(
            rect.shrink2(Vec2::new(8.0, 0.0)),
            CornerRadius::same(6),
            Stroke::new(2.0_f32, pal.accent),
            egui::StrokeKind::Inside,
        );
    }
    over
}

/// Right-click menu of a sidebar place.
fn place_menu(resp: &egui::Response, dir: &std::path::Path, actions: &mut Vec<Action>) {
    resp.context_menu(|ui| {
        if ui.button(tr("Open")).clicked() {
            actions.push(Action::Navigate(Location::Dir(dir.to_path_buf())));
            ui.close_menu();
        }
        if ui.button(tr("Open in New Tab")).clicked() {
            actions.push(Action::NewTab(Location::Dir(dir.to_path_buf())));
            ui.close_menu();
        }
        if ui.button(tr("Properties")).clicked() {
            actions.push(Action::PropertiesOf(dir.to_path_buf()));
            ui.close_menu();
        }
    });
    if resp.middle_clicked() {
        actions.push(Action::NewTab(Location::Dir(dir.to_path_buf())));
    }
}

/// Favorites with drag-and-drop reordering (Home always stays first).
fn favorites(ui: &mut egui::Ui, b: &Browser, s: &mut Shared, actions: &mut Vec<Action>) {
    let pal = s.pal;
    let mut rects = Vec::with_capacity(s.favorites.len());
    for (i, place) in s.favorites.iter().enumerate() {
        let movable = i > 0;
        let sense = if movable { Sense::click_and_drag() } else { Sense::click() };
        let resp = side_row_with(ui, &pal, place.glyph, &place.label, place.loc == b.loc, sense, s.dragging_favorite == Some(i));
        if resp.clicked() {
            actions.push(Action::Navigate(place.loc.clone()));
        }
        if let Location::Dir(dir) = &place.loc {
            file_drop_target(ui, resp.rect, dir, s.drag.as_deref(), &mut s.drop_target, &pal);
            place_menu(&resp, dir, actions);
        }
        if movable && resp.drag_started() {
            s.dragging_favorite = Some(i);
        }
        rects.push(resp.rect);
    }
    let Some(from) = s.dragging_favorite else { return };
    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    let pointer_y = ui.ctx().pointer_interact_pos().map_or(rects[from].center().y, |p| p.y);
    // Insertion slot: before the first row whose centre is below the pointer (never above Home).
    let slot = rects.iter().position(|r| pointer_y < r.center().y).unwrap_or(rects.len()).max(1);
    let y = rects.get(slot).map_or_else(|| rects[rects.len() - 1].bottom(), |r| r.top());
    let x = rects[0].x_range();
    ui.painter().line_segment([Pos2::new(x.min + 12.0, y), Pos2::new(x.max - 12.0, y)], Stroke::new(2.0_f32, pal.accent));
    ui.painter().circle_stroke(Pos2::new(x.min + 12.0, y), 3.0, Stroke::new(1.5_f32, pal.accent));
    if ui.input(|i| i.pointer.any_released()) {
        let item = s.favorites.remove(from);
        let to = if slot > from { slot - 1 } else { slot };
        s.favorites.insert(to.clamp(1, s.favorites.len()), item);
        s.settings.favorites_order = s.favorites.iter().skip(1).map(|p| p.key).collect::<Vec<_>>().join(",");
        s.dragging_favorite = None;
    }
}

// ------------------------------------------------------------------ toolbar

pub fn toolbar(ui: &mut egui::Ui, b: &mut Browser, s: &mut Shared, actions: &mut Vec<Action>, radius: u8) {
    let pal = s.pal;
    let rect = ui.max_rect();
    ui.painter().rect_filled(rect, CornerRadius { nw: 0, sw: 0, ne: radius, se: 0 }, pal.toolbar);
    ui.painter().line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0_f32, pal.separator));
    drag_region(ui, rect, "toolbar_drag");
    let cy = rect.center().y;
    let in_dir = b.loc.dir().is_some();

    let mut x = rect.left() + 12.0;
    let nav = |ui: &mut egui::Ui, x: f32, g, enabled, id| {
        tool_button(ui, &pal, Rect::from_center_size(Pos2::new(x + 14.0, cy), Vec2::splat(28.0)), g, enabled, id)
    };
    if nav(ui, x, Glyph::Back, b.can_back(), "back").on_hover_text(tr("Back")).clicked() {
        actions.push(Action::Back);
    }
    x += 30.0;
    if nav(ui, x, Glyph::Forward, b.can_forward(), "fwd").on_hover_text(tr("Forward")).clicked() {
        actions.push(Action::Forward);
    }
    x += 40.0;

    let right = if s.settings.buttons_left || s.settings.system_titlebar {
        rect.right()
    } else {
        let w = buttons_width(s.settings.button_style);
        window_buttons(
            ui,
            &pal,
            s.settings.button_style,
            Rect::from_min_max(Pos2::new(rect.right() - w, rect.top()), rect.max),
            false,
            radius,
        );
        rect.right() - w
    };
    let search_w = if in_dir { 190.0 } else { 0.0 };
    let search_r = Rect::from_min_size(Pos2::new(right - 12.0 - search_w, cy - 14.0), Vec2::new(search_w, 28.0));
    let more_r = Rect::from_center_size(Pos2::new(search_r.left() - 24.0, cy), Vec2::splat(28.0));
    let seg_w = 3.0 * 34.0;
    let seg_r = Rect::from_min_size(Pos2::new(more_r.left() - 10.0 - seg_w, cy - 13.0), Vec2::new(seg_w, 26.0));
    let check_r = Rect::from_center_size(Pos2::new(seg_r.left() - 22.0, cy), Vec2::splat(28.0));
    let title_r =
        Rect::from_min_max(Pos2::new(x, cy - 14.0), Pos2::new(if in_dir { check_r.left() - 8.0 } else { seg_r.left() - 12.0 }, cy + 14.0));
    if in_dir {
        if b.select_mode {
            ui.painter().rect_filled(check_r, CornerRadius::same(6), pal.accent.gamma_multiply(0.25));
        }
        let tip = if b.select_mode { tr("Selection mode: on") } else { tr("Selection mode") };
        let color_glyph = if b.select_mode { Glyph::CheckOn } else { Glyph::Check };
        if tool_button(ui, &pal, check_r, color_glyph, true, "select_mode").on_hover_text(tip).clicked() {
            actions.push(Action::ToggleSelectMode);
        }
    }

    if s.settings.show_addressbar {
        address_bar(ui, b, s, actions, title_r);
    } else if title_r.width() > 40.0 {
        let name = elide(ui, &b.loc.title(), title_r.width(), &bold(15.0));
        ui.painter().text(title_r.left_center(), Align2::LEFT_CENTER, name, bold(15.0), pal.text);
    }

    // View switcher (Icons / List / Thumbnails)
    if in_dir {
        ui.painter().rect_filled(seg_r, CornerRadius::same(7), pal.field);
        let views = [
            (View::Icons, Glyph::Icons, "as Icons"),
            (View::List, Glyph::List, "as List"),
            (View::Gallery, Glyph::Gallery, "as Thumbnails"),
        ];
        for (i, (v, g, tip)) in views.into_iter().enumerate() {
            let r = Rect::from_min_size(seg_r.min + Vec2::new(i as f32 * 34.0, 0.0), Vec2::new(34.0, 26.0)).shrink(2.0);
            let resp = ui.interact(r, ui.id().with(("view", i)), Sense::click()).on_hover_text(tr(tip));
            if s.settings.view == v {
                ui.painter().rect_filled(r.translate(Vec2::new(0.0, 0.5)), CornerRadius::same(5), Color32::from_black_alpha(25));
                ui.painter().rect_filled(r, CornerRadius::same(5), pal.segment_on);
            } else if resp.hovered() {
                ui.painter().rect_filled(r, CornerRadius::same(5), pal.hover);
            }
            icons::glyph(ui.painter(), r.center(), g, pal.text);
            if resp.clicked() {
                s.settings.view = v;
            }
        }
    }

    more_menu(ui, b, s, actions, more_r);
    if in_dir {
        search_field(ui, b, s, search_r);
    }
}

/// Text shown when the address bar is edited.
pub fn location_text(loc: &Location) -> String {
    match loc {
        Location::Computer => tr("This PC").into(),
        Location::Dir(p) => p.display().to_string(),
    }
}

/// Explorer-style address bar: clickable breadcrumbs; clicking the empty part
/// turns it into a text field with a dropdown of recently visited folders.
fn address_bar(ui: &mut egui::Ui, b: &mut Browser, s: &mut Shared, actions: &mut Vec<Action>, r: Rect) {
    let pal = s.pal;
    if r.width() < 60.0 {
        return;
    }
    ui.painter().rect_filled(r, CornerRadius::same(7), pal.field);
    if b.path_edit.is_some() {
        address_editor(ui, b, s, actions, r);
        return;
    }
    // Background first, so crumbs (registered later) win the click.
    let bg = ui.interact(r, ui.id().with("addr_bg"), Sense::click());
    let font = FontId::proportional(13.0);
    let cy = r.center().y;
    let mut crumbs: Vec<(String, Location)> = vec![(tr("This PC").into(), Location::Computer)];
    if let Location::Dir(p) = &b.loc {
        crumbs.extend(fsops::breadcrumbs_full(p).into_iter().map(|(l, p)| (l, Location::Dir(p))));
    }
    // Fit from the right: show the deepest crumbs, hide the leading ones behind "…".
    let widths: Vec<f32> = crumbs.iter().map(|(l, _)| text_width(ui, l, &font) + 14.0).collect();
    let avail = r.width() - 40.0;
    let mut start = 0;
    while start + 1 < crumbs.len() && widths[start..].iter().map(|w| w + 14.0).sum::<f32>() + 20.0 > avail {
        start += 1;
    }
    icons::glyph_scaled(ui.painter(), Pos2::new(r.left() + 16.0, cy), Glyph::Computer, pal.text_dim, 0.85);
    let mut x = r.left() + 30.0;
    if start > 0 {
        ui.painter().text(Pos2::new(x + 4.0, cy), Align2::LEFT_CENTER, "…", font.clone(), pal.text_dim);
        x += 18.0;
    }
    for (i, (label, loc)) in crumbs.iter().enumerate().skip(start) {
        icons::glyph(ui.painter(), Pos2::new(x + 5.0, cy), Glyph::Chevron, pal.text_dim);
        x += 12.0;
        let w = widths[i].min(r.right() - x - 6.0);
        if w < 20.0 {
            break;
        }
        let cr = Rect::from_min_size(Pos2::new(x, r.top() + 3.0), Vec2::new(w, r.height() - 6.0));
        let resp = ui.interact(cr, ui.id().with(("addr", i)), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(cr, CornerRadius::same(5), pal.hover);
        }
        let last = i + 1 == crumbs.len();
        let text = elide(ui, label, w - 12.0, &font);
        ui.painter().text(
            Pos2::new(cr.left() + 7.0, cy),
            Align2::LEFT_CENTER,
            text,
            if last { bold(13.0) } else { font.clone() },
            pal.text,
        );
        if resp.clicked() {
            actions.push(Action::Navigate(loc.clone()));
        }
        x = cr.right();
    }
    if bg.clicked() {
        b.path_edit = Some(location_text(&b.loc));
        b.path_select_all = true;
    }
}

fn address_editor(ui: &mut egui::Ui, b: &mut Browser, s: &mut Shared, actions: &mut Vec<Action>, r: Rect) {
    let pal = s.pal;
    let current = location_text(&b.loc);
    let Some(text) = &mut b.path_edit else { return };
    let mut child =
        ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(Vec2::new(10.0, 5.0))).layout(egui::Layout::left_to_right(Align::Center)));
    let resp = child
        .add(egui::TextEdit::singleline(text).frame(false).desired_width(f32::INFINITY).font(FontId::proportional(13.5)).char_limit(4096));
    if b.path_select_all {
        b.path_select_all = false;
        resp.request_focus();
        if let Some(mut st) = egui::TextEdit::load_state(child.ctx(), resp.id) {
            let end = egui::text::CCursor::new(text.chars().count());
            st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), end)));
            st.store(child.ctx(), resp.id);
        }
    }
    ui.painter().rect_stroke(r, CornerRadius::same(7), Stroke::new(1.5_f32, pal.accent), egui::StrokeKind::Inside);

    // Dropdown: recent folders, filtered by what was typed (all of them while the text is unchanged).
    let query = text.trim().to_lowercase();
    let unchanged = *text == current;
    let items: Vec<String> =
        s.history.items().iter().filter(|p| unchanged || query.is_empty() || p.to_lowercase().contains(&query)).take(10).cloned().collect();
    let mut picked: Option<String> = None;
    if !items.is_empty() {
        let width = r.width();
        egui::Area::new(ui.id().with("addr_dropdown"))
            .order(egui::Order::Foreground)
            .fixed_pos(r.left_bottom() + Vec2::new(0.0, 4.0))
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style())
                    .fill(pal.dialog)
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(4))
                    .show(ui, |ui| {
                        ui.set_width(width - 8.0);
                        let font = FontId::proportional(13.0);
                        for item in &items {
                            let (row, resp) = ui.allocate_exact_size(Vec2::new(width - 8.0, 30.0), Sense::click());
                            if resp.hovered() {
                                ui.painter().rect_filled(row, CornerRadius::same(5), pal.hover);
                            }
                            icons::folder(
                                ui.painter(),
                                Rect::from_center_size(Pos2::new(row.left() + 16.0, row.center().y), Vec2::splat(16.0)),
                                1.0,
                                None,
                            );
                            let label = elide(ui, &fsops::sanitize(item), row.width() - 40.0, &font);
                            ui.painter().text(
                                Pos2::new(row.left() + 32.0, row.center().y),
                                Align2::LEFT_CENTER,
                                label,
                                font.clone(),
                                pal.text,
                            );
                            if resp.clicked() {
                                picked = Some(item.clone());
                            }
                        }
                    });
            });
    }
    // The dropdown is handled before focus loss: clicking it also blurs the text field.
    if let Some(p) = picked {
        b.path_edit = None;
        actions.push(Action::Navigate(Location::Dir(PathBuf::from(p))));
        return;
    }
    let (enter, esc) = child.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
    if esc || (resp.lost_focus() && !enter) {
        b.path_edit = None;
        return;
    }
    if !(resp.lost_focus() && enter) {
        return;
    }
    let typed = text.trim().to_string();
    b.path_edit = None;
    if typed.eq_ignore_ascii_case(tr("This PC")) || typed.eq_ignore_ascii_case("This PC") {
        actions.push(Action::Navigate(Location::Computer));
        return;
    }
    let target = match typed.strip_prefix('~') {
        Some(rest) => dirs::home_dir().map_or_else(|| PathBuf::from(&typed), |h| h.join(rest.trim_start_matches(['/', '\\']))),
        None => PathBuf::from(&typed),
    };
    if target.is_dir() {
        actions.push(Action::Navigate(Location::Dir(target)));
    } else if let Some(parent) = target.is_file().then(|| target.parent()).flatten() {
        // A file path: open its folder, like Explorer.
        actions.push(Action::Navigate(Location::Dir(parent.to_path_buf())));
    } else {
        b.notify(format!("“{}” {}", fsops::sanitize(&typed), tr("is not a folder")));
    }
}

fn more_menu(ui: &mut egui::Ui, b: &mut Browser, s: &mut Shared, actions: &mut Vec<Action>, r: Rect) {
    let pal = s.pal;
    let more = tool_button(ui, &pal, r, Glyph::More, true, "more");
    let id = ui.make_persistent_id("more_menu");
    if more.clicked() {
        ui.memory_mut(|m| m.toggle_popup(id));
    }
    let in_dir = b.loc.dir().is_some();
    egui::popup::popup_below_widget(ui, id, &more, egui::PopupCloseBehavior::CloseOnClick, |ui| {
        ui.set_min_width(230.0);
        if ui.button(tr("New Tab")).clicked() {
            actions.push(Action::NewTab(b.loc.clone()));
        }
        if ui.button(tr("New Window")).clicked() {
            actions.push(Action::NewWindow);
        }
        if ui.add_enabled(in_dir, egui::Button::new(tr("New Folder"))).clicked() {
            actions.push(Action::StartNewFolder);
        }
        if ui.button(tr("Open in Terminal")).clicked() {
            actions.push(Action::OpenTerminal);
        }
        ui.separator();
        if ui.button(tr("Settings…")).clicked() {
            s.prefs_open = true;
            s.prefs_viewport = Some(ui.ctx().viewport_id());
        }
        if ui.button(tr("About Nautix")).clicked() {
            b.dialog = Some(crate::core::browser::Dialog::About);
        }
    });
}

fn search_field(ui: &mut egui::Ui, b: &mut Browser, s: &mut Shared, r: Rect) {
    let pal = s.pal;
    ui.painter().rect_filled(r, CornerRadius::same(7), pal.field);
    icons::glyph(ui.painter(), r.left_center() + Vec2::new(14.0, 0.0), Glyph::Search, pal.text_dim);
    let inner = Rect::from_min_max(r.min + Vec2::new(26.0, 5.0), r.max - Vec2::new(8.0, 5.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(Align::Center)));
    let resp = child.add(
        egui::TextEdit::singleline(&mut b.search)
            .hint_text(tr("Search"))
            .frame(false)
            .desired_width(f32::INFINITY)
            .font(FontId::proportional(13.5)),
    );
    if b.search_focus {
        resp.request_focus();
        if let Some(mut st) = egui::TextEdit::load_state(child.ctx(), resp.id) {
            let end = egui::text::CCursor::new(b.search.chars().count());
            st.cursor.set_char_range(Some(egui::text::CCursorRange::one(end)));
            st.store(child.ctx(), resp.id);
        }
        b.search_focus = false;
    }
    if resp.changed() {
        b.refilter(&s.settings);
    }
    if resp.has_focus() && child.input(|i| i.key_pressed(Key::Escape)) {
        b.search.clear();
        b.refilter(&s.settings);
        resp.surrender_focus();
    }
}

// ------------------------------------------------------------------ bottom bars

pub fn bottom(ui: &mut egui::Ui, b: &mut Browser, s: &mut Shared, actions: &mut Vec<Action>, radius: u8) {
    let pal = s.pal;
    let rect = ui.max_rect();
    ui.painter().rect_filled(rect, CornerRadius { nw: 0, ne: 0, sw: 0, se: radius }, pal.toolbar);
    ui.painter().line_segment([rect.left_top(), rect.right_top()], Stroke::new(1.0_f32, pal.separator));
    let mut y = rect.top();
    if s.settings.show_pathbar {
        path_bar(ui, b, s, actions, Rect::from_min_size(Pos2::new(rect.left(), y), Vec2::new(rect.width(), PATHBAR_H)));
        y += PATHBAR_H;
        if s.settings.show_statusbar {
            ui.painter().line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], Stroke::new(1.0_f32, pal.separator));
        }
    }
    if !s.settings.show_statusbar {
        return;
    }
    let r = Rect::from_min_size(Pos2::new(rect.left(), y), Vec2::new(rect.width(), STATUS_H));
    let text = match &b.loc {
        Location::Computer => trf("{n} drive(s)", &[("n", b.volumes.len().to_string())]),
        Location::Dir(_) => {
            let (n, sel) = (b.visible.len(), b.selected.len());
            let mut t = if b.select_mode {
                trf("{n} checked — right-click or Delete to act on them", &[("n", b.marked.len().to_string())])
            } else if sel > 0 {
                trf("{s} of {n} selected", &[("s", sel.to_string()), ("n", n.to_string())])
            } else {
                trf("{n} item(s)", &[("n", n.to_string())])
            };
            if s.jobs.busy() {
                t.push_str(&format!(" · {}", tr("Working…")));
            }
            if let Some(f) = b.free {
                t.push_str(&format!(", {}", trf("{size} available", &[("size", fsops::human_size(f))])));
            }
            t
        }
    };
    ui.painter().text(r.center(), Align2::CENTER_CENTER, text, FontId::proportional(11.5), pal.text_dim);
    if b.loc.dir().is_some() {
        let sr = Rect::from_min_size(Pos2::new(r.right() - 120.0, r.top() + 3.0), Vec2::new(100.0, r.height() - 6.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(sr));
        child.spacing_mut().slider_width = 90.0;
        let st = &mut s.settings;
        let (value, range) = match st.view {
            View::Icons => (&mut st.icon_size, ICON_RANGE),
            View::Gallery => (&mut st.thumb_size, THUMB_RANGE),
            View::List => (&mut st.list_row, ROW_RANGE),
        };
        child.add(egui::Slider::new(value, range).show_value(false)).on_hover_text(tr("Size (Ctrl + mouse wheel)"));
    }
}

fn path_bar(ui: &mut egui::Ui, b: &Browser, s: &Shared, actions: &mut Vec<Action>, rect: Rect) {
    let pal = s.pal;
    let font = FontId::proportional(12.0);
    let cy = rect.center().y;
    let mut crumbs: Vec<(String, Location)> = vec![(tr("This PC").into(), Location::Computer)];
    if let Location::Dir(p) = &b.loc {
        let dir_crumbs = fsops::breadcrumbs(p);
        let under_home = dirs::home_dir().is_some_and(|h| p.starts_with(h));
        if under_home {
            crumbs.clear();
        }
        crumbs.extend(dir_crumbs.into_iter().map(|(l, p)| (l, Location::Dir(p))));
    }
    let start = crumbs.len().saturating_sub(8);
    let mut x = rect.left() + 10.0;
    for (i, (label, loc)) in crumbs.iter().enumerate().skip(start) {
        let r = Rect::from_min_size(Pos2::new(x, cy - 9.0), Vec2::new(text_width(ui, label, &font) + 26.0, 18.0));
        if r.right() > rect.right() - 8.0 {
            break;
        }
        let resp = ui.interact(r, ui.id().with(("crumb", i)), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(r, CornerRadius::same(4), pal.hover);
        }
        let icon_c = Pos2::new(r.left() + 10.0, cy);
        match loc {
            Location::Computer => icons::glyph_scaled(ui.painter(), icon_c, Glyph::Computer, pal.accent, 0.75),
            Location::Dir(_) => icons::folder(ui.painter(), Rect::from_center_size(icon_c, Vec2::splat(15.0)), 1.0, None),
        }
        ui.painter().text(Pos2::new(r.left() + 20.0, cy), Align2::LEFT_CENTER, label, font.clone(), pal.text);
        if resp.clicked() {
            actions.push(Action::Navigate(loc.clone()));
        }
        x = r.right() + 2.0;
        if i + 1 < crumbs.len() {
            icons::glyph(ui.painter(), Pos2::new(x + 5.0, cy), Glyph::Chevron, pal.text_dim);
            x += 12.0;
        }
    }
}

/// Windows 11 draws its own 1 px border and ~8 px rounded corners around every
/// top-level window. Nautix paints its own corners (radius from Settings), so the
/// native ones are turned off on every Nautix window — otherwise a second, darker
/// border shows around the rounded corners.
#[cfg(windows)]
pub fn fix_native_frames() {
    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(cb: extern "system" fn(isize, isize) -> i32, param: isize) -> i32;
        fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
    }
    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(hwnd: isize, attr: u32, value: *const c_void, size: u32) -> i32;
        fn DwmEnableBlurBehindWindow(hwnd: isize, blur: *const BlurBehind) -> i32;
    }
    #[link(name = "gdi32")]
    extern "system" {
        fn CreateRectRgn(x1: i32, y1: i32, x2: i32, y2: i32) -> isize;
        fn DeleteObject(obj: isize) -> i32;
    }
    #[repr(C)]
    struct BlurBehind {
        flags: u32,
        enable: i32,
        region: isize,
        transition_on_maximized: i32,
    }
    use std::ffi::c_void;
    const DWM_BB_ENABLE: u32 = 0x1;
    const DWM_BB_BLURREGION: u32 = 0x2;
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWA_BORDER_COLOR: u32 = 34;
    const DWMWCP_DONOTROUND: u32 = 1;
    const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE;
    extern "system" fn each(hwnd: isize, own_pid: isize) -> i32 {
        let mut pid = 0u32;
        // SAFETY: plain Win32 calls on a window handle given to us by EnumWindows;
        // the attribute values live on this stack frame for the duration of the call.
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid as isize == own_pid {
                let corners = DWMWCP_DONOTROUND;
                let border = DWMWA_COLOR_NONE;
                DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &corners as *const u32 as *const c_void, 4);
                DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, &border as *const u32 as *const c_void, 4);
                // Per-pixel transparency for the OpenGL surface: an empty blur region
                // makes DWM honour the alpha channel. winit does this for the first
                // window only; windows opened later would show black corners without it.
                let region = CreateRectRgn(0, 0, -1, -1);
                let bb = BlurBehind { flags: DWM_BB_ENABLE | DWM_BB_BLURREGION, enable: 1, region, transition_on_maximized: 0 };
                DwmEnableBlurBehindWindow(hwnd, &bb);
                DeleteObject(region);
            }
        }
        1
    }
    // SAFETY: the callback only reads its arguments.
    unsafe { EnumWindows(each, std::process::id() as isize) };
}

#[cfg(not(windows))]
pub fn fix_native_frames() {}

/// Tabs as GNOME-workspace-style dots in a small floating pill, centred above the
/// bottom bars. The active tab is a wider accent dot; click to switch, hover shows
/// the folder name, middle-click closes.
pub fn tab_dots(
    ctx: &egui::Context,
    w: &crate::app::Window,
    pal: &Palette,
    st: &Settings,
    bottom: f32,
    cmds: &mut Vec<crate::ui::TabCmd>,
) -> Option<Rect> {
    use crate::core::settings::{DotsFade, DotsPos};
    use crate::ui::TabCmd;
    let screen = ctx.screen_rect();
    let n = w.tabs.len();
    let (dot, active_w, gap) = (8.0, 22.0, 8.0);
    let width = (n - 1) as f32 * (dot + gap) + active_w + 24.0;
    let sidebar = st.sidebar_width;
    let center = match st.dots_pos {
        DotsPos::Content => Pos2::new(screen.left() + sidebar + (screen.width() - sidebar) / 2.0, screen.bottom() - bottom - 22.0),
        DotsPos::Sidebar => Pos2::new(screen.left() + sidebar / 2.0, screen.bottom() - 22.0),
    };
    let pill = Rect::from_center_size(center, Vec2::new(width, 22.0));
    // Fully visible while hovered or right after switching tabs; otherwise per setting.
    let hovered = ctx.pointer_latest_pos().is_some_and(|p| pill.expand(10.0).contains(p));
    let recent = w.tabs_used.is_some_and(|t| t.elapsed().as_secs_f32() < 1.5);
    let idle = match st.dots_fade {
        DotsFade::Dim => 0.35,
        DotsFade::Hide | DotsFade::Instant => 0.0,
    };
    let target = if hovered || recent { 1.0 } else { idle };
    let a = if st.dots_fade == DotsFade::Instant {
        target
    } else {
        ctx.animate_value_with_time(egui::Id::new(("dots_alpha", ctx.viewport_id())), target, 0.3)
    };
    if recent {
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }
    if a <= 0.01 {
        return Some(pill.expand(10.0));
    }
    egui::Area::new(egui::Id::new("tab_dots")).order(egui::Order::Foreground).fixed_pos(pill.min).show(ctx, |ui| {
        let p = ui.painter();
        p.rect_filled(pill.translate(Vec2::new(0.0, 1.0)), CornerRadius::same(11), Color32::from_black_alpha(40).gamma_multiply(a));
        p.rect_filled(pill, CornerRadius::same(11), pal.toolbar.gamma_multiply(a));
        p.rect_stroke(pill, CornerRadius::same(11), Stroke::new(1.0_f32, pal.separator.gamma_multiply(a)), egui::StrokeKind::Inside);
        let mut x = pill.left() + 12.0;
        for (i, tab) in w.tabs.iter().enumerate() {
            let active = i == w.active;
            let dw = if active { active_w } else { dot };
            let r = Rect::from_min_size(Pos2::new(x, center.y - dot / 2.0), Vec2::new(dw, dot));
            let hit = ui.interact(r.expand(5.0), ui.id().with(("dot", i)), Sense::click());
            if hit.hovered() {
                // Name shown instantly (no tooltip delay).
                let g = p.layout_no_wrap(tab.loc.title(), FontId::proportional(12.0), pal.text);
                let lr = Rect::from_center_size(Pos2::new(r.center().x, pill.top() - 16.0), g.size() + Vec2::new(14.0, 6.0));
                p.rect_filled(lr, CornerRadius::same(6), pal.dialog);
                p.rect_stroke(lr, CornerRadius::same(6), Stroke::new(1.0_f32, pal.separator), egui::StrokeKind::Inside);
                p.galley(lr.min + Vec2::new(7.0, 3.0), g, pal.text);
            }
            let color = if active {
                pal.accent
            } else if hit.hovered() {
                pal.text_dim
            } else {
                pal.text_faint
            };
            p.rect_filled(r, CornerRadius::same(4), color.gamma_multiply(a));
            if hit.middle_clicked() {
                cmds.push(TabCmd::Close(i));
            } else if hit.clicked() {
                cmds.push(TabCmd::Select(i));
            }
            x += dw + gap;
        }
    });
    Some(pill.expand(10.0))
}
