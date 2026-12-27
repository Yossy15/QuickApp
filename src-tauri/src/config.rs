use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

pub const SLOT_COUNT: usize = 6;
pub const DEFAULT_HOTKEY: &str = "Ctrl+Alt+Space";
/// Former default; configs still holding it are migrated to DEFAULT_HOTKEY
/// on startup so the old Alt+Space binding does not linger.
pub const LEGACY_DEFAULT_HOTKEY: &str = "Alt+Space";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Slot {
    pub id: u8,
    pub name: Option<String>,
    pub exec_path: Option<String>,
    pub args: Vec<String>,
    /// Path to a .desktop file when the slot was picked from installed apps.
    /// Launching goes through `gio launch` so DBus activation and the
    /// desktop entry's own environment/fields are honored.
    #[serde(default)]
    pub desktop_file: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub hotkey: String,
    pub theme: String,
    pub position: String,
    pub slots: Vec<Slot>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hotkey: DEFAULT_HOTKEY.to_string(),
            theme: "system".to_string(),
            position: "center".to_string(),
            slots: (1..=SLOT_COUNT as u8)
                .map(|id| Slot {
                    id,
                    name: None,
                    exec_path: None,
                    args: Vec::new(),
                    desktop_file: None,
                })
                .collect(),
        }
    }
}

impl Config {
    /// Normalize: exactly SLOT_COUNT slots with ids 1..=6. Missing slots are
    /// filled with empty ones; extra slots are dropped.
    pub fn normalized(mut self) -> Self {
        self.slots = (1..=SLOT_COUNT as u8)
            .map(|id| {
                self.slots
                    .iter()
                    .position(|s| s.id == id)
                    .map(|i| self.slots.remove(i))
                    .unwrap_or(Slot {
                        id,
                        name: None,
                        exec_path: None,
                        args: Vec::new(),
                        desktop_file: None,
                    })
            })
            .collect();
        if !["system", "dark", "light"].contains(&self.theme.as_str()) {
            self.theme = "system".to_string();
        }
        if !["center", "cursor"].contains(&self.position.as_str()) {
            self.position = "center".to_string();
        }
        self
    }

    pub fn get_slot(&self, id: u8) -> Option<&Slot> {
        if !(1..=SLOT_COUNT as u8).contains(&id) {
            return None;
        }
        self.slots.iter().find(|s| s.id == id)
    }
}

/// Load config.json; missing file falls back to defaults. A file that exists
/// but fails to parse is moved aside to `<name>.corrupt-<ts>` before falling
/// back, so the user's data is not silently destroyed.
pub fn load(path: &Path) -> Config {
    let raw = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(_) => return Config::default().normalized(),
    };
    match serde_json::from_str::<Config>(&raw) {
        Ok(cfg) => cfg.normalized(),
        Err(e) => {
            eprintln!("quick-launcher: config at {} is corrupt ({e}); moving aside", path.display());
            let backup = path.with_extension(format!(
                "json.corrupt-{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0)
            ));
            if let Err(e2) = fs::rename(path, &backup) {
                eprintln!("quick-launcher: failed to move corrupt config aside: {e2}");
            }
            Config::default().normalized()
        }
    }
}

/// Atomic write: serialize to a temp file then rename over the target.
pub fn save(path: &Path, cfg: &Config) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    static TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = path.with_extension(format!(
        "json.tmp.{}.{}",
        std::process::id(),
        seq
    ));
    fs::write(&tmp, serde_json::to_string_pretty(cfg)?)?;
    // rename(2) atomically replaces on Unix; on Windows the destination must be
    // removed first or rename fails once the file exists.
    #[cfg(windows)]
    let _ = fs::remove_file(path);
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalized_fills_and_trims_slots() {
        let cfg = Config {
            slots: vec![
                Slot { id: 2, name: Some("B".into()), exec_path: Some("/bin/b".into()), args: vec![], desktop_file: None },
                Slot { id: 9, name: None, exec_path: Some("/bad".into()), args: vec![], desktop_file: None },
            ],
            ..Config::default()
        }
        .normalized();
        assert_eq!(cfg.slots.len(), SLOT_COUNT);
        assert_eq!(cfg.slots[1].exec_path.as_deref(), Some("/bin/b"));
        assert!(cfg.slots[0].exec_path.is_none());
        assert!(cfg.get_slot(7).is_none());
    }

    #[test]
    fn save_load_roundtrip() {
        let dir = std::env::temp_dir().join(format!("ql-test-{}", std::process::id()));
        let path = dir.join("config.json");
        let cfg = Config::default();
        save(&path, &cfg).unwrap();
        let loaded = load(&path);
        assert_eq!(loaded.hotkey, cfg.hotkey);
        assert_eq!(loaded.slots.len(), SLOT_COUNT);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn malformed_config_falls_back_to_default() {
        let dir = std::env::temp_dir().join(format!("ql-test-bad-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        fs::write(&path, "{not json").unwrap();
        assert_eq!(load(&path).hotkey, DEFAULT_HOTKEY);
        let _ = fs::remove_dir_all(&dir);
    }
}
