//! Relighting a stage's baked vertex light for another sun (explore/time-of-day, ours). The opaque unlit draws'
//! vertex light holds the bake's sun: their luminance fits `a + b * facing` of the variant's `SunDir`.
//! The shader takes `b * facing(bake sun)` out and puts `b * facing(drawn sun)` in.
//! Foliage (alpha-tested draws) does not follow the sun this way: its vertices take the normal of the ground they stand
//! on ([`Ground`]), so that grass and bushes shift with the ground around them.
//!
//! The bake's sun is found from the vertex light, not taken from `SunDir`: track-69's M, E and N carry the same
//! vertex light, baked with E's sun, under three different `SunDir`s.
//!
//! The shadow light maps hold the bake's cast shadows, which no relight moves: with the sun's shadows on
//! (`crate::sun`) they are not used.

use crate::atmosphere::{Atmosphere, TimeWord};
use crate::stage::{Anchor, Layer, Mesh, Stage, Vertex};
use glam::Vec3;

/// The fit's correlation from which its sun is the bake's even over a sun the stage states (Loch Ard N, 51N, 63N, 21O,
/// the unbaked RSF stages fit below it).
pub const FIT_HOLDS: f32 = 0.35;

/// The stage's own sun, as `Atmosphere::sun_direction`: the bake's where the fit holds, so the drawn sun and its
/// shadows match the baked light; below [`FIT_HOLDS`] the sun the stage's author states (a converted stage's scene,
/// an RSF section's `SunDir`; `Atmosphere::stated_sun`), else (retail) still the fit's while there is one (r above 0),
/// else `fallback`. A retail overcast bake (21O, r 0.31) has no sun to fit: its sun lies where the fit happens to
/// point, which the 1.02 `SunDir` (no longer read) did not.
pub fn own_sun(bake: &Relight, stated: Option<Vec3>, fallback: Vec3) -> Vec3 {
    match stated {
        _ if bake.r >= FIT_HOLDS => -bake.bake_sun,
        Some(stated) => stated,
        None if bake.r > 0.0 => -bake.bake_sun,
        None => fallback,
    }
}

/// The bake's sun and how much of the vertex light it gives.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Relight {
    /// Toward the sun the stage was baked with: the direction whose facing best explains the vertex light.
    pub bake_sun: Vec3,
    /// `b`: vertex luminance per unit of facing the bake's sun.
    pub strength: f32,
    /// The fit's correlation, for the report.
    pub r: f32,
    /// The vertex luminance of open ground beside the bake's sun: [`OPEN_SHARE`] of the vertices get less once the
    /// sun's `strength * facing` is out (the light taken as unoccluded at night, `night_albedo` in `night.wgsl`).
    pub open: f32,
    /// The drawn sun's colour times its strength, and the share of the bake's ambient that stays ([`Daylight`]; 1 by
    /// day), in the colour `tint`; how much the car's lamps light the stage (0 by day, 1 in the dark).
    pub sun: Vec3,
    pub ambient: f32,
    pub tint: Vec3,
    pub lamps: f32,
}

/// Fits the bake's sun and `b` over the stage's opaque unlit world draws (the ones the shader relights), with face
/// normals as `sun::with_normals` makes them: the best correlation over directions 5 degrees apart above the horizon.
pub fn fit(stage: &Stage) -> Relight {
    let (mut faces, mut ys) = (Vec::new(), Vec::new());
    for mesh in stage.meshes.iter().filter(|m| m.layer == Layer::Solid && m.anchor == Anchor::World) {
        let mut normals = vec![Vec3::ZERO; mesh.vertices.len()];
        let mut used = vec![false; mesh.vertices.len()];
        for draw in mesh.draws.iter().filter(|d| d.state.shade.is_none() && d.state.alpha_ref.is_none()) {
            for t in mesh.indices[draw.indices.clone()].chunks_exact(3) {
                let p = |i: u32| Vec3::from(mesh.vertices[i as usize].position);
                let n = (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0]));
                for &i in t {
                    normals[i as usize] += n;
                    used[i as usize] = true;
                }
            }
        }
        for ((v, n), _) in mesh.vertices.iter().zip(normals).zip(used).filter(|(_, u)| *u) {
            let Some(n) = n.try_normalize() else { continue };
            // D3DCOLOR order: b, g, r, a.
            let [b, g, r, _] = v.color.map(|c| c as f32 / 255.0);
            faces.push(n);
            ys.push(0.2126 * r + 0.7152 * g + 0.0722 * b);
        }
    }
    // Every vertex of the big stages (Semetin's 3.4 million) took seconds over the directions: an even share does.
    let step = faces.len().div_ceil(FIT_SAMPLES).max(1);
    let (faces, ys): (Vec<Vec3>, Vec<f32>) = faces.into_iter().zip(ys).step_by(step).unzip();
    let at = |az: f32, el: f32| {
        let sun = toward(az, el);
        let xs: Vec<f32> = faces.iter().map(|n| n.dot(sun).max(0.0)).collect();
        let (strength, r) = slope(&xs, &ys);
        (az, el, strength, r)
    };
    let best = |found: Option<(f32, f32, f32, f32)>, next: (f32, f32, f32, f32)| match found {
        Some(f) if f.3 >= next.3 => Some(f),
        _ => Some(next),
    };
    // 15 degrees apart over the sky, then 5 about the best (the 5-degree grid's answer on all but 2 retail variants).
    let coarse = (1..6).flat_map(|e| (0..24).map(move |a| (a as f32 * 15.0, e as f32 * 15.0)));
    let coarse = coarse.map(|(az, el)| at(az, el)).fold(None, best);
    let fine = coarse.into_iter().flat_map(|(az, el, ..)| {
        (-2..=2).flat_map(move |de| (-2..=2).map(move |da| (az + da as f32 * 5.0, el + de as f32 * 5.0)))
    });
    let fine = fine.filter(|&(_, el)| (5.0..=85.0).contains(&el)).map(|(az, el)| at(az, el)).fold(coarse, best);
    fine.map(|(az, el, strength, r)| Relight {
        bake_sun: toward(az, el),
        strength: strength.max(0.0),
        r,
        open: 1.0,
        sun: Vec3::ONE,
        ambient: 1.0,
        tint: Vec3::ONE,
        lamps: 0.0,
    })
    .map(|bake| Relight { open: open(&faces, &ys, &bake), ..bake })
    .unwrap_or(Relight {
        bake_sun: Vec3::Y,
        strength: 0.0,
        r: 0.0,
        open: 1.0,
        sun: Vec3::ONE,
        ambient: 1.0,
        tint: Vec3::ONE,
        lamps: 0.0,
    })
}

