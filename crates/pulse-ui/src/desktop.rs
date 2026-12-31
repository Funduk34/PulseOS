use core::fmt::{self, Write};

use pulse_abi::{InputEvent, KeyCode, PointerButtons};
use pulse_gfx::{Color, DirtyRegions, Rect, Surface};

use crate::cursor::{cursor_rect, draw_cursor};
use crate::theme::{PULSE_DARK, Theme};
use crate::window::{TITLE_BAR_HEIGHT, WINDOW_RADIUS, Window, WindowHit, WindowKind};

pub const PANEL_HEIGHT: u32 = 34;
pub const MAX_WINDOWS: usize = 4;
const PANEL_CHIP_WIDTH: u32 = 128;
const PANEL_CHIP_HEIGHT: u32 = 22;
const PANEL_CHIP_GAP: i32 = 8;
const PANEL_CHIP_START_X: i32 = 152;
const PANEL_STATUS_WIDTH: u32 = 180;
const SYSINFO_FIRST_ROW_OFFSET: i32 = 42;
const SYSINFO_ROW_STEP: i32 = 20;
const SYSINFO_ROW_HEIGHT: u32 = 12;
const SYSINFO_ROW_POINTER: usize = 1;
const SYSINFO_ROW_LAST_KEY: usize = 3;
const SYSINFO_ROW_CLICKS: usize = 5;
const SYSINFO_ROW_UPTIME: usize = 6;
const KEY_BUF_LEN: usize = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopAction {
    None,
    Quit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuntimeMode {
    PreviewWin32,
    Ring3Kernel,
}

impl RuntimeMode {
    pub const fn label(self) -> &'static str {
        match self {
            Self::PreviewWin32 => "Mode: Win32 live preview",
            Self::Ring3Kernel => "Mode: Ring 3 (isolated CR3)",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DragState {
    win_idx: usize,
    offset_x: i32,
    offset_y: i32,
}

struct StackBuf<const N: usize> {
    data: [u8; N],
    len: usize,
}

impl<const N: usize> StackBuf<N> {
    const fn new() -> Self {
        Self {
            data: [0; N],
            len: 0,
        }
    }

    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.data[..self.len]).unwrap_or("")
    }

    fn set_str(&mut self, text: &str) {
        self.len = 0;
        let _ = self.write_str(text);
    }
}

impl<const N: usize> Write for StackBuf<N> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for &b in s.as_bytes() {
            if self.len >= N {
                break;
            }
            self.data[self.len] = b;
            self.len += 1;
        }
        Ok(())
    }
}

pub struct Desktop {
    width: u32,
    height: u32,
    mode: RuntimeMode,
    theme: Theme,
    windows: [Option<Window>; MAX_WINDOWS],
    z_order: [usize; MAX_WINDOWS],
    window_count: usize,
    focused: Option<usize>,
    drag: Option<DragState>,
    pointer_x: i32,
    pointer_y: i32,
    left_down: bool,
    show_grid: bool,
    counter: u32,
    uptime_secs: u64,
    last_key: StackBuf<KEY_BUF_LEN>,
    last_dirty_count: usize,
}

impl Desktop {
    pub fn new(width: u32, height: u32) -> Self {
        Self::with_mode(width, height, RuntimeMode::PreviewWin32)
    }

    pub fn with_mode(width: u32, height: u32, mode: RuntimeMode) -> Self {
        let mut desktop = Self {
            width,
            height,
            mode,
            theme: PULSE_DARK,
            windows: [None; MAX_WINDOWS],
            z_order: [0; MAX_WINDOWS],
            window_count: 0,
            focused: None,
            drag: None,
            pointer_x: (width / 2) as i32,
            pointer_y: (height / 2) as i32,
            left_down: false,
            show_grid: true,
            counter: 0,
            uptime_secs: 0,
            last_key: StackBuf::new(),
            last_dirty_count: 0,
        };
        desktop.last_key.set_str("-");

        let welcome_rect = Rect::new(64, 96, 412, 268);
        let sysinfo_rect = Rect::new(504, 152, 432, 290);
        desktop.add_window(Window::new(1, "Welcome", welcome_rect, WindowKind::Welcome));
        desktop.add_window(Window::new(2, "System Info", sysinfo_rect, WindowKind::SystemInfo));
        desktop
    }

