//! A bridge drawn: the deck as a slab under the road surface with a parapet along each edge, open underneath so the
//! valley shows. The ground the car meets stays the causeway of `bridge::height`; the parapets are added to the
//! collision so the car cannot leave the deck sideways and fall into the stream.
//!
//! Chevron's two bridges (the onboard video, 2024): masonry parapets with a coping, about a metre high, a green steel
//! railing on parts; the deck's returns in the point cloud show no parapet above the road surface (class 10 holds the
//! whole structure, 0.3 m under the road to its level), so the height is the video's and the tidy standard one.
use crate::bridge::Bridge;
use rbr_btb_writer::geometry::Triangle;

/// The slab's top lies this far under the deck's height (the road surface follows it to a centimetre or two, the
/// ribbon floats 2 cm over that), metres: flat along the edges, not as ragged as the surface's cross-section.
const SEAT: f64 = 0.1;
/// The slab's thickness at its edge, metres (an arch's crown is thinner than its haunches; one number).
const SLAB: f64 = 0.6;
/// The parapet's height over the road surface and its thickness, metres.
const PARAPET: f64 = 0.9;
const THICK: f64 = 0.35;

/// Whether a drawn deck face is the slab's top (the strip between the road's edge and a parapet, which reads as pale
/// stone under the stone photo): an up face wider than a coping (`THICK`) across the deck's uv.
pub(crate) fn is_slab_top(t: &Triangle, period: f64) -> bool {
    let width =
        t.uv.iter().map(|uv| uv[0]).fold(f32::MIN, f32::max) - t.uv.iter().map(|uv| uv[0]).fold(f32::MAX, f32::min);
    t.normal[0][2] > 0.9 && f64::from(width) > 2. * THICK / period
}

/// The deck's drawn faces and the parapets' collision faces.
pub struct Deck {
    pub drawn: Vec<Triangle>,
    pub collision: Vec<Triangle>,
}

pub(crate) type P = [f64; 3];

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(u: P, v: P) -> P {
    [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]
}

/// A quad `a b c d` (in order round it) as two triangles in the mesh's winding for a face seen from `outward`: clockwise,
/// that is a normal from the cross product pointing away from the viewer. UVs: `uv` of the corners.
pub(crate) fn quad(corners: [P; 4], uv: [[f32; 2]; 4], outward: P, material: Option<u32>) -> [Triangle; 2] {
    let n = cross(sub(corners[1], corners[0]), sub(corners[2], corners[0]));
    let flip = n[0] * outward[0] + n[1] * outward[1] + n[2] * outward[2] > 0.;
    let l = (outward[0].powi(2) + outward[1].powi(2) + outward[2].powi(2)).sqrt().max(1e-12);
    let normal = [(outward[0] / l) as f32, (outward[1] / l) as f32, (outward[2] / l) as f32];
    [[0, 1, 2], [0, 2, 3]].map(|k| {
        let k = if flip { [k[0], k[2], k[1]] } else { k };
        Triangle { pos: k.map(|i| corners[i]), uv: k.map(|i| uv[i]), normal: [normal; 3], material }
    })
}

