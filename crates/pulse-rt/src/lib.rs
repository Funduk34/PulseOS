#![no_std]

pub mod syscall;

pub use pulse_abi::{
    DamageRect, EXIT_CODE_KILLED, EXIT_CODE_PAGE_FAULT, FbInfo, FsDirEntry, IPC_PAYLOAD_LEN,
    InputEvent, IpcMsg, MAX_BATCH_RECTS, PROT_EXEC, PROT_READ, PROT_WRITE, PixelFormat, ProcInfo,
    ProcState, WallClock,
};
pub use syscall::{
    DebugConsole, exit, fb_info, fb_present, fb_present_batch, fs_close, fs_create, fs_open,
    fs_read, fs_readdir, fs_unlink, fs_write, getpid, ipc_recv, ipc_send, kill, mmap, munmap,
    poll_event, poweroff, ps, shm_create, shm_map, shm_unlink, shm_unmap, spawn, ticks, wait_pid,
    wallclock, write_bytes, write_str, yield_now,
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
        assert_eq!(pulse_abi::SYS_CREATE, 85);
        assert_eq!(pulse_abi::SYS_UNLINK, 87);
        assert_eq!(pulse_abi::SYS_SHM_CREATE, 263);
        assert_eq!(pulse_abi::SYS_SHM_MAP, 264);
        assert_eq!(pulse_abi::SYS_SHM_UNMAP, 265);
        assert_eq!(pulse_abi::SYS_SHM_UNLINK, 266);
        assert_eq!(pulse_abi::SYS_IPC_SEND, 267);
        assert_eq!(pulse_abi::SYS_IPC_RECV, 268);
        assert_eq!(pulse_abi::SYS_FB_PRESENT_BATCH, 269);
        assert_eq!(pulse_abi::SYS_FWRITE, 270);
    }
}
