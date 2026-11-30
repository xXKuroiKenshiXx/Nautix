//! Integration with QuickLook (https://github.com/QL-Win/QuickLook), the
//! Space-bar previewer for Windows. QuickLook listens on a per-user named pipe
//! `\\.\pipe\QuickLook.App.Pipe.<user SID>` for one-line text messages:
//! `QuickLook.App.PipeMessages.Toggle|<path>`, `…Invoke|<path>` (show / switch
//! file) and `…Close|`. Only file paths are ever sent.

#[cfg(windows)]
mod sys {
    use std::io::Write;
    use std::path::Path;

    const PIPE_DIR: &str = r"\\.\pipe\";
    const PREFIX: &str = "QuickLook.App.Pipe.";

    fn send(message: &str) -> bool {
        let Ok(rd) = std::fs::read_dir(PIPE_DIR) else { return false };
        // Several users may be logged in: the pipe we are allowed to open is ours.
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !name.starts_with(PREFIX) {
                continue;
            }
            if let Ok(mut pipe) = std::fs::OpenOptions::new().write(true).open(format!("{PIPE_DIR}{name}")) {
                return pipe.write_all(format!("{message}\r\n").as_bytes()).is_ok();
            }
        }
        false
    }

    fn with_path(cmd: &str, path: &Path) -> bool {
        let p = path.display().to_string();
        if p.contains(['\r', '\n']) {
            return false;
        }
        send(&format!("QuickLook.App.PipeMessages.{cmd}|{p}"))
    }

    pub fn toggle(path: &Path) -> bool {
        with_path("Toggle", path)
    }

    pub fn show(path: &Path) -> bool {
        with_path("Invoke", path)
    }

    pub fn close() {
        send("QuickLook.App.PipeMessages.Close|");
    }

    /// True while a QuickLook preview window is on screen.
    pub fn is_visible() -> bool {
        #[link(name = "user32")]
        extern "system" {
            fn EnumWindows(cb: extern "system" fn(isize, isize) -> i32, param: isize) -> i32;
            fn IsWindowVisible(hwnd: isize) -> i32;
            fn GetWindowTextW(hwnd: isize, buf: *mut u16, len: i32) -> i32;
        }
        extern "system" fn check(hwnd: isize, found: isize) -> i32 {
            // SAFETY: `found` points at the bool owned by `is_visible` for the duration of EnumWindows.
            unsafe {
                if IsWindowVisible(hwnd) == 0 {
                    return 1;
                }
                let mut buf = [0u16; 64];
                let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
                if String::from_utf16_lossy(&buf[..n]).starts_with("QuickLook - ") {
                    *(found as *mut bool) = true;
                    return 0;
                }
            }
            1
        }
        let mut found = false;
        // SAFETY: the callback only writes through the pointer we pass.
        unsafe { EnumWindows(check, &mut found as *mut bool as isize) };
        found
    }
}

#[cfg(not(windows))]
mod sys {
    use std::path::Path;
    pub fn toggle(_: &Path) -> bool {
        false
    }
    pub fn show(_: &Path) -> bool {
        false
    }
    pub fn close() {}
    pub fn is_visible() -> bool {
        false
    }
}

pub use sys::{close, is_visible, show, toggle};
