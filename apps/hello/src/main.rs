#![no_std]
#![no_main]

use core::fmt::Write;
use core::panic::PanicInfo;

use pulse_rt::DebugConsole;

#[unsafe(link_section = ".text._start")]
#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    let pid = pulse_rt::getpid();
    let mut con = DebugConsole::new();
    let _ = writeln!(con, "hello: running as pid={pid} in isolated Ring 3 CR3");
    pulse_rt::yield_now();
    let _ = writeln!(con, "hello: pid={pid} exiting with code=0");
    pulse_rt::exit(0);
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    pulse_rt::write_str("hello: panic\n");
    pulse_rt::exit(101);
}
