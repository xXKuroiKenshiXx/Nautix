//! Per-window navigation state and the actions a user can perform on it.
//! The UI only *reads* this state and emits [`Action`]s; all mutations happen here.

use crate::core::fsops::{self, Entry};
use crate::core::i18n::{tr, trf};
use crate::core::props::{FolderScan, Info};
use crate::core::quicklook;
use crate::core::settings::{Settings, SortKey};
use crate::core::volumes::{self, Volume};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::time::Instant;

#[derive(Clone, PartialEq, Debug)]
pub enum Location {
    /// "This PC": drives and user folders.
    Computer,
    Dir(PathBuf),
}

impl Location {
    pub fn title(&self) -> String {
        match self {
            Location::Computer => tr("This PC").into(),
            Location::Dir(p) => fsops::display_name(p),
        }
    }

    pub fn dir(&self) -> Option<&Path> {
        match self {
            Location::Dir(p) => Some(p),
            Location::Computer => None,
        }
    }
}

pub enum Dialog {
    NewFolder(String),
    Rename(PathBuf, String),
    ConfirmRun(PathBuf),
    About,
    Properties(Box<PropsView>),
    /// Built-in preview (used when QuickLook is not available).
    Preview(PathBuf),
}

pub struct PropsView {
    pub info: Info,
    /// Running total for folders.
    pub scan: Option<FolderScan>,
}

pub enum Action {
    Navigate(Location),
    Open(usize),
    OpenVolume(usize),
    Run(PathBuf),
    Back,
    Forward,
    Up,
    Refresh,
    Trash,
    Copy(bool),
    Paste,
    StartRename,
    StartNewFolder,
    CreateFolder(String),
    Rename(PathBuf, String),
    OpenTerminal,
    NewWindow,
    /// Properties of an item (`None` = the current folder).
    Properties(Option<usize>),
    PropertiesOf(PathBuf),
    /// Selection mode: tap to check items; checks survive folder changes.
    ToggleSelectMode,
    ToggleMark(PathBuf),
    ClearMarks,
    /// Move (or copy) items into a folder — drag and drop and "Move to".
    MoveItems {
        paths: Vec<PathBuf>,
        dest: PathBuf,
        copy: bool,
    },
    /// Move the current targets (checked or selected items) into `dest`.
    MoveTargetsTo(PathBuf),
    /// Create a folder here, move the targets into it, then rename it.
    MoveToNewFolder,
    /// Files dropped from another app (e.g. Explorer): copied into this folder.
    ImportDropped(Vec<PathBuf>),
    NativeProperties(PathBuf),
    /// Space bar preview of an item.
    Preview(usize),
}

/// Files copied or cut, shared by every window.
pub type Clipboard = Option<(Vec<PathBuf>, bool)>;

pub struct Browser {
    pub loc: Location,
    pub entries: Vec<Entry>,
    /// Indices into `entries` after filtering and sorting.
    pub visible: Vec<usize>,
    /// Indices into `visible`.
    pub selected: HashSet<usize>,
    pub anchor: Option<usize>,
    back: Vec<Location>,
    fwd: Vec<Location>,
    pub search: String,
    pub search_focus: bool,
    pub path_edit: Option<String>,
    /// Select the whole address text on the next frame (fresh edit).
    pub path_select_all: bool,
    pub toast: Option<(String, Instant)>,
    pub dialog: Option<Dialog>,
    pub dialog_focus: bool,
    pub cols: usize,
    pub scroll_to: Option<usize>,
    pub free: Option<u64>,
    pub volumes: Vec<Volume>,
    volumes_rx: Option<Receiver<Vec<Volume>>>,
    pub title: String,
    pub select_mode: bool,
    /// Checked items in selection mode, in the order they were checked.
    pub marked: Vec<PathBuf>,
}

