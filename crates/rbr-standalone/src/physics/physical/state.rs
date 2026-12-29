//! Our car as the rest of the program reads it ([`Physical::state`]): the one place where its physics' values become
//! [`CarState`]'s. A field left at its default is one our car does not have; [`rbr_recording::car`] says what each means.

use rbr_gameplay::car_damage::bodywork;
use rbr_recording::car::{
    Body, Brake, CarState, Contact, Driveline, Engine, Gears, Motion, Oil, Ratios, Sector, ShiftPoints, Strut, Tyre,
    Wheel, GEARS, KELVIN, SECTORS, SHIFT_GEARS,
};
use rbr_recording::pose::{to_car, WheelPose};
use rerbr_car_contract::{CarPhysics, WheelRead};
use rerbr_tyre_model::tread::Report;

use super::car::Physical;
use super::damage::Damage;
use super::rest;

/// How far a gear is going in while one does: between the click's threshold (0.001) and the one a bank with its own gear
/// sound sets (1, `rbr_sound::fmod`), as NGP's 0.45 to 1.
const SHIFTING: f32 = 0.5;
/// The 1.02 sim's turbo speed over the model's on one drive, so the whine keeps the pitch range `rbr-sound`'s constants
/// were set for: 0.79 at the median, 0.78 at the 99th percentile (Fiesta Rally2, track-11_O, 90 s of autopilot, both read
/// from the same run; `notes/sound.md`). The model's shaft runs faster (its design speed, `rbr_engine::turbo::OMEGA_STAR`,
/// is a guess).
const MODEL_TURBO_SPEED: f32 = 0.78;
/// The blow-off valve's lift fully open in the 1.02 sim's units (state `+0x48`, `TurboBlowOffCoefficient_NGP`): 1e-4 on
/// the Fiesta Rally2 with the valve open.
const BLOW_OFF_LIFT: f32 = 1e-4;

/// The spec's gearing the reads need beside the contract: the total ratios (gear × final drive) of the forward
/// gears and of reverse, the driven wheels and the wheels' radii (the engine speed the gear gives).
#[derive(Clone, Debug)]
pub struct Gearing {
    forward: Vec<f32>,
    reverse: f32,
    driven: Vec<usize>,
    radii: [f32; 4],
    /// The sound's tooth counts: each forward gear's and reverse's input pinion ([`rest::pinion_teeth`]).
    pinions: Vec<u32>,
    reverse_pinion: u32,
}

impl Gearing {
    /// `radii`: the radii the wheels roll on, m.
    pub fn of(spec: &rbr_car_spec::car::Car, radii: [f32; 4]) -> Gearing {
        let final_drive = spec.driveline.final_drive.unwrap_or(1.0) as f32;
        let forward = spec.driveline.gear_ratios.iter().map(|r| *r as f32 * final_drive).collect();
        let reverse = spec.driveline.reverse_ratio.unwrap_or(0.0).abs() as f32 * final_drive;
        let driven = match spec.driveline.layout.unwrap_or(rbr_car_spec::Layout::Awd) {
            rbr_car_spec::Layout::Fwd => vec![0, 1],
            rbr_car_spec::Layout::Rwd => vec![2, 3],
            rbr_car_spec::Layout::Awd => vec![0, 1, 2, 3],
        };
        let pinions = spec.driveline.gear_ratios.iter().map(|r| rest::pinion_teeth(*r)).collect();
        let reverse_pinion = spec.driveline.reverse_ratio.map_or(0, rest::pinion_teeth);
        Gearing { forward, reverse, driven, radii, pinions, reverse_pinion }
    }

    /// The total ratio (gear × final drive) of `gear` (the drive's numbers: -1 reverse, 0 neutral), 0 out of gear.
    fn total(&self, gear: i32) -> f32 {
        match gear {
            -1 => self.reverse,
            _ => usize::try_from(gear - 1).ok().and_then(|g| self.forward.get(g)).copied().unwrap_or(0.0),
        }
    }

    /// The input pinion's tooth count in `gear` (the drive's numbers), 0 in neutral.
    fn pinion(&self, gear: i32) -> u32 {
        match gear {
            -1 => self.reverse_pinion,
            _ => usize::try_from(gear - 1).ok().and_then(|g| self.pinions.get(g)).copied().unwrap_or(0),
        }
    }

