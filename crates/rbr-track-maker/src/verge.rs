//! The verge painted into the near ground's photo along the paved strip's edges. The summer photo's shoulder is sunlit
//! gravel and the road's own grey a little past the drawn strip, and both show through the road texture's alpha edge as a
//! pale band; the video's verge is damp, dark grass and mud. Under crowns each pixel from [`INSIDE`] inside an edge to
//! [`OUTSIDE`] out of it goes towards [`MUD`] times its own (clamped) luminance, fully at the edge and fading out. Along
//! every edge lies a band of soil ([`SOIL`]) that the grass breaks through in clumps.
use crate::maths::smoothstep_unit_f32 as smooth;
use rbr_btb_writer::road::Line;

/// Metres inside the paved edge (under the road texture's fade) and outside it the verge reaches.
const INSIDE: f64 = 0.6;
const OUTSIDE: f64 = 1.2;
/// The verge's colour as multiples of the pixel's luminance, which is held within [`LUMA`] (of 255); also the hue of a
/// lane's grass crown (`road`).
pub(crate) const MUD: [f32; 3] = [0.9, 1.0, 0.62];
const LUMA: (f32, f32) = (8., 52.);
/// The soil along the paved edge, whatever grows beside it: its colour in the open and under crowns (display colours;
/// damp and darker in the shade), the metres outside the edge it reaches (the least, and the most where it lies wide,
/// in stretches of some metres), and how much of the way a pixel goes to it. Grass reaches the asphalt through it in
/// clumps. The road texture's edge lets it show over the tarmac's outer decimetres ([`crate::roadwear::edge`]).
///
/// Street View, Theux route 1920 and 2025 m: a band of brown soil 0.2 to 0.8 m wide between the asphalt and the grass,
/// tufts growing through it. Ours was the field's green to the edge with a warm tint (in the open) and a dark olive
/// strip under the road texture's fringe: a clean lawn against an outlined road. With the ground's materials the picture
/// only tints the soil's own (`detail::SOIL_LOOK`, by the renderer's power of about 0.15); (108, 86, 62) and
/// (70, 56, 40) were lighter and more orange than Street View's soil.
const SOIL: [[f32; 3]; 2] = [[76., 65., 54.], [56., 48., 39.]];
const SOIL_OUT: (f64, f64) = (0.12, 0.8);
const SOIL_STRENGTH: f32 = 0.9;
/// How much of the way to the verge colour a pixel goes at the edge.
const STRENGTH: f32 = 0.8;
/// Metres between the stations along the line.
pub const STEP: f64 = 0.5;

/// One station: the centre, the unit normal to the left, and the paved strip's extent to the left and right of the centre.
#[derive(Clone, Copy, Debug)]
pub struct Station {
    pub centre: [f64; 2],
    pub normal: [f64; 2],
    pub left: f64,
    pub right: f64,
    /// Whether the verge is painted on the left and on the right (not beside a gutter, [`mute`]).
    pub paint: [bool; 2],
}

/// The stations every [`STEP`] along `road` (width the paved strip's), its middle shifted by `shift`'s width to the left,
/// as the ribbon has it.
pub fn stations(road: &Line, shift: &Line) -> Vec<Station> {
    let length = road.length();
    let n = (length / STEP).floor() as usize + 1;
    (0..n)
        .map(|i| {
            let s = (i as f64 * STEP).min(length);
            let (a, b) = (road.sample((s - 1.).max(0.)).0, road.sample((s + 1.).min(length)).0);
            let heading = (b[1] - a[1]).atan2(b[0] - a[0]);
            let (centre, half, shifted) = (road.sample(s).0, road.width_along(s) / 2., shift.width_along(s));
            Station {
                centre: [centre[0], centre[1]],
                normal: [-heading.sin(), heading.cos()],
                left: half + shifted,
                right: half - shifted,
                paint: [true; 2],
            }
        })
        .collect()
}

/// Stops the verge on one side of `stations` from arc `a` to `b` (a gutter lies there).
pub fn mute(stations: &mut [Station], left: bool, a: f64, b: f64) {
    for (i, st) in stations.iter_mut().enumerate() {
        if (a..=b).contains(&(i as f64 * STEP)) {
            st.paint[usize::from(!left)] = false;
        }
    }
}

/// Metres outside the paved edge the soil band reaches at `(e, n)`: stretches of some metres where it lies wide, the
/// least between them. No fine sward grows on it ([`crate::meadow`]).
pub fn soil_reach(e: f64, n: f64) -> f64 {
    let wide = crate::leaffall::noise(12, e, n, 0.18) * 0.6 + crate::leaffall::noise(13, e, n, 0.5) * 0.4;
    SOIL_OUT.0 + (SOIL_OUT.1 - SOIL_OUT.0) * f64::from(smooth((wide - 0.35) / 0.4))
}

