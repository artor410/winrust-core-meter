//! Reads what the settings ask for, and nothing else, and makes the bars and texts of the meter out of it.
use crate::cpu::{self, Meter};
use crate::disk::Disk;
use crate::gpu::Gpu;
use crate::net::{self, Net};
use crate::settings::{Cores, Settings, Show};

const FULL: u8 = 95; // percent: from here on a value stands out
const MANY: usize = 16; // cores: with more, `auto` shows one bar for all

/// What the meter shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub bars: Vec<u8>, // of the processor
    pub columns: Vec<Vec<Item>>, // of one or two
    pub bars_at: usize, // so many columns are left of the bars
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub label: String,
    pub graph: Option<u8>, // one bar
    pub text: Option<Text>,
    pub full: bool, // it stands out
}

#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    pub value: String,
    pub room: &'static str, // the widest value there can be: the meter changes its width only with the settings
    pub right: bool, // where in its room it stands
}

impl Text {
    /// None: the disk or the card is not there.
    fn percent(value: Option<u8>) -> Text {
        // 100 stands out by itself and does without the sign, else every value would need the room for it
        let text = value.map_or("\u{2013}".into(), |v| if v >= 100 { "100".into() } else { format!("{v}%") });
        Text { value: text, room: "99%", right: true }
    }

    fn speed(n: u64) -> Text {
        Text { value: net::short(n), room: "888K", right: false }
    }
}

/// Whether a load is one to notice. A busy graphics card is not: in a game it is meant to be.
fn is_full(label: &str, value: Option<u8>) -> bool {
    label != "GPU" && value.is_some_and(|v| v >= FULL)
}

fn item(label: &str, show: Show, value: Option<u8>) -> Option<Item> {
    show.is_on().then(|| Item {
        label: label.into(),
        graph: show.graph().then_some(value.unwrap_or(0)),
        text: show.text().then(|| Text::percent(value)),
        full: is_full(label, value),
    })
}

pub struct Sensors {
    cpu: Meter,
    disk: Option<Disk>,
    gpu: Option<(usize, Gpu)>, // its number in the settings
    net: Option<Net>,
    retry: u32, // so many samples to wait before looking again for something that is not there
}

impl Sensors {
    pub fn new() -> Sensors {
        Sensors { cpu: Meter::new(), disk: None, gpu: None, net: None, retry: 0 }
    }

    /// The load since the last call.
    pub fn sample(&mut self, set: &Settings) -> Reading {
        let cpu = self.cpu.sample();
        let (want_disk, want_gpu) = (set.disk.is_on(), set.gpu.is_on() || set.vram.is_on());
        // what is off, or another one now, is let go
        self.disk = self.disk.take().filter(|d| want_disk && d.letter == set.drive);
        self.gpu = self.gpu.take().filter(|g| want_gpu && g.0 == set.card);
        let missing = want_disk && self.disk.is_none() || want_gpu && self.gpu.is_none();
        self.retry = if missing { self.retry.saturating_sub(1) } else { 0 };
        if missing && self.retry == 0 {
            if want_disk && self.disk.is_none() { self.disk = Disk::open(set.drive); }
            if want_gpu && self.gpu.is_none() { self.gpu = Gpu::open(set.card).map(|g| (set.card, g)); }
            self.retry = 10;
        }
        let disk = self.disk.as_mut().and_then(Disk::sample);
        if disk.is_none() { self.disk = None; }
        let (gpu, vram) = self.gpu.as_mut().map_or((None, None), |(_, g)| (g.load(), g.memory()));
        if gpu.is_none() { self.gpu = None; }

        if !set.net { self.net = None; }

        let mut r = Reading::default();
        let mut open = false; // the last column takes one more
        for name in set.order {
            if name == "cpu" && set.cpu.graph() {
                r.bars = bars(set.cores, cpu.cores.clone(), cpu.cpu);
                (r.bars_at, open) = (r.columns.len(), false);
            }
            let new = match name {
                "cpu" if set.cpu.text() => item("CPU", Show::Text, Some(cpu.cpu)),
                "ram" => item("RAM", set.ram, Some(cpu::memory())),
                "gpu" => item("GPU", set.gpu, gpu),
                "vram" => item("VRAM", set.vram, vram),
                "disk" => item(&format!("{}:", set.drive), set.disk, disk),
                "net" if set.net => {
                    r.columns.push(self.network(set));
                    open = false;
                    None
                }
                _ => None,
            };
            let Some(new) = new else { continue };
            match r.columns.last_mut().filter(|_| open) { Some(last) => last.push(new), None => r.columns.push(vec![new]) }
            open = !open;
        }
        r
    }

