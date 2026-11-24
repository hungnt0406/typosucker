//! Global hotkey, `--check`, and opening the panel (FR-003, FR-010, FR-013, FR-020).

use crate::capture::{capture_system, detect_platform, Platform};
use crate::panel_place::{place, Rect};
use crate::settings::SettingsStore;
use crate::types::{AppError, Captured};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tokio_util::sync::CancellationToken;

/// True when the command line asks for a check (`typosucker --check`).
pub fn wants_check(argv: &[String]) -> bool {
    argv.iter().any(|a| a == "--check")
}

/// What `register_with` needs from the shortcut plugin; a fake in tests.
pub trait Registrar {
    fn register(&self, accel: &str) -> Result<(), String>;
    fn unregister(&self, accel: &str) -> Result<(), String>;
}

/// The accelerator that is registered now.
#[derive(Default)]
pub struct HotkeyState(pub Mutex<Option<String>>);

/// The last capture, for the panel to read when it opens, and the flag that
/// keeps the panel open on blur while a request runs (set by `check_text`).
#[derive(Default)]
pub struct PanelState {
    pub captured: Mutex<Option<Captured>>,
    pub request_running: AtomicBool,
    /// Where the panel was when it was last hidden; in memory only (FR-008).
    pub geometry: Mutex<Option<Rect>>,
    /// The running check: its id and the token that aborts it.
    request: Mutex<Option<(u64, CancellationToken)>>,
    last_request_id: AtomicU64,
}

impl PanelState {
    /// Starts a request: aborts the one still running and sets `request_running`.
    pub fn begin_request(&self) -> (u64, CancellationToken) {
        let id = self.last_request_id.fetch_add(1, Ordering::SeqCst) + 1;
        let token = CancellationToken::new();
        if let Some((_, old)) = self.request.lock().unwrap().replace((id, token.clone())) {
            old.cancel();
        }
        self.request_running.store(true, Ordering::SeqCst);
        (id, token)
    }

    /// Ends request `id`. A newer request that took over keeps the flag set.
    pub fn end_request(&self, id: u64) {
        let mut slot = self.request.lock().unwrap();
        if slot.as_ref().is_some_and(|(current, _)| *current == id) {
            *slot = None;
            self.request_running.store(false, Ordering::SeqCst);
        }
    }

    /// Aborts the running request, if any (the panel's Cancel button).
    pub fn cancel_request(&self) {
        if let Some((_, token)) = self.request.lock().unwrap().as_ref() {
            token.cancel();
        }
    }
}

/// Registers `accel`; the old one is unregistered only after that worked.
/// Wayland has no global hotkeys (FR-013): nothing is registered there.
pub fn register_with(
    reg: &dyn Registrar,
    platform: Platform,
    current: &Mutex<Option<String>>,
    accel: &str,
) -> Result<(), AppError> {
    if platform == Platform::LinuxWayland {
        return Ok(());
    }
    let mut current = current.lock().unwrap();
    if current.as_deref() == Some(accel) {
        return Ok(());
    }
    reg.register(accel).map_err(AppError::Hotkey)?;
    if let Some(old) = current.replace(accel.to_string()) {
        if let Err(e) = reg.unregister(&old) {
            eprintln!("cannot unregister the old hotkey {old}: {e}");
        }
    }
    Ok(())
}

struct PluginRegistrar<'a>(&'a AppHandle);

impl Registrar for PluginRegistrar<'_> {
    fn register(&self, accel: &str) -> Result<(), String> {
        self.0
            .global_shortcut()
            .on_shortcut(accel, |app, _shortcut, event| {
                if event.state == ShortcutState::Pressed {
                    trigger_check(app);
                }
            })
            .map_err(|e| e.to_string())
    }
    fn unregister(&self, accel: &str) -> Result<(), String> {
        self.0.global_shortcut().unregister(accel).map_err(|e| e.to_string())
    }
}

/// Registers the hotkey for `trigger_check`; on failure the old one stays.
pub fn register_hotkey(app: &AppHandle, accel: &str) -> Result<(), AppError> {
    register_with(&PluginRegistrar(app), detect_platform(), &app.state::<HotkeyState>().0, accel)
}

/// What `run_check` needs from the app: state, windows and events.
pub trait Ui {
    fn store_capture(&self, c: &Captured);
    fn show_settings_not_configured(&self);
    fn show_panel(&self);
    fn emit_open(&self, c: &Captured);
    fn emit_notice(&self, e: &AppError);
}

