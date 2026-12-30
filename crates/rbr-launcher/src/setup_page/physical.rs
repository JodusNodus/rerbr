//! The Car setup page on the Physical profile (`--physics physical`): the car spec's own adjustable values by core path
//! (`corners.LF.spring_rate`), not NGP's keys. A setup is the spec's `rbr_car_spec::car::Setup` (a patch over the car's
//! core and its surface's variant), saved as `setups/<car>/<surface>_<name>.json` and passed to `rbr-standalone
//! --setup`; the page's file is the car's default setup for the surface with the player's edits on top.
//!
//! The values listed are the spec's own `setup` ranges where it states them (our Golf states all of its), else those of
//! its NGP namespace's import (`rbr_ngp_car::import` of `rbr_ngp_car::export`, which fills them; a car with no namespace
//! has none), restricted to the paths the core has: an `ngp:<key>` is NGP's only. The starting pressures use the
//! drive's migration from earlier setups, so the page and the start line agree on each wheel's value.
//! [`meta`] is the table that names a path: its group, label, display unit and scale.

use rbr_car_spec::car::{Car, Patch, Setup};
use rbr_lang::t;
use rerbr_car_physics::catalogue::migrate_setup;
use serde_json::Value;

/// The groups of the page by id ([`group_label`] is what the player reads), in the order it lists them.
pub const GROUPS: [&str; 9] = [
    "Springs",
    "Dampers",
    "Anti-roll bars",
    "Ride height",
    "Alignment",
    "Tyres",
    "Brakes",
    "Differentials",
    "Steering and gearing",
];

/// The group of id `group` ([`GROUPS`]) as the player reads it.
fn group_label(group: &str) -> &'static str {
    match group {
        "Springs" => t!("setup.area.springs"),
        "Dampers" => t!("setup.area.dampers"),
        "Anti-roll bars" => t!("setup.area.anti_roll_bars"),
        "Ride height" => t!("setup.area.ride_height"),
        "Alignment" => t!("setup.area.alignment"),
        "Tyres" => t!("setup.area.tyres"),
        "Brakes" => t!("setup.area.brakes"),
        "Differentials" => t!("setup.area.differentials"),
        "Steering and gearing" => t!("setup.area.steering_and_gearing"),
        _ => t!("common.other"),
    }
}

/// How a path is shown: its group, label and unit, the display value per SI unit, its decimals and the display step
/// where the car's range has none.
#[derive(Debug, Clone, PartialEq)]
pub struct Meta {
    pub group: &'static str,
    pub label: String,
    pub unit: &'static str,
    /// Display value per SI value (`1e-3`: N/m shown as N/mm).
    pub scale: f64,
    pub decimals: usize,
    /// Where in its group the value sorts: the field's place, then the wheel or axle.
    pub order: (usize, usize),
    /// What a choice by index shows for each index (the gear sets' names); none shows the number.
    pub names: Vec<String>,
}

/// The axles and the diffs in the core's paths.
const AXLE_NAMES: [&str; 2] = ["front", "rear"];
const DIFF_NAMES: [&str; 3] = ["centre", "front", "rear"];

fn wheel_label(wheel: usize) -> &'static str {
    match wheel {
        0 => t!("setup.place.front_left"),
        1 => t!("setup.place.front_right"),
        2 => t!("setup.place.rear_left"),
        _ => t!("setup.place.rear_right"),
    }
}

/// What the page shows of the core path `path`. A path the table does not know shows raw, in its SI unit.
pub fn meta(path: &str) -> Meta {
    let segs: Vec<&str> = path.split('.').collect();
    let wheel = |name: &str| WHEELS.iter().position(|w| *w == name);
    let axle = |name: &str| AXLE_NAMES.iter().position(|a| *a == name);
    let (n, s, deg, mm, pa_to_kpa) = (1.0, 1e-3, 180.0 / std::f64::consts::PI, 1e3, 1e-3);
    // `(group, label, unit, scale, decimals, field rank)` of the field, and the index of its wheel or axle.
    let known: Option<(&'static str, String, &'static str, f64, usize, usize, usize)> = match segs.as_slice() {
        ["corners", w, field] => wheel(w).and_then(|i| {
            let on = wheel_label(i);
            let (group, name, unit, scale, decimals, rank) = match *field {
                "spring_rate" => ("Springs", t!("setup.value.spring_rate"), "N/mm", s, 1, 0),
                "helper_spring_rate" => ("Springs", t!("setup.value.helper_spring_rate"), "N/mm", s, 1, 1),
                "helper_spring_span" => ("Springs", t!("setup.value.helper_spring_span"), "mm", mm, 1, 2),
                "bump_stop_rate" => ("Springs", t!("setup.value.bump_stop_rate"), "N/mm", s, 1, 3),
                "bump_stop_packers" => ("Springs", t!("setup.value.bump_stop_packers"), "mm", mm, 0, 4),
                "bump_damping" => ("Dampers", t!("setup.value.bump"), "N s/mm", s, 2, 0),
                "rebound_damping" => ("Dampers", t!("setup.value.rebound"), "N s/mm", s, 2, 1),
                "fast_bump_damping" => ("Dampers", t!("setup.value.wheel_fast_bump"), "N s/mm", s, 2, 2),
                "fast_rebound_damping" => ("Dampers", t!("setup.value.fast_rebound"), "N s/mm", s, 2, 3),
                "fast_bump_threshold" => ("Dampers", t!("setup.value.fast_bump_from"), "m/s", n, 2, 4),
                "spring_free_strut_length" => ("Ride height", t!("setup.value.spring_free_length"), "mm", mm, 1, 0),
                "tyre_start_pressure" => ("Tyres", t!("setup.value.starting_pressure"), "kPa", pa_to_kpa, 0, 0),
                _ => return None,
            };
            Some((group, t!("setup.value_at", value = name, place = on), unit, scale, decimals, rank, i))
        }),
        ["axles", a, field] => axle(a).and_then(|i| {
            let on = axle_name(i);
            let (group, name, unit, scale, decimals, rank) = match *field {
                "anti_roll_bar" => ("Anti-roll bars", t!("setup.value.anti_roll_bar"), "N/mm", s, 1, 0),
                "static_camber_deg" => ("Alignment", t!("setup.value.camber"), "°", n, 2, 0),
                "static_toe_deg" => ("Alignment", t!("setup.value.toe"), "°", n, 2, 2),
                _ => return None,
            };
            Some((group, t!("setup.value_at", value = name, place = on), unit, scale, decimals, rank, i))
        }),
        ["suspension", w, field] => wheel(w).and_then(|i| {
            let on = wheel_label(i);
            let (group, name, unit, scale, decimals, rank) = match *field {
                "axle_inclination" => ("Alignment", t!("setup.value.axle_tilt"), "°", deg, 2, 1),
                "tie_rod_length" => ("Alignment", t!("setup.value.toe_rod_length"), "mm", mm, 2, 3),
                "top_mount_choice" => ("Alignment", t!("setup.value.top_mount"), "", n, 0, 4),
                _ => return None,
            };
            Some((group, t!("setup.value_at", value = name, place = on), unit, scale, decimals, rank, i))
        }),
        ["brakes", "max_pressure", a] => axle(a).map(|i| {
            (
                "Brakes",
                t!("setup.value_at", value = t!("setup.value.brake_pressure"), place = axle_name(i)),
                "bar",
                1e-5,
                1,
                0,
                i,
            )
        }),
        ["brakes", "front_share"] => {
            Some(("Brakes", t!("setup.value.front_brake_share").to_owned(), "%", 100.0, 1, 1, 0))
        }
        ["driveline", "diffs", d, field] => DIFF_NAMES.iter().position(|x| x == d).and_then(|i| {
            let (labels, rank) = match *field {
                "preload_torque" => (
                    [t!("setup.diff.centre_preload"), t!("setup.diff.front_preload"), t!("setup.diff.rear_preload")],
                    0,
                ),
                "scale_torque" => {
                    ([t!("setup.diff.centre_torque"), t!("setup.diff.front_torque"), t!("setup.diff.rear_torque")], 1)
                }
                "viscous_torque" => (
                    [
                        t!("setup.diff.centre_viscous_torque"),
                        t!("setup.diff.front_viscous_torque"),
                        t!("setup.diff.rear_viscous_torque"),
                    ],
                    1,
                ),
                "lock_power" => (
                    [
                        t!("setup.diff.centre_power_lock"),
                        t!("setup.diff.front_power_lock"),
                        t!("setup.diff.rear_power_lock"),
                    ],
                    2,
                ),
                "lock_coast" => (
                    [
                        t!("setup.diff.centre_coast_lock"),
                        t!("setup.diff.front_coast_lock"),
                        t!("setup.diff.rear_coast_lock"),
                    ],
                    3,
                ),
                _ => return None,
            };
            let (unit, scale, decimals) = if rank >= 2 { ("%", 100.0, 1) } else { ("N m", n, 0) };
            Some(("Differentials", labels[i].to_owned(), unit, scale, decimals, rank, i))
        }),
        ["steering", "steering_wheel_lock_rad"] => {
            Some(("Steering and gearing", t!("setup.value.steering_wheel_lock").to_owned(), "°", deg, 0, 0, 0))
        }
        ["driveline", "gear_set_choice"] => {
            Some(("Steering and gearing", t!("setup.value.gear_set").to_owned(), "", n, 0, 1, 0))
        }
        ["driveline", "final_drive"] => {
            Some(("Steering and gearing", t!("setup.value.final_drive_ratio").to_owned(), "", n, 3, 2, 0))
        }
        _ => None,
    };
    match known {
        Some((group, label, unit, scale, decimals, rank, index)) => {
            let group_rank = GROUPS.iter().position(|g| *g == group).unwrap_or(GROUPS.len());
            Meta { group, label, unit, scale, decimals, order: (group_rank * 100 + rank, index), names: Vec::new() }
        }
        None => Meta {
            group: "Other",
            label: path.to_owned(),
            unit: "",
            scale: 1.0,
            decimals: 3,
            order: (GROUPS.len() * 100, 0),
            names: Vec::new(),
        },
    }
}

