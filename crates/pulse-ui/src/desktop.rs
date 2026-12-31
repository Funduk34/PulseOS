use core::fmt::{self, Write};

use pulse_abi::{FsDirEntry, InputEvent, KeyCode, PointerButtons};
use pulse_gfx::{Color, DirtyRegions, Rect, Surface};

use crate::cursor::{cursor_rect, draw_cursor};
use crate::fs::{FsProvider, NullFs};
use crate::theme::{PULSE_DARK, Theme};
use crate::window::{TITLE_BAR_HEIGHT, WINDOW_RADIUS, Window, WindowHit, WindowKind};

pub const PANEL_HEIGHT: u32 = 34;
pub const MAX_WINDOWS: usize = 4;

const PANEL_CHIP_WIDTH: u32 = 104;
const PANEL_CHIP_HEIGHT: u32 = 22;
const PANEL_CHIP_GAP: i32 = 6;
const PANEL_CHIP_START_X: i32 = 148;
const PANEL_POWER_WIDTH: u32 = 62;
const PANEL_POWER_HEIGHT: u32 = 22;
const PANEL_POWER_MARGIN: i32 = 12;
const PANEL_STATUS_WIDTH: u32 = 210;

const SYSINFO_FIRST_ROW_OFFSET: i32 = 38;
const SYSINFO_ROW_STEP: i32 = 18;
const SYSINFO_ROW_HEIGHT: u32 = 12;
const SYSINFO_ROW_POINTER: usize = 1;
const SYSINFO_ROW_LAST_KEY: usize = 3;
const SYSINFO_ROW_CLICKS: usize = 5;
const SYSINFO_ROW_UPTIME: usize = 6;

