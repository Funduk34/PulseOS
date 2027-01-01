#![no_std]

pub mod syscall;

pub use pulse_abi::{
    DamageRect, EXIT_CODE_KILLED, EXIT_CODE_PAGE_FAULT, FbInfo, FsDirEntry, InputEvent, PROT_EXEC,
    PROT_READ, PROT_WRITE, PixelFormat, ProcInfo, ProcState, WallClock,
};
pub use syscall::{
    DebugConsole, exit, fb_info, fb_present, fs_close, fs_open, fs_read, fs_readdir, getpid, kill,
    mmap, munmap, poll_event, poweroff, ps, spawn, ticks, wait_pid, wallclock, write_bytes,
    write_str, yield_now,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_chunking_respects_abi_limit() {
        assert_eq!(syscall::chunk_count(0), 0);
        assert_eq!(syscall::chunk_count(1), 1);
        assert_eq!(syscall::chunk_count(pulse_abi::MAX_WRITE_LEN), 1);
        assert_eq!(syscall::chunk_count(pulse_abi::MAX_WRITE_LEN + 1), 2);
    }

    #[test]
    fn abi_constants_available() {
        assert_eq!(pulse_abi::SYS_WRITE, 1);
        assert_eq!(pulse_abi::SYS_EXIT, 60);
        assert_eq!(pulse_abi::SYS_MMAP, 9);
        assert_eq!(pulse_abi::SYS_POWEROFF, 259);
        assert_eq!(pulse_abi::SYS_READDIR, 260);
        assert_eq!(pulse_abi::SYS_GETPID, 39);
        assert_eq!(pulse_abi::SYS_SPAWN, 59);
        assert_eq!(pulse_abi::SYS_WAIT, 61);
        assert_eq!(pulse_abi::SYS_KILL, 62);
        assert_eq!(pulse_abi::SYS_PS, 261);
        assert_eq!(pulse_abi::SYS_WALLCLOCK, 262);
    }
}
