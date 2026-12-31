#![no_std]

pub mod cursor;
pub mod desktop;
pub mod theme;
pub mod window;

pub use desktop::{Desktop, DesktopAction, MAX_WINDOWS, PANEL_HEIGHT, RuntimeMode};
pub use theme::{PULSE_DARK, Theme};
pub use window::{TITLE_BAR_HEIGHT, Window, WindowHit, WindowKind};

#[cfg(test)]
mod tests {
    use super::*;
    use pulse_abi::{InputEvent, KeyCode, PointerButtons};
    use pulse_gfx::{DirtyRegions, Surface};

    #[test]
    fn initial_windows_and_focus() {
        let desktop = Desktop::new(1024, 640);
        assert_eq!(desktop.window_visible(1), Some(true));
        assert_eq!(desktop.window_visible(2), Some(true));
        assert_eq!(desktop.focused_window_id(), Some(2));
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
    fn close_and_reopen_via_panel_and_keys() {
        let mut desktop = Desktop::new(1024, 640);
        let mut dirty = DirtyRegions::<32>::with_size(1024, 640);
        let rect = desktop.window_rect(2).expect("window 2");
        let close_x = rect.x + rect.width as i32 - 14;
        let close_y = rect.y + 14;

        desktop.handle_event(
            InputEvent::PointerButton {
                button: PointerButtons::LEFT,
                pressed: true,
                x: close_x,
                y: close_y,
            },
            &mut dirty,
        );
        assert_eq!(desktop.window_visible(2), Some(false));
        assert_eq!(desktop.focused_window_id(), Some(1));

        desktop.handle_event(
            InputEvent::KeyDown {
                code: KeyCode::F2,
                scalar: 0,
                mods: pulse_abi::Modifiers::NONE,
            },
            &mut dirty,
        );
        assert_eq!(desktop.window_visible(2), Some(true));
        assert_eq!(desktop.focused_window_id(), Some(2));

        let action = desktop.handle_event(
            InputEvent::KeyDown {
                code: KeyCode::Escape,
                scalar: 0,
                mods: pulse_abi::Modifiers::NONE,
            },
            &mut dirty,
        );
        assert_eq!(action, DesktopAction::Quit);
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
                y: content_y + 125,
            },
            &mut dirty,
        );
        assert_eq!(desktop.counter(), 1);

        let prev_grid = desktop.show_grid();
        desktop.handle_event(
            InputEvent::PointerButton {
                button: PointerButtons::LEFT,
                pressed: true,
                x: content_x + 210,
                y: content_y + 125,
            },
            &mut dirty,
        );
        assert_eq!(desktop.show_grid(), !prev_grid);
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

    #[test]
    fn pointer_move_uses_targeted_invalidation() {
        let mut desktop = Desktop::new(1024, 640);
        let mut dirty = DirtyRegions::<32>::with_size(1024, 640);
        let sysinfo = desktop.window_rect(2).expect("window 2");
        desktop.handle_event(InputEvent::PointerMove { x: 10, y: 500 }, &mut dirty);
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
        assert_ne!(
            RuntimeMode::PreviewWin32.label(),
            RuntimeMode::Ring3Kernel.label()
        );
    }
}
