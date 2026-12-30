//! Where the free part of a bar begins: beside the tray, or beside what stands at the left end. The bar does not tell, so it is
//! found on a picture of the bar.
//! The method and `group` come from Rusty lyrics by Mindus1, part of WinRust (MIT OR Apache-2.0).
use crate::bar::{Area, visible};
use crate::draw::Canvas;
use std::ptr::null_mut;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, WindowFromPoint};
use windows_sys::w;

const GAP: i32 = 40; // so much empty bar ends the group at an end of it

#[derive(Default)]
pub struct Edge {
    on: Option<(Area, bool)>, // the bar, and whether it is about its left end
    at_x: Option<i32>,
    next: Option<i32>, // the same at the last look: it counts when two looks agree
    light: bool,
    at: Option<Instant>,
}

impl Edge {
    /// Looks at the screen every three seconds (the most costly thing the meter does) and otherwise says what it knows: the place, and if the bar is a light one.
    pub fn look(&mut self, bar: Area, hwnd: HWND, own: HWND, left: bool, dpi: i32) -> Option<(i32, bool)> {
        if self.on != Some((bar, left)) { *self = Edge { on: Some((bar, left)), ..Edge::default() }; }
        let wait = if self.at_x.is_some() && self.next == self.at_x { 3000 } else { 200 };
        if self.at.is_none_or(|at| at.elapsed() >= Duration::from_millis(wait)) && uncovered(bar, hwnd) {
            self.at = Some(Instant::now());
            if let Some((found, light)) = find(bar, own, left, dpi) {
                self.light = light;
                if self.next == Some(found) { self.at_x = Some(found); }
                self.next = Some(found);
            }
        }
        self.at_x.map(|b| (b, self.light))
    }
}

/// Whether the bar shows at both ends. Behind a full screen program there is nothing to learn.
fn uncovered(bar: Area, hwnd: HWND) -> bool {
    let at = |x| unsafe { GetAncestor(WindowFromPoint(POINT { x, y: bar.y + bar.h / 2 }), GA_ROOT) } == hwnd;
    at(bar.x + bar.w - 4) && at(bar.x + 4)
}

/// One look, at one half of the bar. The left one is turned around, so that its end is on the right as well.
fn find(bar: Area, own: HWND, left: bool, dpi: i32) -> Option<(i32, bool)> {
    let half = Area { x: if left { bar.x } else { bar.x + bar.w - bar.w / 2 }, w: bar.w / 2, ..bar };
    let screen = |x: i32| if left { half.x + half.w - 1 - x } else { half.x + x };
    // our own meter and the two mods that make room for it: they come and go
    let mut skip: Vec<Area> = crate::bar::area(own).into_iter().collect();
    skip.extend(visible(w!("ViewBarSpotify")).chain(visible(w!("rusty-lyrics"))).filter(|a| a.meets(bar)));
    let ours = |x: usize| skip.iter().any(|a| (a.x..a.x + a.w).contains(&screen(x as i32)));
    let mut c = Canvas::of_screen(half)?;
    let (w, gap) = (half.w as usize, (GAP * dpi / 96) as usize);
    if left { c.px().chunks_exact_mut(w).for_each(<[u32]>::reverse); }
    let light = is_light(c.px());
    // a bar that lets the wallpaper through has a little of something everywhere
    let begin = [36, 12, 5].into_iter().find_map(|fine| group(c.px(), w, gap, fine, ours))?;
    Some((if left { half.x + half.w - begin as i32 } else { half.x + begin as i32 }, light))
}

fn lightness(p: u32) -> i32 {
    ((p & 255) * 29 + (p >> 8 & 255) * 150 + (p >> 16 & 255) * 77) as i32 >> 8
}

fn is_light(px: &[u32]) -> bool {
    let mut some: Vec<i32> = px.iter().step_by(17).map(|&p| lightness(p)).collect();
    let mid = some.len() / 2;
    !some.is_empty() && *some.select_nth_unstable(mid).1 > 140
}

/// Where the group at the right end begins in a picture of a bar that is `w` wide: left of it there are more than `gap`
/// columns with nothing in them. In something, more than one row in `fine` has another colour than most of its row has, and
/// not all of them: that is only the light under the mouse. None: there is no such gap.
fn group(px: &[u32], w: usize, gap: usize, fine: usize, ours: impl Fn(usize) -> bool) -> Option<usize> {
    let h = px.len() / w;
    // not the outer rows: the bar has a line there
    let rows: Vec<(Vec<i32>, i32)> = px.chunks_exact(w).skip(h / 6).take(h - 2 * (h / 6)).map(|row| {
        let row: Vec<i32> = row.iter().map(|&p| lightness(p)).collect();
        let most = *row.clone().select_nth_unstable(w / 2).1;
        (row, most)
    }).collect();
    let used = |x: usize| {
        let column = || rows.iter().map(|r| r.0[x]);
        !ours(x) && column().max() > column().min().map(|v| v + 30) && rows.iter().filter(|(row, most)| (row[x] - most).abs() > 30).count() > h / fine
    };
    let (mut begin, mut empty) = (w, 0);
    for x in (0..w).rev() {
        (begin, empty) = if used(x) { (x, 0) } else { (begin, empty + 1) };
        if empty > gap { return Some(begin); }
    }
    None
}

/// The main bar keeps a hidden "Shell_TrayWnd" with the place of its tray in it.
pub fn of_main(bar: HWND) -> Option<i32> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetWindowThreadProcessId};
    let pid = |h| {
        let mut p = 0;
        unsafe { GetWindowThreadProcessId(h, &mut p) };
        p
    };
    // Explorer may have one of its own
    let host = crate::bar::windows(w!("Shell_TrayWnd")).find(|&h| pid(h) == pid(bar))?;
    crate::bar::area(unsafe { FindWindowExW(host, null_mut(), w!("TrayNotifyWnd"), std::ptr::null()) }).map(|a| a.x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_tray_on_a_picture_of_the_bar() {
        let (w, h) = (400, 48);
        // a bar that gets lighter towards the bottom, with a line at its top edge
        let mut px: Vec<u32> = (0..w * h).map(|i| if i < w { 0xFF_FFFF } else { (i / w / 2) as u32 * 0x01_0101 }).collect();
        assert_eq!(group(&px, w, 40, 36, |_| false), Some(w)); // nothing on it
        let mut draw = |from: usize, to: usize| for y in 16..32 { for x in (from..to).step_by(3) { px[y * w + x] = 0xE0_E0E0; } };
        draw(340, 390); // the clock
        draw(310, 325); // an icon beside it
        draw(200, 300); // our meter
        assert_eq!(group(&px, w, 40, 36, |_| false), Some(200)); // the other mods take it for a part of the tray: good
        assert_eq!(group(&px, w, 40, 36, |x| (200..300).contains(&x)), Some(310));
        assert!(!is_light(&px));
        for p in &mut px { *p = !*p & 0xFF_FFFF; } // a light bar
        assert_eq!(group(&px, w, 40, 36, |x| (200..300).contains(&x)), Some(310));
        assert!(is_light(&px));
    }
}
