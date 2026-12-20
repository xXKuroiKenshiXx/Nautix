//! Content area: Icons, List, Thumbnails, and "This PC" (drives with usage bars).

use crate::app::Shared;
use crate::core::browser::{Action, Browser, Location};
use crate::core::extras;
use crate::core::fsops::{self, Entry};
use crate::core::i18n::{tr, trf};
use crate::core::settings::{IconTheme, SortKey, View};
use crate::core::thumbs;
use crate::core::volumes::{DriveKind, Volume};
use crate::ui::icons::{self, Glyph};
use crate::ui::theme::{bold, Palette};
use crate::ui::widgets::{contain, cover_uv, elide, FULL_UV};
use eframe::egui::{
    self, load::SizedTexture, text::LayoutJob, Align, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2,
};

pub fn content(ui: &mut egui::Ui, b: &mut Browser, s: &mut Shared, actions: &mut Vec<Action>) {
    let pal = s.pal;
    let full = ui.max_rect();
    ui.painter().rect_filled(full, CornerRadius::ZERO, pal.bg);
    // Background is registered first so items (registered later) win the hit-test.
    let bg = ui.interact(full, ui.id().with("content_bg"), Sense::click_and_drag());
    if bg.clicked() && !b.select_mode {
        b.selected.clear();
    }
    b.hit_rects.clear();
    if b.loc == Location::Computer {
        computer(ui, b, s, actions, full);
        return;
    }
    background_menu(&bg, b, s, actions);
    if b.visible.is_empty() {
        let msg = if b.search.is_empty() { tr("This folder is empty") } else { tr("No Results") };
        ui.painter().text(full.center(), Align2::CENTER_CENTER, msg, bold(15.0), pal.text_faint);
        return;
    }
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(full.shrink2(Vec2::new(8.0, 0.0))));
    match s.settings.view {
        View::Icons => grid(&mut ui, b, s, actions, false),
        View::Gallery => grid(&mut ui, b, s, actions, true),
        View::List => list(&mut ui, b, s, actions),
    }
    rubber_band(&ui, &bg, b, &s.pal, full);
}

/// Press on empty space and drag: selects everything the rectangle touches
/// (Ctrl keeps the previous selection; in selection mode it checks items).
fn rubber_band(ui: &egui::Ui, bg: &egui::Response, b: &mut Browser, pal: &Palette, clip: Rect) {
    if bg.drag_started_by(egui::PointerButton::Primary) {
        if let Some(origin) = bg.interact_pointer_pos() {
            b.band = Some((origin, b.selected.clone(), b.marked.clone()));
        }
    }
    let Some((origin, before, marked_before)) = b.band.clone() else { return };
    if !bg.dragged() {
        b.band = None;
        return;
    }
    let Some(pos) = ui.ctx().pointer_latest_pos() else { return };
    let band = Rect::from_two_pos(origin, pos).intersect(clip);
    let keep = ui.input(|i| i.modifiers.ctrl || i.modifiers.command);
    let hits: Vec<usize> = b.hit_rects.iter().filter(|(_, r)| r.intersects(band)).map(|(vi, _)| *vi).collect();
    if b.select_mode {
        let mut marked = marked_before;
        for vi in &hits {
            if let Some(e) = b.entry(*vi) {
                if !marked.contains(&e.path) {
                    marked.push(e.path.clone());
                }
            }
        }
        b.marked = marked;
    } else {
        let mut sel = if keep { before } else { Default::default() };
        sel.extend(hits.iter().copied());
        b.selected = sel;
        b.anchor = hits.last().copied().or(b.anchor);
    }
    let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, ui.id().with("band")));
    p.rect_filled(band, CornerRadius::same(2), pal.accent.gamma_multiply(0.18));
    p.rect_stroke(band, CornerRadius::same(2), Stroke::new(1.0_f32, pal.accent), StrokeKind::Inside);
}

