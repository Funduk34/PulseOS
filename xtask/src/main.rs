mod elf;
mod tar;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const KERNEL_DIR_ENV: &str = "FERRUM_KERNEL_DIR";
const USER_TARGET: &str = "x86_64-unknown-none";
const QEMU_DEFAULT_PATH: &str = r"C:\Program Files\qemu\qemu-system-x86_64.exe";
const OVMF_DEFAULT_PATH: &str = r"C:\Program Files\qemu\share\edk2-x86_64-code.fd";

const WELCOME_TXT: &[u8] = b"Welcome to PulseOS v1.0.0\n\nRunning in Ring 3 on ferrum-kernel v1.0.0.\nBatch present, writable RAMFS overlay, IPC & SHM.\nTry Task Manager (Shm / Crash), Notes Save, and 'bench_fb'!\n";
const ABOUT_TXT: &[u8] = b"PulseOS v1.0.0\nArch   : x86_64 (no_std, zero external crates)\nKernel : ferrum-kernel v1.0.0 (frozen ABI, W^X, SMEP/SMAP)\nDisplay: XRGB8888 compositor + SYS_FB_PRESENT_BATCH\nApps   : desktop, hello, crash_test, bench, shm_client\n";
const ROADMAP_TXT: &[u8] = b"PulseOS Milestones\n\n[x] v0.1 - pulse-abi, pulse-gfx, pulse-ui, ELF64\n[x] v0.2 - targeted redraw, culling, release LTO\n[x] v0.3 - mmap backbuffer, initrd VFS, Files, Terminal\n[x] v0.4 - 8x16 font, resize/max/min, themes, Notes\n[x] v0.5 - multi-process apps, Task Manager, RTC, crash demo\n[x] v1.0 - batch present, RAMFS overlay, IPC/SHM client\n";
const SHORTCUTS_TXT: &[u8] = b"Shortcuts\n\nF1-F4   : Welcome, SysInfo, Files, Terminal\nDblClk  : Maximize / restore window\nUp/Down : Terminal command history\nTab     : Complete cmd/file or cycle focus\nCtrl+L  : Clear terminal\nWheel   : Scroll Files / Terminal\nEsc     : Exit\n";

const USER_APPS: [&str; 5] = ["desktop", "hello", "crash_test", "bench", "shm_client"];

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let release = args.iter().skip(1).any(|arg| arg == "--release");
    let result = match args.first().map(String::as_str) {
        Some("check") => run_check(release),
        Some("build") => run_build(release),
        Some("stage") => run_stage(release).map(|_| ()),
        Some("run") => run_qemu(release),
        Some("sim") => {
            let extra: Vec<String> = args[1..].to_vec();
            run_sim(&extra)
        }
        _ => {
            eprintln!("usage: cargo xtask <check|build|stage|run|sim> [--release]");
            Ok(())
        }
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("xtask error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask must sit in workspace root")
        .to_path_buf()
}

fn profile_dir(release: bool) -> &'static str {
    if release { "release" } else { "debug" }
}

fn user_app_elf_path(root: &Path, name: &str, release: bool) -> PathBuf {
    root.join("target")
        .join(USER_TARGET)
        .join(profile_dir(release))
        .join(name)
}

fn resolve_ferrum_kernel_dir(root: &Path) -> Result<PathBuf, String> {
    let candidate = match env::var_os(KERNEL_DIR_ENV) {
        Some(value) if !value.is_empty() => PathBuf::from(value),
        _ => root
            .parent()
            .ok_or_else(|| "workspace has no parent directory".to_string())?
            .join("ferrum-kernel"),
    };

    if !candidate.is_dir() {
        return Err(format!(
            "ferrum-kernel directory not found at {} (set {KERNEL_DIR_ENV} to override)",
            candidate.display()
        ));
    }

    let required = ["Cargo.toml", "limine.conf", "kernel/Cargo.toml"];
    for rel in required {
        let path = candidate.join(rel);
        if !path.is_file() {
            return Err(format!(
                "missing expected ferrum-kernel file: {}",
                path.display()
            ));
        }
    }

    Ok(candidate)
}

fn cargo_bin() -> String {
    env::var("CARGO").unwrap_or_else(|_| "cargo".to_string())
}

fn run_cargo(root: &Path, args: &[&str], label: &str) -> Result<(), String> {
    let status = Command::new(cargo_bin())
        .current_dir(root)
        .args(args)
        .status()
        .map_err(|e| format!("failed to start cargo for {label}: {e}"))?;

    if !status.success() {
        return Err(format!("{label} failed"));
    }

    Ok(())
}

