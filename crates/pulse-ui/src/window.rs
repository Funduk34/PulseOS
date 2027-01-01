use pulse_gfx::Rect;

pub const TITLE_BAR_HEIGHT: u32 = 28;
pub const WIN_BTN_SIZE: u32 = 16;
pub const WIN_BTN_GAP: i32 = 4;
pub const RESIZE_GRIP_SIZE: u32 = 14;
pub const WINDOW_RADIUS: u32 = 8;
pub const SHADOW_OFFSET_X: i32 = 0;
pub const SHADOW_OFFSET_Y: i32 = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowKind {
    Welcome,
    SystemInfo,
    Files,
    Terminal,
    Settings,
    Notes,
    Tasks,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowHit {
    None,
    MinimizeButton,
    MaximizeButton,
    CloseButton,
    ResizeGrip,
    TitleBar,
    Body,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub id: u32,
    pub title: &'static str,
    pub chip_title: &'static str,
    pub rect: Rect,
    pub saved_rect: Rect,
    pub min_width: u32,
    pub min_height: u32,
    pub visible: bool,
    pub maximized: bool,
    pub kind: WindowKind,
}

impl Window {
    pub const fn new(
        id: u32,
        title: &'static str,
        chip_title: &'static str,
        rect: Rect,
        min_width: u32,
        min_height: u32,
        visible: bool,
        kind: WindowKind,
    ) -> Self {
        Self {
            id,
            title,
            chip_title,
            rect,
            saved_rect: rect,
            min_width,
            min_height,
            visible,
            maximized: false,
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
            .saturating_sub(WIN_BTN_SIZE as i32 + 8);
        let y = self
            .rect
            .y
            .saturating_add(((TITLE_BAR_HEIGHT - WIN_BTN_SIZE) / 2) as i32);
        Rect::new(x, y, WIN_BTN_SIZE, WIN_BTN_SIZE)
    }

    pub const fn maximize_button_rect(&self) -> Rect {
        let close = self.close_button_rect();
        Rect::new(
            close.x.saturating_sub(WIN_BTN_SIZE as i32 + WIN_BTN_GAP),
            close.y,
            WIN_BTN_SIZE,
            WIN_BTN_SIZE,
        )
    }

    pub const fn minimize_button_rect(&self) -> Rect {
        let max_btn = self.maximize_button_rect();
        Rect::new(
            max_btn.x.saturating_sub(WIN_BTN_SIZE as i32 + WIN_BTN_GAP),
            max_btn.y,
            WIN_BTN_SIZE,
            WIN_BTN_SIZE,
        )
    }

    pub const fn resize_grip_rect(&self) -> Rect {
        let x = self
            .rect
            .x
            .saturating_add(self.rect.width as i32)
            .saturating_sub(RESIZE_GRIP_SIZE as i32);
        let y = self
            .rect
            .y
            .saturating_add(self.rect.height as i32)
            .saturating_sub(RESIZE_GRIP_SIZE as i32);
        Rect::new(x, y, RESIZE_GRIP_SIZE, RESIZE_GRIP_SIZE)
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
        if self.maximized {
            self.rect
        } else {
            self.rect.offset(SHADOW_OFFSET_X, SHADOW_OFFSET_Y)
        }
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
        if self.maximize_button_rect().contains(x, y) {
            return WindowHit::MaximizeButton;
        }
        if self.minimize_button_rect().contains(x, y) {
            return WindowHit::MinimizeButton;
        }
        if self.title_bar_rect().contains(x, y) {
            return WindowHit::TitleBar;
        }
        if !self.maximized && self.resize_grip_rect().contains(x, y) {
            return WindowHit::ResizeGrip;
        }
        WindowHit::Body
    }
}