    /// The driven wheels' mean spin, rad/s (their rim speeds over their radii).
    pub fn drive_speed(&self, wheels: &[WheelRead; 4]) -> f32 {
        let spin: f32 = self.driven.iter().map(|&i| wheels[i].rim_speed / self.radii[i]).sum();
        spin / self.driven.len().max(1) as f32
    }

    /// The engine speed forward gear `gear` gives the wheels' drive speed, rad/s (0 out of a forward gear).
    pub fn geared(&self, gear: i32, wheels: &[WheelRead; 4]) -> f32 {
        match usize::try_from(gear - 1).ok().and_then(|g| self.forward.get(g)) {
            Some(ratio) => ratio * self.drive_speed(wheels),
            None => 0.0,
        }
    }

    /// The drive speed and the ratios in the HUD's gear numbers (0 reverse, 1 neutral, 2 first).
    fn ratios(&self, wheels: &[WheelRead; 4]) -> Ratios {
        let mut gears = [0.0; GEARS];
        gears[0] = self.reverse;
        for (slot, ratio) in gears[2..].iter_mut().zip(&self.forward) {
            *slot = *ratio;
        }
        let count = (2 + self.forward.len()).min(GEARS) as u32;
        Ratios { drive_speed: self.drive_speed(wheels), count, gears }
    }
}

impl Physical {
    /// The car after the last step.
    pub fn state(&self) -> CarState {
        let (pose, rest) = (self.pose(), &self.rest);
        let (acceleration, angular_acceleration) = self.car.body_acceleration();
        let cg = self.car.body().cg;
        CarState {
            speed: pose.speed(),
            body: Body { root: Some([-cg[0], -cg[1], rest.model_origin - cg[2]]), ..self.body() },
            motion: Motion {
                angular_velocity: self.car.body().angular_velocity,
                acceleration: to_car(pose.orientation, acceleration),
                angular_acceleration: to_car(pose.orientation, angular_acceleration),
            },
            engine: self.engine(),
            driveline: self.driveline(),
            wheels: self.wheel_states(),
            brake: self.control.brake,
            handbrake: self.control.handbrake,
            battery: self.volts(),
            bodywork: bodywork(&self.carried_damage()),
            dents: self.damage().map_or_else(|| CarState::default().dents, Damage::dents),
            ..CarState::default()
        }
    }

    /// Where it is. Its wheels' anchors are the tyres' centres: no hub offsets.
    pub fn body(&self) -> Body {
        let wheels = self.wheels().map(|wheel| WheelPose { hub_offset: 0.0, ..wheel.pose });
        let mut body = Body {
            pose: self.pose(),
            wheels,
            track: self.hint,
            assist: self.rescue.assistance(),
            brake_lamp: self.control.brake,
            ..Body::default()
        };
        (body.shake[0], body.shake[2]) = (self.seat.torso(), self.seat.head());
        body
    }

    /// Nothing of the engine breaks into misfires or steam. Its coolant is one lump, the radiator's the engine's; its own
    /// temperature is the oil's, by which its friction goes.
    fn engine(&self) -> Engine {
        let (drive, rest, heat) = (self.car.drive(), &self.rest, self.car.engine_heat());
        let engine = Engine {
            speed: drive.engine_speed,
            runs: drive.engine_speed > 0.0,
            throttle: drive.throttle,
            idle_rpm: rest.idle_rpm,
            min_rpm: rest.min_rpm,
            // NGP's is 1 as a crank begins on a full battery and falls as it drains: ours has no battery, so it holds while
            // the starter turns the engine and a moment after ([`STARTER_HOLD`]).
            starter: if self.starter > 0.0 { 1.0 } else { 0.0 },
            coolant: heat.coolant(),
            radiator: heat.coolant(),
            temperature: heat.oil(),
            oil: Some(Oil { temperature: heat.oil(), pressure: heat.oil_pressure(drive.engine_speed) }),
            ..Engine::default()
        };
        let (model, turbo) = self.car.engine_telemetry();
        if turbo {
            with_turbo(engine, &model)
        } else {
            engine
        }
    }

