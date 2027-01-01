mod win32;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::env;
use std::process::ExitCode;

use pulse_gfx::{DirtyRegions, DisplaySink, Surface};
use pulse_ui::{
    Desktop, DesktopAction, EXIT_CODE_KILLED, EXIT_CODE_PAGE_FAULT, FsDirEntry, FsProvider,
    IPC_KIND_SHM_FRAME, IpcMsg, ProcInfo, ProcProvider, ProcState, RuntimeMode, SHM_CANVAS_H,
    SHM_CANVAS_PIXELS, SHM_CANVAS_W, WallClock, make_dir_entry, make_proc_info,
};
use win32::Win32Window;

const WIDTH: u32 = 1024;
const HEIGHT: u32 = 640;
const FRAME_MS: u64 = 16;

const WELCOME_TXT: &[u8] = b"Welcome to PulseOS v1.0.0\n\nWin32 live preview mode.\nMock RAMFS, IPC/SHM, and processes mirror ferrum-kernel v1.0.0.\n\nTry Task Manager (Shm / Crash), Notes Save, and Terminal!\n";
const ABOUT_TXT: &[u8] = b"PulseOS v1.0.0\nArch   : x86_64 (no_std, zero external crates)\nKernel : ferrum-kernel v1.0.0 (frozen ABI)\nApps   : desktop, hello, crash_test, bench, shm_client\n";
const ROADMAP_TXT: &[u8] = b"PulseOS Milestones\n\n[x] v0.1 - pulse-abi, pulse-gfx, pulse-ui, ELF64\n[x] v0.2 - targeted redraw, culling, release LTO\n[x] v0.3 - mmap backbuffer, initrd VFS, Files, Terminal\n[x] v0.4 - 8x16 font, resize/max/min, themes, Notes\n[x] v0.5 - multi-process apps, Task Manager, RTC, crash demo\n[x] v1.0 - batch present, RAMFS overlay, IPC/SHM client\n";
const SHORTCUTS_TXT: &[u8] = b"Shortcuts\n\nF1-F4   : Open Welcome/SysInfo/Files/Terminal\nDblClk  : Maximize / restore window\nUp/Down : Terminal command history\nTab     : Complete cmd/file or cycle focus\nCtrl+L  : Clear terminal\nWheel   : Scroll Files / Terminal\nEsc     : Exit\n";

struct MockProc {
    info: ProcInfo,
    exit_at_ms: Option<u64>,
    pending_code: u64,
}

struct PreviewProcsState {
    next_pid: u64,
    next_shm_id: u64,
    procs: Vec<MockProc>,
    ipc: VecDeque<IpcMsg>,
    shm_pid: Option<u64>,
    shm_id: u64,
    shm_seq: u32,
    shm_next_ms: u64,
    shm_buf: Vec<u32>,
}

struct PreviewProcs {
    state: RefCell<PreviewProcsState>,
}

impl PreviewProcs {
    fn new() -> Self {
        Self {
            state: RefCell::new(PreviewProcsState {
                next_pid: 2,
                next_shm_id: 1,
                procs: vec![MockProc {
                    info: make_proc_info(1, "desktop", ProcState::Running, 0x001a_3000, 32, 320, 0),
                    exit_at_ms: None,
                    pending_code: 0,
                }],
                ipc: VecDeque::new(),
                shm_pid: None,
                shm_id: 0,
                shm_seq: 0,
                shm_next_ms: 0,
                shm_buf: vec![0u32; SHM_CANVAS_PIXELS],
            }),
        }
    }

    fn tick(&self, now_ms: u64) {
        let mut st = self.state.borrow_mut();
        for p in &mut st.procs {
            if p.info.state != ProcState::Zombie
                && let Some(deadline) = p.exit_at_ms
                && now_ms >= deadline
            {
                p.info.state = ProcState::Zombie;
                p.info.exit_code = p.pending_code;
            }
        }
        if let Some(pid) = st.shm_pid
            && now_ms >= st.shm_next_ms
        {
            let alive = st
                .procs
                .iter()
                .any(|p| p.info.pid == pid && p.info.state != ProcState::Zombie);
            if alive {
                let seq = st.shm_seq;
                let shm_id = st.shm_id;
                render_mock_shm(&mut st.shm_buf, seq);
                let mut payload = [0u8; 12];
                payload[0..4].copy_from_slice(&seq.to_le_bytes());
                payload[4..12].copy_from_slice(&shm_id.to_le_bytes());
                if let Some(mut msg) = IpcMsg::from_bytes(IPC_KIND_SHM_FRAME, &payload) {
                    msg.sender_pid = pid;
                    st.ipc.push_back(msg);
                }
                st.shm_seq = seq.wrapping_add(1);
                st.shm_next_ms = now_ms + 50;
            }
        }
    }
}

