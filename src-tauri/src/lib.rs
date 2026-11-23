pub mod ai_client;
pub mod capture;
pub mod commands;
pub mod history;
pub mod hotkey;
pub mod replace;
pub mod settings;
pub mod types;

use history::{HistoryState, HistoryStore};
use settings::{KeyringStore, SettingsStore};
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, WindowEvent};

fn show_window(app: &AppHandle, label: &str) {
    if let Some(w) = app.get_webview_window(label) {
        let _ = w.show();
        let _ = w.set_focus();
    }
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|_app, argv, _cwd| {
            // Task 6 routes `--check` to trigger_check; for now just log.
            eprintln!("second instance started with {argv:?}");
        }))
        // Closing a window hides it, so the tray can show it again.
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::test_connection,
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
                    "settings" => show_window(app, "settings"),
                    "quit" => app.exit(0),
                    // "check" is a no-op until Task 6.
                    _ => {}
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Typosucker");
}