fn background_menu(bg: &egui::Response, b: &Browser, s: &mut Shared, actions: &mut Vec<Action>) {
    let has_clip = s.clipboard.is_some() || crate::core::osclip::has_files();
    let checked = if b.select_mode { b.marked.len() } else { 0 };
    bg.context_menu(|ui| {
        if checked > 0 {
            move_to_menu(ui, s, actions);
            if ui.button(trf("Move {n} item(s) to Trash", &[("n", checked.to_string())])).clicked() {
                actions.push(Action::Trash);
                ui.close_menu();
            }
            if ui.button(tr("Uncheck All")).clicked() {
                actions.push(Action::ClearMarks);
                ui.close_menu();
            }
            ui.separator();
        }
        if ui.button(tr("New Folder")).clicked() {
            actions.push(Action::StartNewFolder);
            ui.close_menu();
        }
        if ui.add_enabled(has_clip, egui::Button::new(tr("Paste Item"))).clicked() {
            actions.push(Action::Paste);
            ui.close_menu();
        }
        ui.separator();
        ui.menu_button(tr("View as"), |ui| {
            for (v, l) in [(View::Icons, "Icons"), (View::List, "List"), (View::Gallery, "Thumbnails")] {
                if ui.radio(s.settings.view == v, tr(l)).clicked() {
                    s.settings.view = v;
                    ui.close_menu();
                }
            }
        });
        ui.menu_button(tr("Sort By"), |ui| {
            for (k, l) in [(SortKey::Name, "Name"), (SortKey::Kind, "Kind"), (SortKey::Modified, "Date Modified"), (SortKey::Size, "Size")]
            {
                if ui.radio(s.settings.sort == k, tr(l)).clicked() {
                    s.settings.sort = k;
                    ui.close_menu();
                }
            }
        });
        ui.checkbox(&mut s.settings.show_hidden, tr("Show Hidden Files"));
        ui.separator();
        if ui.button(tr("Open in Terminal")).clicked() {
            actions.push(Action::OpenTerminal);
            ui.close_menu();
        }
        scripts_menu(ui, actions);
        if ui.button(tr("Properties")).clicked() {
            actions.push(Action::Properties(None));
            ui.close_menu();
        }
        if ui.button(tr("Copy Location")).clicked() {
            if let Some(d) = b.loc.dir() {
                ui.ctx().copy_text(d.display().to_string());
            }
            ui.close_menu();
        }
    });
}

/// "Open With": Windows shows its own dialog (with "Always use this app");
/// Linux lists the apps for the file's type, plus "Set as Default".
fn open_with_menu(ui: &mut egui::Ui, path: &std::path::Path, is_dir: bool, actions: &mut Vec<Action>) {
    if cfg!(windows) {
        if !is_dir && ui.button(tr("Open With…")).clicked() {
            actions.push(Action::OpenWithDialog(path.to_path_buf()));
            ui.close_menu();
        }
        return;
    }
    ui.menu_button(tr("Open With"), |ui| {
        let (mime, apps) = extras::apps_for(path);
        if apps.is_empty() {
            ui.label(tr("No apps found"));
            return;
        }
        for app in &apps {
            let label = if app.is_default { format!("{} ✓", app.name) } else { app.name.clone() };
            if ui.button(label).clicked() {
                actions.push(Action::OpenWithApp(app.clone()));
                ui.close_menu();
            }
        }
        ui.separator();
        ui.menu_button(tr("Set as Default"), |ui| {
            for app in &apps {
                if ui.radio(app.is_default, &app.name).clicked() {
                    actions.push(Action::SetDefaultApp(app.clone(), mime.clone()));
                    ui.close_menu();
                }
            }
        });
    });
}

fn menu_item(actions: &mut Vec<Action>, ui: &mut egui::Ui, enabled: bool, label: &'static str, a: Action) {
    if ui.add_enabled(enabled, egui::Button::new(tr(label))).clicked() {
        actions.push(a);
        ui.close_menu();
    }
}

/// "Scripts": the user's scripts folder (Nautilus-compatible on Linux).
fn scripts_menu(ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    ui.menu_button(tr("Scripts"), |ui| {
        for (name, path) in extras::scripts() {
            if ui.button(name).clicked() {
                actions.push(Action::RunScript(path));
                ui.close_menu();
            }
        }
        ui.separator();
        if ui.button(tr("Open Scripts Folder")).clicked() {
            actions.push(Action::OpenScriptsFolder);
            ui.close_menu();
        }
    });
}

/// "Move to" submenu: favorites, drives, or a new folder here.
fn move_to_menu(ui: &mut egui::Ui, s: &Shared, actions: &mut Vec<Action>) {
    ui.menu_button(tr("Move to"), |ui| {
        for place in &s.favorites {
            if let Location::Dir(dir) = &place.loc {
                if ui.button(&place.label).clicked() {
                    actions.push(Action::MoveTargetsTo(dir.clone()));
                    ui.close_menu();
                }
            }
        }
        ui.separator();
        if ui.button(tr("New Folder with Items")).clicked() {
            actions.push(Action::MoveToNewFolder);
            ui.close_menu();
        }
        if ui.button(tr("Choose Folder…")).clicked() {
            actions.push(Action::ChooseFolder);
            ui.close_menu();
        }
    });
}

