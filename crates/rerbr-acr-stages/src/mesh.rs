//! A static mesh (`StaticMesh`): its levels of detail as triangles. The layout and its evidence: `notes/acr.md`,
//! "Static meshes".
use crate::level::after_props;
use crate::package::{Object, Package};
use rbr_formats::le::Reader;

/// The triangles of one of the mesh's materials.
#[derive(Clone, Copy, Debug)]
pub struct Section {
    /// The slot in [`StaticMesh::materials`].
    pub material: usize,
    pub first: usize,
    pub triangles: usize,
}

/// A level of detail, in the mesh's own axes (Unreal's, centimetres).
#[derive(Clone, Debug, Default)]
pub struct Level {
    pub sections: Vec<Section>,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// The first texture coordinates.
    pub uv: Vec<[f32; 2]>,
    /// The second, empty where the mesh has none.
    pub uv2: Vec<[f32; 2]>,
    /// Empty where the mesh has none.
    pub colours: Vec<[u8; 4]>,
    pub indices: Vec<u32>,
}

impl Level {
    /// The section's indices.
    pub fn triangles(&self, section: &Section) -> &[u32] {
        &self.indices[section.first..section.first + 3 * section.triangles]
    }
}

pub struct StaticMesh {
    /// The finest first.
    pub levels: Vec<Level>,
    pub materials: Vec<Option<Object>>,
    pub sizes: Sizes,
}

/// When the game changes a mesh's level: each is shown once the mesh's sphere looks smaller than its size, 1 filling
/// the picture's height. A level of size 0 it never shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sizes {
    pub sizes: Vec<f32>,
    /// The sphere's radius, metres; 0 where the sizes are not known.
    pub radius: f64,
}

/// Half the angle the game's sizes are taken at, as its tangent: its shaders' own reference is 54 degrees.
const HALF_VIEW: f64 = 0.51;

impl Sizes {
    /// The distance from which level `to` is shown after level `from`, metres; where the game never shows `to`, that of
    /// the last level it does show between them. `None` where there is none or it is not known.
    pub fn change(&self, from: usize, to: usize) -> Option<f64> {
        let between = self.sizes.get(from + 1..=to)?;
        let size = between.iter().rev().find(|s| **s > 0.)?;
        (self.radius > 0.).then(|| self.radius / (f64::from(*size) * HALF_VIEW))
    }

    /// They lie behind the render data and before the list of `materials`, which ends the object. `kept`: whether the
    /// files hold each level.
    fn read(data: &[u8], materials: usize, kept: &[bool]) -> Option<Sizes> {
        const LEVELS: usize = 8;
        let list = data.len().checked_sub(40 * materials + 4)?;
        let word = |at: usize| Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?));
        let first = list.checked_sub(6 + 8 * LEVELS)?;
        let marked = (0..LEVELS).all(|i| word(first + 8 * i) == Some(1));
        if word(list)? as usize != materials || !marked {
            return None;
        }
        let sizes = (0..LEVELS).map(|i| Some(f32::from_bits(word(first + 8 * i + 4)?))).collect::<Option<Vec<_>>>()?;
        // The bounds' last number and a mark.
        let radius = f64::from_le_bytes(data.get(first.checked_sub(9)?..first - 1)?.try_into().ok()?);
        let sizes = sizes.into_iter().zip(kept).filter(|(_, kept)| **kept).map(|(s, _)| s).collect();
        (radius.is_finite() && radius > 0.).then_some(Sizes { sizes, radius: radius / 100. })
    }
}

/// The marks of data left out, an object's own and its class's.
struct Stripped {
    server: bool,
    class: u8,
}

fn stripped(r: &mut Reader<String>) -> Result<Stripped, String> {
    let [common, class] = r.array()?;
    Ok(Stripped { server: common & 2 != 0, class })
}

/// An array stored as its element size, its count and its bytes.
fn block<'a>(r: &mut Reader<'a, String>) -> Result<(usize, &'a [u8]), String> {
    let [size, count] = r.words::<2>()?.map(|v| v as usize);
    r.require(count, size)?;
    Ok((size, r.take(size * count)?))
}

fn index_buffer(r: &mut Reader<String>) -> Result<Vec<u32>, String> {
    let wide = r.u32()? != 0;
    let (_, bytes) = block(r)?;
    // Whether the game widens it when it loads.
    r.u32()?;
    Ok(if wide {
        crate::props::words(bytes).collect()
    } else {
        bytes.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]]).into()).collect()
    })
}

