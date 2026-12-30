#![no_std]

pub mod syscall;

pub use pulse_abi::{DamageRect, FbInfo, InputEvent, PixelFormat};
pub use syscall::{DebugConsole, exit, fb_info, fb_present, poll_event, ticks, write_bytes, write_str, yield_now};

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
    }
}
