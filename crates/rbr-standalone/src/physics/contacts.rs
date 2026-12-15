//! The glue between the world and `rerbr-contacts` for our physical car's body (contract item 5,
//! `notes/physical-car.md` "Body contacts"): after each car step, the ground mesh's faces under the box
//! ([`WorldQuery::ground_triangles`]), the fixed scenery's hulls and the props near it go to [`rerbr_contacts::find`],
//! each ground contact takes the friction of the material under it ([`rerbr_contacts::ground_frictions`]), the props
//! step with the car's contacts in one solve ([`Props::step`]) and the car takes its impulses through
//! [`CarPhysics::apply_impulse`].

use std::sync::Arc;

use rerbr_car_contract::{CarPhysics, WorldQuery};
use rerbr_contacts::{BoxShape, Placement, PropObject, PropPose, Props, Scenery};

/// The booted stage's solids as our contacts take them: the fixed scenery (inverse mass 0) as hulls, the props
/// (inverse mass above 0) as bodies asleep at their boot poses.
#[derive(Clone, Debug, Default)]
pub struct StageObjects {
    pub fixed: Arc<Scenery>,
    pub props: Props,
}

/// The booted stage's solids ([`StageObjects`]), read once.
pub fn scenery(runner: &rbr_physics::step::runner::Runner) -> StageObjects {
    fn placement(o: &rbr_physics::step::read::SceneryObject) -> Placement<'_> {
        Placement { key: o.grid, vertices: &o.vertices, orientation: o.orientation, position: o.position }
    }
    let objects = rbr_physics::step::read::scenery(runner);
    StageObjects {
        fixed: Arc::new(Scenery::of(objects.iter().filter(|o| o.inverse_mass == 0.0).map(placement))),
        props: Props::of(objects.iter().filter(|o| o.inverse_mass > 0.0).map(|o| PropObject {
            placement: placement(o),
            inverse_mass: o.inverse_mass,
            inverse_inertia: o.inverse_inertia,
            sleep: o.sleep,
            handle: o.handle,
        })),
    }
}

/// How far around the placed car an outside assistance clears the props the car moved, m: a car length either way,
/// so the car does not start against a post it knocked onto the road (RSF 504, a 2000 kg post 1.5 m ahead of the
/// placement held the rescued car). A guess, not NGP's (NGP's props are its own).
pub const CLEAR_REACH: f32 = 5.0;

/// What a step's contacts did, for traces and tests.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StepContacts {
    pub count: usize,
    pub deepest: f32,
    /// The total impulse's size, N s.
    pub impulse: f32,
    /// The largest single contact impulse's size, N s, and where it acted (world): what the sound hears of a hit.
    pub strongest: f32,
    pub strongest_at: [f32; 3],
    /// The props awake after the step and the impulse between the car and them (N s).
    pub props_awake: usize,
    pub prop_impulse: f32,
}

/// The contact step for one car: the stage's solids, the box at the last step, and scratch.
#[derive(Clone, Debug, Default)]
pub struct Contacts {
    scenery: Arc<Scenery>,
    props: Props,
    prev: Option<BoxShape>,
    /// The normals the box's points were pushed along at the last step: each keeps its side.
    held: rerbr_contacts::Held,
    ground: Vec<[[f32; 3]; 3]>,
    pub last: StepContacts,
    /// The last step's contacts, for the tests' traces.
    #[cfg(test)]
    pub found: Vec<rerbr_contacts::Contact>,
}

impl Contacts {
    pub fn new(objects: StageObjects) -> Contacts {
        Contacts { scenery: objects.fixed, props: objects.props, ..Contacts::default() }
    }

    /// Forget the last step's box (after a placement: the car did not travel there); the props back to their boot
    /// poses.
    pub fn reset(&mut self) {
        self.props.reset();
        self.car_placed();
    }

    /// Forget the last step's box (the car was placed, it did not travel there); the props stay where they are.
    pub fn car_placed(&mut self) {
        self.prev = None;
        self.held = [None; 26];
        self.last = StepContacts::default();
    }

    /// The moved props within [`CLEAR_REACH`] of `body`'s box at `pose` back to their boot poses (the road cleared
    /// where an outside assistance places the car, [`rerbr_contacts::Props::clear`]); how many.
    pub fn clear_props(&mut self, body: &rerbr_car_contract::BodyRead, pose: &rerbr_car_contract::CarPose) -> usize {
        let Some(shape) = BoxShape::of(body, pose) else { return 0 };
        let (low, high) = shape.bounds();
        self.props.clear(low - glam::Vec3::splat(CLEAR_REACH), high + glam::Vec3::splat(CLEAR_REACH))
    }

    /// The props moved since the boot or the last reset, at their poses now (the picture's scenery).
    pub fn moved_props(&self) -> impl Iterator<Item = PropPose> + '_ {
        self.props.moved()
    }

    /// Finds `car`'s contacts with `world`'s ground, the scenery and the props after its step of `dt`, steps the
    /// props with them and applies the car's impulses.
    pub fn step(&mut self, dt: f32, car: &mut dyn CarPhysics, world: &dyn WorldQuery) -> StepContacts {
        let (body, pose) = (car.body(), car.pose());
        let Some(now) = BoxShape::of(&body, &pose) else {
            self.last = StepContacts::default();
            return self.last;
        };
        // The query box covers the swept box: a crossing since the last step is found too.
        let (low, high) = rerbr_contacts::query_bounds(&now, self.prev.as_ref());
        world.ground_triangles(low.to_array(), high.to_array(), &mut self.ground);
        let mut contacts = {
            let props = self.props.near(low, high);
            rerbr_contacts::find_held(&now, self.prev.as_ref(), &self.held, &self.ground, &self.scenery, &props)
        };
        self.held = rerbr_contacts::held(&contacts);
        rerbr_contacts::ground_frictions(&mut contacts, world);
        #[cfg(test)]
        {
            self.found = contacts.clone();
        }
        let mut solver = rerbr_contacts::Body::of(&body, &pose);
        let impulses = self.props.step(dt, Some((&mut solver, &contacts)), world, &self.scenery);
        let mut total = glam::Vec3::ZERO;
        let (mut strongest, mut strongest_at) = (0.0f32, glam::Vec3::ZERO);
        for (at, j) in impulses {
            if j.length() > strongest {
                (strongest, strongest_at) = (j.length(), at);
            }
            car.apply_impulse(at.to_array(), j.to_array());
            total += j;
        }
        // The box after the impulses is where it is now: the next step's crossings start here.
        self.prev = Some(now);
        self.last = StepContacts {
            count: contacts.len(),
            deepest: contacts.iter().map(|c| c.depth).fold(0.0, f32::max),
            impulse: total.length(),
            strongest,
            strongest_at: strongest_at.to_array(),
            props_awake: self.props.last.awake,
            prop_impulse: self.props.last.car_impulse,
        };
        self.last
    }
}