    /// The gearbox turns with the engine and carries the clutch's torque, the final drive turns with the driven wheels and
    /// carries that times the total ratio (as NGP's drive has them), over the torques of [`rest::Rest::whine`]. The tooth
    /// counts come from the ratios ([`rest::pinion_teeth`], [`rest::crown_teeth`]). No dogs grind.
    fn driveline(&self) -> Driveline {
        let (drive, rest, wheels) = (self.car.drive(), &self.rest, self.car.wheels());
        let (gearing, clutch) = (&self.gearing, self.car.clutch_torque());
        let [gearbox_torque, final_drive_torque] = rest.whine;
        let rims = gearing.driven.iter().map(|&i| wheels[i].rim_speed).sum::<f32>();
        Driveline {
            gear: drive.gear + 1,
            gearbox: Gears::new(drive.engine_speed, gearing.pinion(drive.gear), clutch.abs(), gearbox_torque),
            final_drive: Gears::new(
                gearing.drive_speed(&wheels),
                rest.diff_teeth,
                (clutch * gearing.total(drive.gear)).abs(),
                final_drive_torque,
            ),
            shift: if self.shift > 0.0 { SHIFTING } else { 0.0 },
            road_speed: rims / gearing.driven.len().max(1) as f32,
            ratios: gearing.ratios(&wheels),
            shift_points: self.shift_points(),
            ..Driveline::default()
        }
    }

    /// Each forward gear's race shift point and the rev limit; no downshift points.
    pub fn shift_points(&self) -> ShiftPoints {
        let rpm = |rad_s: f32| rad_s * 30.0 / std::f32::consts::PI;
        let top = self.car.top_gear();
        let mut up = [0.0; SHIFT_GEARS];
        for gear in 1..top {
            if let Some(slot) = up.get_mut(gear as usize + 1) {
                *slot = rpm(self.car.shift_rpm(gear));
            }
        }
        ShiftPoints { up, down: [0.0; SHIFT_GEARS], limit: rpm(self.car.drive().rev_limit) }
    }

    fn wheel_states(&self) -> [Wheel; 4] {
        // The wheels from the centre of gravity, as the pose is.
        let (reads, heard, pose) = (self.wheels(), self.car.wheel_sounds(), self.pose());
        let (rims, air_lost) = (self.car.rim_reads(), self.car.tyre_deflation());
        let (struts, discs) = (self.car.struts(), self.car.disc_temperatures());
        let (treads, pressures) = (self.car.tread_reports(), self.car.tyre_pressures());
        std::array::from_fn(|k| {
            // Where it meets the road: the hub is half a wheel over that.
            let [x, y, hub] = reads[k].pose.anchor;
            let (strut, disc) = (&struts[k], discs[k] + KELVIN);
            Wheel {
                at: pose.to_world([x, y, hub - self.car.rolling_radius(k)]),
                air_lost: air_lost[k],
                rim_load: rims[k].load,
                strut: Strut {
                    travel: strut.length,
                    rollbar: strut.rollbar,
                    spring: strut.spring,
                    damper: strut.damper,
                    total: strut.total,
                    piston_velocity: heard[k].strut_velocity,
                    helper: i32::from(strut.helper_active),
                    faded: 0.0,
                },
                brake: Brake { layer: disc, disc, wear: 0.0 },
                tyre: Tyre { studded: self.rest.studded, ..tyre(pressures[k], treads[k].as_ref()) },
                ..rolling(&reads[k], &heard[k])
            }
        })
    }

    /// The electrical system's voltage ([`rest::volts`]), cranking as long as the starter is heard.
    fn volts(&self) -> f32 {
        rest::volts(self.car.drive().engine_speed, self.starter > 0.0)
    }
}

/// The tyre at the pressure it was built with (cold: no rise with heat), and its tread's `report`: zeros for a tyre
/// without a temperature. Its grip follows the tread's temperature alone (the makers' windows are probe readings in the
/// tread, `tread::Tread::grip_temperature`), where NGP's follows mostly the surface's; `optimum` is the middle of the
/// compound's window. The wear is the share of the tread's depth worn off, which `grip` leaves out, as NGP's does.
fn tyre(pressure: f32, report: Option<&Report>) -> Tyre {
    let Some(report) = report else {
        return Tyre { pressure, ..Tyre::default() };
    };
    let kelvin = |celsius: f64| celsius as f32 + KELVIN;
    Tyre {
        pressure,
        air: kelvin(report.carcass),
        carcass: kelvin(report.carcass),
        tread: kelvin(report.tread),
        sector: 0,
        sectors: [Sector { temperature: kelvin(report.surface), wear: report.worn as f32 }; SECTORS],
        grip: report.grip as f32,
        grip_temperature: kelvin(report.tread),
        optimum: kelvin(report.optimum),
        ..Tyre::default()
    }
}

