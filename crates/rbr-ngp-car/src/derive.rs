//! The core fields that are views over keys left in the namespace: recomputed on import, ignored on export.

use crate::scan::Entry;
use crate::slots::{file_rank, file_role, Role};
use crate::{insert_patch, PatchDest, SURFACES};
use rbr_car_spec::car::{Car, Crank, Source, WHEELS};
use rbr_car_spec::parts::{DiffKind, InitPose, Reference};
use rbr_car_spec::Layout;
use rbr_physics::fpu::Precision;
use rbr_physics::math::vec::{Vec3, Vec4};
use rbr_physics::wheel::axes::{inclined_axle, Inclination, X87Trig};
use rbr_physics::wheel::refresh::{self, PoseIn, SuspensionDef};
use rbr_physics::wheel::strut::rest_travel;

/// The scanned files of a pack.
pub struct View<'a> {
    pub names: &'a [&'a str],
    pub texts: &'a [String],
    pub entries: &'a [Vec<Entry>],
    /// Only this surface's files (and the common file), where given.
    pub surface: Option<&'a str>,
}

impl View<'_> {
    /// The numbers of a key under a group in the first file of a role (tarmac before the other surfaces), when it is there
    /// once.
    fn numbers(&self, role: Role, under: &[&str], key: &str) -> Option<Vec<f64>> {
        let mut files: Vec<usize> = (0..self.names.len())
            .filter(|&f| {
                file_role(self.names[f])
                    .is_some_and(|r| r.0 == role && (self.surface.is_none() || r.1.is_none() || r.1 == self.surface))
            })
            .collect();
        files.sort_by_key(|&f| file_rank(self.names[f]));
        files.into_iter().find_map(|f| {
            let found: Vec<&Entry> = self.entries[f].iter().filter(|e| e.key == key && e.under(under)).collect();
            let [e] = found[..] else { return None };
            e.texts(&self.texts[f]).iter().map(|t| t.parse::<f64>().ok()).collect()
        })
    }

    fn number(&self, role: Role, under: &[&str], key: &str) -> Option<f64> {
        self.numbers(role, under, key)?.first().copied()
    }
}

/// NGP's gear list: a ratio is the gear's teeth over the pinion's.
fn ratio(view: &View, id: f64) -> Option<f64> {
    let (pinion, gear) = (
        view.number(Role::Options, &["DriveOptions"], &format!("GearList{:02}Pinion", id as u32))?,
        view.number(Role::Options, &["DriveOptions"], &format!("GearList{:02}Gear", id as u32))?,
    );
    (pinion > 0.0 && gear != 0.0).then_some(gear / pinion)
}

/// The final drive ratios the setup can choose among: for each of the final drive rows `FinalDriveOptionsMin..=Max` and
/// each drop gear row `DropGearOptionsMin..=Max` of the options file, the ratio the setup's `FinalDriveId` and `DropGearId`
/// make of them (as [`surface_views`] reads the default's), ascending, each once. Empty where the file states no rows.
pub fn final_drive_choices(view: &View) -> Vec<f64> {
    let rows = |what: &str| -> Vec<f64> {
        let get = |end: &str| view.number(Role::Options, &["DriveOptions"], &format!("{what}Options{end}"));
        match (get("Min"), get("Max")) {
            (Some(lo), Some(hi)) if lo >= 0.0 && hi >= lo && hi - lo < 64.0 => {
                (lo as u32..=hi as u32).map(f64::from).collect()
            }
            _ => Vec::new(),
        }
    };
    let (finals, drops) = (rows("FinalDrive"), rows("DropGear"));
    let mut out: Vec<f64> = Vec::new();
    for f in &finals {
        for d in &drops {
            if let (Some(a), Some(b)) = (ratio(view, *f), ratio(view, *d).map(f64::recip)) {
                let r = a * b;
                if r.is_finite() && r > 0.0 {
                    out.push(r);
                }
            }
        }
    }
    out.sort_by(f64::total_cmp);
    out.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    out
}

