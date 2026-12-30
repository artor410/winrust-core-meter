//! How busy a disk is: the active time Task Manager shows, from the counters of the disk below a drive letter.
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::Win32::System::Ioctl::*;

/// An open device. Without any access rights to it: that is enough for the counters, needs no administrator and wakes no disk.
struct Device(HANDLE);

impl Device {
    fn open(name: &str) -> Option<Device> {
        let name = crate::menu::wide(name);
        let h = unsafe { CreateFileW(name.as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, null(), OPEN_EXISTING, 0, null_mut()) };
        (h != INVALID_HANDLE_VALUE).then_some(Device(h))
    }

    /// Asks for a plain structure.
    fn ask<T: Default>(&self, code: u32) -> Option<T> {
        let (mut out, mut got) = (T::default(), 0);
        let done = unsafe { DeviceIoControl(self.0, code, null(), 0, (&raw mut out).cast(), size_of::<T>() as u32, &mut got, null_mut()) };
        (done != 0).then_some(out)
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

/// The number of the disk a drive is on.
pub fn number(letter: char) -> Option<u32> {
    let n: STORAGE_DEVICE_NUMBER = Device::open(&format!(r"\\.\{letter}:"))?.ask(IOCTL_STORAGE_GET_DEVICE_NUMBER)?;
    (n.DeviceType == FILE_DEVICE_DISK).then_some(n.DeviceNumber)
}

/// The drives on fixed disks.
pub fn letters() -> Vec<char> {
    let mask = unsafe { GetLogicalDrives() };
    ('A'..='Z').enumerate().filter(|(i, _)| mask >> i & 1 == 1).map(|(_, c)| c).filter(|c| {
        let root = crate::menu::wide(&format!(r"{c}:\"));
        unsafe { GetDriveTypeW(root.as_ptr()) == 3 } // DRIVE_FIXED
    }).collect()
}

pub struct Disk {
    pub letter: char,
    device: Device,
    last: (i64, i64), // idle time, clock
}

impl Disk {
    pub fn open(letter: char) -> Option<Disk> {
        let device = Device::open(&format!(r"\\.\PhysicalDrive{}", number(letter)?))?;
        let last = read(&device)?;
        Some(Disk { letter, device, last })
    }

    /// Percent of the time since the last call in which it had something to do. None: the disk is gone.
    pub fn sample(&mut self) -> Option<u8> {
        let now = read(&self.device)?;
        let was = std::mem::replace(&mut self.last, now);
        Some(active(was, now))
    }
}

fn read(d: &Device) -> Option<(i64, i64)> {
    d.ask::<DISK_PERFORMANCE>(IOCTL_DISK_PERFORMANCE).map(|p| (p.IdleTime, p.QueryTime))
}

fn active(was: (i64, i64), now: (i64, i64)) -> u8 {
    crate::cpu::busy(crate::cpu::Times { idle: was.0, total: was.1 }, crate::cpu::Times { idle: now.0, total: now.1 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_disk_is_busy_when_it_is_not_idle() {
        assert_eq!(active((0, 0), (1000, 1000)), 0);
        assert_eq!(active((500, 1000), (500, 2000)), 100);
        assert_eq!(active((500, 1000), (1250, 2000)), 25);
        assert_eq!(active((500, 1000), (1600, 2000)), 0); // the two clocks do not agree to the last tick
    }

    #[test]
    fn the_system_drive_can_be_read_without_an_administrator() {
        let system = std::env::var("SystemDrive").unwrap().chars().next().unwrap();
        assert!(letters().contains(&system));
        assert!(Disk::open(system).unwrap().sample().unwrap() <= 100);
        assert!(Disk::open('?').is_none());
    }
}
