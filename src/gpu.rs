//! The load and the memory of a graphics card, from the counters of the Windows graphics kernel: any brand, no driver library.
use std::ptr::null_mut;
use std::time::Instant;
use windows_sys::Wdk::Graphics::Direct3D::*;
use windows_sys::Win32::Foundation::LUID;

const SEGMENT_SIZES: i32 = 3; // KMTQUERYADAPTERINFOTYPE
const REGISTRY_INFO: i32 = 8;
const TYPE: i32 = 15;
const ADAPTER: i32 = 0; // D3DKMT_QUERYSTATISTICS_TYPE
const SEGMENT: i32 = 3;
const NODE: i32 = 5;
const OWN_MEMORY: u64 = 256 << 20; // a graphics unit in the processor has less than this for itself and uses the RAM

#[derive(Clone)]
pub struct Card {
    pub name: String,
    luid: LUID,
    memory: u64,
    shared: bool, // `memory` is part of the RAM
}

fn info<T>(adapter: u32, what: i32, out: &mut T) -> bool {
    let mut q = D3DKMT_QUERYADAPTERINFO { hAdapter: adapter, Type: what, pPrivateDriverData: (&raw mut *out).cast(), PrivateDriverDataSize: size_of::<T>() as u32 };
    unsafe { D3DKMTQueryAdapterInfo(&mut q) >= 0 }
}

/// The type bits: it renders, and is neither a software renderer nor a virtual display.
fn is_card(bits: u32) -> bool {
    bits & 1 != 0 && bits & (1 << 2 | 1 << 6) == 0
}

/// The graphics cards, the one with the most memory first: Windows itself has no order that lasts.
pub fn cards() -> Vec<Card> {
    let mut list = D3DKMT_ENUMADAPTERS2 { NumAdapters: 0, pAdapters: null_mut() };
    if unsafe { D3DKMTEnumAdapters2(&mut list) } < 0 { return vec![]; }
    let mut all = vec![D3DKMT_ADAPTERINFO::default(); list.NumAdapters as usize + 4];
    list = D3DKMT_ENUMADAPTERS2 { NumAdapters: all.len() as u32, pAdapters: all.as_mut_ptr() };
    if unsafe { D3DKMTEnumAdapters2(&mut list) } < 0 { return vec![]; }
    all.truncate(list.NumAdapters as usize);
    let mut cards: Vec<Card> = vec![];
    for a in &all {
        let (mut bits, mut sizes) = (0u32, D3DKMT_SEGMENTSIZEINFO::default());
        let mut names = D3DKMT_ADAPTERREGISTRYINFO::default();
        let known = info(a.hAdapter, TYPE, &mut bits) && is_card(bits) && info(a.hAdapter, SEGMENT_SIZES, &mut sizes);
        if known && !cards.iter().any(|c| same(c.luid, a.AdapterLuid)) {
            info(a.hAdapter, REGISTRY_INFO, &mut names);
            let shared = sizes.DedicatedVideoMemorySize < OWN_MEMORY;
            let memory = if shared { sizes.SharedSystemMemorySize } else { sizes.DedicatedVideoMemorySize };
            let name = names.AdapterString;
            let len = name.iter().position(|&c| c == 0).unwrap_or(name.len());
            cards.push(Card { name: String::from_utf16_lossy(&name[..len]), luid: a.AdapterLuid, memory, shared });
        }
        unsafe { D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: a.hAdapter }) };
    }
    cards.sort_by(|a, b| (a.shared, b.memory, &a.name).cmp(&(b.shared, a.memory, &b.name)));
    cards
}

fn same(a: LUID, b: LUID) -> bool {
    (a.LowPart, a.HighPart) == (b.LowPart, b.HighPart)
}

/// One of the kernel's records about a card; `i` is the number of the segment or the node.
fn statistics(luid: LUID, what: i32, i: u32) -> Option<D3DKMT_QUERYSTATISTICS_RESULT> {
    let mut q = D3DKMT_QUERYSTATISTICS { Type: what, AdapterLuid: luid, ..Default::default() };
    q.Anonymous.QuerySegment.SegmentId = i; // the node's number is in the same place
    (unsafe { D3DKMTQueryStatistics(&raw mut q) } >= 0).then_some(q.QueryResult)
}

pub struct Gpu {
    card: Card,
    segments: u32,
    ran: Vec<i64>, // how long each engine has worked, in 100 ns
    at: Instant,
}

impl Gpu {
    /// Card 1 is the first of `cards`.
    pub fn open(number: usize) -> Option<Gpu> {
        let card = cards().into_iter().nth(number.checked_sub(1)?)?;
        let all = unsafe { statistics(card.luid, ADAPTER, 0)?.AdapterInformation };
        let ran = (0..all.NodeCount).map(|n| ran(card.luid, n)).collect::<Option<_>>()?;
        Some(Gpu { card, segments: all.NbSegments, ran, at: Instant::now() })
    }

    /// Percent of the time since the last call its busiest engine worked, as in Task Manager. None: the card or its driver is gone.
    pub fn load(&mut self) -> Option<u8> {
        let now = (0..self.ran.len() as u32).map(|n| ran(self.card.luid, n)).collect::<Option<Vec<_>>>()?;
        let time = std::mem::replace(&mut self.at, Instant::now()).elapsed().as_nanos() as i64 / 100;
        let was = std::mem::replace(&mut self.ran, now);
        Some(busiest(&was, &self.ran, time))
    }

    /// Percent of its memory in use.
    pub fn memory(&self) -> Option<u8> {
        let mut used = 0;
        for i in 0..self.segments {
            let s = unsafe { statistics(self.card.luid, SEGMENT, i)?.SegmentInformation };
            if (s.Aperture != 0) == self.card.shared { used += s.BytesResident; } // an aperture is a window to the RAM
        }
        Some((used * 100 / self.card.memory.max(1)).min(100) as u8)
    }
}

fn ran(luid: LUID, node: u32) -> Option<i64> {
    statistics(luid, NODE, node).map(|r| unsafe { r.NodeInformation.GlobalInformation.RunningTime })
}

fn busiest(was: &[i64], now: &[i64], time: i64) -> u8 {
    let most = was.iter().zip(now).map(|(a, b)| b - a).max().unwrap_or(0).max(0);
    if time <= 0 { 0 } else { (most * 100 / time).min(100) as u8 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_busiest_engine_counts() {
        assert_eq!(busiest(&[0, 100, 5], &[10, 130, 5], 100), 30);
        assert_eq!(busiest(&[0], &[120], 100), 100); // the clocks are read one after the other
        assert_eq!([busiest(&[50], &[0], 100), busiest(&[], &[], 100), busiest(&[0], &[1], 0)], [0; 3]);
    }

    #[test]
    fn virtual_displays_are_no_cards() {
        assert_eq!([0b11, 0b01, 0b10, 0b101, 0b100_0011].map(is_card), [true, true, false, false, false]);
    }

    #[test]
    fn each_card_of_this_computer_can_be_read() {
        assert!(Gpu::open(0).is_none() && Gpu::open(99).is_none());
        for (i, card) in cards().iter().enumerate() {
            let mut gpu = Gpu::open(i + 1).unwrap();
            assert!(!card.name.is_empty() && gpu.load().is_some() && gpu.memory().is_some(), "{}", card.name);
        }
    }
}