/// Whether the verge is painted at arc `s` on the side `p` lies at (true past the stations' end).
pub fn painted(stations: &[Station], s: f64, p: [f64; 2]) -> bool {
    stations.get((s / STEP).round() as usize).is_none_or(|st| {
        let left = (p[0] - st.centre[0]) * st.normal[0] + (p[1] - st.centre[1]) * st.normal[1] >= 0.;
        st.paint[usize::from(!left)]
    })
}

/// Grid cell of [`Edges`], metres.
const EDGES_CELL: f64 = 8.;

/// Stations' painted edges looked up by place: a point's distance past the nearest one (the side roads', whose ground
/// takes the edge's soil as the stage road's does).
pub struct Edges<'a> {
    stations: &'a [Station],
    cells: std::collections::HashMap<(i64, i64), Vec<usize>>,
}

impl<'a> Edges<'a> {
    pub fn new(stations: &'a [Station]) -> Self {
        let mut cells = std::collections::HashMap::<_, Vec<usize>>::new();
        for (i, st) in stations.iter().enumerate() {
            cells.entry(Self::cell(st.centre)).or_default().push(i);
        }
        Edges { stations, cells }
    }

    fn cell(p: [f64; 2]) -> (i64, i64) {
        ((p[0] / EDGES_CELL).floor() as i64, (p[1] / EDGES_CELL).floor() as i64)
    }

    /// Metres past the paved edge of the nearest station (negative inside) on the side `p` lies; none on an unpainted
    /// side, beyond a line's end or over [`EDGES_CELL`] from every station.
    pub fn clearance(&self, p: [f64; 2]) -> Option<f64> {
        let (cx, cy) = Self::cell(p);
        let near = (cx - 1..=cx + 1).flat_map(|x| (cy - 1..=cy + 1).map(move |y| (x, y)));
        let st = near.flat_map(|c| self.cells.get(&c).into_iter().flatten()).map(|&i| &self.stations[i]).min_by(
            |a, b| {
                let d = |s: &Station| (s.centre[0] - p[0]).hypot(s.centre[1] - p[1]);
                d(a).total_cmp(&d(b))
            },
        )?;
        let (x, y) = (p[0] - st.centre[0], p[1] - st.centre[1]);
        let (across, along) = (x * st.normal[0] + y * st.normal[1], x * st.normal[1] - y * st.normal[0]);
        let left = across >= 0.;
        (along.abs() <= STEP && st.paint[usize::from(!left)]).then(|| {
            if left {
                across - st.left
            } else {
                -across - st.right
            }
        })
    }
}