/// At most this many vertices take part in [`fit`].
const FIT_SAMPLES: usize = 100_000;

/// The share of the vertices whose light, less the bake's sun, is below [`Relight::open`].
const OPEN_SHARE: f32 = 0.9;

/// [`Relight::open`] of the vertex luminances `ys` of faces turned `faces` under `bake`'s sun.
fn open(faces: &[Vec3], ys: &[f32], bake: &Relight) -> f32 {
    let mut rest: Vec<f32> =
        faces.iter().zip(ys).map(|(n, y)| y - bake.strength * n.dot(bake.bake_sun).max(0.0)).collect();
    if rest.is_empty() {
        return 1.0;
    }
    let index = ((rest.len() - 1) as f32 * OPEN_SHARE) as usize;
    rest.select_nth_unstable_by(index, f32::total_cmp).1.max(0.05)
}

/// The ground's normals on a grid over x and z: the opaque unlit world faces turned up, area-weighted per cell and
/// blurred over the cells around.
pub struct Ground {
    low: [f32; 2],
    size: [usize; 2],
    normals: Vec<Vec3>,
}

/// A ground cell's side, metres.
const CELL: f32 = 4.0;

impl Ground {
    pub fn of(stage: &Stage) -> Ground {
        let faces: Vec<(Vec3, Vec3)> = stage
            .meshes
            .iter()
            .filter(|m| m.layer == Layer::Solid && m.anchor == Anchor::World)
            .flat_map(|mesh| {
                mesh.draws
                    .iter()
                    .filter(|d| d.state.shade.is_none() && d.state.alpha_ref.is_none())
                    .flat_map(|d| mesh.indices[d.indices.clone()].chunks_exact(3))
                    .map(|t| [t[0], t[1], t[2]].map(|i| Vec3::from(mesh.vertices[i as usize].position)))
                    .map(|[a, b, c]| ((a + b + c) / 3.0, (b - a).cross(c - a)))
            })
            .filter(|(_, n)| n.y > 0.3 * n.length())
            .collect();
        let (mut low, mut high) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for (p, _) in &faces {
            (low, high) = (low.min(*p), high.max(*p));
        }
        if faces.is_empty() {
            return Ground { low: [0.0; 2], size: [1, 1], normals: vec![Vec3::Y] };
        }
        let size = [((high.x - low.x) / CELL) as usize + 1, ((high.z - low.z) / CELL) as usize + 1];
        let mut sums = vec![Vec3::ZERO; size[0] * size[1]];
        for (p, n) in &faces {
            let (x, z) = (((p.x - low.x) / CELL) as usize, ((p.z - low.z) / CELL) as usize);
            sums[z * size[0] + x] += *n;
        }
        let mut normals = vec![Vec3::Y; sums.len()];
        for z in 0..size[1] {
            for x in 0..size[0] {
                let mut sum = Vec3::ZERO;
                for nz in z.saturating_sub(1)..(z + 2).min(size[1]) {
                    for nx in x.saturating_sub(1)..(x + 2).min(size[0]) {
                        sum += sums[nz * size[0] + nx];
                    }
                }
                normals[z * size[0] + x] = sum.try_normalize().unwrap_or(Vec3::Y);
            }
        }
        Ground { low: [low.x, low.z], size, normals }
    }

    /// The ground's normal under `p` (up outside the ground).
    pub fn normal_at(&self, p: Vec3) -> Vec3 {
        let (x, z) = ((p.x - self.low[0]) / CELL, (p.z - self.low[1]) / CELL);
        if x < 0.0 || z < 0.0 || x as usize >= self.size[0] || z as usize >= self.size[1] {
            return Vec3::Y;
        }
        self.normals[z as usize * self.size[0] + x as usize]
    }

    /// `vertices` (of `mesh`) with the alpha-tested draws' normals replaced by the ground's under them.
    pub fn on_foliage(&self, mut vertices: Vec<Vertex>, mesh: &Mesh) -> Vec<Vertex> {
        for draw in mesh.draws.iter().filter(|d| d.state.shade.is_none() && d.state.alpha_ref.is_some()) {
            for &i in &mesh.indices[draw.indices.clone()] {
                let v = &mut vertices[i as usize];
                v.normal = self.normal_at(Vec3::from(v.position)).to_array();
            }
        }
        vertices
    }
}

