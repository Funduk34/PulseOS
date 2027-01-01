use core::fmt::{self, Write};

use pulse_abi::{
    EXIT_CODE_KILLED, EXIT_CODE_PAGE_FAULT, FsDirEntry, InputEvent, KeyCode, Modifiers,
    PointerButtons, ProcInfo, ProcState, WallClock,
};
use pulse_gfx::{Color, DirtyRegions, FontKind, Rect, Surface};

use crate::cursor::{cursor_rect, draw_cursor};
use crate::fs::{FsProvider, NullFs};
use crate::proc::{
    IPC_KIND_SHM_FRAME, NullProcs, ProcProvider, SHM_CANVAS_H, SHM_CANVAS_PIXELS, SHM_CANVAS_W,
};
use crate::theme::{Theme, ThemeKind};
use crate::window::{TITLE_BAR_HEIGHT, WINDOW_RADIUS, Window, WindowHit, WindowKind};

pub const PANEL_HEIGHT: u32 = 34;
pub const MAX_WINDOWS: usize = 7;

const PANEL_CHIP_WIDTH: u32 = 86;
const PANEL_CHIP_HEIGHT: u32 = 22;
const PANEL_CHIP_GAP: i32 = 4;
const PANEL_CHIP_START_X: i32 = 136;
const PANEL_POWER_WIDTH: u32 = 60;
const PANEL_POWER_HEIGHT: u32 = 22;
const PANEL_POWER_MARGIN: i32 = 12;
const PANEL_STATUS_WIDTH: u32 = 230;

const MAX_PROCS_VIEW: usize = 24;
const MAX_EXITS: usize = 6;
const PROC_ROW_HEIGHT: u32 = 20;
const PROC_COL_HEADER_H: u32 = 20;
const PROC_POLL_MS: u64 = 250;

const DOUBLE_CLICK_MS: u64 = 450;
const DOUBLE_CLICK_DIST: i32 = 6;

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
const FILE_ROW_HEIGHT: u32 = 20;
const FILE_HEADER_HEIGHT: u32 = 32;

const TERM_LINES: usize = 48;
const TERM_LINE_LEN: usize = 68;
const TERM_INPUT_LEN: usize = 60;
const TERM_HISTORY: usize = 8;

const NOTES_LINES: usize = 16;
const NOTES_LINE_LEN: usize = 48;
const NOTES_SAVE_PATH: &str = "notes/scratch.txt";
const SETTINGS_PATH: &str = "settings.cfg";

