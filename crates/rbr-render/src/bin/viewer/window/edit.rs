//! The edit mode's hooks in the window (`--edit`, [`crate::edit`]): the pointer and keys it takes, and its view each frame.

use super::App;
use glam::Vec2;
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::keyboard::{KeyCode, PhysicalKey};

impl App {
    /// Whether the edit mode took the event: the pointer (the left button is the tools', the right one looks), the
    /// wheel, and the editing keys. The rest (WASD, Space, C, Shift, Escape) is the free camera's.
    pub(super) fn edit_event(&mut self, event: &WindowEvent) -> bool {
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
                if edit.map_mode() {
                    edit.map_pan_hold(*state == ElementState::Pressed);
                } else {
                    self.looking = *state == ElementState::Pressed;
                }
            }
            WindowEvent::MouseInput { state, button: MouseButton::Middle, .. } => {
                if edit.map_mode() {
                    edit.map_pan_hold(*state == ElementState::Pressed);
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
                event:
                    KeyEvent { physical_key: PhysicalKey::Code(code), state: ElementState::Pressed, repeat: false, .. },
                ..
            } => {
                let ctrl = self.held.contains(&KeyCode::ControlLeft) || self.held.contains(&KeyCode::ControlRight);
                return edit.key(*code, ctrl);
            }
            _ => return false,
        }
        true
    }
}