fn half(bits: u16) -> f32 {
    let (sign, exponent, mantissa) = (bits >> 15, i32::from(bits >> 10 & 31), f32::from(bits & 1023) / 1024.);
    let size = match exponent {
        0 => mantissa * 2f32.powi(-14),
        // Infinity and what is no number: nothing a texture coordinate should be.
        31 => 0.,
        e => (1. + mantissa) * 2f32.powi(e - 15),
    };
    if sign == 1 {
        -size
    } else {
        size
    }
}

/// The normal of a vertex: the second of its two packed vectors.
fn normal(tangents: &[u8]) -> [f32; 3] {
    let at = tangents.len() / 2;
    if tangents.len() == 16 {
        std::array::from_fn(|k| {
            f32::from(i16::from_le_bytes([tangents[at + 2 * k], tangents[at + 2 * k + 1]])) / 32767.
        })
    } else {
        std::array::from_fn(|k| f32::from(tangents[at + k] as i8) / 127.)
    }
}

/// The vertex and index buffers of a level.
fn buffers(r: &mut Reader<String>, sections: Vec<Section>, whole: bool) -> Result<Level, String> {
    let flags = stripped(r)?;
    let mut level = Level { sections, ..Level::default() };
    r.words::<2>()?;
    let (size, positions) = block(r)?;
    if size != 12 {
        return Err(format!("positions of {size} bytes"));
    }
    level.positions = positions
        .chunks_exact(12)
        .map(|b| std::array::from_fn(|k| f32::from_le_bytes(std::array::from_fn(|i| b[4 * k + i]))))
        .collect();
    let vertices = level.positions.len();
    if !stripped(r)?.server {
        let [sets, _, fine_uv, _] = r.words::<4>()?;
        let (size, tangents) = block(r)?;
        if !matches!(size, 8 | 16) || sets == 0 {
            return Err(format!("normals of {size} bytes and {sets} sets of texture coordinates"));
        }
        level.normals = tangents.chunks_exact(size).map(normal).collect();
        let (_, uv) = block(r)?;
        let number = if fine_uv != 0 { 4 } else { 2 };
        // Sets are vertex by vertex; an odd number of them is padded at the end.
        let set = |n: usize| {
            let of = uv.chunks_exact(2 * number * sets as usize).take(vertices).map(|b| &b[2 * number * n..]);
            of.map(|b| {
                std::array::from_fn(|k| match number {
                    4 => f32::from_le_bytes(std::array::from_fn(|i| b[4 * k + i])),
                    _ => half(u16::from_le_bytes([b[2 * k], b[2 * k + 1]])),
                })
            })
            .collect()
        };
        level.uv = set(0);
        if sets > 1 {
            level.uv2 = set(1);
        }
    }
    if !stripped(r)?.server {
        let [_, count] = r.words::<2>()?;
        if count > 0 {
            level.colours = block(r)?.1.chunks_exact(4).map(|c| [c[2], c[1], c[0], c[3]]).collect();
        }
    }
    level.indices = index_buffer(r)?;
    let in_range = |s: &Section| {
        let end = s.triangles.checked_mul(3).and_then(|n| n.checked_add(s.first));
        end.is_some_and(|end| end <= level.indices.len())
    };
    if !level.sections.iter().all(in_range) || level.indices.iter().any(|i| *i as usize >= vertices) {
        return Err("triangles outside the mesh".into());
    }
    if !whole {
        return Ok(level);
    }
    // What the next level lies behind: the other index buffers, ray tracing's copy and the samplers.
    const REVERSED: u8 = 4;
    const RAY_TRACING: u8 = 8;
    let reversed = flags.class & REVERSED == 0;
    for _ in 0..if reversed { 3 } else { 1 } {
        index_buffer(r)?;
    }
    if flags.class & RAY_TRACING == 0 {
        r.words::<6>()?;
        block(r)?;
    }
    for _ in 0..=level.sections.len() {
        for _ in 0..2 {
            let count = r.u32()? as usize;
            r.require(count, 4)?;
            r.take(4 * count)?;
        }
        r.u32()?;
    }
    Ok(level)
}

/// One level of detail; `None` where the game's files leave it out.
fn level(package: &Package, r: &mut Reader<String>) -> Result<Option<Level>, String> {
    let flags = stripped(r)?;
    let count = r.u32()? as usize;
    r.require(count, 40)?;
    let sections = (0..count)
        .map(|_| {
            let [material, first, triangles, ..] = r.words::<10>()?.map(|v| v as usize);
            Ok(Section { material, first, triangles })
        })
        .collect::<Result<_, String>>()?;
    // The source's bounds (seven doubles) and the level's deviation from it.
    r.take(60)?;
    let [left_out, inline] = r.words::<2>()?;
    if flags.server || left_out != 0 {
        return Ok(None);
    }
    r.u32()?;
    let level = if inline != 0 {
        Some(buffers(r, sections, true)?)
    } else {
        let bytes = package.bulk(r)?;
        // The buffers' counts and strides, which they state themselves.
        r.take(104)?;
        match bytes {
            Some(bytes) if !bytes.is_empty() => Some(buffers(&mut Reader::new(&bytes), sections, false)?),
            _ => None,
        }
    };
    r.words::<3>()?;
    Ok(level)
}

