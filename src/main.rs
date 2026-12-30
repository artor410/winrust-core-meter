//! Core Meter: the load of the processor's cores, RAM, graphics card, disk and network on the WinRust taskbar. Its windows are its own, over the bar.
//!   core-meter.exe                     runs (a second one ends at once)
//!   core-meter.exe --autostart on|off  starts with Windows, or no longer
//!   core-meter.exe --quit              ends the one that runs
//!   core-meter.exe --uninstall         ends it and takes back what it wrote: the autostart entry and the settings
#![windows_subsystem = "windows"]
mod bar;
mod cpu;
mod disk;
mod draw;
mod gpu;
mod lang;
mod menu;
mod net;
mod sensors;
mod settings;
mod tray;

use bar::Spot;
use draw::Scene;
use sensors::{Reading, Sensors};
use settings::Settings;
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use tray::Edge;
use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

const CLASS: *const u16 = w!("CoreMeter");
const TICK: usize = 1;
const TICK_MS: u32 = 250; // so soon the meter follows the bar
const EVERY: u32 = 4; // ticks from one measurement to the next

/// The meter on one of the bars.
struct View {
    hwnd: HWND,
    bar: HWND,
    edge: Edge,
    spot: Option<Spot>,
    scene: Option<Scene>, // what the window shows
}

impl View {
    fn new() -> View {
        let style = WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
        let hwnd = unsafe { CreateWindowExW(style, CLASS, w!("Core Meter"), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), GetModuleHandleW(null()), null()) };
        View { hwnd, bar: null_mut(), edge: Edge::default(), spot: None, scene: None }
    }

    fn hide(&mut self) {
        if self.spot.take().is_some() { unsafe { ShowWindow(self.hwnd, SW_HIDE) }; }
    }

    fn update(&mut self, i: usize, bar: HWND, set: &Settings, reading: &Reading, colors: &Colors) {
        if self.bar != bar { (self.bar, self.edge) = (bar, Edge::default()); }
        let Some(spot) = bar::place(i, bar, self.hwnd, set, &mut self.edge, |dpi| draw::width(reading, dpi)) else { return self.hide() };
        let ink = colors.text.unwrap_or(if spot.light { 0x1A_1A1A } else { 0xFF_FFFF });
        let scene = Scene { reading: reading.clone(), w: spot.area.w, h: spot.area.h, dpi: spot.dpi, ink, accent: colors.accent.unwrap_or(ink) };
        if self.spot != Some(spot) || self.scene.as_ref() != Some(&scene) {
            let Some(picture) = draw::paint(&scene) else { return self.hide() };
            picture.show(self.hwnd, spot.area.x, spot.area.y);
            (self.spot, self.scene) = (Some(spot), Some(scene));
        }
        bar::raise(self.hwnd, bar);
    }
}

/// The colours the user chose in WinRust, as 0xRRGGBB.
#[derive(Debug, Default, PartialEq)]
struct Colors {
    text: Option<u32>,
    accent: Option<u32>,
}

impl Colors {
    fn read() -> Colors {
        let file = std::env::var_os("ProgramData").map(|d| std::path::PathBuf::from(d).join(r"WinRust\colors.txt"));
        Colors::parse(&file.and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default())
    }

    fn parse(text: &str) -> Colors {
        let get = |key: &str| {
            let hex = text.split(['\n', ';']).filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == key)?.1;
            u32::from_str_radix(hex.trim(), 16).ok().filter(|&v| v <= 0xFF_FFFF)
        };
        Colors { text: get("text"), accent: get("accent") }
    }
}

struct App {
    views: Vec<View>, // the first one is the main bar's and always there: it has the timer
    sensors: Sensors,
    reading: Reading,
    set: Settings,
    colors: Colors,
    ticks: u32,
}

impl App {
    fn tick(&mut self) {
        self.ticks = self.ticks.wrapping_add(1);
        if self.ticks.is_multiple_of(EVERY) {
            (self.set, self.colors) = (Settings::read(), Colors::read());
            self.reading = self.sensors.sample(&self.set);
        }
        if self.ticks < EVERY { return; } // nothing measured yet
        let bars = bar::all();
        while self.views.len() < bars.len() { self.views.push(View::new()); }
        for (i, v) in self.views.iter_mut().enumerate() {
            match bars.get(i).copied().flatten().filter(|_| self.set.wants(i, bars.len())) {
                Some(bar) => v.update(i, bar, &self.set, &self.reading, &self.colors),
                None => v.hide(),
            }
        }
    }
}

thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER if wp == TICK => APP.with(|a| if let Ok(mut a) = a.try_borrow_mut() && let Some(a) = a.as_mut() { a.tick() }),
        WM_RBUTTONUP => if menu::ask(hwnd) { unsafe { PostQuitMessage(0) } },
        WM_CLOSE | WM_ENDSESSION => unsafe { PostQuitMessage(0) },
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    0
}

/// Ends the one that runs.
fn quit() {
    if let Some(h) = bar::windows(CLASS).next() { unsafe { PostMessageW(h, WM_CLOSE, 0, 0) }; }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => run(),
        ["--autostart", "on"] => menu::set_autostart(true),
        ["--autostart", "off"] => menu::set_autostart(false),
        ["--quit"] => quit(),
        ["--uninstall"] => {
            quit();
            menu::set_autostart(false);
            if let Some(f) = settings::file() {
                let _ = std::fs::remove_file(&f);
                let _ = f.parent().map(std::fs::remove_dir); // only when nothing else is in it
            }
        }
        _ => std::process::exit(2),
    }
}

fn run() {
    unsafe {
        CreateMutexW(null(), 0, w!("winrust-core-meter"));
        if GetLastError() == ERROR_ALREADY_EXISTS { return; }
        settings::prepare();
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        menu::follow_dark_mode();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: GetModuleHandleW(null()), hCursor: LoadCursorW(null_mut(), IDC_ARROW), lpszClassName: CLASS, ..std::mem::zeroed() });
        let first = View::new();
        SetTimer(first.hwnd, TICK, TICK_MS, None);
        APP.set(Some(App { views: vec![first], sensors: Sensors::new(), reading: Reading::default(), set: Settings::read(), colors: Colors::read(), ticks: 0 }));
        let mut m = MSG::default();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 { DispatchMessageW(&m); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_come_from_the_file_winrust_writes() {
        assert_eq!(Colors::parse("active=333333\naccent=B0B0B0\n"), Colors { text: None, accent: Some(0xB0_B0B0) });
        assert_eq!(Colors::parse("text=ffffff;accent=junk"), Colors { text: Some(0xFF_FFFF), accent: None });
        assert_eq!(Colors::parse(""), Colors::default());
    }
}
