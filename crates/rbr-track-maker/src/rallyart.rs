//! The pictures of the rally's own props, drawn here (no files): straw for the bales, the time control boards' faces,
//! the banner's cloth. Each is the same on every build.
use rbr_image::Image;

/// A picture's side, texels.
const SIDE: usize = 256;

fn unit(seed: u64, k: u64) -> f64 {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ k.wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    x ^= x >> 31;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 29;
    (x >> 11) as f64 / (1u64 << 53) as f64
}

/// An RGBA picture being painted, `SIDE` square.
struct Canvas {
    rgba: Vec<u8>,
}

impl Canvas {
    fn new(fill: [u8; 3]) -> Canvas {
        Canvas { rgba: [fill[0], fill[1], fill[2], 255].repeat(SIDE * SIDE) }
    }

    /// Blends `colour` over the texel by `cover` (0 to 1); the picture wraps when `wrap`.
    fn blend(&mut self, x: i64, y: i64, colour: [u8; 3], cover: f64, wrap: bool) {
        let side = SIDE as i64;
        let (x, y) = if wrap { (x.rem_euclid(side), y.rem_euclid(side)) } else { (x, y) };
        if !(0..side).contains(&x) || !(0..side).contains(&y) || cover <= 0. {
            return;
        }
        let i = 4 * (y * side + x) as usize;
        for (old, new) in self.rgba[i..i + 3].iter_mut().zip(colour) {
            *old = (f64::from(*old) + (f64::from(new) - f64::from(*old)) * cover.min(1.)).round() as u8;
        }
    }

    /// A stroke from `a` to `b`, `width` texels wide, soft over its last texel.
    fn stroke(&mut self, a: [f64; 2], b: [f64; 2], width: f64, colour: [u8; 3], strength: f64, wrap: bool) {
        let pad = width / 2. + 1.;
        let (x0, x1) = ((a[0].min(b[0]) - pad).floor() as i64, (a[0].max(b[0]) + pad).ceil() as i64);
        let (y0, y1) = ((a[1].min(b[1]) - pad).floor() as i64, (a[1].max(b[1]) + pad).ceil() as i64);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len2 = (dx * dx + dy * dy).max(1e-9);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let (px, py) = (x as f64 + 0.5 - a[0], y as f64 + 0.5 - a[1]);
                let t = ((px * dx + py * dy) / len2).clamp(0., 1.);
                let d = (px - t * dx).hypot(py - t * dy);
                self.blend(x, y, colour, (width / 2. + 0.5 - d).clamp(0., 1.) * strength, wrap);
            }
        }
    }

    /// Fills the convex polygon `pts`.
    fn fill(&mut self, pts: &[[f64; 2]], colour: [u8; 3]) {
        let inside = |p: [f64; 2]| {
            let mut sign = 0.;
            (0..pts.len()).all(|i| {
                let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                let cross = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
                if cross.abs() < 1e-12 {
                    return true;
                }
                let ok = sign == 0. || cross.signum() == sign;
                sign = cross.signum();
                ok
            })
        };
        for y in 0..SIDE {
            for x in 0..SIDE {
                // Four samples a texel, so slanted edges are smooth.
                let cover = [[0.25, 0.25], [0.75, 0.25], [0.25, 0.75], [0.75, 0.75]]
                    .iter()
                    .filter(|o| inside([x as f64 + o[0], y as f64 + o[1]]))
                    .count();
                self.blend(x as i64, y as i64, colour, cover as f64 / 4., false);
            }
        }
    }

    fn rect(&mut self, x: [f64; 2], y: [f64; 2], colour: [u8; 3]) {
        self.fill(&[[x[0], y[0]], [x[1], y[0]], [x[1], y[1]], [x[0], y[1]]], colour);
    }

    /// A disc, or a ring from `inner` out.
    fn disc(&mut self, centre: [f64; 2], inner: f64, outer: f64, colour: [u8; 3]) {
        for y in 0..SIDE {
            for x in 0..SIDE {
                let d = (x as f64 + 0.5 - centre[0]).hypot(y as f64 + 0.5 - centre[1]);
                self.blend(x as i64, y as i64, colour, (outer + 0.5 - d).min(d - inner + 0.5).clamp(0., 1.), false);
            }
        }
    }

    /// `text` in block capitals, `high` texels tall, centred on `centre`.
    fn text(&mut self, text: &str, centre: [f64; 2], high: f64, colour: [u8; 3]) {
        let cell = high / 7.;
        let wide = text.len() as f64 * 6. * cell - cell;
        for (k, ch) in text.chars().enumerate() {
            let x0 = centre[0] - wide / 2. + k as f64 * 6. * cell;
            for (row, bits) in glyph(ch).iter().enumerate() {
                for col in 0..5 {
                    if bits >> (4 - col) & 1 == 1 {
                        let (x, y) = (x0 + col as f64 * cell, centre[1] - high / 2. + row as f64 * cell);
                        // (a hair over the cell, so neighbours leave no seam)
                        self.rect([x - 0.3, x + cell + 0.3], [y - 0.3, y + cell + 0.3], colour);
                    }
                }
            }
        }
    }

    fn image(self) -> Image {
        (SIDE as u32, SIDE as u32, self.rgba)
    }
}