fn render_mock_shm(buf: &mut [u32], seq: u32) {
    let w = SHM_CANVAS_W as usize;
    let h = SHM_CANVAS_H as usize;
    let bar_x = ((seq.saturating_mul(3)) as usize) % w;
    let band_y = ((seq.saturating_mul(2)) as usize) % h;
    for y in 0..h {
        let gy = ((y as u32).saturating_mul(200) / h as u32) as u8;
        for x in 0..w {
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
            if x == 0 || y == 0 || x + 1 == w || y + 1 == h {
                r = 0x38;
                g = 0xBD;
                b = 0xF8;
            }
            buf[y * w + x] = ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
        }
    }
}

impl ProcProvider for PreviewProcs {
    fn current_pid(&self) -> u64 {
        1
    }

    fn list_procs(&self, out: &mut [ProcInfo]) -> usize {
        let st = self.state.borrow();
        let n = st.procs.len().min(out.len());
        for i in 0..n {
            out[i] = st.procs[i].info;
        }
        n
    }

    fn spawn(&self, path: &str) -> Option<u64> {
        let now = Win32Window::ticks_ms();
        let (name, state, exit_at, code, pages) = match path.trim_matches('/') {
            "hello" => ("hello", ProcState::Ready, Some(now + 250), 0, 8),
            "crash_test" => (
                "crash_test",
                ProcState::Ready,
                Some(now + 350),
                EXIT_CODE_PAGE_FAULT,
                8,
            ),
            "bench" => ("bench", ProcState::Running, Some(now + 25_000), 0, 12),
            _ => return None,
        };
        let mut st = self.state.borrow_mut();
        let pid = st.next_pid;
        st.next_pid += 1;
        let cr3 = 0x0020_0000 + pid * 0x10_000;
        st.procs.push(MockProc {
            info: make_proc_info(pid, name, state, cr3, pages, 0, 0),
            exit_at_ms: exit_at,
            pending_code: code,
        });
        Some(pid)
    }

    fn wait_pid(&self, pid: u64) -> Option<u64> {
        let mut st = self.state.borrow_mut();
        let pos = st.procs.iter().position(|p| p.info.pid == pid)?;
        if st.procs[pos].info.state != ProcState::Zombie {
            return None;
        }
        let removed = st.procs.remove(pos);
        Some(removed.info.exit_code)
    }

    fn kill(&self, pid: u64) -> bool {
        if pid <= 1 {
            return false;
        }
        let mut st = self.state.borrow_mut();
        let Some(proc_item) = st.procs.iter_mut().find(|p| p.info.pid == pid) else {
            return false;
        };
        if proc_item.info.state == ProcState::Zombie {
            return false;
        }
        proc_item.info.state = ProcState::Zombie;
        proc_item.info.exit_code = EXIT_CODE_KILLED;
        proc_item.pending_code = EXIT_CODE_KILLED;
        true
    }

    fn wallclock(&self) -> Option<WallClock> {
        let wc = Win32Window::wallclock_utc();
        if wc.is_valid() { Some(wc) } else { None }
    }

    fn ipc_recv(&self) -> Option<IpcMsg> {
        self.state.borrow_mut().ipc.pop_front()
    }

    fn launch_shm_client(&self) -> Option<(u64, u64)> {
        let now = Win32Window::ticks_ms();
        let mut st = self.state.borrow_mut();
        let pid = st.next_pid;
        st.next_pid += 1;
        let shm_id = st.next_shm_id;
        st.next_shm_id += 1;
        let cr3 = 0x0020_0000 + pid * 0x10_000;
        st.procs.push(MockProc {
            info: make_proc_info(pid, "shm_client", ProcState::Running, cr3, 10, 10, 0),
            exit_at_ms: Some(now + 30_000),
            pending_code: 0,
        });
        st.shm_pid = Some(pid);
        st.shm_id = shm_id;
        st.shm_seq = 0;
        st.shm_next_ms = now;
        Some((pid, shm_id))
    }

