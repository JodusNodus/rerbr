//! A course and what stands around it to a BTB stage folder: drawn tiles, collision, driveline, timing, calls, spawn,
//! `track.ini`. The input is in the stage's world (z up, right handed, metres) and in the BTB mesh's winding (clockwise
//! seen from outside); what differs between the games it comes from is their [`Game`].
use crate::assembly::{collision_meshes, mesh, snap_to_ground, Builder, Corners, Course};
use crate::bank::TextureZip;
use crate::control::Control;
use crate::corridor::{ground_near, Corridor};
use crate::geometry::{Grid, Triangle, FAR_REACH, SCENERY_CELL};
use crate::materials::{self, Extras};
use crate::objects::Objects;
use crate::pacenotes::{self, Note};
use crate::preview;
use crate::road::Line;
use crate::stage::{publish, Destination};
use crate::{ini, surfaces, textures};
use rbr_btb::people::{self, Figure};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What a converter writes its own way.
pub trait Game {
    /// The file a conversion leaves in its stage's folder, what it was made from: it marks the stage as the converter's.
    fn marker(&self) -> &'static str;
    /// The start of its objects' and materials' names.
    fn prefix(&self) -> &'static str;
    /// `track.ini`'s author, version and comment.
    fn credits(&self) -> [String; 3];
    /// What the marker file says besides what every conversion does.
    fn provenance(&self) -> serde_json::Map<String, serde_json::Value>;

    /// The stage's `physics=` by the surface ids along the drive and the metres each covers.
    fn physics(&self, along: Vec<(u8, f64)>) -> &'static str {
        surfaces::physics(along)
    }

    /// A surface id in dry, damp and wet weather.
    fn weathers(&self, id: u8) -> [u8; 3] {
        surfaces::weathers(id)
    }

    /// The codriver's calls on the stage's line between the start and the finish (arc lengths on it).
    fn calls(&self, line: &Line, start: f64, finish: f64) -> Vec<Note> {
        pacenotes::notes(&line.points, &line.at, start, finish)
    }

    /// `settings.ini`. Its textures go in the bank; `area` is the drawn ground's `[x0, y0, x1, y1]` about `origin`.
    fn settings(
        &self,
        bank: &mut TextureZip,
        area: &dyn Fn() -> Option<[f64; 4]>,
        origin: [f64; 2],
    ) -> Result<String, String>;

    /// The picture its menus show of the stage, a PNG file: the folder's [`preview::FILE`]. Without one the viewer can make
    /// it ([`preview::render`]).
    fn picture(&self) -> Option<&[u8]> {
        None
    }

    /// More of `track.ini`.
    fn track_ini(&self) -> String {
        String::new()
    }
}

/// What the renderer needs to draw a material's layers per pixel (`ReRbrLayer*`): DDS files and numbers, shared by
/// `Arc`.
#[derive(Clone)]
pub struct Layers {
    pub diffuse: Arc<Vec<u8>>,
    /// The layers' weights in the mask's channels at the drawn coordinates; `None`: the vertices' ([`Input::layer`]).
    pub mask: Option<Arc<Vec<u8>>>,
    /// The layers lie on the ground's plan, else at the vertices' coordinates ([`Input::layer`]).
    pub plan: bool,
    /// The layers' textures in order; the missing ones repeat the first (their weight is 0).
    pub details: [Arc<Vec<u8>>; 4],
    /// Each detail's `(u, v)` repeats per layer unit (the first layer's own repeat is the coordinates'), a metre on the
    /// plan.
    pub scale: [[f32; 2]; 4],
    /// The whole number of layer units a mesh's coordinates may be shifted by without moving any layer's tiling.
    pub period: f32,
    pub magic: f32,
    /// `DetailBlendScale` of a road whose second and third details carry their blend maps in the alpha (`ReRbrLayerBlend`).
    pub blend: Option<f32>,
    /// How steeply the second to fourth layers rise out of those before them, their heights in the details' alpha
    /// (`ReRbrLayerRise`).
    pub rise: Option<[f32; 3]>,
    /// The normal map of the layer that weighs most over the material's first mesh, read at that layer's repeat
    /// (`None` where the layer has no real one).
    pub normal: Option<(Arc<Vec<u8>>, [f32; 2])>,
}

