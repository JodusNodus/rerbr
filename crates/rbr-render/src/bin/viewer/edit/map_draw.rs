//! The map's vector overlay, painted in software: lines, dots, text and the furniture (north arrow, scale bar)
//! over the orthographic backdrop's pixels. Used by the serve `map` command and the window's map mode alike,
//! so humans and agents see the same picture.

/// An RGB colour.
pub type Colour = [u8; 3];

pub const WHITE: Colour = [255, 255, 255];
pub const BLACK: Colour = [0, 0, 0];
pub const DRIVELINE: Colour = [255, 255, 255];
pub const BUILDING: Colour = [255, 150, 40];
pub const CONIFER: Colour = [40, 150, 70];
pub const BROADLEAF: Colour = [110, 210, 100];
pub const SHRUB: Colour = [160, 175, 85];
pub const HEDGE_PLANT: Colour = [60, 225, 120];
pub const COVER_BRACKEN: Colour = [200, 140, 60];
pub const COVER_BRAMBLE: Colour = [170, 130, 170];
pub const COVER_SCRUB: Colour = [120, 170, 70];
pub const FENCE: Colour = [155, 115, 70];
pub const WALL: Colour = [195, 195, 195];
pub const RAIL_YELLOW: Colour = [235, 200, 40];
pub const RAIL_GREY: Colour = [160, 160, 160];
pub const PROP: Colour = [60, 200, 255];
pub const POLE: Colour = [225, 90, 225];
pub const WIRE: Colour = [180, 130, 180];
pub const VERGE: Colour = [105, 165, 95];
pub const REMOVE: Colour = [230, 40, 40];
pub const PATCH: Colour = [90, 160, 255];
pub const TRIM: Colour = [190, 220, 90];
pub const EDIT_GREEN: Colour = [70, 200, 90];

/// The image being drawn: RGB rows from the north-west corner.
pub struct Canvas {
    pub w: u32,
    pub h: u32,
    pub rgb: Vec<u8>,
}

impl Canvas {
    pub fn new(w: u32, h: u32, rgb: Vec<u8>) -> Canvas {
        assert_eq!(rgb.len(), (w * h * 3) as usize);
        Canvas { w, h, rgb }
    }

    fn set(&mut self, x: i64, y: i64, colour: Colour) {
        if x >= 0 && y >= 0 && (x as u32) < self.w && (y as u32) < self.h {
            let i = ((y as u32) * self.w + x as u32) as usize * 3;
            self.rgb[i..i + 3].copy_from_slice(&colour);
        }
    }

    /// A filled disc of radius `r` pixels.
    pub fn disc(&mut self, x: f64, y: f64, r: f64, colour: Colour) {
        let (cx, cy, rr) = (x.round() as i64, y.round() as i64, r.ceil() as i64);
        for dy in -rr..=rr {
            for dx in -rr..=rr {
                if dx * dx + dy * dy <= rr * rr + rr {
                    self.set(cx + dx, cy + dy, colour);
                }
            }
        }
    }

    /// A line `width` pixels wide.
    pub fn line(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, colour: Colour, width: f64) {
        let (dx, dy) = (x1 - x0, y1 - y0);
        let len = dx.hypot(dy).max(1e-9);
        let w = (width.max(1.0) / 2.0).ceil() as i64;
        if w <= 1 {
            let steps = len.ceil() as i64;
            for i in 0..=steps {
                let t = i as f64 / steps as f64;
                self.set((x0 + dx * t).round() as i64, (y0 + dy * t).round() as i64, colour);
            }
            return;
        }
        let (nx, ny) = (-dy / len, dx / len);
        for k in -w..=w {
            let (ox, oy) = (nx * k as f64, ny * k as f64);
            self.line(x0 + ox, y0 + oy, x1 + ox, y1 + oy, colour, 1.0);
        }
    }