/// A capital's 5 x 7 block, a row a byte (the letters the boards and banners use).
fn glyph(c: char) -> [u8; 7] {
    match c {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        _ => [0; 7],
    }
}

/// Straw's tones, shadow to highlight.
const STRAW: [[u8; 3]; 5] = [[96, 76, 40], [150, 122, 62], [186, 156, 84], [208, 182, 108], [230, 210, 146]];

/// Stalks over a dark ground: `count` strokes whose direction `lie` gives at each place (radians), dark ones first.
fn stalks(canvas: &mut Canvas, seed: u64, count: u64, lie: &dyn Fn([f64; 2]) -> f64, wrap: bool) {
    for k in 0..count {
        let u = |j: u64| unit(seed, 8 * k + j);
        let at = [u(0) * SIDE as f64, u(1) * SIDE as f64];
        let angle = lie(at) + (u(2) - 0.5) * 0.5;
        let half = 6. + 22. * u(3);
        // Later stalks lie on top and catch the light.
        let depth = k as f64 / count as f64;
        let tone = STRAW[((depth * 2.2 + u(4) * 2.8) as usize).min(4)];
        let (dx, dy) = (angle.cos() * half, angle.sin() * half);
        canvas.stroke([at[0] - dx, at[1] - dy], [at[0] + dx, at[1] + dy], 1. + u(5), tone, 0.55 + 0.4 * u(6), wrap);
    }
}

/// A round bale's side, tiling: stalks lying around the bale (along u), the net wrap's faint diamonds over them.
pub fn straw_round() -> Image {
    let mut c = Canvas::new(STRAW[0]);
    stalks(&mut c, 11, 2600, &|_| 0., true);
    let step = SIDE as f64 / 16.;
    for k in 0..32 {
        let x = k as f64 * step;
        for way in [-1., 1.] {
            c.stroke([x, 0.], [x + way * SIDE as f64, SIDE as f64], 0.8, [236, 230, 204], 0.16, true);
        }
    }
    c.image()
}

/// A square bale's side, tiling along u: stalks along the bale, two blue twines along it.
pub fn straw_square() -> Image {
    let mut c = Canvas::new(STRAW[0]);
    stalks(&mut c, 23, 2600, &|_| 0., true);
    for v in [0.3, 0.7] {
        let y = v * SIDE as f64;
        // The twine bites in: a shadow line under it.
        c.stroke([0., y + 2.], [SIDE as f64, y + 2.], 3., [70, 54, 28], 0.6, true);
        c.stroke([0., y], [SIDE as f64, y], 3., [40, 104, 196], 1., true);
    }
    c.image()
}

