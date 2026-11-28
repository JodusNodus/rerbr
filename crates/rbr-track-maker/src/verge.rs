//! The verge painted into the near ground's photo along the paved strip's edges. The summer photo's shoulder is sunlit
//! gravel and the road's own grey a little past the drawn strip, and both show through the road texture's alpha edge as a
//! pale band; the video's verge is damp, dark grass and mud. Each pixel from [`INSIDE`] inside an edge to [`OUTSIDE`]
//! out of it goes towards [`MUD`] times its own (clamped) luminance, fully at the edge and fading out.
use rbr_btb_writer::road::Line;

/// Metres inside the paved edge (under the road texture's fade) and outside it the verge reaches.
const INSIDE: f64 = 0.4;
const OUTSIDE: f64 = 1.2;
/// The verge's colour as multiples of the pixel's luminance, which is held within [`LUMA`] (of 255).
const MUD: [f32; 3] = [0.93, 1.0, 0.56];
const LUMA: (f32, f32) = (40., 70.);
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

fn smooth(t: f64) -> f32 {
    let t = t.clamp(0., 1.) as f32;
    t * t * (3. - 2. * t)
}

/// Paints the verge into the `w` x `h` picture of the square `side` metres from `corner` (east, north of its south-west
/// corner; rows from the north).
pub fn paint(rgba: &mut [u8], w: u32, h: u32, corner: [f64; 2], side: f64, stations: &[Station]) {
    let per_pixel = side / f64::from(w);
    let top = corner[1] + side;
    let reach = INSIDE.max(OUTSIDE) + 12.;
    let mut weight = vec![0f32; (w * h) as usize];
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
                // The edge's weight: full inside the edge, fading over the outside.
                let k = 1. - smooth((t - extent) / OUTSIDE);
                // Stamp a 2 x 2 footprint so stations half a metre apart leave no gaps.
                for (dx, dy) in [(0., 0.), (1., 0.), (0., 1.), (1., 1.)] {
                    let (px, py) = ((x + dx - 0.5).floor(), (y + dy - 0.5).floor());
                    if px >= 0. && py >= 0. && px < f64::from(w) && py < f64::from(h) {
                        let at = (py as u32 * w + px as u32) as usize;
                        weight[at] = weight[at].max(k);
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
    for (p, &k) in rgba.chunks_exact_mut(4).zip(&weight) {
        if k <= 0. {
            continue;
        }
        let c = [f32::from(p[0]), f32::from(p[1]), f32::from(p[2])];
        let luma = (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]).clamp(LUMA.0, LUMA.1);
        for i in 0..3 {
            let target = MUD[i] * luma;
            p[i] = (c[i] + (target - c[i]) * k * STRENGTH).round().clamp(0., 255.) as u8;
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
        paint(&mut rgba, w, h, [0., 0.], 100., &stations(&road, &shift));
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
    }
}