    /// A polyline through `points` (pixel pairs), `closed` joins the ends.
    pub fn polyline(&mut self, points: &[[f64; 2]], closed: bool, colour: Colour, width: f64) {
        let n = points.len();
        if n < 2 {
            return;
        }
        let count = if closed { n } else { n - 1 };
        for k in 0..count {
            let (a, b) = (points[k], points[(k + 1) % n]);
            self.line(a[0], a[1], b[0], b[1], colour, width);
        }
    }

    /// Uppercase text at `(x, y)` (the top-left of the first glyph), `scale` times the 5x7 glyphs.
    pub fn text(&mut self, x: f64, y: f64, text: &str, colour: Colour, scale: u32) {
        let (mut cx, s) = (x.round() as i64, scale.max(1) as i64);
        for c in text.to_uppercase().chars() {
            if c == ' ' {
                cx += 6 * s;
                continue;
            }
            if let Some(glyph) = glyph(c) {
                for (row, bits) in glyph.iter().enumerate() {
                    for col in 0..5 {
                        if bits >> (4 - col) & 1 == 1 {
                            for dy in 0..s {
                                for dx in 0..s {
                                    self.set(cx + col as i64 * s + dx, y.round() as i64 + row as i64 * s + dy, colour);
                                }
                            }
                        }
                    }
                }
            }
            cx += 6 * s;
        }
    }

    /// The text's width in pixels at `scale`.
    pub fn text_width(text: &str, scale: u32) -> f64 {
        (text.to_uppercase().chars().count().max(1) as u32 * 6 * scale.max(1)) as f64
    }
}

/// The 5x7 glyph of `c` (rows of 5 bits, bit 4 leftmost), `None` for unsupported characters.
fn glyph(c: char) -> Option<[u8; 7]> {
    Some(match c {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1E],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x1B, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x19, 0x15, 0x13, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x1B, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        ',' => [0x00, 0x00, 0x00, 0x00, 0x0C, 0x04, 0x08],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
        '/' => [0x01, 0x01, 0x02, 0x04, 0x08, 0x10, 0x10],
        ':' => [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x0C, 0x00],
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        _ => return None,
    })
}

use std::collections::HashMap;

use serde_json::{json, Value};

use super::map::{Layer, MapLine, MapView};
use super::objects::Objects;

/// The backdrop's corner label (bottom right): its name, its credit and the OSM credit, and the note (tile gaps,
/// missing OSM squares). Drawn in black with a white face, like the scale bar, so it reads on any backdrop.
/// Unsupported glyphs (`©` rendering as `(C)`) are dropped.
pub fn backdrop_label(
    canvas: &mut Canvas,
    view: &MapView,
    backdrop: super::backdrop::Backdrop,
    osm_on: bool,
    note: &str,
) {
    let mut lines = vec![backdrop.name().to_uppercase()];
    for credit in [backdrop.credit(), if osm_on { super::backdrop::Backdrop::OSM_CREDIT } else { "" }] {
        if !credit.is_empty() {
            lines.push(credit.to_uppercase());
        }
    }
    if !note.is_empty() {
        lines.push(note.to_uppercase());
    }
    let clean = |s: &str| {
        s.replace('©', "(C)")
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || " ., -+/:()".contains(*c))
            .collect::<String>()
    };
    let (w, h) = (f64::from(view.size[0]), f64::from(view.size[1]));
    let mut y = h - 8.0 - lines.len() as f64 * 9.0;
    for line in lines {
        let line = clean(&line);
        let x = w - Canvas::text_width(&line, 1) - 6.0;
        canvas.text(x + 1.0, y + 1.0, &line, BLACK, 1);
        canvas.text(x, y, &line, WHITE, 1);
        y += 9.0;
    }
}

