//! The editor's Blender-like keymap, pure: which key with which modifiers does what.
//!
//! Bindings follow Blender 5.2's default keymap
//! (`/usr/share/blender/5.2/scripts/presets/keyconfig/keymap_data/blender_default.py`):
//! `object.select_all` on A / Alt+A / Ctrl+I, `view3d.select_box` on B and (here) a drag on empty
//! ground, `transform.translate/rotate/resize` on G/R/S, `object.delete` on X/Delete with a confirm
//! menu (Blender's `use_global` dialog), `object.duplicate_move` on Shift+D, `object.hide_view_set`
//! on H and `object.hide_view_clear` on Alt+H, `ed.undo/redo` on Ctrl+Z / Ctrl+Shift+Z (Ctrl+Y kept
//! for the old binding), the toolbar on T (`wm.context_toggle` of the toolshelf), the sidebar on N,
//! the top orthographic view on Numpad 7 (our map mode keeps its backdrops and layers), axis views on
//! Numpad 1/3 with Ctrl for the opposite, perspective/orthographic on Numpad 5, frame selected on
//! Numpad `.` and frame all on Home (`view3d.view_selected`, `view3d.view_all`), modal transform
//! confirm on LMB/Enter and cancel on RMB/Esc, fly/walk on Shift+Backquote (`view3d.navigate`).
//! Q/E turning the pending or selected prop 15 degrees and Ctrl+D duplicating in place are the old
//! editor's own bindings, kept.

use winit::keyboard::KeyCode;

/// The modifier keys held with a press.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

impl Mods {
    pub fn none() -> Mods {
        Mods::default()
    }

    #[cfg(test)]
    pub fn ctrl() -> Mods {
        Mods { ctrl: true, ..Mods::default() }
    }

    #[cfg(test)]
    pub fn shift() -> Mods {
        Mods { shift: true, ..Mods::default() }
    }

    #[cfg(test)]
    pub fn alt() -> Mods {
        Mods { alt: true, ..Mods::default() }
    }
}

/// What a key press asks for. Context-free keys (letters, numpad, function keys) map here; keys whose
/// meaning depends on the modal state (Enter, Esc, LMB/RMB, digits while transforming, X/Y axis locks)
/// are handled by the caller on top of this.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAction {
    /// G: grab (move) the selection.
    Grab,
    /// R: rotate the selection's yaw.
    Rotate,
    /// S: scale the selection's size and height where the kind has them.
    Scale,
    /// X/Y while transforming: lock to that world axis (again: release the lock).
    ConstrainX,
    ConstrainY,
    /// Z while transforming: heights where the kind has them.
    ConstrainZ,
    /// B: the next drag draws a box selection.
    Box,
    /// A: select all.
    SelectAll,
    /// Alt+A: select none.
    SelectNone,
    /// Ctrl+I: invert the selection.
    SelectInvert,
    /// X/Delete: delete the selection (through the confirm menu).
    Delete,
    /// Shift+D: duplicate the selection and grab the copy.
    DuplicateGrab,
    /// H: hide the selection.
    Hide,
    /// Alt+H: unhide everything.
    Unhide,
    /// Ctrl+Z: undo.
    Undo,
    /// Ctrl+Shift+Z (and the old Ctrl+Y): redo.
    Redo,
    /// T: toggle the toolbar.
    Toolbar,
    /// N: toggle the sidebar.
    Sidebar,
    /// Shift+Backquote: toggle fly/walk navigation.
    Fly,
    /// Numpad 1 / Ctrl+Numpad 1: front / back view.
    ViewFront,
    ViewBack,
    /// Numpad 3 / Ctrl+Numpad 3: right / left view.
    ViewRight,
    ViewLeft,
    /// Numpad 7 / Ctrl+Numpad 7: top / bottom (the top orthographic map mode).
    ViewTop,
    ViewBottom,
    /// Numpad 5: perspective/orthographic.
    ToggleOrtho,
    /// Numpad `.`: frame the selection.
    FrameSelected,
    /// Home: frame everything.
    FrameAll,
}