/// A drawn material: its `materials.ini` section and the DDS it draws.
#[derive(Default)]
pub struct Material {
    pub name: String,
    /// The diffuse texture as a DDS file, shared by the materials that differ in their range; `None` draws a flat grey.
    pub dds: Option<Arc<Vec<u8>>>,
    /// Drawn with alpha (foliage, decals).
    pub transparent: bool,
    /// How far it is drawn, metres; `None` for the stage's default (`lod` for alpha, ReRBR's far plane otherwise).
    /// Props are small: they are drawn as far as their size holds.
    pub range: Option<f64>,
    /// From how far it is drawn, metres: the far ground, a prop's coarser level.
    pub lod_in: f64,
    /// The ground the renderer sums per pixel (`ReRbrLayer*`): `dds` stays the fallback of a reader without them.
    pub layers: Option<Layers>,
    /// The normal map (`TNormalMap`) and the specular map (`TSpecularMap`) of a prop, as DDS files.
    pub normal: Option<Arc<Vec<u8>>>,
    pub specular: Option<Arc<Vec<u8>>>,
    /// Its faces are not seen from behind (`ReRbrOneSided=1`).
    pub one_sided: bool,
    /// Its textures hold the surfaces' real reflectance (`ReRbrMeasured=1`).
    pub measured: bool,
    /// Still water (`ReRbrWater`), open all over; only of what is drawn where it stands, as an instance has no
    /// coordinates to say so.
    pub water: bool,
    /// Ground the grass grows on (`ReRbrGrass=1`), for a stage whose [`Game::settings`] have a cover map to say where.
    pub grows: bool,
    /// The side of the tile this material's baked triangles are written in, metres (a wide ground tile is one
    /// draw); 0 takes the scenery cell ([`SCENERY_CELL`]).
    pub cell: f64,
    /// `ReRbrLight`'s ambient and diffuse factors (a far billboard's, which stands in no shade of its own).
    pub light: Option<[f32; 2]>,
}

impl Material {
    /// The section's bump and highlight: the maps go into the bank, the highlight is ReRBR's own constant.
    fn extras(&self, bank: &mut TextureZip) -> Result<Extras, String> {
        let mut put = |dds: &Option<Arc<Vec<u8>>>| dds.as_ref().map(|d| bank.put(d.to_vec(), "dds")).transpose();
        let (normal, specular) = (put(&self.normal)?, put(&self.specular)?);
        let highlight = specular.is_some().then_some(HIGHLIGHT);
        let (light, one_sided, measured, water) = (self.light, self.one_sided, self.measured, self.water);
        Ok(Extras { normal, specular, highlight, light, one_sided, measured, water, ..Extras::default() })
    }
}

/// Writes the section `name` of `m`, with its layers on what is drawn where it stands, about the stage's `ground` origin:
/// the models of the instances have no coordinates for them.
fn section(
    out: &mut String,
    bank: &mut TextureZip,
    name: &str,
    m: &Material,
    ground: Option<[f64; 2]>,
) -> Result<(), String> {
    let layers = m.layers.as_ref().zip(ground);
    let texture = match (&m.dds, layers) {
        (Some(dds), _) => bank.put(dds.to_vec(), "dds")?,
        (None, Some((l, _))) => bank.put(l.details[0].to_vec(), "dds")?,
        (None, None) => bank.put(textures::flat([0.5, 0.5, 0.5, 1.]), "dds")?,
    };
    let mut extras = m.extras(bank)?;
    if m.grows {
        extras.grass = rbr_btb::scene::Grass::Grows(0);
    }
    if let Some((l, origin)) = layers {
        if let Some((dds, repeat)) = &l.normal {
            (extras.normal, extras.bump_scale) = (Some(bank.put(dds.to_vec(), "dds")?), Some(*repeat));
        }
        extras.bump_uv = true;
        let mut details: [String; 4] = Default::default();
        let diffuse = bank.put(l.diffuse.to_vec(), "dds")?;
        let mask = l.mask.as_ref().map(|mask| bank.put(mask.to_vec(), "dds")).transpose()?;
        for (slot, dds) in details.iter_mut().zip(&l.details) {
            *slot = bank.put(dds.to_vec(), "dds")?;
        }
        extras.layers = Some(materials::Layers {
            diffuse,
            mask,
            details,
            scale: l.scale,
            magic: l.magic,
            world: l.plan.then_some(origin),
            uv: l.mask.is_none() || !l.plan,
            blend: l.blend,
            height: None,
            rise: l.rise,
        });
    }
    materials::section_with(out, name, &texture, m.transparent, &extras);
    Ok(())
}

