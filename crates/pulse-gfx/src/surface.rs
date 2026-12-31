use pulse_abi::{DamageRect, FbInfo};

use crate::color::Color;
use crate::font::{FontKind, GLYPH_HEIGHT, GLYPH_WIDTH, glyph, glyph_8x16};
use crate::rect::Rect;

pub trait DisplaySink {
    fn info(&self) -> FbInfo;
    fn present(&mut self, src: &[u32], stride_pixels: usize, region: DamageRect);
}

pub struct Surface<'a> {
    pixels: &'a mut [u32],
    width: u32,
    height: u32,
    stride_pixels: usize,
    clip: Rect,
}

impl<'a> Surface<'a> {
    pub fn new(
        pixels: &'a mut [u32],
        width: u32,
        height: u32,
        stride_pixels: usize,
    ) -> Option<Self> {
        if width == 0 || height == 0 || stride_pixels < width as usize {
            return None;
        }
        let required = stride_pixels.checked_mul(height as usize)?;
        if pixels.len() < required {
            return None;
        }
        let bounds = Rect::new(0, 0, width, height);
        Some(Self {
            pixels,
            width,
            height,
            stride_pixels,
            clip: bounds,
        })
    }

    pub const fn width(&self) -> u32 {
        self.width
    }

    pub const fn height(&self) -> u32 {
        self.height
    }

    pub const fn stride_pixels(&self) -> usize {
        self.stride_pixels
    }

