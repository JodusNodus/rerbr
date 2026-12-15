//! Which keys of a pack the core owns and which stay in the namespace.

use crate::scan::{self, Entry};
use crate::slots::{file_role, Role};
use rbr_car_spec::car::Car;
use std::collections::BTreeMap;

/// Keys with values in a family, split by who holds them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Count {
    pub core: usize,
    pub namespace: usize,
}

impl Count {
    pub fn total(&self) -> usize {
        self.core + self.namespace
    }
}

/// A car's coverage: by kind of file and by family of key.
#[derive(Clone, Debug, Default)]
pub struct Coverage {
    pub by_file: BTreeMap<&'static str, Count>,
    pub by_family: BTreeMap<&'static str, Count>,
}

impl Coverage {
    pub fn total(&self) -> Count {
        self.by_file
            .values()
            .fold(Count::default(), |a, b| Count { core: a.core + b.core, namespace: a.namespace + b.namespace })
    }
}

pub fn file_kind(name: &str) -> &'static str {
    match file_role(name).map(|r| r.0) {
        Some(Role::Common) => "common",
        Some(Role::Surface) => "surface",
        Some(Role::Options) => "options (r_)",
        Some(Role::Setup) => "setup (d_)",
        None => "other",
    }
}

/// The family of a key, by its name and the group it sits in.
pub fn family(e: &Entry) -> &'static str {
    let k = e.key.as_str();
    let under = |s: &str| e.path.iter().any(|p| p.contains(s));
    // A group named `Engine` or `EngineOptions` (`PhysicsEngine`, every surface file's root, is not the engine).
    let in_engine = e.path.iter().any(|p| p.starts_with("Engine"));
    let has = |s: &[&str]| s.iter().any(|p| k.contains(p));
    if under("HingedBody")
        || under("MountedBody")
        || under("CAR_DOOR")
        || under("CAR_BONNET")
        || under("CAR_BUMPER")
        || under("CAR_WING")
        || under("CAR_EXHAUST")
    {
        "body parts"
    } else if under("Tyre")
        || has(&["Tyre", "Carcass", "TreadWidth", "TreadDepth", "SideWall", "HubOffset", "Performance_NGP"])
    {
        "tyre"
    } else if has(&["Diff", "Center", "SpeedMap"]) && !k.contains("Brake_") {
        "differentials"
    } else if has(&["Brake", "Handbrake"]) {
        "brakes"
    } else if in_engine
        || has(&[
            "Tq",
            "VE0",
            "VE1",
            "RPM",
            "Coolant",
            "Radiator",
            "Oil",
            "Turbo",
            "Cooling",
            "Throttle",
            "Torque",
            "Cylinder",
            "Thermostat",
            "WaterPump",
            "InletPipe",
            "EngineMass",
            "EngineInertia",
            "Dissipated",
        ])
    {
        "engine"
    } else if has(&["Gear", "FinalDrive", "DropGear", "Shift", "Clutch", "DriveTrain", "DriveType", "Features"])
        || under("ControlUnit")
    {
        "gearbox and drive"
    } else if has(&[
        "Spring",
        "Damp",
        "RollBar",
        "Bump",
        "Droop",
        "Platform",
        "Helper",
        "Strut",
        "Wishbone",
        "TopMount",
        "Steering",
        "Joint",
        "Axle",
        "AntiRoll",
        "Rebound",
        "Camber",
        "Inclination",
        "TopMount",
        "vecPos",
    ]) {
        "suspension and steering"
    } else if has(&[
        "Mass",
        "Inertia",
        "CenterOfGravity",
        "Area",
        "Drag",
        "Downforce",
        "EffWheelRadius",
        "Sleep",
        "Collision",
    ]) {
        "body and aero"
    } else {
        "other"
    }
}

const HOLE: &str = "7777777777";

fn fill_holes(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(a) = rest.find("{{") {
        let Some(b) = rest[a..].find("}}") else { break };
        out.push_str(&rest[..a]);
        out.push_str(HOLE);
        rest = &rest[a + b + 2..];
    }
    out + rest
}

/// The coverage of a car imported with [`crate::import`]: the keys with values in the namespace's files, those whose values
/// are a hole counting for the core.
pub fn of(car: &Car) -> Coverage {
    let mut c = Coverage::default();
    let Some(ns) = car.namespaces.get(crate::NAMESPACE) else { return c };
    for f in &ns.files {
        if file_role(&f.name).is_none() {
            continue;
        }
        // A hole reads as a number nothing else is, so its key still counts as a key with values.
        let text = fill_holes(&f.lines.join("\n"));
        let Ok(entries) = scan::entries(&text) else { continue };
        for e in entries.iter().filter(|e| !e.values.is_empty()) {
            let core = e.texts(&text).contains(&HOLE);
            for (map, name) in [(&mut c.by_file, file_kind(&f.name)), (&mut c.by_family, family(e))] {
                let n = map.entry(name).or_default();
                if core {
                    n.core += 1;
                } else {
                    n.namespace += 1;
                }
            }
        }
    }
    c
}

/// The per-surface overrides the core holds (a value that differs on a surface), counted over the whole car.
pub fn overrides(car: &Car) -> usize {
    fn walk(v: &serde_json::Value) -> usize {
        match v {
            serde_json::Value::Object(m) => m
                .iter()
                .map(|(k, v)| if k == "overrides" { v.as_object().map_or(0, |o| o.len()) } else { walk(v) })
                .sum(),
            serde_json::Value::Array(a) => a.iter().map(walk).sum(),
            _ => 0,
        }
    }
    serde_json::to_value(car).map_or(0, |v| walk(&v))
}

/// The derived views the car holds (fields recomputed on import, kept out of the namespace's holes).
pub fn derived(car: &Car) -> usize {
    car.provenance.values().filter(|s| matches!(s, rbr_car_spec::car::Source::Derived(_))).count()
}
