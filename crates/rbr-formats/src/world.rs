//! The world's values with no game files: NGP's materials (after its stage table), the scenery solids, gravity and the
//! time step, and the world part of `physics.lsp`, from the generated [`crate::world_tables`].
//!
//! The material table is what the physical car's world reads where the stage boot would read the material manager
//! (`rbr_physics::step::read::StageWorld::surface`, the ground hit's wetness and soil depth); the solids are what
//! its contacts read of each placed prop; [`nodes`] is `physics.lsp`'s tree with the material manager's entries built
//! from the table, for a stage boot with no `physics.rbz`. `notes/physical-car.md` "Milestone: no NGP at runtime".

use crate::lsp::Node;
use crate::world_tables::{SOLIDS, TOKENS};

pub use crate::world_tables::{FLAG_NAMES, GRAVITY, MATERIALS, MAX_TIME_STEP, REAL_KEYS};

/// The material manager's entries: material ids 0 to 255.
pub const TAGS: u32 = 256;

/// One material: the manager entry's words, after NGP.dll's stage table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    /// The entry's key in `physics.lsp` (empty where the file defines none).
    pub name: &'static str,
    /// The entry's 19 `CReal` tweaks in memory order: `SolidGroundOffset`, an unnamed one, another, `myStatic`,
    /// `myKinetic`, `myStaticSoil`, `myKineticSoil`, `SinkFactor`, `SoilDensity`, `SoilParticleMass`, `SoilThickness`,
    /// `BumpAmplitude`, `BumpFrequency`, `WaterFactor`, `RollingResistance`, `CollMyHigh`, `CollMyLow`, `eHigh`,
    /// `eLow` ([`REAL_KEYS`]).
    pub reals: [f32; 19],
    /// The surface class (`Type`).
    pub class: u32,
    /// The `Flags` bit-field (`FLAG_NAMES`: `VALID`, `SOFT`, `HARD`, `BENDABLE`).
    pub flags: u32,
}

impl Material {
    /// `myStatic`.
    pub fn friction_static(&self) -> f32 {
        self.reals[3]
    }
    /// `myKinetic`.
    pub fn friction_kinetic(&self) -> f32 {
        self.reals[4]
    }
    /// `SoilThickness`, m.
    pub fn soil_thickness(&self) -> f32 {
        self.reals[10]
    }
    /// `BumpAmplitude`, m, and `BumpFrequency`, which NGP reads as the bumps' length, m (0 for a material with none).
    pub fn bumps(&self) -> (f32, f32) {
        (self.reals[11], self.reals[12])
    }
    /// `WaterFactor`.
    pub fn water_factor(&self) -> f32 {
        self.reals[13]
    }
}

/// The entry material `tag` reads (`CMaterialManager::Tag520940`): the first for tag 0, for a tag out of range, and
/// for a material whose flag bit 0 is clear.
pub fn material(tag: u32) -> &'static Material {
    match MATERIALS.get(tag as usize) {
        Some(m) if tag == 0 || m.flags & 1 != 0 => m,
        _ => &MATERIALS[0],
    }
}

/// A scenery solid's definition: what the walk makes of its `Solid` group in `physics.lsp`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SolidDef {
    pub name: &'static str,
    /// `InverseMass`: 0 for a fixed object.
    pub inverse_mass: f32,
    /// `vecLocalInverseInertiaDiagonal`.
    pub inverse_inertia: [f32; 3],
    /// `Sleepable`.
    pub sleepable: u32,
    /// `SleepDelay` (s), `LinearSleepVelocity` (m/s), `AngularSleepVelocity` (rad/s).
    pub sleep: [f32; 3],
    /// `VerySoft`.
    pub very_soft: u32,
}

impl SolidDef {
    /// The sleep settings where the solid may sleep: delay, linear and angular speeds.
    pub fn sleep(&self) -> Option<[f32; 3]> {
        (self.sleepable != 0).then_some(self.sleep)
    }
}