/// Drag source: starts dragging the checked items, the selection, or this item.
fn drag_source(resp: &egui::Response, vi: usize, e: &Entry, b: &mut Browser, s: &mut Shared) {
    if !resp.drag_started() || s.drag.is_some() {
        return;
    }
    let paths = if b.select_mode && b.is_marked(&e.path) {
        b.marked.clone()
    } else {
        if !b.selected.contains(&vi) {
            b.click_item(vi, false, false);
        }
        b.selected_paths()
    };
    s.drag = Some(paths);
    s.drag_started_at = Some(std::time::Instant::now());
    s.drag_needs_capture = true;
}

/// Selection-mode check badge (blue circle with a tick, or an empty ring).
fn check_badge(p: &egui::Painter, pal: &Palette, c: Pos2, checked: bool) {
    if checked {
        p.circle_filled(c, 9.0, pal.accent);
        p.circle_stroke(c, 9.0, Stroke::new(1.5_f32, Color32::WHITE));
        icons::glyph_scaled(p, c, Glyph::Tick, Color32::WHITE, 0.6);
    } else {
        p.circle_filled(c, 9.0, Color32::from_black_alpha(60));
        p.circle_stroke(c, 9.0, Stroke::new(1.5_f32, Color32::WHITE));
    }
}

/// Click / double-click / context menu for one file item.
fn item_response(ui: &egui::Ui, resp: &egui::Response, vi: usize, b: &mut Browser, s: &Shared, actions: &mut Vec<Action>) {
    let mods = ui.input(|i| i.modifiers);
    if b.select_mode {
        // Selection mode: a click checks/unchecks; a double click still opens (and undoes the first click's toggle).
        if let Some(path) = b.entry(vi).map(|e| e.path.clone()) {
            if resp.double_clicked() {
                actions.push(Action::ToggleMark(path));
                actions.push(Action::Open(vi));
            } else if resp.clicked() {
                actions.push(Action::ToggleMark(path));
            }
        }
    } else if resp.double_clicked() {
        actions.push(Action::Open(vi));
    } else if resp.clicked() {
        b.click_item(vi, mods.command || mods.ctrl, mods.shift);
        if s.settings.single_click_open && !mods.any() {
            actions.push(Action::Open(vi));
        }
    }
    if resp.secondary_clicked() && !b.selected.contains(&vi) {
        b.click_item(vi, false, false);
    }
    let one = b.selected.len() == 1 && !(b.select_mode && !b.marked.is_empty());
    let is_dir = b.entry(vi).is_some_and(|e| e.is_dir);
    if resp.middle_clicked() && is_dir {
        actions.push(Action::OpenInNewTab(vi));
    }
    let has_clip = s.clipboard.is_some() || crate::core::osclip::has_files();
    resp.context_menu(|ui| {
        move_to_menu(ui, s, actions);
        menu_item(actions, ui, true, "Open", Action::Open(vi));
        if is_dir {
            menu_item(actions, ui, true, "Open in New Tab", Action::OpenInNewTab(vi));
        }
        menu_item(actions, ui, true, "Quick Look", Action::Preview(vi));
        if let Some(path) = b.entry(vi).map(|e| e.path.clone()) {
            open_with_menu(ui, &path, is_dir, actions);
            if is_dir {
                menu_item(actions, ui, true, "Open in Terminal", Action::OpenTerminalAt(path.clone()));
            } else if crate::core::extras::is_runnable(&path) {
                menu_item(actions, ui, true, "Run", Action::Run(path.clone()));
                menu_item(actions, ui, true, "Run in Terminal", Action::RunInTerminal(path.clone()));
            }
            ui.separator();
            menu_item(actions, ui, true, "Compress", Action::Compress);
            if extras::is_archive(&path) {
                if let Some(dir) = b.loc.dir() {
                    menu_item(actions, ui, true, "Extract Here", Action::ExtractTo { paths: b.selected_paths(), dest: dir.to_path_buf() });
                }
            }
            if let Some(dir) = b.loc.dir() {
                menu_item(actions, ui, true, "Make Link", Action::MakeLinks { paths: b.selected_paths(), dest: dir.to_path_buf() });
            }
            scripts_menu(ui, actions);
        }
        ui.separator();
        menu_item(actions, ui, true, "Move to Trash", Action::Trash);
        ui.separator();
        menu_item(actions, ui, one, "Rename", Action::StartRename);
        menu_item(actions, ui, true, "Cut", Action::Copy(true));
        menu_item(actions, ui, true, "Copy", Action::Copy(false));
        menu_item(actions, ui, has_clip, "Paste Item", Action::Paste);
        ui.separator();
        menu_item(actions, ui, true, "Properties", Action::Properties(Some(vi)));
        ui.separator();
        if ui.button(tr("Copy as Pathname")).clicked() {
            let text = b.selected_paths().iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("\n");
            ui.ctx().copy_text(text);
            ui.close_menu();
        }
    });
}

