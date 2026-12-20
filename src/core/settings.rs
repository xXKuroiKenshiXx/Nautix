//! User preferences, persisted as a small `key=value` text file in the
//! user's config folder. Unknown keys are ignored and every value is clamped,
//! so a damaged or hand-edited file can never put the app in a bad state.

use crate::core::i18n::Lang;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum View {
    Icons,
    List,
    Gallery,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum RendererKind {
    OpenGl,
    Vulkan,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SortKey {
    Name,
    Modified,
    Size,
    Kind,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum IconTheme {
    /// Icons from the operating system (Windows Shell).
    System,
    /// Nautix's built-in Finder-style icons.
    Builtin,
}

/// Look of the minimize / maximize / close buttons.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ButtonStyle {
    Mac,
    Windows,
    Gnome,
}

/// Size of new windows.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum WindowSize {
    /// The size the window had when it was last closed.
    Remember,
    /// Always `window_w` x `window_h`.
    Fixed,
    Maximized,
}

/// How much memory Nautix may use to keep things ready (previews, icons, folders).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MemoryUse {
    Low,
    Normal,
    High,
}

impl MemoryUse {
    pub fn thumbnails(self) -> usize {
        match self {
            MemoryUse::Low => 120,
            MemoryUse::Normal => 300,
            MemoryUse::High => 1200,
        }
    }
    pub fn icons(self) -> usize {
        match self {
            MemoryUse::Low => 200,
            MemoryUse::Normal => 600,
            MemoryUse::High => 2000,
        }
    }
    /// Folder listings kept for instant Back / Forward.
    pub fn folders(self) -> usize {
        match self {
            MemoryUse::Low => 0,
            MemoryUse::Normal => 16,
            MemoryUse::High => 64,
        }
    }
}

/// Where the tab dots sit.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum DotsPos {
    Content,
    Sidebar,
}

/// What the tab dots do while not in use.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum DotsFade {
    /// Fade to a faint state, never disappear.
    Dim,
    /// Fade out completely until hovered.
    Hide,
    /// Disappear immediately, no fade.
    Instant,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum StartIn {
    Home,
    Computer,
    Last,
}

pub const ACCENTS: [(&str, [u8; 3]); 8] = [
    ("Blue", [0, 122, 255]),
    ("Purple", [165, 80, 167]),
    ("Pink", [247, 79, 158]),
    ("Red", [255, 82, 87]),
    ("Orange", [247, 130, 27]),
    ("Yellow", [255, 198, 0]),
    ("Green", [98, 186, 70]),
    ("Graphite", [140, 140, 140]),
];

