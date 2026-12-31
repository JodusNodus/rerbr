//! The glue between the world and `rerbr-contacts` for our physical car's body: after each car step,
//! the ground mesh's faces under the body's box ([`WorldQuery::ground_triangles`]), the fixed scenery's hulls and the
//! props near it go to [`rerbr_contacts::find`], each ground contact takes the friction of the material under it
//! ([`rerbr_contacts::ground_frictions`]), the props step with the car's contacts in one solve ([`Props::step`]) and
//! the car takes its impulses through [`CarPhysics::apply_impulse`]. The body is the convex hull of the car's own shape
//! ([`CarPhysics::body_hull`]), else its box.

use std::sync::Arc;

use rerbr_car_contract::{CarPhysics, WheelObstacle, WorldQuery};
use rerbr_contacts::wheel::{self, Against};
use rerbr_contacts::{
    slope, BodyShape, BodyTemplate, Give, Hull, Placement, PropObject, PropPose, Props, Scenery, Source,
};

/// The booted stage's solids as our contacts take them: the fixed scenery (inverse mass 0) as hulls, the props
/// (inverse mass above 0) as bodies asleep at their boot poses.
#[derive(Clone, Debug, Default)]
pub struct StageObjects {
    pub fixed: Arc<Scenery>,
    pub props: Props,
    /// The points of the script characters' collision boxes ([`crate::colliders`]).
    pub characters: Vec<[f32; 3]>,
}

/// The booted stage's solids ([`StageObjects`]), read once.
pub fn scenery(world: &rbr_world::WorldHandle) -> StageObjects {
    fn placement(o: &rbr_world::SceneryObject) -> Placement<'_> {
        Placement { key: o.grid, vertices: &o.vertices, orientation: o.orientation, position: o.position }
    }
    let objects = world.scenery();
    StageObjects {
        fixed: Arc::new(Scenery::of(objects.iter().filter(|o| o.inverse_mass == 0.0).map(placement))),
        characters: Vec::new(),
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

/// How far around the wheels their ground faces are fetched, m: the walk over the stage's tree reads every face of the road
/// it meets, so once every few metres and not once a step (50 us a step on RSF 345).
const NEAR: f32 = 2.0;

/// A script character's box: the "animationobject" mesh's sphere (`E02FireCollisionMesh`, 0x440980), its radius the
/// shape record's first half length, the `.rdata` float 0.3 at `0x72afcc` (`load::mesh_params` in `rbr-physics`), m.
pub const CHARACTER_RADIUS: f32 = 0.3;

/// What a step's contacts did, for traces and tests.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StepContacts {
    pub count: usize,
    pub deepest: f32,
    /// The total impulse's size, N s.
    pub impulse: f32,
    /// The largest single contact impulse's size of a hit that began in this step, as a rigid body takes it whole, N s, and
    /// where it acted (world): what the sound hears of it.
    pub strongest: f32,
    pub strongest_at: [f32; 3],
    /// The props awake after the step and the impulse between the car and them (N s).
    pub props_awake: usize,
    pub prop_impulse: f32,
    /// The body reached a script character's box in this step and not in the one before.
    pub character_hit: bool,
}

/// The contact step for one car: the stage's solids, the body's shape and its place at the last step, and scratch.
#[derive(Clone, Debug, Default)]
pub struct Contacts {
    scenery: Arc<Scenery>,
    props: Props,
    characters: Vec<glam::Vec3>,
    /// The body was within a character's box at the last step.
    touching: bool,
    /// The car's shape (its hull, else its box), built at the first step.
    template: Option<Arc<BodyTemplate>>,
    prev: Option<BodyShape>,
    /// The side each of the body's sample points was met at, which it keeps.
    held: rerbr_contacts::Held,
    /// The hits the body is still giving to.
    give: Give,
    ground: Vec<[[f32; 3]; 3]>,
    /// The ground's faces meeting the box `near_box`, for the wheels ([`Contacts::wheels`]).
    near: Vec<slope::Face>,
    near_box: Option<(glam::Vec3, glam::Vec3)>,
    /// What stood against each wheel at the last step ([`Contacts::wheels`]).
    against: [Vec<Against>; 4],
    pub last: StepContacts,
    /// The impulses the car took in the last step: the world point and the impulse (N s) of each contact.
    pub impulses: Vec<([f32; 3], [f32; 3])>,
    /// How deep they crushed the body for good and where ([`rerbr_contacts::crush`](fn@rerbr_contacts::crush)), the damage's inputs.
    pub crushes: Vec<rerbr_contacts::Crush>,
    /// The last step's contacts, for the tests' traces.
    #[cfg(test)]
    pub found: Vec<rerbr_contacts::Contact>,
}

