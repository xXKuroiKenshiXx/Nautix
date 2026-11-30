//! Recently visited folders, shown when the address bar is clicked (like Explorer).
//! Stored only on this computer, in the user's config folder; can be cleared in Settings.

use std::path::PathBuf;

const MAX: usize = 25;

fn file() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("nautix").join("history"))
}

#[derive(Default)]
pub struct History {
    items: Vec<String>,
}

impl History {
    pub fn load() -> Self {
        let items = file()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .map(|t| t.lines().filter(|l| !l.trim().is_empty()).take(MAX).map(str::to_string).collect())
            .unwrap_or_default();
        History { items }
    }

    pub fn items(&self) -> &[String] {
        &self.items
    }

    /// Moves `path` to the top. Returns true if the list changed.
    pub fn push(&mut self, path: &str) -> bool {
        if path.is_empty() || path.contains(['\n', '\r']) || self.items.first().map(String::as_str) == Some(path) {
            return false;
        }
        self.items.retain(|p| !p.eq_ignore_ascii_case(path));
        self.items.insert(0, path.to_string());
        self.items.truncate(MAX);
        self.save();
        true
    }

    pub fn clear(&mut self) {
        self.items.clear();
        if let Some(f) = file() {
            let _ = std::fs::remove_file(f);
        }
    }

    fn save(&self) {
        let Some(f) = file() else { return };
        if let Some(dir) = f.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(f, self.items.join("\n"));
    }
}