#[derive(Clone, PartialEq, Debug)]
pub struct Settings {
    // General
    pub language: Lang,
    pub start_in: StartIn,
    pub last_dir: String,
    pub single_click_open: bool,
    pub show_hidden: bool,
    pub show_extensions: bool,
    pub show_drives: bool,
    // Appearance
    pub theme: ThemeMode,
    pub accent: usize,
    pub icon_theme: IconTheme,
    pub button_style: ButtonStyle,
    /// Window buttons on the left (macOS) or on the right (Windows, GNOME).
    pub buttons_left: bool,
    /// Use the desktop's own title bar and borders (GNOME/KDE decorations).
    pub system_titlebar: bool,
    pub corner_radius: f32,
    pub ui_scale: f32,
    pub sidebar_width: f32,
    pub window_size: WindowSize,
    /// Window size in logical pixels (remembered or fixed).
    pub window_w: f32,
    pub window_h: f32,
    pub show_pathbar: bool,
    /// Breadcrumb address bar in the toolbar (otherwise just the folder name).
    pub show_addressbar: bool,
    pub dots_pos: DotsPos,
    /// Shortcut overrides: command id -> "Ctrl+Shift+N".
    pub shortcuts: std::collections::BTreeMap<String, String>,
    pub dots_fade: DotsFade,
    /// Ctrl + mouse wheel resizes smoothly (animated) instead of in instant steps.
    pub smooth_zoom: bool,
    pub memory: MemoryUse,
    pub show_statusbar: bool,
    // Views
    pub view: View,
    pub icon_size: f32,
    pub thumb_size: f32,
    pub list_row: f32,
    pub thumbnails: bool,
    /// Space bar previews through the QuickLook app when it is installed.
    pub use_quicklook: bool,
    /// Sidebar favorites order (keys, comma separated). Home is always first.
    pub favorites_order: String,
    pub sort: SortKey,
    pub sort_desc: bool,
    pub folders_first: bool,
    // Performance
    pub renderer: RendererKind,
    pub vsync: bool,
    pub single_instance: bool,
    // Security
    pub confirm_exec: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: Lang::Auto,
            start_in: StartIn::Home,
            last_dir: String::new(),
            single_click_open: false,
            show_hidden: false,
            show_extensions: true,
            show_drives: true,
            theme: ThemeMode::System,
            accent: if cfg!(target_os = "linux") { ACCENTS.len() } else { 0 },
            button_style: ButtonStyle::Mac,
            buttons_left: true,
            system_titlebar: cfg!(target_os = "linux"),
            icon_theme: if cfg!(windows) { IconTheme::System } else { IconTheme::Builtin },
            corner_radius: 12.0,
            ui_scale: 1.0,
            sidebar_width: 200.0,
            window_size: WindowSize::Remember,
            window_w: 1100.0,
            window_h: 700.0,
            show_pathbar: true,
            show_addressbar: true,
            dots_pos: DotsPos::Content,
            shortcuts: Default::default(),
            dots_fade: DotsFade::Dim,
            smooth_zoom: false,
            memory: MemoryUse::Normal,
            show_statusbar: true,
            view: View::Icons,
            icon_size: 64.0,
            thumb_size: 150.0,
            list_row: 26.0,
            thumbnails: true,
            use_quicklook: true,
            favorites_order: String::new(),
            sort: SortKey::Name,
            sort_desc: false,
            folders_first: true,
            renderer: RendererKind::OpenGl,
            vsync: true,
            single_instance: true,
            confirm_exec: true,
        }
    }
}

pub const WINDOW_W: std::ops::RangeInclusive<f32> = 640.0..=7680.0;
pub const WINDOW_H: std::ops::RangeInclusive<f32> = 400.0..=4320.0;
pub const ICON_RANGE: std::ops::RangeInclusive<f32> = 32.0..=160.0;
pub const THUMB_RANGE: std::ops::RangeInclusive<f32> = 96.0..=360.0;
pub const ROW_RANGE: std::ops::RangeInclusive<f32> = 20.0..=44.0;

fn path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("nautix").join("settings.conf"))
}

fn clamp(v: Option<f32>, default: f32, r: std::ops::RangeInclusive<f32>) -> f32 {
    v.filter(|x| x.is_finite()).unwrap_or(default).clamp(*r.start(), *r.end())
}

impl Settings {
    /// Fields that change the order or set of listed items.
    pub fn listing_key(&self) -> (SortKey, bool, bool, bool) {
        (self.sort, self.sort_desc, self.folders_first, self.show_hidden)
    }

