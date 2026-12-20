//! Modal dialogs and transient notifications.

use crate::app::Shared;
use crate::core::browser::{Action, Browser, Dialog, PropsView};
use crate::core::fsops;
use crate::core::fsops::Entry;
use crate::core::i18n::{tr, trf};
use crate::core::thumbs;
use crate::ui::theme::{bold, Palette};
use crate::ui::views::item_icon;
use crate::ui::widgets::{contain, pill_button, FULL_UV};
use eframe::egui::{self, load::SizedTexture, Align, Align2, Color32, CornerRadius, FontId, Key, Pos2, Rect, Sense, Vec2};
use std::time::Duration;

/// Lazily creates the app logo texture (shared by About and Settings).
pub fn logo(ctx: &egui::Context, s: &mut Shared) -> egui::TextureId {
    s.logo
        .get_or_insert_with(|| {
            let img = egui::ColorImage::from_rgba_unmultiplied([128, 128], &crate::logo::logo_rgba(128));
            ctx.load_texture("logo", img, egui::TextureOptions::LINEAR)
        })
        .id()
}

pub fn show(ctx: &egui::Context, b: &mut Browser, s: &mut Shared, actions: &mut Vec<Action>) {
    if b.dialog.is_none() {
        return;
    }
    let pal = s.pal;
    let logo_id = matches!(b.dialog, Some(Dialog::About)).then(|| logo(ctx, s));
    let focus = std::mem::take(&mut b.dialog_focus);
    let mut close = false;

    egui::Area::new(egui::Id::new("dim")).order(egui::Order::Middle).fixed_pos(Pos2::ZERO).show(ctx, |ui| {
        let r = ctx.screen_rect();
        ui.painter().rect_filled(r, CornerRadius::same(s.settings.corner_radius as u8), Color32::from_black_alpha(60));
        ui.allocate_rect(r, Sense::click());
    });
    let Some(dialog) = &mut b.dialog else { return };
    egui::Window::new("dialog")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .frame(
            egui::Frame::window(&ctx.style()).fill(pal.dialog).corner_radius(CornerRadius::same(14)).inner_margin(egui::Margin::same(20)),
        )
        .show(ctx, |ui| {
            ui.set_width(match dialog {
                Dialog::Properties(_) => 400.0,
                Dialog::Preview(_) => 540.0,
                Dialog::PickFolder(_) => 420.0,
                _ => 320.0,
            });
            let esc = ui.input(|i| i.key_pressed(Key::Escape));
            match dialog {
                Dialog::About => {
                    ui.vertical_centered(|ui| {
                        if let Some(id) = logo_id {
                            ui.add(egui::Image::new(SizedTexture::new(id, Vec2::splat(96.0))));
                        }
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new("Nautix").font(bold(20.0)));
                        ui.label(egui::RichText::new(format!("{} {}", tr("Version"), env!("CARGO_PKG_VERSION"))).color(pal.text_dim));
                        ui.add_space(6.0);
                        ui.label(tr("A fast, lightweight Finder-style file manager for Windows and Linux."));
                        ui.add_space(12.0);
                        close = pill_button(ui, &pal, "OK", true).clicked() || esc;
                    });
                }
                Dialog::ConfirmRun(path) => {
                    let name = fsops::display_name(path);
                    ui.label(egui::RichText::new(trf("Open “{name}”?", &[("name", name)])).font(bold(15.0)));
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(tr("This file is a program or script. Only open it if you trust where it came from."))
                            .color(pal.text_dim),
                    );
                    ui.add_space(14.0);
                    ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 30.0), egui::Layout::right_to_left(Align::Center), |ui| {
                        if pill_button(ui, &pal, tr("Open"), false).clicked() {
                            actions.push(Action::Run(path.clone()));
                            close = true;
                        }
                        if crate::core::extras::is_runnable(path) && pill_button(ui, &pal, tr("Run in Terminal"), true).clicked() {
                            actions.push(Action::RunInTerminal(path.clone()));
                            close = true;
                        }
                        if pill_button(ui, &pal, tr("Cancel"), true).clicked() || esc {
                            close = true;
                        }
                    });
                }
                Dialog::NewFolder(_) | Dialog::Rename(..) => {
                    close = name_dialog(ui, &pal, dialog, focus, esc, actions);
                }
                Dialog::Properties(view) => close = properties(ui, &pal, view, s, actions) || esc,
                Dialog::PickFolder(dir) => close = pick_folder(ui, &pal, dir, s, actions) || esc,
                Dialog::Preview(path) => {
                    let space = ui.input(|i| i.key_pressed(Key::Space));
                    close = preview(ui, &pal, path, s, actions) || esc || space;
                }
            }
        });
    if close {
        b.dialog = None;
    }
}

