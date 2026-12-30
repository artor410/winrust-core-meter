//! The picture of the meter: bars for the cores and small texts in two lines, on nothing.
use crate::bar::Area;
use crate::sensors::Reading;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow};
use windows_sys::w;

const TALL: i32 = 18; // logical pixels, scaled with the bar. The bars are as big as those of WinRust's own CPU meter
const BETWEEN: i32 = 9; // from the bars to the texts, and from column to column
const TRACK: f32 = 0.2; // how much of the part above the load shows
const FULL: u8 = 95; // percent: from here on a value has another colour
const HOT: u32 = 0xFF_7A59;

/// A picture with transparency (premultiplied BGRA).
pub struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    pub w: i32,
    pub h: i32,
}

impl Canvas {
    pub fn new(w: i32, h: i32) -> Option<Canvas> {
        if w <= 0 || h <= 0 { return None; }
        unsafe {
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..info.bmiHeader };
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() { return None; }
            let dc = CreateCompatibleDC(null_mut());
            Some(Canvas { dc, bitmap, old: SelectObject(dc, bitmap), bits: bits.cast(), w, h })
        }
    }

    pub fn px(&mut self) -> &mut [u32] {
        // the bitmap has w * h pixels and lives as long as self
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize) }
    }

    /// What is on this part of the screen.
    pub fn of_screen(a: Area) -> Option<Canvas> {
        let c = Canvas::new(a.w, a.h)?;
        unsafe {
            let screen = GetDC(null_mut());
            let done = BitBlt(c.dc, 0, 0, a.w, a.h, screen, a.x, a.y, SRCCOPY);
            ReleaseDC(null_mut(), screen);
            GdiFlush();
            (done != 0).then_some(c)
        }
    }

    /// A bar with round ends: `track` all over it, and `color` from the bottom up to `high`.
    fn bar(&mut self, r: Area, high: i32, color: u32, track: u32) {
        let (cw, ch) = (self.w, self.h);
        let px = self.px();
        for y in r.y.max(0)..(r.y + r.h).min(ch) {
            let (top, bottom) = (y - r.y, r.y + r.h - 1 - y);
            for x in r.x.max(0)..(r.x + r.w).min(cw) {
                let side = (x - r.x).min(r.x + r.w - 1 - x);
                let round = |end: i32| if r.w > 2 && side + end < r.w / 3 { 0.7 } else { 1.0 };
                let filled = bottom < high;
                // the load has a round top of its own
                let end = if filled { (high - 1 - bottom).min(bottom) } else { top };
                px[(y * cw + x) as usize] = if filled { ink(color, round(end)) } else { ink(track, TRACK * round(end)) };
            }
        }
    }

    pub fn show(&self, hwnd: HWND, x: i32, y: i32) {
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        let (at, size, from) = (POINT { x, y }, SIZE { cx: self.w, cy: self.h }, POINT { x: 0, y: 0 });
        unsafe { UpdateLayeredWindow(hwnd, null_mut(), &at, &size, self.dc, &from, 0, &blend, ULW_ALPHA) };
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

/// `color` (0xRRGGBB) as a premultiplied pixel.
fn ink(color: u32, seen: f32) -> u32 {
    let part = |shift: u32| (((color >> shift & 255) as f32 * seen).round() as u32) << shift;
    ((seen * 255.0).round() as u32) << 24 | part(16) | part(8) | part(0)
}

/// How wide a bar is and how far the next one begins, in logical pixels: many cores get thin ones.
fn pitch(cores: usize) -> (i32, i32) {
    match cores { 0..=16 => (3, 4), 17..=32 => (2, 3), _ => (1, 2) }
}

/// The filled part of a bar. A sleeping core still shows a little, so that the bars can be counted.
fn height(load: u8, tall: i32, least: i32) -> i32 {
    ((tall * i32::from(load.min(100)) + 50) / 100).max(least)
}

struct Font(HFONT);

impl Font {
    fn new(dpi: i32) -> Font {
        Font(unsafe { CreateFontW(-12 * dpi / 96, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, ANTIALIASED_QUALITY as u32, 0, w!("Segoe UI")) })
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        unsafe { DeleteObject(self.0) };
    }
}

fn utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

/// Two texts stand above each other, the next two beside them. Each column has room for the longest value there can be: the meter
/// changes its width only with the settings.
fn columns(texts: &[(String, Option<u8>)], dpi: i32) -> Vec<i32> {
    if texts.is_empty() { return vec![]; }
    unsafe {
        let (dc, font) = (CreateCompatibleDC(null_mut()), Font::new(dpi));
        let old = SelectObject(dc, font.0);
        let wide = |t: &(String, Option<u8>)| {
            let (s, mut size) = (utf16(&format!("{} 100%", t.0)), SIZE::default());
            GetTextExtentPoint32W(dc, s.as_ptr(), s.len() as i32, &mut size);
            size.cx + 1
        };
        let all = texts.chunks(2).map(|two| two.iter().map(wide).max().unwrap_or(0)).collect();
        SelectObject(dc, old);
        DeleteDC(dc);
        all
    }
}

fn bars_width(bars: usize, dpi: i32) -> i32 {
    let (wide, step) = pitch(bars);
    let px = |v: i32| (v * dpi / 96).max(1);
    if bars == 0 { 0 } else { (bars as i32 - 1) * px(step) + px(wide) }
}

pub fn width(r: &Reading, dpi: i32) -> i32 {
    let parts: Vec<i32> = columns(&r.texts, dpi).into_iter().chain([bars_width(r.bars.len(), dpi)]).filter(|&w| w > 0).collect();
    parts.iter().sum::<i32>() + (parts.len() as i32 - 1).max(0) * (BETWEEN * dpi / 96)
}

/// What the picture depends on.
#[derive(Clone, PartialEq)]
pub struct Scene {
    pub reading: Reading,
    pub w: i32,
    pub h: i32,
    pub dpi: i32,
    pub ink: u32, // 0xRRGGBB, of the text
    pub accent: u32, // of the bars
}

pub fn paint(s: &Scene) -> Option<Canvas> {
    let mut c = Canvas::new(s.w, s.h)?;
    let px = |v: i32| (v * s.dpi / 96).max(1);
    let n = s.reading.bars.len();
    text(&mut c, s, if n == 0 { 0 } else { bars_width(n, s.dpi) + px(BETWEEN) });
    // almost nothing, but enough for the mouse to find the whole meter
    for p in c.px().iter_mut().filter(|p| **p == 0) { *p = 0x0100_0000; }
    let ((wide, step), tall) = (pitch(n), px(TALL).min(s.h));
    let top = (s.h - tall) / 2;
    for (i, &load) in s.reading.bars.iter().enumerate() {
        let (x, high) = (i as i32 * px(step), height(load, tall, px(2)));
        c.bar(Area { x, y: top, w: px(wide), h: tall }, high, s.accent, s.ink);
    }
    Some(c)
}

/// The texts, first in white on black: how light a pixel got is how much ink it has.
fn text(c: &mut Canvas, s: &Scene, mut x: i32) {
    let (mid, line) = (s.h / 2, 16 * s.dpi / 96);
    let mut hot = vec![]; // the values that stand out
    unsafe {
        let font = Font::new(s.dpi);
        let old = SelectObject(c.dc, font.0);
        SetBkMode(c.dc, TRANSPARENT as i32);
        SetTextColor(c.dc, 0xFF_FFFF);
        for (two, wide) in s.reading.texts.chunks(2).zip(columns(&s.reading.texts, s.dpi)) {
            for (i, (name, value)) in two.iter().enumerate() {
                let top = if two.len() == 1 { mid - line / 2 } else { mid - line + i as i32 * line };
                let mut r = RECT { left: x, top, right: x + wide, bottom: top + line };
                let number = value.map_or("\u{2013}".into(), |v| format!("{v}%"));
                for (t, side) in [(utf16(name), DT_LEFT), (utf16(&number), DT_RIGHT)] {
                    DrawTextW(c.dc, t.as_ptr(), t.len() as i32, &mut r, side | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX);
                }
                if value.is_some_and(|v| v >= FULL) { hot.push(r); }
            }
            x += wide + BETWEEN * s.dpi / 96;
        }
        GdiFlush();
        SelectObject(c.dc, old);
    }
    let w = c.w;
    for (i, p) in c.px().iter_mut().enumerate() {
        let (x, y) = (i as i32 % w, i as i32 / w);
        let full = hot.iter().any(|r| (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y));
        *p = ink(if full { HOT } else { s.ink }, (*p >> 8 & 255) as f32 / 255.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(bars: &[u8], texts: &[&str], value: u8, dpi: i32) -> Scene {
        let reading = Reading { bars: bars.into(), texts: texts.iter().map(|&t| (t.into(), Some(value))).collect() };
        Scene { w: width(&reading, dpi), reading, h: 48 * dpi / 96, dpi, ink: 0xFF_FFFF, accent: 0x00_80FF }
    }

    #[test]
    fn a_bar_is_as_high_as_the_load() {
        assert_eq!([0, 5, 50, 100, 255].map(|l| height(l, 18, 2)), [2, 2, 9, 18, 18]);
    }

    #[test]
    fn there_is_a_bar_for_each_core() {
        for dpi in [96, 144] {
            for n in [1, 6, 8, 12, 24, 64] {
                let s = scene(&vec![100; n], &["CPU", "RAM"], 50, dpi);
                let (end, row) = (bars_width(n, dpi), (s.h / 2 * s.w) as usize);
                let line: Vec<bool> = paint(&s).unwrap().px()[row..row + end as usize].iter().map(|&p| p == 0xFF00_80FF).collect();
                let bars = line.iter().enumerate().filter(|&(i, &on)| on && (i == 0 || !line[i - 1])).count();
                assert_eq!(bars, n, "{n} cores at {dpi} dpi");
            }
        }
    }

    #[test]
    fn two_texts_share_a_column() {
        let wide = |texts: &[&str]| scene(&[], texts, 0, 96).w;
        assert!(wide(&["CPU", "RAM"]) < wide(&["CPU", "RAM", "GPU"]));
        assert_eq!(wide(&["CPU", "RAM", "GPU", "VRAM"]), wide(&["CPU", "RAM"]) + BETWEEN + wide(&["GPU", "VRAM"]));
        assert_eq!(scene(&[0; 6], &[], 0, 96).w, 23);
        assert!(paint(&scene(&[], &[], 0, 96)).is_none()); // everything is off
    }

    #[test]
    fn every_text_gets_drawn_and_a_full_one_stands_out() {
        let red = |value| {
            let s = scene(&[0; 6], &["CPU", "RAM", "GPU", "VRAM", "C:"], value, 96);
            let mut c = paint(&s).unwrap();
            assert!((s.w - 10..s.w).any(|x| (0..48).any(|y| c.px()[(y * s.w + x) as usize] >> 24 > 100)));
            c.px().iter().any(|&p| p >> 24 > 200 && (p >> 16 & 255) > (p & 255) + 60)
        };
        assert_eq!([50, FULL - 1, FULL, 100].map(red), [false, false, true, true]);
    }

    #[test]
    fn a_colour_is_premultiplied() {
        assert_eq!([ink(0xFF_8000, 1.0), ink(0xFF_FFFF, 0.0), ink(0xFF_0000, 0.5)], [0xFFFF_8000, 0, 0x8080_0000]);
    }
}
