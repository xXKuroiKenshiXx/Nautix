//! Desktop appearance on Linux: dark/light preference and accent colour.
//!
//! winit often cannot tell the theme on Linux (Hyprland, Sway, many X11
//! setups), so we ask the desktop ourselves, in this order:
//! the XDG settings portal, GNOME gsettings, `GTK_THEME`, GTK `settings.ini`
//! (written by nwg-look, lxappearance, …) and KDE's `kdeglobals`.
//! A background thread re-reads it every few seconds so changes follow live.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Appearance {
    pub dark: Option<bool>,
    pub accent: Option<[u8; 3]>,
}

#[cfg(target_os = "linux")]
mod imp {
    use super::Appearance;
    use std::sync::{Mutex, OnceLock};
    use std::time::Duration;

    static STATE: OnceLock<Mutex<Appearance>> = OnceLock::new();

    pub fn current(ctx: &eframe::egui::Context) -> Appearance {
        let state = STATE.get_or_init(|| {
            let ctx = ctx.clone();
            std::thread::spawn(move || loop {
                let a = read();
                if let Some(m) = STATE.get() {
                    let mut g = m.lock().unwrap();
                    if *g != a {
                        *g = a;
                        ctx.request_repaint();
                    }
                }
                std::thread::sleep(Duration::from_secs(3));
            });
            Mutex::new(read())
        });
        *state.lock().unwrap()
    }

    fn out(prog: &str, args: &[&str]) -> Option<String> {
        let o = crate::core::extras::cmd(prog)
            .args(args)
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output()
            .ok()?;
        o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
    }

    fn portal(key: &str) -> Option<String> {
        out(
            "gdbus",
            &[
                "call",
                "--session",
                "--timeout",
                "1",
                "--dest",
                "org.freedesktop.portal.Desktop",
                "--object-path",
                "/org/freedesktop/portal/desktop",
                "--method",
                "org.freedesktop.portal.Settings.Read",
                "org.freedesktop.appearance",
                key,
            ],
        )
    }

    fn gsetting(key: &str) -> Option<String> {
        out("gsettings", &["get", "org.gnome.desktop.interface", key]).map(|s| s.trim_matches('\'').to_string())
    }

    fn ini_value(text: &str, section: &str, key: &str) -> Option<String> {
        let mut inside = false;
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') {
                inside = line == section;
            } else if inside {
                if let Some((k, v)) = line.split_once('=') {
                    if k.trim() == key {
                        return Some(v.trim().trim_matches('"').to_string());
                    }
                }
            }
        }
        None
    }

    fn rgb_list(s: &str) -> Option<[u8; 3]> {
        let v: Vec<u8> = s.split(',').filter_map(|p| p.trim().parse().ok()).collect();
        (v.len() >= 3).then(|| [v[0], v[1], v[2]])
    }

    pub(super) fn parse_portal_scheme(s: &str) -> Option<u32> {
        let i = s.find("uint32")? + 6;
        s[i..].trim_start().chars().take_while(char::is_ascii_digit).collect::<String>().parse().ok()
    }

    pub(super) fn parse_portal_accent(s: &str) -> Option<[u8; 3]> {
        let inner = s.rsplit_once('(')?.1.split(')').next()?;
        let v: Vec<f64> = inner.split(',').filter_map(|p| p.trim().parse().ok()).collect();
        if v.len() < 3 || v.iter().any(|x| !(0.0..=1.0).contains(x)) {
            return None; // out of range means "no accent set"
        }
        Some([(v[0] * 255.0).round() as u8, (v[1] * 255.0).round() as u8, (v[2] * 255.0).round() as u8])
    }

    fn gnome_accent(name: &str) -> Option<[u8; 3]> {
        Some(match name {
            "blue" => [53, 132, 228],
            "teal" => [33, 144, 164],
            "green" => [58, 148, 74],
            "yellow" => [200, 136, 0],
            "orange" => [237, 91, 0],
            "red" => [230, 45, 66],
            "pink" => [213, 97, 153],
            "purple" => [145, 65, 172],
            "slate" => [111, 131, 150],
            _ => return None,
        })
    }

    fn read() -> Appearance {
        let mut dark = None;
        let mut answered = false;

        if let Some(v) = portal("color-scheme").as_deref().and_then(parse_portal_scheme) {
            answered = true;
            match v {
                1 => dark = Some(true),
                2 => dark = Some(false),
                _ => {}
            }
        }
        if dark.is_none() {
            match gsetting("color-scheme").as_deref() {
                Some("prefer-dark") => dark = Some(true),
                Some("prefer-light") => dark = Some(false),
                Some(_) => answered = true,
                None => {}
            }
        }
        if dark.is_none() {
            if let Ok(t) = std::env::var("GTK_THEME") {
                dark = Some(t.to_lowercase().contains("dark"));
            }
        }
        let config = dirs::config_dir();
        if dark.is_none() {
            for v in ["gtk-4.0", "gtk-3.0"] {
                let Some(text) = config.as_ref().and_then(|c| std::fs::read_to_string(c.join(v).join("settings.ini")).ok()) else {
                    continue;
                };
                if let Some(p) = ini_value(&text, "[Settings]", "gtk-application-prefer-dark-theme") {
                    if p == "1" || p == "true" {
                        dark = Some(true);
                        break;
                    }
                }
                if let Some(name) = ini_value(&text, "[Settings]", "gtk-theme-name") {
                    dark = Some(name.to_lowercase().contains("dark"));
                    break;
                }
            }
        }
        if dark.is_none() {
            if let Some(name) = gsetting("gtk-theme") {
                if name.to_lowercase().contains("dark") {
                    dark = Some(true);
                } else {
                    answered = true;
                }
            }
        }
        let kde = config.as_ref().and_then(|c| std::fs::read_to_string(c.join("kdeglobals")).ok());
        if dark.is_none() {
            if let Some(bg) = kde.as_deref().and_then(|t| ini_value(t, "[Colors:Window]", "BackgroundNormal")).and_then(|v| rgb_list(&v)) {
                let luma = 0.299 * bg[0] as f32 + 0.587 * bg[1] as f32 + 0.114 * bg[2] as f32;
                dark = Some(luma < 128.0);
            }
        }
        if dark.is_none() && answered {
            dark = Some(false);
        }

        let accent = portal("accent-color")
            .as_deref()
            .and_then(parse_portal_accent)
            .or_else(|| kde.as_deref().and_then(|t| ini_value(t, "[General]", "AccentColor")).and_then(|v| rgb_list(&v)))
            .or_else(|| gsetting("accent-color").as_deref().and_then(gnome_accent));

        Appearance { dark, accent }
    }
}

#[cfg(target_os = "linux")]
pub use imp::current;

#[cfg(not(target_os = "linux"))]
pub fn current(_: &eframe::egui::Context) -> Appearance {
    Appearance::default()
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::imp::*;

    #[test]
    fn parses_portal_replies() {
        assert_eq!(parse_portal_scheme("(<<uint32 1>>,)"), Some(1));
        assert_eq!(parse_portal_scheme("(<uint32 2>,)"), Some(2));
        assert_eq!(parse_portal_accent("(<<(0.2, 0.4, 1.0)>>,)"), Some([51, 102, 255]));
        assert_eq!(parse_portal_accent("(<<(-1.0, -1.0, -1.0)>>,)"), None);
    }
}
