//! The interface a launcher or the command line calls: converts one variant of an installed stage into a BTB stage.
//! Nothing here prints, reads the environment or exits the process.
use crate::content::Content;
use crate::course::Course;
use crate::kit::Kit;
use crate::level::Levels;
use crate::listing::{variants, Variant};
use crate::package::Package;
use crate::{course, level, pacenotes, scenery, solid, surface, texture};
use rbr_btb_writer::bank::TextureZip;
use rbr_btb_writer::control::Control;
use rbr_btb_writer::convert::{convert, Game, Input, Options as Writing, Report};
use rbr_btb_writer::geometry::Triangle;
use rbr_btb_writer::ini::country_code;
use rbr_btb_writer::pacenotes::Note;
use rbr_btb_writer::road::Line;
use std::path::PathBuf;

/// The file a conversion leaves in its stage's folder: what it was made from. It marks the stage as one of ours.
pub const CONVERSION_FILE: &str = "acr-conversion.json";

/// Whether the converted stage in `folder` runs its road the other way: the lists' ids of those end in "reverse".
pub fn is_reverse(folder: &std::path::Path) -> bool {
    rbr_btb_writer::preview::converted_from(folder, CONVERSION_FILE, "variant")
        .is_some_and(|id| id.to_lowercase().ends_with("reverse"))
}

/// The sun over the stage late on a summer morning and the renderer's own air; the levels lie with north at the stage's +z.
/// The levels place their own grass, so the renderer adds none: with `whole_track` it grows only on materials marked for
/// it, and none are.
const SETTINGS_INI: &str = "[SETTINGS]\nsunDirection=-0.30,-0.75,0.59\n\n[ReRbrAir]\nmist=0\nnorth=0, 0, 1\n\n\
    [ReRbrGrass]\nwhole_track=1\n";

pub struct Options {
    /// The stage folder's name; [`default_name`] when `None`.
    pub name: Option<String>,
    /// The folder the stage goes in; the player's tracks folder when `None`.
    pub out: Option<PathBuf>,
    pub replace: bool,
    pub draw_corridor: f64,
    pub collision_corridor: f64,
    pub lod: f64,
    pub control: Control,
}

impl Options {
    pub fn new(control: Control) -> Options {
        Options {
            name: None,
            out: None,
            replace: false,
            draw_corridor: 5000.,
            collision_corridor: 75.,
            lod: 1000.,
            control,
        }
    }
}

struct Source<'a> {
    variant: &'a Variant,
    calls: Vec<course::Call>,
    picture: Option<Vec<u8>>,
}

impl Game for Source<'_> {
    fn marker(&self) -> &'static str {
        CONVERSION_FILE
    }

    fn prefix(&self) -> &'static str {
        "acr"
    }

    fn credits(&self) -> [String; 3] {
        let from = self.variant.list.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        [
            format!("Assetto Corsa Rally ({})", self.variant.location),
            "Assetto Corsa Rally local conversion".into(),
            format!("Converted locally from {} ({from})", self.variant.id),
        ]
    }

    fn provenance(&self) -> serde_json::Map<String, serde_json::Value> {
        let v = self.variant;
        let own = serde_json::json!({ "source": v.list, "variant": v.id, "level": v.level });
        own.as_object().cloned().unwrap_or_default()
    }

    fn physics(&self, along: Vec<(u8, f64)>) -> &'static str {
        surface::physics(along)
    }

    fn calls(&self, line: &Line, start: f64, finish: f64) -> Vec<Note> {
        if self.calls.is_empty() {
            rbr_btb_writer::pacenotes::notes(&line.points, &line.at, start, finish)
        } else {
            pacenotes::notes(&self.calls, start, finish)
        }
    }

    fn picture(&self) -> Option<&[u8]> {
        self.picture.as_deref()
    }

    fn settings(&self, _: &mut TextureZip, _: &dyn Fn() -> Option<[f64; 4]>, _: [f64; 2]) -> Result<String, String> {
        Ok(SETTINGS_INI.into())
    }
}