/// How the crank lies in the packs' cars, by the start of the folder's name, where it is not what the driven wheels
/// suggest (across the car, along it with rear wheel drive): no key of a pack says it. Which way the engines lie is common
/// knowledge, as is the end their gearbox stands at, but for the sources named. A pack of another name follows its wheels.
const CRANKS: [(&str, Crank); 11] = [
    // Four and front wheel drive with the engine along the car (Wikipedia; the Impreza's is form A-5480, item 301).
    ("Audi_", Crank::Along),
    ("Ford_Escort_Mk_V_", Crank::Along),
    ("Subaru_", Crank::Along),
    ("Wartburg_353", Crank::Along),
    // Behind the rear axle, the gearbox ahead of the engine.
    ("Fiat_126", Crank::AlongReversed),
    ("Porsche_911", Crank::AlongReversed),
    ("Skoda_130", Crank::AlongReversed),
    // Rear wheel drive with the engine across, ahead of the rear axle.
    ("Alpine_A110_Rally_RGT", Crank::Across),
    ("Lancia_Stratos", Crank::Across),
    ("Lotus_Exige", Crank::Across),
    // Up to the third Evolution the engine stands left and the gearbox right, with a third shaft to turn the drive round
    // (web.motormagazine.co.jp 17247167).
    ("Mitsubishi_Lancer_Evo_II", Crank::AcrossReversed),
];

fn crank_of(folder: &str) -> Option<Crank> {
    CRANKS.iter().find(|(start, _)| folder.starts_with(start)).map(|(_, crank)| *crank)
}

pub fn fill(view: &View, car: &mut Car) {
    let derived = |car: &mut Car, field: &str, rule: &str| {
        car.provenance.insert(field.to_owned(), Source::Derived(rule.to_owned()));
    };
    // The axle joints sit on the wheel centres' lines across the car; the front axle is at negative y.
    let joint = |wheel: &str| {
        view.numbers(Role::Surface, &["Wheel", wheel], "vecDriveAxleJointPos_VF").and_then(|v| v.get(1).copied())
    };
    if let (Some(f), Some(r)) = (joint("CAR_WHEEL_LF"), joint("CAR_WHEEL_LB")) {
        car.wheelbase = Some((f - r).abs());
        derived(car, "wheelbase", "axle joint y of the left front and left rear wheel");
    }
    // The turbo flag is bit 0 of the engine-type word (10 NA, 11 turbo in every pack; the word itself stays
    // in the namespace, packed with bits that are not the engine's turbo meaning).
    if let Some(kind) = view.number(Role::Common, &["Engine"], "EngineType_NGP") {
        car.engine.turbo = Some(kind as u32 & 1 != 0);
        derived(car, "engine.turbo", "turbo bit (bit 0) of EngineType_NGP");
    }
    if let Some(features) = view.number(Role::Options, &["DriveOptions"], "Features_NGP") {
        car.driveline.layout = match features as u32 & 0xF {
            3 | 4 => Some(Layout::Fwd),
            5 => Some(Layout::Rwd),
            1 | 6 | 7 => Some(Layout::Awd),
            _ => None,
        };
        derived(car, "driveline.layout", "drivetrain type, the low nibble of Features_NGP");
    }
    if let Some(crank) = crank_of(&car.name) {
        car.engine.crank = Some(crank);
        derived(car, "engine.crank", "the car, by its folder (`CRANKS`)");
    }
    let views = surface_views(view, car);
    if !views.gear_ratios.is_empty() {
        car.driveline.gear_ratios = views.gear_ratios;
        car.driveline.reverse_ratio = views.reverse_ratio;
        car.driveline.final_drive = views.final_drive;
        derived(car, "driveline.gear_ratios", "the default setup's gear ids through the gear list (teeth ratio)");
        derived(car, "driveline.final_drive", "final drive row times the drop gear row inverted, of the default setup");
    }
    let choices = final_drive_choices(view);
    if !choices.is_empty() {
        car.setup.entry("driveline.final_drive".to_owned()).or_default().values = Some(choices);
    }
    if views.handbrake_torque.is_some() {
        car.brakes.handbrake_torque = views.handbrake_torque;
        derived(
            car,
            "brakes.handbrake_torque",
            "pad friction x MaxHandbrakePressure x HandbrakePercentage_NGP x the rear wheels' piston area x effective radius",
        );
    }
    // The common file's alone: no installed pack has a solid disc on one surface and a ventilated one on another.
    car.brakes.disc_ventilated = ["LF", "LR"].map(|wheel| {
        view.number(Role::Common, &["CAR_ROOT", "Drive"], &format!("BrakeVentArea_{wheel}_NGP")).map(|area| area > 0.0)
    });
    if car.brakes.disc_ventilated != [None; 2] {
        derived(car, "brakes.disc_ventilated", "BrakeVentArea_NGP of the left wheels, 0 on a solid disc");
    }
}

