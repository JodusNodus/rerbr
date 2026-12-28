//! Shared world geometry in metres, z up.
use std::collections::HashMap;
use std::ops::{Add, Mul, Sub};

/// Side of the cells ReRBR merges drawn meshes into (`CELL` in its BTB stage), metres.
pub const SCENERY_CELL: f64 = 128.;
/// Side of the tiles collision meshes are grouped in, metres.
pub const COLLISION_TILE: f64 = 300.;
/// Nothing past this distance from the course is kept, metres (the renderer's former far plane; it has none now).
pub const FAR_REACH: f64 = 10_000.;

pub fn sub<T: Copy + Sub<Output = T>>(a: [T; 3], b: [T; 3]) -> [T; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn dot<T: Copy + Add<Output = T> + Mul<Output = T>>(a: [T; 3], b: [T; 3]) -> T {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross<T: Copy + Sub<Output = T> + Mul<Output = T>>(a: [T; 3], b: [T; 3]) -> [T; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn length(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

/// The right-handed normal of a face, as long as twice its area.
pub fn face_normal<T: Copy + Sub<Output = T> + Mul<Output = T>>([a, b, c]: [[T; 3]; 3]) -> [T; 3] {
    cross(sub(b, a), sub(c, a))
}

/// One world triangle, corners in the mesh's winding.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Triangle {
    pub pos: [[f64; 3]; 3],
    pub uv: [[f32; 2]; 3],
    /// Corner normals in the world (the mesh's, else the face's).
    pub normal: [[f32; 3]; 3],
    /// Source material index, or an RBR surface id after surface mapping.
    pub material: Option<u32>,
}

impl Triangle {
    pub fn normal(&self) -> [f64; 3] {
        let n = face_normal(self.pos);
        let l = length(n);
        if l > 0.0 {
            n.map(|x| x / l)
        } else {
            [0.0, 0.0, 0.0]
        }
    }

    /// The height of the triangle under `(x, y)`, if the point lies inside its plan view.
    pub fn height_at(&self, x: f64, y: f64) -> Option<f64> {
        let [a, b, c] = self.pos;
        let d = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
        if d.abs() < 1e-12 {
            return None;
        }
        let l0 = ((b[1] - c[1]) * (x - c[0]) + (c[0] - b[0]) * (y - c[1])) / d;
        let l1 = ((c[1] - a[1]) * (x - c[0]) + (a[0] - c[0]) * (y - c[1])) / d;
        let l2 = 1.0 - l0 - l1;
        let eps = -1e-9;
        (l0 >= eps && l1 >= eps && l2 >= eps).then(|| l0 * a[2] + l1 * b[2] + l2 * c[2])
    }
}

/// Triangles binned by plan-view cell for height queries.
pub struct Grid<'a> {
    cell: f64,
    bins: std::collections::HashMap<(i64, i64), Vec<u32>>,
    pub triangles: Vec<&'a Triangle>,
}

impl<'a> Grid<'a> {
    pub fn new(triangles: Vec<&'a Triangle>, cell: f64) -> Grid<'a> {
        let mut bins: std::collections::HashMap<(i64, i64), Vec<u32>> = std::collections::HashMap::new();
        for (i, t) in triangles.iter().enumerate() {
            let lo = |k: usize| t.pos.iter().map(|p| p[k]).fold(f64::MAX, f64::min);
            let hi = |k: usize| t.pos.iter().map(|p| p[k]).fold(f64::MIN, f64::max);
            let c = |v: f64| (v / cell).floor() as i64;
            for x in c(lo(0))..=c(hi(0)) {
                for y in c(lo(1))..=c(hi(1)) {
                    bins.entry((x, y)).or_default().push(i as u32);
                }
            }
        }
        Grid { cell, bins, triangles }
    }

    /// Every triangle over or under `(x, y)` with its height there.
    pub fn hits(&self, x: f64, y: f64) -> Vec<(f64, &'a Triangle)> {
        let key = ((x / self.cell).floor() as i64, (y / self.cell).floor() as i64);
        let mut out: Vec<(f64, &Triangle)> = self
            .bins
            .get(&key)
            .into_iter()
            .flatten()
            .filter_map(|&i| self.triangles[i as usize].height_at(x, y).map(|h| (h, self.triangles[i as usize])))
            .collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    }

    /// The triangles in the cells under the plan box of `a` and `b`; one spanning several cells repeats.
    pub fn between(&self, a: [f64; 3], b: [f64; 3]) -> impl Iterator<Item = &'a Triangle> + '_ {
        let c = |v: f64| (v / self.cell).floor() as i64;
        (c(a[0].min(b[0]))..=c(a[0].max(b[0])))
            .flat_map(move |x| (c(a[1].min(b[1]))..=c(a[1].max(b[1]))).map(move |y| (x, y)))
            .filter_map(|key| self.bins.get(&key))
            .flatten()
            .map(|&i| self.triangles[i as usize])
    }

    /// The surface nearest to height `z` under `(x, y)`, among triangles facing up.
    pub fn ground(&self, x: f64, y: f64, z: f64) -> Option<(f64, &'a Triangle)> {
        self.hits(x, y)
            .into_iter()
            .filter(|(_, t)| t.normal()[2].abs() > 0.3)
            .min_by(|a, b| (a.0 - z).abs().total_cmp(&(b.0 - z).abs()))
    }
}

/// A mesh wider than this half extent is drawn alone and ReRBR adds its radius to the range itself.
pub const SOLO: f32 = 150.;

/// The drawn tile of a triangle: ReRBR's cells, so a mesh is not merged with its neighbours.
pub fn scenery_tile(t: &Triangle, origin: [f64; 2]) -> (i64, i64) {
    let c = |k: usize| (((t.pos[0][k] + t.pos[1][k] + t.pos[2][k]) / 3. - origin[k]) / SCENERY_CELL).floor() as i64;
    (c(0), c(1))
}

/// The box of a mesh's vertices, `(min, max)`.
pub type Bounds = ([f32; 3], [f32; 3]);

pub fn bounds(positions: &[[f32; 3]]) -> Bounds {
    let first = positions.first().copied().unwrap_or_default();
    positions.iter().fold((first, first), |(low, high), p| {
        (std::array::from_fn(|k| low[k].min(p[k])), std::array::from_fn(|k| high[k].max(p[k])))
    })
}

/// Extra metres of `LODOut` (and fewer of `LODIn`) for each mesh. ReRBR measures the range from the centre of the box of
/// all meshes it merges (those whose box centres share a cell and a range); AC measures it from each object. Padding by
/// that box's half diagonal keeps an object drawn whenever it is within its source range. `meshes` are each box and range.
pub fn lod_padding(meshes: &[(Bounds, (u32, u32))]) -> Vec<f32> {
    let centre = |(low, high): &Bounds, k: usize| (low[k] + high[k]) / 2.;
    let half = |(low, high): &Bounds| std::array::from_fn::<f32, 3, _>(|k| (high[k] - low[k]) / 2.);
    let key = |(b, lod): &(Bounds, (u32, u32))| {
        let cell = |k: usize| (f64::from(centre(b, k)) / SCENERY_CELL).floor() as i64;
        (cell(0), cell(2), *lod)
    };
    let solo = |b: &Bounds| half(b).into_iter().fold(0., f32::max) > SOLO;
    let mut merged = HashMap::<_, Bounds>::new();
    for mesh in meshes.iter().filter(|(b, _)| !solo(b)) {
        let (low, high) = merged.entry(key(mesh)).or_insert(mesh.0);
        for k in 0..3 {
            low[k] = low[k].min(mesh.0 .0[k]);
            high[k] = high[k].max(mesh.0 .1[k]);
        }
    }
    meshes
        .iter()
        .map(
            |mesh| if solo(&mesh.0) { 0. } else { half(&merged[&key(mesh)]).iter().map(|h| h * h).sum::<f32>().sqrt() },
        )
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heights_inside_the_plan_view_only() {
        let t = Triangle {
            pos: [[0.0, 0.0, 1.0], [10.0, 0.0, 2.0], [0.0, 10.0, 3.0]],
            uv: [[0.0; 2]; 3],
            normal: [[0.0; 3]; 3],
            material: None,
        };
        assert!((t.height_at(5.0, 0.0).unwrap() - 1.5).abs() < 1e-9);
        assert!(t.height_at(6.0, 6.0).is_none());
        assert!(t.normal()[2] > 0.9);
        let grid = Grid::new(vec![&t], 4.0);
        assert_eq!(grid.hits(1.0, 1.0).len(), 1);
        assert!(grid.ground(1.0, 1.0, 0.0).is_some());
    }
    #[test]
    fn range_padding_covers_the_box_of_the_meshes_merged_with_it() {
        let lod = (0, 200f32.to_bits());
        let a: Bounds = ([0., 0., 0.], [60., 0., 0.]);
        let b: Bounds = ([60., 0., 0.], [100., 0., 0.]);
        // Same cell and range: the union is 100 m wide, so each is padded by its half (50 m).
        let padding = lod_padding(&[(a, lod), (b, lod)]);
        assert_eq!(padding, vec![50., 50.]);
        // Another range is merged with neither, and a box over 150 m of half extent is drawn alone, unpadded.
        let other = (0, 400f32.to_bits());
        let solo: Bounds = ([-200., 0., 0.], [200., 0., 0.]);
        assert_eq!(lod_padding(&[(a, lod), (b, other), (solo, lod)]), vec![30., 20., 0.]);
        // Height counts: the distance is in three dimensions.
        assert_eq!(lod_padding(&[(([0., 0., 0.], [0., 24., 0.]), lod)]), vec![12.]);
    }
    #[test]
    fn scenery_tiles_follow_rerbrs_cells_from_the_stage_origin() {
        let at = |x: f64| Triangle { pos: [[x, 5., 0.]; 3], uv: [[0.; 2]; 3], normal: [[0.; 3]; 3], material: None };
        assert_eq!(scenery_tile(&at(1000.), [1000., 0.]), (0, 0));
        assert_eq!(scenery_tile(&at(1127.), [1000., 0.]), (0, 0));
        assert_eq!(scenery_tile(&at(1128.), [1000., 0.]), (1, 0));
        assert_eq!(scenery_tile(&at(999.), [1000., 0.]), (-1, 0));
    }
}
