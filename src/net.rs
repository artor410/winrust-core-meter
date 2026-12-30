//! How fast data comes and goes, over all the network adapters that are real: a VPN or a virtual switch would count it twice.
use std::ptr::null_mut;
use std::time::Instant;
use windows_sys::Win32::NetworkManagement::IpHelper::*;

const LOOK: u32 = 10; // samples from one search for adapters to the next: the whole list takes Windows far longer than one adapter

/// Bytes received and sent so far by one adapter.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Count {
    adapter: u64,
    down: u64,
    up: u64,
}

fn count(r: &MIB_IF_ROW2) -> Count {
    Count { adapter: unsafe { r.InterfaceLuid.Value }, down: r.InOctets, up: r.OutOctets }
}

/// Bit 0 says it is hardware, bit 1 that it only filters another one.
fn is_real(flags: u8) -> bool {
    flags & 0b11 == 1
}

fn adapters() -> Vec<Count> {
    let mut table = null_mut();
    unsafe {
        if GetIfTable2(&mut table) != 0 || table.is_null() { return vec![]; }
        let rows = std::slice::from_raw_parts((&raw const (*table).Table).cast::<MIB_IF_ROW2>(), (*table).NumEntries as usize);
        let all = rows.iter().filter(|r| is_real(r.InterfaceAndOperStatusFlags._bitfield) && r.OperStatus == 1).map(count).collect();
        FreeMibTable(table.cast());
        all
    }
}

fn read(adapter: u64) -> Option<Count> {
    let mut r = MIB_IF_ROW2::default();
    r.InterfaceLuid.Value = adapter;
    (unsafe { GetIfEntry2(&mut r) } == 0).then(|| count(&r))
}

pub struct Net {
    last: Vec<Count>,
    at: Instant,
    samples: u32,
}

impl Net {
    pub fn new() -> Net {
        Net { last: adapters(), at: Instant::now(), samples: 0 }
    }

    /// Bytes a second since the last call, received and sent.
    pub fn sample(&mut self) -> (u64, u64) {
        self.samples += 1;
        let now = if self.samples.is_multiple_of(LOOK) { adapters() } else { self.last.iter().filter_map(|c| read(c.adapter)).collect() };
        let time = std::mem::replace(&mut self.at, Instant::now()).elapsed().as_secs_f64();
        let was = std::mem::replace(&mut self.last, now);
        speed(&was, &self.last, time)
    }
}

/// An adapter that has just come, or started to count from zero again, has no speed yet.
fn speed(was: &[Count], now: &[Count], time: f64) -> (u64, u64) {
    if time <= 0.0 { return (0, 0); }
    let (down, up) = now.iter().filter_map(|n| was.iter().find(|w| w.adapter == n.adapter).map(|w| (w, n)))
        .fold((0, 0), |s, (w, n)| (s.0 + n.down.saturating_sub(w.down), s.1 + n.up.saturating_sub(w.up)));
    ((down as f64 / time) as u64, (up as f64 / time) as u64)
}

/// At most four characters: 0K, 34K, 1.4M, 120M.
pub fn short(n: u64) -> String {
    let (k, m, g) = (n as f64 / 1e3, n as f64 / 1e6, n as f64 / 1e9);
    match () {
        _ if k < 999.5 => format!("{k:.0}K"),
        _ if m < 9.95 => format!("{m:.1}M"),
        _ if m < 999.5 => format!("{m:.0}M"),
        _ if g < 9.95 => format!("{g:.1}G"),
        _ => format!("{:.0}G", g.min(999.0)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_is_what_each_adapter_added() {
        let c = |adapter, down, up| Count { adapter, down, up };
        assert_eq!(speed(&[c(1, 100, 10), c(2, 0, 0)], &[c(1, 2100, 30), c(2, 500, 0)], 2.0), (1250, 10));
        assert_eq!(speed(&[c(1, 100, 10)], &[c(1, 0, 0), c(7, 9999, 9999)], 1.0), (0, 0)); // one reset, one is new
        assert_eq!(speed(&[], &[], 0.0), (0, 0));
    }

    #[test]
    fn a_speed_is_short() {
        let all = [0, 400, 34_000, 999_499, 999_500, 1_400_000, 9_960_000, 120_000_000, 2_500_000_000, u64::MAX].map(short);
        assert_eq!(all, ["0K", "0K", "34K", "999K", "1.0M", "1.4M", "10M", "120M", "2.5G", "999G"]);
    }

    #[test]
    fn only_real_adapters_count() {
        assert_eq!([0b001, 0b101, 0b011, 0b000, 0b100].map(is_real), [true, true, false, false, false]);
        let mut n = Net::new();
        for c in n.last.clone() { assert_eq!(read(c.adapter).unwrap().adapter, c.adapter); }
        n.sample();
    }
}
