//! Settings window, styled after macOS System Settings: a sidebar of
//! sections on the left and grouped rows on the right.

use crate::app::Shared;
use crate::core::i18n::{tr, Lang};
use crate::core::settings::{ButtonStyle, DotsFade, DotsPos, MemoryUse, WindowSize, WINDOW_H, WINDOW_W};
use crate::core::settings::{
    IconTheme, RendererKind, Settings, SortKey, StartIn, ThemeMode, View, ACCENTS, ICON_RANGE, ROW_RANGE, THUMB_RANGE,
};
use crate::ui::dialogs;
use crate::ui::icons::{self, Glyph};
use crate::ui::theme::{bold, Palette};
use crate::ui::widgets::{group, row, row_separator, segmented, toggle};
use eframe::egui::{self, load::SizedTexture, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, Vec2};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PrefsTab {
    General,
    Appearance,
    Views,
    Performance,
    Security,
    Shortcuts,
    About,
}

const TABS: [(PrefsTab, &str, Glyph, [u8; 3]); 7] = [
    (PrefsTab::General, "General", Glyph::Gear, [142, 142, 147]),
    (PrefsTab::Appearance, "Appearance", Glyph::Brush, [0, 122, 255]),
    (PrefsTab::Views, "Views", Glyph::Icons, [175, 82, 222]),
    (PrefsTab::Performance, "Performance", Glyph::Bolt, [255, 149, 0]),
    (PrefsTab::Security, "Privacy & Security", Glyph::Shield, [52, 120, 246]),
    (PrefsTab::Shortcuts, "Shortcuts", Glyph::Gear, [88, 86, 214]),
    (PrefsTab::About, "About", Glyph::Info, [99, 99, 102]),
];

const SIZE: Vec2 = Vec2::new(720.0, 500.0);

/// The Settings window, shrunk to fit small windows / large interface scales.
fn size(ctx: &egui::Context) -> Vec2 {
    SIZE.min(ctx.screen_rect().size() - Vec2::splat(24.0)).max(Vec2::new(420.0, 300.0))
}
const SIDEBAR_W: f32 = 200.0;

pub fn window(ctx: &egui::Context, s: &mut Shared) {
    if !s.prefs_open {
        return;
    }
    let pal = s.pal;
    let logo = dialogs::logo(ctx, s);
    let mut open = true;
    egui::Window::new("prefs")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .fixed_size(size(ctx))
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .frame(egui::Frame::window(&ctx.style()).fill(pal.dialog).corner_radius(CornerRadius::same(12)).inner_margin(egui::Margin::ZERO))
        .show(ctx, |ui| {
            let (full, _) = ui.allocate_exact_size(size(ctx), Sense::hover());
            let side = Rect::from_min_size(full.min, Vec2::new(SIDEBAR_W, full.height()));
            sidebar(ui, &pal, side, &mut s.prefs_tab, &mut open);
            let body = Rect::from_min_max(Pos2::new(side.right() + 24.0, full.top() + 18.0), full.max - Vec2::new(20.0, 12.0));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body));
            let title = TABS.iter().find(|t| t.0 == s.prefs_tab).map_or("", |t| t.1);
            child.label(egui::RichText::new(tr(title)).font(bold(20.0)));
            child.add_space(10.0);
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(&mut child, |ui| {
                ui.set_width(ui.available_width() - 6.0);
                let st = &mut s.settings;
                match s.prefs_tab {
                    PrefsTab::General => general(ui, &pal, st, &mut s.default_fm, &mut s.integration_error),
                    PrefsTab::Appearance => appearance(ui, &pal, st, &mut s.scale_edit),
                    PrefsTab::Views => views(ui, &pal, st),
                    PrefsTab::Performance => performance(ui, &pal, st, s.started_renderer),
                    PrefsTab::Security => security(ui, &pal, st, &mut s.history),
                    PrefsTab::Shortcuts => shortcuts(ui, &pal, st, &mut s.capturing_shortcut),
                    PrefsTab::About => about(ui, &pal, logo),
                }
            });
        });
    let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !ctx.wants_keyboard_input();
    if !open || esc {
        s.prefs_open = false;
    }
}

