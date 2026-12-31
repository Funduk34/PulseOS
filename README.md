<div align="center">

<h1>PulseOS</h1>

<p><strong>Userspace <code>x86_64</code> operating system and graphical desktop written in pure <code>no_std</code> Rust</strong></p>

<p>
  <img src="https://img.shields.io/badge/version-v0.4.0-e05a33?style=flat-square" alt="version v0.4.0">
  <img src="https://img.shields.io/badge/arch-x86__64-12151c?style=flat-square" alt="arch x86_64">
  <img src="https://img.shields.io/badge/rust-edition%202024%20%7C%20no__std-dea584?style=flat-square&logo=rust&logoColor=12151c" alt="rust edition 2024 no_std">
  <img src="https://img.shields.io/badge/kernel-ferrum%20v0.3.0-2563eb?style=flat-square" alt="kernel ferrum v0.3.0">
  <img src="https://img.shields.io/badge/ring%203-ELF64%20W%5EX-16a34a?style=flat-square" alt="ring 3 ELF64 W^X">
  <img src="https://img.shields.io/badge/initrd-ustar%20VFS-7c3aed?style=flat-square" alt="initrd ustar VFS">
  <img src="https://img.shields.io/badge/deps-zero%20crates-475569?style=flat-square" alt="deps zero crates">
</p>

</div>

---

## Screenshot

<div align="center">
  <img src="assets/pulseos-desktop.png" alt="PulseOS Desktop running in Ring 3 on ferrum-kernel" width="900">
  <br>
  <sub><code>apps/desktop</code> running in Ring 3 (isolated <code>CR3</code>) on <code>ferrum-kernel v0.3.0</code> inside QEMU — dynamic <code>SYS_MMAP</code> backbuffer and wallpaper cache, <code>8x16</code> font, <code>PAT</code> write-combining framebuffer, <code>ustar</code> <code>initrd</code> VFS, dirty-rect updates, <code>IRQ1</code> keyboard, and <code>IRQ12</code> wheel mouse.</sub>
</div>

---

## Architecture

PulseOS separates userspace libraries from the kernel through a minimal, explicit syscall ABI. The exact same `no_std` graphics, UI, and `FsProvider` code runs both inside the Ring 3 `ELF64` binary (mounted from a POSIX `ustar` `initrd`) and in the native Windows preview host.

```mermaid
flowchart TB
    subgraph Userspace["PulseOS (no_std, zero heap, zero external crates)"]
        APP["apps/desktop (ELF64 Ring 3, SYS_MMAP buffers)"]
        SIM["sim/pulse-sim (Win32 FFI preview + mock FS)"]
        UI["crates/pulse-ui (WM, 6 apps, 3 themes, wallpaper cache)"]
        GFX["crates/pulse-gfx (XRGB8888, alpha, 8x8/8x16 font, dirty rects)"]
        RT["crates/pulse-rt (Intel asm syscall0..syscall4)"]
        ABI["crates/pulse-abi (ABI structs and syscall IDs)"]
    end

    subgraph Kernel["ferrum-kernel v0.3.0 (Ring 0)"]
        SYS["syscall / sysretq (FB, mmap, VFS, input, poweroff)"]
        HW["Limine UEFI · PAT WC Framebuffer · ustar initrd · PS/2 · PIT"]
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
| `crates/pulse-abi` | `#[repr(C)]` ABI contract: `FbInfo`, `DamageRect`, `PixelFormat`, `FsDirEntry`, `InputEvent`, `KeyCode`, `Modifiers`, `PointerButtons`, `PROT_*`, and syscall IDs |
| `crates/pulse-gfx` | `no_std` software renderer: `XRGB8888` `Surface` with explicit `stride`, clipping, Porter-Duff alpha blending, single-span rounded rects, `8x8` and smooth `8x16` ASCII fonts, Bresenham lines, and stack-backed `DirtyRegions` |
| `crates/pulse-ui` | Desktop environment and window manager: minimize/maximize/restore/resize, double-click title bar, wallpaper cache, 3 themes (`Dark`, `Ocean`, `Light`), `Welcome`, `System Info`, `Files`, `Terminal`, `Settings`, `Notes`, and `Power` button |
| `crates/pulse-rt` | Ring 3 runtime with Intel-syntax `syscall0`..`syscall4` wrappers (full clobber constraints), `mmap`/`munmap`, `fs_open`/`fs_read`/`fs_close`/`fs_readdir`, `poweroff`, and `DebugConsole` |
| `apps/desktop` | `x86_64-unknown-none` `ET_EXEC` `ELF64` binary (`0x00400000`, strict `W^X`, `124.0 KiB` release, `200 B` RW segment, dynamic `SYS_MMAP` backbuffer + wallpaper cache) |
| `sim/pulse-sim` | Native Windows preview window using minimal Win32 FFI (`user32`, `gdi32`, `kernel32`) and mock FS mirroring the `initrd` layout |
| `xtask` | Host tests (27), cross-target build, strict `ELF64` `W^X` validator, POSIX `ustar` `initrd` packer, ESP staging, and QEMU launcher |

