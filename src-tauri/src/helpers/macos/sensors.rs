//! This Mac's disk, open apps and sensor chip.
use super::super::core::sensors::{Chip, Machine, Packet, Readings, Values};
use serde_json::Value;
use std::sync::{LazyLock, Mutex};

/// The sensors of this Mac.
pub struct Here;
impl Readings for Here {
    fn read(&self) -> Value {
        static VALUES: LazyLock<Mutex<Values<Mac, Smc>>> = LazyLock::new(|| Mutex::new(Values::new(Mac, Smc::open())));
        VALUES.lock().unwrap_or_else(|e| e.into_inner()).read()
    }
}

struct Mac;
impl Machine for Mac {
    fn disk(&self) -> Option<(u64, u64)> {
        disk()
    }
    fn apps(&self) -> Option<i32> {
        open_apps()
    }
}

#[cfg(unix)]
fn disk() -> Option<(u64, u64)> {
    // SAFETY: statvfs fills the struct, which is read only when it says so.
    let s = unsafe {
        let mut s = std::mem::zeroed::<libc::statvfs>();
        (libc::statvfs(c"/".as_ptr(), &mut s) == 0).then_some(s)?
    };
    let (block, total, free) = (s.f_frsize as u64, s.f_blocks as u64, s.f_bavail as u64);
    Some(((total - free.min(total)) * block, total * block))
}
#[cfg(not(unix))]
fn disk() -> Option<(u64, u64)> {
    None
}
#[cfg(target_os = "macos")]
fn open_apps() -> Option<i32> {
    extern "C" {
        fn ew_open_apps() -> i32;
    }
    // SAFETY: takes nothing and returns a number.
    Some(unsafe { ew_open_apps() })
}
#[cfg(not(target_os = "macos"))]
fn open_apps() -> Option<i32> {
    None
}

/// The connection to the chip. Reading needs no administrator rights.
struct Smc(#[allow(dead_code)] u32);
#[cfg(target_os = "macos")]
mod kit {
    use std::ffi::{c_char, c_void};
    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        pub fn IOServiceMatching(name: *const c_char) -> *mut c_void;
        pub fn IOServiceGetMatchingService(port: u32, matching: *mut c_void) -> u32;
        pub fn IOServiceOpen(service: u32, task: u32, kind: u32, connection: *mut u32) -> i32;
        pub fn IOObjectRelease(object: u32) -> i32;
        pub fn IOConnectCallStructMethod(connection: u32, selector: u32, input: *const c_void, size: usize, output: *mut c_void, got: *mut usize) -> i32;
    }
    extern "C" {
        pub static mach_task_self_: u32;
    }
}
#[cfg(target_os = "macos")]
impl Smc {
    fn open() -> Option<Self> {
        // SAFETY: the lookup takes over `matching`; the service is released once it's open.
        unsafe {
            let service = kit::IOServiceGetMatchingService(0, kit::IOServiceMatching(c"AppleSMC".as_ptr()));
            if service == 0 {
                return None;
            }
            let mut connection = 0;
            let opened = kit::IOServiceOpen(service, kit::mach_task_self_, 0, &mut connection);
            kit::IOObjectRelease(service);
            (opened == 0).then_some(Smc(connection))
        }
    }
}
#[cfg(target_os = "macos")]
impl Chip for Smc {
    fn ask(&self, question: &Packet) -> Option<Packet> {
        let (mut answer, mut size) = ([0; 80], 80);
        // SAFETY: both buffers are 80 bytes, as the lengths say.
        let failed = unsafe { kit::IOConnectCallStructMethod(self.0, 2, question.as_ptr().cast(), 80, answer.as_mut_ptr().cast(), &mut size) };
        (failed == 0).then_some(answer)
    }
}
#[cfg(not(target_os = "macos"))]
impl Smc {
    fn open() -> Option<Self> {
        None
    }
}
#[cfg(not(target_os = "macos"))]
impl Chip for Smc {
    fn ask(&self, _question: &Packet) -> Option<Packet> {
        None
    }
}

#[cfg(all(test, unix))]
#[test]
fn the_disk_is_measured() {
    let (used, total) = disk().unwrap();
    assert!(used > 0 && used < total);
}
