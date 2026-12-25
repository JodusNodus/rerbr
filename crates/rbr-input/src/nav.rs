//! The menus' moves: from the keys ([`Nav::of_key`]), the gamepads ([`crate::gamepads`]) and the wheel
//! ([`crate::devices::Input::menu`]). A held d-pad repeats its move ([`Held`]), as a held key does.

use std::time::{Duration, Instant};

use winit::keyboard::KeyCode;

/// A held d-pad repeats its move after this and then this often.
const REPEAT_AFTER: Duration = Duration::from_millis(400);
const REPEAT_EVERY: Duration = Duration::from_millis(80);

/// A move in the menu: the arrows or the d-pad, the select (Enter, the gamepad's South, the wheel's gear up) and the back
/// (Escape, the pause binding, the gamepad's East, the wheel's gear down).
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

/// Which moves are held down, by [`Nav`] in [`Nav::ALL`]'s order.
pub type Down = [bool; Nav::ALL.len()];

impl Nav {
    pub const ALL: [Nav; 6] = [Nav::Up, Nav::Down, Nav::Left, Nav::Right, Nav::Select, Nav::Back];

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

/// The moves' next repeats while something holds them down.
#[derive(Debug, Default)]
pub struct Held([Option<Instant>; Nav::ALL.len()]);

impl Held {
    /// The moves made by what the gamepads and the wheel hold down at `now`: each at its press, and the d-pad's again while
    /// it is held; a device that is both moves once a press. The wheel's select and back are its gear paddles, which count
    /// only with `paddles`: a press before that makes no move, not even while it is still held after.
    pub fn moves(&mut self, gamepads: Down, wheel: Down, paddles: bool, now: Instant) -> Vec<Nav> {
        let pressed = |(&nav, held): (&Nav, &mut Option<Instant>)| {
            let (gamepad, wheel) = (gamepads[nav as usize], wheel[nav as usize]);
            let button = matches!(nav, Nav::Select | Nav::Back);
            (press(held, gamepad || wheel, !button, now) && (gamepad || paddles || !button)).then_some(nav)
        };
        Nav::ALL.iter().zip(&mut self.0).filter_map(pressed).collect()
    }
}

/// Whether a button `down` or not at `now` makes its move: at the press, and with `repeats` again while it is held;
/// `held` is its next repeat.
fn press(held: &mut Option<Instant>, down: bool, repeats: bool, now: Instant) -> bool {
    match *held {
        _ if !down => {
            *held = None;
            false
        }
        None => {
            *held = Some(now + REPEAT_AFTER);
            true
        }
        Some(next) if repeats && now >= next => {
            *held = Some(next + REPEAT_EVERY);
            true
        }
        Some(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_button_repeats() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut held = None;
        let moves = |held: &mut Option<Instant>, repeats: bool| {
            [0, 100, 399, 400, 450, 480, 560, 600].map(|ms| press(held, ms != 600, repeats, at(ms)))
        };
        assert_eq!(moves(&mut held, true), [true, false, false, true, false, true, true, false]);
        assert_eq!(held, None);
        // Select and Back move once a press.
        assert_eq!(moves(&mut held, false), [true, false, false, false, false, false, false, false]);
        assert!(press(&mut held, true, false, at(700)));
    }

    fn only(nav: Nav) -> Down {
        Nav::ALL.map(|n| n == nav)
    }

    #[test]
    fn a_device_read_twice_moves_once() {
        let (mut held, start, none) = (Held::default(), Instant::now(), Down::default());
        let at = |ms: u64| start + Duration::from_millis(ms);
        // The gamepads see the press a frame after the wheel's reader, which lets go a frame before them.
        assert_eq!(held.moves(none, only(Nav::Down), true, at(0)), [Nav::Down]);
        assert_eq!(held.moves(only(Nav::Down), only(Nav::Down), true, at(7)), []);
        assert_eq!(held.moves(only(Nav::Down), none, true, at(14)), []);
        assert_eq!(held.moves(none, none, true, at(21)), []);
        assert_eq!(held.moves(none, only(Nav::Down), true, at(28)), [Nav::Down]);
    }

    #[test]
    fn a_gear_change_held_into_a_menu_selects_nothing() {
        let (mut held, start, none) = (Held::default(), Instant::now(), Down::default());
        let at = |ms: u64| start + Duration::from_millis(ms);
        assert_eq!(held.moves(none, only(Nav::Back), false, at(0)), []);
        assert_eq!(held.moves(none, only(Nav::Back), true, at(7)), []);
        assert_eq!(held.moves(none, none, true, at(14)), []);
        assert_eq!(held.moves(none, only(Nav::Back), true, at(21)), [Nav::Back]);
        // The d-pad and a gamepad's buttons wait for nothing.
        assert_eq!(held.moves(only(Nav::Select), only(Nav::Up), false, at(28)), [Nav::Up, Nav::Select]);
    }
}
