//! Tauri commands: the only entry points the UI calls.

use crate::ai_client;
use crate::history::{HistoryEntry, HistoryState, HistorySummary};
use crate::settings::{Settings, SettingsStore, SettingsView};
use crate::hotkey::{register_hotkey, PanelState};
use crate::types::{AppError, Captured};
use tauri::{AppHandle, Manager, State};

#[tauri::command]
pub fn get_settings(store: State<'_, SettingsStore>) -> SettingsView {
    store.view()
}

/// A changed hotkey is registered first: if that fails nothing is saved and the
/// old hotkey stays. If saving then fails, the old hotkey is registered again.
#[tauri::command]
pub fn save_settings(
    app: AppHandle,
    store: State<'_, SettingsStore>,
    settings: Settings,
    api_key: Option<String>,
    clear_key: bool,
) -> Result<(), AppError> {
    let old = store.load().hotkey;
    let changed = old != settings.hotkey;
    if changed {
        register_hotkey(&app, &settings.hotkey)?;
    }
    let saved = store.save_with_key(&settings, api_key.as_deref(), clear_key);
    // A key error after the settings file was written keeps the new hotkey.
    if saved.is_err() && changed && store.load().hotkey == old {
        let _ = register_hotkey(&app, &old);
    }
    saved
}

/// Uses the saved key when `api_key` is empty or `None`.
#[tauri::command]
pub async fn test_connection(
    store: State<'_, SettingsStore>,
    settings: Settings,
    api_key: Option<String>,
) -> Result<(), AppError> {
    let key = match api_key.filter(|k| !k.is_empty()) {
        Some(k) => Some(k),
        None => store.api_key()?,
    };
    ai_client::test_connection(&settings.ai_config(key)?).await
}

// History. Each command fails with the open error when the store did not open.

#[tauri::command]
pub fn history_list(history: State<'_, HistoryState>, query: Option<String>) -> Result<Vec<HistorySummary>, AppError> {
    history.store()?.list(query.as_deref())
}

#[tauri::command]
pub fn history_get(history: State<'_, HistoryState>, id: i64) -> Result<Option<HistoryEntry>, AppError> {
    history.store()?.get(id)
}

#[tauri::command]
pub fn history_delete(history: State<'_, HistoryState>, id: i64) -> Result<(), AppError> {
    history.store()?.delete(id)
}

#[tauri::command]
pub fn history_clear(history: State<'_, HistoryState>) -> Result<(), AppError> {
    history.store()?.clear()
}

// Panel opening (Task 6).

/// The capture the panel was opened with; the panel asks for it on start, in
/// case it missed the `panel:open` event.
#[tauri::command]
pub fn current_capture(state: State<'_, PanelState>) -> Option<Captured> {
    state.captured.lock().unwrap().clone()
}

/// macOS: opens the Accessibility pane of System Settings (FR-033).
#[tauri::command]
pub fn open_accessibility_settings() -> Result<(), AppError> {
    #[cfg(target_os = "macos")]
    std::process::Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
        .spawn()
        .map_err(|e| AppError::Other(format!("cannot open System Settings: {e}")))?;
    Ok(())
}

#[tauri::command]
pub fn hide_panel(app: AppHandle) {
    if let Some(w) = app.get_webview_window("panel") {
        let _ = w.hide();
    }
}
