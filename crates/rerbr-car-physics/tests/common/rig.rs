//! A catalogue tyre on a rig: its steady friction on any of the world's materials.
use rerbr_tyre_model::catalogue::{by_name, Type};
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

/// Fine clean tarmac as the stage water map blends its dry, damp and wet materials.
pub fn tarmac(w: f32, mm: f32) -> Surface {
    use rbr_formats::world::material;
    let mix = rerbr_water::family(37).unwrap().at(w);
    let friction = mix.into_iter().map(|(id, weight)| material(id).friction_static() * weight).sum();
    Surface { wetness: [w; 2], water_depth: Some(mm * 0.001), ..Surface::hard(material(37).class, friction) }
}

/// [`rig`] at a running pressure, kPa, and a tread started at a temperature, °C, with a share of it worn.
pub fn rig_at(name: &str, tag: u32, pressure: Option<f64>, tread: Option<(f64, f64)>) -> Rig {
    fitted(by_name(name).expect("a catalogue tyre"), tag, pressure, tread)
}

/// Same rig for a trial compound without changing the installed catalogue.
pub fn fitted(ty: &Type, tag: u32, pressure: Option<f64>, tread: Option<(f64, f64)>) -> Rig {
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
        self.side_peak()[0]
    }

    /// The side peak and its slip angle, deg.
    pub fn side_peak(&self) -> [f32; 2] {
        highest((1..=90).map(|i| i as f32 * 0.5).map(|deg| [self.at(deg, 0.0)[0], deg]))
    }

    pub fn brake(&self) -> f32 {
        self.brake_peak()[0]
    }

    /// The braking peak and its slip, short of 0.8, where a locked wheel's own level begins.
    pub fn brake_peak(&self) -> [f32; 2] {
        highest((1..=40).map(|i| i as f32 * 0.02).map(|slip| [self.at(0.0, -slip)[1], slip]))
    }

    pub fn drive(&self) -> f32 {
        (1..=40).map(|i| self.at(0.0, i as f32 * 0.02)[1]).fold(0.0, f32::max)
    }

    pub fn locked(&self) -> f32 {
        self.at(0.0, -1.0)[1]
    }

    /// Side force over the load per rad of slip angle, over the first half degree.
    pub fn cornering_stiffness(&self) -> f32 {
        self.at(0.5, 0.0)[0] / 0.5f32.to_radians()
    }

    /// The way rolled at 1 deg of slip angle until the side force has built to 63 % of what it settles to, m.
    pub fn relaxation(&self) -> f32 {
        let mut tyre = self.tyre.clone();
        let (sin, cos) = libm::sincosf(1f32.to_radians());
        let spin = self.speed * cos / tyre.rolling_radius(self.x.radius);
        let x = Input { v_forward: self.speed * cos, v_left: self.speed * sin, spin, ..self.x };
        let end = 0.63 * self.at(1.0, 0.0)[0] * x.load;
        let mut was = 0.0;
        for i in 0..720 {
            let now = tyre.contact(&x).left.abs();
            if now >= end {
                return (i as f32 + (end - was) / (now - was)) * x.dt * self.speed;
            }
            was = now;
        }
        f32::NAN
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

pub fn highest(curve: impl Iterator<Item = [f32; 2]>) -> [f32; 2] {
    curve.fold([0.0; 2], |most, point| if point[0] > most[0] { point } else { most })
}

/// How a type's force builds on its own ground, and what load, speed, lean, pressure, heat and wear do to it.
pub fn shape(ty: &Type, tag: u32) -> Vec<(&'static str, Vec<f32>)> {
    let r = || fitted(ty, tag, None, None);
    let sides = |of: &dyn Fn(f32) -> f32, at: &[f32]| at.iter().map(|&v| of(v)).collect::<Vec<f32>>();
    let mut lean = r();
    lean.x.camber_sin = libm::sinf(3.0f32.to_radians());
    let mut rows = vec![
        ("side at 1; 2; 4; 8; 15; 30 deg", sides(&|a| r().at(a, 0.0)[0], &[1.0, 2.0, 4.0, 8.0, 15.0, 30.0])),
        ("braking at slip 0.02; 0.05; 0.1; 0.3", sides(&|k| r().at(0.0, -k)[1], &[0.02, 0.05, 0.1, 0.3])),
        ("side peak at 0.5; 1; 2; 6; 8 kN", sides(&|kn| r().load(1000.0 * kn).side(), &[0.5, 1.0, 2.0, 6.0, 8.0])),
        ("braking peak at 0.5; 1; 2; 6; 8 kN", sides(&|kn| r().load(1000.0 * kn).brake(), &[0.5, 1.0, 2.0, 6.0, 8.0])),
        ("side peak at 30; 100; 140 km/h", sides(&|v| r().kmh(v).side(), &[30.0, 100.0, 140.0])),
        ("locked at 30; 100; 140 km/h", sides(&|v| r().kmh(v).locked(), &[30.0, 100.0, 140.0])),
        ("side at 6 deg braking at slip 0.05; 0.1; locked", sides(&|k| r().at(6.0, -k)[0], &[0.05, 0.1, 1.0])),
        ("aligning moment at 1; 3; 8 deg", sides(&|a| r().at(a, 0.0)[2], &[1.0, 3.0, 8.0])),
        ("side at 2 deg and side peak leaning 3 deg", vec![lean.at(2.0, 0.0)[0], lean.side()]),
        (
            "side at 2 deg at 150; 280 kPa",
            sides(&|p| fitted(ty, tag, Some(p.into()), None).at(2.0, 0.0)[0], &[150.0, 280.0]),
        ),
    ];
    // A studded tyre's grip knows no temperature and no wear.
    if ty.thermal.is_some() {
        let from = |c: f32, worn: f64| fitted(ty, tag, None, Some((c.into(), worn)));
        rows.extend([
            ("side peak from 10; 35; 130 C", sides(&|c| from(c, 0.0).side(), &[10.0, 35.0, 130.0])),
            ("side peak half worn", vec![from(60.0, 0.5).side()]),
            ("tread in C and wear in 1/1000 after 30 s at 6 deg", from(35.0, 0.0).worked(6.0, 30.0).to_vec()),
        ]);
    }
    rows
}

/// The owner's and the evidence's decisions as numbers; the file holds each one's bounds, reason and date.
pub fn decisions(types: &[Type]) -> Vec<(&'static str, f32)> {
    let rig_at = |name: &str, tag, pressure, tread| {
        let ty = types.iter().find(|ty| ty.name == name).expect("catalogue tyre");
        fitted(ty, tag, pressure, tread)
    };
    let rig = |name: &str, tag| rig_at(name, tag, None, None);
    let [dry, wet, gravel, damp_gravel, snow] = [37, 39, 49, 50, 101];
    let (tarmac, stones, studs) = ("rally-tarmac-dry", "rally-gravel-hard", "rally-snow");
    let t = rig(tarmac, dry);
    let peak = t.side();
    let g = rig(stones, gravel);
    let from = |name, tag, c: f64| rig_at(name, tag, None, Some((c, 0.0))).side();
    let wear = |name| rig_at(name, gravel, None, Some((60.0, 0.0))).worked(6.0, 30.0)[1];
    let s = rig(studs, snow);
    vec![
        ("a dry tarmac tyre at 30 deg over its side peak", t.at(30.0, 0.0)[0] / peak),
        ("a dry tarmac tyre at 15 deg over its side peak", t.at(15.0, 0.0)[0] / peak),
        ("a dry tarmac tyre's side grip in the wet over the dry", rig(tarmac, wet).side() / peak),
        ("a dry tarmac tyre's side grip at 1 kN over 4 kN", rig(tarmac, dry).load(1000.0).side() / peak),
        ("a dry tarmac tyre's side grip at 280 kPa over 220", rig_at(tarmac, dry, Some(280.0), None).side() / peak),
        ("a gravel tyre's side grip on gravel", g.side()),
        ("a gravel tyre at 45 deg over its side peak", g.at(45.0, 0.0)[0] / g.side()),
        ("a locked gravel wheel's side force at 6 deg over a rolling one's", g.at(6.0, -1.0)[0] / g.at(6.0, 0.0)[0]),
        ("damp gravel's side grip over dry", rig(stones, damp_gravel).side() / g.side()),
        ("a gravel tyre from 10 C over 60 C on gravel", from(stones, gravel, 10.0) / from(stones, gravel, 60.0)),
        ("a soft gravel tyre over a hard one", rig("rally-gravel-soft", gravel).side() / g.side()),
        ("a soft gravel tyre's wear over a hard one's", wear("rally-gravel-soft") / wear(stones)),
        ("a studded tyre's side grip on packed snow", s.side()),
        ("a studded tyre locked over braking on packed snow", s.locked() / s.brake()),
        ("the share of an NGP file's downforce", rerbr_car_physics::defaults::NGP_DOWNFORCE_LEVEL),
    ]
}

// (kind, material, share): dry tarmac, wet tarmac, gravel from thin to deep and wet, packed snow, bare ice.
pub const CLASSIC: [(u32, u32, f32); 10] = [
    (0, 37, 0.85),
    (0, 39, 0.85),
    (2, 38, 0.90),
    (2, 39, 0.90),
    (3, 21, 0.90),
    (3, 33, 0.90),
    (3, 23, 0.90),
    (6, 101, 0.95),
    (6, 103, 0.95),
    (6, 116, 0.95),
];
pub const SHARE_TOLERANCE: f32 = 0.015;