    pub const fn width(&self) -> u32 {
        self.width
    }

    pub const fn height(&self) -> u32 {
        self.height
    }

    pub const fn mode(&self) -> RuntimeMode {
        self.mode
    }

    pub const fn pointer(&self) -> (i32, i32) {
        (self.pointer_x, self.pointer_y)
    }

    pub const fn counter(&self) -> u32 {
        self.counter
    }

    pub const fn show_grid(&self) -> bool {
        self.show_grid
    }

    pub fn focused_window_id(&self) -> Option<u32> {
        let idx = self.focused?;
        self.windows[idx].as_ref().map(|w| w.id)
    }

    pub fn window_rect(&self, id: u32) -> Option<Rect> {
        self.find_window_index(id)
            .and_then(|idx| self.windows[idx].as_ref().map(|w| w.rect))
    }

    pub fn window_visible(&self, id: u32) -> Option<bool> {
        self.find_window_index(id)
            .and_then(|idx| self.windows[idx].as_ref().map(|w| w.visible))
    }

    pub fn set_uptime_secs<const N: usize>(&mut self, secs: u64, dirty: &mut DirtyRegions<N>) {
        if secs == self.uptime_secs {
            return;
        }
        self.uptime_secs = secs;
        dirty.add(self.panel_status_rect());
        self.invalidate_sysinfo_row(SYSINFO_ROW_UPTIME, dirty);
    }

    pub fn invalidate_all<const N: usize>(&self, dirty: &mut DirtyRegions<N>) {
        dirty.add(Rect::new(0, 0, self.width, self.height));
    }

    pub fn handle_event<const N: usize>(
        &mut self,
        event: InputEvent,
        dirty: &mut DirtyRegions<N>,
    ) -> DesktopAction {
        match event {
            InputEvent::Quit => DesktopAction::Quit,
            InputEvent::PointerMove { x, y } => {
                self.on_pointer_move(x, y, dirty);
                DesktopAction::None
            }
            InputEvent::PointerButton {
                button,
                pressed,
                x,
                y,
            } => {
                self.on_pointer_move(x, y, dirty);
                if button.contains(PointerButtons::LEFT) {
                    if pressed {
                        self.on_left_down(x, y, dirty);
                    } else {
                        self.on_left_up(dirty);
                    }
                }
                DesktopAction::None
            }
            InputEvent::KeyDown { code, scalar, .. } => self.on_key_down(code, scalar, dirty),
            _ => DesktopAction::None,
        }
    }

    pub fn render_dirty<const N: usize>(
        &mut self,
        surface: &mut Surface<'_>,
        dirty: &DirtyRegions<N>,
    ) {
        if dirty.is_empty() {
            return;
        }
        self.last_dirty_count = dirty.len();
        for &damage in dirty.as_slice() {
            let region = Rect::from_damage_rect(damage);
            self.render_region(surface, region);
        }
        surface.reset_clip();
    }

    pub fn render_region(&self, surface: &mut Surface<'_>, region: Rect) {
        let clip = surface.bounds().intersect(region);
        if clip.is_empty() {
            return;
        }
        surface.set_clip(clip);

        if rect_contains(self.panel_rect(), clip) {
            self.draw_panel(surface);
            if cursor_rect(self.pointer_x, self.pointer_y).intersects(clip) {
                draw_cursor(surface, self.pointer_x, self.pointer_y, self.left_down, &self.theme);
            }
            return;
        }

        let mut start_order = 0usize;
        let mut occluded = false;
        let mut i = self.window_count;
        while i > 0 {
            i -= 1;
            let idx = self.z_order[i];
            if let Some(win) = self.windows[idx].as_ref()
                && win.visible
                && window_opaque_covers(win.rect, clip)
            {
                start_order = i;
                occluded = true;
                break;
            }
        }

        if !occluded {
            surface.fill_gradient_v(surface.bounds(), self.theme.bg_top, self.theme.bg_bottom);
            if self.show_grid {
                self.draw_grid(surface, clip);
            }
        }

        for order in start_order..self.window_count {
            let idx = self.z_order[order];
            if let Some(win) = self.windows[idx].as_ref()
                && win.visible
                && win.paint_bounds().intersects(clip)
            {
                let is_focused = self.focused == Some(idx);
                self.draw_window(surface, win, is_focused, clip);
            }
        }

        if self.panel_rect().intersects(clip) {
            self.draw_panel(surface);
        }

        if cursor_rect(self.pointer_x, self.pointer_y).intersects(clip) {
            draw_cursor(surface, self.pointer_x, self.pointer_y, self.left_down, &self.theme);
        }
    }

