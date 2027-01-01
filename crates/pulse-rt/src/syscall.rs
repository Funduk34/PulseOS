use core::fmt::{self, Write};

use pulse_abi::{
    DamageRect, FbInfo, FsDirEntry, InputEvent, IpcMsg, MAX_WRITE_LEN, ProcInfo, WallClock,
};

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
use core::arch::asm;
#[cfg(all(target_arch = "x86_64", target_os = "none"))]
use core::mem::MaybeUninit;
#[cfg(all(target_arch = "x86_64", target_os = "none"))]
use pulse_abi::{
    ERR_SYSCALL, MAX_BATCH_RECTS, SYS_CLOSE, SYS_CREATE, SYS_EXIT, SYS_FB_INFO, SYS_FB_PRESENT,
    SYS_FB_PRESENT_BATCH, SYS_FWRITE, SYS_GETPID, SYS_IPC_RECV, SYS_IPC_SEND, SYS_KILL, SYS_MMAP,
    SYS_MUNMAP, SYS_OPEN, SYS_POLL_EVENT, SYS_POWEROFF, SYS_PS, SYS_READ, SYS_READDIR,
    SYS_SHM_CREATE, SYS_SHM_MAP, SYS_SHM_UNLINK, SYS_SHM_UNMAP, SYS_SPAWN, SYS_TICKS, SYS_UNLINK,
    SYS_WAIT, SYS_WALLCLOCK, SYS_WRITE, SYS_YIELD,
};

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
#[inline(always)]
pub unsafe fn syscall4(num: u64, arg1: u64, arg2: u64, arg3: u64, arg4: u64) -> u64 {
    let ret: u64;
    unsafe {
        asm!(
            "syscall",
            inlateout("rax") num => ret,
            inlateout("rdi") arg1 => _,
            inlateout("rsi") arg2 => _,
            inlateout("rdx") arg3 => _,
            inlateout("r10") arg4 => _,
            lateout("rcx") _,
            lateout("r8") _,
            lateout("r9") _,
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
pub fn poweroff() -> ! {
    unsafe {
        asm!(
            "syscall",
            in("rax") SYS_POWEROFF,
            options(noreturn, nostack),
        );
    }
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn poweroff() -> ! {
    loop {}
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn yield_now() {
    let _ = unsafe { syscall0(SYS_YIELD) };
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn yield_now() {}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn ticks() -> u64 {
    let ret = unsafe { syscall0(SYS_TICKS) };
    if ret == ERR_SYSCALL { 0 } else { ret }
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn ticks() -> u64 {
    0
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn fb_info() -> Option<FbInfo> {
    let mut info = MaybeUninit::<FbInfo>::uninit();
    let ret = unsafe { syscall1(SYS_FB_INFO, info.as_mut_ptr() as u64) };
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
            SYS_FB_PRESENT,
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
    let ret = unsafe { syscall1(SYS_POLL_EVENT, event.as_mut_ptr() as u64) };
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

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn mmap(len: usize, prot: u64) -> Option<*mut u8> {
    let ret = unsafe { syscall3(SYS_MMAP, 0, len as u64, prot) };
    if ret == ERR_SYSCALL || ret == 0 {
        None
    } else {
        Some(ret as *mut u8)
    }
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn mmap(_len: usize, _prot: u64) -> Option<*mut u8> {
    None
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn munmap(ptr: *mut u8, len: usize) -> bool {
    let ret = unsafe { syscall2(SYS_MUNMAP, ptr as u64, len as u64) };
    ret != ERR_SYSCALL
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn munmap(_ptr: *mut u8, _len: usize) -> bool {
    false
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn fs_open(path: &str) -> Option<u64> {
    let ret = unsafe { syscall2(SYS_OPEN, path.as_ptr() as u64, path.len() as u64) };
    if ret == ERR_SYSCALL { None } else { Some(ret) }
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn fs_open(_path: &str) -> Option<u64> {
    None
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn fs_read(fd: u64, buf: &mut [u8]) -> Option<usize> {
    let ret = unsafe { syscall3(SYS_READ, fd, buf.as_mut_ptr() as u64, buf.len() as u64) };
    if ret == ERR_SYSCALL {
        None
    } else {
        Some(ret as usize)
    }
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn fs_read(_fd: u64, _buf: &mut [u8]) -> Option<usize> {
    None
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn fs_close(fd: u64) -> bool {
    let ret = unsafe { syscall1(SYS_CLOSE, fd) };
    ret != ERR_SYSCALL
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn fs_close(_fd: u64) -> bool {
    false
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn fs_readdir(path: &str, index: usize) -> Option<FsDirEntry> {
    let mut entry = MaybeUninit::<FsDirEntry>::uninit();
    let ret = unsafe {
        syscall4(
            SYS_READDIR,
            path.as_ptr() as u64,
            path.len() as u64,
            index as u64,
            entry.as_mut_ptr() as u64,
        )
    };
    if ret == 1 {
        Some(unsafe { entry.assume_init() })
    } else {
        None
    }
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn fs_readdir(_path: &str, _index: usize) -> Option<FsDirEntry> {
    None
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn getpid() -> u64 {
    let ret = unsafe { syscall0(SYS_GETPID) };
    if ret == ERR_SYSCALL { 0 } else { ret }
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn getpid() -> u64 {
    0
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn spawn(path: &str) -> Option<u64> {
    let ret = unsafe { syscall2(SYS_SPAWN, path.as_ptr() as u64, path.len() as u64) };
    if ret == ERR_SYSCALL { None } else { Some(ret) }
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn spawn(_path: &str) -> Option<u64> {
    None
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn wait_pid(pid: u64) -> Option<u64> {
    let ret = unsafe { syscall1(SYS_WAIT, pid) };
    if ret == ERR_SYSCALL { None } else { Some(ret) }
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn wait_pid(_pid: u64) -> Option<u64> {
    None
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn kill(pid: u64) -> bool {
    let ret = unsafe { syscall1(SYS_KILL, pid) };
    ret != ERR_SYSCALL
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn kill(_pid: u64) -> bool {
    false
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn ps(index: usize) -> Option<ProcInfo> {
    let mut info = MaybeUninit::<ProcInfo>::uninit();
    let ret = unsafe { syscall2(SYS_PS, index as u64, info.as_mut_ptr() as u64) };
    if ret == 1 {
        Some(unsafe { info.assume_init() })
    } else {
        None
    }
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn ps(_index: usize) -> Option<ProcInfo> {
    None
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn wallclock() -> Option<WallClock> {
    let mut clock = MaybeUninit::<WallClock>::uninit();
    let ret = unsafe { syscall1(SYS_WALLCLOCK, clock.as_mut_ptr() as u64) };
    if ret == 0 {
        let value = unsafe { clock.assume_init() };
        if value.is_valid() { Some(value) } else { None }
    } else {
        None
    }
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn wallclock() -> Option<WallClock> {
    None
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn fb_present_batch(src: &[u32], stride_pixels: usize, rects: &[DamageRect]) -> bool {
    if rects.is_empty() {
        return true;
    }
    let mut offset = 0usize;
    while offset < rects.len() {
        let count = (rects.len() - offset).min(MAX_BATCH_RECTS);
        let ret = unsafe {
            syscall4(
                SYS_FB_PRESENT_BATCH,
                src.as_ptr() as u64,
                stride_pixels as u64,
                rects[offset..].as_ptr() as u64,
                count as u64,
            )
        };
        if ret == ERR_SYSCALL {
            return false;
        }
        offset += count;
    }
    true
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn fb_present_batch(_src: &[u32], _stride_pixels: usize, _rects: &[DamageRect]) -> bool {
    false
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn fs_create(path: &str) -> Option<u64> {
    let ret = unsafe { syscall2(SYS_CREATE, path.as_ptr() as u64, path.len() as u64) };
    if ret == ERR_SYSCALL { None } else { Some(ret) }
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn fs_create(_path: &str) -> Option<u64> {
    None
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn fs_unlink(path: &str) -> bool {
    let ret = unsafe { syscall2(SYS_UNLINK, path.as_ptr() as u64, path.len() as u64) };
    ret != ERR_SYSCALL
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn fs_unlink(_path: &str) -> bool {
    false
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn fs_write(fd: u64, buf: &[u8]) -> Option<usize> {
    let ret = unsafe { syscall3(SYS_FWRITE, fd, buf.as_ptr() as u64, buf.len() as u64) };
    if ret == ERR_SYSCALL {
        None
    } else {
        Some(ret as usize)
    }
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn fs_write(_fd: u64, _buf: &[u8]) -> Option<usize> {
    None
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn shm_create(len: usize) -> Option<u64> {
    let ret = unsafe { syscall1(SYS_SHM_CREATE, len as u64) };
    if ret == ERR_SYSCALL { None } else { Some(ret) }
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn shm_create(_len: usize) -> Option<u64> {
    None
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn shm_map(shm_id: u64, prot: u64) -> Option<*mut u8> {
    let ret = unsafe { syscall2(SYS_SHM_MAP, shm_id, prot) };
    if ret == ERR_SYSCALL || ret == 0 {
        None
    } else {
        Some(ret as *mut u8)
    }
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn shm_map(_shm_id: u64, _prot: u64) -> Option<*mut u8> {
    None
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn shm_unmap(ptr: *mut u8) -> bool {
    let ret = unsafe { syscall1(SYS_SHM_UNMAP, ptr as u64) };
    ret != ERR_SYSCALL
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn shm_unmap(_ptr: *mut u8) -> bool {
    false
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn shm_unlink(shm_id: u64) -> bool {
    let ret = unsafe { syscall1(SYS_SHM_UNLINK, shm_id) };
    ret != ERR_SYSCALL
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn shm_unlink(_shm_id: u64) -> bool {
    false
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn ipc_send(dst_pid: u64, msg: &IpcMsg) -> bool {
    let ret = unsafe { syscall2(SYS_IPC_SEND, dst_pid, (msg as *const IpcMsg) as u64) };
    ret != ERR_SYSCALL
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn ipc_send(_dst_pid: u64, _msg: &IpcMsg) -> bool {
    false
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub fn ipc_recv() -> Option<IpcMsg> {
    let mut msg = MaybeUninit::<IpcMsg>::uninit();
    let ret = unsafe { syscall1(SYS_IPC_RECV, msg.as_mut_ptr() as u64) };
    if ret == 1 {
        Some(unsafe { msg.assume_init() })
    } else {
        None
    }
}

#[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
pub fn ipc_recv() -> Option<IpcMsg> {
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
