//! Per-window navigation state and the actions a user can perform on it.
//! The UI only *reads* this state and emits [`Action`]s; all mutations happen here.

use crate::core::extras;
use crate::core::fsops::{self, Entry};
use crate::core::i18n::{tr, trf};
use crate::core::ops::{self, Done, Jobs, Kind, Op, UndoStack};
use crate::core::osclip;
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
    /// "Choose Folder…" for Move to: the folder being browsed.
    PickFolder(PathBuf),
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
    RunInTerminal(PathBuf),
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
    /// Open the folder picker for Move to.
    ChooseFolder,
    /// Files dropped from another app (e.g. Explorer): copied into this folder.
    ImportDropped(Vec<PathBuf>),
    Undo,
    Redo,
    /// Open a location in a new tab of this window.
    NewTab(Location),
    /// Open the folder at this visible index in a new tab.
    OpenInNewTab(usize),
    NativeProperties(PathBuf),
    /// Space bar preview of an item.
    Preview(usize),
    /// Terminal in a specific folder (folder item's context menu).
    OpenTerminalAt(PathBuf),
    /// Zip the current targets next to them.
    Compress,
    /// Extract archives into a folder (the current one for "Extract Here").
    ExtractTo { paths: Vec<PathBuf>, dest: PathBuf },
    /// Symbolic links to `paths` inside `dest`.
    MakeLinks { paths: Vec<PathBuf>, dest: PathBuf },
    /// Windows' own "Open with" dialog.
    OpenWithDialog(PathBuf),
    OpenWithApp(crate::core::extras::App),
    SetDefaultApp(crate::core::extras::App, String),
    RunScript(PathBuf),
    OpenScriptsFolder,
}

/// Files copied or cut, shared by every window.
pub type Clipboard = Option<(Vec<PathBuf>, bool)>;

/// Everything an action may need besides the window's own state.
pub struct Env<'a> {
    pub settings: &'a Settings,
    pub clipboard: &'a mut Clipboard,
    pub new_windows: &'a mut Vec<Location>,
    /// Tabs to open in the current window.
    pub new_tabs: &'a mut Vec<Location>,
    pub jobs: &'a Jobs,
    pub undo: &'a mut UndoStack,
}

static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

