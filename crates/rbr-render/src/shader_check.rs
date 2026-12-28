//! Every WGSL module the renderer builds, translated to SPIR-V the way wgpu's Vulkan backend does it (the user plays
//! on Linux/Vulkan; the renderer is mostly run on Metal): parsed, validated with the capabilities wgpu allows on a
//! device with no optional shader features, its overrides set per entry point, and written with the backend's SPIR-V
//! options (`wgpu-hal` `vulkan::adapter` and `vulkan::device::compile_stage`).

use naga::back::spv;
use naga::valid::{Capabilities, ValidationFlags, Validator};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// The capabilities `wgpu-core`'s `create_validator` gives a Vulkan device with every downlevel flag and none of the
/// optional shader features ([`crate::renderer::request_gpu`] asks for BC compression and timestamps only).
fn capabilities() -> Capabilities {
    Capabilities::MULTISAMPLED_SHADING | Capabilities::CUBE_ARRAY_TEXTURES | Capabilities::SHADER_FLOAT16_IN_FLOAT32
}

/// The backend's writer options on a Vulkan 1.3 device without robust buffer or image access (the bounds checks
/// written in), its SPIR-V capabilities the ones every device has plus the downlevel ones.
fn options() -> spv::Options<'static> {
    spv::Options {
        lang_version: (1, 6),
        flags: spv::WriterFlags::LABEL_VARYINGS | spv::WriterFlags::FORCE_POINT_SIZE,
        capabilities: Some(
            [
                spv::Capability::Shader,
                spv::Capability::Matrix,
                spv::Capability::Sampled1D,
                spv::Capability::Image1D,
                spv::Capability::ImageQuery,
                spv::Capability::DerivativeControl,
                spv::Capability::StorageImageExtendedFormats,
                spv::Capability::SampledCubeArray,
                spv::Capability::SampleRateShading,
            ]
            .into_iter()
            .collect(),
        ),
        bounds_check_policies: naga::proc::BoundsCheckPolicies {
            index: naga::proc::BoundsCheckPolicy::Restrict,
            buffer: naga::proc::BoundsCheckPolicy::Restrict,
            image_load: naga::proc::BoundsCheckPolicy::Restrict,
            binding_array: naga::proc::BoundsCheckPolicy::Unchecked,
        },
        zero_initialize_workgroup_memory: spv::ZeroInitializeWorkgroupMemoryMode::Polyfill,
        force_loop_bounding: true,
        ..Default::default()
    }
}

