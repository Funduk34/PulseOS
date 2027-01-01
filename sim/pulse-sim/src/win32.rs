use std::collections::VecDeque;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};

use pulse_abi::{
    DamageRect, FbInfo, InputEvent, KeyCode, Modifiers, PixelFormat, PointerButtons, WallClock,
};
use pulse_gfx::DisplaySink;

type HWND = *mut c_void;
type HINSTANCE = *mut c_void;
type HDC = *mut c_void;
type HICON = *mut c_void;
type HCURSOR = *mut c_void;
type HBRUSH = *mut c_void;
type HMENU = *mut c_void;
type LRESULT = isize;
type WPARAM = usize;
type LPARAM = isize;
type WNDPROC = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

const WS_OVERLAPPED: u32 = 0x0000_0000;
const WS_CAPTION: u32 = 0x00C0_0000;
const WS_SYSMENU: u32 = 0x0008_0000;
const WS_MINIMIZEBOX: u32 = 0x0002_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_WINDOW_STYLE: u32 = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;

const CW_USEDEFAULT: i32 = -2147483648;
const GWLP_USERDATA: i32 = -21;
const PM_REMOVE: u32 = 0x0001;

const WM_DESTROY: u32 = 0x0002;
const WM_PAINT: u32 = 0x000F;
const WM_CLOSE: u32 = 0x0010;
const WM_QUIT: u32 = 0x0012;
const WM_SETCURSOR: u32 = 0x0020;
const WM_NCCREATE: u32 = 0x0081;
const WM_KEYDOWN: u32 = 0x0100;
const WM_KEYUP: u32 = 0x0101;
const WM_CHAR: u32 = 0x0102;
const WM_SYSKEYDOWN: u32 = 0x0104;
const WM_SYSKEYUP: u32 = 0x0105;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_RBUTTONDOWN: u32 = 0x0204;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_MBUTTONDOWN: u32 = 0x0207;
const WM_MBUTTONUP: u32 = 0x0208;
const WM_MOUSEWHEEL: u32 = 0x020A;

const IDC_ARROW: *const u16 = 32512 as *const u16;
const HTCLIENT: isize = 1;
const BI_RGB: u32 = 0;
const DIB_RGB_COLORS: u32 = 0;

const VK_BACK: usize = 0x08;
const VK_TAB: usize = 0x09;
const VK_RETURN: usize = 0x0D;
const VK_SHIFT: usize = 0x10;
const VK_CONTROL: usize = 0x11;
const VK_MENU: usize = 0x12;
const VK_ESCAPE: usize = 0x1B;
const VK_SPACE: usize = 0x20;
const VK_END: usize = 0x23;
const VK_HOME: usize = 0x24;
const VK_LEFT: usize = 0x25;
const VK_UP: usize = 0x26;
const VK_RIGHT: usize = 0x27;
const VK_DOWN: usize = 0x28;
const VK_DELETE: usize = 0x2E;
const VK_F1: usize = 0x70;
const VK_F2: usize = 0x71;
const VK_F3: usize = 0x72;
const VK_F4: usize = 0x73;