/// A north arrow (top right) and a scale bar (bottom left).
pub fn furniture(canvas: &mut Canvas, view: &MapView) {
    let (w, h) = (f64::from(view.size[0]), f64::from(view.size[1]));
    let (cx, cy) = (w - 36.0, 44.0);
    canvas.disc(cx, cy, 13.0, BLACK);
    canvas.disc(cx, cy, 12.0, WHITE);
    canvas.line(cx, cy + 8.0, cx, cy - 8.0, BLACK, 2.0);
    canvas.text(cx - 3.0, cy - 22.0, "N", WHITE, 2);
    // A bar of a round length (1, 2 or 5 times a power of ten) about 140 px wide.
    let mpp = view.metres_per_pixel();
    let mut length = 10.0;
    for _ in 0..8 {
        if length / mpp > 140.0 {
            break;
        }
        length *= if length.to_string().starts_with('1') {
            2.0
        } else if length.to_string().starts_with('2') {
            2.5
        } else {
            2.0
        };
    }
    let (x0, y0, bar) = (20.0, h - 24.0, length / mpp);
    canvas.line(x0 - 2.0, y0, x0 + bar + 2.0, y0, BLACK, 7.0);
    canvas.line(x0, y0, x0 + bar, y0, WHITE, 5.0);
    canvas.line(x0, y0 - 6.0, x0, y0 + 6.0, WHITE, 2.0);
    canvas.line(x0 + bar, y0 - 6.0, x0 + bar, y0 + 6.0, WHITE, 2.0);
    let label = if length >= 1000.0 { format!("{} KM", length / 1000.0) } else { format!("{length} M") };
    canvas.text(x0, y0 - 22.0, &label, WHITE, 1);
}

