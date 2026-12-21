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

/// The car's tyre nodes, wheels 0 to 3, in the model frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WheelPlaces {
    /// The drawn class's wheels' nodes, where their meshes are modelled.
    pub drawn: [Vec3; WHEELS],
    /// Where each wheel sits at rest: the first class's (tarmac, gravel, snow) whose four nodes are apart, each taken
    /// by the hub point nearest it (the i20 WRC 2020's gravel `lb` and `rf` are at each other's corners), else
    /// [`WheelPlaces::drawn`].
    pub rest: [Vec3; WHEELS],
    /// Turn a wheel by pi about up when moving it across the car. A stacked set faces
    /// the side it was modelled on. The sum of the normals can point through the back
    /// of the rim even for a wheel already on its own side (Fiesta WRC 2014 gravel).
    pub turned: [bool; WHEELS],
}

/// The [`WheelPlaces`] of a parsed model (`chained` its [`sgc::chained_worlds`]) drawn with its wheels of `class`
/// (`tarmac`, `gravel`, `snow`), or `None` without four tyre nodes of that class.
pub fn wheel_places(model: &[sgc::Element], chained: &HashMap<i32, [[f32; 4]; 3]>, class: &str) -> Option<WheelPlaces> {
    let nodes = sgc::wheel_nodes_of(model, chained, class)?;
    let (drawn, rest) = (nodes.drawn.map(Vec3::from), nodes.rest.map(Vec3::from));
    let turned = std::array::from_fn(|k| drawn[k].x * rest[k].x < 0.0);
    Some(WheelPlaces { drawn, rest, turned })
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
