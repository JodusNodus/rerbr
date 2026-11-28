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
/// Photo slots the surf packs (`--surf-ground DIR`, `--woods-detail`'s `--surf-woods DIR`) override, with the metres
/// each tiles over (the same as the slot it replaces, except the free-standing walls' coarser stone): November
/// mud-grass on the verge, dense leaf litter under the crowns, dark schist on the LiDAR's rock faces, rubble stone
/// on house walls and bridge decks, dark mossy stone on free-standing walls, slate courses on roofs, weathered
/// render and timber boarding by style, gravel on the unpaved track strips.
const S_GRASS: (&str, f64) = ("mud_grass", 2.5);
const S_LITTER: (&str, f64) = ("leaf_litter", 1.25);
const S_FACE: (&str, f64) = ("rock_schist", 1.5);
const S_STONE_RUBBLE: (&str, f64) = ("stone_rubble", 2.5);
const S_STONE_MOSSY: (&str, f64) = ("stone_mossy", 3.5);
const S_SLATE: (&str, f64) = ("slate_roof", 1.5);
const S_RENDER: (&str, f64) = ("render_plaster", 2.0);
const S_TIMBER: (&str, f64) = ("timber_boards", 2.5);
const S_GRAVEL: &str = "gravel";

/// The photo folders a build reads: `ground`/`woods` (`--ground-detail`/`--woods-detail`), overridden slot by
/// slot by the surf packs (`--surf-ground`/`--surf-woods`), which hold only their own photos; a surf slot whose
/// folder is missing falls back to the base pack's. Without the surf packs every list is the base one.
#[derive(Clone, Copy)]
pub struct Pack<'a> {
    pub ground: &'a Path,
    pub woods: Option<&'a Path>,
    pub surf_ground: Option<&'a Path>,
    pub surf_woods: Option<&'a Path>,
}

impl Pack<'_> {
    /// The surf pack's folder for `slot`, else the base pack's folder for `base`.
    fn pick(&self, surf: Option<&Path>, base: &Path, slot: &str, fallback: &str) -> std::path::PathBuf {
        match surf {
            Some(s) if s.join(slot).is_dir() => s.join(slot),
            _ => base.join(fallback),
        }
    }

    /// The near ground's two detail photos (grass, rock): the folders and the metres each tiles over.
    pub fn ground_pair(&self) -> [(std::path::PathBuf, f64); 2] {
        [(self.pick(self.surf_ground, self.ground, S_GRASS.0, GRASS.0), GRASS.1), (self.ground.join(ROCK.0), ROCK.1)]
    }

    /// The woods' two detail photos (litter, face), `None` without `--woods-detail`.
    pub fn woods_pair(&self) -> Option<[(std::path::PathBuf, f64); 2]> {
        let woods = self.woods?;
        let surf = match self.surf_woods {
            Some(s) if s.join(S_LITTER.0).is_dir() && s.join(S_FACE.0).is_dir() => Some(s),
            _ => None,
        };
        Some([
            (self.pick(surf, woods, S_LITTER.0, LITTER.0), LITTER.1),
            (self.pick(surf, woods, S_FACE.0, FACE.0), FACE.1),
        ])
    }

    /// The house and bridge-deck photos (stone, brick, slate, metal) for `surfaces_at`.
    pub fn houses(&self) -> [(std::path::PathBuf, f32); 4] {
        let g = self.ground;
        [
            (self.pick(self.surf_ground, g, S_STONE_RUBBLE.0, "rustic_stone_wall_02"), 2.5),
            (g.join("red_brick_03"), 1.5),
            (self.pick(self.surf_ground, g, S_SLATE.0, "roof_slates_02"), 1.5),
            (g.join("corrugated_iron"), 3.),
        ]
    }

    /// The free-standing walls' photos (their own dark stone, then brick, slate, metal): only the first is weighted.
    pub fn walls(&self) -> [(std::path::PathBuf, f32); 4] {
        let mut photos = self.houses();
        photos[0] = match self.surf_ground {
            Some(s) if s.join(S_STONE_MOSSY.0).is_dir() => (s.join(S_STONE_MOSSY.0), S_STONE_MOSSY.1 as f32),
            _ => photos[0].clone(),
        };
        photos
    }

    /// The second buildings material's photos (render, timber, slate, metal), `None` without a surf pack holding
    /// both new photos: rendered houses and boarded sheds go on it, the palette stays the first material's.
    pub fn houses2(&self) -> Option<[(std::path::PathBuf, f32); 4]> {
        let s = self.surf_ground?;
        let (render, timber) = (s.join(S_RENDER.0), s.join(S_TIMBER.0));
        (render.is_dir() && timber.is_dir()).then(|| {
            let houses = self.houses();
            [(render, S_RENDER.1 as f32), (timber, S_TIMBER.1 as f32), houses[2].clone(), houses[3].clone()]
        })
    }

    /// The verge photo the unpaved track strips derive their grass tint from.
    pub fn grass_photo(&self) -> std::path::PathBuf {
        self.ground_pair()[0].0.clone()
    }

    /// The stone photo the unpaved track strips derive their soil and gravel from.
    pub fn rock_photo(&self) -> std::path::PathBuf {
        self.ground.join(ROCK.0)
    }

    /// The gravel photo for the unpaved track strips, `None` without a surf pack holding one.
    pub fn gravel_photo(&self) -> Option<std::path::PathBuf> {
        let gravel = self.surf_ground?.join(S_GRAVEL);
        gravel.is_dir().then_some(gravel)
    }
}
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
    load_pack(&Pack { ground: dir, woods, surf_ground: None, surf_woods: None })
}

/// The detail textures from a [`Pack`]: the surf packs' photos where they hold them, else the base packs'.
pub fn load_pack(pack: &Pack) -> Result<Detail, String> {
    let woods = match pack.woods_pair() {
        Some([(litter, _), (face, _)]) => Some((gain_texture(&litter)?, gain_texture(&face)?)),
        None => None,
    };
    let [(grass, _), (rock, _)] = pack.ground_pair();
    Ok(Detail { grass: gain_texture(&grass)?, rock: gain_texture(&rock)?, woods })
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
    surfaces_at(bank, diffuse, &photos.map(|(folder, m)| (dir.join(folder), m)))
}

/// The layers of a material over `diffuse` from resolved photo folders (each tiling over its metres), their gains
/// stored in `bank`: the surf packs' photos where [`Pack`] holds them, else the base packs'.
pub fn surfaces_at(
    bank: &mut TextureZip,
    diffuse: &str,
    photos: &[(std::path::PathBuf, f32)],
) -> Result<Layers, String> {
    let mut names = Vec::new();
    for (folder, _) in photos {
        names.push(bank.put(gain_texture(folder)?, "dds")?);
    }
    Ok(Layers {
        diffuse: diffuse.to_owned(),
        mask: String::new(),
        details: [names[0].clone(), names[1].clone(), names[2].clone(), names[3].clone()],
        scale: [photos[0].1, photos[1].1, photos[2].1, photos[3].1].map(|m| [1. / m; 2]),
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
