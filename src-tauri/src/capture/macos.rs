//! macOS: NSPasteboard snapshot and restore, frontmost app, Accessibility.
//!
//! The plan allows `objc2` and `objc2-app-kit` only, so `objc2-foundation`
//! types (NSString, NSData, NSArray) cannot be named here. Reads use the typed
//! app-kit API; creating Foundation objects goes through `msg_send!` on
//! `AnyObject`.

use super::{ClipSnapshot, Clipboard, Desktop};
use crate::capture::terminals::is_terminal;
use crate::types::{AppError, SourceApp};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_app_kit::{
    NSApplicationActivationOptions, NSPasteboard, NSPasteboardItem, NSRunningApplication, NSWorkspace,
};
use std::ffi::{c_char, c_void, CStr, CString};
use std::time::{Duration, Instant};

const TEXT_TYPE: &str = "public.utf8-plain-text";

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> u8;
}

fn ns_string(s: &str) -> Retained<AnyObject> {
    // Interior NULs cannot occur in a pasteboard type; text with one is cut there.
    let c = CString::new(s.split('\0').next().unwrap_or("")).unwrap_or_default();
    unsafe { msg_send![class!(NSString), stringWithUTF8String: c.as_ptr()] }
}

fn ns_data(bytes: &[u8]) -> Retained<AnyObject> {
    let ptr = bytes.as_ptr() as *const c_void;
    unsafe { msg_send![class!(NSData), dataWithBytes: ptr, length: bytes.len()] }
}

fn to_rust(s: &AnyObject) -> String {
    let p: *const c_char = unsafe { msg_send![s, UTF8String] };
    if p.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

pub struct MacClipboard;

impl Clipboard for MacClipboard {
    /// Every item with every type that has data.
    fn snapshot(&self) -> ClipSnapshot {
        let pb = NSPasteboard::generalPasteboard();
        let mut items = Vec::new();
        for item in pb.pasteboardItems().iter().flat_map(|a| a.iter()) {
            let mut entries = Vec::new();
            for ty in item.types().iter() {
                if let Some(data) = item.dataForType(&ty) {
                    entries.push((ty.to_string(), data.to_vec()));
                }
            }
            items.push(entries);
        }
        ClipSnapshot { items }
    }

    fn restore(&self, s: &ClipSnapshot) {
        let pb = NSPasteboard::generalPasteboard();
        pb.clearContents();
        let array: Retained<AnyObject> = unsafe { msg_send![class!(NSMutableArray), array] };
        for entries in &s.items {
            let item = NSPasteboardItem::new();
            for (ty, bytes) in entries {
                let _: bool = unsafe { msg_send![&*item, setData: &*ns_data(bytes), forType: &*ns_string(ty)] };
            }
            let _: () = unsafe { msg_send![&*array, addObject: &*item] };
        }
        let _: bool = unsafe { msg_send![&*pb, writeObjects: &*array] };
    }

    fn change_count(&self) -> u64 {
        NSPasteboard::generalPasteboard().changeCount() as u64
    }

    fn read_text(&self) -> Option<String> {
        let pb = NSPasteboard::generalPasteboard();
        let s: Option<Retained<AnyObject>> = unsafe { msg_send![&*pb, stringForType: &*ns_string(TEXT_TYPE)] };
        s.map(|s| to_rust(&s))
    }

    fn write_text(&self, t: &str) {
        let pb = NSPasteboard::generalPasteboard();
        pb.clearContents();
        let _: bool = unsafe { msg_send![&*pb, setString: &*ns_string(t), forType: &*ns_string(TEXT_TYPE)] };
    }
}

pub struct MacDesktop;

impl Desktop for MacDesktop {
    fn frontmost(&self) -> Option<SourceApp> {
        let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
        let id = app.bundleIdentifier().map(|s| s.to_string()).unwrap_or_default();
        let name = app.localizedName().map(|s| s.to_string()).unwrap_or_else(|| id.clone());
        Some(SourceApp {
            is_terminal: is_terminal(&id),
            handle: Some(app.processIdentifier() as u64),
            id,
            name,
        })
    }

    /// macOS reads the selection through Cmd+C, never PRIMARY.
    fn primary_selection(&self) -> Option<super::Selection> {
        None
    }

    fn accessibility_trusted(&self) -> bool {
        unsafe { AXIsProcessTrusted() != 0 }
    }

    /// Activates the app and waits until it is frontmost, so the paste that
    /// follows cannot land in another app.
    fn focus(&self, app: &SourceApp) -> Result<(), AppError> {
        let pid = app.handle.ok_or(AppError::PasteFailed)? as i32;
        let target = NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
            .ok_or(AppError::PasteFailed)?;
        // macOS 14+ ignores this flag and activates cooperatively, which works
        // because the panel (ours) is the active app when Replace is pressed;
        // older macOS needs the flag.
        #[allow(deprecated)]
        let options = NSApplicationActivationOptions::ActivateIgnoringOtherApps;
        if !target.activateWithOptions(options) {
            return Err(AppError::PasteFailed);
        }
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(1000) {
            let front = NSWorkspace::sharedWorkspace().frontmostApplication();
            if front.is_some_and(|f| f.processIdentifier() == pid) {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Err(AppError::PasteFailed)
    }
}

/// Manual checks against the real system. Run with
/// `cargo test --manifest-path src-tauri/Cargo.toml -- --ignored --nocapture --test-threads=1`.
#[cfg(test)]
mod manual {
    use super::*;

    /// Touches the real clipboard, then puts back what it held.
    #[test]
    #[ignore = "uses the real clipboard"]
    fn clipboard_snapshot_and_restore_round_trip() {
        let c = MacClipboard;
        let original = c.snapshot();

        c.write_text("first ọ 日本");
        let saved = c.snapshot();
        let before = c.change_count();
        c.write_text("second");
        assert_ne!(c.change_count(), before, "a write must change the count");
        assert_eq!(c.read_text().as_deref(), Some("second"));

        c.restore(&saved);
        assert_eq!(c.read_text().as_deref(), Some("first ọ 日本"));
        assert_eq!(c.snapshot(), saved, "every item and type comes back");

        c.restore(&original);
    }

    #[test]
    #[ignore = "reads the real frontmost app"]
    fn frontmost_names_the_running_app() {
        let app = MacDesktop.frontmost().expect("some app is frontmost");
        println!("frontmost: {app:?}, trusted: {}", MacDesktop.accessibility_trusted());
        assert!(!app.id.is_empty() && app.handle.is_some());
    }

    /// Select text in TextEdit first (or run `osascript`), then run this.
    #[test]
    #[ignore = "needs a selection in the frontmost app and the Accessibility permission"]
    fn capture_reads_the_selection_and_keeps_the_clipboard() {
        let c = MacClipboard;
        c.write_text("clipboard before");
        let before = c.snapshot();
        let got = crate::capture::capture_system();
        println!("captured: {got:?}");
        assert_eq!(c.snapshot(), before, "clipboard unchanged");
        assert!(got.unwrap().from_selection);
    }
}
