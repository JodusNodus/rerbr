//! The car's tyres as we make them (ours): the fitted tyre's kind picks the model's wheel set (its tarmac, gravel or
//! snow rims), the rubber the model holds there is cut out ([`shell`]) and a tyre of the same size takes its place
//! ([`mesh`]): a lathed carcass on the model's beads ([`section`]) with the kind's tread as raised blocks and ribs
//! ([`tread`]), drawn with a sidewall and a tread map made for the kind ([`maps`]).
//!
//! The models' own tyres are 100 to 2000 triangles of rubber on most cars, with the tread only in the diffuse
//! texture and no normal map, and they cannot follow the fitted tyre (`notes/renderer.md` "Tyres").

use std::ops::Range;

use super::files::Textures;
use super::shading::{draw_state, shade_for, List, Order, Pass};
use crate::damage::MeshDamage;
use crate::stage::{Bounds, Draw, FaceRole, Layer, Lod, Mesh, Shade, Vertex};
use glam::{Mat3, Mat4, Vec3};
use rbr_formats::ini::Section;

pub mod letters;
pub mod maps;
pub mod mesh;
pub mod section;
pub mod shell;
pub mod tread;

/// The game's tyres (`TyreType04`, `rbr_gameplay::weather::tyre_kind`): 0 to 2 the tarmac tyres for a dry, damp and
/// wet road, 3 to 5 the gravel ones, 6 the snow tyre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    TarmacDry,
    TarmacDamp,
    TarmacWet,
    GravelDry,
    GravelDamp,
    GravelWet,
    Snow,
}

impl Kind {
    pub const ALL: [Kind; 7] = [
        Kind::TarmacDry,
        Kind::TarmacDamp,
        Kind::TarmacWet,
        Kind::GravelDry,
        Kind::GravelDamp,
        Kind::GravelWet,
        Kind::Snow,
    ];

    /// The kind of the game's tyre `id`.
    pub fn of_id(id: u32) -> Option<Kind> {
        Kind::ALL.get(id as usize).copied()
    }

    /// The game's tyre id.
    pub fn id(self) -> u32 {
        self as u32
    }

    /// The model's wheel set the tyre is fitted on (`e_wheel_<class>_<side>`).
    pub fn class(self) -> &'static str {
        match self {
            Kind::TarmacDry | Kind::TarmacDamp | Kind::TarmacWet => "tarmac",
            Kind::GravelDry | Kind::GravelDamp | Kind::GravelWet => "gravel",
            Kind::Snow => "snow",
        }
    }

    /// The words on the tyre's wall, and its name in reports.
    pub fn name(self) -> &'static str {
        match self {
            Kind::TarmacDry => "TARMAC DRY",
            Kind::TarmacDamp => "TARMAC DAMP",
            Kind::TarmacWet => "TARMAC WET",
            Kind::GravelDry => "GRAVEL DRY",
            Kind::GravelDamp => "GRAVEL DAMP",
            Kind::GravelWet => "GRAVEL WET",
            Kind::Snow => "SNOW",
        }
    }
}

/// The tyres a car is loaded with: the fitted kind, and whether its rubber is ours or the model's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fitted {
    pub kind: Kind,
    /// Ours: the model's rubber cut out and a made tyre in its place, where the model's wheel lets it be cut.
    pub ours: bool,
}

/// One vertex of a made tyre, in the car's model space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TyreVertex {
    pub position: Vec3,
    pub normal: Vec3,
    pub uv: [f32; 2],
    /// How open the vertex is, 0 to 1: the grooves' floors and the blocks' feet are darker.
    pub open: f32,
}

/// A made tyre: its wall's triangles (drawn with the wall's maps) and its tread's (with the tread's).
#[derive(Debug, Clone, PartialEq)]
pub struct TyreMesh {
    pub vertices: Vec<TyreVertex>,
    pub indices: Vec<u32>,
    pub wall: Range<usize>,
    pub tread: Range<usize>,
}

/// The shader class a made tyre is lit as (the car's settings' constants for it), and its name among the car's
/// shaders.
const CLASS: &str = "CarTire";
const MATERIAL: &str = "tyre (ours)";

/// How a made tyre is lit: by the car's `settings` as its tyre class (`fallback` the class of the wheel it replaces
/// the rubber of, for a car whose settings have no tyre class), spattered and dusted as the wheels are
/// (`FaceRole::Wheel`).
pub(super) fn shade(settings: &[Section], fallback: &str) -> Option<Shade> {
    shade_for(settings, CLASS)
        .or_else(|| shade_for(settings, fallback))
        .map(|shade| Shade { role: FaceRole::Wheel, ..shade })
}

/// The made tyre of `kind` on wheel `wheel`'s `fit` as a car mesh at `placement`: its wall and its tread each a draw
/// with the kind's maps (made once a car, in `textures`), lit by `shade` ([`shade`]), in the wheels' list.
pub(super) fn drawn(
    kind: Kind,
    wheel: usize,
    fit: &shell::Fit,
    placement: Mat4,
    shade: Option<Shade>,
    textures: &mut Textures,
    ranks: &mut Vec<(String, String)>,
) -> (Order, Mesh, MeshDamage) {
    let design = tread::tread(kind);
    let made = mesh::build(fit, &design);
    // A part's colour and normal map, both drawn the first time one is asked for.
    let mut maps_of = |part: &str, make: &dyn Fn() -> [maps::Map; 2]| {
        let made = std::cell::OnceCell::new();
        [0, 1].map(|which| {
            let name = format!("tyre {part} {} {} (ours)", kind.name(), ["colour", "normal"][which]);
            textures.generated(&name, || made.get_or_init(make)[which].dds())
        })
    };
    let wall = maps_of("wall", &|| maps::wall(kind));
    let tread = maps_of("tread", &|| maps::tread(&design));
    let rank = ranks.iter().position(|(class, material)| class == CLASS && material == MATERIAL).unwrap_or_else(|| {
        ranks.push((CLASS.to_owned(), MATERIAL.to_owned()));
        ranks.len() - 1
    });
    let normals = Mat3::from_mat4(placement).inverse().transpose();
    let vertices: Vec<Vertex> = made
        .vertices
        .iter()
        .map(|v| {
            let open = (255.0 * v.open).round() as u8;
            Vertex {
                position: placement.transform_point3(v.position).to_array(),
                normal: (normals * v.normal).normalize_or_zero().to_array(),
                color: [open, open, open, 0],
                uv0: v.uv,
                uv1: v.uv,
                uv2: [0.0; 2],
                specular: [0.0; 3],
                occlusion: 0.0,
                sky_dir: 0,
                bounce: [0; 2],
                wet: 0.0,
                edge: 0.0,
            }
        })
        .collect();
    let (low, high) = vertices.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(low, high), v| {
        let p = Vec3::from(v.position);
        (low.min(p), high.max(p))
    });
    let draw = |indices: Range<usize>, [colour, normal]: [crate::stage::TextureRef; 2]| Draw {
        indices,
        state: draw_state(Some(colour), None, Some(normal), Pass::Opaque, shade),
        lod: Lod::Always,
    };
    let mesh = Mesh {
        layer: Layer::Solid,
        bounds: Some(Bounds { center: (low + high) / 2.0, half_extent: (high - low) / 2.0 }),
        cell: None,
        vertices,
        indices: made.indices,
        draws: vec![draw(made.wall, wall), draw(made.tread, tread)],
        sun_cascades: true,
    };
    ((List::Wheels, rank), mesh, MeshDamage { wheel: Some(wheel), ..MeshDamage::default() })
}