/// A round bale's end: the stalks rolled around the middle, darker between the layers and at the core.
pub fn straw_end() -> Image {
    let mut c = Canvas::new(STRAW[0]);
    let mid = SIDE as f64 / 2.;
    stalks(&mut c, 37, 2400, &|p| (p[1] - mid).atan2(p[0] - mid) + std::f64::consts::FRAC_PI_2, false);
    for k in 1..9 {
        c.disc([mid, mid], k as f64 * 14. - 0.8, k as f64 * 14. + 0.8, [84, 66, 34]);
    }
    c.disc([mid, mid], 0., 7., [70, 54, 28]);
    c.image()
}

/// A square bale's cut end: the stalks' ends, short and every way.
pub fn straw_cut() -> Image {
    let mut c = Canvas::new(STRAW[1]);
    for k in 0..5200u64 {
        let u = |j: u64| unit(53, 4 * k + j);
        let at = [u(0) * SIDE as f64, u(1) * SIDE as f64];
        let a = u(2) * std::f64::consts::TAU;
        let tone = STRAW[(u(3) * 4.99) as usize];
        c.stroke(at, [at[0] + 2.5 * a.cos(), at[1] + 2.5 * a.sin()], 1.6, tone, 0.8, true);
    }
    c.image()
}

/// A time control board's face (the FIA's standard signs).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    /// The start: a flag.
    Start,
    /// The flying finish: a chequered flag.
    Finish,
    /// The stop point.
    Stop,
    /// The end of the control zone: three black bars on beige.
    ZoneEnd,
    /// A radio point: a black flash on blue (yellow on the warning board).
    Radio,
}

// Deeper than the paint: the stage's daylight lifts and greys a mid red to salmon.
const RED: [u8; 3] = [176, 10, 12];
const YELLOW: [u8; 3] = [246, 200, 20];
const WHITE: [u8; 3] = [240, 240, 236];
const BLACK: [u8; 3] = [20, 20, 22];

/// The board's picture: a white board, its disc yellow on the warning board (`warning`, at the zone's beginning) and
/// red at the control, the sign in it.
pub fn board(face: Face, warning: bool) -> Image {
    let mut c = Canvas::new(WHITE);
    let mid = SIDE as f64 / 2.;
    if face == Face::ZoneEnd {
        c.disc([mid, mid], 0., 112., [222, 200, 150]);
        for k in [-1., 0., 1.] {
            let x = mid + k * 44.;
            c.fill(&[[x - 34., mid + 70.], [x - 10., mid + 70.], [x + 34., mid - 70.], [x + 10., mid - 70.]], BLACK);
        }
        return c.image();
    }
    if face == Face::Radio {
        c.disc([mid, mid], 0., 112., if warning { YELLOW } else { [30, 84, 180] });
        c.disc([mid, mid], 104., 112., BLACK);
        // The flash: two slanted bars meeting in a step.
        c.fill(&[[mid + 30., mid - 78.], [mid + 2., mid - 78.], [mid - 34., mid + 8.], [mid - 2., mid + 8.]], BLACK);
        c.fill(&[[mid + 34., mid - 12.], [mid - 2., mid - 12.], [mid - 30., mid + 80.], [mid - 20., mid + 80.]], BLACK);
        return c.image();
    }
    c.disc([mid, mid], 0., 112., if warning { YELLOW } else { RED });
    c.disc([mid, mid], 104., 112., BLACK);
    match face {
        Face::Stop => c.text("STOP", [mid, mid], 56., if warning { BLACK } else { WHITE }),
        _ => {
            // The staff, then the flag flying to the right of it.
            c.rect([mid - 52., mid - 44.], [mid - 66., mid + 74.], BLACK);
            let (x0, y0, w, h) = (mid - 44., mid - 62., 104., 72.);
            if face == Face::Start {
                // A swallow-tailed flag: a plain rectangle in the red disc read as a no-entry sign.
                let (ink, notch, mid) =
                    (if warning { RED } else { WHITE }, [x0 + 0.68 * w, y0 + h / 2.], [x0, y0 + h / 2.]);
                c.fill(&[[x0, y0], [x0 + w, y0], notch, mid], ink);
                c.fill(&[mid, notch, [x0 + w, y0 + h], [x0, y0 + h]], ink);
            } else {
                c.rect([x0, x0 + w], [y0, y0 + h], WHITE);
                for row in 0..4 {
                    for col in (row % 2..6).step_by(2) {
                        let (x, y) = (x0 + f64::from(col) * w / 6., y0 + f64::from(row) * h / 4.);
                        c.rect([x, x + w / 6.], [y, y + h / 4.], BLACK);
                    }
                }
            }
        }
    }
    c.image()
}