/// New Folder / Rename. Returns true when the dialog should close.
fn name_dialog(
    ui: &mut egui::Ui,
    pal: &crate::ui::theme::Palette,
    dialog: &mut Dialog,
    focus: bool,
    esc: bool,
    actions: &mut Vec<Action>,
) -> bool {
    let is_new = matches!(dialog, Dialog::NewFolder(_));
    let rename_from = if let Dialog::Rename(p, _) = dialog { Some(p.clone()) } else { None };
    let (Dialog::NewFolder(name) | Dialog::Rename(_, name)) = dialog else { return true };
    ui.label(egui::RichText::new(if is_new { tr("New Folder") } else { tr("Rename") }).font(bold(15.0)));
    ui.add_space(10.0);
    let resp = ui.add(egui::TextEdit::singleline(name).desired_width(f32::INFINITY).margin(egui::Margin::symmetric(8, 6)).char_limit(255));
    if focus {
        resp.request_focus();
        if let Some(mut st) = egui::TextEdit::load_state(ui.ctx(), resp.id) {
            // Select the stem (without extension) like Finder does.
            let stem = match name.rfind('.') {
                Some(i) if i > 0 && !is_new => name[..i].chars().count(),
                _ => name.chars().count(),
            };
            st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(stem))));
            st.store(ui.ctx(), resp.id);
        }
    }
    let trimmed = name.trim().to_string();
    let invalid = fsops::validate_name(&trimmed);
    if let (Some(msg), false) = (invalid, trimmed.is_empty()) {
        ui.add_space(4.0);
        ui.label(egui::RichText::new(msg).color(pal.error).size(12.0));
    }
    ui.add_space(14.0);
    let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    let mut ok = false;
    let mut cancel = esc;
    ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 30.0), egui::Layout::right_to_left(Align::Center), |ui| {
        ok = pill_button(ui, pal, if is_new { tr("Create") } else { tr("Rename") }, invalid.is_none()).clicked();
        cancel |= pill_button(ui, pal, tr("Cancel"), false).clicked();
    });
    if (ok || enter) && invalid.is_none() {
        // The dialog stays open until the browser reports success (it closes it).
        actions.push(match rename_from {
            Some(from) => Action::Rename(from, trimmed),
            None => Action::CreateFolder(trimmed),
        });
    }
    cancel
}

pub fn toast(ctx: &egui::Context, b: &mut Browser, content: Rect) {
    let Some((msg, t)) = &b.toast else { return };
    let age = t.elapsed();
    if age > Duration::from_secs(4) {
        b.toast = None;
        return;
    }
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("toast")));
    let g = painter.layout(msg.clone(), FontId::proportional(13.0), Color32::WHITE, 520.0);
    let r = Rect::from_center_size(Pos2::new(content.center().x, content.bottom() - 40.0), g.size() + Vec2::new(28.0, 16.0));
    painter.rect_filled(r, CornerRadius::same(10), Color32::from_rgba_unmultiplied(40, 40, 44, 235));
    painter.galley(r.min + Vec2::new(14.0, 8.0), g, Color32::WHITE);
    ctx.request_repaint_after(Duration::from_secs(4) - age);
}

/// Builds a display entry for drawing an icon of `path`.
fn entry_for(path: &std::path::Path, is_dir: bool, ext: &str, size: u64) -> Entry {
    let label = fsops::display_name(path);
    Entry {
        lower: label.to_lowercase(),
        label,
        path: path.to_path_buf(),
        is_dir,
        size,
        modified: None,
        hidden: false,
        ext: ext.to_string(),
    }
}

