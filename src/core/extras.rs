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

/// Applications that can open `path` (Linux: from .desktop files), and its MIME type.
#[cfg(not(windows))]
pub fn apps_for(path: &Path) -> (String, Vec<App>) {
    let key = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_else(|| path.display().to_string());
    if let Some(hit) = CACHE.lock().ok().and_then(|c| c.as_ref().and_then(|m| m.get(&key).cloned())) {
        return hit;
    }
    let output = |c: &mut Command| {
        quiet(c).output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    };
    let mime = output(cmd("xdg-mime").arg("query").arg("filetype").arg(path)).unwrap_or_default();
    let default = output(cmd("xdg-mime").arg("query").arg("default").arg(&mime)).unwrap_or_default();
    let major = mime.split('/').next().unwrap_or("").to_string() + "/*";
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(d) = dirs::data_dir() {
        dirs.push(d.join("applications"));
    }
    let sys = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    dirs.extend(sys.split(':').filter(|s| !s.is_empty()).map(|s| Path::new(s).join("applications")));
    dirs.push(PathBuf::from("/var/lib/flatpak/exports/share/applications"));
    if let Some(h) = dirs::home_dir() {
        dirs.push(h.join(".local/share/flatpak/exports/share/applications"));
    }
    let mut apps: Vec<App> = Vec::new();
    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for f in rd.flatten() {
            let id = f.file_name().to_string_lossy().into_owned();
            if !id.ends_with(".desktop") || apps.iter().any(|a| a.id == id) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(f.path()) else { continue };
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
            let matches = !mime.is_empty() && mimes.split(';').any(|m| m == mime || m == major);
            if let (Some(name), Some(exec), true, false) = (name, exec, matches, hidden) {
                apps.push(App { is_default: id == default, id, name, exec });
            }
        }
    }
    apps.sort_by(|a, b| b.is_default.cmp(&a.is_default).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    let result = (mime, apps);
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
    run(cmd("xdg-mime").arg("default").arg(&app.id).arg(mime))?;
    // Forget cached lists so the new default shows up.
    if let Ok(mut c) = CACHE.lock() {
        *c = None;
    }
    Ok(())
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
        for k in ["Compress", "Extract Here", "Make Link", "Open With", "Open With…", "Set as Default", "Open Scripts Folder", "Use system title bar", "Link in", "Extract to"] {
            crate::core::i18n::set(crate::core::i18n::Lang::Es);
            assert_ne!(crate::core::i18n::tr(k), k, "missing Spanish for {k}");
        }
    }
}