/// A stage's place and date: latitude (degrees north), longitude (degrees east, for the moon: [`lunar`]) and day of the
/// year, for the sun's and the moon's paths (ours, not from the game). The 1.02 rallies by the map's number
/// (`Maps/Tracks.ini` `Particles`): the real rallies' regions and seasons. Any other stage (BTB stages included) lies
/// `at` its own latitude and longitude when it states them (a converted stage's `track.ini`), else at a guess: its
/// country's rally region ([`COUNTRIES`], `country` an ISO code as RallySimFans gives it); on a midsummer day of its
/// hemisphere when its `name` says Summer, a winter day when it says Winter or is a `snow` stage, else near an equinox
/// (spring in the north, autumn in the south), where day and night are even.
pub fn site(map: u32, at: Option<(f32, f32)>, country: Option<&str>, name: &str, snow: bool) -> (f32, f32, f32) {
    match map {
        10..=19 | 93..=98 => return (61.0, 25.0, 40.0), // arctic, February
        20..=29 | 71..=79 | 82..=89 => return (52.0, -3.5, 320.0), // british, November
        31..=39 => return (-32.0, 116.0, 260.0),        // Australia, September
        41..=49 | 80 | 81 => return (46.0, 6.9, 280.0), // Mont Blanc, October
        51..=59 => return (43.0, 143.0, 260.0),         // Japan (Hokkaido), September
        61..=69 => return (45.0, -88.0, 300.0),         // USA, late October
        _ => {}
    }
    let place = country.and_then(|code| COUNTRIES.iter().find(|(c, _)| c.eq_ignore_ascii_case(code)));
    let (latitude, longitude) = at.unwrap_or_else(|| place.map_or((48.0, 8.0), |&(_, at)| at));
    let says = |season: &str| name.split(|c: char| !c.is_alphanumeric()).any(|w| w.eq_ignore_ascii_case(season));
    let south = latitude < 0.0;
    let day = if says("summer") {
        if south {
            355.0
        } else {
            172.0
        } // December, June
    } else if says("winter") || snow {
        if south {
            200.0
        } else {
            40.0
        } // July, February
    } else if south {
        290.0 // October
    } else {
        110.0 // April
    };
    (latitude, longitude, day)
}

/// The climate of a stage's place (ours), which picks its clear day's air (`skylight::Climate`): the 1.02 rallies by
/// the map's number as [`site`] places them, any other stage by its `country` (an ISO code); a `snow` stage, and a
/// place not known, clean air.
pub fn climate(map: u32, country: Option<&str>, snow: bool) -> crate::skylight::Climate {
    use crate::skylight::Climate::*;
    match map {
        10..=19 | 93..=98 | 41..=49 | 80 | 81 => return Clean, // arctic, Mont Blanc
        20..=29 | 71..=79 | 82..=89 | 51..=59 => return Maritime, // british, Hokkaido
        31..=39 => return Arid,                                // Western Australia
        61..=69 => return Continental,                         // USA
        _ => {}
    }
    if snow {
        return Clean;
    }
    match country.unwrap_or("").to_ascii_uppercase().as_str() {
        "GB" | "IE" | "PT" | "NL" | "BE" | "JP" | "NZ" => Maritime,
        "AU" | "AR" | "CY" | "GR" | "KE" | "LB" | "MX" => Arid,
        "DE" | "ES" | "CZ" | "HU" | "IT" | "LT" | "LV" | "PL" | "RO" | "SK" | "SM" | "UA" | "US" | "CN" | "BR"
        | "MG" | "EE" => Continental,
        // FI, SE, NO, CH, AT, SI, MC, CA and the unknown; FR, whose Joux Verte photograph the clean air is set by.
        _ => Clean,
    }
}

/// The rally region of each country RallySimFans gives its stages, by ISO code: latitude and longitude (ours, rounded).
const COUNTRIES: [(&str, (f32, f32)); 39] = [
    ("AR", (-31.4, -64.2)), // Córdoba
    ("AT", (47.3, 13.3)),
    ("AU", (-32.0, 116.0)), // Western Australia
    ("BE", (50.4, 5.5)),    // the Ardennes
    ("BR", (-23.5, -46.6)),
    ("CA", (46.0, -75.0)),
    ("CH", (46.8, 8.2)),
    ("CN", (30.0, 110.0)),
    ("CY", (34.9, 33.0)),
    ("CZ", (49.3, 17.6)), // Zlín
    ("DE", (49.8, 6.9)),  // the Mosel
    ("EE", (58.4, 26.7)),
    ("ES", (41.2, 1.0)),  // Catalonia
    ("FI", (62.2, 25.7)), // Jyväskylä
    ("FR", (46.0, 5.0)),
    ("GB", (52.5, -3.5)), // Wales
    ("GR", (38.5, 22.5)), // the Acropolis
    ("HU", (47.5, 19.0)),
    ("IE", (54.0, -7.5)),
    ("IT", (44.0, 10.5)),
    ("JP", (35.0, 137.0)),
    ("KE", (-0.7, 36.4)), // Naivasha
    ("LB", (33.9, 35.7)),
    ("LT", (55.2, 23.9)),
    ("LV", (57.0, 23.0)),
    ("MC", (43.9, 7.3)), // the Monte Carlo cols
    ("MG", (-18.9, 47.5)),
    ("MX", (21.0, -101.3)), // Guanajuato
    ("NL", (52.0, 5.5)),
    ("NZ", (-37.8, 175.3)),
    ("PL", (53.8, 21.5)), // Masuria
    ("PT", (41.3, -8.0)),
    ("RO", (45.8, 24.5)),
    ("SE", (60.3, 13.0)), // Värmland
    ("SI", (46.1, 14.8)),
    ("SK", (48.7, 19.7)),
    ("SM", (43.9, 12.4)),
    ("UA", (49.0, 31.0)),
    ("US", (45.0, -88.0)),
];

/// The year of the rallies' dates, for the moon's phase ([`lunar`]): RBR's release (ours).
const MOON_YEAR_JD: f64 = 2_453_005.5; // 2004-01-01 0h UT

/// The moon's elevation and compass azimuth (degrees, clockwise from north) and its light against a full moon's, at
/// local solar `hour` of `day` in 2004 ([`MOON_YEAR_JD`]) at `latitude` and `longitude`. The position is the low
/// precision series of the Astronomical Almanac (about 0.3 degrees), less the parallax; the moon's hour angle is the
/// sun's (`hour`, as [`solar`]) plus the sun's right ascension less the moon's. The light falls with the phase angle by
/// Krisciunas and Schaefer (1991): a half moon gives about a tenth of the full moon's.
pub fn lunar(latitude: f32, longitude: f32, day: f32, hour: f32) -> (f32, f32, f32) {
    let jd = MOON_YEAR_JD + f64::from(day - 1.0) + f64::from(hour - longitude / 15.0) / 24.0;
    let (moon, sun) = (moon_ecliptic(jd), sun_ecliptic(jd));
    let ((moon_ra, moon_dec), (sun_ra, _)) = (equatorial(moon, jd), equatorial((sun, 0.0), jd));
    let h = (15.0 * (f64::from(hour) - 12.0)).to_radians() + sun_ra - moon_ra;
    let (elevation, azimuth) = horizontal(f64::from(latitude).to_radians(), moon_dec, h);
    let elevation = elevation - 0.95 * elevation.to_radians().cos();
    let elongation = (moon.1.cos() * (moon.0 - sun).cos()).acos().to_degrees();
    let phase = 180.0 - elongation;
    let light = 10f64.powf(-0.4 * (0.026 * phase + 4e-9 * phase.powi(4)));
    (elevation as f32, azimuth as f32, light as f32)
}