fn sidebar(ui: &mut egui::Ui, pal: &Palette, r: Rect, tab: &mut PrefsTab, open: &mut bool) {
    let p = ui.painter().clone();
    p.rect_filled(r, CornerRadius { nw: 12, sw: 12, ne: 0, se: 0 }, pal.sidebar);
    p.line_segment([r.right_top(), r.right_bottom()], Stroke::new(1.0_f32, pal.separator));
    // Close button (red traffic light).
    let c = r.min + Vec2::new(22.0, 22.0);
    let close = ui.interact(Rect::from_center_size(c, Vec2::splat(14.0)), ui.id().with("prefs_close"), Sense::click());
    p.circle_filled(c, 6.0, Color32::from_rgb(255, 95, 87));
    if close.hovered() {
        icons::glyph_scaled(&p, c, Glyph::Close, Color32::from_black_alpha(150), 0.45);
    }
    if close.clicked() {
        *open = false;
    }
    let mut y = r.top() + 48.0;
    for (t, label, g, color) in TABS {
        let row = Rect::from_min_size(Pos2::new(r.left() + 10.0, y), Vec2::new(r.width() - 20.0, 30.0));
        let resp = ui.interact(row, ui.id().with(("tab", label)), Sense::click());
        let active = *tab == t;
        if active {
            p.rect_filled(row, CornerRadius::same(6), pal.accent);
        } else if resp.hovered() {
            p.rect_filled(row, CornerRadius::same(6), pal.hover);
        }
        let badge = Rect::from_center_size(Pos2::new(row.left() + 18.0, row.center().y), Vec2::splat(22.0));
        p.rect_filled(badge, CornerRadius::same(6), Color32::from_rgb(color[0], color[1], color[2]));
        icons::glyph_scaled(&p, badge.center(), g, Color32::WHITE, 0.72);
        p.text(
            Pos2::new(row.left() + 38.0, row.center().y),
            Align2::LEFT_CENTER,
            tr(label),
            FontId::proportional(13.0),
            if active { Color32::WHITE } else { pal.text },
        );
        if resp.clicked() {
            *tab = t;
        }
        y += 32.0;
    }
}

fn slider(ui: &mut egui::Ui, v: &mut f32, range: std::ops::RangeInclusive<f32>, suffix: &str) {
    ui.add(egui::Slider::new(v, range).suffix(suffix).max_decimals(0));
}

fn general(ui: &mut egui::Ui, pal: &Palette, st: &mut Settings, default_fm: &mut bool, error: &mut Option<String>) {
    let desc = if cfg!(windows) {
        tr("Folders, drives and Win+E open in Nautix. Turn off to go back to Explorer.")
    } else {
        tr("Folders open in Nautix.")
    };
    group(ui, pal, Some(tr("Default file manager")), |ui| {
        row(ui, pal, tr("Use Nautix as the default file manager"), Some(desc), |ui| {
            let mut on = *default_fm;
            if toggle(ui, pal, &mut on).changed() {
                *error = crate::core::integration::set_default(on).err();
                *default_fm = crate::core::integration::is_default();
            }
        });
    });
    if let Some(e) = error {
        ui.label(egui::RichText::new(e.as_str()).color(pal.error).size(12.0));
        ui.add_space(6.0);
    }
    group(ui, pal, Some(tr("Opening")), |ui| {
        row(ui, pal, tr("Open folders and files with"), None, |ui| {
            segmented(ui, pal, &mut st.single_click_open, &[(false, tr("Double click")), (true, tr("Single click"))]);
        });
        row_separator(ui, pal);
        row(ui, pal, tr("New windows open"), None, |ui| {
            segmented(
                ui,
                pal,
                &mut st.start_in,
                &[(StartIn::Home, tr("Home")), (StartIn::Computer, tr("This PC")), (StartIn::Last, tr("Last folder"))],
            );
        });
    });
    group(ui, pal, Some(tr("Language")), |ui| {
        row(ui, pal, tr("Language"), Some(tr("Automatic follows your system language")), |ui| {
            segmented(ui, pal, &mut st.language, &[(Lang::Auto, tr("Automatic")), (Lang::En, "English"), (Lang::Es, "Español")]);
        });
    });
    group(ui, pal, Some(tr("Files")), |ui| {
        row(ui, pal, tr("Show hidden files"), None, |ui| {
            toggle(ui, pal, &mut st.show_hidden);
        });
        row_separator(ui, pal);
        row(ui, pal, tr("Show all filename extensions"), Some(tr("Programs always show their extension")), |ui| {
            toggle(ui, pal, &mut st.show_extensions);
        });
        row_separator(ui, pal);
        row(ui, pal, tr("Show drives in the sidebar"), None, |ui| {
            toggle(ui, pal, &mut st.show_drives);
        });
    });
    ui.horizontal(|ui| {
        if ui.button(tr("Restore Defaults")).clicked() {
            *st = Settings { last_dir: st.last_dir.clone(), renderer: st.renderer, ..Settings::default() };
        }
    });
}

