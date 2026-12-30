mod win32;

use std::env;
use std::process::ExitCode;

use pulse_abi::{InputEvent, KeyCode, PointerButtons};
use pulse_gfx::{Color, DirtyRegions, DisplaySink, Rect, Surface};
use win32::Win32Window;

const WIDTH: u32 = 1024;
const HEIGHT: u32 = 640;
const FRAME_MS: u64 = 16;

const BG_TOP: Color = Color::rgb(0x10, 0x13, 0x1A);
const BG_BOTTOM: Color = Color::rgb(0x18, 0x1F, 0x2B);
const GRID_DOT: Color = Color::rgba(0x9A, 0xA8, 0xC2, 0x22);
const PANEL_BG: Color = Color::rgb(0x14, 0x19, 0x23);
const CARD_BG: Color = Color::rgb(0x1E, 0x25, 0x33);
const CARD_BORDER: Color = Color::rgb(0x2F, 0x3A, 0x4F);
const TEXT_MAIN: Color = Color::rgb(0xEC, 0xF1, 0xF8);
const TEXT_MUTED: Color = Color::rgb(0x8D, 0x9B, 0xB3);
const ACCENT: Color = Color::rgb(0xE0, 0x5A, 0x33);
const CYAN: Color = Color::rgb(0x38, 0xBD, 0xF8);
const MINT: Color = Color::rgb(0x34, 0xD3, 0x99);
const AMBER: Color = Color::rgb(0xF5, 0x9E, 0x0B);

struct DemoState {
    pointer_x: i32,
    pointer_y: i32,
    left_down: bool,
    last_key: String,
    uptime_secs: u64,
    dirty_count: usize,
    clicks: u32,
}

impl DemoState {
    fn new() -> Self {
        Self {
            pointer_x: (WIDTH / 2) as i32,
            pointer_y: (HEIGHT / 2) as i32,
            left_down: false,
            last_key: String::from("-"),
            uptime_secs: 0,
            dirty_count: 0,
            clicks: 0,
        }
    }
}