    fn add_window(&mut self, win: Window) {
        if self.window_count >= MAX_WINDOWS {
            return;
        }
        let idx = self.window_count;
        self.windows[idx] = Some(win);
        self.z_order[idx] = idx;
        self.window_count += 1;
        self.focused = Some(idx);
    }

    fn find_window_index(&self, id: u32) -> Option<usize> {
        for idx in 0..self.window_count {
            if let Some(win) = self.windows[idx].as_ref()
                && win.id == id
            {
                return Some(idx);
            }
        }
        None
    }

    const fn panel_rect(&self) -> Rect {
        Rect::new(0, 0, self.width, PANEL_HEIGHT)
    }

    const fn panel_status_rect(&self) -> Rect {
        let w = if self.width < PANEL_STATUS_WIDTH {
            self.width
        } else {
            PANEL_STATUS_WIDTH
        };
        Rect::new((self.width - w) as i32, 0, w, PANEL_HEIGHT)
    }

    fn panel_chip_rect(&self, order_idx: usize) -> Rect {
        let x = PANEL_CHIP_START_X + order_idx as i32 * (PANEL_CHIP_WIDTH as i32 + PANEL_CHIP_GAP);
        let y = ((PANEL_HEIGHT - PANEL_CHIP_HEIGHT) / 2) as i32;
        Rect::new(x, y, PANEL_CHIP_WIDTH, PANEL_CHIP_HEIGHT)
    }

    fn invalidate_sysinfo_row<const N: usize>(&self, row: usize, dirty: &mut DirtyRegions<N>) {
        for idx in 0..self.window_count {
            if let Some(win) = self.windows[idx].as_ref()
                && win.visible
                && win.kind == WindowKind::SystemInfo
            {
                let content = win.content_rect();
                let y = content.y + SYSINFO_FIRST_ROW_OFFSET + row as i32 * SYSINFO_ROW_STEP - 2;
                let w = content.width.saturating_sub(40);
                dirty.add(Rect::new(content.x + 20, y, w, SYSINFO_ROW_HEIGHT));
            }
        }
    }

    fn bring_to_front<const N: usize>(&mut self, target_idx: usize, dirty: &mut DirtyRegions<N>) {
        let Some(pos) = (0..self.window_count).find(|&i| self.z_order[i] == target_idx) else {
            return;
        };
        if let Some(prev_idx) = self.focused
            && prev_idx != target_idx
            && let Some(prev_win) = self.windows[prev_idx].as_ref()
            && prev_win.visible
        {
            dirty.add(prev_win.paint_bounds());
        }
        let mut i = pos;
        while i + 1 < self.window_count {
            self.z_order[i] = self.z_order[i + 1];
            i += 1;
        }
        self.z_order[self.window_count - 1] = target_idx;
        self.focused = Some(target_idx);
        if let Some(win) = self.windows[target_idx].as_ref() {
            dirty.add(win.paint_bounds());
        }
        dirty.add(self.panel_rect());
    }

    fn focus_top_visible(&mut self) {
        let mut i = self.window_count;
        while i > 0 {
            i -= 1;
            let idx = self.z_order[i];
            if let Some(win) = self.windows[idx].as_ref()
                && win.visible
            {
                self.focused = Some(idx);
                return;
            }
        }
        self.focused = None;
    }

