//! UI layer: draws a window for one [`Browser`] and turns user input into [`Action`]s.
//!
//! - `chrome`  — window frame: sidebar, toolbar, path/status bars, traffic lights, resizing.
//! - `views`   — content area: Icons, List, Thumbnails and "This PC".
//! - `dialogs` — modal dialogs (new folder, rename, run confirmation, about) and toasts.
//! - `prefs`   — the Settings window.
//! - `widgets` — small reusable controls.
//! - `icons` / `theme` — drawing primitives and colours.

pub mod chrome;
pub mod dialogs;
pub mod icons;
pub mod prefs;
pub mod theme;
pub mod views;
pub mod widgets;

use crate::app::{Shared, Window};
use crate::core::browser::{Action, Browser, Env, Location};
use crate::core::keymap::{Cmd, Keymap};
use crate::core::settings::{View, ICON_RANGE, ROW_RANGE, THUMB_RANGE};
use eframe::egui::{self, CornerRadius, Id, Key, Stroke, StrokeKind, ViewportCommand};
use std::time::Duration;

pub const TOOLBAR_H: f32 = 52.0;
pub const PATHBAR_H: f32 = 26.0;
pub const STATUS_H: f32 = 24.0;

/// Window-level tab commands.
pub enum TabCmd {
    New(Location),
    Select(usize),
    Close(usize),
    Next(isize),
}

/// Draws one complete window. `root` is the main viewport (hosts the Settings window).
pub fn draw_window(ctx: &egui::Context, w: &mut Window, s: &mut Shared, root: bool) {
    if w.focus_frames > 0 {
        w.focus_frames -= 1;
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
        ctx.request_repaint();
    }
    // Minimized windows draw nothing: with many windows open, only the visible
    // ones cost CPU/GPU time (all windows share one process and repaint together).
    if ctx.input(|i| i.viewport().minimized.unwrap_or(false)) {
        return;
    }
    let vid = ctx.viewport_id();
    let mut tab_cmds: Vec<TabCmd> = tab_keys(ctx, w, s);
    if let Some(r) = w.dots_rect.filter(|_| w.tabs.len() > 1) {
        if ctx.pointer_latest_pos().is_some_and(|p| r.contains(p)) {
            let wheel = ctx.input_mut(|i| {
                let y = i.raw_scroll_delta.y;
                i.raw_scroll_delta = egui::Vec2::ZERO;
                i.smooth_scroll_delta = egui::Vec2::ZERO;
                y
            });
            if wheel != 0.0 {
                tab_cmds.push(TabCmd::Next(if wheel > 0.0 { -1 } else { 1 }));
            }
        }
    }
    let mut new_tabs = Vec::new();
    draw_tab(ctx, w, s, root, vid, &mut new_tabs);
    // GNOME-style dots (only with two or more tabs), floating above the bottom bars.
    w.dots_rect = None;
    if w.tabs.len() > 1 {
        let bottom = if s.settings.show_pathbar { PATHBAR_H } else { 0.0 } + if s.settings.show_statusbar { STATUS_H } else { 0.0 };
        w.dots_rect = chrome::tab_dots(ctx, w, &s.pal, &s.settings, bottom, &mut tab_cmds);
    }
    tab_cmds.extend(new_tabs.into_iter().map(TabCmd::New));
    apply_tab_cmds(ctx, w, s, tab_cmds);
}

/// Ctrl+T new tab, Ctrl+W close tab (or window), Ctrl+Tab / Ctrl+Shift+Tab switch.
fn tab_keys(ctx: &egui::Context, w: &Window, s: &Shared) -> Vec<TabCmd> {
    if s.capturing_shortcut.is_some() {
        return Vec::new();
    }
    let km = Keymap::new(&s.settings);
    let loc = w.tabs[w.active].loc.clone();
    let active = w.active;
    let mut out = Vec::new();
    ctx.input_mut(|i| {
        if km.hit(i, Cmd::NewTab) {
            out.push(TabCmd::New(loc.clone()));
        }
        if km.hit(i, Cmd::CloseTab) {
            out.push(TabCmd::Close(active));
        }
        if km.hit(i, Cmd::PrevTab) {
            out.push(TabCmd::Next(-1));
        } else if km.hit(i, Cmd::NextTab) {
            out.push(TabCmd::Next(1));
        }
    });
    out
}

