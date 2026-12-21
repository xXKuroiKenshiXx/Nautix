//! Context-menu extras: archives (compress / extract), symbolic links,
//! "Open With", and Nautilus-compatible user scripts.
//!
//! Archives use tools the system already has: `tar.exe` (bsdtar) on Windows;
//! on Linux `bsdtar`, `7z`, `unzip`, `unrar`, `zip` or GNU `tar`, whichever exists.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const ARCHIVE_EXTS: &[&str] =
    &[".zip", ".tar", ".tar.gz", ".tgz", ".tar.bz2", ".tbz2", ".tar.xz", ".txz", ".tar.zst", ".7z", ".rar", ".gz", ".bz2", ".xz"];

/// Archive suffix of a file name (longest match), if it is an archive.
fn archive_suffix(name: &str) -> Option<&'static str> {
    let lower = name.to_lowercase();
    ARCHIVE_EXTS.iter().filter(|s| lower.ends_with(**s) && lower.len() > s.len()).max_by_key(|s| s.len()).copied()
}

pub fn is_archive(path: &Path) -> bool {
    path.is_file() && path.file_name().is_some_and(|n| archive_suffix(&n.to_string_lossy()).is_some())
}

/// A command for a host program. Inside a Flatpak sandbox it runs on the host
/// through `flatpak-spawn --host`, so terminals, archivers and scripts are found.
pub fn cmd(prog: impl AsRef<std::ffi::OsStr>) -> Command {
    #[cfg(target_os = "linux")]
    if in_flatpak() {
        let mut c = Command::new("flatpak-spawn");
        c.arg("--host").arg(prog);
        return c;
    }
    Command::new(prog)
}

#[cfg(target_os = "linux")]
fn in_flatpak() -> bool {
    static IN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *IN.get_or_init(|| Path::new("/.flatpak-info").exists())
}

fn quiet(cmd: &mut Command) -> &mut Command {
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Runs a command; Ok if it exited successfully, Err with its stderr otherwise.
/// `NotFound` means the program does not exist (try the next one).
fn run(cmd: &mut Command) -> io::Result<()> {
    let out = quiet(cmd).output()?;
    if out.status.success() {
        Ok(())
    } else {
        let msg = String::from_utf8_lossy(&out.stderr).trim().lines().last().unwrap_or("failed").to_string();
        Err(io::Error::other(msg))
    }
}

fn unique(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let mut p = dir.join(format!("{stem}{ext}"));
    let mut n = 2;
    while p.exists() || p.symlink_metadata().is_ok() {
        p = dir.join(format!("{stem} {n}{ext}"));
        n += 1;
    }
    p
}

// ------------------------------------------------------------------ archives

/// Compresses `paths` (all in one folder) into a new archive next to them.
pub fn compress(paths: &[PathBuf]) -> Result<PathBuf, String> {
    let first = paths.first().ok_or("nothing to compress")?;
    let dir = first.parent().ok_or("no parent folder")?.to_path_buf();
    let names: Vec<_> = paths.iter().filter_map(|p| p.file_name().map(|n| n.to_os_string())).collect();
    let stem = if paths.len() == 1 {
        let n = first.file_name().unwrap_or_default().to_string_lossy().into_owned();
        match (first.is_file(), n.rfind('.')) {
            (true, Some(i)) if i > 0 => n[..i].to_string(),
            _ => n,
        }
    } else {
        crate::core::i18n::tr("Archive").to_string()
    };
    let zip = unique(&dir, &stem, ".zip");
    #[cfg(windows)]
    let res = run(cmd("tar.exe").arg("-a").arg("-cf").arg(&zip).args(&names).current_dir(&dir));
    #[cfg(not(windows))]
    let res = match run(cmd("zip").arg("-r").arg("-q").arg("-y").arg(&zip).args(&names).current_dir(&dir)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            match run(cmd("bsdtar").arg("-a").arg("-cf").arg(&zip).args(&names).current_dir(&dir)) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    let tgz = unique(&dir, &stem, ".tar.gz");
                    return run(cmd("tar").arg("-czf").arg(&tgz).args(&names).current_dir(&dir))
                        .map(|_| tgz)
                        .map_err(|e| e.to_string());
                }
                r => r,
            }
        }
        r => r,
    };
    match res {
        Ok(()) => Ok(zip),
        Err(e) => {
            let _ = std::fs::remove_file(&zip);
            Err(e.to_string())
        }
    }
}

