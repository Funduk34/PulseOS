<div align="center">

<h1>PulseOS</h1>

<p><strong>Userspace <code>x86_64</code> operating system and graphical desktop written in pure <code>no_std</code> Rust</strong></p>

<p>
  <img src="https://img.shields.io/badge/version-v1.0.0-e05a33?style=flat-square" alt="version v1.0.0">
  <img src="https://img.shields.io/badge/arch-x86__64-12151c?style=flat-square" alt="arch x86_64">
  <img src="https://img.shields.io/badge/rust-edition%202024%20%7C%20no__std-dea584?style=flat-square&logo=rust&logoColor=12151c" alt="rust edition 2024 no_std">
  <img src="https://img.shields.io/badge/kernel-ferrum%20v1.0.0-2563eb?style=flat-square" alt="kernel ferrum v1.0.0">
  <img src="https://img.shields.io/badge/ring%203-ELF64%20W%5EX-16a34a?style=flat-square" alt="ring 3 ELF64 W^X">
  <img src="https://img.shields.io/badge/IPC%20%2F%20SHM-multi--process-7c3aed?style=flat-square" alt="IPC SHM multi-process">
  <img src="https://img.shields.io/badge/deps-zero%20crates-475569?style=flat-square" alt="deps zero crates">
</p>

</div>

---

## Screenshot

<div align="center">
  <img src="assets/pulseos-desktop.png" alt="PulseOS Desktop running in Ring 3 on ferrum-kernel" width="900">
  <br>
  <sub><code>apps/desktop</code> running in Ring 3 (isolated <code>CR3</code>) on <code>ferrum-kernel</code> inside QEMU — dynamic <code>SYS_MMAP</code> buffers, <code>SYS_FB_PRESENT_BATCH</code>, <code>8x16</code> font, writable <code>RAMFS</code> overlay, <code>Task Manager</code>, <code>RTC</code> clock, and <code>IPC</code>/<code>SHM</code> multi-process graphics.</sub>
</div>

---

## Architecture

PulseOS separates userspace libraries from the kernel through a frozen syscall ABI (`ferrum-kernel v1.0.0`). The same `no_std` graphics, UI, `FsProvider`, and `ProcProvider` code runs both inside Ring 3 `ELF64` binaries (mounted from a POSIX `ustar` `initrd`) and in the native Windows preview host.

```mermaid
flowchart TB
    subgraph Userspace["PulseOS v1.0.0 (no_std, zero external crates)"]
        DESK["apps/desktop (PID 1, WM & compositor, SYS_FB_PRESENT_BATCH)"]
        SHMC["apps/shm_client (isolated CR3, renders into SHM surface)"]
        APPS["apps/hello · apps/crash_test · apps/bench (ELF64 Ring 3)"]
        SIM["sim/pulse-sim (Win32 FFI preview + mock RAMFS/IPC/SHM)"]
        UI["crates/pulse-ui (7 windows, 3 themes, wallpaper cache)"]
        GFX["crates/pulse-gfx (XRGB8888, alpha, 8x8/8x16 font, dirty rects)"]
        RT["crates/pulse-rt (Intel asm syscall0..syscall4)"]
        ABI["crates/pulse-abi (frozen v1.0.0 ABI & IpcMsg)"]
    end

    subgraph Kernel["ferrum-kernel v1.0.0 (Ring 0)"]
        SYS["syscall / sysretq (PCB, CR3, SHM, IPC, RAMFS, batch FB, RTC)"]
        HW["Limine UEFI · PAT WC FB · ustar initrd + RAMFS · PS/2 · PIT · RTC"]
    end

    DESK --> UI
    DESK --> RT
    SHMC --> RT
    APPS --> RT
    SIM --> UI
    UI --> GFX
    GFX --> ABI
    RT --> ABI
    SHMC -. "SHM frames + IpcMsg" .-> DESK
    RT <--> SYS
    SYS --> HW
```

---

## Key Metrics (`v1.0.0`)

| Metric | Value |
| :--- | :--- |
| External crates (`PulseOS`) | `0` |
| Host unit tests | `32` passed (`0` failed, `0` warnings) |
| Idle CPU in QEMU (`-cpu max`) | `~2.0%` (`delta=0.06s` over 3s window) |
| `initrd` archive (`ustar`) | `230,912` B (`10` entries: 5 `ELF64` apps + docs) |
| Fault containment (`crash_test`) | `#PF` exit `142`, `leaked_frames=0` (desktop stays alive) |
| Kernel heap / `RAMFS` overlay | `2048 KiB` heap / `512 KiB` `RAMFS` (`64` files max) |