fn apply_tab_cmds(ctx: &egui::Context, w: &mut Window, s: &Shared, cmds: Vec<TabCmd>) {
    if !cmds.is_empty() {
        w.tabs_used = Some(std::time::Instant::now());
    }
    for cmd in cmds {
        let n = w.tabs.len();
        match cmd {
            TabCmd::New(loc) => {
                w.tabs.insert(w.active + 1, Browser::new(loc, &s.settings));
                w.active += 1;
            }
            TabCmd::Select(i) => w.active = i.min(n - 1),
            TabCmd::Next(d) => w.active = (w.active as isize + d).rem_euclid(n as isize) as usize,
            TabCmd::Close(i) => {
                if n <= 1 {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                } else if i < n {
                    w.tabs.remove(i);
                    if w.active > i || w.active >= w.tabs.len() {
                        w.active = w.active.saturating_sub(1);
                    }
                }
            }
        }
    }
}

/// Draws the active tab: sidebar, toolbar, content, dialogs.
fn draw_tab(ctx: &egui::Context, w: &mut Window, s: &mut Shared, root: bool, vid: egui::ViewportId, new_tabs: &mut Vec<Location>) {
    let pal = s.pal;
    let b = &mut w.tabs[w.active];
    let anchor_before = b.anchor;
    b.tick(&s.settings);
    s.drop_target = None;
    s.item_rects.clear();
    let title = format!("{} — Nautix", b.loc.title());
    if title != b.title || title != w.title {
        ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
        w.title = title.clone();
        b.title = title;
        // Location changed: drop thumbnail requests for the folder we left.
        s.thumbs.cancel_queued();
        if s.settings.use_quicklook && crate::core::quicklook::is_visible() {
            crate::core::quicklook::close();
        }
        if let Some(dir) = b.loc.dir() {
            s.history.push(&dir.display().to_string());
        }
    }
    if b.poll_volumes() {
        ctx.request_repaint_after(Duration::from_millis(60));
    }
    let radius = chrome::radius(ctx, &s.settings);
    let mut actions = Vec::new();
    handle_input(ctx, b, s, &mut actions);

    egui::SidePanel::left(Id::new(("sidebar", vid)))
        .resizable(false)
        .exact_width(s.settings.sidebar_width)
        .frame(egui::Frame::NONE)
        .show_separator_line(false)
        .show(ctx, |ui| chrome::sidebar(ui, b, s, &mut actions, radius));
    egui::TopBottomPanel::top(Id::new(("toolbar", vid)))
        .exact_height(TOOLBAR_H)
        .frame(egui::Frame::NONE)
        .show_separator_line(false)
        .show(ctx, |ui| chrome::toolbar(ui, b, s, &mut actions, radius));
    let bottom_h = if s.settings.show_pathbar { PATHBAR_H } else { 0.0 } + if s.settings.show_statusbar { STATUS_H } else { 0.0 };
    if bottom_h > 0.0 {
        egui::TopBottomPanel::bottom(Id::new(("bottom", vid)))
            .exact_height(bottom_h)
            .frame(egui::Frame::NONE)
            .show_separator_line(false)
            .show(ctx, |ui| chrome::bottom(ui, b, s, &mut actions, radius));
    }
    let content = egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(ctx, |ui| {
            views::content(ui, b, s, &mut actions);
            ui.max_rect()
        })
        .inner;

    ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::new("outline"))).rect_stroke(
        ctx.screen_rect(),
        CornerRadius::same(radius),
        Stroke::new(1.0_f32, pal.border),
        StrokeKind::Inside,
    );

    dialogs::toast(ctx, b, content);
    if s.prefs_viewport.map_or(root, |v| v == vid) {
        prefs::window(ctx, s);
    }
    dialogs::show(ctx, b, s, &mut actions);
    if !s.settings.system_titlebar {
        chrome::resize_edges(ctx);
    }

    handle_drops(ctx, b, s, content, &mut actions);
    for a in actions {
        let mut env = Env {
            settings: &s.settings,
            clipboard: &mut s.clipboard,
            new_windows: &mut s.new_windows,
            new_tabs,
            jobs: &s.jobs,
            undo: &mut s.undo,
        };
        b.apply(a, &mut env);
    }
    if let Some(text) = b.copy_text.take() {
        ctx.copy_text(text);
    }
    // Like Explorer: while a QuickLook preview is open, it follows the selection.
    if b.anchor != anchor_before && s.settings.use_quicklook {
        if let Some(e) = b.anchor.and_then(|a| b.entry(a)) {
            if crate::core::quicklook::is_visible() {
                crate::core::quicklook::show(&e.path);
            }
        }
    }
    if let Location::Dir(p) = &b.loc {
        s.settings.last_dir = p.display().to_string();
    }
}

