const ELF_MAGIC: [u8; 4] = [0x7F, b'E', b'L', b'F'];
const ELF_CLASS_64: u8 = 2;
const ELF_DATA_LSB: u8 = 1;
const ELF_VERSION_CURRENT: u8 = 1;
const ET_EXEC: u16 = 2;
const EM_X86_64: u16 = 62;
const PT_LOAD: u32 = 1;
const PF_X: u32 = 1;
const PF_W: u32 = 2;
const PF_R: u32 = 4;
const USER_ADDR_LIMIT: u64 = 0x0000_8000_0000_0000;
const MIN_EHDR_SIZE: usize = 64;
const MIN_PHENT_SIZE: usize = 56;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SegmentInfo {
    pub vaddr: u64,
    pub offset: u64,
    pub filesz: u64,
    pub memsz: u64,
    pub flags: u32,
    pub align: u64,
}

impl SegmentInfo {
    pub fn is_readable(&self) -> bool {
        (self.flags & PF_R) != 0
    }

    pub fn is_writable(&self) -> bool {
        (self.flags & PF_W) != 0
    }

    pub fn is_executable(&self) -> bool {
        (self.flags & PF_X) != 0
    }

    pub fn perm_string(&self) -> String {
        format!(
            "{}{}{}",
            if self.is_readable() { 'R' } else { '-' },
            if self.is_writable() { 'W' } else { '-' },
            if self.is_executable() { 'X' } else { '-' },
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ElfReport {
    pub entry: u64,
    pub file_size: usize,
    pub load_segments: Vec<SegmentInfo>,
}

pub fn validate_elf64(bytes: &[u8]) -> Result<ElfReport, String> {
    if bytes.len() < MIN_EHDR_SIZE {
        return Err("file smaller than ELF64 header".to_string());
    }
    if bytes[0..4] != ELF_MAGIC {
        return Err("invalid ELF magic".to_string());
    }
    if bytes[4] != ELF_CLASS_64 {
        return Err(format!("expected ELFCLASS64 (2), got {}", bytes[4]));
    }
    if bytes[5] != ELF_DATA_LSB {
        return Err(format!("expected little-endian ELF (1), got {}", bytes[5]));
    }
    if bytes[6] != ELF_VERSION_CURRENT {
        return Err(format!("unsupported ELF ident version {}", bytes[6]));
    }

    let e_type = read_u16(bytes, 16)?;
    if e_type != ET_EXEC {
        return Err(format!("expected ET_EXEC (2), got {e_type}"));
    }
    let e_machine = read_u16(bytes, 18)?;
    if e_machine != EM_X86_64 {
        return Err(format!("expected EM_X86_64 (62), got {e_machine}"));
    }
    let e_version = read_u32(bytes, 20)?;
    if e_version != 1 {
        return Err(format!("unsupported ELF version {e_version}"));
    }

    let e_entry = read_u64(bytes, 24)?;
    let e_phoff = read_u64(bytes, 32)?;
    let e_ehsize = read_u16(bytes, 52)? as usize;
    let e_phentsize = read_u16(bytes, 54)? as usize;
    let e_phnum = read_u16(bytes, 56)? as usize;

    if e_ehsize < MIN_EHDR_SIZE {
        return Err(format!("e_ehsize too small: {e_ehsize}"));
    }
    if e_phentsize < MIN_PHENT_SIZE {
        return Err(format!("e_phentsize too small: {e_phentsize}"));
    }
    if e_phnum == 0 {
        return Err("ELF has no program headers".to_string());
    }
    if e_entry == 0 || e_entry >= USER_ADDR_LIMIT {
        return Err(format!("entry point out of user range: {e_entry:#x}"));
    }

    let ph_table_size = e_phentsize
        .checked_mul(e_phnum)
        .ok_or_else(|| "program header table size overflow".to_string())?;
    let ph_start = usize::try_from(e_phoff)
        .map_err(|_| "e_phoff does not fit in usize".to_string())?;
    let ph_end = ph_start
        .checked_add(ph_table_size)
        .ok_or_else(|| "program header table end overflow".to_string())?;
    if ph_end > bytes.len() {
        return Err("program header table exceeds file size".to_string());
    }

    let mut load_segments = Vec::new();
    let mut entry_in_exec_segment = false;

    for idx in 0..e_phnum {
        let base = ph_start + idx * e_phentsize;
        let p_type = read_u32(bytes, base)?;
        if p_type != PT_LOAD {
            continue;
        }
        let p_flags = read_u32(bytes, base + 4)?;
        let p_offset = read_u64(bytes, base + 8)?;
        let p_vaddr = read_u64(bytes, base + 16)?;
        let p_filesz = read_u64(bytes, base + 32)?;
        let p_memsz = read_u64(bytes, base + 40)?;
        let p_align = read_u64(bytes, base + 48)?;

        if p_filesz > p_memsz {
            return Err(format!(
                "PT_LOAD #{idx} has filesz ({p_filesz}) > memsz ({p_memsz})"
            ));
        }
        if (p_flags & PF_W) != 0 && (p_flags & PF_X) != 0 {
            return Err(format!(
                "PT_LOAD #{idx} violates W^X (flags={p_flags:#x}, vaddr={p_vaddr:#x})"
            ));
        }
        let file_end = p_offset
            .checked_add(p_filesz)
            .ok_or_else(|| format!("PT_LOAD #{idx} file range overflow"))?;
        if file_end > bytes.len() as u64 {
            return Err(format!(
                "PT_LOAD #{idx} exceeds file size ({file_end} > {})",
                bytes.len()
            ));
        }
        let mem_end = p_vaddr
            .checked_add(p_memsz)
            .ok_or_else(|| format!("PT_LOAD #{idx} virtual range overflow"))?;
        if mem_end > USER_ADDR_LIMIT {
            return Err(format!(
                "PT_LOAD #{idx} escapes user range (end={mem_end:#x})"
            ));
        }
        if p_align != 0 && !p_align.is_power_of_two() {
            return Err(format!("PT_LOAD #{idx} has non-power-of-two align {p_align}"));
        }
        if p_align > 1 && (p_vaddr % p_align) != (p_offset % p_align) {
            return Err(format!(
                "PT_LOAD #{idx} misaligned: vaddr={p_vaddr:#x} offset={p_offset:#x} align={p_align:#x}"
            ));
        }

        if p_memsz > 0 && (p_flags & PF_X) != 0 && e_entry >= p_vaddr && e_entry < mem_end {
            entry_in_exec_segment = true;
        }

        for prev in &load_segments {
            let prev: &SegmentInfo = prev;
            if p_memsz > 0 && prev.memsz > 0 {
                let prev_end = prev.vaddr + prev.memsz;
                if p_vaddr < prev_end && prev.vaddr < mem_end {
                    return Err(format!(
                        "PT_LOAD segments overlap: [{:#x}..{:#x}) and [{:#x}..{:#x})",
                        prev.vaddr, prev_end, p_vaddr, mem_end
                    ));
                }
            }
        }

        load_segments.push(SegmentInfo {
            vaddr: p_vaddr,
            offset: p_offset,
            filesz: p_filesz,
            memsz: p_memsz,
            flags: p_flags,
            align: p_align,
        });
    }

    if load_segments.is_empty() {
        return Err("ELF has no PT_LOAD segments".to_string());
    }
    if !entry_in_exec_segment {
        return Err(format!(
            "entry point {e_entry:#x} is not inside an executable PT_LOAD segment"
        ));
    }

    Ok(ElfReport {
        entry: e_entry,
        file_size: bytes.len(),
        load_segments,
    })
}

fn read_u16(bytes: &[u8], offset: usize) -> Result<u16, String> {
    let slice = bytes
        .get(offset..offset + 2)
        .ok_or_else(|| "unexpected EOF reading u16".to_string())?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, String> {
    let slice = bytes
        .get(offset..offset + 4)
        .ok_or_else(|| "unexpected EOF reading u32".to_string())?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_u64(bytes: &[u8], offset: usize) -> Result<u64, String> {
    let slice = bytes
        .get(offset..offset + 8)
        .ok_or_else(|| "unexpected EOF reading u64".to_string())?;
    Ok(u64::from_le_bytes([
        slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_test_elf(segments: &[SegmentInfo], entry: u64, file_len: usize) -> Vec<u8> {
        let phoff = 64usize;
        let min_len = phoff + segments.len() * 56;
        let mut buf = vec![0u8; file_len.max(min_len)];
        buf[0..4].copy_from_slice(&ELF_MAGIC);
        buf[4] = ELF_CLASS_64;
        buf[5] = ELF_DATA_LSB;
        buf[6] = ELF_VERSION_CURRENT;
        buf[16..18].copy_from_slice(&ET_EXEC.to_le_bytes());
        buf[18..20].copy_from_slice(&EM_X86_64.to_le_bytes());
        buf[20..24].copy_from_slice(&1u32.to_le_bytes());
        buf[24..32].copy_from_slice(&entry.to_le_bytes());
        buf[32..40].copy_from_slice(&(phoff as u64).to_le_bytes());
        buf[52..54].copy_from_slice(&64u16.to_le_bytes());
        buf[54..56].copy_from_slice(&56u16.to_le_bytes());
        buf[56..58].copy_from_slice(&(segments.len() as u16).to_le_bytes());

        for (i, seg) in segments.iter().enumerate() {
            let base = phoff + i * 56;
            buf[base..base + 4].copy_from_slice(&PT_LOAD.to_le_bytes());
            buf[base + 4..base + 8].copy_from_slice(&seg.flags.to_le_bytes());
            buf[base + 8..base + 16].copy_from_slice(&seg.offset.to_le_bytes());
            buf[base + 16..base + 24].copy_from_slice(&seg.vaddr.to_le_bytes());
            buf[base + 32..base + 40].copy_from_slice(&seg.filesz.to_le_bytes());
            buf[base + 40..base + 48].copy_from_slice(&seg.memsz.to_le_bytes());
            buf[base + 48..base + 56].copy_from_slice(&seg.align.to_le_bytes());
        }
        buf
    }

    #[test]
    fn accepts_valid_wx_elf64() {
        let segs = [
            SegmentInfo {
                vaddr: 0x40_0000,
                offset: 0x1000,
                filesz: 0x200,
                memsz: 0x200,
                flags: PF_R | PF_X,
                align: 0x1000,
            },
            SegmentInfo {
                vaddr: 0x40_1000,
                offset: 0x2000,
                filesz: 0x100,
                memsz: 0x4000,
                flags: PF_R | PF_W,
                align: 0x1000,
            },
        ];
        let elf = build_test_elf(&segs, 0x40_0000, 0x3000);
        let report = validate_elf64(&elf).expect("valid elf");
        assert_eq!(report.entry, 0x40_0000);
        assert_eq!(report.load_segments.len(), 2);
        assert_eq!(report.load_segments[0].perm_string(), "R-X");
        assert_eq!(report.load_segments[1].perm_string(), "RW-");
    }

    #[test]
    fn rejects_bad_magic_and_wx_violation() {
        let bad = vec![0u8; 128];
        assert!(validate_elf64(&bad).is_err());

        let rwx = [SegmentInfo {
            vaddr: 0x40_0000,
            offset: 0x1000,
            filesz: 0x100,
            memsz: 0x100,
            flags: PF_R | PF_W | PF_X,
            align: 0x1000,
        }];
        let elf = build_test_elf(&rwx, 0x40_0000, 0x2000);
        assert!(validate_elf64(&elf).is_err());
    }

    #[test]
    fn rejects_kernel_entry_overlap_and_bad_sizes() {
        let kernel_seg = [SegmentInfo {
            vaddr: 0xFFFF_FFFF_8000_0000,
            offset: 0x1000,
            filesz: 0x100,
            memsz: 0x100,
            flags: PF_R | PF_X,
            align: 0x1000,
        }];
        let elf_kernel = build_test_elf(&kernel_seg, 0xFFFF_FFFF_8000_0000, 0x2000);
        assert!(validate_elf64(&elf_kernel).is_err());

        let overlap = [
            SegmentInfo {
                vaddr: 0x40_0000,
                offset: 0x1000,
                filesz: 0x100,
                memsz: 0x2000,
                flags: PF_R | PF_X,
                align: 0x1000,
            },
            SegmentInfo {
                vaddr: 0x40_1000,
                offset: 0x2000,
                filesz: 0x100,
                memsz: 0x100,
                flags: PF_R | PF_W,
                align: 0x1000,
            },
        ];
        let elf_overlap = build_test_elf(&overlap, 0x40_0000, 0x3000);
        assert!(validate_elf64(&elf_overlap).is_err());

        let bad_sz = [SegmentInfo {
            vaddr: 0x40_0000,
            offset: 0x1000,
            filesz: 0x200,
            memsz: 0x100,
            flags: PF_R | PF_X,
            align: 0x1000,
        }];
        let elf_sz = build_test_elf(&bad_sz, 0x40_0000, 0x2000);
        assert!(validate_elf64(&elf_sz).is_err());
    }
}
