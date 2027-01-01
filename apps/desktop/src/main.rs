#![no_std]
#![no_main]

use core::cell::Cell;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::slice;

use pulse_abi::IpcMsg;
use pulse_gfx::{DirtyRegions, Surface};
use pulse_rt::{DebugConsole, PROT_READ, PROT_WRITE};
use pulse_ui::{
    Desktop, DesktopAction, FsDirEntry, FsProvider, IPC_KIND_SHM_INIT, ProcInfo, ProcProvider,
    RuntimeMode, SHM_CANVAS_BYTES, SHM_CANVAS_H, SHM_CANVAS_PIXELS, SHM_CANVAS_W, WallClock,
};

const MS_PER_TICK: u64 = 10;

struct KernelFs;

impl FsProvider for KernelFs {
    fn list_dir(&self, path: &str, out: &mut [FsDirEntry]) -> usize {
        let mut count = 0usize;
        while count < out.len() {
            match pulse_rt::fs_readdir(path, count) {
                Some(entry) => {
                    out[count] = entry;
                    count += 1;
                }
                None => break,
            }
        }
        count
    }

    fn read_file(&self, path: &str, out: &mut [u8]) -> usize {
        let Some(fd) = pulse_rt::fs_open(path) else {
            return 0;
        };
        let mut total = 0usize;
        while total < out.len() {
            match pulse_rt::fs_read(fd, &mut out[total..]) {
                Some(0) | None => break,
                Some(got) => total += got,
            }
        }
        let _ = pulse_rt::fs_close(fd);
        total
    }

    fn write_file(&self, path: &str, data: &[u8]) -> bool {
        let Some(fd) = pulse_rt::fs_create(path) else {
            return false;
        };
        let mut offset = 0usize;
        let mut ok = true;
        while offset < data.len() {
            match pulse_rt::fs_write(fd, &data[offset..]) {
                Some(0) | None => {
                    ok = false;
                    break;
                }
                Some(wrote) => offset += wrote,
            }
        }
        let _ = pulse_rt::fs_close(fd);
        ok
    }

    fn remove_file(&self, path: &str) -> bool {
        pulse_rt::fs_unlink(path)
    }
}

struct KernelProcs {
    shm_id: Cell<u64>,
    shm_ptr: Cell<*mut u8>,
    shm_pid: Cell<u64>,
}

impl KernelProcs {
    const fn new() -> Self {
        Self {
            shm_id: Cell::new(0),
            shm_ptr: Cell::new(core::ptr::null_mut()),
            shm_pid: Cell::new(0),
        }
    }

    fn cleanup_shm(&self) {
        let ptr = self.shm_ptr.replace(core::ptr::null_mut());
        if !ptr.is_null() {
            let _ = pulse_rt::shm_unmap(ptr);
        }
        let id = self.shm_id.replace(0);
        if id != 0 {
            let _ = pulse_rt::shm_unlink(id);
        }
        self.shm_pid.set(0);
    }
}

impl ProcProvider for KernelProcs {
    fn current_pid(&self) -> u64 {
        pulse_rt::getpid()
    }

    fn list_procs(&self, out: &mut [ProcInfo]) -> usize {
        let mut count = 0usize;
        while count < out.len() {
            match pulse_rt::ps(count) {
                Some(info) => {
                    out[count] = info;
                    count += 1;
                }
                None => break,
            }
        }
        count
    }

    fn spawn(&self, path: &str) -> Option<u64> {
        pulse_rt::spawn(path)
    }

    fn wait_pid(&self, pid: u64) -> Option<u64> {
        pulse_rt::wait_pid(pid)
    }

    fn kill(&self, pid: u64) -> bool {
        pulse_rt::kill(pid)
    }

    fn wallclock(&self) -> Option<WallClock> {
        pulse_rt::wallclock()
    }

    fn ipc_send(&self, dst_pid: u64, msg: &IpcMsg) -> bool {
        pulse_rt::ipc_send(dst_pid, msg)
    }

    fn ipc_recv(&self) -> Option<IpcMsg> {
        pulse_rt::ipc_recv()
    }

    fn launch_shm_client(&self) -> Option<(u64, u64)> {
        self.cleanup_shm();
        let shm_id = pulse_rt::shm_create(SHM_CANVAS_BYTES)?;
        let Some(ptr) = pulse_rt::shm_map(shm_id, PROT_READ | PROT_WRITE) else {
            let _ = pulse_rt::shm_unlink(shm_id);
            return None;
        };
        let Some(child_pid) = pulse_rt::spawn("shm_client") else {
            let _ = pulse_rt::shm_unmap(ptr);
            let _ = pulse_rt::shm_unlink(shm_id);
            return None;
        };
        let desktop_pid = pulse_rt::getpid();
        let mut payload = [0u8; 24];
        payload[0..8].copy_from_slice(&desktop_pid.to_le_bytes());
        payload[8..16].copy_from_slice(&shm_id.to_le_bytes());
        payload[16..20].copy_from_slice(&SHM_CANVAS_W.to_le_bytes());
        payload[20..24].copy_from_slice(&SHM_CANVAS_H.to_le_bytes());
        let Some(msg) = IpcMsg::from_bytes(IPC_KIND_SHM_INIT, &payload) else {
            let _ = pulse_rt::kill(child_pid);
            let _ = pulse_rt::shm_unmap(ptr);
            let _ = pulse_rt::shm_unlink(shm_id);
            return None;
        };
        if !pulse_rt::ipc_send(child_pid, &msg) {
            let _ = pulse_rt::kill(child_pid);
            let _ = pulse_rt::shm_unmap(ptr);
            let _ = pulse_rt::shm_unlink(shm_id);
            return None;
        }
        self.shm_id.set(shm_id);
        self.shm_ptr.set(ptr);
        self.shm_pid.set(child_pid);
        Some((child_pid, shm_id))
    }

