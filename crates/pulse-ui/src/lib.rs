#![no_std]

pub mod cursor;
pub mod desktop;
pub mod fs;
pub mod proc;
pub mod theme;
pub mod window;

pub use desktop::{Desktop, DesktopAction, MAX_WINDOWS, PANEL_HEIGHT, RuntimeMode};
pub use fs::{FS_KIND_DIR, FS_KIND_FILE, FsDirEntry, FsProvider, NullFs, make_dir_entry};
pub use proc::{
    EXIT_CODE_KILLED, EXIT_CODE_PAGE_FAULT, IPC_KIND_SHM_FRAME, IPC_KIND_SHM_INIT, IpcMsg,
    NullProcs, ProcInfo, ProcProvider, ProcState, SHM_CANVAS_BYTES, SHM_CANVAS_H,
    SHM_CANVAS_PIXELS, SHM_CANVAS_W, WallClock, make_proc_info,
};
pub use pulse_gfx::FontKind;
pub use theme::{OCEAN_DARK, PULSE_DARK, PULSE_LIGHT, Theme, ThemeKind};
pub use window::{TITLE_BAR_HEIGHT, Window, WindowHit, WindowKind};

#[cfg(test)]
mod tests {
    use super::*;
    use pulse_abi::{InputEvent, KeyCode, Modifiers, PointerButtons};
    use pulse_gfx::{DirtyRegions, Surface};

    struct TestFs;

    impl FsProvider for TestFs {
        fn list_dir(&self, path: &str, out: &mut [FsDirEntry]) -> usize {
            if path.is_empty() || path == "/" {
                out[0] = make_dir_entry("hello.txt", 5, false);
                out[1] = make_dir_entry("notes", 0, true);
                2
            } else {
                0
            }
        }

        fn read_file(&self, path: &str, out: &mut [u8]) -> usize {
            if path == "hello.txt" {
                let data = b"hello";
                out[..data.len()].copy_from_slice(data);
                data.len()
            } else {
                0
            }
        }
    }

    #[test]
    fn initial_windows_and_focus() {
        let desktop = Desktop::new(1024, 640);
        assert_eq!(desktop.window_visible(1), Some(true));
        assert_eq!(desktop.window_visible(2), Some(true));
        assert_eq!(desktop.window_visible(3), Some(true));
        assert_eq!(desktop.window_visible(4), Some(true));
        assert_eq!(desktop.window_visible(5), Some(false));
        assert_eq!(desktop.window_visible(6), Some(false));
        assert_eq!(desktop.window_visible(7), Some(false));
        assert_eq!(desktop.focused_window_id(), Some(4));
    }

    #[test]
    fn click_switches_focus_and_drag_moves_window() {
        let mut desktop = Desktop::new(1024, 640);
        let mut dirty = DirtyRegions::<32>::with_size(1024, 640);
        let before = desktop.window_rect(1).expect("window 1");

        let grab_x = before.x + 40;
        let grab_y = before.y + 12;
        desktop.handle_event(
            InputEvent::PointerButton {
                button: PointerButtons::LEFT,
                pressed: true,
                x: grab_x,
                y: grab_y,
            },
            &mut dirty,
        );
        assert_eq!(desktop.focused_window_id(), Some(1));

        desktop.handle_event(
            InputEvent::PointerMove {
                x: grab_x + 50,
                y: grab_y + 30,
            },
            &mut dirty,
        );
        desktop.handle_event(
            InputEvent::PointerButton {
                button: PointerButtons::LEFT,
                pressed: false,
                x: grab_x + 50,
                y: grab_y + 30,
            },
            &mut dirty,
        );
        let after = desktop.window_rect(1).expect("window 1");
        assert_eq!(after.x, before.x + 50);
        assert_eq!(after.y, before.y + 30);
    }

