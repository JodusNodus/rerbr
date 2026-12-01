//! The modal transforms' pure half: typed values and snapping increments.
//!
//! G grabs (moves along the ground), R rotates the yaw, S scales the size and height where the kind
//! has them. X/Y lock to the world axes (east/north), Z to heights. Typing a number sets the offset
//! (grab, metres), the yaw offset (rotate, degrees) or the factor (scale); Ctrl snaps to increments.

/// What the selection is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransformMode {
    Grab,
    Rotate,
    Scale,
}

/// The axis lock: world X (east), world Y (north), or heights where the kind has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Constraint {
    X,
    Y,
    Z,
}

/// The snapping increments while Ctrl is held (Blender snaps to its grid, rotation to 5 degrees with
/// Ctrl held during the modal; ours are coarser to suit metres and the 15-degree Q/E step).
pub fn snap_increment(mode: TransformMode) -> f64 {
    match mode {
        TransformMode::Grab => 0.5,
        TransformMode::Rotate => 15.0,
        TransformMode::Scale => 0.1,
    }
}

/// Snaps `value` to the increment (round half away from the increment's middle, like Blender's grid).
pub fn apply_snap(value: f64, increment: f64) -> f64 {
    (value / increment).round() * increment
}

/// Reads a typed number: an optional sign, digits, one point, nothing else (empty is none, not zero,
/// so backspacing to empty clears the value instead of jumping to 0).
pub fn parse_typed(text: &str) -> Option<f64> {
    let text = text.trim();
    if text.is_empty() || text == "-" || text == "." || text == "-." {
        return None;
    }
    let mut seen_point = false;
    for (i, c) in text.char_indices() {
        if c == '-' {
            if i != 0 {
                return None;
            }
        } else if c == '.' {
            if seen_point {
                return None;
            }
            seen_point = true;
        } else if !c.is_ascii_digit() {
            return None;
        }
    }
    text.parse().ok()
}

/// Splits a grab offset into its east and north parts under `constraint` (none: free).
pub fn constrain_offset((de, dn): (f64, f64), constraint: Option<Constraint>) -> (f64, f64) {
    match constraint {
        Some(Constraint::X) => (de, 0.0),
        Some(Constraint::Y) => (0.0, dn),
        // Z moves heights, not the ground: no ground offset.
        Some(Constraint::Z) => (0.0, 0.0),
        None => (de, dn),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapping_rounds_to_the_increment() {
        assert_eq!(apply_snap(2.3, 0.5), 2.5);
        assert_eq!(apply_snap(2.2, 0.5), 2.0);
        assert_eq!(apply_snap(37.0, 15.0), 30.0);
        assert_eq!(apply_snap(1.05, 0.1), 1.1);
        assert_eq!((snap_increment(TransformMode::Grab), snap_increment(TransformMode::Rotate)), (0.5, 15.0));
    }

    #[test]
    fn typed_numbers_read_signs_and_points_but_nothing_else() {
        assert_eq!(parse_typed("2.5"), Some(2.5));
        assert_eq!(parse_typed("-30"), Some(-30.0));
        assert_eq!(parse_typed(""), None);
        assert_eq!(parse_typed("-"), None);
        assert_eq!(parse_typed("3..5"), None);
        assert_eq!(parse_typed("2m"), None);
        assert_eq!(parse_typed("1.2.3"), None);
    }

    #[test]
    fn the_axis_lock_keeps_its_axis_only() {
        assert_eq!(constrain_offset((2.0, 3.0), Some(Constraint::X)), (2.0, 0.0));
        assert_eq!(constrain_offset((2.0, 3.0), Some(Constraint::Y)), (0.0, 3.0));
        assert_eq!(constrain_offset((2.0, 3.0), Some(Constraint::Z)), (0.0, 0.0));
        assert_eq!(constrain_offset((2.0, 3.0), None), (2.0, 3.0));
    }
}
