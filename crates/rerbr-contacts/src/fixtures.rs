//! Shared fixtures of the unit tests.

use std::sync::Arc;

use glam::{Mat3, Vec3};
use rerbr_car_contract::CarPose;

use crate::find::lattice;
use crate::{BodyShape, BodyTemplate};

/// An upright box at `centre`.
pub(crate) fn boxed(centre: Vec3, half: Vec3) -> BodyShape {
    BodyShape::boxed(centre, Mat3::IDENTITY, half).unwrap()
}

pub(crate) fn cube(at: Vec3, half: f32) -> Vec<Vec3> {
    lattice()
        .filter(|l| l.iter().all(|v| *v != 0))
        .map(|l| at + Vec3::new(l[0] as f32, l[1] as f32, l[2] as f32) * half)
        .collect()
}

/// A car-like hull about the origin: a 1.8 x 4 m floor under a 1.4 x 2.4 m roof, 1 m tall (a frustum).
pub(crate) fn frustum() -> Arc<BodyTemplate> {
    let corner = |x: f32, y: f32, z: f32| [x, y, z];
    let mut v = Vec::new();
    for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        v.push(corner(0.9 * sx, 2.0 * sy, -0.5));
        v.push(corner(0.7 * sx, 1.2 * sy, 0.5));
    }
    Arc::new(BodyTemplate::of_hull(&v).unwrap())
}

pub(crate) fn hull_at(template: &Arc<BodyTemplate>, at: Vec3) -> BodyShape {
    BodyShape::of(template, &CarPose { position: at.to_array(), orientation: [0.0, 0.0, 0.0, 1.0], velocity: [0.0; 3] })
}