fn thumb(ctx: &egui::Context, e: &Entry, s: &mut Shared) -> Option<(egui::TextureId, Vec2)> {
    (s.settings.thumbnails && !e.is_dir && thumbs::is_image(&e.ext)).then(|| s.thumbs.get(ctx, &e.path)).flatten()
}

fn shown_name(e: &Entry, show_ext: bool) -> String {
    // Executables always show their extension, so "invoice.pdf.exe" can't pose as a PDF.
    if show_ext || e.is_dir || fsops::is_executable(&e.ext) {
        return e.label.clone();
    }
    match e.label.rfind('.') {
        Some(i) if i > 0 => e.label[..i].to_string(),
        _ => e.label.clone(),
    }
}

/// Draws an item's icon from the selected icon theme, falling back to the built-in
/// icons while a system icon is still loading (or on platforms without one).
pub fn item_icon(ctx: &egui::Context, p: &egui::Painter, rect: Rect, e: &Entry, s: &mut Shared, emblem: Option<Glyph>) {
    let dim = is_cut(s, e);
    if s.settings.icon_theme == IconTheme::System {
        if let Some(id) = s.sysicons.get(ctx, &e.path, e.is_dir, &e.ext, emblem.is_some(), rect.width() > 40.0) {
            let tint = if dim || e.hidden { Color32::from_white_alpha(128) } else { Color32::WHITE };
            p.image(id, rect, FULL_UV, tint);
            return;
        }
    }
    icons::file_icon(p, rect, e, &s.pal, dim, emblem);
}

fn is_cut(s: &Shared, e: &Entry) -> bool {
    matches!(&s.clipboard, Some((v, true)) if v.contains(&e.path))
}

// ------------------------------------------------------------------ icons / thumbnails