use rbr_car_spec::car::WHEELS;

/// The widest camber either side of its default the page offers, degrees (G: a rally setting is within -5 to 0).
const CAMBER_REACH: f64 = 5.0;

/// How far either side of its default the page offers a ride height where the namespace's platform range does not
/// bracket the core's value, m (G: a rally car's ride height is set within a few centimetres).
const RIDE_HEIGHT_REACH: f64 = 0.025;

/// A value the page lists.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub path: String,
    pub meta: Meta,
    /// The range and step in SI, widened to contain `default`.
    pub min: f64,
    pub max: f64,
    pub step: f64,
    /// The resolved car's value on the surface, including the starting pressure for a tyre without one.
    pub default: f64,
    /// The values a discrete field chooses among, ascending (the final drive's sets), the default among them; none for
    /// a range, where `min`, `max` and `step` rule.
    pub choices: Vec<f64>,
}

impl Row {
    /// What the player reads, made anew: the rows are kept while the language may change.
    fn label(&self) -> String {
        meta(&self.path).label
    }

    /// `si` as the page shows it.
    pub fn shown(&self, si: f64) -> f64 {
        si * self.meta.scale
    }

    /// The SI value of the displayed `shown`, cleaned of the conversion's float noise (13 significant digits).
    pub fn value_of_shown(&self, shown: f64) -> f64 {
        clean(shown / self.meta.scale)
    }

    /// The choice nearest `si`, where the field is discrete.
    fn nearest(&self, si: f64) -> Option<usize> {
        (0..self.choices.len()).min_by(|a, b| (self.choices[*a] - si).abs().total_cmp(&(self.choices[*b] - si).abs()))
    }

    /// `si` one step up (`1`) or down (`-1`), held to the range: the next choice where the field is discrete.
    pub fn stepped(&self, si: f64, direction: i32) -> f64 {
        match self.nearest(si) {
            Some(i) => self.choices[(i as i64 + i64::from(direction)).clamp(0, self.choices.len() as i64 - 1) as usize],
            None => clean((si + f64::from(direction) * self.step).clamp(self.min, self.max)),
        }
    }

    /// `si` held to the range: the nearest choice where the field is discrete.
    pub fn held(&self, si: f64) -> f64 {
        match self.nearest(si) {
            Some(i) => self.choices[i],
            None => clean(si.clamp(self.min, self.max)),
        }
    }

    /// A value as the page prints it, with its unit.
    pub fn text(&self, si: f64) -> String {
        if let Some(name) = self.meta.names.get(si as usize) {
            return name.clone();
        }
        let unit = if self.meta.unit.is_empty() { String::new() } else { format!(" {}", self.meta.unit) };
        format!("{:.*}{unit}", self.meta.decimals, self.shown(si))
    }
}

fn clean(x: f64) -> f64 {
    format!("{x:.12e}").parse().unwrap_or(x)
}

/// A car's page on a surface: its rows and its default setup.
#[derive(Debug, Clone)]
pub struct Physical {
    pub car: Car,
    pub surface: &'static str,
    pub rows: Vec<Row>,
    /// The car's default setup for the surface, as a saved setup (its patch is the default's).
    pub default: Setup,
    /// The core's steering wheel lock each way, rad (`STEERING_LOCK`), where it states one.
    steering_lock: Option<f64>,
}

/// The core path of the steering wheel's lock each way, rad.
const STEERING_LOCK: &str = "steering.steering_wheel_lock_rad";

impl Physical {
    /// The page of `car` on `surface`: its adjustable values by core path, their ranges and defaults.
    pub fn new(car: Car, surface: &'static str) -> Result<Physical, String> {
        let variant = car.variant_for(surface).map(str::to_owned);
        let default_name = car.default_setup_for(surface).map(str::to_owned);
        let resolved = car.resolve(variant.as_deref(), default_name.as_deref())?;
        // The namespace's pack read back states the garage's ranges; the spec's own params win, path by path (a spec
        // car may state only the few it has data for, such as its homologated final drives).
        let mut params = rbr_car_spec::parts::SetupParams::new();
        if let Some(imported) =
            rbr_ngp_car::export(&car).ok().and_then(|files| rbr_ngp_car::import_like(&car, &files).ok())
        {
            let imported = imported.car;
            let setup = imported.default_setup_for(surface).map(str::to_owned);
            if let Ok(plain) = imported.resolve(imported.variant_for(surface), setup.as_deref()) {
                params = plain.setup;
            }
        }
        params.extend(resolved.setup.clone());
        // A pack or older car gives the range under the NGP pressure path. Only the starting
        // pressure is adjustable here, with its own range when the car gives one.
        for wheel in WHEELS {
            if let Some(range) = params.remove(&format!("corners.{wheel}.tyre_pressure")) {
                params.entry(format!("corners.{wheel}.tyre_start_pressure")).or_insert(range);
            }
        }
        let mut default = car.setup_over_default(surface, Patch::new());
        migrate_setup(&car, surface, &mut default)?;
        let json = serde_json::to_value(&resolved).map_err(|e| e.to_string())?;
        let value = |path: &str| rbr_ngp_car::player::core_value(&json, path).and_then(Value::as_f64);
        let mut rows: Vec<Row> = Vec::new();
        for (path, param) in &params {
            if path.contains(':') {
                continue;
            }
            if path.ends_with(".platform_height") {
                rows.extend(ride_height_row(path, param, &params, &value));
                continue;
            }
            let Some(default) = default.patch.get(path).and_then(Value::as_f64).or_else(|| value(path)) else {
                continue;
            };
            if let Some(values) = &param.values {
                // One set is not a choice.
                rows.extend(Some(choice_row(path, values, default)).filter(|r| r.choices.len() > 1));
                continue;
            }
            let (Some(min), Some(max)) = (param.min, param.max) else { continue };
            let table = meta(path);
            // Without a step in the car's range: the last decimal the page shows.
            let step = param.step.filter(|s| *s > 0.0).unwrap_or(10f64.powi(-(table.decimals as i32)) / table.scale);
            // A default well outside the range is not in the range's meaning (a hand-written core's field the namespace
            // states differently): no row. A near one widens it.
            let over = (min - default).max(default - max).max(0.0);
            if over > 0.5 * (max - min) {
                continue;
            }
            let (min, max) = (min.min(default), max.max(default));
            // A range with no room for a step is not adjustable.
            if max - min < step {
                continue;
            }
            rows.push(Row { path: path.clone(), meta: table, min, max, step, default, choices: Vec::new() });
        }
        add_axle_figures(&mut rows, &json, &params);
        add_brake_share(&mut rows, &resolved);
        add_gear_sets(&mut rows, &resolved);
        rows.sort_by(|a, b| a.meta.order.cmp(&b.meta.order).then(a.path.cmp(&b.path)));
        let steering_lock = value(STEERING_LOCK);
        Ok(Physical { car, surface, rows, default, steering_lock })
    }