    #[test]
    fn maximize_minimize_and_resize() {
        let mut desktop = Desktop::new(1024, 640);
        let mut dirty = DirtyRegions::<32>::with_size(1024, 640);
        let orig = desktop.window_rect(1).expect("window 1");

        let max_x = orig.x + orig.width as i32 - 36;
        let max_y = orig.y + 14;
        desktop.handle_event(
            InputEvent::PointerButton {
                button: PointerButtons::LEFT,
                pressed: true,
                x: max_x,
                y: max_y,
            },
            &mut dirty,
        );
        assert_eq!(desktop.window_maximized(1), Some(true));
        assert_eq!(
            desktop.window_rect(1),
            Some(pulse_gfx::Rect::new(0, PANEL_HEIGHT as i32, 1024, 640 - PANEL_HEIGHT))
        );

        desktop.handle_event(
            InputEvent::PointerButton {
                button: PointerButtons::LEFT,
                pressed: false,
                x: max_x,
                y: max_y,
            },
            &mut dirty,
        );
        desktop.handle_event(
            InputEvent::PointerButton {
                button: PointerButtons::LEFT,
                pressed: true,
                x: 1024 - 36,
                y: PANEL_HEIGHT as i32 + 14,
            },
            &mut dirty,
        );
        assert_eq!(desktop.window_maximized(1), Some(false));
        assert_eq!(desktop.window_rect(1), Some(orig));
        desktop.handle_event(
            InputEvent::PointerButton {
                button: PointerButtons::LEFT,
                pressed: false,
                x: 1024 - 36,
                y: PANEL_HEIGHT as i32 + 14,
            },
            &mut dirty,
        );

        let gx = orig.x + orig.width as i32 - 4;
        let gy = orig.y + orig.height as i32 - 4;
        desktop.handle_event(
            InputEvent::PointerButton {
                button: PointerButtons::LEFT,
                pressed: true,
                x: gx,
                y: gy,
            },
            &mut dirty,
        );
        desktop.handle_event(
            InputEvent::PointerMove {
                x: gx + 40,
                y: gy + 25,
            },
            &mut dirty,
        );
        desktop.handle_event(
            InputEvent::PointerButton {
                button: PointerButtons::LEFT,
                pressed: false,
                x: gx + 40,
                y: gy + 25,
            },
            &mut dirty,
        );
        let resized = desktop.window_rect(1).expect("resized");
        assert_eq!(resized.width, orig.width + 40);
        assert_eq!(resized.height, orig.height + 25);

        desktop.handle_event(
            InputEvent::PointerButton {
                button: PointerButtons::LEFT,
                pressed: true,
                x: resized.x + resized.width as i32 - 56,
                y: resized.y + 14,
            },
            &mut dirty,
        );
        assert_eq!(desktop.window_visible(1), Some(false));
    }

