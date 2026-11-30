//! Desktop integration: make Nautix the default file manager.
//!
//! Windows: writes only to HKEY_CURRENT_USER (no admin rights, per-user, fully
//! reversible). Folders, drives and Win+E open in Nautix; Explorer is untouched
//! and comes back when the setting is turned off.
//! Linux: registers a .desktop file and sets it as the `inode/directory` handler.

#[cfg(windows)]
mod sys {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    const HKCU: isize = 0x8000_0001_u32 as i32 as isize;
    const REG_SZ: u32 = 1;
    const RRF_RT_REG_SZ: u32 = 0x2;
    const CLASSES: &str = "Software\\Classes\\";
    /// Shell "This PC" CLSID used by Win+E.
    const WIN_E: &str = "CLSID\\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}";

    #[link(name = "advapi32")]
    extern "system" {
        fn RegSetKeyValueW(key: isize, sub: *const u16, value: *const u16, kind: u32, data: *const c_void, len: u32) -> i32;
        fn RegGetValueW(
            key: isize,
            sub: *const u16,
            value: *const u16,
            flags: u32,
            kind: *mut u32,
            data: *mut c_void,
            len: *mut u32,
        ) -> i32;
        fn RegDeleteTreeW(key: isize, sub: *const u16) -> i32;
        fn RegDeleteKeyW(key: isize, sub: *const u16) -> i32;
        fn RegDeleteKeyValueW(key: isize, sub: *const u16, value: *const u16) -> i32;
    }
    #[link(name = "shell32")]
    extern "system" {
        fn SHChangeNotify(event: i32, flags: u32, a: *const c_void, b: *const c_void);
    }

    fn w(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    fn set(sub: &str, value: Option<&str>, data: &str) -> Result<(), String> {
        let (sub_w, data_w) = (w(&format!("{CLASSES}{sub}")), w(data));
        let value_w = value.map(w);
        let vp = value_w.as_ref().map_or(std::ptr::null(), |v| v.as_ptr());
        // SAFETY: NUL-terminated UTF-16 buffers; length in bytes includes the terminator.
        let rc = unsafe { RegSetKeyValueW(HKCU, sub_w.as_ptr(), vp, REG_SZ, data_w.as_ptr() as *const c_void, (data_w.len() * 2) as u32) };
        if rc == 0 {
            Ok(())
        } else {
            Err(format!("registry write failed ({rc})"))
        }
    }

    fn get_default(sub: &str) -> Option<String> {
        let sub_w = w(&format!("{CLASSES}{sub}"));
        let mut buf = [0u16; 512];
        let mut len = (buf.len() * 2) as u32;
        // SAFETY: buffer and its byte length are passed together.
        let rc = unsafe {
            RegGetValueW(
                HKCU,
                sub_w.as_ptr(),
                std::ptr::null(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buf.as_mut_ptr() as *mut c_void,
                &mut len,
            )
        };
        if rc != 0 {
            return None;
        }
        let n = (len as usize / 2).saturating_sub(1);
        Some(String::from_utf16_lossy(&buf[..n.min(buf.len())]))
    }

    fn delete_tree(sub: &str) {
        let sub_w = w(&format!("{CLASSES}{sub}"));
        // SAFETY: valid NUL-terminated key path under HKCU.
        unsafe {
            RegDeleteTreeW(HKCU, sub_w.as_ptr());
            RegDeleteKeyW(HKCU, sub_w.as_ptr());
        }
    }

    pub fn is_default() -> bool {
        get_default("Directory\\shell").as_deref() == Some("nautix")
    }

    pub fn set_default(on: bool) -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?.display().to_string();
        if exe.contains('"') {
            return Err("unsupported executable path".into());
        }
        if on {
            // Directories: quoted %V. Drives: unquoted %V, because "C:\" would end in \"
            // and be parsed as an escaped quote.
            for (base, arg) in [("Directory", "\"%V\""), ("Drive", "%V")] {
                set(&format!("{base}\\shell\\nautix"), None, "Open in Nautix")?;
                set(&format!("{base}\\shell\\nautix\\command"), None, &format!("\"{exe}\" {arg}"))?;
                set(&format!("{base}\\shell"), None, "nautix")?;
            }
            set(&format!("{WIN_E}\\shell\\opennewwindow\\command"), None, &format!("\"{exe}\""))?;
            set(&format!("{WIN_E}\\shell\\opennewwindow\\command"), Some("DelegateExecute"), "")?;
        } else {
            for base in ["Directory", "Drive"] {
                if get_default(&format!("{base}\\shell")).as_deref() == Some("nautix") {
                    let sub_w = w(&format!("{CLASSES}{base}\\shell"));
                    // SAFETY: deletes only the default value we wrote.
                    unsafe { RegDeleteKeyValueW(HKCU, sub_w.as_ptr(), std::ptr::null()) };
                }
                delete_tree(&format!("{base}\\shell\\nautix"));
            }
            delete_tree(WIN_E);
        }
        const SHCNE_ASSOCCHANGED: i32 = 0x0800_0000;
        // SAFETY: notification with no item pointers.
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, 0, std::ptr::null(), std::ptr::null()) };
        Ok(())
    }
}

#[cfg(not(windows))]
mod sys {
    use std::process::Command;

    fn desktop_file() -> Option<std::path::PathBuf> {
        dirs::data_dir().map(|d| d.join("applications").join("nautix.desktop"))
    }

    pub fn is_default() -> bool {
        Command::new("xdg-mime")
            .args(["query", "default", "inode/directory"])
            .output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "nautix.desktop")
    }

    pub fn set_default(on: bool) -> Result<(), String> {
        let file = desktop_file().ok_or("no data directory")?;
        if on {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let exe = exe.display().to_string().replace('"', "");
            let entry = format!(
                "[Desktop Entry]\nType=Application\nName=Nautix\nComment=File manager\nExec=\"{exe}\" %f\nIcon=system-file-manager\nTerminal=false\nCategories=System;FileManager;\nMimeType=inode/directory;\n"
            );
            std::fs::create_dir_all(file.parent().ok_or("bad path")?).map_err(|e| e.to_string())?;
            std::fs::write(&file, entry).map_err(|e| e.to_string())?;
            let ok = Command::new("xdg-mime").args(["default", "nautix.desktop", "inode/directory"]).status().is_ok_and(|s| s.success());
            if ok {
                Ok(())
            } else {
                Err("xdg-mime failed".into())
            }
        } else {
            let _ = std::fs::remove_file(&file);
            Ok(())
        }
    }
}

pub use sys::{is_default, set_default};
