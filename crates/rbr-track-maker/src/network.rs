//! The roads as one network of surfaces: the stage road, the side roads, the junctions' paved ground, the tracks, the
//! survey's drives and the yards. Where one road's edge meets another surface there is no edge: no verge, no soil, no
//! grass. One rule for every road, in place of a list of exceptions to the stage road's verge (the user, 9-10 Dec 2026:
//! "it's clear that we are modelling around our own track, but actually every street that we see on the course should
//! be modelled properly").
use crate::sideroads::Paved;
use crate::verge::{Station, STEP};
use rbr_btb_writer::road::Line;
use std::collections::HashMap;

/// Metres past a station's edge probed for another surface: a junction's long flank tapers to a sliver along the edge
/// (0.2, Theux route 3837 m), and the next 0.6 m.
const PROBES: [f64; 2] = [0.2, 0.6];
/// A yard reaches the edge where both of these lie in it, metres out (the class map's texels are a metre, and it
/// settles a metre or two of meadow along the road, `landclass::Map::settle`).
const YARD_PROBES: [f64; 2] = [0.8, 1.6];
/// Grid cell of the stations' index, metres.
const CELL: f64 = 8.;

/// One way's stations and whether its sides are an edge for others: every way is.
pub struct Network<'a> {
    ways: Vec<Vec<Station>>,
    cells: HashMap<(i64, i64), Vec<(usize, usize)>>,
    pads: Vec<&'a Paved>,
    areas: Vec<Vec<[f64; 2]>>,
}

fn cell(p: [f64; 2]) -> (i64, i64) {
    ((p[0] / CELL).floor() as i64, (p[1] / CELL).floor() as i64)
}

impl<'a> Network<'a> {
    /// `ways` are the stations of each way (the stage road first, its index 0), `pads` the junctions' paved ground and
    /// `areas` other ground worn to a surface (the tracks' mouths' corners, `tracks::corners`), as outlines.
    pub fn new(ways: Vec<Vec<Station>>, pads: Vec<&'a Paved>, areas: Vec<Vec<[f64; 2]>>) -> Self {
        let mut cells = HashMap::<_, Vec<_>>::new();
        for (w, stations) in ways.iter().enumerate() {
            for (i, st) in stations.iter().enumerate() {
                cells.entry(cell(st.centre)).or_default().push((w, i));
            }
        }
        Network { ways, cells, pads, areas }
    }

    /// Whether `p` lies on the strip of a way other than `except`, a junction's paved ground or another area.
    pub fn on(&self, p: [f64; 2], except: Option<usize>) -> bool {
        self.pads.iter().any(|g| g.covers(p[0], p[1]))
            || self.areas.iter().any(|a| crate::yards::inside(a, p))
            || self.on_way(p, except)
    }

    fn on_way(&self, p: [f64; 2], except: Option<usize>) -> bool {
        let (cx, cy) = cell(p);
        (cx - 1..=cx + 1).flat_map(|x| (cy - 1..=cy + 1).map(move |y| (x, y))).any(|c| {
            self.cells.get(&c).is_some_and(|list| {
                list.iter().filter(|(w, _)| Some(*w) != except).any(|&(w, i)| {
                    let st = &self.ways[w][i];
                    let (x, y) = (p[0] - st.centre[0], p[1] - st.centre[1]);
                    let (across, along) = (x * st.normal[0] + y * st.normal[1], x * st.normal[1] - y * st.normal[0]);
                    along.abs() <= STEP / 2. + 1e-9 && (-st.right..=st.left).contains(&across)
                })
            })
        })
    }

    /// Mutes each side of `way`'s `stations` that meets another surface: there the ground beyond the edge is road.
    pub fn open(&self, stations: &mut [Station], way: usize) {
        for st in stations.iter_mut() {
            for (k, extent) in [(0, st.left), (1, -st.right)] {
                if PROBES.iter().any(|&out| self.on(beyond(st, extent, out), Some(way))) {
                    st.paint[k] = false;
                }
            }
        }
    }

