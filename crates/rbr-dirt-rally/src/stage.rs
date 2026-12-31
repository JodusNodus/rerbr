//! One route to a BTB stage folder: what DiRT Rally's stages have of their own in the shared build
//! ([`rbr_btb_writer::convert`]).
use crate::surface;
pub use rbr_btb_writer::assembly::Corners;
use rbr_btb_writer::bank::TextureZip;
use rbr_btb_writer::convert::{self, Game};
pub use rbr_btb_writer::convert::{
    Input, Instanced, Layers, Material, Model, Options, Placed, Report, GRID_BEHIND, SEAM_BEHIND,
};
use rbr_btb_writer::pacenotes::{self, Note};
use rbr_btb_writer::road::Line;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The file a conversion leaves in its stage's folder: what it was made from. It marks the stage as one of ours.
pub const CONVERSION_FILE: &str = "dr-conversion.json";

/// Whether the converted stage in `folder` runs its route's road the other way: an odd route number
/// (`greece/ghymno_rally_01/route_1`).
pub fn is_reverse(folder: &std::path::Path) -> bool {
    rbr_btb_writer::preview::converted_from(folder, CONVERSION_FILE, "route")
        .and_then(|id| id.rsplit("route_").next()?.parse::<u32>().ok())
        .is_some_and(|n| n % 2 == 1)
}

/// What a route brings besides its course and scenery.
#[derive(Default)]
pub struct Source {
    /// Of DiRT Rally 2.0 (an archive), not DiRT Rally (loose files).
    pub dirt2: bool,
    /// The route folder it comes from, and its id (`greece/ghymno_rally_01/route_0`).
    pub source: PathBuf,
    pub route: String,
    /// The codriver's calls ([`crate::pacenotes`]); the corners graded from the line when there are none.
    pub calls: Vec<crate::route::Call>,
    /// Where the surfaces came from, for the conversion file (`"track.jpk"`, or the drawn terrain's fallback).
    pub collision_source: &'static str,
    /// Surface counts by source code, for the conversion file.
    pub surface_counts: BTreeMap<String, usize>,
    /// The stage's look (`[ReRbrAir]`), when the area's files state it.
    pub lighting: Option<crate::lighting::Lighting>,
    /// The area's colour grade, a PNG (`grade::Grade::png`), written as `[ReRbrAir]` `grade`.
    pub grade: Option<Vec<u8>>,
    /// The area's ground cover: where grass grows and its tufts.
    pub grass: Option<crate::grass::AreaGrass>,
}

/// Metres a texel of the grass cover map is wide.
const COVER_TEXEL: f64 = 2.;

/// The stage's `settings.ini`: the sun and the renderer's own air, north the stage's +z (as for AC's frame). The
/// bakes carry DiRT Rally's own ambient, so the clear sky's blue is kept only in part (`sky_tint`, by eye on five routes:
/// at 0 Wales' roads turn brown, at 0.3 Pikes Peak's asphalt blue). The sun's direction is every converter's constant, not
/// the area's `rotationangle`, whose zero is unknown (`notes/dirt-rally.md`).
const SETTINGS_INI: &str =
    "[SETTINGS]\nsunDirection=-0.843359,-0.503774,0.186968\n\n[ReRbrAir]\nmist=0\nsky_tint=0.2\nnorth=0, 0, 1\n";

/// `settings.ini` with the area's own haze, grade and sun tint (`lighting::Lighting`) in `[ReRbrAir]`, and the colour
/// grade's file `grade`.
fn settings_ini(lighting: Option<&crate::lighting::Lighting>, grade: Option<&str>) -> String {
    let grade = grade.map(|file| format!("grade={file}\n")).unwrap_or_default();
    format!("{SETTINGS_INI}{}{grade}", lighting.map(crate::lighting::Lighting::ini).unwrap_or_default())
}

