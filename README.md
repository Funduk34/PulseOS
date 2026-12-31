<div align="center">

<h1>PulseOS</h1>

<p><strong>Userspace <code>x86_64</code> operating system and graphical desktop written in pure <code>no_std</code> Rust</strong></p>

<p>
  <img src="https://img.shields.io/badge/version-v0.2.0-e05a33?style=flat-square" alt="version v0.2.0">
  <img src="https://img.shields.io/badge/arch-x86__64-12151c?style=flat-square" alt="arch x86_64">
  <img src="https://img.shields.io/badge/rust-edition%202024%20%7C%20no__std-dea584?style=flat-square&logo=rust&logoColor=12151c" alt="rust edition 2024 no_std">
  <img src="https://img.shields.io/badge/kernel-ferrum%20v0.2.0-2563eb?style=flat-square" alt="kernel ferrum v0.2.0">
  <img src="https://img.shields.io/badge/ring%203-ELF64%20W%5EX-16a34a?style=flat-square" alt="ring 3 ELF64 W^X">
  <img src="https://img.shields.io/badge/deps-zero%20crates-475569?style=flat-square" alt="deps zero crates">
</p>

</div>

---

## Screenshot

<div align="center">
  <img src="assets/pulseos-desktop.png" alt="PulseOS Desktop running in Ring 3 on ferrum-kernel v0.2.0" width="900">
  <br>
  <sub><code>apps/desktop</code> running in Ring 3 (isolated <code>CR3</code>) on <code>ferrum-kernel v0.2.0</code> inside QEMU — <code>1280x800</code> framebuffer, dirty-rect updates, <code>IRQ1</code> keyboard, <code>IRQ12</code> PS/2 mouse, and <code>PIT</code> uptime.</sub>
</div>

---

## Architecture

PulseOS separates userspace libraries from the kernel through a minimal, explicit ABI. The exact same `no_std` graphics and windowing code powers both the Ring 3 `ELF64` binary and the native Windows preview host.

```mermaid
flowchart TB
    subgraph Userspace["PulseOS (no_std, zero heap, zero external crates)"]
        APP["apps/desktop (ELF64 Ring 3)"]
        SIM["sim/pulse-sim (Win32 FFI preview)"]
        UI["crates/pulse-ui (Desktop, windows, cursor, focus)"]
        GFX["crates/pulse-gfx (XRGB8888, alpha, font, dirty rects)"]
        RT["crates/pulse-rt (Intel asm syscall runtime)"]
        ABI["crates/pulse-abi (ABI structs and syscall IDs)"]
    end

    subgraph Kernel["ferrum-kernel v0.2.0 (Ring 0)"]
        SYS["syscall / sysretq (FB, input, timer, yield)"]
        HW["Limine UEFI · GOP Framebuffer · PS/2 · PIT"]
    end

    APP --> UI
    APP --> RT
    SIM --> UI
    UI --> GFX
    GFX --> ABI
    RT --> ABI
    RT <--> SYS
    SYS --> HW
```

---

## Workspace Crates

| Path | Role |
| :--- | :--- |
| `crates/pulse-abi` | `#[repr(C)]` ABI contract: `FbInfo`, `DamageRect`, `PixelFormat`, `InputEvent`, `KeyCode`, `Modifiers`, `PointerButtons`, and syscall numbers |
| `crates/pulse-gfx` | `no_std` software renderer: `XRGB8888` `Surface` with explicit `stride`, clipping, Porter-Duff alpha blending, single-span rounded rects, fast `scale=1` 8x8 ASCII font, Bresenham lines, and stack-backed `DirtyRegions` |
| `crates/pulse-ui` | Desktop environment: gradient wallpaper, toggleable grid, top panel with window chips, `12x18` software cursor, targeted row invalidation, occlusion culling, `RuntimeMode`, focus/z-order, and draggable windows |
| `crates/pulse-rt` | Ring 3 runtime with Intel-syntax `syscall0`..`syscall3` wrappers, chunked `SYS_WRITE` logging, `DebugConsole`, and `fb_info`/`fb_present`/`poll_event` helpers |
| `apps/desktop` | `x86_64-unknown-none` `ET_EXEC` `ELF64` binary linked at `0x00400000` with strict `W^X` segments (`56.2 KiB` in release) |
| `sim/pulse-sim` | Native Windows preview window using minimal Win32 FFI (`user32`, `gdi32`, `kernel32`) and top-down `SetDIBitsToDevice` |
| `xtask` | Workspace orchestration: host tests (24), cross-target build, strict `ELF64` `W^X` validator, ESP staging, and QEMU launcher |

---

## Quick Start

Prerequisites: Rust stable (`edition 2024`), `x86_64-unknown-none` target, sibling `ferrum-kernel v0.2.0` at `../ferrum-kernel` (override with `FERRUM_KERNEL_DIR`), and QEMU + OVMF for bare-metal boot.

Boot PulseOS live in Ring 3 on `ferrum-kernel v0.2.0` in QEMU (optimized release build):