### Release `ELF64` Binaries (`x86_64-unknown-none`, strict `W^X`)

| Binary | Size (bytes) | `load[0]` (`R-X`) | `load[1]` (`R--`) | `load[2]` (`RW-`) | Purpose |
| :--- | ---: | ---: | ---: | ---: | :--- |
| `desktop` | `160,696` | `0x01c5ff` | `0x003553` | `0x0000d0` | Graphical desktop, WM, compositor |
| `shm_client` | `18,760` | `0x001672` | `0x0002c8` | `0x000020` | Remote renderer over `SHM` + `IPC` |
| `crash_test` | `14,088` | `0x000cee` | `0x00019a` | `0x000010` | Kernel read fault demo (`0xffffffff80000000`) |
| `hello` | `13,904` | `0x000c6e` | `0x00016e` | `0x000010` | Minimal Ring 3 spawn/yield/exit demo |
| `bench` | `13,904` | `0x000dee` | `0x000190` | `0x000010` | 25s preemptive CPU workload (`Kill` demo) |

Both the display backbuffer and wallpaper cache in `desktop` are allocated dynamically via `SYS_MMAP`.

---

## Workspace Crates

| Path | Role |
| :--- | :--- |
| `crates/pulse-abi` | Frozen `v1.0.0` `#[repr(C)]` contract: `FbInfo`, `DamageRect`, `FsDirEntry`, `InputEvent`, `ProcInfo`, `ProcState`, `WallClock`, `IpcMsg`, `PROT_*`, and syscall IDs |
| `crates/pulse-gfx` | `no_std` software renderer: `XRGB8888` `Surface`, clipping, alpha blending, single-span rounded rects, `8x8` and smooth `8x16` ASCII fonts, Bresenham lines, stack `DirtyRegions` |
| `crates/pulse-ui` | Window manager and 7 apps: `Welcome`, `System Info`, `Files`, `Terminal`, `Settings`, `Notes`, `Task Manager` (with live `IPC`/`SHM` preview), 3 themes, wallpaper cache |
| `crates/pulse-rt` | Ring 3 runtime with Intel-syntax `syscall0`..`syscall4` wrappers (full clobber constraints), VFS, `mmap`, `SHM`, `IPC`, process control, `RTC`, and `DebugConsole` |
| `apps/desktop` | `ELF64` compositor (`SYS_FB_PRESENT_BATCH`, `KernelFs` with `RAMFS` writes, `KernelProcs` with `SHM` lifecycle and non-blocking zombie reaping) |
| `apps/shm_client` | Separate `ELF64` worker mapping a shared `160x64` `SHM` surface (`40 KiB`) in its own `CR3` and notifying `desktop` via `IPC` |
| `apps/hello`, `crash_test`, `bench` | Standalone Ring 3 demonstration binaries packed into `initrd` |
| `sim/pulse-sim` | Native Windows preview (`user32`, `gdi32`, `kernel32`) with mock `RAMFS` overlay, `PreviewProcs`, `IPC`/`SHM` simulation, and `GetSystemTime` UTC clock |
| `xtask` | Host tests (32), cross-target build, strict `ELF64` `W^X` validator, POSIX `ustar` `initrd` packer, ESP staging, and QEMU launcher |

---

## Windows & Terminal Commands

- **Welcome (`F1`):** Overview, click counter, grid toggle (persisted to `settings.cfg`)
- **System Info (`F2`):** Live resolution, pointer, focus, last key, dirty rects, UTC `RTC` clock, theme, and font
- **Files (`F3`):** Directory navigation, inline viewer with `Del` (`SYS_UNLINK`), automatic refresh after writes/deletes, wheel scrolling
- **Terminal (`F4`):** History (`Up`/`Down`), inline cursor editing, `Tab` completion, `Ctrl+L` clear, wheel scrolling
- **Settings:** Live theme (`Dark`, `Ocean`, `Light`), font (`8x16`, `8x8`), and grid toggles — auto-saved to `settings.cfg`
- **Notes:** Scratchpad with `Save` (`notes/scratch.txt` in `RAMFS`), `Clear`, and `Load`
- **Task Manager (`Tasks`):** Process table (`PID`, `NAME`, `STATE`, `CR3`, `MEM`, `Kill`), demo launchers (`Ref`, `Hello`, `Bench`, `Crash`, `Shm`), `RECENT EXITS`, and live `160x64` `IPC / SHM` canvas