    fn read_shm_canvas(&self, out: &mut [u32]) -> bool {
        let st = self.state.borrow();
        if out.len() < SHM_CANVAS_PIXELS {
            return false;
        }
        out[..SHM_CANVAS_PIXELS].copy_from_slice(&st.shm_buf[..SHM_CANVAS_PIXELS]);
        true
    }

    fn release_shm_canvas(&self, dead_pid: u64) {
        let mut st = self.state.borrow_mut();
        if st.shm_pid == Some(dead_pid) {
            st.shm_pid = None;
        }
    }
}

struct PreviewFs {
    overlay: RefCell<Vec<(String, Vec<u8>)>>,
    tombstones: RefCell<Vec<String>>,
}

impl PreviewFs {
    fn new() -> Self {
        Self {
            overlay: RefCell::new(Vec::new()),
            tombstones: RefCell::new(Vec::new()),
        }
    }

    fn is_tombstoned(&self, path: &str) -> bool {
        self.tombstones.borrow().iter().any(|t| t == path)
    }

    fn base_file(path: &str) -> Option<&'static [u8]> {
        match path {
            "welcome.txt" => Some(WELCOME_TXT),
            "about.txt" => Some(ABOUT_TXT),
            "notes/roadmap.txt" => Some(ROADMAP_TXT),
            "notes/shortcuts.txt" => Some(SHORTCUTS_TXT),
            _ => None,
        }
    }
}

impl FsProvider for PreviewFs {
    fn list_dir(&self, path: &str, out: &mut [FsDirEntry]) -> usize {
        let p = path.trim_matches('/');
        let mut items: Vec<FsDirEntry> = Vec::new();
        let overlay = self.overlay.borrow();
        let tombstones = self.tombstones.borrow();

        for (full, data) in overlay.iter() {
            let rel = if p.is_empty() {
                Some(full.as_str())
            } else if let Some(rest) = full.strip_prefix(p) {
                rest.strip_prefix('/')
            } else {
                None
            };
            if let Some(child) = rel
                && !child.is_empty()
            {
                if let Some(pos) = child.find('/') {
                    let sub = &child[..pos];
                    if !items.iter().any(|e| e.name_str() == sub) {
                        items.push(make_dir_entry(sub, 0, true));
                    }
                } else if !items.iter().any(|e| e.name_str() == child) {
                    items.push(make_dir_entry(child, data.len() as u64, false));
                }
            }
        }

        let base_items: &[(&str, u64, bool)] = if p.is_empty() {
            &[
                ("welcome.txt", WELCOME_TXT.len() as u64, false),
                ("about.txt", ABOUT_TXT.len() as u64, false),
                ("notes", 0, true),
            ]
        } else if p == "notes" {
            &[
                ("roadmap.txt", ROADMAP_TXT.len() as u64, false),
                ("shortcuts.txt", SHORTCUTS_TXT.len() as u64, false),
            ]
        } else {
            &[]
        };

        for &(name, size, is_dir) in base_items {
            let full = if p.is_empty() {
                name.to_string()
            } else {
                format!("{p}/{name}")
            };
            if tombstones.iter().any(|t| t == &full) {
                continue;
            }
            if !items.iter().any(|e| e.name_str() == name) {
                items.push(make_dir_entry(name, size, is_dir));
            }
        }

        let n = items.len().min(out.len());
        out[..n].copy_from_slice(&items[..n]);
        n
    }

    fn read_file(&self, path: &str, out: &mut [u8]) -> usize {
        let p = path.trim_matches('/');
        if let Some((_, data)) = self.overlay.borrow().iter().find(|(k, _)| k == p) {
            let n = data.len().min(out.len());
            out[..n].copy_from_slice(&data[..n]);
            return n;
        }
        if self.is_tombstoned(p) {
            return 0;
        }
        let Some(data) = Self::base_file(p) else {
            return 0;
        };
        let n = data.len().min(out.len());
        out[..n].copy_from_slice(&data[..n]);
        n
    }