/// `(SpecularColor, SpecularPower)` of a prop with a specular map: the maps hold the intensity, the shader's own
/// constants are not on disk.
const HIGHLIGHT: (f32, f32) = (0.5, 40.);

/// A prop or tree's mesh in its own space, written once as a model (a `.x`) and drawn by its placements. The
/// triangles are in the stage's world axes (as [`Input::drawn`]) about the model's origin; `material` is the index
/// into `materials`.
pub struct Model {
    pub triangles: Vec<Triangle>,
    pub material: u32,
}

/// The placements of models that share them: one `.xform` of row-major Direct3D matrices (`rbr_btb::scene::place_point`),
/// in the BTB mesh's axes about the stage's world origin (the stage subtracts its own origin), one object per model.
pub struct Placed {
    pub models: Vec<usize>,
    pub matrices: Vec<[f32; 16]>,
}

/// Props and trees drawn as instances (`ReRbrInstanced=1`).
#[derive(Default)]
pub struct Instanced {
    pub models: Vec<Model>,
    pub placed: Vec<Placed>,
}

/// A prop is drawn as far as this many times its size: a metre-wide rock to 100 m, a tree of ten metres to a kilometre.
pub const PROP_REACH: f64 = 100.;
/// The draw ranges a prop takes, metres; materials are split by them.
pub const PROP_RANGES: [f64; 8] = [100., 150., 225., 340., 500., 750., 1000., 3000.];

/// The least of [`PROP_RANGES`] that holds `reach`, the farthest past them.
pub fn prop_range(reach: f64) -> f64 {
    PROP_RANGES.into_iter().find(|&r| r >= reach).unwrap_or(PROP_RANGES[PROP_RANGES.len() - 1])
}

/// A course ready to write, in the stage's world.
pub struct Input {
    pub title: String,
    pub country: Option<&'static str>,
    /// Latitude and longitude, `track.ini`'s own keys, where the country's default is far off.
    pub place: Option<[f64; 2]>,
    /// The road's centre line with its width, covering the start and finish with their margins.
    pub line: Line,
    /// The timed length the game gives it, metres.
    pub length: f64,
    /// Arc lengths on `line`.
    pub start: f64,
    pub finish: f64,
    pub splits: Vec<f64>,
    /// A lap: `line` is a closed ring that starts at the lap line (the spawn), `start..finish` is
    /// one lap of it and `splits` are arc lengths from its start.
    pub circuit: bool,
    pub materials: Vec<Material>,
    /// Drawn triangles, `material` the index into `materials`.
    pub drawn: Vec<Triangle>,
    /// The layers' own coordinates and weights of the first drawn triangles (the terrain's), for the materials with
    /// [`Material::layers`]: their `Triangle::uv` is the atlas.
    pub layer: Vec<Corners>,
    /// The props and trees drawn as instances.
    pub instanced: Instanced,
    /// Collision triangles, `material` the RBR surface id.
    pub collision: Vec<Triangle>,
    /// The people along it, drawn as ReRBR's own figures.
    pub people: Vec<Figure>,
}

pub struct Options {
    pub out: PathBuf,
    pub name: String,
    pub draw_corridor: f64,
    pub collision_corridor: f64,
    pub lod: f64,
    pub replace: bool,
    pub control: Control,
}

#[derive(Debug)]
pub struct Report {
    pub folder: PathBuf,
    pub length: f64,
    pub physics: &'static str,
    /// Triangles written (baked tiles, and each instanced model once).
    pub drawn_triangles: usize,
    /// Triangles the instances draw when all are in view.
    pub instanced_triangles: usize,
    pub collision_triangles: usize,
    pub textures: usize,
    pub max_cell_vertices: usize,
}

/// The corners of a triangle whose layers lie on the ground's plan: its metres, as the renderer reads them, and `given`'s
/// weights.
fn on_plan(t: &Triangle, given: Option<&Corners>) -> Corners {
    let weights = given.map_or_else(Default::default, |c| c.weights);
    Corners { uv: t.pos.map(|p| [p[0] as f32, -p[1] as f32]), weights }
}