/// Checks that `source` builds for every entry point with each of `sets` (override name and value pairs), as pipelines
/// do.
pub(crate) fn check_builds(source: &str, sets: &[Vec<(&str, f64)>]) {
    let module = naga::front::wgsl::parse_str(source).unwrap_or_else(|e| panic!("parse: {}", e.emit_to_string(source)));
    let info = Validator::new(ValidationFlags::all(), capabilities())
        .validate(&module)
        .unwrap_or_else(|e| panic!("validate: {}", e.emit_to_string(source)));
    let options = options();
    let mut failures = Vec::new();
    for set in sets {
        let constants: naga::back::PipelineConstants = set.iter().map(|&(k, v)| (k.to_owned(), v)).collect();
        for entry in &module.entry_points {
            let at = format!("{} {set:?}", entry.name);
            let stage = Some((entry.stage, entry.name.as_str()));
            let (module, info) =
                match naga::back::pipeline_constants::process_overrides(&module, &info, stage, &constants) {
                    Ok(done) => done,
                    Err(e) => {
                        failures.push(format!("{at}: overrides: {e}"));
                        continue;
                    }
                };
            let pipeline = spv::PipelineOptions { shader_stage: entry.stage, entry_point: entry.name.clone() };
            if let Err(e) = spv::write_vec(&module, &info, &options, Some(&pipeline)) {
                failures.push(format!("{at}: spv: {e}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Every combination of `names` set to 0 or 1.
pub(crate) fn flags<'a>(names: &[&'a str]) -> Vec<Vec<(&'a str, f64)>> {
    (0..1u32 << names.len())
        .map(|bits| names.iter().enumerate().map(|(i, &n)| (n, f64::from(bits >> i & 1))).collect())
        .collect()
}

/// A test that the shader `$source` builds for Vulkan ([`check_builds`]) with its overrides' defaults, or with each of
/// `$sets`. It stands beside the constant or function that includes the shader's files.
macro_rules! wgsl_builds {
    ($test:ident, $source:expr) => {
        crate::shader_check::wgsl_builds!($test, $source, [Vec::new()]);
    };
    ($test:ident, $source:expr, $sets:expr) => {
        #[test]
        fn $test() {
            crate::shader_check::check_builds(&$source, &$sets);
        }
    };
}
pub(crate) use wgsl_builds;

// The viewer binary's shader: a binary cannot reach this module.
wgsl_builds!(the_edit_preview_shader_builds, include_str!("bin/viewer/edit/preview.wgsl"));

/// Every `.wgsl` file is in the source of a [`wgsl_builds`]: a call names, in its own file, the constant or function
/// that includes it (or one built of those).
#[test]
fn every_shader_file_is_checked() {
    fn files(dir: &Path, extension: &str) -> Vec<PathBuf> {
        let paths = std::fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().path());
        paths
            .flat_map(|path| if path.is_dir() { files(&path, extension) } else { vec![path] })
            .filter(|file| file.extension().is_some_and(|e| e == extension))
            .collect()
    }
    fn words(text: &str) -> impl Iterator<Item = &str> {
        text.split(|c: char| !c.is_alphanumeric() && c != '_')
    }
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut checked = HashSet::new();
    for file in files(&src, "rs") {
        let text = std::fs::read_to_string(&file).unwrap();
        // The texts that follow `start`, each up to `end`.
        let items = |start, end| text.split(start).skip(1).filter_map(move |item| item.split(end).next());
        let mut unread: Vec<&str> = items("const ", ";\n").chain(items("fn ", "\n}")).collect();
        let mut reached: Vec<&str> = items("wgsl_builds!(", ";\n").collect();
        while let Some(source) = reached.pop() {
            let includes = source.split("include_str!(\"").skip(1).filter_map(|rest| rest.split('"').next());
            checked.extend(includes.filter_map(|path| file.with_file_name(path).canonicalize().ok()));
            reached.extend(unread.extract_if(.., |item| words(source).any(|word| words(item).next() == Some(word))));
        }
    }
    let missing: Vec<_> =
        files(&src, "wgsl").into_iter().filter(|f| !checked.contains(&f.canonicalize().unwrap())).collect();
    assert!(missing.is_empty(), "no `wgsl_builds!` checks {missing:?}");
}

/// Checks a hand-mirrored Rust GPU struct against its WGSL twin: the size and each member's offset, by order (the
/// names differ). `offsets` are the Rust fields' `offset_of!`, in declaration order.
pub(crate) fn check_layout(source: &str, name: &str, size: usize, offsets: &[(&str, usize)]) {
    let module =
        naga::front::wgsl::parse_str(source).unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(source)));
    let found = module.types.iter().find_map(|(_, t)| match (&t.name, &t.inner) {
        (Some(n), naga::TypeInner::Struct { members, span }) if n == name => Some((members, *span as usize)),
        _ => None,
    });
    let (members, span) = found.unwrap_or_else(|| panic!("WGSL struct {name} not found"));
    assert_eq!(size, span, "{name}: Rust size {size}, WGSL size {span}");
    assert_eq!(offsets.len(), members.len(), "{name}: {} Rust fields, {} WGSL members", offsets.len(), members.len());
    for ((field, at), member) in offsets.iter().zip(members) {
        let wgsl = member.name.as_deref().unwrap_or("?");
        assert_eq!(
            *at as u32, member.offset,
            "{name}: Rust field {field} at {at}, WGSL member {wgsl} at {}",
            member.offset
        );
    }
}

/// A WGSL module's `const` of a literal value (a limit the Rust side copies).
pub(crate) fn wgsl_const(source: &str, name: &str) -> f64 {
    let module = naga::front::wgsl::parse_str(source).expect("parse");
    let (_, c) = module.constants.iter().find(|(_, c)| c.name.as_deref() == Some(name)).expect("const");
    match module.global_expressions[c.init] {
        naga::Expression::Literal(naga::Literal::U32(v)) => f64::from(v),
        naga::Expression::Literal(naga::Literal::F32(v)) => f64::from(v),
        ref other => panic!("{name} is not a literal: {other:?}"),
    }
}

/// A test that `$t`'s size and the offsets of its listed fields (in order, a nested field as `a.b`; those the WGSL
/// struct packs into one member, only the first) are those of the WGSL struct `$name` in `$source`.
macro_rules! wgsl_layout {
    ($test:ident, $source:expr, $name:literal, $t:ty { $($($field:ident).+),+ $(,)? }) => {
        #[test]
        fn $test() {
            crate::shader_check::check_layout(
                &$source,
                $name,
                std::mem::size_of::<$t>(),
                &[$((stringify!($($field).+), std::mem::offset_of!($t, $($field).+))),+],
            );
        }
    };
}
pub(crate) use wgsl_layout;
