//! The still meshes by where their boxes' centres lie on the ground (ours), so that the passes that draw only what is
//! near (the surroundings cube's faces, the mirrors, the sun's maps, the load's light bakes) look at the meshes near
//! them and not at every mesh of the stage: on a DiRT Rally 2.0 stage of some 37,000 meshes the surroundings cube's
//! face spent 1.4 ms of the frame finding its 400 draws. The main view, which reaches the horizon, tests the still
//! meshes' distances and boxes, kept side by side here, before it looks at a mesh: a converted stage holds hundreds of
//! thousands of groups of plants, one for each level of detail, and shows few of them at a time (`notes/renderer.md`).

use super::meshes::GpuMesh;
use crate::camera::Frustum;
use glam::{Vec2, Vec3};

/// A cell's side, metres.
const CELL: f32 = 128.0;
/// The largest box, from its centre to a corner, a mesh in the cells may have, metres: a larger one, one without a
/// box and one that has moved are looked at by every pass.
pub(super) const LARGEST: f32 = 256.0;

/// The grid of [`GpuMesh`]es by index.
#[derive(Debug, Default)]
pub(super) struct MeshGrid {
    /// The meshes it was made over; another count makes it again.
    count: usize,
    /// The meshes whose box has been given anew since the stage was made (the car's parts, the interactive props,
    /// the characters): always looked at.
    moved: Vec<bool>,
    /// A mesh became one that moves since the grid was made.
    stale: bool,
    origin: Vec2,
    columns: usize,
    rows: usize,
    cells: Vec<Vec<u32>>,
    always: Vec<u32>,
    /// Per mesh, what tells whether a view shows it while it is still; none for one that moves or has no box.
    still: Vec<Option<Still>>,
    /// The meshes shown, hidden or given anew since [`MeshGrid::take_touched`] (the sun's held cascades, [`super::shadows::Movers`]).
    touched: Vec<u32>,
    /// Whether one of those had stood still till then.
    began: bool,
}

/// Where a still mesh shows.
#[derive(Debug, Clone, Copy)]
struct Still {
    /// Its box's centre, which its levels of detail count from.
    centre: Vec3,
    /// The distances outside which none of its draws shows, squared.
    range: [f32; 2],
    /// The box to test against a view, its centre and half extents: its placements' alone where it is instanced.
    cull: (Vec3, Vec3),
}

impl Still {
    fn of(mesh: &GpuMesh) -> Option<Still> {
        let bounds = mesh.bounds?;
        let ranges = mesh.draws.iter().map(|draw| draw.lod.range());
        let (near, far) = ranges.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))).unwrap_or((0.0, f32::INFINITY));
        // A hair wider, for the rounding of the square: the draws' own test tells the ends.
        let range = [near * near * 0.999, far * far * 1.001];
        Some(Still { centre: bounds.0, range, cull: mesh.cull_bounds.unwrap_or(bounds) })
    }

    fn shows(&self, eye: Vec3, frustum: &Frustum) -> bool {
        let distance = self.centre.distance_squared(eye);
        (self.range[0]..=self.range[1]).contains(&distance) && frustum.intersects_box(self.cull.0, self.cull.1)
    }
}

impl MeshGrid {
    /// Whether mesh `index` moves (or did once): the sun's still casters' maps do without it ([`crate::sun::Onto`]).
    pub(super) fn moves(&self, index: usize) -> bool {
        self.moved.get(index).copied().unwrap_or(false)
    }

