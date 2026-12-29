use rerbr_car_contract::worlds::FlatPlane;
use rerbr_car_contract::{GroundHit, SurfaceRead, WorldQuery};

/// A flat road of one of the world's materials.
pub struct Pad(pub u32);

impl WorldQuery for Pad {
    fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit> {
        let m = rbr_formats::world::material(self.0);
        let hit = FlatPlane.ground(from, dir, len)?;
        Some(GroundHit { surface_tags: [self.0; 2], wetness: m.water_factor(), soil_depth: m.soil_thickness(), ..hit })
    }

    fn surface(&self, tag: u32) -> SurfaceRead {
        let m = rbr_formats::world::material(tag);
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
