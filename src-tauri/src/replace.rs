//! Replace: paste a version into the source app, then put the clipboard back
//! (FR-032).

use crate::capture::{ClipSnapshot, Clipboard, Desktop, Keys};
use crate::types::{AppError, Captured};
use std::time::Duration;
use tauri::AppHandle;
use tauri_plugin_clipboard_manager::ClipboardExt;

/// FR-032: how long to wait after the paste before the clipboard is restored,
/// so the source app has read it.
pub const PASTE_WAIT: Duration = Duration::from_millis(300);

/// What `replace` needs from the app's windows.
pub trait PanelUi {
    fn hide_panel(&self);
}

/// What a text-only clipboard offers (the Tauri clipboard plugin on Linux).
/// `text` is `None` when the clipboard is empty or holds something that is
/// not text.
pub trait TextBackend: Send + Sync {
    fn text(&self) -> Option<String>;
    fn put_text(&self, t: &str);
    fn clear_text(&self);
}

impl TextBackend for AppHandle {
    fn text(&self) -> Option<String> {
        self.clipboard().read_text().ok()
    }
    fn put_text(&self, t: &str) {
        if let Err(e) = self.clipboard().write_text(t) {
            eprintln!("cannot write the clipboard: {e}");
        }
    }
    fn clear_text(&self) {
        if let Err(e) = self.clipboard().clear() {
            eprintln!("cannot clear the clipboard: {e}");
        }
    }
}

/// The CLIPBOARD through a text-only backend, the Tauri clipboard plugin by
/// default. A Linux Replace restores the saved text; when the clipboard held
/// no text (empty, an image, other formats) it clears the clipboard instead,
/// so the version does not stay on it. Non-text formats are lost (FR-032).
/// macOS uses `MacClipboard`, which keeps every item and type.
pub struct PluginClipboard<B: TextBackend = AppHandle>(pub B);

const TEXT_TYPE: &str = "text/plain";

impl<B: TextBackend> Clipboard for PluginClipboard<B> {
    /// Records the text, or an empty snapshot when the clipboard held none.
    fn snapshot(&self) -> ClipSnapshot {
        match self.read_text().filter(|t| !t.is_empty()) {
            Some(t) => ClipSnapshot { items: vec![vec![(TEXT_TYPE.into(), t.into_bytes())]] },
            None => ClipSnapshot::default(),
        }
    }
    fn restore(&self, s: &ClipSnapshot) {
        let text = s.items.iter().flatten().find(|(t, _)| t == TEXT_TYPE);
        match text {
            Some((_, bytes)) => self.write_text(&String::from_utf8_lossy(bytes)),
            None => self.0.clear_text(),
        }
    }
    /// Unused: Linux never waits for a clipboard change.
    fn change_count(&self) -> u64 {
        0
    }
    fn read_text(&self) -> Option<String> {
        self.0.text()
    }
    fn write_text(&self, t: &str) {
        self.0.put_text(t);
    }
}