fn appearance(ui: &mut egui::Ui, pal: &Palette, st: &mut Settings, scale_edit: &mut Option<f32>) {
    // Theme: how everything looks.
    group(ui, pal, Some(tr("Theme")), |ui| {
        row(ui, pal, tr("Appearance"), None, |ui| {
            segmented(
                ui,
                pal,
                &mut st.theme,
                &[(ThemeMode::System, tr("Automatic")), (ThemeMode::Light, tr("Light")), (ThemeMode::Dark, tr("Dark"))],
            );
        });
        row_separator(ui, pal);
        row(ui, pal, tr("Accent color"), None, |ui| {
            for (i, (name, c)) in ACCENTS.iter().enumerate().rev() {
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                ui.painter().circle_filled(r.center(), 9.0, Color32::from_rgb(c[0], c[1], c[2]));
                if st.accent == i {
                    ui.painter().circle_stroke(r.center(), 10.5, Stroke::new(1.5_f32, pal.text_dim));
                    ui.painter().circle_filled(r.center(), 3.0, Color32::WHITE);
                }
                if resp.on_hover_text(tr(name)).clicked() {
                    st.accent = i;
                }
            }
            if cfg!(target_os = "linux") {
                // "System" follows the desktop accent (portal / KDE / GNOME).
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                let c = r.center();
                for (k, (_, rgb)) in ACCENTS.iter().take(6).enumerate() {
                    let a0 = k as f32 / 6.0 * std::f32::consts::TAU;
                    let p = c + Vec2::angled(a0) * 4.5;
                    ui.painter().circle_filled(p, 4.5, Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
                }
                if st.accent >= ACCENTS.len() {
                    ui.painter().circle_stroke(c, 10.5, Stroke::new(1.5_f32, pal.text_dim));
                    ui.painter().circle_filled(c, 3.0, Color32::WHITE);
                }
                if resp.on_hover_text(tr("System")).clicked() {
                    st.accent = ACCENTS.len();
                }
            }
        });
        row_separator(ui, pal);
        let desc = if cfg!(windows) {
            tr("System uses the same icons as Windows Explorer")
        } else {
            tr("System icons are only available on Windows for now")
        };
        row(ui, pal, tr("Icon style"), Some(desc), |ui| {
            segmented(ui, pal, &mut st.icon_theme, &[(IconTheme::System, tr("System")), (IconTheme::Builtin, "Nautix")]);
        });
    });
    // Window: the frame around everything.
    group(ui, pal, Some(tr("Window")), |ui| {
        row(ui, pal, tr("Use system title bar"), Some(tr("The desktop's own window frame (GNOME, KDE…)")), |ui| {
            if toggle(ui, pal, &mut st.system_titlebar).changed() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Decorations(st.system_titlebar));
            }
        });
        row_separator(ui, pal);
        row(ui, pal, tr("Window buttons"), None, |ui| {
            segmented(
                ui,
                pal,
                &mut st.button_style,
                &[(ButtonStyle::Mac, "macOS"), (ButtonStyle::Windows, "Windows"), (ButtonStyle::Gnome, "GNOME")],
            );
        });
        row_separator(ui, pal);
        row(ui, pal, tr("Buttons position"), None, |ui| {
            segmented(ui, pal, &mut st.buttons_left, &[(true, tr("Left")), (false, tr("Right"))]);
        });
        row_separator(ui, pal);
        row(ui, pal, tr("Corner radius"), None, |ui| slider(ui, &mut st.corner_radius, 0.0..=24.0, " px"));
        row_separator(ui, pal);
        row(ui, pal, tr("Window size when opening"), None, |ui| {
            segmented(
                ui,
                pal,
                &mut st.window_size,
                &[(WindowSize::Remember, tr("Remember last")), (WindowSize::Fixed, tr("Fixed")), (WindowSize::Maximized, tr("Maximized"))],
            );
        });
        if st.window_size == WindowSize::Fixed {
            row_separator(ui, pal);
            row(ui, pal, tr("Width × height"), None, |ui| {
                let now = ui.ctx().input(|i| i.viewport().inner_rect).map(|r| r.size() * ui.ctx().zoom_factor());
                if let Some(now) = now {
                    if ui.button(tr("Use current size")).clicked() {
                        st.window_w = now.x.round();
                        st.window_h = now.y.round();
                    }
                }
                ui.add(egui::DragValue::new(&mut st.window_h).range(WINDOW_H).suffix(" px").speed(4.0));
                ui.label("×");
                ui.add(egui::DragValue::new(&mut st.window_w).range(WINDOW_W).suffix(" px").speed(4.0));
            });
        }
    });
    // Layout: what is inside the window and how big it is.
    group(ui, pal, Some(tr("Layout")), |ui| {
        row(ui, pal, tr("Interface scale"), Some(tr("Applied when you release the slider")), |ui| {
            // Rescaling while dragging would move the slider under the pointer, so the
            // new scale is only applied once the drag ends.
            let mut v = scale_edit.unwrap_or(st.ui_scale);
            let r = ui.add(egui::Slider::new(&mut v, 0.75..=2.0).step_by(0.05).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)));
            if r.dragged() {
                *scale_edit = Some(v);
            } else {
                if r.changed() || r.drag_stopped() {
                    st.ui_scale = v;
                }
                *scale_edit = None;
            }
        });
        row_separator(ui, pal);
        row(ui, pal, tr("Sidebar width"), None, |ui| slider(ui, &mut st.sidebar_width, 150.0..=320.0, " px"));
        row_separator(ui, pal);
        row(ui, pal, tr("Show Address Bar (top)"), Some(tr("Clickable path at the top; off shows just the folder name")), |ui| {
            toggle(ui, pal, &mut st.show_addressbar);
        });
        row_separator(ui, pal);
        row(ui, pal, tr("Show Path Bar (bottom)"), None, |ui| {
            toggle(ui, pal, &mut st.show_pathbar);
        });
        row_separator(ui, pal);
        row(ui, pal, tr("Show Status Bar"), None, |ui| {
            toggle(ui, pal, &mut st.show_statusbar);
        });
    });
    // Tabs: the dots that switch between tabs.
    group(ui, pal, Some(tr("Tabs")), |ui| {
        row(ui, pal, tr("Tab dots position"), None, |ui| {
            segmented(ui, pal, &mut st.dots_pos, &[(DotsPos::Content, tr("Above files")), (DotsPos::Sidebar, tr("Sidebar bottom"))]);
        });
        row_separator(ui, pal);
        row(ui, pal, tr("When not in use"), Some(tr("They come back on hover or when you switch tabs")), |ui| {
            segmented(
                ui,
                pal,
                &mut st.dots_fade,
                &[(DotsFade::Dim, tr("Dim")), (DotsFade::Hide, tr("Fade out")), (DotsFade::Instant, tr("Hide instantly"))],
            );
        });
    });
}

