//! Application root: shared state and the window manager.
//!
//! One process hosts every Nautix window. The main window is the root
//! viewport; extra windows (Ctrl+N, or a second launch handed over through
//! `core::ipc`) are egui viewports that share fonts, textures, thumbnails,
//! settings and the GPU context — so a new window costs a few MB, not a new app.

use crate::core::browser::{Browser, Clipboard, Location};
use crate::core::i18n::{self, tr};
use crate::core::settings::{RendererKind, Settings, SortKey, StartIn, ThemeMode, WindowSize, ACCENTS};
use crate::core::sysicons::SysIcons;
use crate::core::thumbs::Thumbs;
use crate::core::volumes::{self, Volume};
use crate::ui::icons::{self, Glyph};
use crate::ui::prefs::PrefsTab;
use crate::ui::theme::{self, Palette};
use eframe::egui::{self, ViewportBuilder, ViewportId};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

pub struct Place {
    /// Stable id used to remember the sidebar order.
    pub key: &'static str,
    pub label: String,
    pub loc: Location,
    pub glyph: Glyph,
}

/// State shared by every window.
pub struct Shared {
    pub settings: Settings,
    pub clipboard: Clipboard,
    pub thumbs: Thumbs,
    pub history: crate::core::history::History,
    pub jobs: crate::core::ops::Jobs,
    pub undo: crate::core::ops::UndoStack,
    pub sysicons: SysIcons,
    /// Whether Nautix is registered as the default file manager (read at startup / after toggling).
    pub default_fm: bool,
    pub integration_error: Option<String>,
    pub started_renderer: RendererKind,
    pub prefs_open: bool,
    /// Window (viewport) that shows the Settings window.
    pub prefs_viewport: Option<ViewportId>,
    pub prefs_tab: PrefsTab,
    pub logo: Option<egui::TextureHandle>,
    pub favorites: Vec<Place>,
    pub drives: Vec<Volume>,
    /// Special folders get an embossed symbol on their folder icon.
    pub emblems: HashMap<PathBuf, Glyph>,
    /// Requests to open new windows (from Ctrl+N or IPC).
    pub new_windows: Vec<Location>,
    /// Sidebar favorite currently being dragged.
    pub dragging_favorite: Option<usize>,
    /// Files being dragged inside Nautix.
    pub drag: Option<Vec<PathBuf>>,
    /// Folder under the pointer that would receive the drop (set while drawing).
    pub drop_target: Option<PathBuf>,
    /// Interface scale while its slider is being dragged (applied on release).
    pub scale_edit: Option<f32>,
    /// Shortcut being recorded in Settings (its id).
    pub capturing_shortcut: Option<&'static str>,
    /// Where each visible item's icon was drawn this frame (start points of the drag animation).
    pub item_rects: HashMap<PathBuf, (egui::Rect, crate::core::fsops::Entry)>,
    /// Icons flying from their place to the pointer when a drag starts.
    pub drag_flyers: Vec<(crate::core::fsops::Entry, egui::Rect)>,
    pub drag_started_at: Option<std::time::Instant>,
    pub drag_needs_capture: bool,
    pub pal: Palette,
}

impl Shared {
    fn rebuild_places(&mut self) {
        (self.favorites, self.emblems, self.drives) = places(&self.settings);
    }

    fn start_location(&self) -> Location {
        start_location(&self.settings)
    }
}