/// One check: capture, remember it, then open settings or the panel. A failed
/// capture still opens the panel, with an empty box and a notice.
pub fn run_check(ui: &dyn Ui, configured: bool, capture: impl FnOnce() -> Result<Captured, AppError>) {
    let (captured, notice) = match capture() {
        Ok(c) => (c, None),
        Err(e) => {
            let empty = Captured { text: String::new(), from_selection: false, source_app: None, replace_allowed: false, too_long: false };
            (empty, Some(e))
        }
    };
    ui.store_capture(&captured);
    if !configured {
        ui.show_settings_not_configured();
        return;
    }
    ui.show_panel();
    ui.emit_open(&captured);
    if let Some(e) = notice {
        ui.emit_notice(&e);
    }
}

/// Hides the panel after remembering its rectangle (in memory only, FR-006).
/// A rectangle the window system will not report is not remembered, and a
/// panel that is already hidden keeps what was remembered.
pub fn hide_panel_window(w: &tauri::WebviewWindow) {
    if let Ok(false) = w.is_visible() {
        return;
    }
    let rect = match (w.outer_position(), w.outer_size()) {
        (Ok(p), Ok(s)) => Some(Rect { x: p.x, y: p.y, w: s.width, h: s.height }),
        _ => None,
    };
    *w.app_handle().state::<PanelState>().geometry.lock().unwrap() = rect;
    let _ = w.hide();
}

fn monitor_rect(m: &tauri::Monitor) -> (Rect, f64) {
    (Rect { x: m.position().x, y: m.position().y, w: m.size().width, h: m.size().height }, m.scale_factor())
}

pub(crate) struct TauriUi<'a>(pub &'a AppHandle);

impl Ui for TauriUi<'_> {
    fn store_capture(&self, c: &Captured) {
        *self.0.state::<PanelState>().captured.lock().unwrap() = Some(c.clone());
    }

    fn show_settings_not_configured(&self) {
        crate::show_settings(self.0, true);
    }

    fn show_panel(&self) {
        let Some(w) = self.0.get_webview_window("panel") else { return };
        // The monitor under the mouse, else the primary one.
        let monitor = self
            .0
            .cursor_position()
            .ok()
            .and_then(|p| self.0.monitor_from_point(p.x, p.y).ok().flatten())
            .or_else(|| self.0.primary_monitor().ok().flatten());
        let monitors: Vec<_> = self.0.available_monitors().unwrap_or_default().iter().map(monitor_rect).collect();
        let fallback = monitor.as_ref().map(monitor_rect).or_else(|| monitors.first().copied());
        // No monitor to place on: just show, as before.
        if let Some(fallback) = fallback {
            let remembered = *self.0.state::<PanelState>().geometry.lock().unwrap();
            let r = place(remembered, &monitors, fallback);
            let _ = w.set_size(tauri::PhysicalSize::new(r.w, r.h));
            let _ = w.set_position(tauri::PhysicalPosition::new(r.x, r.y));
        }
        let _ = w.show();
        let _ = w.set_focus();
    }

    fn emit_open(&self, c: &Captured) {
        let _ = self.0.emit_to("panel", "panel:open", c);
    }

    fn emit_notice(&self, e: &AppError) {
        let _ = self.0.emit_to("panel", "panel:notice", e);
    }
}

/// True while a check is capturing or opening the panel, or a Replace is
/// pasting: all of them use the clipboard.
pub(crate) static CHECK_IN_FLIGHT: AtomicBool = AtomicBool::new(false);

/// Runs `f` unless another `run_exclusive` on `gate` is still running; then
/// it returns `None` and does nothing. Two captures at once would read each
/// other's clipboard restore as the selection.
pub(crate) fn run_exclusive<T>(gate: &AtomicBool, f: impl FnOnce() -> T) -> Option<T> {
    if gate.swap(true, Ordering::AcqRel) {
        return None;
    }
    // Opens the gate again even if `f` panics.
    struct Open<'a>(&'a AtomicBool);
    impl Drop for Open<'_> {
        fn drop(&mut self) {
            self.0.store(false, Ordering::Release);
        }
    }
    let _open = Open(gate);
    Some(f())
}