    /// The steering wheel's lock each way in `setup`, rad: its patch's, else the core's.
    pub fn steering_lock(&self, setup: &Setup) -> Option<f64> {
        setup.patch.get(STEERING_LOCK).and_then(Value::as_f64).or(self.steering_lock)
    }

    /// The names of the setups the car brings for its surface beside the default.
    pub fn built_in<'a>(&'a self, surface: &'a str) -> impl Iterator<Item = &'a String> {
        let variant = self.car.variant_for(surface);
        self.car
            .setups
            .iter()
            .filter(move |(n, s)| !n.starts_with("default-") && s.variant.as_deref() == variant)
            .map(|(n, _)| n)
    }

    /// The row of `path`.
    pub fn row(&self, path: &str) -> Option<&Row> {
        self.rows.iter().find(|r| r.path == path)
    }

    /// The value of `row` in `setup`: its patch's, else the default's.
    pub fn value(&self, setup: &Setup, row: &Row) -> f64 {
        setup.patch.get(&row.path).and_then(Value::as_f64).unwrap_or(row.default)
    }

    /// `setup` with `row` at `si` (held to the range); a value back at the default with no entry in the default
    /// setup leaves the patch, so an edit stepped back is not saved.
    pub fn set(&self, setup: &mut Setup, row: &Row, si: f64) {
        let si = row.held(si);
        let in_default = self.default.patch.contains_key(&row.path);
        if !in_default && si == row.default {
            setup.patch.remove(&row.path);
        } else if let Some(n) = serde_json::Number::from_f64(si) {
            setup.patch.insert(row.path.clone(), Value::Number(n));
        }
    }

    /// `row` back to the default setup's value.
    pub fn reset(&self, setup: &mut Setup, row: &Row) {
        match self.default.patch.get(&row.path) {
            Some(v) => setup.patch.insert(row.path.clone(), v.clone()),
            None => setup.patch.remove(&row.path),
        };
    }

    /// Whether `row` differs from the default setup's in `setup`.
    pub fn differs(&self, setup: &Setup, row: &Row) -> bool {
        self.value(setup, row) != self.value(&self.default, row)
    }

    /// A saved setup read from its JSON, on this surface's variant.
    pub fn read_json(&self, text: &str) -> Result<Setup, String> {
        self.on_surface(Setup::from_json(text)?)
    }

    /// `setup` on this surface's variant (the values of another surface's setup load over this one's defaults).
    fn on_surface(&self, mut setup: Setup) -> Result<Setup, String> {
        setup.variant = self.car.variant_for(self.surface).map(str::to_owned);
        migrate_setup(&self.car, self.surface, &mut setup)?;
        Ok(setup)
    }

    /// Whether the car drives with `setup` as it drives with the default one.
    pub fn is_default(&self, setup: &Setup) -> bool {
        same_setup(setup, &self.default)
    }
}

/// Both setups have starting pressures. A saved legacy pressure no longer changes the car,
/// and an edit stepped back to the same number can spell an integer as a float in JSON.
pub(super) fn same_setup(a: &Setup, b: &Setup) -> bool {
    fn values(setup: &Setup) -> impl Iterator<Item = (&str, Result<f64, &Value>)> {
        setup
            .patch
            .iter()
            .filter(|(path, _)| !path.ends_with(".tyre_pressure"))
            .map(|(path, value)| (path.as_str(), value.as_f64().ok_or(value)))
    }
    a.variant == b.variant && values(a).eq(values(b))
}

/// The row of a discrete field (the final drive's sets): the car's `values` and its own `default`, ascending.
fn choice_row(path: &str, values: &[f64], default: f64) -> Row {
    // The car's own value stands for a set within half a percent of it (G: a filled car's own ratio, rounded to the
    // teeth of its pack's row; real sets differ by more).
    let mut choices: Vec<f64> = values.iter().copied().filter(|v| (v / default - 1.0).abs() >= 0.005).collect();
    choices.push(default);
    choices.sort_by(f64::total_cmp);
    let (min, max) = (choices[0], choices[choices.len() - 1]);
    let step = choices.windows(2).map(|w| w[1] - w[0]).fold(f64::INFINITY, f64::min);
    Row { path: path.to_owned(), meta: meta(path), min, max, step, default, choices }
}

/// The car's gear sets (`driveline.gear_sets`) by name, where it has more than one.
fn add_gear_sets(rows: &mut Vec<Row>, car: &Car) {
    let sets = &car.driveline.gear_sets;
    let Some(fitted) = car.driveline.gear_set_choice.filter(|_| sets.len() > 1) else { return };
    let indices: Vec<f64> = (0..sets.len()).map(|i| i as f64).collect();
    let mut row = choice_row("driveline.gear_set_choice", &indices, fitted);
    row.meta.names = sets.iter().map(|s| s.name.clone()).collect();
    rows.push(row);
}

/// The ride height row of the wheel whose platform height range is `platform` (`suspension.<w>.platform_height`): the
/// corner's spring free length, `corners.<w>.spring_free_strut_length`. The core's `platform_height` is not a ride
/// height: the build takes it as part of the strut's rest length, so a higher platform alone sinks the car by about the
/// step (the Golf's CG 532 -> 521 mm for +10 mm), as the free length alone raises it by about the step; NGP's own
/// platform step also moves the free length and re-derives the init pose, which a core path edit does not. The free
/// length is the spring seat's position along the strut (a longer free length is more preload, a higher car). Its range
/// is the platform's extent about the platform's default where the imported range brackets it, else the default
/// [`RIDE_HEIGHT_REACH`] either side (G, as camber and toe), in 1 mm steps unless the range states one. `None` where the
/// car has the free length's own range, or no free length or platform value.
fn ride_height_row(
    platform: &str,
    param: &rbr_car_spec::parts::SetupParam,
    params: &rbr_car_spec::parts::SetupParams,
    value: &dyn Fn(&str) -> Option<f64>,
) -> Option<Row> {
    let corner = platform.strip_prefix("suspension.")?.strip_suffix(".platform_height")?;
    let path = format!("corners.{corner}.spring_free_strut_length");
    if params.contains_key(&path) {
        return None;
    }
    let (default, rest) = (value(&path)?, value(platform)?);
    let (min, max) = (param.min?, param.max?);
    let (below, above) =
        if min <= rest && rest <= max { (rest - min, max - rest) } else { (RIDE_HEIGHT_REACH, RIDE_HEIGHT_REACH) };
    let step = param.step.filter(|s| *s > 0.0).unwrap_or(1e-3);
    (below + above >= step).then(|| Row {
        meta: meta(&path),
        path,
        min: default - below,
        max: default + above,
        step,
        default,
        choices: Vec::new(),
    })
}

/// A core that states its brakes' most torque and front share (no pads, pistons or radii) does not read the line
/// pressure: its pressure rows give way to the front share, in the spec's own range where it states one, else held to
/// 10 points either side of the default, step 0.5 points (G: the garage's pressure ranges give no share).
fn add_brake_share(rows: &mut Vec<Row>, car: &Car) {
    if (0..4).all(|w| car.brakes.max_torque(w).is_some()) {
        return;
    }
    rows.retain(|r| !r.path.starts_with("brakes.max_pressure"));
    let path = "brakes.front_share".to_owned();
    if let (Some(_), Some(share), false) =
        (car.brakes.total_torque, car.brakes.front_share, rows.iter().any(|r| r.path == path))
    {
        rows.push(Row {
            meta: meta(&path),
            path,
            min: (share - 0.1).max(0.05),
            max: (share + 0.1).min(0.95),
            step: 0.005,
            default: share,
            choices: Vec::new(),
        });
    }
}