impl Browser {
    pub fn new(loc: Location, s: &Settings) -> Self {
        let mut b = Browser {
            loc: Location::Computer,
            entries: Vec::new(),
            visible: Vec::new(),
            selected: HashSet::new(),
            anchor: None,
            back: Vec::new(),
            fwd: Vec::new(),
            search: String::new(),
            search_focus: false,
            path_edit: None,
            path_select_all: false,
            toast: None,
            dialog: None,
            dialog_focus: false,
            cols: 1,
            scroll_to: None,
            free: None,
            volumes: Vec::new(),
            volumes_rx: None,
            title: String::new(),
            select_mode: false,
            marked: Vec::new(),
        };
        if !b.load(loc, s) {
            let home = dirs::home_dir().map_or(Location::Computer, Location::Dir);
            b.load(home, s);
        }
        b
    }

    pub fn can_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn can_forward(&self) -> bool {
        !self.fwd.is_empty()
    }

    // ------------------------------------------------------------ loading

    fn load(&mut self, loc: Location, s: &Settings) -> bool {
        match &loc {
            Location::Computer => {
                self.entries.clear();
                self.volumes = volumes::quick_list();
                let (tx, rx) = channel();
                std::thread::spawn(move || {
                    let _ = tx.send(volumes::full_list());
                });
                self.volumes_rx = Some(rx);
                self.free = None;
            }
            Location::Dir(p) => match fsops::list_dir(p) {
                Ok(entries) => {
                    self.entries = entries;
                    self.free = volumes::free_space(p);
                }
                Err(e) => {
                    self.notify(format!("{} “{}”: {e}", tr("Cannot open"), fsops::display_name(p)));
                    return false;
                }
            },
        }
        self.loc = loc;
        self.search.clear();
        self.refilter(s);
        true
    }

    pub fn volumes_loading(&self) -> bool {
        self.volumes_rx.is_some()
    }

