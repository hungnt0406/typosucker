//! Where the panel opens: its remembered rectangle, or centred at the default
//! size. Pure functions without Tauri types, so they are unit-testable.

/// A window rectangle in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

/// Logical pixels.
pub const DEFAULT_SIZE: (f64, f64) = (640.0, 720.0);
pub const MIN_SIZE: (f64, f64) = (400.0, 300.0);
pub const GRAB_BAR_HEIGHT: f64 = 20.0;

/// Top-left of a window of `win` size centred on `mon`; a window bigger than
/// the monitor starts at the monitor's top-left corner.
pub fn centered(mon: Rect, win: (u32, u32)) -> (i32, i32) {
    let offset = |mon: u32, win: u32| (mon.saturating_sub(win) / 2) as i32;
    (mon.x + offset(mon.w, win.0), mon.y + offset(mon.h, win.1))
}

/// Overlap area of the horizontal strip `x..x+w`, `y..y+h` with `mon`.
fn overlap(x: i64, y: i64, w: i64, h: i64, mon: Rect) -> i64 {
    let across = |a: i64, len: i64, b: i64, blen: i64| ((a + len).min(b + blen) - a.max(b)).max(0);
    across(x, w, mon.x as i64, mon.w as i64) * across(y, h, mon.y as i64, mon.h as i64)
}

/// `size` shrunk to fit `mon`, but never below the minimum (scaled).
fn fit(size: (u32, u32), mon: Rect, scale: f64) -> (u32, u32) {
    let min = |logical: f64| (logical * scale).round() as u32;
    (size.0.min(mon.w).max(min(MIN_SIZE.0)), size.1.min(mon.h).max(min(MIN_SIZE.1)))
}

/// The rectangle the panel opens at. `monitors` are all connected monitors
/// with their scale factors; `fallback` is the monitor under the mouse (else
/// the primary one). A remembered rectangle is used when its grab bar is at
/// least partly on a monitor; otherwise the panel opens centred on `fallback`.
pub fn place(remembered: Option<Rect>, monitors: &[(Rect, f64)], fallback: (Rect, f64)) -> Rect {
    if let Some(r) = remembered {
        // The bar is 20 logical px, so each monitor tests it at its own scale.
        let best = monitors
            .iter()
            .map(|&(m, scale)| {
                let strip_h = (GRAB_BAR_HEIGHT * scale).round() as i64;
                (overlap(r.x as i64, r.y as i64, r.w as i64, strip_h, m), m, scale)
            })
            .filter(|&(area, ..)| area > 0)
            .max_by_key(|&(area, ..)| area);
        if let Some((_, mon, scale)) = best {
            let (w, h) = fit((r.w, r.h), mon, scale);
            return Rect { x: r.x, y: r.y, w, h };
        }
    }
    let (mon, scale) = fallback;
    let default = ((DEFAULT_SIZE.0 * scale).round() as u32, (DEFAULT_SIZE.1 * scale).round() as u32);
    let (w, h) = fit(default, mon, scale);
    let (x, y) = centered(mon, (w, h));
    Rect { x, y, w, h }
}

#[cfg(test)]
mod tests {
    use super::*;
    const MAIN: Rect = Rect { x: 0, y: 0, w: 1920, h: 1080 };
    const SIDE: Rect = Rect { x: 1920, y: 0, w: 1280, h: 800 };

    #[test]
    fn no_memory_opens_centred_at_default_size() {
        let r = place(None, &[(MAIN, 1.0)], (MAIN, 1.0));
        assert_eq!(r, Rect { x: 640, y: 180, w: 640, h: 720 });
    }

    #[test]
    fn default_size_follows_the_scale_factor() {
        let hidpi = Rect { x: 0, y: 0, w: 2880, h: 1800 };
        let r = place(None, &[(hidpi, 2.0)], (hidpi, 2.0));
        assert_eq!((r.w, r.h), (1280, 1440));
        assert_eq!((r.x, r.y), (800, 180));
    }

    #[test]
    fn remembered_rect_is_used_as_is() {
        let mem = Rect { x: 100, y: 50, w: 500, h: 400 };
        assert_eq!(place(Some(mem), &[(MAIN, 1.0)], (MAIN, 1.0)), mem);
    }

    #[test]
    fn remembered_rect_on_the_other_monitor_stays_there() {
        let mem = Rect { x: 2000, y: 100, w: 600, h: 500 };
        assert_eq!(place(Some(mem), &[(MAIN, 1.0), (SIDE, 1.0)], (MAIN, 1.0)), mem);
    }

    #[test]
    fn grab_bar_off_every_monitor_falls_back_to_centred_default() {
        // The panel was on SIDE, which is now unplugged.
        let mem = Rect { x: 2000, y: 100, w: 600, h: 500 };
        assert_eq!(place(Some(mem), &[(MAIN, 1.0)], (MAIN, 1.0)), Rect { x: 640, y: 180, w: 640, h: 720 });
    }

    #[test]
    fn grab_bar_partly_on_screen_counts_as_on_screen() {
        let mem = Rect { x: -300, y: 10, w: 600, h: 500 };
        assert_eq!(place(Some(mem), &[(MAIN, 1.0)], (MAIN, 1.0)), mem);
    }

    #[test]
    fn only_the_body_on_screen_is_off_screen() {
        // The grab bar is above the top of the screen, only the body shows.
        let mem = Rect { x: 100, y: -100, w: 600, h: 500 };
        let r = place(Some(mem), &[(MAIN, 1.0)], (MAIN, 1.0));
        assert_eq!(r, Rect { x: 640, y: 180, w: 640, h: 720 });
    }

    #[test]
    fn hidpi_grab_bar_is_measured_at_the_monitors_scale() {
        // The 20 logical px bar is 40 physical px: it shows 10 px, though a
        // 20 px strip would end at y = -10 and miss the screen.
        let hidpi = Rect { x: 0, y: 0, w: 2880, h: 1800 };
        let mem = Rect { x: 100, y: -30, w: 1000, h: 800 };
        assert_eq!(place(Some(mem), &[(hidpi, 2.0)], (hidpi, 2.0)), mem);
    }

    #[test]
    fn remembered_size_bigger_than_the_monitor_shrinks_to_fit() {
        let mem = Rect { x: 1950, y: 0, w: 2000, h: 1000 };
        let r = place(Some(mem), &[(MAIN, 1.0), (SIDE, 1.0)], (MAIN, 1.0));
        assert_eq!(r, Rect { x: 1950, y: 0, w: 1280, h: 800 });
    }

    #[test]
    fn shrinking_never_goes_below_the_minimum() {
        let tiny = Rect { x: 0, y: 0, w: 350, h: 250 };
        let mem = Rect { x: 0, y: 0, w: 900, h: 900 };
        let r = place(Some(mem), &[(tiny, 1.0)], (tiny, 1.0));
        assert_eq!((r.w, r.h), (400, 300));
    }

    #[test]
    fn centred_window_bigger_than_the_monitor_starts_at_its_corner() {
        assert_eq!(centered(Rect { x: 10, y: 20, w: 300, h: 200 }, (640, 720)), (10, 20));
    }

    #[test]
    fn window_is_centred_on_the_monitor() {
        assert_eq!(centered(MAIN, (640, 720)), (640, 180));
        // A second monitor to the left has a negative origin.
        assert_eq!(centered(Rect { x: -1440, y: 0, w: 1440, h: 900 }, (640, 720)), (-1040, 90));
        // A window bigger than the monitor starts at its top-left corner.
        assert_eq!(centered(Rect { x: 100, y: 50, w: 500, h: 500 }, (640, 720)), (100, 50));
    }
}
