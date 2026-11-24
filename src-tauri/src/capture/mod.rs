//! Text capture and source app detection (FR-011, FR-012, FR-014, FR-015, FR-031).
//!
//! `capture` is pure logic over three small traits, so every rule is tested
//! with fakes. The real implementations live in the platform files, compiled
//! only on their OS.

#[cfg(target_os = "linux")]
mod linux_wayland;
#[cfg(target_os = "linux")]
mod linux_x11;
#[cfg(target_os = "macos")]
mod macos;
pub mod terminals;

use crate::types::{AppError, Captured, SourceApp};
use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use std::time::Duration;
use terminals::is_terminal;

#[cfg(target_os = "linux")]
pub use linux_wayland::WaylandDesktop;
#[cfg(target_os = "linux")]
pub use linux_x11::X11Desktop;
#[cfg(target_os = "macos")]
pub use macos::{MacClipboard, MacDesktop};

/// FR-011: how long to wait for the clipboard to change after Cmd+C.
pub const CAPTURE_WAIT: Duration = Duration::from_millis(300);
/// FR-015: longest text that is sent, counted in characters after trimming.
pub const MAX_CHARS: usize = 4000;
/// FR-015: safety cap for reading a Linux selection (1 MB).
pub const MAX_SELECTION_BYTES: usize = 1_048_576;

/// A PRIMARY selection read in full. `TooLarge` holds the first
/// `MAX_SELECTION_BYTES` (cut on a UTF-8 char boundary) of a bigger selection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Selection {
    Text(String),
    TooLarge(String),
}

/// Turns the bytes of a selection into a `Selection`: lossy UTF-8, and
/// `TooLarge` (cut on a char boundary, at most `max_bytes`) when `too_large`.
fn selection_from(mut bytes: Vec<u8>, too_large: bool, max_bytes: usize) -> Selection {
    if !too_large {
        return Selection::Text(String::from_utf8_lossy(&bytes).into_owned());
    }
    bytes.truncate(max_bytes);
    // The cut may split a character: drop the incomplete tail.
    if let Err(e) = std::str::from_utf8(&bytes) {
        if e.error_len().is_none() {
            bytes.truncate(e.valid_up_to());
        }
    }
    let mut s = String::from_utf8_lossy(&bytes).into_owned();
    // Lossy conversion can grow the text (3 bytes per bad byte).
    while s.len() > max_bytes {
        s.pop();
    }
    Selection::TooLarge(s)
}

/// All bytes of a selection read to the end, when `bytes` may hold one byte
/// more than `max_bytes` so that "too large" can be told apart.
pub fn selection_from_bytes(bytes: Vec<u8>, max_bytes: usize) -> Selection {
    let too_large = bytes.len() > max_bytes;
    selection_from(bytes, too_large, max_bytes)
}

/// X11 INCR reassembly: chunks are joined in order; a zero-length chunk ends
/// the transfer; reading stops as soon as more than `max_bytes` have arrived.
pub fn assemble_incr(chunks: impl IntoIterator<Item = Vec<u8>>, max_bytes: usize) -> Selection {
    let mut bytes = Vec::new();
    for chunk in chunks {
        if chunk.is_empty() {
            break;
        }
        bytes.extend_from_slice(&chunk);
        if bytes.len() > max_bytes {
            return selection_from(bytes, true, max_bytes);
        }
    }
    selection_from(bytes, false, max_bytes)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    MacOs,
    LinuxX11,
    LinuxWayland,
}

pub fn detect_platform() -> Platform {
    platform_from(cfg!(target_os = "macos"), |k| std::env::var(k).ok())
}

/// `detect_platform` with the OS and the environment injected.
pub fn platform_from(is_macos: bool, env: impl Fn(&str) -> Option<String>) -> Platform {
    if is_macos {
        return Platform::MacOs;
    }
    let wayland_display = env("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    let wayland_session = env("XDG_SESSION_TYPE").is_some_and(|v| v == "wayland");
    if wayland_display || wayland_session {
        Platform::LinuxWayland
    } else {
        Platform::LinuxX11
    }
}

/// Everything on the clipboard: items, each a list of (type, bytes).
/// Platform-neutral so the trait stays object-safe and fakes stay simple.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClipSnapshot {
    pub items: Vec<Vec<(String, Vec<u8>)>>,
}

pub trait Clipboard: Send + Sync {
    fn snapshot(&self) -> ClipSnapshot;
    fn restore(&self, s: &ClipSnapshot);
    fn change_count(&self) -> u64;
    fn read_text(&self) -> Option<String>;
    fn write_text(&self, t: &str);
}

