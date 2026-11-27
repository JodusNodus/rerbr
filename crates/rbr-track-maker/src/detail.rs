//! Detail over the near ground's orthophoto: CC0 photos of grass and of stony ground (Poly Haven `grass_ground`,
//! `rock_ground_02`, in one folder) as luminance gains the renderer multiplies into the picture (ReRbr layers on
//! UV set 1, per-vertex weights). Flat faces tile the grass on the world's (x, y); a steep face tiles the rock on a
//! vertical plane (along the contour and height), so a bank is not the picture stretched down it.
use rbr_btb_writer::assembly::Corners;
use rbr_btb_writer::bank::TextureZip;
use rbr_btb_writer::geometry::Triangle;
use rbr_btb_writer::materials::Layers;
use std::path::Path;

/// The photos' folders under the detail folder, and the metres each tiles over.
const GRASS: (&str, f64) = ("grass_ground", 2.5);
const ROCK: (&str, f64) = ("rock_ground_02", 1.5);
/// The woods' extra photos (`--woods-detail`): leaf litter and moss under the crowns, slate faces on the LiDAR's rock.
const LITTER: (&str, f64) = ("forest_leaves_02", 1.25);
const FACE: (&str, f64) = ("rock_face_04", 1.5);
/// How much of the photo's deviation from its mean the gain keeps (the picture's own colour carries the rest).
const STRENGTH: f32 = 1.4;
/// The faces' slope, degrees, between which the rock takes over from the grass.
const BANK: (f64, f64) = (30., 50.);

/// The two detail textures as DDS files.
pub struct Detail {
    grass: Vec<u8>,
    rock: Vec<u8>,
    woods: Option<(Vec<u8>, Vec<u8>)>,
}

/// Their names in the stage's textures.
pub struct Names {
    grass: String,
    rock: String,
    woods: Option<(String, String)>,
}

/// The photo's luminance over its mean as a grey of mean 0.5 (the layer's magic of 2 restores 1), a DXT1.
pub(crate) fn gain_texture(dir: &Path) -> Result<Vec<u8>, String> {
    let file = crate::road::find_diffuse(dir)?;
    let bytes = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let (w, h, mut rgba) =
        rbr_btb_writer::textures::decode(&bytes).ok_or_else(|| format!("{}: not an image", file.display()))?;
    let luma = |t: &[u8]| 0.2126 * f32::from(t[0]) + 0.7152 * f32::from(t[1]) + 0.0722 * f32::from(t[2]);
    let mean = rgba.chunks_exact(4).map(luma).sum::<f32>() / (rgba.len() / 4).max(1) as f32;
    for t in rgba.chunks_exact_mut(4) {
        let gain = 1. + STRENGTH * (luma(t) / mean.max(1.) - 1.);
        let v = (gain * 0.5 * 255.).clamp(0., 255.).round() as u8;
        t[..3].fill(v);
        t[3] = 255;
    }
    Ok(rbr_btb_writer::textures::encode(false, w, h, rgba))
}

/// The detail textures from the folders under `dir`, and the woods' from `woods`.
pub fn load(dir: &Path, woods: Option<&Path>) -> Result<Detail, String> {
    let woods = match woods {
        Some(w) => Some((gain_texture(&w.join(LITTER.0))?, gain_texture(&w.join(FACE.0))?)),
        None => None,
    };
    Ok(Detail { grass: gain_texture(&dir.join(GRASS.0))?, rock: gain_texture(&dir.join(ROCK.0))?, woods })
}

impl Detail {
    pub fn put(&self, bank: &mut TextureZip) -> Result<Names, String> {
        let woods = match &self.woods {
            Some((litter, face)) => Some((bank.put(litter.clone(), "dds")?, bank.put(face.clone(), "dds")?)),
            None => None,
        };
        Ok(Names { grass: bank.put(self.grass.clone(), "dds")?, rock: bank.put(self.rock.clone(), "dds")?, woods })
    }

    /// Whether the woods' photos are loaded (litter weights are asked for only then).
    pub fn has_litter(&self) -> bool {
        self.woods.is_some()
    }
}

/// The ground material's layers over its picture `diffuse`: the grass, then the rock (the rest repeat it, weight 0).
pub fn layers(diffuse: &str, names: &Names) -> Layers {
    let rate = |m: f64| [(1. / m) as f32; 2];
    // Without the woods' photos the third and fourth layers repeat the rock (weight 0).
    let (litter, face) = names.woods.clone().unwrap_or_else(|| (names.rock.clone(), names.rock.clone()));
    let (litter_m, face_m) = if names.woods.is_some() { (LITTER.1, FACE.1) } else { (ROCK.1, ROCK.1) };
    Layers {
        diffuse: diffuse.to_owned(),
        mask: String::new(),
        details: [names.grass.clone(), names.rock.clone(), litter, face],
        scale: [rate(GRASS.1), rate(ROCK.1), rate(litter_m), rate(face_m)],
        magic: 2.,
        world: None,
        uv: true,
        blend: None,
    }
}