/// The derived views that follow the default setup (and the options file) of a surface: its gearing and handbrake.
#[derive(Default)]
pub struct SurfaceViews {
    pub gear_ratios: Vec<f64>,
    pub reverse_ratio: Option<f64>,
    pub final_drive: Option<f64>,
    pub handbrake_torque: Option<f64>,
}

/// The surface views of `view`'s default setup. The handbrake's torque on the rear axle: NGP's rear brakes take
/// `MaxHandbrakePressure` times the setup's `HandbrakePercentage_NGP` (1 without one) at a full pull, on top of the
/// pedal's pressure, over the same pad, pistons and radii as the service brake (`engine_driveline::brake::brake_step`,
/// the handbrake term; the front wheels' gain is 0), here with `car`'s brake values.
pub fn surface_views(view: &View, car: &Car) -> SurfaceViews {
    let mut out = SurfaceViews::default();
    if let (Some(mu), Some(pressure)) =
        (car.brakes.pad_friction, view.number(Role::Common, &["CAR_ROOT", "Drive"], "MaxHandbrakePressure"))
    {
        let share = view.number(Role::Setup, &["CarSetup", "Drive"], "HandbrakePercentage_NGP").unwrap_or(1.0);
        let rear: Option<f64> = car.brakes.wheels[2..].iter().map(|w| Some(w.piston_area? * w.effective_radius?)).sum();
        if let Some(rear) = rear.filter(|r| *r > 0.0 && pressure > 0.0) {
            out.handbrake_torque = Some(mu * pressure * share * rear);
        }
    }
    let id = |key: &str| view.number(Role::Setup, &["CarSetup", "Drive"], key);
    // GearId0 is reverse (a negative gear), the next is neutral (no teeth), the rest the forward gears.
    let ids: Vec<f64> = (0..16).map_while(|k| id(&format!("GearId{k}"))).collect();
    let gear = |k: usize| ids.get(k).and_then(|i| ratio(view, *i));
    let forward: Vec<f64> = (1..ids.len()).filter_map(gear).filter(|r| *r > 0.0).collect();
    if !forward.is_empty() {
        out.gear_ratios = forward;
        out.reverse_ratio = gear(0).map(f64::abs);
        // The drop gear's row holds the big wheel as the pinion: its reduction is the row's ratio inverted (all 42 packs
        // give 3.5 to 7.5 this way, 0.1 to 0.3 the other).
        let drive = |key: &str| id(key).and_then(|i| ratio(view, i));
        out.final_drive = match (drive("FinalDriveId"), drive("DropGearId").map(f64::recip)) {
            (Some(a), Some(b)) => Some(a * b),
            (a, b) => a.or(b),
        };
    }
    out
}

const BLOCK: [&str; 4] = ["LF", "RF", "LB", "RB"];

/// NGP's frame to the spec's: `[x, y, z]` -> `[-y, x, z]`.
fn iso(v: [f32; 3]) -> [f64; 3] {
    [-f64::from(v[1]), f64::from(v[0]), f64::from(v[2])]
}

fn vec3(v: &[f64]) -> Option<Vec3> {
    (v.len() == 3).then(|| Vec3 { x: v[0] as f32, y: v[1] as f32, z: v[2] as f32 })
}

fn vec4(v: Vec3) -> Vec4 {
    Vec4 { x: v.x, y: v.y, z: v.z, w: 0.0 }
}

/// One wheel's pose at the strut's rest travel on the view's default setup (tarmac's for all surfaces), by the physics' own functions (`wheel::refresh`):
/// the strut's travel is the rest travel, the steering is centred, nothing is damaged.
pub fn pose(view: &View, w: usize, tyre_radius: f64, travel: Option<f32>) -> Option<InitPose> {
    pose_parts(view, w, tyre_radius, travel).map(|p| p.pose)
}

/// A pose and what the strut-rate conversion needs beside it.
pub struct PoseParts {
    pub pose: InitPose,
    /// The wheel's centre (the hub position before the tyre's `HubOffset` moves the anchor), spec frame.
    pub centre: [f64; 3],
    /// The knuckle's z axis (the strut's slide axis, whose negation NGP loads the travel along), spec frame.
    pub slide_axis: [f64; 3],
}

