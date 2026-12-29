//! A catalogue tyre on a rig: its steady friction on any of the world's materials.
use rerbr_tyre_model::catalogue::by_name;
use rerbr_tyre_model::rig::settle;
use rerbr_tyre_model::wheel::{Brush, Input, Surface, Tyre};

/// A new tyre of its reference size on a rig: friction at a slip, 4 kN and 60 km/h unless said otherwise.
#[derive(Clone)]
pub struct Rig {
    tyre: Brush,
    pub x: Input,
    speed: f32,
}

pub fn rig(name: &str, tag: u32) -> Rig {
    rig_at(name, tag, None, None)
}

/// [`rig`] at a running pressure, kPa, and a tread started at a temperature, °C, with a share of it worn.
pub fn rig_at(name: &str, tag: u32, pressure: Option<f64>, tread: Option<(f64, f64)>) -> Rig {
    let ty = by_name(name).expect("a catalogue tyre");
    let size = ty.reference_size();
    let built = ty.build_at(&size, pressure);
    let mut tyre = Brush::with_loose(built.compound, built.loose.expect("every type has a loose tyre"));
    if let Some((start, worn)) = tread {
        tyre = tyre.with_thermal(built.thermal.expect("a tread").on_stage(start, 20.0, 20.0).worn(worn));
    }
    let m = rbr_formats::world::material(tag);
    let surface = Surface {
        class: [m.class; 2],
        friction: [m.friction_static(); 2],
        wetness: [m.water_factor(); 2],
        soil_depth: [m.soil_thickness(); 2],
        ..Surface::default()
    };
    let (radius, width) = (size.radius as f32, size.tread_width.unwrap() as f32);
    Rig {
        tyre,
        x: Input { dt: 1.0 / 720.0, load: 4000.0, radius, width, surface, ..Input::default() },
        speed: 60.0 / 3.6,
    }
}

impl Rig {
    pub fn load(mut self, load: f32) -> Rig {
        self.x.load = load;
        self
    }

    pub fn kmh(mut self, speed: f32) -> Rig {
        self.speed = speed / 3.6;
        self
    }

    /// Side and braking (or driving) force over the load, and the aligning moment, N m, at a slip angle, deg, and slip ratio.
    pub fn at(&self, deg: f32, kappa: f32) -> [f32; 3] {
        let (sin, cos) = libm::sincosf(deg.to_radians());
        let spin = (1.0 + kappa) * self.speed * cos / self.tyre.rolling_radius(self.x.radius);
        let x = Input { v_forward: self.speed * cos, v_left: self.speed * sin, spin, ..self.x };
        let f = settle(&mut self.tyre.clone(), &x, 720);
        [f.left.abs() / x.load, f.forward.abs() / x.load, f.moment_up]
    }

    pub fn side(&self) -> f32 {
        (1..=90).map(|i| self.at(i as f32 * 0.5, 0.0)[0]).fold(0.0, f32::max)
    }

    /// The braking peak short of 0.8 slip, where a locked wheel's own level begins.
    pub fn brake(&self) -> f32 {
        (1..=40).map(|i| self.at(0.0, i as f32 * -0.02)[1]).fold(0.0, f32::max)
    }

    pub fn drive(&self) -> f32 {
        (1..=40).map(|i| self.at(0.0, i as f32 * 0.02)[1]).fold(0.0, f32::max)
    }

    pub fn locked(&self) -> f32 {
        self.at(0.0, -1.0)[1]
    }

    /// The tread after `seconds` at a slip angle, deg: its temperature, °C, and the share worn off, in 1/1000.
    pub fn worked(&self, deg: f32, seconds: f32) -> [f32; 2] {
        let mut tyre = self.tyre.clone();
        let (sin, cos) = libm::sincosf(deg.to_radians());
        let spin = self.speed * cos / tyre.rolling_radius(self.x.radius);
        let x = Input { v_forward: self.speed * cos, v_left: self.speed * sin, spin, ..self.x };
        settle(&mut tyre, &x, (seconds / x.dt) as usize);
        let report = tyre.tread_report().expect("a tread");
        [report.tread as f32, 1000.0 * report.worn as f32]
    }
}
