//! The stage's script characters that have a collision box, for our physical car (`notes/gameplay.md` "Scripted
//! events"): the `.lbs` `(2, 14)` items the stage loader keeps (a kind-1 group keeps its picked variant, `PickRand`
//! 0x445c70) whose load script's `CreateCollisionMesh()` returns nonzero. The original emits a `CSigStuff` body for
//! each (`E02FireStuff`, 0x440a20): at the item's point, the "animationobject" sphere. NGP's world does not hold them
//! (`notes/gameplay.md`, open item); the physical car meets them through [`crate::physics::contacts`].
//!
//! Ours: the picks use `seed`, the viewer's default (`--seed 0`, `rbr_render::characters::load::Options`), so the
//! boxes stand where the viewer's figures do; whether an item's `Load` succeeds is not asked (the retail ones return 0).

use rbr_formats::data::Data;
use rbr_formats::lbs;
use rbr_formats::scripts::{rally_folder, Scripts};
use rbr_gameplay::crt::CrtRand;
use std::collections::HashMap;

/// The viewer's default seed for the stage's random picks.
pub const SEED: u32 = 0;

/// The points (physics axes: the item's x, z, y) of the boxes of stage `name` on map `map`. Empty, with a message, when
/// the stage's files cannot be read.
pub fn colliders(data: &Data, name: &str, map: u32, seed: u32) -> Vec<[f32; 3]> {
    let read = || -> Result<Vec<[f32; 3]>, String> {
        let path = rbr_formats::stage_files::file_in(&data.install().join("Maps"), name, "lbs");
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let parsed = lbs::parse(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        let (mut items, mut groups) = (Vec::new(), Vec::new());
        for chunk in &parsed.chunks {
            match chunk {
                lbs::Chunk::AnimationObjects(objects) => items.extend(objects.items.iter()),
                lbs::Chunk::ContainerObjects(containers) => groups.extend(containers.items.iter().map(|c| c.dwords)),
                _ => {}
            }
        }
        let mut crt = CrtRand::srand(seed);
        let picks: HashMap<u32, (u32, u32)> =
            groups.iter().map(|&[id, kind, count]| (id, (kind, crt.draw() as u32 % count.max(1)))).collect();
        let (mut scripts, folder) = (Scripts::for_stage(data, name)?, rally_folder(map));
        Ok(items
            .into_iter()
            .filter(|item| match picks.get(&item.dwords[2]) {
                Some(&(1, pick)) => item.dwords[1] == pick,
                _ => true,
            })
            .filter(|item| scripts.collides(&folder, &String::from_utf8_lossy(item.material_a)))
            .map(|item| {
                let [x, y, z] = item.vectors[0];
                [x, z, y]
            })
            .collect())
    };
    read().unwrap_or_else(|e| {
        eprintln!("rbr-standalone: no script character boxes: {e}");
        Vec::new()
    })
}