/// The one entry point for the hotkey, the tray `check` item and `--check`.
/// Capture can wait up to 300 ms, so it runs off the caller's thread. A
/// trigger that arrives while a check is running is dropped.
pub fn trigger_check(app: &AppHandle) {
    eprintln!("trigger_check");
    let app = app.clone();
    std::thread::spawn(move || {
        let ran = run_exclusive(&CHECK_IN_FLIGHT, || {
            let configured = app.state::<SettingsStore>().is_configured();
            run_check(&TauriUi(&app), configured, capture_system);
        });
        if ran.is_none() {
            eprintln!("trigger_check dropped: a check is already running");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::{capture, ClipSnapshot, Clipboard, Desktop, Keys, Selection};
    use crate::types::SourceApp;
    use std::cell::RefCell;
    use std::sync::mpsc;
    use std::time::Duration;

    fn argv(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn wants_check_looks_for_the_flag() {
        assert!(wants_check(&argv(&["typosucker", "--check"])));
        assert!(!wants_check(&argv(&["typosucker"])));
        assert!(!wants_check(&argv(&["typosucker", "--checks", "check"])));
        assert!(!wants_check(&[]));
    }

    #[derive(Default)]
    struct FakeReg {
        log: RefCell<Vec<String>>,
        fail: Vec<&'static str>,
    }

    impl Registrar for FakeReg {
        fn register(&self, accel: &str) -> Result<(), String> {
            self.log.borrow_mut().push(format!("register {accel}"));
            if self.fail.contains(&accel) {
                Err(format!("{accel} is taken"))
            } else {
                Ok(())
            }
        }
        fn unregister(&self, accel: &str) -> Result<(), String> {
            self.log.borrow_mut().push(format!("unregister {accel}"));
            Ok(())
        }
    }

    fn current(accel: Option<&str>) -> Mutex<Option<String>> {
        Mutex::new(accel.map(String::from))
    }

    #[test]
    fn new_hotkey_registers_then_the_old_one_is_unregistered() {
        let reg = FakeReg::default();
        let cur = current(Some("Control+Alt+G"));
        register_with(&reg, Platform::LinuxX11, &cur, "Control+Shift+K").unwrap();
        assert_eq!(*reg.log.borrow(), ["register Control+Shift+K", "unregister Control+Alt+G"]);
        assert_eq!(cur.lock().unwrap().as_deref(), Some("Control+Shift+K"));
    }

    #[test]
    fn first_hotkey_has_no_old_one_to_unregister() {
        let reg = FakeReg::default();
        let cur = current(None);
        register_with(&reg, Platform::MacOs, &cur, "Alt+Command+G").unwrap();
        assert_eq!(*reg.log.borrow(), ["register Alt+Command+G"]);
    }

    #[test]
    fn failed_hotkey_keeps_the_old_one() {
        let reg = FakeReg { fail: vec!["Control+Shift+K"], ..FakeReg::default() };
        let cur = current(Some("Control+Alt+G"));
        let err = register_with(&reg, Platform::LinuxX11, &cur, "Control+Shift+K").unwrap_err();
        assert_eq!(err, AppError::Hotkey("Control+Shift+K is taken".into()));
        assert_eq!(*reg.log.borrow(), ["register Control+Shift+K"], "the old hotkey is not touched");
        assert_eq!(cur.lock().unwrap().as_deref(), Some("Control+Alt+G"));
    }

    #[test]
    fn the_hotkey_that_is_already_registered_is_left_alone() {
        let reg = FakeReg::default();
        let cur = current(Some("Control+Alt+G"));
        register_with(&reg, Platform::LinuxX11, &cur, "Control+Alt+G").unwrap();
        assert!(reg.log.borrow().is_empty());
    }

    #[test]
    fn wayland_registers_nothing() {
        let reg = FakeReg::default();
        let cur = current(None);
        register_with(&reg, Platform::LinuxWayland, &cur, "Control+Alt+G").unwrap();
        assert!(reg.log.borrow().is_empty());
        assert_eq!(*cur.lock().unwrap(), None);
    }

    #[derive(Default)]
    struct FakeUi {
        log: RefCell<Vec<String>>,
    }

    impl Ui for FakeUi {
        fn store_capture(&self, c: &Captured) {
            self.log.borrow_mut().push(format!("store {:?}", c.text));
        }
        fn show_settings_not_configured(&self) {
            self.log.borrow_mut().push("settings".into());
        }
        fn show_panel(&self) {
            self.log.borrow_mut().push("panel".into());
        }
        fn emit_open(&self, c: &Captured) {
            self.log.borrow_mut().push(format!("open {:?}", c.text));
        }
        fn emit_notice(&self, e: &AppError) {
            self.log.borrow_mut().push(format!("notice {}", e.kind()));
        }
    }

    fn captured(text: &str) -> Captured {
        Captured { text: text.into(), from_selection: !text.is_empty(), source_app: None, replace_allowed: false, too_long: false }
    }

    #[test]
    fn not_configured_shows_settings_and_not_the_panel() {
        let ui = FakeUi::default();
        run_check(&ui, false, || Ok(captured("She go")));
        assert_eq!(*ui.log.borrow(), ["store \"She go\"", "settings"]);
    }

    #[test]
    fn configured_shows_the_panel_then_sends_the_text() {
        let ui = FakeUi::default();
        run_check(&ui, true, || Ok(captured("She go")));
        assert_eq!(*ui.log.borrow(), ["store \"She go\"", "panel", "open \"She go\""]);
    }

    #[test]
    fn accessibility_error_opens_an_empty_panel_with_a_notice() {
        let ui = FakeUi::default();
        run_check(&ui, true, || Err(AppError::Accessibility));
        assert_eq!(*ui.log.borrow(), ["store \"\"", "panel", "open \"\"", "notice Accessibility"]);
    }

    #[test]
    fn capture_runs_before_anything_is_shown() {
        let ui = FakeUi::default();
        run_check(&ui, true, || {
            assert!(ui.log.borrow().is_empty(), "nothing is shown or stored before the capture");
            Ok(captured("x"))
        });
    }

    /// Fake macOS clipboard: text plus a change count, like NSPasteboard.
    struct Clip(Mutex<(String, u64)>);

    impl Clip {
        fn text(&self) -> String {
            self.0.lock().unwrap().0.clone()
        }
    }

    impl Clipboard for Clip {
        fn snapshot(&self) -> ClipSnapshot {
            ClipSnapshot { items: vec![vec![("text".into(), self.text().into_bytes())]] }
        }
        fn restore(&self, s: &ClipSnapshot) {
            let mut st = self.0.lock().unwrap();
            st.0 = String::from_utf8(s.items[0][0].1.clone()).unwrap();
            st.1 += 1;
        }
        fn change_count(&self) -> u64 {
            self.0.lock().unwrap().1
        }
        fn read_text(&self) -> Option<String> {
            Some(self.text())
        }
        fn write_text(&self, _t: &str) {}
    }

    /// Cmd+C puts "S" on the clipboard. The first call then pauses until
    /// released, so a second trigger arrives in the middle of that capture.
    struct PausingKeys<'a> {
        clip: &'a Clip,
        paused: Mutex<mpsc::Sender<()>>,
        release: Mutex<mpsc::Receiver<()>>,
        first: AtomicBool,
    }

    impl Keys for PausingKeys<'_> {
        fn copy(&self) -> Result<(), AppError> {
            let mut st = self.clip.0.lock().unwrap();
            st.0 = "S".into();
            st.1 += 1;
            drop(st);
            if !self.first.swap(true, Ordering::SeqCst) {
                self.paused.lock().unwrap().send(()).unwrap();
                self.release.lock().unwrap().recv().unwrap();
            }
            Ok(())
        }
        fn paste(&self) -> Result<(), AppError> {
            Ok(())
        }
    }

    struct Desk;

    impl Desktop for Desk {
        fn frontmost(&self) -> Option<SourceApp> {
            None
        }
        fn primary_selection(&self) -> Option<Selection> {
            None
        }
        fn accessibility_trusted(&self) -> bool {
            true
        }
        fn focus(&self, _app: &SourceApp) -> Result<(), AppError> {
            Ok(())
        }
    }

    #[test]
    fn a_trigger_during_a_capture_cannot_corrupt_the_clipboard() {
        let clip = Clip(Mutex::new(("A".into(), 7)));
        let (paused_tx, paused_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let keys = PausingKeys {
            clip: &clip,
            paused: Mutex::new(paused_tx),
            release: Mutex::new(release_rx),
            first: AtomicBool::new(false),
        };
        let gate = AtomicBool::new(false);
        let capture_once = || capture(Platform::MacOs, &clip, &keys, &Desk, Duration::from_millis(500));

        let (first, second) = std::thread::scope(|s| {
            let first = s.spawn(|| run_exclusive(&gate, capture_once));
            // Capture 1 has copied "S" and has not restored "A" yet.
            paused_rx.recv().unwrap();
            let second = run_exclusive(&gate, capture_once);
            release_tx.send(()).unwrap();
            (first.join().unwrap(), second)
        });

        assert!(second.is_none(), "the overlapping capture must not run");
        assert_eq!(first.unwrap().unwrap().text, "S", "capture 1 reads the selection");
        assert_eq!(clip.text(), "A", "the original clipboard survives");
    }

    #[test]
    fn a_new_trigger_runs_after_the_last_one_finished_even_if_it_panicked() {
        let gate = AtomicBool::new(false);
        assert_eq!(run_exclusive(&gate, || 1), Some(1));
        assert_eq!(run_exclusive(&gate, || 2), Some(2));
        let _ = std::panic::catch_unwind(|| run_exclusive(&gate, || panic!("capture failed")));
        assert_eq!(run_exclusive(&gate, || 3), Some(3));
    }

}
