mod win32;

use std::env;
use std::process::ExitCode;

use pulse_gfx::{DirtyRegions, DisplaySink, Surface};
use pulse_ui::{Desktop, DesktopAction, FsDirEntry, FsProvider, RuntimeMode, make_dir_entry};
use win32::Win32Window;

const WIDTH: u32 = 1024;
const HEIGHT: u32 = 640;
const FRAME_MS: u64 = 16;

const WELCOME_TXT: &[u8] = b"Welcome to PulseOS v0.4.0\n\nWin32 live preview mode.\nMock filesystem mirrors the ustar initrd layout.\n\nTry Settings (themes & 8x16 font) and Notes!\n";
const ABOUT_TXT: &[u8] = b"PulseOS v0.4.0\nArch   : x86_64 (no_std, zero external crates)\nKernel : ferrum-kernel v0.3.0\n";
const ROADMAP_TXT: &[u8] = b"PulseOS Roadmap\n\n[x] v0.3 - mmap backbuffer, initrd VFS, Files, Terminal\n[x] v0.4 - 8x16 font, resize/max/min, themes, Notes\n[ ] v0.5 - multi-process apps, spawn/wait, crash demo\n[ ] v0.6 - IPC/shm compositor, writable RAMFS\n";
const SHORTCUTS_TXT: &[u8] = b"Shortcuts\n\nF1-F4   : Open Welcome/SysInfo/Files/Terminal\nDblClk  : Maximize / restore window\nUp/Down : Terminal command history\nTab     : Complete cmd/file or cycle focus\nCtrl+L  : Clear terminal\nWheel   : Scroll Files / Terminal\nEsc     : Exit\n";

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
    let mut window = match Win32Window::new("PulseOS Simulator v0.4.0", WIDTH, HEIGHT) {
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
    let mut desktop = Desktop::with_mode(WIDTH, HEIGHT, RuntimeMode::PreviewWin32);
    desktop.load_fs(&fs);
    let start_ms = Win32Window::ticks_ms();
    let mut rendered_frames = 0u64;

    desktop.invalidate_all(&mut dirty);

    while !window.is_closed() {
        let frame_start = Win32Window::ticks_ms();
        let elapsed_ms = frame_start.saturating_sub(start_ms);
        desktop.set_time_ms(elapsed_ms, &mut dirty);

        events.clear();
        window.poll_events(&mut events);

        if window.take_repaint_flag() {
            desktop.invalidate_all(&mut dirty);
        }

        for event in &events {
            match desktop.handle_event_with_fs(*event, &mut dirty, &fs) {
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
