use pulse_gfx::{Rect, Surface};

use crate::theme::Theme;

pub const CURSOR_WIDTH: u32 = 12;
pub const CURSOR_HEIGHT: u32 = 18;

const CURSOR_BITMAP: [[u8; CURSOR_WIDTH as usize]; CURSOR_HEIGHT as usize] = [
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [1, 2, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [1, 2, 2, 1, 0, 0, 0, 0, 0, 0, 0, 0],
    [1, 2, 2, 2, 1, 0, 0, 0, 0, 0, 0, 0],
    [1, 2, 2, 2, 2, 1, 0, 0, 0, 0, 0, 0],
    [1, 2, 2, 2, 2, 2, 1, 0, 0, 0, 0, 0],
    [1, 2, 2, 2, 2, 2, 2, 1, 0, 0, 0, 0],
    [1, 2, 2, 2, 2, 2, 2, 2, 1, 0, 0, 0],
    [1, 2, 2, 2, 2, 2, 2, 2, 2, 1, 0, 0],
    [1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 0],
    [1, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1],
    [1, 2, 2, 1, 2, 2, 1, 0, 0, 0, 0, 0],
    [1, 2, 1, 0, 1, 2, 2, 1, 0, 0, 0, 0],
    [1, 1, 0, 0, 1, 2, 2, 1, 0, 0, 0, 0],
    [1, 0, 0, 0, 0, 1, 2, 2, 1, 0, 0, 0],
    [0, 0, 0, 0, 0, 1, 2, 2, 1, 0, 0, 0],
    [0, 0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 0],
];

pub const fn cursor_rect(x: i32, y: i32) -> Rect {
    Rect::new(x, y, CURSOR_WIDTH, CURSOR_HEIGHT)
}

pub fn draw_cursor(surface: &mut Surface<'_>, x: i32, y: i32, pressed: bool, theme: &Theme) {
    let fill = if pressed {
        theme.accent
    } else {
        theme.cursor_fill
    };
    for (row_idx, row) in CURSOR_BITMAP.iter().enumerate() {
        let py = y.saturating_add(row_idx as i32);
        for (col_idx, &pixel) in row.iter().enumerate() {
            let px = x.saturating_add(col_idx as i32);
            match pixel {
                1 => surface.put_pixel(px, py, theme.cursor_outline),
                2 => surface.put_pixel(px, py, fill),
                _ => {}
            }
        }
    }
}