/// The axles a core gives static camber or toe in degrees (a spec car, whose build lays them over the pose): their
/// camber and toe rows take the place of the wheels' axle inclination and toe rod rows, which do not move such a car.
/// The spec's own range for the axle's figure is the row (the main loop lists it); without one the camber's range is the
/// default's either side by half the garage's inclination range (in degrees, at most 5; the range is of the axle's tilt
/// on its strut, not of the camber, so its ends do not carry over) and a toe is held to a guess of 1.5° either side,
/// step 0.05° (G).
fn add_axle_figures(rows: &mut Vec<Row>, json: &Value, params: &rbr_car_spec::parts::SetupParams) {
    for (a, axle) in AXLE_NAMES.iter().enumerate() {
        let state = |field: &str| json["axles"][a].get(field).and_then(Value::as_f64);
        let wheels = [WHEELS[2 * a], WHEELS[2 * a + 1]];
        // A double wishbone the build takes from its hardpoints has no top mount (the row is its reference pack's).
        if !json["axle_geometry"][a]["hardpoints_origin"].is_null() {
            rows.retain(|r| !wheels.iter().any(|w| r.path == format!("suspension.{w}.top_mount_choice")));
        }
        let own = |field: &str| rows.iter().any(|r| r.path == format!("axles.{axle}.{field}"));
        let (own_camber, own_toe) = (own("static_camber_deg"), own("static_toe_deg"));
        if let Some(camber) = state("static_camber_deg") {
            let range = wheels.iter().find_map(|w| params.get(&format!("suspension.{w}.axle_inclination")));
            rows.retain(|r| !wheels.iter().any(|w| r.path == format!("suspension.{w}.axle_inclination")));
            let range = range.and_then(|p| Some((p.min?, p.max?, p.step?))).filter(|_| !own_camber);
            if let Some((min, max, step)) = range {
                let half = ((max - min).to_degrees() / 2.0).min(CAMBER_REACH);
                let path = format!("axles.{axle}.static_camber_deg");
                rows.push(Row {
                    meta: meta(&path),
                    path,
                    min: camber - half,
                    max: camber + half,
                    step: step.to_degrees(),
                    default: camber,
                    choices: Vec::new(),
                });
            }
        }
        if let Some(toe) = state("static_toe_deg") {
            rows.retain(|r| !wheels.iter().any(|w| r.path == format!("suspension.{w}.tie_rod_length")));
            let path = format!("axles.{axle}.static_toe_deg");
            if !own_toe {
                rows.push(Row {
                    meta: meta(&path),
                    path,
                    min: (-1.5f64).min(toe),
                    max: 1.5f64.max(toe),
                    step: 0.05,
                    default: toe,
                    choices: Vec::new(),
                });
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
enum Filter {
    #[default]
    All,
    Changes,
    Group(&'static str),
}

impl Filter {
    fn includes(self, model: &Physical, draft: &Setup, row: &Row) -> bool {
        match self {
            Self::All => true,
            Self::Changes => model.differs(draft, row),
            Self::Group(group) => row.meta.group == group,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::All => t!("setup.all_settings"),
            Self::Changes => t!("setup.changes"),
            Self::Group("Steering and gearing") => t!("setup.area.steering_and_gearing_short"),
            Self::Group(group) => group_label(group),
        }
    }

    fn picker(&mut self, ui: &mut Ui, model: &Physical, draft: &Setup, narrow: bool) {
        let options = [Self::All, Self::Changes].into_iter().chain(
            GROUPS
                .into_iter()
                .chain(["Other"])
                .filter(|group| model.rows.iter().any(|r| r.meta.group == *group))
                .map(Self::Group),
        );
        let current = self.label();
        let list = |ui: &mut Ui| {
            for option in options {
                let count = model
                    .rows
                    .iter()
                    .filter(|row| model.differs(draft, row) && option.includes(model, draft, row))
                    .count();
                let (rect, response) =
                    ui.allocate_exact_size(egui::vec2(ui.available_width(), 32.0), egui::Sense::click());
                let painter = ui.painter_at(rect);
                if *self == option || response.hovered() {
                    let fill = if *self == option { theme::SIDEBAR_SELECTED } else { theme::white(10) };
                    painter.rect_filled(rect, 7, fill);
                }
                painter.text(
                    rect.left_center() + egui::vec2(8.0, 0.0),
                    egui::Align2::LEFT_CENTER,
                    option.label(),
                    egui::FontId::new(13.0, theme::semibold()),
                    theme::TEXT,
                );
                if count > 0 && option != Self::All {
                    let at = rect.right_center() - egui::vec2(15.0, 0.0);
                    painter.circle_filled(at, 9.0, theme::WARN);
                    painter.text(
                        at,
                        egui::Align2::CENTER_CENTER,
                        count.to_string(),
                        egui::FontId::new(11.0, theme::semibold()),
                        egui::Color32::BLACK,
                    );
                }
                if response.clicked() {
                    *self = option;
                    if narrow {
                        ui.close();
                    }
                }
                if option == Self::Changes {
                    response.on_hover_text(t!("setup.changes_tip"));
                    ui.separator();
                }
            }
        };
        if narrow {
            egui::ComboBox::from_id_salt("physical-section").width(200.0).selected_text(current).show_ui(ui, list);
        } else {
            list(ui);
        }
    }
}

/// The Physical page's state for a car and surface: its values ([`Physical`], or why it has none), the setup opened
/// and the one edited, and the one Start drives with (`None`: the default).
pub struct Page {
    pub model: Result<Physical, String>,
    filter: Filter,
    pub(super) opened: Setup,
    pub draft: Setup,
    pub(super) drive: Option<Setup>,
    /// The car's figures of the draft beside the default's (`figures`).
    pub(super) figures: super::figures::Panel,
}

impl Page {
    /// The page of `car` on `surface`; a retail slot car's spec is its physics folder's in NGP's `archive`, as the
    /// physical car's (`rbr_ngp_car::import_retail`).
    pub fn new(car: &crate::catalog::Car, archive: &std::path::Path, surface: &'static str) -> Page {
        let model = match &car.physics {
            crate::catalog::Physics::Pack(pack) => {
                crate::setup_page::pack_spec(pack).and_then(|spec| Physical::new(spec, surface))
            }
            crate::catalog::Physics::Spec(spec) => {
                rbr_ngp_car::read_car(spec).and_then(|spec| Physical::new(spec, surface))
            }
            crate::catalog::Physics::Archive => rbr_gameplay::setup::CAR_FOLDERS
                .get(car.slot as usize)
                .ok_or(format!("car {}: not a retail car", car.slot))
                .and_then(|dir| rbr_ngp_car::import_retail(archive, dir))
                .and_then(|spec| Physical::new(spec, surface)),
        };
        let default = model.as_ref().map(|m| m.default.clone()).unwrap_or_default();
        Page {
            model,
            filter: Filter::All,
            opened: default.clone(),
            draft: default,
            drive: None,
            figures: Default::default(),
        }
    }

    /// The setup file to start with: the setup Start drives with as `setup-current.json`, none for the default.
    pub fn current_file(&self, here: &std::path::Path) -> Result<Option<std::path::PathBuf>, String> {
        let model = self.model.as_ref().map_err(Clone::clone)?;
        let Some(setup) = self.drive.as_ref().filter(|s| !model.is_default(s)) else { return Ok(None) };
        let path = here.join("setup-current.json");
        rbr_formats::saves::write_atomic(&path, setup.to_json().as_bytes())
            .map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Some(path))
    }
}

/// The width of the figures' column.
const FIGURES: f32 = 290.0;

use super::values::axle_name;
use super::{SetupPage, Source};
use crate::{kit, theme};
use egui::{Align, Frame, Layout, Margin, RichText, Ui};
use rbr_gameplay::setup::SeasonSetup;

impl SetupPage {
    /// Reads the saved setup `name` on the Physical page.
    pub(super) fn read_physical(&self, name: &str) -> Result<Setup, String> {
        let model = self.phys.as_ref().ok_or("no physical page")?.model.as_ref().map_err(Clone::clone)?;
        let profile = self.profiles.iter().find(|p| p.id == name).ok_or_else(|| t!("setup.not_found", name = name))?;
        if profile.source == Source::Car {
            let setup = model.car.setups.get(&profile.name).ok_or_else(|| t!("setup.not_in_car", name = name))?;
            return model.on_surface(setup.clone());
        }
        model.read_json(&profile.text()?).map_err(|e| format!("{}: {e}", profile.path.display()))
    }

    /// Steps the Physical page's value `path` once up or down in the edited setup, and drives with it (`--screenshot`).
    pub fn physical_step(&mut self, path: &str, direction: i32) -> Result<(), String> {
        let page = self.phys.as_mut().ok_or("not the Physical page")?;
        let model = page.model.as_ref().map_err(Clone::clone)?;
        let row = model.row(path).ok_or(format!("{path}: the car has no such value"))?;
        let next = row.stepped(model.value(&page.draft, row), direction);
        model.set(&mut page.draft, row, next);
        page.drive = Some(page.draft.clone());
        Ok(())
    }

    /// Show a single group's rows for a setup capture.
    pub fn show_physical_group(&mut self, group: &'static str) {
        if let Some(page) = &mut self.phys {
            page.filter = Filter::Group(group);
        }
    }

    /// The steering wheel's lock each way in the setup Start drives with on the Physical page, in turns (NGP's
    /// `MaxSteeringLock`); `None` off the page or for a car whose core states none.
    pub(super) fn physical_steering_lock(&self) -> Option<f32> {
        let page = self.phys.as_ref()?;
        let model = page.model.as_ref().ok()?;
        let setup = page.drive.as_ref().unwrap_or(&model.default);
        model.steering_lock(setup).map(|rad| (rad / std::f64::consts::TAU) as f32)
    }

    /// Waits for the figures of the edited setup (`--screenshot`: a capture draws once they are there).
    pub fn physical_wait_figures(&mut self) {
        if let Some(Page { model: Ok(model), draft, figures, .. }) = &mut self.phys {
            figures.wait(model, draft);
        }
    }

    /// A championship stage's setup on the Physical page: the surface's default (none is sent, the build takes the car's
    /// default for the surface), the one Start drives with now, or a saved setup of the car on the surface, as the Drive
    /// page's own choice.
    pub(super) fn choose_physical(&mut self, choice: &SeasonSetup) -> Result<(), String> {
        let drive = match choice {
            SeasonSetup::Default => None,
            SeasonSetup::Current => return Ok(()),
            SeasonSetup::Saved(name) => Some(self.read_physical(name)?),
        };
        self.phys.as_mut().ok_or("not the Physical page")?.drive = drive;
        Ok(())
    }

    pub(super) fn open_physical(&mut self, name: Option<&str>) {
        let setup = match name.map(|n| self.read_physical(n)) {
            Some(Ok(setup)) => Some(setup),
            Some(Err(e)) => {
                self.say(e);
                return;
            }
            None => None,
        };
        self.name.clear();
        self.naming = false;
        self.opened = name.map(str::to_owned);
        self.confirm_delete = false;
        if let Some(page) = &mut self.phys {
            let default = page.model.as_ref().map(|m| m.default.clone()).unwrap_or_default();
            page.opened = setup.unwrap_or(default);
            page.draft = page.opened.clone();
        }
    }

    /// On a narrow window the figures fold into the editor instead of squeezing its controls.
    pub(super) fn physical_ui(&mut self, ui: &mut Ui, narrow: bool) {
        let Some(Page { model: Ok(model), draft, figures, filter, .. }) = &mut self.phys else { return };
        figures.update(ui.ctx(), model, draft);
        if narrow {
            ui.horizontal_wrapped(|ui| {
                ui.add_space(kit::PAGE_LEFT as f32);
                filter.picker(ui, model, draft, true);
            });
        } else {
            egui::Panel::left("physical-sections")
                .exact_size(202.0)
                .frame(Frame::new().inner_margin(Margin::same(12)))
                .show_separator_line(true)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt("sections").show(ui, |ui| {
                        filter.picker(ui, model, draft, false);
                    });
                });
            egui::Panel::right("setup-figures")
                .exact_size(FIGURES)
                .frame(Frame::new().inner_margin(Margin { left: 14, right: 12, top: 12, bottom: 12 }))
                .show_separator_line(true)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt("setup-figures").show(ui, |ui| figures.ui(ui));
                });
        }
        egui::ScrollArea::vertical().id_salt(("setup-physical", *filter)).auto_shrink([false, false]).show(ui, |ui| {
            Frame::new().inner_margin(Margin { left: 16, right: 16, top: 12, bottom: 12 }).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if narrow {
                    egui::CollapsingHeader::new(t!("setup.figures.title"))
                        .id_salt("car-figures")
                        .show(ui, |ui| figures.ui(ui));
                }
                if model.rows.is_empty() {
                    ui.label(RichText::new(t!("setup.no_values")).color(theme::TEXT_2));
                } else if *filter == Filter::Changes && !model.rows.iter().any(|r| model.differs(draft, r)) {
                    ui.label(RichText::new(t!("setup.no_changes")).color(theme::TEXT_2));
                }
                for group in GROUPS.into_iter().chain(["Other"]) {
                    let rows: Vec<_> = model
                        .rows
                        .iter()
                        .filter(|r| r.meta.group == group && filter.includes(model, draft, r))
                        .collect();
                    if !rows.is_empty() {
                        ui.push_id(group, |ui| Self::physical_group(ui, model, draft, group, &rows));
                    }
                }
            });
        });
    }

    /// One group's rows: the name, a stepper and the number per value, its default beside it and a way back.
    fn physical_group(ui: &mut Ui, model: &Physical, draft: &mut Setup, group: &str, rows: &[&Row]) {
        ui.add_space(8.0);
        ui.label(RichText::new(group_label(group)).font(egui::FontId::new(16.0, theme::semibold())).color(theme::TEXT));
        if group == "Tyres" {
            ui.label(RichText::new(t!("setup.starting_pressure_tip")).color(theme::TEXT_2));
        }
        ui.add_space(4.0);
        kit::panel(ui, |panel| {
            for &row in rows {
                let now = model.value(draft, row);
                let differs = model.differs(draft, row);
                let mut next = None;
                panel.sized(34.0, |ui| {
                    ui.push_id(&row.path, |ui| {
                        let color = if differs { super::charts::DIFF } else { theme::TEXT_LABEL };
                        ui.label(RichText::new(row.label()).color(color));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.add_enabled(now < row.max, egui::Button::new("+")).clicked() {
                                next = Some(row.stepped(now, 1));
                            }
                            if row.choices.is_empty() {
                                let mut shown = row.shown(now);
                                let mut drag = egui::DragValue::new(&mut shown)
                                    .speed(row.shown(row.step))
                                    .range(row.shown(row.min)..=row.shown(row.max))
                                    .fixed_decimals(row.meta.decimals);
                                if !row.meta.unit.is_empty() {
                                    drag = drag.suffix(format!(" {}", row.meta.unit));
                                }
                                if ui.add_sized(egui::vec2(110.0, 22.0), drag).changed() {
                                    next = Some(row.value_of_shown(shown));
                                }
                            } else {
                                let width = if row.meta.names.is_empty() { 110.0 } else { 150.0 };
                                ui.add_sized(egui::vec2(width, 22.0), egui::Label::new(row.text(now)));
                            }
                            if ui.add_enabled(now > row.min, egui::Button::new("−")).clicked() {
                                next = Some(row.stepped(now, -1));
                            }
                            if differs {
                                if ui.small_button("↺").on_hover_text(t!("setup.back_to_default_tip")).clicked() {
                                    model.reset(draft, row);
                                }
                                let was = model.value(&model.default, row);
                                ui.label(
                                    RichText::new(t!("setup.default_value", value = row.text(was)))
                                        .size(12.0)
                                        .color(theme::TEXT_2),
                                );
                            }
                        });
                    });
                });
                if let Some(si) = next {
                    model.set(draft, row, si);
                }
            }
        });
    }
}

