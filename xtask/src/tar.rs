const BLOCK_SIZE: usize = 512;

pub struct TarArchive {
    data: Vec<u8>,
}

impl TarArchive {
    pub fn new() -> Self {
        Self { data: Vec::new() }
    }

    pub fn add_dir(&mut self, name: &str) -> Result<(), String> {
        let header = build_header(name, 0, b'5')?;
        self.data.extend_from_slice(&header);
        Ok(())
    }

    pub fn add_file(&mut self, name: &str, contents: &[u8]) -> Result<(), String> {
        let header = build_header(name, contents.len(), b'0')?;
        self.data.extend_from_slice(&header);
        self.data.extend_from_slice(contents);
        let rem = contents.len() % BLOCK_SIZE;
        if rem != 0 {
            self.data.resize(self.data.len() + (BLOCK_SIZE - rem), 0);
        }
        Ok(())
    }

    pub fn finish(mut self) -> Vec<u8> {
        self.data.resize(self.data.len() + BLOCK_SIZE * 2, 0);
        self.data
    }
}

fn build_header(name: &str, size: usize, typeflag: u8) -> Result<[u8; BLOCK_SIZE], String> {
    let name_bytes = name.as_bytes();
    if name_bytes.is_empty() || name_bytes.len() > 100 {
        return Err(format!("invalid tar entry name length: '{name}'"));
    }

    let mut header = [0u8; BLOCK_SIZE];
    header[..name_bytes.len()].copy_from_slice(name_bytes);

    let mode = if typeflag == b'5' {
        b"0000755\0"
    } else {
        b"0000644\0"
    };
    header[100..108].copy_from_slice(mode);
    header[108..116].copy_from_slice(b"0000000\0");
    header[116..124].copy_from_slice(b"0000000\0");
    write_octal(&mut header[124..136], size as u64, 11)?;
    write_octal(&mut header[136..148], 0, 11)?;
    header[148..156].fill(b' ');
    header[156] = typeflag;
    header[257..263].copy_from_slice(b"ustar\0");
    header[263..265].copy_from_slice(b"00");

    let sum: usize = header.iter().map(|&b| b as usize).sum();
    write_octal(&mut header[148..156], sum as u64, 6)?;
    header[154] = 0;
    header[155] = b' ';
    Ok(header)
}

fn write_octal(dst: &mut [u8], mut value: u64, digits: usize) -> Result<(), String> {
    if dst.len() < digits + 1 {
        return Err("octal field too short".to_string());
    }
    for i in 0..digits {
        dst[digits - 1 - i] = b'0' + (value & 7) as u8;
        value >>= 3;
    }
    if value != 0 {
        return Err("value overflows tar octal field".to_string());
    }
    dst[digits] = 0;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_valid_ustar_header_and_checksum() {
        let mut tar = TarArchive::new();
        tar.add_dir("notes").expect("add dir");
        tar.add_file("hello.txt", b"pulse initrd ok").expect("add file");
        let bytes = tar.finish();

        assert_eq!(bytes.len() % BLOCK_SIZE, 0);
        assert_eq!(bytes.len(), BLOCK_SIZE * 5);
        assert_eq!(&bytes[257..262], b"ustar");
        assert_eq!(bytes[156], b'5');

        let file_hdr = &bytes[BLOCK_SIZE..BLOCK_SIZE * 2];
        assert_eq!(&file_hdr[0..9], b"hello.txt");
        assert_eq!(file_hdr[156], b'0');
        assert_eq!(&file_hdr[257..262], b"ustar");

        let mut sum = 0usize;
        for (i, &b) in file_hdr.iter().enumerate() {
            sum += if (148..156).contains(&i) {
                b' ' as usize
            } else {
                b as usize
            };
        }
        let expected_str = core::str::from_utf8(&file_hdr[148..154]).expect("octal");
        let expected = usize::from_str_radix(expected_str, 8).expect("parse octal");
        assert_eq!(sum, expected);

        assert_eq!(&bytes[BLOCK_SIZE * 2..BLOCK_SIZE * 2 + 15], b"pulse initrd ok");
        assert!(bytes[BLOCK_SIZE * 3..BLOCK_SIZE * 5].iter().all(|&b| b == 0));
    }
}