const BUILTIN_CMDS: [&str; 27] = [
    "about",
    "bench",
    "bench_fb",
    "cat ",
    "clear",
    "crash_test",
    "date",
    "exit",
    "font ",
    "grid",
    "help",
    "hello",
    "kill ",
    "ls",
    "notes",
    "poweroff",
    "ps",
    "rm ",
    "run ",
    "settings",
    "shm_client",
    "spawn ",
    "tasks",
    "theme ",
    "ticks",
    "uname",
    "write ",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopAction {
    None,
    Quit,
    PowerOff,
    BenchFb,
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
enum DragKind {
    Move { offset_x: i32, offset_y: i32 },
    Resize { start_x: i32, start_y: i32, start_w: u32, start_h: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DragState {
    win_idx: usize,
    kind: DragKind,
}

#[derive(Clone, Copy)]
struct LastClick {
    win_idx: usize,
    time_ms: u64,
    x: i32,
    y: i32,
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

    fn insert_ascii(&mut self, pos: usize, byte: u8) -> bool {
        if self.len >= N || pos > self.len {
            return false;
        }
        let mut i = self.len;
        while i > pos {
            self.data[i] = self.data[i - 1];
            i -= 1;
        }
        self.data[pos] = byte;
        self.len += 1;
        true
    }

    fn remove_at(&mut self, pos: usize) -> bool {
        if pos >= self.len {
            return false;
        }
        let mut i = pos;
        while i + 1 < self.len {
            self.data[i] = self.data[i + 1];
            i += 1;
        }
        self.len -= 1;
        true
    }

    fn push_ascii(&mut self, byte: u8) {
        if self.len < N {
            self.data[self.len] = byte;
            self.len += 1;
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
    cursor: usize,
    scroll: usize,
    history: [StackBuf<TERM_INPUT_LEN>; TERM_HISTORY],
    history_len: usize,
    history_idx: Option<usize>,
}

impl TerminalState {
    fn new() -> Self {
        let mut term = Self {
            lines: [StackBuf::new(); TERM_LINES],
            line_count: 0,
            input: StackBuf::new(),
            cursor: 0,
            scroll: 0,
            history: [StackBuf::new(); TERM_HISTORY],
            history_len: 0,
            history_idx: None,
        };
        term.push_line("PulseOS v0.5.0 terminal");
        term.push_line("Type 'help' for commands.");
        term
    }

    fn clear(&mut self) {
        self.line_count = 0;
        self.scroll = 0;
    }

    fn push_history(&mut self, cmd: StackBuf<TERM_INPUT_LEN>) {
        if cmd.as_str().trim().is_empty() {
            return;
        }
        if self.history_len > 0 && self.history[self.history_len - 1].as_str() == cmd.as_str() {
            self.history_idx = None;
            return;
        }
        if self.history_len < TERM_HISTORY {
            self.history[self.history_len] = cmd;
            self.history_len += 1;
        } else {
            let mut i = 1;
            while i < TERM_HISTORY {
                self.history[i - 1] = self.history[i];
                i += 1;
            }
            self.history[TERM_HISTORY - 1] = cmd;
        }
        self.history_idx = None;
    }

    fn history_up(&mut self) {
        if self.history_len == 0 {
            return;
        }
        let next = match self.history_idx {
            None => self.history_len - 1,
            Some(0) => 0,
            Some(i) => i - 1,
        };
        self.history_idx = Some(next);
        self.input = self.history[next];
        self.cursor = self.input.len;
    }

    fn history_down(&mut self) {
        let Some(cur) = self.history_idx else {
            return;
        };
        if cur + 1 < self.history_len {
            let next = cur + 1;
            self.history_idx = Some(next);
            self.input = self.history[next];
            self.cursor = self.input.len;
        } else {
            self.history_idx = None;
            self.input.clear();
            self.cursor = 0;
        }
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

struct NotesState {
    lines: [StackBuf<NOTES_LINE_LEN>; NOTES_LINES],
    row: usize,
    col: usize,
    status: StackBuf<32>,
}

impl NotesState {
    fn new() -> Self {
        let mut notes = Self {
            lines: [StackBuf::new(); NOTES_LINES],
            row: 0,
            col: 0,
            status: StackBuf::new(),
        };
        notes.lines[0].set_str("PulseOS scratchpad");
        notes.lines[1].set_str("Click here and type.");
        notes.row = 1;
        notes.col = notes.lines[1].len;
        notes.status.set_str("ramfs scratchpad");
        notes
    }

    fn export_bytes(&self, out: &mut [u8]) -> usize {
        let mut last_non_empty = 0usize;
        let mut has_any = false;
        for r in 0..NOTES_LINES {
            if self.lines[r].len > 0 {
                last_non_empty = r;
                has_any = true;
            }
        }
        if !has_any {
            return 0;
        }
        let mut pos = 0usize;
        for r in 0..=last_non_empty {
            let src = &self.lines[r].data[..self.lines[r].len];
            let n = src.len().min(out.len().saturating_sub(pos));
            out[pos..pos + n].copy_from_slice(&src[..n]);
            pos += n;
            if pos < out.len() {
                out[pos] = b'\n';
                pos += 1;
            }
        }
        pos
    }

    fn clear(&mut self) {
        let mut i = 0;
        while i < NOTES_LINES {
            self.lines[i].clear();
            i += 1;
        }
        self.row = 0;
        self.col = 0;
    }

    fn load_bytes(&mut self, bytes: &[u8]) {
        self.clear();
        let mut r = 0usize;
        for &b in bytes {
            if b == b'\r' {
                continue;
            }
            if b == b'\n' {
                r += 1;
                if r >= NOTES_LINES {
                    break;
                }
            } else if matches!(b, 0x20..=0x7E) {
                self.lines[r].push_ascii(b);
            }
        }
        self.row = 0;
        self.col = 0;
    }

    fn total_bytes(&self) -> usize {
        let mut total = 0usize;
        let mut i = 0;
        while i < NOTES_LINES {
            total += self.lines[i].len;
            i += 1;
        }
        total
    }
}

#[derive(Clone, Copy)]
struct ExitRecord {
    pid: u64,
    name: StackBuf<24>,
    exit_code: u64,
}

impl ExitRecord {
    const fn empty() -> Self {
        Self {
            pid: 0,
            name: StackBuf::new(),
            exit_code: 0,
        }
    }
}

struct TasksState {
    procs: [ProcInfo; MAX_PROCS_VIEW],
    proc_count: usize,
    scroll: usize,
    self_pid: u64,
    exits: [ExitRecord; MAX_EXITS],
    exit_count: usize,
    last_poll_ms: u64,
    loaded: bool,
    shm_active: bool,
    shm_client_pid: u64,
    shm_id: u64,
    shm_seq: u32,
    ipc_msgs: u64,
    shm_pixels: [u32; SHM_CANVAS_PIXELS],
}

impl TasksState {
    const fn new() -> Self {
        Self {
            procs: [ProcInfo::empty(); MAX_PROCS_VIEW],
            proc_count: 0,
            scroll: 0,
            self_pid: 0,
            exits: [ExitRecord::empty(); MAX_EXITS],
            exit_count: 0,
            last_poll_ms: 0,
            loaded: false,
            shm_active: false,
            shm_client_pid: 0,
            shm_id: 0,
            shm_seq: 0,
            ipc_msgs: 0,
            shm_pixels: [0u32; SHM_CANVAS_PIXELS],
        }
    }

    fn record_exit(&mut self, pid: u64, name: &str, exit_code: u64) {
        let mut rec = ExitRecord::empty();
        rec.pid = pid;
        rec.name.set_str(name);
        rec.exit_code = exit_code;
        if self.exit_count < MAX_EXITS {
            let mut i = self.exit_count;
            while i > 0 {
                self.exits[i] = self.exits[i - 1];
                i -= 1;
            }
            self.exit_count += 1;
        } else {
            let mut i = MAX_EXITS - 1;
            while i > 0 {
                self.exits[i] = self.exits[i - 1];
                i -= 1;
            }
        }
        self.exits[0] = rec;
    }

    fn list_changed(&self, prev: &[ProcInfo], prev_count: usize) -> bool {
        if self.proc_count != prev_count {
            return true;
        }
        for i in 0..self.proc_count {
            if self.procs[i].pid != prev[i].pid
                || self.procs[i].state != prev[i].state
                || self.procs[i].user_pages != prev[i].user_pages
                || self.procs[i].mmap_pages != prev[i].mmap_pages
                || self.procs[i].exit_code != prev[i].exit_code
            {
                return true;
            }
        }
        false
    }
}

pub struct Desktop {
    width: u32,
    height: u32,
    mode: RuntimeMode,
    theme_kind: ThemeKind,
    theme: Theme,
    font_kind: FontKind,
    windows: [Option<Window>; MAX_WINDOWS],
    z_order: [usize; MAX_WINDOWS],
    window_count: usize,
    focused: Option<usize>,
    drag: Option<DragState>,
    last_click: Option<LastClick>,
    pointer_x: i32,
    pointer_y: i32,
    left_down: bool,
    show_grid: bool,
    bg_dirty: bool,
    counter: u32,
    now_ms: u64,
    uptime_secs: u64,
    clock: Option<WallClock>,
    last_key: StackBuf<KEY_BUF_LEN>,
    last_dirty_count: usize,
    files: FilesState,
    terminal: TerminalState,
    notes: NotesState,
    tasks: TasksState,
}

impl Desktop {
    pub fn new(width: u32, height: u32) -> Self {
        Self::with_mode(width, height, RuntimeMode::PreviewWin32)
    }

    pub fn with_mode(width: u32, height: u32, mode: RuntimeMode) -> Self {
        let theme_kind = ThemeKind::PulseDark;
        let mut desktop = Self {
            width,
            height,
            mode,
            theme_kind,
            theme: theme_kind.theme(),
            font_kind: FontKind::Tall8x16,
            windows: [None; MAX_WINDOWS],
            z_order: [0; MAX_WINDOWS],
            window_count: 0,
            focused: None,
            drag: None,
            last_click: None,
            pointer_x: (width / 2) as i32,
            pointer_y: (height / 2) as i32,
            left_down: false,
            show_grid: true,
            bg_dirty: true,
            counter: 0,
            now_ms: 0,
            uptime_secs: 0,
            clock: None,
            last_key: StackBuf::new(),
            last_dirty_count: 0,
            files: FilesState::new(),
            terminal: TerminalState::new(),
            notes: NotesState::new(),
            tasks: TasksState::new(),
        };
        desktop.last_key.set_str("-");

        let right_w = width.saturating_sub(444).clamp(340, 760);
        let right_h_top = (height.saturating_sub(104) / 2).clamp(200, 320);
        let right_h_bot = height.saturating_sub(right_h_top + 88).clamp(210, 380);

        desktop.add_window(Window::new(
            1,
            "Welcome",
            "Welcome",
            Rect::new(24, 52, 384, 248),
            340,
            210,
            true,
            WindowKind::Welcome,
        ));
        desktop.add_window(Window::new(
            2,
            "System Info",
            "SysInfo",
            Rect::new(24, 316, 384, 272),
            320,
            220,
            true,
            WindowKind::SystemInfo,
        ));
        desktop.add_window(Window::new(
            3,
            "Files",
            "Files",
            Rect::new(424, 52, right_w, right_h_top),
            340,
            190,
            true,
            WindowKind::Files,
        ));
        desktop.add_window(Window::new(
            4,
            "Terminal",
            "Terminal",
            Rect::new(424, 68 + right_h_top as i32, right_w, right_h_bot),
            340,
            190,
            true,
            WindowKind::Terminal,
        ));
        desktop.add_window(Window::new(
            5,
            "Settings",
            "Settings",
            Rect::new(220, 110, 388, 256),
            340,
            230,
            false,
            WindowKind::Settings,
        ));
        desktop.add_window(Window::new(
            6,
            "Notes",
            "Notes",
            Rect::new(260, 140, 448, 290),
            340,
            210,
            false,
            WindowKind::Notes,
        ));
        desktop.add_window(Window::new(
            7,
            "Task Manager",
            "Tasks",
            Rect::new(190, 86, 580, 372),
            460,
            290,
            false,
            WindowKind::Tasks,
        ));
        desktop.focus_top_visible();
        desktop
    }

    pub fn load_fs(&mut self, fs: &dyn FsProvider) {
        self.files.refresh(fs);
        let mut cfg = [0u8; 128];
        let got = fs.read_file(SETTINGS_PATH, &mut cfg);
        if got > 0
            && let Ok(text) = core::str::from_utf8(&cfg[..got])
        {
            for line in text.lines() {
                if let Some(val) = line.strip_prefix("theme=") {
                    let kind = match val.trim() {
                        "ocean" => Some(ThemeKind::OceanDark),
                        "light" => Some(ThemeKind::PulseLight),
                        "dark" => Some(ThemeKind::PulseDark),
                        _ => None,
                    };
                    if let Some(k) = kind {
                        self.theme_kind = k;
                        self.theme = k.theme();
                        self.bg_dirty = true;
                    }
                } else if let Some(val) = line.strip_prefix("font=") {
                    match val.trim() {
                        "8x8" => self.font_kind = FontKind::Small8x8,
                        "8x16" => self.font_kind = FontKind::Tall8x16,
                        _ => {}
                    }
                } else if let Some(val) = line.strip_prefix("grid=") {
                    match val.trim() {
                        "0" => {
                            self.show_grid = false;
                            self.bg_dirty = true;
                        }
                        "1" => {
                            self.show_grid = true;
                            self.bg_dirty = true;
                        }
                        _ => {}
                    }
                }
            }
        }
        let mut notes_buf = [0u8; 1024];
        let n_got = fs.read_file(NOTES_SAVE_PATH, &mut notes_buf);
        if n_got > 0 {
            self.notes.load_bytes(&notes_buf[..n_got]);
            self.notes.status.set_str("loaded notes/scratch.txt");
        }
    }

    pub fn report_fb_bench<const N: usize>(
        &mut self,
        frames: u32,
        batch_ms: u64,
        single_ms: u64,
        dirty: &mut DirtyRegions<N>,
    ) {
        let mut line = StackBuf::<TERM_LINE_LEN>::new();
        let batch_fps = if batch_ms > 0 {
            (frames as u64).saturating_mul(1000) / batch_ms
        } else {
            0
        };
        let _ = write!(
            line,
            "fb bench ({frames}f x 4r): batch={}ms (~{batch_fps} fps), single={}ms",
            batch_ms, single_ms
        );
        self.terminal.push_raw(line);
        self.invalidate_window_kind(WindowKind::Terminal, dirty);
    }

    fn save_settings(&self, fs: &dyn FsProvider) {
        let mut buf = StackBuf::<64>::new();
        let t = match self.theme_kind {
            ThemeKind::PulseDark => "dark",
            ThemeKind::OceanDark => "ocean",
            ThemeKind::PulseLight => "light",
        };
        let f = match self.font_kind {
            FontKind::Tall8x16 => "8x16",
            FontKind::Small8x8 => "8x8",
        };
        let g = if self.show_grid { 1 } else { 0 };
        let _ = write!(buf, "theme={t}\nfont={f}\ngrid={g}\n");
        let _ = fs.write_file(SETTINGS_PATH, &buf.data[..buf.len]);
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

    pub const fn theme_kind(&self) -> ThemeKind {
        self.theme_kind
    }

    pub const fn font_kind(&self) -> FontKind {
        self.font_kind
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

    pub fn take_bg_dirty(&mut self) -> bool {
        let flag = self.bg_dirty;
        self.bg_dirty = false;
        flag
    }

    pub fn rebuild_wallpaper(&self, bg_buf: &mut [u32]) {
        if let Some(mut surface) = Surface::new(bg_buf, self.width, self.height, self.width as usize) {
            let full = surface.bounds();
            surface.fill_gradient_v(full, self.theme.bg_top, self.theme.bg_bottom);
            if self.show_grid {
                self.draw_grid(&mut surface, full);
            }
        }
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

    pub fn window_maximized(&self, id: u32) -> Option<bool> {
        self.find_window_index(id)
            .and_then(|idx| self.windows[idx].as_ref().map(|w| w.maximized))
    }

    pub fn terminal_line_count(&self) -> usize {
        self.terminal.line_count
    }

    pub fn terminal_input(&self) -> &str {
        self.terminal.input.as_str()
    }

    pub fn files_viewing(&self) -> bool {
        self.files.viewing
    }

    pub fn notes_bytes(&self) -> usize {
        self.notes.total_bytes()
    }

    pub fn proc_count(&self) -> usize {
        self.tasks.proc_count
    }

    pub fn exit_record_count(&self) -> usize {
        self.tasks.exit_count
    }

    pub fn last_exit_code(&self) -> Option<u64> {
        if self.tasks.exit_count > 0 {
            Some(self.tasks.exits[0].exit_code)
        } else {
            None
        }
    }

    pub fn wallclock(&self) -> Option<WallClock> {
        self.clock
    }

    pub fn shm_seq(&self) -> u32 {
        self.tasks.shm_seq
    }

    pub fn ipc_msg_count(&self) -> u64 {
        self.tasks.ipc_msgs
    }

    pub fn sync_runtime<const N: usize>(
        &mut self,
        procs: &dyn ProcProvider,
        dirty: &mut DirtyRegions<N>,
    ) {
        if self.tasks.self_pid == 0 {
            self.tasks.self_pid = procs.current_pid();
        }
        let mut shm_updated = false;
        let mut drained = 0usize;
        while drained < 16 {
            let Some(msg) = procs.ipc_recv() else {
                break;
            };
            drained += 1;
            self.tasks.ipc_msgs = self.tasks.ipc_msgs.saturating_add(1);
            if msg.kind == IPC_KIND_SHM_FRAME && msg.payload_len >= 12 {
                let p = msg.payload_slice();
                let seq = u32::from_le_bytes([p[0], p[1], p[2], p[3]]);
                let shm_id = u64::from_le_bytes([p[4], p[5], p[6], p[7], p[8], p[9], p[10], p[11]]);
                self.tasks.shm_seq = seq;
                self.tasks.shm_id = shm_id;
                self.tasks.shm_client_pid = msg.sender_pid;
                if procs.read_shm_canvas(&mut self.tasks.shm_pixels) {
                    self.tasks.shm_active = true;
                    shm_updated = true;
                }
            }
        }
        if shm_updated {
            self.invalidate_window_kind(WindowKind::Tasks, dirty);
        }
        if let Some(wc) = procs.wallclock() {
            let changed = match self.clock {
                Some(prev) => {
                    prev.year != wc.year
                        || prev.month != wc.month
                        || prev.day != wc.day
                        || prev.hour != wc.hour
                        || prev.minute != wc.minute
                        || prev.second != wc.second
                }
                None => true,
            };
            if changed {
                self.clock = Some(wc);
                dirty.add(self.panel_status_rect());
                self.invalidate_sysinfo_row(SYSINFO_ROW_UPTIME, dirty);
            }
        }
        if !self.tasks.loaded || self.now_ms.saturating_sub(self.tasks.last_poll_ms) >= PROC_POLL_MS {
            self.refresh_procs(procs, dirty);
        }
    }

    fn refresh_procs<const N: usize>(
        &mut self,
        procs: &dyn ProcProvider,
        dirty: &mut DirtyRegions<N>,
    ) {
        let prev = self.tasks.procs;
        let prev_count = self.tasks.proc_count;
        let count = procs.list_procs(&mut self.tasks.procs);
        self.tasks.proc_count = count;
        self.tasks.last_poll_ms = self.now_ms;
        self.tasks.loaded = true;

        let mut reaped_any = false;
        let mut to_reap = [(0u64, StackBuf::<24>::new(), 0u64); MAX_EXITS];
        let mut reap_count = 0usize;
        for i in 0..count {
            let p = self.tasks.procs[i];
            if p.state == ProcState::Zombie && p.pid != self.tasks.self_pid && reap_count < MAX_EXITS {
                let mut name = StackBuf::<24>::new();
                name.set_str(p.name_str());
                to_reap[reap_count] = (p.pid, name, p.exit_code);
                reap_count += 1;
            }
        }
        for &(pid, name, fallback_code) in &to_reap[..reap_count] {
            let code = procs.wait_pid(pid).unwrap_or(fallback_code);
            procs.release_shm_canvas(pid);
            if self.tasks.shm_client_pid == pid {
                self.tasks.shm_client_pid = 0;
            }
            self.tasks.record_exit(pid, name.as_str(), code);
            let mut msg = StackBuf::<TERM_LINE_LEN>::new();
            let _ = write!(msg, "[exit] pid={pid} ({}) code={code}", name.as_str());
            if code == EXIT_CODE_PAGE_FAULT {
                let _ = write!(msg, " (#PF isolated)");
            } else if code == EXIT_CODE_KILLED {
                let _ = write!(msg, " (killed)");
            }
            self.terminal.push_raw(msg);
            reaped_any = true;
        }
        if reaped_any {
            self.tasks.proc_count = procs.list_procs(&mut self.tasks.procs);
            self.invalidate_window_kind(WindowKind::Terminal, dirty);
            self.invalidate_window_kind(WindowKind::Tasks, dirty);
        } else if self.tasks.list_changed(&prev, prev_count) {
            self.invalidate_window_kind(WindowKind::Tasks, dirty);
        }
        if self.tasks.scroll >= self.tasks.proc_count {
            self.tasks.scroll = 0;
        }
    }

    pub fn set_time_ms<const N: usize>(&mut self, ms: u64, dirty: &mut DirtyRegions<N>) {
        self.now_ms = ms;
        self.set_uptime_secs(ms / 1000, dirty);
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
        self.handle_event_with_providers(event, dirty, fs, &NullProcs)
    }

    pub fn handle_event_with_providers<const N: usize>(
        &mut self,
        event: InputEvent,
        dirty: &mut DirtyRegions<N>,
        fs: &dyn FsProvider,
        procs: &dyn ProcProvider,
    ) -> DesktopAction {
        if !self.files.loaded {
            self.files.refresh(fs);
        }
        if !self.tasks.loaded {
            self.tasks.self_pid = procs.current_pid();
            self.refresh_procs(procs, dirty);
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
                        return self.on_left_down(x, y, dirty, fs, procs);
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
            InputEvent::KeyDown { code, scalar, mods } => {
                self.on_key_down(code, scalar, mods, dirty, fs, procs)
            }
            _ => DesktopAction::None,
        }
    }

    pub fn render_dirty<const N: usize>(
        &mut self,
        surface: &mut Surface<'_>,
        dirty: &DirtyRegions<N>,
    ) {
        self.render_dirty_with_bg(surface, dirty, None);
    }

    pub fn render_dirty_with_bg<const N: usize>(
        &mut self,
        surface: &mut Surface<'_>,
        dirty: &DirtyRegions<N>,
        bg_cache: Option<&[u32]>,
    ) {
        if dirty.is_empty() {
            return;
        }
        self.last_dirty_count = dirty.len();
        for &damage in dirty.as_slice() {
            let region = Rect::from_damage_rect(damage);
            self.render_region_with_bg(surface, region, bg_cache);
        }
        surface.reset_clip();
    }

    pub fn render_region(&self, surface: &mut Surface<'_>, region: Rect) {
        self.render_region_with_bg(surface, region, None);
    }

    pub fn render_region_with_bg(
        &self,
        surface: &mut Surface<'_>,
        region: Rect,
        bg_cache: Option<&[u32]>,
    ) {
        let clip = surface.bounds().intersect(region);
        if clip.is_empty() {
            return;
        }
        surface.set_clip(clip);

        if rect_contains(self.panel_rect(), clip) {
            self.draw_panel(surface, bg_cache.is_some());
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
                && window_opaque_covers(win.rect, clip, win.maximized)
            {
                start_order = i;
                occluded = true;
                break;
            }
        }

        if !occluded {
            if let Some(bg) = bg_cache
                && bg.len() >= (self.width as usize).saturating_mul(self.height as usize)
            {
                surface.blit_opaque(0, 0, bg, self.width, self.height, self.width as usize);
            } else {
                surface.fill_gradient_v(surface.bounds(), self.theme.bg_top, self.theme.bg_bottom);
                if self.show_grid {
                    self.draw_grid(surface, clip);
                }
            }
        }

        for order in start_order..self.window_count {
            let idx = self.z_order[order];
            if let Some(win) = self.windows[idx].as_ref()
                && win.visible
                && win.paint_bounds().intersects(clip)
            {
                let is_focused = self.focused == Some(idx);
                self.draw_window(surface, win, is_focused, clip, bg_cache.is_some());
            }
        }

        if self.panel_rect().intersects(clip) {
            self.draw_panel(surface, bg_cache.is_some());
        }

        if cursor_rect(self.pointer_x, self.pointer_y).intersects(clip) {
            draw_cursor(surface, self.pointer_x, self.pointer_y, self.left_down, &self.theme);
        }
    }

    fn set_theme<const N: usize>(&mut self, kind: ThemeKind, dirty: &mut DirtyRegions<N>) {
        if self.theme_kind == kind {
            return;
        }
        self.theme_kind = kind;
        self.theme = kind.theme();
        self.bg_dirty = true;
        self.invalidate_all(dirty);
    }

    fn set_font<const N: usize>(&mut self, font: FontKind, dirty: &mut DirtyRegions<N>) {
        if self.font_kind == font {
            return;
        }
        self.font_kind = font;
        self.invalidate_all(dirty);
    }

    fn toggle_grid<const N: usize>(&mut self, dirty: &mut DirtyRegions<N>) {
        self.show_grid = !self.show_grid;
        self.bg_dirty = true;
        self.invalidate_all(dirty);
    }

    fn toggle_maximize<const N: usize>(&mut self, idx: usize, dirty: &mut DirtyRegions<N>) {
        let Some(win) = self.windows[idx].as_mut() else {
            return;
        };
        dirty.add(win.paint_bounds());
        if win.maximized {
            win.rect = win.saved_rect;
            win.maximized = false;
        } else {
            win.saved_rect = win.rect;
            win.rect = Rect::new(
                0,
                PANEL_HEIGHT as i32,
                self.width,
                self.height.saturating_sub(PANEL_HEIGHT),
            );
            win.maximized = true;
        }
        dirty.add(win.paint_bounds());
        self.drag = None;
    }

    fn add_window(&mut self, win: Window) {
        if self.window_count >= MAX_WINDOWS {
            return;
        }
        let idx = self.window_count;
        self.windows[idx] = Some(win);
        self.z_order[idx] = idx;
        self.window_count += 1;
        if win.visible {
            self.focused = Some(idx);
        }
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

    fn text_line_height(&self) -> u32 {
        match self.font_kind {
            FontKind::Small8x8 => 12,
            FontKind::Tall8x16 => 18,
        }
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
            match drag.kind {
                DragKind::Move { offset_x, offset_y } => {
                    if win.maximized {
                        return;
                    }
                    let max_x = self.width as i32 - 48;
                    let min_x = 48 - win.rect.width as i32;
                    let max_y = self.height as i32 - TITLE_BAR_HEIGHT as i32;
                    let new_x = clamped_x.saturating_sub(offset_x).clamp(min_x, max_x);
                    let new_y = clamped_y
                        .saturating_sub(offset_y)
                        .clamp(PANEL_HEIGHT as i32, max_y);
                    if new_x != win.rect.x || new_y != win.rect.y {
                        dirty.add(win.paint_bounds());
                        win.rect.x = new_x;
                        win.rect.y = new_y;
                        dirty.add(win.paint_bounds());
                    }
                }
                DragKind::Resize {
                    start_x,
                    start_y,
                    start_w,
                    start_h,
                } => {
                    let dx = clamped_x.saturating_sub(start_x);
                    let dy = clamped_y.saturating_sub(start_y);
                    let max_w = (self.width as i32 - win.rect.x).max(win.min_width as i32) as u32;
                    let max_h = (self.height as i32 - win.rect.y).max(win.min_height as i32) as u32;
                    let new_w = (start_w as i32 + dx).clamp(win.min_width as i32, max_w as i32) as u32;
                    let new_h = (start_h as i32 + dy).clamp(win.min_height as i32, max_h as i32) as u32;
                    if new_w != win.rect.width || new_h != win.rect.height {
                        dirty.add(win.paint_bounds());
                        win.rect.width = new_w;
                        win.rect.height = new_h;
                        dirty.add(win.paint_bounds());
                    }
                }
            }
        }
    }

    fn on_left_down<const N: usize>(
        &mut self,
        x: i32,
        y: i32,
        dirty: &mut DirtyRegions<N>,
        fs: &dyn FsProvider,
        procs: &dyn ProcProvider,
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
            let (hit, origin, kind, bounds, content, maximized) = match self.windows[idx].as_ref() {
                Some(win) => (
                    win.hit_test(x, y),
                    win.rect,
                    win.kind,
                    win.paint_bounds(),
                    win.content_rect(),
                    win.maximized,
                ),
                None => continue,
            };
            match hit {
                WindowHit::None => {}
                WindowHit::CloseButton | WindowHit::MinimizeButton => {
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
                WindowHit::MaximizeButton => {
                    self.bring_to_front(idx, dirty);
                    self.toggle_maximize(idx, dirty);
                    return DesktopAction::None;
                }
                WindowHit::ResizeGrip => {
                    self.bring_to_front(idx, dirty);
                    self.drag = Some(DragState {
                        win_idx: idx,
                        kind: DragKind::Resize {
                            start_x: x,
                            start_y: y,
                            start_w: origin.width,
                            start_h: origin.height,
                        },
                    });
                    return DesktopAction::None;
                }
                WindowHit::TitleBar => {
                    self.bring_to_front(idx, dirty);
                    let is_dbl = if let Some(prev) = self.last_click {
                        prev.win_idx == idx
                            && self.now_ms.saturating_sub(prev.time_ms) <= DOUBLE_CLICK_MS
                            && (x - prev.x).abs() <= DOUBLE_CLICK_DIST
                            && (y - prev.y).abs() <= DOUBLE_CLICK_DIST
                    } else {
                        false
                    };
                    if is_dbl {
                        self.last_click = None;
                        self.toggle_maximize(idx, dirty);
                        return DesktopAction::None;
                    }
                    self.last_click = Some(LastClick {
                        win_idx: idx,
                        time_ms: self.now_ms,
                        x,
                        y,
                    });
                    if !maximized {
                        self.drag = Some(DragState {
                            win_idx: idx,
                            kind: DragKind::Move {
                                offset_x: x.saturating_sub(origin.x),
                                offset_y: y.saturating_sub(origin.y),
                            },
                        });
                    }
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
                                self.toggle_grid(dirty);
                                self.save_settings(fs);
                                self.files.refresh(fs);
                                self.invalidate_window_kind(WindowKind::Files, dirty);
                            }
                        }
                        WindowKind::Files => {
                            self.on_files_click(content, x, y, dirty, fs);
                        }
                        WindowKind::Settings => {
                            self.on_settings_click(content, x, y, dirty, fs);
                        }
                        WindowKind::Notes => {
                            self.on_notes_click(content, x, y, dirty, fs);
                        }
                        WindowKind::Tasks => {
                            self.on_tasks_click(content, x, y, dirty, procs);
                        }
                        _ => {}
                    }
                    return DesktopAction::None;
                }
            }
        }
        DesktopAction::None
    }

    fn on_settings_click<const N: usize>(
        &mut self,
        content: Rect,
        x: i32,
        y: i32,
        dirty: &mut DirtyRegions<N>,
        fs: &dyn FsProvider,
    ) {
        let dark = settings_theme_btn(content, 0);
        let ocean = settings_theme_btn(content, 1);
        let light = settings_theme_btn(content, 2);
        let f16 = settings_font_btn(content, 0);
        let f8 = settings_font_btn(content, 1);
        let grid = settings_grid_btn(content);

        let mut changed = false;
        if dark.contains(x, y) {
            self.set_theme(ThemeKind::PulseDark, dirty);
            changed = true;
        } else if ocean.contains(x, y) {
            self.set_theme(ThemeKind::OceanDark, dirty);
            changed = true;
        } else if light.contains(x, y) {
            self.set_theme(ThemeKind::PulseLight, dirty);
            changed = true;
        } else if f16.contains(x, y) {
            self.set_font(FontKind::Tall8x16, dirty);
            changed = true;
        } else if f8.contains(x, y) {
            self.set_font(FontKind::Small8x8, dirty);
            changed = true;
        } else if grid.contains(x, y) {
            self.toggle_grid(dirty);
            changed = true;
        }
        if changed {
            self.save_settings(fs);
            self.files.refresh(fs);
            self.invalidate_window_kind(WindowKind::Files, dirty);
        }
    }

    fn on_notes_click<const N: usize>(
        &mut self,
        content: Rect,
        x: i32,
        y: i32,
        dirty: &mut DirtyRegions<N>,
        fs: &dyn FsProvider,
    ) {
        if notes_save_btn(content).contains(x, y) {
            let mut buf = [0u8; 1024];
            let len = self.notes.export_bytes(&mut buf);
            if fs.write_file(NOTES_SAVE_PATH, &buf[..len]) {
                self.notes.status.set_str("saved notes/scratch.txt");
                self.files.refresh(fs);
                self.invalidate_window_kind(WindowKind::Files, dirty);
            } else {
                self.notes.status.set_str("save failed (read-only)");
            }
            dirty.add(content);
        } else if notes_clear_btn(content).contains(x, y) {
            self.notes.clear();
            self.notes.status.set_str("cleared");
            dirty.add(content);
        } else if notes_load_btn(content).contains(x, y) {
            let mut buf = [0u8; 1024];
            let got = fs.read_file(NOTES_SAVE_PATH, &mut buf);
            if got > 0 {
                self.notes.load_bytes(&buf[..got]);
                self.notes.status.set_str("loaded notes/scratch.txt");
            } else {
                let got2 = fs.read_file("notes/roadmap.txt", &mut buf);
                if got2 > 0 {
                    self.notes.load_bytes(&buf[..got2]);
                    self.notes.status.set_str("loaded notes/roadmap.txt");
                }
            }
            dirty.add(content);
        }
    }

    fn spawn_and_log<const N: usize>(
        &mut self,
        app: &str,
        procs: &dyn ProcProvider,
        dirty: &mut DirtyRegions<N>,
    ) {
        let mut msg = StackBuf::<TERM_LINE_LEN>::new();
        if app == "shm_client" {
            match procs.launch_shm_client() {
                Some((pid, shm_id)) => {
                    self.tasks.shm_client_pid = pid;
                    self.tasks.shm_id = shm_id;
                    self.tasks.shm_seq = 0;
                    self.tasks.shm_active = false;
                    let _ = write!(msg, "spawned shm_client (pid={pid}, shm={shm_id})");
                    self.terminal.push_raw(msg);
                    self.refresh_procs(procs, dirty);
                }
                None => {
                    self.terminal.push_line("spawn failed: shm_client");
                }
            }
            self.invalidate_window_kind(WindowKind::Terminal, dirty);
            self.invalidate_window_kind(WindowKind::Tasks, dirty);
            return;
        }
        match procs.spawn(app) {
            Some(pid) => {
                let _ = write!(msg, "spawned {app} (pid={pid})");
                self.terminal.push_raw(msg);
                self.refresh_procs(procs, dirty);
            }
            None => {
                let _ = write!(msg, "spawn failed: {app}");
                self.terminal.push_raw(msg);
            }
        }
        self.invalidate_window_kind(WindowKind::Terminal, dirty);
        self.invalidate_window_kind(WindowKind::Tasks, dirty);
    }

    fn kill_and_log<const N: usize>(
        &mut self,
        pid: u64,
        procs: &dyn ProcProvider,
        dirty: &mut DirtyRegions<N>,
    ) {
        let mut msg = StackBuf::<TERM_LINE_LEN>::new();
        if pid == 0 || pid == self.tasks.self_pid {
            let _ = write!(msg, "refused to kill pid={pid}");
        } else if procs.kill(pid) {
            let _ = write!(msg, "sent kill to pid={pid}");
            self.refresh_procs(procs, dirty);
        } else {
            let _ = write!(msg, "kill failed: pid={pid}");
        }
        self.terminal.push_raw(msg);
        self.invalidate_window_kind(WindowKind::Terminal, dirty);
        self.invalidate_window_kind(WindowKind::Tasks, dirty);
    }

    fn on_tasks_click<const N: usize>(
        &mut self,
        content: Rect,
        x: i32,
        y: i32,
        dirty: &mut DirtyRegions<N>,
        procs: &dyn ProcProvider,
    ) {
        if tasks_refresh_btn(content).contains(x, y) {
            self.refresh_procs(procs, dirty);
            dirty.add(content);
            return;
        }
        if tasks_hello_btn(content).contains(x, y) {
            self.spawn_and_log("hello", procs, dirty);
            return;
        }
        if tasks_bench_btn(content).contains(x, y) {
            self.spawn_and_log("bench", procs, dirty);
            return;
        }
        if tasks_crash_btn(content).contains(x, y) {
            self.spawn_and_log("crash_test", procs, dirty);
            return;
        }
        if tasks_shm_btn(content).contains(x, y) {
            self.spawn_and_log("shm_client", procs, dirty);
            return;
        }

        let list_y = content.y + FILE_HEADER_HEIGHT as i32 + PROC_COL_HEADER_H as i32;
        let exits_h = tasks_exits_height(content);
        let list_h = content
            .height
            .saturating_sub(FILE_HEADER_HEIGHT + PROC_COL_HEADER_H + exits_h);
        let visible = (list_h / PROC_ROW_HEIGHT) as usize;
        let end = (self.tasks.scroll + visible).min(self.tasks.proc_count);
        for (row, idx) in (self.tasks.scroll..end).enumerate() {
            let ry = list_y + row as i32 * PROC_ROW_HEIGHT as i32;
            let p = self.tasks.procs[idx];
            if p.pid != self.tasks.self_pid
                && p.state != ProcState::Zombie
                && tasks_kill_btn(content, ry).contains(x, y)
            {
                self.kill_and_log(p.pid, procs, dirty);
                return;
            }
        }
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
            if files_del_btn(content).contains(x, y) {
                let mut target = StackBuf::<PATH_BUF_LEN>::new();
                target.set_str(self.files.view_name.as_str());
                let ok = fs.remove_file(target.as_str());
                let mut msg = StackBuf::<TERM_LINE_LEN>::new();
                if ok {
                    let _ = write!(msg, "removed {}", target.as_str());
                    self.files.viewing = false;
                    self.files.refresh(fs);
                } else {
                    let _ = write!(msg, "remove failed: {}", target.as_str());
                }
                self.terminal.push_raw(msg);
                self.invalidate_window_kind(WindowKind::Terminal, dirty);
                dirty.add(content);
            }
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
            let lh = self.text_line_height();
            match kind {
                WindowKind::Files => {
                    let body_h = content.height.saturating_sub(FILE_HEADER_HEIGHT);
                    if self.files.viewing {
                        let visible = (body_h / lh) as usize;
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
                    let input_area = lh + 12;
                    let visible = (content.height.saturating_sub(input_area) / lh) as usize;
                    let max_scroll = self.terminal.line_count.saturating_sub(visible);
                    if delta > 0 {
                        self.terminal.scroll = (self.terminal.scroll + 2).min(max_scroll);
                    } else {
                        self.terminal.scroll = self.terminal.scroll.saturating_sub(2);
                    }
                    dirty.add(content);
                }
                WindowKind::Tasks => {
                    let exits_h = tasks_exits_height(content);
                    let list_h = content
                        .height
                        .saturating_sub(FILE_HEADER_HEIGHT + PROC_COL_HEADER_H + exits_h);
                    let visible = (list_h / PROC_ROW_HEIGHT) as usize;
                    let max_scroll = self.tasks.proc_count.saturating_sub(visible);
                    if delta > 0 {
                        self.tasks.scroll = self.tasks.scroll.saturating_sub(1);
                    } else {
                        self.tasks.scroll = (self.tasks.scroll + 1).min(max_scroll);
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
        mods: Modifiers,
        dirty: &mut DirtyRegions<N>,
        fs: &dyn FsProvider,
        procs: &dyn ProcProvider,
    ) -> DesktopAction {
        match code {
            KeyCode::Escape => return DesktopAction::Quit,
            KeyCode::F1 => self.open_window_index(0, dirty),
            KeyCode::F2 => self.open_window_index(1, dirty),
            KeyCode::F3 => self.open_window_index(2, dirty),
            KeyCode::F4 => self.open_window_index(3, dirty),
            KeyCode::Tab => {
                if self.focused_kind() == Some(WindowKind::Terminal) && self.terminal.input.len > 0 {
                    self.complete_terminal_input(fs);
                    self.invalidate_window_kind(WindowKind::Terminal, dirty);
                } else {
                    self.cycle_focus(dirty);
                }
            }
            _ => {
                if self.focused_kind() == Some(WindowKind::Terminal) {
                    let action = self.on_terminal_key(code, scalar, mods, dirty, fs, procs);
                    self.record_last_key(code, scalar, dirty);
                    return action;
                }
                if self.focused_kind() == Some(WindowKind::Notes) {
                    self.on_notes_key(code, scalar, dirty);
                    self.record_last_key(code, scalar, dirty);
                    return DesktopAction::None;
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

    fn complete_terminal_input(&mut self, fs: &dyn FsProvider) {
        let cur = self.terminal.input.as_str();
        if cur.contains(' ') {
            let Some(space_pos) = cur.rfind(' ') else {
                return;
            };
            let prefix = &cur[space_pos + 1..];
            let mut entries = [FsDirEntry::empty(); MAX_DIR_ENTRIES];
            let count = fs.list_dir("", &mut entries);
            for entry in &entries[..count] {
                let name = entry.name_str();
                if name.starts_with(prefix) {
                    let mut out = StackBuf::<TERM_INPUT_LEN>::new();
                    let _ = write!(out, "{}{}", &cur[..space_pos + 1], name);
                    if entry.is_dir() {
                        out.push_ascii(b'/');
                    }
                    self.terminal.input = out;
                    self.terminal.cursor = self.terminal.input.len;
                    return;
                }
            }
            return;
        }
        for cmd in BUILTIN_CMDS {
            if cmd.starts_with(cur) {
                self.terminal.input.set_str(cmd);
                self.terminal.cursor = self.terminal.input.len;
                return;
            }
        }
    }

    fn on_terminal_key<const N: usize>(
        &mut self,
        code: KeyCode,
        scalar: u32,
        mods: Modifiers,
        dirty: &mut DirtyRegions<N>,
        fs: &dyn FsProvider,
        procs: &dyn ProcProvider,
    ) -> DesktopAction {
        let mut action = DesktopAction::None;
        if mods.contains(Modifiers::CTRL)
            && code == KeyCode::Char
            && (scalar == 'l' as u32 || scalar == 'L' as u32)
        {
            self.terminal.clear();
            self.invalidate_window_kind(WindowKind::Terminal, dirty);
            return DesktopAction::None;
        }

        match code {
            KeyCode::Backspace => {
                if self.terminal.cursor > 0 {
                    let pos = self.terminal.cursor - 1;
                    if self.terminal.input.remove_at(pos) {
                        self.terminal.cursor = pos;
                    }
                }
            }
            KeyCode::Delete => {
                let _ = self.terminal.input.remove_at(self.terminal.cursor);
            }
            KeyCode::Left => {
                self.terminal.cursor = self.terminal.cursor.saturating_sub(1);
            }
            KeyCode::Right => {
                self.terminal.cursor = (self.terminal.cursor + 1).min(self.terminal.input.len);
            }
            KeyCode::Home => {
                self.terminal.cursor = 0;
            }
            KeyCode::End => {
                self.terminal.cursor = self.terminal.input.len;
            }
            KeyCode::Up => {
                self.terminal.history_up();
            }
            KeyCode::Down => {
                self.terminal.history_down();
            }
            KeyCode::Enter => {
                let cmd_buf = self.terminal.input;
                self.terminal.input.clear();
                self.terminal.cursor = 0;
                self.terminal.push_history(cmd_buf);
                let mut echo = StackBuf::<TERM_LINE_LEN>::new();
                let _ = write!(echo, "> {}", cmd_buf.as_str());
                self.terminal.push_raw(echo);
                action = self.exec_terminal_cmd(cmd_buf.as_str(), dirty, fs, procs);
            }
            KeyCode::Space => {
                if self.terminal.input.insert_ascii(self.terminal.cursor, b' ') {
                    self.terminal.cursor += 1;
                }
            }
            KeyCode::Char => {
                if matches!(scalar, 0x20..=0x7E)
                    && self
                        .terminal
                        .input
                        .insert_ascii(self.terminal.cursor, scalar as u8)
                {
                    self.terminal.cursor += 1;
                }
            }
            _ => {}
        }
        self.invalidate_window_kind(WindowKind::Terminal, dirty);
        action
    }

    fn on_notes_key<const N: usize>(
        &mut self,
        code: KeyCode,
        scalar: u32,
        dirty: &mut DirtyRegions<N>,
    ) {
        match code {
            KeyCode::Backspace => {
                if self.notes.col > 0 {
                    let pos = self.notes.col - 1;
                    if self.notes.lines[self.notes.row].remove_at(pos) {
                        self.notes.col = pos;
                    }
                } else if self.notes.row > 0 {
                    self.notes.row -= 1;
                    self.notes.col = self.notes.lines[self.notes.row].len;
                }
            }
            KeyCode::Enter => {
                if self.notes.row + 1 < NOTES_LINES {
                    self.notes.row += 1;
                    self.notes.col = self.notes.lines[self.notes.row].len;
                }
            }
            KeyCode::Left => {
                self.notes.col = self.notes.col.saturating_sub(1);
            }
            KeyCode::Right => {
                let max = self.notes.lines[self.notes.row].len;
                self.notes.col = (self.notes.col + 1).min(max);
            }
            KeyCode::Up => {
                if self.notes.row > 0 {
                    self.notes.row -= 1;
                    self.notes.col = self.notes.col.min(self.notes.lines[self.notes.row].len);
                }
            }
            KeyCode::Down => {
                if self.notes.row + 1 < NOTES_LINES {
                    self.notes.row += 1;
                    self.notes.col = self.notes.col.min(self.notes.lines[self.notes.row].len);
                }
            }
            KeyCode::Space => {
                if self.notes.lines[self.notes.row].insert_ascii(self.notes.col, b' ') {
                    self.notes.col += 1;
                }
            }
            KeyCode::Char => {
                if matches!(scalar, 0x20..=0x7E)
                    && self.notes.lines[self.notes.row].insert_ascii(self.notes.col, scalar as u8)
                {
                    self.notes.col += 1;
                }
            }
            _ => {}
        }
        self.invalidate_window_kind(WindowKind::Notes, dirty);
    }

    fn exec_terminal_cmd<const N: usize>(
        &mut self,
        raw: &str,
        dirty: &mut DirtyRegions<N>,
        fs: &dyn FsProvider,
        procs: &dyn ProcProvider,
    ) -> DesktopAction {
        let cmd = raw.trim();
        if cmd.is_empty() {
            return DesktopAction::None;
        }
        if cmd == "help" {
            self.terminal.push_line("help ls cat write rm clear ticks date");
            self.terminal.push_line("ps run <app> spawn <app> kill <pid> tasks");
            self.terminal.push_line("hello crash_test bench bench_fb grid uname");
            self.terminal.push_line("theme font settings notes poweroff exit");
        } else if cmd == "bench_fb" {
            return DesktopAction::BenchFb;
        } else if let Some(rest) = cmd.strip_prefix("write ") {
            let trimmed = rest.trim_start();
            if let Some(sp) = trimmed.find(' ') {
                let path = trimmed[..sp].trim();
                let text = &trimmed[sp + 1..];
                let mut data = StackBuf::<256>::new();
                let _ = writeln!(data, "{text}");
                let mut msg = StackBuf::<TERM_LINE_LEN>::new();
                if !path.is_empty() && fs.write_file(path, &data.data[..data.len]) {
                    let _ = write!(msg, "wrote {} ({} B)", path, data.len);
                    self.files.refresh(fs);
                    self.invalidate_window_kind(WindowKind::Files, dirty);
                } else {
                    let _ = write!(msg, "write failed: {path}");
                }
                self.terminal.push_raw(msg);
            } else {
                self.terminal.push_line("usage: write <file> <text>");
            }
        } else if let Some(arg) = cmd.strip_prefix("rm ") {
            let path = arg.trim();
            let mut msg = StackBuf::<TERM_LINE_LEN>::new();
            if !path.is_empty() && fs.remove_file(path) {
                let _ = write!(msg, "removed {path}");
                self.files.refresh(fs);
                self.invalidate_window_kind(WindowKind::Files, dirty);
            } else {
                let _ = write!(msg, "rm failed: {path}");
            }
            self.terminal.push_raw(msg);
        } else if cmd == "clear" {
            self.terminal.clear();
        } else if cmd == "uname" || cmd == "about" {
            self.terminal.push_line("PulseOS v0.5.0 (x86_64 no_std)");
            self.terminal.push_line("Kernel: ferrum-kernel v0.4.0");
            self.terminal.push_line(self.mode.label());
        } else if cmd == "date" {
            match procs.wallclock() {
                Some(wc) => {
                    self.clock = Some(wc);
                    let mut line = StackBuf::<TERM_LINE_LEN>::new();
                    let _ = write!(
                        line,
                        "{:04}-{:02}-{:02} {:02}:{:02}:{:02} UTC",
                        wc.year, wc.month, wc.day, wc.hour, wc.minute, wc.second
                    );
                    self.terminal.push_raw(line);
                }
                None => self.terminal.push_line("rtc unavailable"),
            }
        } else if cmd == "ticks" {
            let mut line = StackBuf::<TERM_LINE_LEN>::new();
            let _ = write!(line, "uptime: {}s", self.uptime_secs);
            self.terminal.push_raw(line);
        } else if cmd == "grid" {
            self.toggle_grid(dirty);
            self.save_settings(fs);
            self.files.refresh(fs);
            self.invalidate_window_kind(WindowKind::Files, dirty);
            self.terminal
                .push_line(if self.show_grid { "grid: ON" } else { "grid: OFF" });
        } else if cmd == "settings" {
            self.open_window_index(4, dirty);
        } else if cmd == "notes" {
            self.open_window_index(5, dirty);
        } else if cmd == "tasks" {
            self.refresh_procs(procs, dirty);
            self.open_window_index(6, dirty);
        } else if cmd == "ps" {
            self.refresh_procs(procs, dirty);
            if self.tasks.proc_count == 0 {
                self.terminal.push_line("(no processes)");
            } else {
                self.terminal.push_line("PID  STATE  MEM    CR3        NAME");
                for i in 0..self.tasks.proc_count {
                    let p = self.tasks.procs[i];
                    let mut line = StackBuf::<TERM_LINE_LEN>::new();
                    let _ = write!(
                        line,
                        "{:<4} {:<6} {:<5}K 0x{:08x} {}",
                        p.pid,
                        p.state.label(),
                        p.total_kb(),
                        p.cr3,
                        p.name_str()
                    );
                    self.terminal.push_raw(line);
                }
            }
        } else if cmd == "hello" || cmd == "crash_test" || cmd == "bench" || cmd == "shm_client" {
            self.spawn_and_log(cmd, procs, dirty);
        } else if let Some(app) = cmd.strip_prefix("run ").or_else(|| cmd.strip_prefix("spawn ")) {
            let app = app.trim();
            if app.is_empty() {
                self.terminal.push_line("usage: run <app>");
            } else {
                self.spawn_and_log(app, procs, dirty);
            }
        } else if let Some(arg) = cmd.strip_prefix("kill ") {
            match arg.trim().parse::<u64>() {
                Ok(pid) => self.kill_and_log(pid, procs, dirty),
                Err(_) => self.terminal.push_line("usage: kill <pid>"),
            }
        } else if let Some(arg) = cmd.strip_prefix("theme ") {
            match arg.trim() {
                "dark" => {
                    self.set_theme(ThemeKind::PulseDark, dirty);
                    self.save_settings(fs);
                    self.files.refresh(fs);
                    self.invalidate_window_kind(WindowKind::Files, dirty);
                }
                "ocean" => {
                    self.set_theme(ThemeKind::OceanDark, dirty);
                    self.save_settings(fs);
                    self.files.refresh(fs);
                    self.invalidate_window_kind(WindowKind::Files, dirty);
                }
                "light" => {
                    self.set_theme(ThemeKind::PulseLight, dirty);
                    self.save_settings(fs);
                    self.files.refresh(fs);
                    self.invalidate_window_kind(WindowKind::Files, dirty);
                }
                _ => self.terminal.push_line("usage: theme <dark|ocean|light>"),
            }
        } else if let Some(arg) = cmd.strip_prefix("font ") {
            match arg.trim() {
                "8x16" => {
                    self.set_font(FontKind::Tall8x16, dirty);
                    self.save_settings(fs);
                    self.files.refresh(fs);
                    self.invalidate_window_kind(WindowKind::Files, dirty);
                }
                "8x8" => {
                    self.set_font(FontKind::Small8x8, dirty);
                    self.save_settings(fs);
                    self.files.refresh(fs);
                    self.invalidate_window_kind(WindowKind::Files, dirty);
                }
                _ => self.terminal.push_line("usage: font <8x16|8x8>"),
            }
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

    fn draw_panel(&self, surface: &mut Surface<'_>, _bg_cached: bool) {
        let panel = self.panel_rect();
        surface.fill_rect(panel, self.theme.panel_bg);
        surface.fill_rect(
            Rect::new(0, PANEL_HEIGHT as i32 - 1, self.width, 1),
            self.theme.panel_border,
        );

        surface.fill_rounded_rect(Rect::new(12, 8, 18, 18), 5, self.theme.accent);
        surface.draw_text(38, 8, "PulseOS", self.theme.panel_text, 1);
        surface.draw_text(38, 19, "desktop v0.5", self.theme.panel_muted, 1);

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
                surface.fill_rounded_rect(Rect::new(chip.x + 6, chip.y + 8, 6, 6), 2, dot_color);
                let text_color = if win.visible {
                    self.theme.panel_text
                } else {
                    self.theme.panel_muted
                };
                surface.draw_text(chip.x + 16, chip.y + 7, win.chip_title, text_color, 1);
            }
        }

        let power = self.panel_power_rect();
        surface.fill_rounded_rect(power, 5, Color::rgba(0xEF, 0x44, 0x44, 0x28));
        surface.stroke_rounded_rect(power, 5, self.theme.danger);
        surface.draw_text(power.x + 10, power.y + 7, "Power", self.theme.panel_text, 1);

        let mut right_buf = StackBuf::<32>::new();
        if let Some(wc) = self.clock {
            let _ = write!(
                right_buf,
                "{:02}:{:02}:{:02}  d:{}",
                wc.hour, wc.minute, wc.second, self.last_dirty_count
            );
        } else {
            let mins = self.uptime_secs / 60;
            let secs = self.uptime_secs % 60;
            let _ = write!(right_buf, "up {:02}:{:02}  d:{}", mins, secs, self.last_dirty_count);
        }
        let text_w = right_buf.as_str().len() as i32 * 8;
        surface.draw_text(
            power.x - text_w - 12,
            13,
            right_buf.as_str(),
            self.theme.panel_muted,
            1,
        );
    }

    fn draw_window(
        &self,
        surface: &mut Surface<'_>,
        win: &Window,
        focused: bool,
        clip: Rect,
        bg_cached: bool,
    ) {
        let radius = if win.maximized { 0 } else { WINDOW_RADIUS };
        if !win.maximized {
            surface.fill_rounded_rect(win.shadow_rect(), radius, self.theme.shadow);
        }
        surface.fill_rounded_rect(win.rect, radius, self.theme.win_bg);

        let title_rect = win.title_bar_rect();
        let title_bg = if focused {
            self.theme.title_bg_active
        } else {
            self.theme.title_bg
        };
        if win.maximized {
            surface.fill_rect(
                Rect::new(title_rect.x, title_rect.y, title_rect.width, title_rect.height - 1),
                title_bg,
            );
        } else {
            surface.fill_rounded_rect(
                Rect::new(
                    title_rect.x + 1,
                    title_rect.y + 1,
                    title_rect.width - 2,
                    title_rect.height - 1,
                ),
                radius.saturating_sub(1),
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
        }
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

        let min_rect = win.minimize_button_rect();
        surface.fill_rounded_rect(min_rect, 4, self.theme.button_bg);
        surface.stroke_rounded_rect(min_rect, 4, self.theme.button_border);
        surface.fill_rect(
            Rect::new(min_rect.x + 4, min_rect.y + 11, 8, 2),
            self.theme.title_text,
        );

        let max_rect = win.maximize_button_rect();
        surface.fill_rounded_rect(max_rect, 4, self.theme.button_bg);
        surface.stroke_rounded_rect(max_rect, 4, self.theme.button_border);
        if win.maximized {
            surface.stroke_rect(Rect::new(max_rect.x + 5, max_rect.y + 3, 7, 7), 1, self.theme.title_text);
            surface.stroke_rect(Rect::new(max_rect.x + 3, max_rect.y + 6, 7, 7), 1, self.theme.title_text);
        } else {
            surface.stroke_rect(Rect::new(max_rect.x + 4, max_rect.y + 4, 8, 8), 1, self.theme.title_text);
        }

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
                WindowKind::Settings => self.draw_settings_content(surface, content, bg_cached),
                WindowKind::Notes => self.draw_notes_content(surface, content, focused),
                WindowKind::Tasks => self.draw_tasks_content(surface, content),
            }
            surface.set_clip(clip);
        }

        if !win.maximized {
            let grip = win.resize_grip_rect();
            let gcol = if focused {
                self.theme.accent
            } else {
                self.theme.win_border
            };
            surface.draw_line(grip.x + 3, grip.y + 11, grip.x + 11, grip.y + 3, gcol);
            surface.draw_line(grip.x + 7, grip.y + 11, grip.x + 11, grip.y + 7, gcol);
        }

        let border_color = if focused {
            self.theme.win_border_active
        } else {
            self.theme.win_border
        };
        if win.maximized {
            surface.stroke_rect(win.rect, 1, border_color);
        } else {
            surface.stroke_rounded_rect(win.rect, radius, border_color);
        }
    }

    fn draw_welcome_content(&self, surface: &mut Surface<'_>, content: Rect) {
        let x = content.x + 18;
        let y = content.y + 16;
        surface.draw_text(x, y, "PulseOS v0.5.0", self.theme.panel_text, 2);
        surface.draw_text(
            x,
            y + 26,
            "Multi-process ELF64 & Task Manager.",
            self.theme.panel_muted,
            1,
        );
        surface.draw_text(
            x,
            y + 42,
            "Try: run crash_test in Terminal!",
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

        let info_box = Rect::new(x, y + 128, content.width.saturating_sub(36), 46);
        surface.fill_rounded_rect(info_box, 6, self.theme.inset_bg);
        surface.stroke_rounded_rect(info_box, 6, self.theme.win_border);
        surface.draw_text(
            x + 12,
            y + 140,
            "Kernel: ferrum-kernel v0.4.0",
            self.theme.amber,
            1,
        );
        surface.draw_text(x + 12, y + 155, self.mode.label(), self.theme.panel_muted, 1);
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
        if let Some(wc) = self.clock {
            let _ = write!(
                line,
                "UTC        : {:04}-{:02}-{:02} {:02}:{:02}:{:02}",
                wc.year, wc.month, wc.day, wc.hour, wc.minute, wc.second
            );
        } else {
            let _ = write!(line, "Uptime     : {}s", self.uptime_secs);
        }
        surface.draw_text(x, y, line.as_str(), self.theme.panel_text, 1);
        y += 22;

        let box_rect = Rect::new(x, y, content.width.saturating_sub(36), 44);
        surface.fill_rounded_rect(box_rect, 6, self.theme.inset_bg);
        surface.stroke_rounded_rect(box_rect, 6, self.theme.win_border);
        let mut tline = StackBuf::<40>::new();
        let _ = write!(
            tline,
            "Theme: {}   Font: {}",
            self.theme_kind.label(),
            self.font_kind.label()
        );
        surface.draw_text(x + 12, y + 10, tline.as_str(), self.theme.mint, 1);
        surface.draw_text(
            x + 12,
            y + 25,
            "PAT WC fb + SYS_MMAP + initrd",
            self.theme.panel_muted,
            1,
        );
    }

    fn draw_files_content(&self, surface: &mut Surface<'_>, content: Rect) {
        let header = Rect::new(content.x, content.y, content.width, FILE_HEADER_HEIGHT);
        surface.fill_rect(header, self.theme.win_header_bg);
        surface.fill_rect(
            Rect::new(content.x, content.y + FILE_HEADER_HEIGHT as i32 - 1, content.width, 1),
            self.theme.win_border,
        );

        let back = files_back_btn(content);
        surface.fill_rounded_rect(back, 4, self.theme.button_bg);
        surface.stroke_rounded_rect(back, 4, self.theme.button_border);
        surface.draw_text(back.x + 10, back.y + 7, "Back", self.theme.panel_text, 1);

        let mut path_x = back.x + back.width as i32 + 12;
        if self.files.viewing {
            let del = files_del_btn(content);
            surface.fill_rounded_rect(del, 4, Color::rgba(0xEF, 0x44, 0x44, 0x26));
            surface.stroke_rounded_rect(del, 4, self.theme.danger);
            surface.draw_text(del.x + 10, del.y + 7, "Del", self.theme.danger, 1);
            path_x = del.x + del.width as i32 + 12;
        }

        let mut path_buf = StackBuf::<80>::new();
        if self.files.viewing {
            let _ = write!(path_buf, "/{}", self.files.view_name.as_str());
        } else {
            let _ = write!(path_buf, "/{}", self.files.cwd.as_str());
        }
        surface.draw_text(path_x, content.y + 12, path_buf.as_str(), self.theme.cyan, 1);

        let body_y = content.y + FILE_HEADER_HEIGHT as i32;
        let body_h = content.height.saturating_sub(FILE_HEADER_HEIGHT);

        if self.files.viewing {
            let lh = self.text_line_height();
            let mut y = body_y + 8;
            let max_y = body_y + body_h as i32 - lh as i32;
            let mut line_idx = 0usize;
            let text = &self.files.view_buf[..self.files.view_len];
            if text.is_empty() {
                surface.draw_text_font(
                    content.x + 12,
                    y,
                    "(empty or binary file)",
                    self.theme.panel_muted,
                    self.font_kind,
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
                        surface.draw_text_font(
                            content.x + 12,
                            y,
                            cur.as_str(),
                            self.theme.panel_text,
                            self.font_kind,
                            1,
                        );
                        y += lh as i32;
                    }
                    cur.clear();
                    line_idx += 1;
                } else {
                    let safe = if matches!(b, 0x20..=0x7E) { b } else { b'.' };
                    cur.push_ascii(safe);
                }
            }
            if cur.len > 0 && line_idx >= self.files.view_scroll && y <= max_y {
                surface.draw_text_font(
                    content.x + 12,
                    y,
                    cur.as_str(),
                    self.theme.panel_text,
                    self.font_kind,
                    1,
                );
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
                    self.theme.row_alt,
                );
            }
            let badge_color = if entry.is_dir() {
                self.theme.amber
            } else {
                self.theme.mint
            };
            let badge = if entry.is_dir() { "DIR " } else { "FILE" };
            surface.draw_text(content.x + 12, ry + 6, badge, badge_color, 1);
            surface.draw_text(content.x + 54, ry + 6, entry.name_str(), self.theme.panel_text, 1);
            if !entry.is_dir() {
                let mut sz = StackBuf::<20>::new();
                let _ = write!(sz, "{} B", entry.size);
                let sz_w = sz.as_str().len() as i32 * 8;
                surface.draw_text(
                    content.x + content.width as i32 - sz_w - 14,
                    ry + 6,
                    sz.as_str(),
                    self.theme.panel_muted,
                    1,
                );
            }
        }
    }

    fn draw_terminal_content(&self, surface: &mut Surface<'_>, content: Rect, focused: bool) {
        surface.fill_rect(content, self.theme.term_bg);
        let lh = self.text_line_height();
        let input_bar_h = lh + 10;
        let input_y = content.y + content.height as i32 - input_bar_h as i32;
        surface.fill_rect(
            Rect::new(content.x, input_y - 2, content.width, 1),
            self.theme.win_border,
        );

        let body_h = (input_y - 6 - content.y).max(0) as u32;
        let visible = (body_h / lh) as usize;
        let end = self.terminal.line_count.saturating_sub(self.terminal.scroll);
        let start = end.saturating_sub(visible);

        let mut y = content.y + 6;
        for idx in start..end {
            let line = self.terminal.lines[idx].as_str();
            let color = if line.starts_with("> ") {
                self.theme.cyan
            } else {
                self.theme.term_text
            };
            surface.draw_text_font(content.x + 12, y, line, color, self.font_kind, 1);
            y += lh as i32;
        }

        let mut prompt = StackBuf::<{ TERM_INPUT_LEN + 4 }>::new();
        let _ = write!(prompt, "> {}", self.terminal.input.as_str());
        let text_y = input_y + 4;
        surface.draw_text_font(
            content.x + 12,
            text_y,
            prompt.as_str(),
            self.theme.mint,
            self.font_kind,
            1,
        );
        if focused {
            let cursor_x = content.x + 12 + ((2 + self.terminal.cursor) as i32 * 8);
            let cursor_y = text_y + self.font_kind.glyph_height() as i32 - 2;
            surface.fill_rect(Rect::new(cursor_x, cursor_y, 8, 2), self.theme.mint);
        }
    }

    fn draw_settings_content(&self, surface: &mut Surface<'_>, content: Rect, bg_cached: bool) {
        let x = content.x + 18;
        surface.draw_text(x, content.y + 18, "THEME", self.theme.amber, 1);
        let kinds = [ThemeKind::PulseDark, ThemeKind::OceanDark, ThemeKind::PulseLight];
        for (i, kind) in kinds.iter().enumerate() {
            let btn = settings_theme_btn(content, i);
            let active = self.theme_kind == *kind;
            surface.fill_rounded_rect(
                btn,
                5,
                if active {
                    self.theme.accent
                } else {
                    self.theme.button_bg
                },
            );
            surface.stroke_rounded_rect(
                btn,
                5,
                if active {
                    self.theme.accent
                } else {
                    self.theme.button_border
                },
            );
            let col = if active {
                Color::WHITE
            } else {
                self.theme.panel_text
            };
            surface.draw_text(btn.x + 18, btn.y + 9, kind.label(), col, 1);
        }

        surface.draw_text(x, content.y + 84, "FONT", self.theme.amber, 1);
        let fonts = [FontKind::Tall8x16, FontKind::Small8x8];
        for (i, fk) in fonts.iter().enumerate() {
            let btn = settings_font_btn(content, i);
            let active = self.font_kind == *fk;
            surface.fill_rounded_rect(
                btn,
                5,
                if active {
                    self.theme.accent
                } else {
                    self.theme.button_bg
                },
            );
            surface.stroke_rounded_rect(
                btn,
                5,
                if active {
                    self.theme.accent
                } else {
                    self.theme.button_border
                },
            );
            let col = if active {
                Color::WHITE
            } else {
                self.theme.panel_text
            };
            surface.draw_text(btn.x + 22, btn.y + 9, fk.label(), col, 1);
        }

        let grid_btn = settings_grid_btn(content);
        surface.fill_rounded_rect(grid_btn, 5, self.theme.button_bg);
        surface.stroke_rounded_rect(grid_btn, 5, self.theme.button_border);
        surface.draw_text(
            grid_btn.x + 14,
            grid_btn.y + 9,
            if self.show_grid { "Grid: ON" } else { "Grid: OFF" },
            if self.show_grid {
                self.theme.mint
            } else {
                self.theme.panel_muted
            },
            1,
        );

        let info = Rect::new(x, content.y + 156, content.width.saturating_sub(36), 44);
        surface.fill_rounded_rect(info, 6, self.theme.inset_bg);
        surface.stroke_rounded_rect(info, 6, self.theme.win_border);
        surface.draw_text(
            x + 12,
            content.y + 167,
            if bg_cached {
                "Wallpaper cache: active (mmap)"
            } else {
                "Wallpaper cache: direct"
            },
            self.theme.cyan,
            1,
        );
        surface.draw_text(
            x + 12,
            content.y + 182,
            "PulseOS v0.5.0 / ferrum v0.4.0",
            self.theme.panel_muted,
            1,
        );
    }

    fn draw_notes_content(&self, surface: &mut Surface<'_>, content: Rect, focused: bool) {
        let header = Rect::new(content.x, content.y, content.width, FILE_HEADER_HEIGHT);
        surface.fill_rect(header, self.theme.win_header_bg);
        surface.fill_rect(
            Rect::new(content.x, content.y + FILE_HEADER_HEIGHT as i32 - 1, content.width, 1),
            self.theme.win_border,
        );

        let save = notes_save_btn(content);
        surface.fill_rounded_rect(save, 4, self.theme.accent);
        surface.stroke_rounded_rect(save, 4, self.theme.accent);
        surface.draw_text(save.x + 10, save.y + 7, "Save", Color::WHITE, 1);

        let clear = notes_clear_btn(content);
        surface.fill_rounded_rect(clear, 4, self.theme.button_bg);
        surface.stroke_rounded_rect(clear, 4, self.theme.button_border);
        surface.draw_text(clear.x + 10, clear.y + 7, "Clear", self.theme.panel_text, 1);

        let load = notes_load_btn(content);
        surface.fill_rounded_rect(load, 4, self.theme.button_bg);
        surface.stroke_rounded_rect(load, 4, self.theme.button_border);
        surface.draw_text(load.x + 10, load.y + 7, "Load", self.theme.panel_text, 1);

        surface.draw_text(
            load.x + load.width as i32 + 12,
            content.y + 12,
            self.notes.status.as_str(),
            self.theme.panel_muted,
            1,
        );

        let lh = self.text_line_height();
        let body_y = content.y + FILE_HEADER_HEIGHT as i32 + 8;
        let max_y = content.y + content.height as i32 - lh as i32;
        let mut r = 0usize;
        while r < NOTES_LINES {
            let y = body_y + r as i32 * lh as i32;
            if y > max_y {
                break;
            }
            surface.draw_text_font(
                content.x + 12,
                y,
                self.notes.lines[r].as_str(),
                self.theme.panel_text,
                self.font_kind,
                1,
            );
            if focused && r == self.notes.row {
                let cx = content.x + 12 + self.notes.col as i32 * 8;
                surface.fill_rect(
                    Rect::new(cx, y, 2, self.font_kind.glyph_height()),
                    self.theme.accent,
                );
            }
            r += 1;
        }
    }

    fn draw_tasks_content(&self, surface: &mut Surface<'_>, content: Rect) {
        let header = Rect::new(content.x, content.y, content.width, FILE_HEADER_HEIGHT);
        surface.fill_rect(header, self.theme.win_header_bg);
        surface.fill_rect(
            Rect::new(content.x, content.y + FILE_HEADER_HEIGHT as i32 - 1, content.width, 1),
            self.theme.win_border,
        );

        let ref_btn = tasks_refresh_btn(content);
        surface.fill_rounded_rect(ref_btn, 4, self.theme.button_bg);
        surface.stroke_rounded_rect(ref_btn, 4, self.theme.button_border);
        surface.draw_text(ref_btn.x + 8, ref_btn.y + 7, "Ref", self.theme.panel_text, 1);

        let hello_btn = tasks_hello_btn(content);
        surface.fill_rounded_rect(hello_btn, 4, self.theme.button_bg);
        surface.stroke_rounded_rect(hello_btn, 4, self.theme.mint);
        surface.draw_text(hello_btn.x + 8, hello_btn.y + 7, "Hello", self.theme.mint, 1);

        let bench_btn = tasks_bench_btn(content);
        surface.fill_rounded_rect(bench_btn, 4, self.theme.button_bg);
        surface.stroke_rounded_rect(bench_btn, 4, self.theme.cyan);
        surface.draw_text(bench_btn.x + 8, bench_btn.y + 7, "Bench", self.theme.cyan, 1);

        let crash_btn = tasks_crash_btn(content);
        surface.fill_rounded_rect(crash_btn, 4, Color::rgba(0xEF, 0x44, 0x44, 0x26));
        surface.stroke_rounded_rect(crash_btn, 4, self.theme.danger);
        surface.draw_text(crash_btn.x + 8, crash_btn.y + 7, "Crash", self.theme.danger, 1);

        let shm_btn = tasks_shm_btn(content);
        surface.fill_rounded_rect(shm_btn, 4, self.theme.button_bg);
        surface.stroke_rounded_rect(shm_btn, 4, self.theme.accent);
        surface.draw_text(shm_btn.x + 10, shm_btn.y + 7, "Shm", self.theme.accent, 1);

        let mut summary = StackBuf::<24>::new();
        let _ = write!(summary, "{} proc", self.tasks.proc_count);
        let sw = summary.as_str().len() as i32 * 8;
        surface.draw_text(
            content.x + content.width as i32 - sw - 12,
            content.y + 12,
            summary.as_str(),
            self.theme.panel_muted,
            1,
        );

        let col_y = content.y + FILE_HEADER_HEIGHT as i32;
        surface.fill_rect(
            Rect::new(content.x, col_y, content.width, PROC_COL_HEADER_H),
            self.theme.inset_bg,
        );
        surface.fill_rect(
            Rect::new(content.x, col_y + PROC_COL_HEADER_H as i32 - 1, content.width, 1),
            self.theme.win_border,
        );
        surface.draw_text(
            content.x + 12,
            col_y + 6,
            "PID  NAME         STATE  CR3         MEM",
            self.theme.amber,
            1,
        );

        let exits_h = tasks_exits_height(content);
        let list_y = col_y + PROC_COL_HEADER_H as i32;
        let list_h = content
            .height
            .saturating_sub(FILE_HEADER_HEIGHT + PROC_COL_HEADER_H + exits_h);
        let visible = (list_h / PROC_ROW_HEIGHT) as usize;
        let end = (self.tasks.scroll + visible).min(self.tasks.proc_count);

        if self.tasks.proc_count == 0 {
            surface.draw_text(
                content.x + 14,
                list_y + 10,
                "(no process data in this mode)",
                self.theme.panel_muted,
                1,
            );
        } else {
            for (row, idx) in (self.tasks.scroll..end).enumerate() {
                let p = self.tasks.procs[idx];
                let ry = list_y + row as i32 * PROC_ROW_HEIGHT as i32;
                if row % 2 == 1 {
                    surface.fill_rect(
                        Rect::new(content.x, ry, content.width, PROC_ROW_HEIGHT),
                        self.theme.row_alt,
                    );
                }

                let mut row_text = StackBuf::<64>::new();
                let _ = write!(
                    row_text,
                    "{:<4} {:<12} {:<6} 0x{:08x} {:>4}K",
                    p.pid,
                    p.name_str(),
                    p.state.label(),
                    p.cr3,
                    p.total_kb()
                );
                let text_col = match p.state {
                    ProcState::Running => self.theme.mint,
                    ProcState::Ready => self.theme.cyan,
                    ProcState::Zombie => self.theme.amber,
                };
                surface.draw_text(content.x + 12, ry + 6, row_text.as_str(), text_col, 1);

                if p.pid == self.tasks.self_pid {
                    surface.draw_text(
                        content.x + content.width as i32 - 48,
                        ry + 6,
                        "self",
                        self.theme.panel_muted,
                        1,
                    );
                } else if p.state != ProcState::Zombie {
                    let kb = tasks_kill_btn(content, ry);
                    surface.fill_rounded_rect(kb, 3, Color::rgba(0xEF, 0x44, 0x44, 0x26));
                    surface.stroke_rounded_rect(kb, 3, self.theme.danger);
                    surface.draw_text(kb.x + 6, kb.y + 4, "Kill", self.theme.panel_text, 1);
                }
            }
        }

        if exits_h > 0 {
            let ex_y = content.y + content.height as i32 - exits_h as i32;
            surface.fill_rect(Rect::new(content.x, ex_y, content.width, exits_h), self.theme.inset_bg);
            surface.fill_rect(Rect::new(content.x, ex_y, content.width, 1), self.theme.win_border);

            let show_shm_panel = content.width >= 440;
            let exits_w = if show_shm_panel {
                content.width.saturating_sub(SHM_CANVAS_W + 28)
            } else {
                content.width
            };

            surface.draw_text(content.x + 12, ex_y + 6, "RECENT EXITS", self.theme.panel_muted, 1);
            if self.tasks.exit_count == 0 {
                surface.draw_text(
                    content.x + 12,
                    ex_y + 22,
                    if exits_w >= 380 {
                        "Launch Hello, Bench, Crash, or Shm."
                    } else {
                        "Launch demo apps above."
                    },
                    self.theme.panel_muted,
                    1,
                );
            } else {
                let max_rows = ((exits_h.saturating_sub(24)) / 14) as usize;
                let show = self.tasks.exit_count.min(max_rows);
                for i in 0..show {
                    let rec = &self.tasks.exits[i];
                    let mut line = StackBuf::<40>::new();
                    let tag = if rec.exit_code == EXIT_CODE_PAGE_FAULT {
                        " #PF"
                    } else if rec.exit_code == EXIT_CODE_KILLED {
                        " kill"
                    } else if rec.exit_code == 0 {
                        " ok"
                    } else {
                        ""
                    };
                    let _ = write!(
                        line,
                        "pid {:<2} {:<10} ={}{}",
                        rec.pid,
                        rec.name.as_str(),
                        rec.exit_code,
                        tag
                    );
                    let col = if rec.exit_code == EXIT_CODE_PAGE_FAULT {
                        self.theme.danger
                    } else if rec.exit_code == EXIT_CODE_KILLED {
                        self.theme.amber
                    } else {
                        self.theme.mint
                    };
                    surface.draw_text(content.x + 12, ex_y + 22 + i as i32 * 14, line.as_str(), col, 1);
                }
            }

            if show_shm_panel {
                let cx = content.x + content.width as i32 - SHM_CANVAS_W as i32 - 12;
                let mut hdr = StackBuf::<28>::new();
                if self.tasks.shm_id > 0 {
                    let _ = write!(hdr, "SHM #{} seq:{}", self.tasks.shm_id, self.tasks.shm_seq);
                } else {
                    let _ = write!(hdr, "IPC / SHM PREVIEW");
                }
                surface.draw_text(cx, ex_y + 6, hdr.as_str(), self.theme.cyan, 1);
                let box_rect = Rect::new(cx, ex_y + 20, SHM_CANVAS_W, SHM_CANVAS_H);
                if self.tasks.shm_active {
                    surface.blit_opaque(
                        box_rect.x,
                        box_rect.y,
                        &self.tasks.shm_pixels,
                        SHM_CANVAS_W,
                        SHM_CANVAS_H,
                        SHM_CANVAS_W as usize,
                    );
                } else {
                    surface.fill_rect(box_rect, self.theme.term_bg);
                    surface.stroke_rect(box_rect, 1, self.theme.win_border);
                    surface.draw_text(cx + 22, ex_y + 48, "Click 'Shm'", self.theme.panel_muted, 1);
                }
                let mut meta = StackBuf::<28>::new();
                let _ = write!(meta, "ipc:{} msg  {}x{}", self.tasks.ipc_msgs, SHM_CANVAS_W, SHM_CANVAS_H);
                surface.draw_text(cx, ex_y + 88, meta.as_str(), self.theme.panel_muted, 1);
            }
        }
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

const fn files_del_btn(content: Rect) -> Rect {
    Rect::new(content.x + 68, content.y + 5, 46, 22)
}

const fn notes_save_btn(content: Rect) -> Rect {
    Rect::new(content.x + 10, content.y + 5, 52, 22)
}

const fn notes_clear_btn(content: Rect) -> Rect {
    Rect::new(content.x + 68, content.y + 5, 60, 22)
}

const fn notes_load_btn(content: Rect) -> Rect {
    Rect::new(content.x + 134, content.y + 5, 52, 22)
}

const fn settings_theme_btn(content: Rect, idx: usize) -> Rect {
    Rect::new(content.x + 18 + idx as i32 * 112, content.y + 38, 100, 26)
}

const fn settings_font_btn(content: Rect, idx: usize) -> Rect {
    Rect::new(content.x + 18 + idx as i32 * 102, content.y + 104, 90, 26)
}

const fn settings_grid_btn(content: Rect) -> Rect {
    Rect::new(content.x + 224, content.y + 104, 114, 26)
}

const fn tasks_refresh_btn(content: Rect) -> Rect {
    Rect::new(content.x + 10, content.y + 5, 42, 22)
}

const fn tasks_hello_btn(content: Rect) -> Rect {
    Rect::new(content.x + 58, content.y + 5, 56, 22)
}

const fn tasks_bench_btn(content: Rect) -> Rect {
    Rect::new(content.x + 120, content.y + 5, 56, 22)
}

const fn tasks_crash_btn(content: Rect) -> Rect {
    Rect::new(content.x + 182, content.y + 5, 56, 22)
}

const fn tasks_shm_btn(content: Rect) -> Rect {
    Rect::new(content.x + 244, content.y + 5, 44, 22)
}

const fn tasks_kill_btn(content: Rect, row_y: i32) -> Rect {
    Rect::new(content.x + content.width as i32 - 54, row_y + 2, 44, 16)
}

const fn tasks_exits_height(content: Rect) -> u32 {
    if content.height >= 200 { 104 } else { 0 }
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

const fn window_opaque_covers(win_rect: Rect, clip: Rect, maximized: bool) -> bool {
    if maximized {
        return rect_contains(win_rect, clip);
    }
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