    pub fn load() -> Self {
        let mut s = Settings::default();
        let d = Settings::default();
        let Some(text) = path().and_then(|p| std::fs::read_to_string(p).ok()) else { return s };
        for line in text.lines().take(200) {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            let b = v == "true";
            let f = v.parse::<f32>().ok();
            match k {
                "language" => {
                    s.language = match v {
                        "en" => Lang::En,
                        "es" => Lang::Es,
                        _ => Lang::Auto,
                    }
                }
                "start_in" => {
                    s.start_in = match v {
                        "computer" => StartIn::Computer,
                        "last" => StartIn::Last,
                        _ => StartIn::Home,
                    }
                }
                "last_dir" => s.last_dir = v.chars().take(4096).collect(),
                "single_click_open" => s.single_click_open = b,
                "show_hidden" => s.show_hidden = b,
                "show_extensions" => s.show_extensions = b,
                "show_drives" => s.show_drives = b,
                "theme" => {
                    s.theme = match v {
                        "light" => ThemeMode::Light,
                        "dark" => ThemeMode::Dark,
                        _ => ThemeMode::System,
                    }
                }
                "accent" => s.accent = v.parse::<usize>().unwrap_or(0).min(ACCENTS.len()),
                "button_style" => {
                    s.button_style = match v {
                        "windows" => ButtonStyle::Windows,
                        "gnome" => ButtonStyle::Gnome,
                        _ => ButtonStyle::Mac,
                    }
                }
                "buttons_left" => s.buttons_left = b,
                "system_titlebar" => s.system_titlebar = b,
                "icon_theme" => s.icon_theme = if v == "builtin" { IconTheme::Builtin } else { IconTheme::System },
                "corner_radius" => s.corner_radius = clamp(f, d.corner_radius, 0.0..=24.0),
                "ui_scale" => s.ui_scale = clamp(f, d.ui_scale, 0.75..=2.0),
                "sidebar_width" => s.sidebar_width = clamp(f, d.sidebar_width, 150.0..=320.0),
                "window_size" => {
                    s.window_size = match v {
                        "fixed" => WindowSize::Fixed,
                        "maximized" => WindowSize::Maximized,
                        _ => WindowSize::Remember,
                    }
                }
                "window_w" => s.window_w = clamp(f, d.window_w, WINDOW_W),
                "window_h" => s.window_h = clamp(f, d.window_h, WINDOW_H),
                "show_pathbar" => s.show_pathbar = b,
                "show_addressbar" => s.show_addressbar = b,
                k if k.starts_with("key.") && k.len() < 40 && v.len() < 40 => {
                    s.shortcuts.insert(k[4..].to_string(), v.to_string());
                }
                "dots_pos" => s.dots_pos = if v == "sidebar" { DotsPos::Sidebar } else { DotsPos::Content },
                "dots_fade" => {
                    s.dots_fade = match v {
                        "hide" => DotsFade::Hide,
                        "instant" => DotsFade::Instant,
                        _ => DotsFade::Dim,
                    }
                }
                "smooth_zoom" => s.smooth_zoom = b,
                "memory" => {
                    s.memory = match v {
                        "low" => MemoryUse::Low,
                        "high" => MemoryUse::High,
                        _ => MemoryUse::Normal,
                    }
                }
                "show_statusbar" => s.show_statusbar = b,
                "view" => {
                    s.view = match v {
                        "list" => View::List,
                        "gallery" => View::Gallery,
                        _ => View::Icons,
                    }
                }
                "icon_size" => s.icon_size = clamp(f, d.icon_size, ICON_RANGE),
                "thumb_size" => s.thumb_size = clamp(f, d.thumb_size, THUMB_RANGE),
                "list_row" => s.list_row = clamp(f, d.list_row, ROW_RANGE),
                "thumbnails" => s.thumbnails = b,
                "use_quicklook" => s.use_quicklook = b,
                "favorites_order" => s.favorites_order = v.chars().filter(|c| c.is_ascii_lowercase() || *c == ',').take(200).collect(),
                "sort" => {
                    s.sort = match v {
                        "modified" => SortKey::Modified,
                        "size" => SortKey::Size,
                        "kind" => SortKey::Kind,
                        _ => SortKey::Name,
                    }
                }
                "sort_desc" => s.sort_desc = b,
                "folders_first" => s.folders_first = b,
                "renderer" => s.renderer = if v == "vulkan" { RendererKind::Vulkan } else { RendererKind::OpenGl },
                "vsync" => s.vsync = b,
                "single_instance" => s.single_instance = b,
                "confirm_exec" => s.confirm_exec = b,
                _ => {}
            }
        }
        s
    }

