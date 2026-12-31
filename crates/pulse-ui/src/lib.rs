#![no_std]

pub mod cursor;
pub mod desktop;
pub mod fs;
pub mod theme;
pub mod window;

pub use desktop::{Desktop, DesktopAction, MAX_WINDOWS, PANEL_HEIGHT, RuntimeMode};
pub use fs::{FS_KIND_DIR, FS_KIND_FILE, FsDirEntry, FsProvider, NullFs, make_dir_entry};
pub use theme::{PULSE_DARK, Theme};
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
        assert!(!dirty.is_empty());
    }

    #[test]
    fn drag_clamps_titlebar_below_panel() {
        let mut desktop = Desktop::new(1024, 640);
        let mut dirty = DirtyRegions::<32>::with_size(1024, 640);
        let before = desktop.window_rect(2).expect("window 2");

        desktop.handle_event(
            InputEvent::PointerButton {
                button: PointerButtons::LEFT,
                pressed: true,
                x: before.x + 40,
                y: before.y + 12,
            },
            &mut dirty,
        );
        desktop.handle_event(
            InputEvent::PointerMove {
                x: before.x + 40,
                y: 0,
            },
            &mut dirty,
        );
        let after = desktop.window_rect(2).expect("window 2");
        assert_eq!(after.y, PANEL_HEIGHT as i32);
    }

    #[test]
    fn close_and_reopen_via_keys_and_power_button() {
        let mut desktop = Desktop::new(1024, 640);
        let mut dirty = DirtyRegions::<32>::with_size(1024, 640);
        let rect = desktop.window_rect(4).expect("window 4");

        desktop.handle_event(
            InputEvent::PointerButton {
                button: PointerButtons::LEFT,
                pressed: true,
                x: rect.x + rect.width as i32 - 14,
                y: rect.y + 14,
            },
            &mut dirty,
        );
        assert_eq!(desktop.window_visible(4), Some(false));
        assert_eq!(desktop.focused_window_id(), Some(3));

        desktop.handle_event(
            InputEvent::KeyDown {
                code: KeyCode::F4,
                scalar: 0,
                mods: Modifiers::NONE,
            },
            &mut dirty,
        );
        assert_eq!(desktop.window_visible(4), Some(true));
        assert_eq!(desktop.focused_window_id(), Some(4));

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
    fn terminal_executes_fs_commands_and_files_opens_entry() {
        let mut desktop = Desktop::new(1024, 640);
        let mut dirty = DirtyRegions::<32>::with_size(1024, 640);
        let fs = TestFs;
        desktop.load_fs(&fs);

        let before = desktop.terminal_line_count();
        for ch in ['l', 's'] {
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
        assert!(desktop.terminal_line_count() >= before + 3);

        let files_rect = desktop.window_rect(3).expect("files window");
        desktop.handle_event_with_fs(
            InputEvent::PointerButton {
                button: PointerButtons::LEFT,
                pressed: true,
                x: files_rect.x + 80,
                y: files_rect.y + TITLE_BAR_HEIGHT as i32 + 36,
            },
            &mut dirty,
            &fs,
        );
        assert!(desktop.files_viewing());
    }

    #[test]
    fn welcome_buttons_toggle_state() {
        let mut desktop = Desktop::new(1024, 640);
        let mut dirty = DirtyRegions::<32>::with_size(1024, 640);
        let rect = desktop.window_rect(1).expect("window 1");
        let content_x = rect.x + 1;
        let content_y = rect.y + TITLE_BAR_HEIGHT as i32;

        desktop.handle_event(
            InputEvent::PointerButton {
                button: PointerButtons::LEFT,
                pressed: true,
                x: content_x + 40,
                y: content_y + 112,
            },
            &mut dirty,
        );
        assert_eq!(desktop.counter(), 1);

        let prev_grid = desktop.show_grid();
        desktop.handle_event(
            InputEvent::PointerButton {
                button: PointerButtons::LEFT,
                pressed: true,
                x: content_x + 200,
                y: content_y + 112,
            },
            &mut dirty,
        );
        assert_eq!(desktop.show_grid(), !prev_grid);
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
    fn runtime_mode_reports_accurately() {
        let preview = Desktop::new(1024, 640);
        assert_eq!(preview.mode(), RuntimeMode::PreviewWin32);
        let kernel = Desktop::with_mode(1280, 800, RuntimeMode::Ring3Kernel);
        assert_eq!(kernel.mode(), RuntimeMode::Ring3Kernel);
    }

    #[test]
    fn render_dirty_draws_scene() {
        const W: u32 = 160;
        const H: u32 = 120;
        let mut desktop = Desktop::new(W, H);
        let mut dirty = DirtyRegions::<16>::with_size(W, H);
        let mut buf = [0u32; (W * H) as usize];
        desktop.invalidate_all(&mut dirty);
        let mut surface = Surface::new(&mut buf, W, H, W as usize).expect("surface");
        desktop.render_dirty(&mut surface, &dirty);
        assert!(buf.iter().any(|&px| px != 0));
    }
}