/// The moon's geocentric ecliptic longitude and latitude, radians, at Julian day `jd` (the Astronomical Almanac's low
/// precision series).
fn moon_ecliptic(jd: f64) -> (f64, f64) {
    let t = (jd - 2_451_545.0) / 36_525.0;
    let s = |a: f64, b: f64| (a + b * t).to_radians().sin();
    let longitude = 218.32 + 481_267.881 * t + 6.29 * s(135.0, 477_198.87) - 1.27 * s(259.3, -413_335.36)
        + 0.66 * s(235.7, 890_534.22)
        + 0.21 * s(269.9, 954_397.74)
        - 0.19 * s(357.5, 35_999.05)
        - 0.11 * s(186.5, 966_404.03);
    let latitude = 5.13 * s(93.3, 483_202.02) + 0.28 * s(228.2, 960_400.89)
        - 0.28 * s(318.3, 6_003.15)
        - 0.17 * s(217.6, -407_332.21);
    (longitude.to_radians(), latitude.to_radians())
}

/// The sun's ecliptic longitude, radians, at Julian day `jd`.
fn sun_ecliptic(jd: f64) -> f64 {
    let n = jd - 2_451_545.0;
    let g = (357.528 + 0.985_600_3 * n).to_radians();
    (280.460 + 0.985_647_4 * n + 1.915 * g.sin() + 0.020 * (2.0 * g).sin()).to_radians()
}

/// Right ascension and declination, radians, of ecliptic longitude and latitude `(l, b)` at Julian day `jd`.
fn equatorial((l, b): (f64, f64), jd: f64) -> (f64, f64) {
    let e = (23.439 - 0.000_000_4 * (jd - 2_451_545.0)).to_radians();
    let ra = (l.sin() * e.cos() - b.tan() * e.sin()).atan2(l.cos());
    let dec = (b.sin() * e.cos() + b.cos() * e.sin() * l.sin()).asin();
    (ra, dec)
}

/// Elevation and compass azimuth (degrees, clockwise from north) of declination `dec` at hour angle `h` from
/// latitude `phi` (radians).
fn horizontal(phi: f64, dec: f64, h: f64) -> (f64, f64) {
    let elevation = (phi.sin() * dec.sin() + phi.cos() * dec.cos() * h.cos()).asin();
    let azimuth = (-h.sin()).atan2(dec.tan() * phi.cos() - phi.sin() * h.cos());
    (elevation.to_degrees(), azimuth.to_degrees().rem_euclid(360.0))
}

/// The sun's elevation and compass azimuth (degrees, clockwise from north) at local solar `hour`.
pub fn solar(latitude: f32, day: f32, hour: f32) -> (f32, f32) {
    let declination = (-23.44f32).to_radians() * (std::f32::consts::TAU / 365.0 * (day + 10.0)).cos();
    let (phi, h) = (latitude.to_radians(), (15.0 * (hour - 12.0)).to_radians());
    let elevation = (phi.sin() * declination.sin() + phi.cos() * declination.cos() * h.cos()).asin();
    let azimuth = (-h.sin()).atan2(declination.tan() * phi.cos() - phi.sin() * h.cos());
    (elevation.to_degrees(), azimuth.to_degrees().rem_euclid(360.0))
}

/// The local solar hour a time-of-day word starts the clock at (ours): night at 23:00, dawn the morning hour and
/// sunset the evening hour when the sun at `site` ([`site`]) is 2 degrees up (the nearest to it where it never is).
pub fn stated_hour(word: TimeWord, (latitude, _, day): (f32, f32, f32)) -> f32 {
    let at_two_degrees = |hours: std::ops::Range<u32>| {
        let off = |k: &u32| (solar(latitude, day, *k as f32 / 100.0).0 - 2.0).abs();
        hours.min_by(|a, b| off(a).total_cmp(&off(b))).unwrap_or(1200) as f32 / 100.0
    };
    match word {
        TimeWord::Night => 23.0,
        TimeWord::Dawn => at_two_degrees(0..1200),
        TimeWord::Sunset => at_two_degrees(1200..2400),
    }
}

/// A moment of the day (ours): the look of the light, not a clock, so that it is alike on every site and date. Best
/// light and golden hour are found on the stage, where the sun reaches its road ([`Clock::best`], [`Clock::golden`]);
/// the others are where the sun stands ([`Moment::hour`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    Best,
    Golden,
    Midday,
    Dusk,
    Night,
}

impl Moment {
    pub const ALL: [Moment; 5] = [Self::Best, Self::Golden, Self::Midday, Self::Dusk, Self::Night];

    pub fn word(self) -> &'static str {
        match self {
            Self::Best => "best",
            Self::Golden => "golden",
            Self::Midday => "midday",
            Self::Dusk => "dusk",
            Self::Night => "night",
        }
    }

    pub fn parse(word: &str) -> Option<Moment> {
        Self::ALL.into_iter().find(|m| m.word() == word)
    }

    /// The moment's local solar hour at `site` ([`site`]), to the minute, where the stage does not move it: dusk the sun
    /// 3 degrees down, inside civil twilight; night 12 down, well past [`NIGHT`]; midday solar noon. Golden hour is
    /// [`GOLDEN`] up in the evening, best light [`BEST_FALLBACK`] (each lowered to half the day's highest where the sun
    /// never climbs as high), where no stage is known.
    pub fn hour(self, (latitude, _, day): (f32, f32, f32)) -> f32 {
        let highest = solar(latitude, day, 12.0).0;
        let elevation = match self {
            Self::Midday => return 12.0,
            Self::Best => BEST_FALLBACK.min(highest / 2.0),
            Self::Golden => GOLDEN.min(highest / 2.0),
            Self::Dusk => -3.0,
            Self::Night => -12.0,
        };
        hour_at(latitude, day, elevation, false)
    }
}