    pub fn save(&self) {
        let Some(p) = path() else { return };
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let lines = [
            (
                "language",
                match self.language {
                    Lang::Auto => "auto",
                    Lang::En => "en",
                    Lang::Es => "es",
                }
                .to_string(),
            ),
            (
                "start_in",
                match self.start_in {
                    StartIn::Home => "home",
                    StartIn::Computer => "computer",
                    StartIn::Last => "last",
                }
                .to_string(),
            ),
            ("last_dir", self.last_dir.replace(['\n', '\r'], "")),
            ("single_click_open", self.single_click_open.to_string()),
            ("show_hidden", self.show_hidden.to_string()),
            ("show_extensions", self.show_extensions.to_string()),
            ("show_drives", self.show_drives.to_string()),
            (
                "theme",
                match self.theme {
                    ThemeMode::System => "system",
                    ThemeMode::Light => "light",
                    ThemeMode::Dark => "dark",
                }
                .to_string(),
            ),
            ("accent", self.accent.to_string()),
            (
                "button_style",
                match self.button_style {
                    ButtonStyle::Mac => "mac",
                    ButtonStyle::Windows => "windows",
                    ButtonStyle::Gnome => "gnome",
                }
                .to_string(),
            ),
            ("buttons_left", self.buttons_left.to_string()),
            ("system_titlebar", self.system_titlebar.to_string()),
            ("icon_theme", if self.icon_theme == IconTheme::Builtin { "builtin" } else { "system" }.to_string()),
            ("corner_radius", self.corner_radius.to_string()),
            ("ui_scale", self.ui_scale.to_string()),
            ("sidebar_width", self.sidebar_width.to_string()),
            (
                "window_size",
                match self.window_size {
                    WindowSize::Remember => "remember",
                    WindowSize::Fixed => "fixed",
                    WindowSize::Maximized => "maximized",
                }
                .to_string(),
            ),
            ("window_w", self.window_w.round().to_string()),
            ("window_h", self.window_h.round().to_string()),
            ("show_pathbar", self.show_pathbar.to_string()),
            ("show_addressbar", self.show_addressbar.to_string()),
            ("dots_pos", if self.dots_pos == DotsPos::Sidebar { "sidebar" } else { "content" }.to_string()),
            (
                "dots_fade",
                match self.dots_fade {
                    DotsFade::Dim => "dim",
                    DotsFade::Hide => "hide",
                    DotsFade::Instant => "instant",
                }
                .to_string(),
            ),
            ("smooth_zoom", self.smooth_zoom.to_string()),
            (
                "memory",
                match self.memory {
                    MemoryUse::Low => "low",
                    MemoryUse::Normal => "normal",
                    MemoryUse::High => "high",
                }
                .to_string(),
            ),
            ("show_statusbar", self.show_statusbar.to_string()),
            (
                "view",
                match self.view {
                    View::Icons => "icons",
                    View::List => "list",
                    View::Gallery => "gallery",
                }
                .to_string(),
            ),
            ("icon_size", self.icon_size.round().to_string()),
            ("thumb_size", self.thumb_size.round().to_string()),
            ("list_row", self.list_row.round().to_string()),
            ("thumbnails", self.thumbnails.to_string()),
            ("use_quicklook", self.use_quicklook.to_string()),
            ("favorites_order", self.favorites_order.clone()),
            (
                "sort",
                match self.sort {
                    SortKey::Name => "name",
                    SortKey::Modified => "modified",
                    SortKey::Size => "size",
                    SortKey::Kind => "kind",
                }
                .to_string(),
            ),
            ("sort_desc", self.sort_desc.to_string()),
            ("folders_first", self.folders_first.to_string()),
            ("renderer", if self.renderer == RendererKind::Vulkan { "vulkan" } else { "opengl" }.to_string()),
            ("vsync", self.vsync.to_string()),
            ("single_instance", self.single_instance.to_string()),
            ("confirm_exec", self.confirm_exec.to_string()),
        ];
        let mut text: String = lines.iter().map(|(k, v)| format!("{k}={v}\n")).collect();
        for (k, v) in &self.shortcuts {
            text.push_str(&format!("key.{k}={v}\n"));
        }
        // Write to a temp file then rename, so a crash never leaves a half-written file.
        let tmp = p.with_extension("tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, &p);
        }
    }
}
