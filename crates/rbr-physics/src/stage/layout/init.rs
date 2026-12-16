//! NGP 7.4.778's stage state: its stage init (`0x1004e360`, after the per-car init as the race starts) and its copies
//! of the collision system, supplied directly to the standalone's typed runtime settings.

use crate::collision::layout::material_manager;
use crate::mem::Mem;
use crate::physics_core::layout::material;
use crate::stage::layout::{system_ctor_words, COLLISION_SYSTEM, SYSTEM_SIZE};
use crate::store::defs::Blocks;
use rbr_formats::ngp::Tables;

/// `0x1004e360` on the physics definition `def`: gravity, `MaxTimeStep` 1/720 s and the material table
/// (read from the DLL), and the timestep's copy in the replay object (`*0x893634`, `+0x18b908`) when it has
/// one. Outside the replay mode only (the game object's `+0x10` is 1 in it, and the step is then the replay's).
///
/// The material manager's entries go to `blocks` (the stage blocks, `stage::blocks`), built as values: the physics
/// files' words with the table's applied. The definition's other words are written to it.
pub fn stage_init(mem: &mut Mem, def: u32, tables: &Tables, blocks: &mut Blocks) {
    let words = &tables.stage[usize::from(!REVISIONS.contains(&mem.u32(def + PHYSICS_REVISION)))];
    let manager = material_manager(mem);
    let mut entries = mem.read(manager, MANAGER_SIZE as usize);
    for &(offset, word) in words {
        match (def + offset).checked_sub(manager).filter(|&o| o < MANAGER_SIZE) {
            Some(o) => entries[o as usize..o as usize + 4].copy_from_slice(&word.to_le_bytes()),
            None => mem.set_u32(def + offset, word),
        }
    }
    blocks.insert(manager, &entries, "material manager");
    let replay = mem.u32(REPLAY);
    if replay != 0 && mem.try_read(replay + REPLAY_STEP, 4).is_some() {
        mem.set_u32(replay + REPLAY_STEP, mem.u32(def + MAX_TIME_STEP));
    }
}

/// The `PhysicsRevision_NGP` values that take the first table. 7.4.778 takes it for its own 778 only; RSF's
/// 7.5.779 with its 779 drives as the first does, and its `physics.rbz` differs from 778's only in that line, so
/// a 779 archive under 778's code drives as RSF does (rsf-input1, an RSF drive on that archive, exact only so).
const REVISIONS: [u32; 2] = [778, 779];
/// The physics definition's `PhysicsRevision_NGP` word.
const PHYSICS_REVISION: u32 = 0x1_607c;

/// The material manager's size: its header and entries.
const MANAGER_SIZE: u32 = 0xc + material::TAGS * material::SIZE;

const REPLAY: u32 = 0x0089_3634;
const REPLAY_STEP: u32 = 0x18_b908;
const MAX_TIME_STEP: u32 = 0x1_608c;

/// NGP's three copies of the stage's collision system at `copies` (each [`SYSTEM_SIZE`] bytes), built as values:
/// each constructed with unlinked connections owned by the copy, then the system's words up to its connections
/// (`+4..+0x1814`).
pub fn collision_copies(mem: &Mem, copies: [u32; 3]) -> [Vec<u8>; 3] {
    let words = mem.read(mem.u32(COLLISION_SYSTEM) + 4, 0x1810);
    copies.map(|copy| {
        let mut bytes = vec![0; SYSTEM_SIZE as usize];
        for (at, word) in system_ctor_words(copy) {
            bytes[at as usize..at as usize + 4].copy_from_slice(&word.to_le_bytes());
        }
        bytes[4..4 + words.len()].copy_from_slice(&words);
        bytes
    })
}
