pub mod ai_client;
pub mod capture;
pub mod commands;
pub mod history;
pub mod hotkey;
pub mod panel_place;
pub mod replace;
pub mod settings;
pub mod types;

use history::{HistoryState, HistoryStore};
use hotkey::{hide_panel_window, register_hotkey, trigger_check, wants_check, HotkeyState, PanelState};
use settings::{KeyringStore, SettingsStore};
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::TrayIconBuilder;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Manager, WindowEvent};

fn show_window(app: &AppHandle, label: &str) {
    if let Some(w) = app.get_webview_window(label) {
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Hides a window. The panel goes through `hide_panel_window`, which first
/// remembers where it is; History and Settings are just hidden.
fn hide_window(window: &tauri::Window) {
    match window.app_handle().get_webview_window(window.label()) {
        Some(w) if w.label() == "panel" => hide_panel_window(&w),
        _ => {
            let _ = window.hide();
        }
    }
}

/// Shows the Settings window. `not_configured` adds the "Set the AI endpoint"
/// note (the page reads it from its URL), and opening it normally removes it.
pub fn show_settings(app: &AppHandle, not_configured: bool) {
    if let Some(w) = app.get_webview_window("settings") {
        if let Ok(mut url) = w.url() {
            let wanted = not_configured.then_some("notConfigured=1");
            if url.query() != wanted {
                url.set_query(wanted);
                let _ = w.navigate(url);
            }
        }
    }
    show_window(app, "settings");
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if wants_check(&argv) {
                trigger_check(app);
            }
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(PanelState::default())
        .manage(HotkeyState::default())
        .on_window_event(|window, event| match event {
            // Closing a window hides it, so the tray can show it again.
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                hide_window(window);
            }
            // The panel hides when it loses focus, unless a request is running.
            WindowEvent::Focused(false) if window.label() == "panel" => {
                let running = window.app_handle().state::<PanelState>().request_running.load(Ordering::SeqCst);
                if !running {
                    hide_window(window);
                }
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::test_connection,
            commands::check_text,
            commands::cancel_check,
            commands::open_settings,
            commands::current_capture,
            commands::open_accessibility_settings,
            commands::hide_panel,
            commands::copy_text,
            commands::replace_text,
            commands::history_list,
            commands::history_get,
            commands::history_delete,
            commands::history_clear,
        ])
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            app.manage(SettingsStore::new(
                app.path().app_config_dir()?.join("settings.json"),
                Box::new(KeyringStore::new()),
            ));

            // A store that fails to open is kept as an error: checks still work and
            // the History window shows the message.
            app.manage(HistoryState(HistoryStore::open(
                &app.path().app_data_dir()?.join("history.sqlite3"),
            )));

            // A hotkey that cannot be registered is reported when the owner changes
            // it in Settings; at start the app still runs from the tray.
            if let Err(e) = register_hotkey(app.handle(), &app.state::<SettingsStore>().load().hotkey) {
                eprintln!("{e}");
            }

            let menu = MenuBuilder::new(app)
                .item(&MenuItemBuilder::with_id("check", "Check text").build(app)?)
                .item(&MenuItemBuilder::with_id("history", "History").build(app)?)
                .item(&MenuItemBuilder::with_id("settings", "Settings").build(app)?)
                .separator()
                .item(&MenuItemBuilder::with_id("quit", "Quit").build(app)?)
                .build()?;

            let mut tray = TrayIconBuilder::with_id("main")
                .menu(&menu)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "history" => show_window(app, "history"),
                    "settings" => show_settings(app, false),
                    "check" => trigger_check(app),
                    "quit" => app.exit(0),
                    _ => {}
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;

            // The first launch itself was `typosucker --check`.
            if wants_check(&std::env::args().collect::<Vec<_>>()) {
                trigger_check(app.handle());
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Typosucker");
}
