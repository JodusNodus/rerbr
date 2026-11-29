//! The review mode's hooks in the window (`--review`, [`crate::review`]): the pointer and keys it takes.

use super::App;
use glam::Vec2;
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::keyboard::{KeyCode, PhysicalKey};

impl App {
    /// Whether the review mode took the event: the pointer (the left button pins, the right one looks), the wheel (it
    /// walks the line) and its keys. The rest is the free camera's.
    pub(super) fn review_event(&mut self, event: &WindowEvent) -> bool {
        let Some(review) = &mut self.review else { return false };
        let shift = self.held.contains(&KeyCode::ShiftLeft) || self.held.contains(&KeyCode::ShiftRight);
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                self.pointer = Some(*position);
                review.pointer_moved(Vec2::new(position.x as f32, position.y as f32));
            }
            WindowEvent::CursorLeft { .. } => {
                self.pointer = None;
                review.pointer_left();
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                review.left_button(*state == ElementState::Pressed);
            }
            WindowEvent::MouseInput { state, button: MouseButton::Right, .. } => {
                self.looking = *state == ElementState::Pressed;
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let lines = match delta {
                    MouseScrollDelta::LineDelta(x, y) => Vec2::new(*x, *y),
                    MouseScrollDelta::PixelDelta(p) => Vec2::new(p.x as f32, p.y as f32) / super::PIXELS_PER_LINE,
                };
                review.scrolled(lines, shift);
            }
            WindowEvent::KeyboardInput {
                event: KeyEvent { physical_key: PhysicalKey::Code(code), state, repeat, text, .. },
                ..
            } => {
                let pressed = *state == ElementState::Pressed;
                return review.key(*code, pressed, *repeat, shift, text.as_deref());
            }
            _ => return false,
        }
        true
    }
}