const ICON_STEPS: [f32; 8] = [32.0, 40.0, 48.0, 64.0, 80.0, 96.0, 128.0, 160.0];
const THUMB_STEPS: [f32; 7] = [96.0, 128.0, 160.0, 200.0, 256.0, 320.0, 360.0];
const ROW_STEPS: [f32; 6] = [20.0, 24.0, 28.0, 32.0, 38.0, 44.0];

/// Next / previous size in `steps` from `value` (`dir` > 0 = bigger).
fn step(steps: &[f32], value: f32, dir: f32) -> f32 {
    if dir > 0.0 {
        steps.iter().copied().find(|s| *s > value + 0.5).unwrap_or(steps[steps.len() - 1])
    } else {
        steps.iter().rev().copied().find(|s| *s < value - 0.5).unwrap_or(steps[0])
    }
}

/// Ctrl + mouse wheel. Default: instant jumps between sizes (like Explorer), one per
/// wheel notch. Optional: egui's smoothed zoom, which animates over several frames.
fn zoom_with_wheel(ctx: &egui::Context, st: &mut crate::core::settings::Settings) {
    if st.smooth_zoom {
        let zoom = ctx.input(|i| i.zoom_delta());
        if zoom != 1.0 {
            match st.view {
                View::Icons => st.icon_size = (st.icon_size * zoom).clamp(*ICON_RANGE.start(), *ICON_RANGE.end()),
                View::Gallery => st.thumb_size = (st.thumb_size * zoom).clamp(*THUMB_RANGE.start(), *THUMB_RANGE.end()),
                View::List => st.list_row = (st.list_row * zoom).clamp(*ROW_RANGE.start(), *ROW_RANGE.end()),
            }
        }
        return;
    }
    let (ctrl, raw) = ctx.input(|i| (i.modifiers.command || i.modifiers.ctrl, i.raw_scroll_delta.y));
    if !ctrl || raw == 0.0 {
        return;
    }
    match st.view {
        View::Icons => st.icon_size = step(&ICON_STEPS, st.icon_size, raw),
        View::Gallery => st.thumb_size = step(&THUMB_STEPS, st.thumb_size, raw),
        View::List => st.list_row = step(&ROW_STEPS, st.list_row, raw),
    }
}