/// `engine` with the engine model's turbo, in the 1.02 sim's units (`Sim7D30` 0x517d30): the shaft's speed (scaled), the
/// boost over the air and the blow-off valve's flow, `(boost - air) * lift * 0.05`.
fn with_turbo(engine: Engine, model: &rbr_engine::Telemetry) -> Engine {
    let air = if model.air_pressure > 0.0 { model.air_pressure } else { model.boost_pressure.max(1.0) };
    Engine {
        turbo_speed: model.turbo_speed * MODEL_TURBO_SPEED,
        boost: model.boost_pressure / air,
        blow_off: (model.boost_pressure - air).max(0.0) * (model.blow_off * BLOW_OFF_LIFT) * 0.05,
        boost_pressure: model.boost_pressure,
        anti_lag: model.anti_lag,
        ..engine
    }
}

/// Ours: the soil a tyre throws, l/s, from our patch's drag speeds, m/s, which NGP's soil flow
/// (`tyre::noise_signal` in `rbr-physics`) follows closely: NGP's Fiesta Rally2 pack on gravel (RSF stage 101 Autiovaara
/// II, the autopilot, 12000 steps at 0 to 30 m/s, front left wheel under load) gave a least-squares fit
/// `2.92 |R w + v_long| + 4.87 |v_lat|` (corr 0.988, the long slip velocity alone 0.95, the tyre's force magnitude 0.35: it
/// sits at the friction limit whenever sliding). Median 2.5 and 90th percentile 12.3 there, so the gravel hits' period
/// `50 / (soil + 0.01)` frames runs from 4 to 20 frames; a freely rolling wheel (0.3) one every 3 s or so, as NGP's.
const SOIL_SLIP: f32 = 2.92;
const SOIL_LATERAL: f32 = 4.87;