#[repr(C)]
#[derive(Clone, Copy)]
struct POINT {
    x: i32,
    y: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RECT {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct MSG {
    hwnd: HWND,
    message: u32,
    w_param: WPARAM,
    l_param: LPARAM,
    time: u32,
    pt: POINT,
    l_private: u32,
}

#[repr(C)]
struct WNDCLASSEXW {
    cb_size: u32,
    style: u32,
    lpfn_wnd_proc: Option<WNDPROC>,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: HINSTANCE,
    h_icon: HICON,
    h_cursor: HCURSOR,
    hbr_background: HBRUSH,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
    h_icon_sm: HICON,
}

#[repr(C)]
struct CREATESTRUCTW {
    lp_create_params: *mut c_void,
    h_instance: HINSTANCE,
    h_menu: HMENU,
    hwnd_parent: HWND,
    cy: i32,
    cx: i32,
    y: i32,
    x: i32,
    style: i32,
    lpsz_name: *const u16,
    lpsz_class: *const u16,
    dw_ex_style: u32,
}

#[repr(C)]
struct BITMAPINFOHEADER {
    bi_size: u32,
    bi_width: i32,
    bi_height: i32,
    bi_planes: u16,
    bi_bit_count: u16,
    bi_compression: u32,
    bi_size_image: u32,
    bi_x_pels_per_meter: i32,
    bi_y_pels_per_meter: i32,
    bi_clr_used: u32,
    bi_clr_important: u32,
}

#[repr(C)]
struct BITMAPINFO {
    bmi_header: BITMAPINFOHEADER,
    bmi_colors: [u32; 1],
}

#[repr(C)]
struct PAINTSTRUCT {
    hdc: HDC,
    f_erase: i32,
    rc_paint: RECT,
    f_restore: i32,
    f_inc_update: i32,
    rgb_reserved: [u8; 32],
}

#[repr(C)]
struct SYSTEMTIME {
    w_year: u16,
    w_month: u16,
    w_day_of_week: u16,
    w_day: u16,
    w_hour: u16,
    w_minute: u16,
    w_second: u16,
    w_milliseconds: u16,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(module_name: *const u16) -> HINSTANCE;
    fn GetTickCount64() -> u64;
    fn GetSystemTime(system_time: *mut SYSTEMTIME);
    fn Sleep(milliseconds: u32);
}

#[link(name = "user32")]
unsafe extern "system" {
    fn SetProcessDPIAware() -> i32;
    fn RegisterClassExW(wnd_class: *const WNDCLASSEXW) -> u16;
    fn AdjustWindowRectEx(rect: *mut RECT, style: u32, menu: i32, ex_style: u32) -> i32;
    fn CreateWindowExW(
        ex_style: u32,
        class_name: *const u16,
        window_name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: HWND,
        menu: HMENU,
        instance: HINSTANCE,
        param: *mut c_void,
    ) -> HWND;
    fn DestroyWindow(hwnd: HWND) -> i32;
    fn ShowWindow(hwnd: HWND, cmd_show: i32) -> i32;
    fn DefWindowProcW(hwnd: HWND, msg: u32, w_param: WPARAM, l_param: LPARAM) -> LRESULT;
    fn PeekMessageW(msg: *mut MSG, hwnd: HWND, min: u32, max: u32, remove: u32) -> i32;
    fn TranslateMessage(msg: *const MSG) -> i32;
    fn DispatchMessageW(msg: *const MSG) -> LRESULT;
    fn PostQuitMessage(exit_code: i32);
    fn LoadCursorW(instance: HINSTANCE, cursor_name: *const u16) -> HCURSOR;
    fn SetCursor(cursor: HCURSOR) -> HCURSOR;
    fn GetDC(hwnd: HWND) -> HDC;
    fn ReleaseDC(hwnd: HWND, hdc: HDC) -> i32;
    fn BeginPaint(hwnd: HWND, paint: *mut PAINTSTRUCT) -> HDC;
    fn EndPaint(hwnd: HWND, paint: *const PAINTSTRUCT) -> i32;
    fn SetWindowLongPtrW(hwnd: HWND, index: i32, new_long: isize) -> isize;
    fn GetWindowLongPtrW(hwnd: HWND, index: i32) -> isize;
    fn GetKeyState(virt_key: i32) -> i16;
    fn SetCapture(hwnd: HWND) -> HWND;
    fn ReleaseCapture() -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn SetDIBitsToDevice(
        hdc: HDC,
        x_dest: i32,
        y_dest: i32,
        w: u32,
        h: u32,
        x_src: i32,
        y_src: i32,
        start_scan: u32,
        c_lines: u32,
        bits: *const c_void,
        lpbmi: *const BITMAPINFO,
        color_use: u32,
    ) -> i32;
}

struct WindowState {
    events: VecDeque<InputEvent>,
    needs_repaint: bool,
    closed: bool,
    pointer_x: i32,
    pointer_y: i32,
    capture_count: u32,
}

impl WindowState {
    fn new() -> Self {
        Self {
            events: VecDeque::new(),
            needs_repaint: true,
            closed: false,
            pointer_x: 0,
            pointer_y: 0,
            capture_count: 0,
        }
    }
}

pub struct Win32Window {
    hwnd: HWND,
    width: u32,
    height: u32,
    state: Box<WindowState>,
}

impl Win32Window {
    pub fn new(title: &str, width: u32, height: u32) -> Result<Self, String> {
        if width == 0 || height == 0 {
            return Err("window dimensions must be positive".to_string());
        }

        let class_name = to_wide_null("PulseSimWindowClass");
        let window_title = to_wide_null(title);
        let mut state = Box::new(WindowState::new());

        let hwnd = unsafe {
            let _ = SetProcessDPIAware();
            let instance = GetModuleHandleW(null());
            let cursor = LoadCursorW(null_mut(), IDC_ARROW);

            let wc = WNDCLASSEXW {
                cb_size: size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfn_wnd_proc: Some(wnd_proc),
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance: instance,
                h_icon: null_mut(),
                h_cursor: cursor,
                hbr_background: null_mut(),
                lpsz_menu_name: null(),
                lpsz_class_name: class_name.as_ptr(),
                h_icon_sm: null_mut(),
            };
            let _ = RegisterClassExW(&wc);

            let mut rect = RECT {
                left: 0,
                top: 0,
                right: width as i32,
                bottom: height as i32,
            };
            let _ = AdjustWindowRectEx(&mut rect, WS_WINDOW_STYLE, 0, 0);
            let outer_w = rect.right - rect.left;
            let outer_h = rect.bottom - rect.top;

            CreateWindowExW(
                0,
                class_name.as_ptr(),
                window_title.as_ptr(),
                WS_WINDOW_STYLE | WS_VISIBLE,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                outer_w,
                outer_h,
                null_mut(),
                null_mut(),
                instance,
                state.as_mut() as *mut WindowState as *mut c_void,
            )
        };

        if hwnd.is_null() {
            return Err("CreateWindowExW failed".to_string());
        }

        unsafe {
            let _ = ShowWindow(hwnd, 5);
        }

        Ok(Self {
            hwnd,
            width,
            height,
            state,
        })
    }

    pub fn poll_events(&mut self, out: &mut Vec<InputEvent>) {
        let mut msg: MSG = unsafe { zeroed() };
        while unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) } != 0 {
            if msg.message == WM_QUIT {
                self.state.closed = true;
                self.state.events.push_back(InputEvent::Quit);
                break;
            }
            unsafe {
                let _ = TranslateMessage(&msg);
                let _ = DispatchMessageW(&msg);
            }
        }
        while let Some(event) = self.state.events.pop_front() {
            out.push(event);
        }
    }