/// The rest travel of wheel `w` (the stops' blend NGP starts the strut at).
fn rest_travel_of(view: &View, w: usize) -> Option<f32> {
    let wheel = format!("CAR_WHEEL_{}", BLOCK[w]);
    let inner = view.number(Role::Surface, &[&wheel, "SpringDamper"], "InnerBumpRubberPos")? as f32;
    let outer = view.number(Role::Surface, &[&wheel, "SpringDamper"], "OuterBumpRubberPos")? as f32;
    Some(rest_travel(inner, outer))
}

/// NGP's strut rates to true element rates, wheel `w` on the view's surface: `k_element = k_ngp x MR / c`. NGP moves
/// the travel `q` by the tyre force along the knuckle's slide axis (`n . F`, `c` its vertical part at rest), so a wheel
/// carries `F_s / c` and its rate is `k / (c MR)` (`MR` the wheel centre's rise per metre of `q` at the rest travel);
/// the element's virtual work through the wheel's path gives `F_s / MR` and `k / MR^2`. The factor makes the two
/// agree at the rest travel, force and rate alike. `None` where the pose cannot be built.
pub fn strut_rate_factor(view: &View, w: usize) -> Option<f64> {
    let t0 = rest_travel_of(view, w)?;
    let c = pose_parts(view, w, 0.3, Some(t0))?.slide_axis[2];
    let f = centre_motion_ratio(view, w)? / c;
    (f.is_finite() && f > 0.0).then_some(f)
}

/// The wheel centre's rise per metre of strut travel fallen at the rest travel, from the pose 10 mm either side.
pub fn centre_motion_ratio(view: &View, w: usize) -> Option<f64> {
    let t0 = rest_travel_of(view, w)?;
    let at = |t: f32| pose_parts(view, w, 0.3, Some(t)).map(|p| p.centre[2]);
    let mr = (at(t0 - 0.01)? - at(t0 + 0.01)?) / 0.02;
    (mr.is_finite() && mr > 0.0).then_some(mr)
}