    fn write_file(&self, path: &str, data: &[u8]) -> bool {
        let p = path.trim_matches('/');
        if p.is_empty() || p.contains("..") {
            return false;
        }
        self.tombstones.borrow_mut().retain(|t| t != p);
        let mut overlay = self.overlay.borrow_mut();
        if let Some((_, buf)) = overlay.iter_mut().find(|(k, _)| k == p) {
            buf.clear();
            buf.extend_from_slice(data);
        } else {
            overlay.push((p.to_string(), data.to_vec()));
        }
        true
    }

    fn remove_file(&self, path: &str) -> bool {
        let p = path.trim_matches('/');
        if p.is_empty() || p.contains("..") {
            return false;
        }
        let mut overlay = self.overlay.borrow_mut();
        let had_ram = if let Some(pos) = overlay.iter().position(|(k, _)| k == p) {
            overlay.remove(pos);
            true
        } else {
            false
        };
        if Self::base_file(p).is_some() {
            let mut tombs = self.tombstones.borrow_mut();
            if !tombs.iter().any(|t| t == p) {
                tombs.push(p.to_string());
            }
            return true;
        }
        had_ram
    }
}

fn main() -> ExitCode {
    let smoke_mode = env::args().skip(1).any(|arg| arg == "--smoke");
    let mut window = match Win32Window::new("PulseOS Simulator v1.0.0", WIDTH, HEIGHT) {
        Ok(win) => win,
        Err(err) => {
            eprintln!("pulse-sim error: {err}");
            return ExitCode::FAILURE;
        }
    };

    let pixel_count = (WIDTH * HEIGHT) as usize;
    let mut backbuffer = vec![0u32; pixel_count];
    let mut wallpaper = vec![0u32; pixel_count];
    let mut dirty = DirtyRegions::<32>::with_size(WIDTH, HEIGHT);
    let mut events = Vec::new();
    let fs = PreviewFs::new();
    let procs = PreviewProcs::new();
    let mut desktop = Desktop::with_mode(WIDTH, HEIGHT, RuntimeMode::PreviewWin32);
    desktop.load_fs(&fs);
    let start_ms = Win32Window::ticks_ms();
    let mut rendered_frames = 0u64;

    desktop.sync_runtime(&procs, &mut dirty);
    desktop.invalidate_all(&mut dirty);

    while !window.is_closed() {
        let frame_start = Win32Window::ticks_ms();
        let elapsed_ms = frame_start.saturating_sub(start_ms);
        procs.tick(frame_start);
        desktop.set_time_ms(elapsed_ms, &mut dirty);
        desktop.sync_runtime(&procs, &mut dirty);

        events.clear();
        window.poll_events(&mut events);

        if window.take_repaint_flag() {
            desktop.invalidate_all(&mut dirty);
        }

        for event in &events {
            match desktop.handle_event_with_providers(*event, &mut dirty, &fs, &procs) {
                DesktopAction::None => {}
                DesktopAction::Quit | DesktopAction::PowerOff => return ExitCode::SUCCESS,
                DesktopAction::BenchFb => {
                    desktop.report_fb_bench(60, 12, 32, &mut dirty);
                }
            }
        }

        if desktop.take_bg_dirty() {
            desktop.rebuild_wallpaper(&mut wallpaper);
        }

        if !dirty.is_empty() {
            if let Some(mut surface) = Surface::new(&mut backbuffer, WIDTH, HEIGHT, WIDTH as usize) {
                desktop.render_dirty_with_bg(&mut surface, &dirty, Some(&wallpaper));
            }
            for &region in dirty.as_slice() {
                window.present(&backbuffer, WIDTH as usize, region);
            }
            dirty.clear();
            rendered_frames = rendered_frames.saturating_add(1);
        }

        if smoke_mode && rendered_frames >= 2 {
            println!("pulse-sim smoke ok (frames={rendered_frames})");
            return ExitCode::SUCCESS;
        }

        let elapsed = Win32Window::ticks_ms().saturating_sub(frame_start);
        if elapsed < FRAME_MS {
            Win32Window::sleep_ms((FRAME_MS - elapsed) as u32);
        }
    }

    ExitCode::SUCCESS
}