/// Edge detector for Ctrl+V (see `osclip::ctrl_v_down`).
static CTRL_V_WAS_DOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Keyboard shortcuts, Ctrl+wheel zoom and type-to-search.
fn handle_input(ctx: &egui::Context, b: &mut Browser, s: &mut Shared, actions: &mut Vec<Action>) {
    let vid = ctx.viewport_id();
    if b.dialog.is_some() {
        return;
    }
    // Ctrl + mouse wheel (or trackpad pinch) resizes icons / thumbnails / rows.
    if !s.prefs_open {
        zoom_with_wheel(ctx, &mut s.settings);
    }
    if s.capturing_shortcut.is_some() {
        return; // the Settings window is recording a new shortcut
    }
    let km = Keymap::new(&s.settings);
    let typing = ctx.wants_keyboard_input();
    let n = b.visible.len();
    let is_dir = b.loc.dir().is_some();
    // Never call other `ctx` methods inside `input_mut` (it holds the context lock).
    ctx.input_mut(|i| {
        use egui::Modifiers as M;
        let st = &mut s.settings;
        if km.hit(i, Cmd::Back) || i.consume_key(M::COMMAND, Key::OpenBracket) || i.pointer.button_pressed(egui::PointerButton::Extra1) {
            actions.push(Action::Back);
        }
        if km.hit(i, Cmd::Forward) || i.consume_key(M::COMMAND, Key::CloseBracket) || i.pointer.button_pressed(egui::PointerButton::Extra2)
        {
            actions.push(Action::Forward);
        }
        if km.hit(i, Cmd::Up) || i.consume_key(M::COMMAND, Key::ArrowUp) {
            actions.push(Action::Up);
        }
        if km.hit(i, Cmd::Refresh) || i.consume_key(M::COMMAND, Key::R) {
            actions.push(Action::Refresh);
        }
        if km.hit(i, Cmd::ToggleHidden) || i.consume_key(M::COMMAND | M::SHIFT, Key::Period) {
            st.show_hidden = !st.show_hidden;
        }
        if km.hit(i, Cmd::EditAddress) || i.consume_key(M::ALT, Key::D) {
            b.path_edit = Some(chrome::location_text(&b.loc));
            b.path_select_all = true;
        }
        if km.hit(i, Cmd::Search) {
            b.search_focus = true;
        }
        if km.hit(i, Cmd::Settings) {
            s.prefs_open = !s.prefs_open;
            s.prefs_viewport = Some(vid);
        }
        if km.hit(i, Cmd::NewWindow) {
            actions.push(Action::NewWindow);
        }
        for (cmd, view) in [(Cmd::ViewIcons, View::Icons), (Cmd::ViewList, View::List), (Cmd::ViewThumbs, View::Gallery)] {
            if km.hit(i, cmd) {
                st.view = view;
            }
        }
        let bigger = i.consume_key(M::COMMAND, Key::Plus) || i.consume_key(M::COMMAND, Key::Equals);
        let smaller = i.consume_key(M::COMMAND, Key::Minus);
        if bigger || smaller {
            let f = if bigger { 1.2 } else { 1.0 / 1.2 };
            st.icon_size = (st.icon_size * f).clamp(*ICON_RANGE.start(), *ICON_RANGE.end());
            st.thumb_size = (st.thumb_size * f).clamp(*THUMB_RANGE.start(), *THUMB_RANGE.end());
            st.list_row = (st.list_row * f).clamp(*ROW_RANGE.start(), *ROW_RANGE.end());
        }
        if is_dir && km.hit(i, Cmd::NewFolder) {
            actions.push(Action::StartNewFolder);
        }
        if typing {
            return;
        }
        if i.consume_key(M::NONE, Key::Backspace) {
            actions.push(Action::Up);
        }
        if km.hit(i, Cmd::SelectAll) {
            b.select_all();
        }
        if km.hit(i, Cmd::Trash) || i.consume_key(M::COMMAND, Key::Backspace) {
            actions.push(Action::Trash);
        }
        if km.hit(i, Cmd::Preview) {
            if let Some(vi) = b.anchor.filter(|v| b.selected.contains(v)) {
                actions.push(Action::Preview(vi));
            }
        }
        if km.hit(i, Cmd::Properties) || i.consume_key(M::COMMAND, Key::I) {
            actions.push(Action::Properties(b.anchor.filter(|v| b.selected.contains(v))));
        }
        if km.hit(i, Cmd::Undo) {
            actions.push(Action::Undo);
        }
        if km.hit(i, Cmd::Redo) || km.hit(i, Cmd::Redo) {
            actions.push(Action::Redo);
        }
        if km.hit(i, Cmd::Rename) {
            actions.push(Action::StartRename);
        }
        if i.consume_key(M::NONE, Key::Enter) || i.consume_key(M::COMMAND, Key::O) || i.consume_key(M::COMMAND, Key::ArrowDown) {
            if let Some(vi) = b.anchor.filter(|v| b.selected.contains(v)) {
                actions.push(Action::Open(vi));
            }
        }
        if i.consume_key(M::NONE, Key::Escape) {
            if b.select_mode && !b.marked.is_empty() {
                actions.push(Action::ClearMarks);
            } else {
                b.selected.clear();
            }
        }
        let mods = i.modifiers;
        let mut pasted = false;
        for ev in &i.events {
            match ev {
                egui::Event::Copy => actions.push(Action::Copy(false)),
                egui::Event::Cut => actions.push(Action::Copy(true)),
                egui::Event::Paste(_) => {
                    if !pasted {
                        actions.push(Action::Paste);
                        pasted = true;
                    }
                }
                egui::Event::Text(t) if is_dir && !mods.command && !mods.ctrl && !t.trim().is_empty() => {
                    b.search_focus = true;
                    b.search.push_str(t);
                }
                _ => {}
            }
        }
        let v_down = crate::core::osclip::ctrl_v_down() && i.focused;
        if v_down && !CTRL_V_WAS_DOWN.swap(true, std::sync::atomic::Ordering::Relaxed) && !pasted {
            actions.push(Action::Paste);
        }
        if !v_down {
            CTRL_V_WAS_DOWN.store(false, std::sync::atomic::Ordering::Relaxed);
        }
        if n > 0 {
            let grid = st.view != View::List;
            let cols = if grid { b.cols.max(1) as isize } else { 1 };
            let cur = b.anchor.unwrap_or(0) as isize;
            let mut delta = 0isize;
            if grid && i.consume_key(M::NONE, Key::ArrowRight) {
                delta = 1;
            }
            if grid && i.consume_key(M::NONE, Key::ArrowLeft) {
                delta = -1;
            }
            if i.consume_key(M::NONE, Key::ArrowDown) {
                delta = cols;
            }
            if i.consume_key(M::NONE, Key::ArrowUp) {
                delta = -cols;
            }
            if i.consume_key(M::NONE, Key::Home) {
                delta = -cur;
            }
            if i.consume_key(M::NONE, Key::End) {
                delta = n as isize - 1 - cur;
            }
            if delta != 0 {
                let next = if b.anchor.is_none() { 0 } else { (cur + delta).clamp(0, n as isize - 1) as usize };
                b.select_only(next);
            }
        }
    });
    if !b.search.is_empty() && b.search_focus {
        b.refilter(&s.settings);
    }
}

