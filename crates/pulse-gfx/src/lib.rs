#![no_std]

pub mod color;
pub mod font;
pub mod rect;
pub mod surface;

pub use color::Color;
pub use font::{
    FontKind, GLYPH_HEIGHT, GLYPH_HEIGHT_16, GLYPH_WIDTH, glyph, glyph_8x16, measure_text,
    measure_text_font,
};
pub use pulse_abi::{DamageRect, FbInfo, PixelFormat};
pub use rect::{DirtyRegions, Rect};
pub use surface::{DisplaySink, Surface};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_blend_and_lerp() {
        let dst = Color::rgb(100, 100, 100);
        assert_eq!(Color::TRANSPARENT.blend_over(dst), dst);
        let solid = Color::rgb(20, 40, 60);
        assert_eq!(solid.blend_over(dst), solid);

        let semi = Color::rgba(200, 0, 100, 128);
        let out = semi.blend_over(dst);
        assert_eq!(out.a(), 255);
        assert!(out.r() > 140 && out.r() < 160);
        assert!(out.g() > 40 && out.g() < 60);
        assert_eq!(out.b(), 100);

        assert_eq!(Color::BLACK.lerp(Color::WHITE, 0), Color::BLACK);
        assert_eq!(Color::BLACK.lerp(Color::WHITE, 255), Color::WHITE);
        let mid = Color::BLACK.lerp(Color::WHITE, 128);
        assert_eq!(mid.r(), 128);
    }

    #[test]
    fn rect_geometry_and_overflow_safety() {
        let a = Rect::new(-10, -5, 20, 15);
        let b = Rect::new(0, 0, 100, 100);
        assert_eq!(a.intersect(b), Rect::new(0, 0, 10, 10));
        assert!(!a.contains(-11, 0));
        assert!(a.contains(-10, -5));
        assert!(!a.contains(10, 10));

        let c = Rect::new(i32::MAX - 2, 0, 10, 10);
        assert_eq!(c.intersect(b), Rect::EMPTY);

        let u = Rect::new(2, 3, 4, 5).union(Rect::new(10, 1, 2, 2));
        assert_eq!(u, Rect::new(2, 1, 10, 7));
        assert_eq!(Rect::new(5, 5, 10, 10).inset(2), Rect::new(7, 7, 6, 6));
        assert_eq!(Rect::new(5, 5, 4, 4).inset(2), Rect::EMPTY);
    }

    #[test]
    fn surface_stride_and_clipping() {
        let mut buf = [0xAA55_AA55u32; 12 * 6];
        let mut surface = Surface::new(&mut buf, 8, 6, 12).expect("valid surface");
        surface.clear(Color::BLACK);
        surface.set_clip(Rect::new(2, 1, 4, 3));
        surface.fill_rect(Rect::new(0, 0, 8, 6), Color::RED);

        assert_eq!(surface.read_pixel(1, 1), Some(Color::BLACK));
        assert_eq!(surface.read_pixel(2, 1), Some(Color::RED));
        assert_eq!(surface.read_pixel(5, 3), Some(Color::RED));
        assert_eq!(surface.read_pixel(6, 3), Some(Color::BLACK));

        for y in 0..6usize {
            for x in 8..12usize {
                assert_eq!(surface.pixels()[y * 12 + x], 0xAA55_AA55);
            }
        }

        assert!(Surface::new(&mut buf, 8, 6, 4).is_none());
        assert!(Surface::new(&mut buf, 0, 6, 12).is_none());
    }

    #[test]
    fn rounded_rect_and_border() {
        let mut buf = [Color::BLACK.raw(); 20 * 20];
        let mut surface = Surface::new(&mut buf, 20, 20, 20).expect("valid surface");
        let r = Rect::new(2, 2, 16, 16);
        surface.fill_rounded_rect(r, 4, Color::WHITE);
        assert_eq!(surface.read_pixel(2, 2), Some(Color::BLACK));
        assert_eq!(surface.read_pixel(17, 2), Some(Color::BLACK));
        assert_eq!(surface.read_pixel(10, 10), Some(Color::WHITE));

        surface.clear(Color::BLACK);
        surface.stroke_rounded_rect(r, 4, Color::RED);
        assert_eq!(surface.read_pixel(2, 2), Some(Color::BLACK));
        assert_eq!(surface.read_pixel(10, 2), Some(Color::RED));
        assert_eq!(surface.read_pixel(10, 17), Some(Color::RED));
        assert_eq!(surface.read_pixel(2, 10), Some(Color::RED));
        assert_eq!(surface.read_pixel(17, 10), Some(Color::RED));
        assert_eq!(surface.read_pixel(10, 10), Some(Color::BLACK));
    }

    #[test]
    fn stroke_rect_no_double_blend() {
        let mut buf = [Color::BLACK.raw(); 10 * 10];
        let mut surface = Surface::new(&mut buf, 10, 10, 10).expect("valid surface");
        let border = Color::rgba(255, 0, 0, 128);
        surface.stroke_rect(Rect::new(1, 1, 8, 8), 2, border);
        let corner = surface.read_pixel(1, 1).expect("corner");
        let side = surface.read_pixel(4, 1).expect("side");
        assert_eq!(corner, side);
        assert_eq!(surface.read_pixel(4, 4), Some(Color::BLACK));
    }

    #[test]
    fn line_and_blit() {
        let mut buf = [Color::BLACK.raw(); 16 * 16];
        let mut surface = Surface::new(&mut buf, 16, 16, 16).expect("valid surface");
        surface.draw_line(0, 0, 15, 15, Color::GREEN);
        for i in 0..16 {
            assert_eq!(surface.read_pixel(i, i), Some(Color::GREEN));
        }

        let sprite = [
            Color::TRANSPARENT.raw(),
            Color::RED.raw(),
            Color::rgba(0, 0, 255, 128).raw(),
            Color::WHITE.raw(),
        ];
        surface.clear(Color::BLACK);
        surface.blit_alpha(4, 4, &sprite, 2, 2, 2);
        assert_eq!(surface.read_pixel(4, 4), Some(Color::BLACK));
        assert_eq!(surface.read_pixel(5, 4), Some(Color::RED));
        let blended = surface.read_pixel(4, 5).expect("blended");
        assert!(blended.b() > 120 && blended.b() < 135);
        assert_eq!(surface.read_pixel(5, 5), Some(Color::WHITE));
    }

    #[test]
    fn dirty_regions_coalesce_and_cap() {
        let mut dirty = DirtyRegions::<4>::with_size(100, 100);
        dirty.add(Rect::EMPTY);
        dirty.add(Rect::new(200, 200, 10, 10));
        assert!(dirty.is_empty());

        dirty.add(Rect::new(-5, -5, 15, 15));
        assert_eq!(dirty.len(), 1);
        assert_eq!(dirty.as_slice()[0], DamageRect::new(0, 0, 10, 10));

        dirty.add(Rect::new(5, 5, 15, 15));
        assert_eq!(dirty.len(), 1);
        assert_eq!(dirty.as_slice()[0], DamageRect::new(0, 0, 20, 20));

        dirty.add(Rect::new(40, 0, 5, 5));
        dirty.add(Rect::new(60, 0, 5, 5));
        dirty.add(Rect::new(80, 0, 5, 5));
        assert_eq!(dirty.len(), 4);
        dirty.add(Rect::new(82, 2, 6, 6));
        assert_eq!(dirty.len(), 4);
        dirty.add(Rect::new(90, 90, 5, 5));
        assert!(dirty.len() <= 4);
    }

    #[test]
    fn text_measure_and_draw() {
        assert_eq!(measure_text("", 1), (0, 0));
        assert_eq!(measure_text("Pulse", 1), (40, 8));
        assert_eq!(measure_text("AB\nC", 2), (32, 32));

        let mut buf = [Color::BLACK.raw(); 32 * 16];
        let mut surface = Surface::new(&mut buf, 32, 16, 32).expect("valid surface");
        let (w, h) = surface.draw_text(2, 2, "Hi", Color::WHITE, 1);
        assert_eq!((w, h), (16, 8));
        assert!(surface.pixels().iter().any(|&px| px == Color::WHITE.raw()));
    }

    #[test]
    fn font_8x16_measure_and_draw() {
        assert_eq!(measure_text_font("Pulse", FontKind::Tall8x16, 1), (40, 16));
        assert_eq!(FontKind::Tall8x16.glyph_height(), 16);
        let g = glyph_8x16('A');
        assert!(g.iter().any(|&row| row != 0));

        let mut buf = [Color::BLACK.raw(); 32 * 24];
        let mut surface = Surface::new(&mut buf, 32, 24, 32).expect("valid surface");
        let (w, h) = surface.draw_text_font(2, 2, "Hi", Color::WHITE, FontKind::Tall8x16, 1);
        assert_eq!((w, h), (16, 16));
        assert!(surface.pixels().iter().any(|&px| px == Color::WHITE.raw()));
    }
}