/// Draws the layers over `canvas`, counting what is drawn and, for the sidecar, where (capped at 20 000 entries).
#[allow(clippy::too_many_arguments)]
pub fn draw_layers(
    canvas: &mut Canvas,
    view: &MapView,
    line: &MapLine,
    objects: &Objects,
    edits: &rbr_stage_edits::Edits,
    layers: &[Layer],
    drawn: &mut HashMap<String, usize>,
    pixels: &mut Vec<Value>,
) {
    let mut count = |layer: &str, n: usize| *drawn.entry(layer.to_owned()).or_insert(0) += n;
    let on = |l: Layer| layers.contains(&l);
    let px = |e: f64, n: f64| view.pixel(e, n);
    let in_view = |e: f64, n: f64| {
        let [x, y] = px(e, n);
        x >= -50.0 && y >= -50.0 && x < f64::from(view.size[0]) + 50.0 && y < f64::from(view.size[1]) + 50.0
    };
    let mut push = |value: Value| {
        if pixels.len() < 20_000 {
            pixels.push(value);
        }
    };
    if on(Layer::Driveline) {
        let (lo, hi) = line.range();
        let step = if 100.0 / view.metres_per_pixel() >= 40.0 { 100.0 } else { 500.0 };
        let mut s = (lo / step).ceil() * step;
        let mut ticks = 0;
        let mut first = 0.0;
        let mut last = 0.0;
        while s <= hi {
            let [e, n, _, _] = line.pose(s);
            let [e2, n2, _, _] = line.pose((s + step).min(hi));
            let l = (e2 - e).hypot(n2 - n).max(1e-9);
            let (nx, ny) = (-(n2 - n) / l, (e2 - e) / l);
            let [x0, y0] = px(e, n);
            canvas.line(x0 - nx * 6.0, y0 - ny * 6.0, x0 + nx * 6.0, y0 + ny * 6.0, DRIVELINE, 1.0);
            canvas.text(x0 + 8.0, y0 - 12.0, &format!("{}", s as i64), DRIVELINE, 1);
            if ticks == 0 {
                first = s;
            }
            last = s;
            ticks += 1;
            s += step;
        }
        let mut pts = Vec::new();
        let mut s = lo;
        while s <= hi {
            let [e, n, _, _] = line.pose(s);
            pts.push(px(e, n));
            s += 10.0;
        }
        let [e, n, _, _] = line.pose(hi);
        pts.push(px(e, n));
        canvas.polyline(&pts, false, DRIVELINE, 1.5);
        count("driveline", ticks);
        push(json!({"layer": "driveline", "s_range": [first, last]}));
    }
    if on(Layer::Buildings) {
        let mut n = 0;
        for b in &objects.buildings {
            if !b.ring.iter().any(|&[e, nn]| in_view(e, nn)) {
                continue;
            }
            canvas.polyline(&b.ring.iter().map(|&[e, nn]| px(e, nn)).collect::<Vec<_>>(), true, BUILDING, 1.5);
            n += 1;
            let (cx, cy) = b.ring.iter().fold((0.0, 0.0), |(x, y), p| (x + p[0], y + p[1]));
            let k = b.ring.len().max(1) as f64;
            let [x, y] = px(cx / k, cy / k);
            if view.span_m < 800.0 {
                canvas.text(x + 5.0, y - 6.0, &Objects::building_name(b.id), BUILDING, 1);
            }
            push(json!({"layer": "buildings", "id": b.id, "pixel": [x, y], "e": cx / k, "n": cy / k}));
        }
        count("buildings", n);
    }
    // Trees and shrubs (Layer::Trees), hedge plants apart (Layer::Hedges, brighter).
    for (layer, hedges) in [(Layer::Trees, false), (Layer::Hedges, true)] {
        if !on(layer) {
            continue;
        }
        let mut n = 0;
        for t in &objects.plants {
            if (t.source == "hedge") != hedges || !in_view(t.e, t.n) {
                continue;
            }
            let colour = if hedges {
                HEDGE_PLANT
            } else if !t.cover.is_empty() {
                match t.cover.as_str() {
                    "bracken" => COVER_BRACKEN,
                    "bramble" => COVER_BRAMBLE,
                    _ => COVER_SCRUB,
                }
            } else {
                match t.kind.as_str() {
                    "conifer" => CONIFER,
                    "broadleaf" => BROADLEAF,
                    _ => SHRUB,
                }
            };
            let [x, y] = px(t.e, t.n);
            canvas.disc(x, y, (t.crown / view.metres_per_pixel() / 2.0).clamp(1.0, 6.0), colour);
            n += 1;
            push(json!({"layer": "trees", "kind": t.kind, "source": t.source, "pixel": [x, y], "e": t.e, "n": t.n}));
        }
        count(if hedges { "hedges" } else { "trees" }, n);
    }
    // Barrier ways by kind: walls, fences, guard rails.
    if on(Layer::Fences) || on(Layer::Walls) || on(Layer::Rails) {
        let mut n = 0;
        for w in &objects.barriers {
            let layer = if w.kind.contains("guardrail") || w.kind.contains("rail") {
                Layer::Rails
            } else if w.kind.contains("fence") || w.kind.contains("hedge") {
                Layer::Fences
            } else {
                Layer::Walls
            };
            if !on(layer) || !w.line.iter().any(|&[e, nn]| in_view(e, nn)) {
                continue;
            }
            let (colour, width) = match layer {
                Layer::Rails => (RAIL_GREY, 2.0),
                Layer::Fences => (FENCE, 1.5),
                _ => (WALL, 2.0),
            };
            canvas.polyline(&w.line.iter().map(|&[e, nn]| px(e, nn)).collect::<Vec<_>>(), false, colour, width);
            n += 1;
        }
        // The hand lists' own lines.
        if on(Layer::Rails) {
            for r in &objects.rails {
                if !r.line.iter().any(|&[e, nn]| in_view(e, nn)) {
                    continue;
                }
                let colour = if r.detail.contains("yellow") { RAIL_YELLOW } else { RAIL_GREY };
                canvas.polyline(&r.line.iter().map(|&[e, nn]| px(e, nn)).collect::<Vec<_>>(), false, colour, 2.0);
                n += 1;
            }
        }
        if on(Layer::Fences) {
            for f in &objects.fences {
                if !f.line.iter().any(|&[e, nn]| in_view(e, nn)) {
                    continue;
                }
                canvas.polyline(&f.line.iter().map(|&[e, nn]| px(e, nn)).collect::<Vec<_>>(), false, FENCE, 2.0);
                n += 1;
            }
        }
        count("barriers", n);
    }
    if on(Layer::Props) {
        let mut n = 0;
        for p in objects.props.iter().chain(&objects.models) {
            if !in_view(p.e, p.n) {
                continue;
            }
            let [x, y] = px(p.e, p.n);
            if p.exact {
                canvas.disc(x, y, 3.5, WHITE);
            }
            canvas.disc(x, y, 2.0, PROP);
            n += 1;
            if view.span_m < 400.0 {
                canvas.text(x + 5.0, y - 6.0, &p.kind, PROP, 1);
            }
            push(json!({"layer": "props", "kind": p.kind, "pixel": [x, y], "e": p.e, "n": p.n}));
        }
        count("props", n);
    }
    if on(Layer::Poles) {
        let mut n = 0;
        for p in &objects.poles {
            if !in_view(p.e, p.n) {
                continue;
            }
            let [x, y] = px(p.e, p.n);
            canvas.disc(x, y, if p.pylon { 3.5 } else { 2.5 }, POLE);
            n += 1;
            push(json!({"layer": "poles", "pylon": p.pylon, "pixel": [x, y], "e": p.e, "n": p.n}));
        }
        for [le, ln] in &objects.lamps {
            if in_view(*le, *ln) {
                let [x, y] = px(*le, *ln);
                canvas.disc(x, y, 2.0, POLE);
                n += 1;
            }
        }
        for w in &objects.wires {
            if w.iter().any(|p| in_view(p[0], p[1])) {
                canvas.polyline(&w.iter().map(|p| px(p[0], p[1])).collect::<Vec<_>>(), false, WIRE, 1.0);
            }
        }
        count("poles", n);
    }
    if on(Layer::Verge) {
        let mut n = 0;
        for g in objects.tufts.iter().chain(&objects.strips) {
            if !in_view(g.at[0], g.at[1]) {
                continue;
            }
            let [x, y] = px(g.at[0], g.at[1]);
            canvas.disc(x, y, 1.0, VERGE);
            n += 1;
        }
        count("verge", n);
    }
    if on(Layer::Edits) {
        draw_edits(canvas, view, edits, &mut count);
    }
    furniture(canvas, view);
}