/// Internal drag and drop (ghost under the pointer, drop on a folder) and files
/// dropped from other apps (copied into the current folder).
fn handle_drops(ctx: &egui::Context, b: &Browser, s: &mut Shared, content: egui::Rect, actions: &mut Vec<Action>) {
    let pal = s.pal;
    let fg = egui::LayerId::new(egui::Order::Tooltip, Id::new("drag_ghost"));
    if let Some(paths) = &s.drag {
        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        let m = ctx.input(|i| i.modifiers);
        // Ctrl+Shift = link (like Dolphin / Explorer), Alt = extract archives, Ctrl = copy.
        let link = (m.ctrl || m.command) && m.shift;
        let extract = m.alt && !link && paths.iter().any(|p| crate::core::extras::is_archive(p));
        let copy = (m.ctrl || m.command) && !link;
        // Links and extraction may also target the folder being shown.
        if s.drop_target.is_none() && (link || extract) {
            if let (Some(dir), Some(pos)) = (b.loc.dir(), ctx.pointer_latest_pos()) {
                if content.contains(pos) {
                    s.drop_target = Some(dir.to_path_buf());
                }
            }
        }
        if let Some(pos) = ctx.pointer_latest_pos() {
            let mut text = crate::core::i18n::trf("{n} item(s)", &[("n", paths.len().to_string())]);
            if let Some(t) = &s.drop_target {
                use crate::core::i18n::tr;
                let verb = if link {
                    tr("Link in")
                } else if extract {
                    tr("Extract to")
                } else if copy {
                    tr("Copy to")
                } else {
                    tr("Move to")
                };
                text = format!("{verb} “{}” · {text}", crate::core::fsops::display_name(t));
            }
            let count = paths.len();
            let p = ctx.layer_painter(fg);
            let stack_bottom = draw_drag_stack(ctx, &p, s, pos, count);
            let g = p.layout_no_wrap(text, egui::FontId::proportional(12.5), egui::Color32::WHITE);
            let r = egui::Rect::from_min_size(egui::pos2(pos.x + 14.0, stack_bottom + 6.0), g.size() + egui::vec2(20.0, 10.0));
            p.rect_filled(r, CornerRadius::same(8), pal.accent);
            p.galley(r.min + egui::vec2(10.0, 5.0), g, egui::Color32::WHITE);
        }
        ctx.request_repaint();
        if ctx.input(|i| i.pointer.any_released()) {
            if let (Some(dest), Some(paths)) = (s.drop_target.take(), s.drag.take()) {
                actions.push(if link {
                    Action::MakeLinks { paths, dest }
                } else if extract {
                    Action::ExtractTo { paths, dest }
                } else {
                    Action::MoveItems { paths, dest, copy }
                });
            }
            s.drag = None;
            s.drag_flyers.clear();
            s.drag_started_at = None;
        }
    }
    // Files dragged in from Explorer / another file manager.
    if b.loc.dir().is_some() {
        let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
        if hovering {
            let p = ctx.layer_painter(fg);
            p.rect_filled(content.shrink(6.0), CornerRadius::same(10), pal.accent.gamma_multiply(0.12));
            p.rect_stroke(content.shrink(6.0), CornerRadius::same(10), Stroke::new(2.0_f32, pal.accent), StrokeKind::Inside);
            p.text(
                content.center(),
                egui::Align2::CENTER_CENTER,
                crate::core::i18n::tr("Drop to copy here"),
                theme::bold(15.0),
                pal.accent,
            );
        }
        let dropped: Vec<std::path::PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if !dropped.is_empty() {
            actions.push(Action::ImportDropped(dropped));
        }
    }
}

