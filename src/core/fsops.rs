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

#[cfg(windows)]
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

/// Natural ordering: "file2" < "file10".
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut ai, mut bi) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (ai.peek().copied(), bi.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let na = take_digits(&mut ai);
                let nb = take_digits(&mut bi);
                let (ta, tb) = (na.trim_start_matches('0'), nb.trim_start_matches('0'));
                let ord = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb));
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (Some(x), Some(y)) => {
                if x != y {
                    return x.cmp(&y);
                }
                ai.next();
                bi.next();
            }
        }
    }
}

fn take_digits(it: &mut std::iter::Peekable<std::str::Chars>) -> String {
    let mut s = String::new();
    while let Some(c) = it.peek().copied().filter(char::is_ascii_digit) {
        s.push(c);
        it.next();
    }
    s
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
    use std::process::Command;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_CONSOLE: u32 = 0x10;
        if Command::new("wt.exe").arg("-d").arg(dir).spawn().is_ok() {
            return Ok(());
        }
        Command::new("powershell.exe").arg("-NoExit").current_dir(dir).creation_flags(CREATE_NEW_CONSOLE).spawn().map(|_| ())
    }
    #[cfg(not(windows))]
    {
        for term in ["kgx", "gnome-terminal", "konsole", "xfce4-terminal", "x-terminal-emulator", "xterm"] {
            if Command::new(term).current_dir(dir).spawn().is_ok() {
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