fn main() -> ExitCode {
    let smoke_mode = env::args().skip(1).any(|arg| arg == "--smoke");
    let mut window = match Win32Window::new("PulseOS Simulator - pulse-gfx", WIDTH, HEIGHT) {
        Ok(win) => win,
        Err(err) => {
            eprintln!("pulse-sim error: {err}");
            return ExitCode::FAILURE;
        }
    };

    let mut backbuffer = vec![BG_TOP.raw(); (WIDTH * HEIGHT) as usize];
    let mut dirty = DirtyRegions::<32>::with_size(WIDTH, HEIGHT);
    let mut events = Vec::new();
    let mut state = DemoState::new();
    let start_ms = Win32Window::ticks_ms();
    let mut rendered_frames = 0u64;

    dirty.add(Rect::new(0, 0, WIDTH, HEIGHT));

    while !window.is_closed() {
        let frame_start = Win32Window::ticks_ms();
        let uptime_secs = (frame_start.saturating_sub(start_ms)) / 1000;
        let old_status_rect = Rect::new(24, HEIGHT as i32 - 58, WIDTH - 48, 36);

        events.clear();
        window.poll_events(&mut events);

        let mut need_full = window.take_repaint_flag();
        let mut status_dirty = false;
        let mut pointer_dirty = false;
        let prev_pointer_rect = pointer_marker_rect(state.pointer_x, state.pointer_y);

        for event in &events {
            match *event {
                InputEvent::Quit => break,
                InputEvent::PointerMove { x, y } => {
                    if x != state.pointer_x || y != state.pointer_y {
                        state.pointer_x = x;
                        state.pointer_y = y;
                        pointer_dirty = true;
                        status_dirty = true;
                    }
                }
                InputEvent::PointerButton {
                    button,
                    pressed,
                    x,
                    y,
                } => {
                    state.pointer_x = x;
                    state.pointer_y = y;
                    if button.contains(PointerButtons::LEFT) {
                        if pressed && !state.left_down {
                            state.clicks = state.clicks.saturating_add(1);
                        }
                        state.left_down = pressed;
                        pointer_dirty = true;
                        status_dirty = true;
                    }
                }
                InputEvent::KeyDown { code, scalar, .. } => {
                    if code == KeyCode::Escape {
                        return ExitCode::SUCCESS;
                    }
                    if code == KeyCode::Char && scalar != 0 {
                        if let Some(ch) = char::from_u32(scalar) {
                            if ch == 'r' || ch == 'R' {
                                need_full = true;
                            }
                            state.last_key = format!("'{ch}'");
                        }
                    } else {
                        state.last_key = format!("{code:?}");
                    }
                    status_dirty = true;
                }
                _ => {}
            }
        }

        if uptime_secs != state.uptime_secs {
            state.uptime_secs = uptime_secs;
            status_dirty = true;
        }

        if need_full {
            dirty.add(Rect::new(0, 0, WIDTH, HEIGHT));
        } else {
            if pointer_dirty {
                dirty.add(prev_pointer_rect);
                dirty.add(pointer_marker_rect(state.pointer_x, state.pointer_y));
            }
            if status_dirty {
                dirty.add(old_status_rect);
            }
        }

        if !dirty.is_empty() {
            state.dirty_count = dirty.len();
            if let Some(mut surface) = Surface::new(&mut backbuffer, WIDTH, HEIGHT, WIDTH as usize) {
                for &region in dirty.as_slice() {
                    let clip = Rect::from_damage_rect(region);
                    surface.set_clip(clip);
                    render_scene(&mut surface, &state);
                    surface.reset_clip();
                }
            }
            for &region in dirty.as_slice() {
                window.present(&backbuffer, WIDTH as usize, region);
            }
            dirty.clear();
            rendered_frames = rendered_frames.saturating_add(1);
        }

        if smoke_mode && rendered_frames >= 3 {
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

fn pointer_marker_rect(x: i32, y: i32) -> Rect {
    Rect::new(x.saturating_sub(14), y.saturating_sub(14), 29, 29)
}

fn render_scene(surface: &mut Surface<'_>, state: &DemoState) {
    let full = surface.bounds();
    surface.fill_gradient_v(full, BG_TOP, BG_BOTTOM);

    let mut gy = 56i32;
    while gy < HEIGHT as i32 - 48 {
        let mut gx = 24i32;
        while gx < WIDTH as i32 {
            surface.blend_pixel(gx, gy, GRID_DOT);
            gx += 32;
        }
        gy += 32;
    }

    let top_bar = Rect::new(0, 0, WIDTH, 42);
    surface.fill_rect(top_bar, PANEL_BG);
    surface.fill_rect(Rect::new(0, 41, WIDTH, 1), CARD_BORDER);
    surface.fill_rounded_rect(Rect::new(16, 11, 20, 20), 6, ACCENT);
    surface.draw_text(48, 14, "PulseOS", TEXT_MAIN, 2);
    surface.draw_text(176, 18, "pulse-gfx live preview", TEXT_MUTED, 1);

    let badge = Rect::new(WIDTH as i32 - 140, 10, 124, 22);
    surface.fill_rounded_rect(badge, 6, CARD_BG);
    surface.stroke_rounded_rect(badge, 6, CARD_BORDER);
    surface.draw_text(WIDTH as i32 - 124, 17, "1024 x 640", CYAN, 1);

    let left_card = Rect::new(24, 66, 476, 250);
    draw_card(surface, left_card, "PRIMITIVES & ALPHA");
    surface.fill_rounded_rect(Rect::new(48, 120, 150, 100), 14, Color::rgba(0xE0, 0x5A, 0x33, 0xCC));
    surface.fill_rounded_rect(Rect::new(112, 150, 150, 100), 14, Color::rgba(0x38, 0xBD, 0xF8, 0xAA));
    surface.fill_rounded_rect(Rect::new(176, 180, 150, 100), 14, Color::rgba(0x34, 0xD3, 0x99, 0x99));
    surface.stroke_rounded_rect(Rect::new(348, 120, 128, 160), 12, AMBER);
    surface.stroke_rect(Rect::new(364, 136, 96, 128), 2, CARD_BORDER);
    surface.draw_line(364, 136, 459, 263, CYAN);
    surface.draw_line(459, 136, 364, 263, ACCENT);

    let right_card = Rect::new(524, 66, 476, 250);
    draw_card(surface, right_card, "TYPOGRAPHY & PALETTE");
    surface.draw_text(548, 120, "PulseOS 8x8", TEXT_MAIN, 2);
    surface.draw_text(548, 148, "ABCDEFGHIJKLMNOPQRSTUVWXYZ", TEXT_MUTED, 1);
    surface.draw_text(548, 164, "abcdefghijklmnopqrstuvwxyz", TEXT_MUTED, 1);
    surface.draw_text(548, 180, "0123456789  +-=*/:!?[]{}", TEXT_MAIN, 1);
    surface.draw_text(548, 200, "Esc: quit   R: full redraw", CYAN, 1);

    let swatches = [ACCENT, CYAN, MINT, AMBER, Color::rgb(0x64, 0x74, 0x8B)];
    for (idx, color) in swatches.iter().enumerate() {
        let sx = 548 + idx as i32 * 84;
        let box_rect = Rect::new(sx, 232, 68, 52);
        surface.fill_rounded_rect(box_rect, 8, *color);
        surface.stroke_rounded_rect(box_rect, 8, Color::rgba(255, 255, 255, 0x30));
    }

    let canvas_card = Rect::new(24, 338, 976, 224);
    draw_card(surface, canvas_card, "INTERACTIVE SURFACE (MOVE / CLICK / TYPE)");
    surface.fill_gradient_v(
        Rect::new(48, 392, 928, 146),
        Color::rgb(0x13, 0x18, 0x22),
        Color::rgb(0x1D, 0x26, 0x36),
    );
    surface.stroke_rounded_rect(Rect::new(48, 392, 928, 146), 8, CARD_BORDER);
    surface.draw_text(
        68,
        412,
        "Move the mouse to test dirty-rect redraw and Win32 events.",
        TEXT_MUTED,
        1,
    );
    surface.draw_text(
        68,
        432,
        "Next step: pulse-ui desktop with draggable windows.",
        MINT,
        1,
    );

    let marker_color = if state.left_down { ACCENT } else { CYAN };
    surface.draw_line(
        state.pointer_x - 10,
        state.pointer_y,
        state.pointer_x + 10,
        state.pointer_y,
        marker_color,
    );
    surface.draw_line(
        state.pointer_x,
        state.pointer_y - 10,
        state.pointer_x,
        state.pointer_y + 10,
        marker_color,
    );
    surface.stroke_rounded_rect(
        Rect::new(state.pointer_x - 6, state.pointer_y - 6, 13, 13),
        4,
        Color::rgba(marker_color.r(), marker_color.g(), marker_color.b(), 0xCC),
    );

    let status_bar = Rect::new(24, HEIGHT as i32 - 58, WIDTH - 48, 36);
    surface.fill_rounded_rect(status_bar, 8, PANEL_BG);
    surface.stroke_rounded_rect(status_bar, 8, CARD_BORDER);
    let status = format!(
        "ptr: ({:4}, {:3})   clicks: {}   key: {}   dirty: {}   uptime: {}s",
        state.pointer_x,
        state.pointer_y,
        state.clicks,
        state.last_key,
        state.dirty_count,
        state.uptime_secs
    );
    surface.draw_text(40, HEIGHT as i32 - 44, &status, TEXT_MAIN, 1);
}

fn draw_card(surface: &mut Surface<'_>, rect: Rect, title: &str) {
    surface.fill_rounded_rect(rect, 10, CARD_BG);
    surface.stroke_rounded_rect(rect, 10, CARD_BORDER);
    surface.draw_text(rect.x + 20, rect.y + 16, title, TEXT_MUTED, 1);
    surface.fill_rect(
        Rect::new(rect.x + 16, rect.y + 34, rect.width.saturating_sub(32), 1),
        CARD_BORDER,
    );
}
