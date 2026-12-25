//! The gamepads' moves in the menus ([`Nav`]): the d-pad, South (A, cross) and East (B, circle) of every gamepad SDL
//! knows, polled once a frame; Start is the pause binding's.

use std::time::{Duration, Instant};

use sdl3_sys::gamepad::*;
use sdl3_sys::init::SDL_INIT_GAMEPAD;
use sdl3_sys::joystick::SDL_UpdateJoysticks;

use crate::nav::{Down, Nav};
use crate::sdl::Subsystem;

/// How often gamepads plugged in or out are looked for.
const SEARCH: Duration = Duration::from_secs(1);

const BUTTONS: [(SDL_GamepadButton, Nav); 6] = [
    (SDL_GAMEPAD_BUTTON_DPAD_UP, Nav::Up),
    (SDL_GAMEPAD_BUTTON_DPAD_DOWN, Nav::Down),
    (SDL_GAMEPAD_BUTTON_DPAD_LEFT, Nav::Left),
    (SDL_GAMEPAD_BUTTON_DPAD_RIGHT, Nav::Right),
    (SDL_GAMEPAD_BUTTON_SOUTH, Nav::Select),
    (SDL_GAMEPAD_BUTTON_EAST, Nav::Back),
];

/// The gamepads open.
pub struct Gamepads {
    pads: Vec<*mut SDL_Gamepad>,
    searched: Option<Instant>,
    _sdl: Subsystem,
}

impl Gamepads {
    pub fn open() -> Result<Gamepads, String> {
        let sdl = Subsystem::init(SDL_INIT_GAMEPAD)?;
        Ok(Gamepads { pads: Vec::new(), searched: None, _sdl: sdl })
    }

    /// The moves one of the gamepads holds down now.
    pub fn poll(&mut self, now: Instant) -> Down {
        // SAFETY: the pads are SDL's open gamepads, closed in `search` or at the drop only.
        unsafe { SDL_UpdateJoysticks() };
        if self.searched.is_none_or(|at| now - at >= SEARCH) {
            self.search();
            self.searched = Some(now);
        }
        let mut down = Down::default();
        for (button, nav) in BUTTONS {
            // SAFETY: as above.
            down[nav as usize] = self.pads.iter().any(|&pad| unsafe { SDL_GetGamepadButton(pad, button) });
        }
        down
    }

    /// Closes the gamepads unplugged and opens the ones not open yet.
    fn search(&mut self) {
        // SAFETY: `ids` is SDL's array of `count` ids, freed here; a closed pad leaves the list.
        unsafe {
            self.pads.retain(|&pad| {
                let connected = SDL_GamepadConnected(pad);
                if !connected {
                    SDL_CloseGamepad(pad);
                }
                connected
            });
            let mut count = 0;
            let ids = SDL_GetGamepads(&mut count);
            if ids.is_null() {
                return;
            }
            for &id in std::slice::from_raw_parts(ids, usize::try_from(count).unwrap_or(0)) {
                if self.pads.iter().all(|&pad| SDL_GetGamepadID(pad) != id) {
                    let pad = SDL_OpenGamepad(id);
                    if !pad.is_null() {
                        self.pads.push(pad);
                    }
                }
            }
            sdl3_sys::stdinc::SDL_free(ids.cast());
        }
    }
}

impl Drop for Gamepads {
    fn drop(&mut self) {
        // SAFETY: each pad was opened in `search` and is closed once.
        self.pads.drain(..).for_each(|pad| unsafe { SDL_CloseGamepad(pad) });
    }
}
