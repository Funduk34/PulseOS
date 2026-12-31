use pulse_gfx::Rect;

pub const TITLE_BAR_HEIGHT: u32 = 28;
pub const CLOSE_BTN_SIZE: u32 = 16;
pub const WINDOW_RADIUS: u32 = 8;
pub const SHADOW_OFFSET_X: i32 = 0;
pub const SHADOW_OFFSET_Y: i32 = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowKind {
    Welcome,
    SystemInfo,
    Files,
    Terminal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowHit {
    None,
    CloseButton,
    TitleBar,
    Body,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub id: u32,
    pub title: &'static str,
    pub chip_title: &'static str,
    pub rect: Rect,
    pub visible: bool,
    pub kind: WindowKind,
}

impl Window {
    pub const fn new(
        id: u32,
        title: &'static str,
        chip_title: &'static str,
        rect: Rect,
        kind: WindowKind,
    ) -> Self {
        Self {
            id,
            title,
            chip_title,
            rect,
            visible: true,
            kind,
        }
    }

    pub const fn title_bar_rect(&self) -> Rect {
        Rect::new(self.rect.x, self.rect.y, self.rect.width, TITLE_BAR_HEIGHT)
    }

    pub const fn close_button_rect(&self) -> Rect {
        let x = self
            .rect
            .x
            .saturating_add(self.rect.width as i32)
            .saturating_sub(CLOSE_BTN_SIZE as i32 + 8);
        let y = self
            .rect
            .y
            .saturating_add(((TITLE_BAR_HEIGHT - CLOSE_BTN_SIZE) / 2) as i32);
        Rect::new(x, y, CLOSE_BTN_SIZE, CLOSE_BTN_SIZE)
    }

    pub const fn content_rect(&self) -> Rect {
        let h = self.rect.height.saturating_sub(TITLE_BAR_HEIGHT + 1);
        let w = self.rect.width.saturating_sub(2);
        Rect::new(
            self.rect.x.saturating_add(1),
            self.rect.y.saturating_add(TITLE_BAR_HEIGHT as i32),
            w,
            h,
        )
    }

    pub const fn shadow_rect(&self) -> Rect {
        self.rect.offset(SHADOW_OFFSET_X, SHADOW_OFFSET_Y)
    }

    pub const fn paint_bounds(&self) -> Rect {
        self.rect.union(self.shadow_rect())
    }

    pub const fn hit_test(&self, x: i32, y: i32) -> WindowHit {
        if !self.visible || !self.rect.contains(x, y) {
            return WindowHit::None;
        }
        if self.close_button_rect().contains(x, y) {
            return WindowHit::CloseButton;
        }
        if self.title_bar_rect().contains(x, y) {
            return WindowHit::TitleBar;
        }
        WindowHit::Body
    }
}