    #[test]
    fn terminal_history_completion_and_ctrl_l() {
        let mut desktop = Desktop::new(1024, 640);
        let mut dirty = DirtyRegions::<32>::with_size(1024, 640);
        let fs = TestFs;
        desktop.load_fs(&fs);

        for ch in ['u', 'n'] {
            desktop.handle_event_with_fs(
                InputEvent::KeyDown {
                    code: KeyCode::Char,
                    scalar: ch as u32,
                    mods: Modifiers::NONE,
                },
                &mut dirty,
                &fs,
            );
        }
        assert_eq!(desktop.terminal_input(), "un");

        for ch in ['a', 'm', 'e'] {
            desktop.handle_event_with_fs(
                InputEvent::KeyDown {
                    code: KeyCode::Char,
                    scalar: ch as u32,
                    mods: Modifiers::NONE,
                },
                &mut dirty,
                &fs,
            );
        }
        desktop.handle_event_with_fs(
            InputEvent::KeyDown {
                code: KeyCode::Enter,
                scalar: 0,
                mods: Modifiers::NONE,
            },
            &mut dirty,
            &fs,
        );
        assert!(desktop.terminal_line_count() >= 5);

        desktop.handle_event_with_fs(
            InputEvent::KeyDown {
                code: KeyCode::Up,
                scalar: 0,
                mods: Modifiers::NONE,
            },
            &mut dirty,
            &fs,
        );
        assert_eq!(desktop.terminal_input(), "uname");

        desktop.handle_event_with_fs(
            InputEvent::KeyDown {
                code: KeyCode::Char,
                scalar: 'l' as u32,
                mods: Modifiers::CTRL,
            },
            &mut dirty,
            &fs,
        );
        assert_eq!(desktop.terminal_line_count(), 0);

        desktop.handle_event_with_fs(
            InputEvent::KeyDown {
                code: KeyCode::Enter,
                scalar: 0,
                mods: Modifiers::NONE,
            },
            &mut dirty,
            &fs,
        );
        for ch in ['h', 'e'] {
            desktop.handle_event_with_fs(
                InputEvent::KeyDown {
                    code: KeyCode::Char,
                    scalar: ch as u32,
                    mods: Modifiers::NONE,
                },
                &mut dirty,
                &fs,
            );
        }
        desktop.handle_event_with_fs(
            InputEvent::KeyDown {
                code: KeyCode::Tab,
                scalar: 0,
                mods: Modifiers::NONE,
            },
            &mut dirty,
            &fs,
        );
        assert_eq!(desktop.terminal_input(), "help");
    }

    #[test]
    fn settings_switches_theme_and_font() {
        let mut desktop = Desktop::new(1024, 640);
        let mut dirty = DirtyRegions::<32>::with_size(1024, 640);
        let fs = TestFs;
        desktop.load_fs(&fs);

        for ch in "theme ocean".chars() {
            let code = if ch == ' ' { KeyCode::Space } else { KeyCode::Char };
            desktop.handle_event_with_fs(
                InputEvent::KeyDown {
                    code,
                    scalar: ch as u32,
                    mods: Modifiers::NONE,
                },
                &mut dirty,
                &fs,
            );
        }
        desktop.handle_event_with_fs(
            InputEvent::KeyDown {
                code: KeyCode::Enter,
                scalar: 0,
                mods: Modifiers::NONE,
            },
            &mut dirty,
            &fs,
        );
        assert_eq!(desktop.theme_kind(), ThemeKind::OceanDark);
        assert!(desktop.take_bg_dirty());

        for ch in "font 8x8".chars() {
            let code = if ch == ' ' { KeyCode::Space } else { KeyCode::Char };
            desktop.handle_event_with_fs(
                InputEvent::KeyDown {
                    code,
                    scalar: ch as u32,
                    mods: Modifiers::NONE,
                },
                &mut dirty,
                &fs,
            );
        }
        desktop.handle_event_with_fs(
            InputEvent::KeyDown {
                code: KeyCode::Enter,
                scalar: 0,
                mods: Modifiers::NONE,
            },
            &mut dirty,
            &fs,
        );
        assert_eq!(desktop.font_kind(), FontKind::Small8x8);
    }

    #[test]
    fn notes_accepts_typing_and_power_button_works() {
        let mut desktop = Desktop::new(1024, 640);
        let mut dirty = DirtyRegions::<32>::with_size(1024, 640);
        let fs = TestFs;
        desktop.load_fs(&fs);

        for ch in "notes".chars() {
            desktop.handle_event_with_fs(
                InputEvent::KeyDown {
                    code: KeyCode::Char,
                    scalar: ch as u32,
                    mods: Modifiers::NONE,
                },
                &mut dirty,
                &fs,
            );
        }
        desktop.handle_event_with_fs(
            InputEvent::KeyDown {
                code: KeyCode::Enter,
                scalar: 0,
                mods: Modifiers::NONE,
            },
            &mut dirty,
            &fs,
        );
        assert_eq!(desktop.window_visible(6), Some(true));
        assert_eq!(desktop.focused_window_id(), Some(6));

        let before = desktop.notes_bytes();
        desktop.handle_event_with_fs(
            InputEvent::KeyDown {
                code: KeyCode::Char,
                scalar: 'X' as u32,
                mods: Modifiers::NONE,
            },
            &mut dirty,
            &fs,
        );
        assert_eq!(desktop.notes_bytes(), before + 1);

        let power = desktop.handle_event(
            InputEvent::PointerButton {
                button: PointerButtons::LEFT,
                pressed: true,
                x: 1024 - 24,
                y: 16,
            },
            &mut dirty,
        );
        assert_eq!(power, DesktopAction::PowerOff);
    }

