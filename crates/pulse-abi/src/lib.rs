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
pub const SYS_EXIT: u64 = 60;
pub const SYS_TICKS: u64 = 228;
pub const SYS_FB_INFO: u64 = 256;
pub const SYS_FB_PRESENT: u64 = 257;
pub const SYS_POLL_EVENT: u64 = 258;
pub const SYS_POWEROFF: u64 = 259;
pub const SYS_READDIR: u64 = 260;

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
    fn abi_constants_and_fs_entry_match_ferrum_v0_3() {
        assert_eq!(SYS_READ, 0);
        assert_eq!(SYS_WRITE, 1);
        assert_eq!(SYS_OPEN, 2);
        assert_eq!(SYS_CLOSE, 3);
        assert_eq!(SYS_MMAP, 9);
        assert_eq!(SYS_MUNMAP, 11);
        assert_eq!(SYS_YIELD, 24);
        assert_eq!(SYS_EXIT, 60);
        assert_eq!(SYS_TICKS, 228);
        assert_eq!(SYS_FB_INFO, 256);
        assert_eq!(SYS_FB_PRESENT, 257);
        assert_eq!(SYS_POLL_EVENT, 258);
        assert_eq!(SYS_POWEROFF, 259);
        assert_eq!(SYS_READDIR, 260);
        assert_eq!(size_of::<FsDirEntry>(), 80);
        assert_eq!(align_of::<FsDirEntry>(), 8);
        assert_eq!(size_of::<InputEvent>(), 24);
        assert!(USER_CODE_BASE < USER_STACK_BASE);
        assert!(USER_STACK_BASE < USER_ADDR_LIMIT);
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