/// Best light's sun where no stage is known, degrees up.
const BEST_FALLBACK: f32 = 30.0;
/// Best light's suns, degrees up: bright and shaped, neither the long shadows of golden hour nor noon's flat top light.
const BEST_LOWEST: f32 = 10.0;
const BEST_HIGHEST: f32 = 45.0;
/// Golden hour's lowest sun, degrees up: low and warm, still clear of dusk for a stage's length.
pub const GOLDEN: f32 = 6.0;
/// Golden hour's highest sun, degrees up, where a stage's road is in the shade lower down ([`Clock::golden`]): still
/// warm (`Clock::daylight` whitens the sun up to 25 degrees).
const GOLDEN_HIGHEST: f32 = 20.0;
/// The share of the road golden hour's sun reaches, the lowest sun that reaches as much taken ([`Clock::golden`]).
const GOLDEN_SUNLIT: f32 = 0.4;
/// Where no golden-hour sun reaches [`GOLDEN_SUNLIT`] of the road, the share of the most any reaches that the lowest
/// sun taken reaches: the next suns up add little road and lose the warmth.
const GOLDEN_OF_MOST: f32 = 0.8;

/// The local solar hour, to the minute, the sun first stands `elevation` degrees up in the morning (`morning`), or
/// falls under it in the evening, at `latitude` on `day`; midnight, or the minute before it, where it never does.
pub fn hour_at(latitude: f32, day: f32, elevation: f32, morning: bool) -> f32 {
    let at = |m: u32| solar(latitude, day, m as f32 / 60.0).0;
    let found = if morning {
        (0..12 * 60).find(|&m| at(m) >= elevation)
    } else {
        (12 * 60..24 * 60).find(|&m| at(m) < elevation)
    };
    found.unwrap_or(if morning { 0 } else { 24 * 60 - 1 }) as f32 / 60.0
}

/// The light at a clock time ([`Clock::daylight`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Daylight {
    /// Toward the sun by day (at least 2 degrees up, for the sky and the shadows; `elevation` is the real one), toward
    /// the moon at night (a full moon opposite the sun, as far up as the sun is down, 10 to 60 degrees); with the
    /// physical light ([`Clock::physical`]) the moon's from [`MOON_FROM`].
    pub toward: Vec3,
    pub elevation: f32,
    /// The sun's colour times its strength: white high up, warm and fading toward the horizon, none below.
    pub sun: Vec3,
    /// The share of the day's ambient light (all down to a sun 4 degrees up, about a sixth at [`NIGHT`]; kept
    /// game-bright rather than measured), and its colour (bluer as the sun goes: the light then comes from the sky
    /// alone).
    pub ambient: f32,
    pub tint: Vec3,
    /// How much the car's lamps light the stage: none by day (from [`LAMPS_FROM` up), all at [`NIGHT`].
    pub lamps: f32,
    /// The sun below [`NIGHT`]: drawn as night (`Atmosphere::night`).
    pub night: bool,
    /// With the physical light from [`MOON_FROM`], the moon's real place and phase ([`lunar`]); `toward` is then toward
    /// it (at least 2 degrees up).
    pub moon: Option<Moon>,
}

/// The moon by the clock ([`Daylight::moon`], `Atmosphere::moon`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moon {
    /// Toward the sun (its true elevation): the moon's lit side, and the twilight in the sky's tables.
    pub to_sun: Vec3,
    /// Its light against a full moon's ([`lunar`]), 0 below the horizon.
    pub light: f32,
}

/// The sun's elevation, degrees, below which the stage is drawn as night: a little past the end of civil twilight,
/// where the day's dimmed light meets the moonlight.
pub const NIGHT: f32 = -7.0;
/// The sun's elevation, degrees, below which the car's lamps light the stage: the lamps ramp in from here
/// down to [`NIGHT`], where they are at full (`Daylight::lamps`). A rally car runs its pods into the dusk.
pub const LAMPS_FROM: f32 = 6.0;
/// With the physical light ([`Clock::physical`]), the end of astronomical twilight, where the twilight sky's light is
/// under the night sky's own (airglow and stars, 0.002 lux); the moon lights the stage from [`MOON_FROM`], where the
/// sun's light has gone.
pub const PHYSICAL_NIGHT: f32 = -18.0;
pub const MOON_FROM: f32 = -1.0;

/// A stage's clock: its rally's sun path ([`site`], [`solar`]) anchored to the bake, and the atmosphere it lights.
/// The moon follows its own path from the same anchor ([`lunar`]). A stage of the plugin's does not state its north, so
/// the bake's hour is where the path reaches the bake's elevation, in the morning for the `M` variants, the afternoon
/// for `E` and nearest noon otherwise (the letter is the section's: `54O_E` is `E`), and the sun turns from the bake's
/// direction as the compass azimuth turns from that hour. A stage that states it (`Atmosphere::north`, the converted
/// stages) puts the bake's sun at its own compass azimuth, the morning's half or the afternoon's, so the path keeps to
/// the stage's compass. Started without a time, the
/// clock starts at the bake's hour with the sun lifted to the bake's own elevation (`lift`), so that it draws the
/// bake's sun where the rally's path never climbs as high (the British bakes). Ours throughout.
#[derive(Debug, Clone)]
pub struct Clock {
    latitude: f32,
    longitude: f32,
    day: f32,
    /// The hour the bake's sun stands at, and the bake sun's azimuth (stage) and compass azimuth then.
    pub bake_hour: f32,
    bake_azimuth: f32,
    bake_compass: f32,
    /// The fitted bake ([`fit`]), relit unless `relight` is off (`viewer --no-relight`).
    bake: Relight,
    relight: bool,
    /// The stage's own atmosphere, which each time of day starts from.
    base: Atmosphere,
    /// The local solar hour, fixed for the drive.
    pub start: f32,
    /// Degrees added to the path's elevation: the bake's over the path's at the bake's hour when started without a
    /// time, else none.
    lift: f32,
    /// The night's and the moon's start for the physical light (the sky's tables and the moon's light in lux,
    /// `skylight::moon_light`), else the game-bright light's ([`NIGHT`]).
    physical: bool,
}

