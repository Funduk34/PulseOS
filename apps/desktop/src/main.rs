#![no_std]
#![no_main]

use core::cell::UnsafeCell;
use core::fmt::Write;
use core::panic::PanicInfo;

use pulse_gfx::{DirtyRegions, Surface};
use pulse_rt::DebugConsole;
use pulse_ui::{Desktop, DesktopAction, RuntimeMode};

const MAX_WIDTH: usize = 1280;
const MAX_HEIGHT: usize = 800;
const MAX_PIXELS: usize = MAX_WIDTH * MAX_HEIGHT;
const KERNEL_HZ: u64 = 100;

#[repr(transparent)]
struct BackBuffer(UnsafeCell<[u32; MAX_PIXELS]>);

unsafe impl Sync for BackBuffer {}

static BACKBUFFER: BackBuffer = BackBuffer(UnsafeCell::new([0u32; MAX_PIXELS]));

#[unsafe(link_section = ".text._start")]
#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    pulse_rt::write_str("pulse desktop starting\n");

    let info = match pulse_rt::fb_info() {
        Some(fb) => fb,
        None => {
            pulse_rt::write_str("pulse desktop: missing framebuffer\n");
            pulse_rt::exit(1);
        }
    };

    let width = (info.width as usize).min(MAX_WIDTH) as u32;
    let height = (info.height as usize).min(MAX_HEIGHT) as u32;
    let stride = width as usize;
    let pixels = unsafe { &mut *BACKBUFFER.0.get() };

    let mut desktop = Desktop::with_mode(width, height, RuntimeMode::Ring3Kernel);
    let mut dirty = DirtyRegions::<32>::with_size(width, height);
    desktop.invalidate_all(&mut dirty);

    let start_ticks = pulse_rt::ticks();

    loop {
        while let Some(event) = pulse_rt::poll_event() {
            if desktop.handle_event(event, &mut dirty) == DesktopAction::Quit {
                pulse_rt::write_str("pulse desktop exit\n");
                pulse_rt::exit(0);
            }
        }

        let uptime_secs = pulse_rt::ticks().saturating_sub(start_ticks) / KERNEL_HZ;
        desktop.set_uptime_secs(uptime_secs, &mut dirty);

        if !dirty.is_empty() {
            if let Some(mut surface) = Surface::new(&mut pixels[..], width, height, stride) {
                desktop.render_dirty(&mut surface, &dirty);
            }
            for &region in dirty.as_slice() {
                let _ = pulse_rt::fb_present(&pixels[..], stride, region);
            }
            dirty.clear();
        } else {
            pulse_rt::yield_now();
        }
    }
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    let mut console = DebugConsole::new();
    let _ = writeln!(console, "pulse desktop panic: {info}");
    pulse_rt::exit(101);
}