/// Sidebar favorites (user order applied), special-folder emblems and drives.
fn places(settings: &Settings) -> (Vec<Place>, HashMap<PathBuf, Glyph>, Vec<Volume>) {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
    let mut favorites = vec![Place { key: "home", label: tr("Home").into(), loc: Location::Dir(home), glyph: Glyph::Home }];
    let mut emblems = HashMap::new();
    {
        let user_dirs = [
            (dirs::desktop_dir(), "desktop", "Desktop", Glyph::Desktop),
            (dirs::document_dir(), "documents", "Documents", Glyph::Document),
            (dirs::download_dir(), "downloads", "Downloads", Glyph::Download),
            (dirs::audio_dir(), "music", "Music", Glyph::Music),
            (dirs::picture_dir(), "pictures", "Pictures", Glyph::Picture),
            (dirs::video_dir(), "movies", "Movies", Glyph::Video),
        ];
        for (p, key, label, glyph) in user_dirs {
            if let Some(p) = p.filter(|p| p.is_dir()) {
                emblems.insert(p.clone(), glyph);
                favorites.push(Place { key, label: tr(label).into(), loc: Location::Dir(p), glyph });
            }
        }
    }
    // Apply the user's drag-and-drop order (unknown entries keep their default place).
    let order: Vec<&str> = settings.favorites_order.split(',').collect();
    favorites[1..].sort_by_key(|p| order.iter().position(|k| *k == p.key).unwrap_or(usize::MAX));
    (favorites, emblems, volumes::quick_list())
}

fn start_location(settings: &Settings) -> Location {
    let home = || dirs::home_dir().map_or(Location::Computer, Location::Dir);
    match settings.start_in {
        StartIn::Home => home(),
        StartIn::Computer => Location::Computer,
        StartIn::Last => Some(PathBuf::from(&settings.last_dir)).filter(|p| p.is_dir()).map_or_else(home, Location::Dir),
    }
}

/// Work that does not need the GPU: done on a thread while the OpenGL window is
/// being created (~170 ms of driver time), instead of after it.
pub struct Preload {
    fonts: theme::FontBytes,
    places: (Vec<Place>, HashMap<PathBuf, Glyph>, Vec<Volume>),
    history: crate::core::history::History,
    window: Window,
}

pub fn preload(settings: &Settings, start: Option<PathBuf>) -> Preload {
    i18n::set(settings.language);
    let loc = start.map(Location::Dir).unwrap_or_else(|| start_location(settings));
    Preload {
        fonts: theme::read_fonts(),
        places: places(settings),
        history: crate::core::history::History::load(),
        window: Window::new(loc, settings),
    }
}

/// One Nautix window: its tabs (each a full [`Browser`]) and which one is shown.
pub struct Window {
    pub tabs: Vec<Browser>,
    pub active: usize,
    /// Last title sent to the OS (avoids a viewport command every frame).
    pub title: String,
    /// Frames left in which the window asks to be brought to the front.
    pub focus_frames: u8,
    /// Last time tabs were switched/opened/closed (keeps the dots fully visible briefly).
    pub tabs_used: Option<std::time::Instant>,
    /// Where the tab dots were drawn last frame (wheel there switches tabs, never scrolls).
    pub dots_rect: Option<egui::Rect>,
}

impl Window {
    pub fn new(loc: Location, s: &Settings) -> Self {
        Window { tabs: vec![Browser::new(loc, s)], active: 0, title: String::new(), focus_frames: 0, tabs_used: None, dots_rect: None }
    }

    pub fn browsers_mut(&mut self) -> impl Iterator<Item = &mut Browser> {
        self.tabs.iter_mut()
    }
}

struct ExtraWindow {
    id: ViewportId,
    win: Window,
    open: bool,
}

pub struct NautixApp {
    shared: Shared,
    main: Window,
    extra: Vec<ExtraWindow>,
    next_window: u64,
    ipc: Option<Receiver<Option<PathBuf>>>,
    saved: Settings,
    applied_style: Option<(bool, [u8; 3])>,
    applied_zoom: f32,
    applied_lang: Option<i18n::Lang>,
    listing_key: (SortKey, bool, bool, bool),
    frame_fix_count: usize,
    frame_fix_frames: u8,
}

