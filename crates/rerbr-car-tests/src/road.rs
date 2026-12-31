use rbr_formats::world::material;
use rerbr_car_contract::worlds::FlatPlane;
use rerbr_car_contract::{Bump, GroundHit, Patch, SurfaceRead, WorldQuery};

/// A flat road of one of the world's materials.
pub struct Road(pub u32);

impl WorldQuery for Road {
    fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit> {
        let m = material(self.0);
        let hit = FlatPlane.ground(from, dir, len)?;
        Some(GroundHit { surface_tags: [self.0; 2], wetness: m.water_factor(), soil_depth: m.soil_thickness(), ..hit })
    }

    fn surface(&self, _: u32) -> SurfaceRead {
        let m = material(self.0);
        SurfaceRead {
            class: m.class,
            friction_static: m.friction_static(),
            friction_kinetic: m.friction_kinetic(),
            wetness: m.water_factor(),
            soil_depth: m.soil_thickness(),
            resistance: 0.0,
        }
    }
}

/// The same road with the bumps the game's stages have on that material.
pub struct Bumpy(pub Road);

impl WorldQuery for Bumpy {
    fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit> {
        self.0.ground(from, dir, len)
    }

    fn surface(&self, tag: u32) -> SurfaceRead {
        self.0.surface(tag)
    }

    fn bump(&self, hit: &GroundHit, patch: &Patch) -> Bump {
        rbr_world::bumps::under(hit.surface_tags, hit.surface_blend, hit.point, patch)
    }
}
