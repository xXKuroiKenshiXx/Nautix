//! File-system operations. Everything here is synchronous and UI-agnostic.

use crate::core::i18n::tr;
use std::cmp::Ordering;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

/// One item of a directory listing.
#[derive(Clone)]
pub struct Entry {
    /// Name made safe for display (bidi/control characters neutralised).
    pub label: String,
    pub lower: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub hidden: bool,
    pub ext: String,
}

pub fn list_dir(path: &Path) -> io::Result<Vec<Entry>> {
    #[cfg(windows)]
    {
        win_list::list(path)
    }
    #[cfg(not(windows))]
    {
        list_dir_std(path)
    }
}

/// Portable listing through `std::fs::read_dir`.
#[cfg_attr(windows, allow(dead_code))]
fn list_dir_std(path: &Path) -> io::Result<Vec<Entry>> {
    let mut out = Vec::new();
    for de in std::fs::read_dir(path)? {
        let Ok(de) = de else { continue };
        let name = de.file_name().to_string_lossy().into_owned();
        let p = de.path();
        // On Windows DirEntry::metadata comes from the directory listing itself (no extra syscall).
        let meta = de.metadata().ok();
        let is_link = meta.as_ref().is_some_and(|m| m.file_type().is_symlink());
        let is_dir = if is_link { p.is_dir() } else { meta.as_ref().is_some_and(|m| m.is_dir()) };
        let hidden = name.starts_with('.') || is_hidden_attr(meta.as_ref());
        let ext = if is_dir { String::new() } else { p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default() };
        out.push(Entry {
            label: sanitize(&name),
            lower: name.to_lowercase(),
            path: p,
            is_dir,
            size: meta.as_ref().map_or(0, |m| m.len()),
            modified: meta.as_ref().and_then(|m| m.modified().ok()),
            hidden,
            ext,
        });
    }
    Ok(out)
}

/// Windows listing straight from `FindFirstFileExW` with the basic info level
/// (no 8.3 short names) and `FIND_FIRST_EX_LARGE_FETCH` (bigger batches per
/// kernel call). Every field comes from the listing itself: no extra syscalls.
#[cfg(windows)]
mod win_list {
    use super::{sanitize, Entry};
    use std::ffi::OsString;
    use std::io;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::Path;
    use std::time::{Duration, SystemTime};

    #[repr(C)]
    struct FindData {
        attributes: u32,
        created: [u32; 2],
        accessed: [u32; 2],
        written: [u32; 2],
        size_high: u32,
        size_low: u32,
        reserved: [u32; 2],
        name: [u16; 260],
        alt_name: [u16; 14],
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn FindFirstFileExW(name: *const u16, level: i32, data: *mut FindData, op: i32, filter: *const u8, flags: u32) -> isize;
        fn FindNextFileW(handle: isize, data: *mut FindData) -> i32;
        fn FindClose(handle: isize) -> i32;
    }

    const FIND_EX_INFO_BASIC: i32 = 1;
    const FIND_FIRST_EX_LARGE_FETCH: u32 = 2;
    const INVALID: isize = -1;
    const DIRECTORY: u32 = 0x10;
    const HIDDEN_OR_SYSTEM: u32 = 0x2 | 0x4;
    /// 100 ns ticks between 1601-01-01 and 1970-01-01.
    const EPOCH_DIFF: u64 = 116_444_736_000_000_000;

    fn filetime(t: [u32; 2]) -> Option<SystemTime> {
        let ticks = ((t[1] as u64) << 32) | t[0] as u64;
        ticks.checked_sub(EPOCH_DIFF).map(|d| SystemTime::UNIX_EPOCH + Duration::from_nanos(d.saturating_mul(100)))
    }

