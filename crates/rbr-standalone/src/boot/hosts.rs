//! The boot's hosts: its allocator, and the calls the load ports make while [`super::build`] builds the image.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use rbr_formats::lsp::Node;
use rbr_gameplay::timing::TimeKeeper;
use rbr_physics::car_body;
use rbr_physics::collision::layout as collision;
use rbr_physics::entities;
use rbr_physics::mem::Mem;
use rbr_physics::ntweak::{ApplyHost, Unsupported};
use rbr_physics::physics_core::layout::construct::{Heap, ScratchHost};
use rbr_physics::physics_core::layout::physics_object::PhysicsHost;
use rbr_physics::physics_core::layout::prof_calls::{EnterHost, ProfHost};
use rbr_physics::stage::layout::{self as stage, StageHost};
use rbr_physics::stage::Placement;
use rbr_physics::step::timekeeper::layout as keeper_layout;
use rbr_physics::store::boot_store::BootStore;
use rbr_physics::store::records::Records;

use super::{CARD_SIZE, SCRATCH, SCRATCH_SIZE, SIGNALS};

/// The boot's allocator (decision O2): 16-byte aligned blocks, each zero-filled (O4), from a range no exe section and
/// no runner block uses. Clones share the cursor. The definition store's blocks ([`BootHeap::take_stored`]) come from
/// the same cursor.
#[derive(Clone)]
pub struct BootHeap {
    pub mem: Mem,
    pub next: Rc<Cell<u32>>,
    pub store: Arc<BootStore>,
    /// The build blocks taken so far ([`BootHeap::take_built`]), adjacent ones merged.
    pub built: Rc<RefCell<Vec<Range<u32>>>>,
}

pub const HEAP_BASE: u32 = 0x1000_0000;
pub const HEAP_END: u32 = 0x4000_0000;

impl BootHeap {
    pub fn take(&self, size: u32) -> u32 {
        let (at, span) = self.next_block(size);
        self.mem.clone().map(at, &vec![0; span as usize]);
        at
    }

    /// The boot heap's next address for a block built as a value and held by the store ([`BootStore::hold`]): nothing
    /// is mapped in the pages.
    pub fn reserve(&self, size: u32) -> u32 {
        self.next_block(size).0
    }

    /// A block of the definition store (`store::boot_store`): the boot heap's next address, its bytes the store's.
    pub fn take_stored(&self, size: u32) -> u32 {
        let (at, span) = self.next_block(size);
        self.store.add(at, span);
        at
    }

    /// A build block ([`BuildHeap`]): a block of the store, recorded as the stage world's.
    pub fn take_built(&self, size: u32) -> u32 {
        let at = self.take_stored(size);
        let end = self.next.get();
        let mut built = self.built.borrow_mut();
        match built.last_mut() {
            Some(last) if last.end == at => last.end = end,
            _ => built.push(at..end),
        }
        at
    }

    fn next_block(&self, size: u32) -> (u32, u32) {
        next_block(&self.next, size)
    }
}

/// The boot heap's next block of `size` bytes from the cursor `next`: its address and its span (16-byte aligned).
fn next_block(next: &Cell<u32>, size: u32) -> (u32, u32) {
    let at = next.get();
    let span = size.max(1).next_multiple_of(0x10);
    assert!(at + span <= HEAP_END, "the boot heap is full");
    next.set(at + span);
    (at, span)
}

impl Heap for BootHeap {
    fn alloc(&mut self, _: &mut Mem, size: u32) -> u32 {
        self.take(size)
    }
}

impl entities::exclusion::Heap for BootHeap {
    fn allocate(&mut self, bytes: u32) -> u32 {
        self.take(bytes)
    }
}

impl rbr_physics::collision::layout::grid_hosts::AllocHost for BootHeap {
    fn allocate(&mut self, bytes: u32) -> u32 {
        self.take(bytes)
    }
}

/// The allocator of the boot's world outside the car and the definitions (the stage's objects: the props, the meshes,
/// the wall, the ground, the fence, the cell grid, its table and link blocks; the physics object, its state, scratch,
/// time keeper and card; the replay stand-in): [`BootHeap::take_built`]'s build blocks, the objects' only home during
/// the boot. The boot's end decodes them from the store's view (`EntitySeed::decode`, the cell table and links,
/// `Core::decode`, `TimeKeeperOwn::decode`, the collision's solver), and their ranges retire from the image with the
/// store's. The car's placements keep the pages until they take it too.
#[derive(Clone)]
pub struct BuildHeap(pub BootHeap);