    fn on_pointer_move<const N: usize>(&mut self, x: i32, y: i32, dirty: &mut DirtyRegions<N>) {
        let clamped_x = x.clamp(0, self.width.saturating_sub(1) as i32);
        let clamped_y = y.clamp(0, self.height.saturating_sub(1) as i32);
        if clamped_x != self.pointer_x || clamped_y != self.pointer_y {
            dirty.add(cursor_rect(self.pointer_x, self.pointer_y));
            self.pointer_x = clamped_x;
            self.pointer_y = clamped_y;
            dirty.add(cursor_rect(self.pointer_x, self.pointer_y));
            self.invalidate_sysinfo_row(SYSINFO_ROW_POINTER, dirty);
        }

        if let Some(drag) = self.drag
            && let Some(win) = self.windows[drag.win_idx].as_mut()
            && win.visible
        {
            let max_x = self.width as i32 - 48;
            let min_x = 48 - win.rect.width as i32;
            let max_y = self.height as i32 - TITLE_BAR_HEIGHT as i32;
            let new_x = clamped_x.saturating_sub(drag.offset_x).clamp(min_x, max_x);
            let new_y = clamped_y
                .saturating_sub(drag.offset_y)
                .clamp(PANEL_HEIGHT as i32, max_y);
            if new_x != win.rect.x || new_y != win.rect.y {
                dirty.add(win.paint_bounds());
                win.rect.x = new_x;
                win.rect.y = new_y;
                dirty.add(win.paint_bounds());
            }
        }
    }

    fn on_left_down<const N: usize>(&mut self, x: i32, y: i32, dirty: &mut DirtyRegions<N>) {
        self.left_down = true;
        dirty.add(cursor_rect(self.pointer_x, self.pointer_y));

        for idx in 0..self.window_count {
            if self.panel_chip_rect(idx).contains(x, y) {
                if let Some(win) = self.windows[idx].as_mut() {
                    if !win.visible {
                        win.visible = true;
                    }
                }
                self.bring_to_front(idx, dirty);
                return;
            }
        }

        let mut i = self.window_count;
        while i > 0 {
            i -= 1;
            let idx = self.z_order[i];
            let (hit, origin, kind, bounds) = match self.windows[idx].as_ref() {
                Some(win) => (win.hit_test(x, y), win.rect, win.kind, win.paint_bounds()),
                None => continue,
            };
            match hit {
                WindowHit::None => {}
                WindowHit::CloseButton => {
                    if let Some(win) = self.windows[idx].as_mut() {
                        win.visible = false;
                    }
                    self.drag = None;
                    if self.focused == Some(idx) {
                        self.focus_top_visible();
                    }
                    dirty.add(bounds);
                    dirty.add(self.panel_rect());
                    if let Some(new_focus) = self.focused
                        && let Some(win) = self.windows[new_focus].as_ref()
                    {
                        dirty.add(win.paint_bounds());
                    }
                    return;
                }
                WindowHit::TitleBar => {
                    self.bring_to_front(idx, dirty);
                    self.drag = Some(DragState {
                        win_idx: idx,
                        offset_x: x.saturating_sub(origin.x),
                        offset_y: y.saturating_sub(origin.y),
                    });
                    return;
                }
                WindowHit::Body => {
                    self.bring_to_front(idx, dirty);
                    if kind == WindowKind::Welcome {
                        let content = Rect::new(
                            origin.x.saturating_add(1),
                            origin.y.saturating_add(TITLE_BAR_HEIGHT as i32),
                            origin.width.saturating_sub(2),
                            origin.height.saturating_sub(TITLE_BAR_HEIGHT + 1),
                        );
                        if welcome_counter_btn(content).contains(x, y) {
                            self.counter = self.counter.saturating_add(1);
                            dirty.add(welcome_counter_btn(content));
                            self.invalidate_sysinfo_row(SYSINFO_ROW_CLICKS, dirty);
                        } else if welcome_grid_btn(content).contains(x, y) {
                            self.show_grid = !self.show_grid;
                            self.invalidate_all(dirty);
                        }
                    }
                    return;
                }
            }
        }
    }

    fn on_left_up<const N: usize>(&mut self, dirty: &mut DirtyRegions<N>) {
        self.left_down = false;
        self.drag = None;
        dirty.add(cursor_rect(self.pointer_x, self.pointer_y));
    }

