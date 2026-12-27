#[cfg(target_os = "linux")]
use std::fs;
#[cfg(target_os = "linux")]
use std::path::{Path, PathBuf};

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct AppEntry {
    pub name: String,
    /// First token of the desktop entry's Exec= line (preview/fallback only).
    pub exec_path: String,
    pub args: Vec<String>,
    /// Absolute path of the .desktop file; launching uses `gio launch` on it.
    pub desktop_file: String,
}

/// List installed applications the user can pin to a slot.
/// Currently scans freedesktop .desktop entries (Linux); other platforms
/// return an empty list and the UI falls back to the file browser.
pub fn list_apps() -> Vec<AppEntry> {
    #[cfg(target_os = "linux")]
    {
        scan_desktop_files()
    }
    #[cfg(not(target_os = "linux"))]
    {
        Vec::new()
    }
}

#[cfg(target_os = "linux")]
fn scan_desktop_files() -> Vec<AppEntry> {
    let mut apps = Vec::new();
    let mut seen_dirs = Vec::new();
    for dir in desktop_dirs() {
        if seen_dirs.contains(&dir) {
            continue;
        }
        seen_dirs.push(dir.clone());
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let is_desktop = path
                .extension()
                .map(|e| e.eq_ignore_ascii_case("desktop"))
                .unwrap_or(false);
            if !is_desktop {
                continue;
            }
            if let Some(app) = parse_desktop(&path) {
                apps.push(app);
            }
        }
    }
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps.dedup_by(|a, b| a.name == b.name && a.exec_path == b.exec_path);
    apps
}

#[cfg(target_os = "linux")]
fn desktop_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(data_home) = std::env::var("XDG_DATA_HOME") {
        if !data_home.is_empty() {
            dirs.push(PathBuf::from(data_home).join("applications"));
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let home = PathBuf::from(home);
        dirs.push(home.join(".local/share/applications"));
        dirs.push(home.join(".local/share/flatpak/exports/share/applications"));
    }
    dirs.push(PathBuf::from("/usr/local/share/applications"));
    dirs.push(PathBuf::from("/usr/share/applications"));
    dirs.push(PathBuf::from("/var/lib/flatpak/exports/share/applications"));
    dirs.push(PathBuf::from("/var/lib/snapd/desktop/applications"));
    dirs
}

/// Parse a .desktop file into an AppEntry. Returns None for non-applications,
/// hidden/no-display entries, or files without a usable Exec line.
#[cfg(target_os = "linux")]
fn parse_desktop(path: &Path) -> Option<AppEntry> {
    let text = fs::read_to_string(path).ok()?;
    let mut in_entry = false;
    let mut name = None;
    let mut name_fallback = None;
    let mut exec = None;
    let mut hidden = false;
    let mut no_display = false;
    let mut is_app = false;

    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry || line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "Type" => is_app = value == "Application",
            "Name" => {
                if name.is_none() {
                    name = Some(value.to_string());
                }
            }
            "Hidden" => hidden = value == "true",
            "NoDisplay" => no_display = value == "true",
            "Exec" => {
                if exec.is_none() {
                    exec = Some(value.to_string());
                }
            }
            k if k.starts_with("Name[") => {
                if name_fallback.is_none() {
                    name_fallback = Some(value.to_string());
                }
            }
            _ => {}
        }
    }

    if !is_app || hidden || no_display {
        return None;
    }

    let desktop_file = path.to_string_lossy().into_owned();
    let mut tokens = exec.map(|e| split_exec(&e)).unwrap_or_default();
    // Skip `env VAR=val ...` prefixes some desktop files use.
    if tokens.first().is_some_and(|t| t == "env") {
        tokens.remove(0);
        while tokens.first().is_some_and(|t| t.contains('=')) {
            tokens.remove(0);
        }
    }
    // Drop field codes like %f %u %U %i %c %k and %%.
    tokens.retain(|t| !t.starts_with('%'));

    let exec_path = tokens
        .first()
        .cloned()
        .unwrap_or_else(|| desktop_file.clone());
    let args = tokens.get(1..).unwrap_or(&[]).to_vec();
    let name = name
        .or(name_fallback)
        .or_else(|| {
            path.file_stem()
                .map(|s| s.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| exec_path.clone());

    Some(AppEntry {
        name,
        exec_path,
        args,
        desktop_file,
    })
}

/// Split an Exec= value into tokens, honoring single/double quotes.
#[cfg(target_os = "linux")]
fn split_exec(exec: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    let mut in_double = false;
    for c in exec.chars() {
        match c {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            c if c.is_whitespace() && !in_single && !in_double => {
                if !cur.is_empty() {
                    tokens.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    tokens
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn split_exec_handles_quotes() {
        assert_eq!(
            split_exec(r#"/opt/My App/bin --flag "a b" 'c d'"#),
            vec!["/opt/My", "App/bin", "--flag", "a b", "c d"]
                .into_iter()
                .map(String::from)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn split_exec_simple() {
        assert_eq!(
            split_exec("code --new-window %F"),
            vec!["code", "--new-window", "%F"]
                .into_iter()
                .map(String::from)
                .collect::<Vec<_>>()
        );
    }
}