fn views(ui: &mut egui::Ui, pal: &Palette, st: &mut Settings) {
    group(ui, pal, Some(tr("View")), |ui| {
        row(ui, pal, tr("Default view"), None, |ui| {
            segmented(ui, pal, &mut st.view, &[(View::Icons, tr("Icons")), (View::List, tr("List")), (View::Gallery, tr("Thumbnails"))]);
        });
    });
    group(ui, pal, Some(tr("Sizes")), |ui| {
        row(ui, pal, tr("Icon size"), None, |ui| slider(ui, &mut st.icon_size, ICON_RANGE, " px"));
        row_separator(ui, pal);
        row(ui, pal, tr("Thumbnail size"), None, |ui| slider(ui, &mut st.thumb_size, THUMB_RANGE, " px"));
        row_separator(ui, pal);
        row(ui, pal, tr("List row height"), None, |ui| slider(ui, &mut st.list_row, ROW_RANGE, " px"));
        row_separator(ui, pal);
        row(ui, pal, tr("Animate Ctrl + mouse wheel"), Some(tr("Off: jumps between sizes instantly, like Explorer")), |ui| {
            toggle(ui, pal, &mut st.smooth_zoom);
        });
    });
    group(ui, pal, Some(tr("Content")), |ui| {
        row(ui, pal, tr("Show hidden files"), Some(tr("Also with Ctrl+H")), |ui| {
            toggle(ui, pal, &mut st.show_hidden);
        });
        row_separator(ui, pal);
        row(ui, pal, tr("Show image previews"), None, |ui| {
            toggle(ui, pal, &mut st.thumbnails);
        });
        row_separator(ui, pal);
        row(ui, pal, tr("Space bar preview"), Some(tr("QuickLook must be installed; otherwise the built-in preview is used")), |ui| {
            segmented(ui, pal, &mut st.use_quicklook, &[(true, "QuickLook"), (false, tr("Built-in"))]);
        });
    });
    group(ui, pal, Some(tr("Order")), |ui| {
        row(ui, pal, tr("Sort by"), None, |ui| {
            segmented(
                ui,
                pal,
                &mut st.sort,
                &[(SortKey::Name, tr("Name")), (SortKey::Kind, tr("Kind")), (SortKey::Modified, tr("Date")), (SortKey::Size, tr("Size"))],
            );
        });
        row_separator(ui, pal);
        row(ui, pal, tr("Descending order"), None, |ui| {
            toggle(ui, pal, &mut st.sort_desc);
        });
        row_separator(ui, pal);
        row(ui, pal, tr("Keep folders on top"), None, |ui| {
            toggle(ui, pal, &mut st.folders_first);
        });
    });
}