pub trait Keys: Send + Sync {
    /// Cmd+C on macOS, Ctrl+C elsewhere.
    fn copy(&self);
    /// Cmd+V on macOS, Ctrl+V elsewhere.
    fn paste(&self);
}

pub trait Desktop: Send + Sync {
    fn frontmost(&self) -> Option<SourceApp>;
    fn primary_selection(&self) -> Option<Selection>;
    fn accessibility_trusted(&self) -> bool;
    fn focus(&self, app: &SourceApp) -> Result<(), AppError>;
}

/// Real key sender: Cmd on macOS, Ctrl on Linux X11 (via `enigo`). Linux
/// Wayland never sends keys (FR-012, FR-031).
pub struct EnigoKeys;

impl EnigoKeys {
    fn chord(letter: char) {
        let modifier = if cfg!(target_os = "macos") { Key::Meta } else { Key::Control };
        // We check the Accessibility permission ourselves (FR-033); the
        // default settings would pop up the system prompt instead.
        let settings = Settings { open_prompt_to_get_permissions: false, ..Settings::default() };
        let mut enigo = match Enigo::new(&settings) {
            Ok(e) => e,
            Err(e) => return eprintln!("cannot send keys: {e}"),
        };
        // Always release the modifier, even when a press failed.
        let pressed = enigo.key(modifier, Direction::Press);
        let clicked = pressed.and_then(|_| enigo.key(Key::Unicode(letter), Direction::Click));
        let _ = enigo.key(modifier, Direction::Release);
        if let Err(e) = clicked {
            eprintln!("cannot send keys: {e}");
        }
    }
}

impl Keys for EnigoKeys {
    fn copy(&self) {
        Self::chord('c');
    }
    fn paste(&self) {
        Self::chord('v');
    }
}

/// Linux has no real `Clipboard` yet: `capture` never touches it there, and
/// the X11 CLIPBOARD owner needed by Replace arrives with Task 8.
#[cfg(target_os = "linux")]
pub struct NoClipboard;

#[cfg(target_os = "linux")]
impl Clipboard for NoClipboard {
    fn snapshot(&self) -> ClipSnapshot {
        ClipSnapshot::default()
    }
    fn restore(&self, _s: &ClipSnapshot) {}
    fn change_count(&self) -> u64 {
        0
    }
    fn read_text(&self) -> Option<String> {
        None
    }
    fn write_text(&self, _t: &str) {}
}

/// Captures with the real implementations of this OS.
pub fn capture_system() -> Result<Captured, AppError> {
    let p = detect_platform();
    #[cfg(target_os = "macos")]
    return capture(p, &MacClipboard, &EnigoKeys, &MacDesktop, CAPTURE_WAIT);
    #[cfg(target_os = "linux")]
    {
        let desk: Box<dyn Desktop> =
            if p == Platform::LinuxWayland { Box::new(WaylandDesktop) } else { Box::new(X11Desktop) };
        capture(p, &NoClipboard, &EnigoKeys, &*desk, CAPTURE_WAIT)
    }
}

/// Reads the current selection. macOS sends Cmd+C and restores the clipboard
/// (FR-011); Linux reads PRIMARY and touches nothing else (FR-012).
pub fn capture(
    p: Platform,
    clip: &dyn Clipboard,
    keys: &dyn Keys,
    desk: &dyn Desktop,
    wait: Duration,
) -> Result<Captured, AppError> {
    // Remember the app first: the copy must not change what counts as source.
    let source_app = desk.frontmost().map(|mut a| {
        a.is_terminal = a.is_terminal || is_terminal(&a.id);
        a
    });

    let selection = match p {
        Platform::MacOs => {
            if !desk.accessibility_trusted() {
                return Err(AppError::Accessibility);
            }
            copy_selection(clip, keys, wait).map(Selection::Text)
        }
        Platform::LinuxX11 | Platform::LinuxWayland => desk.primary_selection(),
    };

    // A selection over the safety cap is never "no selection" (FR-015), even
    // when the part we kept is blank.
    let (raw, too_large) = match selection {
        Some(Selection::Text(t)) => (t, false),
        Some(Selection::TooLarge(t)) => (t, true),
        None => (String::new(), false),
    };
    let text = raw.trim().to_string();
    let from_selection = too_large || !text.is_empty();
    let too_long = too_large || text.chars().count() > MAX_CHARS;
    // Not for a cut selection: the rest of it is not shown, so a paste would lose it.
    let replace_allowed = matches!(p, Platform::MacOs | Platform::LinuxX11)
        && from_selection
        && !too_large
        && source_app.as_ref().is_some_and(|a| !a.is_terminal);
    Ok(Captured { text, from_selection, source_app, replace_allowed, too_long })
}