    pub const fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.width, self.height)
    }

    pub const fn clip(&self) -> Rect {
        self.clip
    }

    pub fn set_clip(&mut self, clip: Rect) {
        self.clip = self.bounds().intersect(clip);
    }

    pub fn reset_clip(&mut self) {
        self.clip = self.bounds();
    }

    pub fn pixels(&self) -> &[u32] {
        self.pixels
    }

    pub fn pixels_mut(&mut self) -> &mut [u32] {
        self.pixels
    }

    pub fn read_pixel(&self, x: i32, y: i32) -> Option<Color> {
        if !self.bounds().contains(x, y) {
            return None;
        }
        let idx = y as usize * self.stride_pixels + x as usize;
        Some(Color::from_raw(self.pixels[idx]))
    }

    pub fn put_pixel(&mut self, x: i32, y: i32, color: Color) {
        if !self.clip.contains(x, y) {
            return;
        }
        let idx = y as usize * self.stride_pixels + x as usize;
        self.pixels[idx] = color.raw();
    }

    pub fn blend_pixel(&mut self, x: i32, y: i32, color: Color) {
        let alpha = color.a();
        if alpha == 0 || !self.clip.contains(x, y) {
            return;
        }
        let idx = y as usize * self.stride_pixels + x as usize;
        if alpha == 255 {
            self.pixels[idx] = color.raw();
        } else {
            let dst = Color::from_raw(self.pixels[idx]);
            self.pixels[idx] = color.blend_over(dst).raw();
        }
    }

    pub fn clear(&mut self, color: Color) {
        self.fill_rect(self.clip, color);
    }

    pub fn fill_rect(&mut self, rect: Rect, color: Color) {
        let alpha = color.a();
        if alpha == 0 {
            return;
        }
        let target = rect.intersect(self.clip);
        if target.is_empty() {
            return;
        }
        let x0 = target.x as usize;
        let x1 = x0 + target.width as usize;
        let y0 = target.y as usize;
        let y1 = y0 + target.height as usize;

        if alpha == 255 {
            let raw = color.raw();
            for y in y0..y1 {
                let row_start = y * self.stride_pixels;
                self.pixels[row_start + x0..row_start + x1].fill(raw);
            }
        } else {
            for y in y0..y1 {
                let row_start = y * self.stride_pixels;
                for px in &mut self.pixels[row_start + x0..row_start + x1] {
                    *px = color.blend_over(Color::from_raw(*px)).raw();
                }
            }
        }
    }

    pub fn stroke_rect(&mut self, rect: Rect, thickness: u32, color: Color) {
        if rect.is_empty() || thickness == 0 || color.a() == 0 {
            return;
        }
        let t = thickness.min(rect.width).min(rect.height);
        self.fill_rect(Rect::new(rect.x, rect.y, rect.width, t), color);
        if rect.height <= t {
            return;
        }
        let bottom_t = t.min(rect.height - t);
        let bottom_y = rect.y.saturating_add((rect.height - bottom_t) as i32);
        self.fill_rect(Rect::new(rect.x, bottom_y, rect.width, bottom_t), color);

        let mid_h = rect.height - t - bottom_t;
        if mid_h == 0 {
            return;
        }
        let mid_y = rect.y.saturating_add(t as i32);
        self.fill_rect(Rect::new(rect.x, mid_y, t, mid_h), color);
        if rect.width > t {
            let right_t = t.min(rect.width - t);
            let right_x = rect.x.saturating_add((rect.width - right_t) as i32);
            self.fill_rect(Rect::new(right_x, mid_y, right_t, mid_h), color);
        }
    }

    pub fn fill_gradient_v(&mut self, rect: Rect, top: Color, bottom: Color) {
        let target = rect.intersect(self.clip);
        if target.is_empty() {
            return;
        }
        if rect.height <= 1 {
            self.fill_rect(target, top);
            return;
        }
        let denom = (rect.height - 1) as u64;
        let x0 = target.x as usize;
        let x1 = x0 + target.width as usize;
        let y0 = target.y as usize;
        let y1 = y0 + target.height as usize;

        for y in y0..y1 {
            let rel_y = (y as i64 - rect.y as i64) as u64;
            let t = ((rel_y * 255 + denom / 2) / denom) as u8;
            let color = top.lerp(bottom, t);
            let alpha = color.a();
            if alpha == 0 {
                continue;
            }
            let row_start = y * self.stride_pixels;
            if alpha == 255 {
                self.pixels[row_start + x0..row_start + x1].fill(color.raw());
            } else {
                for px in &mut self.pixels[row_start + x0..row_start + x1] {
                    *px = color.blend_over(Color::from_raw(*px)).raw();
                }
            }
        }
    }

    pub fn fill_rounded_rect(&mut self, rect: Rect, radius: u32, color: Color) {
        if rect.is_empty() || color.a() == 0 {
            return;
        }
        let r = radius.min(rect.width / 2).min(rect.height / 2);
        if r < 2 {
            self.fill_rect(rect, color);
            return;
        }
        for row in 0..r {
            let inset = rounded_corner_inset(row, rect.height, r);
            let span_w = rect.width.saturating_sub(inset.saturating_mul(2));
            if span_w > 0 {
                let x = rect.x.saturating_add(inset as i32);
                self.fill_rect(Rect::new(x, rect.y.saturating_add(row as i32), span_w, 1), color);
                let bottom_row = rect.height - 1 - row;
                self.fill_rect(
                    Rect::new(x, rect.y.saturating_add(bottom_row as i32), span_w, 1),
                    color,
                );
            }
        }
        let mid_h = rect.height.saturating_sub(r.saturating_mul(2));
        if mid_h > 0 {
            self.fill_rect(
                Rect::new(rect.x, rect.y.saturating_add(r as i32), rect.width, mid_h),
                color,
            );
        }
    }

    pub fn stroke_rounded_rect(&mut self, rect: Rect, radius: u32, color: Color) {
        if rect.is_empty() || color.a() == 0 {
            return;
        }
        if rect.width <= 2 || rect.height <= 2 {
            self.fill_rect(rect, color);
            return;
        }
        let r = radius.min(rect.width / 2).min(rect.height / 2);
        if r < 2 {
            self.stroke_rect(rect, 1, color);
            return;
        }
        let inner_h = rect.height - 2;
        let inner_r = (r - 1).min((rect.width - 2) / 2).min(inner_h / 2);

        for row in 0..rect.height {
            let outer = rounded_corner_inset(row, rect.height, r);
            let y = rect.y.saturating_add(row as i32);
            if row == 0 || row == rect.height - 1 {
                let span_w = rect.width.saturating_sub(outer.saturating_mul(2));
                if span_w > 0 {
                    self.fill_rect(Rect::new(rect.x.saturating_add(outer as i32), y, span_w, 1), color);
                }
            } else {
                let inner_base = if inner_r < 2 {
                    0
                } else {
                    rounded_corner_inset(row - 1, inner_h, inner_r)
                };
                let inner = (1 + inner_base).max(outer + 1).min(rect.width / 2);
                let side_w = inner.saturating_sub(outer);
                if side_w > 0 {
                    let left_x = rect.x.saturating_add(outer as i32);
                    let right_x = rect.x.saturating_add((rect.width - inner) as i32);
                    self.fill_rect(Rect::new(left_x, y, side_w, 1), color);
                    if right_x > left_x.saturating_add(side_w as i32) {
                        self.fill_rect(Rect::new(right_x, y, side_w, 1), color);
                    } else {
                        let gap_right = rect.x.saturating_add((rect.width - outer) as i32);
                        let merged_x = left_x.saturating_add(side_w as i32);
                        let rem = gap_right as i64 - merged_x as i64;
                        if rem > 0 {
                            self.fill_rect(Rect::new(merged_x, y, rem as u32, 1), color);
                        }
                    }
                }
            }
        }
    }

    pub fn draw_line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, color: Color) {
        if color.a() == 0 {
            return;
        }
        let mut x = x0 as i64;
        let mut y = y0 as i64;
        let end_x = x1 as i64;
        let end_y = y1 as i64;
        let dx = (end_x - x).abs();
        let dy = -(end_y - y).abs();
        let sx = if x < end_x { 1 } else { -1 };
        let sy = if y < end_y { 1 } else { -1 };
        let mut err = dx + dy;

        loop {
            if x >= i32::MIN as i64 && x <= i32::MAX as i64 && y >= i32::MIN as i64 && y <= i32::MAX as i64 {
                self.blend_pixel(x as i32, y as i32, color);
            }
            if x == end_x && y == end_y {
                break;
            }
            let e2 = err * 2;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }

    pub fn blit_opaque(
        &mut self,
        dst_x: i32,
        dst_y: i32,
        src: &[u32],
        src_w: u32,
        src_h: u32,
        src_stride: usize,
    ) {
        if src_w == 0 || src_h == 0 || src_stride < src_w as usize {
            return;
        }
        let Some(needed) = src_stride.checked_mul(src_h as usize) else {
            return;
        };
        if src.len() < needed {
            return;
        }
        let target = Rect::new(dst_x, dst_y, src_w, src_h).intersect(self.clip);
        if target.is_empty() {
            return;
        }
        let src_x0 = (target.x as i64 - dst_x as i64) as usize;
        let src_y0 = (target.y as i64 - dst_y as i64) as usize;
        let dst_x0 = target.x as usize;
        let dst_y0 = target.y as usize;
        let copy_w = target.width as usize;

        for row in 0..target.height as usize {
            let s_off = (src_y0 + row) * src_stride + src_x0;
            let d_off = (dst_y0 + row) * self.stride_pixels + dst_x0;
            self.pixels[d_off..d_off + copy_w].copy_from_slice(&src[s_off..s_off + copy_w]);
        }
    }

    pub fn blit_alpha(
        &mut self,
        dst_x: i32,
        dst_y: i32,
        src: &[u32],
        src_w: u32,
        src_h: u32,
        src_stride: usize,
    ) {
        if src_w == 0 || src_h == 0 || src_stride < src_w as usize {
            return;
        }
        let Some(needed) = src_stride.checked_mul(src_h as usize) else {
            return;
        };
        if src.len() < needed {
            return;
        }
        let target = Rect::new(dst_x, dst_y, src_w, src_h).intersect(self.clip);
        if target.is_empty() {
            return;
        }
        let src_x0 = (target.x as i64 - dst_x as i64) as usize;
        let src_y0 = (target.y as i64 - dst_y as i64) as usize;
        let dst_x0 = target.x as usize;
        let dst_y0 = target.y as usize;
        let copy_w = target.width as usize;

        for row in 0..target.height as usize {
            let s_off = (src_y0 + row) * src_stride + src_x0;
            let d_off = (dst_y0 + row) * self.stride_pixels + dst_x0;
            for col in 0..copy_w {
                let color = Color::from_raw(src[s_off + col]);
                let alpha = color.a();
                if alpha == 0 {
                    continue;
                }
                if alpha == 255 {
                    self.pixels[d_off + col] = color.raw();
                } else {
                    let dst = Color::from_raw(self.pixels[d_off + col]);
                    self.pixels[d_off + col] = color.blend_over(dst).raw();
                }
            }
        }
    }

    pub fn draw_char(&mut self, x: i32, y: i32, ch: char, color: Color, scale: u32) -> u32 {
        self.draw_glyph_rows(x, y, glyph(ch), GLYPH_HEIGHT, color, scale)
    }

    pub fn draw_char_font(
        &mut self,
        x: i32,
        y: i32,
        ch: char,
        color: Color,
        font: FontKind,
        scale: u32,
    ) -> u32 {
        match font {
            FontKind::Small8x8 => self.draw_glyph_rows(x, y, glyph(ch), GLYPH_HEIGHT, color, scale),
            FontKind::Tall8x16 => {
                let rows = glyph_8x16(ch);
                self.draw_glyph_rows(x, y, &rows, font.glyph_height(), color, scale)
            }
        }
    }

    fn draw_glyph_rows(
        &mut self,
        x: i32,
        y: i32,
        bitmap: &[u8],
        height: u32,
        color: Color,
        scale: u32,
    ) -> u32 {
        let scale = scale.max(1);
        let advance = GLYPH_WIDTH.saturating_mul(scale);
        let alpha = color.a();
        if alpha == 0 {
            return advance;
        }
        let glyph_rect = Rect::new(x, y, advance, height.saturating_mul(scale));
        let clipped = glyph_rect.intersect(self.clip);
        if clipped.is_empty() {
            return advance;
        }
        if scale == 1 {
            let col_start = (clipped.x - x) as u32;
            let col_end = col_start + clipped.width;
            let row_start = (clipped.y - y) as usize;
            let row_end = row_start + clipped.height as usize;
            let raw = color.raw();

            for (row_idx, &bits) in bitmap.iter().enumerate().take(row_end).skip(row_start) {
                if bits == 0 {
                    continue;
                }
                let py = (y + row_idx as i32) as usize;
                let dst_row = py * self.stride_pixels;
                for col_idx in col_start..col_end {
                    if (bits & (0x80u8 >> col_idx)) != 0 {
                        let px = (x + col_idx as i32) as usize;
                        if alpha == 255 {
                            self.pixels[dst_row + px] = raw;
                        } else {
                            let dst = Color::from_raw(self.pixels[dst_row + px]);
                            self.pixels[dst_row + px] = color.blend_over(dst).raw();
                        }
                    }
                }
            }
            return advance;
        }
        for (row_idx, &bits) in bitmap.iter().enumerate() {
            if bits == 0 {
                continue;
            }
            let py = y.saturating_add((row_idx as u32).saturating_mul(scale) as i32);
            for col_idx in 0..GLYPH_WIDTH {
                if (bits & (0x80u8 >> col_idx)) != 0 {
                    let px = x.saturating_add(col_idx.saturating_mul(scale) as i32);
                    self.fill_rect(Rect::new(px, py, scale, scale), color);
                }
            }
        }
        advance
    }

    pub fn draw_text(&mut self, x: i32, y: i32, text: &str, color: Color, scale: u32) -> (u32, u32) {
        self.draw_text_font(x, y, text, color, FontKind::Small8x8, scale)
    }

    pub fn draw_text_font(
        &mut self,
        x: i32,
        y: i32,
        text: &str,
        color: Color,
        font: FontKind,
        scale: u32,
    ) -> (u32, u32) {
        if text.is_empty() {
            return (0, 0);
        }
        let scale = scale.max(1);
        let line_h = font.glyph_height().saturating_mul(scale);
        let mut cursor_x = x;
        let mut cursor_y = y;
        let mut max_w = 0u32;
        let mut line_w = 0u32;
        let mut lines = 1u32;

        for ch in text.chars() {
            if ch == '\n' {
                if line_w > max_w {
                    max_w = line_w;
                }
                line_w = 0;
                cursor_x = x;
                cursor_y = cursor_y.saturating_add(line_h as i32);
                lines = lines.saturating_add(1);
            } else {
                let adv = self.draw_char_font(cursor_x, cursor_y, ch, color, font, scale);
                cursor_x = cursor_x.saturating_add(adv as i32);
                line_w = line_w.saturating_add(adv);
            }
        }
        if line_w > max_w {
            max_w = line_w;
        }
        (max_w, lines.saturating_mul(line_h))
    }
}

fn rounded_corner_inset(row: u32, height: u32, radius: u32) -> u32 {
    let dist_y = if row < radius {
        row
    } else if row >= height - radius {
        height - 1 - row
    } else {
        return 0;
    };

    let r2 = (radius as u64) * 2;
    let r2_sq = r2 * r2;
    let dy2 = r2 - 1 - (dist_y as u64) * 2;
    let dy2_sq = dy2 * dy2;

    for col in 0..radius {
        let dx2 = r2 - 1 - (col as u64) * 2;
        if dx2 * dx2 + dy2_sq <= r2_sq {
            return col;
        }
    }
    radius
}
