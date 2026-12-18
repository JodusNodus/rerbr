//! Which `.sgc` parts a car set draws: the wheels by tyre class, the detachable and hinged parts, and the part
//! sections of the exterior, interior and ghost sets ([`Skip`] for the rest).

use super::{
    Skip, BAKED_CREW, GHOST_PREFIX, INTERIOR_PREFIX, LOADER_DROPS, OVERLAY_PREFIX, PLANE_PREFIX, PREMOVE_PART,
    SURFACE_PARTS, UNBUILT_PREFIXES,
};
use crate::lights;
use rbr_formats::car_parts;
use rbr_formats::ini::Section;
use rbr_recording::detach;

/// The tyre class and wheel (0 to 3, `crate::playback`'s order) of an `e_wheel_<class>_<side>` node or of its
/// `e_wheel_<class>_tyre_<side>` child. The model's `+X` side (`l`) is the body's `+X`, where wheels 0 and 2 are.
pub(crate) fn wheel_of(name: &str) -> Option<(&str, usize)> {
    rbr_formats::sgc::wheel_of(name)
}

/// The wheel (0 to 3) a node name's side suffix `lf`, `rf`, `lb` or `rb` names.
fn wheel_side(side: &str) -> Option<usize> {
    ["lf", "rf", "lb", "rb"].iter().position(|s| *s == side)
}

/// The wheel (as [`wheel_of`]) whose brake disc an `e_brakedisc_<side>` or `e_brakedisc_<side>_lit` node is. The
/// disc hangs from the wheel's `e_wheelgrunk_<side>` node, which the game moves with the wheel; drawn with the body, it
/// stood out of a rim the physics placed further in (the i20 WRC 2020's front wheels).
pub(super) fn brake_disc_of(name: &str) -> Option<usize> {
    let side = name.strip_prefix("e_brakedisc_")?;
    wheel_side(side.strip_suffix("_lit").unwrap_or(side))
}

/// The detachable part a mesh is ([`detach::PARTS`]): an exterior part by its name, and an interior panel by its
/// exterior twin's (`i_door_l` goes with `e_door_l`; ours: HH flags the exterior node, and whether the interior one
/// goes with it is not traced).
pub(super) fn detach_part(name: &str) -> Option<u32> {
    let exterior = name.strip_prefix(INTERIOR_PREFIX).map(|rest| format!("e_{rest}"));
    detach::part_index(exterior.as_deref().unwrap_or(name))
}

/// The side doors and their interior panels, with the side sign of their hinge (see
/// [`coords::hinged_panel_to_car`](crate::coords::hinged_panel_to_car)): the left door's hinge axis is up, the right's is down.
pub(super) fn hinge_side(name: &str) -> Option<(&'static str, f32)> {
    match name {
        "e_door_l" => Some(("l", 1.0)),
        "i_door_l" => Some(("l", 1.0)),
        "e_door_r" => Some(("r", -1.0)),
        "i_door_r" => Some(("r", -1.0)),
        _ => None,
    }
}

/// Why the mesh `name` is not drawn in the exterior set with the wheels of `class`, or the part section it is drawn
/// with.
pub(super) fn part_for<'a>(name: &str, parts: &'a [Section], class: &str) -> Result<&'a Section, Skip> {
    part_in_set(name, parts, false, class)
}

/// [`part_for`] for the interior set: the `i_` parts it skips, and none of the others.
pub(super) fn interior_part_for<'a>(name: &str, parts: &'a [Section], class: &str) -> Result<&'a Section, Skip> {
    part_in_set(name, parts, true, class)
}

/// [`part_for`] for the ghost set: only the `ghost_` parts.
pub(super) fn ghost_part_for<'a>(name: &str, parts: &'a [Section], _class: &str) -> Result<&'a Section, Skip> {
    if !name.starts_with(GHOST_PREFIX) {
        return Err(Skip::NotGhost);
    }
    car_parts::section(parts, name).ok_or(Skip::NoSection)
}

fn part_in_set<'a>(name: &str, parts: &'a [Section], interior: bool, class: &str) -> Result<&'a Section, Skip> {
    if name.starts_with(GHOST_PREFIX) {
        return Err(Skip::Ghost);
    }
    if name.starts_with(OVERLAY_PREFIX) {
        return Err(Skip::Overlay);
    }
    if name.starts_with(PLANE_PREFIX) {
        return Err(Skip::Plane);
    }
    if name.starts_with("i_") && LOADER_DROPS.iter().any(|p| name.contains(p))
        || name == PREMOVE_PART
        || UNBUILT_PREFIXES.iter().any(|p| name.starts_with(p))
    {
        return Err(Skip::LoaderDrops);
    }
    if name.eq_ignore_ascii_case(BAKED_CREW) {
        return Err(Skip::BakedCrew);
    }
    if name.starts_with(INTERIOR_PREFIX) != interior {
        return Err(if interior { Skip::Exterior } else { Skip::Interior });
    }
    let part = car_parts::section(parts, name).ok_or(Skip::NoSection)?;
    // A lamp's part is drawn in the state its lamp is in (`lights::Switch`), so only the other switch parts are hidden.
    if lights::Switch::of_part(part, parts).is_none() && !lights::shown_at_start(part) {
        return Err(Skip::Switched);
    }
    if SURFACE_PARTS.iter().any(|p| name.contains(p)) && !name.contains(class) {
        return Err(Skip::SurfaceWheel);
    }
    if car_parts::face_blocks(part).is_empty() {
        return Err(Skip::NoShaderSlots);
    }
    Ok(part)
}