impl Contacts {
    pub fn new(objects: StageObjects) -> Contacts {
        let characters = objects.characters.iter().map(|&c| glam::Vec3::from(c)).collect();
        Contacts { scenery: objects.fixed, props: objects.props, characters, ..Contacts::default() }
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
        self.held = Vec::new();
        self.give = Give::default();
        self.against = Default::default();
        self.near_box = None;
        self.touching = false;
        self.last = StepContacts::default();
        self.impulses.clear();
        self.crushes.clear();
    }

    /// `car`'s shape (built once).
    fn template(&mut self, car: &dyn CarPhysics) -> Option<Arc<BodyTemplate>> {
        if self.template.is_none() {
            self.template = BodyTemplate::of_body(&car.body(), car.body_hull()).map(Arc::new);
        }
        self.template.clone()
    }

    /// The moved props within [`CLEAR_REACH`] of `car`'s shape at `pose` back to their boot poses (the road cleared
    /// where an outside assistance places the car, [`rerbr_contacts::Props::clear`]); how many.
    pub fn clear_props(&mut self, car: &dyn CarPhysics, pose: &rerbr_car_contract::CarPose) -> usize {
        let Some(template) = self.template(car) else { return 0 };
        let (low, high) = BodyShape::of(&template, pose).bounds();
        self.props.clear(low - glam::Vec3::splat(CLEAR_REACH), high + glam::Vec3::splat(CLEAR_REACH))
    }

