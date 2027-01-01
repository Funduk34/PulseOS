#![no_std]

use core::mem::{align_of, size_of};

pub const USER_ADDR_LIMIT: u64 = 0x0000_8000_0000_0000;
pub const USER_CODE_BASE: u64 = 0x0000_0000_0040_0000;
pub const USER_STACK_BASE: u64 = 0x0000_0000_0080_0000;
pub const MAX_WRITE_LEN: usize = 4096;

pub const SYS_READ: u64 = 0;
pub const SYS_WRITE: u64 = 1;
pub const SYS_OPEN: u64 = 2;
pub const SYS_CLOSE: u64 = 3;
pub const SYS_MMAP: u64 = 9;
pub const SYS_MUNMAP: u64 = 11;
pub const SYS_YIELD: u64 = 24;
pub const SYS_GETPID: u64 = 39;
pub const SYS_SPAWN: u64 = 59;
pub const SYS_EXIT: u64 = 60;
pub const SYS_WAIT: u64 = 61;
pub const SYS_KILL: u64 = 62;
pub const SYS_CREATE: u64 = 85;
pub const SYS_UNLINK: u64 = 87;
pub const SYS_TICKS: u64 = 228;
pub const SYS_FB_INFO: u64 = 256;
pub const SYS_FB_PRESENT: u64 = 257;
pub const SYS_POLL_EVENT: u64 = 258;
pub const SYS_POWEROFF: u64 = 259;
pub const SYS_READDIR: u64 = 260;
pub const SYS_PS: u64 = 261;
pub const SYS_WALLCLOCK: u64 = 262;
pub const SYS_SHM_CREATE: u64 = 263;
pub const SYS_SHM_MAP: u64 = 264;
pub const SYS_SHM_UNMAP: u64 = 265;
pub const SYS_SHM_UNLINK: u64 = 266;
pub const SYS_IPC_SEND: u64 = 267;
pub const SYS_IPC_RECV: u64 = 268;
pub const SYS_FB_PRESENT_BATCH: u64 = 269;
pub const SYS_FWRITE: u64 = 270;

pub const MAX_BATCH_RECTS: usize = 64;
pub const IPC_PAYLOAD_LEN: usize = 48;

pub const EXIT_CODE_KILLED: u64 = 137;
pub const EXIT_CODE_PAGE_FAULT: u64 = 142;

pub const PROT_READ: u64 = 1;
pub const PROT_WRITE: u64 = 2;
pub const PROT_EXEC: u64 = 4;

pub const FS_KIND_FILE: u32 = 0;
pub const FS_KIND_DIR: u32 = 1;

pub const ERR_SYSCALL: u64 = u64::MAX;
pub const FAULT_EXIT_BASE: u64 = 128;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FsDirEntry {
    pub size: u64,
    pub kind: u32,
    pub name_len: u32,
    pub name: [u8; 64],
}

impl FsDirEntry {
    pub const fn empty() -> Self {
        Self {
            size: 0,
            kind: FS_KIND_FILE,
            name_len: 0,
            name: [0u8; 64],
        }
    }

    pub fn name_str(&self) -> &str {
        let len = (self.name_len as usize).min(self.name.len());
        core::str::from_utf8(&self.name[..len]).unwrap_or("")
    }

    pub const fn is_dir(&self) -> bool {
        self.kind == FS_KIND_DIR
    }
}

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcState {
    Ready = 0,
    Running = 1,
    Zombie = 2,
}

impl ProcState {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Running => "run",
            Self::Zombie => "zombie",
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcInfo {
    pub pid: u64,
    pub cr3: u64,
    pub user_pages: u64,
    pub mmap_pages: u64,
    pub exit_code: u64,
    pub state: ProcState,
    pub name_len: u32,
    pub name: [u8; 32],
}

impl ProcInfo {
    pub const fn empty() -> Self {
        Self {
            pid: 0,
            cr3: 0,
            user_pages: 0,
            mmap_pages: 0,
            exit_code: 0,
            state: ProcState::Ready,
            name_len: 0,
            name: [0u8; 32],
        }
    }

    pub fn name_str(&self) -> &str {
        let len = (self.name_len as usize).min(self.name.len());
        core::str::from_utf8(&self.name[..len]).unwrap_or("")
    }