fn validate_user_elf(root: &Path, name: &str, release: bool) -> Result<(PathBuf, Vec<u8>), String> {
    let elf_path = user_app_elf_path(root, name, release);
    let bytes = fs::read(&elf_path)
        .map_err(|e| format!("failed to read {}: {e}", elf_path.display()))?;
    let report = elf::validate_elf64(&bytes)
        .map_err(|e| format!("invalid {name} ELF64 ({}): {e}", elf_path.display()))?;

    println!(
        "elf64 ok [{}:{}]: {} ({} bytes, entry={:#x}, segments={})",
        name,
        profile_dir(release),
        elf_path.display(),
        report.file_size,
        report.entry,
        report.load_segments.len()
    );
    for (idx, seg) in report.load_segments.iter().enumerate() {
        println!(
            "  load[{idx}]: vaddr={:#010x} offset={:#08x} filesz={:#08x} memsz={:#08x} flags={} align={:#x}",
            seg.vaddr,
            seg.offset,
            seg.filesz,
            seg.memsz,
            seg.perm_string(),
            seg.align
        );
    }

    Ok((elf_path, bytes))
}

fn validate_all_user_elfs(root: &Path, release: bool) -> Result<Vec<(&'static str, Vec<u8>)>, String> {
    let mut apps = Vec::with_capacity(USER_APPS.len());
    for name in USER_APPS {
        let (_path, bytes) = validate_user_elf(root, name, release)?;
        apps.push((name, bytes));
    }
    Ok(apps)
}

