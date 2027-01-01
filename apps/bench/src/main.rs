#![no_std]
#![no_main]

use core::fmt::Write;
use core::panic::PanicInfo;

use pulse_rt::DebugConsole;

const DURATION_TICKS: u64 = 2500;
const REPORT_INTERVAL_TICKS: u64 = 500;

#[unsafe(link_section = ".text._start")]
#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    let pid = pulse_rt::getpid();
    let start = pulse_rt::ticks();
    let mut next_report = start.saturating_add(REPORT_INTERVAL_TICKS);
    let mut acc = 0x1234_5678_9abc_def0u64;
    let mut rounds = 0u64;

    let mut con = DebugConsole::new();
    let _ = writeln!(con, "bench: pid={pid} started (25s preemptive cpu workload)");

    loop {
        let mut i = 0u32;
        while i < 20_000 {
            acc = acc.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            i += 1;
        }
        core::hint::black_box(acc);
        rounds = rounds.wrapping_add(1);

        let now = pulse_rt::ticks();
        if now >= next_report {
            let elapsed_s = now.saturating_sub(start) / 100;
            let _ = writeln!(con, "bench: pid={pid} t={elapsed_s}s rounds={rounds}");
            next_report = now.saturating_add(REPORT_INTERVAL_TICKS);
        }
        if now.saturating_sub(start) >= DURATION_TICKS {
            break;
        }
    }

    let _ = writeln!(con, "bench: pid={pid} done rounds={rounds}");
    pulse_rt::exit(0);
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    pulse_rt::write_str("bench: panic\n");
    pulse_rt::exit(101);
}
