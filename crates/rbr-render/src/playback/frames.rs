//! The frames a played car is placed by: model to physics body, body to stage, and the tyre nodes of the model.

use crate::coords::physics_to_stage;
use glam::{Mat4, Quat, Vec3, Vec4};
use rbr_formats::data::Data;
use rbr_formats::sgc;
use rbr_recording::pose::CarPose;
use rbr_recording::WHEELS;
use std::fs;
use std::path::PathBuf;

/// The model's lateral axis, the roll axis of the tyres in model space: a positive roll turns the top of the tyre
/// forward (the top `+Y` moves toward the front `-Z`).
pub(super) const WHEEL_ROLL_AXIS: Vec3 = Vec3::NEG_X;

/// The model frame to the physics body frame. It maps front `-Z` to `-Y`, up `+Y` to `+Z` and `+X` to `+X`: a
/// mirror, which the y-z swap of [`physics_to_stage`] undoes (see the module docs).
pub(super) fn model_to_body() -> Mat4 {
    Mat4::from_cols(Vec4::X, Vec4::new(0.0, 0.0, 1.0, 0.0), Vec4::new(0.0, 1.0, 0.0, 0.0), Vec4::W)
}

/// Like `model_to_body`, with the hub's steering and camber. The axle points out on each side,
/// while model +X always points left. Keep the rolling direction horizontal in the body frame.
pub(super) fn wheel_to_body(k: usize, axle: Vec3) -> Mat4 {
    let left = if k.is_multiple_of(2) { axle } else { -axle };
    let Some(back) = Vec3::Z.cross(left).try_normalize() else {
        return model_to_body();
    };
    let left = left.normalize();
    let up = left.cross(back);
    Mat4::from_cols(left.extend(0.0), up.extend(0.0), back.extend(0.0), Vec4::W)
}

/// The physics body's frame to stage space at `car`'s pose.
pub fn car_to_stage(car: &CarPose) -> Mat4 {
    physics_to_stage() * physics_pose(car)
}

/// Model space to stage space with the model's root node at `root`'s pose (as LocoMotion poses the ghost car).
pub fn root_to_stage(root: &CarPose) -> Mat4 {
    car_to_stage(root) * model_to_body()
}

/// The car's world pose in the physics frame: its rotation then its position.
pub(super) fn physics_pose(car: &CarPose) -> Mat4 {
    Mat4::from_rotation_translation(
        Quat::from_xyzw(car.orientation[0], car.orientation[1], car.orientation[2], car.orientation[3]),
        Vec3::from(car.position),
    )
}

/// The wheels' rest places in the model, wheels 0 to 3 ([`crate::car::WheelPlaces::rest`]): where the loaded car's
/// wheel meshes are centred, the hubs they roll about, and the places the body's offset is taken from.
pub(super) fn tyre_nodes(data: &Data, car: &str) -> Result<[Vec3; WHEELS], String> {
    let path = model_path(data, car)?;
    let model = sgc::parse(&fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?)
        .map_err(|e| format!("{}: {e:?}", path.display()))?;
    crate::car::wheel_places(&model, &sgc::chained_worlds(&model), sgc::DRAWN_TYRE_CLASS)
        .map(|places| places.rest)
        .ok_or_else(|| format!("{}: not four tarmac tyre nodes", path.display()))
}

/// The body meshes' offset and the wheels' drawn places at rest, in the body frame, for the physics' rest tyre
/// `centres` and the model's tyre nodes `rest`. With the model's `root` the heights are the physics' own; without it the
/// body's height is the wheels' mean too, and the wheels stay at their nodes.
pub(super) fn rest_places(centres: [Vec3; WHEELS], rest: [Vec3; WHEELS], root: Option<Vec3>) -> (Vec3, [Vec3; WHEELS]) {
    let nodes = rest.map(|node| model_to_body().transform_point3(node));
    let mut offset = (0..WHEELS).map(|k| centres[k] - nodes[k]).sum::<Vec3>() / WHEELS as f32;
    if let Some(root) = root {
        offset.z = root.z;
    }
    let places = std::array::from_fn(|k| {
        let node = offset + nodes[k];
        root.map_or(node, |_| node.with_z(centres[k].z))
    });
    (offset, places)
}

/// The car's `.sgc` model: its `Cars.ini` entry's (an RSF car's through `Data::with_car`), else the one in its `Cars`
/// folder (the folder matches `car` ignoring case).
pub(crate) fn model_path(data: &Data, car: &str) -> Result<PathBuf, String> {
    if let Ok(path) = crate::car::model_file(data, car) {
        return Ok(path);
    }
    let cars = data.install().join("Cars");
    let folder = fs::read_dir(&cars)
        .map_err(|e| format!("{}: {e}", cars.display()))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|p| p.is_dir() && p.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(car)))
        .ok_or_else(|| format!("no car folder {car}"))?;
    fs::read_dir(&folder)
        .map_err(|e| format!("{}: {e}", folder.display()))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|p| p.extension().is_some_and(|e| e == "sgc"))
        .ok_or_else(|| format!("no .sgc in {}", folder.display()))
}
