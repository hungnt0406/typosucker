//! Linux X11 through `x11rb`: PRIMARY selection, active window, focus.
//!
//! Each call opens its own short-lived connection; nothing is kept between
//! calls, so the type is a plain unit struct and trivially `Send + Sync`.

use super::{terminals::is_terminal, Desktop, MAX_CHARS};
use crate::types::{AppError, SourceApp};
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ClientMessageEvent, ConnectionExt, CreateWindowAux, EventMask, Window, WindowClass,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::{CURRENT_TIME, NONE};

const SELECTION_WAIT: Duration = Duration::from_millis(300);
const FOCUS_WAIT: Duration = Duration::from_millis(1000);

pub struct X11Desktop;

fn atom(conn: &RustConnection, name: &str) -> Option<Atom> {
    Some(conn.intern_atom(false, name.as_bytes()).ok()?.reply().ok()?.atom)
}

fn active_window(conn: &RustConnection, root: Window) -> Option<Window> {
    let net_active = atom(conn, "_NET_ACTIVE_WINDOW")?;
    let reply = conn
        .get_property(false, root, net_active, AtomEnum::WINDOW, 0, 1)
        .ok()?
        .reply()
        .ok()?;
    let win = reply.value32()?.next();
    win.filter(|w| *w != NONE)
}

/// WM_CLASS is "instance\0class\0".
fn wm_class(conn: &RustConnection, win: Window) -> Option<(String, String)> {
    let reply = conn
        .get_property(false, win, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 256)
        .ok()?
        .reply()
        .ok()?;
    let mut parts = reply.value.split(|b| *b == 0).map(|p| String::from_utf8_lossy(p).into_owned());
    let instance = parts.next().unwrap_or_default();
    let class = parts.next().unwrap_or_default();
    Some((instance, class))
}

impl Desktop for X11Desktop {
    fn frontmost(&self) -> Option<SourceApp> {
        let (conn, screen) = RustConnection::connect(None).ok()?;
        let win = active_window(&conn, conn.setup().roots[screen].root)?;
        let (instance, class) = wm_class(&conn, win)?;
        let id = if class.is_empty() { instance.clone() } else { class };
        Some(SourceApp {
            is_terminal: is_terminal(&id) || is_terminal(&instance),
            name: id.clone(),
            id,
            handle: Some(win as u64),
        })
    }

    /// shortcut: a selection too big for one property transfer (INCR, over a
    /// few hundred KB) reads as no selection; upgrade if that ever matters.
    fn primary_selection(&self) -> Option<String> {
        let (conn, screen) = RustConnection::connect(None).ok()?;
        let root = conn.setup().roots[screen].root;
        let win = conn.generate_id().ok()?;
        conn.create_window(0, win, root, 0, 0, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &CreateWindowAux::new())
            .ok()?
            .check()
            .ok()?;
        let out = read_primary(&conn, win);
        let _ = conn.destroy_window(win);
        let _ = conn.flush();
        out
    }

    fn accessibility_trusted(&self) -> bool {
        true
    }

    fn focus(&self, app: &SourceApp) -> Result<(), AppError> {
        let win = app.handle.ok_or(AppError::PasteFailed)? as Window;
        let (conn, screen) = RustConnection::connect(None).map_err(|_| AppError::PasteFailed)?;
        let root = conn.setup().roots[screen].root;
        let net_active = atom(&conn, "_NET_ACTIVE_WINDOW").ok_or(AppError::PasteFailed)?;
        // Source 2 = pager: window managers accept it without a user timestamp.
        let msg = ClientMessageEvent::new(32, win, net_active, [2, CURRENT_TIME, 0, 0, 0]);
        conn.send_event(
            false,
            root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            msg,
        )
        .map_err(|_| AppError::PasteFailed)?;
        conn.flush().map_err(|_| AppError::PasteFailed)?;

        // Wait until the window manager has really switched, so the paste
        // that follows cannot land in another window.
        let start = Instant::now();
        while start.elapsed() < FOCUS_WAIT {
            if active_window(&conn, root) == Some(win) {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Err(AppError::PasteFailed)
    }
}

/// Asks the PRIMARY owner for UTF8_STRING (then STRING) and reads the answer.
fn read_primary(conn: &RustConnection, win: Window) -> Option<String> {
    let property = atom(conn, "TYPOSUCKER_SELECTION")?;
    let utf8 = atom(conn, "UTF8_STRING")?;
    for target in [utf8, AtomEnum::STRING.into()] {
        conn.convert_selection(win, AtomEnum::PRIMARY.into(), target, property, CURRENT_TIME).ok()?;
        conn.flush().ok()?;
        let start = Instant::now();
        let notify = loop {
            match conn.poll_for_event().ok()? {
                Some(Event::SelectionNotify(ev)) => break Some(ev),
                Some(_) => {}
                None if start.elapsed() >= SELECTION_WAIT => break None,
                None => std::thread::sleep(Duration::from_millis(5)),
            }
        };
        // No answer means no owner: no point asking again.
        let notify = notify?;
        if notify.property == NONE {
            continue; // owner cannot convert to this target; try the next
        }
        // A character is at most 4 bytes: enough to tell "over the limit" apart.
        let longs = (4 * (MAX_CHARS as u32 + 1)).div_ceil(4);
        let reply = conn.get_property(true, win, property, AtomEnum::ANY, 0, longs).ok()?.reply().ok()?;
        if reply.format != 8 {
            return None; // INCR or something unexpected
        }
        return Some(String::from_utf8_lossy(&reply.value).into_owned());
    }
    None
}