    fn on_key_down<const N: usize>(
        &mut self,
        code: KeyCode,
        scalar: u32,
        dirty: &mut DirtyRegions<N>,
    ) -> DesktopAction {
        match code {
            KeyCode::Escape => return DesktopAction::Quit,
            KeyCode::F1 => {
                if self.window_count > 0 {
                    if let Some(win) = self.windows[0].as_mut() {
                        win.visible = true;
                    }
                    self.bring_to_front(0, dirty);
                }
            }
            KeyCode::F2 => {
                if self.window_count > 1 {
                    if let Some(win) = self.windows[1].as_mut() {
                        win.visible = true;
                    }
                    self.bring_to_front(1, dirty);
                }
            }
            KeyCode::Tab => {
                self.cycle_focus(dirty);
            }
            KeyCode::Char if scalar == 'r' as u32 || scalar == 'R' as u32 => {
                self.invalidate_all(dirty);
            }
            _ => {}
        }

        self.last_key.len = 0;
        if code == KeyCode::Char
            && let Some(ch) = char::from_u32(scalar)
        {
            let _ = write!(self.last_key, "'{ch}'");
        } else {
            let _ = write!(self.last_key, "{code:?}");
        }
        self.invalidate_sysinfo_row(SYSINFO_ROW_LAST_KEY, dirty);
        DesktopAction::None
    }

    fn cycle_focus<const N: usize>(&mut self, dirty: &mut DirtyRegions<N>) {
        if self.window_count < 2 {
            return;
        }
        let bottom = self.z_order[0];
        if let Some(win) = self.windows[bottom].as_ref()
            && win.visible
        {
            self.bring_to_front(bottom, dirty);
            return;
        }
        for i in 0..self.window_count {
            let idx = self.z_order[i];
            if Some(idx) != self.focused
                && let Some(win) = self.windows[idx].as_ref()
                && win.visible
            {
                self.bring_to_front(idx, dirty);
                return;
            }
        }
    }

    fn draw_grid(&self, surface: &mut Surface<'_>, clip: Rect) {
        let start_x = ((clip.x.max(0) / 32) * 32).max(24);
        let start_y = ((clip.y.max(PANEL_HEIGHT as i32) / 32) * 32).max(PANEL_HEIGHT as i32 + 24);
        let mut gy = start_y;
        while gy < clip.bottom().min(self.height as i64) as i32 {
            let mut gx = start_x;
            while gx < clip.right().min(self.width as i64) as i32 {
                surface.blend_pixel(gx, gy, self.theme.grid_dot);
                gx += 32;
            }
            gy += 32;
        }
    }

    fn draw_panel(&self, surface: &mut Surface<'_>) {
        let panel = self.panel_rect();
        surface.fill_rect(panel, self.theme.panel_bg);
        surface.fill_rect(
            Rect::new(0, PANEL_HEIGHT as i32 - 1, self.width, 1),
            self.theme.panel_border,
        );

        surface.fill_rounded_rect(Rect::new(12, 8, 18, 18), 5, self.theme.accent);
        surface.draw_text(38, 8, "PulseOS", self.theme.panel_text, 1);
        surface.draw_text(38, 19, "desktop v0.2", self.theme.panel_muted, 1);

        for idx in 0..self.window_count {
            if let Some(win) = self.windows[idx].as_ref() {
                let chip = self.panel_chip_rect(idx);
                let active = win.visible && self.focused == Some(idx);
                let bg = if active {
                    self.theme.chip_active
                } else {
                    self.theme.chip_bg
                };
                let border = if active {
                    self.theme.accent
                } else {
                    self.theme.panel_border
                };
                let dot_color = if !win.visible {
                    self.theme.panel_muted
                } else if active {
                    self.theme.accent
                } else {
                    self.theme.mint
                };
                surface.fill_rounded_rect(chip, 5, bg);
                surface.stroke_rounded_rect(chip, 5, border);
                surface.fill_rounded_rect(Rect::new(chip.x + 8, chip.y + 8, 6, 6), 2, dot_color);
                let text_color = if win.visible {
                    self.theme.panel_text
                } else {
                    self.theme.panel_muted
                };
                surface.draw_text(chip.x + 20, chip.y + 7, win.title, text_color, 1);
            }
        }

        let mut right_buf = StackBuf::<32>::new();
        let mins = self.uptime_secs / 60;
        let secs = self.uptime_secs % 60;
        let _ = write!(right_buf, "up {:02}:{:02}  d:{}", mins, secs, self.last_dirty_count);
        let text_w = right_buf.as_str().len() as i32 * 8;
        surface.draw_text(
            self.width as i32 - text_w - 16,
            13,
            right_buf.as_str(),
            self.theme.panel_muted,
            1,
        );
    }