impl Clock {
    /// The clock for the physical light (`Enhance::lighting`): night from [`PHYSICAL_NIGHT`], the moon from
    /// [`MOON_FROM`].
    pub fn physical(self, physical: bool) -> Clock {
        Clock { physical, ..self }
    }

    /// The clock at `site` ([`site`]) from `start` (local solar hour; `None` for the bake's sun).
    pub fn new(
        base: Atmosphere,
        bake: Relight,
        site: (f32, f32, f32),
        letter: char,
        start: Option<f32>,
        relight: bool,
    ) -> Clock {
        let (latitude, longitude, day) = site;
        let bake_elevation = bake.bake_sun.y.asin().to_degrees();
        let bake_azimuth = azimuth(bake.bake_sun);
        // Compass azimuth runs clockwise from north, `azimuth` from +x toward +z: a sun at compass `c` stands at
        // `north - c`, and its morning's half is the east's.
        let stated = base.north.map(|north| (azimuth(north) - bake_azimuth).rem_euclid(360.0));
        let letter = stated.map_or(letter, |compass| if compass < 180.0 { 'M' } else { 'E' });
        let side = |h: &f32| match letter {
            'M' => *h <= 12.0,
            'E' => *h >= 12.0,
            _ => true,
        };
        let bake_hour = (0..=240)
            .map(|k| k as f32 * 0.1)
            .filter(side)
            .min_by(|a, b| {
                let off = |h: f32| (solar(latitude, day, h).0 - bake_elevation).abs() + 0.01 * (h - 12.0).abs();
                off(*a).total_cmp(&off(*b))
            })
            .unwrap_or(12.0);
        Clock {
            latitude,
            longitude,
            day,
            bake_hour,
            bake_azimuth,
            bake_compass: stated.unwrap_or(solar(latitude, day, bake_hour).1),
            bake,
            relight,
            base,
            start: start.unwrap_or(bake_hour),
            lift: if start.is_none() { bake_elevation - solar(latitude, day, bake_hour).0 } else { 0.0 },
            physical: false,
        }
    }

    /// The light at local solar `hour`.
    pub fn daylight(&self, hour: f32) -> Daylight {
        let (elevation, compass) = solar(self.latitude, self.day, hour);
        let elevation = elevation + self.lift;
        // Compass azimuth runs clockwise seen from above; `azimuth` here from +x toward +z, the other way.
        let turned = self.bake_azimuth - (compass - self.bake_compass);
        let warm = Vec3::new(1.0, 0.55, 0.3).lerp(Vec3::ONE, smooth(0.0, 25.0, elevation));
        let night = elevation < if self.physical { PHYSICAL_NIGHT } else { NIGHT };
        let moon = if self.physical { elevation < MOON_FROM } else { night };
        let lunar = (self.physical && moon).then(|| lunar(self.latitude, self.longitude, self.day, hour));
        let (ambient, tint) = ambient_at(elevation);
        Daylight {
            toward: match lunar {
                Some((up, compass, _)) => toward(self.bake_azimuth - (compass - self.bake_compass), up.max(2.0)),
                None if moon => toward(turned + 180.0, (-elevation).clamp(10.0, 60.0)),
                None => toward(turned, elevation.max(2.0)),
            },
            elevation,
            sun: warm * smooth(-1.0, 6.0, elevation),
            ambient,
            tint,
            lamps: 1.0 - smooth(NIGHT, LAMPS_FROM, elevation),
            night,
            moon: lunar.map(|(up, _, light)| Moon {
                to_sun: toward(turned, elevation),
                light: if up > 0.0 { light } else { 0.0 },
            }),
        }
    }

    /// The atmosphere at the clock's hour, and its light.
    pub fn atmosphere(&self) -> (Atmosphere, Daylight) {
        let hour = self.start;
        let day = self.daylight(hour);
        let mut a = self.base.clone();
        a.solar_hour = Some(hour);
        a.sun_direction = -day.toward;
        a.sun_elevation = Some(day.elevation);
        a.moon = day.moon;
        // The physical light dims the game's light with the day's own (`skylight::DayLight::parts`): only the sun's
        // colour here, the moon's white.
        if self.physical {
            a.diffuse *= if day.sun.max_element() > 0.0 { day.sun / day.sun.max_element() } else { Vec3::ONE };
        } else {
            a.diffuse *= day.sun;
            a.ambient *= day.ambient * day.tint;
            a.fog_color *= day.ambient * day.sun.lerp(Vec3::ONE, 0.6).max(Vec3::splat(0.3));
        }
        if day.sun.max_element() < 0.05 {
            a.car_shadow = 0.0;
        }
        let mut bake = Relight { sun: day.sun, ambient: day.ambient, tint: day.tint, lamps: day.lamps, ..self.bake };
        if day.night {
            // At night (`night.wgsl`) the stage's colour is the albedo the moon and the lamps light. The physical light
            // keeps the day's light and fog, dimmed by the day's own.
            a = if self.physical { Atmosphere { night: true, car_shadow: 0.0, ..a } } else { a.night() };
            (bake.ambient, bake.tint, bake.lamps) = (1.0, Vec3::ONE, 0.0);
        }
        a.relight = self.relight.then_some(bake);
        (a, day)
    }