    pub fn list(dir: &Path) -> io::Result<Vec<Entry>> {
        let mut pattern: Vec<u16> = dir.as_os_str().encode_wide().collect();
        const BACKSLASH: u16 = b'\\' as u16;
        if pattern.len() > 240 && !pattern.starts_with(&[BACKSLASH, BACKSLASH]) {
            // Long paths need the \\?\ prefix.
            let mut long: Vec<u16> = r"\\?\".encode_utf16().collect();
            long.extend(pattern);
            pattern = long;
        }
        if !matches!(pattern.last(), Some(&c) if c == BACKSLASH || c == b'/' as u16) {
            pattern.push(BACKSLASH);
        }
        pattern.extend([b'*' as u16, 0]);
        // SAFETY: zeroed POD out-struct; `pattern` is NUL-terminated; the handle is
        // always closed before returning.
        let mut fd: FindData = unsafe { std::mem::zeroed() };
        let handle =
            unsafe { FindFirstFileExW(pattern.as_ptr(), FIND_EX_INFO_BASIC, &mut fd, 0, std::ptr::null(), FIND_FIRST_EX_LARGE_FETCH) };
        if handle == INVALID {
            return Err(io::Error::last_os_error());
        }
        let mut out = Vec::with_capacity(256);
        loop {
            let len = fd.name.iter().position(|&c| c == 0).unwrap_or(fd.name.len());
            let wide = &fd.name[..len];
            let dot = wide == [b'.' as u16] || wide == [b'.' as u16, b'.' as u16];
            if !dot {
                let name = String::from_utf16_lossy(wide);
                let is_dir = fd.attributes & DIRECTORY != 0;
                let path = dir.join(OsString::from_wide(wide));
                let ext = if is_dir {
                    String::new()
                } else {
                    name.rfind('.').filter(|&i| i > 0).map(|i| name[i + 1..].to_lowercase()).unwrap_or_default()
                };
                out.push(Entry {
                    label: sanitize(&name),
                    lower: name.to_lowercase(),
                    hidden: name.starts_with('.') || fd.attributes & HIDDEN_OR_SYSTEM != 0,
                    size: if is_dir { 0 } else { ((fd.size_high as u64) << 32) | fd.size_low as u64 },
                    modified: filetime(fd.written),
                    path,
                    is_dir,
                    ext,
                });
            }
            // SAFETY: valid handle from FindFirstFileExW.
            if unsafe { FindNextFileW(handle, &mut fd) } == 0 {
                break;
            }
        }
        // SAFETY: closing the handle we opened.
        unsafe { FindClose(handle) };
        Ok(out)
    }
}

#[cfg(windows)]
#[allow(dead_code)]
fn is_hidden_attr(meta: Option<&std::fs::Metadata>) -> bool {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN: u32 = 0x2;
    const SYSTEM: u32 = 0x4;
    meta.is_some_and(|m| m.file_attributes() & (HIDDEN | SYSTEM) != 0)
}

#[cfg(not(windows))]
fn is_hidden_attr(_: Option<&std::fs::Metadata>) -> bool {
    false
}

/// Replaces characters that can disguise a file name (e.g. "gnp.exe" shown as
/// "exe.png" via RIGHT-TO-LEFT OVERRIDE) or break layout.
pub fn sanitize(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}' | '\u{061C}' => '\u{FFFD}',
            c if c.is_control() => '\u{FFFD}',
            c => c,
        })
        .collect()
}

/// Natural ordering: "file2" < "file10". Allocation-free: compares UTF-8 bytes
/// (same order as comparing chars) and digit runs by value.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        let (x, y) = (a[i], b[j]);
        if x.is_ascii_digit() && y.is_ascii_digit() {
            let (si, sj) = (i, j);
            while i < a.len() && a[i].is_ascii_digit() {
                i += 1;
            }
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let trim = |d: &[u8]| -> usize { d.iter().position(|&c| c != b'0').unwrap_or(d.len()) };
            let (na, nb) = (&a[si + trim(&a[si..i])..i], &b[sj + trim(&b[sj..j])..j]);
            let ord = na.len().cmp(&nb.len()).then_with(|| na.cmp(nb));
            if ord != Ordering::Equal {
                return ord;
            }
        } else {
            if x != y {
                return x.cmp(&y);
            }
            i += 1;
            j += 1;
        }
    }
    (a.len() - i).cmp(&(b.len() - j))
}

