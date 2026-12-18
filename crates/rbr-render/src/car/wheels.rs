//! Where a model's wheels are drawn at rest (ours). The game places each wheel node by its animation, so a model may
//! leave a class's four nodes at one point: RSF's Fiesta Rally2 and WRC 2019, DS3 WRC, i20 R5, Rally2 and WRC 2017 to
//! 2021, Polo WRC 2016 and Lada VFTS stack the tarmac ones, the i20 WRC 2020 at its right rear wheel. Drawn there,
//! three corners showed only their brake discs (the launcher's preview, the viewer's car at rest), and the i20 WRC
//! 2020's left wheels and the Fiesta Rally2's right ones, turned for the other side, showed their backs in a drive.

use glam::{Mat4, Vec3};
use rbr_formats::sgc;
use rbr_recording::WHEELS;
use std::collections::HashMap;
use std::f32::consts::PI;

use super::wheel_of;
use crate::coords;

/// The car's tyre nodes, wheels 0 to 3, in the model frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WheelPlaces {
    /// The drawn class's wheels' nodes, where their meshes are modelled.
    pub drawn: [Vec3; WHEELS],
    /// Where each wheel sits at rest: the first class's (tarmac, gravel, snow) whose four nodes are apart, each taken
    /// by the hub point nearest it (the i20 WRC 2020's gravel `lb` and `rf` are at each other's corners), else
    /// [`WheelPlaces::drawn`].
    pub rest: [Vec3; WHEELS],
    /// A wheel moved to its rest place whose faces point mostly into the car there, so it is turned by pi about up.
    /// The game sets a wheel's turn itself (`CLM_CharacterCar::Unk1ba50`, LocoMotion 0x1001ba50), so a model may leave
    /// its stacked wheels all turned for one side: the i20 WRC 2020's face right, the Fiesta Rally2's left. A wheel
    /// left where it is keeps its node's turn ([`coords::part_to_car`]): of the 412 installed tarmac wheels at their
    /// own side, it faces the normals of all but the C2 R2 Max's and Skoda 130 RS's out.
    pub turned: [bool; WHEELS],
}

/// The [`WheelPlaces`] of a parsed model (`chained` its [`sgc::chained_worlds`]) drawn with its wheels of `class`
/// (`tarmac`, `gravel`, `snow`), or `None` without four tyre nodes of that class.
pub fn wheel_places(model: &[sgc::Element], chained: &HashMap<i32, [[f32; 4]; 3]>, class: &str) -> Option<WheelPlaces> {
    let nodes = sgc::wheel_nodes_of(model, chained, class)?;
    let (drawn, rest) = (nodes.drawn.map(Vec3::from), nodes.rest.map(Vec3::from));
    // The drawn class's wheel meshes (not their `_tyre_` children), wheels 0 to 3.
    let mut wheels = [None; WHEELS];
    for element in model {
        if let sgc::Element::Mesh(mesh) = element {
            match wheel_of(&mesh.node.name) {
                Some((c, k)) if c == class && !mesh.node.name.contains("_tyre_") => wheels[k] = Some(mesh),
                _ => {}
            }
        }
    }
    let wheels: [&sgc::Mesh; WHEELS] = wheels.into_iter().collect::<Option<Vec<_>>>()?.try_into().ok()?;
    let turned = std::array::from_fn(|k| {
        let mesh = wheels[k];
        let world = chained.get(&mesh.node.id).copied().unwrap_or(mesh.node.world);
        let facing = coords::part_to_car(world, mesh.node.transform.words())
            .transform_vector3(mesh.vertices.iter().map(|v| Vec3::from(v.normal)).sum());
        rest[k] != drawn[k] && facing.x * side(k) < 0.0
    });
    Some(WheelPlaces { drawn, rest, turned })
}

/// The sign of wheel `k`'s side along the model's `x`: the left wheels' `+X`.
fn side(k: usize) -> f32 {
    if k.is_multiple_of(2) {
        1.0
    } else {
        -1.0
    }
}

/// Wheel `k`'s mesh placement (`node`, its node's [`coords::part_to_car`]) moved to the wheel's rest place, turned
/// by [`WheelPlaces::turned`].
pub fn wheel_at_rest(k: usize, places: &WheelPlaces, node: Mat4) -> Mat4 {
    if places.rest[k] == places.drawn[k] {
        return node;
    }
    let turn = if places.turned[k] { Mat4::from_rotation_y(PI) } else { Mat4::IDENTITY };
    Mat4::from_translation(places.rest[k]) * turn * Mat4::from_translation(-places.drawn[k]) * node
}
