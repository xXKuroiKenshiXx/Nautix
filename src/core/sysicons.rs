//! System icon theme: the same icons Windows Explorer shows (via the Shell
//! image lists, up to 256 px). Lookups run on a background thread and are
//! cached per file type, so a folder with 10 000 PNGs costs one lookup.
//! On other platforms `get` returns `None` and the built-in icons are used.

use eframe::egui::{self, ColorImage, TextureHandle, TextureId, TextureOptions};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::mpsc::{channel, Receiver, Sender};

/// Extensions whose icon is stored inside each file (must be looked up per file).
fn per_file(ext: &str) -> bool {
    matches!(ext, "exe" | "lnk" | "ico" | "url" | "cpl" | "scr" | "msc" | "appref-ms")
}

#[derive(Clone)]
struct Request {
    key: String,
    path: String,
    dir: bool,
    /// Look up by type only (fast, no disk access).
    generic: bool,
    big: bool,
}

pub struct SysIcons {
    tx: Option<Sender<Request>>,
    rx: Receiver<(String, Option<ColorImage>)>,
    cache: HashMap<String, Option<TextureHandle>>,
    pending: HashSet<String>,
    order: VecDeque<String>,
    max: usize,
}

impl SysIcons {
    pub fn new(ctx: &egui::Context) -> Self {
        let (req_tx, req_rx) = channel::<Request>();
        let (res_tx, rx) = channel();
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new().name("sysicons".into()).spawn(move || {
            sys::init_thread();
            while let Ok(r) = req_rx.recv() {
                let img = std::panic::catch_unwind(|| sys::load(&r.path, r.dir, r.generic, r.big)).ok().flatten();
                if res_tx.send((r.key, img)).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
        SysIcons {
            tx: spawned.is_ok().then_some(req_tx),
            rx,
            cache: HashMap::new(),
            pending: HashSet::new(),
            order: VecDeque::new(),
            max: 600,
        }
    }

    /// Icon for a file/folder at `path`. `special` forces a per-path lookup (Desktop, drives…).
    pub fn get(&mut self, ctx: &egui::Context, path: &Path, is_dir: bool, ext: &str, special: bool, big: bool) -> Option<TextureId> {
        if !sys::SUPPORTED {
            return None;
        }
        self.collect(ctx);
        let size = if big { "|L" } else { "|S" };
        let p = path.to_string_lossy().into_owned();
        let req = if special || (!is_dir && per_file(ext)) {
            Request { key: format!("p:{p}{size}"), path: p, dir: is_dir, generic: false, big }
        } else if is_dir {
            Request { key: format!("dir{size}"), path: "folder".into(), dir: true, generic: true, big }
        } else {
            Request { key: format!("e:{ext}{size}"), path: format!("file.{ext}"), dir: false, generic: true, big }
        };
        if let Some(t) = self.cache.get(&req.key) {
            return t.as_ref().map(TextureHandle::id);
        }
        if self.pending.insert(req.key.clone()) {
            if let Some(tx) = &self.tx {
                let _ = tx.send(req);
            }
        }
        None
    }

    /// Maximum number of cached textures (Settings → Performance → Memory use).
    pub fn set_capacity(&mut self, max: usize) {
        self.max = max.max(16);
    }

    fn collect(&mut self, ctx: &egui::Context) {
        while let Ok((key, img)) = self.rx.try_recv() {
            self.pending.remove(&key);
            let tex = img.map(|i| ctx.load_texture(key.clone(), i, TextureOptions::LINEAR));
            self.cache.insert(key.clone(), tex);
            self.order.push_back(key);
            while self.order.len() > self.max {
                if let Some(old) = self.order.pop_front() {
                    self.cache.remove(&old);
                }
            }
        }
    }
}

#[cfg(windows)]
mod sys {
    use super::ColorImage;
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    pub const SUPPORTED: bool = true;

    #[repr(C)]
    struct ShFileInfoW {
        h_icon: isize,
        i_icon: i32,
        attributes: u32,
        display_name: [u16; 260],
        type_name: [u16; 80],
    }
    #[repr(C)]
    struct Guid(u32, u16, u16, [u8; 8]);
    #[repr(C)]
    struct IconInfo {
        is_icon: i32,
        x_hotspot: u32,
        y_hotspot: u32,
        mask: isize,
        color: isize,
    }
    #[repr(C)]
    struct Bitmap {
        kind: i32,
        width: i32,
        height: i32,
        width_bytes: i32,
        planes: u16,
        bits_pixel: u16,
        bits: *mut c_void,
    }
    #[repr(C)]
    struct BitmapInfoHeader {
        size: u32,
        width: i32,
        height: i32,
        planes: u16,
        bit_count: u16,
        compression: u32,
        size_image: u32,
        x_ppm: i32,
        y_ppm: i32,
        clr_used: u32,
        clr_important: u32,
    }

    #[link(name = "shell32")]
    extern "system" {
        fn SHGetFileInfoW(path: *const u16, attrs: u32, info: *mut ShFileInfoW, cb: u32, flags: u32) -> usize;
        fn SHGetImageList(list: i32, riid: *const Guid, out: *mut *mut c_void) -> i32;
    }
    #[link(name = "comctl32")]
    extern "system" {
        fn ImageList_GetIcon(list: isize, index: i32, flags: u32) -> isize;
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetIconInfo(icon: isize, info: *mut IconInfo) -> i32;
        fn DestroyIcon(icon: isize) -> i32;
        fn GetDC(hwnd: isize) -> isize;
        fn ReleaseDC(hwnd: isize, hdc: isize) -> i32;
    }
    #[link(name = "gdi32")]
    extern "system" {
        fn GetObjectW(h: isize, size: i32, out: *mut c_void) -> i32;
        fn GetDIBits(hdc: isize, bmp: isize, start: u32, lines: u32, bits: *mut c_void, info: *mut BitmapInfoHeader, usage: u32) -> i32;
        fn DeleteObject(h: isize) -> i32;
    }
    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(reserved: *mut c_void, flags: u32) -> i32;
    }

    const SHGFI_SYSICONINDEX: u32 = 0x4000;
    const SHGFI_USEFILEATTRIBUTES: u32 = 0x10;
    const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
    const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;
    const SHIL_EXTRALARGE: i32 = 2; // 48 px
    const SHIL_JUMBO: i32 = 4; // 256 px
    const ILD_TRANSPARENT: u32 = 1;
    // {46EB5926-582E-4017-9FDF-E8998DAA0950}
    const IID_IIMAGELIST: Guid = Guid(0x46EB_5926, 0x582E, 0x4017, [0x9F, 0xDF, 0xE8, 0x99, 0x8D, 0xAA, 0x09, 0x50]);

    pub fn init_thread() {
        const COINIT_APARTMENTTHREADED: u32 = 0x2;
        // SAFETY: called once on this worker thread before any Shell call.
        unsafe { CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED) };
    }

    pub fn load(path: &str, dir: bool, generic: bool, big: bool) -> Option<ColorImage> {
        let wide: Vec<u16> = std::ffi::OsStr::new(path).encode_wide().chain(std::iter::once(0)).collect();
        // SAFETY: zeroed POD out-struct; wide is NUL-terminated.
        let mut info: ShFileInfoW = unsafe { std::mem::zeroed() };
        let attrs = if dir { FILE_ATTRIBUTE_DIRECTORY } else { FILE_ATTRIBUTE_NORMAL };
        let flags = SHGFI_SYSICONINDEX | if generic { SHGFI_USEFILEATTRIBUTES } else { 0 };
        if unsafe { SHGetFileInfoW(wide.as_ptr(), attrs, &mut info, std::mem::size_of::<ShFileInfoW>() as u32, flags) } == 0 {
            return None;
        }
        let mut list: *mut c_void = std::ptr::null_mut();
        // SAFETY: the system image list is a process-wide singleton owned by the Shell.
        if unsafe { SHGetImageList(if big { SHIL_JUMBO } else { SHIL_EXTRALARGE }, &IID_IIMAGELIST, &mut list) } < 0 || list.is_null() {
            return None;
        }
        // SAFETY: an IImageList pointer is a valid HIMAGELIST for ImageList_* functions.
        let icon = unsafe { ImageList_GetIcon(list as isize, info.i_icon, ILD_TRANSPARENT) };
        if icon == 0 {
            return None;
        }
        let img = icon_to_image(icon);
        // SAFETY: we own the icon returned by ImageList_GetIcon.
        unsafe { DestroyIcon(icon) };
        img.map(|i| if big { crop_small_in_jumbo(i) } else { i })
    }

    fn icon_to_image(icon: isize) -> Option<ColorImage> {
        // SAFETY: GDI calls on handles we own; every handle is released below.
        unsafe {
            let mut ii: IconInfo = std::mem::zeroed();
            if GetIconInfo(icon, &mut ii) == 0 {
                return None;
            }
            let mut bm: Bitmap = std::mem::zeroed();
            let ok = ii.color != 0 && GetObjectW(ii.color, std::mem::size_of::<Bitmap>() as i32, &mut bm as *mut _ as *mut c_void) != 0;
            let (w, h) = (bm.width.max(0) as usize, bm.height.max(0) as usize);
            let mut out = None;
            if ok && w > 0 && h > 0 && w <= 512 && h <= 512 {
                let mut bmi = BitmapInfoHeader {
                    size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                    width: w as i32,
                    height: -(h as i32), // top-down rows
                    planes: 1,
                    bit_count: 32,
                    compression: 0,
                    size_image: 0,
                    x_ppm: 0,
                    y_ppm: 0,
                    clr_used: 0,
                    clr_important: 0,
                };
                let mut buf = vec![0u8; w * h * 4];
                let hdc = GetDC(0);
                let lines = GetDIBits(hdc, ii.color, 0, h as u32, buf.as_mut_ptr() as *mut c_void, &mut bmi, 0);
                ReleaseDC(0, hdc);
                if lines > 0 {
                    let has_alpha = buf.as_chunks::<4>().0.iter().any(|p| p[3] != 0);
                    for p in buf.as_chunks_mut::<4>().0 {
                        p.swap(0, 2); // BGRA -> RGBA
                        if !has_alpha {
                            p[3] = 255;
                        }
                    }
                    out = Some(ColorImage::from_rgba_unmultiplied([w, h], &buf));
                }
            }
            if ii.color != 0 {
                DeleteObject(ii.color);
            }
            if ii.mask != 0 {
                DeleteObject(ii.mask);
            }
            out
        }
    }

    /// Types without a 256 px icon come back as a 48 px icon in the top-left
    /// corner of a 256 px canvas; crop them so they scale properly.
    fn crop_small_in_jumbo(img: ColorImage) -> ColorImage {
        let [w, h] = img.size;
        let (mut mx, mut my) = (0usize, 0usize);
        for y in 0..h {
            for x in 0..w {
                if img.pixels[y * w + x].a() > 0 {
                    mx = mx.max(x + 1);
                    my = my.max(y + 1);
                }
            }
        }
        let side = mx.max(my);
        if w < 200 || side == 0 || side > 64 {
            return img;
        }
        let mut px = Vec::with_capacity(side * side);
        for y in 0..side {
            px.extend_from_slice(&img.pixels[y * w..y * w + side]);
        }
        ColorImage { size: [side, side], pixels: px }
    }
}

#[cfg(not(windows))]
mod sys {
    use super::ColorImage;
    pub const SUPPORTED: bool = false;
    pub fn init_thread() {}
    pub fn load(_: &str, _: bool, _: bool, _: bool) -> Option<ColorImage> {
        None
    }
}
