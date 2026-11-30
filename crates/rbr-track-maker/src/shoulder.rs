//! The road's shoulder: a drawn-only strip outside the ribbon's chamfer foot, 0.4-0.9 m wide, textured in
//! [`crate::road::shoulder_texture`] (the dark soil rim of the road's edge into grit, soil, a few blades and leaves, alpha
//! fading out ragged), so the asphalt blends into whatever the ground shows instead of ending in a cut-out line. Width:
//! slow noise along the road, wider under crowns and on the inside of a bend, none where the road has no chamfer (side
//! roads, bridges, gutters) or the ground climbs or is missing. Nothing here collides.
use rbr_btb_writer::geometry::{Grid, Triangle};

/// One ribbon section row's outer edges: arc `s`, the unit normal to the left, the curvature (positive turning left), the
/// chamfer's width (right, left) and each edge's point and up normal (right, left).
pub struct Row {
    pub s: f64,
    pub normal: [f64; 2],
    pub curvature: f64,
    pub chamfer: [f64; 2],
    pub outer: [([f64; 3], [f32; 3]); 2],
}

/// Shoulder width limits (m), the extra under crowns and the most an inside bend adds.
const WIDTH: (f64, f64) = (0.4, 0.8);
/// The crowns' cover over which the shoulder tapers to nothing: under a wood the leaf carpet runs up to the road.
const WOODS: (f64, f64) = (0.25, 0.5);
const BEND: f64 = 0.2;
const MOST: f64 = 0.95;
/// The widths' share with the ground's materials, where the GPU grass closes 0.3 m off the strip: the full width's
/// dark soil rim read as a brown band between the asphalt and the lit meadow (the video's grass runs up to a thin rim).
pub const WITH_GRASS: f64 = 0.5;
/// Narrower than this (the taper's end) draws nothing.
const MIN: f64 = 0.12;
/// Metres of road the shoulder texture spans along, and its lift over the ground (the ribbon's).
pub const PERIOD: f64 = 12.;
const LIFT: f64 = 0.025;
/// The most the ground may differ in height from the chamfer's foot across the strip.
const REACH: f64 = 0.45;

/// A strip's foot, middle and outer points, each with its up normal.
type Strip = [([f64; 3], [f32; 3]); 3];

fn width(row: &Row, side: usize, wood: f64) -> f64 {
    let base = WIDTH.0 + (WIDTH.1 - WIDTH.0) * crate::road::noise(61 + side as u64, row.s / 13., 0.5, 1 << 20, 1);
    let inside = if (side == 1) == (row.curvature > 0.) { (row.curvature.abs() * 6.).min(BEND) } else { 0. };
    let open = 1. - crate::road::smooth(WOODS.0, WOODS.1, wood);
    ((base + inside).min(MOST)) * open
}