    fn read_shm_canvas(&self, out: &mut [u32]) -> bool {
        let ptr = self.shm_ptr.get();
        if ptr.is_null() || out.len() < SHM_CANVAS_PIXELS {
            return false;
        }
        let src = unsafe { slice::from_raw_parts(ptr as *const u32, SHM_CANVAS_PIXELS) };
        out[..SHM_CANVAS_PIXELS].copy_from_slice(src);
        true
    }

    fn release_shm_canvas(&self, dead_pid: u64) {
        if self.shm_pid.get() == dead_pid {
            self.cleanup_shm();
        }
    }
}

#[unsafe(link_section = ".text._start")]
#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    pulse_rt::write_str("pulse desktop v1.0.0 starting\n");

    let info = match pulse_rt::fb_info() {
        Some(fb) => fb,
        None => {
            pulse_rt::write_str("pulse desktop: missing framebuffer\n");
            pulse_rt::exit(1);
        }
    };

    let width = info.width;
    let height = info.height;
    let stride = width as usize;
    let pixel_count = match stride.checked_mul(height as usize) {
        Some(n) if n > 0 => n,
        _ => {
            pulse_rt::write_str("pulse desktop: invalid framebuffer dimensions\n");
            pulse_rt::exit(2);
        }
    };
    let buf_bytes = match pixel_count.checked_mul(4) {
        Some(n) => n,
        None => {
            pulse_rt::write_str("pulse desktop: framebuffer size overflow\n");
            pulse_rt::exit(2);
        }
    };

    let buf_ptr = match pulse_rt::mmap(buf_bytes, PROT_READ | PROT_WRITE) {
        Some(ptr) => ptr,
        None => {
            pulse_rt::write_str("pulse desktop: sys_mmap failed\n");
            pulse_rt::exit(3);
        }
    };
    let pixels = unsafe { slice::from_raw_parts_mut(buf_ptr as *mut u32, pixel_count) };

    let bg_ptr = pulse_rt::mmap(buf_bytes, PROT_READ | PROT_WRITE);
    let mut bg_pixels = bg_ptr.map(|ptr| unsafe { slice::from_raw_parts_mut(ptr as *mut u32, pixel_count) });

    let fs = KernelFs;
    let procs = KernelProcs::new();
    let mut desktop = Desktop::with_mode(width, height, RuntimeMode::Ring3Kernel);
    desktop.load_fs(&fs);
    let mut dirty = DirtyRegions::<32>::with_size(width, height);
    desktop.sync_runtime(&procs, &mut dirty);
    desktop.invalidate_all(&mut dirty);

    let start_ticks = pulse_rt::ticks();

    loop {
        let now_ms = pulse_rt::ticks().saturating_sub(start_ticks).saturating_mul(MS_PER_TICK);
        desktop.set_time_ms(now_ms, &mut dirty);
        desktop.sync_runtime(&procs, &mut dirty);

        while let Some(event) = pulse_rt::poll_event() {
            match desktop.handle_event_with_providers(event, &mut dirty, &fs, &procs) {
                DesktopAction::None => {}
                DesktopAction::Quit => {
                    procs.cleanup_shm();
                    pulse_rt::write_str("pulse desktop exit\n");
                    if let Some(ptr) = bg_ptr {
                        let _ = pulse_rt::munmap(ptr, buf_bytes);
                    }
                    let _ = pulse_rt::munmap(buf_ptr, buf_bytes);
                    pulse_rt::exit(0);
                }
                DesktopAction::PowerOff => {
                    pulse_rt::write_str("pulse desktop poweroff\n");
                    pulse_rt::poweroff();
                }
                DesktopAction::BenchFb => {
                    let frames = 60u32;
                    let rects = [
                        pulse_abi::DamageRect::new(24, 52, 320, 200),
                        pulse_abi::DamageRect::new(424, 52, 320, 200),
                        pulse_abi::DamageRect::new(24, 316, 320, 180),
                        pulse_abi::DamageRect::new(424, 316, 320, 180),
                    ];
                    let t0 = pulse_rt::ticks();
                    let mut i = 0u32;
                    while i < frames {
                        let _ = pulse_rt::fb_present_batch(pixels, stride, &rects);
                        i += 1;
                    }
                    let batch_ms = pulse_rt::ticks().saturating_sub(t0).saturating_mul(MS_PER_TICK);
                    let t1 = pulse_rt::ticks();
                    let mut j = 0u32;
                    while j < frames {
                        for &r in &rects {
                            let _ = pulse_rt::fb_present(pixels, stride, r);
                        }
                        j += 1;
                    }
                    let single_ms = pulse_rt::ticks().saturating_sub(t1).saturating_mul(MS_PER_TICK);
                    desktop.report_fb_bench(frames, batch_ms, single_ms, &mut dirty);
                }
            }
        }

        if desktop.take_bg_dirty()
            && let Some(bg) = bg_pixels.as_deref_mut()
        {
            desktop.rebuild_wallpaper(bg);
        }

        if !dirty.is_empty() {
            if let Some(mut surface) = Surface::new(pixels, width, height, stride) {
                let bg_ref = bg_pixels.as_deref();
                desktop.render_dirty_with_bg(&mut surface, &dirty, bg_ref);
            }
            let _ = pulse_rt::fb_present_batch(pixels, stride, dirty.as_slice());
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
