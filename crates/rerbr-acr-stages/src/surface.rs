//! The game's physical materials as RBR surface ids. The game's own grip is not read: a material takes the RBR surface
//! of its kind by name, as the other converters' do.

/// What stands: RBR's metal barrier, as every converter's walls.
const WALL: u8 = 64;

/// The surface of the physical material `name` (`PM_SurfaceTarmacSmooth`, `PM_WallWoodTreeTrunks`).
pub fn id(name: &str) -> u8 {
    let has = |part: &str| name.contains(part);
    if has("PM_Wall") || has("PM_Dynamic") {
        WALL
    } else if has("GravelHard") {
        // Hard-packed gravel, as DiRT Rally's: NGP's deep medium gravel, which RSF's gravel roads are.
        41
    } else if has("Gravel") {
        13
    } else if has("Kerb") || has("Concrete") {
        65
    } else if has("Rock") || has("Cobble") {
        69
    } else if has("Grass") {
        113
    } else if has("Mud") {
        149
    } else if has("Dirt") || has("Soil") || has("Forest") {
        141
    } else if has("Ice") {
        117
    } else if has("Snow") {
        101
    } else {
        37
    }
}

/// Whether the surface `id` is stood against, not driven on.
pub fn stands(id: u8) -> bool {
    id == WALL
}

/// The stage's `physics=` by the surfaces along its drive, with the gravels a road can have here.
pub fn physics(along: Vec<(u8, f64)>) -> &'static str {
    rbr_btb_writer::surfaces::physics_of(along, |id| matches!(id, 13 | 41 | 141 | 149))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wall_of_rock_or_concrete_is_no_ground() {
        assert!(stands(id("PM_WallRock")) && stands(id("PM_WallConcrete")));
        assert!(!stands(id("PM_SurfaceRock")) && !stands(id("PM_SurfaceConcrete")));
    }
}