impl Heap for BuildHeap {
    fn alloc(&mut self, _: &mut Mem, size: u32) -> u32 {
        self.0.take_built(size)
    }
}

impl entities::exclusion::Heap for BuildHeap {
    fn allocate(&mut self, bytes: u32) -> u32 {
        self.0.take_built(bytes)
    }
}

impl rbr_physics::collision::layout::grid_hosts::AllocHost for BuildHeap {
    fn allocate(&mut self, bytes: u32) -> u32 {
        self.0.take_built(bytes)
    }
}

/// The car meshes' heap (`load::emit_car_meshes`): the descriptors and vertices in build blocks, the arrays the
/// grids keep held by the store (the step's held blocks).
pub struct CarMeshes {
    pub heap: BootHeap,
    pub store: std::sync::Arc<BootStore>,
}

impl Heap for CarMeshes {
    fn alloc(&mut self, _: &mut Mem, size: u32) -> u32 {
        self.heap.take_built(size)
    }
}

impl rbr_physics::load::CarMeshHeap for CarMeshes {
    fn hold(&mut self, _: &mut Mem, bytes: &[u8], name: &'static str) -> u32 {
        let at = self.heap.reserve(bytes.len() as u32);
        self.store.hold(at, bytes, name);
        at
    }
}

/// The files' walk: names, definitions, setups and options as the walk's records (`store::records`), at the boot
/// heap's next addresses (the cursor it shares with [`BootHeap`]).
pub struct Files(pub Rc<Cell<u32>>);

impl ApplyHost<Records> for Files {
    fn alloc_name(&mut self, records: &mut Records, len: u32) -> u32 {
        self.alloc(records, len)
    }

    /// Every object the files reach has 0x52f480 (a `ret`) as its slot 17.
    fn after_parse(&mut self, _: &mut Records, _: u32) {}

    /// `load::physics_file` answers the registry's `Find`; the setups link nothing.
    fn def_index(&mut self, _: &Records, _: &str) -> Option<u32> {
        None
    }

    fn define(&mut self, _: &mut Records, _: &str, _: u32, _: &str, _: &[Node]) -> Result<(), Unsupported> {
        unreachable!("the setup owners have no definition manager")
    }
}

impl Heap<Records> for Files {
    fn alloc(&mut self, records: &mut Records, size: u32) -> u32 {
        let (at, span) = next_block(&self.0, size);
        records.add(at, span);
        at
    }
}

/// `CPhysics::CPhysics`'s calls: the blocks, the solver's constructor and `Vf08`, the time keeper (`CTimeKeeper::Init`
/// with the stage's timing, `TimeKeeper::load`), the connections' links. Its objects (the physics object, its state and
/// scratch, the keeper and its card) are build blocks ([`BuildHeap`]), decoded once at the boot's end.
pub struct PhysicsCalls {
    pub heap: BuildHeap,
    pub keeper: TimeKeeper,
    pub prefilled: bool,
    /// The time keeper and its card, once built.
    pub timer: Option<(u32, u32)>,
}

impl Heap for PhysicsCalls {
    fn alloc(&mut self, _: &mut Mem, size: u32) -> u32 {
        self.heap.0.take_built(size)
    }
}

impl ScratchHost for PhysicsCalls {
    fn ctor_solver(&mut self, mem: &mut Mem, solver: u32, def: u32) {
        collision::ctor_solver(mem, solver, def);
    }

    fn solver_post(&mut self, mem: &mut Mem, solver: u32) {
        collision::drain_events(mem, solver).expect("a new solver's event list is empty");
    }
}

impl PhysicsHost for PhysicsCalls {
    fn prefill_pool(&mut self) {
        self.prefilled = true;
    }

    fn name_or_null(&mut self, _: u32) {}

    fn hook(&mut self, mem: &mut Mem, object: u32) -> u32 {
        let card = self.heap.0.take_built(CARD_SIZE);
        keeper_layout::store_new(mem, object, card, &self.keeper);
        self.timer = Some((object, card));
        object
    }

    fn link(&mut self, mem: &mut Mem, list: u32, conn: u32) {
        let head = mem.u32(SIGNALS) + list;
        car_body::layout::push_back_connection(mem, head, conn);
    }
}

/// `CApplication::Tic`'s sample: its counter value is not read by the step.
pub struct Profiler;

impl ProfHost for Profiler {
    fn counter(&mut self, _: u32) -> u32 {
        1
    }
}