pub struct Browser {
    /// Identifies this window when background operations report back.
    pub id: u64,
    /// Text to put on the clipboard (set by Copy/Cut, consumed by the UI).
    pub copy_text: Option<String>,
    /// Recently listed folders, for instant Back / Forward (refreshed right after).
    cache: std::collections::HashMap<PathBuf, Vec<Entry>>,
    cache_order: std::collections::VecDeque<PathBuf>,
    /// Re-read the folder on the next frame (after showing a cached listing).
    refresh_pending: bool,
    /// Rubber-band selection: where the drag started, and what was selected before.
    pub band: Option<(eframe::egui::Pos2, HashSet<usize>, Vec<PathBuf>)>,
    /// Hit areas of the items drawn this frame (visible index, rect).
    pub hit_rects: Vec<(usize, eframe::egui::Rect)>,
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
            id: NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            copy_text: None,
            cache: std::collections::HashMap::new(),
            cache_order: std::collections::VecDeque::new(),
            refresh_pending: false,
            band: None,
            hit_rects: Vec::new(),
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
        self.load_with(loc, s, false)
    }

    /// Keeps a copy of a folder listing (bounded by Settings → Memory use).
    /// Moves the listing we are leaving into the Back/Forward cache — a move, not a
    /// copy, so leaving a 17 000-item folder costs nothing (bounded by Memory use).
    fn stash_current(&mut self, next: &Path, s: &Settings) {
        let max = s.memory.folders();
        let Location::Dir(cur) = &self.loc else { return };
        if max == 0 || cur.as_path() == next || self.entries.is_empty() {
            return;
        }
        let cur = cur.clone();
        let entries = std::mem::take(&mut self.entries);
        if self.cache.insert(cur.clone(), entries).is_none() {
            self.cache_order.push_back(cur);
        }
        while self.cache_order.len() > max {
            if let Some(old) = self.cache_order.pop_front() {
                self.cache.remove(&old);
            }
        }
    }

    /// Runs the deferred re-read after a cached listing was shown. Call once per frame.
    pub fn tick(&mut self, s: &Settings) {
        if std::mem::take(&mut self.refresh_pending) {
            self.reload(s);
        }
    }

    fn load_with(&mut self, loc: Location, s: &Settings, fresh: bool) -> bool {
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
            Location::Dir(p) if !fresh && self.cache.contains_key(p) => {
                // Show the remembered listing now; re-read it on the next frame.
                let cached = self.cache.remove(p).unwrap_or_default();
                self.cache_order.retain(|c| c != p);
                self.stash_current(p, s);
                self.entries = cached;
                self.refresh_pending = true;
            }
            Location::Dir(p) => match fsops::list_dir(p) {
                Ok(entries) => {
                    if !fresh {
                        self.stash_current(p, s);
                    }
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
        // Unstable sort: ties never happen (the name always breaks them) and it is faster.
        v.sort_unstable_by(|&a, &b| {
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
        self.load_with(loc, s, true);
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

    pub fn apply(&mut self, a: Action, env: &mut Env) {
        let s = env.settings;
        match a {
            Action::Navigate(l) => self.navigate(l, s),
            Action::Open(vi) => self.open(vi, s),
            Action::OpenVolume(i) => {
                if let Some(v) = self.volumes.get(i) {
                    self.navigate(Location::Dir(v.root.clone()), s);
                }
            }
            Action::Run(p) => {
                let r = if extras::is_runnable(&p) { extras::run_program(&p) } else { open::that_detached(&p) };
                if let Err(e) = r {
                    self.notify(format!("{} “{}”: {e}", tr("Cannot open"), fsops::display_name(&p)));
                }
            }
            Action::RunInTerminal(p) => {
                if let Err(e) = extras::run_in_terminal(&p) {
                    self.notify(format!("{}: {e}", tr("Could not open a terminal")));
                }
            }
            Action::Back => self.go_back(s),
            Action::Forward => self.go_forward(s),
            Action::Up => self.go_up(s),
            Action::Refresh => self.reload(s),
            Action::Trash => self.trash(env),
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
            Action::MoveItems { paths, dest, copy } => self.transfer(paths, dest, copy, env),
            Action::MoveTargetsTo(dest) => {
                let paths = self.targets();
                self.transfer(paths, dest, false, env);
            }
            Action::MoveToNewFolder => self.move_to_new_folder(env),
            Action::ChooseFolder => {
                let start = self.loc.dir().map(Path::to_path_buf).or_else(dirs::home_dir).unwrap_or_default();
                self.dialog = Some(Dialog::PickFolder(start));
            }
            Action::ImportDropped(paths) => {
                if let Some(dir) = self.loc.dir().map(Path::to_path_buf) {
                    self.transfer(paths, dir, true, env);
                }
            }
            Action::Undo => match env.undo.take_undo() {
                Some(op) => self.run_history(op, Kind::Undo, env),
                None => self.notify(tr("Nothing to undo").into()),
            },
            Action::Redo => match env.undo.take_redo() {
                Some(op) => self.run_history(op, Kind::Redo, env),
                None => self.notify(tr("Nothing to redo").into()),
            },
            Action::Copy(cut) => {
                let paths = self.targets();
                if !paths.is_empty() {
                    let msg = if cut { "{n} item(s) cut" } else { "{n} item(s) copied" };
                    self.notify(trf(msg, &[("n", paths.len().to_string())]));
                    // System clipboard too, so Explorer can paste it (and egui sees Ctrl+V).
                    if !osclip::write_files(&paths, cut) {
                        self.copy_text = Some(paths.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("\n"));
                    }
                    *env.clipboard = Some((paths, cut));
                }
            }
            Action::Paste => self.paste(env),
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
                let res = std::fs::create_dir(&to).map(|_| to.clone());
                if res.is_ok() {
                    env.undo.record(Op::Created(to));
                }
                self.finish_dialog(res, s);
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
                    std::fs::rename(&from, &to).map(|_| to.clone())
                };
                if res.is_ok() && from != to {
                    env.undo.record(Op::Renamed { from, to });
                }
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
            Action::NewWindow => env.new_windows.push(self.loc.clone()),
            Action::NewTab(loc) => env.new_tabs.push(loc),
            Action::OpenInNewTab(vi) => {
                if let Some(e) = self.entry(vi).filter(|e| e.is_dir) {
                    env.new_tabs.push(Location::Dir(e.path.clone()));
                }
            }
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
            Action::OpenTerminalAt(dir) => {
                if let Err(e) = fsops::open_terminal(&dir) {
                    self.notify(format!("{}: {e}", tr("Could not open a terminal")));
                }
            }
            Action::Compress => {
                let paths = self.targets();
                if paths.is_empty() {
                    return;
                }
                let id = self.id;
                self.notify(tr("Compressing…").into());
                env.jobs.run(move || match extras::compress(&paths) {
                    Ok(zip) => Done {
                        browser: id,
                        kind: Kind::Do,
                        message: trf("Created “{name}”", &[("name", fsops::display_name(&zip))]),
                        op: Some(Op::Created(zip.clone())),
                        select: Some(zip),
                    },
                    Err(e) => Done { browser: id, kind: Kind::Do, op: None, message: format!("{}: {e}", tr("Could not compress")), select: None },
                });
            }
            Action::ExtractTo { paths, dest } => {
                let archives: Vec<PathBuf> = paths.into_iter().filter(|p| extras::is_archive(p)).collect();
                if archives.is_empty() {
                    return;
                }
                let id = self.id;
                self.notify(tr("Extracting…").into());
                env.jobs.run(move || {
                    let mut created = Vec::new();
                    let mut err = None;
                    for a in &archives {
                        match extras::extract(a, &dest) {
                            Ok(p) => created.push(p),
                            Err(e) => err = Some(e),
                        }
                    }
                    let select = created.last().cloned();
                    let message = match &err {
                        Some(e) => format!("{}: {e}", tr("Could not extract")),
                        None => trf("Extracted to “{dest}”", &[("dest", fsops::display_name(&dest))]),
                    };
                    let op = (!created.is_empty()).then(|| Op::Batch(created.into_iter().map(Op::Created).collect()));
                    Done { browser: id, kind: Kind::Do, op, message, select }
                });
            }
            Action::MakeLinks { paths, dest } => {
                let (made, err) = extras::make_links(&paths, &dest);
                if !made.is_empty() {
                    env.undo.record(Op::Batch(made.iter().cloned().map(Op::Created).collect()));
                    self.reload(s);
                }
                match err {
                    Some(e) => self.notify(format!("{}: {e}", tr("Could not create link"))),
                    None => self.notify(trf("{n} link(s) created", &[("n", made.len().to_string())])),
                }
            }
            Action::OpenWithDialog(p) => {
                #[cfg(windows)]
                if let Err(e) = extras::open_with_dialog(&p) {
                    self.notify(format!("{} “{}”: {e}", tr("Cannot open"), fsops::display_name(&p)));
                }
                #[cfg(not(windows))]
                let _ = p;
            }
            Action::OpenWithApp(app) => {
                #[cfg(not(windows))]
                if let Err(e) = extras::launch(&app, &self.targets()) {
                    self.notify(format!("{} {}: {e}", tr("Cannot open"), app.name));
                }
                #[cfg(windows)]
                let _ = app;
            }
            Action::SetDefaultApp(app, mime) => {
                #[cfg(not(windows))]
                match extras::set_default(&app, &mime) {
                    Ok(()) => self.notify(trf("“{app}” is now the default for {mime}", &[("app", app.name.clone()), ("mime", mime)])),
                    Err(e) => self.notify(format!("{}: {e}", tr("Could not change the default app"))),
                }
                #[cfg(windows)]
                let _ = (app, mime);
            }
            Action::RunScript(script) => {
                let cwd = self.loc.dir().map(Path::to_path_buf).or_else(dirs::home_dir).unwrap_or_default();
                let selected = if self.loc.dir().is_some() { self.targets() } else { Vec::new() };
                if let Err(e) = extras::run_script(&script, &selected, &cwd) {
                    self.notify(format!("{} “{}”: {e}", tr("Cannot open"), fsops::display_name(&script)));
                }
            }
            Action::OpenScriptsFolder => {
                if let Some(dir) = extras::scripts_folder() {
                    env.new_tabs.push(Location::Dir(dir));
                }
            }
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
        } else if s.confirm_exec && (fsops::is_executable(&e.ext) || extras::is_runnable(&e.path)) {
            self.dialog = Some(Dialog::ConfirmRun(e.path));
        } else if extras::is_runnable(&e.path) {
            if let Err(err) = extras::run_program(&e.path) {
                self.notify(format!("{} “{}”: {err}", tr("Cannot open"), e.label));
            }
        } else if let Err(err) = open::that_detached(&e.path) {
            self.notify(format!("{} “{}”: {err}", tr("Cannot open"), e.label));
        }
    }

    /// Hides items immediately (the disk work happens in the background), so
    /// deleting or moving feels instant.
    fn hide_now(&mut self, paths: &[PathBuf], s: &Settings) {
        let before = self.entries.len();
        self.entries.retain(|e| !paths.contains(&e.path));
        if self.entries.len() != before {
            self.refilter(s);
        }
    }

    fn trash(&mut self, env: &mut Env) {
        let paths = self.targets();
        if paths.is_empty() {
            return;
        }
        self.marked.retain(|m| !paths.contains(m));
        self.hide_now(&paths, env.settings);
        let id = self.id;
        env.jobs.run(move || {
            let n = paths.len().to_string();
            match ops::trash(&paths) {
                Ok(op) => Done {
                    browser: id,
                    kind: Kind::Do,
                    op: Some(op),
                    message: trf("{n} item(s) moved to Trash", &[("n", n)]),
                    select: None,
                },
                Err(e) => {
                    Done { browser: id, kind: Kind::Do, op: None, message: format!("{}: {e}", tr("Could not move to Trash")), select: None }
                }
            }
        });
    }

    /// Moves (or copies) `paths` into `dest` in the background, never overwriting.
    fn transfer(&mut self, paths: Vec<PathBuf>, dest: PathBuf, copy: bool, env: &mut Env) {
        if paths.is_empty() {
            return;
        }
        if !copy {
            self.marked.retain(|m| !paths.contains(m));
            if self.loc.dir() != Some(dest.as_path()) {
                self.hide_now(&paths, env.settings);
            }
        }
        let id = self.id;
        env.jobs.run(move || {
            let (op, errors) = ops::transfer(&paths, &dest, copy);
            let done = op.as_ref().map_or(0, |o| match o {
                Op::Moved(v) => v.len(),
                Op::Copied { created, .. } => created.len(),
                _ => 0,
            });
            let message = if errors > 0 {
                trf("{n} item(s) could not be moved", &[("n", errors.to_string())])
            } else {
                let msg = if copy { "{n} item(s) copied to “{dest}”" } else { "{n} item(s) moved to “{dest}”" };
                trf(msg, &[("n", done.to_string()), ("dest", fsops::display_name(&dest))])
            };
            Done { browser: id, kind: Kind::Do, op, message, select: None }
        });
    }

    fn run_history(&mut self, op: Op, kind: Kind, env: &mut Env) {
        let id = self.id;
        env.jobs.run(move || {
            let (op, message) = if kind == Kind::Undo { ops::undo(op) } else { ops::redo(op) };
            Done { browser: id, kind, op, message, select: None }
        });
    }

    fn move_to_new_folder(&mut self, env: &mut Env) {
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
        self.marked.retain(|m| !paths.contains(m));
        self.hide_now(&paths, env.settings);
        self.reload(env.settings);
        if let Some(vi) = self.visible.iter().position(|&i| self.entries[i].path == folder) {
            self.select_only(vi);
        }
        let name = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.dialog = Some(Dialog::Rename(folder.clone(), name));
        self.dialog_focus = true;
        let id = self.id;
        env.jobs.run(move || {
            let (moved, errors) = ops::transfer(&paths, &folder, false);
            let mut batch = vec![Op::Created(folder.clone())];
            batch.extend(moved);
            let message = if errors > 0 { trf("{n} item(s) could not be moved", &[("n", errors.to_string())]) } else { String::new() };
            Done { browser: id, kind: Kind::Do, op: Some(Op::Batch(batch)), message, select: None }
        });
    }

    /// Pastes from the system clipboard (files copied here or in Explorer), falling
    /// back to Nautix's own clipboard.
    fn paste(&mut self, env: &mut Env) {
        let Some(dir) = self.loc.dir().map(Path::to_path_buf) else { return };
        let Some((paths, cut)) = osclip::read_files().or_else(|| env.clipboard.clone()) else { return };
        if cut {
            *env.clipboard = None;
        }
        self.transfer(paths, dir, !cut, env);
    }

    /// Applies the result of a background operation started by this window.
    pub fn finish_job(&mut self, done: &Done, s: &Settings) {
        if !done.message.is_empty() {
            self.notify(done.message.clone());
        }
        if let Some(p) = &done.select {
            if let Some(vi) = self.visible.iter().position(|&i| self.entries[i].path == *p) {
                self.select_only(vi);
            }
        }
        let _ = s;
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