| Command | Action |
| :--- | :--- |
| `help` | List available commands |
| `ls [path]` / `cat <file>` | List directory entries / print file contents (`initrd` + `RAMFS`) |
| `write <file> <text>` / `rm <file>` | Create/overwrite or remove files via `RAMFS` overlay |
| `ps` / `tasks` | List processes or open `Task Manager` |
| `run <app>` / `spawn <app>` | Spawn an `ELF64` binary from `initrd` |
| `hello` / `bench` / `crash_test` / `shm_client` | Quick launch shortcuts for built-in demo apps |
| `kill <pid>` | Send kill signal (`exit=137`) |
| `bench_fb` | Benchmark 60 frames x 4 rects: `SYS_FB_PRESENT_BATCH` vs `SYS_FB_PRESENT` |
| `date` / `ticks` | Print `RTC` UTC timestamp / uptime in seconds |
| `theme <dark\|ocean\|light>` / `font <8x16\|8x8>` / `grid` | Switch UI settings and save to `settings.cfg` |
| `settings` / `notes` / `clear` / `uname` | Open windows, clear scrollback, or print version info |
| `poweroff` / `exit` | Shut down (`SYS_POWEROFF`) or exit desktop (`SYS_EXIT`) |

---

## Live Demo Checklist (3-5 Minutes)

1. **Boot & idle efficiency:** Run `cargo xtask run --release`. Point out `COM1` kernel self-tests (`wp/smep/smap/pat=true`, `ramfs rw/unlink ok`, `rtc`, `leaked_frames=0`, `initrd mounted (10 entries)`), live UTC clock in the top panel, and smooth `8x16` desktop.
2. **Batch present benchmark:** In `Terminal`, run `bench_fb` to compare `SYS_FB_PRESENT_BATCH` against per-rect `SYS_FB_PRESENT`.
3. **Writable `RAMFS` overlay:** Open `Notes`, type a line, click `Save`, then open `Files` -> `notes/scratch.txt` (or `cat notes/scratch.txt`). Change theme in `Settings` and show `settings.cfg`. Delete a test file with `Del` or `rm`.
4. **Multi-process `IPC` + `SHM`:** Open `Task Manager` (`Tasks`), click `Shm` (or run `shm_client`). Show the separate `PID` and `CR3` in the process table while its live `160x64` animation streams via shared memory and `IpcMsg`.
5. **Preemption & `Kill`:** Click `Bench`, observe both `desktop` and `bench` staying responsive, then press `Kill` -> `exit=137` in `RECENT EXITS` and `COM1`.
6. **Hardware fault containment:** Click `Crash` (or run `crash_test`). `crash_test` attempts to read `0xffffffff80000000`, triggers `#PF`, and is terminated alone with `code=142, leaked_frames=0` while PulseOS stays alive.

---

## Quick Start

Prerequisites: Rust stable (`edition 2024`), `x86_64-unknown-none` target, sibling `ferrum-kernel` at `../ferrum-kernel` (override with `FERRUM_KERNEL_DIR`), and QEMU + OVMF for bare-metal boot.

```powershell
cargo xtask run --release
cargo xtask sim --release
cargo xtask check --release
```

| Command | Action |
| :--- | :--- |
| `cargo xtask run [--release]` | Stages `target/esp` with `boot/initrd` and launches QEMU (`-M q35 -m 256M -cpu max -serial stdio`) |
| `cargo xtask stage [--release]` | Builds and validates all 5 `ELF64` apps, packs `boot/initrd`, and copies `kernel` + `BOOTX64.EFI` |
| `cargo xtask check [--release]` | Runs all 32 host unit tests, builds target crates, validates all `ELF64` binaries, checks `pulse-sim` |
| `cargo xtask build [--release]` | Builds all `x86_64-unknown-none` crates and `pulse-sim` |
| `cargo xtask sim [--release]` | Opens the `1024x640` live Win32 preview (`--smoke` exits after initial frames) |