fn grid(ui: &mut egui::Ui, b: &mut Browser, s: &mut Shared, actions: &mut Vec<Action>, gallery: bool) {
    let pal = s.pal;
    let icon = if gallery { s.settings.thumb_size } else { s.settings.icon_size };
    let (tw, th) = if gallery { (icon + 24.0, icon + 58.0) } else { (icon + 52.0, icon + 50.0) };
    let width = ui.available_width() - 14.0;
    let cols = ((width / tw).floor() as usize).max(1);
    b.cols = cols;
    let tile_w = width / cols as f32;
    let rows = b.visible.len().div_ceil(cols);
    let mut sa = egui::ScrollArea::vertical().auto_shrink([false, false]).drag_to_scroll(false);
    if let Some(vi) = b.scroll_to.take() {
        sa = sa.vertical_scroll_offset(((vi / cols) as f32 * th - th).max(0.0));
    }
    let ctx = ui.ctx().clone();
    sa.show_rows(ui, th, rows, |ui, range| {
        for row in range {
            let (row_rect, _) = ui.allocate_exact_size(Vec2::new(width, th), Sense::hover());
            for c in 0..cols {
                let vi = row * cols + c;
                let Some(e) = b.entry(vi).cloned() else { break };
                let r =
                    Rect::from_min_size(Pos2::new(row_rect.left() + c as f32 * tile_w, row_rect.top()), Vec2::new(tile_w, th)).shrink(3.0);
                let resp = ui.interact(r, ui.id().with(("tile", vi)), Sense::click_and_drag());
                drag_source(&resp, vi, &e, b, s);
                let marked = b.select_mode && b.is_marked(&e.path);
                let sel = if b.select_mode { marked } else { b.selected.contains(&vi) };
                let tex = thumb(&ctx, &e, s);
                let emblem = s.emblems.get(&e.path).copied();
                let p = ui.painter().clone();
                // Checked items grow slightly (zoom in) and shrink back when unchecked.
                let grow = ui.ctx().animate_bool_with_time(ui.id().with(("grow", &e.path)), marked, 0.14);
                let icon_rect =
                    Rect::from_center_size(Pos2::new(r.center().x, r.top() + 8.0 + icon / 2.0), Vec2::splat(icon * (1.0 + 0.07 * grow)));
                s.item_rects.insert(e.path.clone(), (icon_rect, e.clone()));
                b.hit_rects.push((
                    vi,
                    icon_rect.union(Rect::from_min_max(
                        Pos2::new(r.left(), icon_rect.bottom()),
                        Pos2::new(r.right(), icon_rect.bottom() + 30.0),
                    )),
                ));
                if e.is_dir {
                    crate::ui::chrome::file_drop_target(ui, r, &e.path, s.drag.as_deref(), &mut s.drop_target, &pal);
                }
                if gallery {
                    p.rect_filled(icon_rect, CornerRadius::same(10), pal.card);
                    match tex {
                        Some((id, size)) if size.x >= icon * 0.75 || size.y >= icon * 0.75 => {
                            egui::Image::new(SizedTexture::new(id, size))
                                .uv(cover_uv(size, icon_rect.size()))
                                .corner_radius(CornerRadius::same(10))
                                .paint_at(ui, icon_rect);
                        }
                        Some((id, size)) => {
                            // Small images: at most 2x native size, never a blurry stretch.
                            let fit = contain(size, icon_rect.size() * 0.7).min(size * 2.0);
                            p.image(id, Rect::from_center_size(icon_rect.center(), fit), FULL_UV, Color32::WHITE);
                        }
                        None => item_icon(&ctx, &p, Rect::from_center_size(icon_rect.center(), icon_rect.size() * 0.62), &e, s, emblem),
                    }
                    if sel {
                        p.rect_stroke(icon_rect.expand(2.0), CornerRadius::same(12), Stroke::new(3.0_f32, pal.accent), StrokeKind::Outside);
                    } else if resp.hovered() {
                        p.rect_stroke(
                            icon_rect.expand(1.0),
                            CornerRadius::same(11),
                            Stroke::new(1.5_f32, pal.text_faint),
                            StrokeKind::Outside,
                        );
                    }
                } else {
                    if sel || resp.hovered() {
                        p.rect_filled(icon_rect.expand(5.0), CornerRadius::same(7), if sel { pal.icon_sel } else { pal.hover });
                    }
                    if let Some((id, size)) = tex {
                        let ir = Rect::from_center_size(icon_rect.center(), contain(size, icon_rect.size()).min(size * 2.0));
                        p.rect_filled(ir.expand(2.0).translate(Vec2::new(0.0, 1.0)), CornerRadius::same(3), Color32::from_black_alpha(40));
                        p.rect_filled(ir.expand(2.0), CornerRadius::same(3), Color32::WHITE);
                        p.image(id, ir, FULL_UV, Color32::WHITE);
                    } else {
                        item_icon(&ctx, &p, icon_rect, &e, s, emblem);
                    }
                }
                if b.select_mode {
                    check_badge(&p, &pal, icon_rect.left_top() + Vec2::new(8.0, 8.0), marked);
                }
                label_under(
                    ui,
                    &p,
                    &pal,
                    r,
                    icon_rect,
                    &shown_name(&e, s.settings.show_extensions),
                    sel,
                    if gallery { 1 } else { 2 },
                    gallery.then(|| if e.is_dir { tr("Folder").to_string() } else { fsops::human_size(e.size) }),
                );
                item_response(ui, &resp, vi, b, s, actions);
            }
        }
    });
}