    /// The meshes that move, ascending.
    pub(super) fn moving(&self) -> impl Iterator<Item = usize> + '_ {
        self.moved.iter().enumerate().filter_map(|(index, &moved)| moved.then_some(index))
    }

    /// Mesh `index`'s box was given anew: from now on it is looked at by every pass.
    pub(super) fn moved(&mut self, index: usize) {
        self.touch(index);
        if self.moved.len() <= index {
            self.moved.resize(index + 1, false);
        }
        if !self.moved[index] {
            self.moved[index] = true;
            self.stale = true;
        }
    }

    /// Mesh `index` was shown, hidden or given anew.
    pub(super) fn touch(&mut self, index: usize) {
        self.began |= !self.moves(index);
        self.touched.push(index as u32);
    }

    /// The meshes shown, hidden or given anew since the last call, and whether one of them had stood still till then.
    pub(super) fn take_touched(&mut self) -> (Vec<u32>, bool) {
        (std::mem::take(&mut self.touched), std::mem::take(&mut self.began))
    }

    /// Makes the grid again over `meshes` if they or the moving ones changed.
    pub(super) fn refresh(&mut self, meshes: &[GpuMesh]) {
        if !self.ready(meshes.len()) {
            let boxes: Vec<_> = meshes.iter().map(|mesh| mesh.bounds).collect();
            self.make(&boxes);
            self.still = (0..meshes.len()).map(|i| Still::of(&meshes[i]).filter(|_| !self.moves(i))).collect();
        }
    }

    /// Makes the grid over meshes with `boxes` (centre, half extents; none without bounds).
    fn make(&mut self, boxes: &[Option<(Vec3, Vec3)>]) {
        let moved = |i: usize| self.moved.get(i).copied().unwrap_or(false);
        let gridded = |i: usize| {
            boxes[i].filter(|&(_, half)| !moved(i) && half.length() <= LARGEST).map(|(centre, _)| ground(centre))
        };
        let (mut low, mut high) = (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY));
        for at in (0..boxes.len()).filter_map(gridded) {
            (low, high) = (low.min(at), high.max(at));
        }
        let (columns, rows) = match low.x <= high.x {
            true => (((high.x - low.x) / CELL) as usize + 1, ((high.y - low.y) / CELL) as usize + 1),
            false => (0, 0),
        };
        let mut cells = vec![Vec::new(); columns * rows];
        let mut always = Vec::new();
        for i in 0..boxes.len() {
            match gridded(i) {
                Some(at) => {
                    let (column, row) = (((at.x - low.x) / CELL) as usize, ((at.y - low.y) / CELL) as usize);
                    cells[row * columns + column].push(i as u32);
                }
                None => always.push(i as u32),
            }
        }
        *self = MeshGrid {
            count: boxes.len(),
            moved: std::mem::take(&mut self.moved),
            stale: false,
            origin: low,
            columns,
            rows,
            cells,
            always,
            still: Vec::new(),
            touched: std::mem::take(&mut self.touched),
            began: self.began,
        };
    }

    /// The indices, ascending, of the meshes a view from `eye` through `frustum` may show: the still ones with a draw for
    /// their distance and their box in it, and every other.
    pub(super) fn in_view(&self, eye: Vec3, frustum: &Frustum) -> Vec<u32> {
        let shows = |still: &Option<Still>| still.is_none_or(|still| still.shows(eye, frustum));
        (0..self.still.len() as u32).filter(|&i| shows(&self.still[i as usize])).collect()
    }

    /// Whether the grid is made over `count` meshes and up to date.
    pub(super) fn ready(&self, count: usize) -> bool {
        !self.stale && self.count == count && count > 0
    }

    /// The indices, ascending, of the meshes that may have a box reaching into the ground rectangle `low..high`
    /// (x, z): those whose box centre lies within [`LARGEST`] of it, and those always looked at.
    pub(super) fn near(&self, low: Vec2, high: Vec2) -> Vec<u32> {
        let mut out = self.always.clone();
        if self.columns > 0 {
            let cell = |v: f32, origin: f32, cells: usize| ((v - origin) / CELL).floor().clamp(0.0, cells as f32 - 1.0);
            let (low, high) = (low - Vec2::splat(LARGEST), high + Vec2::splat(LARGEST));
            // Wholly off the grid: nothing of it.
            let outside = high.x < self.origin.x
                || high.y < self.origin.y
                || low.x > self.origin.x + self.columns as f32 * CELL
                || low.y > self.origin.y + self.rows as f32 * CELL;
            if !outside {
                let (c0, c1) = (cell(low.x, self.origin.x, self.columns), cell(high.x, self.origin.x, self.columns));
                let (r0, r1) = (cell(low.y, self.origin.y, self.rows), cell(high.y, self.origin.y, self.rows));
                for row in r0 as usize..=r1 as usize {
                    for column in c0 as usize..=c1 as usize {
                        out.extend_from_slice(&self.cells[row * self.columns + column]);
                    }
                }
            }
        }
        out.sort_unstable();
        out
    }

    /// [`MeshGrid::near`] the square of half side `reach` about `eye`.
    pub(super) fn around(&self, eye: Vec3, reach: f32) -> Vec<u32> {
        let at = ground(eye);
        self.near(at - Vec2::splat(reach), at + Vec2::splat(reach))
    }
}

/// A point's place on the ground (x, z).
fn ground(point: Vec3) -> Vec2 {
    Vec2::new(point.x, point.z)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rule the passes rely on: every mesh whose box reaches into the rectangle is among those `near` gives.
    #[test]
    fn near_gives_every_box_that_reaches_the_rectangle() {
        let boxes: Vec<_> = (0..400)
            .map(|i| {
                let f = i as f32;
                let centre = Vec3::new((f * 37.3) % 2000.0 - 1000.0, f % 50.0, (f * 91.7) % 3000.0 - 1500.0);
                let half = Vec3::splat((f * 13.1) % 300.0 / 1.8);
                (centre, half)
            })
            .collect();
        let grid = grid_of(&boxes, &[5, 17]);
        for (low, high) in [
            (Vec2::new(-50.0, -50.0), Vec2::new(50.0, 50.0)),
            (Vec2::new(500.0, -1400.0), Vec2::new(900.0, -1000.0)),
            (Vec2::new(-5000.0, -5000.0), Vec2::new(-4000.0, -4000.0)),
            (Vec2::new(-3000.0, -3000.0), Vec2::new(3000.0, 3000.0)),
        ] {
            let near = grid.near(low, high);
            assert!(near.windows(2).all(|w| w[0] < w[1]), "ascending, once each");
            for (i, &(centre, half)) in boxes.iter().enumerate() {
                let reaches = centre.x + half.x >= low.x
                    && centre.x - half.x <= high.x
                    && centre.z + half.z >= low.y
                    && centre.z - half.z <= high.y;
                if reaches || [5, 17].contains(&i) || half.length() > LARGEST {
                    assert!(near.contains(&(i as u32)), "mesh {i} at {centre} for {low}..{high}");
                }
            }
        }
    }

    /// The grid over boxes alone, those in `moved` moving, as `refresh` makes it.
    fn grid_of(boxes: &[(Vec3, Vec3)], moved: &[usize]) -> MeshGrid {
        let mut grid = MeshGrid::default();
        moved.iter().for_each(|&i| grid.moved(i));
        grid.make(&boxes.iter().copied().map(Some).collect::<Vec<_>>());
        assert!(grid.ready(boxes.len()));
        grid
    }
}