Inside QEMU, click the window to grab the PS/2 mouse and press `Ctrl+Alt+G` to release it.

---

## Frozen Syscall ABI (`ferrum-kernel v1.0.0`)

Registers: `rax` = syscall number, `rdi` = `arg1`, `rsi` = `arg2`, `rdx` = `arg3`, `r10` = `arg4`, return value in `rax` (`u64::MAX` on error).

| Number | Name | Signature | Behavior |
| ---: | --- | --- | --- |
| `0` | `SYS_READ` | `(fd, buf, len)` | Reads from an open VFS file descriptor |
| `1` | `SYS_WRITE` | `(ptr, len)` | Writes up to `4096` sanitized bytes to `COM1` |
| `2` | `SYS_OPEN` | `(path, len)` | Opens a file (`RAMFS` overlay or `initrd`) |
| `3` | `SYS_CLOSE` | `(fd)` | Closes an open file descriptor |
| `9` | `SYS_MMAP` | `(0, len, prot)` | Maps zeroed anonymous `W^X` user pages |
| `11` | `SYS_MUNMAP` | `(addr, len)` | Unmaps user pages and frees frames |
| `24` | `SYS_YIELD` | `()` | Yields or sleeps (`sti; hlt; cli`) until next IRQ |
| `39` | `SYS_GETPID` | `()` | Returns current process ID |
| `59` | `SYS_SPAWN` | `(path, len)` | Spawns `ELF64` from `initrd` in an isolated `CR3` |
| `60` | `SYS_EXIT` | `(code)` | Exits Ring 3 with `code` |
| `61` | `SYS_WAIT` | `(pid)` | Waits for child and reaps zombie exit code |
| `62` | `SYS_KILL` | `(pid)` | Marks process killed (`exit=137`) |
| `85` | `SYS_CREATE` | `(path, len)` | Creates/truncates a file in `RAMFS` overlay |
| `87` | `SYS_UNLINK` | `(path, len)` | Removes `RAMFS` file or tombstones `initrd` file |
| `228` | `SYS_TICKS` | `()` | Returns `PIT` (`100 Hz`) ticks since boot |
| `256` | `SYS_FB_INFO` | `(info_ptr)` | Writes `FbInfo` (`16 B`, align `4`) |
| `257` | `SYS_FB_PRESENT` | `(src, stride, rect)` | Copies validated `DamageRect` to WC framebuffer |
| `258` | `SYS_POLL_EVENT` | `(event_ptr)` | Pops `InputEvent` (`24 B`, align `8`) |
| `259` | `SYS_POWEROFF` | `()` | Powers off machine (`0x604` / `0xB004`) |
| `260` | `SYS_READDIR` | `(path, len, idx, out)` | Reads merged `FsDirEntry` (`80 B`, align `8`) |
| `261` | `SYS_PS` | `(idx, info_ptr)` | Reads `ProcInfo` (`80 B`, align `8`) |
| `262` | `SYS_WALLCLOCK` | `(time_ptr)` | Reads `WallClock` (`8 B`, align `2`) from `RTC` |
| `263` | `SYS_SHM_CREATE` | `(len)` | Allocates shared memory object (`shm_id`) |
| `264` | `SYS_SHM_MAP` | `(shm_id, prot)` | Maps `SHM` pages into caller `CR3` (`NX`) |
| `265` | `SYS_SHM_UNMAP` | `(va)` | Unmaps `SHM` pages and drops refcount |
| `266` | `SYS_SHM_UNLINK` | `(shm_id)` | Marks `SHM` unlinked (freed at refcount `0`) |
| `267` | `SYS_IPC_SEND` | `(dst_pid, msg_ptr)` | Enqueues `IpcMsg` (`64 B`, align `8`) |
| `268` | `SYS_IPC_RECV` | `(msg_ptr)` | Pops `IpcMsg` non-blockingly |
| `269` | `SYS_FB_PRESENT_BATCH` | `(src, stride, rects, n)` | Presents up to `64` `DamageRect` entries in 1 syscall |
| `270` | `SYS_FWRITE` | `(fd, buf, len)` | Writes to file descriptor (`RAMFS` copy-on-write) |

---

<div align="center">
  <sub><strong>PulseOS</strong> · <code>v1.0.0</code> · <code>x86_64</code> · powered by <code>ferrum-kernel v1.0.0</code></sub>
</div>
