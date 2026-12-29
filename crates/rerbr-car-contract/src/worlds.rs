//! Made worlds, holding none of a stage's data: for the tests, and to stand or drive a car on a flat road. A world with a
//! twist of its own wraps one of these and answers for itself only what differs.

use crate::{GroundHit, SurfaceRead, WorldQuery};

impl GroundHit {
    /// Level, hard and dry ground of the material `tag` at `point`.
    pub const fn flat(point: [f32; 3], tag: u32) -> GroundHit {
        GroundHit {
            point,
            normal: [0.0, 0.0, 1.0],
            surface_tags: [tag; 2],
            surface_blend: 0.0,
            wetness: 0.0,
            soil_depth: 0.0,
            water_depth: None,
        }
    }
}

impl SurfaceRead {
    /// Hard and dry ground of `class` at the static and the kinetic `friction` level.
    pub const fn dry(class: u32, friction: [f32; 2]) -> SurfaceRead {
        SurfaceRead {
            class,
            friction_static: friction[0],
            friction_kinetic: friction[1],
            wetness: 0.0,
            soil_depth: 0.0,
            resistance: 0.0,
        }
    }
}

/// A world that answers nothing: for a car in the air, and for one that steps on a world of its own.
#[derive(Clone, Copy, Debug, Default)]
pub struct Empty;

impl WorldQuery for Empty {
    fn ground(&self, _: [f32; 3], _: [f32; 3], _: f32) -> Option<GroundHit> {
        None
    }
    fn surface(&self, tag: u32) -> SurfaceRead {
        SurfaceRead::dry(tag, [0.0; 2])
    }
}

/// A plane of one material through `(0, 0, height)`, m, across the unit `normal`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flat {
    pub height: f32,
    pub normal: [f32; 3],
    pub tag: u32,
    pub surface: SurfaceRead,
}

impl Flat {
    /// Level dry tarmac, fine and clean, at the friction levels NGP's stage init gives that material.
    pub const TARMAC: Flat =
        Flat { height: 0.0, normal: [0.0, 0.0, 1.0], tag: 2, surface: SurfaceRead::dry(2, [1.30, 1.04]) };
}

impl WorldQuery for Flat {
    fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit> {
        let along = |v: [f32; 3]| v[0] * self.normal[0] + v[1] * self.normal[1] + v[2] * self.normal[2];
        let from = [from[0], from[1], from[2] - self.height];
        let rate = along(dir);
        if rate >= 0.0 || len < 0.0 {
            return None;
        }
        let t = -along(from) / rate;
        if t < 0.0 || t > len {
            return None;
        }
        let point = [from[0] + dir[0] * t, from[1] + dir[1] * t, from[2] + dir[2] * t + self.height];
        Some(GroundHit { normal: self.normal, ..GroundHit::flat(point, self.tag) })
    }
    fn surface(&self, _: u32) -> SurfaceRead {
        self.surface
    }
}

/// [`Flat::TARMAC`], where a material's class is its tag: a world on it can lay other materials.
#[derive(Clone, Copy, Debug, Default)]
pub struct FlatPlane;

impl WorldQuery for FlatPlane {
    fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit> {
        Flat::TARMAC.ground(from, dir, len)
    }
    fn surface(&self, tag: u32) -> SurfaceRead {
        SurfaceRead { class: tag, ..Flat::TARMAC.surface }
    }
}
