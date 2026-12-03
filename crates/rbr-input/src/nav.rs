//! The menus' moves: from the keys ([`Nav::of_key`]) and the gamepads ([`crate::gamepads`]).

use winit::keyboard::KeyCode;

/// A move in the menu: the arrows or the gamepad's d-pad, the select (Enter, the gamepad's South) and the back
/// (Escape, the pause binding, the gamepad's East).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nav {
    Up,
    Down,
    /// The Camera page's.
    Left,
    Right,
    Select,
    Back,
}

impl Nav {
    /// A key's move in the open menu: the arrows (and W, S, A, D), Enter or Space, and Backspace (Escape and the
    /// pause binding go through the pause action).
    pub fn of_key(key: KeyCode) -> Option<Nav> {
        match key {
            KeyCode::ArrowUp | KeyCode::KeyW => Some(Nav::Up),
            KeyCode::ArrowDown | KeyCode::KeyS => Some(Nav::Down),
            KeyCode::ArrowLeft | KeyCode::KeyA => Some(Nav::Left),
            KeyCode::ArrowRight | KeyCode::KeyD => Some(Nav::Right),
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => Some(Nav::Select),
            KeyCode::Backspace => Some(Nav::Back),
            _ => None,
        }
    }
}
