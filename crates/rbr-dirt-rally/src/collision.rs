//! A route's collision: the quadtree cells (`.vcqtc`) of its `track.jpk`, their triangles and surface codes. A cell,
//! little endian: its box (`f32` min and max, x y z), the triangle and vertex counts (stored negative), the code count
//! (8), the offsets of its vertices, its quadtree nodes, its triangles and their references, then the codes (four
//! characters each, `DRT+`). A vertex is 8 bytes, big endian: x in 24 bits, y in 16, z in 24, over the box. A
//! triangle is 4 bytes: its first vertex in 10 bits, a sheet (3 bits, unused here) and the code's slot (3 bits), then
//! the second and third vertex as offsets from the first. Layout as Ego Engine Modding's `Formats/TrackQuadTree` reads
//! DiRT Showdown's (cited in `notes/references/README.md`); on the install, every cell's triangles decode within its
//! vertices and the gate centres lie on them.
//!
//! DiRT Rally 2.0 keeps the header, the codes (`GHD+`), the triangle record and its slot, and the counts (positive
//! now), but a `VCQT` block (version 1, the box as origin and size) sits at 96 and the vertices start at 144: 16 bytes
//! each, little endian `f32` x and z as fractions of the box, `f32` y absolute, a pad word. The cell says which it is
//! (`VCQT` at 96); in all 172 routes every cell's triangles decode within its vertices, and all 111,689 gates lie on them
//! within 0.5 m. Positions are in DiRT Rally's frame.
use rbr_formats::le;

use crate::install::Route;

/// One collision triangle with its surface code (`GHD+`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Face {
    pub pos: [[f32; 3]; 3],
    pub code: [u8; 4],
}

impl Face {
    pub fn code(&self) -> String {
        String::from_utf8_lossy(&self.code).into_owned()
    }
}

fn u32_at(b: &[u8], at: usize) -> Result<u32, String> {
    Ok(le::u32_at(b, at).ok_or("cell truncated")?)
}

fn f32_at(b: &[u8], at: usize) -> Result<f32, String> {
    u32_at(b, at).map(f32::from_bits)
}

/// A DiRT Rally 2.0 cell: a `VCQT` block (version 1) follows the codes, at 96, and the vertices start after it.
fn is_dr2(b: &[u8]) -> bool {
    b.get(96..100) == Some(b"VCQT")
}

/// The triangles of one cell (DiRT Rally's, or DiRT Rally 2.0's, told from the cell itself).
pub fn cell(b: &[u8]) -> Result<Vec<Face>, String> {
    let min: [f32; 3] = [f32_at(b, 0)?, f32_at(b, 4)?, f32_at(b, 8)?];
    let max: [f32; 3] = [f32_at(b, 12)?, f32_at(b, 16)?, f32_at(b, 20)?];
    let triangles = (u32_at(b, 24)? as i32).unsigned_abs() as usize;
    let vertices = (u32_at(b, 28)? as i32).unsigned_abs() as usize;
    let codes = u32_at(b, 32)? as usize;
    let (vertex_at, triangle_at) = (u32_at(b, 36)? as usize, u32_at(b, 44)? as usize);
    let code: Vec<[u8; 4]> = (0..codes.min(8))
        .map(|i| b.get(52 + 4 * i..56 + 4 * i).map(|c| [c[0], c[1], c[2], c[3]]).ok_or("cell codes truncated"))
        .collect::<Result<_, _>>()?;
    let points = if is_dr2(b) {
        // DiRT Rally 2.0: 16 bytes, x and z as `f32` fractions of the box, y absolute, a pad word.
        let raw = b.get(vertex_at..vertex_at + 16 * vertices).ok_or("cell vertices truncated")?;
        raw.chunks_exact(16)
            .map(|v| {
                let f = |k: usize| f32::from_le_bytes([v[k], v[k + 1], v[k + 2], v[k + 3]]);
                [min[0] + (max[0] - min[0]) * f(0), f(4), min[2] + (max[2] - min[2]) * f(8)]
            })
            .collect()
    } else {
        let raw = b.get(vertex_at..vertex_at + 8 * vertices).ok_or("cell vertices truncated")?;
        let scale = [16_777_216., 65_536., 16_777_216.];
        raw.chunks_exact(8)
            .map(|v| {
                let q = [
                    u32::from_be_bytes([0, v[0], v[1], v[2]]),
                    u32::from(u16::from_be_bytes([v[3], v[4]])),
                    u32::from_be_bytes([0, v[5], v[6], v[7]]),
                ];
                std::array::from_fn(|k| min[k] + (max[k] - min[k]) * (q[k] as f32 / scale[k]))
            })
            .collect::<Vec<[f32; 3]>>()
    };
    let faces = b.get(triangle_at..triangle_at + 4 * triangles).ok_or("cell triangles truncated")?;
    faces
        .chunks_exact(4)
        .map(|t| {
            let first = (usize::from(t[0]) << 2) | usize::from(t[1] >> 6);
            let corners = [first, first + usize::from(t[2]), first + usize::from(t[3])];
            let slot = usize::from(t[1] & 7);
            let pos = corners.map(|i| points.get(i).copied());
            match (pos, code.get(slot)) {
                ([Some(a), Some(b), Some(c)], Some(code)) => Ok(Face { pos: [a, b, c], code: *code }),
                _ => Err(format!("cell triangle {corners:?} slot {slot} past its {} vertices", points.len())),
            }
        })
        .collect()
}