/// Finder-style name label: wraps to `rows`, accent pill when selected, optional subtitle.
#[allow(clippy::too_many_arguments)]
fn label_under(
    ui: &egui::Ui,
    p: &egui::Painter,
    pal: &Palette,
    r: Rect,
    icon_rect: Rect,
    name: &str,
    sel: bool,
    rows: usize,
    sub: Option<String>,
) {
    let mut job =
        LayoutJob::simple(name.to_string(), FontId::proportional(12.5), if sel { Color32::WHITE } else { pal.text }, r.width() - 10.0);
    job.wrap.max_rows = rows;
    job.wrap.break_anywhere = true;
    job.halign = Align::Center;
    let galley = ui.fonts(|f| f.layout_job(job));
    let pos = Pos2::new(r.center().x, icon_rect.bottom() + 9.0);
    if sel {
        let tr = Rect::from_center_size(Pos2::new(r.center().x, pos.y + galley.size().y / 2.0), galley.size() + Vec2::new(10.0, 3.0));
        p.rect_filled(tr, CornerRadius::same(4), pal.accent);
    }
    let gh = galley.size().y;
    p.galley(pos, galley, pal.text);
    if let Some(sub) = sub {
        p.text(Pos2::new(r.center().x, pos.y + gh + 9.0), Align2::CENTER_CENTER, sub, FontId::proportional(11.0), pal.text_dim);
    }
}

// ------------------------------------------------------------------ list

fn list(ui: &mut egui::Ui, b: &mut Browser, s: &mut Shared, actions: &mut Vec<Action>) {
    let pal = s.pal;
    let row_h = s.settings.list_row;
    let width = ui.available_width() - 14.0;
    b.cols = 1;
    let (date_w, size_w, kind_w) = (170.0, 90.0, 150.0);
    let name_w = (width - date_w - size_w - kind_w).max(160.0);
    let cols = [
        (SortKey::Name, "Name", 0.0, name_w),
        (SortKey::Modified, "Date Modified", name_w, date_w),
        (SortKey::Size, "Size", name_w + date_w, size_w),
        (SortKey::Kind, "Kind", name_w + date_w + size_w, kind_w),
    ];
    let (hr, _) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::hover());
    for (i, (key, label, x, w)) in cols.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(hr.left() + x, hr.top()), Vec2::new(*w, hr.height()));
        let resp = ui.interact(r, ui.id().with(("hdr", i)), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(r.shrink(2.0), CornerRadius::same(4), pal.hover);
        }
        let active = s.settings.sort == *key;
        let (tx, align) = if *key == SortKey::Size {
            (r.right() - 22.0, Align2::RIGHT_CENTER)
        } else {
            (r.left() + if i == 0 { 30.0 } else { 8.0 }, Align2::LEFT_CENTER)
        };
        ui.painter().text(Pos2::new(tx, r.center().y), align, tr(label), bold(11.5), if active { pal.text } else { pal.text_dim });
        if active {
            let (ax, cy, d) = (r.right() - 12.0, r.center().y, if s.settings.sort_desc { 1.0 } else { -1.0 });
            ui.painter().add(egui::Shape::line(
                vec![Pos2::new(ax - 3.5, cy - d * 2.0), Pos2::new(ax, cy + d * 2.0), Pos2::new(ax + 3.5, cy - d * 2.0)],
                Stroke::new(1.4_f32, pal.text_dim),
            ));
        }
        if i > 0 {
            ui.painter().line_segment(
                [Pos2::new(r.left(), r.top() + 6.0), Pos2::new(r.left(), r.bottom() - 6.0)],
                Stroke::new(1.0_f32, pal.separator),
            );
        }
        if resp.clicked() {
            if active {
                s.settings.sort_desc = !s.settings.sort_desc;
            } else {
                s.settings.sort = *key;
                s.settings.sort_desc = false;
            }
        }
    }
    ui.painter().line_segment([hr.left_bottom(), hr.right_bottom()], Stroke::new(1.0_f32, pal.separator));

    let mut sa = egui::ScrollArea::vertical().auto_shrink([false, false]).drag_to_scroll(false);
    if let Some(vi) = b.scroll_to.take() {
        sa = sa.vertical_scroll_offset((vi as f32 * row_h - row_h * 3.0).max(0.0));
    }
    let ctx = ui.ctx().clone();
    let f = FontId::proportional(13.0);
    sa.show_rows(ui, row_h, b.visible.len(), |ui, range| {
        for vi in range {
            let Some(e) = b.entry(vi).cloned() else { break };
            let (r, resp) = ui.allocate_exact_size(Vec2::new(width, row_h), Sense::click_and_drag());
            drag_source(&resp, vi, &e, b, s);
            let marked = b.select_mode && b.is_marked(&e.path);
            let sel = if b.select_mode { marked } else { b.selected.contains(&vi) };
            if e.is_dir {
                crate::ui::chrome::file_drop_target(ui, r, &e.path, s.drag.as_deref(), &mut s.drop_target, &pal);
            }
            let p = ui.painter().clone();
            if sel {
                p.rect_filled(r, CornerRadius::same(5), pal.accent);
            } else {
                if vi % 2 == 1 {
                    p.rect_filled(r, CornerRadius::same(5), pal.stripe);
                }
                if resp.hovered() {
                    p.rect_filled(r, CornerRadius::same(5), pal.hover);
                }
            }
            let (fg, dim) = if sel { (Color32::WHITE, Color32::from_white_alpha(215)) } else { (pal.text, pal.text_dim) };
            let icon = Rect::from_center_size(Pos2::new(r.left() + 16.0, r.center().y), Vec2::splat((row_h - 6.0).min(22.0)));
            s.item_rects.insert(e.path.clone(), (icon, e.clone()));
            b.hit_rects.push((vi, r));
            match thumb(&ctx, &e, s) {
                Some((id, size)) => {
                    p.image(id, Rect::from_center_size(icon.center(), contain(size, icon.size())), FULL_UV, Color32::WHITE);
                }
                None => item_icon(&ctx, &p, icon, &e, s, None),
            }
            let cy = r.center().y;
            if b.select_mode {
                check_badge(&p, &pal, Pos2::new(r.left() + name_w - 16.0, cy), marked);
            }
            p.text(
                Pos2::new(r.left() + 30.0, cy),
                Align2::LEFT_CENTER,
                elide(ui, &shown_name(&e, s.settings.show_extensions), name_w - 40.0, &f),
                f.clone(),
                fg,
            );
            p.text(
                Pos2::new(r.left() + name_w + 8.0, cy),
                Align2::LEFT_CENTER,
                e.modified.map(fsops::format_time).unwrap_or_default(),
                f.clone(),
                dim,
            );
            let size = if e.is_dir { "--".to_string() } else { fsops::human_size(e.size) };
            p.text(Pos2::new(r.left() + name_w + date_w + size_w - 22.0, cy), Align2::RIGHT_CENTER, size, f.clone(), dim);
            p.text(
                Pos2::new(r.left() + name_w + date_w + size_w + 8.0, cy),
                Align2::LEFT_CENTER,
                elide(ui, &fsops::kind(&e), kind_w - 12.0, &f),
                f.clone(),
                dim,
            );
            item_response(ui, &resp, vi, b, s, actions);
        }
    });
}

