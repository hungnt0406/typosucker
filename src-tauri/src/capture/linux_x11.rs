//! Linux X11 through `x11rb`: PRIMARY selection, active window, focus.
//!
//! Each call opens its own short-lived connection; nothing is kept between
//! calls, so the type is a plain unit struct and trivially `Send + Sync`.

use super::{
    fetch_selection, terminals::is_terminal, Desktop, Fetched, Page, PortError, SelEvent, Selection,
    SelectionPort,
};
use crate::types::{AppError, SourceApp};
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ClientMessageEvent, ConnectionExt, CreateWindowAux, EventMask, Property, Window,
    WindowClass,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::{CURRENT_TIME, NONE};

/// Overall time for reading PRIMARY, INCR transfer included. It covers every
/// step the selection owner can delay. A single blocking X-server reply is not
/// time-limited (see `read_primary`).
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

/// 256 KB per `GetProperty` round trip.
const CHUNK_LONGS: u32 = 64 * 1024;

/// The tested transfer logic (`fetch_selection`) runs against this.
struct X11Port<'a> {
    conn: &'a RustConnection,
    win: Window,
    property: Atom,
    incr: Atom,
}

impl SelectionPort for X11Port<'_> {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn sleep(&self, d: Duration) {
        std::thread::sleep(d);
    }

    fn poll_event(&self) -> Result<Option<SelEvent>, PortError> {
        let ev = self.conn.poll_for_event().map_err(|_| PortError)?;
        Ok(ev.map(|ev| match ev {
            Event::SelectionNotify(e) => SelEvent::Notified { converted: e.property != NONE },
            Event::PropertyNotify(e)
                if e.window == self.win && e.atom == self.property && e.state == Property::NEW_VALUE =>
            {
                SelEvent::NewValue
            }
            _ => SelEvent::Other,
        }))
    }

    fn get_page(&self, offset: u32) -> Option<Page> {
        let r = self
            .conn
            .get_property(false, self.win, self.property, AtomEnum::ANY, offset, CHUNK_LONGS)
            .ok()?
            .reply()
            .ok()?;
        Some(Page { is_incr: r.type_ == self.incr, bytes: r.value, bytes_after: r.bytes_after })
    }

    fn delete_property(&self) -> Option<()> {
        self.conn.delete_property(self.win, self.property).ok()?;
        self.conn.flush().ok()
    }
}

/// Asks the PRIMARY owner for UTF8_STRING (then STRING) and reads the answer,
/// including an INCR transfer, within `SELECTION_TIMEOUT` overall.
///
/// The deadline is checked on every step the selection owner can delay: the
/// wait for its answer, the wait for each INCR chunk, each page of a property
/// and the number of steps (see `fetch_selection`). It is not enforced inside
/// one blocking X-server reply (`InternAtom`, `GetProperty`, `DeleteProperty`):
/// `x11rb`'s `RustConnection` has no read timeout or non-blocking reply poll,
/// and those replies come from the X server, not from the selection owner, so
/// only a hung X server (which already freezes the desktop) can stall them.
/// The owner approved this limit; the reasoning and the rejected alternatives
/// are in `docs/superpowers/need-review/2026-11-24-x11-blocking-replies.md`.
fn read_primary(conn: &RustConnection, win: Window) -> Option<Selection> {
    let deadline = Instant::now() + SELECTION_TIMEOUT;
    let port = X11Port {
        conn,
        win,
        property: atom(conn, "TYPOSUCKER_SELECTION")?,
        incr: atom(conn, "INCR")?,
    };
    let utf8 = atom(conn, "UTF8_STRING")?;
    for target in [utf8, AtomEnum::STRING.into()] {
        conn.convert_selection(win, AtomEnum::PRIMARY.into(), target, port.property, CURRENT_TIME).ok()?;
        conn.flush().ok()?;
        match fetch_selection(&port, deadline)? {
            Fetched::Selection(s) => return Some(s),
            Fetched::Unsupported => continue, // try the next target
        }
    }
    None
}