fn info_row(ui: &mut egui::Ui, pal: &Palette, label: &str, value: &str) {
    ui.label(egui::RichText::new(label).color(pal.text_dim));
    ui.add(egui::Label::new(value).wrap());
    ui.end_row();
}

/// "Get Info" dialog. Returns true when it should close.
fn properties(ui: &mut egui::Ui, pal: &Palette, view: &mut PropsView, s: &mut Shared, actions: &mut Vec<Action>) -> bool {
    let info = &view.info;
    if let Some(scan) = &mut view.scan {
        if scan.poll() {
            ui.ctx().request_repaint_after(Duration::from_millis(150));
        }
    }
    let ctx = ui.ctx().clone();
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(64.0), Sense::hover());
        let e = entry_for(&info.path, info.is_dir, &info.ext, info.size);
        item_icon(&ctx, ui.painter(), r, &e, s, None);
        ui.vertical(|ui| {
            ui.add_space(8.0);
            ui.add(egui::Label::new(egui::RichText::new(&info.name).font(bold(16.0))).wrap());
            ui.label(egui::RichText::new(&info.kind).color(pal.text_dim));
        });
    });
    ui.add_space(10.0);
    ui.separator();
    ui.add_space(6.0);
    let size_text = |bytes: u64| trf("{size} ({bytes} bytes)", &[("size", fsops::human_size(bytes)), ("bytes", group_digits(bytes))]);
    egui::Grid::new("props").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
        info_row(ui, pal, tr("Kind"), &info.kind);
        match &view.scan {
            Some(scan) => {
                let mut size = size_text(scan.stats.bytes);
                if !scan.done {
                    size = format!("{size}  ·  {}", tr("Calculating…"));
                }
                info_row(ui, pal, tr("Size"), &size);
                let files = scan.stats.files.to_string();
                let folders = scan.stats.folders.to_string();
                info_row(ui, pal, tr("Contains"), &trf("{files} file(s), {folders} folder(s)", &[("files", files), ("folders", folders)]));
            }
            None => info_row(ui, pal, tr("Size"), &size_text(info.size)),
        }
        let location = info.path.parent().map(|p| p.display().to_string()).unwrap_or_default();
        info_row(ui, pal, tr("Location"), &location);
        for (label, t) in [("Created", info.created), ("Modified", info.modified), ("Accessed", info.accessed)] {
            if let Some(t) = t {
                info_row(ui, pal, tr(label), &fsops::format_datetime(t));
            }
        }
        let mut attrs = Vec::new();
        if info.readonly {
            attrs.push(tr("Read-only"));
        }
        if info.hidden {
            attrs.push(tr("Hidden"));
        }
        if attrs.is_empty() {
            attrs.push(tr("Normal"));
        }
        info_row(ui, pal, tr("Attributes"), &attrs.join(", "));
    });
    ui.add_space(14.0);
    let mut close = false;
    ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 30.0), egui::Layout::right_to_left(Align::Center), |ui| {
        close = pill_button(ui, pal, "OK", true).clicked();
        if cfg!(windows) && pill_button(ui, pal, tr("Windows Properties…"), false).clicked() {
            actions.push(Action::NativeProperties(info.path.clone()));
        }
    });
    close
}