    fn draw_window(&self, surface: &mut Surface<'_>, win: &Window, focused: bool, clip: Rect) {
        let shadow = win.shadow_rect();
        surface.fill_rounded_rect(shadow, WINDOW_RADIUS, self.theme.shadow);

        surface.fill_rounded_rect(win.rect, WINDOW_RADIUS, self.theme.win_bg);

        let title_rect = win.title_bar_rect();
        let title_bg = if focused {
            self.theme.title_bg_active
        } else {
            self.theme.title_bg
        };
        surface.fill_rounded_rect(
            Rect::new(title_rect.x + 1, title_rect.y + 1, title_rect.width - 2, title_rect.height - 1),
            WINDOW_RADIUS.saturating_sub(1),
            title_bg,
        );
        surface.fill_rect(
            Rect::new(title_rect.x + 1, title_rect.y + 12, title_rect.width - 2, title_rect.height - 12),
            title_bg,
        );
        surface.fill_rect(
            Rect::new(title_rect.x + 1, title_rect.y + TITLE_BAR_HEIGHT as i32 - 1, title_rect.width - 2, 1),
            self.theme.win_border,
        );

        let title_color = if focused {
            self.theme.title_text
        } else {
            self.theme.title_text_muted
        };
        surface.draw_text(title_rect.x + 14, title_rect.y + 11, win.title, title_color, 1);

        let close_rect = win.close_button_rect();
        surface.fill_rounded_rect(close_rect, 4, Color::rgba(0xEF, 0x44, 0x44, 0x33));
        surface.stroke_rounded_rect(close_rect, 4, self.theme.danger);
        surface.draw_line(
            close_rect.x + 4,
            close_rect.y + 4,
            close_rect.x + close_rect.width as i32 - 5,
            close_rect.y + close_rect.height as i32 - 5,
            self.theme.title_text,
        );
        surface.draw_line(
            close_rect.x + close_rect.width as i32 - 5,
            close_rect.y + 4,
            close_rect.x + 4,
            close_rect.y + close_rect.height as i32 - 5,
            self.theme.title_text,
        );

        let content = win.content_rect();
        let content_clip = content.intersect(clip);
        if !content_clip.is_empty() {
            surface.set_clip(content_clip);
            match win.kind {
                WindowKind::Welcome => self.draw_welcome_content(surface, content),
                WindowKind::SystemInfo => self.draw_sysinfo_content(surface, content),
            }
            surface.set_clip(clip);
        }

        let border_color = if focused {
            self.theme.win_border_active
        } else {
            self.theme.win_border
        };
        surface.stroke_rounded_rect(win.rect, WINDOW_RADIUS, border_color);
    }

    fn draw_welcome_content(&self, surface: &mut Surface<'_>, content: Rect) {
        let x = content.x + 20;
        let y = content.y + 20;
        surface.draw_text(x, y, "PulseOS Desktop", self.theme.panel_text, 2);
        surface.draw_text(
            x,
            y + 28,
            "no_std UI running on pulse-gfx.",
            self.theme.panel_muted,
            1,
        );
        surface.draw_text(
            x,
            y + 46,
            "Drag title bars to move windows.",
            self.theme.panel_muted,
            1,
        );
        surface.draw_text(
            x,
            y + 62,
            "F1/F2 reopen, Tab cycles, Esc quits.",
            self.theme.cyan,
            1,
        );

        let counter_btn = welcome_counter_btn(content);
        surface.fill_rounded_rect(counter_btn, 6, self.theme.accent);
        surface.stroke_rounded_rect(counter_btn, 6, Color::rgba(255, 255, 255, 0x35));
        let mut label = StackBuf::<24>::new();
        let _ = write!(label, "Clicks: {}", self.counter);
        surface.draw_text(
            counter_btn.x + 16,
            counter_btn.y + 11,
            label.as_str(),
            Color::WHITE,
            1,
        );

        let grid_btn = welcome_grid_btn(content);
        surface.fill_rounded_rect(grid_btn, 6, self.theme.button_bg);
        surface.stroke_rounded_rect(grid_btn, 6, self.theme.button_border);
        let grid_label = if self.show_grid {
            "Grid: ON"
        } else {
            "Grid: OFF"
        };
        let grid_color = if self.show_grid {
            self.theme.mint
        } else {
            self.theme.panel_muted
        };
        surface.draw_text(grid_btn.x + 16, grid_btn.y + 11, grid_label, grid_color, 1);

        surface.fill_rounded_rect(
            Rect::new(x, y + 150, content.width.saturating_sub(40), 46),
            6,
            Color::rgb(0x13, 0x18, 0x22),
        );
        surface.stroke_rounded_rect(
            Rect::new(x, y + 150, content.width.saturating_sub(40), 46),
            6,
            self.theme.win_border,
        );
        surface.draw_text(x + 14, y + 162, "Kernel: ferrum-kernel v0.2.0", self.theme.amber, 1);
        surface.draw_text(x + 14, y + 178, self.mode.label(), self.theme.panel_muted, 1);
    }

