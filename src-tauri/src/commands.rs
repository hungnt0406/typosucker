//! Tauri commands: the only entry points the UI calls.

use crate::ai_client;
use crate::history::{HistoryEntry, HistoryState, HistorySummary};
use crate::settings::{Settings, SettingsStore, SettingsView};
use crate::types::AppError;
use tauri::State;

#[tauri::command]
pub fn get_settings(store: State<'_, SettingsStore>) -> SettingsView {
    store.view()
}

/// Task 6 adds the hotkey re-registration here.
#[tauri::command]
pub fn save_settings(
    store: State<'_, SettingsStore>,
    settings: Settings,
    api_key: Option<String>,
    clear_key: bool,
) -> Result<(), AppError> {
    store.save_with_key(&settings, api_key.as_deref(), clear_key)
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