---

## Built-in Windows & Terminal Commands

- **Welcome (`F1`):** Overview, interactive click counter, grid toggle
- **System Info (`F2`):** Live resolution, pointer, focus, last key, dirty rects, uptime, theme, and font
- **Files (`F3`):** Directory navigation, inline file viewer, mouse wheel scrolling
- **Terminal (`F4`):** Command history (`Up`/`Down`), inline cursor editing (`Left`/`Right`/`Home`/`End`/`Delete`), `Tab` completion, `Ctrl+L` clear, wheel scrolling
- **Settings:** Live theme switch (`Dark`, `Ocean`, `Light`), font switch (`8x16`, `8x8`), grid toggle, wallpaper cache readout
- **Notes:** In-memory scratchpad with keyboard editing and one-click loading from `initrd`

| Command | Action |
| :--- | :--- |
| `help` | List available commands |
| `ls [path]` | List directory entries from VFS (`initrd`) |
| `cat <file>` | Print text file contents |
| `clear` | Clear terminal scrollback |
| `ticks` | Show uptime in seconds |
| `grid` | Toggle background grid |
| `theme <dark\|ocean\|light>` | Switch desktop theme live |
| `font <8x16\|8x8>` | Switch text font live |
| `settings` / `notes` | Open `Settings` or `Notes` window |
| `uname` / `about` | Show PulseOS and kernel version info |
| `poweroff` | Shut down the machine (`SYS_POWEROFF`) |
| `exit` | Exit desktop (`SYS_EXIT`) |

---

## Quick Start

Prerequisites: Rust stable (`edition 2024`), `x86_64-unknown-none` target, sibling `ferrum-kernel` at `../ferrum-kernel` (override with `FERRUM_KERNEL_DIR`), and QEMU + OVMF for bare-metal boot.

Boot PulseOS live in Ring 3 on `ferrum-kernel` via `ustar` `initrd`:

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
| `cargo xtask run [--release]` | Stages `target/esp` with `boot/initrd` and launches QEMU (`-M q35 -m 256M -cpu max -serial stdio`) |
| `cargo xtask stage [--release]` | Builds and validates `desktop`, packs `ustar` `boot/initrd`, and copies `kernel` + `BOOTX64.EFI` into `target/esp` |
| `cargo xtask check [--release]` | Runs all 27 host unit tests, builds target crates, validates `desktop` `ELF64`, checks `pulse-sim` and `ferrum-kernel` path |
| `cargo xtask build [--release]` | Builds all `x86_64-unknown-none` crates, validates `desktop` `ELF64`, and builds `pulse-sim` |
| `cargo xtask sim [--release]` | Opens the `1024x640` live Win32 preview (`--smoke` exits after initial frames) |

---

## Controls