/// One wheel's contact and strut as they are heard. Its slide is the brush's combined
/// slip, 1 where the patch slides whole, the force's peak for a pure slip. How fast the ground presses the tread in is left
/// 0: the rumble adds 1 to it, so it only matters below -1 m/s. The bump is the compression speed while the strut rides its
/// bump rubber.
fn rolling(wheel: &WheelRead, heard: &rerbr_car_physics::WheelSound) -> Wheel {
    let contact = wheel.on_ground.then_some(Contact {
        surfaces: heard.tags,
        share: heard.blend,
        speed: heard.ground_speed,
        slide: heard.slide,
        spin_slip: heard.spin_slip,
        load: wheel.load,
        soil: SOIL_SLIP * heard.slip_speed + SOIL_LATERAL * heard.lateral_speed,
        press: 0.0,
    });
    Wheel {
        contact,
        rim_speed: wheel.rim_speed,
        strut_velocity: heard.strut_velocity,
        bump: heard.bump,
        ..Wheel::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbr_sound::voice::Material;
    use rerbr_car_physics::WheelSound;

    #[test]
    fn a_tyre_s_grip_follows_its_tread_and_one_without_a_temperature_has_only_its_pressure() {
        let report = Report {
            budget: Default::default(),
            surface: 95.0,
            tread: 65.0,
            carcass: 60.0,
            grip: 0.97,
            worn: 0.125,
            optimum: 70.0,
        };
        let warm = tyre(2.0e5, Some(&report));
        assert_eq!((warm.grip_temperature, warm.tread), (338.15, 338.15), "not its surface's slide spikes");
        assert_eq!((warm.sectors[3].temperature, warm.wear(), warm.optimum), (368.15, 0.125, 343.15));
        assert_eq!(tyre(2.0e5, None), Tyre { pressure: 2.0e5, ..Tyre::default() });
    }

    fn read(load: f32, on_ground: bool) -> WheelRead {
        WheelRead {
            pose: WheelPose {
                anchor: [0.0; 3],
                orientation: [0.0, 0.0, 0.0, 1.0],
                axle: [1.0, 0.0, 0.0],
                hub_offset: 0.0,
                roll: 0.0,
                strut_travel: 0.0,
            },
            spin: 0.0,
            rim_speed: 0.0,
            load,
            longitudinal_slip: 0.0,
            lateral_slip: 0.0,
            surface: None,
            on_ground,
            lateral_force: 0.0,
            longitudinal_force: 0.0,
            aligning_moment: 0.0,
            contact_forward_speed: 0.0,
        }
    }

    /// The first surface id whose first material is `material`, a road surface of one material.
    fn surface(material: Material) -> u32 {
        let of = |id: u32| on_ground(&WheelSound { tags: [id; 2], ..Default::default() }).materials;
        (1..256).find(|&id| of(id)[0].0 == material && of(id)[1].1 == 0.0).unwrap()
    }

    /// What the sound makes of a wheel on the ground.
    fn on_ground(heard: &WheelSound) -> rbr_sound::tyre::WheelSound {
        rbr_sound::tyre::wheel(&super::rolling(&read(4000.0, true), heard).contact.unwrap())
    }

    fn heard(tag: u32, slide: f32, spin_slip: f32) -> WheelSound {
        WheelSound { tags: [tag; 2], slide, spin_slip, ground_speed: 25.0, ..Default::default() }
    }

    #[test]
    fn a_rolling_wheel_rolls_and_a_sliding_one_screeches_by_its_surface() {
        let play = |tag: u32, slide: f32, spin_slip: f32| on_ground(&heard(tag, slide, spin_slip));
        for material in [Material::Tarmac, Material::Gravel] {
            let tag = surface(material);
            let rolling = play(tag, 0.0, 0.0);
            assert_eq!(rolling.materials[0].0, material);
            assert!(rolling.materials[0].1 > 0.0, "{material:?} rolls");
            assert_eq!(rolling.skid, 0.0, "{material:?} rolling: no skid");
            let sliding = play(tag, 1.2, 40.0);
            assert_eq!(sliding.skid, 1.0, "{material:?} sliding: the skid loops are on");
            if material == Material::Tarmac {
                assert!(sliding.squeal[0] > 0.1, "{material:?} squeals {:?}", sliding.squeal);
            } else {
                assert!(sliding.skid_level[0] > 0.5, "{material:?} skids {:?}", sliding.skid_level);
            }
        }
        // Each wheel plays the surface it stands on: tarmac and gravel differ in material.
        assert_ne!(
            play(surface(Material::Tarmac), 0.0, 0.0).materials[0].0,
            play(surface(Material::Gravel), 0.0, 0.0).materials[0].0
        );
    }

    #[test]
    fn gravel_hits_come_faster_with_the_slip_and_tarmac_has_none() {
        let period = |tag: u32, slip: f32| {
            let h = WheelSound { tags: [tag; 2], slip_speed: slip, ground_speed: 20.0, ..Default::default() };
            on_ground(&h).grus_frames
        };
        let gravel = surface(Material::Gravel);
        let (rolling, spinning, sliding) = (period(gravel, 0.1), period(gravel, 3.0), period(gravel, 10.0));
        assert!(rolling > spinning && spinning > sliding && sliding >= 1, "{rolling} {spinning} {sliding}");
        assert_eq!(period(surface(Material::Tarmac), 10.0), 0);
    }

    #[test]
    fn a_wheel_in_the_air_touches_nothing() {
        assert_eq!(super::rolling(&read(0.0, false), &heard(1, 2.0, 50.0)).contact, None);
    }

    #[test]
    fn the_valve_flows_only_while_the_charge_is_over_the_air() {
        let model = rbr_engine::Telemetry {
            boost_pressure: 2.5e5,
            air_pressure: 1e5,
            blow_off: 1.0,
            ..rbr_engine::Telemetry::default()
        };
        let of = |model: &rbr_engine::Telemetry| {
            let engine = super::with_turbo(Engine::default(), model);
            (engine.boost, engine.blow_off > 0.0)
        };
        assert_eq!(of(&model), (2.5, true));
        assert_eq!(of(&rbr_engine::Telemetry { boost_pressure: 0.8e5, ..model }), (0.8, false));
        // Before the model's first step there is no air yet: the charge reads as the air's.
        assert_eq!(of(&rbr_engine::Telemetry { air_pressure: 0.0, ..model }), (1.0, false));
    }

    #[test]
    fn a_strut_riding_its_bump_rubber_knocks() {
        let frame = 1.0 / 60.0;
        let mut s = rbr_sound::suspension::Suspension::new([1.0; 3], [18, 8, 20]);
        let car = |bump: f32| {
            let h = WheelSound { strut_velocity: -bump, bump, ..Default::default() };
            CarState { wheels: [super::rolling(&read(4000.0, true), &h); 4], ..CarState::default() }
        };
        assert!(s.step(&car(0.0), true, [0.0; 4], frame, || 0).0.is_empty());
        let (out, calls) = s.step(&car(0.3), true, [0.0; 4], frame, || 0);
        assert!(!out.is_empty() && calls.is_empty(), "{out:?} {calls:?}");
    }
}