pub fn display_name(p: &Path) -> String {
    if dirs::home_dir().as_deref() == Some(p) {
        return tr("Home").into();
    }
    match p.file_name() {
        Some(n) => sanitize(&n.to_string_lossy()),
        None => {
            let s = p.display().to_string();
            let t = s.trim_end_matches(['\\', '/']);
            if t.is_empty() {
                "/".into()
            } else {
                t.to_string()
            }
        }
    }
}

/// Path components as (label, path) pairs. Everything above Home collapses into "Home".
pub fn breadcrumbs(p: &Path) -> Vec<(String, PathBuf)> {
    let mut out = breadcrumbs_full(p);
    if let Some(home) = dirs::home_dir() {
        if let Some(i) = out.iter().position(|(_, path)| *path == home) {
            out.drain(..i);
            out[0].0 = tr("Home").into();
        }
    }
    out
}

/// Every path component from the drive / root down, as (label, path) pairs.
pub fn breadcrumbs_full(p: &Path) -> Vec<(String, PathBuf)> {
    let mut acc = PathBuf::new();
    let mut out: Vec<(String, PathBuf)> = Vec::new();
    for c in p.components() {
        match c {
            Component::Prefix(pre) => acc.push(pre.as_os_str()),
            Component::RootDir => {
                acc.push(c.as_os_str());
                let s = acc.display().to_string();
                let t = s.trim_end_matches(['\\', '/']).to_string();
                out.push((if t.is_empty() { "/".into() } else { t }, acc.clone()));
            }
            Component::Normal(n) => {
                acc.push(n);
                out.push((sanitize(&n.to_string_lossy()), acc.clone()));
            }
            _ => {}
        }
    }
    out
}

pub fn human_size(n: u64) -> String {
    const UNITS: [&str; 5] = ["KB", "MB", "GB", "TB", "PB"];
    if n < 1000 {
        return format!("{n} {}", tr("bytes"));
    }
    let mut v = n as f64 / 1000.0;
    let mut u = 0;
    while v >= 1000.0 && u < UNITS.len() - 1 {
        v /= 1000.0;
        u += 1;
    }
    if v >= 100.0 {
        format!("{v:.0} {}", UNITS[u])
    } else {
        format!("{v:.1} {}", UNITS[u])
    }
}

/// Full date and time, e.g. "29 nov 2026, 14:03".
pub fn format_datetime(t: SystemTime) -> String {
    let Ok(d) = t.duration_since(SystemTime::UNIX_EPOCH) else { return String::new() };
    let secs = d.as_secs() as i64 + local_offset_secs();
    let (y, m, day) = civil_from_days(secs.div_euclid(86_400));
    let rem = secs.rem_euclid(86_400);
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{day} {} {y}, {:02}:{:02}", tr(MONTHS[(m - 1) as usize]), rem / 3600, (rem % 3600) / 60)
}

pub fn format_time(t: SystemTime) -> String {
    let Ok(d) = t.duration_since(SystemTime::UNIX_EPOCH) else { return String::new() };
    let secs = d.as_secs() as i64 + local_offset_secs();
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) + local_offset_secs();
    let (days, now_days) = (secs.div_euclid(86_400), now.div_euclid(86_400));
    let rem = secs.rem_euclid(86_400);
    let hm = format!("{:02}:{:02}", rem / 3600, (rem % 3600) / 60);
    if days == now_days {
        format!("{} {hm}", tr("Today"))
    } else if days == now_days - 1 {
        format!("{} {hm}", tr("Yesterday"))
    } else {
        let (y, m, d) = civil_from_days(days);
        const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
        format!("{d} {} {y}", tr(MONTHS[(m - 1) as usize]))
    }
}

