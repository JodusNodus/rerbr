//! The lettering on a made tyre's wall (ours): capitals as strokes, so a wall map draws them at any size by the
//! distance to the nearest stroke. Only the letters the walls' words use.

/// A stroke's corners, in ems: `x` from the letter's left, `y` up from its foot to 1 at its top.
type Stroke = Vec<[f32; 2]>;

/// An ellipse's arc as a stroke: centre, radii, from and to in degrees (counter-clockwise from `+x`).
fn arc(centre: [f32; 2], radii: [f32; 2], from: f32, to: f32) -> Stroke {
    let steps = ((to - from).abs() / 18.0).ceil().max(1.0) as usize;
    (0..=steps)
        .map(|k| {
            let (sin, cos) = (from + (to - from) * k as f32 / steps as f32).to_radians().sin_cos();
            [centre[0] + radii[0] * cos, centre[1] + radii[1] * sin]
        })
        .collect()
}

/// A stem with a bowl from `top` down to `bottom`, `reach` wide (P's, and B's and R's parts).
fn bowl(top: f32, bottom: f32, reach: f32) -> Stroke {
    let (middle, half) = ((top + bottom) / 2.0, (top - bottom) / 2.0);
    let mut stroke = vec![[0.0, top]];
    stroke.extend(arc([reach - half, middle], [half, half], 90.0, -90.0));
    stroke.push([0.0, bottom]);
    stroke
}

/// The strokes of `letter` and its width, ems; `None` for a letter the walls do not use (a space is 0.4 wide).
fn glyph(letter: char) -> Option<(Vec<Stroke>, f32)> {
    let stem = || vec![[0.0, 0.0], [0.0, 1.0]];
    Some(match letter {
        'A' => (vec![vec![[0.0, 0.0], [0.3, 1.0], [0.6, 0.0]], vec![[0.11, 0.36], [0.49, 0.36]]], 0.6),
        'B' => (vec![stem(), bowl(1.0, 0.52, 0.52), bowl(0.52, 0.0, 0.58)], 0.58),
        'C' => (vec![arc([0.32, 0.5], [0.32, 0.5], 50.0, 310.0)], 0.56),
        'D' => {
            let mut round = vec![[0.0, 1.0], [0.24, 1.0]];
            round.extend(arc([0.24, 0.5], [0.34, 0.5], 90.0, -90.0));
            round.push([0.0, 0.0]);
            (vec![stem(), round], 0.58)
        }
        'E' => (vec![vec![[0.52, 1.0], [0.0, 1.0], [0.0, 0.0], [0.52, 0.0]], vec![[0.0, 0.52], [0.42, 0.52]]], 0.52),
        'G' => {
            let mut round = arc([0.32, 0.5], [0.32, 0.5], 50.0, 335.0);
            round.extend([[0.61, 0.46], [0.36, 0.46]]);
            (vec![round], 0.61)
        }
        'L' => (vec![vec![[0.0, 1.0], [0.0, 0.0], [0.5, 0.0]]], 0.5),
        'M' => (vec![vec![[0.0, 0.0], [0.0, 1.0], [0.36, 0.3], [0.72, 1.0], [0.72, 0.0]]], 0.72),
        'N' => (vec![vec![[0.0, 0.0], [0.0, 1.0], [0.58, 0.0], [0.58, 1.0]]], 0.58),
        'O' => (vec![arc([0.32, 0.5], [0.32, 0.5], 0.0, 360.0)], 0.64),
        'P' => (vec![stem(), bowl(1.0, 0.46, 0.56)], 0.56),
        'R' => (vec![stem(), bowl(1.0, 0.48, 0.56), vec![[0.26, 0.48], [0.58, 0.0]]], 0.58),
        'S' => {
            let mut bends = arc([0.29, 0.74], [0.27, 0.26], 30.0, 270.0);
            bends.extend(arc([0.29, 0.24], [0.29, 0.24], 90.0, -150.0));
            (vec![bends], 0.58)
        }
        'T' => (vec![vec![[0.0, 1.0], [0.6, 1.0]], vec![[0.3, 1.0], [0.3, 0.0]]], 0.6),
        'V' => (vec![vec![[0.0, 1.0], [0.3, 0.0], [0.6, 1.0]]], 0.6),
        'W' => (vec![vec![[0.0, 1.0], [0.2, 0.0], [0.4, 0.7], [0.6, 0.0], [0.8, 1.0]]], 0.8),
        'Y' => (vec![vec![[0.0, 1.0], [0.3, 0.48], [0.6, 1.0]], vec![[0.3, 0.48], [0.3, 0.0]]], 0.6),
        ' ' => (Vec::new(), 0.4),
        _ => return None,
    })
}

/// A line of text as strokes' segments, in ems from its left foot, and its width; letters [`glyph`] does not have
/// are left out. The letters are `gap` apart.
pub fn line(text: &str, gap: f32) -> (Vec<[[f32; 2]; 2]>, f32) {
    let mut segments = Vec::new();
    let mut x = 0.0;
    for (strokes, width) in text.chars().filter_map(glyph) {
        for stroke in strokes {
            segments.extend(stroke.windows(2).map(|w| [[w[0][0] + x, w[0][1]], [w[1][0] + x, w[1][1]]]));
        }
        x += width + gap;
    }
    (segments, (x - gap).max(0.0))
}

/// The distance from `p` to the nearest of `segments`.
pub fn distance(segments: &[[[f32; 2]; 2]], p: [f32; 2]) -> f32 {
    segments
        .iter()
        .map(|[a, b]| {
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / (dx * dx + dy * dy).max(1e-12)).clamp(0.0, 1.0);
            (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
        })
        .fold(f32::MAX, f32::min)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::car::tyre::{maps, Kind};

    #[test]
    fn every_word_on_the_walls_has_its_letters() {
        let words = Kind::ALL.iter().map(|k| k.name()).chain([maps::MAKER]);
        for word in words {
            for letter in word.chars() {
                assert!(glyph(letter).is_some(), "{word}: no {letter}");
            }
            let (segments, width) = line(word, 0.14);
            assert!(width > 0.5 * word.len() as f32 && !segments.is_empty());
            // Every stroke stays in its line's box.
            assert!(segments
                .iter()
                .flatten()
                .all(|p| (-0.01..=width + 0.01).contains(&p[0]) && (-0.01..=1.01).contains(&p[1])));
        }
    }

    #[test]
    fn the_distance_is_to_the_nearest_stroke() {
        let (segments, _) = line("T", 0.0);
        assert!(distance(&segments, [0.3, 0.5]) < 1e-6);
        assert!((distance(&segments, [0.0, 0.5]) - 0.3).abs() < 1e-6);
        assert!((distance(&segments, [0.3, 1.2]) - 0.2).abs() < 1e-6);
    }
}