impl NautixApp {
    pub fn new(cc: &eframe::CreationContext<'_>, settings: Settings, pre: Preload) -> Self {
        let Preload { fonts, places, history, window: main } = pre;
        theme::install_fonts(&cc.egui_ctx, fonts);
        // We own Ctrl+/-: it resizes icons instead of zooming the whole UI.
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        i18n::set(settings.language);
        let ipc = if settings.single_instance {
            let ctx = cc.egui_ctx.clone();
            crate::core::ipc::serve(move || ctx.request_repaint())
        } else {
            None
        };
        let mut shared = Shared {
            started_renderer: settings.renderer,
            settings: settings.clone(),
            clipboard: None,
            thumbs: Thumbs::new(&cc.egui_ctx),
            history,
            jobs: {
                let ctx = cc.egui_ctx.clone();
                crate::core::ops::Jobs::new(move || ctx.request_repaint())
            },
            undo: crate::core::ops::UndoStack::default(),
            sysicons: SysIcons::new(&cc.egui_ctx),
            default_fm: crate::core::integration::is_default(),
            integration_error: None,
            prefs_open: false,
            prefs_viewport: None,
            prefs_tab: PrefsTab::General,
            logo: None,
            favorites: Vec::new(),
            drives: Vec::new(),
            emblems: HashMap::new(),
            new_windows: Vec::new(),
            dragging_favorite: None,
            drag: None,
            drop_target: None,
            scale_edit: None,
            capturing_shortcut: None,
            item_rects: HashMap::new(),
            drag_flyers: Vec::new(),
            drag_started_at: None,
            drag_needs_capture: false,
            pal: Palette::new(false, ACCENTS[0].1),
        };
        (shared.favorites, shared.emblems, shared.drives) = places;
        NautixApp {
            listing_key: settings.listing_key(),
            applied_lang: Some(settings.language),
            saved: settings,
            shared,
            main,
            extra: Vec::new(),
            next_window: 1,
            ipc,
            applied_style: None,
            applied_zoom: 0.0,
            frame_fix_count: 0,
            frame_fix_frames: 0,
        }
    }

    /// Applies settings that affect the whole app (theme, accent, zoom, language, sorting).
    fn sync_settings(&mut self, ctx: &egui::Context) {
        let st = &self.shared.settings;
        let sys = crate::core::systheme::current(ctx);
        let pref = match st.theme {
            ThemeMode::System => match sys.dark {
                Some(true) => egui::ThemePreference::Dark,
                Some(false) => egui::ThemePreference::Light,
                None => egui::ThemePreference::System,
            },
            ThemeMode::Light => egui::ThemePreference::Light,
            ThemeMode::Dark => egui::ThemePreference::Dark,
        };
        if ctx.options(|o| o.theme_preference) != pref {
            ctx.options_mut(|o| o.theme_preference = pref);
        }
        let dark = ctx.theme() == egui::Theme::Dark;
        let accent = ACCENTS.get(st.accent).map_or_else(|| sys.accent.unwrap_or(ACCENTS[0].1), |a| a.1);
        self.shared.pal = Palette::new(dark, accent);
        if self.applied_style != Some((dark, accent)) {
            self.applied_style = Some((dark, accent));
            theme::apply_style(ctx, &self.shared.pal);
        }
        if self.applied_zoom != st.ui_scale {
            self.applied_zoom = st.ui_scale;
            ctx.set_zoom_factor(st.ui_scale);
        }
        if self.applied_lang != Some(st.language) {
            self.applied_lang = Some(st.language);
            i18n::set(st.language);
            self.shared.rebuild_places();
            self.for_each_browser(|b, s| b.reload(s));
        }
        let mem = self.shared.settings.memory;
        self.shared.thumbs.set_capacity(mem.thumbnails());
        self.shared.sysicons.set_capacity(mem.icons());
        let key = self.shared.settings.listing_key();
        if key != self.listing_key {
            self.listing_key = key;
            self.for_each_browser(|b, s| b.refilter(s));
        }
    }

    fn for_each_browser(&mut self, mut f: impl FnMut(&mut Browser, &Settings)) {
        for b in self.main.browsers_mut() {
            f(b, &self.shared.settings);
        }
        for w in &mut self.extra {
            for b in w.win.browsers_mut() {
                f(b, &self.shared.settings);
            }
        }
    }