/// Days since 1970-01-01 -> (year, month, day). Howard Hinnant's algorithm.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(windows)]
fn local_offset_secs() -> i64 {
    #[repr(C)]
    struct TimeZoneInformation {
        bias: i32,
        standard_name: [u16; 32],
        standard_date: [u16; 8],
        standard_bias: i32,
        daylight_name: [u16; 32],
        daylight_date: [u16; 8],
        daylight_bias: i32,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetTimeZoneInformation(tzi: *mut TimeZoneInformation) -> u32;
    }
    static OFFSET: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    *OFFSET.get_or_init(|| {
        // SAFETY: plain C struct, zero-initialised, filled by the OS.
        let mut tzi: TimeZoneInformation = unsafe { std::mem::zeroed() };
        let bias = match unsafe { GetTimeZoneInformation(&mut tzi) } {
            1 => tzi.bias + tzi.standard_bias,
            2 => tzi.bias + tzi.daylight_bias,
            0 => tzi.bias,
            _ => 0,
        };
        -(bias as i64) * 60
    })
}

#[cfg(not(windows))]
fn local_offset_secs() -> i64 {
    0
}

/// Returns a user-facing error if `name` is not a safe single path component.
pub fn validate_name(name: &str) -> Option<&'static str> {
    if name.is_empty() {
        return Some(tr("Name cannot be empty"));
    }
    if name == "." || name == ".." {
        return Some(tr("“.” and “..” are reserved names"));
    }
    if name.chars().any(|c| c == '/' || c.is_control()) || (cfg!(windows) && name.chars().any(|c| "\\:*?\"<>|".contains(c))) {
        return Some(if cfg!(windows) { tr("Names cannot contain \\ / : * ? \" < > |") } else { tr("Names cannot contain “/”") });
    }
    if cfg!(windows) {
        let stem = name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
        let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || ((stem.starts_with("COM") || stem.starts_with("LPT")) && stem.len() == 4 && stem.as_bytes()[3].is_ascii_digit());
        if reserved || name.ends_with('.') || name.ends_with(' ') {
            return Some(tr("This name is reserved by Windows"));
        }
    }
    None
}

/// Extensions that run code when opened.
pub fn is_executable(ext: &str) -> bool {
    matches!(
        ext,
        "exe"
            | "com"
            | "bat"
            | "cmd"
            | "ps1"
            | "psm1"
            | "vbs"
            | "vbe"
            | "js"
            | "jse"
            | "wsf"
            | "wsh"
            | "msi"
            | "msp"
            | "scr"
            | "hta"
            | "cpl"
            | "jar"
            | "lnk"
            | "url"
            | "reg"
            | "pif"
            | "sh"
            | "appimage"
            | "run"
            | "desktop"
    )
}

fn unique_target(dir: &Path, src: &Path) -> PathBuf {
    let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut target = dir.join(&name);
    if !target.exists() {
        return target;
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 && !src.is_dir() => (name[..i].to_string(), name[i..].to_string()),
        _ => (name.clone(), String::new()),
    };
    for n in 1.. {
        let candidate = if n == 1 { format!("{stem} copy{ext}") } else { format!("{stem} copy {n}{ext}") };
        target = dir.join(candidate);
        if !target.exists() {
            break;
        }
    }
    target
}

/// Copies (or moves, when `cut`) `src` into `dir`, never overwriting existing items.
/// Returns where the item ended up.
pub fn paste(src: &Path, dir: &Path, cut: bool) -> io::Result<PathBuf> {
    if cut && src.parent() == Some(dir) {
        return Ok(src.to_path_buf());
    }
    if src.is_dir() && dir.starts_with(src) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "cannot paste a folder into itself"));
    }
    let target = unique_target(dir, src);
    if cut && std::fs::rename(src, &target).is_ok() {
        return Ok(target);
    }
    copy_recursive(src, &target)?;
    if cut {
        let meta = std::fs::symlink_metadata(src)?;
        if meta.is_dir() { std::fs::remove_dir_all(src) } else { std::fs::remove_file(src) }?;
    }
    Ok(target)
}

/// Moves `src` to exactly `dst` (used by undo/redo). Fails if `dst` exists.
pub fn move_exact(src: &Path, dst: &Path) -> io::Result<()> {
    if dst.exists() {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, "destination exists"));
    }
    if std::fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    // Different drive: copy, then remove the original.
    copy_recursive(src, dst)?;
    let meta = std::fs::symlink_metadata(src)?;
    if meta.is_dir() {
        std::fs::remove_dir_all(src)
    } else {
        std::fs::remove_file(src)
    }
}