    fn network(&mut self, set: &Settings) -> Vec<Item> {
        let (down, up) = self.net.get_or_insert_with(Net::new).sample();
        let unit = if set.bits { 8 } else { 1 };
        [("\u{2191}", up), ("\u{2193}", down)].map(|(label, n)| Item { label: label.into(), graph: None, text: Some(Text::speed(n * unit)), full: false }).into()
    }
}

fn bars(how: Cores, cores: Vec<u8>, all: u8) -> Vec<u8> {
    match how {
        Cores::One => vec![all],
        Cores::Auto if cores.len() > MANY => vec![all],
        Cores::Auto | Cores::Each => cores,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_cores_become_one_bar_unless_asked_for() {
        let show = |how, n| bars(how, vec![9; n], 50);
        assert_eq!(show(Cores::Auto, 16), [9; 16]);
        assert_eq!(show(Cores::Auto, 17), [50]);
        assert_eq!(show(Cores::Each, 64), [9; 64]);
        assert_eq!(show(Cores::One, 6), [50]);
    }

    #[test]
    fn a_full_value_stands_out_and_needs_no_more_room() {
        let show = |v| { let i = item("RAM", Show::Text, v).unwrap(); (i.text.unwrap().value, i.full) };
        assert_eq!([Some(7), Some(94), Some(95), Some(100), None].map(show),
            [("7%", false), ("94%", false), ("95%", true), ("100", true), ("\u{2013}", false)].map(|(t, f)| (t.to_string(), f)));
        assert!(!item("GPU", Show::Both, Some(100)).unwrap().full && item("VRAM", Show::Both, Some(100)).unwrap().full);
    }

    #[test]
    fn only_what_is_switched_on_is_read_and_shown() {
        let mut s = Sensors::new();
        let names = |r: &Reading| r.columns.iter().flatten().map(|t| t.label.clone()).collect::<Vec<_>>();
        let first = s.sample(&Settings::parse(""));
        assert!(names(&first) == ["RAM"] && !first.bars.is_empty());
        assert!(s.disk.is_none() && s.gpu.is_none() && s.net.is_none());
        let all = s.sample(&Settings::parse("cpu = both\ngpu = text\nvram = graph\ndisk = both\nnet = on"));
        assert_eq!(names(&all), ["CPU", "RAM", "GPU", "VRAM", "C:", "\u{2191}", "\u{2193}"]);
        let how: Vec<_> = all.columns.iter().flatten().map(|i| (i.graph.is_some(), i.text.is_some())).collect();
        assert_eq!(how, [(false, true), (false, true), (false, true), (true, false), (true, true), (false, true), (false, true)]);
        let gone = s.sample(&Settings::parse("cpu = text\nram = off\ndisk = text\ndrive = ?\ngpu = text\ncard = 99"));
        assert!(gone.bars.is_empty() && gone.columns[0][1].text == Some(Text::percent(None)));
        s.sample(&Settings::parse(""));
        assert!(s.disk.is_none() && s.gpu.is_none() && s.net.is_none());
    }

    #[test]
    fn everything_stands_in_the_order_of_the_settings() {
        let mut s = Sensors::new();
        let mut show = |order: &str| {
            let r = s.sample(&Settings::parse(&format!("order = {order}\nram = text\ngpu = text\nvram = text\ndisk = text\nnet = on")));
            (r.bars_at, r.columns.iter().map(|c| c.iter().map(|i| i.label.clone()).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join(", "))
        };
        assert_eq!(show(""), (0, "RAM GPU, VRAM C:, \u{2191} \u{2193}".into()));
        assert_eq!(show("ram gpu vram disk net cpu"), (3, "RAM GPU, VRAM C:, \u{2191} \u{2193}".into()));
        assert_eq!(show("net disk cpu"), (2, "\u{2191} \u{2193}, C:, RAM GPU, VRAM".into()));
    }
}
