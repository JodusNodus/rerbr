//! The `.data` the step reads before the physics load writes it: the statics, the car meshes, the profiler sample,
//! the replay stand-in and the signal manager.

use crate::load::car_grids::{CarMesh, SampleMap};
use crate::mem::Mem;
use crate::physics_core::layout::construct::Heap;
use crate::physics_core::layout::prof_calls::EnterHost;
use crate::physics_core::layout::TELEMETRY_GLOBAL;
use crate::{collision, physics_core};

/// The block a static initializer (0x7239d0) fills: a cleared vector, then three `.rdata` constants (1.0, 2.2 and 0.75),
/// which `E36Collect` (0x4f3950) reads.
const COLLECT_STATICS: u32 = 0x007c_7050;
pub(crate) const COLLECT_CONSTANTS: [u32; 3] = [0x0079_5e14, 0x0073_9488, 0x0072_f448];
/// The collision mesh parameters `E02FireCollisionMesh` (0x440980) stores and hands to the animation objects' meshes:
/// two words 0, then 1.0 at +8 and 0.3 at +0x10 (`.rdata` constants). `E33Mat34::ComposeA` and `E36Collect` read them
/// through the meshes.
const MESH_PARAMS: u32 = 0x007e_a250;
const MESH_PARAM_CONSTANTS: [(u32, u32); 2] = [(8, 0x0079_5e14), (0x10, 0x0072_afcc)];

/// The `.data` constants the step reads that code before the physics load writes: `COLLECT_STATICS` (0x7239d0) and the
/// collision mesh parameters (`E02FireCollisionMesh`'s stores). `mem` holds the exe's `.rdata`.
pub fn store_statics(mem: &mut Mem) {
    mem.map(COLLECT_STATICS, &[0; 16]);
    for (k, at) in COLLECT_CONSTANTS.into_iter().enumerate() {
        let value = mem.u32(at);
        mem.set_u32(COLLECT_STATICS + 0x20 + 4 * k as u32, value);
    }
    mem.set_u32(MESH_PARAMS, 0);
    mem.set_u32(MESH_PARAMS + 4, 0);
    for (offset, at) in MESH_PARAM_CONSTANTS {
        let value = mem.u32(at);
        mem.set_u32(MESH_PARAMS + offset, value);
    }
}

/// The animation objects' mesh's shape record (grid 9's, a sphere's 0x20 bytes) as [`store_statics`] leaves it at
/// `MESH_PARAMS`, built from the exe's `.rdata`: its address and bytes, for the step's held blocks.
pub fn mesh_params() -> (u32, [u8; 0x20]) {
    let mut bytes = [0; 0x20];
    for (offset, at) in MESH_PARAM_CONSTANTS {
        bytes[offset as usize..offset as usize + 4].copy_from_slice(&crate::exe_view::u32(at).to_le_bytes());
    }
    (MESH_PARAMS, bytes)
}

/// The car meshes' heap: [`Heap::alloc`] for the descriptors and vertices the grid build reads once, [`hold`] for
/// the arrays the grids keep (faces, samples, sample maps), which a step reads. By default a held array is an
/// allocated block with the bytes mapped.
///
/// [`hold`]: CarMeshHeap::hold
pub trait CarMeshHeap: Heap {
    fn hold(&mut self, mem: &mut Mem, bytes: &[u8], name: &'static str) -> u32 {
        let _ = name;
        let at = self.alloc(mem, bytes.len() as u32);
        mem.map(at, bytes);
        at
    }
}

/// A `CSigCollisionMesh` (0x34 bytes): `collision::layout::load_mesh_desc` has the fields.
const MESH_DESC_SIZE: u32 = 0x34;
/// The animation objects' mesh `E02FireCollisionMesh` emits: grid 9, a sphere (flag 0x10000) named `"animationobject"`
/// (0x72afbc) with the shape record `MESH_PARAMS` and material 200.
const ANIMATION_MESH_ID: u32 = 9;
const ANIMATION_MESH_FLAGS: u32 = 0x1_0000;
const ANIMATION_MESH_NAME: u32 = 0x0072_afbc;
const ANIMATION_MESH_MATERIAL: u8 = 200;

/// The car meshes' names in HedgeHog3D's image, by grid id (1-8), with their offsets: the body's is
/// `"MrCarCollision"`, a part's its collision body's (`car_grids::PARTS`).
pub const CAR_MESH_NAMES: [(&str, u32); 8] = [
    ("MrCarCollision", 0x1a_ca74),
    ("c_e_door_l", 0x1a_fe40),
    ("c_e_door_r", 0x1a_fe34),
    ("c_e_bonnet", 0x1a_fe28),
    ("c_e_exhaust", 0x1a_fe1c),
    ("c_e_bumper_f", 0x1a_fe0c),
    ("c_e_bumper_b", 0x1a_fdfc),
    ("c_e_wing", 0x1a_fdf0),
];