| Input | Action |
| :--- | :--- |
| Drag title bar | Move window (clamped below top panel) |
| Double-click title bar / `□` | Maximize or restore window |
| Drag bottom-right corner | Resize window (respects minimum size) |
| `_` / `×` | Minimize / close window |
| Top bar chips / `F1`–`F4` | Open and focus windows |
| `Power` button | Power off (`SYS_POWEROFF`) or quit preview |
| Mouse wheel | Scroll `Files` list/viewer and `Terminal` output |
| `Up` / `Down` (in `Terminal`) | Recall command history |
| `Tab` | Complete command/file in `Terminal`, or cycle window focus |
| `Ctrl+L` (in `Terminal`) | Clear scrollback |
| `R` | Force full redraw (outside text windows) |
| `Esc` | Exit |

Inside QEMU, click the window to grab the PS/2 mouse and press `Ctrl+Alt+G` to release it.

---

## Desktop ELF64 Layout (`v0.4.0`)

Built with `apps/desktop/linker.ld` (`ENTRY(_start)`, base `0x00400000`, `4 KiB` aligned, strict `W^X`, release thin-LTO profile — `126,952` bytes on disk, `initrd` archive `133,120` bytes):

| Segment | Virtual Address | File Offset | File Size | Memory Size | Flags |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `load[0]` (`.text`) | `0x00400000` | `0x001000` | `0x016aaf` | `0x016aaf` | `R-X` |
| `load[1]` (`.rodata`) | `0x00417000` | `0x018000` | `0x002abb` | `0x002abb` | `R--` |
| `load[2]` (`.data`, `.got`, `.bss`) | `0x0041a000` | `0x01b000` | `0x0000c8` | `0x0000c8` | `RW-` |

Both the display backbuffer and the wallpaper cache are allocated dynamically at startup via `SYS_MMAP`.

---

## Syscall ABI (`ferrum-kernel v0.3.0`)

Registers: `rax` = syscall number, `rdi` = `arg1`, `rsi` = `arg2`, `rdx` = `arg3`, `r10` = `arg4`, return value in `rax` (`u64::MAX` on error).

| Number | Name | Signature | Behavior |
| ---: | --- | --- | --- |
| `0` | `SYS_READ` | `(fd, buf, len)` | Reads from an open VFS file descriptor |
| `1` | `SYS_WRITE` | `(ptr, len)` | Writes up to `4096` sanitized bytes to `COM1` |
| `2` | `SYS_OPEN` | `(path, len)` | Opens a file in `initrd` VFS |
| `3` | `SYS_CLOSE` | `(fd)` | Closes an open file descriptor |
| `9` | `SYS_MMAP` | `(0, len, prot)` | Maps zeroed anonymous `W^X` user pages |
| `11` | `SYS_MUNMAP` | `(addr, len)` | Unmaps user pages and frees frames |
| `24` | `SYS_YIELD` | `()` | Sleeps atomically (`sti; hlt; cli`) until the next IRQ |
| `60` | `SYS_EXIT` | `(code)` | Exits Ring 3 back to kernel with `code` |
| `228` | `SYS_TICKS` | `()` | Returns `PIT` (`100 Hz`) ticks since boot |
| `256` | `SYS_FB_INFO` | `(info_ptr)` | Writes `FbInfo` (`width`, `height`, `stride_bytes`, `PixelFormat`) |
| `257` | `SYS_FB_PRESENT` | `(src_ptr, stride_px, rect_ptr)` | Copies validated `DamageRect` rows into the WC framebuffer |
| `258` | `SYS_POLL_EVENT` | `(event_ptr)` | Pops `InputEvent` (`1` = written, `0` = empty, `u64::MAX` = error) |
| `259` | `SYS_POWEROFF` | `()` | Powers off machine (`0x604` / `0xB004`) |
| `260` | `SYS_READDIR` | `(path, len, index, entry_ptr)` | Reads `FsDirEntry` (`80 B`, align `8`) at `index` |

---

<div align="center">
  <sub><strong>PulseOS</strong> · <code>v0.4.0</code> · <code>x86_64</code> · powered by <code>ferrum-kernel</code></sub>
</div>