/// Extracts `archive` into `dest_dir`. Archives with a single top-level item
/// are unpacked as that item; others go into a folder named after the archive.
/// Returns what was created.
pub fn extract(archive: &Path, dest_dir: &Path) -> Result<PathBuf, String> {
    let name = archive.file_name().ok_or("bad archive")?.to_string_lossy().into_owned();
    let suffix = archive_suffix(&name).ok_or("not an archive")?;
    let stem = &name[..name.len() - suffix.len()];
    // Unpack into a hidden work folder first, then decide the final name.
    let work = unique(dest_dir, &format!(".nautix-extract-{stem}"), "");
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    if let Err(e) = extract_with_tools(archive, &work, suffix) {
        let _ = std::fs::remove_dir_all(&work);
        return Err(e);
    }
    // Single top-level item: lift it out of the wrapper folder.
    let items: Vec<_> = std::fs::read_dir(&work).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    if let [only] = items.as_slice() {
        let target = dest_dir.join(only.file_name().unwrap_or_default());
        if target.symlink_metadata().is_err() && std::fs::rename(only, &target).is_ok() {
            let _ = std::fs::remove_dir(&work);
            return Ok(target);
        }
    }
    let out = unique(dest_dir, stem, "");
    std::fs::rename(&work, &out).map_err(|e| e.to_string())?;
    Ok(out)
}

fn extract_with_tools(archive: &Path, out: &Path, suffix: &str) -> Result<(), String> {
    let mut tries: Vec<Command> = Vec::new();
    #[cfg(windows)]
    {
        let mut c = cmd("tar.exe");
        c.arg("-xf").arg(archive).arg("-C").arg(out);
        tries.push(c);
        for exe in [r"C:\Program Files\7-Zip\7z.exe", "7z.exe"] {
            let mut c = cmd(exe);
            c.arg("x").arg("-y").arg(format!("-o{}", out.display())).arg(archive);
            tries.push(c);
        }
    }
    #[cfg(not(windows))]
    {
        let mut c = cmd("bsdtar");
        c.arg("-xf").arg(archive).arg("-C").arg(out);
        tries.push(c);
        // Tarballs go through tar: 7z would only remove the compression layer.
        let tarball = suffix.starts_with(".tar") || matches!(suffix, ".tgz" | ".tbz2" | ".txz");
        if tarball {
            let mut c = cmd("tar");
            c.arg("-xf").arg(archive).arg("-C").arg(out);
            tries.push(c);
        }
        for exe in ["7z", "7zz", "7za"] {
            let mut c = cmd(exe);
            c.arg("x").arg("-y").arg(format!("-o{}", out.display())).arg(archive);
            tries.push(c);
        }
        match suffix {
            ".zip" => {
                let mut c = cmd("unzip");
                c.arg("-q").arg("-o").arg(archive).arg("-d").arg(out);
                tries.push(c);
            }
            ".rar" => {
                let mut c = cmd("unrar");
                c.arg("x").arg("-o+").arg(archive).arg(out.as_os_str().to_string_lossy().to_string() + "/");
                tries.push(c);
            }
            ".gz" | ".bz2" | ".xz" => {
                // A single compressed file (not a tarball).
                let tool = match suffix {
                    ".gz" => "gzip",
                    ".bz2" => "bzip2",
                    _ => "xz",
                };
                let name = archive.file_name().unwrap_or_default().to_string_lossy();
                let target = out.join(&name[..name.len() - suffix.len()]);
                let file = std::fs::File::create(&target).map_err(|e| e.to_string())?;
                let mut c = cmd(tool);
                c.arg("-dc").arg(archive).stdout(file);
                let ok = c.stdin(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
                return if ok { Ok(()) } else { Err(format!("{tool} failed")) };
            }
            _ => {
                let mut c = cmd("tar");
                c.arg("-xf").arg(archive).arg("-C").arg(out);
                tries.push(c);
            }
        }
    }
    let _ = suffix;
    let mut last = crate::core::i18n::tr("No program to extract this archive was found").to_string();
    for mut c in tries {
        match run(&mut c) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => last = e.to_string(),
        }
    }
    Err(last)
}

