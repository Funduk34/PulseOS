mod win32;

use std::env;
use std::process::ExitCode;

use pulse_gfx::{DirtyRegions, DisplaySink, Surface};
use pulse_ui::{Desktop, DesktopAction, RuntimeMode};
use win32::Win32Window;

const WIDTH: u32 = 1024;
const HEIGHT: u32 = 640;
const FRAME_MS: u64 = 16;

fn main() -> ExitCode {
    let smoke_mode = env::args().skip(1).any(|arg| arg == "--smoke");
    let mut window = match Win32Window::new("PulseOS Simulator", WIDTH, HEIGHT) {
        Ok(win) => win,
        Err(err) => {
            eprintln!("pulse-sim error: {err}");
            return ExitCode::FAILURE;
        }
    };

    let mut backbuffer = vec![0u32; (WIDTH * HEIGHT) as usize];
    let mut dirty = DirtyRegions::<32>::with_size(WIDTH, HEIGHT);
    let mut events = Vec::new();
    let mut desktop = Desktop::with_mode(WIDTH, HEIGHT, RuntimeMode::PreviewWin32);
    let start_ms = Win32Window::ticks_ms();
    let mut rendered_frames = 0u64;

    desktop.invalidate_all(&mut dirty);

    while !window.is_closed() {
        let frame_start = Win32Window::ticks_ms();
        let uptime_secs = frame_start.saturating_sub(start_ms) / 1000;

        events.clear();
        window.poll_events(&mut events);

        if window.take_repaint_flag() {
            desktop.invalidate_all(&mut dirty);
        }

        for event in &events {
            if desktop.handle_event(*event, &mut dirty) == DesktopAction::Quit {
                return ExitCode::SUCCESS;
            }
        }

        desktop.set_uptime_secs(uptime_secs, &mut dirty);

        if !dirty.is_empty() {
            if let Some(mut surface) = Surface::new(&mut backbuffer, WIDTH, HEIGHT, WIDTH as usize) {
                desktop.render_dirty(&mut surface, &dirty);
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
