mod win32;

use std::cell::RefCell;
use std::env;
use std::process::ExitCode;

use pulse_gfx::{DirtyRegions, DisplaySink, Surface};
use pulse_ui::{
    Desktop, DesktopAction, EXIT_CODE_KILLED, EXIT_CODE_PAGE_FAULT, FsDirEntry, FsProvider,
    ProcInfo, ProcProvider, ProcState, RuntimeMode, WallClock, make_dir_entry, make_proc_info,
};
use win32::Win32Window;

const WIDTH: u32 = 1024;
const HEIGHT: u32 = 640;
const FRAME_MS: u64 = 16;

const WELCOME_TXT: &[u8] = b"Welcome to PulseOS v0.5.0\n\nWin32 live preview mode.\nMock filesystem and processes mirror ferrum-kernel v0.4.0.\n\nTry Task Manager and 'run crash_test' in Terminal!\n";
const ABOUT_TXT: &[u8] = b"PulseOS v0.5.0\nArch   : x86_64 (no_std, zero external crates)\nKernel : ferrum-kernel v0.4.0 (PCB, swapgs, spawn, RTC)\nApps   : desktop, hello, crash_test, bench\n";
const ROADMAP_TXT: &[u8] = b"PulseOS Roadmap\n\n[x] v0.3 - mmap backbuffer, initrd VFS, Files, Terminal\n[x] v0.4 - 8x16 font, resize/max/min, themes, Notes\n[x] v0.5 - multi-process apps, Task Manager, RTC, crash demo\n[ ] v0.6 - IPC/shm compositor, writable RAMFS\n";
const SHORTCUTS_TXT: &[u8] = b"Shortcuts\n\nF1-F4   : Open Welcome/SysInfo/Files/Terminal\nDblClk  : Maximize / restore window\nUp/Down : Terminal command history\nTab     : Complete cmd/file or cycle focus\nCtrl+L  : Clear terminal\nWheel   : Scroll Files / Terminal\nEsc     : Exit\n";

struct MockProc {
    info: ProcInfo,
    exit_at_ms: Option<u64>,
    pending_code: u64,
}

struct PreviewProcsState {
    next_pid: u64,
    procs: Vec<MockProc>,
}

struct PreviewProcs {
    state: RefCell<PreviewProcsState>,
}

impl PreviewProcs {
    fn new() -> Self {
        Self {
            state: RefCell::new(PreviewProcsState {
                next_pid: 2,
                procs: vec![MockProc {
                    info: make_proc_info(1, "desktop", ProcState::Running, 0x001a_3000, 32, 320, 0),
                    exit_at_ms: None,
                    pending_code: 0,
                }],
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
}

struct PreviewFs;

impl FsProvider for PreviewFs {
    fn list_dir(&self, path: &str, out: &mut [FsDirEntry]) -> usize {
        let p = path.trim_matches('/');
        if p.is_empty() {
            let items = [
                make_dir_entry("welcome.txt", WELCOME_TXT.len() as u64, false),
                make_dir_entry("about.txt", ABOUT_TXT.len() as u64, false),
                make_dir_entry("notes", 0, true),
            ];
            let n = items.len().min(out.len());
            out[..n].copy_from_slice(&items[..n]);
            n
        } else if p == "notes" {
            let items = [
                make_dir_entry("roadmap.txt", ROADMAP_TXT.len() as u64, false),
                make_dir_entry("shortcuts.txt", SHORTCUTS_TXT.len() as u64, false),
            ];
            let n = items.len().min(out.len());
            out[..n].copy_from_slice(&items[..n]);
            n
        } else {
            0
        }
    }

    fn read_file(&self, path: &str, out: &mut [u8]) -> usize {
        let data: &[u8] = match path.trim_matches('/') {
            "welcome.txt" => WELCOME_TXT,
            "about.txt" => ABOUT_TXT,
            "notes/roadmap.txt" => ROADMAP_TXT,
            "notes/shortcuts.txt" => SHORTCUTS_TXT,
            _ => return 0,
        };
        let n = data.len().min(out.len());
        out[..n].copy_from_slice(&data[..n]);
        n
    }
}

fn main() -> ExitCode {
    let smoke_mode = env::args().skip(1).any(|arg| arg == "--smoke");
    let mut window = match Win32Window::new("PulseOS Simulator v0.5.0", WIDTH, HEIGHT) {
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
    let fs = PreviewFs;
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
