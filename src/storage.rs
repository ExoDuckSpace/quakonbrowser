//! Persistent history, bookmarks and settings.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::state::{self, NewTabPage};

const HISTORY_LIMIT: usize = 5_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub url: String,
    pub title: String,
    pub visited_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bookmark {
    pub url: String,
    pub title: String,
    pub added_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    /// Index into [`state::SEARCH_ENGINES`].
    #[serde(default)]
    pub search_engine: usize,
    #[serde(default = "default_homepage")]
    pub homepage: String,
    /// What a new tab opens.
    #[serde(default)]
    pub new_tab: NewTabPage,
    /// Offer to remember browsing history at all.
    #[serde(default = "yes")]
    pub save_history: bool,
    /// Quakon's own start page shows the search tiles and shortcuts.
    #[serde(default = "yes")]
    pub show_tiles: bool,
}

fn yes() -> bool {
    true
}

fn default_homepage() -> String {
    state::INTERNAL_HOME.to_string()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            search_engine: state::DEFAULT_ENGINE,
            homepage: default_homepage(),
            new_tab: NewTabPage::default(),
            save_history: true,
            show_tiles: true,
        }
    }
}

impl Settings {
    /// Reset everything except the store's history and bookmarks.
    pub fn reset(&mut self) {
        *self = Settings::default();
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Store {
    #[serde(default)]
    pub history: Vec<HistoryEntry>,
    #[serde(default)]
    pub bookmarks: Vec<Bookmark>,
    #[serde(default)]
    pub settings: Settings,
    /// Where this store was loaded from; not serialized.
    #[serde(skip)]
    path: PathBuf,
}

impl Store {
    /// Load from the user's data directory, falling back to an empty store on
    /// any error (missing file, corrupt JSON, unreadable disk).
    pub fn load() -> Self {
        let path = data_file();
        let mut store: Store = fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        store.path = path;
        store.normalize();
        store
    }

    /// Load from an explicit path (used by tests).
    #[cfg(test)]
    pub fn load_from(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let mut store: Store = fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        store.path = path;
        store.normalize();
        store
    }

    /// Clamp values that a hand-edited or older store file could hold.
    fn normalize(&mut self) {
        if self.settings.search_engine >= state::SEARCH_ENGINES.len() {
            self.settings.search_engine = state::DEFAULT_ENGINE;
        }
        if self.settings.homepage.trim().is_empty() {
            self.settings.homepage = default_homepage();
        }
        self.history.truncate(HISTORY_LIMIT);
    }

    pub fn save(&self) -> std::io::Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        // Write-then-rename so a crash can't leave a truncated store.
        let tmp = self.path.with_extension("json.tmp");
        fs::write(&tmp, text)?;
        fs::rename(&tmp, &self.path)
    }

    /// Record a visit, newest first, de-duplicating consecutive repeats.
    pub fn visit(&mut self, url: &str, title: &str) {
        if url.is_empty() || url.starts_with("quakon://") || !self.settings.save_history {
            return;
        }
        if let Some(last) = self.history.first() {
            if last.url == url {
                return;
            }
        }
        self.history.insert(
            0,
            HistoryEntry {
                url: url.to_string(),
                title: title.to_string(),
                visited_at: now(),
            },
        );
        self.history.truncate(HISTORY_LIMIT);
    }

    /// Update the title of the most recent visit to `url`, if one exists.
    ///
    /// The engine reports the title slightly after the load finishes, so the
    /// history row is written first and corrected here. Returns `true` if
    /// anything changed.
    pub fn retitle(&mut self, url: &str, title: &str) -> bool {
        let mut changed = false;

        if let Some(entry) = self.history.iter_mut().find(|e| e.url == url) {
            if entry.title != title {
                entry.title = title.to_string();
                changed = true;
            }
        }
        if let Some(bookmark) = self.bookmarks.iter_mut().find(|b| b.url == url) {
            if bookmark.title != title {
                bookmark.title = title.to_string();
                changed = true;
            }
        }

        changed
    }

    pub fn is_bookmarked(&self, url: &str) -> bool {
        self.bookmarks.iter().any(|b| b.url == url)
    }

    /// Add or remove a bookmark; returns `true` if it is now bookmarked.
    pub fn toggle_bookmark(&mut self, url: &str, title: &str) -> bool {
        if let Some(pos) = self.bookmarks.iter().position(|b| b.url == url) {
            self.bookmarks.remove(pos);
            false
        } else {
            self.bookmarks.insert(
                0,
                Bookmark {
                    url: url.to_string(),
                    title: title.to_string(),
                    added_at: now(),
                },
            );
            true
        }
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
    }

    /// The `n` most-visited sites, for the home page's shortcut grid.
    pub fn top_sites(&self, n: usize) -> Vec<&HistoryEntry> {
        use std::collections::HashMap;

        let mut counts: HashMap<&str, (usize, &HistoryEntry)> = HashMap::new();
        for entry in &self.history {
            let slot = counts.entry(entry.url.as_str()).or_insert((0, entry));
            slot.0 += 1;
        }

        let mut ranked: Vec<_> = counts.into_values().collect();
        ranked.sort_by_key(|(count, _)| std::cmp::Reverse(*count));
        ranked.into_iter().take(n).map(|(_, entry)| entry).collect()
    }
}

fn data_file() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("quakon")
        .join("store.json")
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Human-readable relative time, e.g. "just now", "5 min ago", "3 h ago".
pub fn timestamp_label(visited_at: u64) -> String {
    let now = now();
    if visited_at == 0 || visited_at > now {
        return "just now".to_string();
    }
    let secs = now - visited_at;
    match secs {
        0..=59 => "just now".to_string(),
        60..=3_599 => format!("{} min ago", secs / 60),
        3_600..=86_399 => format!("{} h ago", secs / 3_600),
        86_400..=2_591_999 => format!("{} d ago", secs / 86_400),
        _ => format!("{} mo ago", secs / 2_592_000),
    }
}

/// Format a byte count the way the downloads page should show it.
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} {}", UNITS[0])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visit_dedupes_consecutive() {
        let mut s = Store::default();
        s.visit("https://a.com", "A");
        s.visit("https://a.com", "A");
        assert_eq!(s.history.len(), 1);
        s.visit("https://b.com", "B");
        assert_eq!(s.history.len(), 2);
        assert_eq!(s.history[0].url, "https://b.com");
    }

    #[test]
    fn internal_pages_are_not_recorded() {
        let mut s = Store::default();
        s.visit("quakon://settings", "Settings");
        assert!(s.history.is_empty());
    }

    #[test]
    fn history_can_be_switched_off() {
        let mut s = Store::default();
        s.settings.save_history = false;
        s.visit("https://a.com", "A");
        assert!(s.history.is_empty());
    }

    #[test]
    fn bookmark_toggles() {
        let mut s = Store::default();
        assert!(s.toggle_bookmark("https://a.com", "A"));
        assert!(s.is_bookmarked("https://a.com"));
        assert!(!s.toggle_bookmark("https://a.com", "A"));
        assert!(!s.is_bookmarked("https://a.com"));
    }

    #[test]
    fn round_trips_through_disk() {
        let dir = std::env::temp_dir().join(format!("quakon-test-{}", std::process::id()));
        let path = dir.join("store.json");
        let _ = fs::remove_dir_all(&dir);

        let mut s = Store::load_from(&path);
        s.visit("https://example.com", "Example");
        s.toggle_bookmark("https://example.com", "Example");
        s.settings.search_engine = 2;
        s.settings.new_tab = NewTabPage::Blank;
        s.save().unwrap();

        let loaded = Store::load_from(&path);
        assert_eq!(loaded.history.len(), 1);
        assert_eq!(loaded.bookmarks.len(), 1);
        assert_eq!(loaded.settings.search_engine, 2);
        assert_eq!(loaded.settings.new_tab, NewTabPage::Blank);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn older_store_files_get_defaults() {
        let dir = std::env::temp_dir().join(format!("quakon-legacy-{}", std::process::id()));
        let path = dir.join("store.json");
        let _ = fs::create_dir_all(&dir);
        // A store written by the previous version, without the new fields.
        fs::write(
            &path,
            r#"{"history":[],"bookmarks":[],"settings":{"search_engine":1,"homepage":"quakon://home"}}"#,
        )
        .unwrap();

        let s = Store::load_from(&path);
        assert_eq!(s.settings.search_engine, 1);
        assert!(s.settings.save_history);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn out_of_range_engine_is_clamped() {
        let dir = std::env::temp_dir().join(format!("quakon-clamp-{}", std::process::id()));
        let path = dir.join("store.json");
        let _ = fs::create_dir_all(&dir);
        fs::write(&path, r#"{"settings":{"search_engine":99}}"#).unwrap();

        let s = Store::load_from(&path);
        assert_eq!(s.settings.search_engine, state::DEFAULT_ENGINE);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_store_falls_back_to_default() {
        let dir = std::env::temp_dir().join(format!("quakon-corrupt-{}", std::process::id()));
        let path = dir.join("store.json");
        let _ = fs::create_dir_all(&dir);
        fs::write(&path, "{not json").unwrap();
        let s = Store::load_from(&path);
        assert!(s.history.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn top_sites_ranks_by_frequency() {
        let mut s = Store::default();
        s.visit("https://a.com", "A");
        s.visit("https://b.com", "B");
        s.visit("https://a.com", "A");
        s.visit("https://c.com", "C");
        s.visit("https://a.com", "A");

        let top = s.top_sites(2);
        assert_eq!(top.len(), 2);
        assert_eq!(top[0].url, "https://a.com");
    }

    #[test]
    fn retitle_updates_history_and_bookmarks() {
        let mut s = Store::default();
        s.visit("https://a.com", "https://a.com");
        s.toggle_bookmark("https://a.com", "https://a.com");
        assert!(s.retitle("https://a.com", "Real Title"));
        assert_eq!(s.history[0].title, "Real Title");
        assert_eq!(s.bookmarks[0].title, "Real Title");
        assert!(!s.retitle("https://a.com", "Real Title"));
    }

    #[test]
    fn retitle_ignores_unknown_urls() {
        let mut s = Store::default();
        s.visit("https://a.com", "A");
        assert!(!s.retitle("https://b.com", "B"));
        assert_eq!(s.history[0].title, "A");
    }

    #[test]
    fn byte_formatting() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(5 * 1024 * 1024), "5.0 MB");
    }

    #[test]
    fn time_labels() {
        assert_eq!(timestamp_label(0), "just now");
        assert_eq!(timestamp_label(now() - 120), "2 min ago");
        assert_eq!(timestamp_label(now() - 7_200), "2 h ago");
    }
}
