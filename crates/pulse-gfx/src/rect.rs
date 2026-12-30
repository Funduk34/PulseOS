use pulse_abi::DamageRect;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub const EMPTY: Self = Self {
        x: 0,
        y: 0,
        width: 0,
        height: 0,
    };

    pub const fn new(x: i32, y: i32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub const fn is_empty(self) -> bool {
        self.width == 0 || self.height == 0
    }

    pub const fn right(self) -> i64 {
        self.x as i64 + self.width as i64
    }

    pub const fn bottom(self) -> i64 {
        self.y as i64 + self.height as i64
    }

    pub const fn area(self) -> u64 {
        self.width as u64 * self.height as u64
    }

    pub const fn contains(self, px: i32, py: i32) -> bool {
        if self.is_empty() {
            return false;
        }
        let x = px as i64;
        let y = py as i64;
        x >= self.x as i64 && x < self.right() && y >= self.y as i64 && y < self.bottom()
    }

    pub const fn offset(self, dx: i32, dy: i32) -> Self {
        Self {
            x: self.x.saturating_add(dx),
            y: self.y.saturating_add(dy),
            width: self.width,
            height: self.height,
        }
    }

    pub const fn inset(self, amount: u32) -> Self {
        let double = amount.saturating_mul(2);
        if self.width <= double || self.height <= double {
            return Self::EMPTY;
        }
        Self {
            x: self.x.saturating_add(amount as i32),
            y: self.y.saturating_add(amount as i32),
            width: self.width - double,
            height: self.height - double,
        }
    }

    pub const fn intersect(self, other: Self) -> Self {
        if self.is_empty() || other.is_empty() {
            return Self::EMPTY;
        }
        let x0 = if self.x as i64 > other.x as i64 {
            self.x as i64
        } else {
            other.x as i64
        };
        let y0 = if self.y as i64 > other.y as i64 {
            self.y as i64
        } else {
            other.y as i64
        };
        let x1 = if self.right() < other.right() {
            self.right()
        } else {
            other.right()
        };
        let y1 = if self.bottom() < other.bottom() {
            self.bottom()
        } else {
            other.bottom()
        };
        if x1 <= x0 || y1 <= y0 {
            return Self::EMPTY;
        }
        Self {
            x: x0 as i32,
            y: y0 as i32,
            width: (x1 - x0) as u32,
            height: (y1 - y0) as u32,
        }
    }

    pub const fn intersects(self, other: Self) -> bool {
        !self.intersect(other).is_empty()
    }

    pub const fn union(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        let x0 = if self.x as i64 <= other.x as i64 {
            self.x as i64
        } else {
            other.x as i64
        };
        let y0 = if self.y as i64 <= other.y as i64 {
            self.y as i64
        } else {
            other.y as i64
        };
        let x1 = if self.right() >= other.right() {
            self.right()
        } else {
            other.right()
        };
        let y1 = if self.bottom() >= other.bottom() {
            self.bottom()
        } else {
            other.bottom()
        };
        let width = x1 - x0;
        let height = y1 - y0;
        let clamped_w = if width > u32::MAX as i64 {
            u32::MAX
        } else {
            width as u32
        };
        let clamped_h = if height > u32::MAX as i64 {
            u32::MAX
        } else {
            height as u32
        };
        Self {
            x: x0 as i32,
            y: y0 as i32,
            width: clamped_w,
            height: clamped_h,
        }
    }

    pub const fn to_damage_rect(self) -> Option<DamageRect> {
        if self.is_empty() || self.x < 0 || self.y < 0 {
            return None;
        }
        Some(DamageRect::new(
            self.x as u32,
            self.y as u32,
            self.width,
            self.height,
        ))
    }

    pub const fn from_damage_rect(damage: DamageRect) -> Self {
        Self {
            x: damage.x as i32,
            y: damage.y as i32,
            width: damage.width,
            height: damage.height,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirtyRegions<const N: usize = 32> {
    items: [DamageRect; N],
    len: usize,
    bounds: Rect,
}

impl<const N: usize> DirtyRegions<N> {
    pub const fn new(bounds: Rect) -> Self {
        Self {
            items: [DamageRect::new(0, 0, 0, 0); N],
            len: 0,
            bounds,
        }
    }

    pub const fn with_size(width: u32, height: u32) -> Self {
        Self::new(Rect::new(0, 0, width, height))
    }

    pub const fn bounds(&self) -> Rect {
        self.bounds
    }

    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub const fn len(&self) -> usize {
        self.len
    }

    pub fn as_slice(&self) -> &[DamageRect] {
        &self.items[..self.len]
    }

    pub fn clear(&mut self) {
        self.len = 0;
    }

    pub fn total_area(&self) -> u64 {
        let mut area = 0u64;
        let mut i = 0;
        while i < self.len {
            let item = self.items[i];
            area = area.saturating_add(item.width as u64 * item.height as u64);
            i += 1;
        }
        area
    }

    pub fn add(&mut self, rect: Rect) {
        if N == 0 {
            return;
        }
        let clipped = rect.intersect(self.bounds);
        let Some(damage) = clipped.to_damage_rect() else {
            return;
        };

        let mut merged = Rect::from_damage_rect(damage);
        let mut i = 0;
        while i < self.len {
            let existing = Rect::from_damage_rect(self.items[i]);
            if existing.intersects(merged) {
                merged = existing.union(merged);
                self.len -= 1;
                self.items[i] = self.items[self.len];
                i = 0;
            } else {
                i += 1;
            }
        }

        if let Some(final_damage) = merged.to_damage_rect() {
            if self.len < N {
                self.items[self.len] = final_damage;
                self.len += 1;
            } else {
                let mut best_idx = 0;
                let mut best_waste = u64::MAX;
                let mut j = 0;
                while j < self.len {
                    let existing = Rect::from_damage_rect(self.items[j]);
                    let union = existing.union(merged);
                    let waste = union
                        .area()
                        .saturating_sub(existing.area())
                        .saturating_sub(merged.area());
                    if waste < best_waste {
                        best_waste = waste;
                        best_idx = j;
                    }
                    j += 1;
                }
                let combined = Rect::from_damage_rect(self.items[best_idx]).union(merged);
                if let Some(combined_damage) = combined.to_damage_rect() {
                    self.items[best_idx] = combined_damage;
                }
            }
        }
    }
}
