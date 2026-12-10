//! `route_N/trees.bin`: the trees and bushes a route places. Little endian.
//!
//! ```text
//! 0x00  u32 0, u32 12, u32 1
//! 0x0c  f32 x6        world box: min x y z, max x y z
//! 0x24  u32 types, u32 sum of the types' counts, u32 0
//! 0x30  u32 type table (0x40), u32 types, u32 item table, u32 items (the table's own count: Finland's has 3 fewer
//!       than the types' counts sum to)
//! type  u32 name offset, u32 index, f32 x6 local box of the type's mesh, u32 0, u32 items of this type   (40 bytes)
//! item  u32 type, u32 running index, f32 x9 the 3x3 (rows are the axes, scale included), f32 x3 position,
//!       f32 NaN, f32 1, u32 0, u32 0, u32 tag, u32 -1                                                       (80 bytes)
//! name  NUL terminated, a `trees.pssg` root's id without its ` Root` (`gre_olive_tree_01_b`)
//! ```
//!
//! DiRT Rally 2.0 (version 16 in place of 12): a 72 byte header (`u32 0, u32 16, u32 0, u32 1`, the world's box as two
//! `vec4` (w 1), `u32 items, u32 0, u32 339 (unread), u32 72` the item table, `u32 0, u32 items`) and items of 96 bytes,
//! each `u32 reference_id, u32 index`, the same 3x3 and position at +8, the rest as before and 20 more zero or hash
//! bytes. No type table and no names: the area's `trees_references.xml` maps a `reference_id` to the `filename` (a
//! `trees.pssg` root's id, as in DR1) and the type's box (`bounds_min`, `bounds_max`). Checked on every `trees.bin` of
//! the 40 areas (file size is exactly the table plus 96 per item, every reference resolves).
//!
//! The item's matrix places the type's mesh (its own space, y up) in the world's frame like an `objects.ens`
//! transform. Layout read off Greece route_0 (120 types, 13394 items) and checked by the install tests: the counts, the
//! boxes and the placements on the terrain.
use crate::objects::Mat;

#[derive(Debug, Clone, PartialEq)]
pub struct Type {
    pub name: String,
    /// The mesh's box in its own space, `[min x, y, z, max x, y, z]`.
    pub bounds: [f32; 6],
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub kind: usize,
    pub matrix: Mat,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Trees {
    /// The world's box, `[min x, y, z, max x, y, z]`.
    pub bounds: [f32; 6],
    pub types: Vec<Type>,
    pub items: Vec<Item>,
}

const TYPE_SIZE: usize = 40;
const ITEM_SIZE: usize = 80;
const ITEM_SIZE_V16: usize = 96;

/// The `(reference_id, filename, bounds)` of a DR2 `trees_references.xml` text, in file order.
fn references(text: &str) -> Vec<(u32, String, [f32; 6])> {
    let attr = |tag: &str, name: &str| {
        let pattern = format!(" {name}=\"");
        let at = tag.find(&pattern)? + pattern.len();
        tag[at..].split('"').next().map(str::to_owned)
    };
    let floats = |v: Option<String>| -> Vec<f32> {
        v.map(|v| v.split_whitespace().filter_map(|f| f.parse().ok()).collect()).unwrap_or_default()
    };
    text.split("<instanceref ")
        .skip(1)
        .filter_map(|tag| {
            let tag = format!(" {}", tag.split('>').next()?);
            let tag = tag.as_str();
            let (lo, hi) = (floats(attr(tag, "bounds_min")), floats(attr(tag, "bounds_max")));
            let mut bounds = [0.; 6];
            if lo.len() == 3 && hi.len() == 3 {
                bounds = [lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]];
            }
            Some((attr(tag, "reference_id")?.parse().ok()?, attr(tag, "filename")?, bounds))
        })
        .collect()
}

/// A `trees.bin` of either game. `references` is the area's `trees_references.xml` text (DiRT Rally 2.0 only; DR1's
/// names are in the file).
pub fn parse(bytes: &[u8], references_xml: &str) -> Result<Trees, String> {
    match bytes.get(4..8) {
        Some([16, 0, 0, 0]) => parse_v16(bytes, references_xml),
        _ => parse_v12(bytes),
    }
}