    /// Golden hour on this stage, and the share of its road the sun reaches then (`sunlit`, of the direction toward
    /// the sun): of the suns from [`GOLDEN`] to [`GOLDEN_HIGHEST`] up, a degree apart, in the evening and the morning
    /// (each lowered to half the day's highest where it never climbs as high), the lowest that reaches
    /// [`GOLDEN_SUNLIT`] of the road, or where none does [`GOLDEN_OF_MOST`] of the most any reaches; on the side that
    /// reaches more (the evening on a tie). On a forest or valley stage the 6-degree sun lights the treetops and leaves
    /// the road in the shade.
    pub fn golden(&self, sunlit: impl Fn(Vec3) -> f32) -> (f32, f32) {
        let suns = self.suns(GOLDEN, GOLDEN_HIGHEST, sunlit);
        let most = suns.iter().map(|s| s.1).fold(0.0, f32::max);
        let enough = GOLDEN_SUNLIT.min(GOLDEN_OF_MOST * most);
        suns.into_iter().find(|s| s.1 >= enough).expect("one sun at the least")
    }

    /// Best light on this stage, and the share of its road the sun reaches then: the sun from [`BEST_LOWEST`] to
    /// [`BEST_HIGHEST`] up, in the morning or the evening, that reaches the most (the lowest of equals).
    pub fn best(&self, sunlit: impl Fn(Vec3) -> f32) -> (f32, f32) {
        let suns = self.suns(BEST_LOWEST, BEST_HIGHEST, sunlit);
        suns.into_iter().reduce(|best, s| if s.1 > best.1 + 1e-4 { s } else { best }).expect("one sun at the least")
    }

    /// The suns from `low` to `high` degrees up (each lowered to half the day's highest), a degree apart, low to high:
    /// the hour and the road's share of the side, morning or evening, that reaches more (the evening on a tie).
    fn suns(&self, low: f32, high: f32, sunlit: impl Fn(Vec3) -> f32) -> Vec<(f32, f32)> {
        let half = solar(self.latitude, self.day, 12.0).0 / 2.0;
        let (low, high) = (low.min(half), high.min(half));
        (0..=((high - low).max(0.0) as u32))
            .map(|k| {
                let sides = [false, true].map(|morning| {
                    let hour = hour_at(self.latitude, self.day, low + k as f32, morning);
                    let (up, compass) = solar(self.latitude, self.day, hour);
                    (hour, sunlit(toward(self.bake_azimuth - (compass - self.bake_compass), up)))
                });
                if sides[1].1 > sides[0].1 {
                    sides[1]
                } else {
                    sides[0]
                }
            })
            .collect()
    }
}

/// [`Daylight::ambient`] and [`Daylight::tint`] for a sun `elevation` degrees up.
pub fn ambient_at(elevation: f32) -> (f32, Vec3) {
    let ambient = 0.15 + 0.85 * smooth(NIGHT, 4.0, elevation);
    (ambient, Vec3::new(0.72, 0.84, 1.12).lerp(Vec3::ONE, smooth(-4.0, 15.0, elevation)))
}

