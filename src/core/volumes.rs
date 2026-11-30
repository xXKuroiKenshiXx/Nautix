//! Drives and mounted volumes ("This PC").

use crate::core::i18n::tr;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum DriveKind {
    Fixed,
    Removable,
    Network,
    Optical,
}

#[derive(Clone, Debug)]
pub struct Volume {
    pub root: PathBuf,
    pub name: String,
    pub kind: DriveKind,
    pub total: u64,
    pub free: u64,
    pub system: bool,
}

impl Volume {
    pub fn used_fraction(&self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            (self.total.saturating_sub(self.free)) as f32 / self.total as f32
        }
    }
}

// ---------------------------------------------------------------- Windows

#[cfg(windows)]
mod sys {
    use super::*;
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetLogicalDrives() -> u32;
        fn GetDriveTypeW(root: *const u16) -> u32;
        fn GetVolumeInformationW(
            root: *const u16,
            name: *mut u16,
            name_len: u32,
            serial: *mut u32,
            max_comp: *mut u32,
            flags: *mut u32,
            fs: *mut u16,
            fs_len: u32,
        ) -> i32;
        fn GetDiskFreeSpaceExW(dir: *const u16, avail: *mut u64, total: *mut u64, free: *mut u64) -> i32;
        fn SetErrorMode(mode: u32) -> u32;
    }

    fn wide(p: &Path) -> Vec<u16> {
        p.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
    }

    /// Suppress "There is no disk in the drive" system dialogs for empty readers.
    pub fn quiet_errors() {
        const SEM_FAILCRITICALERRORS: u32 = 0x1;
        // SAFETY: process-wide flag, no pointers.
        unsafe { SetErrorMode(SEM_FAILCRITICALERRORS) };
    }

    pub fn space(p: &Path) -> Option<(u64, u64)> {
        let w = wide(p);
        let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
        // SAFETY: valid NUL-terminated buffer and out-pointers to locals.
        let ok = unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut avail, &mut total, &mut free) };
        (ok != 0).then_some((avail, total))
    }

    fn label(root: &Path) -> Option<String> {
        let w = wide(root);
        let mut name = [0u16; 261];
        // SAFETY: buffer length passed matches the array; other out-params are optional (null).
        let ok = unsafe {
            GetVolumeInformationW(
                w.as_ptr(),
                name.as_mut_ptr(),
                name.len() as u32,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
            )
        };
        if ok == 0 {
            return None;
        }
        let len = name.iter().position(|&c| c == 0).unwrap_or(0);
        Some(String::from_utf16_lossy(&name[..len]))
    }

    /// Lists drives. `with_space` also queries capacity (can be slow on network/optical drives).
    pub fn list(with_space: bool) -> Vec<Volume> {
        // SAFETY: no arguments.
        let mask = unsafe { GetLogicalDrives() };
        let sys_drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()).to_ascii_uppercase();
        let mut out = Vec::new();
        for i in 0..26u32 {
            if mask & (1 << i) == 0 {
                continue;
            }
            let letter = (b'A' + i as u8) as char;
            let root = PathBuf::from(format!("{letter}:\\"));
            let w = wide(&root);
            // SAFETY: valid NUL-terminated buffer.
            let kind = match unsafe { GetDriveTypeW(w.as_ptr()) } {
                2 => DriveKind::Removable,
                3 | 6 => DriveKind::Fixed,
                4 => DriveKind::Network,
                5 => DriveKind::Optical,
                _ => continue,
            };
            // Only fixed drives are queried eagerly: removable/network/optical can block.
            let label = if with_space || kind == DriveKind::Fixed { label(&root) } else { None };
            let default = match kind {
                DriveKind::Fixed => tr("Local Disk"),
                DriveKind::Removable => tr("USB Drive"),
                DriveKind::Network => tr("Network Drive"),
                DriveKind::Optical => tr("CD Drive"),
            };
            let base = label.filter(|l| !l.trim().is_empty()).unwrap_or_else(|| default.to_string());
            let (free, total) = if with_space { space(&root).unwrap_or((0, 0)) } else { (0, 0) };
            out.push(Volume { name: format!("{base} ({letter}:)"), system: format!("{letter}:") == sys_drive, root, kind, total, free });
        }
        out
    }
}

// ---------------------------------------------------------------- Linux / Unix

#[cfg(not(windows))]
mod sys {
    use super::*;
    use std::os::unix::ffi::OsStrExt;

    pub fn quiet_errors() {}

    pub fn space(p: &Path) -> Option<(u64, u64)> {
        let c = std::ffi::CString::new(p.as_os_str().as_bytes()).ok()?;
        // SAFETY: zeroed POD struct filled by statvfs; `c` is a valid C string.
        let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
            return None;
        }
        let f = st.f_frsize as u64;
        Some((st.f_bavail as u64 * f, st.f_blocks as u64 * f))
    }

    pub fn list(with_space: bool) -> Vec<Volume> {
        const SKIP_FS: [&str; 14] = [
            "proc",
            "sysfs",
            "tmpfs",
            "devtmpfs",
            "devpts",
            "cgroup",
            "cgroup2",
            "overlay",
            "squashfs",
            "securityfs",
            "pstore",
            "debugfs",
            "tracefs",
            "autofs",
        ];
        let mounts = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
        let mut out: Vec<Volume> = Vec::new();
        for line in mounts.lines() {
            let mut it = line.split_whitespace();
            let (Some(dev), Some(mnt), Some(fs)) = (it.next(), it.next(), it.next()) else { continue };
            let mnt = mnt.replace("\\040", " ");
            let interesting =
                mnt == "/" || mnt == "/home" || mnt.starts_with("/media/") || mnt.starts_with("/run/media/") || mnt.starts_with("/mnt/");
            if !interesting || SKIP_FS.contains(&fs) || out.iter().any(|v| v.root == Path::new(&mnt)) {
                continue;
            }
            let root = PathBuf::from(&mnt);
            let name = if mnt == "/" {
                tr("Computer").to_string()
            } else {
                root.file_name().map_or(mnt.clone(), |n| n.to_string_lossy().into_owned())
            };
            let kind = if fs.starts_with("nfs") || fs == "cifs" || fs.contains("sshfs") {
                DriveKind::Network
            } else if fs == "iso9660" || fs == "udf" {
                DriveKind::Optical
            } else if mnt.starts_with("/media/") || mnt.starts_with("/run/media/") {
                DriveKind::Removable
            } else {
                DriveKind::Fixed
            };
            let (free, total) = if with_space { space(&root).unwrap_or((0, 0)) } else { (0, 0) };
            let _ = dev;
            out.push(Volume { system: mnt == "/", root, name, kind, total, free });
        }
        if out.is_empty() {
            out.push(Volume { root: "/".into(), name: tr("Computer").into(), kind: DriveKind::Fixed, total: 0, free: 0, system: true });
        }
        out
    }
}

pub use sys::quiet_errors;

/// Fast list for the sidebar (no capacity queries).
pub fn quick_list() -> Vec<Volume> {
    sys::list(false)
}

/// Full list with capacities. Call from a background thread.
pub fn full_list() -> Vec<Volume> {
    sys::list(true)
}

/// Bytes available to the user on the volume containing `p`.
pub fn free_space(p: &Path) -> Option<u64> {
    sys::space(p).map(|(avail, _)| avail)
}