/// The widest level of a menu's picture taken: the launcher's cards show it smaller.
const PICTURE: u32 = 2048;

/// The picture the game's menu shows of the variant, as a PNG file.
fn picture(content: &Content, variant: &Variant) -> Result<Option<Vec<u8>>, String> {
    let (width, height, mut rgba) = match (variant.kit.as_ref().and_then(Kit::picture), &variant.picture) {
        (Some(own), _) => own?,
        (None, Some(path)) => {
            let texture = texture::read(&Package::open(content, path)?, PICTURE)?;
            (texture.width, texture.height, texture.rgba())
        }
        (None, None) => return Ok(None),
    };
    // The menu's materials do not read it as a colour's opacity.
    rgba.chunks_exact_mut(4).for_each(|t| t[3] = 255);
    rbr_image::encode_png(width, height, &rgba).map(Some).map_err(|e| e.to_string())
}

/// The stage folder of a variant when none is given.
pub fn default_name(variant: &Variant) -> String {
    format!("ACR_{}", variant.id)
}

/// Converts the variant `id` of the installed stages.
pub fn import(content: &Content, id: &str, options: &Options) -> Result<Report, String> {
    let control = &options.control;
    let variants = variants(content)?;
    let variant = variants.iter().find(|v| v.id == id).ok_or_else(|| format!("no stage {id} is installed"))?;
    control.say(&format!("reading {}", variant.title));
    let (levels, course, baked, rest) = match &variant.kit {
        Some(kit) => {
            let kit = kit.read()?;
            (Levels::default(), kit.course, kit.collision, Some((kit.drawn, kit.own)))
        }
        None => {
            let levels = level::load(content, &variant.level, &variant.layers)?;
            let (course, baked) = (course::read(content, &levels)?, crate::collision::read(content, &levels)?);
            (levels, course, baked, None)
        }
    };
    let Course { line, start, finish, splits, calls } = course;
    control.say(&format!(
        "course {:.0} m on a {:.0} m road line, {} calls",
        finish - start,
        line.length(),
        calls.len()
    ));
    control.check()?;
    let solid = solid::read(&baked, &line, options.collision_corridor);
    drop(baked);
    control.say(&format!(
        "{} collision triangles; {} colliders under the ground left out",
        solid.triangles.len(),
        solid.buried
    ));
    control.check()?;
    let (drawn, own) = match rest {
        Some(rest) => rest,
        None => (scenery::drawn(&levels, control)?, Vec::new()),
    };
    let mut scenery = scenery::read(content, &levels, drawn, &line, control)?;
    drop(levels);
    for (material, triangles) in own {
        let at = Some(scenery.materials.len() as u32);
        scenery.materials.push(material);
        scenery.drawn.extend(triangles.into_iter().map(|t| Triangle { material: at, ..t }));
    }
    let out = match &options.out {
        Some(out) => out.clone(),
        None => rbr_btb::player::tracks().ok_or("no player tracks folder; pass --out")?,
    };
    let input = Input {
        title: variant.title.clone(),
        country: country_code(&variant.country),
        place: variant.place,
        length: finish - start,
        line,
        start,
        finish,
        splits,
        circuit: variant.circuit,
        materials: scenery.materials,
        drawn: scenery.drawn,
        layer: scenery.layer,
        instanced: scenery.instanced,
        collision: solid.triangles,
        people: scenery.people,
    };
    let writing = Writing {
        out,
        name: options.name.clone().unwrap_or_else(|| default_name(variant)),
        draw_corridor: options.draw_corridor,
        collision_corridor: options.collision_corridor,
        lod: options.lod,
        replace: options.replace,
        control: control.clone(),
    };
    let picture = picture(content, variant).unwrap_or_else(|e| {
        control.say(&format!("no menu picture: {e}"));
        None
    });
    convert(input, &Source { variant, calls, picture }, &writing)
}
