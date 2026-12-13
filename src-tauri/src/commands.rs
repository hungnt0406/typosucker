//! Tauri commands: the only entry points the UI calls.

use crate::ai_client::{self, Part};
use crate::capture::MAX_CHARS;
use crate::history::{HistoryEntry, HistoryState, HistorySummary};
use crate::settings::{Settings, SettingsStore, SettingsView};
use crate::hotkey::{hide_panel_window, register_hotkey, run_exclusive, PanelState, TauriUi, Ui, CHECK_IN_FLIGHT};
use crate::replace::{replace, PanelUi, PASTE_WAIT};
use crate::types::{AppError, Captured, CheckResult};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_clipboard_manager::ClipboardExt;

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

// Checking (Task 7).

/// Ends the request when dropped, also if the future is dropped half way.
struct RunningRequest<'a>(&'a PanelState, u64);

impl Drop for RunningRequest<'_> {
    fn drop(&mut self) {
        self.0.end_request(self.1);
    }
}

/// The whole of `check_text`, without Tauri state types so tests can run it.
/// The text is trimmed first: the offsets in the answer refer to what was sent.
pub async fn run_check_text(
    settings: &SettingsStore,
    history: &HistoryState,
    panel: &PanelState,
    text: &str,
    on_part: &(dyn Fn(Part) + Send + Sync),
) -> Result<CheckResult, AppError> {
    let text = text.trim();
    let config = settings.load();
    let cfg = config.ai_config(settings.api_key()?)?;
    if text.chars().count() > MAX_CHARS {
        return Err(AppError::TooLong);
    }

    let (id, cancel) = panel.begin_request();
    let _running = RunningRequest(panel, id);
    let result = ai_client::check(&cfg, text, cancel, on_part).await?;

    // A history problem never fails a check that worked.
    if config.save_history {
        let saved = history.store().and_then(|h| h.add(text, &cfg.explanation_languages, &cfg.model, &result));
        if let Err(e) = saved {
            eprintln!("history not saved: {e}");
        }
    }
    Ok(result)
}

#[tauri::command]
pub async fn check_text(
    settings: State<'_, SettingsStore>,
    history: State<'_, HistoryState>,
    panel: State<'_, PanelState>,
    text: String,
    on_part: Channel<Part>,
) -> Result<CheckResult, AppError> {
    // A closed channel (panel gone) is not an error: the check goes on.
    run_check_text(&settings, &history, &panel, &text, &|p| {
        let _ = on_part.send(p);
    })
    .await
}

#[tauri::command]
pub fn cancel_check(panel: State<'_, PanelState>) {
    panel.cancel_request();
}

/// Shows the Settings window (the panel's "Open Settings" button).
#[tauri::command]
pub fn open_settings(app: AppHandle) {
    crate::show_settings(&app, false);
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
        hide_panel_window(&w);
    }
}

// Copy and Replace (Task 8).

/// Puts a version on the clipboard (FR-030).
#[tauri::command]
pub fn copy_text(app: AppHandle, text: String) -> Result<(), AppError> {
    app.clipboard().write_text(text).map_err(|e| AppError::Other(format!("cannot write the clipboard: {e}")))
}

impl PanelUi for TauriUi<'_> {
    fn hide_panel(&self) {
        if let Some(w) = self.0.get_webview_window("panel") {
            hide_panel_window(&w);
        }
    }
}

/// Replaces the selection the panel was opened with (FR-032). If the source
/// app cannot be focused the text stays on the clipboard, and the panel comes
/// back with a notice; so it does when the paste key press fails (the clipboard
/// is restored) or the Accessibility permission is missing. It runs off the main thread: it waits and sends keys.
#[tauri::command(async)]
pub fn replace_text(app: AppHandle, panel: State<'_, PanelState>, text: String) -> Result<(), AppError> {
    let cap = panel.captured.lock().unwrap().clone().ok_or_else(|| AppError::Other("replace not allowed".into()))?;
    let ui = TauriUi(&app);
    let result = run_exclusive(&CHECK_IN_FLIGHT, || {
        #[cfg(target_os = "macos")]
        let (clip, desk) = (crate::capture::MacClipboard, crate::capture::MacDesktop);
        #[cfg(target_os = "linux")]
        let (clip, desk) = (crate::replace::PluginClipboard(app.clone()), crate::capture::X11Desktop);
        replace(crate::capture::detect_platform(), &text, &cap, &clip, &*crate::capture::system_keys(), &desk, &ui, PASTE_WAIT)
    })
    .unwrap_or_else(|| Err(AppError::Other("another check or replace is still running".into())));
    if let Err(e) = &result {
        if reopens_panel(e) {
            ui.show_panel();
            ui.emit_notice(e);
        }
    }
    result
}