    pub fn take_repaint_flag(&mut self) -> bool {
        let flag = self.state.needs_repaint;
        self.state.needs_repaint = false;
        flag
    }

    pub fn is_closed(&self) -> bool {
        self.state.closed
    }

    pub fn ticks_ms() -> u64 {
        unsafe { GetTickCount64() }
    }

    pub fn wallclock_utc() -> WallClock {
        let mut st: SYSTEMTIME = unsafe { zeroed() };
        unsafe {
            GetSystemTime(&mut st);
        }
        WallClock {
            year: st.w_year,
            month: st.w_month as u8,
            day: st.w_day as u8,
            hour: st.w_hour as u8,
            minute: st.w_minute as u8,
            second: st.w_second as u8,
            weekday: st.w_day_of_week as u8,
        }
    }

    pub fn sleep_ms(ms: u32) {
        unsafe { Sleep(ms) }
    }
}

impl DisplaySink for Win32Window {
    fn info(&self) -> FbInfo {
        FbInfo {
            width: self.width,
            height: self.height,
            stride_bytes: self.width * 4,
            format: PixelFormat::Xrgb8888,
        }
    }

    fn present(&mut self, src: &[u32], stride_pixels: usize, region: DamageRect) {
        if region.is_empty() || region.x >= self.width || region.y >= self.height {
            return;
        }
        let max_w = self.width - region.x;
        let max_h = self.height - region.y;
        let copy_w = region.width.min(max_w);
        let copy_h = region.height.min(max_h);
        if copy_w == 0 || copy_h == 0 {
            return;
        }
        if stride_pixels < self.width as usize {
            return;
        }
        let Some(needed) = stride_pixels.checked_mul((region.y + copy_h) as usize) else {
            return;
        };
        if src.len() < needed {
            return;
        }

        let bmi = BITMAPINFO {
            bmi_header: BITMAPINFOHEADER {
                bi_size: size_of::<BITMAPINFOHEADER>() as u32,
                bi_width: stride_pixels as i32,
                bi_height: -(copy_h as i32),
                bi_planes: 1,
                bi_bit_count: 32,
                bi_compression: BI_RGB,
                bi_size_image: 0,
                bi_x_pels_per_meter: 0,
                bi_y_pels_per_meter: 0,
                bi_clr_used: 0,
                bi_clr_important: 0,
            },
            bmi_colors: [0],
        };

        let start_offset = region.y as usize * stride_pixels;
        unsafe {
            let hdc = GetDC(self.hwnd);
            if hdc.is_null() {
                return;
            }
            let _ = SetDIBitsToDevice(
                hdc,
                region.x as i32,
                region.y as i32,
                copy_w,
                copy_h,
                region.x as i32,
                0,
                0,
                copy_h,
                src.as_ptr().add(start_offset) as *const c_void,
                &bmi,
                DIB_RGB_COLORS,
            );
            let _ = ReleaseDC(self.hwnd, hdc);
        }
    }
}

