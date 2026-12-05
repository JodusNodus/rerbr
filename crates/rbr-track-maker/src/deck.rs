//! A bridge drawn: the deck as a slab under the road surface with a parapet along each edge, open underneath so the
//! valley shows. The ground the car meets stays the causeway of `bridge::height`; the parapets are added to the
//! collision so the car cannot leave the deck sideways and fall into the stream.
//!
//! Chevron's two bridges (the onboard video, 2024): masonry parapets with a coping, about a metre high, a green steel
//! railing on parts; the deck's returns in the point cloud show no parapet above the road surface (class 10 holds the
//! whole structure, 0.3 m under the road to its level), so the height is the video's and the tidy standard one. The
//! edits' `parapets` ([`sides`]) put a steel railing on a side instead (it keeps the parapet's collision) or leave it open.
use crate::bridge::Bridge;
use rbr_btb_writer::geometry::Triangle;
use rbr_stage_edits::{self as ed, ParapetType};

/// The slab's top lies this far under the deck's height (the road surface follows it to a centimetre or two, the
/// ribbon floats 2 cm over that), metres: flat along the edges, not as ragged as the surface's cross-section.
const SEAT: f64 = 0.1;
/// The slab's thickness at its edge, metres (an arch's crown is thinner than its haunches; one number).
const SLAB: f64 = 0.6;
/// The parapet's height over the road surface and its thickness, metres.
const PARAPET: f64 = 0.9;
const THICK: f64 = 0.35;
/// A railing: its square posts' side and the rows (about a metre apart) between two posts, the rails' heights and radius,
/// and how far its line stands in from the deck's edge, metres.
const RAIL_POST: f64 = 0.08;
const RAIL_POST_EVERY: usize = 2;
const RAILS: [f64; 3] = [0.35, 0.68, 1.0];
const RAIL_TUBE: f64 = 0.03;
const RAIL_INSET: f64 = 0.1;
/// A railing's colour without one named: weathered green steel (the video's, Chevron s7810).
pub const RAILING_GREEN: [u8; 3] = [0x3f, 0x6b, 0x4a];

/// What a deck carries along its left and right edges (as driven) and a railing's colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sides {
    pub kinds: [ParapetType; 2],
    pub colour: [u8; 3],
}

impl Default for Sides {
    fn default() -> Self {
        Sides { kinds: [ParapetType::Stone; 2], colour: RAILING_GREEN }
    }
}

/// Each bridge's sides from the edits' `parapets` (an entry names the bridge whose deck point lies nearest its point,
/// within [`ed::PARAPET_RADIUS`]; a later entry wins), and the entries that named none.
pub fn sides(bridges: &[Bridge], parapets: &[ed::Parapet]) -> (Vec<Sides>, Vec<usize>) {
    let mut out = vec![Sides::default(); bridges.len()];
    let mut unmatched = Vec::new();
    for (k, p) in parapets.iter().enumerate() {
        let near = bridges
            .iter()
            .enumerate()
            .map(|(i, b)| (i, b.deck.points.iter().map(|q| (q[0] - p.e).hypot(q[1] - p.n)).fold(f64::MAX, f64::min)))
            .filter(|(_, d)| *d <= ed::PARAPET_RADIUS)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        match near {
            Some((i, _)) => {
                let colour = p.colour.as_deref().and_then(ed::hex_rgb).unwrap_or(RAILING_GREEN);
                out[i] = Sides { kinds: [p.left, p.right], colour };
            }
            None => unmatched.push(k),
        }
    }
    (out, unmatched)
}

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
    /// The railings' posts and rails, in `colour`.
    pub railing: Vec<Triangle>,
    pub colour: [u8; 3],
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