// ------------------------------------------------------------------ links

/// Creates a symbolic link to each of `paths` inside `dest`. Links in the
/// item's own folder get a " (link)" style name. Returns the links made.
pub fn make_links(paths: &[PathBuf], dest: &Path) -> (Vec<PathBuf>, Option<String>) {
    let mut made = Vec::new();
    let mut err = None;
    for src in paths {
        let name = src.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let link = if src.parent() == Some(dest) {
            let (stem, ext) = match name.rfind('.') {
                Some(i) if i > 0 && !src.is_dir() => (&name[..i], &name[i..]),
                _ => (name.as_str(), ""),
            };
            unique(dest, &format!("{stem} {}", crate::core::i18n::tr("(link)")), ext)
        } else {
            let (stem, ext) = (name.as_str(), "");
            unique(dest, stem, ext)
        };
        match symlink(src, &link) {
            Ok(()) => made.push(link),
            Err(e) => err = Some(e.to_string()),
        }
    }
    (made, err)
}

#[cfg(unix)]
fn symlink(src: &Path, link: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(src, link)
}

#[cfg(windows)]
fn symlink(src: &Path, link: &Path) -> io::Result<()> {
    let res =
        if src.is_dir() { std::os::windows::fs::symlink_dir(src, link) } else { std::os::windows::fs::symlink_file(src, link) };
    match res {
        // Symlinks need Developer Mode or admin; a junction works for folders without it.
        Err(_) if src.is_dir() => {
            run(cmd("cmd.exe").arg("/c").arg("mklink").arg("/J").arg(link).arg(src)).map_err(|_| {
                io::Error::other(crate::core::i18n::tr("Turn on Developer Mode in Windows to create links"))
            })
        }
        Err(e) if e.raw_os_error() == Some(1314) => {
            Err(io::Error::other(crate::core::i18n::tr("Turn on Developer Mode in Windows to create links")))
        }
        r => r,
    }
}

// ------------------------------------------------------------------ open with

#[derive(Clone, Debug)]
#[cfg_attr(windows, allow(dead_code))]
pub struct App {
    /// Desktop file id ("org.gnome.TextEditor.desktop").
    pub id: String,
    pub name: String,
    exec: String,
    pub is_default: bool,
}

#[cfg(not(windows))]
type AppCache = std::sync::Mutex<Option<std::collections::HashMap<String, (String, Vec<App>)>>>;
#[cfg(not(windows))]
static CACHE: AppCache = std::sync::Mutex::new(None);

#[cfg(not(windows))]
fn application_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(d) = dirs::data_dir() {
        dirs.push(d.join("applications"));
    }
    let sys = std::env::var("XDG_DATA_DIRS").unwrap_or_default();
    let sys = if sys.is_empty() { "/usr/local/share:/usr/share".to_string() } else { sys };
    dirs.extend(sys.split(':').filter(|s| !s.is_empty()).map(|s| Path::new(s).join("applications")));
    for d in ["/usr/local/share/applications", "/usr/share/applications", "/var/lib/flatpak/exports/share/applications", "/var/lib/snapd/desktop/applications", "/run/host/usr/share/applications"] {
        dirs.push(PathBuf::from(d));
    }
    if let Some(h) = dirs::home_dir() {
        dirs.push(h.join(".local/share/flatpak/exports/share/applications"));
    }
    let mut seen = std::collections::HashSet::new();
    dirs.retain(|d| seen.insert(d.clone()));
    dirs
}