/// The car loader's meshes (0x1001ecc0, `car_grids::car_meshes`), each emitted to `E37SigFactory720`, which builds its
/// collision grid. HedgeHog3D is at `hh_base`. The heap gives, in this order: the body's maps (the file's first, then
/// its second; the file loader's), then per mesh its descriptor, vertices (16 bytes each, `w` not written), faces (7
/// bytes each) and the body's samples. The names are [`CAR_MESH_NAMES`]. Returns the descriptors.
pub fn emit_car_meshes(mem: &mut Mem, host: &mut impl CarMeshHeap, hh_base: u32, meshes: &[CarMesh]) -> Vec<u32> {
    let maps: Vec<[u32; 2]> = meshes
        .iter()
        .map(|m| {
            let mut data = |map: &SampleMap| map.data.as_ref().map_or(0, |d| host.hold(mem, d, "grid sample table"));
            let b = data(&m.map_b);
            [data(&m.map_a), b]
        })
        .collect();
    let mut descs = Vec::new();
    for (m, [map_a, map_b]) in meshes.iter().zip(maps) {
        let desc = put(mem, host, &[0; MESH_DESC_SIZE as usize]);
        let vertices = host.alloc(mem, 16 * m.vertices.len() as u32);
        for (k, v) in m.vertices.iter().enumerate() {
            for (lane, &x) in v.iter().enumerate() {
                mem.set_f32(vertices + 16 * k as u32 + 4 * lane as u32, x);
            }
        }
        let faces = host.hold(mem, m.faces.as_flattened(), "grid faces");
        mem.set_u32(desc, m.id);
        mem.set_u32(desc + 8, hh_base + CAR_MESH_NAMES[m.id as usize - 1].1);
        mem.map(desc + 0xc, &(m.vertices.len() as u16).to_le_bytes());
        mem.map(desc + 0xe, &(m.faces.len() as u16).to_le_bytes());
        mem.set_u32(desc + 0x10, vertices);
        mem.set_u32(desc + 0x14, faces);
        if let Some(samples) = &m.samples {
            mem.set_u32(desc + 0x18, samples.len() as u32);
            let data = host.hold(mem, samples.as_flattened(), "grid sample data");
            mem.set_u32(desc + 0x1c, data);
            mem.map(desc + 0x20, &m.map_a.size.to_le_bytes());
            mem.map(desc + 0x22, &m.map_b.size.to_le_bytes());
            mem.set_u32(desc + 0x24, map_a);
            mem.set_u32(desc + 0x28, map_b);
        }
        collision::layout::collision_mesh_factory(mem, desc);
        descs.push(desc);
    }
    descs
}

/// A heap block holding `bytes`.
fn put(mem: &mut Mem, host: &mut impl Heap, bytes: &[u8]) -> u32 {
    let at = host.alloc(mem, bytes.len() as u32);
    mem.map(at, bytes);
    at
}

/// The animation objects' collision mesh emitted to the collision mesh factory, as `E02FireCollisionMesh` (0x440980)
/// emits it to `E37SigFactory720`: grid 9 from its descriptor, a stack temporary the caller places at `desc`.
pub fn emit_animation_object_mesh(mem: &mut Mem, desc: u32) {
    mem.map(desc, &[0; MESH_DESC_SIZE as usize]);
    mem.set_u32(desc, ANIMATION_MESH_ID);
    mem.set_u32(desc + 4, ANIMATION_MESH_FLAGS);
    mem.set_u32(desc + 8, ANIMATION_MESH_NAME);
    mem.set_u32(desc + 0x2c, MESH_PARAMS);
    mem.set_u8(desc + 0x30, ANIMATION_MESH_MATERIAL);
    collision::layout::collision_mesh_factory(mem, desc);
}

/// The frame's profiler sample, `CApplication::Tic`'s (0x7eacc0), and its name (0x72eff4).
const FRAME_SAMPLE: u32 = 0x007e_acc0;
const FRAME_SAMPLE_NAME: u32 = 0x0072_eff4;

/// The profiler's queue as the frame's `CApplication::Tic` (0x4804f0) leaves it before it calls the physics: its sample
/// entered (`E46ProfChan::Enter`, the sample alone in the queue).
pub fn enter_frame_sample(mem: &mut Mem, host: &mut impl EnterHost) {
    physics_core::layout::prof_enter(host, mem, FRAME_SAMPLE, FRAME_SAMPLE_NAME);
}

/// The replay manager's global (`g_e19Ptr893634`) and its state word, which `E19IsState2` (0x499900) tests for 2 under
/// `CCar::UpdateSeed`; `CReplayManager::Ctor` (0x49b800) stores 3 there (no replay running).
pub const REPLAY_STATE: u32 = 0x10;
const REPLAY_IDLE: u32 = 3;
/// The stand-in's size: the words up to the state.
pub const REPLAY_STAND_IN_SIZE: u32 = 0x14;

/// The replay manager as the step sees it. The standalone has no replay (decision O1), so this is a stand-in block that
/// holds only the constructor's state word (idle), and the global points at it. `StepForward` also passes the global to
/// the replay's listeners, which the runner skips.
pub fn new_replay_stand_in(mem: &mut Mem, host: &mut impl Heap) -> u32 {
    let at = host.alloc(mem, REPLAY_STAND_IN_SIZE);
    mem.set_u32(at + REPLAY_STATE, REPLAY_IDLE);
    mem.set_u32(TELEMETRY_GLOBAL, at);
    at
}

/// `CSignalManager::CSignalManager(state)` (0x465260, from `CPC_Application`'s constructor 0x481290 with the
/// application's state word, `+0x728`): its 127 `CMultiSignal1` members, 0x218 bytes apart, each made by the same
/// inline constructor (0x4633d0's first part): the busy word 0, the current type's pointer `state` (+4), the 32 lists
/// by type (+8, 0x10 each, `0x454930`: four zero words) and the list for every type (+0x208, zero). On a zeroed block
/// only the state pointers are written.
pub fn construct_signal_manager(mem: &mut Mem, at: u32, state: u32) {
    for k in 0..SIGNAL_COUNT {
        let signal = at + SIGNAL_SIZE * k;
        mem.map(signal, &[0; SIGNAL_SIZE as usize]);
        mem.set_u32(signal + 4, state);
    }
}

/// The signal manager's members and their size: the block `CPC_Application` allocates (0x109e8).
pub const SIGNAL_COUNT: u32 = 127;
pub const SIGNAL_SIZE: u32 = 0x218;