// ------------------------------------------------------------------ This PC

fn usage_color(frac: f32) -> Color32 {
    if frac >= 0.9 {
        Color32::from_rgb(255, 59, 48) // red: almost full
    } else if frac >= 0.75 {
        Color32::from_rgb(255, 159, 10) // orange: getting full
    } else {
        Color32::from_rgb(52, 199, 89) // green: healthy
    }
}

fn computer(ui: &mut egui::Ui, b: &mut Browser, s: &mut Shared, actions: &mut Vec<Action>, full: Rect) {
    let pal = s.pal;
    let single = s.settings.single_click_open;
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(full.shrink2(Vec2::new(22.0, 14.0))));
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(&mut child, |ui| {
        let width = ui.available_width();
        // Folders
        heading(ui, &pal, tr("Folders"));
        let folders: Vec<_> = s.favorites.iter().skip(1).map(|p| (p.label.clone(), p.loc.clone(), p.glyph)).collect();
        let tile = Vec2::new(96.0, 92.0);
        let per_row = ((width / tile.x).floor() as usize).max(1);
        for chunk in folders.chunks(per_row) {
            let (row, _) = ui.allocate_exact_size(Vec2::new(width, tile.y), Sense::hover());
            for (i, (label, loc, glyph)) in chunk.iter().enumerate() {
                let r = Rect::from_min_size(row.min + Vec2::new(i as f32 * tile.x, 0.0), tile).shrink(3.0);
                let resp = ui.interact(r, ui.id().with(("pcf", label)), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(r, CornerRadius::same(8), pal.hover);
                }
                let icon_r = Rect::from_center_size(Pos2::new(r.center().x, r.top() + 32.0), Vec2::splat(52.0));
                let sys = match (s.settings.icon_theme, loc) {
                    (IconTheme::System, Location::Dir(path)) => s.sysicons.get(ui.ctx(), path, true, "", true, true),
                    _ => None,
                };
                match sys {
                    Some(id) => {
                        ui.painter().image(id, icon_r, FULL_UV, Color32::WHITE);
                    }
                    None => icons::folder(ui.painter(), icon_r, 1.0, Some(*glyph)),
                }
                ui.painter().text(
                    Pos2::new(r.center().x, r.bottom() - 14.0),
                    Align2::CENTER_CENTER,
                    elide(ui, label, r.width() - 6.0, &FontId::proportional(12.5)),
                    FontId::proportional(12.5),
                    pal.text,
                );
                if resp.double_clicked() || (single && resp.clicked()) {
                    actions.push(Action::Navigate(loc.clone()));
                }
            }
        }
        ui.add_space(14.0);

        // Devices and drives (Windows "This PC" style)
        heading(ui, &pal, tr("Devices and drives"));
        let tile = Vec2::new(290.0, 74.0);
        let per_row = ((width / tile.x).floor() as usize).max(1);
        let vols: Vec<Volume> = b.volumes.clone();
        for (ci, chunk) in vols.chunks(per_row).enumerate() {
            let (row, _) = ui.allocate_exact_size(Vec2::new(width, tile.y), Sense::hover());
            for (i, v) in chunk.iter().enumerate() {
                let idx = ci * per_row + i;
                let r = Rect::from_min_size(row.min + Vec2::new(i as f32 * tile.x, 0.0), tile).shrink(4.0);
                let resp = ui.interact(r, ui.id().with(("vol", idx)), Sense::click());
                let sys =
                    (s.settings.icon_theme == IconTheme::System).then(|| s.sysicons.get(ui.ctx(), &v.root, true, "", true, true)).flatten();
                drive_tile(ui, &pal, r, v, resp.hovered(), b.volumes_loading(), sys);
                if resp.double_clicked() || (single && resp.clicked()) {
                    actions.push(Action::OpenVolume(idx));
                }
                resp.context_menu(|ui| {
                    if ui.button(tr("Open")).clicked() {
                        actions.push(Action::OpenVolume(idx));
                        ui.close_menu();
                    }
                    if ui.button(tr("Properties")).clicked() {
                        actions.push(Action::PropertiesOf(v.root.clone()));
                        ui.close_menu();
                    }
                    if ui.button(tr("Copy as Pathname")).clicked() {
                        ui.ctx().copy_text(v.root.display().to_string());
                        ui.close_menu();
                    }
                });
            }
        }
    });
}

