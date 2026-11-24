//! Linux X11 through `x11rb`: PRIMARY selection, active window, focus.
//!
//! Each call opens its own short-lived connection; nothing is kept between
//! calls, so the type is a plain unit struct and trivially `Send + Sync`.

use super::{
    assemble_incr, selection_from_bytes, terminals::is_terminal, Desktop, Selection, MAX_SELECTION_BYTES,
};
use crate::types::{AppError, SourceApp};
use std::cell::Cell;
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ClientMessageEvent, ConnectionExt, CreateWindowAux, EventMask, Property, Window,
    WindowClass,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::{CURRENT_TIME, NONE};

/// Overall time for reading PRIMARY, INCR transfer included.
const SELECTION_TIMEOUT: Duration = Duration::from_secs(2);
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

    fn primary_selection(&self) -> Option<Selection> {
        let (conn, screen) = RustConnection::connect(None).ok()?;
        let root = conn.setup().roots[screen].root;
        let win = conn.generate_id().ok()?;
        // PropertyChange: INCR chunks announce themselves as property changes.
        let aux = CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE);
        conn.create_window(0, win, root, 0, 0, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &aux).ok()?.check().ok()?;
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

/// Waits until `f` accepts an event, or the deadline passes.
fn wait_for<T>(conn: &RustConnection, deadline: Instant, mut f: impl FnMut(&Event) -> Option<T>) -> Option<T> {
    loop {
        match conn.poll_for_event().ok()? {
            Some(ev) => {
                if let Some(t) = f(&ev) {
                    return Some(t);
                }
            }
            None if Instant::now() >= deadline => return None,
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    }
}

/// Reads a whole property with `GetProperty` in a loop (no fixed length), then
/// deletes it. Stops after more than `MAX_SELECTION_BYTES` bytes. Returns the
/// property type and its bytes.
fn read_property(conn: &RustConnection, win: Window, property: Atom) -> Option<(Atom, Vec<u8>)> {
    const CHUNK_LONGS: u32 = 64 * 1024; // 256 KB per round trip
    let mut bytes = Vec::new();
    let mut offset = 0u32; // in 4-byte units
    let kind = loop {
        let r = conn.get_property(false, win, property, AtomEnum::ANY, offset, CHUNK_LONGS).ok()?.reply().ok()?;
        bytes.extend_from_slice(&r.value);
        offset += (r.value.len() / 4) as u32;
        if r.bytes_after == 0 || bytes.len() > MAX_SELECTION_BYTES {
            break r.type_;
        }
    };
    // Deleting the property is also what asks an INCR owner for the next chunk.
    conn.delete_property(win, property).ok()?;
    conn.flush().ok()?;
    Some((kind, bytes))
}

/// Asks the PRIMARY owner for UTF8_STRING (then STRING) and reads the answer,
/// including an INCR transfer, within `SELECTION_TIMEOUT` overall.
fn read_primary(conn: &RustConnection, win: Window) -> Option<Selection> {
    let deadline = Instant::now() + SELECTION_TIMEOUT;
    let property = atom(conn, "TYPOSUCKER_SELECTION")?;
    let utf8 = atom(conn, "UTF8_STRING")?;
    let incr = atom(conn, "INCR")?;
    for target in [utf8, AtomEnum::STRING.into()] {
        conn.convert_selection(win, AtomEnum::PRIMARY.into(), target, property, CURRENT_TIME).ok()?;
        conn.flush().ok()?;
        let notify = wait_for(conn, deadline, |e| match e {
            Event::SelectionNotify(ev) => Some(*ev),
            _ => None,
        })?;
        if notify.property == NONE {
            continue; // owner cannot convert to this target; try the next
        }
        let (kind, bytes) = read_property(conn, win, property)?;
        if kind != incr {
            return Some(selection_from_bytes(bytes, MAX_SELECTION_BYTES));
        }

        // INCR: the owner sends the data as a series of property changes,
        // ending with an empty one. A transfer that breaks off is no
        // selection, never a shorter text that looks complete.
        let broken = Cell::new(false);
        let chunks = std::iter::from_fn(|| {
            let chunk = wait_for(conn, deadline, |e| match e {
                Event::PropertyNotify(ev)
                    if ev.window == win && ev.atom == property && ev.state == Property::NEW_VALUE =>
                {
                    Some(())
                }
                _ => None,
            })
            .and_then(|_| read_property(conn, win, property));
            if chunk.is_none() {
                broken.set(true);
            }
            chunk.map(|(_, bytes)| bytes)
        });
        let selection = assemble_incr(chunks, MAX_SELECTION_BYTES);
        return if broken.get() { None } else { Some(selection) };
    }
    None
}