/// `.desktop` files of an applications folder with their desktop ids
/// (sub-folders become prefixes: kde4/foo.desktop -> kde4-foo.desktop).
#[cfg(not(windows))]
fn desktop_files(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else { return out };
    for f in rd.flatten() {
        let name = f.file_name().to_string_lossy().into_owned();
        let path = f.path();
        if path.is_dir() {
            for (id, p) in desktop_files(&path) {
                out.push((format!("{name}-{id}"), p));
            }
        } else if name.ends_with(".desktop") {
            out.push((name, path));
        }
    }
    out
}

#[cfg(not(windows))]
fn mime_dirs() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = dirs::data_dir().into_iter().collect();
    let sys = std::env::var("XDG_DATA_DIRS").unwrap_or_default();
    v.extend(sys.split(':').filter(|s| !s.is_empty()).map(PathBuf::from));
    v.push("/usr/share".into());
    v.into_iter().map(|d| d.join("mime")).collect()
}

/// MIME type from shared-mime-info's glob list, for systems without xdg-utils.
#[cfg(not(windows))]
fn mime_from_globs(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_string_lossy().to_lowercase();
    let mut best: Option<(usize, String)> = None;
    for d in mime_dirs() {
        let Ok(text) = std::fs::read_to_string(d.join("globs2")) else { continue };
        for line in text.lines().filter(|l| !l.starts_with('#')) {
            let mut parts = line.split(':');
            let (Some(_), Some(mime), Some(glob)) = (parts.next(), parts.next(), parts.next()) else { continue };
            if let Some(suffix) = glob.strip_prefix('*') {
                if !suffix.contains(['*', '?', '[']) && name.ends_with(&suffix.to_lowercase()) && best.as_ref().is_none_or(|b| suffix.len() > b.0) {
                    best = Some((suffix.len(), mime.to_string()));
                }
            }
        }
        if best.is_some() {
            break;
        }
    }
    best.map(|b| b.1)
}

/// Parent types (application/x-shellscript -> text/plain) from shared-mime-info.
#[cfg(not(windows))]
fn mime_parents(mime: &str) -> Vec<String> {
    let mut out = Vec::new();
    for d in mime_dirs() {
        let Ok(text) = std::fs::read_to_string(d.join("subclasses")) else { continue };
        for line in text.lines() {
            if let Some((child, parent)) = line.split_once(' ') {
                if child == mime && !out.iter().any(|p| p == parent) {
                    out.push(parent.to_string());
                }
            }
        }
    }
    out
}

/// Default app from mimeapps.list, for systems without xdg-utils.
#[cfg(not(windows))]
fn default_from_mimeapps(mime: &str) -> Option<String> {
    let mut files: Vec<PathBuf> = dirs::config_dir().map(|c| c.join("mimeapps.list")).into_iter().collect();
    files.extend(dirs::data_dir().map(|d| d.join("applications/mimeapps.list")));
    files.push("/etc/xdg/mimeapps.list".into());
    files.push("/usr/share/applications/mimeapps.list".into());
    for f in files {
        let Ok(text) = std::fs::read_to_string(f) else { continue };
        let mut inside = false;
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') {
                inside = line == "[Default Applications]";
            } else if inside {
                if let Some(v) = line.strip_prefix(mime).and_then(|r| r.strip_prefix('=')) {
                    if let Some(id) = v.split(';').find(|s| !s.is_empty()) {
                        return Some(id.to_string());
                    }
                }
            }
        }
    }
    None
}

