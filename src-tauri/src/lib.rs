mod app_discovery;
mod commands;
mod compositor;
mod config;
mod launcher;

use std::path::PathBuf;
use std::sync::Mutex;

use tauri::image::Image;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Position, WebviewWindow};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

pub struct AppState {
    pub config: Mutex<config::Config>,
    pub config_path: PathBuf,
    /// Slot the settings window should highlight when it next gains focus.
    pub pending_slot: Mutex<Option<u8>>,
    /// One-shot message the settings page should display on next focus.
    pub pending_notice: Mutex<Option<String>>,
}

pub fn run() {
    tauri::Builder::default()
        // Must be registered first: forwards CLI args (e.g. --toggle) to the
        // already-running instance instead of starting a second process.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if args.iter().any(|a| a == "--toggle") {
                toggle_overlay(app);
            } else {
                show_main(app);
            }
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state == ShortcutState::Pressed {
                        toggle_overlay(app);
                    }
                })
                .build(),
        )
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let dir = app.path().app_config_dir()?;
            if let Err(e) = std::fs::create_dir_all(&dir) {
                eprintln!("quick-launcher: cannot create config dir {}: {e}", dir.display());
            }
            let config_path = dir.join("config.json");
            let first_run = !config_path.exists();
            let mut cfg = config::load(&config_path);
            let mut dirty = first_run;
            if cfg.hotkey == config::LEGACY_DEFAULT_HOTKEY {
                cfg.hotkey = config::DEFAULT_HOTKEY.to_string();
                dirty = true;
            }
            if dirty {
                let _ = config::save(&config_path, &cfg);
            }
            app.manage(AppState {
                config: Mutex::new(cfg.clone()),
                config_path,
                pending_slot: Mutex::new(None),
                pending_notice: Mutex::new(None),
            });

            build_tray(app.handle())?;
            // tauri-plugin-global-shortcut only works on X11; on Wayland the
            // hotkey must come from the compositor (see compositor.rs).
            if compositor::hotkey_backend() == "native" {
                match register_hotkey(app.handle(), &cfg.hotkey) {
                    Some(registered) => {
                        // Persist fallback if the saved hotkey was unusable.
                        if registered != cfg.hotkey {
                            if let Some(state) = app.try_state::<AppState>() {
                                let mut guard = state.config.lock().unwrap_or_else(|e| e.into_inner());
                                guard.hotkey = registered;
                                let _ = config::save(&state.config_path, &guard);
                            }
                        }
                    }
                    None => {
                        // With no working hotkey the overlay is unreachable, so
                        // open Settings and leave a notice for the page.
                        if let Some(state) = app.try_state::<AppState>() {
                            *state
                                .pending_notice
                                .lock()
                                .unwrap_or_else(|e| e.into_inner()) = Some(format!(
                                "Could not register global hotkey '{}'. Pick another below.",
                                cfg.hotkey
                            ));
                        }
                        commands::open_settings_window(app.handle(), None);
                    }
                }
            }

            // First run: no window would ever appear otherwise (both start
            // hidden), so open Settings to guide initial setup.
            if first_run {
                commands::open_settings_window(app.handle(), None);
            }

            // Auto-hide overlay when it loses focus (click outside, app launch).
            if let Some(w) = app.get_webview_window("main") {
                let w2 = w.clone();
                w.on_window_event(move |e| {
                    if matches!(e, tauri::WindowEvent::Focused(false)) {
                        let _ = w2.hide();
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_config,
            commands::save_config,
            commands::set_hotkey,
            commands::launch_app,
            commands::open_settings,
            commands::hide_win,
            commands::get_autostart,
            commands::set_autostart,
            commands::list_apps,
            commands::take_pending_slot,
            commands::take_pending_notice,
            commands::get_hotkey_status,
            commands::install_compositor_hotkey,
        ])
        .run(tauri::generate_context!())
        .expect("error while running quick-launcher");
}

fn toggle_overlay(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        if w.is_visible().unwrap_or(false) {
            let _ = w.hide();
        } else {
            show_main(app);
        }
    }
}

fn show_main(app: &AppHandle) {
    let Some(w) = app.get_webview_window("main") else {
        return;
    };
    position_window(app, &w);
    let _ = w.show();
    let _ = w.unminimize();
    let _ = w.set_focus();
}

/// Place the overlay at the cursor when position == "cursor", clamped inside
/// the monitor's work area. Best-effort: compositors (esp. Wayland) may ignore it.
fn position_window(app: &AppHandle, w: &WebviewWindow) {
    let cursor_mode = app
        .try_state::<AppState>()
        .map(|s| s.config.lock().unwrap_or_else(|e| e.into_inner()).position == "cursor")
        .unwrap_or(false);
    if !cursor_mode {
        return;
    }
    let Ok(cursor) = app.cursor_position() else {
        return;
    };
    let mut x = cursor.x;
    let mut y = cursor.y;
    if let Ok(Some(mon)) = app.monitor_from_point(cursor.x, cursor.y) {
        if let Ok(size) = w.outer_size() {
            // Work area excludes panels/docks so the overlay never lands under them.
            let area = mon.work_area();
            let (mx, my) = (area.position.x as f64, area.position.y as f64);
            let (mw, mh) = (area.size.width as f64, area.size.height as f64);
            let (ww, wh) = (size.width as f64, size.height as f64);
            x = x.clamp(mx, (mx + mw - ww).max(mx));
            y = y.clamp(my, (my + mh - wh).max(my));
        }
    }
    let _ = w.set_position(Position::Physical(tauri::PhysicalPosition::new(
        x as i32, y as i32,
    )));
}

/// Try the configured hotkey, then the default. Returns the accelerator that
/// was actually registered, or None if both failed.
fn register_hotkey(app: &AppHandle, hotkey: &str) -> Option<String> {
    let gs = app.global_shortcut();
    let mut candidates = vec![hotkey.to_string()];
    if hotkey != config::DEFAULT_HOTKEY {
        candidates.push(config::DEFAULT_HOTKEY.to_string());
    }
    for accel in candidates {
        match accel.parse::<Shortcut>() {
            Ok(sc) => match gs.register(sc) {
                Ok(()) => return Some(accel),
                Err(e) => eprintln!("quick-launcher: failed to register '{accel}': {e}"),
            },
            Err(e) => eprintln!("quick-launcher: invalid hotkey '{accel}': {e}"),
        }
    }
    None
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Launcher", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &settings, &quit])?;

    let icon = Image::from_bytes(include_bytes!("../icons/icon.png"))
        .expect("embedded tray icon must be a valid PNG");

    TrayIconBuilder::with_id("tray")
        .icon(icon)
        .tooltip("Quick Launcher")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            // Left click toggles the overlay like a normal launcher; the
            // menu stays on right click.
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        })
        .on_menu_event(|app, e| match e.id().as_ref() {
            "open" => show_main(app),
            "settings" => commands::open_settings_window(app, None),
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;
    Ok(())
}