    /// Picks up capacity data from the background query. Returns true while still pending.
    pub fn poll_volumes(&mut self) -> bool {
        let Some(rx) = &self.volumes_rx else { return false };
        match rx.try_recv() {
            Ok(v) => {
                self.volumes = v;
                self.volumes_rx = None;
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(_) => {
                self.volumes_rx = None;
                false
            }
        }
    }

    pub fn refilter(&mut self, s: &Settings) {
        let q = self.search.to_lowercase();
        let es = &self.entries;
        let mut v: Vec<usize> =
            (0..es.len()).filter(|&i| (s.show_hidden || !es[i].hidden) && (q.is_empty() || es[i].lower.contains(&q))).collect();
        v.sort_by(|&a, &b| {
            let (a, b) = (&es[a], &es[b]);
            let dirs = if s.folders_first { b.is_dir.cmp(&a.is_dir) } else { std::cmp::Ordering::Equal };
            let key = match s.sort {
                SortKey::Name => fsops::natural_cmp(&a.lower, &b.lower),
                SortKey::Modified => a.modified.cmp(&b.modified),
                SortKey::Size => a.size.cmp(&b.size),
                SortKey::Kind => a.ext.cmp(&b.ext),
            }
            .then_with(|| fsops::natural_cmp(&a.lower, &b.lower));
            dirs.then(if s.sort_desc { key.reverse() } else { key })
        });
        self.visible = v;
        self.selected.clear();
        self.anchor = None;
    }

    /// Re-reads the current location, keeping the selection where possible.
    pub fn reload(&mut self, s: &Settings) {
        let sel: HashSet<PathBuf> = self.selected_paths().into_iter().collect();
        let search = std::mem::take(&mut self.search);
        let loc = self.loc.clone();
        self.load(loc, s);
        self.search = search;
        self.refilter(s);
        for (vi, &ei) in self.visible.iter().enumerate() {
            if sel.contains(&self.entries[ei].path) {
                self.selected.insert(vi);
            }
        }
    }

    // ------------------------------------------------------------ navigation

    pub fn navigate(&mut self, loc: Location, s: &Settings) {
        if loc == self.loc {
            return;
        }
        let prev = self.loc.clone();
        if self.load(loc, s) {
            self.back.push(prev);
            self.fwd.clear();
        }
    }

    fn go_back(&mut self, s: &Settings) {
        if let Some(l) = self.back.pop() {
            let cur = self.loc.clone();
            if self.load(l, s) {
                self.fwd.push(cur);
            }
        }
    }

    fn go_forward(&mut self, s: &Settings) {
        if let Some(l) = self.fwd.pop() {
            let cur = self.loc.clone();
            if self.load(l, s) {
                self.back.push(cur);
            }
        }
    }

    /// Parent folder; from a drive root, goes to "This PC" (like Explorer).
    fn go_up(&mut self, s: &Settings) {
        let Location::Dir(cur) = self.loc.clone() else { return };
        match cur.parent() {
            Some(parent) => {
                self.navigate(Location::Dir(parent.to_path_buf()), s);
                if let Some(vi) = self.visible.iter().position(|&i| self.entries[i].path == cur) {
                    self.select_only(vi);
                }
            }
            None => self.navigate(Location::Computer, s),
        }
    }

    // ------------------------------------------------------------ selection

    pub fn select_only(&mut self, vi: usize) {
        self.selected.clear();
        self.selected.insert(vi);
        self.anchor = Some(vi);
        self.scroll_to = Some(vi);
    }

    pub fn click_item(&mut self, vi: usize, ctrl: bool, shift: bool) {
        if ctrl {
            if !self.selected.remove(&vi) {
                self.selected.insert(vi);
            }
            self.anchor = Some(vi);
        } else if shift {
            let a = self.anchor.unwrap_or(vi);
            self.selected = (a.min(vi)..=a.max(vi)).collect();
        } else {
            self.select_only(vi);
            self.scroll_to = None;
        }
    }

    pub fn select_all(&mut self) {
        self.selected = (0..self.visible.len()).collect();
    }

    pub fn entry(&self, vi: usize) -> Option<&Entry> {
        self.visible.get(vi).map(|&ei| &self.entries[ei])
    }

    pub fn is_marked(&self, p: &Path) -> bool {
        self.marked.iter().any(|m| m == p)
    }

    /// What actions apply to: checked items in selection mode, otherwise the selection.
    pub fn targets(&self) -> Vec<PathBuf> {
        if self.select_mode && !self.marked.is_empty() {
            self.marked.clone()
        } else {
            self.selected_paths()
        }
    }

    pub fn selected_paths(&self) -> Vec<PathBuf> {
        let mut v: Vec<usize> = self.selected.iter().copied().collect();
        v.sort_unstable();
        v.into_iter().filter_map(|vi| self.entry(vi).map(|e| e.path.clone())).collect()
    }

    pub fn notify(&mut self, msg: String) {
        self.toast = Some((msg, Instant::now()));
    }

    // ------------------------------------------------------------ actions

    pub fn apply(&mut self, a: Action, s: &Settings, clip: &mut Clipboard, new_windows: &mut Vec<Location>) {
        match a {
            Action::Navigate(l) => self.navigate(l, s),
            Action::Open(vi) => self.open(vi, s),
            Action::OpenVolume(i) => {
                if let Some(v) = self.volumes.get(i) {
                    self.navigate(Location::Dir(v.root.clone()), s);
                }
            }
            Action::Run(p) => {
                if let Err(e) = open::that_detached(&p) {
                    self.notify(format!("{} “{}”: {e}", tr("Cannot open"), fsops::display_name(&p)));
                }
            }
            Action::Back => self.go_back(s),
            Action::Forward => self.go_forward(s),
            Action::Up => self.go_up(s),
            Action::Refresh => self.reload(s),
            Action::Trash => self.trash(s),
            Action::ToggleSelectMode => {
                self.select_mode = !self.select_mode;
                self.marked.clear();
            }
            Action::ToggleMark(p) => {
                if let Some(i) = self.marked.iter().position(|m| *m == p) {
                    self.marked.remove(i);
                } else {
                    self.marked.push(p);
                }
            }
            Action::ClearMarks => self.marked.clear(),
            Action::MoveItems { paths, dest, copy } => self.move_items(&paths, &dest, copy, s),
            Action::MoveTargetsTo(dest) => {
                let paths = self.targets();
                self.move_items(&paths, &dest, false, s);
            }
            Action::MoveToNewFolder => self.move_to_new_folder(s),
            Action::ImportDropped(paths) => {
                if let Some(dir) = self.loc.dir().map(Path::to_path_buf) {
                    self.move_items(&paths, &dir, true, s);
                }
            }
            Action::Copy(cut) => {
                let paths = self.targets();
                if !paths.is_empty() {
                    let msg = if cut { "{n} item(s) cut" } else { "{n} item(s) copied" };
                    self.notify(trf(msg, &[("n", paths.len().to_string())]));
                    *clip = Some((paths, cut));
                }
            }
            Action::Paste => self.paste(s, clip),
            Action::StartRename => {
                if let Some(p) = self.selected_paths().into_iter().next() {
                    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    self.dialog = Some(Dialog::Rename(p, name));
                    self.dialog_focus = true;
                }
            }
            Action::StartNewFolder => {
                if self.loc.dir().is_some() {
                    self.dialog = Some(Dialog::NewFolder(tr("untitled folder").into()));
                    self.dialog_focus = true;
                }
            }
            Action::CreateFolder(name) => {
                let Some(dir) = self.loc.dir().map(Path::to_path_buf) else { return };
                if fsops::validate_name(&name).is_some() {
                    return;
                }
                let to = dir.join(&name);
                self.finish_dialog(std::fs::create_dir(&to).map(|_| to), s);
            }
            Action::Rename(from, name) => {
                if fsops::validate_name(&name).is_some() {
                    return;
                }
                let to = from.with_file_name(&name);
                let same = to.to_string_lossy().to_lowercase() == from.to_string_lossy().to_lowercase();
                let res = if to.exists() && !same {
                    Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, tr("An item with that name already exists")))
                } else {
                    std::fs::rename(&from, &to).map(|_| to)
                };
                self.finish_dialog(res, s);
            }
            Action::OpenTerminal => {
                let dir = self.loc.dir().map(Path::to_path_buf).or_else(dirs::home_dir);
                if let Some(dir) = dir {
                    if let Err(e) = fsops::open_terminal(&dir) {
                        self.notify(format!("{}: {e}", tr("Could not open a terminal")));
                    }
                }
            }
            Action::NewWindow => new_windows.push(self.loc.clone()),
            Action::Properties(vi) => {
                let path = match vi {
                    Some(vi) => self.entry(vi).map(|e| e.path.clone()),
                    None => self.loc.dir().map(Path::to_path_buf),
                };
                if let Some(p) = path {
                    self.open_properties(&p);
                }
            }
            Action::PropertiesOf(p) => self.open_properties(&p),
            Action::NativeProperties(p) => {
                if !crate::core::props::open_native(&p) {
                    self.notify(tr("Could not open Properties").into());
                }
            }
            Action::Preview(vi) => {
                let Some(path) = self.entry(vi).map(|e| e.path.clone()) else { return };
                if !(s.use_quicklook && quicklook::toggle(&path)) {
                    self.dialog = Some(Dialog::Preview(path));
                }
            }
        }
    }

    fn open_properties(&mut self, path: &Path) {
        match Info::read(path) {
            Ok(info) => {
                let scan = info.is_dir.then(|| FolderScan::start(path));
                self.dialog = Some(Dialog::Properties(Box::new(PropsView { info, scan })));
            }
            Err(e) => self.notify(format!("{} “{}”: {e}", tr("Cannot open"), fsops::display_name(path))),
        }
    }

    fn open(&mut self, vi: usize, s: &Settings) {
        let Some(e) = self.entry(vi).cloned() else { return };
        if e.is_dir {
            self.navigate(Location::Dir(e.path), s);
        } else if s.confirm_exec && fsops::is_executable(&e.ext) {
            self.dialog = Some(Dialog::ConfirmRun(e.path));
        } else if let Err(err) = open::that_detached(&e.path) {
            self.notify(format!("{} “{}”: {err}", tr("Cannot open"), e.label));
        }
    }

    fn trash(&mut self, s: &Settings) {
        let paths = self.targets();
        self.marked.retain(|m| !paths.contains(m));
        if paths.is_empty() {
            return;
        }
        match trash::delete_all(&paths) {
            Ok(()) => self.notify(trf("{n} item(s) moved to Trash", &[("n", paths.len().to_string())])),
            Err(e) => self.notify(format!("{}: {e}", tr("Could not move to Trash"))),
        }
        self.reload(s);
        self.selected.clear();
    }

    /// Moves (or copies) `paths` into `dest`, never overwriting. Checked items that
    /// were moved are unchecked.
    fn move_items(&mut self, paths: &[PathBuf], dest: &Path, copy: bool, s: &Settings) {
        let mut moved = 0;
        let mut errors = 0;
        for src in paths {
            if src.parent() == Some(dest) && !copy {
                continue;
            }
            match fsops::paste(src, dest, !copy) {
                Ok(()) => moved += 1,
                Err(_) => errors += 1,
            }
        }
        if !copy {
            self.marked.retain(|m| !paths.contains(m));
        }
        if errors > 0 {
            self.notify(trf("{n} item(s) could not be moved", &[("n", errors.to_string())]));
        } else if moved > 0 {
            let msg = if copy { "{n} item(s) copied to “{dest}”" } else { "{n} item(s) moved to “{dest}”" };
            self.notify(trf(msg, &[("n", moved.to_string()), ("dest", fsops::display_name(dest))]));
        }
        self.reload(s);
    }

    fn move_to_new_folder(&mut self, s: &Settings) {
        let Some(dir) = self.loc.dir().map(Path::to_path_buf) else { return };
        let paths = self.targets();
        if paths.is_empty() {
            return;
        }
        let base = tr("untitled folder");
        let mut folder = dir.join(base);
        for n in 2.. {
            if !folder.exists() {
                break;
            }
            folder = dir.join(format!("{base} {n}"));
        }
        if let Err(e) = std::fs::create_dir(&folder) {
            self.notify(e.to_string());
            return;
        }
        self.move_items(&paths, &folder, false, s);
        if let Some(vi) = self.visible.iter().position(|&i| self.entries[i].path == folder) {
            self.select_only(vi);
        }
        let name = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.dialog = Some(Dialog::Rename(folder, name));
        self.dialog_focus = true;
    }

    fn paste(&mut self, s: &Settings, clip: &mut Clipboard) {
        let (Some(dir), Some((paths, cut))) = (self.loc.dir().map(Path::to_path_buf), clip.clone()) else { return };
        let errors = paths.iter().filter(|src| fsops::paste(src, &dir, cut).is_err()).count();
        if cut {
            *clip = None;
        }
        if errors > 0 {
            self.notify(trf("{n} item(s) could not be pasted", &[("n", errors.to_string())]));
        }
        self.reload(s);
    }

    fn finish_dialog(&mut self, res: std::io::Result<PathBuf>, s: &Settings) {
        match res {
            Ok(target) => {
                self.dialog = None;
                self.reload(s);
                if let Some(vi) = self.visible.iter().position(|&i| self.entries[i].path == target) {
                    self.select_only(vi);
                }
            }
            Err(e) => self.notify(e.to_string()),
        }
    }
}
