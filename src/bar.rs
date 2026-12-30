//! The WinRust bars, and where the meter stands on them. The bars themselves are only looked at.
use crate::settings::Settings;
use crate::tray::{self, Edge};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

const AIR: i32 = 14; // logical pixels from the meter to its neighbour

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Area {
    pub fn meets(self, o: Area) -> bool {
        self.x < o.x + o.w && o.x < self.x + self.w && self.y < o.y + o.h && o.y < self.y + self.h
    }
}

pub fn area(h: HWND) -> Option<Area> {
    let mut r = RECT::default();
    (unsafe { GetWindowRect(h, &mut r) } != 0).then(|| Area { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top })
}

/// The top-level windows of a class.
pub fn windows(class: *const u16) -> impl Iterator<Item = HWND> {
    let next = move |last| Some(unsafe { FindWindowExW(null_mut(), last, class, null()) }).filter(|h: &HWND| !h.is_null());
    std::iter::successors(next(null_mut()), move |&h| next(h))
}

/// Where the windows of a class are that show.
pub fn visible(class: *const u16) -> impl Iterator<Item = Area> {
    windows(class).filter(|&h| unsafe { IsWindowVisible(h) } != 0).filter_map(area)
}

/// The main bar, if there is one, and those on the other monitors from left to right.
pub fn all() -> Vec<Option<HWND>> {
    let mut others: Vec<_> = windows(w!("topbar_second")).filter_map(|h| area(h).map(|a| (a.x, a.y, h))).collect();
    others.sort_unstable();
    std::iter::once(windows(w!("topbar")).next()).chain(others.into_iter().map(|b| Some(b.2))).collect()
}

/// Whether the bar lies from end to end of its monitor. A dock is only as wide as its icons and has no room.
fn is_full(bar: HWND, b: Area) -> bool {
    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(MonitorFromWindow(bar, MONITOR_DEFAULTTONEAREST), &mut i) };
    let all = i.rcMonitor.right - i.rcMonitor.left;
    all > 0 && b.w > b.h && b.h > 0 && b.w * 10 >= all * 9
}

#[derive(Clone, Copy, PartialEq)]
pub struct Spot {
    pub area: Area,
    pub dpi: i32,
    pub light: bool, // the bar is
}

/// Where the meter goes on bar `i`. `width` gives its width at a scale. None: the bar is hidden, stands on a side, is a dock, or
/// has not been read yet.
pub fn place(i: usize, bar: HWND, own: HWND, set: &Settings, edge: &mut Edge, width: impl Fn(i32) -> i32) -> Option<Spot> {
    let (b, dpi) = (area(bar)?, unsafe { GetDpiForWindow(bar) } as i32);
    if unsafe { IsWindowVisible(bar) } == 0 || !is_full(bar, b) { return None; }
    let (seen, light) = edge.look(b, bar, own, set.left, dpi)?;
    let edge = if i == 0 && !set.left { tray::of_main(bar).map_or(seen, |t| t.min(seen)) } else { seen };
    // beside the tray of the other bars the two mods find the meter by themselves and stand left of it, elsewhere they do not look
    let mods = visible(w!("ViewBarSpotify")).chain(visible(w!("rusty-lyrics"))).filter(|a| a.meets(b));
    let taken: Vec<Area> = if i == 0 || set.left { mods.collect() } else { vec![] };
    Some(Spot { area: spot(b, edge, set, dpi, width(dpi), &taken), dpi, light })
}

/// From `edge`, where the free part of the bar begins, past what is `taken`, and never off the bar.
fn spot(bar: Area, edge: i32, set: &Settings, dpi: i32, w: i32, taken: &[Area]) -> Area {
    let (air, offset) = (AIR * dpi / 96, set.offset * dpi / 96);
    let mut a = Area { x: if set.left { edge + air + offset } else { edge - air - offset - w }, w, ..bar };
    while let Some(t) = taken.iter().find(|t| t.meets(a)) { a.x = if set.left { t.x + t.w + air } else { t.x - air - w }; }
    Area { x: a.x.min(bar.x + bar.w - w).max(bar.x), ..a }
}

/// Shows the meter just above the bar, not simply on top: menus and full screen windows cover it like they cover the bar.
/// Windows refuses a place under a window of an elevated program, so this goes up from the bar to the first place it
/// allows. From Rusty lyrics by Mindus1, part of WinRust (MIT OR Apache-2.0).
pub fn raise(hwnd: HWND, bar: HWND) {
    const STAY: u32 = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    let mut above = bar;
    unsafe {
        if IsWindowVisible(hwnd) == 0 { ShowWindow(hwnd, SW_SHOWNA); } // this also puts it on top, so it comes first
        loop {
            above = GetWindow(above, GW_HWNDPREV);
            if above.is_null() { break; }
            if above == hwnd || SetWindowPos(hwnd, above, 0, 0, 0, 0, STAY) != 0 { return; }
        }
        SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, STAY); // the bar is on top of all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BAR: Area = Area { x: -1920, y: 1032, w: 1920, h: 48 };

    fn at(edge: i32, text: &str, taken: &[Area]) -> i32 {
        spot(BAR, edge, &Settings::parse(text), 96, 100, taken).x
    }

    #[test]
    fn stands_beside_what_is_at_the_end_of_the_bar() {
        assert_eq!(at(-100, "", &[]), -214);
        assert_eq!(at(-100, "offset = 50", &[]), -264);
        assert_eq!(at(-1920, "side = left\noffset = 6", &[]), -1900);
        assert_eq!(at(-1880, "side = left", &[]), -1866); // after a button there
        assert_eq!(at(-100, "offset = 2000", &[]), -1920); // never past the bar
        assert_eq!(at(-1880, "side = left\noffset = 2000", &[]), -100);
    }

    #[test]
    fn makes_room_for_the_other_widgets() {
        let (song, text) = (Area { x: -300, w: 190, ..BAR }, Area { x: -700, w: 390, ..BAR });
        assert_eq!(at(-100, "", &[text, song]), -814);
        assert_eq!(at(-100, "", &[text]), -214); // it is not in the way
        assert_eq!(at(-1920, "side = left", &[Area { x: -1920, w: 300, ..BAR }]), -1606);
    }
}