const KEY_BUF_LEN: usize = 24;
const MAX_DIR_ENTRIES: usize = 24;
const MAX_FILE_BYTES: usize = 2048;
const PATH_BUF_LEN: usize = 96;
const FILE_ROW_HEIGHT: u32 = 18;
const FILE_HEADER_HEIGHT: u32 = 32;
const TERM_LINES: usize = 40;
const TERM_LINE_LEN: usize = 64;
const TERM_INPUT_LEN: usize = 56;
const TERM_LINE_HEIGHT: u32 = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopAction {
    None,
    Quit,
    PowerOff,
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

#[derive(Clone, Copy)]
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

    fn clear(&mut self) {
        self.len = 0;
    }

    fn push_ascii(&mut self, byte: u8) {
        if self.len < N {
            self.data[self.len] = byte;
            self.len += 1;
        }
    }

    fn pop(&mut self) {
        if self.len > 0 {
            self.len -= 1;
        }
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

struct FilesState {
    cwd: StackBuf<PATH_BUF_LEN>,
    entries: [FsDirEntry; MAX_DIR_ENTRIES],
    entry_count: usize,
    list_scroll: usize,
    viewing: bool,
    view_name: StackBuf<64>,
    view_buf: [u8; MAX_FILE_BYTES],
    view_len: usize,
    view_scroll: usize,
    loaded: bool,
}

impl FilesState {
    const fn new() -> Self {
        Self {
            cwd: StackBuf::new(),
            entries: [FsDirEntry::empty(); MAX_DIR_ENTRIES],
            entry_count: 0,
            list_scroll: 0,
            viewing: false,
            view_name: StackBuf::new(),
            view_buf: [0u8; MAX_FILE_BYTES],
            view_len: 0,
            view_scroll: 0,
            loaded: false,
        }
    }

    fn refresh(&mut self, fs: &dyn FsProvider) {
        self.entry_count = fs.list_dir(self.cwd.as_str(), &mut self.entries);
        self.list_scroll = 0;
        self.loaded = true;
    }

    fn open_file(&mut self, name: &str, fs: &dyn FsProvider) {
        let mut full = StackBuf::<PATH_BUF_LEN>::new();
        join_path(self.cwd.as_str(), name, &mut full);
        self.view_name.set_str(full.as_str());
        self.view_len = fs.read_file(full.as_str(), &mut self.view_buf);
        self.view_scroll = 0;
        self.viewing = true;
    }

    fn go_up(&mut self, fs: &dyn FsProvider) {
        if self.viewing {
            self.viewing = false;
            return;
        }
        let cur = self.cwd.as_str();
        if cur.is_empty() {
            return;
        }
        if let Some(pos) = cur.rfind('/') {
            self.cwd.len = pos;
        } else {
            self.cwd.clear();
        }
        self.refresh(fs);
    }

    fn view_line_count(&self) -> usize {
        if self.view_len == 0 {
            return 0;
        }
        let mut count = 1usize;
        for &b in &self.view_buf[..self.view_len] {
            if b == b'\n' {
                count += 1;
            }
        }
        count
    }
}

struct TerminalState {
    lines: [StackBuf<TERM_LINE_LEN>; TERM_LINES],
    line_count: usize,
    input: StackBuf<TERM_INPUT_LEN>,
    scroll: usize,
}

impl TerminalState {
    fn new() -> Self {
        let mut term = Self {
            lines: [StackBuf::new(); TERM_LINES],
            line_count: 0,
            input: StackBuf::new(),
            scroll: 0,
        };
        term.push_line("PulseOS v0.3.0 terminal");
        term.push_line("Type 'help' for commands.");
        term
    }

    fn clear(&mut self) {
        self.line_count = 0;
        self.scroll = 0;
    }

    fn push_line(&mut self, text: &str) {
        let mut line = StackBuf::<TERM_LINE_LEN>::new();
        for &b in text.as_bytes() {
            let safe = if matches!(b, 0x20..=0x7E) { b } else { b'.' };
            if line.len >= TERM_LINE_LEN {
                self.push_raw(line);
                line.clear();
            }
            line.push_ascii(safe);
        }
        self.push_raw(line);
        self.scroll = 0;
    }

    fn push_raw(&mut self, line: StackBuf<TERM_LINE_LEN>) {
        if self.line_count < TERM_LINES {
            self.lines[self.line_count] = line;
            self.line_count += 1;
        } else {
            let mut i = 1;
            while i < TERM_LINES {
                self.lines[i - 1] = self.lines[i];
                i += 1;
            }
            self.lines[TERM_LINES - 1] = line;
        }
    }

    fn push_multiline(&mut self, bytes: &[u8]) {
        let mut line = StackBuf::<TERM_LINE_LEN>::new();
        for &b in bytes {
            if b == b'\r' {
                continue;
            }
            if b == b'\n' {
                self.push_raw(line);
                line.clear();
            } else {
                let safe = if matches!(b, 0x20..=0x7E) { b } else { b'.' };
                if line.len >= TERM_LINE_LEN {
                    self.push_raw(line);
                    line.clear();
                }
                line.push_ascii(safe);
            }
        }
        if line.len > 0 {
            self.push_raw(line);
        }
        self.scroll = 0;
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
    files: FilesState,
    terminal: TerminalState,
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
            files: FilesState::new(),
            terminal: TerminalState::new(),
        };
        desktop.last_key.set_str("-");

        let right_w = width.saturating_sub(448).clamp(320, 620);
        let right_h_top = (height.saturating_sub(110) / 2).clamp(180, 300);
        let right_h_bot = height.saturating_sub(right_h_top + 96).clamp(190, 340);

        desktop.add_window(Window::new(
            1,
            "Welcome",
            "Welcome",
            Rect::new(28, 56, 380, 240),
            WindowKind::Welcome,
        ));
        desktop.add_window(Window::new(
            2,
            "System Info",
            "SysInfo",
            Rect::new(28, 316, 380, 260),
            WindowKind::SystemInfo,
        ));
        desktop.add_window(Window::new(
            3,
            "Files",
            "Files",
            Rect::new(428, 56, right_w, right_h_top),
            WindowKind::Files,
        ));
        desktop.add_window(Window::new(
            4,
            "Terminal",
            "Terminal",
            Rect::new(428, 76 + right_h_top as i32, right_w, right_h_bot),
            WindowKind::Terminal,
        ));
        desktop
    }

    pub fn load_fs(&mut self, fs: &dyn FsProvider) {
        self.files.refresh(fs);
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

    pub fn terminal_line_count(&self) -> usize {
        self.terminal.line_count
    }

    pub fn files_viewing(&self) -> bool {
        self.files.viewing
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
        self.handle_event_with_fs(event, dirty, &NullFs)
    }

    pub fn handle_event_with_fs<const N: usize>(
        &mut self,
        event: InputEvent,
        dirty: &mut DirtyRegions<N>,
        fs: &dyn FsProvider,
    ) -> DesktopAction {
        if !self.files.loaded {
            self.files.refresh(fs);
        }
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
                        return self.on_left_down(x, y, dirty, fs);
                    } else {
                        self.on_left_up(dirty);
                    }
                }
                DesktopAction::None
            }
            InputEvent::PointerWheel { delta, x, y } => {
                self.on_wheel(delta, x, y, dirty);
                DesktopAction::None
            }
            InputEvent::KeyDown { code, scalar, .. } => self.on_key_down(code, scalar, dirty, fs),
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

    fn focused_kind(&self) -> Option<WindowKind> {
        let idx = self.focused?;
        self.windows[idx].as_ref().filter(|w| w.visible).map(|w| w.kind)
    }

    const fn panel_rect(&self) -> Rect {
        Rect::new(0, 0, self.width, PANEL_HEIGHT)
    }

    const fn panel_power_rect(&self) -> Rect {
        let x = self.width as i32 - PANEL_POWER_WIDTH as i32 - PANEL_POWER_MARGIN;
        let y = ((PANEL_HEIGHT - PANEL_POWER_HEIGHT) / 2) as i32;
        Rect::new(x, y, PANEL_POWER_WIDTH, PANEL_POWER_HEIGHT)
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
                let w = content.width.saturating_sub(36);
                dirty.add(Rect::new(content.x + 18, y, w, SYSINFO_ROW_HEIGHT));
            }
        }
    }

    fn invalidate_window_kind<const N: usize>(
        &self,
        kind: WindowKind,
        dirty: &mut DirtyRegions<N>,
    ) {
        for idx in 0..self.window_count {
            if let Some(win) = self.windows[idx].as_ref()
                && win.visible
                && win.kind == kind
            {
                dirty.add(win.content_rect());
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

    fn on_left_down<const N: usize>(
        &mut self,
        x: i32,
        y: i32,
        dirty: &mut DirtyRegions<N>,
        fs: &dyn FsProvider,
    ) -> DesktopAction {
        self.left_down = true;
        dirty.add(cursor_rect(self.pointer_x, self.pointer_y));

        if self.panel_power_rect().contains(x, y) {
            return DesktopAction::PowerOff;
        }

        for idx in 0..self.window_count {
            if self.panel_chip_rect(idx).contains(x, y) {
                if let Some(win) = self.windows[idx].as_mut()
                    && !win.visible
                {
                    win.visible = true;
                }
                self.bring_to_front(idx, dirty);
                return DesktopAction::None;
            }
        }

        let mut i = self.window_count;
        while i > 0 {
            i -= 1;
            let idx = self.z_order[i];
            let (hit, origin, kind, bounds, content) = match self.windows[idx].as_ref() {
                Some(win) => (
                    win.hit_test(x, y),
                    win.rect,
                    win.kind,
                    win.paint_bounds(),
                    win.content_rect(),
                ),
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
                    return DesktopAction::None;
                }
                WindowHit::TitleBar => {
                    self.bring_to_front(idx, dirty);
                    self.drag = Some(DragState {
                        win_idx: idx,
                        offset_x: x.saturating_sub(origin.x),
                        offset_y: y.saturating_sub(origin.y),
                    });
                    return DesktopAction::None;
                }
                WindowHit::Body => {
                    self.bring_to_front(idx, dirty);
                    match kind {
                        WindowKind::Welcome => {
                            if welcome_counter_btn(content).contains(x, y) {
                                self.counter = self.counter.saturating_add(1);
                                dirty.add(welcome_counter_btn(content));
                                self.invalidate_sysinfo_row(SYSINFO_ROW_CLICKS, dirty);
                            } else if welcome_grid_btn(content).contains(x, y) {
                                self.show_grid = !self.show_grid;
                                self.invalidate_all(dirty);
                            }
                        }
                        WindowKind::Files => {
                            self.on_files_click(content, x, y, dirty, fs);
                        }
                        _ => {}
                    }
                    return DesktopAction::None;
                }
            }
        }
        DesktopAction::None
    }

    fn on_files_click<const N: usize>(
        &mut self,
        content: Rect,
        x: i32,
        y: i32,
        dirty: &mut DirtyRegions<N>,
        fs: &dyn FsProvider,
    ) {
        if files_back_btn(content).contains(x, y) {
            self.files.go_up(fs);
            dirty.add(content);
            return;
        }
        if self.files.viewing {
            return;
        }
        let list_y = content.y + FILE_HEADER_HEIGHT as i32;
        if y < list_y {
            return;
        }
        let row = ((y - list_y) as u32 / FILE_ROW_HEIGHT) as usize;
        let idx = self.files.list_scroll + row;
        if idx >= self.files.entry_count {
            return;
        }
        let entry = self.files.entries[idx];
        let mut name_copy = StackBuf::<64>::new();
        name_copy.set_str(entry.name_str());
        if entry.is_dir() {
            let mut next = StackBuf::<PATH_BUF_LEN>::new();
            join_path(self.files.cwd.as_str(), name_copy.as_str(), &mut next);
            self.files.cwd = next;
            self.files.refresh(fs);
        } else {
            self.files.open_file(name_copy.as_str(), fs);
        }
        dirty.add(content);
    }

    fn on_wheel<const N: usize>(&mut self, delta: i32, x: i32, y: i32, dirty: &mut DirtyRegions<N>) {
        if delta == 0 {
            return;
        }
        let mut i = self.window_count;
        while i > 0 {
            i -= 1;
            let idx = self.z_order[i];
            let (hit, kind, content) = match self.windows[idx].as_ref() {
                Some(win) => (win.hit_test(x, y), win.kind, win.content_rect()),
                None => continue,
            };
            if hit == WindowHit::None {
                continue;
            }
            match kind {
                WindowKind::Files => {
                    let body_h = content.height.saturating_sub(FILE_HEADER_HEIGHT);
                    if self.files.viewing {
                        let visible = (body_h / TERM_LINE_HEIGHT) as usize;
                        let max_scroll = self.files.view_line_count().saturating_sub(visible);
                        if delta > 0 {
                            self.files.view_scroll = self.files.view_scroll.saturating_sub(2);
                        } else {
                            self.files.view_scroll = (self.files.view_scroll + 2).min(max_scroll);
                        }
                    } else {
                        let visible = (body_h / FILE_ROW_HEIGHT) as usize;
                        let max_scroll = self.files.entry_count.saturating_sub(visible);
                        if delta > 0 {
                            self.files.list_scroll = self.files.list_scroll.saturating_sub(1);
                        } else {
                            self.files.list_scroll = (self.files.list_scroll + 1).min(max_scroll);
                        }
                    }
                    dirty.add(content);
                }
                WindowKind::Terminal => {
                    let visible = (content.height.saturating_sub(24) / TERM_LINE_HEIGHT) as usize;
                    let max_scroll = self.terminal.line_count.saturating_sub(visible);
                    if delta > 0 {
                        self.terminal.scroll = (self.terminal.scroll + 2).min(max_scroll);
                    } else {
                        self.terminal.scroll = self.terminal.scroll.saturating_sub(2);
                    }
                    dirty.add(content);
                }
                _ => {}
            }
            return;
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
        fs: &dyn FsProvider,
    ) -> DesktopAction {
        match code {
            KeyCode::Escape => return DesktopAction::Quit,
            KeyCode::F1 => self.open_window_index(0, dirty),
            KeyCode::F2 => self.open_window_index(1, dirty),
            KeyCode::F3 => self.open_window_index(2, dirty),
            KeyCode::F4 => self.open_window_index(3, dirty),
            KeyCode::Tab => self.cycle_focus(dirty),
            _ => {
                if self.focused_kind() == Some(WindowKind::Terminal) {
                    let action = self.on_terminal_key(code, scalar, dirty, fs);
                    self.record_last_key(code, scalar, dirty);
                    return action;
                }
                if code == KeyCode::Char && (scalar == 'r' as u32 || scalar == 'R' as u32) {
                    self.invalidate_all(dirty);
                }
            }
        }
        self.record_last_key(code, scalar, dirty);
        DesktopAction::None
    }

    fn open_window_index<const N: usize>(&mut self, idx: usize, dirty: &mut DirtyRegions<N>) {
        if idx < self.window_count {
            if let Some(win) = self.windows[idx].as_mut() {
                win.visible = true;
            }
            self.bring_to_front(idx, dirty);
        }
    }

    fn record_last_key<const N: usize>(
        &mut self,
        code: KeyCode,
        scalar: u32,
        dirty: &mut DirtyRegions<N>,
    ) {
        self.last_key.clear();
        if code == KeyCode::Char
            && let Some(ch) = char::from_u32(scalar)
        {
            let _ = write!(self.last_key, "'{ch}'");
        } else {
            let _ = write!(self.last_key, "{code:?}");
        }
        self.invalidate_sysinfo_row(SYSINFO_ROW_LAST_KEY, dirty);
    }

    fn on_terminal_key<const N: usize>(
        &mut self,
        code: KeyCode,
        scalar: u32,
        dirty: &mut DirtyRegions<N>,
        fs: &dyn FsProvider,
    ) -> DesktopAction {
        let mut action = DesktopAction::None;
        match code {
            KeyCode::Backspace => {
                self.terminal.input.pop();
            }
            KeyCode::Enter => {
                let cmd_buf = self.terminal.input;
                self.terminal.input.clear();
                let mut echo = StackBuf::<TERM_LINE_LEN>::new();
                let _ = write!(echo, "> {}", cmd_buf.as_str());
                self.terminal.push_raw(echo);
                action = self.exec_terminal_cmd(cmd_buf.as_str(), dirty, fs);
            }
            KeyCode::Space => {
                self.terminal.input.push_ascii(b' ');
            }
            KeyCode::Char => {
                if matches!(scalar, 0x20..=0x7E) {
                    self.terminal.input.push_ascii(scalar as u8);
                }
            }
            _ => {}
        }
        self.invalidate_window_kind(WindowKind::Terminal, dirty);
        action
    }

    fn exec_terminal_cmd<const N: usize>(
        &mut self,
        raw: &str,
        dirty: &mut DirtyRegions<N>,
        fs: &dyn FsProvider,
    ) -> DesktopAction {
        let cmd = raw.trim();
        if cmd.is_empty() {
            return DesktopAction::None;
        }
        if cmd == "help" {
            self.terminal.push_line("help ls cat clear ticks grid");
            self.terminal.push_line("about poweroff exit");
        } else if cmd == "clear" {
            self.terminal.clear();
        } else if cmd == "about" {
            self.terminal.push_line("PulseOS v0.3.0 (x86_64 no_std)");
            self.terminal.push_line("Kernel: ferrum-kernel v0.3.0");
            self.terminal.push_line(self.mode.label());
        } else if cmd == "ticks" {
            let mut line = StackBuf::<TERM_LINE_LEN>::new();
            let _ = write!(line, "uptime: {}s", self.uptime_secs);
            self.terminal.push_raw(line);
        } else if cmd == "grid" {
            self.show_grid = !self.show_grid;
            self.invalidate_all(dirty);
            self.terminal
                .push_line(if self.show_grid { "grid: ON" } else { "grid: OFF" });
        } else if cmd == "poweroff" {
            return DesktopAction::PowerOff;
        } else if cmd == "exit" {
            return DesktopAction::Quit;
        } else if cmd == "ls" || cmd.starts_with("ls ") {
            let path = cmd.strip_prefix("ls").unwrap_or("").trim();
            let mut entries = [FsDirEntry::empty(); MAX_DIR_ENTRIES];
            let count = fs.list_dir(path, &mut entries);
            if count == 0 {
                self.terminal.push_line("(empty)");
            } else {
                for entry in &entries[..count] {
                    let mut line = StackBuf::<TERM_LINE_LEN>::new();
                    if entry.is_dir() {
                        let _ = write!(line, "{}/", entry.name_str());
                    } else {
                        let _ = write!(line, "{} ({} B)", entry.name_str(), entry.size);
                    }
                    self.terminal.push_raw(line);
                }
            }
        } else if let Some(path) = cmd.strip_prefix("cat ") {
            let path = path.trim();
            if path.is_empty() {
                self.terminal.push_line("usage: cat <file>");
            } else {
                let mut buf = [0u8; 512];
                let got = fs.read_file(path, &mut buf);
                if got == 0 {
                    self.terminal.push_line("file not found or empty");
                } else {
                    self.terminal.push_multiline(&buf[..got]);
                }
            }
        } else {
            let mut line = StackBuf::<TERM_LINE_LEN>::new();
            let _ = write!(line, "unknown: {cmd}");
            self.terminal.push_raw(line);
        }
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
        surface.draw_text(38, 19, "desktop v0.3", self.theme.panel_muted, 1);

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
                surface.draw_text(chip.x + 20, chip.y + 7, win.chip_title, text_color, 1);
            }
        }

        let power = self.panel_power_rect();
        surface.fill_rounded_rect(power, 5, Color::rgba(0xEF, 0x44, 0x44, 0x28));
        surface.stroke_rounded_rect(power, 5, self.theme.danger);
        surface.draw_text(power.x + 11, power.y + 7, "Power", self.theme.panel_text, 1);

        let mut right_buf = StackBuf::<32>::new();
        let mins = self.uptime_secs / 60;
        let secs = self.uptime_secs % 60;
        let _ = write!(right_buf, "up {:02}:{:02}  d:{}", mins, secs, self.last_dirty_count);
        let text_w = right_buf.as_str().len() as i32 * 8;
        surface.draw_text(
            power.x - text_w - 14,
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
            Rect::new(
                title_rect.x + 1,
                title_rect.y + 1,
                title_rect.width - 2,
                title_rect.height - 1,
            ),
            WINDOW_RADIUS.saturating_sub(1),
            title_bg,
        );
        surface.fill_rect(
            Rect::new(
                title_rect.x + 1,
                title_rect.y + 12,
                title_rect.width - 2,
                title_rect.height - 12,
            ),
            title_bg,
        );
        surface.fill_rect(
            Rect::new(
                title_rect.x + 1,
                title_rect.y + TITLE_BAR_HEIGHT as i32 - 1,
                title_rect.width - 2,
                1,
            ),
            self.theme.win_border,
        );

        let title_color = if focused {
            self.theme.title_text
        } else {
            self.theme.title_text_muted
        };
        surface.draw_text(title_rect.x + 14, title_rect.y + 10, win.title, title_color, 1);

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
                WindowKind::Files => self.draw_files_content(surface, content),
                WindowKind::Terminal => self.draw_terminal_content(surface, content, focused),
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
        let x = content.x + 18;
        let y = content.y + 16;
        surface.draw_text(x, y, "PulseOS Desktop", self.theme.panel_text, 2);
        surface.draw_text(
            x,
            y + 26,
            "mmap backbuffer + ustar initrd VFS.",
            self.theme.panel_muted,
            1,
        );
        surface.draw_text(
            x,
            y + 42,
            "F1-F4 windows, Tab cycle, Wheel scroll.",
            self.theme.cyan,
            1,
        );

        let counter_btn = welcome_counter_btn(content);
        surface.fill_rounded_rect(counter_btn, 6, self.theme.accent);
        surface.stroke_rounded_rect(counter_btn, 6, Color::rgba(255, 255, 255, 0x35));
        let mut label = StackBuf::<24>::new();
        let _ = write!(label, "Clicks: {}", self.counter);
        surface.draw_text(
            counter_btn.x + 14,
            counter_btn.y + 10,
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
        surface.draw_text(grid_btn.x + 14, grid_btn.y + 10, grid_label, grid_color, 1);

        let info_box = Rect::new(x, y + 128, content.width.saturating_sub(36), 44);
        surface.fill_rounded_rect(info_box, 6, Color::rgb(0x13, 0x18, 0x22));
        surface.stroke_rounded_rect(info_box, 6, self.theme.win_border);
        surface.draw_text(
            x + 12,
            y + 139,
            "Kernel: ferrum-kernel v0.3.0",
            self.theme.amber,
            1,
        );
        surface.draw_text(x + 12, y + 154, self.mode.label(), self.theme.panel_muted, 1);
    }

    fn draw_sysinfo_content(&self, surface: &mut Surface<'_>, content: Rect) {
        let x = content.x + 18;
        let mut y = content.y + 16;
        let mut line = StackBuf::<48>::new();

        surface.draw_text(x, y, "RUNTIME METRICS", self.theme.amber, 1);
        y += 22;

        let _ = write!(line, "Resolution : {} x {}", self.width, self.height);
        surface.draw_text(x, y, line.as_str(), self.theme.panel_text, 1);
        y += SYSINFO_ROW_STEP;

        line.clear();
        let _ = write!(line, "Pointer    : ({:4}, {:3})", self.pointer_x, self.pointer_y);
        surface.draw_text(x, y, line.as_str(), self.theme.cyan, 1);
        y += SYSINFO_ROW_STEP;

        line.clear();
        let focus_str = match self.focused.and_then(|i| self.windows[i].as_ref()) {
            Some(w) => w.title,
            None => "none",
        };
        let _ = write!(line, "Focused    : {focus_str}");
        surface.draw_text(x, y, line.as_str(), self.theme.panel_text, 1);
        y += SYSINFO_ROW_STEP;

        line.clear();
        let _ = write!(line, "Last key   : {}", self.last_key.as_str());
        surface.draw_text(x, y, line.as_str(), self.theme.panel_text, 1);
        y += SYSINFO_ROW_STEP;

        line.clear();
        let _ = write!(line, "Dirty rects: {}", self.last_dirty_count);
        surface.draw_text(x, y, line.as_str(), self.theme.mint, 1);
        y += SYSINFO_ROW_STEP;

        line.clear();
        let _ = write!(line, "Clicks     : {}", self.counter);
        surface.draw_text(x, y, line.as_str(), self.theme.panel_text, 1);
        y += SYSINFO_ROW_STEP;

        line.clear();
        let _ = write!(line, "Uptime     : {}s", self.uptime_secs);
        surface.draw_text(x, y, line.as_str(), self.theme.panel_text, 1);
        y += 22;

        let box_rect = Rect::new(x, y, content.width.saturating_sub(36), 40);
        surface.fill_rounded_rect(box_rect, 6, Color::rgb(0x13, 0x18, 0x22));
        surface.stroke_rounded_rect(box_rect, 6, self.theme.win_border);
        surface.draw_text(x + 12, y + 9, "Zero heap / #![no_std]", self.theme.mint, 1);
        surface.draw_text(
            x + 12,
            y + 23,
            "PAT WC fb + SYS_MMAP buffer",
            self.theme.panel_muted,
            1,
        );
    }

    fn draw_files_content(&self, surface: &mut Surface<'_>, content: Rect) {
        let header = Rect::new(content.x, content.y, content.width, FILE_HEADER_HEIGHT);
        surface.fill_rect(header, Color::rgb(0x14, 0x19, 0x24));
        surface.fill_rect(
            Rect::new(content.x, content.y + FILE_HEADER_HEIGHT as i32 - 1, content.width, 1),
            self.theme.win_border,
        );

        let back = files_back_btn(content);
        surface.fill_rounded_rect(back, 4, self.theme.button_bg);
        surface.stroke_rounded_rect(back, 4, self.theme.button_border);
        surface.draw_text(back.x + 10, back.y + 7, "Back", self.theme.panel_text, 1);

        let mut path_buf = StackBuf::<80>::new();
        if self.files.viewing {
            let _ = write!(path_buf, "/{}", self.files.view_name.as_str());
        } else {
            let _ = write!(path_buf, "/{}", self.files.cwd.as_str());
        }
        surface.draw_text(
            back.x + back.width as i32 + 12,
            content.y + 12,
            path_buf.as_str(),
            self.theme.cyan,
            1,
        );

        let body_y = content.y + FILE_HEADER_HEIGHT as i32;
        let body_h = content.height.saturating_sub(FILE_HEADER_HEIGHT);

        if self.files.viewing {
            let mut y = body_y + 8;
            let max_y = body_y + body_h as i32 - 10;
            let mut line_idx = 0usize;
            let text = &self.files.view_buf[..self.files.view_len];
            if text.is_empty() {
                surface.draw_text(
                    content.x + 12,
                    y,
                    "(empty or binary file)",
                    self.theme.panel_muted,
                    1,
                );
                return;
            }
            let mut cur = StackBuf::<TERM_LINE_LEN>::new();
            for &b in text {
                if b == b'\r' {
                    continue;
                }
                if b == b'\n' {
                    if line_idx >= self.files.view_scroll && y <= max_y {
                        surface.draw_text(
                            content.x + 12,
                            y,
                            cur.as_str(),
                            self.theme.panel_text,
                            1,
                        );
                        y += TERM_LINE_HEIGHT as i32;
                    }
                    cur.clear();
                    line_idx += 1;
                } else {
                    let safe = if matches!(b, 0x20..=0x7E) { b } else { b'.' };
                    cur.push_ascii(safe);
                }
            }
            if cur.len > 0 && line_idx >= self.files.view_scroll && y <= max_y {
                surface.draw_text(content.x + 12, y, cur.as_str(), self.theme.panel_text, 1);
            }
            return;
        }

        if self.files.entry_count == 0 {
            surface.draw_text(
                content.x + 14,
                body_y + 12,
                "(empty directory)",
                self.theme.panel_muted,
                1,
            );
            return;
        }

        let visible = (body_h / FILE_ROW_HEIGHT) as usize;
        let end = (self.files.list_scroll + visible).min(self.files.entry_count);
        for (row, idx) in (self.files.list_scroll..end).enumerate() {
            let entry = &self.files.entries[idx];
            let ry = body_y + row as i32 * FILE_ROW_HEIGHT as i32;
            if row % 2 == 1 {
                surface.fill_rect(
                    Rect::new(content.x, ry, content.width, FILE_ROW_HEIGHT),
                    Color::rgba(255, 255, 255, 0x08),
                );
            }
            let badge_color = if entry.is_dir() {
                self.theme.amber
            } else {
                self.theme.mint
            };
            let badge = if entry.is_dir() { "DIR " } else { "FILE" };
            surface.draw_text(content.x + 12, ry + 5, badge, badge_color, 1);
            surface.draw_text(content.x + 54, ry + 5, entry.name_str(), self.theme.panel_text, 1);
            if !entry.is_dir() {
                let mut sz = StackBuf::<20>::new();
                let _ = write!(sz, "{} B", entry.size);
                let sz_w = sz.as_str().len() as i32 * 8;
                surface.draw_text(
                    content.x + content.width as i32 - sz_w - 14,
                    ry + 5,
                    sz.as_str(),
                    self.theme.panel_muted,
                    1,
                );
            }
        }
    }

    fn draw_terminal_content(&self, surface: &mut Surface<'_>, content: Rect, focused: bool) {
        surface.fill_rect(content, Color::rgb(0x0F, 0x13, 0x1B));
        let input_y = content.y + content.height as i32 - 22;
        surface.fill_rect(
            Rect::new(content.x, input_y - 4, content.width, 1),
            self.theme.win_border,
        );

        let body_h = (input_y - 6 - content.y).max(0) as u32;
        let visible = (body_h / TERM_LINE_HEIGHT) as usize;
        let end = self.terminal.line_count.saturating_sub(self.terminal.scroll);
        let start = end.saturating_sub(visible);

        let mut y = content.y + 8;
        for idx in start..end {
            let line = self.terminal.lines[idx].as_str();
            let color = if line.starts_with("> ") {
                self.theme.cyan
            } else {
                self.theme.panel_text
            };
            surface.draw_text(content.x + 12, y, line, color, 1);
            y += TERM_LINE_HEIGHT as i32;
        }

        let mut prompt = StackBuf::<{ TERM_INPUT_LEN + 4 }>::new();
        let _ = write!(prompt, "> {}", self.terminal.input.as_str());
        if focused {
            let _ = write!(prompt, "_");
        }
        surface.draw_text(content.x + 12, input_y + 4, prompt.as_str(), self.theme.mint, 1);
    }
}

fn join_path<const N: usize>(base: &str, name: &str, out: &mut StackBuf<N>) {
    out.clear();
    let trimmed_base = base.trim_matches('/');
    let trimmed_name = name.trim_matches('/');
    if trimmed_base.is_empty() {
        out.set_str(trimmed_name);
    } else if trimmed_name.is_empty() {
        out.set_str(trimmed_base);
    } else {
        let _ = write!(out, "{trimmed_base}/{trimmed_name}");
    }
}

const fn welcome_counter_btn(content: Rect) -> Rect {
    Rect::new(content.x + 18, content.y + 100, 144, 28)
}

const fn welcome_grid_btn(content: Rect) -> Rect {
    Rect::new(content.x + 174, content.y + 100, 128, 28)
}

const fn files_back_btn(content: Rect) -> Rect {
    Rect::new(content.x + 10, content.y + 5, 52, 22)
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