#[cfg(test)]
pub mod tests {
    use super::super::Source;
    use super::*;
    use rbr_car_spec::fixture::{checks_car, checks_spec};

    /// A synthetic car with two corners' springs and a damper range, enough for the page's logic.
    pub fn small_car() -> Car {
        let mut car = Car::new("small");
        for (i, c) in car.corners.iter_mut().enumerate() {
            c.spring_rate = Some(40_000.0 + 1_000.0 * i as f64);
            c.bump_damping = Some(3_000.0);
        }
        car.axles[0].anti_roll_bar = Some(9_000.0);
        let range = |min, max, step| rbr_car_spec::parts::SetupParam {
            min: Some(min),
            max: Some(max),
            step: Some(step),
            ..Default::default()
        };
        for w in WHEELS {
            car.setup.insert(format!("corners.{w}.spring_rate"), range(30_000.0, 60_000.0, 500.0));
            car.setup.insert(format!("corners.{w}.bump_damping"), range(1_000.0, 6_000.0, 100.0));
            car.setup.insert(format!("corners.{w}.tyre_pressure"), range(150_000.0, 350_000.0, 1_000.0));
        }
        car.setup.insert("axles.front.anti_roll_bar".into(), range(2_000.0, 12_000.0, 200.0));
        car.setup.insert("ngp:CarOptions.Unknown.Min".into(), range(0.0, 1.0, 0.1));
        car.setup.insert("corners.LF.helper_spring_rate".into(), range(0.0, 1.0, 0.1));
        car
    }