    pub const fn total_kb(&self) -> u64 {
        self.user_pages.saturating_add(self.mmap_pages).saturating_mul(4)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WallClock {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub weekday: u8,
}

impl WallClock {
    pub const fn empty() -> Self {
        Self {
            year: 0,
            month: 0,
            day: 0,
            hour: 0,
            minute: 0,
            second: 0,
            weekday: 0,
        }
    }

    pub const fn is_valid(&self) -> bool {
        self.year >= 1970
            && self.month >= 1
            && self.month <= 12
            && self.day >= 1
            && self.day <= 31
            && self.hour < 24
            && self.minute < 60
            && self.second < 60
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IpcMsg {
    pub sender_pid: u64,
    pub kind: u32,
    pub payload_len: u32,
    pub payload: [u8; IPC_PAYLOAD_LEN],
}

impl IpcMsg {
    pub const fn empty() -> Self {
        Self {
            sender_pid: 0,
            kind: 0,
            payload_len: 0,
            payload: [0u8; IPC_PAYLOAD_LEN],
        }
    }

    pub fn from_bytes(kind: u32, data: &[u8]) -> Option<Self> {
        if data.len() > IPC_PAYLOAD_LEN {
            return None;
        }
        let mut msg = Self::empty();
        msg.kind = kind;
        msg.payload_len = data.len() as u32;
        msg.payload[..data.len()].copy_from_slice(data);
        Some(msg)
    }

    pub fn payload_slice(&self) -> &[u8] {
        let len = (self.payload_len as usize).min(IPC_PAYLOAD_LEN);
        &self.payload[..len]
    }
}

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelFormat {
    Xrgb8888 = 0,
    Bgra8888 = 1,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FbInfo {
    pub width: u32,
    pub height: u32,
    pub stride_bytes: u32,
    pub format: PixelFormat,
}

impl FbInfo {
    pub const fn is_valid(&self) -> bool {
        let min_stride = match self.width.checked_mul(4) {
            Some(value) => value,
            None => return false,
        };
        self.width > 0
            && self.height > 0
            && self.stride_bytes >= min_stride
            && self.stride_bytes.is_multiple_of(4)
    }

    pub const fn stride_pixels(&self) -> usize {
        (self.stride_bytes / 4) as usize
    }

    pub const fn buffer_bytes(&self) -> Option<usize> {
        let stride = self.stride_bytes as usize;
        let height = self.height as usize;
        stride.checked_mul(height)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DamageRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl DamageRect {
    pub const fn new(x: u32, y: u32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub const fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }
}

#[repr(u16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyCode {
    Unknown = 0,
    Escape = 1,
    Enter = 2,
    Backspace = 3,
    Tab = 4,
    Space = 5,
    Left = 6,
    Right = 7,
    Up = 8,
    Down = 9,
    Home = 10,
    End = 11,
    Delete = 12,
    F1 = 13,
    F2 = 14,
    F3 = 15,
    F4 = 16,
    Shift = 17,
    Ctrl = 18,
    Alt = 19,
    Char = 20,
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers(pub u8);

impl Modifiers {
    pub const NONE: Self = Self(0);
    pub const SHIFT: Self = Self(1 << 0);
    pub const CTRL: Self = Self(1 << 1);
    pub const ALT: Self = Self(1 << 2);

    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PointerButtons(pub u8);

impl PointerButtons {
    pub const NONE: Self = Self(0);
    pub const LEFT: Self = Self(1 << 0);
    pub const RIGHT: Self = Self(1 << 1);
    pub const MIDDLE: Self = Self(1 << 2);

    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }
}

#[repr(C, u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputEvent {
    KeyDown {
        code: KeyCode,
        scalar: u32,
        mods: Modifiers,
    },
    KeyUp {
        code: KeyCode,
        mods: Modifiers,
    },
    PointerMove {
        x: i32,
        y: i32,
    },
    PointerButton {
        button: PointerButtons,
        pressed: bool,
        x: i32,
        y: i32,
    },
    PointerWheel {
        delta: i32,
        x: i32,
        y: i32,
    },
    Tick {
        ticks: u64,
    },
    Quit,
}

const _: () = assert!(size_of::<FbInfo>() == 16);
const _: () = assert!(align_of::<FbInfo>() == 4);
const _: () = assert!(size_of::<DamageRect>() == 16);
const _: () = assert!(align_of::<DamageRect>() == 4);
const _: () = assert!(size_of::<InputEvent>() == 24);
const _: () = assert!(align_of::<InputEvent>() == 8);
const _: () = assert!(size_of::<FsDirEntry>() == 80);
const _: () = assert!(align_of::<FsDirEntry>() == 8);
const _: () = assert!(size_of::<ProcInfo>() == 80);
const _: () = assert!(align_of::<ProcInfo>() == 8);
const _: () = assert!(size_of::<WallClock>() == 8);
const _: () = assert!(align_of::<WallClock>() == 2);
const _: () = assert!(size_of::<IpcMsg>() == 64);
const _: () = assert!(align_of::<IpcMsg>() == 8);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fb_info_validation() {
        let valid = FbInfo {
            width: 1024,
            height: 640,
            stride_bytes: 1024 * 4,
            format: PixelFormat::Xrgb8888,
        };
        assert!(valid.is_valid());
        assert_eq!(valid.stride_pixels(), 1024);
        assert_eq!(valid.buffer_bytes(), Some(1024 * 640 * 4));

        let padded = FbInfo {
            width: 1000,
            height: 600,
            stride_bytes: 4096,
            format: PixelFormat::Bgra8888,
        };
        assert!(padded.is_valid());
        assert_eq!(padded.stride_pixels(), 1024);

        let unaligned = FbInfo {
            width: 100,
            height: 100,
            stride_bytes: 402,
            format: PixelFormat::Xrgb8888,
        };
        assert!(!unaligned.is_valid());

        let too_narrow = FbInfo {
            width: 100,
            height: 100,
            stride_bytes: 396,
            format: PixelFormat::Xrgb8888,
        };
        assert!(!too_narrow.is_valid());

        let zero_dim = FbInfo {
            width: 0,
            height: 100,
            stride_bytes: 0,
            format: PixelFormat::Xrgb8888,
        };
        assert!(!zero_dim.is_valid());
    }

    #[test]
    fn abi_constants_and_structs_match_ferrum_v1_0() {
        assert_eq!(SYS_READ, 0);
        assert_eq!(SYS_WRITE, 1);
        assert_eq!(SYS_OPEN, 2);
        assert_eq!(SYS_CLOSE, 3);
        assert_eq!(SYS_MMAP, 9);
        assert_eq!(SYS_MUNMAP, 11);
        assert_eq!(SYS_YIELD, 24);
        assert_eq!(SYS_GETPID, 39);
        assert_eq!(SYS_SPAWN, 59);
        assert_eq!(SYS_EXIT, 60);
        assert_eq!(SYS_WAIT, 61);
        assert_eq!(SYS_KILL, 62);
        assert_eq!(SYS_TICKS, 228);
        assert_eq!(SYS_FB_INFO, 256);
        assert_eq!(SYS_FB_PRESENT, 257);
        assert_eq!(SYS_POLL_EVENT, 258);
        assert_eq!(SYS_POWEROFF, 259);
        assert_eq!(SYS_READDIR, 260);
        assert_eq!(SYS_PS, 261);
        assert_eq!(SYS_WALLCLOCK, 262);
        assert_eq!(SYS_CREATE, 85);
        assert_eq!(SYS_UNLINK, 87);
        assert_eq!(SYS_SHM_CREATE, 263);
        assert_eq!(SYS_SHM_MAP, 264);
        assert_eq!(SYS_SHM_UNMAP, 265);
        assert_eq!(SYS_SHM_UNLINK, 266);
        assert_eq!(SYS_IPC_SEND, 267);
        assert_eq!(SYS_IPC_RECV, 268);
        assert_eq!(SYS_FB_PRESENT_BATCH, 269);
        assert_eq!(SYS_FWRITE, 270);
        assert_eq!(size_of::<FsDirEntry>(), 80);
        assert_eq!(align_of::<FsDirEntry>(), 8);
        assert_eq!(size_of::<ProcInfo>(), 80);
        assert_eq!(align_of::<ProcInfo>(), 8);
        assert_eq!(size_of::<WallClock>(), 8);
        assert_eq!(align_of::<WallClock>(), 2);
        assert_eq!(size_of::<IpcMsg>(), 64);
        assert_eq!(align_of::<IpcMsg>(), 8);
        assert_eq!(size_of::<InputEvent>(), 24);
        assert!(USER_CODE_BASE < USER_STACK_BASE);
        assert!(USER_STACK_BASE < USER_ADDR_LIMIT);
    }

    #[test]
    fn proc_info_and_wallclock_helpers() {
        let mut proc_info = ProcInfo::empty();
        let name = b"crash_test";
        proc_info.name[..name.len()].copy_from_slice(name);
        proc_info.name_len = name.len() as u32;
        proc_info.user_pages = 10;
        proc_info.mmap_pages = 5;
        assert_eq!(proc_info.name_str(), "crash_test");
        assert_eq!(proc_info.total_kb(), 60);
        assert_eq!(proc_info.state.label(), "ready");

        let clock = WallClock {
            year: 2027,
            month: 1,
            day: 1,
            hour: 13,
            minute: 30,
            second: 45,
            weekday: 5,
        };
        assert!(clock.is_valid());
        assert!(!WallClock::empty().is_valid());
    }

    #[test]
    fn ipc_msg_helpers() {
        let msg = IpcMsg::from_bytes(7, b"ping").expect("valid payload");
        assert_eq!(msg.kind, 7);
        assert_eq!(msg.payload_slice(), b"ping");
        assert!(IpcMsg::from_bytes(1, &[0u8; IPC_PAYLOAD_LEN + 1]).is_none());
    }

    #[test]
    fn fs_dir_entry_helpers() {
        let mut entry = FsDirEntry::empty();
        let name = b"welcome.txt";
        entry.name[..name.len()].copy_from_slice(name);
        entry.name_len = name.len() as u32;
        entry.size = 42;
        assert_eq!(entry.name_str(), "welcome.txt");
        assert!(!entry.is_dir());
        entry.kind = FS_KIND_DIR;
        assert!(entry.is_dir());
    }

    #[test]
    fn bitflag_helpers() {
        let mods = Modifiers::SHIFT.with(Modifiers::CTRL);
        assert!(mods.contains(Modifiers::SHIFT));
        assert!(mods.contains(Modifiers::CTRL));
        assert!(!mods.contains(Modifiers::ALT));
        assert!(PointerButtons::LEFT.contains(PointerButtons::LEFT));
        assert!(!PointerButtons::LEFT.contains(PointerButtons::RIGHT));
    }
}