fn build_initrd(apps: &[(&'static str, Vec<u8>)]) -> Result<Vec<u8>, String> {
    let mut archive = tar::TarArchive::new();
    for (name, bytes) in apps {
        archive.add_file(name, bytes)?;
    }
    archive.add_file("welcome.txt", WELCOME_TXT)?;
    archive.add_file("about.txt", ABOUT_TXT)?;
    archive.add_dir("notes")?;
    archive.add_file("notes/roadmap.txt", ROADMAP_TXT)?;
    archive.add_file("notes/shortcuts.txt", SHORTCUTS_TXT)?;
    Ok(archive.finish())
}

fn build_target_crates(root: &Path, release: bool) -> Result<(), String> {
    let mut args = vec![
        "build",
        "-p",
        "pulse-abi",
        "-p",
        "pulse-gfx",
        "-p",
        "pulse-ui",
        "-p",
        "pulse-rt",
        "-p",
        "desktop",
        "-p",
        "hello",
        "-p",
        "crash_test",
        "-p",
        "bench",
        "-p",
        "shm_client",
        "--target",
        USER_TARGET,
    ];
    if release {
        args.push("--release");
    }
    run_cargo(root, &args, "os crates and user apps target build")
}

fn run_build(release: bool) -> Result<(), String> {
    let root = workspace_root();
    build_target_crates(&root, release)?;
    let _ = validate_all_user_elfs(&root, release)?;
    let mut sim_args = vec!["build", "-p", "pulse-sim"];
    if release {
        sim_args.push("--release");
    }
    run_cargo(&root, &sim_args, "pulse-sim build")?;
    let kernel_dir = resolve_ferrum_kernel_dir(&root)?;
    println!("ferrum-kernel: {}", kernel_dir.display());
    println!("build ok [{}]", profile_dir(release));
    Ok(())
}

fn resolve_kernel_bin(kernel_dir: &Path, release: bool) -> Option<PathBuf> {
    let rel_path = kernel_dir
        .join("target")
        .join(USER_TARGET)
        .join("release")
        .join("kernel");
    let dbg_path = kernel_dir
        .join("target")
        .join(USER_TARGET)
        .join("debug")
        .join("kernel");

    if release && rel_path.is_file() {
        if dbg_path.is_file()
            && let (Ok(rel_meta), Ok(dbg_meta)) = (fs::metadata(&rel_path), fs::metadata(&dbg_path))
            && let (Ok(rel_time), Ok(dbg_time)) = (rel_meta.modified(), dbg_meta.modified())
            && dbg_time > rel_time
        {
            println!("note: ferrum-kernel release binary is older than debug, using newer debug");
            return Some(dbg_path);
        }
        return Some(rel_path);
    }

    if dbg_path.is_file() {
        Some(dbg_path)
    } else if rel_path.is_file() {
        Some(rel_path)
    } else {
        None
    }
}

fn run_stage(release: bool) -> Result<PathBuf, String> {
    let root = workspace_root();
    build_target_crates(&root, release)?;
    let apps = validate_all_user_elfs(&root, release)?;
    let initrd_bytes = build_initrd(&apps)?;
    let kernel_dir = resolve_ferrum_kernel_dir(&root)?;

    let esp_dir = root.join("target").join("esp");
    let efi_boot_dir = esp_dir.join("EFI").join("BOOT");
    let boot_dir = esp_dir.join("boot");
    fs::create_dir_all(&efi_boot_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(&boot_dir).map_err(|e| e.to_string())?;

    let _ = fs::remove_file(boot_dir.join("desktop"));
    let limine_conf = root.join("limine.conf");
    fs::copy(&limine_conf, esp_dir.join("limine.conf"))
        .map_err(|e| format!("failed to copy limine.conf: {e}"))?;
    let initrd_path = boot_dir.join("initrd");
    fs::write(&initrd_path, &initrd_bytes)
        .map_err(|e| format!("failed to write initrd: {e}"))?;

    if let Some(kernel_bin) = resolve_kernel_bin(&kernel_dir, release) {
        fs::copy(&kernel_bin, boot_dir.join("kernel"))
            .map_err(|e| format!("failed to copy kernel binary: {e}"))?;
        println!("staged kernel: {}", kernel_bin.display());
    } else {
        println!(
            "note: prebuilt kernel not found in {} (build ferrum-kernel first)",
            kernel_dir.display()
        );
    }

    let limine_efi = kernel_dir.join("target").join("limine").join("BOOTX64.EFI");
    if limine_efi.is_file() {
        fs::copy(&limine_efi, efi_boot_dir.join("BOOTX64.EFI"))
            .map_err(|e| format!("failed to copy BOOTX64.EFI: {e}"))?;
        println!("staged efi:    {}", efi_boot_dir.join("BOOTX64.EFI").display());
    } else {
        println!(
            "note: BOOTX64.EFI not found at {} (run cargo xtask build in ferrum-kernel to fetch it)",
            limine_efi.display()
        );
    }

    println!(
        "staged initrd: {} ({} bytes)",
        initrd_path.display(),
        initrd_bytes.len()
    );
    println!("staged esp:    {}", esp_dir.display());
    println!("stage ok [{}]", profile_dir(release));
    Ok(esp_dir)
}

fn find_qemu() -> PathBuf {
    let default = PathBuf::from(QEMU_DEFAULT_PATH);
    if default.exists() {
        default
    } else {
        PathBuf::from("qemu-system-x86_64")
    }
}

fn run_qemu(release: bool) -> Result<(), String> {
    let root = workspace_root();
    let esp_dir = run_stage(release)?;
    for rel in ["boot/kernel", "boot/initrd", "EFI/BOOT/BOOTX64.EFI"] {
        let path = esp_dir.join(rel);
        if !path.is_file() {
            return Err(format!("missing staged boot file: {}", path.display()));
        }
    }
    let ovmf = PathBuf::from(OVMF_DEFAULT_PATH);
    if !ovmf.exists() {
        return Err(format!("OVMF firmware not found at {}", ovmf.display()));
    }

    let pflash_arg = format!("if=pflash,format=raw,readonly=on,file={}", ovmf.display());
    let drive_arg = "format=raw,file=fat:rw:target/esp";

    let status = Command::new(find_qemu())
        .current_dir(&root)
        .args([
            "-M",
            "q35",
            "-m",
            "256M",
            "-cpu",
            "max",
            "-serial",
            "stdio",
            "-no-reboot",
            "-drive",
        ])
        .arg(pflash_arg)
        .arg("-drive")
        .arg(drive_arg)
        .status()
        .map_err(|e| format!("failed to start qemu: {e}"))?;

    if !status.success() {
        return Err(format!("qemu exited with status {status}"));
    }

    Ok(())
}

fn run_check(release: bool) -> Result<(), String> {
    let root = workspace_root();
    run_cargo(
        &root,
        &[
            "test",
            "-p",
            "pulse-abi",
            "-p",
            "pulse-gfx",
            "-p",
            "pulse-ui",
            "-p",
            "pulse-rt",
            "-p",
            "xtask",
        ],
        "workspace host tests",
    )?;
    build_target_crates(&root, release)?;
    let _ = validate_all_user_elfs(&root, release)?;
    let mut sim_args = vec!["check", "-p", "pulse-sim"];
    if release {
        sim_args.push("--release");
    }
    run_cargo(&root, &sim_args, "pulse-sim check")?;
    let kernel_dir = resolve_ferrum_kernel_dir(&root)?;
    println!("ferrum-kernel: {}", kernel_dir.display());
    println!("check ok [{}]", profile_dir(release));
    Ok(())
}

fn run_sim(extra_args: &[String]) -> Result<(), String> {
    let root = workspace_root();
    let mut release = false;
    let mut pass_args = Vec::new();
    for arg in extra_args {
        if arg == "--release" {
            release = true;
        } else {
            pass_args.push(arg.as_str());
        }
    }
    let mut cmd = Command::new(cargo_bin());
    cmd.current_dir(&root).args(["run", "-p", "pulse-sim"]);
    if release {
        cmd.arg("--release");
    }
    cmd.arg("--").args(pass_args);
    let status = cmd
        .status()
        .map_err(|e| format!("failed to start pulse-sim: {e}"))?;
    if !status.success() {
        return Err("pulse-sim failed".to_string());
    }
    Ok(())
}