pub fn pose_parts(view: &View, w: usize, tyre_radius: f64, travel: Option<f32>) -> Option<PoseParts> {
    let k = BLOCK[w];
    let wheel = format!("CAR_WHEEL_{k}");
    let n = |key: &str| view.number(Role::Surface, &[&wheel], key).map(|v| v as f32);
    let v3 = |key: &str| view.numbers(Role::Surface, &[&wheel], key).and_then(|v| vec3(&v));
    let setup = format!("Wheel{k}");
    let s = |key: &str| view.number(Role::Setup, &["CarSetup", &setup], key).map(|v| v as f32);
    let slot = s("TopMountSlot")? as usize;
    let options = format!("WheelOptions{k}");
    let top = view.numbers(Role::Options, &[&options], &format!("vecTopMount{slot:02}")).and_then(|v| vec3(&v))?;
    let def = SuspensionDef {
        steering_rod_length: s("SteeringRodLength")?,
        wishbone_header: [0, 0],
        wishbone_length: n("WishboneLength")?,
        joint_mount: v3("vecJointMount_VF")?,
        joint_axis: vec4(v3("vecJointAxis_VF")?),
        wishbone_sign: n("WishboneSign")?,
        strut_dim_x: n("StrutDimX")?,
        strut_dim_z: n("StrutDimZ")? + s("StrutPlatformHeight")?,
        steering_sign: n("SteeringSign")?,
        strut_rod_mount: v3("vecStrutRodMount_SF")?,
        strut_hub_point: v3("vecStrutHubPoint_SF")?,
        is_steered: false,
        drive_axle_mount_offset: 0.0,
        steering_mount: vec4(v3("vecSteeringMount_VF")?),
        steering_axis: vec4(v3("vecSteeringAxis_VF")?),
        drive_axle_joint: Vec3 { x: 0.0, y: 0.0, z: 0.0 },
    };
    let _precision = Precision::Pc53.scope();
    let axle = inclined_axle(
        &mut X87Trig,
        &Inclination { hub_damage: 0.0, damage_angle: 0.0, axis_inclination: s("WheelAxisInclination")? },
    )
    .axle;
    let input = PoseIn {
        travel: match travel {
            Some(t) => t,
            None => rest_travel_of(view, w)?,
        },
        def,
        steering_damage: 0.0,
        top_mount: vec4(top),
        axle: vec4(axle),
    };
    let g = refresh::strut_geometry(&input);
    let l = refresh::linkage(&input, &g);
    let frame = refresh::hub_frame(&input, &g, &l, 0.0, g.steering_rod_length);
    // The hub as the physics stores it (the wheel's anchor, after the tyre's `HubOffset` moves it along the axle). Whether the
    // tyre's centre is this point or offset from it by the `HubOffset` is not verified.
    let hub_offset = view.number(Role::Surface, &[&wheel, "Tyre"], "HubOffset_NGP").map_or(0.0, |v| v as f32);
    let (hub, _) = refresh::place_hub(
        vec4(Vec3 { x: frame.rotation[0][0], y: frame.rotation[0][1], z: frame.rotation[0][2] }),
        hub_offset,
        frame.hub_position,
        0.0,
        def.drive_axle_joint,
    );
    let centre = iso([hub.x, hub.y, hub.z]);
    let mut spin = iso([frame.rotation[0][0], frame.rotation[0][1], frame.rotation[0][2]]);
    // Out of the car: left wheels at positive y.
    let left = w.is_multiple_of(2);
    if (spin[1] > 0.0) != left {
        spin = spin.map(|x| -x);
    }
    let strut = iso([frame.strut_dir.x, frame.strut_dir.y, frame.strut_dir.z]);
    let slide_axis = {
        let z = frame.knuckle_axes[2];
        iso([z.x, z.y, z.z])
    };
    let wheel_centre = iso([frame.hub_position.x, frame.hub_position.y, frame.hub_position.z]);
    let pose = InitPose {
        hub: centre,
        contact: [centre[0], centre[1], centre[2] - tyre_radius],
        spin_axis: spin,
        strut_axis: strut,
        camber: -libm::asin(spin[2].clamp(-1.0, 1.0)),
        toe: libm::atan(spin[0] / spin[1].abs()),
        lower_ball_joint: Some(iso([frame.tip.x, frame.tip.y, frame.tip.z])),
        strut_slide_axis: Some(slide_axis),
        tie_rod_outer: Some(iso([frame.rod_mount.x, frame.rod_mount.y, frame.rod_mount.z])),
    };
    Some(PoseParts { pose, centre: wheel_centre, slide_axis })
}

/// The differentials' kinds and the torque split, from `Features_NGP` and `TorqueSplit_NGP`. Called before
/// the slots are claimed too (a diff's maximum torque is its preload or its scale torque by its kind).
pub fn drive_views(view: &View, car: &mut Car) {
    let Some(features) = view.number(Role::Options, &["DriveOptions"], "Features_NGP") else { return };
    let word = features as u32;
    let kinds = [4, 8, 12].map(|shift| match (word >> shift) & 0xF {
        1 => Some(DiffKind::Mapped),
        2 => Some(DiffKind::Open),
        3 => Some(DiffKind::Locked),
        4 => Some(DiffKind::TorqueBiasing),
        5 => Some(DiffKind::Viscous),
        _ => None,
    });
    for (g, kind) in kinds.into_iter().enumerate() {
        car.driveline.diffs.get_mut(g).kind = kind;
    }
    let rule = "the diff type nibble of the drive options' feature word";
    for name in ["centre", "front", "rear"] {
        car.provenance.insert(format!("driveline.diffs.{name}.kind"), Source::Derived(rule.to_owned()));
    }
    // A fixed split is only in force for the drivetrain type that has one (7): the rear axle's share in percent.
    if word & 0xF == 7 {
        if let Some(split) = view.number(Role::Options, &["DriveOptions"], "TorqueSplit_NGP") {
            car.driveline.rear_torque_split = Some((split / 100.0).min(1.0));
            car.provenance.insert(
                "driveline.rear_torque_split".into(),
                Source::Derived("TorqueSplit_NGP over 100, for drivetrain type 7".into()),
            );
        }
    }
}

