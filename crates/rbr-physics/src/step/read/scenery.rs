use crate::collision::layout::{load_col_grid, ColGrid};
use crate::entities::layout::{Body, Kind};
use crate::mem::Mem;
use crate::rigid_body::layout::Solid;
use crate::step::runner::Runner;

/// One solid of the stage with a collision grid, as the boot placed it: its pose, its inverse mass (0 for a fixed
/// object), and its grid's vertices in the solid's frame (at most the grid's 30).
#[derive(Clone, Debug, PartialEq)]
pub struct SceneryObject {
    pub position: [f32; 3],
    /// Orientation quaternion `[x, y, z, w]`, the solid's frame to the world.
    pub orientation: [f32; 4],
    pub inverse_mass: f32,
    /// The definition's inverse inertia diagonal in the solid's frame (`vecLocalInverseInertiaDiagonal`).
    pub inverse_inertia: [f32; 3],
    /// The definition's sleep settings: whether it may sleep, the delay (s) and the linear (m/s) and angular
    /// (rad/s) speeds under which it counts down.
    pub sleep: Option<[f32; 3]>,
    /// The solid's animation handle (`CSolid+0x30`, the picture's SCN1 key for an interactive object).
    pub handle: u32,
    /// The grid's address (an id per collision mesh; placements of one mesh share it).
    pub grid: u32,
    pub vertices: Vec<[f32; 3]>,
    /// The grid's flags (`MeshGrid::flags`: 4 a sphere, 8 a box shape record).
    pub flags: u8,
    /// The grid's material byte.
    pub material: u8,
}

/// The stage's solids with a collision grid, other than the car's own: the static scenery (trees, rocks, walls,
/// posts) and the props, at their boot poses. Read once from the held typed state (the boot's, where the runner is
/// never stepped) and its held stage blocks' grids; nothing is written.
pub fn scenery(runner: &Runner) -> Vec<SceneryObject> {
    runner.with_held(|held| match (held, runner.world()) {
        (Some(t), _) => objects(&t.entities, &t.defs, |grid| t.stage_blocks.slice(grid, ColGrid::SIZE)),
        (None, Some(w)) => {
            let mem = runner.unheld_image();
            objects(&w.entities, &w.defs, |grid| Some(mem.read(grid, ColGrid::SIZE)))
        }
        (None, None) => Vec::new(),
    })
}

/// The solids of `e` with a collision grid, their grids' bytes from `grid_bytes` and their definitions from the
/// generated table.
fn objects<B: AsRef<[u8]>>(
    e: &crate::entities::layout::Entities,
    defs: &crate::store::defs::Defs,
    grid_bytes: impl Fn(u32) -> Option<B>,
) -> Vec<SceneryObject> {
    e.ids()
        .filter(|&id| e.kind(id) == Kind::Body(Body::Solid))
        .filter_map(|id| {
            let solid = e.solid(id)?;
            let grid = e.grid(id);
            if grid == 0 {
                return None;
            }
            let mut bytes = Mem::new();
            bytes.map(grid, grid_bytes(grid)?.as_ref());
            let data = load_col_grid(&bytes, grid);
            let n = usize::from(data.vertex_count).min(data.vertices.len());
            if n == 0 {
                return None;
            }
            let p = solid.get(Solid::position);
            let def = table_def(defs, e.definition(id));
            Some(SceneryObject {
                position: [p[0], p[1], p[2]],
                orientation: solid.get(Solid::orientation),
                inverse_mass: def.inverse_mass,
                inverse_inertia: def.inverse_inertia,
                sleep: def.sleep(),
                // The key the entity table holds at `CSolid+0x30`.
                handle: e.key(id),
                grid,
                vertices: data.vertices[..n].iter().map(|v| [v.x, v.y, v.z]).collect(),
                flags: data.flags,
                material: data.material,
            })
        })
        .collect()
}

/// The generated definition (`rbr_formats::world`) of the solid definition at `at`: the held solid definitions are
/// the registry's `Solid` entries in its order, which is `prime.lsp`'s, but for `GROUND`, whose entry `physics.lsp`'s
/// `Ground` replaces (`tests/world_tables.rs` in `rbr-standalone` pins the table to the booted words).
fn table_def(defs: &crate::store::defs::Defs, at: u32) -> rbr_formats::world::SolidDef {
    let position = defs.solid_position(at).expect("the solid's definition is held");
    *rbr_formats::world::solids()
        .get(1 + position)
        .unwrap_or_else(|| panic!("solid definition {position} is no scenery solid of prime.lsp"))
}
