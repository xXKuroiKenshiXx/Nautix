//! File operations that run in the background and can be undone / redone
//! (Ctrl+Z / Ctrl+Y), like in Windows Explorer.
//!
//! Every operation produces an [`Op`] describing exactly what changed on disk;
//! undo applies its inverse, redo applies it again.

use crate::core::fsops;
use crate::core::i18n::trf;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

const MAX_UNDO: usize = 50;

#[derive(Clone, Debug)]
pub enum Op {
    /// (from, to) for every moved item.
    Moved(Vec<(PathBuf, PathBuf)>),
    /// Copies created at `created`, from `sources` into `dest`.
    Copied {
        created: Vec<PathBuf>,
        sources: Vec<PathBuf>,
        dest: PathBuf,
    },
    Renamed {
        from: PathBuf,
        to: PathBuf,
    },
    Created(PathBuf),
    /// Original paths of items sent to the Trash.
    Trashed(Vec<PathBuf>),
    Batch(Vec<Op>),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Do,
    Undo,
    Redo,
}

/// Result of a finished background operation.
pub struct Done {
    /// Window that started it (receives the message).
    pub browser: u64,
    pub kind: Kind,
    pub op: Option<Op>,
    pub message: String,
    /// Item to select afterwards, if any.
    pub select: Option<PathBuf>,
}

#[derive(Default)]
pub struct UndoStack {
    undo: Vec<Op>,
    redo: Vec<Op>,
}

impl UndoStack {
    /// Records a new operation (clears the redo history, like every editor).
    pub fn record(&mut self, op: Op) {
        self.undo.push(op);
        if self.undo.len() > MAX_UNDO {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn take_undo(&mut self) -> Option<Op> {
        self.undo.pop()
    }

    pub fn take_redo(&mut self) -> Option<Op> {
        self.redo.pop()
    }

    /// Files a finished background result in the right history.
    pub fn file(&mut self, kind: Kind, op: Op) {
        match kind {
            Kind::Do => self.record(op),
            Kind::Undo => self.redo.push(op),
            Kind::Redo => self.undo.push(op),
        }
    }
}

/// Runs operations on worker threads and hands their results back to the UI.
pub struct Jobs {
    tx: Sender<Done>,
    rx: Receiver<Done>,
    pending: Arc<AtomicUsize>,
    notify: Arc<dyn Fn() + Send + Sync>,
}

impl Jobs {
    pub fn new(notify: impl Fn() + Send + Sync + 'static) -> Self {
        let (tx, rx) = channel();
        Jobs { tx, rx, pending: Arc::new(AtomicUsize::new(0)), notify: Arc::new(notify) }
    }

    pub fn run(&self, job: impl FnOnce() -> Done + Send + 'static) {
        let (tx, pending, notify) = (self.tx.clone(), self.pending.clone(), self.notify.clone());
        pending.fetch_add(1, Ordering::SeqCst);
        let spawned = std::thread::Builder::new().name("file-op".into()).spawn(move || {
            if let Ok(done) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)) {
                let _ = tx.send(done);
            }
            pending.fetch_sub(1, Ordering::SeqCst);
            notify();
        });
        if spawned.is_err() {
            self.pending.fetch_sub(1, Ordering::SeqCst);
        }
    }

    pub fn busy(&self) -> bool {
        self.pending.load(Ordering::SeqCst) > 0
    }

    pub fn poll(&self) -> Vec<Done> {
        self.rx.try_iter().collect()
    }
}

// ------------------------------------------------------------------ operations

/// Moves or copies `paths` into `dest`. Returns the op and how many failed.
pub fn transfer(paths: &[PathBuf], dest: &Path, copy: bool) -> (Option<Op>, usize) {
    let mut pairs = Vec::new();
    let mut errors = 0;
    for src in paths {
        if !copy && src.parent() == Some(dest) {
            continue;
        }
        match fsops::paste(src, dest, !copy) {
            Ok(to) => pairs.push((src.clone(), to)),
            Err(_) => errors += 1,
        }
    }
    if pairs.is_empty() {
        return (None, errors);
    }
    let op = if copy {
        Op::Copied { created: pairs.into_iter().map(|(_, to)| to).collect(), sources: paths.to_vec(), dest: dest.to_path_buf() }
    } else {
        Op::Moved(pairs)
    };
    (Some(op), errors)
}

pub fn trash(paths: &[PathBuf]) -> Result<Op, String> {
    trash::delete_all(paths).map(|_| Op::Trashed(paths.to_vec())).map_err(|e| e.to_string())
}

/// Number of items an op touched (for messages).
fn count(op: &Op) -> usize {
    match op {
        Op::Moved(v) => v.len(),
        Op::Copied { created, .. } => created.len(),
        Op::Trashed(v) => v.len(),
        Op::Renamed { .. } | Op::Created(_) => 1,
        Op::Batch(v) => v.iter().map(count).max().unwrap_or(0),
    }
}