/// Replace errors the panel must show: the panel was hidden for the paste (or
/// would be), so it comes back with a notice (FR-033, failure table).
fn reopens_panel(e: &AppError) -> bool {
    matches!(e, AppError::PasteFailed | AppError::KeysFailed | AppError::Accessibility)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::HistoryStore;
    use crate::settings::MemoryStore;
    use serde_json::{json, Value};
    use std::sync::atomic::Ordering;
    use std::time::Duration;
    use tempfile::TempDir;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[test]
    fn replace_errors_that_bring_the_panel_back_with_a_notice() {
        assert!(reopens_panel(&AppError::PasteFailed));
        assert!(reopens_panel(&AppError::KeysFailed));
        assert!(reopens_panel(&AppError::Accessibility));
        assert!(!reopens_panel(&AppError::Other("replace not allowed".into())));
    }

    fn answer() -> String {
        json!({
            "detected_language": "English",
            "mistakes": [{"start": 4, "end": 6, "wrong": "go", "fix": "went",
                          "category": "verb tense", "explanations": {"English": "past"}}],
            "corrected": "She went to school",
            "styles": {"casual": "c", "elegant": "e", "fun": "f", "professional": "p"},
            "suggestions": [{"title": "t", "example": "x", "explanations": {"English": "why"}}]
        })
        .to_string()
    }

    async fn server(delay: Duration) -> MockServer {
        let s = MockServer::start().await;
        let body = json!({"choices": [{"message": {"content": answer()}}]});
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(ResponseTemplate::new(200).set_body_json(body).set_delay(delay))
            .mount(&s)
            .await;
        s
    }

    /// Like `server`, but the answer comes as an event stream in 3 pieces.
    async fn sse_server(delay: Duration) -> MockServer {
        let s = MockServer::start().await;
        let a = answer();
        let (i, j) = (a.len() / 3, 2 * a.len() / 3);
        let mut body = String::new();
        for p in [&a[..i], &a[i..j], &a[j..]] {
            body += &format!("data: {}\n\n", json!({"choices": [{"delta": {"content": p}}]}));
        }
        body += "data: [DONE]\n\n";
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(ResponseTemplate::new(200).set_body_raw(body, "text/event-stream").set_delay(delay))
            .mount(&s)
            .await;
        s
    }

    struct Fixture {
        _dir: TempDir, // keeps the files alive
        settings: SettingsStore,
        history: HistoryState,
        panel: PanelState,
    }

    fn fixture(base_url: &str, save_history: bool) -> Fixture {
        let dir = TempDir::new().unwrap();
        let settings = SettingsStore::new(dir.path().join("settings.json"), Box::new(MemoryStore::default()));
        settings
            .save(&Settings { base_url: base_url.into(), model: "gpt-x".into(), save_history, ..Settings::default() })
            .unwrap();
        let history = HistoryState(HistoryStore::open(&dir.path().join("history.sqlite3")));
        Fixture { _dir: dir, settings, history, panel: PanelState::default() }
    }

    impl Fixture {
        async fn check(&self, text: &str) -> Result<CheckResult, AppError> {
            run_check_text(&self.settings, &self.history, &self.panel, text, &|_| {}).await
        }
        async fn check_with_parts(&self, text: &str) -> (Result<CheckResult, AppError>, Vec<Part>) {
            let parts = std::sync::Mutex::new(vec![]);
            let r = run_check_text(&self.settings, &self.history, &self.panel, text, &|p| parts.lock().unwrap().push(p)).await;
            (r, parts.into_inner().unwrap())
        }
        fn rows(&self) -> usize {
            self.history.store().unwrap().list(None).unwrap().len()
        }
    }

    #[tokio::test]
    async fn success_returns_the_result_and_saves_one_history_row() {
        let s = server(Duration::ZERO).await;
        let f = fixture(&s.uri(), true);
        let result = f.check("  She go to school  ").await.unwrap();
        assert_eq!(result.corrected, "She went to school");
        assert_eq!(f.rows(), 1);
        let saved = f.history.store().unwrap().get(1).unwrap().unwrap();
        assert_eq!(saved.original, "She go to school", "the trimmed text is what was checked and saved");
        assert_eq!(saved.model, "gpt-x");
        assert_eq!(saved.explanation_languages, ["English"]);
        assert_eq!(saved.result, result);
        let body: Value = s.received_requests().await.unwrap()[0].body_json().unwrap();
        assert_eq!(body["messages"][1]["content"], "She go to school");
    }

    #[tokio::test]
    async fn streamed_check_forwards_parts_and_saves_only_the_final_result() {
        let s = sse_server(Duration::ZERO).await;
        let f = fixture(&s.uri(), true);
        let (r, parts) = f.check_with_parts("She go to school").await;
        assert!(r.is_ok(), "{r:?}");
        assert!(!parts.is_empty());
        assert_eq!(f.rows(), 1);
    }

    #[tokio::test]
    async fn a_cancelled_stream_saves_nothing() {
        let s = sse_server(Duration::from_secs(5)).await;
        let f = fixture(&s.uri(), true);
        let (r, _) = tokio::join!(f.check_with_parts("She go"), async {
            tokio::time::sleep(Duration::from_millis(50)).await;
            f.panel.cancel_request();
        });
        assert_eq!(r.0, Err(AppError::Cancelled));
        assert_eq!(f.rows(), 0);
    }

    #[tokio::test]
    async fn save_history_off_saves_nothing() {
        let s = server(Duration::ZERO).await;
        let f = fixture(&s.uri(), false);
        f.check("She go").await.unwrap();
        assert_eq!(f.rows(), 0);
    }

    #[tokio::test]
    async fn a_history_store_that_failed_to_open_does_not_fail_the_check() {
        let s = server(Duration::ZERO).await;
        let mut f = fixture(&s.uri(), true);
        f.history = HistoryState(Err(AppError::History("cannot open".into())));
        assert!(f.check("She go").await.is_ok());
    }

    #[tokio::test]
    async fn not_configured_sends_no_request() {
        let s = server(Duration::ZERO).await;
        let f = fixture("", true);
        assert_eq!(f.check("She go").await, Err(AppError::NotConfigured));
        assert!(s.received_requests().await.unwrap().is_empty());
        assert!(!f.panel.request_running.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn text_over_4000_characters_is_not_sent() {
        let s = server(Duration::ZERO).await;
        let f = fixture(&s.uri(), true);
        assert_eq!(f.check(&"a".repeat(4001)).await, Err(AppError::TooLong));
        assert!(s.received_requests().await.unwrap().is_empty());
        // Exactly 4000 characters (counted as characters, not bytes) goes through.
        assert!(f.check(&"ọ".repeat(4000)).await.is_ok());
    }

    #[tokio::test]
    async fn request_running_is_set_during_the_request_and_cleared_after() {
        let s = server(Duration::from_millis(150)).await;
        let f = fixture(&s.uri(), true);
        let (result, during) = tokio::join!(f.check("She go"), async {
            tokio::time::sleep(Duration::from_millis(50)).await;
            f.panel.request_running.load(Ordering::SeqCst)
        });
        assert!(result.is_ok());
        assert!(during, "the panel must stay open while the request runs");
        assert!(!f.panel.request_running.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn cancel_aborts_the_request_and_clears_the_flag() {
        let s = server(Duration::from_secs(5)).await;
        let f = fixture(&s.uri(), true);
        let (result, _) = tokio::join!(f.check("She go"), async {
            tokio::time::sleep(Duration::from_millis(50)).await;
            f.panel.cancel_request();
        });
        assert_eq!(result, Err(AppError::Cancelled));
        assert!(!f.panel.request_running.load(Ordering::SeqCst));
        assert_eq!(f.rows(), 0);
    }

    #[tokio::test]
    async fn a_new_request_aborts_the_old_one_and_keeps_the_flag() {
        let s = server(Duration::from_millis(200)).await;
        let f = fixture(&s.uri(), true);
        let (first, second, flag_after_first_ended) = tokio::join!(
            f.check("one"),
            async {
                tokio::time::sleep(Duration::from_millis(50)).await;
                f.check("two").await
            },
            async {
                // The first request was aborted at 50 ms; the second runs until 250 ms.
                tokio::time::sleep(Duration::from_millis(120)).await;
                f.panel.request_running.load(Ordering::SeqCst)
            },
        );
        assert_eq!(first, Err(AppError::Cancelled));
        assert!(second.is_ok());
        assert!(flag_after_first_ended, "the old request ending must not clear the new request's flag");
    }
}