    fn draw_sysinfo_content(&self, surface: &mut Surface<'_>, content: Rect) {
        let x = content.x + 20;
        let mut y = content.y + 20;
        let mut line = StackBuf::<48>::new();

        surface.draw_text(x, y, "RUNTIME METRICS", self.theme.amber, 1);
        y += 22;

        let _ = write!(line, "Resolution : {} x {}", self.width, self.height);
        surface.draw_text(x, y, line.as_str(), self.theme.panel_text, 1);
        y += 20;

        line.len = 0;
        let _ = write!(line, "Pointer    : ({:4}, {:3})", self.pointer_x, self.pointer_y);
        surface.draw_text(x, y, line.as_str(), self.theme.cyan, 1);
        y += 20;

        line.len = 0;
        let focus_str = match self.focused.and_then(|i| self.windows[i].as_ref()) {
            Some(w) => w.title,
            None => "none",
        };
        let _ = write!(line, "Focused    : {focus_str}");
        surface.draw_text(x, y, line.as_str(), self.theme.panel_text, 1);
        y += 20;

        line.len = 0;
        let _ = write!(line, "Last key   : {}", self.last_key.as_str());
        surface.draw_text(x, y, line.as_str(), self.theme.panel_text, 1);
        y += 20;

        line.len = 0;
        let _ = write!(line, "Dirty rects: {}", self.last_dirty_count);
        surface.draw_text(x, y, line.as_str(), self.theme.mint, 1);
        y += 20;

        line.len = 0;
        let _ = write!(line, "Clicks     : {}", self.counter);
        surface.draw_text(x, y, line.as_str(), self.theme.panel_text, 1);
        y += 20;

        line.len = 0;
        let _ = write!(line, "Uptime     : {}s", self.uptime_secs);
        surface.draw_text(x, y, line.as_str(), self.theme.panel_text, 1);
        y += 30;

        let bar_w = content.width.saturating_sub(40);
        let box_rect = Rect::new(x, y, bar_w, 42);
        surface.fill_rounded_rect(box_rect, 6, Color::rgb(0x13, 0x18, 0x22));
        surface.stroke_rounded_rect(box_rect, 6, self.theme.win_border);
        surface.draw_text(x + 12, y + 10, "Zero heap / #![no_std]", self.theme.mint, 1);
        surface.draw_text(x + 12, y + 24, "Same code targets Ring 3 ELF64", self.theme.panel_muted, 1);
    }
}

const fn welcome_counter_btn(content: Rect) -> Rect {
    Rect::new(content.x + 20, content.y + 112, 148, 30)
}

const fn welcome_grid_btn(content: Rect) -> Rect {
    Rect::new(content.x + 184, content.y + 112, 132, 30)
}

const fn rect_contains(outer: Rect, inner: Rect) -> bool {
    if outer.is_empty() || inner.is_empty() {
        return false;
    }
    inner.x as i64 >= outer.x as i64
        && inner.y as i64 >= outer.y as i64
        && inner.right() <= outer.right()
        && inner.bottom() <= outer.bottom()
}

const fn window_opaque_covers(win_rect: Rect, clip: Rect) -> bool {
    let r = WINDOW_RADIUS;
    if win_rect.width <= r * 2 || win_rect.height <= r * 2 {
        return false;
    }
    let horiz = Rect::new(
        win_rect.x,
        win_rect.y.saturating_add(r as i32),
        win_rect.width,
        win_rect.height - r * 2,
    );
    if rect_contains(horiz, clip) {
        return true;
    }
    let vert = Rect::new(
        win_rect.x.saturating_add(r as i32),
        win_rect.y,
        win_rect.width - r * 2,
        win_rect.height,
    );
    rect_contains(vert, clip)
}