/// The suspension's rest poses and the drive views.
pub fn fill_parts(view: &View, car: &mut Car) {
    drive_views(view, car);
    // The fitted wheel's outer radius: carcass plus tread, per axle (the core's tyre size; deflection
    // under load is the tyre model's). `tyre_radius` (`EffWheelRadius`) stays the setup's word beside it.
    for a in 0..2 {
        if let (Some(carcass), Some(tread)) = (car.tyres[a].carcass_radius, car.tyres[a].tread_depth) {
            car.tyres[a].radius = Some(carcass + tread);
            let axle = ["front", "rear"][a];
            // A variant can override either part of the fitted tyre independently.
            for variant in car.variants.values_mut() {
                let part = |field: &str, base| {
                    variant.patch.get(&format!("tyres.{axle}.{field}")).and_then(|v| v.as_f64()).unwrap_or(base)
                };
                let radius = part("carcass_radius", carcass) + part("tread_depth", tread);
                if radius != carcass + tread {
                    variant.patch.insert(format!("tyres.{axle}.radius"), serde_json::json!(radius));
                }
            }
            car.provenance
                .insert(format!("tyres.{axle}.radius"), Source::Derived("CarcassRadius_NGP + TreadDepth_NGP".into()));
        }
    }
    let Some(radius) = car.tyre_radius else { return };
    let mut centres = Vec::new();
    for (w, name) in ["LF", "RF", "LR", "RR"].into_iter().enumerate() {
        if let Some(init_pose) = pose(view, w, radius, None) {
            centres.push(init_pose.contact);
            car.suspension[w].at_init = Some(init_pose);
            car.provenance.insert(
                format!("suspension.{name}.at_init"),
                Source::Derived("the physics' wheel pose (refresh) at the rest travel, default tarmac setup".into()),
            );
            // The init pose's motion ratio: the wheel centre's rise per metre of strut travel fallen, from the
            // same pose function 10 mm either side of the rest travel.
            if let Some(r) = centre_motion_ratio(view, w) {
                car.suspension[w].motion_ratio_at_init = Some(r);
                car.provenance.insert(
                    format!("suspension.{name}.motion_ratio_at_init"),
                    Source::Derived("the physics' wheel centre (refresh) 10 mm either side of the rest travel".into()),
                );
            }
        }
    }
    patch_surface_poses(view, car, radius);
    if let [lf, rf, lr, rr] = centres[..] {
        let mean = |v: [f64; 4]| v.iter().sum::<f64>() / 4.0;
        car.reference = Reference {
            rear_axle_x: Some((lr[0] + rr[0]) / 2.0),
            origin_height_at_init: Some(-mean([lf[2], rf[2], lr[2], rr[2]])),
        };
        let rule = "the rear wheel centres' x; the contact points' z at the init pose".to_owned();
        car.provenance.insert("reference".into(), Source::Derived(rule));
    }
}

/// Each surface's own rest pose and motion ratio, where its files (the strut's stops, the links) and default setup (the
/// tilt, the tie rod, the top mount, the platform) give others than the base's: derived views like the base's, in the
/// surface's variant.
fn patch_surface_poses(view: &View, car: &mut Car, radius: f64) {
    for s in SURFACES {
        let own = View { surface: Some(s), ..*view };
        let dest = PatchDest::Variant(s.to_owned());
        for (w, name) in WHEELS.into_iter().enumerate() {
            let at_init = pose(&own, w, radius, None);
            if at_init.is_some() && at_init != car.suspension[w].at_init {
                insert_patch(car, &dest, &format!("suspension.{name}.at_init"), serde_json::json!(at_init));
            }
            let ratio = centre_motion_ratio(&own, w);
            if ratio.is_some() && ratio != car.suspension[w].motion_ratio_at_init {
                insert_patch(car, &dest, &format!("suspension.{name}.motion_ratio_at_init"), serde_json::json!(ratio));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pack_whose_engine_lies_unlike_its_drives_usual_way_is_known_by_its_folder() {
        for (folder, crank) in [
            ("Subaru_Impreza_N14_N4_ngp6", Some(Crank::Along)),
            ("Porsche_911_SC_RS_GrpB_ngp6.zip", Some(Crank::AlongReversed)),
            ("Mitsubishi_Lancer_Evo_II_GrpA_ngp6", Some(Crank::AcrossReversed)),
            ("Mitsubishi_Lancer_Evo_IX_N4_ngp6", None),
            ("Ford_Escort_Mk_II_RS_Grp4_ngp6", None),
            ("Peugeot_205_T16_GrpB_ngp6", None),
        ] {
            assert_eq!(crank_of(folder), crank, "{folder}");
        }
    }
}
