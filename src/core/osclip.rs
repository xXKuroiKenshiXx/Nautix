//! The system clipboard for *files* (CF_HDROP on Windows), so Cut/Copy/Paste
//! work between Nautix and Explorer in both directions. On other platforms the
//! functions are no-ops and Nautix uses its internal clipboard.

#[cfg(windows)]
mod sys {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::path::PathBuf;

    const CF_HDROP: u32 = 15;
    const GMEM_MOVEABLE: u32 = 0x2;
    const DROPEFFECT_COPY: u32 = 1;
    const DROPEFFECT_MOVE: u32 = 2;
    const VK_CONTROL: i32 = 0x11;
    const VK_V: i32 = 0x56;

    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(owner: isize) -> i32;
        fn CloseClipboard() -> i32;
        fn EmptyClipboard() -> i32;
        fn GetClipboardData(format: u32) -> isize;
        fn SetClipboardData(format: u32, mem: isize) -> isize;
        fn IsClipboardFormatAvailable(format: u32) -> i32;
        fn RegisterClipboardFormatW(name: *const u16) -> u32;
        fn GetActiveWindow() -> isize;
        fn GetKeyState(key: i32) -> i16;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalAlloc(flags: u32, bytes: usize) -> isize;
        fn GlobalLock(mem: isize) -> *mut c_void;
        fn GlobalUnlock(mem: isize) -> i32;
        fn GlobalFree(mem: isize) -> isize;
    }
    #[link(name = "shell32")]
    extern "system" {
        fn DragQueryFileW(drop: isize, index: u32, buf: *mut u16, len: u32) -> u32;
    }

    fn drop_effect_format() -> u32 {
        let name: Vec<u16> = "Preferred DropEffect".encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: NUL-terminated name.
        unsafe { RegisterClipboardFormatW(name.as_ptr()) }
    }

    /// Copies `bytes` into a new movable global memory block (owned by the clipboard once set).
    fn global(bytes: &[u8]) -> Option<isize> {
        // SAFETY: we allocate, lock, fill exactly `bytes.len()` bytes and unlock.
        unsafe {
            let mem = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
            if mem == 0 {
                return None;
            }
            let p = GlobalLock(mem) as *mut u8;
            if p.is_null() {
                GlobalFree(mem);
                return None;
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
            GlobalUnlock(mem);
            Some(mem)
        }
    }

    pub fn has_files() -> bool {
        // SAFETY: read-only query.
        unsafe { IsClipboardFormatAvailable(CF_HDROP) != 0 }
    }

    /// Files on the clipboard and whether they were cut (move) rather than copied.
    pub fn read_files() -> Option<(Vec<PathBuf>, bool)> {
        if !has_files() {
            return None;
        }
        // SAFETY: the clipboard is opened and always closed below; handles are only
        // read while it is open.
        unsafe {
            if OpenClipboard(GetActiveWindow()) == 0 {
                return None;
            }
            let mut files = Vec::new();
            let drop = GetClipboardData(CF_HDROP);
            if drop != 0 {
                let count = DragQueryFileW(drop, u32::MAX, std::ptr::null_mut(), 0);
                for i in 0..count.min(10_000) {
                    let len = DragQueryFileW(drop, i, std::ptr::null_mut(), 0);
                    let mut buf = vec![0u16; len as usize + 1];
                    let n = DragQueryFileW(drop, i, buf.as_mut_ptr(), len + 1) as usize;
                    files.push(PathBuf::from(String::from_utf16_lossy(&buf[..n])));
                }
            }
            let mut cut = false;
            let effect = GetClipboardData(drop_effect_format());
            if effect != 0 {
                let p = GlobalLock(effect) as *const u32;
                if !p.is_null() {
                    cut = std::ptr::read_unaligned(p) & DROPEFFECT_MOVE != 0;
                    GlobalUnlock(effect);
                }
            }
            CloseClipboard();
            (!files.is_empty()).then_some((files, cut))
        }
    }

    /// Puts files on the clipboard the way Explorer does (CF_HDROP + drop effect),
    /// plus their paths as text.
    pub fn write_files(paths: &[PathBuf], cut: bool) -> bool {
        // DROPFILES header: offset to the file list, point, non-client flag, wide chars.
        let mut data: Vec<u8> = Vec::new();
        data.extend_from_slice(&20u32.to_le_bytes());
        data.extend_from_slice(&[0u8; 12]);
        data.extend_from_slice(&1u32.to_le_bytes());
        for p in paths {
            for u in p.as_os_str().encode_wide().chain(std::iter::once(0)) {
                data.extend_from_slice(&u.to_le_bytes());
            }
        }
        data.extend_from_slice(&[0, 0]);
        let effect = if cut { DROPEFFECT_MOVE } else { DROPEFFECT_COPY };
        let text: Vec<u8> = paths
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join("\r\n")
            .encode_utf16()
            .chain(std::iter::once(0))
            .flat_map(u16::to_le_bytes)
            .collect();
        const CF_UNICODETEXT: u32 = 13;
        // SAFETY: clipboard opened with our window as owner and always closed; on
        // success the clipboard owns the memory blocks, otherwise we free them.
        unsafe {
            if OpenClipboard(GetActiveWindow()) == 0 {
                return false;
            }
            EmptyClipboard();
            let mut ok = false;
            for (format, bytes) in [(CF_HDROP, data), (drop_effect_format(), effect.to_le_bytes().to_vec()), (CF_UNICODETEXT, text)] {
                if let Some(mem) = global(&bytes) {
                    if SetClipboardData(format, mem) == 0 {
                        GlobalFree(mem);
                    } else if format == CF_HDROP {
                        ok = true;
                    }
                }
            }
            CloseClipboard();
            ok
        }
    }

    /// True while Ctrl+V is held. egui swallows Ctrl+V when the clipboard holds no
    /// text (e.g. files copied in Explorer), so Nautix also checks the key itself.
    pub fn ctrl_v_down() -> bool {
        // SAFETY: reads this thread's keyboard state.
        unsafe { GetKeyState(VK_CONTROL) < 0 && GetKeyState(VK_V) < 0 }
    }
}

#[cfg(not(windows))]
mod sys {
    use std::path::PathBuf;
    pub fn has_files() -> bool {
        false
    }
    pub fn read_files() -> Option<(Vec<PathBuf>, bool)> {
        None
    }
    pub fn write_files(_: &[PathBuf], _: bool) -> bool {
        false
    }
    pub fn ctrl_v_down() -> bool {
        false
    }
}

pub use sys::{ctrl_v_down, has_files, read_files, write_files};
