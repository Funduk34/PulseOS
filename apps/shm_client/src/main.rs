#![no_std]
#![no_main]

use core::fmt::Write;
use core::panic::PanicInfo;
use core::slice;

use pulse_abi::IpcMsg;
use pulse_rt::{DebugConsole, PROT_READ, PROT_WRITE};

const IPC_KIND_SHM_INIT: u32 = 1;
const IPC_KIND_SHM_FRAME: u32 = 2;
const FRAME_TICKS: u64 = 5;
const MAX_WAIT_INIT_TICKS: u64 = 500;
const MAX_FRAMES: u32 = 600;

fn read_u64_le(src: &[u8]) -> u64 {
    let mut b = [0u8; 8];
    b.copy_from_slice(&src[..8]);
    u64::from_le_bytes(b)
}

fn read_u32_le(src: &[u8]) -> u32 {
    let mut b = [0u8; 4];
    b.copy_from_slice(&src[..4]);
    u32::from_le_bytes(b)
}

fn pack_color(r: u8, g: u8, b: u8) -> u32 {
    ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

fn render_frame(buf: &mut [u32], width: usize, height: usize, seq: u32) {
    let bar_x = ((seq.saturating_mul(3)) as usize) % width.max(1);
    let band_y = ((seq.saturating_mul(2)) as usize) % height.max(1);
    for y in 0..height {
        let row_off = y * width;
        let gy = ((y as u32).saturating_mul(200) / height.max(1) as u32) as u8;
        for x in 0..width {
            let mut r = ((x as u32).wrapping_add(seq.wrapping_mul(4)) & 0xFF) as u8 / 3 + 18;
            let mut g = (gy / 2).saturating_add(((x ^ y) & 0x1F) as u8);
            let mut b = 120u8.saturating_add(((seq.wrapping_mul(5)).wrapping_add(x as u32) & 0x7F) as u8);

            let dx = x.abs_diff(bar_x);
            if dx < 10 {
                let glow = (10 - dx) as u8 * 18;
                r = r.saturating_add(glow);
                g = g.saturating_add(glow / 2);
            }
            let dy = y.abs_diff(band_y);
            if dy < 3 {
                g = g.saturating_add(110);
                b = b.saturating_add(90);
            }
            if x == 0 || y == 0 || x + 1 == width || y + 1 == height {
                r = 0x38;
                g = 0xBD;
                b = 0xF8;
            }
            buf[row_off + x] = pack_color(r, g, b);
        }
    }
}

#[unsafe(link_section = ".text._start")]
#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    let pid = pulse_rt::getpid();
    let mut con = DebugConsole::new();
    let _ = writeln!(con, "shm_client: pid={pid} waiting for SHM init IPC");

    let start = pulse_rt::ticks();
    let mut init_msg = None;
    while pulse_rt::ticks().saturating_sub(start) < MAX_WAIT_INIT_TICKS {
        if let Some(msg) = pulse_rt::ipc_recv()
            && msg.kind == IPC_KIND_SHM_INIT
            && msg.payload_len >= 24
        {
            init_msg = Some(msg);
            break;
        }
        pulse_rt::yield_now();
    }

    let Some(msg) = init_msg else {
        let _ = writeln!(con, "shm_client: pid={pid} init timeout");
        pulse_rt::exit(2);
    };

    let p = msg.payload_slice();
    let desktop_pid = read_u64_le(&p[0..8]);
    let shm_id = read_u64_le(&p[8..16]);
    let width = read_u32_le(&p[16..20]) as usize;
    let height = read_u32_le(&p[20..24]) as usize;
    let Some(pixel_count) = width.checked_mul(height).filter(|&n| n > 0) else {
        let _ = writeln!(con, "shm_client: pid={pid} invalid dims");
        pulse_rt::exit(3);
    };

    let Some(ptr) = pulse_rt::shm_map(shm_id, PROT_READ | PROT_WRITE) else {
        let _ = writeln!(con, "shm_client: pid={pid} shm_map({shm_id}) failed");
        pulse_rt::exit(4);
    };
    let pixels = unsafe { slice::from_raw_parts_mut(ptr as *mut u32, pixel_count) };
    let _ = writeln!(
        con,
        "shm_client: pid={pid} mapped shm={shm_id} ({width}x{height}), sending to pid={desktop_pid}"
    );

    let mut seq = 0u32;
    let mut next_tick = pulse_rt::ticks();
    while seq < MAX_FRAMES {
        let now = pulse_rt::ticks();
        if now >= next_tick {
            render_frame(pixels, width, height, seq);
            let mut payload = [0u8; 12];
            payload[0..4].copy_from_slice(&seq.to_le_bytes());
            payload[4..12].copy_from_slice(&shm_id.to_le_bytes());
            if let Some(frame_msg) = IpcMsg::from_bytes(IPC_KIND_SHM_FRAME, &payload) {
                let _ = pulse_rt::ipc_send(desktop_pid, &frame_msg);
            }
            seq = seq.wrapping_add(1);
            next_tick = now.saturating_add(FRAME_TICKS);
        }
        pulse_rt::yield_now();
    }

    let _ = pulse_rt::shm_unmap(ptr);
    let _ = writeln!(con, "shm_client: pid={pid} done ({seq} frames)");
    pulse_rt::exit(0);
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    pulse_rt::write_str("shm_client: panic\n");
    pulse_rt::exit(101);
}
