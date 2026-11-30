//! Configurable keyboard shortcuts. Defaults live here; the user's overrides are
//! stored in the settings file as `key.<id>=Ctrl+Shift+N`.

use crate::core::settings::Settings;
use eframe::egui::{InputState, Key, Modifiers};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cmd {
    NewWindow,
    NewTab,
    CloseTab,
    NextTab,
    PrevTab,
    Back,
    Forward,
    Up,
    Refresh,
    ToggleHidden,
    EditAddress,
    Search,
    Settings,
    ViewIcons,
    ViewList,
    ViewThumbs,
    NewFolder,
    Rename,
    Trash,
    SelectAll,
    Preview,
    Properties,
    Undo,
    Redo,
}

/// (command, settings id, label, default binding)
pub const ALL: [(Cmd, &str, &str, &str); 24] = [
    (Cmd::NewWindow, "new_window", "New Window", "Ctrl+N"),
    (Cmd::NewTab, "new_tab", "New Tab", "Ctrl+T"),
    (Cmd::CloseTab, "close_tab", "Close Tab", "Ctrl+W"),
    (Cmd::NextTab, "next_tab", "Next Tab", "Ctrl+Tab"),
    (Cmd::PrevTab, "prev_tab", "Previous Tab", "Ctrl+Shift+Tab"),
    (Cmd::Back, "back", "Back", "Alt+ArrowLeft"),
    (Cmd::Forward, "forward", "Forward", "Alt+ArrowRight"),
    (Cmd::Up, "up", "Parent Folder", "Alt+ArrowUp"),
    (Cmd::Refresh, "refresh", "Reload", "F5"),
    (Cmd::ToggleHidden, "toggle_hidden", "Show Hidden Files", "Ctrl+H"),
    (Cmd::EditAddress, "edit_address", "Edit Address", "Ctrl+L"),
    (Cmd::Search, "search", "Search", "Ctrl+F"),
    (Cmd::Settings, "settings", "Settings…", "Ctrl+Comma"),
    (Cmd::ViewIcons, "view_icons", "as Icons", "Ctrl+1"),
    (Cmd::ViewList, "view_list", "as List", "Ctrl+2"),
    (Cmd::ViewThumbs, "view_thumbs", "as Thumbnails", "Ctrl+3"),
    (Cmd::NewFolder, "new_folder", "New Folder", "Ctrl+Shift+N"),
    (Cmd::Rename, "rename", "Rename", "F2"),
    (Cmd::Trash, "trash", "Move to Trash", "Delete"),
    (Cmd::SelectAll, "select_all", "Select All", "Ctrl+A"),
    (Cmd::Preview, "preview", "Quick Look", "Space"),
    (Cmd::Properties, "properties", "Properties", "Alt+Enter"),
    (Cmd::Undo, "undo", "Undo", "Ctrl+Z"),
    (Cmd::Redo, "redo", "Redo", "Ctrl+Y"),
];

/// "Ctrl+Shift+N" -> (modifiers, key).
pub fn parse(text: &str) -> Option<(Modifiers, Key)> {
    let mut m = Modifiers::NONE;
    let mut key = None;
    for part in text.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "cmd" => m |= Modifiers::COMMAND,
            "shift" => m |= Modifiers::SHIFT,
            "alt" => m |= Modifiers::ALT,
            _ => key = Key::from_name(part),
        }
    }
    key.map(|k| (m, k))
}

pub fn format(m: Modifiers, k: Key) -> String {
    let mut s = String::new();
    if m.command || m.ctrl {
        s.push_str("Ctrl+");
    }
    if m.shift {
        s.push_str("Shift+");
    }
    if m.alt {
        s.push_str("Alt+");
    }
    s.push_str(k.name());
    s
}

/// Current binding text for a command (user override or default).
pub fn binding_text(st: &Settings, id: &str, default: &str) -> String {
    st.shortcuts.get(id).cloned().unwrap_or_else(|| default.to_string())
}

/// Resolved bindings, built once per frame.
pub struct Keymap(Vec<(Cmd, Modifiers, Key)>);

impl Keymap {
    pub fn new(st: &Settings) -> Self {
        Keymap(ALL.iter().filter_map(|(c, id, _, d)| parse(&binding_text(st, id, d)).map(|(m, k)| (*c, m, k))).collect())
    }

    /// True (and the key is consumed) if the shortcut for `cmd` was pressed.
    pub fn hit(&self, i: &mut InputState, cmd: Cmd) -> bool {
        self.0.iter().any(|(c, m, k)| *c == cmd && i.consume_key(*m, *k))
    }
}
