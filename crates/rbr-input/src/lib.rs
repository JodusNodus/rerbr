//! The live drive's input: the key and device bindings ([`bindings`]), the joysticks' poll ([`devices`]) into one
//! step's [`controls`] and its payload, the menus' moves ([`nav`], [`gamepads`]), the wheel's force feedback
//! ([`ffb`]), rotation ([`wheel_rotation`], [`soft_lock`]) and rev lights ([`wheel_lights`]), and the H-shifter
//! ([`shifter`]).
//!
//! Notes: `notes/gameplay.md` "Steering input", `notes/ngp.md` "Force feedback" and "Shifting".

pub mod bindings;
pub mod controls;
pub mod devices;
pub mod ffb;
pub mod gamepads;
pub mod nav;
mod sdl;
pub mod shifter;
pub mod soft_lock;
pub mod wheel_lights;
pub mod wheel_rotation;
