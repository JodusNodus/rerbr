//! The glue between the world and `rerbr-contacts` for our physical car's body (contract item 5,
//! `notes/physical-car.md` "Body contacts"): after each car step, the ground mesh's faces under the box
//! ([`WorldQuery::ground_triangles`]) and the fixed scenery's hulls go to [`rerbr_contacts::find`], each ground
//! contact takes the friction of the material under it (the world's class, [`rerbr_contacts::ground_friction`]),
//! [`rerbr_contacts::solve`] gives the impulses and the car takes them through [`CarPhysics::apply_impulse`].

use std::collections::HashMap;
use std::sync::Arc;

use glam::Vec3;
use rerbr_car_contract::{CarPhysics, WorldQuery};
use rerbr_contacts::{BoxShape, Placement, Scenery, Source};

/// The booted stage's fixed scenery (the solids of inverse mass 0, at their boot poses) as hulls. Props (inverse
/// mass above 0) are left out: they would need their own bodies stepped.
pub fn scenery(runner: &rbr_physics::step::runner::Runner) -> Arc<Scenery> {
    let objects = rbr_physics::step::read::scenery(runner);
    Arc::new(Scenery::of(objects.iter().filter(|o| o.inverse_mass == 0.0).map(|o| Placement {
        key: o.grid,
        vertices: &o.vertices,
        orientation: o.orientation,
        position: o.position,
    })))
}

/// What a step's contacts did, for traces and tests.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StepContacts {
    pub count: usize,
    pub deepest: f32,
    /// The total impulse's size, N s.
    pub impulse: f32,
}

/// The contact step for one car: the scenery, the box at the last step, and scratch.
#[derive(Clone, Debug, Default)]
pub struct Contacts {
    scenery: Arc<Scenery>,
    prev: Option<BoxShape>,
    ground: Vec<[[f32; 3]; 3]>,
    pub last: StepContacts,
}

impl Contacts {
    pub fn new(scenery: Arc<Scenery>) -> Contacts {
        Contacts { scenery, ..Contacts::default() }
    }

    /// Forget the last step's box (after a placement: the car did not travel there).
    pub fn reset(&mut self) {
        self.prev = None;
        self.last = StepContacts::default();
    }

    /// Finds `car`'s contacts with `world`'s ground and the scenery after its step and applies their impulses.
    pub fn step(&mut self, car: &mut dyn CarPhysics, world: &dyn WorldQuery) -> StepContacts {
        let (body, pose) = (car.body(), car.pose());
        let Some(now) = BoxShape::of(&body, &pose) else {
            self.last = StepContacts::default();
            return self.last;
        };
        // The query box covers the swept box: a crossing since the last step is found too.
        let (low, high) = rerbr_contacts::query_bounds(&now, self.prev.as_ref());
        world.ground_triangles(low.to_array(), high.to_array(), &mut self.ground);
        let mut contacts = rerbr_contacts::find(&now, self.prev.as_ref(), &self.ground, &self.scenery);
        // The material under each ground face touched, once per face: the world's ray down the face's normal.
        let mut frictions: HashMap<u32, f32> = HashMap::new();
        for c in &mut contacts {
            if let Source::Ground(face) = c.source {
                c.friction = *frictions.entry(face).or_insert_with(|| {
                    let from = c.point + c.normal * 0.5;
                    let dir = -c.normal;
                    world.ground(from.to_array(), dir.to_array(), 1.0 + c.depth).map_or(c.friction, |hit| {
                        let class = world.surface(hit.surface_tags[0]).class;
                        rerbr_contacts::ground_friction(class, hit.soil_depth > 0.0)
                    })
                });
            }
        }
        let mut stats = StepContacts {
            count: contacts.len(),
            deepest: contacts.iter().map(|c| c.depth).fold(0.0, f32::max),
            impulse: 0.0,
        };
        if !contacts.is_empty() {
            let mut solver = rerbr_contacts::Body::of(&body, &pose);
            let mut total = Vec3::ZERO;
            for (at, j) in rerbr_contacts::solve(&mut solver, &contacts) {
                car.apply_impulse(at.to_array(), j.to_array());
                total += j;
            }
            stats.impulse = total.length();
        }
        // The box after the impulses is where it is now: the next step's crossings start here.
        self.prev = Some(now);
        self.last = stats;
        stats
    }
}