impl Drop for Win32Window {
    fn drop(&mut self) {
        if !self.hwnd.is_null() {
            unsafe {
                let _ = SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(self.hwnd);
            }
            self.hwnd = null_mut();
        }
    }
}

fn to_wide_null(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn unpack_pointer_pos(l_param: LPARAM) -> (i32, i32) {
    let raw = l_param as u32;
    let x = (raw & 0xFFFF) as u16 as i16 as i32;
    let y = ((raw >> 16) & 0xFFFF) as u16 as i16 as i32;
    (x, y)
}

fn current_modifiers() -> Modifiers {
    let mut mods = Modifiers::NONE;
    unsafe {
        if (GetKeyState(VK_SHIFT as i32) as u16 & 0x8000) != 0 {
            mods = mods.with(Modifiers::SHIFT);
        }
        if (GetKeyState(VK_CONTROL as i32) as u16 & 0x8000) != 0 {
            mods = mods.with(Modifiers::CTRL);
        }
        if (GetKeyState(VK_MENU as i32) as u16 & 0x8000) != 0 {
            mods = mods.with(Modifiers::ALT);
        }
    }
    mods
}

fn map_virtual_key(vk: usize) -> KeyCode {
    match vk {
        VK_ESCAPE => KeyCode::Escape,
        VK_RETURN => KeyCode::Enter,
        VK_BACK => KeyCode::Backspace,
        VK_TAB => KeyCode::Tab,
        VK_SPACE => KeyCode::Space,
        VK_LEFT => KeyCode::Left,
        VK_RIGHT => KeyCode::Right,
        VK_UP => KeyCode::Up,
        VK_DOWN => KeyCode::Down,
        VK_HOME => KeyCode::Home,
        VK_END => KeyCode::End,
        VK_DELETE => KeyCode::Delete,
        VK_F1 => KeyCode::F1,
        VK_F2 => KeyCode::F2,
        VK_F3 => KeyCode::F3,
        VK_F4 => KeyCode::F4,
        VK_SHIFT => KeyCode::Shift,
        VK_CONTROL => KeyCode::Ctrl,
        VK_MENU => KeyCode::Alt,
        _ => KeyCode::Unknown,
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        let create = unsafe { &*(l_param as *const CREATESTRUCTW) };
        unsafe {
            let _ = SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lp_create_params as isize);
        }
        return unsafe { DefWindowProcW(hwnd, msg, w_param, l_param) };
    }

    let state_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WindowState };
    if state_ptr.is_null() {
        return unsafe { DefWindowProcW(hwnd, msg, w_param, l_param) };
    }
    let state = unsafe { &mut *state_ptr };

    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = unsafe { zeroed() };
            let _ = unsafe { BeginPaint(hwnd, &mut ps) };
            let _ = unsafe { EndPaint(hwnd, &ps) };
            state.needs_repaint = true;
            0
        }
        WM_CLOSE => {
            state.closed = true;
            state.events.push_back(InputEvent::Quit);
            0
        }
        WM_DESTROY => {
            state.closed = true;
            unsafe { PostQuitMessage(0) };
            0
        }
        WM_SETCURSOR => {
            if (l_param & 0xFFFF) == HTCLIENT {
                unsafe {
                    let _ = SetCursor(null_mut());
                }
                1
            } else {
                unsafe { DefWindowProcW(hwnd, msg, w_param, l_param) }
            }
        }
        WM_MOUSEMOVE => {
            let (x, y) = unpack_pointer_pos(l_param);
            state.pointer_x = x;
            state.pointer_y = y;
            state.events.push_back(InputEvent::PointerMove { x, y });
            0
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
            let (x, y) = unpack_pointer_pos(l_param);
            state.pointer_x = x;
            state.pointer_y = y;
            let button = match msg {
                WM_LBUTTONDOWN => PointerButtons::LEFT,
                WM_RBUTTONDOWN => PointerButtons::RIGHT,
                _ => PointerButtons::MIDDLE,
            };
            if state.capture_count == 0 {
                unsafe {
                    let _ = SetCapture(hwnd);
                }
            }
            state.capture_count = state.capture_count.saturating_add(1);
            state.events.push_back(InputEvent::PointerButton {
                button,
                pressed: true,
                x,
                y,
            });
            0
        }
        WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => {
            let (x, y) = unpack_pointer_pos(l_param);
            state.pointer_x = x;
            state.pointer_y = y;
            let button = match msg {
                WM_LBUTTONUP => PointerButtons::LEFT,
                WM_RBUTTONUP => PointerButtons::RIGHT,
                _ => PointerButtons::MIDDLE,
            };
            if state.capture_count > 0 {
                state.capture_count -= 1;
                if state.capture_count == 0 {
                    unsafe {
                        let _ = ReleaseCapture();
                    }
                }
            }
            state.events.push_back(InputEvent::PointerButton {
                button,
                pressed: false,
                x,
                y,
            });
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((w_param >> 16) & 0xFFFF) as u16 as i16 as i32;
            state.events.push_back(InputEvent::PointerWheel {
                delta,
                x: state.pointer_x,
                y: state.pointer_y,
            });
            0
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let code = map_virtual_key(w_param);
            if code != KeyCode::Unknown {
                let scalar = if code == KeyCode::Space { ' ' as u32 } else { 0 };
                state.events.push_back(InputEvent::KeyDown {
                    code,
                    scalar,
                    mods: current_modifiers(),
                });
            }
            0
        }
        WM_KEYUP | WM_SYSKEYUP => {
            let code = map_virtual_key(w_param);
            if code != KeyCode::Unknown {
                state.events.push_back(InputEvent::KeyUp {
                    code,
                    mods: current_modifiers(),
                });
            }
            0
        }
        WM_CHAR => {
            if let Some(ch) = char::from_u32(w_param as u32)
                && !ch.is_control()
                && ch != ' '
            {
                state.events.push_back(InputEvent::KeyDown {
                    code: KeyCode::Char,
                    scalar: ch as u32,
                    mods: current_modifiers(),
                });
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, w_param, l_param) },
    }
}
