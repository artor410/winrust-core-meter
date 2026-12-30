//! The right-click menu, and starting with Windows.
use crate::lang::{self, Lang};
use crate::settings::{self, Cores, Monitors, Settings, Show};
use crate::{bar, disk, gpu};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

const RUN: *const u16 = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const NAME: *const u16 = w!("WinRust Core Meter");

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub fn autostart() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, null_mut(), null_mut(), null_mut()) == 0 }
}

pub fn set_autostart(on: bool) {
    unsafe {
        if !on {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME);
        } else if let Ok(exe) = std::env::current_exe() {
            let v = wide(&format!("\"{}\"", exe.display()));
            RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ, v.as_ptr().cast(), v.len() as u32 * 2);
        }
    }
}

/// Menus follow the dark mode of Windows. The function has no name, only a number, since Windows 10 1903.
pub fn follow_dark_mode() {
    unsafe {
        let f = GetProcAddress(LoadLibraryW(w!("uxtheme.dll")), 135 as _);
        if let Some(f) = f { std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn(i32) -> i32>(f)(1); }
    }
}

/// What a click on a row does.
#[derive(Clone, Debug, PartialEq)]
enum Act {
    Set(&'static str, String),
    Every(&'static str), // what is on shows like this
    Autostart,
    File,
    Exit,
}

enum Row {
    Pick(String, bool, Act), // its text, and whether it has a tick
    Sub(String, Vec<Row>),
    Line,
}

fn set(text: impl Into<String>, on: bool, key: &'static str, word: impl Into<String>) -> Row {
    Row::Pick(text.into(), on, Act::Set(key, word.into()))
}

/// The menu. `others` is how many other bars there are, `drives` have the numbers of their disks.
fn rows(s: &Settings, l: &Lang, others: usize, cards: &[String], drives: &[(char, Option<u32>)], auto: bool) -> Vec<Row> {
    let t = |key| l.text(key);
    let mut monitors = vec![
        set(t("primary"), s.monitors == Monitors::These(1), "monitors", "primary"),
        set(t("others"), s.monitors == Monitors::Others, "monitors", "others"),
        set(t("all"), s.monitors == Monitors::All, "monitors", "all"),
    ];
    if others > 1 {
        monitors.push(Row::Line);
        monitors.extend((2..others + 2).map(|n| set(format!("{} {n}", t("monitor")), s.monitors == Monitors::These(1 << (n - 1)), "monitors", n.to_string())));
    }
    let show = |key, now: Show| vec![
        set(t("off"), now == Show::Off, key, "off"),
        set(t("graph"), now == Show::Graph, key, "graph"),
        set(t("text"), now == Show::Text, key, "text"),
        set(t("both"), now == Show::Both, key, "both"),
    ];
    // a value's own choices, below how it shows
    let with = |key, now, more: Vec<Row>| {
        let mut rows = show(key, now);
        if !more.is_empty() { rows.push(Row::Line); }
        rows.extend(more);
        rows
    };
    let cores = vec![
        set(t("cores_auto"), s.cores == Cores::Auto, "cores", "auto"),
        set(t("cores_each"), s.cores == Cores::Each, "cores", "each"),
        set(t("cores_one"), s.cores == Cores::One, "cores", "one"),
    ];
    let network = vec![
        set(t("off"), !s.net, "net", "off"),
        set(t("on"), s.net, "net", "on"),
        Row::Line,
        set("MB/s", !s.bits, "unit", "bytes"),
        set("Mb/s", s.bits, "unit", "bits"),
    ];
    let card = |(i, name): (usize, &String)| set(format!("{}: {name}", i + 1), s.card == i + 1, "card", (i + 1).to_string());
    let choice = || if cards.len() > 1 { cards.iter().enumerate().map(card).collect() } else { vec![] };
    let drive = |&(c, n): &(char, Option<u32>)| {
        let disk = n.map_or(String::new(), |n| format!("  ({} {n})", t("disk_n")));
        set(format!("{c}:{disk}"), s.drive == c, "drive", c)
    };
    let disks = if drives.len() > 1 { drives.iter().map(drive).collect() } else { vec![] };
    let mut out = vec![
        Row::Sub("CPU".into(), with("cpu", s.cpu, cores)),
        Row::Sub("RAM".into(), show("ram", s.ram)),
        Row::Sub("GPU".into(), with("gpu", s.gpu, choice())),
        Row::Sub("VRAM".into(), with("vram", s.vram, choice())),
        Row::Sub(t("disk").into(), with("disk", s.disk, disks)),
        Row::Sub(t("network").into(), network),
        Row::Sub(t("all_as").into(), vec![
            Row::Pick(t("graph").into(), false, Act::Every("graph")),
            Row::Pick(t("text").into(), false, Act::Every("text")),
            Row::Pick(t("both").into(), false, Act::Every("both")),
        ]),
        Row::Line,
    ];
    let rest = s.order.into_iter().filter(|&n| n != "cpu").collect::<Vec<_>>().join(" ");
    // whoever is in the wrong language finds it, too
    let language = if l.code == "en" { t("language").into() } else { format!("{} (Language)", t("language")) };
    let mut languages = vec![set(t("auto"), s.language.is_none(), "language", "auto"), Row::Line];
    languages.extend(lang::ALL.iter().map(|l| set(l.name, s.language == Some(l.code), "language", l.code)));
    out.extend([
        Row::Sub(t("monitor").into(), monitors),
        Row::Sub(t("position").into(), vec![
            set(t("right"), !s.left, "side", "right"),
            set(t("left"), s.left, "side", "left"),
            Row::Line,
            set(t("cpu_left"), s.order[0] == "cpu", "order", format!("cpu {rest}")),
            set(t("cpu_right"), s.order[5] == "cpu", "order", format!("{rest} cpu")),
        ]),
        Row::Sub(language, languages),
        Row::Line,
        Row::Pick(t("autostart").into(), auto, Act::Autostart),
        Row::Pick(t("open").into(), false, Act::File),
        Row::Pick(t("exit").into(), false, Act::Exit),
    ]);
    out
}

/// Makes a Windows menu; a row's number is its place in `acts`, counted from 1.
unsafe fn build(rows: &[Row], acts: &mut Vec<Act>) -> HMENU {
    unsafe {
        let menu = CreatePopupMenu();
        for r in rows {
            match r {
                Row::Line => AppendMenuW(menu, MF_SEPARATOR, 0, null()),
                Row::Sub(text, rows) => AppendMenuW(menu, MF_POPUP, build(rows, acts) as usize, wide(text).as_ptr()),
                Row::Pick(text, on, act) => {
                    acts.push(act.clone());
                    AppendMenuW(menu, if *on { MF_CHECKED } else { MF_STRING }, acts.len(), wide(text).as_ptr())
                }
            };
        }
        menu
    }
}

/// Opens the menu at the mouse and does what is picked. True: the meter is to end.
pub fn ask(hwnd: HWND) -> bool {
    let set = Settings::read();
    let l = set.lang();
    let cards: Vec<String> = gpu::cards().into_iter().map(|c| c.name).collect();
    let drives: Vec<_> = disk::letters().into_iter().map(|c| (c, disk::number(c))).collect();
    let rows = rows(&set, l, bar::all().len() - 1, &cards, &drives, autostart());
    let mut acts = vec![];
    let picked = unsafe {
        let menu = build(&rows, &mut acts);
        let mut p = POINT::default();
        GetCursorPos(&mut p);
        SetForegroundWindow(hwnd); // without this a click elsewhere does not close the menu
        let picked = TrackPopupMenu(menu, if l.code == "ar" { TPM_LAYOUTRTL } else { 0 } | TPM_RETURNCMD | TPM_NONOTIFY | TPM_BOTTOMALIGN, p.x, p.y, 0, hwnd, null());
        DestroyMenu(menu); // the ones in it, too
        picked as usize
    };
    match picked.checked_sub(1).and_then(|i| acts.get(i)) {
        Some(Act::Set(key, word)) => _ = settings::set(key, word),
        Some(Act::Every(word)) => {
            for (key, now) in settings::Settings::read().values() { if now.is_on() { let _ = settings::set(key, word); } }
        }
        Some(Act::Autostart) => set_autostart(!autostart()),
        Some(Act::File) => {
            settings::prepare();
            settings::translate();
            if let Some(f) = settings::file() {
                let f = wide(&format!("\"{}\"", f.display()));
                unsafe { ShellExecuteW(null_mut(), w!("open"), w!("notepad.exe"), f.as_ptr(), null(), SW_SHOWNORMAL) };
            }
        }
        Some(Act::Exit) => return true,
        None => {}
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat<'a>(rows: &'a [Row], out: &mut Vec<(&'a str, bool, &'a Act)>) {
        for r in rows {
            match r {
                Row::Pick(text, on, act) => out.push((text, *on, act)),
                Row::Sub(_, rows) => flat(rows, out),
                Row::Line => {}
            }
        }
    }

    #[test]
    fn each_row_sets_what_it_says() {
        let cards = ["Big".to_string(), "Small".to_string()];
        let drives = [('C', Some(4)), ('D', None)];
        for l in &lang::ALL {
            let start = Settings::parse("");
            let all = rows(&start, l, 2, &cards, &drives, false);
            let mut picks = vec![];
            flat(&all, &mut picks);
            for (text, on, act) in picks {
                let Act::Set(key, word) = act else { continue };
                // a row with a tick is how it is now
                let after = Settings::parse(&format!("{key} = {word}"));
                assert_eq!(on, after == start, "{text}");
            }
        }
    }

    #[test]
    fn there_is_no_choice_where_there_is_only_one() {
        let count = |cards: &[String], drives: &[(char, Option<u32>)], others| {
            let all = rows(&Settings::parse(""), &lang::ALL[0], others, cards, drives, false);
            let mut picks = vec![];
            flat(&all, &mut picks);
            picks.iter().filter(|p| matches!(p.2, Act::Set("card" | "drive", _)) || p.0.starts_with("Monitor ")).count()
        };
        assert_eq!(count(&["One".into()], &[('C', None)], 1), 0);
        assert_eq!(count(&["One".into(), "Two".into()], &[('C', None), ('D', None)], 2), 8); // the cards are below GPU and VRAM
    }
}
