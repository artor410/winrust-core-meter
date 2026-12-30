//! Reads what the settings ask for, and nothing else, and makes the bars, graphs and texts of the meter out of it.
use crate::cpu::{self, Meter};
use crate::disk::Disk;
use crate::gpu::Gpu;
use crate::net::{self, Net};
use crate::settings::{Cores, Settings, Show};

const FULL: u8 = 95; // percent: from here on a value stands out
const MANY: usize = 16; // cores: with more, `auto` shows one bar for all
const QUIET: u64 = 200_000; // bytes a second: the graph of a slower network stays low
pub const SAMPLES: usize = 6; // in a graph, as in WinRust's own CPU meter

/// The last loads in percent, the newest one at the end.
pub type Graph = [u8; SAMPLES];

/// What the meter shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub bars: Vec<u8>, // of the processor
    pub columns: Vec<Vec<Item>>, // of one or two
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub label: String,
    pub graph: Option<Graph>,
    pub text: Option<Text>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    pub value: String,
    pub room: &'static str, // the widest value there can be: the meter changes its width only with the settings
    pub right: bool, // where in its room it stands
    pub full: bool,
}

impl Text {
    /// None: the disk or the card is not there.
    fn percent(value: Option<u8>) -> Text {
        // 100 stands out by itself and does without the sign, else every value would need the room for it
        let text = value.map_or("\u{2013}".into(), |v| if v >= 100 { "100".into() } else { format!("{v}%") });
        Text { value: text, room: "99%", right: true, full: is_full(value) }
    }

    fn speed(n: u64) -> Text {
        Text { value: net::short(n), room: "888K", right: false, full: false }
    }
}

fn is_full(value: Option<u8>) -> bool {
    value.is_some_and(|v| v >= FULL)
}

/// Whether the newest sample of a graph stands out.
pub fn ends_full(g: &Graph) -> bool {
    is_full(g.last().copied())
}

pub struct Sensors {
    cpu: Meter,
    disk: Option<Disk>,
    gpu: Option<(usize, Gpu)>, // its number in the settings
    net: Option<Net>,
    retry: u32, // so many samples to wait before looking again for something that is not there
    loads: [Graph; 4], // RAM, GPU, VRAM, disk
    speeds: [[u64; SAMPLES]; 2], // down and up
}

impl Sensors {
    pub fn new() -> Sensors {
        Sensors { cpu: Meter::new(), disk: None, gpu: None, net: None, retry: 0, loads: Default::default(), speeds: Default::default() }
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

        let drive = format!("{}:", set.drive);
        let values = [(set.ram, "RAM", Some(cpu::memory())), (set.gpu, "GPU", gpu), (set.vram, "VRAM", vram), (set.disk, &drive, disk)];
        let mut items = vec![];
        if set.cpu.text() { items.push(Item { label: "CPU".into(), graph: None, text: Some(Text::percent(Some(cpu.cpu))) }); }
        for ((show, label, value), graph) in values.into_iter().zip(&mut self.loads) {
            push(graph, value.unwrap_or(0));
            items.extend(item(label, show, *graph, || Text::percent(value)));
        }
        let mut columns: Vec<Vec<Item>> = items.chunks(2).map(<[Item]>::to_vec).collect();
        if set.net.is_on() { columns.push(self.network(set)); } else { self.net = None; }
        Reading { bars: if set.cpu.graph() { bars(set.cores, cpu.cores, cpu.cpu) } else { vec![] }, columns }
    }

    fn network(&mut self, set: &Settings) -> Vec<Item> {
        let (down, up) = self.net.get_or_insert_with(Net::new).sample();
        let unit = if set.bits { 8 } else { 1 };
        let one = |(label, now, last): (&str, u64, &mut [u64; SAMPLES])| {
            push(last, now);
            item(label, set.net, scaled(last), || Text::speed(now * unit))
        };
        let [downs, ups] = &mut self.speeds;
        [("\u{2193}", down, downs), ("\u{2191}", up, ups)].into_iter().filter_map(one).collect()
    }
}

fn push<T: Copy>(all: &mut [T; SAMPLES], new: T) {
    all.rotate_left(1);
    all[SAMPLES - 1] = new;
}

fn item(label: &str, show: Show, graph: Graph, text: impl Fn() -> Text) -> Option<Item> {
    show.is_on().then(|| Item { label: label.into(), graph: show.graph().then_some(graph), text: show.text().then(text) })
}

/// A network has no 100 %: the fastest of the last seconds is almost the whole height, so that it never looks like an alarm.
fn scaled(speeds: &[u64; SAMPLES]) -> Graph {
    let top = speeds.iter().copied().max().unwrap_or(0).max(QUIET);
    speeds.map(|s| (s as f64 / top as f64 * 90.0) as u8)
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
        let show = |v| (Text::percent(v).value, Text::percent(v).full);
        assert_eq!([Some(7), Some(94), Some(95), Some(100), None].map(show),
            [("7%", false), ("94%", false), ("95%", true), ("100", true), ("\u{2013}", false)].map(|(t, f)| (t.to_string(), f)));
    }

    #[test]
    fn the_graph_of_the_network_grows_with_its_speed() {
        assert_eq!(scaled(&[0, 0, 0, 0, 0, 20_000]), [0, 0, 0, 0, 0, 9]); // a little noise stays low
        let fast = scaled(&[0, 0, 1_000_000, 5_000_000, 10_000_000, 5_000_000]);
        assert_eq!(fast, [0, 0, 9, 45, 90, 45]);
        assert!(!ends_full(&fast) && ends_full(&[0, 0, 0, 0, 0, 95]));
        let mut g = [1, 2, 3, 4, 5, 6];
        push(&mut g, 7);
        assert_eq!(g, [2, 3, 4, 5, 6, 7]);
    }

    #[test]
    fn only_what_is_switched_on_is_read_and_shown() {
        let mut s = Sensors::new();
        let names = |r: &Reading| r.columns.iter().flatten().map(|t| t.label.clone()).collect::<Vec<_>>();
        let first = s.sample(&Settings::parse(""));
        assert!(names(&first) == ["RAM"] && !first.bars.is_empty());
        assert!(s.disk.is_none() && s.gpu.is_none() && s.net.is_none());
        let all = s.sample(&Settings::parse("cpu = both\ngpu = text\nvram = graph\ndisk = both\nnet = graph"));
        assert_eq!(names(&all), ["CPU", "RAM", "GPU", "VRAM", "C:", "\u{2193}", "\u{2191}"]);
        let how: Vec<_> = all.columns.iter().flatten().map(|i| (i.graph.is_some(), i.text.is_some())).collect();
        assert_eq!(how, [(false, true), (false, true), (false, true), (true, false), (true, true), (true, false), (true, false)]);
        let gone = s.sample(&Settings::parse("cpu = text\nram = off\ndisk = text\ndrive = ?\ngpu = text\ncard = 99"));
        assert!(gone.bars.is_empty() && gone.columns[0][1].text == Some(Text::percent(None)));
        s.sample(&Settings::parse(""));
        assert!(s.disk.is_none() && s.gpu.is_none() && s.net.is_none());
    }
}
