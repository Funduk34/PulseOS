use core::fmt::{self, Write};

use pulse_abi::{DamageRect, FbInfo, InputEvent, MAX_WRITE_LEN};

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
use core::arch::asm;
#[cfg(all(target_arch = "x86_64", target_os = "none"))]
use core::mem::MaybeUninit;
#[cfg(all(target_arch = "x86_64", target_os = "none"))]
use pulse_abi::{ERR_SYSCALL, SYS_EXIT, SYS_WRITE, draft};

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
#[inline(always)]
pub unsafe fn syscall0(num: u64) -> u64 {
    let ret: u64;
    unsafe {
        asm!(
            "syscall",
            inlateout("rax") num => ret,
            lateout("rdi") _,
            lateout("rsi") _,
            lateout("rdx") _,
            lateout("rcx") _,
            lateout("r8") _,
            lateout("r9") _,
            lateout("r10") _,
            lateout("r11") _,
            options(nostack),
        );
    }
    ret
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
#[inline(always)]
pub unsafe fn syscall1(num: u64, arg1: u64) -> u64 {
    let ret: u64;
    unsafe {
        asm!(
            "syscall",
            inlateout("rax") num => ret,
            inlateout("rdi") arg1 => _,
            lateout("rsi") _,
            lateout("rdx") _,
            lateout("rcx") _,
            lateout("r8") _,
            lateout("r9") _,
            lateout("r10") _,
            lateout("r11") _,
            options(nostack),
        );
    }
    ret
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
#[inline(always)]
pub unsafe fn syscall2(num: u64, arg1: u64, arg2: u64) -> u64 {
    let ret: u64;
    unsafe {
        asm!(
            "syscall",
            inlateout("rax") num => ret,
            inlateout("rdi") arg1 => _,
            inlateout("rsi") arg2 => _,
            lateout("rdx") _,
            lateout("rcx") _,
            lateout("r8") _,
            lateout("r9") _,
            lateout("r10") _,
            lateout("r11") _,
            options(nostack),
        );
    }
    ret
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
#[inline(always)]
pub unsafe fn syscall3(num: u64, arg1: u64, arg2: u64, arg3: u64) -> u64 {
    let ret: u64;
    unsafe {
        asm!(
            "syscall",
            inlateout("rax") num => ret,
            inlateout("rdi") arg1 => _,
            inlateout("rsi") arg2 => _,
            inlateout("rdx") arg3 => _,
            lateout("rcx") _,
            lateout("r8") _,
            lateout("r9") _,
            lateout("r10") _,
            lateout("r11") _,
            options(nostack),
        );
    }
    ret
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn write_bytes(bytes: &[u8]) -> Result<usize, ()> {
    let mut offset = 0usize;
    while offset < bytes.len() {
        let chunk_len = (bytes.len() - offset).min(MAX_WRITE_LEN);
        let ptr = bytes[offset..].as_ptr() as u64;
        let ret = unsafe { syscall2(SYS_WRITE, ptr, chunk_len as u64) };
        if ret == ERR_SYSCALL || ret == 0 {
            return Err(());
        }
        offset = offset.saturating_add(ret as usize);
    }
    Ok(offset)
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn write_bytes(_bytes: &[u8]) -> Result<usize, ()> {
    Err(())
}

pub fn write_str(text: &str) {
    let _ = write_bytes(text.as_bytes());
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn exit(code: u64) -> ! {
    unsafe {
        asm!(
            "syscall",
            in("rax") SYS_EXIT,
            in("rdi") code,
            options(noreturn, nostack),
        );
    }
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn exit(_code: u64) -> ! {
    loop {}
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn yield_now() {
    let _ = unsafe { syscall0(draft::SYS_YIELD) };
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn yield_now() {}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn ticks() -> u64 {
    let ret = unsafe { syscall0(draft::SYS_TICKS) };
    if ret == ERR_SYSCALL { 0 } else { ret }
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn ticks() -> u64 {
    0
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn fb_info() -> Option<FbInfo> {
    let mut info = MaybeUninit::<FbInfo>::uninit();
    let ret = unsafe { syscall1(draft::SYS_FB_INFO, info.as_mut_ptr() as u64) };
    if ret == ERR_SYSCALL {
        return None;
    }
    let info = unsafe { info.assume_init() };
    if info.is_valid() { Some(info) } else { None }
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn fb_info() -> Option<FbInfo> {
    None
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn fb_present(src: &[u32], stride_pixels: usize, region: DamageRect) -> bool {
    if region.is_empty() {
        return true;
    }
    let ret = unsafe {
        syscall3(
            draft::SYS_FB_PRESENT,
            src.as_ptr() as u64,
            stride_pixels as u64,
            (&raw const region) as u64,
        )
    };
    ret != ERR_SYSCALL
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn fb_present(_src: &[u32], _stride_pixels: usize, _region: DamageRect) -> bool {
    false
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn poll_event() -> Option<InputEvent> {
    let mut event = MaybeUninit::<InputEvent>::uninit();
    let ret = unsafe { syscall1(draft::SYS_POLL_EVENT, event.as_mut_ptr() as u64) };
    if ret == 1 {
        Some(unsafe { event.assume_init() })
    } else {
        None
    }
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn poll_event() -> Option<InputEvent> {
    None
}

pub struct DebugConsole;

impl DebugConsole {
    pub const fn new() -> Self {
        Self
    }
}

impl Write for DebugConsole {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        write_str(s);
        Ok(())
    }
}

pub fn chunk_count(len: usize) -> usize {
    if len == 0 {
        0
    } else {
        len.div_ceil(MAX_WRITE_LEN)
    }
}