    /// The RSF install's pack `name` (a zip of `rsfdata/cars`) as a spec; `None` (skipped) without it.
    pub fn pack(name: &str) -> Option<Car> {
        let root = std::env::var_os("RBR_RSF")?;
        let path = std::path::Path::new(&root).join("rsfdata/cars").join(name);
        crate::setup_page::pack_spec(&path).ok()
    }

    /// The Fiesta Rally2 of the RSF install as a spec; `None` (skipped) without it.
    pub fn fiesta() -> Option<Car> {
        pack("Ford_Fiesta_Rally2_ngp7.zip")
    }

    /// The checks' car, our Golf, with the namespace filled from the RSF install's Golf pack, its core kept (as
    /// `ngp-car fill --keep-core`); `None` (skipped) without either.
    pub fn golf() -> Option<Car> {
        let rsf = std::path::PathBuf::from(std::env::var_os("RBR_RSF")?);
        let (mut peers, _) = rbr_ngp_car::fill::load_peers(&rbr_ngp_car::fill::default_dirs(Some(&rsf)));
        peers.retain(|p| p.name.replace('_', " ").starts_with("VW Golf II GTI 16V GrpA"));
        if peers.is_empty() {
            return None;
        }
        let mut car = checks_spec()?;
        let mut filled = car.clone();
        rbr_ngp_car::fill::fill_ngp(&mut filled, &peers).ok()?;
        car.namespaces.insert(rbr_ngp_car::NAMESPACE.to_owned(), rbr_ngp_car::frozen_namespace(&filled).ok()?);
        Some(car)
    }

    /// What the Physical page of a real car lists: springs, dampers, bars and pressures by core path, every default inside
    /// its range, and one spring step saves a setup whose patch moves that path alone.
    fn lists_the_cars_values(name: &str, car: Car) {
        for surface in ["tarmac", "gravel"] {
            let page = Physical::new(car.clone(), surface).unwrap();
            let has = |group: &str| page.rows.iter().any(|r| r.meta.group == group);
            for group in ["Springs", "Dampers", "Anti-roll bars", "Tyres"] {
                assert!(has(group), "{name} {surface}: no {group}");
            }
            for r in &page.rows {
                assert!(r.min <= r.default && r.default <= r.max, "{name} {surface} {}: {r:?}", r.path);
                assert!(!r.path.contains(':'), "{}", r.path);
            }
            // Left and right are separate where the core has them per wheel.
            for w in WHEELS {
                assert!(page.row(&format!("corners.{w}.spring_rate")).is_some(), "{name} {w}");
                assert!(page.row(&format!("corners.{w}.tyre_start_pressure")).is_some(), "{name} {w}");
            }
            let row = page.row("corners.LF.spring_rate").unwrap().clone();
            let mut setup = page.default.clone();
            let before = page.value(&setup, &row);
            page.set(&mut setup, &row, row.stepped(before, 1));
            let moved: Vec<&String> =
                setup.patch.iter().filter(|(p, v)| page.default.patch.get(*p) != Some(*v)).map(|(p, _)| p).collect();
            assert_eq!(moved, ["corners.LF.spring_rate"], "{name} {surface}");
            assert_eq!(
                setup.patch.len(),
                page.default.patch.len() + usize::from(!page.default.patch.contains_key("corners.LF.spring_rate"))
            );
            assert!(page.value(&setup, &row) > before);
            assert_eq!(page.read_json(&setup.to_json()).unwrap(), setup);
        }
    }

    #[test]
    fn the_fiesta_s_page_lists_its_values() {
        let Some(car) = fiesta() else { return eprintln!("RBR_RSF has no the Fiesta; skipped") };
        lists_the_cars_values("fiesta", car);
    }

    /// The filled Golf's ranges come from the namespace's import, whose figures differ from the hand-written core's: each
    /// default is inside its (widened) range, and its camber and brake rows are the core's own fields.
    #[test]
    fn the_golf_s_page_lists_its_values() {
        let Some(car) = golf() else { return eprintln!("RBR_RSF has no the Golf pack; skipped") };
        lists_the_cars_values("golf", car.clone());
        let page = Physical::new(car, "tarmac").unwrap();
        assert!(page.row("axles.front.static_camber_deg").is_some());
        assert!(page.row("brakes.max_pressure.front").is_none() && page.row("brakes.front_share").is_some());
        // The final drive is a choice among the Golf's own homologated sets (its spec's `setup` values win over the
        // reference pack's), its own among them.
        let drive = page.row("driveline.final_drive").expect("a final drive row");
        assert_eq!(drive.choices, [3.272, 3.389, 3.667, 3.938, 4.2, 4.643, 5.077], "{drive:?}");
        assert_eq!(drive.default, 3.667);
    }