/// Every collision triangle of the route, once. A triangle crossing cells is stored in each, quantised over each
/// box (up to 21 copies, a millimetre apart); copies with the same corners to the centimetre are dropped, as a node of
/// nothing but copies has no halves to split into (`rbr_btb::col`).
pub fn read(route: &Route) -> Result<Vec<Face>, String> {
    let bytes = route.read("track.jpk")?;
    let mut faces = Vec::new();
    for entry in crate::jpak::entries(&bytes).map_err(|e| format!("{}: track.jpk: {e}", route.id()))? {
        if entry.name.ends_with(".vcqtc") {
            faces.extend(cell(&bytes[entry.data.clone()]).map_err(|e| format!("{}: {}: {e}", route.id(), entry.name))?);
        }
    }
    let mut seen = std::collections::HashSet::new();
    faces.retain(|f| {
        let mut key = f.pos.map(|p| p.map(|v| (f64::from(v) * 100.).round() as i64));
        key.sort_unstable();
        seen.insert(key)
    });
    Ok(faces)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cell over the box (0,0,0)..(16,1,16) with three vertices and one triangle of slot 1.
    fn synthetic() -> Vec<u8> {
        let mut b = Vec::new();
        for f in [0f32, 0., 0., 16., 1., 16.] {
            b.extend(f.to_le_bytes());
        }
        let (vertex_at, triangle_at) = (84u32, 84 + 24);
        for w in [-1i32 as u32, -3i32 as u32, 8, vertex_at, triangle_at, triangle_at, triangle_at + 4] {
            b.extend(w.to_le_bytes());
        }
        for code in ["GHD+", "SWC+", "DEFA", "DEFA", "DEFA", "DEFA", "DEFA", "DEFA"] {
            b.extend(code.as_bytes());
        }
        // x 0, 8, 0 m (2^23 = half the box); y half; z 0, 0, 4 m.
        for (x, z) in [(0u32, 0u32), (1 << 23, 0), (0, 1 << 22)] {
            b.extend(&x.to_be_bytes()[1..]);
            b.extend(0x8000u16.to_be_bytes());
            b.extend(&z.to_be_bytes()[1..]);
        }
        b.extend([0, 1, 1, 2]);
        b
    }

    /// The same cell in DiRT Rally 2.0's frame: a `VCQT` block at 96, 16-byte vertices of `f32` fractions at 144.
    fn synthetic_2() -> Vec<u8> {
        let mut b = synthetic()[..84].to_vec();
        b[24..28].copy_from_slice(&1u32.to_le_bytes());
        b[28..32].copy_from_slice(&3u32.to_le_bytes());
        b[36..40].copy_from_slice(&144u32.to_le_bytes());
        b[44..48].copy_from_slice(&(144u32 + 48).to_le_bytes());
        b[48..52].copy_from_slice(&(144u32 + 52).to_le_bytes());
        b.resize(96, 0);
        b.extend(b"VCQT");
        b.extend(1u32.to_le_bytes());
        b.resize(144, 0);
        for (x, y, z) in [(0f32, 0.5f32, 0f32), (0.5, 0.5, 0.), (0., 0.5, 0.25)] {
            for f in [x, y, z, 0.] {
                b.extend(f.to_le_bytes());
            }
        }
        b.extend([0, 1, 1, 2]);
        b
    }

    #[test]
    fn dr2_cells_hold_16_byte_vertices_with_y_absolute() {
        let faces = cell(&synthetic_2()).unwrap();
        assert_eq!(faces, [Face { pos: [[0., 0.5, 0.], [8., 0.5, 0.], [0., 0.5, 4.]], code: *b"SWC+" }]);
        let mut bad = synthetic_2();
        *bad.last_mut().unwrap() = 9;
        assert!(cell(&bad).is_err());
        assert!(cell(&synthetic_2()[..150]).is_err());
    }

    #[test]
    fn vertices_are_quantised_over_the_box_and_triangles_name_their_slot() {
        let faces = cell(&synthetic()).unwrap();
        assert_eq!(faces, [Face { pos: [[0., 0.5, 0.], [8., 0.5, 0.], [0., 0.5, 4.]], code: *b"SWC+" }]);
        let mut bad = synthetic();
        *bad.last_mut().unwrap() = 9;
        assert!(cell(&bad).is_err());
    }

    #[test]
    fn damaged_cells_never_panic() {
        for file in [synthetic(), synthetic_2()] {
            rbr_formats::damage::never_panics(&file, &[0, 0x7f, 0xff], |b| drop(cell(b)));
        }
    }

    /// Over the install (`RBR_DIRT_RALLY`, the game folder): every route's cells decode, and each gate centre of
    /// ghymno_rally_01 route_0 (710,212 triangles of the 815,180 stored) lies on a collision triangle within 0.5 m of
    /// its height, which faces up.
    #[test]
    fn the_install_collision_lies_under_the_gates() {
        let Some(game) = std::env::var_os("RBR_DIRT_RALLY") else { return };
        let install = crate::install::Install::at(std::path::Path::new(&game)).unwrap();
        let mut total = 0;
        for route in install.routes().iter().filter(|r| r.has("track.jpk")) {
            total += read(route).unwrap_or_else(|e| panic!("{e}")).len();
        }
        assert!(total > 10_000_000, "{total} triangles");
        let route = install.route("greece/ghymno_rally_01/route_0").unwrap();
        let faces = read(&route).unwrap();
        assert_eq!(faces.len(), 710_212);
        gates_on_collision(&route, &faces);
    }

    /// Over DiRT Rally 2.0's install (`RBR_DIRT_RALLY_2`): the first route of every area decodes, and its gates lie on
    /// the collision (greece_rally_01 route_0: 760,321 triangles, all 839 gates).
    #[test]
    fn the_install_2_collision_lies_under_the_gates() {
        let Some(game) = std::env::var_os("RBR_DIRT_RALLY_2") else { return };
        let install = crate::install::Install::at(std::path::Path::new(&game)).unwrap();
        let mut checked = 0;
        for route in install.routes().iter().filter(|r| r.index == 0 && r.has("track.jpk")) {
            let faces = read(route).unwrap_or_else(|e| panic!("{e}"));
            assert!(faces.len() > 10_000, "{}: {} triangles", route.id(), faces.len());
            if route.id() == "greece/greece_rally_01/route_0" {
                assert_eq!(faces.len(), 760_321);
            }
            if route.is_rally() {
                gates_on_collision(route, &faces);
            }
            checked += 1;
        }
        assert!(checked > 0);
    }

    fn gates_on_collision(route: &Route, faces: &[Face]) {
        let course = crate::route::course(route).unwrap();
        let (mut on, mut up) = (0, 0);
        for gate in &course.gates {
            let [x, y, z] = gate.crossing;
            let hit = faces.iter().find_map(|f| height(f, x, z).filter(|h| (h - y).abs() < 0.5).map(|_| f));
            if let Some(f) = hit {
                on += 1;
                up += usize::from(normal_y(f) > 0.);
            }
        }
        assert_eq!(on, course.gates.len(), "{}", route.id());
        eprintln!("{}: {up}/{on} road triangles face +y in the file's order", route.id());
    }

    fn height(f: &Face, x: f32, z: f32) -> Option<f32> {
        let [a, b, c] = f.pos;
        let d = (b[2] - c[2]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[2] - c[2]);
        if d.abs() < 1e-9 {
            return None;
        }
        let l0 = ((b[2] - c[2]) * (x - c[0]) + (c[0] - b[0]) * (z - c[2])) / d;
        let l1 = ((c[2] - a[2]) * (x - c[0]) + (a[0] - c[0]) * (z - c[2])) / d;
        let l2 = 1. - l0 - l1;
        (l0 >= -1e-6 && l1 >= -1e-6 && l2 >= -1e-6).then(|| l0 * a[1] + l1 * b[1] + l2 * c[1])
    }

    fn normal_y(f: &Face) -> f32 {
        let [a, b, c] = f.pos;
        (b[2] - a[2]) * (c[0] - a[0]) - (b[0] - a[0]) * (c[2] - a[2])
    }
}