/// Reverts `op`. Returns the op to store for redo (None if nothing could be undone).
pub fn undo(op: Op) -> (Option<Op>, String) {
    let n = count(&op).to_string();
    let result = match &op {
        Op::Moved(pairs) => {
            let failed = pairs.iter().rev().filter(|(from, to)| fsops::move_exact(to, from).is_err()).count();
            (failed < pairs.len()).then_some(op.clone())
        }
        Op::Copied { created, .. } => trash::delete_all(created).ok().map(|_| op.clone()),
        Op::Renamed { from, to } => std::fs::rename(to, from).ok().map(|_| op.clone()),
        Op::Created(p) => {
            let gone = std::fs::remove_dir(p).is_ok() || trash::delete(p).is_ok();
            gone.then_some(op.clone())
        }
        Op::Trashed(paths) => restore(paths).then_some(op.clone()),
        Op::Batch(ops) => {
            let mut redo = Vec::new();
            for o in ops.iter().rev() {
                if let (Some(r), _) = undo(o.clone()) {
                    redo.push(r);
                }
            }
            redo.reverse();
            (!redo.is_empty()).then_some(Op::Batch(redo))
        }
    };
    let msg = match (&result, &op) {
        (None, _) => trf("Could not undo", &[]),
        (_, Op::Moved(_)) => trf("Undo: {n} item(s) moved back", &[("n", n)]),
        (_, Op::Copied { .. }) => trf("Undo: {n} copied item(s) removed", &[("n", n)]),
        (_, Op::Renamed { .. }) => trf("Undo: name restored", &[]),
        (_, Op::Created(_)) => trf("Undo: new folder removed", &[]),
        (_, Op::Trashed(_)) => trf("Undo: {n} item(s) restored from Trash", &[("n", n)]),
        (_, Op::Batch(_)) => trf("Undo: done", &[]),
    };
    (result, msg)
}

/// Applies `op` again. Returns the op to store for undo.
pub fn redo(op: Op) -> (Option<Op>, String) {
    let n = count(&op).to_string();
    let result = match &op {
        Op::Moved(pairs) => {
            let failed = pairs.iter().filter(|(from, to)| fsops::move_exact(from, to).is_err()).count();
            (failed < pairs.len()).then_some(op.clone())
        }
        Op::Copied { sources, dest, .. } => transfer(sources, dest, true).0,
        Op::Renamed { from, to } => std::fs::rename(from, to).ok().map(|_| op.clone()),
        Op::Created(p) => std::fs::create_dir(p).ok().map(|_| op.clone()),
        Op::Trashed(paths) => trash(paths).ok(),
        Op::Batch(ops) => {
            let done: Vec<Op> = ops.iter().filter_map(|o| redo(o.clone()).0).collect();
            (!done.is_empty()).then_some(Op::Batch(done))
        }
    };
    let msg = if result.is_some() { trf("Redo: {n} item(s)", &[("n", n)]) } else { trf("Could not redo", &[]) };
    (result, msg)
}

/// Puts trashed items back where they were (most recently deleted copy of each path).
#[cfg(any(windows, target_os = "linux"))]
fn restore(paths: &[PathBuf]) -> bool {
    let Ok(items) = trash::os_limited::list() else { return false };
    let mut chosen: Vec<trash::TrashItem> = Vec::new();
    for p in paths {
        let best = items.iter().filter(|it| it.original_parent.join(&it.name) == *p).max_by_key(|it| it.time_deleted).cloned();
        chosen.extend(best);
    }
    !chosen.is_empty() && trash::os_limited::restore_all(chosen).is_ok()
}

#[cfg(not(any(windows, target_os = "linux")))]
fn restore(_: &[PathBuf]) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn sandbox(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("nautix-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("a")).unwrap();
        fs::create_dir_all(d.join("b")).unwrap();
        fs::write(d.join("a").join("file.txt"), "hello").unwrap();
        d
    }

    #[test]
    fn move_then_undo_then_redo() {
        let d = sandbox("move");
        let src = d.join("a").join("file.txt");
        let (op, errors) = transfer(std::slice::from_ref(&src), &d.join("b"), false);
        assert_eq!(errors, 0);
        assert!(!src.exists() && d.join("b").join("file.txt").exists());
        let (redo_op, _) = undo(op.unwrap());
        assert!(src.exists() && !d.join("b").join("file.txt").exists());
        let (_, _) = redo(redo_op.unwrap());
        assert!(!src.exists() && d.join("b").join("file.txt").exists());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn copy_never_overwrites() {
        let d = sandbox("copy");
        let src = d.join("a").join("file.txt");
        transfer(std::slice::from_ref(&src), &d.join("a"), true);
        assert!(src.exists());
        assert_eq!(fs::read_to_string(d.join("a").join("file copy.txt")).unwrap(), "hello");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn rename_and_new_folder_undo() {
        let d = sandbox("rename");
        let from = d.join("a").join("file.txt");
        let to = d.join("a").join("renamed.txt");
        fs::rename(&from, &to).unwrap();
        undo(Op::Renamed { from: from.clone(), to: to.clone() });
        assert!(from.exists() && !to.exists());
        let folder = d.join("new");
        fs::create_dir(&folder).unwrap();
        undo(Op::Created(folder.clone()));
        assert!(!folder.exists());
        fs::remove_dir_all(&d).unwrap();
    }
}