    /// `way`'s stations that are an edge at all: those whose centre lies on no other surface (a side road's first
    /// metres lie under the stage road).
    pub fn own(&self, stations: Vec<Station>, way: usize) -> Vec<Station> {
        stations.into_iter().filter(|st| !self.on(st.centre, Some(way))).collect()
    }
}

/// The stations of a strip `width` wide along `points` (none for fewer than two).
pub fn strip(points: &[[f64; 2]], width: f64) -> Option<Vec<Station>> {
    let p: Vec<[f64; 3]> = points.iter().map(|q| [q[0], q[1], 0.]).collect();
    let n = p.len();
    (n >= 2).then(|| crate::verge::stations(&Line::new(p.clone(), vec![width; n]), &Line::new(p, vec![0.; n])))
}

/// The arcs along `stations` (left, right) where a side is muted, each widened by `pad` metres either way.
pub fn muted(stations: &[Station], pad: f64) -> [Vec<[f64; 2]>; 2] {
    std::array::from_fn(|k| {
        let mut runs: Vec<[f64; 2]> = Vec::new();
        for (i, _) in stations.iter().enumerate().filter(|(_, st)| !st.paint[k]) {
            let s = i as f64 * STEP;
            match runs.last_mut() {
                Some(r) if s - r[1] <= STEP + 2. * pad => r[1] = s + pad,
                _ => runs.push([s - pad, s + pad]),
            }
        }
        runs
    })
}

/// The point `out` metres past the edge at `extent` (left positive) of `st`.
fn beyond(st: &Station, extent: f64, out: f64) -> [f64; 2] {
    [0, 1].map(|c| st.centre[c] + st.normal[c] * (extent + out * extent.signum()))
}

/// Mutes each side of `stations` along which a yard (`yard`, the class map's) reaches the edge: the grass band was
/// painted over the drive between a house and the asphalt (Theux route 4901 m, Street View's concrete drive).
pub fn open_yards(stations: &mut [Station], yard: &dyn Fn(f64, f64) -> bool) {
    for st in stations.iter_mut() {
        for (k, extent) in [(0, st.left), (1, -st.right)] {
            if YARD_PROBES.iter().all(|&out| {
                let p = beyond(st, extent, out);
                yard(p[0], p[1])
            }) {
                st.paint[k] = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn road(points: &[[f64; 2]], width: f64) -> Vec<Station> {
        strip(points, width).unwrap()
    }

    #[test]
    fn an_edge_that_meets_another_road_or_a_yard_has_no_verge_and_the_rest_keeps_it() {
        // A stage road along x, 6 m wide; a lane 4 m wide leaving it to the north at x = 50.
        let stage = road(&[[0., 0.], [100., 0.]], 6.);
        let lane = road(&[[50., 0.], [50., 40.]], 4.);
        let yard = |e: f64, n: f64| (70. ..80.).contains(&e) && n < -3. && n > -10.;
        let net = Network::new(vec![stage.clone(), lane.clone()], Vec::new(), Vec::new());
        let mut s = stage;
        net.open(&mut s, 0);
        open_yards(&mut s, &yard);
        let at = |x: f64| &s[(x / STEP) as usize];
        // Across the lane's mouth the north side is open, the south side painted; past it both painted.
        assert_eq!(at(50.).paint, [false, true]);
        assert_eq!(at(30.).paint, [true, true]);
        // Along the yard the south side is open.
        assert_eq!(at(75.).paint, [true, false]);
        // The lane's stations under the stage road are no edge; past it both its sides are painted.
        let mut own = net.own(lane, 1);
        assert!(own.iter().all(|st| st.centre[1] > 3.));
        net.open(&mut own, 1);
        assert!(own.iter().filter(|st| st.centre[1] > 4.).all(|st| st.paint == [true, true]));
        // The muted arcs: the mouth on the left, the yard on the right.
        let [left, right] = muted(&s, 1.);
        assert!(left.len() == 1 && left[0][0] > 44. && left[0][1] < 56., "{left:?}");
        assert!(right.len() == 1 && right[0][0] > 68. && right[0][1] < 82., "{right:?}");
    }
}