    /// The checks' car, our Golf with no NGP data, lists every group from its own `setup` ranges on every surface, each range holding that
    /// surface's default (the default tarmac, gravel and snow setups), one step stays inside it and a saved setup
    /// reads back.
    #[test]
    fn the_golf_without_ngp_data_lists_its_own_ranges_on_every_surface() {
        let Some(car) = checks_spec() else { return };
        for surface in ["tarmac", "gravel", "snow"] {
            let page = Physical::new(car.clone(), surface).unwrap();
            let stated = car.resolve(car.variant_for(surface), car.default_setup_for(surface)).unwrap().setup;
            for group in GROUPS {
                assert!(page.rows.iter().any(|r| r.meta.group == group), "{surface}: no {group}");
            }
            for r in &page.rows {
                assert!(!r.path.contains(':'), "{}", r.path);
                // The default is in the range as the spec states it: nothing was widened to hold it. (The gear sets are
                // the driveline's own, not a stated range.)
                if let Some((min, max)) = stated.get(&r.path).and_then(|p| Some((p.min?, p.max?))) {
                    assert!(
                        min <= r.default && r.default <= max,
                        "{surface} {}: {} not in {min}..{max}",
                        r.path,
                        r.default
                    );
                    assert_eq!((r.min, r.max), (min, max), "{surface} {}", r.path);
                }
                // One step either way stays in the range, moves the value and saves as that path alone.
                let mut setup = page.default.clone();
                for direction in [1, -1] {
                    let next = r.stepped(r.default, direction);
                    assert!(r.min <= next && next <= r.max, "{surface} {}: {next}", r.path);
                }
                page.set(&mut setup, r, r.stepped(r.default, 1));
                assert_eq!(page.read_json(&setup.to_json()).unwrap(), setup, "{surface} {}", r.path);
            }
            // The paths the page listed from the RSF Golf pack's ranges, by the spec's own now.
            for path in [
                "corners.LF.spring_rate",
                "corners.RR.spring_rate",
                "corners.RF.bump_damping",
                "corners.LR.rebound_damping",
                "axles.front.anti_roll_bar",
                "corners.LF.spring_free_strut_length",
                "corners.RR.spring_free_strut_length",
                "axles.front.static_camber_deg",
                "axles.rear.static_camber_deg",
                "axles.front.static_toe_deg",
                "axles.rear.static_toe_deg",
                "corners.LF.tyre_start_pressure",
                "corners.RR.tyre_start_pressure",
                "brakes.front_share",
                "driveline.diffs.front.preload_torque",
                "driveline.diffs.front.lock_power",
                "driveline.diffs.front.lock_coast",
                "driveline.final_drive",
                "corners.LF.fast_bump_damping",
                "corners.RR.fast_rebound_damping",
                "corners.LF.bump_stop_rate",
                "corners.RR.bump_stop_packers",
            ] {
                assert!(page.row(path).is_some(), "{surface}: no {path}");
            }
            // One row per path, and the camber and toe are the axle's figures (not a wheel's tilt or rod).
            let mut paths: Vec<&str> = page.rows.iter().map(|r| r.path.as_str()).collect();
            paths.sort_unstable();
            let n = paths.len();
            paths.dedup();
            assert_eq!(paths.len(), n, "{surface}: a path twice");
            assert!(
                page.rows.iter().all(|r| !r.path.starts_with("suspension.") || r.path.ends_with(".top_mount_choice")),
                "{surface}"
            );
            assert!(page.steering_lock(&page.default).is_some_and(|l| l > 10.0));
        }
        // Gravel's and snow's ride heights differ from tarmac's by the variant's own range.
        let (tarmac, gravel) = (Physical::new(car.clone(), "tarmac").unwrap(), Physical::new(car, "gravel").unwrap());
        let free = "corners.LF.spring_free_strut_length";
        assert!(tarmac.row(free).unwrap().max < gravel.row(free).unwrap().max);
    }

    /// An axle on its own double wishbone has no top mount to choose; the other axle keeps its row.
    #[test]
    fn a_double_wishbone_axle_lists_no_top_mount() {
        let mut car = small_car();
        for (s, w) in car.suspension.iter_mut().zip(WHEELS) {
            s.top_mount_choice = Some(0.0);
            let range = rbr_car_spec::parts::SetupParam {
                min: Some(0.0),
                max: Some(2.0),
                step: Some(1.0),
                ..Default::default()
            };
            car.setup.insert(format!("suspension.{w}.top_mount_choice"), range);
        }
        let listed = |car: &Car, w: &str| {
            let page = Physical::new(car.clone(), "tarmac").unwrap();
            page.row(&format!("suspension.{w}.top_mount_choice")).is_some()
        };
        assert!(WHEELS.iter().all(|w| listed(&car, w)));
        car.axle_geometry[0].hardpoints_origin = Some([0.0, 0.0, -0.12]);
        assert_eq!(WHEELS.map(|w| listed(&car, w)), [false, false, true, true]);
    }

    #[test]
    fn the_page_lists_the_cores_paths_by_group_with_units() {
        let page = Physical::new(small_car(), "tarmac").unwrap();
        let spring = page.row("corners.LF.spring_rate").unwrap();
        assert_eq!(
            (spring.meta.group, spring.meta.unit, spring.meta.label.as_str()),
            ("Springs", "N/mm", "Spring rate, front left")
        );
        assert_eq!(spring.text(40_000.0), "40.0 N/mm");
        assert_eq!(page.row("corners.RF.bump_damping").unwrap().text(3_000.0), "3.00 N s/mm");
        assert_eq!(page.row("axles.front.anti_roll_bar").unwrap().meta.group, "Anti-roll bars");
        // NGP-only keys and a path the core has no value for are not listed.
        assert!(page.rows.iter().all(|r| !r.path.contains(':')));
        assert!(page.row("corners.LF.helper_spring_rate").is_none());
        // A spec with no list of sets has no final drive row (no ratios are invented).
        assert!(page.row("driveline.final_drive").is_none());
        // A car without stated pressures gets the same start value in the editor and the patch sent on a drive.
        let pressure = page.row("corners.LF.tyre_start_pressure").unwrap();
        assert_eq!(page.default.patch[&pressure.path].as_f64(), Some(pressure.default));
        assert_eq!(pressure.text(185_000.0), "185 kPa");
        assert!(page.row("corners.LF.tyre_pressure").is_none());
        let groups: Vec<&str> = page.rows.iter().map(|r| r.meta.group).collect();
        let mut sorted = groups.clone();
        sorted.sort_by_key(|g| GROUPS.iter().position(|x| x == g));
        assert_eq!(groups, sorted);
    }

    #[test]
    fn a_range_widens_to_hold_the_cars_default() {
        let mut car = small_car();
        car.corners[0].spring_rate = Some(70_000.0);
        let page = Physical::new(car, "tarmac").unwrap();
        let row = page.row("corners.LF.spring_rate").unwrap();
        assert_eq!((row.min, row.max, row.default), (30_000.0, 70_000.0, 70_000.0));
    }

    #[test]
    fn a_step_moves_only_its_path_and_stepping_back_leaves_the_patch() {
        let page = Physical::new(small_car(), "tarmac").unwrap();
        let row = page.row("corners.LF.spring_rate").unwrap().clone();
        let mut setup = page.default.clone();
        let v = page.value(&setup, &row);
        page.set(&mut setup, &row, row.stepped(v, 1));
        assert_eq!(setup.patch.len(), page.default.patch.len() + 1);
        assert_eq!(setup.patch["corners.LF.spring_rate"], 40_500.0);
        assert!(page.differs(&setup, &row));
        let v = page.value(&setup, &row);
        page.set(&mut setup, &row, row.stepped(v, -1));
        assert_eq!(setup, page.default);
        // The range holds a value.
        assert_eq!(row.stepped(row.max, 1), row.max);
        page.set(&mut setup, &row, 1.0e9);
        assert_eq!(setup.patch["corners.LF.spring_rate"], 60_000.0);
        page.reset(&mut setup, &row);
        assert_eq!(setup, page.default);
        // The displayed value converts back to the same SI value.
        assert_eq!(row.value_of_shown(row.shown(40_500.0)), 40_500.0);
    }

    /// The steering wheel's lock is the core's, or the setup's where its patch sets one.
    #[test]
    fn the_steering_lock_is_the_setups_else_the_cores() {
        let page = Physical::new(small_car(), "tarmac").unwrap();
        assert_eq!(page.steering_lock(&page.default), None);
        let mut car = small_car();
        car.steering.steering_wheel_lock_rad = Some(10.2102);
        let page = Physical::new(car, "tarmac").unwrap();
        assert_eq!(page.steering_lock(&page.default), Some(10.2102));
        let mut setup = page.default.clone();
        setup.patch.insert(STEERING_LOCK.into(), serde_json::json!(9.0));
        assert_eq!(page.steering_lock(&setup), Some(9.0));
    }

    #[test]
    fn a_saved_setup_round_trips_and_the_default_is_the_default() {
        let page = Physical::new(small_car(), "tarmac").unwrap();
        assert!(page.is_default(&page.default));
        let row = page.row("axles.front.anti_roll_bar").unwrap().clone();
        let mut setup = page.default.clone();
        page.set(&mut setup, &row, 9_400.0);
        let back = page.read_json(&setup.to_json()).unwrap();
        assert_eq!(back, setup);
        assert!(!page.is_default(&back));
    }

