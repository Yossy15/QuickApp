use std::path::Path;
use std::process::Command;

use crate::config::Slot;

/// Spawn the configured program detached so it outlives the launcher.
/// Returns Err with a human-readable message on failure.
pub fn launch_slot(slot: &Slot) -> Result<(), String> {
    let path = slot
        .exec_path
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .ok_or_else(|| "Slot has no program configured".to_string())?;

    #[cfg(target_os = "linux")]
    {
        // .desktop files are not directly executable; hand them to GIO which
        // parses Exec=, field codes and DBus activation correctly.
        if path.to_ascii_lowercase().ends_with(".desktop") {
            return Command::new("gio")
                .arg("launch")
                .arg(path)
                .spawn()
                .map(|_| ())
                .map_err(|e| format!("Failed to launch via gio: {e}"));
        }
    }

    // Structured spawn: never build a shell command string from config.
    let mut cmd = Command::new(path);
    cmd.args(&slot.args);
    // Detach: don't inherit our stdio so the child survives independently.
    cmd.stdin(std::process::Stdio::null());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Don't pop a console window for console-subsystem children.
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }

    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("Failed to launch '{}': {e}", display_name(path)))
}

fn display_name(path: &str) -> String {
    Path::new(path)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string())
}