/// Cmd+C, wait for the clipboard to change, read it, put the old clipboard
/// back. If it never changes there is no selection and nothing was touched.
fn copy_selection(clip: &dyn Clipboard, keys: &dyn Keys, wait: Duration) -> Option<String> {
    const POLL: Duration = Duration::from_millis(10);
    let saved = clip.snapshot();
    let before = clip.change_count();
    keys.copy();

    let start = std::time::Instant::now();
    while clip.change_count() == before {
        if start.elapsed() >= wait {
            return None;
        }
        std::thread::sleep(POLL);
    }
    let text = clip.read_text();
    clip.restore(&saved);
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    const WAIT: Duration = Duration::from_millis(40);

    /// One shared log so tests can assert what was (not) called, and in what order.
    type Log = Arc<Mutex<Vec<String>>>;

    struct FakeClip {
        log: Log,
        state: Mutex<(String, u64)>, // text, change count
        snapshot: ClipSnapshot,
    }

    impl FakeClip {
        fn new(log: &Log, text: &str) -> Arc<Self> {
            Arc::new(FakeClip {
                log: log.clone(),
                state: Mutex::new((text.to_string(), 7)),
                snapshot: ClipSnapshot { items: vec![vec![("public.utf8-plain-text".into(), text.as_bytes().to_vec())]] },
            })
        }
        fn text(&self) -> String {
            self.state.lock().unwrap().0.clone()
        }
    }

    impl Clipboard for Arc<FakeClip> {
        fn snapshot(&self) -> ClipSnapshot {
            self.log.lock().unwrap().push("snapshot".into());
            self.snapshot.clone()
        }
        fn restore(&self, s: &ClipSnapshot) {
            self.log.lock().unwrap().push("restore".into());
            assert_eq!(s, &self.snapshot, "restore must get the original snapshot");
            let mut st = self.state.lock().unwrap();
            st.0 = String::from_utf8(s.items[0][0].1.clone()).unwrap();
            st.1 += 1;
        }
        fn change_count(&self) -> u64 {
            self.state.lock().unwrap().1
        }
        fn read_text(&self) -> Option<String> {
            Some(self.state.lock().unwrap().0.clone())
        }
        fn write_text(&self, _t: &str) {
            self.log.lock().unwrap().push("write_text".into());
        }
    }

    /// `copy()` puts `selection` on the fake clipboard, like Cmd+C in an app
    /// with a selection; with no selection the clipboard does not change.
    struct FakeKeys {
        log: Log,
        clip: Arc<FakeClip>,
        selection: Option<String>,
    }

    impl Keys for FakeKeys {
        fn copy(&self) {
            self.log.lock().unwrap().push("copy".into());
            if let Some(s) = &self.selection {
                let mut st = self.clip.state.lock().unwrap();
                st.0 = s.clone();
                st.1 += 1;
            }
        }
        fn paste(&self) {
            self.log.lock().unwrap().push("paste".into());
        }
    }

    struct FakeDesk {
        log: Log,
        app: Option<SourceApp>,
        primary: Option<Selection>,
        trusted: bool,
    }

    impl Desktop for FakeDesk {
        fn frontmost(&self) -> Option<SourceApp> {
            self.app.clone()
        }
        fn primary_selection(&self) -> Option<Selection> {
            self.log.lock().unwrap().push("primary".into());
            self.primary.clone()
        }
        fn accessibility_trusted(&self) -> bool {
            self.trusted
        }
        fn focus(&self, _app: &SourceApp) -> Result<(), AppError> {
            Ok(())
        }
    }

    fn app(id: &str) -> Option<SourceApp> {
        Some(SourceApp { id: id.into(), name: id.into(), is_terminal: false, handle: Some(42) })
    }

    struct Rig {
        log: Log,
        clip: Arc<FakeClip>,
        keys: FakeKeys,
        desk: FakeDesk,
    }

    fn rig(selection: Option<&str>, primary: Option<&str>, source: &str, trusted: bool) -> Rig {
        let log: Log = Arc::default();
        let clip = FakeClip::new(&log, "original clipboard");
        Rig {
            keys: FakeKeys { log: log.clone(), clip: clip.clone(), selection: selection.map(String::from) },
            desk: FakeDesk { log: log.clone(), app: app(source), primary: primary.map(|p| Selection::Text(p.into())), trusted },
            clip,
            log,
        }
    }

    fn run(r: &Rig, p: Platform) -> Result<Captured, AppError> {
        capture(p, &r.clip, &r.keys, &r.desk, WAIT)
    }

    fn calls(r: &Rig) -> Vec<String> {
        r.log.lock().unwrap().clone()
    }

    #[test]
    fn macos_selection_is_trimmed_and_clipboard_restored() {
        let r = rig(Some("  She go to school  \n"), None, "com.apple.TextEdit", true);
        let c = run(&r, Platform::MacOs).unwrap();
        assert_eq!(c.text, "She go to school");
        assert!(c.from_selection);
        assert_eq!(c.source_app.as_ref().unwrap().id, "com.apple.TextEdit");
        assert_eq!(calls(&r), ["snapshot", "copy", "restore"]);
        assert_eq!(r.clip.text(), "original clipboard");
    }

    #[test]
    fn macos_without_selection_returns_empty_and_leaves_clipboard_alone() {
        let r = rig(None, None, "com.apple.TextEdit", true);
        let c = run(&r, Platform::MacOs).unwrap();
        assert_eq!(c.text, "");
        assert!(!c.from_selection);
        assert!(!c.replace_allowed);
        assert_eq!(calls(&r), ["snapshot", "copy"]);
        assert_eq!(r.clip.text(), "original clipboard");
    }

    #[test]
    fn macos_without_accessibility_fails_and_sends_no_key() {
        let r = rig(Some("text"), None, "com.apple.TextEdit", false);
        assert_eq!(run(&r, Platform::MacOs), Err(AppError::Accessibility));
        assert!(calls(&r).is_empty(), "{:?}", calls(&r));
    }

    #[test]
    fn linux_reads_primary_and_never_touches_keys_or_clipboard() {
        for p in [Platform::LinuxX11, Platform::LinuxWayland] {
            let r = rig(Some("must not be copied"), Some("  from primary "), "xterm-free", false);
            let c = run(&r, p).unwrap();
            assert_eq!(c.text, "from primary");
            assert!(c.from_selection);
            assert_eq!(calls(&r), ["primary"], "{p:?}");
            assert_eq!(r.clip.text(), "original clipboard");
        }
    }

    #[test]
    fn linux_empty_primary_means_no_selection() {
        for primary in [None, Some("   ")] {
            let r = rig(None, primary, "gedit", true);
            let c = run(&r, Platform::LinuxX11).unwrap();
            assert_eq!(c.text, "");
            assert!(!c.from_selection);
        }
    }

    #[test]
    fn length_limit_counts_characters_not_bytes() {
        let cases = [
            ("a".repeat(4001), true),
            ("a".repeat(4000), false),
            ("ọ".repeat(4000), false), // 3 bytes each
            ("ọ".repeat(4001), true),
        ];
        for (text, too_long) in cases {
            let r = rig(None, Some(&text), "gedit", true);
            let c = run(&r, Platform::LinuxX11).unwrap();
            assert_eq!(c.too_long, too_long);
            assert_eq!(c.text, text, "text is kept");
        }
    }

    #[test]
    fn long_linux_selection_is_kept_whole_and_too_long() {
        let text = "a".repeat(20000);
        let r = rig(None, Some(&text), "gedit", true);
        let c = run(&r, Platform::LinuxX11).unwrap();
        assert!(c.from_selection && c.too_long);
        assert_eq!(c.text.chars().count(), 20000);
    }

    #[test]
    fn leading_whitespace_longer_than_the_old_cap_does_not_hide_the_text() {
        let text = format!("{}hello", " ".repeat(16004));
        let r = rig(None, Some(&text), "gedit", true);
        let c = run(&r, Platform::LinuxWayland).unwrap();
        assert_eq!(c.text, "hello");
        assert!(c.from_selection && !c.too_long);
    }

    #[test]
    fn too_large_selection_is_too_long_even_when_the_kept_part_is_blank() {
        for p in [Platform::LinuxX11, Platform::LinuxWayland] {
            let mut r = rig(None, None, "gedit", true);
            r.desk.primary = Some(Selection::TooLarge(" ".repeat(100)));
            let c = run(&r, p).unwrap();
            assert!(c.from_selection && c.too_long, "{p:?}");
            assert_eq!(c.text, "");
            assert!(!c.replace_allowed, "the rest of the selection is not shown");
        }
    }

    fn chunks(parts: &[&[u8]]) -> Vec<Vec<u8>> {
        parts.iter().map(|p| p.to_vec()).collect()
    }

    #[test]
    fn incr_chunks_are_joined_in_order() {
        let got = assemble_incr(chunks(&[b"Hel", b"lo ", "wörld".as_bytes()]), 100);
        assert_eq!(got, Selection::Text("Hello wörld".into()));
        assert_eq!(assemble_incr(Vec::new(), 100), Selection::Text(String::new()));
    }

    #[test]
    fn incr_zero_length_chunk_ends_the_transfer() {
        let got = assemble_incr(chunks(&[b"ab", b"", b"never"]), 100);
        assert_eq!(got, Selection::Text("ab".into()));
    }

    #[test]
    fn incr_over_the_cap_is_too_large_and_cut_on_a_char_boundary() {
        // "ọ" is 3 bytes; a cap of 10 bytes keeps 3 whole characters (9 bytes).
        let o = "ọ".as_bytes();
        let got = assemble_incr(chunks(&[o, o, o, o, o]), 10);
        assert_eq!(got, Selection::TooLarge("ọọọ".into()));
        // Exactly at the cap is still complete.
        assert_eq!(assemble_incr(chunks(&[b"abcde", b"fghij"]), 10), Selection::Text("abcdefghij".into()));
        assert_eq!(assemble_incr(chunks(&[b"abcde", b"fghijk"]), 10), Selection::TooLarge("abcdefghij".into()));
    }

    #[test]
    fn incr_stops_reading_once_the_cap_is_passed() {
        let mut pulled = 0;
        let source = std::iter::from_fn(|| {
            pulled += 1;
            Some(vec![b'a'; 4])
        });
        assert!(matches!(assemble_incr(source, 10), Selection::TooLarge(_)));
        assert_eq!(pulled, 3);
    }

    #[test]
    fn incr_invalid_utf8_is_converted_lossily_without_panic() {
        let got = assemble_incr(chunks(&[b"a\xffb", b"\xe1\xbb"]), 100);
        assert_eq!(got, Selection::Text("a\u{fffd}b\u{fffd}".into()));
        // Lossy growth never pushes a TooLarge text past the cap.
        let Selection::TooLarge(s) = assemble_incr(chunks(&[&[0xff; 20]]), 10) else { panic!() };
        assert!(s.len() <= 10);
    }

    #[test]
    fn selection_from_bytes_marks_one_byte_over_the_cap() {
        assert_eq!(selection_from_bytes(b"abc".to_vec(), 3), Selection::Text("abc".into()));
        assert_eq!(selection_from_bytes(b"abcd".to_vec(), 3), Selection::TooLarge("abc".into()));
    }

    #[test]
    fn replace_is_allowed_only_for_selections_in_non_terminals_on_macos_or_x11() {
        let ok = |p, id: &str, sel: Option<&str>| {
            let r = rig(sel, sel, id, true);
            run(&r, p).unwrap().replace_allowed
        };
        assert!(ok(Platform::MacOs, "com.apple.TextEdit", Some("x")));
        assert!(ok(Platform::LinuxX11, "gedit", Some("x")));
        assert!(!ok(Platform::LinuxWayland, "gedit", Some("x")));
        assert!(!ok(Platform::MacOs, "com.apple.TextEdit", None));
        assert!(!ok(Platform::LinuxX11, "gedit", None));
        for id in terminals::TERMINALS {
            assert!(!ok(Platform::MacOs, id, Some("x")), "{id}");
            assert!(!ok(Platform::LinuxX11, id, Some("x")), "{id}");
        }
    }

    #[test]
    fn replace_is_not_allowed_without_a_source_app() {
        let mut r = rig(None, Some("x"), "gedit", true);
        r.desk.app = None;
        let c = run(&r, Platform::LinuxX11).unwrap();
        assert!(c.from_selection && c.source_app.is_none() && !c.replace_allowed);
    }

    #[test]
    fn terminal_flag_is_set_from_the_id() {
        let r = rig(Some("x"), None, "com.apple.Terminal", true);
        let c = run(&r, Platform::MacOs).unwrap();
        assert!(c.source_app.unwrap().is_terminal);
    }

    #[test]
    fn platform_detection_from_the_environment() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string())
        };
        assert_eq!(platform_from(true, env(&[("WAYLAND_DISPLAY", "wayland-0")])), Platform::MacOs);
        assert_eq!(platform_from(false, env(&[])), Platform::LinuxX11);
        assert_eq!(platform_from(false, env(&[("XDG_SESSION_TYPE", "x11")])), Platform::LinuxX11);
        assert_eq!(platform_from(false, env(&[("WAYLAND_DISPLAY", "wayland-0")])), Platform::LinuxWayland);
        assert_eq!(platform_from(false, env(&[("XDG_SESSION_TYPE", "wayland")])), Platform::LinuxWayland);
        assert_eq!(
            platform_from(false, env(&[("WAYLAND_DISPLAY", ""), ("XDG_SESSION_TYPE", "x11")])),
            Platform::LinuxX11
        );
    }
}