    #[test]
    fn pointer_move_uses_targeted_invalidation() {
        let mut desktop = Desktop::new(1024, 640);
        let mut dirty = DirtyRegions::<32>::with_size(1024, 640);
        let sysinfo = desktop.window_rect(2).expect("window 2");
        desktop.handle_event(InputEvent::PointerMove { x: 10, y: 620 }, &mut dirty);
        let area = dirty.total_area();
        assert!(area > 0);
        assert!(area < sysinfo.area() / 8);
    }

    #[test]
    fn wallpaper_cache_renders_cleanly() {
        const W: u32 = 160;
        const H: u32 = 120;
        let mut desktop = Desktop::new(W, H);
        let mut dirty = DirtyRegions::<16>::with_size(W, H);
        let mut bg = [0u32; (W * H) as usize];
        let mut buf = [0u32; (W * H) as usize];
        desktop.rebuild_wallpaper(&mut bg);
        assert!(desktop.take_bg_dirty());
        desktop.invalidate_all(&mut dirty);
        let mut surface = Surface::new(&mut buf, W, H, W as usize).expect("surface");
        desktop.render_dirty_with_bg(&mut surface, &dirty, Some(&bg));
        assert!(buf.iter().any(|&px| px != 0));
    }

    #[test]
    fn task_manager_reaps_zombie_and_updates_rtc() {
        use core::cell::Cell;

        struct MockProcs {
            reaped: Cell<bool>,
            spawned: Cell<u64>,
            killed: Cell<u64>,
        }

        impl ProcProvider for MockProcs {
            fn current_pid(&self) -> u64 {
                1
            }

            fn list_procs(&self, out: &mut [ProcInfo]) -> usize {
                out[0] = make_proc_info(1, "desktop", ProcState::Running, 0x1000, 32, 16, 0);
                if !self.reaped.get() {
                    out[1] = make_proc_info(
                        2,
                        "crash_test",
                        ProcState::Zombie,
                        0x2000,
                        4,
                        0,
                        EXIT_CODE_PAGE_FAULT,
                    );
                    2
                } else {
                    1
                }
            }

            fn spawn(&self, path: &str) -> Option<u64> {
                if path == "hello" {
                    self.spawned.set(3);
                    Some(3)
                } else {
                    None
                }
            }

            fn wait_pid(&self, pid: u64) -> Option<u64> {
                if pid == 2 {
                    self.reaped.set(true);
                    Some(EXIT_CODE_PAGE_FAULT)
                } else {
                    None
                }
            }

            fn kill(&self, pid: u64) -> bool {
                self.killed.set(pid);
                pid == 3
            }

            fn wallclock(&self) -> Option<WallClock> {
                Some(WallClock {
                    year: 2027,
                    month: 1,
                    day: 1,
                    hour: 13,
                    minute: 40,
                    second: 5,
                    weekday: 5,
                })
            }
        }

        let procs = MockProcs {
            reaped: Cell::new(false),
            spawned: Cell::new(0),
            killed: Cell::new(0),
        };
        let mut desktop = Desktop::new(1024, 640);
        let mut dirty = DirtyRegions::<32>::with_size(1024, 640);
        desktop.sync_runtime(&procs, &mut dirty);
        assert!(procs.reaped.get());
        assert_eq!(desktop.proc_count(), 1);
        assert_eq!(desktop.exit_record_count(), 1);
        assert_eq!(desktop.last_exit_code(), Some(EXIT_CODE_PAGE_FAULT));
        assert_eq!(desktop.wallclock().map(|w| w.hour), Some(13));

        for ch in "run hello".chars() {
            let code = if ch == ' ' { KeyCode::Space } else { KeyCode::Char };
            desktop.handle_event_with_providers(
                InputEvent::KeyDown {
                    code,
                    scalar: ch as u32,
                    mods: Modifiers::NONE,
                },
                &mut dirty,
                &NullFs,
                &procs,
            );
        }
        desktop.handle_event_with_providers(
            InputEvent::KeyDown {
                code: KeyCode::Enter,
                scalar: 0,
                mods: Modifiers::NONE,
            },
            &mut dirty,
            &NullFs,
            &procs,
        );
        assert_eq!(procs.spawned.get(), 3);

        for ch in "kill 3".chars() {
            let code = if ch == ' ' { KeyCode::Space } else { KeyCode::Char };
            desktop.handle_event_with_providers(
                InputEvent::KeyDown {
                    code,
                    scalar: ch as u32,
                    mods: Modifiers::NONE,
                },
                &mut dirty,
                &NullFs,
                &procs,
            );
        }
        desktop.handle_event_with_providers(
            InputEvent::KeyDown {
                code: KeyCode::Enter,
                scalar: 0,
                mods: Modifiers::NONE,
            },
            &mut dirty,
            &NullFs,
            &procs,
        );
        assert_eq!(procs.killed.get(), 3);
    }

