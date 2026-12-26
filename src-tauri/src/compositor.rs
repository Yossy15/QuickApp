//! Integration with the VelocityOS compositor's keybinding file.
//!
//! VelocityOS (a wlroots-based Wayland compositor) does not implement the
//! xdg-desktop-portal GlobalShortcuts interface, and `global-hotkey` is
//! X11-only, so `tauri-plugin-global-shortcut` cannot deliver key events on
//! this desktop. The compositor instead reads keybindings from
//! `$XDG_RUNTIME_DIR/velocityos/compositor/keys`, a file that
//! `velocityos-session` regenerates at every login.
//!
//! To make a binding persistent we:
//!   1. write `~/.config/velocityos/keys.local` (user-owned, survives reboots),
//!   2. append the same line to the live runtime keys file (best effort),
//!   3. patch `velocityos-session` once (via pkexec) so it sources
//!      `keys.local` after the built-in bindings on every login.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

const SESSION_SCRIPT: &str = "/opt/velocityos/bin/velocityos-session";
const SESSION_DIR: &str = "/opt/velocityos";

/// How the global hotkey can be delivered on this session:
/// - `native`: the tauri-plugin-global-shortcut path works (X11, macOS, Windows)
/// - `velocityos_command`: compositor `exec` binding via keys.local
/// - `unavailable`: Wayland compositor without a known shortcut mechanism
pub fn hotkey_backend() -> &'static str {
    let session_type = std::env::var("XDG_SESSION_TYPE").unwrap_or_default();
    if session_type != "wayland" {
        return "native";
    }
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let desktop = desktop.to_lowercase();
    if desktop.contains("velocityos") {
        "velocityos_command"
    } else {
        "unavailable"
    }
}

/// Convert a Tauri-style accelerator ("Ctrl+Alt+Q") into the chord syntax the
/// VelocityOS keys file uses ("C-A-Q").
fn accel_to_velocity(accel: &str) -> Result<String, String> {
    let mut mods = Vec::new();
    let mut key: Option<String> = None;
    for part in accel.split('+') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        match part {
            "Ctrl" | "Control" => mods.push("C"),
            "Alt" => mods.push("A"),
            "Super" | "Meta" => mods.push("W"),
            "Shift" => mods.push("S"),
            _ => {
                if key.is_some() {
                    return Err(format!("Invalid hotkey '{accel}': too many keys"));
                }
                key = Some(velocity_key_name(part)?);
            }
        }
    }
    let key = key.ok_or_else(|| format!("Invalid hotkey '{accel}': no key"))?;
    // Canonical modifier order used by the built-in bindings: C-A-W-S.
    let order = ["C", "A", "W", "S"];
    let mut chord = String::new();
    for m in order {
        if mods.contains(&m) {
            chord.push_str(m);
            chord.push('-');
        }
    }
    chord.push_str(&key);
    Ok(chord)
}

/// Map an accelerator key name to the keysym name VelocityOS expects.
fn velocity_key_name(key: &str) -> Result<String, String> {
    let named = match key {
        "Space" => "space",
        "Escape" => "Escape",
        "Enter" => "Return",
        "Tab" => "Tab",
        "Backspace" => "BackSpace",
        "Delete" => "Delete",
        "Up" => "Up",
        "Down" => "Down",
        "Left" => "Left",
        "Right" => "Right",
        "Home" => "Home",
        "End" => "End",
        "PageUp" => "Page_Up",
        "PageDown" => "Page_Down",
        other => other,
    };
    if named.len() == 1 {
        let c = named.chars().next().unwrap();
        if c.is_ascii_alphanumeric() {
            // Letters are lowercase keysyms; Shift is a separate modifier
            // (built-ins use e.g. `W-S-f`, `W-q`).
            return Ok(named.to_lowercase());
        }
        // Punctuation must be spelled as X keysym names (`;` -> semicolon),
        // not the literal character.
        let sym = match c {
            '!' => "exclam",
            '"' => "quotedbl",
            '#' => "numbersign",
            '$' => "dollar",
            '%' => "percent",
            '&' => "ampersand",
            '\'' => "apostrophe",
            '(' => "parenleft",
            ')' => "parenright",
            '*' => "asterisk",
            '+' => "plus",
            ',' => "comma",
            '-' => "minus",
            '.' => "period",
            '/' => "slash",
            ':' => "colon",
            ';' => "semicolon",
            '<' => "less",
            '=' => "equal",
            '>' => "greater",
            '?' => "question",
            '@' => "at",
            '[' => "bracketleft",
            '\\' => "backslash",
            ']' => "bracketright",
            '^' => "asciicircum",
            '_' => "underscore",
            '`' => "grave",
            '{' => "braceleft",
            '|' => "bar",
            '}' => "braceright",
            '~' => "asciitilde",
            _ => return Err(format!("Unsupported key '{}' for compositor binding", key)),
        };
        return Ok(sym.to_string());
    }
    if named.starts_with('F')
        && named[1..].chars().all(|c| c.is_ascii_digit())
        && named.len() <= 3
    {
        return Ok(named.to_string());
    }
    // Accept already-valid keysym-looking names (e.g. Print, XF86AudioMute).
    if named
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Ok(named.to_string());
    }
    Err(format!("Unsupported key '{key}' for compositor binding"))
}