fn parse_v16(bytes: &[u8], references_xml: &str) -> Result<Trees, String> {
    let u32_at = |at: usize| {
        bytes.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or("trees.bin: truncated")
    };
    let f32_at = |at: usize| u32_at(at).map(f32::from_bits);
    let (items, table) = (u32_at(0x30)? as usize, u32_at(0x3c)? as usize);
    if bytes.len() != table + items * ITEM_SIZE_V16 {
        return Err("trees.bin: size disagrees with the item count".into());
    }
    let mut bounds = [0.; 6];
    for (k, v) in bounds.iter_mut().enumerate() {
        // Two vec4: min x y z w, max x y z w.
        *v = f32_at(0x10 + 4 * k + 4 * (k / 3))?;
    }
    let mut out = Trees { bounds, types: Vec::new(), items: Vec::new() };
    let mut kinds = std::collections::HashMap::new();
    for (id, name, bounds) in references(references_xml) {
        kinds.insert(id, out.types.len());
        out.types.push(Type { name, bounds, count: 0 });
    }
    for k in 0..items {
        let at = table + k * ITEM_SIZE_V16;
        let id = u32_at(at)?;
        let kind =
            *kinds.get(&id).ok_or_else(|| format!("trees.bin: item {k} names reference {id}, not in the area"))?;
        out.types[kind].count += 1;
        out.items.push(Item { kind, matrix: item_matrix(|i| f32_at(at + 8 + 4 * i))? });
    }
    Ok(out)
}

/// The placement of an item: a 3x3 (rows the axes, scale included) and the position, 12 floats from `f`.
fn item_matrix(f: impl Fn(usize) -> Result<f32, &'static str>) -> Result<Mat, &'static str> {
    let mut matrix = [[0., 0., 0., 0.], [0., 0., 0., 0.], [0., 0., 0., 0.], [0., 0., 0., 1.]];
    for (i, row) in matrix.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate().take(3) {
            *v = f(3 * i + j)?;
        }
    }
    Ok(matrix)
}

fn parse_v12(bytes: &[u8]) -> Result<Trees, String> {
    let u32_at = |at: usize| {
        bytes.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or("trees.bin: truncated")
    };
    let f32_at = |at: usize| u32_at(at).map(f32::from_bits);
    let boxes = |at: usize| -> Result<[f32; 6], String> {
        let mut b = [0.; 6];
        for (k, v) in b.iter_mut().enumerate() {
            *v = f32_at(at + 4 * k)?;
        }
        Ok(b)
    };
    let (types, items) = (u32_at(0x24)? as usize, u32_at(0x3c)? as usize);
    let (type_table, item_table) = (u32_at(0x30)? as usize, u32_at(0x38)? as usize);
    if u32_at(0x34)? as usize != types || u32_at(4)? != 12 {
        return Err("trees.bin: header counts disagree".into());
    }
    let mut out = Trees { bounds: boxes(0x0c)?, types: Vec::new(), items: Vec::new() };
    for k in 0..types {
        let at = type_table + k * TYPE_SIZE;
        let name_at = u32_at(at)? as usize;
        let name =
            bytes.get(name_at..).and_then(|b| b.split(|&c| c == 0).next()).ok_or("trees.bin: name past the end")?;
        out.types.push(Type {
            name: String::from_utf8_lossy(name).into_owned(),
            bounds: boxes(at + 8)?,
            count: u32_at(at + 36)?,
        });
    }
    for k in 0..items {
        let at = item_table + k * ITEM_SIZE;
        let kind = u32_at(at)? as usize;
        if kind >= types {
            return Err(format!("trees.bin: item {k} is of type {kind} of {types}"));
        }
        let matrix = item_matrix(|i| f32_at(at + 8 + 4 * i))?;
        out.items.push(Item { kind, matrix });
    }
    Ok(out)
}