fn heading(ui: &mut egui::Ui, pal: &Palette, text: &str) {
    ui.label(egui::RichText::new(text).font(bold(13.0)).color(pal.text_dim));
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().line_segment([r.left_center(), r.right_center()], Stroke::new(1.0_f32, pal.separator));
    ui.add_space(6.0);
}

fn drive_tile(ui: &egui::Ui, pal: &Palette, r: Rect, v: &Volume, hovered: bool, loading: bool, sys_icon: Option<egui::TextureId>) {
    let p = ui.painter();
    if hovered {
        p.rect_filled(r, CornerRadius::same(8), pal.hover);
    }
    let icon_r = Rect::from_center_size(Pos2::new(r.left() + 30.0, r.center().y), Vec2::splat(46.0));
    match sys_icon {
        Some(id) => {
            p.image(id, icon_r, FULL_UV, Color32::WHITE);
        }
        None => icons::disk(p, icon_r, v.system, v.kind == DriveKind::Removable),
    }
    let x = r.left() + 62.0;
    let text_w = r.right() - x - 8.0;
    p.text(Pos2::new(x, r.top() + 16.0), Align2::LEFT_CENTER, elide(ui, &v.name, text_w, &bold(13.0)), bold(13.0), pal.text);
    if v.total > 0 {
        let frac = v.used_fraction();
        let bar = Rect::from_min_size(Pos2::new(x, r.top() + 31.0), Vec2::new(text_w, 7.0));
        p.rect_filled(bar, CornerRadius::same(4), pal.field);
        p.rect_filled(
            Rect::from_min_size(bar.min, Vec2::new((bar.width() * frac).max(4.0), bar.height())),
            CornerRadius::same(4),
            usage_color(frac),
        );
        let label = trf("{free} free of {total}", &[("free", fsops::human_size(v.free)), ("total", fsops::human_size(v.total))]);
        p.text(Pos2::new(x, r.top() + 52.0), Align2::LEFT_CENTER, label, FontId::proportional(11.5), pal.text_dim);
    } else {
        let note = if loading { tr("Reading…") } else { tr("No media") };
        p.text(Pos2::new(x, r.top() + 38.0), Align2::LEFT_CENTER, note, FontId::proportional(11.5), pal.text_dim);
    }
}