fn config_dir() -> PathBuf {
    std::env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into()))
                .join(".config")
        })
}

/// Replace any previous binding for this executable in `path` with `line`,
/// preserving unrelated lines. Writes via temp file + rename so the compositor
/// never observes a truncated file. Missing file is fine; other read errors
/// are reported instead of risking a destructive overwrite.
fn upsert_binding(path: &PathBuf, exe: &str, line: &str) -> std::io::Result<()> {
    let kept: Vec<String> = match fs::read_to_string(path) {
        Ok(text) => text
            .lines()
            // Only drop lines that look like OUR binding (exe + --toggle), so
            // an unrelated binding whose path merely contains `exe` survives.
            .filter(|l| !(l.contains(exe) && l.contains("--toggle")))
            .map(str::to_string)
            .collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    let mut out = kept.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    out.push_str(line);
    out.push('\n');
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("keys.local.tmp");
    fs::write(&tmp, out)?;
    fs::rename(&tmp, path)
}

/// Install `accel` as a compositor `exec` binding that toggles the overlay.
/// Returns a human-readable summary for the settings UI.
pub fn install_compositor_hotkey(accel: &str) -> Result<String, String> {
    if hotkey_backend() != "velocityos_command" {
        return Err("Compositor shortcuts are only used on VelocityOS Wayland".into());
    }
    let chord = accel_to_velocity(accel)?;
    let exe = std::env::current_exe()
        .map_err(|e| format!("cannot resolve own executable path: {e}"))?
        .to_string_lossy()
        .into_owned();
    // The keys file format supports quoted arguments (the compositor ships a
    // quote/unquote helper); quote the exe so paths with spaces still work.
    let line = format!("{chord} exec \"{exe}\" --toggle");

    // 1. Persistent user file, sourced by the patched session script.
    let keys_local = config_dir().join("velocityos/keys.local");
    upsert_binding(&keys_local, &exe, &line)
        .map_err(|e| format!("failed to write {}: {e}", keys_local.display()))?;

    // 2. Live runtime file (best effort; may need re-login to take effect).
    let runtime_keys = PathBuf::from(
        std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into()),
    )
    .join("velocityos/compositor/keys");
    let live = upsert_binding(&runtime_keys, &exe, &line).is_ok();

    // 3. Patch velocityos-session once so keys.local is sourced every login.
    let patched = ensure_session_patch()?;

    let mut msg = format!("Shortcut {chord} installed ({})", keys_local.display());
    if live {
        msg.push_str("; active now if the compositor reloads bindings");
    } else {
        msg.push_str("; takes effect at next login");
    }
    if !patched {
        msg.push_str(". NOTE: session script patch failed — re-run install or patch manually");
    }
    Ok(msg)
}

/// Make velocityos-session append ~/.config/velocityos/keys.local to the
/// generated keys file. Returns false (with instructions in the caller's
/// message) when pkexec is unavailable or denied.
fn ensure_session_patch() -> Result<bool, String> {
    let script = match fs::read_to_string(SESSION_SCRIPT) {
        Ok(s) => s,
        Err(e) => return Err(format!("cannot read {SESSION_SCRIPT}: {e}")),
    };
    if script.contains("keys.local") {
        return Ok(true);
    }
    if !PathBuf::from(SESSION_DIR).exists() {
        return Ok(false);
    }
    // Insert after the heredoc terminator line `KEYS` (column 0). $CFG is the
    // session script's own config-dir variable, so this honors XDG_CONFIG_HOME.
    let sed_script = "/^KEYS$/a [ -f \"$CFG/velocityos/keys.local\" ] && cat \"$CFG/velocityos/keys.local\" >> \"$SC/keys\"";
    let status = Command::new("pkexec")
        .arg("sed")
        .arg("-i")
        .arg(sed_script)
        .arg(SESSION_SCRIPT)
        .status()
        .map_err(|e| format!("pkexec unavailable: {e}"))?;
    if !status.success() {
        return Ok(false);
    }
    // Verify the patch landed.
    match fs::read_to_string(SESSION_SCRIPT) {
        Ok(s) => Ok(s.contains("keys.local")),
        Err(_) => Ok(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accel_conversion() {
        assert_eq!(accel_to_velocity("Ctrl+Alt+Q").unwrap(), "C-A-q");
        assert_eq!(accel_to_velocity("Alt+Space").unwrap(), "A-space");
        assert_eq!(accel_to_velocity("Super+Shift+F4").unwrap(), "W-S-F4");
        assert_eq!(accel_to_velocity("Ctrl+Alt+PageDown").unwrap(), "C-A-Page_Down");
        assert!(accel_to_velocity("Ctrl+Alt+").is_err());
        assert!(accel_to_velocity("Ctrl+Alt+NotAKey!!").is_err());
        assert_eq!(accel_to_velocity("Ctrl+Alt+;").unwrap(), "C-A-semicolon");
        assert_eq!(accel_to_velocity("Ctrl+Alt+1").unwrap(), "C-A-1");
    }
}