/// The deck of `bridge`: a section every deck-line point (a metre), the parapets' collision on `wall` (a surface id),
/// each side as `sides` has it. UVs repeat every `period` metres.
pub fn build(bridge: &Bridge, wall: u32, period: f64, sides: &Sides) -> Deck {
    let line = &bridge.deck;
    let (mut drawn, mut collision, mut railing) = (Vec::new(), Vec::new(), Vec::new());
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
            let kind = sides.kinds[side];
            if kind == ParapetType::None {
                continue;
            }
            if kind == ParapetType::Railing {
                let at = |p: P, h: f64| [p[0] + inward[0] * RAIL_INSET, p[1] + inward[1] * RAIL_INSET, p[2] + h];
                for h in RAILS {
                    crate::lines::tube(&mut railing, at(e0, h), at(e1, h), RAIL_TUBE, RAIL_TUBE, 6, false, None);
                }
            }
            // Parapet: from the edge `THICK` inward, up to the coping; faces out, in, up, drawn (stone) and colliding.
            let step = |p: P| [p[0] + inward[0] * THICK, p[1] + inward[1] * THICK, p[2]];
            let (i0, i1) = (step(e0), step(e1));
            let (t0, t1, j0, j1) = (lift(e0, PARAPET), lift(e1, PARAPET), lift(i0, PARAPET), lift(i1, PARAPET));
            let uv_wall =
                [[0., u0], [PARAPET as f32 / period as f32, u0], [PARAPET as f32 / period as f32, u1], [0., u1]];
            let uv_top = [[0., u0], [THICK as f32 / period as f32, u0], [THICK as f32 / period as f32, u1], [0., u1]];
            for (faces, material) in [(&mut drawn, None), (&mut collision, Some(wall))] {
                if material.is_none() && kind == ParapetType::Railing {
                    continue;
                }
                faces.extend(quad([e0, t0, t1, e1], uv_wall, out, material));
                faces.extend(quad([i0, j0, j1, i1], uv_wall, inward, material));
                faces.extend(quad([t0, j0, j1, t1], uv_top, up, material));
            }
        }
    }
    // A railing's square posts, every [`RAIL_POST_EVERY`] rows and at both ends.
    let last = rows.len() - 1;
    for (_, row) in rows.iter().enumerate().filter(|(i, _)| i % RAIL_POST_EVERY == 0 || *i == last) {
        for (k, (edge, side)) in [(row.left, 1.), (row.right, -1.)].into_iter().enumerate() {
            if sides.kinds[k] != ParapetType::Railing {
                continue;
            }
            let d = RAIL_INSET * side;
            let foot = [edge[0] - row.normal[0] * d, edge[1] - row.normal[1] * d, edge[2]];
            let top = lift(foot, RAILS[2] + RAIL_TUBE);
            crate::lines::tube(
                &mut railing,
                foot,
                top,
                RAIL_POST / 2f64.sqrt(),
                RAIL_POST / 2f64.sqrt(),
                4,
                true,
                None,
            );
        }
    }
    // The ends: a cap on each parapet, so the wall has no open end to catch a wheel's ray.
    for (row, sign) in [(&rows[0], -1.), (&rows[rows.len() - 1], 1.)] {
        let t = [row.normal[1] * sign, -row.normal[0] * sign, 0.];
        for (k, (edge, side)) in [(row.left, 1.), (row.right, -1.)].into_iter().enumerate() {
            let kind = sides.kinds[k];
            if kind == ParapetType::None {
                continue;
            }
            let inner = [edge[0] - row.normal[0] * side * THICK, edge[1] - row.normal[1] * side * THICK, edge[2]];
            let cap = [edge, lift(edge, PARAPET), lift(inner, PARAPET), inner];
            let uv = [[0., 0.], [0., 1.], [1., 1.], [1., 0.]];
            if kind == ParapetType::Stone {
                drawn.extend(quad(cap, uv, t, None));
            }
            collision.extend(quad(cap, uv, t, Some(wall)));
        }
    }
    Deck { drawn, collision, railing, colour: sides.colour }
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
        let deck = build(&bridge(), 113, 4., &Sides::default());
        assert!(deck.railing.is_empty());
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

    #[test]
    fn a_railing_keeps_the_parapets_collision_and_an_open_side_has_none() {
        let stone = build(&bridge(), 113, 4., &Sides::default());
        let sides = Sides { kinds: [ParapetType::Railing, ParapetType::None], colour: [1, 2, 3] };
        let deck = build(&bridge(), 113, 4., &sides);
        assert_eq!(deck.colour, [1, 2, 3]);
        // The left (+y) collides as the stone parapet did, the right not at all.
        let left = |ts: &[Triangle]| ts.iter().filter(|t| t.pos.iter().all(|p| p[1] > 0.)).cloned().collect::<Vec<_>>();
        assert_eq!(left(&deck.collision), left(&stone.collision));
        assert!(deck.collision.iter().all(|t| t.pos.iter().all(|p| p[1] > 0.)));
        // No stone above the slab, and the railing stands on the left: posts every 2 m (11 of them over 20 m) and
        // three rails, the top one at 1 m.
        assert!(deck.drawn.iter().flat_map(|t| t.pos).all(|p| p[2] <= 10. - SEAT + 1e-9));
        assert!(deck.railing.iter().flat_map(|t| t.pos).all(|p| (p[1] - (4. - RAIL_INSET)).abs() < 0.07));
        let top = deck.railing.iter().flat_map(|t| t.pos).map(|p| p[2]).fold(f64::MIN, f64::max);
        assert!((top - (10. - SEAT + 1.0 + RAIL_TUBE)).abs() < 1e-6, "{top}");
        assert_eq!(deck.railing.len(), 20 * 3 * 6 * 2 + 11 * 4 * 4);
    }

    #[test]
    fn a_parapet_entry_names_the_bridge_within_its_reach() {
        let far = Bridge { deck: Line::new(vec![[500., 0., 10.], [520., 0., 10.]], vec![8.; 2]), half: 4., depth: 3. };
        let entry =
            |e: f64| ed::Parapet { e, n: 5., left: ParapetType::Railing, right: ParapetType::Stone, colour: None };
        let (sides, unmatched) = sides(&[bridge(), far], &[entry(10.), entry(540.), entry(200.)]);
        assert_eq!(sides[0].kinds, [ParapetType::Railing, ParapetType::Stone]);
        assert_eq!((sides[1].kinds[0], sides[1].colour), (ParapetType::Railing, RAILING_GREEN));
        assert_eq!(unmatched, [2]);
    }
}
