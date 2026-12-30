use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const KERNEL_DIR_ENV: &str = "FERRUM_KERNEL_DIR";
const USER_TARGET: &str = "x86_64-unknown-none";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("check") => run_check(),
        Some("build") => run_build(),
        Some("sim") => run_sim(&args[1..]),
        _ => {
            eprintln!("usage: cargo xtask <check|build|sim>");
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

fn run_build() -> Result<(), String> {
    let root = workspace_root();
    run_cargo(
        &root,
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
    )?;
    run_cargo(&root, &["build", "-p", "pulse-sim"], "pulse-sim build")?;
    let kernel_dir = resolve_ferrum_kernel_dir(&root)?;
    println!("ferrum-kernel: {}", kernel_dir.display());
    println!("desktop elf: {}", root.join("target").join(USER_TARGET).join("debug").join("desktop").display());
    println!("build ok");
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
        ],
        "os crates host tests",
    )?;
    run_cargo(
        &root,
        &[
            "check",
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
        "os crates and desktop target check",
    )?;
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