fn performance(ui: &mut egui::Ui, pal: &Palette, st: &mut Settings, started: RendererKind) {
    group(ui, pal, Some(tr("Rendering")), |ui| {
        row(ui, pal, tr("Graphics backend"), Some(tr("OpenGL starts faster and uses less memory")), |ui| {
            segmented(ui, pal, &mut st.renderer, &[(RendererKind::OpenGl, "OpenGL"), (RendererKind::Vulkan, "Vulkan")]);
        });
        row_separator(ui, pal);
        row(ui, pal, tr("Vertical sync"), Some(tr("Prevents tearing; takes effect after restart")), |ui| {
            toggle(ui, pal, &mut st.vsync);
        });
    });
    if st.renderer != started {
        ui.label(egui::RichText::new(tr("Restart Nautix to use the new graphics backend.")).color(pal.accent));
        ui.add_space(8.0);
    }
    group(ui, pal, Some(tr("Memory")), |ui| {
        row(
            ui,
            pal,
            tr("Memory use"),
            Some(tr("More keeps more previews, icons and folders ready: Back/Forward and scrolling feel instant")),
            |ui| {
                segmented(
                    ui,
                    pal,
                    &mut st.memory,
                    &[(MemoryUse::Low, tr("Low")), (MemoryUse::Normal, tr("Normal")), (MemoryUse::High, tr("High"))],
                );
            },
        );
        row_separator(ui, pal);
        row(
            ui,
            pal,
            tr("Open new windows in the same process"),
            Some(tr("Each extra window costs a few MB instead of a whole app")),
            |ui| {
                toggle(ui, pal, &mut st.single_instance);
            },
        );
        row_separator(ui, pal);
        row(ui, pal, tr("Show image previews"), Some(tr("Previews are cached (max. 300) and freed automatically")), |ui| {
            toggle(ui, pal, &mut st.thumbnails);
        });
    });
}