/// Recursive copy that never follows symbolic links / junctions, so a crafted
/// link cannot make us copy data from outside the selected tree or loop forever.
fn copy_recursive(src: &Path, dst: &Path) -> io::Result<()> {
    let meta = std::fs::symlink_metadata(src)?;
    if meta.file_type().is_symlink() {
        return Err(io::Error::new(io::ErrorKind::Unsupported, "symbolic links are not copied"));
    }
    if meta.is_dir() {
        std::fs::create_dir(dst)?;
        let mut first_err = None;
        for e in std::fs::read_dir(src)? {
            let e = e?;
            if let Err(err) = copy_recursive(&e.path(), &dst.join(e.file_name())) {
                first_err.get_or_insert(err);
            }
        }
        first_err.map_or(Ok(()), Err)
    } else {
        std::fs::copy(src, dst).map(|_| ())
    }
}

pub fn open_terminal(dir: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Command;
        const CREATE_NEW_CONSOLE: u32 = 0x10;
        if Command::new("wt.exe").arg("-d").arg(dir).spawn().is_ok() {
            return Ok(());
        }
        Command::new("powershell.exe").arg("-NoExit").current_dir(dir).creation_flags(CREATE_NEW_CONSOLE).spawn().map(|_| ())
    }
    #[cfg(not(windows))]
    {
        for term in ["kgx", "gnome-terminal", "konsole", "xfce4-terminal", "x-terminal-emulator", "xterm"] {
            if crate::core::extras::cmd(term).current_dir(dir).spawn().is_ok() {
                return Ok(());
            }
        }
        Err(io::Error::new(io::ErrorKind::NotFound, "no terminal emulator found"))
    }
}

/// Finder-style "Kind" column text.
pub fn kind(e: &Entry) -> String {
    if e.is_dir {
        return tr("Folder").into();
    }
    let (fmt, key) = match e.ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "ico" | "tif" | "tiff" | "heic" | "avif" => (true, "image"),
        "mp4" | "m4v" | "mkv" | "mov" | "webm" | "avi" | "wmv" => (true, "video"),
        "mp3" | "flac" | "wav" | "ogg" | "opus" | "m4a" | "aac" | "wma" => (true, "audio"),
        "zip" | "rar" | "7z" | "tar" | "gz" | "xz" | "bz2" | "zst" => (true, "archive"),
        "pdf" => (false, "PDF document"),
        "doc" | "docx" | "odt" | "rtf" => (false, "Word document"),
        "xls" | "xlsx" | "ods" | "csv" => (false, "Spreadsheet"),
        "ppt" | "pptx" | "odp" => (false, "Presentation"),
        "txt" | "md" | "log" => (false, "Plain text"),
        "exe" | "msi" | "appimage" => (false, "Application"),
        "lnk" | "url" => (false, "Shortcut"),
        "iso" | "img" => (false, "Disk image"),
        "ttf" | "otf" | "woff" | "woff2" => (false, "Font"),
        "" => (false, "Document"),
        _ => return format!("{} {}", e.ext.to_uppercase(), tr("file")),
    };
    if fmt {
        format!("{} {}", e.ext.to_uppercase(), tr(key))
    } else {
        tr(key).into()
    }
}

#[cfg(test)]
mod natural_tests {
    use super::natural_cmp;
    use std::cmp::Ordering::*;

    #[test]
    fn orders_like_humans() {
        assert_eq!(natural_cmp("file2", "file10"), Less);
        assert_eq!(natural_cmp("file10", "file2"), Greater);
        assert_eq!(natural_cmp("file02", "file2"), Equal);
        assert_eq!(natural_cmp("a", "ab"), Less);
        assert_eq!(natural_cmp("", ""), Equal);
        assert_eq!(natural_cmp("10.0.26100.1", "10.0.9200.1"), Greater);
        assert_eq!(natural_cmp("ábc", "abc"), Greater);
        let mut v = vec!["img12", "img1", "img2", "img10", "b", "a10b", "a2b"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, ["a2b", "a10b", "b", "img1", "img2", "img10", "img12"]);
    }
}
