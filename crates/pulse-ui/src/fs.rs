pub use pulse_abi::{FS_KIND_DIR, FS_KIND_FILE, FsDirEntry};

pub trait FsProvider {
    fn list_dir(&self, path: &str, out: &mut [FsDirEntry]) -> usize;
    fn read_file(&self, path: &str, out: &mut [u8]) -> usize;
    fn write_file(&self, _path: &str, _data: &[u8]) -> bool {
        false
    }
    fn remove_file(&self, _path: &str) -> bool {
        false
    }
}

pub struct NullFs;

impl FsProvider for NullFs {
    fn list_dir(&self, _path: &str, _out: &mut [FsDirEntry]) -> usize {
        0
    }

    fn read_file(&self, _path: &str, _out: &mut [u8]) -> usize {
        0
    }
}

pub fn make_dir_entry(name: &str, size: u64, is_dir: bool) -> FsDirEntry {
    let mut entry = FsDirEntry::empty();
    let bytes = name.as_bytes();
    let len = bytes.len().min(entry.name.len());
    entry.name[..len].copy_from_slice(&bytes[..len]);
    entry.name_len = len as u32;
    entry.size = size;
    entry.kind = if is_dir { FS_KIND_DIR } else { FS_KIND_FILE };
    entry
}