impl Game for Source {
    fn marker(&self) -> &'static str {
        CONVERSION_FILE
    }

    fn prefix(&self) -> &'static str {
        "dr"
    }

    fn credits(&self) -> [String; 3] {
        let game = if self.dirt2 { "DiRT Rally 2.0" } else { "DiRT Rally" };
        [
            format!("Codemasters ({game})"),
            format!("{game} local conversion"),
            format!("Converted locally from {}", self.route),
        ]
    }

    fn provenance(&self) -> serde_json::Map<String, serde_json::Value> {
        let own = serde_json::json!({
            "source": self.source, "route": self.route, "collision_source": self.collision_source,
            "surface_triangles": self.surface_counts,
        });
        own.as_object().cloned().unwrap_or_default()
    }

    fn physics(&self, along: Vec<(u8, f64)>) -> &'static str {
        surface::physics(along)
    }

    fn weathers(&self, id: u8) -> [u8; 3] {
        surface::weathers(id)
    }

    fn calls(&self, line: &Line, start: f64, finish: f64) -> Vec<Note> {
        if self.calls.is_empty() {
            pacenotes::notes(&line.points, &line.at, start, finish)
        } else {
            crate::pacenotes::notes(&self.calls, &line.points, &line.at, start, finish)
        }
    }

    fn settings(
        &self,
        bank: &mut TextureZip,
        area: &dyn Fn() -> Option<[f64; 4]>,
        origin: [f64; 2],
    ) -> Result<String, String> {
        let grade = self.grade.as_ref().map(|png| bank.put(png.clone(), "png")).transpose()?;
        let mut settings = settings_ini(self.lighting.as_ref(), grade.as_deref());
        // The grass: the cover map over the drawn ground, the tufts' atlas and the `[ReRbrGrass]` section that names them.
        let Some((grass, rect)) = self.grass.as_ref().zip(self.grass.as_ref().and_then(|_| area())) else {
            return Ok(settings);
        };
        let cover = bank.put(grass.grass.cover(rect, origin, COVER_TEXEL).png()?, "png")?;
        let atlas = bank.put(grass.tufts.atlas.clone(), "dds")?;
        settings.push('\n');
        settings.push_str(&grass.tufts.section(&atlas, &cover, rect));
        Ok(settings)
    }

    fn track_ini(&self) -> String {
        self.lighting.map(|l| l.info_ini()).unwrap_or_default()
    }
}