    /// The props moved since the boot or the last reset, at their poses now (the picture's scenery).
    pub fn moved_props(&self) -> impl Iterator<Item = PropPose> + '_ {
        self.props.moved()
    }

    /// Finds what stands against `car`'s wheels beside the ground under them (the fixed scenery and the ground's faces too
    /// steep to be ground) and hands it to the car for its step of `dt`, the next. The props are left to the body.
    pub fn wheels(&mut self, dt: f32, car: &mut rerbr_car_physics::Car, world: &dyn WorldQuery) {
        let discs = car.wheel_discs();
        let up = glam::Vec3::from(car.pose().rotate([0.0, 0.0, 1.0]));
        let (mut low, mut high) = (glam::Vec3::MAX, glam::Vec3::MIN);
        for d in &discs {
            let (at, v) = (glam::Vec3::from_array(d.centre), glam::Vec3::from_array(d.velocity));
            let far = glam::Vec3::splat(slope::FAR * (libm::hypotf(d.radius, d.half_width) + v.length() * dt));
            (low, high) = (low.min(at - far), high.max(at + far));
        }
        if !self.near_box.is_some_and(|(l, h)| l.cmple(low).all() && h.cmpge(high).all()) {
            let far = glam::Vec3::splat(NEAR);
            (low, high) = (low - far, high + far);
            world.ground_triangles(low.to_array(), high.to_array(), &mut self.ground);
            self.near.clear();
            self.near.extend(self.ground.iter().filter_map(slope::Face::of));
            self.near_box = Some((low, high));
        }
        let (ground, steep): (Vec<&slope::Face>, Vec<&slope::Face>) =
            self.near.iter().partition(|f| f.normal.dot(up) >= rerbr_car_physics::suspension::MIN_GROUND_COS);
        let steep: Vec<Hull> = steep.iter().filter_map(|f| wheel::face(&f.corners.map(|v| v.to_array()))).collect();
        for (disc, held) in discs.iter().zip(&mut self.against) {
            *held = wheel::against(disc, dt, held, &steep, &self.scenery);
        }
        // Where the ground under a wheel is not one plane, the parts of it the tread is on.
        let parts = discs.iter().enumerate().filter(|(_, d)| slope::broken(d, dt, ground.iter().copied()));
        let parts: Vec<(usize, WheelObstacle)> = parts
            .filter_map(|(i, d)| Some((i, d, car.ground_under(i, world)?)))
            .flat_map(|(i, d, hit)| {
                let plane = (glam::Vec3::from_array(hit.point), glam::Vec3::from_array(hit.normal).normalize());
                slope::under(d, dt, plane, ground.iter().copied()).into_iter().map(move |o| (i, o))
            })
            .collect();
        let all = self.against.iter().enumerate().flat_map(|(i, w)| w.iter().map(move |&(_, o)| (i, o)));
        car.set_wheel_obstacles(all.chain(parts));
    }

    /// Finds `car`'s contacts with `world`'s ground, the scenery and the props after its step of `dt`, steps the
    /// props with them and applies the car's impulses.
    pub fn step(&mut self, dt: f32, car: &mut dyn CarPhysics, world: &dyn WorldQuery) -> StepContacts {
        let (body, pose) = (car.collision_body(), car.pose());
        let Some(template) = self.template(car) else {
            self.last = StepContacts::default();
            self.impulses.clear();
            self.crushes.clear();
            return self.last;
        };
        let now = BodyShape::of(&template, &pose);
        // The query box covers the swept shape: a crossing since the last step is found too.
        let (low, high) = rerbr_contacts::query_bounds(&now, self.prev.as_ref());
        // Asked again every step: faces kept from a larger box are not the same faces (1 in 46 differed). The tree's
        // walk tests turned boxes, so for this box it can skip a leaf whose face does meet it. An exact cache would
        // need each leaf's path through the tree.
        world.ground_triangles(low.to_array(), high.to_array(), &mut self.ground);
        let mut contacts = {
            let props = self.props.near(low, high);
            rerbr_contacts::find_held(&now, self.prev.as_ref(), &self.held, &self.ground, &self.scenery, &props)
        };
        self.held = rerbr_contacts::held(&contacts, &self.held);
        rerbr_contacts::ground_frictions(&mut contacts, world);
        #[cfg(test)]
        {
            self.found = contacts.clone();
        }
        let hull = |source| match source {
            Source::Hull(k) => Some((self.scenery.hull(k), 0.0)),
            _ => None,
        };
        self.give.limit(&mut contacts, &rerbr_contacts::Objects { ground: &self.ground, hull: &hull }, dt);
        let mut solver = rerbr_contacts::Body::of(&body, &pose);
        let before = solver;
        let solved = self.props.step(dt, Some((&mut solver, &contacts)), world, &self.scenery);
        let hull = |source| match source {
            Source::Hull(k) => Some((self.scenery.hull(k), 0.0)),
            Source::Prop(k) => Some(self.props.hull(k)),
            Source::Ground(_) => None,
        };
        let objects = rerbr_contacts::Objects { ground: &self.ground, hull: &hull };
        let told = self.give.told(&contacts, &solved.giving, &solved.rigid, &solved.rows());
        self.crushes = rerbr_contacts::crush(&now, &before, &contacts, &told, &objects);
        let (strongest, strongest_at) = told
            .iter()
            .map(|&(k, j)| (j.length(), contacts[k].point))
            .fold((0.0, glam::Vec3::ZERO), |most, hit| if hit.0 > most.0 { hit } else { most });
        self.impulses.clear();
        let mut total = glam::Vec3::ZERO;
        for (_, at, j) in solved.impulses {
            self.impulses.push((at.to_array(), j.to_array()));
            car.apply_impulse(at.to_array(), j.to_array());
            total += j;
        }
        let push = solved.push;
        // The depth is worked off in the pose for this step, not in the velocity.
        car.displace((push.v * dt).to_array(), (push.w * dt).to_array());
        // The original's box retires the car in every step of the contact; ours, once for each time it is reached.
        let touching = self.characters.iter().any(|&c| now.reaches(c, CHARACTER_RADIUS));
        let character_hit = touching && !self.touching;
        self.touching = touching;
        // The shape after the impulses is where it is now: the next step's crossings start here.
        self.prev = Some(now);
        self.last = StepContacts {
            count: contacts.len(),
            deepest: contacts.iter().map(|c| c.depth).fold(0.0, f32::max),
            impulse: total.length(),
            strongest,
            strongest_at: strongest_at.to_array(),
            props_awake: self.props.last.awake,
            prop_impulse: self.props.last.car_impulse,
            character_hit,
        };
        self.last
    }
}
