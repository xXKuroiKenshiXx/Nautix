//! Lazy, bounded thumbnail cache.
//!
//! Image files are untrusted input, so decoding is isolated as far as is cheap:
//! a pure-Rust (memory-safe) decoder, size/allocation limits against
//! "decompression bombs", a file-size cap, and `catch_unwind` so a malformed
//! file can only fail its own thumbnail, never crash the app. Two worker
//! threads serve the newest requests first so the visible area fills quickly.

use eframe::egui::{self, ColorImage, TextureHandle, TextureId, TextureOptions, Vec2};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Condvar, Mutex};

const MAX_FILE_BYTES: u64 = 60 * 1024 * 1024;
const MAX_DIMENSION: u32 = 16_384;
const MAX_DECODE_ALLOC: u64 = 256 * 1024 * 1024;
const THUMB_PX: u32 = 320;

pub fn is_image(ext: &str) -> bool {
    matches!(ext, "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico")
}

type Queue = Arc<(Mutex<Vec<PathBuf>>, Condvar)>;

pub struct Thumbs {
    queue: Queue,
    rx: Receiver<(PathBuf, Option<ColorImage>)>,
    cache: HashMap<PathBuf, Option<TextureHandle>>,
    pending: HashSet<PathBuf>,
    order: VecDeque<PathBuf>,
    max: usize,
}

impl Thumbs {
    pub fn new(ctx: &egui::Context) -> Self {
        let queue: Queue = Arc::new((Mutex::new(Vec::new()), Condvar::new()));
        let (tx, rx) = channel();
        for _ in 0..2 {
            let (q, tx, ctx) = (queue.clone(), tx.clone(), ctx.clone());
            let _ = std::thread::Builder::new().name("thumbs".into()).stack_size(1024 * 1024).spawn(move || loop {
                let path = {
                    let (lock, cv) = &*q;
                    let mut v = lock.lock().unwrap_or_else(|e| e.into_inner());
                    while v.is_empty() {
                        v = cv.wait(v).unwrap_or_else(|e| e.into_inner());
                    }
                    v.pop().expect("queue checked non-empty")
                };
                let img = std::panic::catch_unwind(|| decode(&path)).ok().flatten();
                if tx.send((path, img)).is_err() {
                    return;
                }
                ctx.request_repaint();
            });
        }
        Thumbs { queue, rx, cache: HashMap::new(), pending: HashSet::new(), order: VecDeque::new(), max: 300 }
    }

    /// Drop queued (not yet started) requests, e.g. after changing folder.
    pub fn cancel_queued(&mut self) {
        let mut v = self.queue.0.lock().unwrap_or_else(|e| e.into_inner());
        for p in v.drain(..) {
            self.pending.remove(&p);
        }
    }

    /// Returns the thumbnail if ready, otherwise schedules it and returns `None`.
    pub fn get(&mut self, ctx: &egui::Context, path: &Path) -> Option<(TextureId, Vec2)> {
        self.collect(ctx);
        if let Some(t) = self.cache.get(path) {
            return t.as_ref().map(|t| (t.id(), t.size_vec2()));
        }
        if self.pending.insert(path.to_path_buf()) {
            let (lock, cv) = &*self.queue;
            lock.lock().unwrap_or_else(|e| e.into_inner()).push(path.to_path_buf());
            cv.notify_one();
        }
        None
    }

    /// Maximum number of cached textures (Settings → Performance → Memory use).
    pub fn set_capacity(&mut self, max: usize) {
        self.max = max.max(16);
    }

    fn collect(&mut self, ctx: &egui::Context) {
        while let Ok((p, img)) = self.rx.try_recv() {
            self.pending.remove(&p);
            let tex = img.map(|i| ctx.load_texture(p.to_string_lossy(), i, TextureOptions::LINEAR));
            self.cache.insert(p.clone(), tex);
            self.order.push_back(p);
            while self.order.len() > self.max {
                if let Some(old) = self.order.pop_front() {
                    self.cache.remove(&old);
                }
            }
        }
    }
}

fn decode(path: &Path) -> Option<ColorImage> {
    if std::fs::metadata(path).ok()?.len() > MAX_FILE_BYTES {
        return None;
    }
    let mut reader = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_DIMENSION);
    limits.max_image_height = Some(MAX_DIMENSION);
    limits.max_alloc = Some(MAX_DECODE_ALLOC);
    reader.limits(limits);
    let t = reader.decode().ok()?.thumbnail(THUMB_PX, THUMB_PX).to_rgba8();
    let (w, h) = t.dimensions();
    Some(ColorImage::from_rgba_unmultiplied([w as usize, h as usize], t.as_raw()))
}
