use std::str::FromStr;
use std::sync::Mutex;

use tauri::{AppHandle, Manager, State};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

use crate::compositor;
use crate::config::Config;
use crate::launcher;
use crate::AppState;

fn lock<'a>(m: &'a Mutex<Config>) -> std::sync::MutexGuard<'a, Config> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[tauri::command]
pub fn get_config(state: State<AppState>) -> Config {
    lock(&state.config).clone()
}

#[tauri::command]
pub fn save_config(state: State<AppState>, cfg: Config) -> Result<(), String> {
    let cfg = cfg.normalized();
    // Single lock for the whole read-modify-write so concurrent commands
    // cannot interleave and clobber each other.
    let mut guard = lock(&state.config);
    // On native backends hotkey changes must go through set_hotkey so
    // registration stays in sync; elsewhere (compositor-managed or unsupported)
    // the stored value is just a preference, so accept what the UI sent.
    let cfg = if compositor::hotkey_backend() == "native" {
        Config { hotkey: guard.hotkey.clone(), ..cfg }
    } else {
        cfg
    };
    crate::config::save(&state.config_path, &cfg).map_err(|e| e.to_string())?;
    *guard = cfg;
    Ok(())
}

#[tauri::command]
pub fn set_hotkey(app: AppHandle, state: State<AppState>, accel: String) -> Result<(), String> {
    if compositor::hotkey_backend() != "native" {
        return Err(format!(
            "Global hotkeys are not delivered on this session (backend: {})",
            compositor::hotkey_backend()
        ));
    }
    let accel = accel.trim().to_string();
    // Validate before touching any registration.
    let new_sc = Shortcut::from_str(&accel).map_err(|e| format!("Invalid hotkey '{accel}': {e}"))?;

    let gs = app.global_shortcut();
    // Hold the config lock for the whole unregister/register/persist sequence
    // so concurrent set_hotkey/save_config calls cannot interleave.
    let mut guard = lock(&state.config);
    let old = guard.hotkey.clone();
    if let Ok(old_sc) = Shortcut::from_str(&old) {
        // Failure usually means it was never registered; not fatal.
        if let Err(e) = gs.unregister(old_sc) {
            eprintln!("quick-launcher: failed to unregister old hotkey '{old}': {e}");
        }
    }
    if let Err(e) = gs.register(new_sc) {
        let mut msg = format!("Hotkey '{accel}' is invalid or already in use: {e}");
        match Shortcut::from_str(&old) {
            Ok(old_sc) => match gs.register(old_sc) {
                Ok(()) => msg.push_str(" (previous hotkey restored)"),
                Err(e2) => msg.push_str(&format!("; rollback failed: {e2}")),
            },
            Err(_) => msg.push_str("; previous hotkey was unparseable"),
        }
        return Err(msg);
    }

    let mut cfg = guard.clone();
    cfg.hotkey = accel.clone();
    if let Err(e) = crate::config::save(&state.config_path, &cfg) {
        // Registered but not persisted: roll registration back to the old key.
        let mut errs = vec![format!("failed to save config: {e}")];
        if let Ok(sc) = Shortcut::from_str(&accel) {
            if let Err(e) = gs.unregister(sc) {
                errs.push(format!("rollback unregister failed: {e}"));
            }
        }
        if let Ok(old_sc) = Shortcut::from_str(&old) {
            if let Err(e) = gs.register(old_sc) {
                errs.push(format!("rollback register failed: {e}"));
            }
        }
        return Err(errs.join("; "));
    }
    *guard = cfg;
    Ok(())
}

#[tauri::command]
pub fn launch_app(app: AppHandle, state: State<AppState>, id: u8) -> Result<(), String> {
    let slot = lock(&state.config)
        .get_slot(id)
        .cloned()
        .ok_or_else(|| format!("Invalid slot {id}"))?;
    launcher::launch_slot(&slot)?;
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
    Ok(())
}

#[tauri::command]
pub fn open_settings(app: AppHandle, slot: Option<u8>) -> Result<(), String> {
    open_settings_window(&app, slot);
    Ok(())
}

/// Show the settings window (optionally highlighting a slot) and hide overlay.
/// Shared by the tray menu and the open_settings command.
pub fn open_settings_window(app: &AppHandle, slot: Option<u8>) {
    if let Some(state) = app.try_state::<AppState>() {
        *state.pending_slot.lock().unwrap_or_else(|e| e.into_inner()) = slot;
    }
    if let Some(w) = app.get_webview_window("settings") {
        let _ = w.show();
        let _ = w.center();
        let _ = w.set_focus();
    }
    if let Some(m) = app.get_webview_window("main") {
        let _ = m.hide();
    }
}

/// Returns and clears the slot the settings window should highlight. The
/// settings webview is created at startup, so a one-shot event can be missed
/// if it fires before the page finished loading; the frontend polls this when
/// the window gains focus instead.
#[tauri::command]
pub fn take_pending_slot(state: State<AppState>) -> Option<u8> {
    state
        .pending_slot
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
}

/// Returns and clears a one-shot notice the settings page should show
/// (e.g. hotkey registration failure). Polled on init/focus like
/// take_pending_slot so it cannot be missed during page load.
#[tauri::command]
pub fn take_pending_notice(state: State<AppState>) -> Option<String> {
    state
        .pending_notice
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
}

#[tauri::command]
pub fn get_hotkey_status() -> &'static str {
    compositor::hotkey_backend()
}

#[tauri::command]
pub fn install_compositor_hotkey(accel: String) -> Result<String, String> {
    compositor::install_compositor_hotkey(accel.trim())
}

#[tauri::command]
pub fn hide_win(app: AppHandle, win: String) -> Result<(), String> {
    match win.as_str() {
        "main" | "settings" => app
            .get_webview_window(&win)
            .ok_or_else(|| format!("window '{win}' not found"))?
            .hide()
            .map_err(|e| e.to_string()),
        _ => Err(format!("unknown window '{win}'")),
    }
}

#[tauri::command]
pub fn list_apps() -> Vec<crate::app_discovery::AppEntry> {
    crate::app_discovery::list_apps()
}

#[tauri::command]
pub fn get_autostart(app: AppHandle) -> bool {
    app.autolaunch().is_enabled().unwrap_or(false)
}

#[tauri::command]
pub fn set_autostart(app: AppHandle, enabled: bool) -> Result<(), String> {
    let r = if enabled {
        app.autolaunch().enable()
    } else {
        app.autolaunch().disable()
    };
    r.map_err(|e| e.to_string())
}
