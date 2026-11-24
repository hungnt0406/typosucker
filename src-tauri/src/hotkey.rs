//! Global hotkey, `--check`, and opening the panel (FR-003, FR-010, FR-013, FR-020).

use crate::capture::{capture_system, detect_platform, Platform};
use crate::settings::SettingsStore;
use crate::types::{AppError, Captured};
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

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

/// Top-left of a window of `win` size centred on a monitor; a window bigger
/// than the monitor starts at the monitor's top-left corner.
pub fn centered(mon_pos: (i32, i32), mon_size: (u32, u32), win: (u32, u32)) -> (i32, i32) {
    let offset = |mon: u32, win: u32| (mon.saturating_sub(win) / 2) as i32;
    (mon_pos.0 + offset(mon_size.0, win.0), mon_pos.1 + offset(mon_size.1, win.1))
}

struct TauriUi<'a>(&'a AppHandle);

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
        if let (Some(m), Ok(size)) = (monitor, w.outer_size()) {
            let (x, y) = centered((m.position().x, m.position().y), (m.size().width, m.size().height), (size.width, size.height));
            let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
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

/// The one entry point for the hotkey, the tray `check` item and `--check`.
/// Capture can wait up to 300 ms, so it runs off the caller's thread.
pub fn trigger_check(app: &AppHandle) {
    eprintln!("trigger_check");
    let app = app.clone();
    std::thread::spawn(move || {
        let configured = app.state::<SettingsStore>().is_configured();
        run_check(&TauriUi(&app), configured, capture_system);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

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

    #[test]
    fn window_is_centred_on_the_monitor() {
        assert_eq!(centered((0, 0), (1920, 1080), (640, 720)), (640, 180));
        // A second monitor to the left has a negative origin.
        assert_eq!(centered((-1440, 0), (1440, 900), (640, 720)), (-1040, 90));
        // A window bigger than the monitor starts at its top-left corner.
        assert_eq!(centered((100, 50), (500, 500), (640, 720)), (100, 50));
    }
}
