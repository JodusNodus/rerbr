//! Observe one sample per wheel per step, including steps off the ground.
use rerbr_car_physics::catalogue::brush;
use rerbr_tyre_model::catalogue::Built;
use rerbr_tyre_model::tread;
use rerbr_tyre_model::wheel::{Brush, Force, Input, Tyre};

/// The state that produced the force, before this contact's heat and wear.
pub type Contact = (Brush, Input, Force);

pub fn observe(built: &[Built; 4], record: impl Fn(usize, Option<Contact>) + 'static) -> [Box<dyn Tyre>; 4] {
    let record = std::rc::Rc::new(record);
    std::array::from_fn(|i| {
        let record = record.clone();
        Box::new(Spy { inner: brush(&built[i]), log: move |sample| record(i, sample) }) as _
    })
}

struct Spy<F> {
    inner: Brush,
    log: F,
}

// Forward even the optional methods. A probe that takes the trait defaults changes the car it measures.
impl<F: Fn(Option<Contact>)> Tyre for Spy<F> {
    fn contact(&mut self, x: &Input) -> Force {
        let tyre = self.inner.clone();
        let force = self.inner.contact(x);
        (self.log)(Some((tyre, *x, force)));
        force
    }

    fn airborne(&mut self, dt: f32, spin: f32, radius: f32) {
        self.inner.airborne(dt, spin, radius);
        (self.log)(None);
    }
    fn reset(&mut self) {
        self.inner.reset()
    }
    fn loaded_radius(&self, load: f32, radius: f32) -> f32 {
        self.inner.loaded_radius(load, radius)
    }
    fn vertical_force(&self, deflection: f32, radius: f32) -> f32 {
        self.inner.vertical_force(deflection, radius)
    }
    fn set_vertical_spring(&mut self, stiffness: f64) {
        self.inner.set_vertical_spring(stiffness)
    }
    fn tick(&mut self, dt: f32) {
        self.inner.tick(dt)
    }
    fn pinch(&self, deflection: f32, radius: f32, energy: f32) -> f32 {
        self.inner.pinch(deflection, radius, energy)
    }
    fn rim_force(&self, deflection: f32, radius: f32) -> f32 {
        self.inner.rim_force(deflection, radius)
    }
    fn puncture(&mut self, ratio: f32) {
        self.inner.puncture(ratio)
    }
    fn deflation(&self) -> f32 {
        self.inner.deflation()
    }
    fn set_deflation(&mut self, deflation: f32) {
        self.inner.set_deflation(deflation)
    }
    fn leaking(&self) -> bool {
        self.inner.leaking()
    }
    fn rolling_radius(&self, radius: f32) -> f32 {
        self.inner.rolling_radius(radius)
    }
    fn rim_heat(&mut self, watts: f64) {
        self.inner.rim_heat(watts)
    }
    fn renew(&mut self) {
        self.inner.renew()
    }
    fn pressure(&self) -> Option<f64> {
        self.inner.pressure()
    }
    fn tread_report(&self) -> Option<tread::Report> {
        self.inner.tread_report()
    }
}