/// Writes `input` to `options.out/options.name`, through a staging folder: a failed or cancelled conversion leaves
/// nothing, a replaced one is swapped in whole.
pub fn convert(input: Input, game: &dyn Game, options: &Options) -> Result<Report, String> {
    let name = Path::new(&options.name);
    if options.name.is_empty() || name.components().count() != 1 || name.file_name().is_none() {
        return Err("--name must be one folder name".into());
    }
    crate::stage::check_distances(options.draw_corridor, options.collision_corridor, options.lod)?;
    let to = Destination {
        out: &options.out,
        name: &options.name,
        replace: options.replace,
        marker: game.marker(),
        prefix: game.prefix(),
        replaces: "this converter made",
    };
    let (report, folder) = publish(&to, |staging| build(input, game, options, staging))?;
    Ok(Report { folder, ..report })
}

/// Where the car stands: 3.7 m behind the start line, the start grid's first slot on every DiRT Rally route.
pub const GRID_BEHIND: f64 = 3.7;
/// A circuit's car stands this far past the lap line (the ring's seam): on the seam itself a first step's progress can
/// come out just behind it, and the next step would count a lap.
pub const SEAM_BEHIND: f64 = 1.;

/// A large stage's triangles take gigabytes: each kind is let go once it is written.
fn build(input: Input, game: &dyn Game, options: &Options, folder: &Path) -> Result<Report, String> {
    let control = &options.control;
    let Course { mut line, start, finish, from, origin } =
        Course::new(&input.line, input.start, input.finish, input.circuit);
    let draw = Corridor::new(&line, options.draw_corridor, 100.);
    let collide = Corridor::new(&line, options.collision_corridor, 25.);

    // Collision first: the driveline's heights, the stage's physics and the spawn come from it.
    let collision: Vec<&Triangle> = input.collision.iter().filter(|t| collide.contains(&t.pos)).collect();
    if collision.is_empty() {
        return Err("no collision near the course".into());
    }
    let ground = Grid::new(collision.clone(), 4.);
    let (missing, along) = snap_to_ground(&mut line, &ground);
    if missing > line.points.len() / 100 {
        return Err(format!("{missing}/{} driveline points have no collision within 3 m", line.points.len()));
    }
    let physics = game.physics(along);
    control.say(&format!("physics={physics}; {missing}/{} driveline points without ground", line.points.len()));
    let (spawn, heading) = {
        let (p, tangent) = line.sample(if input.circuit { SEAM_BEHIND } else { (start - GRID_BEHIND).max(0.) });
        let (z, _) = ground_near(&ground, p).ok_or("no ground under the start position")?;
        ([p[0], p[1], z], tangent)
    };
    drop(ground);

    let mut objects = Objects::new(&folder.join("Objects.zip"), game.prefix())?;
    let mut bank = TextureZip::new(&folder.join("Textures.zip"))?;
    let (mut sections, mut names) = (String::new(), Vec::new());

    let area = || {
        let drawn = input.drawn.iter().filter(|t| draw.contains(&t.pos)).flat_map(|t| t.pos);
        let rect = drawn.fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |r, p| {
            [
                r[0].min(p[0] - origin[0]),
                r[1].min(p[1] - origin[1]),
                r[2].max(p[0] - origin[0]),
                r[3].max(p[1] - origin[1]),
            ]
        });
        (rect[2] > rect[0] && rect[3] > rect[1])
            .then(|| [rect[0].floor(), rect[1].floor(), rect[2].ceil(), rect[3].ceil()])
    };
    let settings = game.settings(&mut bank, &area, origin)?;

    // Drawn: each material's triangles in the draw corridor, by ReRBR's scenery cell. Their order alone is made here: each
    // tile is built as it is written, since all of a large stage's at once take more memory than its triangles.
    let mut order: Vec<(u32, [i32; 2], u32)> = Vec::new();
    for (i, t) in input.drawn.iter().enumerate().filter(|(_, t)| draw.contains(&t.pos)) {
        let material = t.material.unwrap_or(0);
        let side = match input.materials[material as usize].cell {
            side if side > 0. => side,
            _ => SCENERY_CELL,
        };
        let cell = |k: usize| (((t.pos[0][k] + t.pos[1][k] + t.pos[2][k]) / 3. - origin[k]) / side).floor() as i32;
        order.push((material, [cell(0), cell(1)], i as u32));
    }
    order.sort_unstable();
    let mut section_of = BTreeMap::<usize, String>::new();
    let mut named = |bank: &mut TextureZip, material: usize, ground: Option<[f64; 2]>| -> Result<String, String> {
        if let Some(name) = section_of.get(&material) {
            return Ok(name.clone());
        }
        let name = format!("{}\\{material}", game.prefix());
        section(&mut sections, bank, &name, &input.materials[material], ground)?;
        names.push(name.clone());
        section_of.insert(material, name.clone());
        Ok(name)
    };
    let mut drawn_triangles = 0;
    let (mut instanced_triangles, mut model_triangles) = (0, 0);
    for (i, placed) in input.instanced.placed.iter().enumerate() {
        control.check()?;
        let xform = format!("{}_x{i}", game.prefix());
        let bytes: Vec<u8> = placed
            .matrices
            .iter()
            .flat_map(|m| {
                let mut m = *m;
                (m[12], m[14]) = (m[12] - origin[0] as f32, m[14] - origin[1] as f32);
                m.map(f32::to_le_bytes)
            })
            .flatten()
            .collect();
        objects.put(&format!("Objects/{xform}.xform"), &bytes)?;
        for &at in &placed.models {
            let model = &input.instanced.models[at];
            let m = &input.materials[model.material as usize];
            let section = named(&mut bank, model.material as usize, None)?;
            let mut builder = Builder::default();
            for t in &model.triangles {
                builder.add(t, None, [0., 0.], true);
            }
            let lod = m.range.unwrap_or(options.lod);
            let entries = format!(
                "LODIn={}\nLODOut={lod}\nVisible=1\nShadowCaster=1\nCollisionModel=-1\nReRbrInstanced=1\n",
                m.lod_in
            );
            mesh(&mut objects, &builder, &section, &xform, &entries)?;
            model_triangles += builder.triangles.len();
            instanced_triangles += builder.triangles.len() * placed.matrices.len();
        }
    }
    drawn_triangles += model_triangles;
    for tile in order.chunk_by(|a, b| (a.0, a.1) == (b.0, b.1)) {
        control.check()?;
        let material = tile[0].0 as usize;
        let section = named(&mut bank, material, Some(origin))?;
        let m = &input.materials[material];
        let layers = m.layers.as_ref();
        let open = m.water.then(|| Corners { weights: [[255; 3]; 3], ..Corners::default() });
        let mut builder = Builder::shaded(layers.map_or(0., |l| l.period));
        for &(_, _, i) in tile {
            let t = &input.drawn[i as usize];
            let given = layers.and(input.layer.get(i as usize));
            let plan = layers.filter(|l| l.plan).map(|_| on_plan(t, given));
            builder.add(t, open.as_ref().or(plan.as_ref()).or(given), origin, true);
        }
        // Opaque ground is drawn as far as ReRBR sees, so the valley below and the mountains around stay in view.
        let lod = m.range.unwrap_or(if m.transparent { options.lod } else { FAR_REACH });
        let entries = format!("LODIn={}\nLODOut={lod}\nVisible=1\nShadowCaster=1\nCollisionModel=-1\n", m.lod_in);
        mesh(&mut objects, &builder, &section, "identity", &entries)?;
        drawn_triangles += builder.triangles.len();
    }
    drop((order, input.drawn, input.layer));
    control.say(&format!("{drawn_triangles} drawn triangles in {} materials", section_of.len()));

    // Collision: by tile and surface, invisible, one flat texture per surface for `mat.ini`.
    let (collision_triangles, ids, maps) =
        collision_meshes(&collision, origin, &mut objects, &mut bank, &mut sections, &mut names, |id| {
            game.weathers(id)
        })?;
    drop(collision);
    drop(input.collision);
    let textures = bank.count;
    bank.finish()?;

    let write = |file: &str, text: String| ini::write(folder, file, text);
    write("objectlist.ini", objects.finish()?)?;
    write("materials.ini", ini::materials_ini(&names, &sections))?;
    write("mat.ini", ini::mat_ini(ids.len(), &maps))?;
    let picture = game.picture();
    if let Some(png) = picture {
        let path = folder.join(preview::FILE);
        std::fs::write(&path, png).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    let [author, version, comment] = game.credits();
    let info = ini::TrackInfo {
        name: &input.title,
        physics,
        author: &author,
        version: &version,
        length_km: input.length / 1000.,
        comment: &comment,
        splashscreen: picture.map(|_| preview::FILE),
        country: input.country,
        place: input.place,
        circuit: input.circuit,
    };
    write("track.ini", info.ini() + &game.track_ini())?;
    write("settings.ini", settings)?;
    let at: Vec<f64> =
        (0..line.points.len()).map(|i| if input.circuit { line.at[i] } else { i as f64 * 2.5 }).collect();
    write("driveline.ini", ini::driveline_ini(&line.points, &at, origin, input.circuit))?;
    // A circuit has no pacenotes.
    let called = if input.circuit { Vec::new() } else { game.calls(&line, start, finish) };
    let splits = input.splits.iter().map(|s| if input.circuit { *s } else { s - from });
    write("pacenotes.ini", ini::stage_notes(input.circuit, (start, finish, line.length()), splits, &called))?;
    write("spawn.ini", ini::spawn_ini(spawn, heading, origin))?;
    if !input.people.is_empty() {
        let here = |p: &Figure| Figure {
            position: [p.position[0] - origin[0], p.position[1] - origin[1], p.position[2]],
            ..*p
        };
        write(rbr_btb::people::FILE, people::figures_ini(&input.people.iter().map(here).collect::<Vec<_>>()))?;
    }
    let mut provenance = serde_json::json!({
        "origin": origin, "physics": physics,
        "length_m": input.length, "line_length_m": input.finish - input.start, "start_m": start, "finish_m": finish,
        "drawn_triangles": drawn_triangles, "collision_triangles": collision_triangles,
        "circuit": input.circuit, "textures": textures, "pacenotes": called.len(), "missing_ground_points": missing,
    });
    if let Some(all) = provenance.as_object_mut() {
        all.extend(game.provenance());
    }
    ini::write_provenance(folder, game.marker(), &provenance)?;
    control.say("validating BTB collision cells");
    let stats = crate::stage::check_cells(folder)?;
    control.say(&format!("{} cells, largest {}/65536 vertices; {textures} textures", stats.cells, stats.max_vertices));
    Ok(Report {
        folder: folder.to_owned(),
        length: input.length,
        physics,
        drawn_triangles,
        instanced_triangles,
        collision_triangles,
        textures,
        max_cell_vertices: stats.max_vertices,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_prop_with_maps_is_a_bump_and_highlight_section() {
        let out = std::env::temp_dir().join(format!("rbr-btb-writer-maps-{}.zip", std::process::id()));
        let mut bank = TextureZip::new(&out).unwrap();
        let flat = || Some(Arc::new(textures::flat([0.5; 4])));
        let m = Material {
            normal: flat(),
            specular: flat(),
            one_sided: true,
            measured: true,
            water: true,
            ..Material::default()
        };
        let mut ini = String::new();
        // One that stands once is drawn with the ground, any other as instances.
        for ground in [None, Some([0.; 2])] {
            ini.clear();
            section(&mut ini, &mut bank, "p", &m, ground).unwrap();
            let has = |keys: &[&str]| keys.iter().all(|key| ini.contains(key));
            assert!(has(&["ReRbrEffect=BTB_DiffuseBumpSpecular\n", "SpecularPower=40.0\n"]), "{ini}");
            assert!(has(&["normalTexture=", "specularTexture=", "ReRbrOneSided=1\n", "ReRbrMeasured=1\n"]), "{ini}");
            assert!(has(&["ReRbrWater=0.0,0.0\n"]), "{ini}");
            assert!(!ini.contains("ReRbrBump"), "{ini}");
        }
        ini.clear();
        section(&mut ini, &mut bank, "q", &Material::default(), None).unwrap();
        assert!(
            !["ReRbrEffect", "normalTexture", "ReRbrOneSided", "ReRbrMeasured", "ReRbrWater"]
                .iter()
                .any(|key| ini.contains(key)),
            "{ini}"
        );
        let _ = std::fs::remove_file(&out);
    }
}