impl EnterHost for Profiler {
    fn unlink(&mut self, _: u32) {
        unreachable!("the Tic sample is in no queue yet")
    }
}

/// The ground's constructor: a root entity makes no owner calls, and there is no ground before it.
pub struct NoCalls;

impl entities::frame::Owner for NoCalls {
    fn hook(&mut self, _: u32, _: entities::frame::Hook, _: entities::frame::Form, _: u32, _: u32) -> u32 {
        unreachable!("a root entity's frames call no owner")
    }
    fn gate(&mut self, _: u32) -> u32 {
        unreachable!("a root entity's frames call no owner")
    }
    fn frame_of(&mut self, _: u32) -> u32 {
        unreachable!("a root entity's frames call no owner")
    }
    fn old_frame_of(&mut self, _: u32) -> u32 {
        unreachable!("a root entity's frames call no owner")
    }
}

impl entities::ground::Replace for NoCalls {
    fn delete(&mut self, _: u32) {
        unreachable!("there is no ground before the first")
    }
}

/// The stage load's calls: the boot heap, the placements through `stage::place`, the scratch ring, the mesh list.
pub struct StageCalls {
    pub heap: BuildHeap,
    /// The registry the files made: `E39_EntfCreate`'s entries.
    pub registry: rbr_physics::load::Registry,
    pub handles: HashMap<u32, u32>,
    pub keyed: usize,
    pub placements: usize,
    pub scratch: u32,
    /// The mesh list's buffer (the `.trk`'s mesh count of words: the original's `std::vector` grows, nothing here
    /// links it).
    pub mesh_list: u32,
    pub mesh_capacity: u32,
    pub meshes: u32,
    pub failed: Option<usize>,
    pub wet: bool,
    pub entities: Vec<entities::layout::BootEntity>,
    pub cells: Option<collision::CellTable>,
}

impl Heap for StageCalls {
    fn alloc(&mut self, _: &mut Mem, size: u32) -> u32 {
        self.heap.0.take_built(size)
    }
}

impl rbr_physics::collision::layout::grid_hosts::AllocHost for StageCalls {
    fn allocate(&mut self, bytes: u32) -> u32 {
        self.heap.0.take_built(bytes)
    }

    fn cell_grid_built(&mut self, grid: u32, header: collision::CellGrid) {
        self.cells = Some(collision::CellTable::new_at_boot(grid, header));
    }
}

impl StageHost for StageCalls {
    /// A range of a build block (the faces, a shape, the wall's root) leaves it for the held block.
    fn hold(&mut self, _: &mut Mem, at: u32, bytes: &[u8], name: &'static str) {
        let store = &self.heap.0.store;
        if store.stores(at, bytes.len() as u32) {
            store.cut(at, bytes.len() as u32);
        }
        store.hold(at, bytes, name);
    }
    fn entry_def(&mut self, _: &Mem, kind: u32) -> u32 {
        self.registry.entry_def(kind)
    }
    fn built_entity(&mut self, entity: entities::layout::BootEntity) {
        self.entities.push(entity);
    }
    fn wet_meshes(&mut self) -> bool {
        self.wet
    }
    fn delete(&mut self, _: &mut Mem, object: u32) {
        panic!("nothing to delete on the first stage load ({object:#x})")
    }
    fn send_shape_collision_meshes(&mut self) -> bool {
        true
    }
    fn keep_mesh_name(&mut self, _: &[u8]) {}
    fn interactive_handle(&mut self, id: u32) -> Option<u32> {
        let handle = self.handles.get(&id).copied();
        self.keyed += usize::from(handle.is_some());
        handle
    }
    fn emit_placement(&mut self, mem: &mut Mem, placement: &Placement) {
        if stage::place(mem, self, placement).is_err() {
            self.failed.get_or_insert(self.placements);
        }
        self.placements += 1;
    }
    fn scratch(&mut self, mem: &mut Mem, size: u32) -> u32 {
        if self.scratch + size > SCRATCH_SIZE {
            self.scratch = 0;
        }
        let at = SCRATCH + self.scratch;
        self.scratch = (self.scratch + size + 0xf) & !0xf;
        mem.map(at, &vec![0; size as usize]);
        at
    }
    fn push_mesh(&mut self, mem: &mut Mem, mesh: u32) {
        assert!(self.meshes < self.mesh_capacity, "the mesh list is full");
        mem.set_u32(self.mesh_list + 4 * self.meshes, mesh);
        self.meshes += 1;
    }
}
