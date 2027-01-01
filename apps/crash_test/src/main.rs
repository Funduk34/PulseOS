#![no_std]
#![no_main]

use core::fmt::Write;
use core::panic::PanicInfo;

use pulse_rt::DebugConsole;

const KERNEL_ADDR: usize = 0xffff_ffff_8000_0000;

#[unsafe(link_section = ".text._start")]
#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    let pid = pulse_rt::getpid();
    let mut con = DebugConsole::new();
    let _ = writeln!(
        con,
        "crash_test: pid={pid} reading forbidden kernel address {KERNEL_ADDR:#x}"
    );
    let ptr = KERNEL_ADDR as *const u64;
    let leaked = unsafe { core::ptr::read_volatile(ptr) };
    let _ = writeln!(con, "crash_test: unexpected read {leaked:#x}");
    pulse_rt::exit(1);
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    pulse_rt::write_str("crash_test: panic\n");
    pulse_rt::exit(101);
}
