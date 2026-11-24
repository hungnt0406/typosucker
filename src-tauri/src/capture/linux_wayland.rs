//! Linux Wayland: PRIMARY selection through `wl-clipboard-rs`.
//!
//! Wayland offers no focused-app query and no focus request, so `frontmost`
//! is `None` and Replace is never allowed (FR-031). Reading PRIMARY needs a
//! compositor with ext-data-control or wlr-data-control v2; elsewhere (for
//! example GNOME) the read fails and the panel opens with an empty box.

use super::{selection_from_bytes, Desktop, Selection, MAX_SELECTION_BYTES};
use crate::types::{AppError, SourceApp};
use std::io::Read;
use wl_clipboard_rs::paste::{get_contents, ClipboardType, MimeType, Seat};

pub struct WaylandDesktop;

impl Desktop for WaylandDesktop {
    fn frontmost(&self) -> Option<SourceApp> {
        None
    }

    fn primary_selection(&self) -> Option<Selection> {
        let (reader, _mime) = get_contents(ClipboardType::Primary, Seat::Unspecified, MimeType::Text).ok()?;
        // One byte past the cap tells "exactly the cap" apart from "bigger".
        let mut bytes = Vec::new();
        reader.take(MAX_SELECTION_BYTES as u64 + 1).read_to_end(&mut bytes).ok()?;
        Some(selection_from_bytes(bytes, MAX_SELECTION_BYTES))
    }

    fn accessibility_trusted(&self) -> bool {
        true
    }

    fn focus(&self, _app: &SourceApp) -> Result<(), AppError> {
        Err(AppError::PasteFailed)
    }
}