/// Built-in Space preview: the image itself, or a large icon with details.
fn preview(ui: &mut egui::Ui, pal: &Palette, path: &std::path::Path, s: &mut Shared, actions: &mut Vec<Action>) -> bool {
    let ctx = ui.ctx().clone();
    let meta = std::fs::metadata(path).ok();
    let is_dir = meta.as_ref().is_some_and(|m| m.is_dir());
    let size = meta.as_ref().map_or(0, |m| m.len());
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let e = entry_for(path, is_dir, &ext, size);
    let area = Vec2::new(500.0, 340.0);
    let (r, _) = ui.allocate_exact_size(area, Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::same(10), pal.card);
    let image = (!is_dir && thumbs::is_image(&ext)).then(|| s.thumbs.get(&ctx, path)).flatten();
    match image {
        Some((id, sz)) => {
            let fit = contain(sz, area - Vec2::splat(16.0)).min(sz * 2.0);
            ui.painter().image(id, Rect::from_center_size(r.center(), fit), FULL_UV, Color32::WHITE);
        }
        None => item_icon(&ctx, ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(160.0)), &e, s, None),
    }
    ui.add_space(10.0);
    ui.label(egui::RichText::new(&e.label).font(bold(15.0)));
    let mut sub = fsops::kind(&e);
    if !is_dir {
        sub = format!("{sub} — {}", fsops::human_size(size));
    }
    if let Some(t) = meta.as_ref().and_then(|m| m.modified().ok()) {
        sub = format!("{sub} — {}", fsops::format_datetime(t));
    }
    ui.label(egui::RichText::new(sub).color(pal.text_dim));
    ui.add_space(12.0);
    let mut close = false;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(tr("Press Space to close")).size(11.5).color(pal.text_faint));
        ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 30.0), egui::Layout::right_to_left(Align::Center), |ui| {
            close = pill_button(ui, pal, tr("Close"), true).clicked();
            if pill_button(ui, pal, tr("Properties"), false).clicked() {
                actions.push(Action::PropertiesOf(path.to_path_buf()));
            }
            if pill_button(ui, pal, tr("Open"), false).clicked() {
                actions.push(if is_dir {
                    Action::Navigate(crate::core::browser::Location::Dir(path.to_path_buf()))
                } else {
                    Action::Run(path.to_path_buf())
                });
                close = true;
            }
        });
    });
    close
}

/// 1234567 -> "1,234,567".
fn group_digits(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Minimal folder picker for "Move to → Choose Folder…": places on top, the
/// current path with an Up button, its subfolders (click to enter), "Move here".
fn pick_folder(ui: &mut egui::Ui, pal: &Palette, dir: &mut std::path::PathBuf, s: &Shared, actions: &mut Vec<Action>) -> bool {
    ui.label(egui::RichText::new(tr("Move to…")).font(bold(15.0)));
    ui.add_space(8.0);
    // Places: favorites and drives, one click away.
    ui.horizontal_wrapped(|ui| {
        let places = s.favorites.iter().filter_map(|p| p.loc.dir().map(|d| (p.label.clone(), d.to_path_buf())));
        let drives = s.drives.iter().map(|v| (v.name.clone(), v.root.clone()));
        for (label, path) in places.chain(drives) {
            if ui.selectable_label(*dir == path, label).clicked() {
                *dir = path;
            }
        }
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.add_enabled(dir.parent().is_some(), egui::Button::new("↑")).on_hover_text(tr("Parent Folder")).clicked() {
            if let Some(p) = dir.parent() {
                *dir = p.to_path_buf();
            }
        }
        ui.label(egui::RichText::new(fsops::sanitize(&dir.display().to_string())).color(pal.text_dim));
    });
    ui.add_space(4.0);
    let mut subs: Vec<(String, std::path::PathBuf)> = std::fs::read_dir(&*dir)
        .map(|rd| {
            rd.flatten().filter(|e| e.path().is_dir()).map(|e| (fsops::sanitize(&e.file_name().to_string_lossy()), e.path())).collect()
        })
        .unwrap_or_default();
    subs.sort_by(|a, b| fsops::natural_cmp(&a.0.to_lowercase(), &b.0.to_lowercase()));
    let mut enter = None;
    egui::Frame::new().fill(pal.field).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::same(4)).show(ui, |ui| {
        egui::ScrollArea::vertical().max_height(260.0).auto_shrink([false, false]).show(ui, |ui| {
            if subs.is_empty() {
                ui.label(egui::RichText::new(tr("No subfolders")).color(pal.text_faint));
            }
            for (name, path) in &subs {
                if ui.selectable_label(false, format!("📁  {name}")).clicked() {
                    enter = Some(path.clone());
                }
            }
        });
    });
    if let Some(p) = enter {
        *dir = p;
    }
    ui.add_space(12.0);
    let mut close = false;
    ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 30.0), egui::Layout::right_to_left(Align::Center), |ui| {
        if pill_button(ui, pal, tr("Move Here"), true).clicked() {
            actions.push(Action::MoveTargetsTo(dir.clone()));
            close = true;
        }
        close |= pill_button(ui, pal, tr("Cancel"), false).clicked();
    });
    close
}