const FLY_SECONDS: f32 = 0.22;
const STACK_ICON: f32 = 46.0;

/// The "fwoosh" when a drag starts: every visible dragged item flies from its
/// place to the pointer while shrinking, then they sit as a small stack (max. 3)
/// with a count badge that follows the pointer. Returns the stack's bottom edge.
fn draw_drag_stack(ctx: &egui::Context, p: &egui::Painter, s: &mut Shared, pos: egui::Pos2, count: usize) -> f32 {
    if s.drag_needs_capture {
        s.drag_needs_capture = false;
        let paths = s.drag.clone().unwrap_or_default();
        s.drag_flyers = paths.iter().filter_map(|path| s.item_rects.get(path).map(|(r, e)| (e.clone(), *r))).take(12).collect();
    }
    let t = s.drag_started_at.map_or(1.0, |t0| (t0.elapsed().as_secs_f32() / FLY_SECONDS).min(1.0));
    let ease = 1.0 - (1.0 - t).powi(3); // ease-out cubic
    let lerp_rect = |a: egui::Rect, b: egui::Rect| {
        egui::Rect::from_min_max(
            egui::pos2(egui::lerp(a.min.x..=b.min.x, ease), egui::lerp(a.min.y..=b.min.y, ease)),
            egui::pos2(egui::lerp(a.max.x..=b.max.x, ease), egui::lerp(a.max.y..=b.max.y, ease)),
        )
    };
    let flyers = std::mem::take(&mut s.drag_flyers);
    let base = pos + egui::vec2(18.0, 14.0);
    // Paint back to front so the first item ends on top of the stack.
    for (i, (entry, from)) in flyers.iter().enumerate().rev() {
        if i >= 3 && t >= 1.0 {
            continue; // landed: only three cards stay visible
        }
        let slot = i.min(2) as f32;
        let to = egui::Rect::from_min_size(base + egui::vec2(slot * 5.0, -slot * 5.0), egui::Vec2::splat(STACK_ICON));
        let r = lerp_rect(*from, to);
        let thumb = (s.settings.thumbnails && !entry.is_dir && crate::core::thumbs::is_image(&entry.ext))
            .then(|| s.thumbs.get(ctx, &entry.path))
            .flatten();
        match thumb {
            Some((id, size)) => {
                let ir = egui::Rect::from_center_size(r.center(), widgets::contain(size, r.size()));
                p.rect_filled(ir.expand(2.0), CornerRadius::same(4), egui::Color32::WHITE);
                p.image(id, ir, widgets::FULL_UV, egui::Color32::WHITE);
            }
            None => views::item_icon(ctx, p, r, entry, s, None),
        }
    }
    s.drag_flyers = flyers;
    // Count badge on the stack.
    let stack = egui::Rect::from_min_size(base, egui::Vec2::splat(STACK_ICON));
    if t >= 0.6 {
        let c = stack.right_top() + egui::vec2(6.0, 2.0);
        let label = count.to_string();
        let g = p.layout_no_wrap(label, theme::bold(11.5), egui::Color32::WHITE);
        let rad = (g.size().x / 2.0 + 6.0).max(10.0);
        p.circle_filled(c, rad, s.pal.accent);
        p.circle_stroke(c, rad, Stroke::new(1.5_f32, egui::Color32::WHITE));
        p.galley(c - g.size() / 2.0, g, egui::Color32::WHITE);
    }
    if t < 1.0 {
        ctx.request_repaint();
    }
    stack.bottom()
}