fn smooth(low: f32, high: f32, x: f32) -> f32 {
    let t = ((x - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Toward a sun at azimuth `az` (degrees from +x toward +z) and elevation `el` (degrees above the horizon).
fn toward(az: f32, el: f32) -> Vec3 {
    let (az, el) = (az.to_radians(), el.to_radians());
    Vec3::new(el.cos() * az.cos(), el.sin(), el.cos() * az.sin())
}

/// Toward a sun `elevation` degrees up at `compass` degrees (clockwise from north) on a stage whose north is `north`.
pub fn compass_sun(north: Vec3, elevation: f32, compass: f32) -> Vec3 {
    toward(azimuth(north) - compass, elevation)
}

/// The azimuth of `toward`'s direction, degrees.
fn azimuth(dir: Vec3) -> f32 {
    dir.z.atan2(dir.x).to_degrees()
}

/// Least squares slope of `y` on `x`, and the correlation.
fn slope(xs: &[f32], ys: &[f32]) -> (f32, f32) {
    let n = xs.len().max(1) as f64;
    let mx = xs.iter().map(|&x| x as f64).sum::<f64>() / n;
    let my = ys.iter().map(|&y| y as f64).sum::<f64>() / n;
    let (mut sxx, mut syy, mut sxy) = (0.0, 0.0, 0.0);
    for (&x, &y) in xs.iter().zip(ys) {
        let (dx, dy) = (x as f64 - mx, y as f64 - my);
        sxx += dx * dx;
        syy += dy * dy;
        sxy += dx * dy;
    }
    if sxx == 0.0 || syy == 0.0 {
        return (0.0, 0.0);
    }
    ((sxy / sxx) as f32, (sxy / (sxx * syy).sqrt()) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_climate_follows_the_rally_or_the_country() {
        use crate::skylight::Climate::*;
        assert_eq!(
            [10, 21, 33, 45, 54, 65].map(|map| climate(map, None, false)),
            [Clean, Maritime, Arid, Clean, Maritime, Continental]
        );
        assert_eq!(
            [Some("gb"), Some("GR"), Some("DE"), Some("FR"), Some("FI"), None].map(|c| climate(500, c, false)),
            [Maritime, Arid, Continental, Clean, Clean, Clean]
        );
        assert_eq!(climate(500, Some("DE"), true), Clean, "a snow stage's air is clean");
    }

    #[test]
    fn open_ground_is_the_light_most_vertices_keep_without_the_sun() {
        let bake = Relight {
            bake_sun: Vec3::Y,
            strength: 0.4,
            r: 1.0,
            open: 1.0,
            sun: Vec3::ONE,
            ambient: 1.0,
            tint: Vec3::ONE,
            lamps: 0.0,
        };
        // Ground (facing 1) and walls (facing 0): 0.3 ambient and the sun's 0.4 on the ground; one vertex in deep shade.
        let faces = [Vec3::Y, Vec3::Y, Vec3::X, Vec3::Z, Vec3::Y];
        let ys = [0.7, 0.7, 0.3, 0.3, 0.1];
        assert!((open(&faces, &ys, &bake) - 0.3).abs() < 1e-6);
        assert_eq!(open(&[], &[], &bake), 1.0);
    }

    #[test]
    fn the_sun_is_overhead_at_noon_on_the_equator_at_the_equinox() {
        let (elevation, _) = solar(0.0, 80.0, 12.0);
        assert!(elevation > 88.0, "{elevation}");
    }

    #[test]
    fn the_moon_is_where_the_almanac_puts_it() {
        // Meeus, Astronomical Algorithms, example 47.a: 1992 April 12, 0h; right ascension 134.69, declination 13.77.
        let jd = 2_448_724.5;
        let (ra, dec) = equatorial(moon_ecliptic(jd), jd);
        assert!((ra.to_degrees() - 134.69).abs() < 0.5 && (dec.to_degrees() - 13.77).abs() < 0.5, "{ra} {dec}");
    }

    #[test]
    fn the_moon_is_full_at_the_2004_eclipse_and_dark_when_new() {
        // The total lunar eclipse of 2004 October 28, 03:04 UT (day 302); new moon October 14, 02:48 UT.
        let (_, _, full) = lunar(0.0, 0.0, 302.0, 3.07);
        let (_, _, new) = lunar(0.0, 0.0, 288.0, 2.8);
        assert!(full > 0.9 && new < 0.01, "{full} {new}");
        // A full moon rises at sunset and stands highest at midnight, in the south.
        let (up, compass, _) = lunar(46.0, 6.9, 302.0, 0.0);
        assert!(up > 30.0 && (150.0..210.0).contains(&compass), "{up} {compass}");
    }

    #[test]
    fn the_northern_sun_rises_in_the_east_and_sets_in_the_west() {
        let (morning, east) = solar(50.0, 172.0, 7.0);
        let (evening, west) = solar(50.0, 172.0, 17.0);
        assert!(morning > 0.0 && (morning - evening).abs() < 0.5);
        assert!((60.0..120.0).contains(&east) && (240.0..300.0).contains(&west), "{east} {west}");
    }

    #[test]
    fn a_stage_that_states_its_north_keeps_the_sun_path_to_its_compass() {
        // A converted stage's bake: the sun 30 degrees up toward +x and a little -z (compass 102, a morning's), north +z.
        let bake = Relight {
            bake_sun: Vec3::new(0.843359, 0.503774, -0.186968),
            strength: 0.4,
            r: 1.0,
            open: 1.0,
            sun: Vec3::ONE,
            ambient: 1.0,
            tint: Vec3::ONE,
            lamps: 0.0,
        };
        let base = Atmosphere { north: Some(Vec3::Z), ..Atmosphere::default() };
        let clock = Clock::new(base, bake, site(0, None, Some("FR"), "", false), 'O', None, true);
        assert!(clock.bake_hour < 12.0, "{}", clock.bake_hour);
        let toward = |hour: f32| clock.daylight(hour).toward;
        // Noon's sun stands in the south (-z), the morning's in the east (+x), the evening's in the west.
        assert!(toward(12.0).z < -0.5 && toward(12.0).x.abs() < 0.01, "{}", toward(12.0));
        assert!(toward(8.0).x > 0.5 && toward(16.0).x < -0.5, "{} {}", toward(8.0), toward(16.0));
        let (up, compass) = (clock.daylight(15.0).elevation, solar(46.0, 110.0, 15.0).1);
        assert!(toward(15.0).distance(compass_sun(Vec3::Z, up, compass)) < 1e-4);
    }

    #[test]
    fn golden_hour_climbs_until_the_sun_reaches_the_road() {
        let site = site(41, None, None, "", false);
        let bake = Relight {
            bake_sun: toward(0.0, 30.0),
            strength: 0.4,
            r: 1.0,
            open: 1.0,
            sun: Vec3::ONE,
            ambient: 1.0,
            tint: Vec3::ONE,
            lamps: 0.0,
        };
        let clock = Clock::new(Atmosphere::default(), bake, site, 'E', None, true);
        let up = |toward: Vec3| toward.y.asin().to_degrees();
        let at = |hour: f32| solar(site.0, site.2, hour).0;
        // An open stage keeps the 6-degree evening sun.
        assert_eq!(clock.golden(|_| 1.0), (Moment::Golden.hour(site), 1.0));
        // A forest whose road the sun reaches from 12 degrees up, more so in the morning.
        let forest = |toward: Vec3| if up(toward) < 11.5 { 0.1 } else { 0.5 + 0.1 * f32::from(toward.x > 0.0) };
        let (hour, share) = clock.golden(forest);
        assert!((at(hour) - 12.0).abs() < 0.3 && share >= GOLDEN_SUNLIT, "{hour} {share}");
        // A sun that never reaches enough: the lowest reaching most of the best, the highest's.
        let (hour, share) = clock.golden(|toward| up(toward) / 100.0);
        let most = GOLDEN_HIGHEST.min(at(12.0) / 2.0) / 100.0;
        assert!(share >= GOLDEN_OF_MOST * most && share < GOLDEN_OF_MOST * most + 0.011, "{hour} {share}");
    }

    #[test]
    fn best_light_is_the_sun_that_reaches_the_most_road() {
        let site = site(41, None, None, "", false);
        let bake = Relight {
            bake_sun: toward(0.0, 30.0),
            strength: 0.4,
            r: 1.0,
            open: 1.0,
            sun: Vec3::ONE,
            ambient: 1.0,
            tint: Vec3::ONE,
            lamps: 0.0,
        };
        let clock = Clock::new(Atmosphere::default(), bake, site, 'E', None, true);
        let up = |toward: Vec3| toward.y.asin().to_degrees();
        let at = |hour: f32| solar(site.0, site.2, hour).0;
        // Open ground: all equal, so the lowest sun of the band.
        let (hour, _) = clock.best(|_| 1.0);
        assert!((at(hour) - BEST_LOWEST).abs() < 0.3, "{hour}");
        // A road lit best at 12 degrees (the band stops at half the day's highest sun, 15 here in October).
        let (hour, share) = clock.best(|toward| 1.0 - (up(toward) - 12.0).abs() / 100.0);
        assert!((at(hour) - 12.0).abs() < 0.3 && share > 0.99, "{hour} {share}");
    }
}