fn security(ui: &mut egui::Ui, pal: &Palette, st: &mut Settings, history: &mut crate::core::history::History) {
    group(ui, pal, Some(tr("Recent folders")), |ui| {
        let n = history.items().len().to_string();
        row(
            ui,
            pal,
            tr("Address bar history"),
            Some(&crate::core::i18n::trf("{n} folder(s), stored only on this computer", &[("n", n)])),
            |ui| {
                if ui.add_enabled(!history.items().is_empty(), egui::Button::new(tr("Clear"))).clicked() {
                    history.clear();
                }
            },
        );
    });
    group(ui, pal, None, |ui| {
        row(ui, pal, tr("Ask before opening programs"), Some(tr("Confirm before running .exe, .bat, .ps1, .msi, shortcuts…")), |ui| {
            toggle(ui, pal, &mut st.confirm_exec);
        });
    });
    group(ui, pal, Some(tr("How Nautix protects you")), |ui| {
        for (i, line) in [
            "Nautix never connects to the internet.",
            "Image previews use a memory-safe decoder with size limits; a broken file cannot crash the app.",
            "File names that hide their real extension (Unicode tricks) are shown with a visible marker.",
            "Copying never follows links outside the folder you selected.",
            "Deleted items go to the Trash, never straight to permanent deletion.",
        ]
        .iter()
        .enumerate()
        {
            if i > 0 {
                row_separator(ui, pal);
            }
            ui.add_space(8.0);
            ui.label(egui::RichText::new(tr(line)).size(12.5));
            ui.add_space(8.0);
        }
    });
}

fn about(ui: &mut egui::Ui, pal: &Palette, logo: egui::TextureId) {
    ui.vertical_centered(|ui| {
        ui.add_space(10.0);
        ui.add(egui::Image::new(SizedTexture::new(logo, Vec2::splat(96.0))));
        ui.add_space(6.0);
        ui.label(egui::RichText::new("Nautix").font(bold(22.0)));
        ui.label(egui::RichText::new(format!("{} {}", tr("Version"), env!("CARGO_PKG_VERSION"))).color(pal.text_dim));
        ui.add_space(8.0);
        ui.label(tr("A fast, lightweight Finder-style file manager for Windows and Linux."));
        ui.add_space(4.0);
        ui.label(egui::RichText::new("Rust · egui · GPL-3.0-or-later").size(11.5).color(pal.text_dim));
    });
}

/// Every shortcut, editable: click a binding, then press the new key combination
/// (Esc cancels, Backspace restores the default).
fn shortcuts(ui: &mut egui::Ui, pal: &Palette, st: &mut Settings, capturing: &mut Option<&'static str>) {
    use crate::core::keymap::{binding_text, format, ALL};
    if let Some(id) = *capturing {
        let pressed = ui.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
                _ => None,
            })
        });
        if let Some((key, mods)) = pressed {
            match key {
                egui::Key::Escape => {}
                egui::Key::Backspace => {
                    st.shortcuts.remove(id);
                }
                _ => {
                    st.shortcuts.insert(id.to_string(), format(mods, key));
                }
            }
            *capturing = None;
        }
    }
    group(ui, pal, None, |ui| {
        for (i, (_, id, label, default)) in ALL.iter().enumerate() {
            if i > 0 {
                row_separator(ui, pal);
            }
            row(ui, pal, tr(label), None, |ui| {
                let recording = *capturing == Some(*id);
                let text = if recording { tr("Press keys…").to_string() } else { binding_text(st, id, default) };
                let btn = egui::Button::new(egui::RichText::new(text).monospace()).min_size(Vec2::new(150.0, 24.0));
                if ui.add(btn).clicked() {
                    *capturing = Some(id);
                }
            });
        }
    });
    ui.label(
        egui::RichText::new(tr("Click a shortcut and press the new keys. Esc cancels, Backspace restores the default."))
            .size(11.5)
            .color(pal.text_dim),
    );
    if ui.button(tr("Restore Defaults")).clicked() {
        st.shortcuts.clear();
    }
}