/// Writes `input` to `options.out/options.name` ([`convert::convert`]).
pub fn convert(input: Input, source: &Source, options: &Options) -> Result<Report, String> {
    convert::convert(input, source, options)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbr_btb_writer::control::Control;
    use rbr_btb_writer::geometry::Triangle;
    use std::sync::{atomic::AtomicBool, Arc};

    /// A strip from `x0` to `x1` along y from -20 to 620 m, two triangles every 20 m.
    fn strip(x0: f64, x1: f64, material: u32) -> Vec<Triangle> {
        let t = |pos: [[f64; 3]; 3]| Triangle {
            pos,
            uv: [[0.; 2]; 3],
            normal: [[0., 0., 1.]; 3],
            material: Some(material),
        };
        // The BTB mesh's winding: clockwise seen from above.
        (0..32)
            .flat_map(|i| {
                let (y0, y1) = (f64::from(i) * 20. - 20., f64::from(i) * 20.);
                [t([[x0, y0, 0.], [x0, y1, 0.], [x1, y0, 0.]]), t([[x1, y0, 0.], [x0, y1, 0.], [x1, y1, 0.]])]
            })
            .collect()
    }

    #[test]
    fn the_grade_file_joins_the_air_section() {
        assert!(!settings_ini(None, None).contains("grade="));
        assert!(settings_ini(None, Some("ac_00001.png")).ends_with("north=0, 0, 1\ngrade=ac_00001.png\n"));
    }

    #[test]
    fn a_straight_course_writes_a_stage_whose_cells_check() {
        let out = std::env::temp_dir().join(format!("rbr-dirt-rally-stage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out);
        let input = || Input {
            title: "Test".into(),
            country: Some("GR"),
            place: Some([38.5, 22.5]),
            length: 480.,
            line: Line::new((0..=60).map(|i| [0., f64::from(i) * 10., 0.]).collect(), vec![6.; 61]),
            start: 60.,
            finish: 540.,
            circuit: false,
            splits: vec![300.],
            materials: vec![Material { name: "road".into(), ..Material::default() }],
            drawn: strip(-4., 4., 0),
            layer: Vec::new(),
            instanced: Instanced::default(),
            collision: [strip(-4., 4., 17), strip(-30., -4., 113)].concat(),
        };
        let options = Options {
            out: out.clone(),
            name: "DR_test".into(),
            draw_corridor: 300.,
            collision_corridor: 75.,
            lod: 1000.,
            replace: false,
            control: Control::new(|_| {}, Arc::new(AtomicBool::new(false))),
        };
        let report = convert(input(), &Source::default(), &options).unwrap();
        assert_eq!(
            (report.physics, report.length, report.drawn_triangles, report.collision_triangles),
            ("gravel", 480., 64, 128)
        );
        let read = |file: &str| std::fs::read_to_string(report.folder.join(file)).unwrap();
        assert!(read("track.ini").contains("physics=gravel\n") && read("track.ini").contains("countrycode=GR\n"));
        assert!(read("track.ini").contains("latitude=38.5000\nlongitude=22.5000\n"));
        let notes = read("pacenotes.ini");
        assert!(
            notes.contains("type=21\nflag=0\ndistance=50.0000") && notes.contains("type=23\nflag=0\ndistance=290.0000")
        );
        assert!(read("mat.ini").contains("data0=17 17") && read("mat.ini").contains("wet0=115 115"));
        // A second conversion only replaces with --replace.
        assert!(convert(input(), &Source::default(), &options).is_err());
        assert!(convert(input(), &Source::default(), &Options { replace: true, ..options }).is_ok());
        let _ = std::fs::remove_dir_all(&out);
    }

    #[test]
    fn a_lap_writes_a_closed_ring_circuit() {
        let out = std::env::temp_dir().join(format!("rbr-dirt-rally-circuit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out);
        // Up one strip and back down the next: 1240 m, the lap line (arc 0) at the foot of the first.
        let mut points: Vec<[f64; 3]> = (0..=60).map(|i| [0., f64::from(i) * 10., 0.]).collect();
        points.extend((0..=60).map(|i| [20., 600. - f64::from(i) * 10., 0.]));
        points.push(points[0]);
        let line = Line::new(points, vec![6.; 123]);
        let length = line.length();
        let collision = strip(-4., 24., 17);
        let input = Input {
            title: "Test".into(),
            country: None,
            place: None,
            length,
            line,
            start: 10.,
            finish: 10. + length,
            circuit: true,
            splits: vec![300., 900.],
            materials: vec![Material { name: "road".into(), ..Material::default() }],
            drawn: strip(-4., 4., 0),
            layer: Vec::new(),
            instanced: Instanced::default(),
            collision,
        };
        let options = Options {
            out: out.clone(),
            name: "DR_circuit".into(),
            draw_corridor: 300.,
            collision_corridor: 75.,
            lod: 1000.,
            replace: false,
            control: Control::new(|_| {}, Arc::new(AtomicBool::new(false))),
        };
        let report = convert(input, &Source::default(), &options).unwrap();
        let read = |file: &str| std::fs::read_to_string(report.folder.join(file)).unwrap();
        assert!(read("track.ini").contains("circuit=1\n"));
        // The ring starts at the lap line, 10 m up the first strip, and ends where it began; the car stands 1 m past it.
        let keys: Vec<Vec<f64>> = read("driveline.ini")
            .lines()
            .filter(|l| l.starts_with('K'))
            .map(|l| l.split('=').nth(1).unwrap().split(',').map(|v| v.trim().parse().unwrap()).collect())
            .collect();
        let (first, last) = (&keys[0], keys.last().unwrap());
        assert_eq!(first[..3], last[..3]);
        assert!((last[6] - length).abs() < 0.01, "{}", last[6]);
        // The start, finish and end keys lie far past the lap, the splits along it from the line (as given); no calls.
        let notes = read("pacenotes.ini");
        for key in
            ["type=21\nflag=0\ndistance=40000", "type=22\nflag=0\ndistance=40010", "type=24\nflag=0\ndistance=40020"]
        {
            assert!(notes.contains(key), "{key}");
        }
        assert!(
            notes.contains("count=5") && notes.contains("distance=300.0000") && notes.contains("distance=900.0000")
        );
        let spawn = read("spawn.ini");
        assert!(spawn.contains("m12=-10\n") && spawn.contains("m14=-289\n") && spawn.contains("angleZ=0"), "{spawn}");
        let _ = std::fs::remove_dir_all(&out);
    }
}