/// Applications that can open `path` (Linux: from .desktop files), and its MIME type.
#[cfg(not(windows))]
pub fn apps_for(path: &Path) -> (String, Vec<App>) {
    let key = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_else(|| path.display().to_string());
    if let Some(hit) = CACHE.lock().ok().and_then(|c| c.as_ref().and_then(|m| m.get(&key).cloned())) {
        return hit;
    }
    let output = |c: &mut Command| {
        quiet(c).stdout(Stdio::piped()).output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    };
    let mime = output(cmd("xdg-mime").arg("query").arg("filetype").arg(path))
        .filter(|m| m.contains('/'))
        .or_else(|| output(cmd("file").arg("--mime-type").arg("-b").arg(path)).filter(|m| m.contains('/')))
        .or_else(|| mime_from_globs(path))
        .unwrap_or_default();
    let default = output(cmd("xdg-mime").arg("query").arg("default").arg(&mime))
        .filter(|d| !d.is_empty())
        .or_else(|| default_from_mimeapps(&mime))
        .unwrap_or_default();
    // Accept the exact type, its parents (x-shellscript -> text/plain) and "major/*".
    let mut wanted = vec![mime.clone()];
    wanted.extend(mime_parents(&mime));
    if mime.starts_with("text/") && !wanted.iter().any(|m| m == "text/plain") {
        wanted.push("text/plain".into());
    }
    wanted.push(mime.split('/').next().unwrap_or("").to_string() + "/*");
    let mut apps: Vec<App> = Vec::new();
    let mut every: Vec<App> = Vec::new();
    for dir in application_dirs() {
        for (id, file) in desktop_files(&dir) {
            if apps.iter().chain(every.iter()).any(|a| a.id == id) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&file) else { continue };
            let (mut name, mut exec, mut mimes, mut hidden, mut in_entry) = (None, None, String::new(), false, false);
            for line in text.lines() {
                if line.starts_with('[') {
                    in_entry = line == "[Desktop Entry]";
                    continue;
                }
                if !in_entry {
                    continue;
                }
                if let Some(v) = line.strip_prefix("Name=") {
                    name.get_or_insert(v.to_string());
                } else if let Some(v) = line.strip_prefix("Exec=") {
                    exec.get_or_insert(v.to_string());
                } else if let Some(v) = line.strip_prefix("MimeType=") {
                    mimes = v.to_string();
                } else if line == "NoDisplay=true" || line == "Hidden=true" {
                    hidden = true;
                }
            }
            let (Some(name), Some(exec), false) = (name, exec, hidden) else { continue };
            let takes_files = ["%f", "%F", "%u", "%U"].iter().any(|k| exec.contains(k));
            let app = App { is_default: id == default, id, name, exec };
            if !mime.is_empty() && mimes.split(';').any(|m| wanted.iter().any(|w| w == m)) {
                apps.push(app);
            } else if takes_files {
                every.push(app);
            }
        }
    }
    // Nothing registered for this type: offer every app that accepts files.
    if apps.is_empty() {
        apps = every;
    }
    apps.sort_by(|a, b| b.is_default.cmp(&a.is_default).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    let result = (mime, apps);
    if result.1.is_empty() {
        return result;
    }
    if let Ok(mut c) = CACHE.lock() {
        c.get_or_insert_with(Default::default).insert(key, result.clone());
    }
    result
}

/// Opens `paths` with `app`.
#[cfg(not(windows))]
pub fn launch(app: &App, paths: &[PathBuf]) -> io::Result<()> {
    if quiet(cmd("gio").arg("launch").arg(find_desktop(&app.id).unwrap_or_default()).args(paths)).spawn().is_ok() {
        return Ok(());
    }
    // Expand the Exec line ourselves: %f/%u = one file, %F/%U = all files.
    let mut argv: Vec<String> = Vec::new();
    for tok in shell_split(&app.exec) {
        match tok.as_str() {
            "%f" | "%u" => argv.extend(paths.first().map(|p| p.display().to_string())),
            "%F" | "%U" => argv.extend(paths.iter().map(|p| p.display().to_string())),
            t if t.len() == 2 && t.starts_with('%') => {}
            t => argv.push(t.replace("%%", "%")),
        }
    }
    if !app.exec.contains("%f") && !app.exec.to_lowercase().contains("%u") {
        argv.extend(paths.iter().map(|p| p.display().to_string()));
    }
    let (prog, args) = argv.split_first().ok_or_else(|| io::Error::other("empty Exec"))?;
    quiet(cmd(prog).args(args)).spawn().map(|_| ())
}

#[cfg(not(windows))]
fn find_desktop(id: &str) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = dirs::data_dir().map(|d| d.join("applications")).into_iter().collect();
    let sys = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    dirs.extend(sys.split(':').map(|s| Path::new(s).join("applications")));
    dirs.into_iter().map(|d| d.join(id)).find(|p| p.exists())
}

