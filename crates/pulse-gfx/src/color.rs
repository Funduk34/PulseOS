#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Color(pub u32);

impl Color {
    pub const TRANSPARENT: Self = Self(0x0000_0000);
    pub const BLACK: Self = Self(0xFF00_0000);
    pub const WHITE: Self = Self(0xFFFF_FFFF);
    pub const RED: Self = Self(0xFFFF_0000);
    pub const GREEN: Self = Self(0xFF00_FF00);
    pub const BLUE: Self = Self(0xFF00_00FF);

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::rgba(r, g, b, 255)
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self(((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32))
    }

    pub const fn from_raw(raw: u32) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> u32 {
        self.0
    }

    pub const fn a(self) -> u8 {
        ((self.0 >> 24) & 0xFF) as u8
    }

    pub const fn r(self) -> u8 {
        ((self.0 >> 16) & 0xFF) as u8
    }

    pub const fn g(self) -> u8 {
        ((self.0 >> 8) & 0xFF) as u8
    }

    pub const fn b(self) -> u8 {
        (self.0 & 0xFF) as u8
    }

    pub const fn with_alpha(self, a: u8) -> Self {
        Self((self.0 & 0x00FF_FFFF) | ((a as u32) << 24))
    }

    pub const fn blend_over(self, dst: Self) -> Self {
        let sa = self.a() as u32;
        if sa == 0 {
            return dst;
        }
        if sa == 255 {
            return self;
        }

        let inv = 255 - sa;
        let da = dst.a() as u32;
        if da == 255 {
            let r = (self.r() as u32 * sa + dst.r() as u32 * inv + 127) / 255;
            let g = (self.g() as u32 * sa + dst.g() as u32 * inv + 127) / 255;
            let b = (self.b() as u32 * sa + dst.b() as u32 * inv + 127) / 255;
            return Self::rgb(r as u8, g as u8, b as u8);
        }

        let oa_scaled = sa * 255 + da * inv;
        let oa = (oa_scaled + 127) / 255;
        if oa == 0 {
            return Self::TRANSPARENT;
        }

        let half = oa_scaled / 2;
        let r = (self.r() as u32 * sa * 255 + dst.r() as u32 * da * inv + half) / oa_scaled;
        let g = (self.g() as u32 * sa * 255 + dst.g() as u32 * da * inv + half) / oa_scaled;
        let b = (self.b() as u32 * sa * 255 + dst.b() as u32 * da * inv + half) / oa_scaled;
        Self::rgba(r as u8, g as u8, b as u8, oa as u8)
    }

    pub const fn lerp(self, other: Self, t: u8) -> Self {
        let ti = t as u32;
        let inv = 255 - ti;
        let a = (self.a() as u32 * inv + other.a() as u32 * ti + 127) / 255;
        let r = (self.r() as u32 * inv + other.r() as u32 * ti + 127) / 255;
        let g = (self.g() as u32 * inv + other.g() as u32 * ti + 127) / 255;
        let b = (self.b() as u32 * inv + other.b() as u32 * ti + 127) / 255;
        Self::rgba(r as u8, g as u8, b as u8, a as u8)
    }
}