/// Four photos from folders under `dir` (each tiling over its metres) as the layers of a material over `diffuse`,
/// their gains stored in `bank`: buildings and bridge decks.
pub fn surfaces(dir: &Path, bank: &mut TextureZip, diffuse: &str, photos: [(&str, f32); 4]) -> Result<Layers, String> {
    let mut names = Vec::new();
    for (folder, _) in photos {
        names.push(bank.put(gain_texture(&dir.join(folder))?, "dds")?);
    }
    Ok(Layers {
        diffuse: diffuse.to_owned(),
        mask: String::new(),
        details: [names[0].clone(), names[1].clone(), names[2].clone(), names[3].clone()],
        scale: photos.map(|(_, m)| [1. / m; 2]),
        magic: 2.,
        world: None,
        uv: true,
        blend: None,
    })
}

/// The share of rock on a face of that slope's cosine.
fn rock_share(cos: f64) -> f64 {
    let slope = cos.abs().clamp(0., 1.).acos().to_degrees();
    let t = ((slope - BANK.0) / (BANK.1 - BANK.0)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// A face the LiDAR shows as rock takes the rock whatever its slope here (the terrain is smoother than the cutting)
/// once it is at least this steep, degrees.
const ROCK_MIN: f64 = 20.;

/// The face's layer coordinates (metres about `origin`, a multiple of the period) and weights; `rock` (0 to 1) is
/// the share of rock the LiDAR's faces ask for, `litter` (0 to 1) the woods' crowns' coverage. The weights chain
/// `mix(mix(mix(grass, rock, R), litter, G), face, B)`: the litter takes the woods' steep soil banks from the rock
/// ground, and a LiDAR rock face (slate texture) takes its place over both.
pub fn corners(t: &Triangle, origin: [f64; 2], rock: f64, litter: f64) -> Corners {
    let n = t.normal();
    let slope = n[2].abs().clamp(0., 1.).acos().to_degrees();
    let face = if slope >= ROCK_MIN { rock } else { 0. };
    let share = rock_share(n[2]).max(face);
    let litter = litter * (1. - face);
    // A steep face: the vertical plane facing it most (x or y), else the ground plane.
    let steep = share > 0.;
    let across_x = n[0].abs() > n[1].abs();
    let uv = t.pos.map(|p| {
        let (x, y) = (p[0] - origin[0], p[1] - origin[1]);
        match (steep, across_x) {
            (false, _) => [x as f32, y as f32],
            (true, true) => [y as f32, p[2] as f32],
            (true, false) => [x as f32, p[2] as f32],
        }
    });
    let w = |v: f64| (v * 255.).round() as u8;
    Corners { uv, weights: [[w(share * (1. - face)), w(litter), w(face)]; 3] }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rock_takes_over_on_steep_faces_only() {
        assert_eq!(rock_share(1.), 0.);
        assert_eq!(rock_share(30f64.to_radians().cos()), 0.);
        assert_eq!(rock_share(50f64.to_radians().cos()), 1.);
        assert_eq!(rock_share(0.), 1.);
        let mid = rock_share(40f64.to_radians().cos());
        assert!(mid > 0.3 && mid < 0.7, "{mid}");
    }

    #[test]
    fn a_flat_face_tiles_on_the_ground_and_a_wall_on_its_plane() {
        let flat = Triangle {
            pos: [[10., 20., 5.], [11., 20., 5.], [10., 21., 5.]],
            uv: [[0.; 2]; 3],
            normal: [[0., 0., 1.]; 3],
            material: None,
        };
        let c = corners(&flat, [0., 0.], 0., 0.);
        assert_eq!(c.uv[1], [11., 20.]);
        assert_eq!(c.weights[0], [0, 0, 0]);
        let wall = Triangle {
            pos: [[10., 20., 5.], [10., 21., 5.], [10., 20., 6.]],
            uv: [[0.; 2]; 3],
            normal: [[1., 0., 0.]; 3],
            material: None,
        };
        let c = corners(&wall, [0., 0.], 0., 0.);
        assert_eq!(c.uv[2], [20., 6.]);
        assert_eq!(c.weights[0][0], 255);
    }
}