/// The scenery solids' definitions in registry order (`prime_lsp::SCENERY`: the solids' index in `prime.lsp`).
pub fn solids() -> &'static [SolidDef] {
    SOLIDS
}

/// One token of the world part's tree ([`nodes`]).
#[derive(Clone, Copy, Debug)]
pub enum Tok {
    /// A list opens, closes.
    O,
    C,
    /// A bare atom, a quoted name.
    A(&'static str),
    Q(&'static str),
    /// The material manager's entries, built from [`MATERIALS`].
    M,
}

/// `physics.lsp`'s parsed tree, with the material manager's entries as [`MATERIALS`] has them (the stage table's
/// values in place of the file's, the time step and gravity of the table): the tree the walk of the file makes,
/// before NGP's stage table is applied over it. Only the keys the file names are in it: an entry's unnamed reals
/// ([`REAL_KEYS`]) are not, so the walk leaves them 0 where NGP's table writes them.
pub fn nodes() -> Vec<Node> {
    let mut stack: Vec<Vec<Node>> = vec![Vec::new()];
    for &tok in TOKENS {
        match tok {
            Tok::O => stack.push(Vec::new()),
            Tok::C => {
                let list = stack.pop().expect("balanced tokens");
                stack.last_mut().expect("balanced tokens").push(Node::List(list));
            }
            Tok::A(s) => stack.last_mut().expect("a list").push(Node::Atom(s.to_owned())),
            Tok::Q(s) => stack.last_mut().expect("a list").push(Node::Quoted(s.to_owned())),
            Tok::M => stack.last_mut().expect("a list").extend(material_nodes()),
        }
    }
    let items = stack.pop().expect("the root list");
    assert!(stack.is_empty(), "balanced tokens");
    vec![Node::List(vec![Node::List(items)])]
}

/// The material manager's entries: `Name ("Name" key value ... Flags +NAME ...)`, in id order.
fn material_nodes() -> Vec<Node> {
    let atom = |s: &str| Node::Atom(s.to_owned());
    let mut out = Vec::new();
    for m in MATERIALS.iter().filter(|m| !m.name.is_empty()) {
        let mut body = vec![Node::Quoted(m.name.to_owned())];
        for (key, value) in REAL_KEYS.iter().zip(m.reals) {
            if let Some(key) = key {
                body.push(atom(key));
                body.push(atom(&value.to_string()));
            }
        }
        body.push(atom("Type"));
        body.push(atom(&m.class.to_string()));
        body.push(atom("Flags"));
        for (bit, name) in FLAG_NAMES.iter().enumerate() {
            if m.flags >> bit & 1 != 0 {
                body.push(atom(&format!("+{name}")));
            }
        }
        out.push(atom(m.name));
        out.push(Node::List(body));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_out_of_range_or_unflagged_reads_the_first_entry() {
        assert!(std::ptr::eq(material(TAGS), &MATERIALS[0]));
        assert!(std::ptr::eq(material(0), &MATERIALS[0]));
        let unflagged = MATERIALS.iter().position(|m| m.flags & 1 == 0).map(|i| i as u32);
        if let Some(tag) = unflagged.filter(|&t| t != 0) {
            assert!(std::ptr::eq(material(tag), &MATERIALS[0]));
        }
    }

    #[test]
    fn the_tree_is_one_balanced_root_group() {
        let tree = nodes();
        let [Node::List(outer)] = tree.as_slice() else { panic!("no root") };
        let [Node::List(items)] = outer.as_slice() else { panic!("no root group") };
        assert_eq!(items[0], Node::Quoted("PhysicsEngine".into()));
        assert!(items.contains(&Node::Atom("MaterialManager".into())));
    }

    #[test]
    fn every_scenery_solid_has_a_definition_in_registry_order() {
        let names: Vec<&str> = solids().iter().map(|s| s.name).collect();
        assert_eq!(names, crate::prime_lsp::SCENERY);
    }
}