    /// Background file operations that finished: record them for undo, tell the
    /// window that started them, and refresh every window (they may show the folders).
    fn finish_jobs(&mut self) {
        let finished = self.shared.jobs.poll();
        if finished.is_empty() {
            return;
        }
        for done in &finished {
            if let Some(op) = done.op.clone() {
                self.shared.undo.file(done.kind, op);
            }
        }
        self.for_each_browser(|b, s| b.reload(s));
        for done in &finished {
            let settings = &self.shared.settings;
            let all = self.main.tabs.iter_mut().chain(self.extra.iter_mut().flat_map(|w| w.win.tabs.iter_mut()));
            for b in all.filter(|b| b.id == done.browser) {
                b.finish_job(done, settings);
            }
        }
    }

    /// "Remember last size": keep the main window's size (not while maximized or
    /// in the middle of a resize drag, so the settings file isn't rewritten every frame).
    fn remember_size(&mut self, ctx: &egui::Context) {
        if self.shared.settings.window_size != WindowSize::Remember {
            return;
        }
        let (rect, maximized, busy) =
            ctx.input(|i| (i.viewport().inner_rect, i.viewport().maximized.unwrap_or(false), i.pointer.any_down()));
        let Some(rect) = rect else { return };
        if maximized || busy {
            return;
        }
        let size = rect.size() * ctx.zoom_factor();
        let st = &mut self.shared.settings;
        if (size.x - st.window_w).abs() >= 1.0 || (size.y - st.window_h).abs() >= 1.0 {
            st.window_w = size.x.round();
            st.window_h = size.y.round();
        }
    }

    fn open_requested_windows(&mut self) {
        if let Some(rx) = &self.ipc {
            while let Ok(dir) = rx.try_recv() {
                let loc = dir.map(Location::Dir).unwrap_or_else(|| self.shared.start_location());
                self.shared.new_windows.push(loc);
            }
        }
        for loc in std::mem::take(&mut self.shared.new_windows) {
            let id = ViewportId::from_hash_of(("nautix-window", self.next_window));
            self.next_window += 1;
            let mut win = Window::new(loc, &self.shared.settings);
            // Like Explorer: a window opened with Win+E (or a second launch) comes to the front.
            win.focus_frames = 4;
            self.extra.push(ExtraWindow { id, win, open: true });
        }
    }
}

/// Viewport settings shared by every Nautix window: borderless, transparent corners.
pub fn window_builder(s: &Settings) -> ViewportBuilder {
    ViewportBuilder::default()
        .with_title("Nautix")
        .with_app_id("nautix")
        .with_inner_size([s.window_w, s.window_h])
        .with_maximized(s.window_size == WindowSize::Maximized)
        .with_min_inner_size([640.0, 400.0])
        .with_decorations(s.system_titlebar)
        .with_transparent(!s.system_titlebar)
        .with_drag_and_drop(true)
        .with_icon(icons::window_icon())
}

impl eframe::App for NautixApp {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.sync_settings(ctx);
        self.open_requested_windows();

        crate::ui::draw_window(ctx, &mut self.main, &mut self.shared, true);

        let shared = &mut self.shared;
        for w in &mut self.extra {
            let builder = window_builder(&shared.settings);
            ctx.show_viewport_immediate(w.id, builder, |ctx, _class| {
                crate::ui::draw_window(ctx, &mut w.win, shared, false);
                if ctx.input(|i| i.viewport().close_requested()) {
                    w.open = false;
                }
            });
        }
        self.extra.retain(|w| w.open);
        self.finish_jobs();
        self.remember_size(ctx);

        // New windows appear one frame after they are requested: re-apply the
        // native frame settings for a few frames whenever the window count changes.
        let count = self.extra.len() + 1;
        if count != self.frame_fix_count {
            self.frame_fix_count = count;
            self.frame_fix_frames = 5;
        }
        if self.frame_fix_frames > 0 && !self.shared.settings.system_titlebar {
            self.frame_fix_frames -= 1;
            crate::ui::chrome::fix_native_frames();
            ctx.request_repaint();
        }

        if self.shared.settings != self.saved {
            self.shared.settings.save();
            self.saved = self.shared.settings.clone();
        }
    }
}