    #[test]
    fn ramfs_write_rm_settings_and_bench_fb() {
        use core::cell::RefCell;

        struct RamFsMock {
            cfg: RefCell<([u8; 128], usize)>,
            note: RefCell<([u8; 256], usize)>,
            deleted: RefCell<bool>,
        }

        impl FsProvider for RamFsMock {
            fn list_dir(&self, _path: &str, _out: &mut [FsDirEntry]) -> usize {
                0
            }

            fn read_file(&self, path: &str, out: &mut [u8]) -> usize {
                if path == "settings.cfg" {
                    let st = self.cfg.borrow();
                    let n = st.1.min(out.len());
                    out[..n].copy_from_slice(&st.0[..n]);
                    n
                } else if path == "notes/scratch.txt" && !*self.deleted.borrow() {
                    let st = self.note.borrow();
                    let n = st.1.min(out.len());
                    out[..n].copy_from_slice(&st.0[..n]);
                    n
                } else {
                    0
                }
            }

            fn write_file(&self, path: &str, data: &[u8]) -> bool {
                if path == "settings.cfg" {
                    let mut st = self.cfg.borrow_mut();
                    let n = data.len().min(st.0.len());
                    st.0[..n].copy_from_slice(&data[..n]);
                    st.1 = n;
                    true
                } else {
                    let mut st = self.note.borrow_mut();
                    let n = data.len().min(st.0.len());
                    st.0[..n].copy_from_slice(&data[..n]);
                    st.1 = n;
                    *self.deleted.borrow_mut() = false;
                    true
                }
            }

            fn remove_file(&self, path: &str) -> bool {
                if path == "notes/scratch.txt" {
                    *self.deleted.borrow_mut() = true;
                    true
                } else {
                    false
                }
            }
        }

        let fs = RamFsMock {
            cfg: RefCell::new(([0; 128], 0)),
            note: RefCell::new(([0; 256], 0)),
            deleted: RefCell::new(false),
        };
        let mut desktop = Desktop::new(1024, 640);
        let mut dirty = DirtyRegions::<32>::with_size(1024, 640);

        for ch in "theme light".chars() {
            let code = if ch == ' ' { KeyCode::Space } else { KeyCode::Char };
            desktop.handle_event_with_fs(
                InputEvent::KeyDown { code, scalar: ch as u32, mods: Modifiers::NONE },
                &mut dirty,
                &fs,
            );
        }
        desktop.handle_event_with_fs(
            InputEvent::KeyDown { code: KeyCode::Enter, scalar: 0, mods: Modifiers::NONE },
            &mut dirty,
            &fs,
        );
        assert!(fs.cfg.borrow().1 > 0);

        let mut reloaded = Desktop::new(1024, 640);
        reloaded.load_fs(&fs);
        assert_eq!(reloaded.theme_kind(), ThemeKind::PulseLight);

        for ch in "write notes/scratch.txt hi".chars() {
            let code = if ch == ' ' { KeyCode::Space } else { KeyCode::Char };
            desktop.handle_event_with_fs(
                InputEvent::KeyDown { code, scalar: ch as u32, mods: Modifiers::NONE },
                &mut dirty,
                &fs,
            );
        }
        desktop.handle_event_with_fs(
            InputEvent::KeyDown { code: KeyCode::Enter, scalar: 0, mods: Modifiers::NONE },
            &mut dirty,
            &fs,
        );
        assert!(!*fs.deleted.borrow());
        assert_eq!(&fs.note.borrow().0[..3], b"hi\n");

        for ch in "rm notes/scratch.txt".chars() {
            let code = if ch == ' ' { KeyCode::Space } else { KeyCode::Char };
            desktop.handle_event_with_fs(
                InputEvent::KeyDown { code, scalar: ch as u32, mods: Modifiers::NONE },
                &mut dirty,
                &fs,
            );
        }
        desktop.handle_event_with_fs(
            InputEvent::KeyDown { code: KeyCode::Enter, scalar: 0, mods: Modifiers::NONE },
            &mut dirty,
            &fs,
        );
        assert!(*fs.deleted.borrow());

        for ch in "bench_fb".chars() {
            desktop.handle_event_with_fs(
                InputEvent::KeyDown { code: KeyCode::Char, scalar: ch as u32, mods: Modifiers::NONE },
                &mut dirty,
                &fs,
            );
        }
        let act = desktop.handle_event_with_fs(
            InputEvent::KeyDown { code: KeyCode::Enter, scalar: 0, mods: Modifiers::NONE },
            &mut dirty,
            &fs,
        );
        assert_eq!(act, DesktopAction::BenchFb);
    }