/// The deck of `bridge`: a section every deck-line point (a metre), the parapets' collision on `wall` (a surface id).
/// UVs repeat every `period` metres.
pub fn build(bridge: &Bridge, wall: u32, period: f64) -> Deck {
    let line = &bridge.deck;
    let (mut drawn, mut collision) = (Vec::new(), Vec::new());
    // Per section: the left and right edge points and the middle on the slab's top, with the left normal.
    struct Row {
        s: f64,
        left: P,
        right: P,
        centre: P,
        normal: P,
    }
    let rows: Vec<Row> = line
        .points
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let t = line.sample(line.at[i]).1;
            let plan = t[0].hypot(t[1]).max(1e-9);
            let n = [-t[1] / plan, t[0] / plan, 0.];
            let on = |d: f64| {
                let (x, y) = (c[0] + n[0] * d, c[1] + n[1] * d);
                [x, y, c[2] - SEAT]
            };
            Row { s: line.at[i], left: on(bridge.half), right: on(-bridge.half), centre: on(0.), normal: n }
        })
        .collect();
    let up = [0., 0., 1.];
    let lift = |p: P, h: f64| [p[0], p[1], p[2] + h];
    let across = (2. * bridge.half / period) as f32;
    for w in rows.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        let (u0, u1) = ((a.s / period) as f32, (b.s / period) as f32);
        let wrap = (u0 / 64.).floor() * 64.;
        let (u0, u1) = (u0 - wrap, u1 - wrap);
        // Slab: top (two halves, the crown follows the surface), underside, both sides.
        drawn.extend(quad(
            [a.right, a.centre, b.centre, b.right],
            [[0., u0], [across / 2., u0], [across / 2., u1], [0., u1]],
            up,
            None,
        ));
        drawn.extend(quad(
            [a.centre, a.left, b.left, b.centre],
            [[across / 2., u0], [across, u0], [across, u1], [across / 2., u1]],
            up,
            None,
        ));
        drawn.extend(quad(
            [lift(a.right, -SLAB), lift(a.left, -SLAB), lift(b.left, -SLAB), lift(b.right, -SLAB)],
            [[0., u0], [across, u0], [across, u1], [0., u1]],
            [0., 0., -1.],
            None,
        ));
        for (side, sign) in [(0, 1.), (1, -1.)] {
            let (e0, e1) = if side == 0 { (a.left, b.left) } else { (a.right, b.right) };
            let out = [a.normal[0] * sign, a.normal[1] * sign, 0.];
            let inward = [-out[0], -out[1], 0.];
            let deep = |p: P| lift(p, -SLAB);
            let uv_side = [[0., u0], [SLAB as f32 / period as f32, u0], [SLAB as f32 / period as f32, u1], [0., u1]];
            drawn.extend(quad([e0, deep(e0), deep(e1), e1], uv_side, out, None));
            // Parapet: from the edge `THICK` inward, up to the coping; faces out, in, up, drawn and colliding.
            let step = |p: P| [p[0] + inward[0] * THICK, p[1] + inward[1] * THICK, p[2]];
            let (i0, i1) = (step(e0), step(e1));
            let (t0, t1, j0, j1) = (lift(e0, PARAPET), lift(e1, PARAPET), lift(i0, PARAPET), lift(i1, PARAPET));
            let uv_wall =
                [[0., u0], [PARAPET as f32 / period as f32, u0], [PARAPET as f32 / period as f32, u1], [0., u1]];
            let uv_top = [[0., u0], [THICK as f32 / period as f32, u0], [THICK as f32 / period as f32, u1], [0., u1]];
            for (faces, material) in [(&mut drawn, None), (&mut collision, Some(wall))] {
                faces.extend(quad([e0, t0, t1, e1], uv_wall, out, material));
                faces.extend(quad([i0, j0, j1, i1], uv_wall, inward, material));
                faces.extend(quad([t0, j0, j1, t1], uv_top, up, material));
            }
        }
    }
    // The ends: a cap on each parapet, so the wall has no open end to catch a wheel's ray.
    for (row, sign) in [(&rows[0], -1.), (&rows[rows.len() - 1], 1.)] {
        let t = [row.normal[1] * sign, -row.normal[0] * sign, 0.];
        for (edge, side) in [(row.left, 1.), (row.right, -1.)] {
            let inner = [edge[0] - row.normal[0] * side * THICK, edge[1] - row.normal[1] * side * THICK, edge[2]];
            let cap = [edge, lift(edge, PARAPET), lift(inner, PARAPET), inner];
            let uv = [[0., 0.], [0., 1.], [1., 1.], [1., 0.]];
            drawn.extend(quad(cap, uv, t, None));
            collision.extend(quad(cap, uv, t, Some(wall)));
        }
    }
    Deck { drawn, collision }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbr_btb_writer::road::Line;

    fn bridge() -> Bridge {
        let points: Vec<P> = (0..=20).map(|i| [f64::from(i), 0., 10.]).collect();
        Bridge { deck: Line::new(points, vec![8.; 21]), half: 4., depth: 3. }
    }

    #[test]
    fn the_deck_is_a_slab_with_parapets_that_collide_and_faces_that_look_outward() {
        let deck = build(&bridge(), 113, 4.);
        assert!(!deck.drawn.is_empty() && !deck.collision.is_empty());
        assert!(deck.collision.iter().all(|t| t.material == Some(113)));
        // Collision sits only on the parapets: within a metre of the edges and from the surface up to the coping.
        for t in &deck.collision {
            for p in t.pos {
                assert!(p[1].abs() >= 4. - THICK - 1e-9 && p[1].abs() <= 4. + 1e-9, "{p:?}");
                assert!(p[2] >= 10. - SEAT - 1e-9 && p[2] <= 10. - SEAT + PARAPET + 1e-9, "{p:?}");
            }
        }
        // The road's top faces up, the underside down; every normal agrees with its winding (clockwise: the cross
        // product opposes the stored normal).
        for t in deck.drawn.iter().chain(&deck.collision) {
            let (c, n) = (t.normal(), t.normal[0].map(f64::from));
            assert!(c[0] * n[0] + c[1] * n[1] + c[2] * n[2] < -0.99, "{t:?}");
        }
        assert!(deck.drawn.iter().any(|t| t.normal[0][2] < -0.5));
        // The slab's top (two halves, two triangles each, a metre of deck at a time) is told from the copings.
        let tops = deck.drawn.iter().filter(|t| is_slab_top(t, 4.)).count();
        assert_eq!(tops, 4 * 20);
        // Open underneath: nothing lower than the slab.
        assert!(deck.drawn.iter().flat_map(|t| t.pos).all(|p| p[2] >= 10. - SEAT - SLAB - 1e-9));
    }
}