    /// A car's own setups are listed for their surface before the player's, read-only, and drive with their
    /// values; the player's setup of the same name takes their place. A gear set shows by name.
    #[test]
    fn a_car_s_own_circuit_setup_is_listed_and_driven() {
        use crate::settings::SetupChoices;
        let Some(folder) = checks_car() else { return };
        let here = crate::test_dir("setup-car-s-own");
        let car = crate::catalog::Car {
            name: "Golf".into(),
            physics: crate::catalog::Physics::Spec(folder.join("car.json")),
            key: "Golf".into(),
            ..crate::catalog::Car::default()
        };
        let listed = |page: &SetupPage| -> Vec<(String, Source)> {
            page.profiles.iter().map(|p| (p.label(), p.source)).collect()
        };
        let mut page = SetupPage::new(SetupChoices::default());
        page.select(&here, &here, &car, &here.join("archive.rbz"), "gravel", true);
        assert_eq!(listed(&page), []);
        assert_eq!(page.saved_names(1), [("Circuit".to_owned(), "Circuit (built-in)".to_owned())]);
        page.select(&here, &here, &car, &here.join("archive.rbz"), "tarmac", true);
        assert_eq!(listed(&page), [("Circuit (built-in)".to_owned(), Source::Car)]);
        assert_eq!(page.current_file(&here).unwrap(), None, "the default drives until it is picked");
        page.drive_with(Some("Circuit"));
        page.open(Some("Circuit"));
        assert_eq!(page.load_error, None);
        let sent = page.current_file(&here).unwrap().expect("a setup of its own has a file");
        let sent = Setup::from_json(&std::fs::read_to_string(sent).unwrap()).unwrap();
        let model = page.phys.as_ref().unwrap().model.as_ref().unwrap();
        let mut circuit = model.car.setups["Circuit"].clone();
        migrate_setup(&model.car, model.surface, &mut circuit).unwrap();
        assert_eq!(sent, circuit);
        let moved: Vec<&str> = model.rows.iter().filter(|r| model.differs(&sent, r)).map(|r| r.path.as_str()).collect();
        assert!(!moved.is_empty() && moved.iter().all(|p| p.starts_with("driveline.")), "{moved:?}");
        // Read-only: neither saved over nor deleted, but copied, and the copy of its name is then the one listed.
        page.save("Circuit", true);
        page.delete();
        assert_eq!(listed(&page), [("Circuit (built-in)".to_owned(), Source::Car)]);
        page.save("Circuit", false);
        assert_eq!(page.status, "saved Circuit");
        assert_eq!(listed(&page), [("Circuit".to_owned(), Source::Own)]);
        std::fs::remove_dir_all(&here).unwrap();
    }

    #[test]
    fn the_golf_s_gear_sets_are_a_choice_by_name() {
        let Some(car) = checks_spec() else { return };
        for surface in ["tarmac", "gravel", "snow"] {
            let page = Physical::new(car.clone(), surface).unwrap();
            let row = page.row("driveline.gear_set_choice").expect("a gear set row");
            assert_eq!(row.choices, [0.0, 1.0, 2.0]);
            let names: Vec<String> = row.choices.iter().map(|c| row.text(*c)).collect();
            assert_eq!(names, ["5-speed rally", "5-speed road", "6-speed (1988)"]);
            assert_eq!((row.default, row.stepped(0.0, 1), row.stepped(0.0, -1)), (0.0, 1.0, 0.0));
        }
        assert!(Physical::new(small_car(), "tarmac").unwrap().row("driveline.gear_set_choice").is_none());
    }

    /// The Physical page of a pack car end to end (`RBR_RSF`, skipped without the Fiesta): a spring step saved as
    /// `<surface>_<name>.json` moves that path alone, is listed and driven with as `setup-current.json`. Neither page
    /// lists the other's setups.
    #[test]
    fn a_pack_car_s_physical_setups_are_its_own() {
        use crate::catalog;
        use crate::settings::SetupChoices;
        let Some(rsf) = std::env::var_os("RBR_RSF").map(std::path::PathBuf::from) else { return };
        let pack = rsf.join("rsfdata/cars/Ford_Fiesta_Rally2_ngp7.zip");
        let Ok(opened) = rbr_formats::car_pack::Pack::open(&pack) else { return };
        let Ok(old) = opened.read("setups/d_tarmac.lsp") else { return };
        let root = crate::test_dir("setup-physical");
        let here = root.join("here");
        let folder = here.join("setups/Ford_Fiesta_Rally2_ngp7");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("tarmac_Old.lsp"), old).unwrap();
        let car = crate::catalog::Car {
            name: "Ford Fiesta Rally2".into(),
            slot: rbr_formats::car_pack::SLOT,
            physics: catalog::Physics::Pack(pack.clone()),
            key: "rsf-test".into(),
            ..crate::catalog::Car::default()
        };
        let archive = root.join("archive.rbz");
        let own = |page: &SetupPage| -> Vec<String> {
            page.profiles.iter().filter(|p| p.source == Source::Own).map(|p| p.id.clone()).collect()
        };
        let mut page = SetupPage::new(SetupChoices::default());
        page.select(&here, &rsf, &car, &archive, "tarmac", true);
        assert!(
            page.phys.as_ref().is_some_and(|p| p.model.is_ok()),
            "{:?}",
            page.phys.as_ref().map(|p| p.model.as_ref().err().cloned())
        );
        assert!(page.profiles.is_empty(), "{:?}", page.profiles);
        // The wheel's lock (`--car-lock`) is the car's, not the unloaded NGP setup's 0 (the wheel set to 90 degrees).
        let physical_lock = page.steering_lock().expect("the pack's steering lock");
        page.physical_step("corners.LF.spring_rate", 1).unwrap();
        page.save("Mine", false);
        assert_eq!(page.status, "saved Mine");
        let file = folder.join("tarmac_Mine.json");
        let saved = rbr_car_spec::car::Setup::from_json(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let default = page.phys.as_ref().unwrap().model.as_ref().unwrap().default.clone();
        let moved: Vec<&String> =
            saved.patch.iter().filter(|(p, v)| default.patch.get(*p) != Some(*v)).map(|(p, _)| p).collect();
        assert_eq!(moved, ["corners.LF.spring_rate"]);
        assert_eq!(own(&page), ["Mine"]);
        // Start drives with it as the spec's JSON.
        let sent = page.current_file(&here).unwrap().expect("a saved setup that is not the default has a file");
        assert_eq!(sent, here.join("setup-current.json"));
        assert_eq!(rbr_car_spec::car::Setup::from_json(&std::fs::read_to_string(sent).unwrap()).unwrap(), saved);
        // A championship stage's choice (`SeasonSetup`, per the stage's surface) takes the same path: the surface's default
        // sends no file, a saved setup its JSON, the current one what Start drives with.
        page.choose(&SeasonSetup::Default).unwrap();
        assert_eq!(page.current_file(&here).unwrap(), None);
        page.choose(&SeasonSetup::Current).unwrap();
        assert_eq!(page.current_file(&here).unwrap(), None, "the current setup is the default");
        page.choose(&SeasonSetup::Saved("Mine".into())).unwrap();
        let sent = page.current_file(&here).unwrap().expect("a saved setup has a file");
        assert_eq!(rbr_car_spec::car::Setup::from_json(&std::fs::read_to_string(sent).unwrap()).unwrap(), saved);
        page.choose(&SeasonSetup::Current).unwrap();
        assert!(page.current_file(&here).unwrap().is_some(), "the current setup stays the saved one");
        assert!(page.choose(&SeasonSetup::Saved("Gone".into())).is_err());
        // The JSON is not the NGP page's.
        page.key = None;
        page.select(&here, &rsf, &car, &archive, "tarmac", false);
        assert!(page.phys.is_none());
        assert_eq!(own(&page), ["Old"]);
        let ngp_lock = crate::setup_page::pack_setup(&pack, "tarmac").unwrap().default.steering_lock;
        assert!((physical_lock - ngp_lock).abs() < 1e-4, "physical {physical_lock}, NGP {ngp_lock}");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