#[cfg(not(windows))]
fn shell_split(s: &str) -> Vec<String> {
    let (mut out, mut cur, mut quote, mut esc) = (Vec::new(), String::new(), false, false);
    for ch in s.chars() {
        match ch {
            _ if esc => {
                cur.push(ch);
                esc = false;
            }
            '\\' => esc = true,
            '"' => quote = !quote,
            c if c.is_whitespace() && !quote => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Makes `app` the default for `mime`.
#[cfg(not(windows))]
pub fn set_default(app: &App, mime: &str) -> io::Result<()> {
    if run(cmd("xdg-mime").arg("default").arg(&app.id).arg(mime)).is_err() {
        write_mimeapps_default(&app.id, mime)?;
    }
    // Forget cached lists so the new default shows up.
    if let Ok(mut c) = CACHE.lock() {
        *c = None;
    }
    Ok(())
}

/// Sets the default in ~/.config/mimeapps.list directly (no xdg-utils installed).
#[cfg(not(windows))]
fn write_mimeapps_default(id: &str, mime: &str) -> io::Result<()> {
    let file = dirs::config_dir().ok_or_else(|| io::Error::other("no config dir"))?.join("mimeapps.list");
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    let entry = format!("{mime}={id};");
    let mut out: Vec<String> = Vec::new();
    let (mut inside, mut done) = (false, false);
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            if inside && !done {
                out.push(entry.clone());
                done = true;
            }
            inside = t == "[Default Applications]";
        } else if inside && t.strip_prefix(mime).is_some_and(|r| r.starts_with('=')) {
            if !done {
                out.push(entry.clone());
                done = true;
            }
            continue;
        }
        out.push(line.to_string());
    }
    if !done {
        if !inside {
            out.push("[Default Applications]".into());
        }
        out.push(entry);
    }
    std::fs::write(file, out.join("\n") + "\n")
}

/// Windows: the system "Open with" dialog (it has "Always use this app").
#[cfg(windows)]
pub fn open_with_dialog(path: &Path) -> io::Result<()> {
    cmd("rundll32.exe").arg("shell32.dll,OpenAs_RunDLL").arg(path).spawn().map(|_| ())
}

#[cfg(windows)]
pub fn apps_for(_: &Path) -> (String, Vec<App>) {
    (String::new(), Vec::new())
}

// ------------------------------------------------------------------ scripts

/// Folders scripts are read from. On Linux this includes Nautilus's own folder,
/// so existing Nautilus scripts work as they are.
pub fn script_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    #[cfg(not(windows))]
    if let Some(d) = dirs::data_dir() {
        v.push(d.join("nautix").join("scripts"));
        v.push(d.join("nautilus").join("scripts"));
    }
    #[cfg(windows)]
    if let Some(d) = dirs::data_dir() {
        v.push(d.join("Nautix").join("scripts"));
    }
    v
}

/// Scripts, sorted by name (one level, plus one level of sub-folders as groups).
/// Cached for a couple of seconds, since menus ask every frame.
pub fn scripts() -> Vec<(String, PathBuf)> {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    type Listed = Option<(Instant, Vec<(String, PathBuf)>)>;
    static CACHE: Mutex<Listed> = Mutex::new(None);
    if let Ok(c) = CACHE.lock() {
        if let Some((t, v)) = c.as_ref() {
            if t.elapsed() < Duration::from_secs(2) {
                return v.clone();
            }
        }
    }
    let mut out = Vec::new();
    for dir in script_dirs() {
        collect_scripts(&dir, "", &mut out, 0);
    }
    out.sort_by_key(|a| a.0.to_lowercase());
    out.dedup_by(|a, b| a.0 == b.0);
    if let Ok(mut c) = CACHE.lock() {
        *c = Some((Instant::now(), out.clone()));
    }
    out
}

