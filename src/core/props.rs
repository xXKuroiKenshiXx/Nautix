//! File / folder properties ("Get Info"), including a cancellable background
//! scan that totals a folder's size.

use crate::core::fsops::{self, Entry};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

pub struct Info {
    pub path: PathBuf,
    pub name: String,
    pub kind: String,
    pub ext: String,
    pub is_dir: bool,
    pub size: u64,
    pub created: Option<SystemTime>,
    pub modified: Option<SystemTime>,
    pub accessed: Option<SystemTime>,
    pub readonly: bool,
    pub hidden: bool,
}

impl Info {
    pub fn read(path: &Path) -> std::io::Result<Info> {
        let meta = std::fs::metadata(path)?;
        let name = fsops::display_name(path);
        let ext =
            if meta.is_dir() { String::new() } else { path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default() };
        let entry = Entry {
            label: name.clone(),
            lower: name.to_lowercase(),
            path: path.to_path_buf(),
            is_dir: meta.is_dir(),
            size: meta.len(),
            modified: meta.modified().ok(),
            hidden: name.starts_with('.'),
            ext: ext.clone(),
        };
        Ok(Info {
            kind: fsops::kind(&entry),
            path: path.to_path_buf(),
            name,
            ext,
            is_dir: meta.is_dir(),
            size: meta.len(),
            created: meta.created().ok(),
            modified: meta.modified().ok(),
            accessed: meta.accessed().ok(),
            readonly: meta.permissions().readonly(),
            hidden: entry.hidden || is_hidden(&meta),
        })
    }
}

#[cfg(windows)]
fn is_hidden(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes() & 0x2 != 0
}

#[cfg(not(windows))]
fn is_hidden(_: &std::fs::Metadata) -> bool {
    false
}

#[derive(Clone, Copy, Default)]
pub struct Stats {
    pub bytes: u64,
    pub files: u64,
    pub folders: u64,
}

/// Totals a folder in a background thread. Dropping it cancels the scan.
pub struct FolderScan {
    rx: Receiver<(Stats, bool)>,
    cancel: Arc<AtomicBool>,
    pub stats: Stats,
    pub done: bool,
}

impl FolderScan {
    pub fn start(root: &Path) -> Self {
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let (root, flag) = (root.to_path_buf(), cancel.clone());
        let _ = std::thread::Builder::new().name("folder-size".into()).spawn(move || {
            let mut st = Stats::default();
            let mut stack = vec![root];
            let mut last = Instant::now();
            while let Some(dir) = stack.pop() {
                if flag.load(Ordering::Relaxed) {
                    return;
                }
                let Ok(rd) = std::fs::read_dir(&dir) else { continue };
                for e in rd.flatten() {
                    // Never follow links/junctions: no loops, no double counting.
                    let Ok(m) = e.path().symlink_metadata() else { continue };
                    if m.file_type().is_symlink() {
                        continue;
                    }
                    if m.is_dir() {
                        st.folders += 1;
                        stack.push(e.path());
                    } else {
                        st.files += 1;
                        st.bytes += m.len();
                    }
                }
                if last.elapsed() > Duration::from_millis(150) {
                    last = Instant::now();
                    if tx.send((st, false)).is_err() {
                        return;
                    }
                }
            }
            let _ = tx.send((st, true));
        });
        FolderScan { rx, cancel, stats: Stats::default(), done: false }
    }

    /// Picks up progress. Returns true while still running.
    pub fn poll(&mut self) -> bool {
        while let Ok((st, done)) = self.rx.try_recv() {
            self.stats = st;
            self.done = done;
        }
        !self.done
    }
}

impl Drop for FolderScan {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// Opens the operating system's own Properties dialog (Windows only).
pub fn open_native(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "shell32")]
        extern "system" {
            fn SHObjectProperties(hwnd: isize, kind: u32, object: *const u16, page: *const u16) -> i32;
        }
        const SHOP_FILEPATH: u32 = 0x2;
        let w: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        // SAFETY: NUL-terminated path; the dialog is modeless and owned by the Shell.
        unsafe { SHObjectProperties(0, SHOP_FILEPATH, w.as_ptr(), std::ptr::null()) != 0 }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        false
    }
}
