//! Reads what the settings ask for, and nothing else, and makes the bars and texts of the meter out of it.
use crate::cpu::{self, Meter};
use crate::disk::Disk;
use crate::gpu::Gpu;
use crate::settings::{Cores, Settings};

const MANY: usize = 16; // cores: with more, `auto` shows one bar for all

/// What the meter shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub bars: Vec<u8>,
    pub texts: Vec<(String, Option<u8>)>, // None: the disk or the card is not there
}

pub struct Sensors {
    cpu: Meter,
    disk: Option<Disk>,
    gpu: Option<(usize, Gpu)>, // its number in the settings
    retry: u32, // so many samples to wait before looking again for something that is not there
}

impl Sensors {
    pub fn new() -> Sensors {
        Sensors { cpu: Meter::new(), disk: None, gpu: None, retry: 0 }
    }

    /// The load since the last call.
    pub fn sample(&mut self, set: &Settings) -> Reading {
        let cpu = self.cpu.sample();
        // what is off, or another one now, is let go
        self.disk = self.disk.take().filter(|d| set.disk && d.letter == set.drive);
        self.gpu = self.gpu.take().filter(|g| (set.gpu || set.vram) && g.0 == set.card);
        let missing = set.disk && self.disk.is_none() || (set.gpu || set.vram) && self.gpu.is_none();
        self.retry = if missing { self.retry.saturating_sub(1) } else { 0 };
        if missing && self.retry == 0 {
            if set.disk && self.disk.is_none() { self.disk = Disk::open(set.drive); }
            if (set.gpu || set.vram) && self.gpu.is_none() { self.gpu = Gpu::open(set.card).map(|g| (set.card, g)); }
            self.retry = 10;
        }
        let disk = self.disk.as_mut().and_then(Disk::sample);
        if disk.is_none() { self.disk = None; }
        let (gpu, vram) = self.gpu.as_mut().map_or((None, None), |(_, g)| (g.load(), g.memory()));
        if gpu.is_none() { self.gpu = None; }

        let drive = format!("{}:", set.drive);
        let texts = [(set.cpu, "CPU", Some(cpu.cpu)), (set.ram, "RAM", Some(cpu::memory())), (set.gpu, "GPU", gpu), (set.vram, "VRAM", vram), (set.disk, &drive, disk)];
        Reading {
            bars: bars(set.cores, cpu.cores, cpu.cpu),
            texts: texts.into_iter().filter(|t| t.0).map(|(_, name, value)| (name.into(), value)).collect(),
        }
    }
}

fn bars(how: Cores, cores: Vec<u8>, all: u8) -> Vec<u8> {
    match how {
        Cores::Off => vec![],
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
        assert_eq!((show(Cores::One, 6), show(Cores::Off, 6)), (vec![50], vec![]));
    }

    #[test]
    fn only_what_is_switched_on_is_read_and_shown() {
        let mut s = Sensors::new();
        let names = |r: Reading| r.texts.into_iter().map(|t| t.0).collect::<Vec<_>>();
        assert_eq!(names(s.sample(&Settings::parse(""))), ["CPU", "RAM"]);
        assert!(s.disk.is_none() && s.gpu.is_none());
        let all = Settings::parse("gpu = on\nvram = on\ndisk = on");
        assert_eq!(names(s.sample(&all)), ["CPU", "RAM", "GPU", "VRAM", "C:"]);
        let gone = s.sample(&Settings::parse("disk = on\ndrive = ?\ngpu = on\ncard = 99\ncores = off"));
        assert_eq!(gone.texts[2], ("GPU".into(), None));
        s.sample(&Settings::parse(""));
        assert!(s.disk.is_none() && s.gpu.is_none());
    }
}
