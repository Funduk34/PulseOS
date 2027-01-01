pub use pulse_abi::{EXIT_CODE_KILLED, EXIT_CODE_PAGE_FAULT, IpcMsg, ProcInfo, ProcState, WallClock};

pub const SHM_CANVAS_W: u32 = 160;
pub const SHM_CANVAS_H: u32 = 64;
pub const SHM_CANVAS_PIXELS: usize = (SHM_CANVAS_W as usize) * (SHM_CANVAS_H as usize);
pub const SHM_CANVAS_BYTES: usize = SHM_CANVAS_PIXELS * 4;
pub const IPC_KIND_SHM_INIT: u32 = 1;
pub const IPC_KIND_SHM_FRAME: u32 = 2;

pub trait ProcProvider {
    fn current_pid(&self) -> u64;
    fn list_procs(&self, out: &mut [ProcInfo]) -> usize;
    fn spawn(&self, path: &str) -> Option<u64>;
    fn wait_pid(&self, pid: u64) -> Option<u64>;
    fn kill(&self, pid: u64) -> bool;
    fn wallclock(&self) -> Option<WallClock>;
    fn ipc_send(&self, _dst_pid: u64, _msg: &IpcMsg) -> bool {
        false
    }
    fn ipc_recv(&self) -> Option<IpcMsg> {
        None
    }
    fn launch_shm_client(&self) -> Option<(u64, u64)> {
        None
    }
    fn read_shm_canvas(&self, _out: &mut [u32]) -> bool {
        false
    }
    fn release_shm_canvas(&self, _dead_pid: u64) {}
}

pub struct NullProcs;

impl ProcProvider for NullProcs {
    fn current_pid(&self) -> u64 {
        0
    }

    fn list_procs(&self, _out: &mut [ProcInfo]) -> usize {
        0
    }

    fn spawn(&self, _path: &str) -> Option<u64> {
        None
    }

    fn wait_pid(&self, _pid: u64) -> Option<u64> {
        None
    }

    fn kill(&self, _pid: u64) -> bool {
        false
    }

    fn wallclock(&self) -> Option<WallClock> {
        None
    }
}

pub fn make_proc_info(
    pid: u64,
    name: &str,
    state: ProcState,
    cr3: u64,
    user_pages: u64,
    mmap_pages: u64,
    exit_code: u64,
) -> ProcInfo {
    let mut info = ProcInfo::empty();
    info.pid = pid;
    info.cr3 = cr3;
    info.user_pages = user_pages;
    info.mmap_pages = mmap_pages;
    info.exit_code = exit_code;
    info.state = state;
    let bytes = name.as_bytes();
    let len = bytes.len().min(info.name.len());
    info.name[..len].copy_from_slice(&bytes[..len]);
    info.name_len = len as u32;
    info
}