/// The edits file's items over the map (always on): markers, discs, polygons and lines. Removal discs draw filled
/// (the overlay draws them as rings); the rest match the overlay's markers.
pub fn draw_edits(
    canvas: &mut Canvas,
    view: &MapView,
    edits: &rbr_stage_edits::Edits,
    count: &mut dyn FnMut(&str, usize),
) {
    use rbr_stage_edits as ed;
    let px = |e: f64, n: f64| view.pixel(e, n);
    let mut n = 0;
    let poly = |canvas: &mut Canvas, polygon: &[[f64; 2]], colour: Colour| {
        canvas.polyline(&polygon.iter().map(|&[e, nn]| px(e, nn)).collect::<Vec<_>>(), true, colour, 1.5);
    };
    for p in &edits.props {
        let [x, y] = px(p.e, p.n);
        canvas.disc(x, y, 3.0, WHITE);
        canvas.disc(x, y, 2.0, PROP);
        n += 1;
    }
    for r in &edits.remove {
        let [x, y] = px(r.e, r.n);
        canvas.disc(x, y, (r.r / view.metres_per_pixel()).max(2.0), REMOVE);
        n += 1;
    }
    for h in &edits.hedges {
        canvas.polyline(&h.line.iter().map(|&[e, nn]| px(e, nn)).collect::<Vec<_>>(), false, EDIT_GREEN, 2.5);
        n += 1;
    }
    for p in &edits.patches {
        poly(canvas, &p.polygon, PATCH);
        n += 1;
    }
    for c in &edits.covers {
        let colour = match c.kind {
            ed::CoverKind::Bracken => COVER_BRACKEN,
            ed::CoverKind::Bramble => COVER_BRAMBLE,
            ed::CoverKind::Scrub => COVER_SCRUB,
        };
        poly(canvas, &c.polygon, colour);
        n += 1;
    }
    for t in &edits.trims {
        poly(canvas, &t.polygon, TRIM);
        n += 1;
    }
    for f in &edits.fences {
        canvas.polyline(&f.line.iter().map(|&[e, nn]| px(e, nn)).collect::<Vec<_>>(), false, FENCE, 2.0);
        n += 1;
    }
    for w in &edits.walls {
        canvas.polyline(&w.line.iter().map(|&[e, nn]| px(e, nn)).collect::<Vec<_>>(), false, WALL, 2.0);
        n += 1;
    }
    for b in edits.building_edits.iter() {
        let [x, y] = px(b.e, b.n);
        canvas.disc(x, y, 3.0, if b.remove { REMOVE } else { BUILDING });
        n += 1;
    }
    for b in &edits.building_adds {
        let [x, y] = px(b.e, b.n);
        canvas.disc(x, y, 3.0, EDIT_GREEN);
        n += 1;
    }
    for t in edits.tree_edits.iter() {
        let [x, y] = px(t.e, t.n);
        canvas.disc(x, y, 2.5, if t.remove { REMOVE } else { BUILDING });
        n += 1;
    }
    for t in &edits.tree_adds {
        let [x, y] = px(t.e, t.n);
        canvas.disc(x, y, 2.5, EDIT_GREEN);
        n += 1;
    }
    count("edits", n);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_marks_its_pixels_and_a_disc_its_neighbourhood() {
        let mut cv = Canvas::new(20, 20, vec![0; 20 * 20 * 3]);
        cv.line(2.0, 2.0, 17.0, 2.0, WHITE, 1.0);
        assert_eq!(&cv.rgb[(2 * 20 + 9) * 3..][..3], WHITE);
        assert_eq!(&cv.rgb[(5 * 20 + 9) * 3..][..3], BLACK);
        cv.disc(10.0, 10.0, 2.0, WHITE);
        assert_eq!(&cv.rgb[(10 * 20 + 10) * 3..][..3], WHITE);
        assert_eq!(&cv.rgb[(10 * 20 + 13) * 3..][..3], BLACK);
    }

    #[test]
    fn text_marks_pixels_and_reports_its_width() {
        let mut cv = Canvas::new(60, 20, vec![0; 60 * 20 * 3]);
        cv.text(2.0, 2.0, "N 100 M", WHITE, 1);
        // The N's left leg and the first 1's bar.
        assert_eq!(&cv.rgb[(2 * 60 + 2) * 3..][..3], WHITE);
        assert!(cv.rgb.contains(&255));
        assert_eq!(Canvas::text_width("N 100 M", 1), 7.0 * 6.0);
        // Lowercase is drawn uppercase: `n` and `N` mark the same pixels.
        let (mut lower, mut upper) =
            (Canvas::new(20, 20, vec![0; 20 * 20 * 3]), Canvas::new(20, 20, vec![0; 20 * 20 * 3]));
        lower.text(2.0, 2.0, "n", WHITE, 1);
        upper.text(2.0, 2.0, "N", WHITE, 1);
        assert_eq!(lower.rgb, upper.rgb);
    }

    #[test]
    fn every_glyph_is_five_wide_and_seven_high() {
        for c in "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789.,-+/;()".chars() {
            if c == ';' {
                assert!(glyph(c).is_none());
                continue;
            }
            let g = glyph(c).unwrap_or_else(|| panic!("{c}"));
            assert!(g.iter().all(|&r| r < 32), "{c}");
        }
    }
}