/// The static mesh of the package.
pub fn read(package: &Package) -> Result<StaticMesh, String> {
    let at = package.first("StaticMesh").ok_or_else(|| format!("{}: no static mesh in it", package.path))?;
    let data = package.data(at)?;
    let (props, end) = package.props(at, &data)?;
    let materials: Vec<_> = props
        .items("StaticMaterials")
        .iter()
        .map(|m| m.structure().and_then(|m| m.object("MaterialInterface")).cloned())
        .collect();
    let levels = render_data(package, &data, end).map_err(|e| format!("{}: {e}", package.path))?;
    let kept: Vec<bool> = levels.iter().map(Option::is_some).collect();
    let sizes = Sizes::read(&data, materials.len(), &kept).unwrap_or_default();
    Ok(StaticMesh { levels: levels.into_iter().flatten().collect(), materials, sizes })
}

fn render_data(package: &Package, data: &[u8], end: usize) -> Result<Vec<Option<Level>>, String> {
    let mut r = after_props(data, end)?;
    stripped(&mut r)?;
    if r.u32()? == 0 {
        return Err("a mesh without its cooked data".into());
    }
    // The body, the navigation's collision and the lighting's id.
    r.take(24)?;
    let sockets = r.u32()? as usize;
    r.require(sockets, 4)?;
    r.take(4 * sockets)?;
    let count = r.u32()? as usize;
    r.require(count, 2)?;
    (0..count).map(|_| level(package, &mut r)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_the_game_never_shows_takes_the_place_of_the_picture_before_it() {
        // A pine: the model, the model fading, its turning picture, and the card.
        let pine = Sizes { sizes: vec![0.79, 0.4, 0.24, 0.], radius: 6. };
        let picture = pine.change(0, 2).unwrap();
        assert!((picture - 49.).abs() < 1., "{picture}");
        assert_eq!(pine.change(0, 3), Some(picture));
        assert_eq!(pine.change(2, 3), None);
    }

    #[test]
    fn a_damaged_mesh_is_an_error() {
        use crate::testing::{package, words, Install, Object, PLAIN};
        let floats = |v: &[f32]| v.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
        let indices = |v: &[u16]| {
            let bytes = v.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
            [words(&[0, 1, 2 * v.len() as u32]), bytes, words(&[0])].concat()
        };
        // One triangle: its section, its buffers in the object itself, and no other buffers behind them.
        let own = [
            vec![0; 2],
            words(&[1]),
            vec![0; 24],
            words(&[0, 1]),
            vec![0; 2],
            words(&[1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0]),
            vec![0; 60],
            words(&[0, 1, 0]),
            vec![0, 4 | 8],
            words(&[0, 0, 12, 3]),
            floats(&[0., 0., 0., 100., 0., 0., 0., 100., 0.]),
            vec![0; 2],
            words(&[1, 0, 1, 0, 8, 3]),
            [0u8, 0, 0, 0, 0, 0, 127, 0].repeat(3),
            words(&[8, 3]),
            floats(&[0., 0., 1., 0., 0., 1.]),
            vec![0; 2],
            words(&[0, 0]),
            indices(&[0, 1, 2]),
            indices(&[]),
            words(&[0; 6]),
            words(&[0; 3]),
        ];
        let data = [PLAIN.to_vec(), own.concat()].concat();
        let file = package(&[Object { class: "StaticMesh", outer: None, data: data.clone() }], &[]);
        let install = Install::new("mesh");
        install.add("pakchunk0", &[("acr/Content/M.uasset", &file)]);
        let content = install.open();
        let package = Package::open(&content, "/Game/M").unwrap();
        let mesh = read(&package).unwrap();
        let level = &mesh.levels[0];
        assert_eq!((level.triangles(&level.sections[0]), level.normals[2]), (&[0, 1, 2][..], [0., 0., 1.]));
        assert_eq!(level.uv, [[0., 0.], [1., 0.], [0., 1.]]);
        rbr_formats::damage::never_panics(&data, &[0, 0x7f, 0xff], |b| drop(render_data(&package, b, 2)));
    }
}