fn collect_scripts(dir: &Path, prefix: &str, out: &mut Vec<(String, PathBuf)>, depth: u8) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let path = e.path();
        if path.is_dir() {
            if depth == 0 {
                collect_scripts(&path, &format!("{prefix}{name} › "), out, 1);
            }
        } else if is_script(&path) {
            out.push((format!("{prefix}{name}"), path));
        }
    }
}

#[cfg(unix)]
fn is_script(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
}

#[cfg(windows)]
fn is_script(p: &Path) -> bool {
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    matches!(ext.as_str(), "bat" | "cmd" | "ps1" | "exe" | "py" | "vbs")
}

/// Runs a script with the selected items, the Nautilus way: paths as arguments,
/// in the current folder, with the NAUTILUS_SCRIPT_* variables set.
pub fn run_script(script: &Path, selected: &[PathBuf], cwd: &Path) -> io::Result<()> {
    let paths: String = selected.iter().map(|p| format!("{}\n", p.display())).collect();
    let uri = |p: &Path| format!("file://{}", p.display().to_string().replace('\\', "/"));
    let uris: String = selected.iter().map(|p| uri(p) + "\n").collect();
    #[cfg(windows)]
    let mut cmd = {
        let ext = script.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let mut c = match ext.as_str() {
            "ps1" => {
                let mut c = cmd("powershell.exe");
                c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]).arg(script);
                c
            }
            "bat" | "cmd" => {
                let mut c = cmd("cmd.exe");
                c.arg("/c").arg(script);
                c
            }
            "py" => {
                let mut c = cmd("py");
                c.arg(script);
                c
            }
            "vbs" => {
                let mut c = cmd("wscript.exe");
                c.arg(script);
                c
            }
            _ => cmd(script),
        };
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        if ext != "exe" {
            c.creation_flags(CREATE_NO_WINDOW);
        }
        c
    };
    #[cfg(not(windows))]
    let mut cmd = cmd(script);
    cmd.args(selected)
        .current_dir(cwd)
        .env("NAUTILUS_SCRIPT_SELECTED_FILE_PATHS", &paths)
        .env("NAUTILUS_SCRIPT_SELECTED_URIS", &uris)
        .env("NAUTILUS_SCRIPT_CURRENT_URI", uri(cwd))
        .env("NAUTIX_SCRIPT_SELECTED_FILE_PATHS", &paths)
        .env("NAUTIX_SCRIPT_CURRENT_DIR", cwd)
        .stdin(Stdio::null())
        .spawn()
        .map(|_| ())
}

/// Opens (creating it first) the user's scripts folder.
pub fn scripts_folder() -> Option<PathBuf> {
    let dir = script_dirs().into_iter().next()?;
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_suffix_prefers_longest() {
        assert_eq!(archive_suffix("a.tar.gz"), Some(".tar.gz"));
        assert_eq!(archive_suffix("A.ZIP"), Some(".zip"));
        assert_eq!(archive_suffix("notes.txt"), None);
        assert_eq!(archive_suffix(".zip"), None);
    }

    #[test]
    fn compress_and_extract_roundtrip() {
        let tmp = std::env::temp_dir().join(format!("nautix-extras-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("src/inner")).unwrap();
        std::fs::write(tmp.join("src/inner/a.txt"), "hello").unwrap();
        let zip = compress(&[tmp.join("src")]).expect("compress");
        assert!(zip.exists());
        let out = tmp.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let got = extract(&zip, &out).expect("extract");
        // Single top-level folder is lifted out of the wrapper.
        assert_eq!(got, out.join("src"));
        assert_eq!(std::fs::read_to_string(out.join("src/inner/a.txt")).unwrap(), "hello");
        let _ = std::fs::remove_dir_all(&tmp);
    }
}

#[cfg(test)]
mod i18n_tests {
    #[test]
    fn new_menu_labels_have_spanish() {
        for k in ["Compress", "Extract Here", "Make Link", "Open With", "Open With…", "Set as Default", "Open Scripts Folder", "Use system title bar", "Link in", "Extract to", "Run", "Run in Terminal"] {
            crate::core::i18n::set(crate::core::i18n::Lang::Es);
            assert_ne!(crate::core::i18n::tr(k), k, "missing Spanish for {k}");
        }
    }
}

// ---------------------------------------------------------------------------
// Running programs
// ---------------------------------------------------------------------------

/// True for files the OS can run as a program: on Linux a regular file with an
/// execute bit, on Windows a file with a runnable extension.
pub fn is_runnable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        use std::io::Read;
        if !std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0) {
            return false;
        }
        // Drives mounted from Windows (NTFS, FAT, exFAT) mark every file as
        // executable, so also require a real program: an ELF binary (this
        // includes AppImages) or a script with a "#!" line.
        let mut head = [0u8; 4];
        std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut head)).is_ok() && (head == *b"\x7fELF" || head.starts_with(b"#!"))
    }
    #[cfg(not(unix))]
    {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        matches!(ext.as_str(), "exe" | "com" | "bat" | "cmd" | "ps1")
    }
}

