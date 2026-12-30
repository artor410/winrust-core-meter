//! Processor load, one value per physical core, and the memory in use.
//!
//! Windows counts time per logical processor. A core with two threads shows the load of its busier thread: one thread at
//! 100 % already keeps the core from running anything else at full speed, and an average would show it as half free.
use std::ptr::null_mut;
use windows_sys::Win32::System::SystemInformation::*;

/// The logical processors of one core: a processor group and a bit for each of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Core {
    pub group: u16,
    pub mask: usize,
}

/// Idle and total time of a logical processor so far, in 100 ns.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Times {
    pub idle: i64,
    pub total: i64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Performance {
    idle: i64,
    kernel: i64, // idle time included
    user: i64,
    dpc: i64,
    interrupt: i64,
    interrupts: u32,
}

const PERFORMANCE: i32 = 8; // SystemProcessorPerformanceInformation

#[link(name = "ntdll", kind = "raw-dylib")]
unsafe extern "system" {
    // the plain NtQuerySystemInformation sees one group only, so at most 64 logical processors
    fn NtQuerySystemInformationEx(class: i32, input: *const u16, input_len: u32, out: *mut Performance, len: u32, got: *mut u32) -> i32;
}

/// The physical cores, in the order Windows lists them.
pub fn cores() -> Vec<Core> {
    let mut len = 0;
    unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, null_mut(), &mut len) };
    let mut buf = vec![0u64; (len as usize).div_ceil(8)]; // u64: the records hold pointer-sized fields
    if len == 0 || unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, buf.as_mut_ptr().cast(), &mut len) } == 0 { return vec![]; }
    let (start, mut at, mut out) = (buf.as_ptr().cast::<u8>(), 0, vec![]);
    while at < len as usize {
        // Windows wrote whole records, each as long as its Size says
        let info = unsafe { &*start.add(at).cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>() };
        let a = unsafe { info.Anonymous.Processor.GroupMask[0] }; // a core is always in one group
        out.push(Core { group: a.Group, mask: a.Mask });
        at += info.Size as usize;
    }
    out
}

/// The times of a group's logical processors.
fn read(group: u16) -> Vec<Times> {
    let mut buf = [Performance::default(); 64];
    let mut got = 0;
    let size = size_of::<Performance>() as u32;
    let status = unsafe { NtQuerySystemInformationEx(PERFORMANCE, &group, 2, buf.as_mut_ptr(), size * 64, &mut got) };
    if status < 0 { return vec![]; }
    buf[..(got / size).min(64) as usize].iter().map(|p| Times { idle: p.idle, total: p.kernel + p.user }).collect()
}

/// Percent busy between two readings.
pub fn busy(was: Times, now: Times) -> u8 {
    let total = now.total - was.total;
    if total <= 0 { return 0; }
    let idle = (now.idle - was.idle).clamp(0, total);
    ((total - idle) * 100).div_euclid(total) as u8
}

/// The busier thread of a core. `loads` are those of its group.
pub fn core_load(mask: usize, loads: &[u8]) -> u8 {
    loads.iter().enumerate().filter(|(i, _)| *i < usize::BITS as usize && mask >> i & 1 == 1).map(|(_, &l)| l).max().unwrap_or(0)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Load {
    pub cores: Vec<u8>,
    pub cpu: u8,
}

pub struct Meter {
    cores: Vec<Core>,
    last: Vec<Vec<Times>>, // per group
}

impl Meter {
    pub fn new() -> Meter {
        let cores = cores();
        let groups = cores.iter().map(|c| c.group + 1).max().unwrap_or(1);
        Meter { cores, last: (0..groups).map(read).collect() }
    }

    /// The load since the last call.
    pub fn sample(&mut self) -> Load {
        let now: Vec<Vec<Times>> = (0..self.last.len() as u16).map(read).collect();
        let load = between(&self.cores, &self.last, &now);
        self.last = now;
        load
    }
}

fn between(cores: &[Core], was: &[Vec<Times>], now: &[Vec<Times>]) -> Load {
    let loads: Vec<Vec<u8>> = was.iter().zip(now).map(|(a, b)| a.iter().zip(b).map(|(&a, &b)| busy(a, b)).collect()).collect();
    let sum = |all: &[Vec<Times>]| all.iter().flatten().fold(Times::default(), |s, t| Times { idle: s.idle + t.idle, total: s.total + t.total });
    let cores = cores.iter().map(|c| loads.get(c.group as usize).map_or(0, |l| core_load(c.mask, l))).collect();
    Load { cores, cpu: busy(sum(was), sum(now)) }
}

/// Percent of the memory in use, the number Task Manager shows.
pub fn memory() -> u8 {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe { GlobalMemoryStatusEx(&mut m) };
    m.dwMemoryLoad.min(100) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(idle: i64, total: i64) -> Times {
        Times { idle, total }
    }

    #[test]
    fn load_is_the_time_that_was_not_idle() {
        assert_eq!(busy(t(0, 0), t(75, 100)), 25);
        assert_eq!(busy(t(50, 100), t(50, 200)), 100);
        assert_eq!(busy(t(50, 100), t(150, 200)), 0);
        assert_eq!(busy(t(5, 9), t(5, 9)), 0); // no time went by
        assert_eq!(busy(t(0, 0), t(120, 100)), 0); // the counters are not read at one instant
        assert_eq!(busy(t(9, 100), t(0, 200)), 100);
    }

    #[test]
    fn a_core_shows_its_busier_thread() {
        let loads = [10, 90, 0, 5, 40, 40];
        assert_eq!([0b11, 0b1100, 0b110000].map(|m| core_load(m, &loads)), [90, 5, 40]);
        assert_eq!(core_load(0b100, &loads), 0); // an efficiency core has one thread
        assert_eq!(core_load(1 << 40, &loads), 0); // a processor Windows gave no times for
    }

    #[test]
    fn cores_find_their_threads_in_their_own_group() {
        let cores = [Core { group: 0, mask: 0b11 }, Core { group: 0, mask: 0b100 }, Core { group: 1, mask: 0b11 }];
        let was = vec![vec![t(0, 0); 3], vec![t(0, 0); 2]];
        let now = vec![vec![t(100, 100), t(50, 100), t(80, 100)], vec![t(0, 100), t(100, 100)]];
        let load = between(&cores, &was, &now);
        assert_eq!(load.cores, [50, 20, 100]);
        assert_eq!(load.cpu, 34); // over all five threads: 170 of 500
        assert_eq!(between(&cores, &[], &[]).cores, [0, 0, 0]);
    }

    #[test]
    fn this_computer_has_each_thread_in_one_core() {
        let cores = cores();
        assert!(!cores.is_empty());
        for (i, a) in cores.iter().enumerate() {
            assert!(a.mask != 0);
            assert!(cores[..i].iter().all(|b| a.group != b.group || a.mask & b.mask == 0));
        }
        let threads: usize = cores.iter().map(|c| c.mask.count_ones() as usize).sum();
        let groups = cores.iter().map(|c| c.group + 1).max().unwrap();
        assert_eq!(threads, (0..groups).map(|g| read(g).len()).sum::<usize>());
        let load = Meter::new().sample();
        assert!(load.cores.len() == cores.len() && memory() > 0);
    }
}