/// Replaces the selection the panel was opened with by `text`.
///
/// Order: snapshot, write, hide the panel, focus the source app, paste, wait,
/// restore. When the source app cannot be focused nothing is pasted and the
/// clipboard is not restored, so the owner can paste the text by hand.
pub fn replace(
    text: &str,
    cap: &Captured,
    clip: &dyn Clipboard,
    keys: &dyn Keys,
    desk: &dyn Desktop,
    ui: &dyn PanelUi,
    wait: Duration,
) -> Result<(), AppError> {
    let not_allowed = || AppError::Other("replace not allowed".into());
    if !cap.replace_allowed {
        return Err(not_allowed());
    }
    let app = cap.source_app.as_ref().ok_or_else(not_allowed)?;

    let saved = clip.snapshot();
    clip.write_text(text);
    ui.hide_panel();
    desk.focus(app).map_err(|_| AppError::PasteFailed)?;
    keys.paste();
    std::thread::sleep(wait);
    clip.restore(&saved);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::Selection;
    use crate::types::SourceApp;
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    /// One log shared by every fake: what was called, in order, and when.
    type Log = Arc<Mutex<Vec<(String, Instant)>>>;

    fn note(log: &Log, what: impl Into<String>) {
        log.lock().unwrap().push((what.into(), Instant::now()));
    }

    fn calls(log: &Log) -> Vec<String> {
        log.lock().unwrap().iter().map(|(c, _)| c.clone()).collect()
    }

    fn original() -> ClipSnapshot {
        ClipSnapshot { items: vec![vec![("public.utf8-plain-text".into(), b"what I copied before".to_vec())]] }
    }

    struct Fake {
        log: Log,
        focus_fails: bool,
    }

    impl Clipboard for Fake {
        fn snapshot(&self) -> ClipSnapshot {
            note(&self.log, "snapshot");
            original()
        }
        fn restore(&self, s: &ClipSnapshot) {
            note(&self.log, "restore");
            assert_eq!(s, &original(), "the original snapshot is what comes back");
        }
        fn change_count(&self) -> u64 {
            0
        }
        fn read_text(&self) -> Option<String> {
            None
        }
        fn write_text(&self, t: &str) {
            note(&self.log, format!("write {t}"));
        }
    }

    impl Keys for Fake {
        fn copy(&self) {
            note(&self.log, "copy");
        }
        fn paste(&self) {
            note(&self.log, "paste");
        }
    }

    impl Desktop for Fake {
        fn frontmost(&self) -> Option<SourceApp> {
            None
        }
        fn primary_selection(&self) -> Option<Selection> {
            None
        }
        fn accessibility_trusted(&self) -> bool {
            true
        }
        fn focus(&self, app: &SourceApp) -> Result<(), AppError> {
            note(&self.log, format!("focus {}", app.id));
            if self.focus_fails {
                Err(AppError::PasteFailed)
            } else {
                Ok(())
            }
        }
    }

    impl PanelUi for Fake {
        fn hide_panel(&self) {
            note(&self.log, "hide");
        }
    }

    fn captured(replace_allowed: bool) -> Captured {
        Captured {
            text: "She go".into(),
            from_selection: true,
            source_app: Some(SourceApp { id: "com.apple.TextEdit".into(), name: "TextEdit".into(), is_terminal: false, handle: Some(1) }),
            replace_allowed,
            too_long: false,
        }
    }

    fn run(cap: &Captured, focus_fails: bool, wait: Duration) -> (Result<(), AppError>, Log) {
        let log: Log = Arc::default();
        let fake = Fake { log: log.clone(), focus_fails };
        (replace("She went", cap, &fake, &fake, &fake, &fake, wait), log)
    }

    #[test]
    fn calls_run_in_order_and_the_original_clipboard_comes_back() {
        let (result, log) = run(&captured(true), false, Duration::from_millis(40));
        assert_eq!(result, Ok(()));
        assert_eq!(calls(&log), ["snapshot", "write She went", "hide", "focus com.apple.TextEdit", "paste", "restore"]);
    }

    #[test]
    fn the_clipboard_is_restored_only_after_the_wait() {
        let wait = Duration::from_millis(60);
        let (_, log) = run(&captured(true), false, wait);
        let log = log.lock().unwrap();
        let at = |name: &str| log.iter().find(|(c, _)| c == name).unwrap().1;
        assert!(at("restore").duration_since(at("paste")) >= wait);
    }

    #[test]
    fn refused_without_replace_allowed_and_nothing_is_touched() {
        // A terminal or Wayland capture has replace_allowed = false (see capture).
        let (result, log) = run(&captured(false), false, Duration::ZERO);
        assert_eq!(result, Err(AppError::Other("replace not allowed".into())));
        assert!(calls(&log).is_empty(), "{:?}", calls(&log));
    }

    #[test]
    fn refused_without_a_source_app() {
        let cap = Captured { source_app: None, ..captured(true) };
        let (result, log) = run(&cap, false, Duration::ZERO);
        assert_eq!(result, Err(AppError::Other("replace not allowed".into())));
        assert!(calls(&log).is_empty());
    }

    #[test]
    fn failed_focus_pastes_nothing_and_leaves_the_text_on_the_clipboard() {
        let (result, log) = run(&captured(true), true, Duration::ZERO);
        assert_eq!(result, Err(AppError::PasteFailed));
        assert_eq!(calls(&log), ["snapshot", "write She went", "hide", "focus com.apple.TextEdit"]);
    }

    /// Records the thread each call arrives on, for the main-thread boundary.
    struct ThreadKeys {
        log: Log,
    }

    impl Keys for ThreadKeys {
        fn copy(&self) {}
        fn paste(&self) {
            note(&self.log, format!("paste on {}", std::thread::current().name().unwrap_or("?")));
        }
    }

    /// The key call crosses to the main thread (macOS: enigo aborts the
    /// process anywhere else), while the rest of the sequence, the wait
    /// included, stays on the worker, in the same order.
    #[test]
    fn paste_runs_on_the_main_thread_and_everything_else_stays_on_the_worker() {
        use crate::capture::main_thread::fake::{ScopedThread, FAKE_MAIN};
        use crate::capture::OnMain;

        let log: Log = Arc::default();
        let fake = Fake { log: log.clone(), focus_fails: false };
        let keys = OnMain(ThreadKeys { log: log.clone() }, ScopedThread);
        let wait = Duration::from_millis(60);
        let worker = std::thread::Builder::new().name("worker".into());
        let result = {
            let (cap, fake, keys) = (captured(true), &fake, &keys);
            std::thread::scope(|s| {
                worker.spawn_scoped(s, move || replace("She went", &cap, fake, keys, fake, fake, wait)).unwrap().join().unwrap()
            })
        };
        assert_eq!(result, Ok(()));
        assert_eq!(
            calls(&log),
            ["snapshot", "write She went", "hide", "focus com.apple.TextEdit", format!("paste on {FAKE_MAIN}").as_str(), "restore"]
        );
        let log = log.lock().unwrap();
        let at = |name: &str| log.iter().find(|(c, _)| c.starts_with(name)).unwrap().1;
        assert!(at("restore").duration_since(at("paste")) >= wait, "the wait still runs between paste and restore");
    }

    /// A text-only clipboard backend, like the Tauri plugin: it holds text or
    /// nothing (an empty or non-text clipboard reads as `None`).
    struct TextOnly {
        log: Log,
        held: Option<String>,
    }

    impl TextBackend for TextOnly {
        fn text(&self) -> Option<String> {
            self.held.clone()
        }
        fn put_text(&self, t: &str) {
            note(&self.log, format!("write {t}"));
        }
        fn clear_text(&self) {
            note(&self.log, "clear");
        }
    }

    /// Runs `replace` over the text-only backend holding `held`.
    fn run_text_only(held: Option<&str>, focus_fails: bool) -> (Result<(), AppError>, Log) {
        let log: Log = Arc::default();
        let clip = PluginClipboard(TextOnly { log: log.clone(), held: held.map(Into::into) });
        let fake = Fake { log: log.clone(), focus_fails };
        (replace("She went", &captured(true), &clip, &fake, &fake, &fake, Duration::ZERO), log)
    }

    #[test]
    fn linux_restore_writes_the_saved_text_back() {
        let (result, log) = run_text_only(Some("what I copied before"), false);
        assert_eq!(result, Ok(()));
        assert_eq!(
            calls(&log),
            ["write She went", "hide", "focus com.apple.TextEdit", "paste", "write what I copied before"]
        );
    }

    #[test]
    fn linux_restore_clears_when_the_clipboard_held_no_text() {
        let (result, log) = run_text_only(None, false);
        assert_eq!(result, Ok(()));
        assert_eq!(calls(&log), ["write She went", "hide", "focus com.apple.TextEdit", "paste", "clear"]);
    }

    #[test]
    fn linux_failed_focus_neither_restores_nor_clears() {
        for held in [Some("what I copied before"), None] {
            let (result, log) = run_text_only(held, true);
            assert_eq!(result, Err(AppError::PasteFailed));
            assert_eq!(calls(&log), ["write She went", "hide", "focus com.apple.TextEdit"]);
        }
    }
}
