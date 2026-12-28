//! Physical steps a drive to the same bits on Linux, macOS and Windows (`docs/development.md`, "Rules"), so the code it
//! runs asks nothing of the system's maths library, whose last digits differ: `sin`, `powf` and the like come from the
//! `libm` crate, in Rust everywhere. glam's `f32` `Quat`, `Vec4` and the other types it packs differ too, by processor.
//! `scripts/same-drive.sh` checks the drives themselves; this names the line.

use std::path::{Path, PathBuf};

/// The crates Physical's drive runs through, from the pilot's input to the frame's digest.
const CRATES: [&str; 14] = [
    "rbr-car-spec",
    "rbr-engine",
    "rbr-ffb",
    "rbr-gameplay",
    "rbr-math",
    "rbr-ngp-car",
    "rbr-standalone",
    "rbr-world",
    "rerbr-car-contract",
    "rerbr-car-damage",
    "rerbr-car-physics",
    "rerbr-contacts",
    "rerbr-tyre-model",
    "rerbr-water",
];

/// Modules only tests build (`#[cfg(test)] mod NAME;` where they are named).
const TEST_FILES: [&str; 7] = [
    "contact_runs.rs",
    "crash_runs.rs",
    "damage_probe.rs",
    "damage_runs.rs",
    "roll_runs.rs",
    "test_boots.rs",
    "tests.rs",
];

/// The floats' functions the system answers. `sqrt`, `mul_add` and the roundings are exact, so every system's agree.
const SYSTEM: [&str; 24] = [
    "sin", "cos", "tan", "sin_cos", "asin", "acos", "atan", "atan2", "sinh", "cosh", "tanh", "asinh", "acosh", "atanh",
    "exp", "exp2", "exp_m1", "ln", "ln_1p", "log2", "log10", "powf", "cbrt", "hypot",
];

/// glam's types packed for the processor (`rbr-world` has plain ones of the same names).
const PACKED: [&str; 6] = ["Quat", "Vec4", "Vec3A", "Mat4", "Mat3A", "Affine3A"];

/// glam's rotations from an angle, which ask the system for its sine.
const TURNS: [&str; 8] = [
    "from_axis_angle",
    "from_scaled_axis",
    "from_rotation_x",
    "from_rotation_y",
    "from_rotation_z",
    "from_euler",
    "from_angle",
    "slerp",
];

/// `line`'s words with what stands before each and what follows it.
fn words(line: &str) -> impl Iterator<Item = (&str, &str, &str)> {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    let starts = line.char_indices().filter(move |&(at, c)| part(c) && !line[..at].ends_with(part));
    starts.map(move |(at, _)| {
        let end = line[at..].find(|c| !part(c)).map_or(line.len(), |n| at + n);
        (&line[..at], &line[at..end], &line[end..])
    })
}

/// What in `line` differs by system.
fn differs(line: &str) -> Option<&str> {
    let code = line.split("//").next().unwrap_or(line);
    words(code).find_map(|(before, word, after)| {
        let of_a_float =
            before.ends_with('.') && after.starts_with('(') || before.ends_with("f32::") || before.ends_with("f64::");
        let turn = TURNS.contains(&word) && (before.ends_with("::") || before.ends_with('.'));
        (SYSTEM.contains(&word) && of_a_float || PACKED.contains(&word) && before.contains("glam::") || turn)
            .then_some(word)
    })
}

/// The numbered lines of `text` outside its `#[cfg(test)]` items, which end at a `;` or at the brace under their start.
fn stepped(text: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut lines = text.lines().enumerate();
    while let Some((n, line)) = lines.next() {
        if line.trim() != "#[cfg(test)]" {
            out.push((n + 1, line));
            continue;
        }
        let close = format!("{}}}", &line[..line.len() - line.trim_start().len()]);
        let first = lines.by_ref().map(|(_, l)| l).find(|l| !l.trim_start().starts_with("#["));
        if first.is_some_and(|l| l.ends_with('{')) {
            lines.by_ref().find(|(_, l)| *l == close);
        }
    }
    out
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap();
        if path.is_dir() {
            sources(&path, out);
        } else if name.ends_with(".rs") && !TEST_FILES.contains(&name) {
            out.push(path);
        }
    }
}

#[test]
fn physical_asks_nothing_of_the_systems_maths() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    CRATES.iter().for_each(|name| sources(&crates.join(name).join("src"), &mut files));
    let mut found = Vec::new();
    for file in &files {
        let text = std::fs::read_to_string(file).unwrap();
        for (n, line) in stepped(&text) {
            if let Some(what) = differs(line) {
                found.push(format!("{}:{n}: `{what}`: {}", file.display(), line.trim()));
            }
        }
    }
    found.sort();
    assert!(
        found.is_empty(),
        "these differ between systems (use `libm::`, `DQuat`, `rerbr_car_physics`' `turn`):\n{}",
        found.join("\n")
    );
}

#[test]
fn the_scan_finds_the_systems_maths_and_leaves_the_rest() {
    for line in
        ["let a = x.sin();", "v.map(f64::cos)", "a.powf(0.5)", "use glam::{Quat, Vec3};", "DQuat::from_euler(a)"]
    {
        assert!(differs(line).is_some(), "{line}");
    }
    for line in
        ["libm::sin(x)", "x.sqrt() * x.powi(2)", "DQuat::IDENTITY", "let sin = 1.0; // x.sin()", "curve.cosine()"]
    {
        assert_eq!(differs(line), None, "{line}");
    }
    let text = "a\n#[cfg(test)]\nmod probe;\nb\n#[cfg(test)]\nmod tests {\n    x.sin()\n}\nc\n";
    assert_eq!(stepped(text).iter().map(|(_, l)| *l).collect::<Vec<_>>(), ["a", "b", "c"]);
}