pub fn read(route: &crate::install::Route) -> Result<Trees, String> {
    let path = route.dir.join("trees.bin");
    let references = std::fs::read_to_string(route.area_dir().join("trees_references.xml")).unwrap_or_default();
    parse(&std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?, &references)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::objects::tests::sample_routes;

    #[test]
    fn a_small_file_parses() {
        let mut b = vec![0u8; 0x40];
        let put = |b: &mut Vec<u8>, at: usize, v: u32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
        put(&mut b, 4, 12);
        for (k, v) in [-1f32, -2., -3., 4., 5., 6.].iter().enumerate() {
            put(&mut b, 0x0c + 4 * k, v.to_bits());
        }
        let name_at = 0x40 + TYPE_SIZE + 2 * ITEM_SIZE;
        for (at, v) in [(0x24, 1), (0x28, 2), (0x30, 0x40), (0x34, 1), (0x38, 0x40 + 40), (0x3c, 2)] {
            put(&mut b, at, v);
        }
        let mut ty = vec![0u8; TYPE_SIZE];
        ty[..4].copy_from_slice(&(name_at as u32).to_le_bytes());
        ty[36..].copy_from_slice(&2u32.to_le_bytes());
        b.extend(ty);
        for k in 0..2 {
            let mut item = vec![0u8; ITEM_SIZE];
            for (i, v) in [2., 0., 0., 0., 1., 0., 0., 0., 1., 10. * k as f32, 20., 30.].iter().enumerate() {
                item[8 + 4 * i..12 + 4 * i].copy_from_slice(&f32::to_bits(*v).to_le_bytes());
            }
            b.extend(item);
        }
        b.extend(b"gre_tree\0");
        let trees = parse(&b, "").unwrap();
        assert_eq!(trees.bounds, [-1., -2., -3., 4., 5., 6.]);
        assert_eq!((trees.types[0].name.as_str(), trees.types[0].count), ("gre_tree", 2));
        assert_eq!(trees.items[1].matrix, [[2., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.], [10., 20., 30., 1.]]);
        assert!(parse(&b[..100], "").is_err());
    }

    #[test]
    fn a_dr2_file_names_its_types_by_the_references() {
        let mut b = vec![0u8; 72];
        let put = |b: &mut Vec<u8>, at: usize, v: u32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
        put(&mut b, 4, 16);
        for (k, v) in [-1f32, -2., -3., 1., 4., 5., 6., 1.].iter().enumerate() {
            put(&mut b, 0x10 + 4 * k, v.to_bits());
        }
        for (at, v) in [(0x30, 2), (0x3c, 72), (0x44, 2)] {
            put(&mut b, at, v);
        }
        for (reference, x) in [(77u32, 5.), (99, 6.)] {
            let mut item = vec![0u8; ITEM_SIZE_V16];
            item[..4].copy_from_slice(&reference.to_le_bytes());
            for (i, v) in [1., 0., 0., 0., 1., 0., 0., 0., 1., x, 20., 30.].iter().enumerate() {
                item[8 + 4 * i..12 + 4 * i].copy_from_slice(&f32::to_bits(*v).to_le_bytes());
            }
            b.extend(item);
        }
        let xml = r#"<instancedata><instancelist reference_num="2">
<instanceref reference_id="99" filename="gre_tree" bounds_min="-1 -2 -3 " bounds_max="1 2 3 " max_instances="1" />
<instanceref reference_id="77" filename="gre_bush" bounds_min="0 0 0 " bounds_max="1 1 1 " max_instances="1" />
</instancelist></instancedata>"#;
        let trees = parse(&b, xml).unwrap();
        assert_eq!(trees.bounds, [-1., -2., -3., 4., 5., 6.]);
        assert_eq!(trees.types[trees.items[0].kind].name, "gre_bush");
        assert_eq!(trees.types[trees.items[1].kind].bounds, [-1., -2., -3., 1., 2., 3.]);
        assert_eq!(trees.items[1].matrix[3], [6., 20., 30., 1.]);
        assert!(trees.types.iter().all(|t| t.count == 1));
        assert!(parse(&b, "").is_err());
    }

    /// The heights of the collision surfaces under `(x, z)` (a road's banks overlap), by a plan lookup in cells of 8 m.
    struct Ground {
        cells: std::collections::HashMap<(i32, i32), Vec<[[f32; 3]; 3]>>,
    }
    impl Ground {
        fn new(faces: &[crate::collision::Face]) -> Ground {
            let mut cells = std::collections::HashMap::<_, Vec<_>>::new();
            for f in faces {
                let (x, z) = (f.pos.map(|p| p[0]), f.pos.map(|p| p[2]));
                let cell = |v: f32| (v / 8.).floor() as i32;
                for cx in
                    cell(x.iter().copied().fold(f32::MAX, f32::min))..=cell(x.iter().copied().fold(f32::MIN, f32::max))
                {
                    for cz in cell(z.iter().copied().fold(f32::MAX, f32::min))
                        ..=cell(z.iter().copied().fold(f32::MIN, f32::max))
                    {
                        cells.entry((cx, cz)).or_default().push(f.pos);
                    }
                }
            }
            Ground { cells }
        }
        fn heights(&self, x: f32, z: f32) -> Vec<f32> {
            let cell = (((x / 8.).floor() as i32), (z / 8.).floor() as i32);
            self.cells.get(&cell).map_or(Vec::new(), |c| {
                c.iter()
                    .filter_map(|t| {
                        let edge = |a: [f32; 3], b: [f32; 3]| (b[0] - a[0]) * (z - a[2]) - (b[2] - a[2]) * (x - a[0]);
                        let e = [edge(t[0], t[1]), edge(t[1], t[2]), edge(t[2], t[0])];
                        let inside = e.iter().all(|v| *v >= 0.) || e.iter().all(|v| *v <= 0.);
                        let sum: f32 = e.iter().sum();
                        (inside && sum != 0.).then(|| (e[1] * t[0][1] + e[2] * t[1][1] + e[0] * t[2][1]) / sum)
                    })
                    .collect()
            })
        }
    }

    #[test]
    fn the_trees_of_the_sample_routes_stand_inside_their_box_and_on_the_ground() {
        for route in sample_routes() {
            let trees = read(&route).unwrap();
            let [x0, y0, z0, x1, y1, z1] = trees.bounds;
            let mut counts = vec![0u32; trees.types.len()];
            let ground = Ground::new(&crate::collision::read(&route).unwrap());
            let (mut covered, mut near, mut worst) = (0, 0, 0f32);
            let mut offs = Vec::new();
            for item in &trees.items {
                counts[item.kind] += 1;
                let m = item.matrix;
                let [x, y, z] = [m[3][0], m[3][1], m[3][2]];
                assert!((x0..=x1).contains(&x) && (y0..=y1).contains(&y) && (z0..=z1).contains(&z), "{x} {y} {z}");
                assert!(mesh_determinant(&m) > 0.);
                // The distant tiles are placed at their middle, in the air.
                let dist = trees.types[item.kind].name.contains("_dist_");
                let off = ground.heights(x, z).into_iter().map(|h| (y - h).abs()).fold(f32::MAX, f32::min);
                if off < f32::MAX && !dist {
                    covered += 1;
                    offs.push(off);
                    near += usize::from(off < 1.5);
                    worst = worst.max(off);
                }
            }
            offs.sort_by(f32::total_cmp);
            eprintln!(
                "{}: {} types, {} items, {covered} over the collision surface, {near} within 1.5 m of it (median {:.2} m, 95 % {:.1} m, worst {worst:.1} m)",
                route.id(),
                trees.types.len(),
                trees.items.len(),
                offs[offs.len() / 2],
                offs[offs.len() * 95 / 100]
            );
            // The type counts are the items placed, but for a few the file leaves out (Finland: 3).
            let missing: u32 = trees.types.iter().zip(&counts).map(|(t, c)| t.count - c).sum();
            assert!(missing <= 3 && trees.types.iter().zip(&counts).all(|(t, c)| t.count >= *c));
            // Median 1 to 18 cm; the rest is slope under a coarse collision surface (New Zealand's hills: 91 % within 1.5 m).
            assert!(covered > 1000 && near * 100 >= covered * 90 && offs[offs.len() / 2] < 0.2);
        }
    }

    fn mesh_determinant(m: &Mat) -> f32 {
        crate::mesh::determinant(m)
    }
}