/// A banner's cloth: `word` in white capitals on red, a white band above and below.
pub fn banner(word: &str) -> Image {
    let mut c = Canvas::new(RED);
    let side = SIDE as f64;
    c.rect([0., side], [0., 14.], WHITE);
    c.rect([0., side], [side - 14., side], WHITE);
    // The cloth is four times as long as high: the letters are drawn narrow here and stretch to their shape.
    let cell = side / (text_cells(word) + 2.);
    for (k, ch) in word.chars().enumerate() {
        let x0 = cell * (1. + k as f64 * 6.);
        for (row, bits) in glyph(ch).iter().enumerate() {
            for col in 0..5 {
                if bits >> (4 - col) & 1 == 1 {
                    let (x, y) = (x0 + col as f64 * cell, 46. + row as f64 * 23.5);
                    c.rect([x - 0.3, x + cell + 0.3], [y - 0.3, y + 23.8], WHITE);
                }
            }
        }
    }
    c.image()
}

fn text_cells(word: &str) -> f64 {
    word.len() as f64 * 6. - 1.
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mean(image: &Image) -> [f64; 3] {
        let n = (image.0 * image.1) as f64;
        std::array::from_fn(|k| image.2.chunks_exact(4).map(|p| f64::from(p[k])).sum::<f64>() / n)
    }

    /// `RALLYART_DUMP=DIR` writes every picture there as a PNG, to look at.
    #[test]
    fn the_pictures_are_whole_the_same_each_time_and_in_their_colours() {
        let all: Vec<(&str, Image)> = vec![
            ("straw_round", straw_round()),
            ("straw_square", straw_square()),
            ("straw_end", straw_end()),
            ("straw_cut", straw_cut()),
            ("start_warning", board(Face::Start, true)),
            ("start", board(Face::Start, false)),
            ("finish_warning", board(Face::Finish, true)),
            ("finish", board(Face::Finish, false)),
            ("stop_warning", board(Face::Stop, true)),
            ("stop", board(Face::Stop, false)),
            ("zone_end", board(Face::ZoneEnd, false)),
            ("radio", board(Face::Radio, false)),
            ("radio_warning", board(Face::Radio, true)),
            ("banner_start", banner("START")),
            ("banner_finish", banner("FINISH")),
        ];
        for (name, image) in &all {
            assert_eq!((image.0, image.1, image.2.len()), (256, 256, 256 * 256 * 4), "{name}");
            assert!(image.2.chunks_exact(4).all(|p| p[3] == 255), "{name}: opaque");
            if let Some(dir) = std::env::var_os("RALLYART_DUMP") {
                let path = std::path::Path::new(&dir).join(format!("{name}.png"));
                let mut enc = png::Encoder::new(std::fs::File::create(path).unwrap(), image.0, image.1);
                enc.set_color(png::ColorType::Rgba);
                enc.set_depth(png::BitDepth::Eight);
                enc.write_header().unwrap().write_image_data(&image.2).unwrap();
            }
        }
        assert_eq!(straw_round().2, straw_round().2);
        // Straw is a warm yellow, not grey and not orange.
        for image in [straw_round(), straw_square(), straw_end(), straw_cut()] {
            let [r, g, b] = mean(&image);
            assert!(r > g && g > 1.4 * b && r > 125. && r < 215., "{r} {g} {b}");
        }
        // The control's disc is red, the warning's yellow.
        let at =
            |image: &Image, x: usize, y: usize| -> [u8; 3] { std::array::from_fn(|k| image.2[4 * (y * 256 + x) + k]) };
        assert_eq!(at(&board(Face::Stop, false), 128, 40), RED);
        assert_eq!(at(&board(Face::Stop, true), 128, 40), YELLOW);
        assert_eq!(at(&board(Face::Stop, false), 2, 2), WHITE);
    }
}