/// The context-free keymap: the key and modifiers to the action, or nothing (the caller owns Enter,
/// Esc, the digits and Backspace while transforming, and Q/E/Ctrl+D/Ctrl+S/M/B/Tab kept from the old
/// editor).
pub fn dispatch(code: KeyCode, mods: Mods) -> Option<KeyAction> {
    let plain = mods == Mods::none();
    let ctrl = mods.ctrl && !mods.shift && !mods.alt;
    let shift = mods.shift && !mods.ctrl && !mods.alt;
    let alt = mods.alt && !mods.ctrl && !mods.shift;
    let ctrl_shift = mods.ctrl && mods.shift && !mods.alt;
    match (code, plain, ctrl, shift, alt, ctrl_shift) {
        (KeyCode::KeyG, true, _, _, _, _) => Some(KeyAction::Grab),
        (KeyCode::KeyR, true, _, _, _, _) => Some(KeyAction::Rotate),
        (KeyCode::KeyS, true, _, _, _, _) => Some(KeyAction::Scale),
        (KeyCode::KeyX, true, _, _, _, _) => Some(KeyAction::ConstrainX),
        (KeyCode::KeyY, true, _, _, _, _) => Some(KeyAction::ConstrainY),
        (KeyCode::KeyZ, true, _, _, _, _) => Some(KeyAction::ConstrainZ),
        (KeyCode::KeyB, true, _, _, _, _) => Some(KeyAction::Box),
        (KeyCode::KeyA, true, _, _, _, _) => Some(KeyAction::SelectAll),
        // Plain X locks the axis while transforming; with no transform the caller reads it as delete.
        (KeyCode::Delete, true, _, _, _, _) => Some(KeyAction::Delete),
        (KeyCode::Backspace, true, _, _, _, _) => Some(KeyAction::Delete),
        (KeyCode::KeyD, _, _, true, _, _) => Some(KeyAction::DuplicateGrab),
        (KeyCode::KeyH, true, _, _, _, _) => Some(KeyAction::Hide),
        (KeyCode::KeyZ, _, true, _, _, _) => Some(KeyAction::Undo),
        (KeyCode::KeyT, true, _, _, _, _) => Some(KeyAction::Toolbar),
        (KeyCode::KeyN, true, _, _, _, _) => Some(KeyAction::Sidebar),
        (KeyCode::Backquote, _, _, true, _, _) => Some(KeyAction::Fly),
        (KeyCode::Numpad1, true, _, _, _, _) => Some(KeyAction::ViewFront),
        (KeyCode::Numpad3, true, _, _, _, _) => Some(KeyAction::ViewRight),
        (KeyCode::Numpad7, true, _, _, _, _) => Some(KeyAction::ViewTop),
        (KeyCode::Numpad5, true, _, _, _, _) => Some(KeyAction::ToggleOrtho),
        (KeyCode::NumpadDecimal, true, _, _, _, _) => Some(KeyAction::FrameSelected),
        (KeyCode::Home, true, _, _, _, _) => Some(KeyAction::FrameAll),
        // Ctrl for the opposite view.
        (KeyCode::Numpad1, _, true, _, _, _) => Some(KeyAction::ViewBack),
        (KeyCode::Numpad3, _, true, _, _, _) => Some(KeyAction::ViewLeft),
        (KeyCode::Numpad7, _, true, _, _, _) => Some(KeyAction::ViewBottom),
        // Alt+A is deselect, Ctrl+I inverts, Ctrl+Shift+Z redoes.
        (KeyCode::KeyA, _, _, _, true, _) => Some(KeyAction::SelectNone),
        (KeyCode::KeyI, _, true, _, _, _) => Some(KeyAction::SelectInvert),
        (KeyCode::KeyZ, _, _, _, _, true) => Some(KeyAction::Redo),
        (KeyCode::KeyY, _, true, _, _, _) => Some(KeyAction::Redo),
        // Alt+H unhides, Shift+X would delete global in Blender (kept as delete here).
        (KeyCode::KeyH, _, _, _, true, _) => Some(KeyAction::Unhide),
        (KeyCode::KeyX, _, _, true, _, _) => Some(KeyAction::Delete),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_blender_basics_dispatch() {
        assert_eq!(dispatch(KeyCode::KeyG, Mods::none()), Some(KeyAction::Grab));
        assert_eq!(dispatch(KeyCode::KeyR, Mods::none()), Some(KeyAction::Rotate));
        assert_eq!(dispatch(KeyCode::KeyS, Mods::none()), Some(KeyAction::Scale));
        assert_eq!(dispatch(KeyCode::KeyB, Mods::none()), Some(KeyAction::Box));
        assert_eq!(dispatch(KeyCode::KeyA, Mods::none()), Some(KeyAction::SelectAll));
        assert_eq!(dispatch(KeyCode::KeyA, Mods::alt()), Some(KeyAction::SelectNone));
        assert_eq!(dispatch(KeyCode::KeyI, Mods::ctrl()), Some(KeyAction::SelectInvert));
        assert_eq!(dispatch(KeyCode::KeyX, Mods::none()), Some(KeyAction::ConstrainX));
        assert_eq!(dispatch(KeyCode::KeyH, Mods::none()), Some(KeyAction::Hide));
        assert_eq!(dispatch(KeyCode::KeyH, Mods::alt()), Some(KeyAction::Unhide));
        assert_eq!(dispatch(KeyCode::KeyZ, Mods::ctrl()), Some(KeyAction::Undo));
        assert_eq!(dispatch(KeyCode::KeyZ, Mods { ctrl: true, shift: true, alt: false }), Some(KeyAction::Redo));
        assert_eq!(dispatch(KeyCode::KeyY, Mods::ctrl()), Some(KeyAction::Redo));
        assert_eq!(dispatch(KeyCode::KeyT, Mods::none()), Some(KeyAction::Toolbar));
        assert_eq!(dispatch(KeyCode::KeyN, Mods::none()), Some(KeyAction::Sidebar));
    }

    #[test]
    fn views_delete_and_duplicate_dispatch() {
        assert_eq!(dispatch(KeyCode::Delete, Mods::none()), Some(KeyAction::Delete));
        assert_eq!(dispatch(KeyCode::KeyD, Mods::shift()), Some(KeyAction::DuplicateGrab));
        assert_eq!(dispatch(KeyCode::Numpad1, Mods::none()), Some(KeyAction::ViewFront));
        assert_eq!(dispatch(KeyCode::Numpad1, Mods::ctrl()), Some(KeyAction::ViewBack));
        assert_eq!(dispatch(KeyCode::Numpad3, Mods::ctrl()), Some(KeyAction::ViewLeft));
        assert_eq!(dispatch(KeyCode::Numpad7, Mods::none()), Some(KeyAction::ViewTop));
        assert_eq!(dispatch(KeyCode::Numpad7, Mods::ctrl()), Some(KeyAction::ViewBottom));
        assert_eq!(dispatch(KeyCode::Numpad5, Mods::none()), Some(KeyAction::ToggleOrtho));
        assert_eq!(dispatch(KeyCode::NumpadDecimal, Mods::none()), Some(KeyAction::FrameSelected));
        assert_eq!(dispatch(KeyCode::Home, Mods::none()), Some(KeyAction::FrameAll));
        assert_eq!(dispatch(KeyCode::Backquote, Mods::shift()), Some(KeyAction::Fly));
        // The old editor's keys stay free for it.
        assert_eq!(dispatch(KeyCode::KeyQ, Mods::none()), None);
        assert_eq!(dispatch(KeyCode::KeyD, Mods::ctrl()), None);
        assert_eq!(dispatch(KeyCode::KeyM, Mods::none()), None);
        assert_eq!(dispatch(KeyCode::KeyW, Mods::none()), None);
    }

    #[test]
    fn x_is_an_axis_lock_not_a_delete() {
        // Plain X locks the transform to X while transforming; Delete (and Shift+X) deletes.
        assert_eq!(dispatch(KeyCode::KeyX, Mods::none()), Some(KeyAction::ConstrainX));
        assert_eq!(dispatch(KeyCode::KeyX, Mods::shift()), Some(KeyAction::Delete));
    }
}
