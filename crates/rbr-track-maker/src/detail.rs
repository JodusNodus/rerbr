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
const S_BANK: (&str, f64) = ("bank_soil", 2.5);
/// The surf pack's woods photos when it holds `bank_soil` (`surf-woods-2`): coloured gains (leaf litter, bank soil and
/// moss, schist), tiling over these metres (litter, face), with the gains' strength and the share of the photo's own
/// colour they keep.
const CHROMA_LITTER: (f64, f32, f32) = (1.875, 1.5, 0.6);
/// The share of the woods' litter material's chroma it keeps (with `--ground-material`): at all of it the floor read
/// orange-tan, R/G 1.21-1.24 (Spa Rally 2026 run 50, Theux 0.5 and 0.8 km) against Street View's wet litter at 1.04.
const LITTER_KEEP: f32 = 0.55;
/// The soil material's (the `plough` class: ploughed fields and the soil along the road's edges) share of its chroma and
/// of its brightness. As graded (to the meadow's lightness) it drew lighter than the asphalt and than the grass, which
/// the renderer darkens to its field's look: an orange band along every road edge, luma 145 against the road's 110-135,
/// R/G 1.17 (Theux route 1367, 1927 and 2189 m from Street View's camera; the user, 7 Dec 2026: "those dirty road
/// verges look bad"). Street View's soil there is 0.45 to 0.85 of its road and near grey.
/// At 0.75 under a picture soil of (45, 41, 35) the band was a dark slate line.
pub(crate) const SOIL_LOOK: (f32, f32) = (0.55, 0.78);
const CHROMA_FACE: (f64, f32, f32) = (2.5, 1.4, 0.5);
const CHROMA_BANK: (f32, f32) = (1.4, 0.6);
const S_GRASS: (&str, f64) = ("mud_grass", 2.5);
const S_LITTER: (&str, f64) = ("leaf_litter", 1.25);
const S_FACE: (&str, f64) = ("rock_schist", 1.5);
const S_STONE_RUBBLE: (&str, f64) = ("stone_rubble", 2.5);
const S_STONE_MOSSY: (&str, f64) = ("stone_mossy", 3.5);
/// Derived photos (CC0 parents) for `--building-detail`: grey-mortar schist and weathered grey-brown cladding, used
/// in place of the rubble and corrugated slots when the surf pack holds them.
const S_SCHIST: &str = "stone_schist";
const S_CLADDING: &str = "metal_cladding";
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
    /// `--ground-material D,K`: the ground's layers are the photos as materials (colour and height map) mixed by height
    /// over `D` and tinted by the near picture to the power `K` ([`material_texture`], `ReRbrLayerHeight`), else gains.
    pub height: Option<[f32; 2]>,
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

    /// The woods' soil-and-moss bank photo, `None` without a surf pack holding `bank_soil`.
    pub fn bank_photo(&self) -> Option<std::path::PathBuf> {
        let bank = self.surf_woods?.join(S_BANK.0);
        bank.is_dir().then_some(bank)
    }

    /// The house and bridge-deck photos (stone, brick, slate, metal) for `surfaces_at`.
    pub fn houses(&self) -> [(std::path::PathBuf, f32); 4] {
        let g = self.ground;
        let stone = match self.surf_ground {
            Some(s) if s.join(S_SCHIST).is_dir() => s.join(S_SCHIST),
            _ => self.pick(self.surf_ground, g, S_STONE_RUBBLE.0, "rustic_stone_wall_02"),
        };
        let metal = match self.surf_ground {
            Some(s) if s.join(S_CLADDING).is_dir() => s.join(S_CLADDING),
            _ => g.join("corrugated_iron"),
        };
        [
            (stone, 2.5),
            (g.join("red_brick_03"), 1.5),
            (self.pick(self.surf_ground, g, S_SLATE.0, "roof_slates_02"), 1.5),
            (metal, 3.),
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

/// The metres the litter and face photos tile over (the rock's without the woods' photos).
fn woods_metres(names: &Names) -> (f64, f64) {
    match (&names.woods, &names.bank) {
        (Some(_), Some(_)) => (CHROMA_LITTER.0, CHROMA_FACE.0),
        (Some(_), None) => (LITTER.1, FACE.1),
        _ => (ROCK.1, ROCK.1),
    }
}

/// The two detail textures as DDS files.
pub struct Detail {
    grass: Vec<u8>,
    rock: Vec<u8>,
    woods: Option<(Vec<u8>, Vec<u8>)>,
    bank: Option<Vec<u8>>,
    height: Option<[f32; 2]>,
}

/// Their names in the stage's textures.
pub struct Names {
    grass: String,
    rock: String,
    woods: Option<(String, String)>,
    bank: Option<String>,
    height: Option<[f32; 2]>,
}

/// The photo's luminance over its mean as a grey of mean 0.5 (the layer's magic of 2 restores 1), a DXT1.
pub(crate) fn gain_texture(dir: &Path) -> Result<Vec<u8>, String> {
    let file = crate::road::find_diffuse(dir)?;
    let bytes = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let (w, h, mut rgba) = rbr_image::decode(&bytes).ok_or_else(|| format!("{}: not an image", file.display()))?;
    let luma = |t: &[u8]| 0.2126 * f32::from(t[0]) + 0.7152 * f32::from(t[1]) + 0.0722 * f32::from(t[2]);
    let mean = rgba.chunks_exact(4).map(luma).sum::<f32>() / (rgba.len() / 4).max(1) as f32;
    // Stone photos have pale mortar: its highlights are compressed (x / (1 + x)) so joints read as light grey, not
    // white blobs, and the gain is renormalised to a mean of 1.
    let soft = dir.file_name().and_then(|n| n.to_str()).is_some_and(|n| SOFT_HIGHLIGHTS.contains(&n));
    let gains: Vec<f32> = rgba
        .chunks_exact(4)
        .map(|t| {
            let x = luma(t) / mean.max(1.) - 1.;
            let x = if soft && x > 0. { x / (1. + 1.5 * x) } else { x };
            1. + if soft { STONE_STRENGTH } else { STRENGTH } * x
        })
        .collect();
    let norm = if soft { gains.len() as f32 / gains.iter().sum::<f32>().max(1.) } else { 1. };
    for (t, gain) in rgba.chunks_exact_mut(4).zip(gains) {
        let v = (gain * norm * 0.5 * 255.).clamp(0., 255.).round() as u8;
        t[..3].fill(v);
        t[3] = 255;
    }
    Ok(rbr_image::encode(false, w, h, rgba))
}

/// The stone photos whose highlights [`gain_texture`] compresses.
/// The stone photos' gain strength (the joints stay dark, the stones are not bleached).
const STONE_STRENGTH: f32 = 1.0;
const SOFT_HIGHLIGHTS: [&str; 4] = ["stone_schist", "stone_mossy", "stone_rubble", "rustic_stone_wall_02"];

/// The detail textures from the folders under `dir`, and the woods' from `woods`.
pub fn load(dir: &Path, woods: Option<&Path>) -> Result<Detail, String> {
    load_pack(&Pack { ground: dir, woods, surf_ground: None, surf_woods: None, height: None })
}

/// The detail textures from a [`Pack`]: the surf packs' photos where they hold them, else the base packs'.
pub fn load_pack(pack: &Pack) -> Result<Detail, String> {
    if pack.height.is_some() {
        let [(grass, _), (rock, _)] = pack.ground_pair();
        let woods = pack.woods_pair().map(|[(litter, _), (face, _)]| {
            Ok::<_, String>((material(&litter, false, LITTER_KEEP, 1.)?, material_texture(&face, false)?))
        });
        return Ok(Detail {
            grass: material_texture(&grass, false)?,
            rock: material_texture(&rock, false)?,
            woods: woods.transpose()?,
            bank: pack.bank_photo().map(|b| material_texture(&b, false)).transpose()?,
            height: pack.height,
        });
    }
    let bank = pack.bank_photo();
    let woods = match (pack.woods_pair(), &bank) {
        (Some([(litter, _), (face, _)]), Some(bank)) => Some((
            class_gain_warm(&litter, CHROMA_LITTER.1, CHROMA_LITTER.2)?,
            class_gain(&face, CHROMA_FACE.1, CHROMA_FACE.2)?,
            Some(class_gain_brown(bank, CHROMA_BANK.0, CHROMA_BANK.1)?),
        )),
        (Some([(litter, _), (face, _)]), None) => Some((gain_texture(&litter)?, gain_texture(&face)?, None)),
        (None, _) => None,
    };
    let [(grass, _), (rock, _)] = pack.ground_pair();
    let (woods, bank) = match woods {
        Some((litter, face, bank)) => (Some((litter, face)), bank),
        None => (None, None),
    };
    Ok(Detail { grass: gain_texture(&grass)?, rock: gain_texture(&rock)?, woods, bank, height: None })
}

impl Detail {
    pub fn put(&self, bank: &mut TextureZip) -> Result<Names, String> {
        let woods = match &self.woods {
            Some((litter, face)) => Some((bank.put(litter.clone(), "dds")?, bank.put(face.clone(), "dds")?)),
            None => None,
        };
        let soil = match &self.bank {
            Some(soil) => Some(bank.put(soil.clone(), "dds")?),
            None => None,
        };
        Ok(Names {
            grass: bank.put(self.grass.clone(), "dds")?,
            rock: bank.put(self.rock.clone(), "dds")?,
            woods,
            bank: soil,
            height: self.height,
        })
    }

    /// Whether the woods' bank photo is loaded (steep wooded ground takes it from the litter).
    pub fn has_bank(&self) -> bool {
        self.bank.is_some()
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
    let (litter_m, face_m) = woods_metres(names);
    Layers {
        diffuse: diffuse.to_owned(),
        mask: String::new(),
        details: [names.grass.clone(), names.rock.clone(), litter, face],
        scale: [rate(GRASS.1), rate(ROCK.1), rate(litter_m), rate(face_m)],
        magic: 2.,
        world: None,
        uv: true,
        blend: None,
        height: names.height,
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
        height: None,
    })
}

/// The share of rock on a face of that slope's cosine.
fn rock_share(cos: f64) -> f64 {
    let slope = cos.abs().clamp(0., 1.).acos().to_degrees();
    let t = ((slope - BANK.0) / (BANK.1 - BANK.0)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// [`rock_share`] of a face beside a road: none within [`CUT_BANK`].0 m of the paved edge, all of it from .1 m. The
/// bank a lane is cut into is earth under grass however steep (Street View, Theux route 1840 and 2045 m: grass faces
/// of 40 degrees and more at the lane's edge); with the slope's rock the cut drew as brown teeth, the two halves of
/// a cell either side of the rock's slope. The survey's rock faces (`rock`) are not this share's.
fn slope_rock(t: &Triangle, cos: f64, along: Option<&Along>) -> f64 {
    let share = rock_share(cos);
    if share == 0. {
        return 0.;
    }
    let middle = |k: usize| (t.pos[0][k] + t.pos[1][k] + t.pos[2][k]) / 3.;
    let from_edge = along.and_then(|a| a.clearance(middle(0), middle(1))).unwrap_or(f64::MAX);
    share * ((from_edge - CUT_BANK.0) / (CUT_BANK.1 - CUT_BANK.0)).clamp(0., 1.)
}

/// See [`slope_rock`], metres from the paved edge. The grass's thinning on slopes (`build`) leaves the same band out.
pub(crate) const CUT_BANK: (f64, f64) = (3., 8.);

/// The share of bank soil on wooded ground of that slope's cosine: from [`SOIL`].0 to .1 degrees.
fn bank_share(cos: f64) -> f64 {
    let slope = cos.abs().clamp(0., 1.).acos().to_degrees();
    let t = ((slope - SOIL.0) / (SOIL.1 - SOIL.0)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// The wooded ground's slopes, degrees, between which bank soil replaces the leaf litter.
const SOIL: (f64, f64) = (12., 30.);

/// A face the LiDAR shows as rock takes the rock whatever its slope here (the terrain is smoother than the cutting)
/// once it is at least this steep, degrees.
const ROCK_MIN: f64 = 20.;

/// Arc length along the road at the point nearest to a position: the steep faces' horizontal layer coordinate. A road's
/// banks run along it, so this is the contour direction without the per-triangle flip of a facing plane.
pub struct Along {
    pts: Vec<([f64; 3], f64, [f64; 2])>,
    /// Each point's paved half width (the shifted paved strip's, with [`Self::with_shift`]).
    edge: Vec<f64>,
    grid: std::collections::HashMap<(i64, i64), Vec<u32>>,
}

impl Along {
    const CELL: f64 = 16.;
    const REACH: i64 = 5;

    pub fn new(road: &rbr_btb_writer::road::Line) -> Self {
        let p = &road.points;
        let pts: Vec<_> = (0..p.len())
            .map(|i| {
                let (a, b) = (p[i.saturating_sub(1)], p[(i + 1).min(p.len() - 1)]);
                let d = ((b[0] - a[0]).hypot(b[1] - a[1])).max(1e-9);
                (p[i], road.at[i], [(b[0] - a[0]) / d, (b[1] - a[1]) / d])
            })
            .collect();
        let mut grid = std::collections::HashMap::<(i64, i64), Vec<u32>>::new();
        for (i, (q, _, _)) in pts.iter().enumerate() {
            grid.entry(Self::cell(q[0], q[1])).or_default().push(i as u32);
        }
        Along { pts, edge: road.width.iter().map(|w| w / 2.).collect(), grid }
    }

    /// The paved strip's offset (the shift line's widths) added to its half widths.
    pub fn with_shift(mut self, shift: &rbr_btb_writer::road::Line) -> Self {
        self.edge.iter_mut().zip(&shift.width).for_each(|(e, s)| *e += s.abs());
        self
    }

    /// The metres from `(x, y)` to the paved edge by the nearest road point (negative on the paving); none beyond ~80 m.
    pub fn clearance(&self, x: f64, y: f64) -> Option<f64> {
        self.nearest(x, y).map(|(d, k)| d - self.edge[k])
    }

    /// The distance to the nearest road point and its index, within ~80 m.
    fn nearest(&self, x: f64, y: f64) -> Option<(f64, usize)> {
        let (cx, cy) = Self::cell(x, y);
        let mut best: Option<(f64, usize)> = None;
        for i in cx - Self::REACH..=cx + Self::REACH {
            for j in cy - Self::REACH..=cy + Self::REACH {
                for &k in self.grid.get(&(i, j)).into_iter().flatten() {
                    let d = (self.pts[k as usize].0[0] - x).hypot(self.pts[k as usize].0[1] - y);
                    if best.is_none_or(|b| d < b.0) {
                        best = Some((d, k as usize));
                    }
                }
            }
        }
        best
    }

    fn cell(x: f64, y: f64) -> (i64, i64) {
        ((x / Self::CELL).floor() as i64, (y / Self::CELL).floor() as i64)
    }

    /// The arc length of the nearest road point plus the offset along its tangent; none beyond ~80 m of the road.
    pub fn at(&self, x: f64, y: f64) -> Option<f64> {
        self.frame(x, y).map(|f| f.0)
    }

    /// [`Self::at`], the distance to that road point, and its height.
    pub fn frame(&self, x: f64, y: f64) -> Option<(f64, f64, f64)> {
        let (d, k) = self.nearest(x, y)?;
        let (q, s, t) = self.pts[k];
        Some((s + (x - q[0]) * t[0] + (y - q[1]) * t[1], d, q[2]))
    }
}

/// The face's layer coordinates (metres about `origin`, a multiple of the period) and weights; `rock` (0 to 1) is
/// the share of rock the LiDAR's faces ask for, `litter` (0 to 1) the woods' crowns' coverage. The weights chain
/// `mix(mix(mix(grass, rock, R), litter, G), face, B)`: the litter takes the woods' steep soil banks from the rock
/// ground, and a LiDAR rock face (slate texture) takes its place over both.
pub fn corners(t: &Triangle, origin: [f64; 2], rock: f64, litter: f64, along: Option<&Along>) -> Corners {
    let n = t.normal();
    let slope = n[2].abs().clamp(0., 1.).acos().to_degrees();
    let face = if slope >= ROCK_MIN { rock } else { 0. };
    let share = slope_rock(t, n[2], along).max(face);
    let litter = litter * (1. - face);
    // A steep face: the vertical plane facing it most (x or y), else the ground plane.
    let steep = share > 0.;
    let across_x = n[0].abs() > n[1].abs();
    // A steep face tiles along the road (continuous across triangles, whatever way each faces), a whole number of periods
    // from the origin so the tiles stay f32-small and seamless.
    // Only steep faces look the road up (the flat ground keeps its plan coordinates).
    let along = along.filter(|_| steep);
    let shift = along
        .and_then(|a| a.at(t.pos[0][0], t.pos[0][1]))
        .map(|s| (s / crate::build::DETAIL_PERIOD).floor() * crate::build::DETAIL_PERIOD);
    let uv = t.pos.map(|p| {
        let (x, y) = (p[0] - origin[0], p[1] - origin[1]);
        // v is the path up the face from the road: the distance to the road line and the height over it as a hypotenuse,
        // so a face of 35 degrees is not the photo stretched by 1 / sin (v = height), and it is continuous across triangles.
        let uv = shift.and_then(|k| along?.frame(p[0], p[1]).map(|(s, d, z)| (s - k, d.hypot(p[2] - z))));
        match (steep, across_x, uv) {
            (false, _, _) => [x as f32, y as f32],
            (true, _, Some((u, v))) => [u as f32, v as f32],
            (true, true, None) => [y as f32, p[2] as f32],
            (true, false, None) => [x as f32, p[2] as f32],
        }
    });
    let w = |v: f64| (v * 255.).round() as u8;
    Corners { uv, weights: [[w(share * (1. - face)), w(litter), w(face)]; 3] }
}

/// Like [`gain_texture`], with the gain's `strength` and the share `chroma` of the photo's colour variation it keeps
/// (0: the luminance's gain on every channel): the land-class photos carry a little of their own mottling.
pub(crate) fn class_gain(dir: &Path, strength: f32, chroma: f32) -> Result<Vec<u8>, String> {
    gain(dir, strength, chroma, Warm::No)
}

/// [`class_gain`] for soil and litter: the blue gain stays under 0.9 x the green's and the red's under 1.12 x, so
/// a reddish leaf in the photo brightens the soil's own brown, not into magenta (the photo's red-to-green swings, taken at
/// strength 1.4, painted purple smears on the banks).
pub(crate) fn class_gain_warm(dir: &Path, strength: f32, chroma: f32) -> Result<Vec<u8>, String> {
    gain(dir, strength, chroma, Warm::Yes)
}

/// [`class_gain_warm`] for the bank soil: also the green gain stays under [`BROWN`] x the red's, so the photo's moss
/// and fern (green against red) lift no olive over the whole bank; the moss is the picture's patches (`bank::paint`).
pub(crate) fn class_gain_brown(dir: &Path, strength: f32, chroma: f32) -> Result<Vec<u8>, String> {
    gain(dir, strength, chroma, Warm::Brown)
}

/// The most the bank soil's green gain may exceed its red gain.
const BROWN: f32 = 1.04;

#[derive(Clone, Copy, PartialEq)]
enum Warm {
    No,
    Yes,
    Brown,
}

fn gain(dir: &Path, strength: f32, chroma: f32, warm: Warm) -> Result<Vec<u8>, String> {
    let file = crate::road::find_diffuse(dir)?;
    let bytes = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let (w, h, mut rgba) = rbr_image::decode(&bytes).ok_or_else(|| format!("{}: not an image", file.display()))?;
    let n = (rgba.len() / 4).max(1) as f32;
    let mut mean = [0f32; 3];
    for t in rgba.chunks_exact(4) {
        for k in 0..3 {
            mean[k] += f32::from(t[k]) / n;
        }
    }
    let mean_luma = 0.2126 * mean[0] + 0.7152 * mean[1] + 0.0722 * mean[2];
    for t in rgba.chunks_exact_mut(4) {
        let luma = 0.2126 * f32::from(t[0]) + 0.7152 * f32::from(t[1]) + 0.0722 * f32::from(t[2]);
        let grey = 1. + strength * (luma / mean_luma.max(1.) - 1.);
        let mut g = [0f32; 3];
        for k in 0..3 {
            let own = 1. + strength * (f32::from(t[k]) / mean[k].max(1.) - 1.);
            g[k] = grey + chroma * (own - grey);
        }
        if warm != Warm::No {
            g[2] = g[2].min(g[1] * 0.9);
            g[0] = g[0].min(g[1] * 1.12);
        }
        if warm == Warm::Brown {
            g[1] = g[1].min(g[0] * BROWN);
            g[2] = g[2].min(g[1] * 0.9);
        }
        for k in 0..3 {
            t[k] = (g[k] * 0.5 * 255.).clamp(0., 255.).round() as u8;
        }
        t[3] = 255;
    }
    if warm == Warm::Brown {
        // The bank photo's grain runs up its picture, and on a face (v up the slope) that reads as streaks: turned a quarter,
        // it runs along the contour as strata do.
        let (w, h) = (w as usize, h as usize);
        let mut turned = vec![0u8; rgba.len()];
        for y in 0..h {
            for x in 0..w {
                turned[(x * h + y) * 4..][..4].copy_from_slice(&rgba[(y * w + x) * 4..][..4]);
            }
        }
        return Ok(rbr_image::encode(false, h as u32, w as u32, turned));
    }
    Ok(rbr_image::encode(false, w, h, rgba))
}

/// A material for `ReRbrLayerHeight` from the folder's photos, a DXT5: the colour (`*diff*`) times the folder's
/// `material.json` `grade` (red, green and blue factors; none: as it is), and in the alpha the height map (`*height*` or
/// `*disp*`, the same size) stretched over its 2nd to 98th percentiles; 0.5 without one. With `flat_height` the alpha is
/// flat 0.5: for the open field photos, whose per-pixel heights would decide the height mix texel by texel (speckled
/// borders) instead of blending parcels. Litter, rock, faces and banks keep their relief.
pub(crate) fn material_texture(dir: &Path, flat_height: bool) -> Result<Vec<u8>, String> {
    material(dir, flat_height, 1., 1.)
}

/// [`material_texture`] keeping the share `keep` of the graded colour's chroma about its luma, at `level` times its
/// brightness.
fn material(dir: &Path, flat_height: bool, keep: f32, level: f32) -> Result<Vec<u8>, String> {
    let read = |file: &Path| {
        let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
        rbr_image::decode(&bytes).ok_or_else(|| format!("{}: not an image", file.display()))
    };
    let (w, h, mut rgba) = read(&crate::road::find_diffuse(dir)?)?;
    if let Some(grade) = material_grade(dir)? {
        for t in rgba.chunks_exact_mut(4) {
            for k in 0..3 {
                t[k] = (f32::from(t[k]) * grade[k]).round().clamp(0., 255.) as u8;
            }
        }
    }
    if keep != 1. || level != 1. {
        for t in rgba.chunks_exact_mut(4) {
            let luma = 0.2126 * f32::from(t[0]) + 0.7152 * f32::from(t[1]) + 0.0722 * f32::from(t[2]);
            for v in &mut t[..3] {
                *v = ((luma + (f32::from(*v) - luma) * keep) * level).round().clamp(0., 255.) as u8;
            }
        }
    }
    let height_file = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .find(|p| {
            let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            (name.contains("height") || name.contains("disp")) && (name.ends_with(".jpg") || name.ends_with(".png"))
        });
    let heights = match height_file {
        Some(file) => Some(read(&file)?).filter(|(hw, hh, _)| (*hw, *hh) == (w, h)),
        None => None,
    };
    match heights {
        Some((_, _, map)) if !flat_height => {
            let values: Vec<u8> = map.chunks_exact(4).map(|p| p[0]).collect();
            let mut sorted = values.clone();
            sorted.sort_unstable();
            let (lo, hi) = (f32::from(sorted[sorted.len() / 50]), f32::from(sorted[sorted.len() * 49 / 50]));
            for (t, v) in rgba.chunks_exact_mut(4).zip(values) {
                t[3] = ((f32::from(v) - lo) / (hi - lo).max(1.) * 255.).clamp(0., 255.).round() as u8;
            }
        }
        _ => rgba.chunks_exact_mut(4).for_each(|t| t[3] = 128),
    }
    Ok(rbr_image::encode(true, w, h, rgba))
}

/// Colours of the folder's material (`*diff*` times its grade, display RGB) for the grass atlas's blades: its pixels at
/// about 64 x 64, the darkest and brightest tenth left out (shadows between the blades and glints).
pub(crate) fn material_samples(dir: &Path) -> Result<Vec<[f32; 3]>, String> {
    let file = crate::road::find_diffuse(dir)?;
    let bytes = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let (mut w, mut h, mut rgba) =
        rbr_image::decode(&bytes).ok_or_else(|| format!("{}: not an image", file.display()))?;
    while w > 64 && h > 64 {
        (w, h, rgba) = rbr_image::half(w, h, &rgba);
    }
    let grade = material_grade(dir)?.unwrap_or([1.; 3]);
    let mut colours: Vec<[f32; 3]> =
        rgba.chunks_exact(4).map(|t| [0, 1, 2].map(|k| f32::from(t[k]) * grade[k])).collect();
    let luma = |c: &[f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    colours.sort_by(|a, b| luma(a).total_cmp(&luma(b)));
    let n = colours.len();
    Ok(colours[n / 10..n - n / 10].to_vec())
}

/// The `grade` of the folder's `material.json` (the terrain catalogue's, or a pack's graded slot), if it has one.
fn material_grade(dir: &Path) -> Result<Option<[f32; 3]>, String> {
    let file = dir.join("material.json");
    let Ok(text) = std::fs::read_to_string(&file) else { return Ok(None) };
    let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
    match json.get("grade") {
        None => Ok(None),
        Some(g) => {
            let v: Option<Vec<f32>> =
                g.as_array().map(|a| a.iter().filter_map(|x| x.as_f64().map(|x| x as f32)).collect());
            match v.as_deref() {
                Some(&[r, g, b]) if [r, g, b].iter().all(|x| (0. ..=4.).contains(x)) => Ok(Some([r, g, b])),
                _ => Err(format!("{}: grade wants [r, g, b] factors from 0 to 4", file.display())),
            }
        }
    }
}

/// The land-class photos (`--ground-class`): the pack's folder, the gain's strength and chroma, and the metres each tiles
/// over (all divide the layers' period of 15 m), in the order of `landclass::Class`.
const CLASS_PHOTOS: [(&str, f32, f32, f64); crate::landclass::OPEN] = [
    ("meadow", 3.2, 0.7, 1.5),
    ("crop", 2.4, 0.7, 1.5),
    ("plough", 2.0, 0.5, 3.),
    ("lawn", 3.2, 0.7, 1.25),
    ("yard", 2.4, 0.6, 1.25),
];
/// Pool entries after the open classes: litter, rock, face, bank soil, the woods' grass, the roadside verge.
pub const POOL: usize = crate::landclass::OPEN + 6;
/// The pool entry of the woods' grass: the open classes' share under and beside the crowns, in the pack's `wood_grass`
/// folder (the meadow's when the pack has none), muted olive where the meadow is lime.
pub const WOOD_GRASS: usize = crate::landclass::OPEN + 4;
const WOOD_GRASS_FOLDER: &str = "wood_grass";
/// The pool entry of the roadside verge: the meadow, crop and lawn's share within the verge band beside the paved edge,
/// in the pack's `verge` folder (the meadow's when the pack has none): olive and straw where the meadow is lime.
pub const VERGE: usize = crate::landclass::OPEN + 5;
const VERGE_FOLDER: &str = "verge";
/// The pool entry of the woods' soil-and-moss banks.
pub const SOIL_BANK: usize = crate::landclass::OPEN + 3;

/// The pool's textures by name and the metres each tiles over: the five land classes, then litter, rock and face.
pub struct Pool {
    pub names: [String; POOL],
    pub metres: [f64; POOL],
    /// Whether the litter and face photos are the woods', else they stand for the rock.
    pub woods: bool,
    /// Whether the woods' banks have their own photo (`bank_soil`), else the bank entry stands for the litter.
    pub bank: bool,
    /// [`Pack::height`]: the photos are materials mixed by height.
    pub height: Option<[f32; 2]>,
}

impl Pool {
    /// Stores the pack's photos in `bank` beside the base layers' `names`.
    pub fn put(dir: &Path, names: &Names, bank: &mut TextureZip) -> Result<Pool, String> {
        let mut list: Vec<String> = Vec::new();
        let mut metres: Vec<f64> = Vec::new();
        let wood_grass = Some(dir.join(WOOD_GRASS_FOLDER)).filter(|d| d.is_dir());
        let photo = |folder: &Path, strength: f32, chroma: f32| match names.height {
            Some(_) if folder.ends_with(CLASS_PHOTOS[crate::landclass::Class::Plough as usize].0) => {
                material(folder, true, SOIL_LOOK.0, SOIL_LOOK.1)
            }
            Some(_) => material_texture(folder, true),
            None => class_gain_warm(folder, strength, chroma),
        };
        for (folder, strength, chroma, m) in CLASS_PHOTOS {
            let photo = photo(&dir.join(folder), strength, chroma)?;
            list.push(bank.put(photo, "dds")?);
            metres.push(m);
        }
        let (litter, face) = names.woods.clone().unwrap_or_else(|| (names.rock.clone(), names.rock.clone()));
        let woods = names.woods.is_some();
        let (litter_m, face_m) = woods_metres(names);
        list.extend([litter.clone(), names.rock.clone(), face, names.bank.clone().unwrap_or(litter)]);
        let bank_m = if names.bank.is_some() { S_BANK.1 } else { litter_m };
        metres.extend([litter_m, ROCK.1, face_m, bank_m]);
        // The woods' grass is the meadow's photo (the list's first) unless the pack has its own.
        let grass = match &wood_grass {
            Some(dir) => bank.put(photo(dir, CLASS_PHOTOS[0].1, CLASS_PHOTOS[0].2)?, "dds")?,
            None => list[0].clone(),
        };
        list.push(grass);
        metres.push(CLASS_PHOTOS[0].3);
        let verge = match Some(dir.join(VERGE_FOLDER)).filter(|d| d.is_dir()) {
            Some(dir) => bank.put(photo(&dir, CLASS_PHOTOS[0].1, CLASS_PHOTOS[0].2)?, "dds")?,
            None => list[0].clone(),
        };
        list.push(verge);
        metres.push(CLASS_PHOTOS[0].3);
        Ok(Pool {
            names: list.try_into().map_err(|_| "pool")?,
            metres: metres.try_into().map_err(|_| "pool")?,
            woods,
            bank: names.bank.is_some(),
            height: names.height,
        })
    }

    /// The layers of a tile over `diffuse` whose four slots hold these pool entries.
    pub fn layers(&self, diffuse: &str, slots: [usize; 4]) -> Layers {
        Layers {
            diffuse: diffuse.to_owned(),
            mask: String::new(),
            details: slots.map(|c| self.names[c].clone()),
            scale: slots.map(|c| [(1. / self.metres[c]) as f32; 2]),
            magic: 2.,
            world: None,
            uv: true,
            blend: None,
            height: self.height,
        }
    }
}

/// A near ground triangle's layer coordinates and its corners' shares of the pool's entries.
pub struct ClassCorners {
    pub uv: [[f32; 2]; 3],
    pub shares: [[f32; POOL]; 3],
}

/// The corners' coordinates (as [`corners`]) and pool shares: the slope's rock and the LiDAR face and the woods' litter
/// as [`corners`] chains them, the rest split by the corners' land-class `open` shares, of which the `wood_grass` weight
/// (0 to 1, from the trees about) goes to the woods' grass. Past the roadside `open` is the blurred grid
/// ([`crate::landclass::Map::soften`]), so far parcels blend instead of flipping at their borders.
#[allow(clippy::too_many_arguments)]
pub fn class_corners(
    t: &Triangle,
    origin: [f64; 2],
    rock: f64,
    litter: [f64; 3],
    open: [[f32; crate::landclass::OPEN]; 3],
    wood_grass: [f64; 3],
    verge: [f64; 3],
    bank: bool,
    along: Option<&Along>,
) -> ClassCorners {
    let uv = corners(t, origin, rock, 0., along).uv;
    let n = t.normal();
    let slope = n[2].abs().clamp(0., 1.).acos().to_degrees();
    let face = if slope >= ROCK_MIN { rock } else { 0. };
    let share = slope_rock(t, n[2], along).max(face);
    let shares = std::array::from_fn(|k| {
        let w1 = litter[k] * (1. - face);
        let w0 = share * (1. - face);
        // Under the crowns the litter gives way to the soil-and-moss bank as the ground steepens.
        let soil = if bank { bank_share(n[2]) } else { 0. };
        let p_litter = (1. - face) * w1 * (1. - soil);
        let p_bank = (1. - face) * w1 * soil;
        let p_rock = (1. - face) * (1. - w1) * w0;
        let p_open = ((1. - face) * (1. - w1) * (1. - w0)) as f32;
        // The open classes' share under and beside the crowns is the woods' grass.
        let in_woods = wood_grass[k] as f32;
        let mut p = [0f32; POOL];
        // The roadside verge takes the grass classes' share within its band, not the ploughed soil or the yard.
        for c in 0..crate::landclass::OPEN {
            let grass = matches!(c, 0 | 1 | 3);
            let to_verge = if grass { verge[k] as f32 } else { 0. };
            p[c] = p_open * open[k][c] * (1. - in_woods) * (1. - to_verge);
            p[VERGE] += p_open * open[k][c] * (1. - in_woods) * to_verge;
        }
        p[WOOD_GRASS] = p_open * in_woods;
        p[crate::landclass::OPEN] = p_litter as f32;
        p[crate::landclass::OPEN + 1] = p_rock as f32;
        p[crate::landclass::OPEN + 2] = face as f32;
        p[SOIL_BANK] = p_bank as f32;
        p
    });
    ClassCorners { uv, shares }
}

/// The four pool entries a tile draws, from the sum of its corners' shares: litter, rock and face when they are over 3 %
/// of it, then the land classes by share; unused slots repeat the first.
pub fn slots(tally: &[f32; POOL]) -> [usize; 4] {
    let total: f32 = tally.iter().sum::<f32>().max(1e-6);
    // The woods' grass keeps a slot at a tenth of the others' threshold: without one its share would fall to the first slot.
    let share = |c: usize| {
        if c == WOOD_GRASS {
            0.003
        } else if c == VERGE {
            0.01
        } else {
            0.03
        }
    };
    let mut chosen: Vec<usize> = (crate::landclass::OPEN..POOL).filter(|&c| tally[c] > share(c) * total).collect();
    chosen.sort_by(|&a, &b| tally[b].total_cmp(&tally[a]));
    let mut open: Vec<usize> = (0..crate::landclass::OPEN).filter(|&c| tally[c] > 0.).collect();
    open.sort_by(|&a, &b| tally[b].total_cmp(&tally[a]));
    // The structural classes keep their slot; a tile of many classes drops the smallest open ones. A yard keeps one
    // from half a percent, before the third structural class: a drive is a few texels of a tile, and beside a wooded
    // verge the litter, the verge and the woods' grass took three slots and the lawn the fourth, so the drive's mouth
    // drew as the first slot's leaf litter (Theux route 2441 m).
    let yard = crate::landclass::Class::Yard as usize;
    let drive = tally[yard] > 0.005 * total;
    chosen.truncate(if drive { 2 } else { 3 });
    chosen.extend(drive.then_some(yard));
    for c in open {
        if chosen.len() < 4 && !chosen.contains(&c) {
            chosen.push(c);
        }
    }
    // The biggest class first (it takes what the others leave).
    chosen.sort_by(|&a, &b| tally[b].total_cmp(&tally[a]));
    let first = chosen.first().copied().unwrap_or(0);
    let mut out = [first; 4];
    out[..chosen.len()].copy_from_slice(&chosen);
    out
}

/// The pool entries whose slot a class without one shares ([`class_weights`]), nearest first.
const KIN: [(usize, [usize; 2]); 6] = [
    (SOIL_BANK, [crate::landclass::OPEN, crate::landclass::OPEN + 2]),
    (crate::landclass::OPEN, [SOIL_BANK, WOOD_GRASS]),
    (crate::landclass::OPEN + 1, [crate::landclass::OPEN + 2, SOIL_BANK]),
    (crate::landclass::OPEN + 2, [crate::landclass::OPEN + 1, SOIL_BANK]),
    (WOOD_GRASS, [VERGE, 0]),
    (VERGE, [WOOD_GRASS, 0]),
];

/// The vertex weights of `slots` for these corner `shares`: a class not in a slot goes to its kin's ([`KIN`]), else
/// the first.
pub fn class_weights(shares: &[f32; POOL], slots: [usize; 4]) -> [u8; 3] {
    let mut q = [0f32; 4];
    let mut used = [false; POOL];
    for (i, &c) in slots.iter().enumerate() {
        if !used[c] {
            used[c] = true;
            q[i] = shares[c];
        }
    }
    // A class without a slot goes to its kin's before the first: the bank's soil to the litter and back, the rock to
    // the face and back, the woods' grass and the verge to each other or the meadow. On a tile whose first slot was
    // grass a wooded bank's soil drew as a pale green slab (Chevron route 9150 m left).
    for (c, kin) in KIN {
        if !used[c] && shares[c] > 0. {
            if let Some(i) = kin.iter().find_map(|k| slots.iter().position(|s| s == k)) {
                q[i] += shares[c];
            }
        }
    }
    q[0] += (1. - q.iter().sum::<f32>()).max(0.);
    let rem = 1. - q[3];
    let w1 = if rem > 1e-6 { q[2] / rem } else { 0. };
    let rem2 = rem - q[2];
    let w0 = if rem2 > 1e-6 { q[1] / rem2 } else { 0. };
    [w0, w1, q[3]].map(|v| (v.clamp(0., 1.) * 255.).round() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_png(path: &Path, w: u32, h: u32, rgba: &[u8]) {
        let mut enc = png::Encoder::new(std::fs::File::create(path).unwrap(), w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(rgba).unwrap();
    }

    #[test]
    fn a_material_keeps_its_colour_and_carries_its_height_in_the_alpha() {
        let dir = std::env::temp_dir().join(format!("rbr-material-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // A green 16 x 16 photo; its height map rises from left to right over a narrow range (60 to 120).
        let colour = [60u8, 110, 40, 255].repeat(16 * 16);
        let height: Vec<u8> =
            (0..16 * 16).flat_map(|i| [(60 + (i % 16) * 4) as u8; 3].into_iter().chain([255])).collect();
        write_png(&dir.join("x_diff.png"), 16, 16, &colour);
        let flat = |bytes: &[u8]| rbr_image::decode(bytes).unwrap().2;
        // No height map: the alpha is the middle.
        let plain = flat(&material_texture(&dir, false).unwrap());
        assert!(plain.chunks_exact(4).all(|t| t[3] == 128 && t[1] > t[0] && t[0] > t[2]), "{:?}", &plain[..4]);
        write_png(&dir.join("x_height.png"), 16, 16, &height);
        let tall = flat(&material_texture(&dir, false).unwrap());
        let alpha = |x: usize| tall[(5 * 16 + x) * 4 + 3];
        // Stretched to the full range: low on the left, high on the right.
        assert!(alpha(0) < 20 && alpha(15) > 235 && alpha(4) < alpha(11), "{} {} {}", alpha(0), alpha(4), alpha(15));
        assert!((i32::from(tall[1]) - 110).abs() < 6, "{:?}", &tall[..4]);
        // A grade scales the colour.
        std::fs::write(dir.join("material.json"), r#"{"id": "x", "grade": [1.0, 0.5, 1.0]}"#).unwrap();
        let graded = flat(&material_texture(&dir, false).unwrap());
        assert!((i32::from(graded[1]) - 55).abs() < 6 && (i32::from(graded[0]) - 60).abs() < 6, "{:?}", &graded[..4]);
        std::fs::write(dir.join("material.json"), r#"{"grade": [1.0, 0.5]}"#).unwrap();
        assert!(material_texture(&dir, false).is_err());
        // Flat heights: the colour as graded, the alpha the middle whatever the height map says.
        std::fs::remove_file(dir.join("material.json")).unwrap();
        let even = flat(&material_texture(&dir, true).unwrap());
        assert!(even.chunks_exact(4).all(|t| t[3] == 128) && even[1] == tall[1], "{:?}", &even[..4]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn slots_keep_structure_and_the_biggest_open_class() {
        // meadow 5, plough 3, yard 1, lawn 0.5, rock 2 (litter 0)
        let t = [5., 0., 3., 0.5, 1., 0., 2., 0., 0., 0., 0.];
        let s = slots(&t);
        assert_eq!(s[0], 0);
        assert!(s.contains(&6) && s.contains(&2));
        // Weights sum back: the shares of the chosen slots plus the leftover to the first.
        let w = class_weights(&[0.5, 0., 0.2, 0., 0., 0., 0.3, 0., 0., 0., 0.], s);
        assert!(w.iter().any(|&v| v > 0));
        // The woods' grass keeps a slot at a sliver of the total: its share would otherwise fall to the first slot.
        let sliver = slots(&[100., 0., 0., 0., 0., 50., 0., 0., 0., 0.5, 0.]);
        assert!(sliver.contains(&WOOD_GRASS));
        // A bank's soil without a slot draws as the litter (the second slot here), not as the first slot's meadow.
        let mut bank = [0f32; POOL];
        bank[SOIL_BANK] = 1.;
        assert_eq!(class_weights(&bank, [0, crate::landclass::OPEN, WOOD_GRASS, VERGE]), [255, 0, 0]);
        assert_eq!(class_weights(&bank, [0, 1, 2, 3]), [0, 0, 0]);
    }

    #[test]
    fn the_paved_edge_is_the_half_width_plus_the_shift_from_the_nearest_road_point() {
        let points: Vec<_> = (0..=20).map(|i| [f64::from(i) * 2., 0., 0.]).collect();
        let road = rbr_btb_writer::road::Line::new(points.clone(), vec![6.; 21]);
        let shift = rbr_btb_writer::road::Line::new(points, vec![-1.; 21]);
        let plain = Along::new(&road);
        assert!((plain.clearance(20., 5.).unwrap() - 2.).abs() < 1e-9);
        let shifted = Along::new(&road).with_shift(&shift);
        assert!((shifted.clearance(20., 5.).unwrap() - 1.).abs() < 1e-9);
        assert!(shifted.clearance(20., 1.).unwrap() < 0.);
        assert!(shifted.clearance(20., 500.).is_none());
    }

    #[test]
    fn a_steep_face_tiles_along_the_road_whichever_way_it_faces() {
        let road =
            rbr_btb_writer::road::Line::new((0..=40).map(|i| [f64::from(i) * 2., 0., 0.]).collect(), vec![5.; 41]);
        let along = Along::new(&road);
        // Two faces beside a road along x, one tilted towards -y and one towards +y: both take u from x.
        let face = |n: [f32; 3]| Triangle {
            pos: [[10., 8., 0.], [11., 8., 0.], [10., 8., 2.]],
            uv: [[0.; 2]; 3],
            normal: [n; 3],
            material: None,
        };
        let a = corners(&face([0., -0.8, 0.6]), [0., 0.], 0., 0., Some(&along));
        let b = corners(&face([0.8, 0., 0.6]), [0., 0.], 0., 0., Some(&along));
        assert_eq!(a.uv, b.uv);
        assert!((f64::from(a.uv[1][0] - a.uv[0][0]) - 1.).abs() < 1e-3);
        // v: the distance to the road and the height over it (road at z 0, the face 8 m off).
        assert!((f64::from(a.uv[2][1]) - 8f64.hypot(2.)).abs() < 1e-3 && (f64::from(a.uv[0][1]) - 8.).abs() < 1e-3);
    }

    #[test]
    fn the_open_share_under_the_woods_is_the_woods_grass_and_the_litter_is_left_alone() {
        let flat = Triangle {
            pos: [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
            uv: [[0.; 2]; 3],
            normal: [[0., 0., 1.]; 3],
            material: None,
        };
        let meadow = [[1., 0., 0., 0., 0.]; 3];
        let at = |litter: f64, wood: f64| {
            class_corners(&flat, [0., 0.], 0., [litter; 3], meadow, [wood; 3], [0.; 3], false, None).shares[0]
        };
        let (open, wood, litter) = (at(0., 0.), at(0., 1.), at(1., 1.));
        assert_eq!((open[0], open[WOOD_GRASS]), (1., 0.));
        assert_eq!((wood[0], wood[WOOD_GRASS]), (0., 1.));
        assert_eq!((litter[crate::landclass::OPEN], litter[WOOD_GRASS], litter[0]), (1., 0., 0.));
        let half = at(0., 0.25);
        assert!((half[0] - 0.75).abs() < 1e-6 && (half[WOOD_GRASS] - 0.25).abs() < 1e-6);
        // The roadside verge takes the grass classes' share but not the yard's.
        let beside =
            class_corners(&flat, [0., 0.], 0., [0.; 3], [[0.5, 0., 0., 0., 0.5]; 3], [0.; 3], [0.4; 3], false, None)
                .shares[0];
        assert!((beside[VERGE] - 0.2).abs() < 1e-6 && (beside[0] - 0.3).abs() < 1e-6 && (beside[4] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn rock_takes_over_on_steep_faces_only() {
        assert_eq!(rock_share(1.), 0.);
        assert_eq!(rock_share(30f64.to_radians().cos()), 0.);
        assert_eq!(rock_share(50f64.to_radians().cos()), 1.);
        assert_eq!(rock_share(0.), 1.);
        let mid = rock_share(40f64.to_radians().cos());
        assert!(mid > 0.3 && mid < 0.7, "{mid}");
        // Beside a road (5 m wide along x) the slope alone calls no rock on the cut bank, all of it past 8 m of the edge.
        let road =
            rbr_btb_writer::road::Line::new((0..=40).map(|i| [f64::from(i) * 2., 0., 0.]).collect(), vec![5.; 41]);
        let along = Along::new(&road);
        let face = |y: f64| Triangle {
            pos: [[40., y, 0.], [42., y, 0.], [40., y + 1., 1.]],
            uv: [[0.; 2]; 3],
            normal: [[0., 0., 1.]; 3],
            material: None,
        };
        let cos = 45f64.to_radians().cos();
        assert_eq!(slope_rock(&face(3.), cos, Some(&along)), 0.);
        let half = slope_rock(&face(7.67), cos, Some(&along));
        assert!((half - rock_share(cos) / 2.).abs() < 0.01, "{half}");
        assert_eq!(slope_rock(&face(11.), cos, Some(&along)), rock_share(cos));
        assert_eq!(slope_rock(&face(3.), cos, None), rock_share(cos));
    }

    #[test]
    fn a_flat_face_tiles_on_the_ground_and_a_wall_on_its_plane() {
        let flat = Triangle {
            pos: [[10., 20., 5.], [11., 20., 5.], [10., 21., 5.]],
            uv: [[0.; 2]; 3],
            normal: [[0., 0., 1.]; 3],
            material: None,
        };
        let c = corners(&flat, [0., 0.], 0., 0., None);
        assert_eq!(c.uv[1], [11., 20.]);
        assert_eq!(c.weights[0], [0, 0, 0]);
        let wall = Triangle {
            pos: [[10., 20., 5.], [10., 21., 5.], [10., 20., 6.]],
            uv: [[0.; 2]; 3],
            normal: [[1., 0., 0.]; 3],
            material: None,
        };
        let c = corners(&wall, [0., 0.], 0., 0., None);
        assert_eq!(c.uv[2], [20., 6.]);
        assert_eq!(c.weights[0][0], 255);
    }
}
