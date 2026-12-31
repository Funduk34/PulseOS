mod elf;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const KERNEL_DIR_ENV: &str = "FERRUM_KERNEL_DIR";
const USER_TARGET: &str = "x86_64-unknown-none";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("check") => run_check(),
        Some("build") => run_build(),
        Some("stage") => run_stage(),
        Some("sim") => run_sim(&args[1..]),
        _ => {
            eprintln!("usage: cargo xtask <check|build|stage|sim>");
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

fn desktop_elf_path(root: &Path) -> PathBuf {
    root.join("target")
        .join(USER_TARGET)
        .join("debug")
        .join("desktop")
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

fn validate_desktop_elf(root: &Path) -> Result<PathBuf, String> {
    let elf_path = desktop_elf_path(root);
    let bytes = fs::read(&elf_path)
        .map_err(|e| format!("failed to read {}: {e}", elf_path.display()))?;
    let report = elf::validate_elf64(&bytes)
        .map_err(|e| format!("invalid desktop ELF64 ({}): {e}", elf_path.display()))?;

    println!(
        "elf64 ok: {} ({} bytes, entry={:#x}, segments={})",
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

    Ok(elf_path)
}

fn build_target_crates(root: &Path) -> Result<(), String> {
    run_cargo(
        root,
        &[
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
            "--target",
            USER_TARGET,
        ],
        "os crates and desktop target build",
    )
}

fn run_build() -> Result<(), String> {
    let root = workspace_root();
    build_target_crates(&root)?;
    let _ = validate_desktop_elf(&root)?;
    run_cargo(&root, &["build", "-p", "pulse-sim"], "pulse-sim build")?;
    let kernel_dir = resolve_ferrum_kernel_dir(&root)?;
    println!("ferrum-kernel: {}", kernel_dir.display());
    println!("build ok");
    Ok(())
}

fn run_stage() -> Result<(), String> {
    let root = workspace_root();
    build_target_crates(&root)?;
    let desktop_path = validate_desktop_elf(&root)?;
    let kernel_dir = resolve_ferrum_kernel_dir(&root)?;

    let esp_dir = root.join("target").join("esp");
    let efi_boot_dir = esp_dir.join("EFI").join("BOOT");
    let boot_dir = esp_dir.join("boot");
    fs::create_dir_all(&efi_boot_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(&boot_dir).map_err(|e| e.to_string())?;

    let limine_conf = root.join("limine.conf");
    fs::copy(&limine_conf, esp_dir.join("limine.conf"))
        .map_err(|e| format!("failed to copy limine.conf: {e}"))?;
    fs::copy(&desktop_path, boot_dir.join("desktop"))
        .map_err(|e| format!("failed to copy desktop elf: {e}"))?;

    let kernel_bin = kernel_dir
        .join("target")
        .join(USER_TARGET)
        .join("debug")
        .join("kernel");
    if kernel_bin.is_file() {
        fs::copy(&kernel_bin, boot_dir.join("kernel"))
            .map_err(|e| format!("failed to copy kernel binary: {e}"))?;
        println!("staged kernel: {}", boot_dir.join("kernel").display());
    } else {
        println!(
            "note: prebuilt kernel not found at {} (build ferrum-kernel first to copy it)",
            kernel_bin.display()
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

    println!("staged desktop: {}", boot_dir.join("desktop").display());
    println!("staged esp:     {}", esp_dir.display());
    println!("stage ok");
    Ok(())
}

fn run_check() -> Result<(), String> {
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
    build_target_crates(&root)?;
    let _ = validate_desktop_elf(&root)?;
    run_cargo(&root, &["check", "-p", "pulse-sim"], "pulse-sim check")?;
    let kernel_dir = resolve_ferrum_kernel_dir(&root)?;
    println!("ferrum-kernel: {}", kernel_dir.display());
    println!("check ok");
    Ok(())
}

fn run_sim(extra_args: &[String]) -> Result<(), String> {
    let root = workspace_root();
    let mut cmd = Command::new(cargo_bin());
    cmd.current_dir(&root)
        .args(["run", "-p", "pulse-sim", "--"]);
    cmd.args(extra_args);
    let status = cmd
        .status()
        .map_err(|e| format!("failed to start pulse-sim: {e}"))?;
    if !status.success() {
        return Err("pulse-sim failed".to_string());
    }
    Ok(())
}
