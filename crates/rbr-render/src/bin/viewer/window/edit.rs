//! The edit mode's hooks in the window (`--edit`, [`crate::edit`]): the pointer and keys it takes, and its view each frame.

use super::App;
use crate::edit::keys::Mods;
use glam::Vec2;
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::keyboard::{KeyCode, PhysicalKey};

impl App {
    /// The modifier keys in the window's held set.
    fn held_mods(&self) -> Mods {
        Mods {
            ctrl: self.held.contains(&KeyCode::ControlLeft) || self.held.contains(&KeyCode::ControlRight),
            shift: self.held.contains(&KeyCode::ShiftLeft) || self.held.contains(&KeyCode::ShiftRight),
            alt: self.held.contains(&KeyCode::AltLeft) || self.held.contains(&KeyCode::AltRight),
        }
    }

    /// Whether the edit mode took the event: the pointer (the left button is the tools', the middle one
    /// orbits, the right one cancels), the wheel, and the editing keys. The rest (WASD, Space, C, Shift,
    /// Escape) is the fly camera's, which only moves in fly mode.
    pub(super) fn edit_event(&mut self, event: &WindowEvent) -> bool {
        if self.edit.is_none() {
            return false;
        }
        // Read before the editor is borrowed (it takes `&mut self.edit` below).
        let middle_mods = self.held_mods();
        let held_snapshot = self.held.clone();
        let Some(edit) = &mut self.edit else { return false };
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                self.pointer = Some(*position);
                edit.pointer_moved(Vec2::new(position.x as f32, position.y as f32));
            }
            WindowEvent::CursorLeft { .. } => {
                self.pointer = None;
                edit.pointer_left();
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                let pressed = *state == ElementState::Pressed;
                if pressed && edit.map_mode() {
                    edit.map_click();
                } else {
                    edit.left_button(pressed);
                }
            }
            WindowEvent::MouseInput { state, button: MouseButton::Right, .. } => {
                let pressed = *state == ElementState::Pressed;
                if edit.map_mode() {
                    edit.map_pan_hold(pressed);
                } else if pressed && edit.fly_mode() {
                    // Right-drag looks around in fly/walk navigation.
                    self.looking = true;
                } else if pressed {
                    // Else the right button cancels what is modal, like Blender's RMB cancel.
                    edit.right_button(true);
                } else {
                    self.looking = false;
                }
            }
            WindowEvent::MouseInput { state, button: MouseButton::Middle, .. } => {
                let pressed = *state == ElementState::Pressed;
                if edit.map_mode() {
                    edit.map_pan_hold(pressed);
                } else if pressed {
                    // Plain MMB orbits, Shift+MMB pans, Ctrl+MMB zooms.
                    if middle_mods.shift {
                        edit.start_pan();
                    } else if middle_mods.ctrl {
                        edit.start_zoom();
                    } else {
                        edit.start_orbit();
                    }
                } else {
                    edit.nav_end();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let lines = match delta {
                    MouseScrollDelta::LineDelta(x, y) => Vec2::new(*x, *y),
                    MouseScrollDelta::PixelDelta(p) => Vec2::new(p.x as f32, p.y as f32) / super::PIXELS_PER_LINE,
                };
                edit.scrolled(lines);
            }
            WindowEvent::KeyboardInput {
                event: KeyEvent { physical_key: PhysicalKey::Code(code), state, .. }, ..
            } => {
                let pressed = *state == ElementState::Pressed;
                let mut mods = Mods {
                    ctrl: held_snapshot.contains(&KeyCode::ControlLeft)
                        || held_snapshot.contains(&KeyCode::ControlRight),
                    shift: held_snapshot.contains(&KeyCode::ShiftLeft) || held_snapshot.contains(&KeyCode::ShiftRight),
                    alt: held_snapshot.contains(&KeyCode::AltLeft) || held_snapshot.contains(&KeyCode::AltRight),
                };
                if pressed {
                    match code {
                        KeyCode::ControlLeft | KeyCode::ControlRight => mods.ctrl = true,
                        KeyCode::ShiftLeft | KeyCode::ShiftRight => mods.shift = true,
                        KeyCode::AltLeft | KeyCode::AltRight => mods.alt = true,
                        _ => {}
                    }
                }
                edit.set_mods(mods);
                if pressed {
                    return edit.key(*code, mods);
                }
                return false;
            }
            _ => return false,
        }
        true
    }

    /// Mouse motion for the edit mode: a middle-mouse navigation drag takes it, so the window's look
    /// stays off while orbiting, panning or zooming.
    pub(super) fn edit_motion(&mut self, dx: f64, dy: f64) -> bool {
        match &mut self.edit {
            Some(edit) if edit.navigating() => {
                edit.nav_delta(dx as f32, dy as f32);
                true
            }
            _ => false,
        }
    }
}