/// Starts a program directly, in its own folder.
pub fn run_program(path: &Path) -> io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    #[cfg(unix)]
    {
        cmd(path).current_dir(dir).stdin(Stdio::null()).spawn().map(|_| ())
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
        open::that_detached(path)
    }
}

/// Runs a program inside a new terminal window that stays open after it exits.
pub fn run_in_terminal(path: &Path) -> io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_CONSOLE: u32 = 0x10;
        let ps1 = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("ps1"));
        let mut c = if ps1 {
            let mut c = Command::new("powershell.exe");
            c.arg("-NoExit").arg("-ExecutionPolicy").arg("Bypass").arg("-File").arg(path);
            c
        } else {
            let mut c = Command::new("cmd.exe");
            c.arg("/k").arg(path);
            c
        };
        c.current_dir(dir).creation_flags(CREATE_NEW_CONSOLE).spawn().map(|_| ())
    }
    #[cfg(not(windows))]
    {
        const KEEP: &str = "\"$0\"; s=$?; echo; printf '[exit %s] Press Enter to close' \"$s\"; read _";
        let terms: [(&str, &[&str]); 6] = [
            ("kgx", &["--"]),
            ("gnome-terminal", &["--"]),
            ("konsole", &["-e"]),
            ("xfce4-terminal", &["-x"]),
            ("x-terminal-emulator", &["-e"]),
            ("xterm", &["-e"]),
        ];
        for (term, flag) in terms {
            let ok = cmd(term).args(flag).arg("sh").arg("-c").arg(KEEP).arg(path).current_dir(dir).spawn().is_ok();
            if ok {
                return Ok(());
            }
        }
        Err(io::Error::new(io::ErrorKind::NotFound, "no terminal emulator found"))
    }
}

#[cfg(all(test, unix))]
mod run_tests {
    use super::*;

    #[test]
    fn exec_bit_makes_a_file_runnable() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("nautix-run-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("hello");
        std::fs::write(&f, "#!/bin/sh\ntouch \"$(dirname \"$0\")/ran\"\n").unwrap();
        assert!(!is_runnable(&f));
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(is_runnable(&f));
        assert!(!is_runnable(&dir));
        let png = dir.join("picture.png");
        std::fs::write(&png, b"\x89PNG\r\n").unwrap();
        std::fs::set_permissions(&png, std::fs::Permissions::from_mode(0o777)).unwrap();
        assert!(!is_runnable(&png));
        run_program(&f).unwrap();
        for _ in 0..50 {
            if dir.join("ran").exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(dir.join("ran").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(all(test, target_os = "linux"))]
mod open_with_tests {
    use super::*;

    #[test]
    fn mime_type_found_without_xdg_utils() {
        if !Path::new("/usr/share/mime/globs2").exists() {
            return;
        }
        assert_eq!(mime_from_globs(Path::new("/x/notes.txt")).as_deref(), Some("text/plain"));
        assert!(mime_parents("application/x-shellscript").iter().any(|p| p == "text/plain"));
        let (mime, apps) = apps_for(Path::new("/etc/hostname"));
        println!("mime={mime} apps={:?}", apps.iter().map(|a| &a.name).collect::<Vec<_>>());
    }
}