```powershell
cargo xtask run --release
```

Launch the native Windows preview (no QEMU required):

```powershell
cargo xtask sim --release
```

Run all tests, cross-target builds, and `ELF64` validation:

```powershell
cargo xtask check --release
```

| Command | Action |
| :--- | :--- |
| `cargo xtask run [--release]` | Stages `target/esp` with validated `desktop` and launches QEMU (`-M q35 -m 256M -cpu max -serial stdio`) |
| `cargo xtask stage [--release]` | Stages `limine.conf`, validated `boot/desktop`, and prebuilt `boot/kernel` + `BOOTX64.EFI` into `target/esp` |
| `cargo xtask check [--release]` | Runs all 24 host unit tests, builds target crates, validates `desktop` `ELF64`, checks `pulse-sim` and `ferrum-kernel` path |
| `cargo xtask build [--release]` | Builds all `x86_64-unknown-none` crates, validates `desktop` `ELF64`, and builds `pulse-sim` |
| `cargo xtask sim [--release]` | Opens the `1024x640` live Win32 preview (`--smoke` exits after initial frames) |

---

## Controls

| Input | Action |
| :--- | :--- |
| Drag title bar | Move window (clamped below top panel) |
| Click window | Focus and bring to front |
| Close button (`x`) | Hide window |
| Top bar chips / `F1`, `F2` | Reopen and focus window |
| `Tab` | Cycle focus |
| `R` | Force full redraw |
| `Esc` | Quit |

Inside QEMU, click the window to grab the PS/2 mouse and press `Ctrl+Alt+G` to release it.

---

## Desktop ELF64 Layout (`v0.2.0`)

Built with `apps/desktop/linker.ld` (`ENTRY(_start)`, base `0x00400000`, `4 KiB` aligned, strict `W^X`, release thin-LTO profile — `57,512` bytes on disk vs `1,113,848` bytes in debug):

| Segment | Virtual Address | File Offset | File Size | Memory Size | Flags |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `load[0]` (`.text`) | `0x00400000` | `0x001000` | `0x008cd5` | `0x008cd5` | `R-X` |
| `load[1]` (`.rodata`) | `0x00409000` | `0x00a000` | `0x001098` | `0x001098` | `R--` |
| `load[2]` (`.data`, `.got`, `.bss`) | `0x0040b000` | `0x00c000` | `0x000048` | `0x3e8048` | `RW-` |

---

## Syscall ABI (`ferrum-kernel v0.2.0`)

Registers: `rax` = syscall number, `rdi` = `arg1`, `rsi` = `arg2`, `rdx` = `arg3`, `r10` = `arg4`, return value in `rax` (`u64::MAX` on error).

| Number | Name | Signature | Behavior |
| ---: | --- | --- | --- |
| `1` | `SYS_WRITE` | `(ptr, len)` | Writes up to `4096` sanitized bytes to `COM1` |
| `24` | `SYS_YIELD` | `()` | Sleeps atomically (`sti; hlt; cli`) until the next IRQ |
| `60` | `SYS_EXIT` | `(code)` | Exits Ring 3 back to kernel with `code` |
| `228` | `SYS_TICKS` | `()` | Returns `PIT` (`100 Hz`) ticks since boot |
| `256` | `SYS_FB_INFO` | `(info_ptr)` | Writes `FbInfo` (`width`, `height`, `stride_bytes`, `PixelFormat`) |
| `257` | `SYS_FB_PRESENT` | `(src_ptr, stride_px, rect_ptr)` | Copies validated `DamageRect` rows into the framebuffer |
| `258` | `SYS_POLL_EVENT` | `(event_ptr)` | Pops `InputEvent` (`1` = written, `0` = empty, `u64::MAX` = error) |

---

## Repository Layout

```text
PulseOS/
├── .cargo/config.toml
├── Cargo.toml
├── limine.conf
├── assets/
│   └── pulseos-desktop.png
├── apps/
│   └── desktop/
│       ├── build.rs
│       ├── linker.ld
│       └── src/main.rs
├── crates/
│   ├── pulse-abi/src/lib.rs
│   ├── pulse-gfx/src/
│   │   ├── color.rs
│   │   ├── font.rs
│   │   ├── lib.rs
│   │   ├── rect.rs
│   │   └── surface.rs
│   ├── pulse-rt/src/
│   │   ├── lib.rs
│   │   └── syscall.rs
│   └── pulse-ui/src/
│       ├── cursor.rs
│       ├── desktop.rs
│       ├── lib.rs
│       ├── theme.rs
│       └── window.rs
├── sim/
│   └── pulse-sim/src/
│       ├── main.rs
│       └── win32.rs
└── xtask/
    └── src/
        ├── elf.rs
        └── main.rs
```

---

<div align="center">
  <sub><strong>PulseOS</strong> · <code>v0.2.0</code> · <code>x86_64</code> · powered by <code>ferrum-kernel</code></sub>
</div>