/// Paints the verge into the `w` x `h` picture of the square `side` metres from `corner` (east, north of its south-west
/// corner; rows from the north); `wood` is the crowns' weight per pixel (none: open ground).
pub fn paint(rgba: &mut [u8], w: u32, h: u32, corner: [f64; 2], side: f64, stations: &[Station], wood: Option<&[f32]>) {
    let per_pixel = side / f64::from(w);
    let top = corner[1] + side;
    let reach = INSIDE.max(OUTSIDE) + 12.;
    // Signed distance past the paved edge of the nearest stamp (negative inside).
    let mut dist = vec![f32::INFINITY; (w * h) as usize];
    let mut any = false;
    for st in stations {
        let c = st.centre;
        if c[0] < corner[0] - reach || c[0] > corner[0] + side + reach || c[1] < corner[1] - reach || c[1] > top + reach
        {
            continue;
        }
        for (sign, extent, _) in [(1., st.left, st.paint[0]), (-1., st.right, st.paint[1])].into_iter().filter(|e| e.2)
        {
            let mut t = extent - INSIDE;
            while t <= extent + OUTSIDE {
                let off = sign * t;
                let (e, n) = (c[0] + st.normal[0] * off, c[1] + st.normal[1] * off);
                let (x, y) = ((e - corner[0]) / per_pixel, (top - n) / per_pixel);
                let d = (t - extent) as f32;
                // Stamp a 2 x 2 footprint so stations half a metre apart leave no gaps.
                for (dx, dy) in [(0., 0.), (1., 0.), (0., 1.), (1., 1.)] {
                    let (px, py) = ((x + dx - 0.5).floor(), (y + dy - 0.5).floor());
                    if px >= 0. && py >= 0. && px < f64::from(w) && py < f64::from(h) {
                        let at = (py as u32 * w + px as u32) as usize;
                        dist[at] = dist[at].min(d);
                        any = true;
                    }
                }
                t += per_pixel * 0.5;
            }
        }
    }
    if !any {
        return;
    }
    for (i, (p, &d)) in rgba.chunks_exact_mut(4).zip(&dist).enumerate() {
        if !d.is_finite() {
            continue;
        }
        let c = [f32::from(p[0]), f32::from(p[1]), f32::from(p[2])];
        let under = wood.map_or(0., |wood| wood[i].clamp(0., 1.));
        let k = (1. - smooth(f64::from(d) / OUTSIDE)) * under;
        let luma = (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]).clamp(LUMA.0, LUMA.1);
        let mut out = c;
        for j in 0..3 {
            out[j] = c[j] + (MUD[j] * luma - c[j]) * k * STRENGTH;
        }
        let (e, n) = (
            corner[0] + f64::from(i as u32 % w) * per_pixel + per_pixel / 2.,
            top - f64::from(i as u32 / w) * per_pixel - per_pixel / 2.,
        );
        let noise = |seed, freq| crate::leaffall::noise(seed, e, n, freq);
        let d = f64::from(d);
        // Under the road texture's fringe all soil; outside it a band of a wandering width, broken by grass clumps.
        let band = if d <= 0. {
            1. - smooth((-d - INSIDE + 0.15) / 0.15)
        } else {
            (1. - smooth(d / soil_reach(e, n))) * (1. - 0.85 * smooth((noise(11, 0.9) - 0.5) / 0.2))
        };
        let tone = 0.82 + 0.36 * noise(14, 2.5) as f32;
        for j in 0..3 {
            let soil = (SOIL[0][j] + (SOIL[1][j] - SOIL[0][j]) * under) * tone;
            out[j] += (soil - out[j]) * band * SOIL_STRENGTH;
        }
        for j in 0..3 {
            p[j] = out[j].round().clamp(0., 255.) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_edges_go_dark_the_middle_and_far_field_stay() {
        // A straight road along the picture's x at n = 50, 6 m wide, in a 100 m picture of 1 m pixels.
        let road = Line::new(vec![[-20., 50., 0.], [120., 50., 0.]], vec![6., 6.]);
        let shift = Line::new(vec![[-20., 50., 0.], [120., 50., 0.]], vec![0., 0.]);
        let (w, h) = (100, 100);
        let mut rgba = [200u8, 200, 200, 255].repeat((w * h) as usize);
        paint(&mut rgba, w, h, [0., 0.], 100., &stations(&road, &shift), Some(&vec![1.; (w * h) as usize]));
        let px = |n: f64| {
            let y = (100. - n) as usize;
            let at = (y * w as usize + 50) * 4;
            [rgba[at], rgba[at + 1], rgba[at + 2]]
        };
        // The edge at n = 53 (row 47): dark and warm; the centre and 10 m out untouched.
        let edge = px(53.);
        assert!(edge[1] < 100 && edge[2] < edge[1], "{edge:?}");
        assert_eq!(px(50.), [200, 200, 200]);
        assert_eq!(px(63.), [200, 200, 200]);
        assert_eq!(px(37.), [200, 200, 200]);
        assert!(px(47.)[1] < 100, "{:?}", px(47.));
        // In the open, on 0.25 m pixels: soil just outside the edge (most of the field's green gone) where the band lies
        // wide, the field's green where it is narrow or a clump grows, the field beyond.
        let (w, h) = (400, 400);
        let mut open = [60u8, 110, 50, 255].repeat((w * h) as usize);
        paint(&mut open, w, h, [0., 0.], 100., &stations(&road, &shift), None);
        let row = |n: f64| -> Vec<[u8; 3]> {
            let from = ((100. - n) * 4.) as usize * w as usize * 4;
            open[from..from + w as usize * 4].chunks_exact(4).map(|p| [p[0], p[1], p[2]]).collect()
        };
        let edge = row(53.3);
        assert!(edge.iter().any(|p| p[1] < p[0] + 20) && edge.iter().any(|p| p[1] > p[0] + 40), "{:?}", &edge[..8]);
        assert!(row(56.).iter().all(|p| *p == [60, 110, 50]));
    }

    #[test]
    fn edges_measure_past_the_painted_side_and_not_past_the_end() {
        // A road along x at n = 50, 6 m wide, from e = 0 to 20, its left side unpainted from 10 m.
        let road = Line::new(vec![[0., 50., 0.], [20., 50., 0.]], vec![6., 6.]);
        let shift = Line::new(vec![[0., 50., 0.], [20., 50., 0.]], vec![0., 0.]);
        let mut stations = stations(&road, &shift);
        mute(&mut stations, true, 10., 20.);
        let edges = Edges::new(&stations);
        let at = |e: f64, n: f64| edges.clearance([e, n]);
        assert!((at(5., 54.).unwrap() - 1.).abs() < 1e-9 && (at(5., 45.).unwrap() - 2.).abs() < 1e-9);
        assert!((at(5., 51.).unwrap() + 2.).abs() < 1e-9);
        assert_eq!(at(15., 54.), None);
        assert!(at(15., 46.).is_some());
        assert_eq!(at(25., 50.), None);
    }
}