/// The shoulder's triangles for each section (between consecutive `rows`), left and right. `wood(e, n)` is the crowns'
/// cover 0..1 at a point.
/// `scale` multiplies every width (1 as designed; [`WITH_GRASS`] where the GPU grass closes up to the strip).
pub fn build(rows: &[Row], grid: &Grid, wood: &dyn Fn(f64, f64) -> f64, scale: f64) -> Vec<Vec<Triangle>> {
    // Per row and side: three points (foot, middle, outer) with their normals, or none.
    let strip = |row: &Row, side: usize| -> Option<Strip> {
        if row.chamfer[side] < 0.02 {
            return None;
        }
        let (foot, up) = row.outer[side];
        let dir = if side == 1 { row.normal } else { [-row.normal[0], -row.normal[1]] };
        let w = width(row, side, wood(foot[0], foot[1])) * scale;
        if w < MIN {
            return None;
        }
        let at = |t: f64| {
            let (x, y) = (foot[0] + dir[0] * w * t, foot[1] + dir[1] * w * t);
            // The foot already carries the ribbon's lift; probe the surface itself.
            let z = foot[2] - 0.02;
            let (h, tri) = grid.ground(x, y, z).filter(|(h, _)| (h - z).abs() < REACH)?;
            let n = tri.normal().map(|v| v as f32);
            Some(([x, y, h + LIFT], if n[2] < 0. { n.map(|v| -v) } else { n }))
        };
        let (mid, out) = (at(0.5)?, at(1.)?);
        Some([(foot, up), mid, out])
    };
    let strips: Vec<[Option<Strip>; 2]> = rows.iter().map(|r| [strip(r, 0), strip(r, 1)]).collect();
    rows.windows(2)
        .zip(strips.windows(2))
        .map(|(pair, st)| {
            let mut out = Vec::new();
            for (side, (a, b)) in st[0].iter().zip(&st[1]).enumerate() {
                let (Some(a), Some(b)) = (a, b) else { continue };
                // Columns in increasing offset from the line: the left side runs foot to outer, the right outer to foot.
                let order: [usize; 3] = if side == 1 { [0, 1, 2] } else { [2, 1, 0] };
                let us = |c: usize| if side == 1 { c as f32 / 2. } else { 1. - c as f32 / 2. };
                for j in 0..2 {
                    let vertex = |row: usize, k: usize| {
                        let (p, n) = if row == 0 { a[order[k]] } else { b[order[k]] };
                        (p, [us(k), (pair[row].s / PERIOD) as f32], n)
                    };
                    let (p00, p01, p10, p11) = (vertex(0, j), vertex(0, j + 1), vertex(1, j), vertex(1, j + 1));
                    for c in [[p00, p01, p10], [p10, p01, p11]] {
                        let wrap = (c.iter().map(|v| v.1[1]).fold(f32::MAX, f32::min) / 64.).floor() * 64.;
                        out.push(Triangle {
                            pos: c.map(|v| v.0),
                            uv: c.map(|v| [v.1[0], v.1[1] - wrap]),
                            normal: c.map(|v| v.2),
                            material: None,
                        });
                    }
                }
            }
            out
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat_grid() -> Vec<Triangle> {
        let t = |a: [f64; 3], b: [f64; 3], c: [f64; 3]| Triangle {
            pos: [a, b, c],
            uv: [[0.; 2]; 3],
            normal: [[0., 0., 1.]; 3],
            material: None,
        };
        vec![
            t([-10., -10., 0.], [200., -10., 0.], [-10., 10., 0.]),
            t([200., -10., 0.], [200., 10., 0.], [-10., 10., 0.]),
        ]
    }

    #[test]
    fn a_strip_lies_outside_the_foot_on_each_side_and_none_where_there_is_no_chamfer() {
        let ground = flat_grid();
        let grid = Grid::new(ground.iter().collect(), 8.);
        let row = |s: f64, chamfer: [f64; 2]| Row {
            s,
            normal: [0., 1.],
            curvature: 0.,
            chamfer,
            outer: [([s, -2., 0.02], [0., 0., 1.]), ([s, 2., 0.02], [0., 0., 1.])],
        };
        let rows: Vec<Row> =
            (0..20).map(|i| row(f64::from(i), if i < 10 { [0.15, 0.15] } else { [0.15, 0.] })).collect();
        let sections = build(&rows, &grid, &|_, _| 0., 1.);
        assert_eq!(sections.len(), 19);
        // Both sides in the first sections: 2 columns x 2 triangles x 2 sides = 8; the right side only after row 10.
        assert_eq!(sections[0].len(), 8);
        assert_eq!(sections[15].len(), 4);
        for t in &sections[0] {
            assert!(
                t.pos
                    .iter()
                    .all(|p| p[1].abs() >= 1.99 && p[1].abs() <= 3. && (0.02 - 1e-9..=0.025 + 1e-9).contains(&p[2])),
                "{t:?}"
            );
            let n = (t.pos[1][0] - t.pos[0][0]) * (t.pos[2][1] - t.pos[0][1])
                - (t.pos[1][1] - t.pos[0][1]) * (t.pos[2][0] - t.pos[0][0]);
            assert!(n.abs() > 0.);
        }
    }

    #[test]
    fn the_width_stays_within_bounds_and_vanishes_under_crowns_and_grows_on_the_inside() {
        let row = |s: f64, curvature: f64| Row {
            s,
            normal: [0., 1.],
            curvature,
            chamfer: [0.1; 2],
            outer: Default::default(),
        };
        for i in 0..400 {
            let r = row(f64::from(i) * 3., 0.);
            let (open, wood) = (width(&r, 1, 0.), width(&r, 1, 1.));
            assert!((WIDTH.0..=WIDTH.1).contains(&open) && width(&r, 1, 0.5) == 0. && width(&r, 1, 0.4) < open, "{open} {wood}");
            let bend = row(f64::from(i) * 3., 0.05);
            assert!(width(&bend, 1, 0.) >= open && width(&bend, 0, 0.) == width(&r, 0, 0.));
        }
    }
}