    #[test]
    fn shm_ipc_frame_updates_task_manager_state() {
        use core::cell::Cell;

        struct IpcMock {
            sent_frame: Cell<bool>,
        }

        impl ProcProvider for IpcMock {
            fn current_pid(&self) -> u64 {
                1
            }

            fn list_procs(&self, _out: &mut [ProcInfo]) -> usize {
                0
            }

            fn spawn(&self, _path: &str) -> Option<u64> {
                None
            }

            fn wait_pid(&self, _pid: u64) -> Option<u64> {
                None
            }

            fn kill(&self, _pid: u64) -> bool {
                false
            }

            fn wallclock(&self) -> Option<WallClock> {
                None
            }

            fn ipc_recv(&self) -> Option<IpcMsg> {
                if !self.sent_frame.get() {
                    self.sent_frame.set(true);
                    let mut payload = [0u8; 12];
                    payload[0..4].copy_from_slice(&7u32.to_le_bytes());
                    payload[4..12].copy_from_slice(&3u64.to_le_bytes());
                    let mut msg = IpcMsg::from_bytes(IPC_KIND_SHM_FRAME, &payload)?;
                    msg.sender_pid = 5;
                    Some(msg)
                } else {
                    None
                }
            }

            fn read_shm_canvas(&self, out: &mut [u32]) -> bool {
                out[0] = 0x00FF_AA00;
                true
            }
        }

        let procs = IpcMock {
            sent_frame: Cell::new(false),
        };
        let mut desktop = Desktop::new(1024, 640);
        let mut dirty = DirtyRegions::<32>::with_size(1024, 640);
        desktop.sync_runtime(&procs, &mut dirty);
        assert_eq!(desktop.ipc_msg_count(), 1);
        assert_eq!(desktop.shm_seq(), 7);
    }
}
