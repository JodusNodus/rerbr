//! One entity table for the solids and the lists: every entity reachable from the four state lists and their
//! children, sorted by address, with the car's solids found first. `EntityId` is an entry's position. Per entry: the
//! address, the kind (`kind_of`, lifted once), the six list words, the parent (+0x44, every entry) and the owner
//! (+0x3d0, hinged and mounted bodies only) as ids, the two frame objects and the state vtable word, and, for a
//! solid, its held words. The car's body slots
//! (car+0x470..+0x49c, four wheels, then four hinged, then four mounted) are held as ids too. One search per address answers both.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

use super::kind::{kind_of, Body, Kind};
use crate::car_body::layout::{hinged_slot, mounted_slot, wheel_list_at};
use crate::mem::Mem;
use crate::physics_core::layout::{physics, state_of};
use crate::rigid_body::layout::{HeldSolid, OwnTable, HINGED_OWN, MOUNTED_OWN, WHEEL_OWN};

/// An entity's index in the table: its position.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EntityId(pub u32);

impl EntityId {
    #[inline]
    fn index(self) -> usize {
        self.0 as usize
    }
}

/// The state lists' offsets from the state, in the order the heads are held: +0x450 bodies, +0x460, +0x470 walls,
/// +0x480 end step.
const LIST_OFFSETS: [u32; 4] = [0x450, 0x460, 0x470, 0x480];
/// An entity's held list words, in this order: its links (+0x10/+0x14/+0x18), then its child head, tail and count
/// (+0x48/+0x4c/+0x50).
const WORD_OFFSETS: [u32; 6] = [0x10, 0x14, 0x18, 0x48, 0x4c, 0x50];
/// An entity's flags word (+0x60) and collision grid pointer (+0x64).
const FLAGS_AT: u32 = 0x60;
const GRID_AT: u32 = 0x64;
/// A solid's definition pointer (+0x34), scale (+0xd0) and hook object (+0x3cc), held per entry (the census's
/// read-only tail below and above the solid span); a hinged or mounted body's key (+0x30) likewise.
const KEY_AT: u32 = 0x30;
/// A hinged or mounted body's walker marks (the walker and its serial, twice), which its detach stores.
const MARKS_AT: [u32; 4] = [0x4, 0x8, 0x20, 0x24];
/// An entity's two frame objects (`CEntityFrame` at +0x0, its old frame at +0x1c: vtable, parent, depth,
/// owner each), held whole for every entry but the walker-mark words of a hinged or mounted body, whose
/// marks cell holds those four instead (one home per word).
const FRAME_OFFSETS: [u32; 8] = [0x0, 0x4, 0x8, 0xc, 0x1c, 0x20, 0x24, 0x28];
/// An entity's state object's vtable word (+0x38): the name walk reads its slot 0x44 through it.
const STATE_AT: u32 = 0x38;
/// A body's state object owner back-pointer (+0xa0, past its bounds): `CBody::CState::Unk44` reads it. Bodies
/// only (a dummy's half extents live there).
const STATE_OWNER_AT: u32 = 0xa0;
const DEF_AT: u32 = 0x34;
const SCALE_AT: u32 = 0xd0;
const HOOK_AT: u32 = 0x3cc;
/// A body's AABB bounds: lower (+0x80..+0x90) and upper (+0x90..+0xa0), 8 words. Held for `Kind::Body(_)` only
/// (world entities store other fields at +0x80..+0xa0, e.g. dummy's post/center and mesh's bounds).
const BOUNDS_AT: u32 = 0x80;
const BOUNDS_END: u32 = 0xa0;
/// The furthest held common entity word from an entity's address.
const LAST_WORD: u32 = GRID_AT;

/// An entity's six list words held with entity references as `Option<EntityId>`:
/// - `next` (+0x10), `prev` (+0x14): sibling/list links as entity ids
/// - `list` (+0x18): owning list header address (a state list head or a parent's `+0x48`)
/// - `child_head` (+0x48), `child_tail` (+0x4c): first and last child as entity ids
/// - `child_count` (+0x50): number of children
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct EntityLinks {
    next: Option<EntityId>,
    prev: Option<EntityId>,
    list: u32,
    child_head: Option<EntityId>,
    child_tail: Option<EntityId>,
    child_count: u32,
}

impl EntityLinks {
    fn lift(mem: &Mem, starts: &[u32], at: u32) -> Self {
        EntityLinks {
            next: id_in(starts, mem.u32(at + 0x10)),
            prev: id_in(starts, mem.u32(at + 0x14)),
            list: mem.u32(at + 0x18),
            child_head: id_in(starts, mem.u32(at + 0x48)),
            child_tail: id_in(starts, mem.u32(at + 0x4c)),
            child_count: mem.u32(at + 0x50),
        }
    }

    fn read(self, slot: usize, entities: &Entities) -> u32 {
        match slot {
            0 => entities.address_of(self.next),
            1 => entities.address_of(self.prev),
            2 => self.list,
            3 => entities.address_of(self.child_head),
            4 => entities.address_of(self.child_tail),
            5 => self.child_count,
            _ => unreachable!("list slot {slot}"),
        }
    }

    fn write(&mut self, slot: usize, value: u32, starts: &[u32]) {
        match slot {
            0 => self.next = id_in(starts, value),
            1 => self.prev = id_in(starts, value),
            2 => self.list = value,
            3 => self.child_head = id_in(starts, value),
            4 => self.child_tail = id_in(starts, value),
            5 => self.child_count = value,
            _ => unreachable!("list slot {slot}"),
        }
    }
}

/// One of the four state list headers (head, tail as `Option<EntityId>`, plus count).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
struct ListHead {
    first: Option<EntityId>,
    last: Option<EntityId>,
    count: u32,
}

impl ListHead {
    fn lift(mem: &Mem, starts: &[u32], at: u32) -> Self {
        ListHead { first: id_in(starts, mem.u32(at)), last: id_in(starts, mem.u32(at + 4)), count: mem.u32(at + 8) }
    }

    fn read(self, k: usize, entities: &Entities) -> u32 {
        match k {
            0 => entities.address_of(self.first),
            1 => entities.address_of(self.last),
            2 => self.count,
            _ => unreachable!("head word {k}"),
        }
    }

    fn write(&mut self, k: usize, value: u32, starts: &[u32]) {
        match k {
            0 => self.first = id_in(starts, value),
            1 => self.last = id_in(starts, value),
            2 => self.count = value,
            _ => unreachable!("head word {k}"),
        }
    }
}

/// An entity's parent link (+0x44, every entry) and owner link (+0x3d0, hinged and mounted bodies only).
const PARENT_AT: u32 = 0x44;
const OWNER_AT: u32 = 0x3D0;
/// An entity's exclusion set (+0x2c, the array's address, 0 for none). The array holds `[count, members...]`
/// with capacity fixed at allocation; the members' length is the lifted count.
const EXCL_SET_AT: u32 = 0x2c;
/// The car's body slots (car+0x470 + 4 i): four wheels, then four hinged, then four mounted (`CCar::Vf6cx`,
/// the step and the wiring all loop over four mounted bodies).
const SLOTS_AT: u32 = 0x470;
const SLOTS: u32 = 12;
/// The first hinged slot (the four wheels' come first).
const HINGED_FIRST: u32 = 4;

/// The index in an entry's list words of the word `off` bytes into the entity.
fn list_slot(off: u32) -> Option<usize> {
    WORD_OFFSETS.iter().position(|&o| o == off)
}

/// The id of the entity at `at` in the table whose sorted addresses are `starts`, `None` for 0. Any other address
/// not in the table is a bug: the table holds every entity a relation can name.
fn id_in(starts: &[u32], at: u32) -> Option<EntityId> {
    (at != 0).then(|| {
        let k = starts.binary_search(&at).unwrap_or_else(|_| panic!("entity {at:#x} is not in the table"));
        EntityId(k as u32)
    })
}

/// A collision mesh's (`CCollisionMeshOpen` / `CCollisionMeshWater`) held typed fields:
/// - `bounds`: lower (+0x70..+0x80) and upper (+0x80..+0x90) AABB bounds
/// - `vertices`: vertex base (+0xa0)
/// - `tags`: the four words the ray test answers a hit with (+0xb0..+0xc0; a water mesh's 0, 0, 1.0 and its level)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeldMesh {
    pub lower: [u32; 4],
    pub upper: [u32; 4],
    pub vertices: u32,
    pub tags: [u32; 4],
}

impl HeldMesh {
    const LOWER_AT: u32 = 0x70;
    const UPPER_AT: u32 = 0x80;
    const VERTICES_AT: u32 = 0xa0;
    const TAGS_AT: u32 = 0xb0;
    const END: u32 = 0xc0;

    fn lift(mem: &Mem, at: u32) -> Self {
        HeldMesh {
            lower: std::array::from_fn(|k| mem.u32(at + Self::LOWER_AT + 4 * k as u32)),
            upper: std::array::from_fn(|k| mem.u32(at + Self::UPPER_AT + 4 * k as u32)),
            vertices: mem.u32(at + Self::VERTICES_AT),
            tags: std::array::from_fn(|k| mem.u32(at + Self::TAGS_AT + 4 * k as u32)),
        }
    }

    fn read(self, off: u32) -> Option<u32> {
        if !off.is_multiple_of(4) {
            return None;
        }
        if (Self::LOWER_AT..Self::UPPER_AT).contains(&off) {
            return Some(self.lower[((off - Self::LOWER_AT) / 4) as usize]);
        }
        if (Self::UPPER_AT..Self::UPPER_AT + 16).contains(&off) {
            return Some(self.upper[((off - Self::UPPER_AT) / 4) as usize]);
        }
        if (Self::TAGS_AT..Self::END).contains(&off) {
            return Some(self.tags[((off - Self::TAGS_AT) / 4) as usize]);
        }
        (off == Self::VERTICES_AT).then_some(self.vertices)
    }

    fn mix(self, mix: &mut impl FnMut(u32)) {
        self.lower.into_iter().for_each(&mut *mix);
        self.upper.into_iter().for_each(&mut *mix);
        mix(self.vertices);
        self.tags.into_iter().for_each(&mut *mix);
    }
}

/// A fence dummy object's (`CDummyObject`) held typed fields:
/// - `center` (+0x94..+0xa0) and `half` (+0xa0..+0xac): box extents (x, z, y)
/// - `group` (+0xb0): owning fence group
/// - `span` (+0x7c) and `post` (+0x80): span and post segments (written when the fence builds on first hit)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeldDummy {
    pub span: u32,
    pub post: u32,
    pub center: [u32; 3],
    pub half: [u32; 3],
    pub group: u32,
}

impl HeldDummy {
    const SPAN_AT: u32 = 0x7c;
    const POST_AT: u32 = 0x80;
    const CENTER_AT: u32 = 0x94;
    const HALF_AT: u32 = 0xa0;
    const GROUP_AT: u32 = 0xb0;
    const END: u32 = 0xb4;

    fn lift(mem: &Mem, at: u32) -> Self {
        HeldDummy {
            span: mem.u32(at + Self::SPAN_AT),
            post: mem.u32(at + Self::POST_AT),
            center: std::array::from_fn(|k| mem.u32(at + Self::CENTER_AT + 4 * k as u32)),
            half: std::array::from_fn(|k| mem.u32(at + Self::HALF_AT + 4 * k as u32)),
            group: mem.u32(at + Self::GROUP_AT),
        }
    }

    fn read(self, off: u32) -> Option<u32> {
        if !off.is_multiple_of(4) {
            return None;
        }
        match off {
            Self::SPAN_AT => Some(self.span),
            Self::POST_AT => Some(self.post),
            Self::GROUP_AT => Some(self.group),
            _ if (Self::CENTER_AT..Self::CENTER_AT + 12).contains(&off) => {
                Some(self.center[((off - Self::CENTER_AT) / 4) as usize])
            }
            _ if (Self::HALF_AT..Self::HALF_AT + 12).contains(&off) => {
                Some(self.half[((off - Self::HALF_AT) / 4) as usize])
            }
            _ => None,
        }
    }

    fn write(&mut self, off: u32, value: u32) -> bool {
        match off {
            Self::SPAN_AT => {
                self.span = value;
                true
            }
            Self::POST_AT => {
                self.post = value;
                true
            }
            _ => false,
        }
    }

    fn mix(self, mix: &mut impl FnMut(u32)) {
        mix(self.span);
        mix(self.post);
        self.center.into_iter().for_each(&mut *mix);
        self.half.into_iter().for_each(&mut *mix);
        mix(self.group);
    }
}

/// A brake wall's (`E34WallVf`) held typed fields:
/// - `latch` (+0x214): mutable latch word
/// - `mesh` (+0x218): wall mesh pointer
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeldWall {
    pub latch: u32,
    pub mesh: u32,
}

impl HeldWall {
    const LATCH_AT: u32 = 0x214;
    const MESH_AT: u32 = 0x218;
    const END: u32 = 0x21c;

    fn lift(mem: &Mem, at: u32) -> Self {
        HeldWall { latch: mem.u32(at + Self::LATCH_AT), mesh: mem.u32(at + Self::MESH_AT) }
    }

    fn read(self, off: u32) -> Option<u32> {
        match off {
            Self::LATCH_AT => Some(self.latch),
            Self::MESH_AT => Some(self.mesh),
            _ => None,
        }
    }

    fn write(&mut self, off: u32, value: u32) -> bool {
        if off == Self::LATCH_AT {
            self.latch = value;
            return true;
        }
        false
    }

    fn mix(self, mix: &mut impl FnMut(u32)) {
        mix(self.latch);
        mix(self.mesh);
    }
}

/// The car body's state (`CCarBody::CState`, embedded at +0xd0) words `Vf44x` writes: the grid flag (+0x1c), and the
/// two bounds vectors (+0x20, +0x30) it copies there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeldCarBody {
    pub flag: u32,
    pub plus: [u32; 4],
    pub minus: [u32; 4],
}

impl HeldCarBody {
    const FLAG_AT: u32 = 0xec;
    const PLUS_AT: u32 = 0xf0;
    const MINUS_AT: u32 = 0x100;
    const END: u32 = 0x110;

    fn lift(mem: &Mem, at: u32) -> Self {
        HeldCarBody {
            flag: mem.u32(at + Self::FLAG_AT),
            plus: std::array::from_fn(|k| mem.u32(at + Self::PLUS_AT + 4 * k as u32)),
            minus: std::array::from_fn(|k| mem.u32(at + Self::MINUS_AT + 4 * k as u32)),
        }
    }

    fn read(self, off: u32) -> Option<u32> {
        match off {
            Self::FLAG_AT => Some(self.flag),
            _ if (Self::PLUS_AT..Self::PLUS_AT + 16).contains(&off) && off.is_multiple_of(4) => {
                Some(self.plus[((off - Self::PLUS_AT) / 4) as usize])
            }
            _ if (Self::MINUS_AT..Self::MINUS_AT + 16).contains(&off) && off.is_multiple_of(4) => {
                Some(self.minus[((off - Self::MINUS_AT) / 4) as usize])
            }
            _ => None,
        }
    }

    fn write(&mut self, off: u32, value: u32) -> bool {
        match off {
            Self::FLAG_AT => self.flag = value,
            _ if (Self::PLUS_AT..Self::PLUS_AT + 16).contains(&off) && off.is_multiple_of(4) => {
                self.plus[((off - Self::PLUS_AT) / 4) as usize] = value
            }
            _ if (Self::MINUS_AT..Self::MINUS_AT + 16).contains(&off) && off.is_multiple_of(4) => {
                self.minus[((off - Self::MINUS_AT) / 4) as usize] = value
            }
            _ => return false,
        }
        true
    }

    fn mix(self, mix: &mut impl FnMut(u32)) {
        mix(self.flag);
        self.plus.into_iter().for_each(&mut *mix);
        self.minus.into_iter().for_each(&mut *mix);
    }
}

/// A world entity's typed state (for `Kind::World(_)`). `Ground` holds no extra fields beyond the common entity
/// header (its probe reads the stage's `Stage` store).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeldWorld {
    Ground,
    Wall(HeldWall),
    Dummy(HeldDummy),
    Mesh(HeldMesh),
    /// The car body's state words (a body kind).
    CarBody(HeldCarBody),
}

/// What a constructor knows of an entity it built: its address and a body's parent (0 for a root), or a world
/// record's kind, flags, grid and held words. [`EntitySeed::decode`] reads the rest from the entity's block.
#[derive(Clone, Debug)]
pub struct BootEntity {
    pub at: u32,
    parent: u32,
    world: Option<(super::World, u32, u32, HeldWorld)>,
}

impl BootEntity {
    pub fn world(at: u32, kind: super::World, flags: u32, grid: u32, world: HeldWorld) -> Self {
        Self { at, parent: 0, world: Some((kind, flags, grid, world)) }
    }

    /// A body its placement built, a child of `parent` (0 for a root).
    pub fn body(at: u32, parent: u32) -> Self {
        Self { at, parent, world: None }
    }
}

/// An entity as the boot's end leaves it, decoded once from the block it was built in ([`EntitySeed::decode`]): the
/// words the entity table holds of it but its relations (the lists and the exclusion members, which the table builds
/// from the seeds), its cell link's record ([`EntitySeed::cell_link`]) and the constant member words a step reads
/// ([`Entities::const_words`]).
#[derive(Clone, Debug)]
pub struct EntitySeed {
    pub at: u32,
    kind: Kind,
    flags: u32,
    grid: u32,
    bounds: [u32; 8],
    parent: u32,
    filing: Option<usize>,
    exclusion_set: u32,
    solid: Option<HeldSolid>,
    definition: u32,
    scale: u32,
    hook: u32,
    key: u32,
    marks: [u32; 4],
    /// A mounted body's state pointer (`+0x580`) as the build left it.
    mounted_state: u32,
    frames: [u32; 8],
    state_vtable: u32,
    state_owner: u32,
    world: Option<HeldWorld>,
    cell_link: Option<(u32, [u32; 3])>,
    consts: Vec<(u32, u32, &'static str)>,
}

impl EntitySeed {
    /// The entity `built` names, decoded from `view`: the block it was built in (the boot store's view for the stage's
    /// objects, `store::boot_store`), read once at the boot's end. A body's kind, flags, grid, bounds, filing and
    /// exclusion array are its block's; a world record's kind, flags, grid and held words its constructor's.
    pub fn decode(view: &Mem, built: &BootEntity) -> Self {
        let at = built.at;
        let mut seed = match built.world {
            Some((kind, flags, grid, world)) => {
                let mut seed = Self::read(view, at, Kind::World(kind), flags, grid, Some(world));
                seed.exclusion_set = 0;
                seed.filing = match kind {
                    super::World::Ground | super::World::Wall => Some(2),
                    super::World::Mesh => Some(1),
                    super::World::Dummy => None,
                };
                seed
            }
            None => {
                let kind = kind_of(view, at);
                assert!(matches!(kind, Kind::Body(_)), "a boot placement must be a body");
                let mut seed = Self::read(view, at, kind, view.u32(at + FLAGS_AT), view.u32(at + GRID_AT), None);
                seed.filing = (built.parent == 0).then(|| {
                    if view.u32(at + 0x1ec) != 0 {
                        3
                    } else if view.u32(at + 0x1dc) != 0 {
                        0
                    } else {
                        1
                    }
                });
                seed
            }
        };
        seed.parent = built.parent;
        seed
    }

    /// The entity at `at` as `mem` holds it ([`Entities::lift`]'s); its relations are lifted beside it.
    fn lift(mem: &Mem, at: u32) -> Self {
        Self::read(mem, at, kind_of(mem, at), mem.u32(at + FLAGS_AT), mem.u32(at + GRID_AT), None)
    }

    fn read(view: &Mem, at: u32, kind: Kind, flags: u32, grid: u32, world: Option<HeldWorld>) -> Self {
        let solid = is_solid(kind).then(|| HeldSolid::lift(view, at, "prop solid", own_of(kind)));
        let word = |off: u32| view.u32(at + off);
        let (definition, scale, hook, key) = match solid {
            Some(_) => (word(DEF_AT), word(SCALE_AT), word(HOOK_AT), if has_key(kind) { word(KEY_AT) } else { 0 }),
            None => (0, 0, 0, 0),
        };
        let world = match kind {
            Kind::World(w) => Some(world.unwrap_or_else(|| HeldWorld::lift(view, w, at))),
            Kind::Body(Body::CarBody) => Some(HeldWorld::CarBody(HeldCarBody::lift(view, at))),
            Kind::Body(_) => None,
        };
        let cell_link = cell_link_offset(kind).map(|off| (at + off, [0, 4, 8].map(|k| word(off + k))));
        EntitySeed {
            at,
            kind,
            flags,
            grid,
            bounds: if has_bounds(kind) { std::array::from_fn(|k| word(BOUNDS_AT + 4 * k as u32)) } else { [0; 8] },
            parent: 0,
            filing: None,
            exclusion_set: word(EXCL_SET_AT),
            solid,
            definition,
            scale,
            hook,
            key,
            marks: if has_owner(kind) { MARKS_AT.map(word) } else { [0; 4] },
            mounted_state: if kind == Kind::Body(Body::Mounted) { word(super::const_words::MOUNTED_STATE) } else { 0 },
            frames: FRAME_OFFSETS.map(word),
            state_vtable: word(STATE_AT),
            state_owner: if has_bounds(kind) { word(STATE_OWNER_AT) } else { 0 },
            world,
            cell_link,
            consts: super::const_words::member_words(view, at, kind),
        }
    }

    /// The entity's cell link and its record (next, previous, cell) as the boot left it, for kinds filed in the cells.
    pub fn cell_link(&self) -> Option<(u32, [u32; 3])> {
        self.cell_link
    }
}

/// The offset of a kind's cell link in its object, for the kinds filed in the cells.
fn cell_link_offset(kind: Kind) -> Option<u32> {
    match kind {
        Kind::Body(_) if is_solid(kind) => Some(0x160),
        Kind::World(super::World::Dummy) => Some(0x84),
        Kind::World(super::World::Mesh) => Some(0x90),
        _ => None,
    }
}

/// The boot appends roots to state lists and children to their parent in constructor order.
fn boot_lists(boot: &[EntitySeed], starts: &[u32], state: u32) -> ([ListHead; 4], HashMap<u32, EntityLinks>) {
    let mut lists: HashMap<u32, Vec<u32>> = HashMap::new();
    for e in boot {
        let list = if e.parent != 0 {
            e.parent + 0x48
        } else if let Some(k) = e.filing {
            state + LIST_OFFSETS[k]
        } else {
            continue;
        };
        lists.entry(list).or_default().push(e.at);
    }
    let head = |at| {
        let members = lists.get(&at).map_or(&[][..], Vec::as_slice);
        ListHead {
            first: members.first().and_then(|&at| id_in(starts, at)),
            last: members.last().and_then(|&at| id_in(starts, at)),
            count: members.len() as u32,
        }
    };
    let mut links: HashMap<_, _> = boot
        .iter()
        .map(|e| {
            let children = head(e.at + 0x48);
            (
                e.at,
                EntityLinks {
                    next: None,
                    prev: None,
                    list: 0,
                    child_head: children.first,
                    child_tail: children.last,
                    child_count: children.count,
                },
            )
        })
        .collect();
    for (&list, members) in &lists {
        for (k, &at) in members.iter().enumerate() {
            let link = links.get_mut(&at).expect("a boot list member");
            link.prev = k.checked_sub(1).and_then(|k| id_in(starts, members[k]));
            link.next = members.get(k + 1).and_then(|&at| id_in(starts, at));
            link.list = list;
        }
    }
    (LIST_OFFSETS.map(|off| head(state + off)), links)
}

/// Attaching a hinged or mounted body adds the car to that body's set and the body to the car's set.
fn boot_exclusion(seed: &EntitySeed, boot: &[EntitySeed], starts: &[u32]) -> (u32, u32, Box<[Cell<Option<EntityId>>]>) {
    let members: Box<[_]> = if seed.kind == Kind::Body(Body::Car) {
        boot.iter()
            .filter(|e| e.parent == seed.at && has_owner(e.kind))
            .map(|e| Cell::new(id_in(starts, e.at)))
            .collect()
    } else if has_owner(seed.kind) {
        Box::new([Cell::new(id_in(starts, seed.parent))])
    } else {
        Box::default()
    };
    assert!(seed.exclusion_set != 0 || members.is_empty(), "a boot exclusion needs its constructor's array");
    (seed.exclusion_set, members.len() as u32, members)
}

impl HeldWorld {
    fn lift(mem: &Mem, kind: super::World, at: u32) -> Self {
        match kind {
            super::World::Ground => HeldWorld::Ground,
            super::World::Wall => HeldWorld::Wall(HeldWall::lift(mem, at)),
            super::World::Dummy => HeldWorld::Dummy(HeldDummy::lift(mem, at)),
            super::World::Mesh => HeldWorld::Mesh(HeldMesh::lift(mem, at)),
        }
    }

    fn extent(self) -> u32 {
        match self {
            HeldWorld::Ground => LAST_WORD + 4,
            HeldWorld::Wall(_) => HeldWall::END,
            HeldWorld::Dummy(_) => HeldDummy::END,
            HeldWorld::Mesh(_) => HeldMesh::END,
            HeldWorld::CarBody(_) => HeldCarBody::END,
        }
    }

    fn read(self, off: u32) -> Option<u32> {
        match self {
            HeldWorld::Ground => None,
            HeldWorld::Wall(w) => w.read(off),
            HeldWorld::Dummy(d) => d.read(off),
            HeldWorld::Mesh(m) => m.read(off),
            HeldWorld::CarBody(b) => b.read(off),
        }
    }

    fn write(&mut self, off: u32, value: u32) -> bool {
        match self {
            HeldWorld::Wall(w) => w.write(off, value),
            HeldWorld::Dummy(d) => d.write(off, value),
            HeldWorld::CarBody(b) => b.write(off, value),
            HeldWorld::Ground | HeldWorld::Mesh(_) => false,
        }
    }

    fn owned(self, at: u32, out: &mut Vec<(Range<u32>, String)>) {
        match self {
            HeldWorld::Ground => {}
            HeldWorld::Wall(_) => {
                out.push((at + HeldWall::LATCH_AT..at + HeldWall::END, format!("wall {at:#x} fields")));
            }
            HeldWorld::Dummy(_) => {
                out.push((at + HeldDummy::SPAN_AT..at + HeldDummy::POST_AT + 4, format!("dummy {at:#x} segments")));
                out.push((at + HeldDummy::CENTER_AT..at + HeldDummy::HALF_AT + 12, format!("dummy {at:#x} extents")));
                out.push((at + HeldDummy::GROUP_AT..at + HeldDummy::GROUP_AT + 4, format!("dummy {at:#x} group")));
            }
            HeldWorld::CarBody(_) => {
                out.push((at + HeldCarBody::FLAG_AT..at + HeldCarBody::END, format!("car body {at:#x} state")));
            }
            HeldWorld::Mesh(_) => {
                out.push((at + HeldMesh::LOWER_AT..at + HeldMesh::UPPER_AT + 16, format!("mesh {at:#x} bounds")));
                out.push((
                    at + HeldMesh::VERTICES_AT..at + HeldMesh::VERTICES_AT + 4,
                    format!("mesh {at:#x} vertices"),
                ));
                out.push((at + HeldMesh::TAGS_AT..at + HeldMesh::END, format!("mesh {at:#x} tags")));
            }
        }
    }

    /// Every owned word at its byte offset in the object, as (offset, typed value): the frame record's lay-over.
    fn each_word(self, mut f: impl FnMut(u32, u32)) {
        match self {
            HeldWorld::Ground => {}
            HeldWorld::Wall(w) => {
                f(HeldWall::LATCH_AT, w.latch);
                f(HeldWall::MESH_AT, w.mesh);
            }
            HeldWorld::Dummy(d) => {
                f(HeldDummy::SPAN_AT, d.span);
                f(HeldDummy::POST_AT, d.post);
                for k in 0..3 {
                    f(HeldDummy::CENTER_AT + 4 * k as u32, d.center[k as usize]);
                    f(HeldDummy::HALF_AT + 4 * k as u32, d.half[k as usize]);
                }
                f(HeldDummy::GROUP_AT, d.group);
            }
            HeldWorld::CarBody(b) => {
                f(HeldCarBody::FLAG_AT, b.flag);
                for k in 0..4 {
                    f(HeldCarBody::PLUS_AT + 4 * k as u32, b.plus[k as usize]);
                    f(HeldCarBody::MINUS_AT + 4 * k as u32, b.minus[k as usize]);
                }
            }
            HeldWorld::Mesh(m) => {
                for k in 0..4 {
                    f(HeldMesh::LOWER_AT + 4 * k as u32, m.lower[k as usize]);
                    f(HeldMesh::UPPER_AT + 4 * k as u32, m.upper[k as usize]);
                }
                f(HeldMesh::VERTICES_AT, m.vertices);
                for k in 0..4 {
                    f(HeldMesh::TAGS_AT + 4 * k as u32, m.tags[k as usize]);
                }
            }
        }
    }

    fn mix(self, mix: &mut impl FnMut(u32)) {
        match self {
            HeldWorld::Ground => mix(0),
            HeldWorld::Wall(w) => {
                mix(1);
                w.mix(mix);
            }
            HeldWorld::Dummy(d) => {
                mix(2);
                d.mix(mix);
            }
            HeldWorld::Mesh(m) => {
                mix(3);
                m.mix(mix);
            }
            HeldWorld::CarBody(b) => {
                mix(4);
                b.mix(mix);
            }
        }
    }
}

/// Whether `kind` holds a body's AABB bounds at `+0x80..+0xa0` (`CBody`'s `CState` bounds).
fn has_bounds(kind: Kind) -> bool {
    matches!(kind, Kind::Body(_))
}

/// Whether `kind` holds its key (+0x30): every solid body but the car, whose sort key is the car state's.
fn has_key(kind: Kind) -> bool {
    matches!(kind, Kind::Body(Body::Solid | Body::Wheel | Body::Hinged | Body::Mounted))
}

/// Whether `kind` holds an owner link (+0x3d0) and the walker marks: hinged and mounted bodies only.
fn has_owner(kind: Kind) -> bool {
    matches!(kind, Kind::Body(Body::Hinged | Body::Mounted))
}

/// The frame words of `kind` its `frames` cell holds: all eight, except a hinged or mounted body's walker
/// marks (its `marks` cell holds those four).
fn frame_words(kind: Kind) -> impl Iterator<Item = u32> {
    FRAME_OFFSETS.into_iter().filter(move |off| !has_owner(kind) || !MARKS_AT.contains(off))
}

/// An entity's held exclusion set: the array's address, its live count and its member words as ids
/// over the lifted count (None for a 0 word). The slice's length is the lifted count; a step only drops the count
/// (removals), never grows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Exclusion<'a> {
    /// The array's address.
    pub set: u32,
    /// The live count.
    pub count: u32,
    /// The member words as ids over the lifted count.
    pub members: &'a [Cell<Option<EntityId>>],
}

impl Exclusion<'_> {
    /// Whether the set's live count holds `id`.
    pub fn holds(&self, id: EntityId) -> bool {
        self.members[..self.count as usize].iter().any(|m| m.get() == Some(id))
    }
}

/// The exclusion set of the entity at `at`: the array's address (0 for none), its count and its member words as ids
/// over the lifted count (None for a 0 word). A member address not in the table is a bug (as [`id_in`]'s).
fn lift_exclusion(mem: &Mem, starts: &[u32], at: u32) -> (u32, u32, Box<[Cell<Option<EntityId>>]>) {
    let set = mem.u32(at + EXCL_SET_AT);
    if set == 0 {
        return (0, 0, Box::default());
    }
    let count = mem.u32(set);
    let members = (0..count).map(|i| Cell::new(id_in(starts, mem.u32(set + 4 * (i + 1))))).collect();
    (set, count, members)
}

/// An entity in typed storage: its address and kind, its six list words, its parent (+0x44, every entry) and owner
/// (+0x3d0, hinged and mounted only) as ids, its exclusion set (the array's address, its count and its member words
/// as ids over the lifted count) and its solid's held words when it is one.
#[derive(Clone, Debug)]
struct Entity {
    at: u32,
    kind: Kind,
    lists: Cell<EntityLinks>,
    flags: Cell<u32>,
    grid: Cell<u32>,
    bounds: Cell<[u32; 8]>,
    parent: Cell<Option<EntityId>>,
    owner: Cell<Option<EntityId>>,
    excl_set: u32,
    definition: Cell<u32>,
    scale: Cell<u32>,
    hook: Cell<u32>,
    key: Cell<u32>,
    marks: Cell<[u32; 4]>,
    mounted_state: Cell<u32>,
    frames: Cell<[u32; 8]>,
    state_vtable: Cell<u32>,
    state_owner: Cell<u32>,
    excl_count: Cell<u32>,
    excl_members: Box<[Cell<Option<EntityId>>]>,
    solid: Option<HeldSolid>,
    world: Option<Cell<HeldWorld>>,
}

impl PartialEq for Entity {
    fn eq(&self, other: &Self) -> bool {
        let excl =
            |s: &Self| (s.excl_set, s.excl_count.get(), s.excl_members.iter().map(Cell::get).collect::<Vec<_>>());
        let words = |s: &Self| {
            (
                s.definition.get(),
                s.scale.get(),
                s.hook.get(),
                s.key.get(),
                s.marks.get(),
                s.frames.get(),
                s.state_vtable.get(),
                s.state_owner.get(),
                s.parent.get(),
                s.owner.get(),
            )
        };
        (
            self.at,
            self.kind,
            self.lists.get(),
            self.flags.get(),
            self.grid.get(),
            self.bounds.get(),
            words(self),
            excl(self),
            self.solid.as_ref(),
            self.world.as_ref().map(Cell::get),
        ) == (
            other.at,
            other.kind,
            other.lists.get(),
            other.flags.get(),
            other.grid.get(),
            other.bounds.get(),
            words(other),
            excl(other),
            other.solid.as_ref(),
            other.world.as_ref().map(Cell::get),
        )
    }
}

impl Entity {
    /// The bytes from `at` another entity's words cannot be in: a solid's object, a body's bounds, a world entity's
    /// fields, else the common words.
    fn extent(&self) -> u32 {
        if let Some(s) = &self.solid {
            s.size()
        } else if let Some(w) = &self.world {
            w.get().extent()
        } else if has_bounds(self.kind) {
            BOUNDS_END
        } else {
            LAST_WORD + 4
        }
    }
}

/// Every entity of the list starting at `node`, into `seen` and `parents` (whose child lists are walked next).
fn walk(mem: &Mem, mut node: u32, seen: &mut HashSet<u32>, parents: &mut Vec<u32>) {
    while node != 0 && seen.insert(node) {
        parents.push(node);
        node = mem.u32(node + 0x10);
    }
}

/// Whether the kind holds a solid's words.
fn is_solid(kind: Kind) -> bool {
    matches!(kind, Kind::Body(Body::Car | Body::Solid | Body::Hinged | Body::Mounted | Body::Wheel))
}

/// The own table for a kind with own words beyond its solid's.
fn own_of(kind: Kind) -> Option<&'static OwnTable> {
    match kind {
        Kind::Body(Body::Hinged) => Some(&HINGED_OWN),
        Kind::Body(Body::Mounted) => Some(&MOUNTED_OWN),
        Kind::Body(Body::Wheel) => Some(&WHEEL_OWN),
        _ => None,
    }
}

/// One entity table: the state whose lists they are, the four heads and one entry per entity, sorted by address with
/// the dense starts for the lookup, and the car's solid ids for the fast path.
#[derive(Clone, Debug, Default)]
pub struct Entities {
    state: u32,
    heads: Cell<[ListHead; 4]>,
    entries: Vec<Entity>,
    /// Each entry's address, in the same order: the binary search probes these dense words.
    starts: Vec<u32>,
    /// The car's solids, resolved at the lift (start, end, id), sorted by address: the lookup binary-searches this
    /// dense table before the search over the rest, so a car word never probes the thousands of props.
    car: Vec<(u32, u32, EntityId)>,
    /// From the first car's start to the last one's end: words outside it skip the car's table.
    car_range: Range<u32>,
    /// From the lowest held solid span's start to the highest one's end: most words a store asks for are outside it.
    bounds: Range<u32>,
    /// From the first entry's address to the last one's end: words outside it are no entry's.
    range: Range<u32>,
    /// The car whose body slots are held (car+0x470..+0x49c), 0 for none.
    car_at: u32,
    /// The car's body slots as ids.
    slots: Cell<[Option<EntityId>; 12]>,
    /// The entry the last word found was in: runs read and write one entry's words in a row.
    last: Cell<usize>,
    /// The gap between two entries the last word not found was in.
    gap: Cell<(u32, u32)>,
    /// The root identity node's address and first four words (vtable, child, depth, owner), lifted
    /// once: boot-written (zero in the mapped .data) and constant after; the walks read its child
    /// and depth when a chain reaches it.
    identity_at: u32,
    identity_words: [u32; 4],
    /// The constant member words of the bodies outside the car's tree (address, value, owner), decoded with them:
    /// the handover's constant blocks ([`Entities::const_words`]).
    consts: Vec<(u32, u32, &'static str)>,
}

impl PartialEq for Entities {
    fn eq(&self, other: &Self) -> bool {
        self.state == other.state
            && self.heads.get() == other.heads.get()
            && self.car_at == other.car_at
            && self.slots.get() == other.slots.get()
            && self.entries == other.entries
            && self.identity_at == other.identity_at
            && self.identity_words == other.identity_words
            && self.consts == other.consts
    }
}

impl Entities {
    /// Every entity reachable from the four state lists and their children, the car's solids, and the bodies filed
    /// in the collision cells (`grid`, each once: the detectors pair them whether or not a state list holds them),
    /// each address once, with the heads. The kind is lifted once per entity; a solid's held words with it.
    pub fn lift(mem: &Mem, car: u32, grid: &[u32]) -> Self {
        let state = state_of(mem, physics(mem));
        let (mut seen, mut parents) = (HashSet::new(), Vec::new());
        if state != 0 {
            for off in LIST_OFFSETS {
                walk(mem, mem.u32(state + off), &mut seen, &mut parents);
            }
            while let Some(parent) = parents.pop() {
                walk(mem, mem.u32(parent + 0x48), &mut seen, &mut parents);
            }
        }
        Self::from_members(mem, car, state, seen.into_iter().chain(grid.iter().copied()).collect(), None)
    }

    /// Builds the entity table from the boot's seeds ([`EntitySeed::decode`]): every entity the constructors built,
    /// its words decoded from its block; the lists and the exclusion members built from the seeds, in their order
    /// (the constructors'). No state or cell list is walked, and no entity word is read from `mem` (the car's body
    /// slots and the identity node are).
    pub fn new_at_boot(mem: &Mem, car: u32, state: u32, seeds: &[EntitySeed]) -> Self {
        Self::from_members(mem, car, state, Vec::new(), Some(seeds.to_vec()))
    }

    /// The table over `seeds` (the boot's), or over `members` and the car's solids lifted from `mem`.
    fn from_members(mem: &Mem, car: u32, state: u32, members: Vec<u32>, seeds: Option<Vec<EntitySeed>>) -> Self {
        // The car's solids with the names their owned ranges carry, each address once (its first name).
        let mut car_names: HashMap<u32, &'static str> = HashMap::new();
        let mut name = |at: u32, name: &'static str| {
            if at != 0 {
                car_names.entry(at).or_insert(name);
            }
        };
        if car != 0 {
            name(car, "car solid");
            for k in 0..4 {
                let wheels = ["wheel0 solid", "wheel1 solid", "wheel2 solid", "wheel3 solid"];
                let hinged = ["hinged0 solid", "hinged1 solid", "hinged2 solid", "hinged3 solid"];
                name(mem.u32(wheel_list_at(car, k)), wheels[k as usize]);
                name(mem.u32(hinged_slot(car, k)), hinged[k as usize]);
            }
            for k in 0..4 {
                let mounted = ["mounted0 solid", "mounted1 solid", "mounted2 solid", "mounted3 solid"];
                name(mem.u32(mounted_slot(car, k)), mounted[k as usize]);
            }
        }
        let boot = seeds.is_some();
        let mut seeds = seeds.unwrap_or_else(|| {
            let mut found = members;
            found.extend(car_names.keys().copied());
            found.sort_unstable();
            found.dedup();
            found.into_iter().map(|at| EntitySeed::lift(mem, at)).collect()
        });
        // The sorted addresses, for the relations' ids (the table holds every entity a relation can name).
        let mut starts: Vec<u32> = seeds.iter().map(|e| e.at).collect();
        starts.sort_unstable();
        assert!(starts.windows(2).all(|w| w[0] < w[1]), "an entity seeded twice");
        // The lists in the seeds' (constructor) order, then the entries in address order.
        let (heads, mut boot_links) = if boot {
            let (heads, links) = boot_lists(&seeds, &starts, state);
            let exclusions: HashMap<_, _> =
                seeds.iter().map(|seed| (seed.at, boot_exclusion(seed, &seeds, &starts))).collect();
            (heads, Some((links, exclusions)))
        } else if state == 0 {
            ([ListHead::default(); 4], None)
        } else {
            (LIST_OFFSETS.map(|off| ListHead::lift(mem, &starts, state + off)), None)
        };
        seeds.sort_unstable_by_key(|e| e.at);
        let entries: Vec<Entity> = seeds
            .iter()
            .map(|seed| {
                let at = seed.at;
                let (lists, (excl_set, excl_count, excl_members)) = match &mut boot_links {
                    Some((links, exclusions)) => (links[&at], exclusions.remove(&at).expect("a seed's exclusion")),
                    None => (EntityLinks::lift(mem, &starts, at), lift_exclusion(mem, &starts, at)),
                };
                let solid = seed.solid.clone().map(|mut s| {
                    s.name = car_names.get(&at).copied().unwrap_or(s.name);
                    s
                });
                Entity {
                    at,
                    kind: seed.kind,
                    lists: Cell::new(lists),
                    flags: Cell::new(seed.flags),
                    grid: Cell::new(seed.grid),
                    bounds: Cell::new(seed.bounds),
                    parent: Cell::new(None),
                    owner: Cell::new(None),
                    excl_set,
                    definition: Cell::new(seed.definition),
                    scale: Cell::new(seed.scale),
                    hook: Cell::new(seed.hook),
                    key: Cell::new(seed.key),
                    marks: Cell::new(seed.marks),
                    mounted_state: Cell::new(seed.mounted_state),
                    frames: Cell::new(seed.frames),
                    state_vtable: Cell::new(seed.state_vtable),
                    state_owner: Cell::new(seed.state_owner),
                    excl_count: Cell::new(excl_count),
                    excl_members,
                    solid,
                    world: seed.world.map(Cell::new),
                }
            })
            .collect();
        // The relations as ids: the parent (every entry), the owner (hinged and mounted bodies) and the car's body
        // slots.
        for (e, seed) in entries.iter().zip(&seeds) {
            let parent = if boot { seed.parent } else { mem.u32(e.at + PARENT_AT) };
            e.parent.set(id_in(&starts, parent));
            let owner = match (has_owner(e.kind), boot) {
                (false, _) => 0,
                (true, true) => seed.parent,
                (true, false) => mem.u32(e.at + OWNER_AT),
            };
            e.owner.set(id_in(&starts, owner));
        }
        // The constant member words, as the seeds decoded them.
        let mut consts: Vec<_> = seeds.iter().flat_map(|seed| seed.consts.iter().copied()).collect();
        consts.sort_unstable();
        consts.dedup();
        assert!(consts.windows(2).all(|w| w[0].0 != w[1].0), "a constant word decoded with two values");
        let slot_ids: [Option<EntityId>; 12] = if car != 0 {
            std::array::from_fn(|k| id_in(&starts, mem.u32(car + SLOTS_AT + 4 * k as u32)))
        } else {
            [None; 12]
        };
        // The car's solids resolved to ids with their extents, sorted by address.
        let mut car_ids: Vec<_> = car_names
            .keys()
            .map(|&at| {
                let k = entries.partition_point(|e| e.at < at);
                (at, at + entries[k].extent(), EntityId(k as u32))
            })
            .collect();
        car_ids.sort_unstable();
        let car_range = match (car_ids.first(), car_ids.last()) {
            (Some(&(lo, _, _)), Some(&(_, hi, _))) => lo..hi,
            _ => 0..0,
        };
        let bounds = {
            let mut lo = u32::MAX;
            let mut hi = 0;
            for e in &entries {
                if let Some(s) = &e.solid {
                    // The held span's start (as `rigid_body::layout::typed::HELD`'s): most words a store asks for lie
                    // outside every span.
                    lo = lo.min(e.at + 0x100);
                    hi = hi.max(e.at + s.size());
                }
            }
            if hi > lo {
                lo..hi
            } else {
                0..0
            }
        };
        let range = match (entries.first(), entries.last()) {
            (Some(lo), Some(hi)) => lo.at..hi.at + hi.extent(),
            _ => 0..0,
        };
        // The pointer word is exe data; the node's words are the mapped .data's (zero where a
        // synthetic image never mapped them).
        let identity_at = super::frames::identity_root();
        let identity_words = mem
            .try_read(identity_at, 16)
            .map(|bytes| std::array::from_fn(|k| u32::from_le_bytes(bytes[4 * k..4 * k + 4].try_into().unwrap())))
            .unwrap_or([0; 4]);
        Entities {
            identity_at,
            identity_words,
            consts,
            state,
            heads: Cell::new(heads),
            entries,
            starts,
            car: car_ids,
            car_range,
            bounds,
            range,
            car_at: car,
            slots: Cell::new(slot_ids),
            last: Cell::new(0),
            gap: Cell::new((0, 0)),
        }
    }

    /// The bodies' constant member words a step reads (address, value, owner; `const_words`), for the handover's
    /// constant blocks (`store::const_blocks`), as the seeds decoded them.
    pub fn const_words(&self) -> &[(u32, u32, &'static str)] {
        &self.consts
    }

    /// The root identity node at `at`, where `at` is it: its child and depth as a walk node.
    pub fn identity_node(&self, at: u32) -> Option<crate::entities::walk::Node> {
        (self.identity_at != 0 && at == self.identity_at)
            .then(|| crate::entities::walk::Node { child: self.identity_words[1], depth: self.identity_words[2] })
    }

    /// The walk node at `at`, where the entity table holds it: the root identity node, or an entity's frame
    /// (`+0x0`) or old frame (`+0x1c`), whose child and depth are its held frame words (a hinged or mounted
    /// body's walker marks, where it holds them). The one frame accessor is [`Entities::frame_at`]; a walk
    /// node is its parent and depth.
    pub fn node_at(&self, at: u32) -> Option<crate::entities::walk::Node> {
        self.frame_at(at).map(|f| crate::entities::walk::Node { child: f.parent, depth: f.depth })
    }

    /// The frame at `at` (an entity's frame or old frame, or the root identity node) where the table holds
    /// it: its parent, depth and owner words (a hinged or mounted body's parent and depth are its walker
    /// marks, the same words).
    pub fn frame_at(&self, at: u32) -> Option<crate::entities::frame::EntityFrame> {
        if self.identity_at != 0 && at == self.identity_at {
            let w = &self.identity_words;
            return Some(crate::entities::frame::EntityFrame { parent: w[1], depth: w[2], owner: w[3] });
        }
        let (e, off) = self.find(at)?;
        let frame = match off {
            0 => 0,
            0x1c => 1,
            _ => return None,
        };
        let frames = e.frames.get();
        if has_owner(e.kind) {
            let marks = e.marks.get();
            Some(crate::entities::frame::EntityFrame {
                parent: marks[2 * frame],
                depth: marks[2 * frame + 1],
                owner: frames[4 * frame + 3],
            })
        } else {
            Some(crate::entities::frame::EntityFrame {
                parent: frames[4 * frame + 1],
                depth: frames[4 * frame + 2],
                owner: frames[4 * frame + 3],
            })
        }
    }

    /// The `CEntityFrame` at `at` as a step sees it: [`Entities::frame_at`] where the table holds the frame,
    /// else its words as [`Entities::word`] has them (a frame copy's).
    pub fn entity_frame(&self, mem: &Mem, at: u32) -> crate::entities::frame::EntityFrame {
        self.frame_at(at).unwrap_or_else(|| crate::entities::frame::EntityFrame {
            parent: self.word(mem, at + super::store_mem::FRAME_PARENT),
            depth: self.word(mem, at + super::store_mem::FRAME_DEPTH),
            owner: self.word(mem, at + super::store_mem::FRAME_OWNER),
        })
    }

    /// The root identity node's address (0 without one).
    pub fn identity_at(&self) -> u32 {
        self.identity_at
    }

    /// The root identity node's first four words (vtable, child, depth, owner).
    pub fn identity_words(&self) -> [u32; 4] {
        self.identity_words
    }

    /// Every possible boot cell link and its entity, from the explicit constructor membership.
    pub fn boot_cell_links(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        self.entries.iter().filter_map(|e| cell_link_offset(e.kind).map(|offset| (e.at + offset, e.at)))
    }

    /// Each owned word of `e` at its image address, as (address, typed value): [`Entities::image_words_at`]'s
    /// words. The exclusion array is not in it.
    fn each_word(&self, e: &Entity, mut f: impl FnMut(u32, u32)) {
        let lists = e.lists.get();
        for (k, &off) in WORD_OFFSETS.iter().enumerate() {
            f(e.at + off, lists.read(k, self));
        }
        f(e.at + FLAGS_AT, e.flags.get());
        f(e.at + GRID_AT, e.grid.get());
        if e.solid.is_some() {
            f(e.at + DEF_AT, e.definition.get());
            f(e.at + SCALE_AT, e.scale.get());
            f(e.at + HOOK_AT, e.hook.get());
            if has_key(e.kind) {
                f(e.at + KEY_AT, e.key.get());
            }
        }
        if has_bounds(e.kind) {
            for (k, &now) in e.bounds.get().iter().enumerate() {
                f(e.at + BOUNDS_AT + 4 * k as u32, now);
            }
        }
        f(e.at + PARENT_AT, self.address_of(e.parent.get()));
        f(e.at + STATE_AT, e.state_vtable.get());
        if has_bounds(e.kind) {
            f(e.at + STATE_OWNER_AT, e.state_owner.get());
        }
        for off in frame_words(e.kind) {
            f(e.at + off, e.frames.get()[FRAME_OFFSETS.iter().position(|&x| x == off).expect("a frame word")]);
        }
        if has_owner(e.kind) {
            f(e.at + OWNER_AT, self.address_of(e.owner.get()));
            for (off, now) in MARKS_AT.into_iter().zip(e.marks.get()) {
                f(e.at + off, now);
            }
        }
        if e.excl_set != 0 {
            f(e.at + EXCL_SET_AT, e.excl_set);
        }
        if let Some(s) = &e.solid {
            s.each_word(|off, now| f(e.at + off, now));
        }
        if let Some(w) = &e.world {
            w.get().each_word(|off, now| f(e.at + off, now));
        }
    }

    /// Every owned byte range, named: the four lists' head, tail and count, per entry its links, its child head,
    /// tail and count, its parent, (for hinged and mounted bodies) its owner, its exclusion set (+0x2c, the array's
    /// count word and lifted member words), the car's body slots, and a solid's named words.
    pub fn owned(&self) -> Vec<(Range<u32>, String)> {
        let mut out = Vec::new();
        if self.state != 0 {
            let names = ["bodies list", "sleeping list", "walls list", "end-step list"];
            out.extend(
                LIST_OFFSETS
                    .iter()
                    .zip(names)
                    .map(|(&off, name)| (self.state + off..self.state + off + 12, format!("{name} head"))),
            );
        }
        for e in &self.entries {
            out.push((e.at + 0x10..e.at + 0x10 + 12, format!("entity {:#x} links", e.at)));
            out.push((e.at + 0x48..e.at + 0x48 + 12, format!("entity {:#x} children", e.at)));
            out.push((e.at + FLAGS_AT..e.at + FLAGS_AT + 4, format!("entity {:#x} flags", e.at)));
            // The wall's grid word is its root node's first word, a stage block (`stage::blocks`).
            if e.kind != Kind::World(super::World::Wall) {
                out.push((e.at + GRID_AT..e.at + GRID_AT + 4, format!("entity {:#x} grid", e.at)));
            }
            if e.solid.is_some() {
                out.push((e.at + DEF_AT..e.at + DEF_AT + 4, format!("entity {:#x} definition", e.at)));
                out.push((e.at + SCALE_AT..e.at + SCALE_AT + 4, format!("entity {:#x} scale", e.at)));
                out.push((e.at + HOOK_AT..e.at + HOOK_AT + 4, format!("entity {:#x} hook", e.at)));
                if has_key(e.kind) {
                    out.push((e.at + KEY_AT..e.at + KEY_AT + 4, format!("entity {:#x} key", e.at)));
                }
            }
            if has_bounds(e.kind) {
                out.push((e.at + BOUNDS_AT..e.at + BOUNDS_END, format!("entity {:#x} bounds", e.at)));
            }
            out.push((e.at + PARENT_AT..e.at + PARENT_AT + 4, format!("entity {:#x} parent", e.at)));
            out.push((e.at + STATE_AT..e.at + STATE_AT + 4, format!("entity {:#x} state vtable", e.at)));
            if has_bounds(e.kind) {
                out.push((e.at + STATE_OWNER_AT..e.at + STATE_OWNER_AT + 4, format!("entity {:#x} state owner", e.at)));
            }
            // The frame words: all eight, except a hinged or mounted body's walker marks, named below.
            out.extend(
                frame_words(e.kind).map(|off| (e.at + off..e.at + off + 4, format!("entity {:#x} frame", e.at))),
            );
            if has_owner(e.kind) {
                out.extend(MARKS_AT.map(|off| (e.at + off..e.at + off + 4, format!("entity {:#x} walker mark", e.at))));
                out.push((e.at + OWNER_AT..e.at + OWNER_AT + 4, format!("entity {:#x} owner", e.at)));
            }
            if e.excl_set != 0 {
                out.push((e.at + EXCL_SET_AT..e.at + EXCL_SET_AT + 4, format!("entity {:#x} exclusion set", e.at)));
                out.push((e.excl_set..e.excl_set + 4, format!("entity {:#x} exclusion count", e.at)));
                if !e.excl_members.is_empty() {
                    out.push((
                        e.excl_set + 4..e.excl_set + 4 + 4 * e.excl_members.len() as u32,
                        format!("entity {:#x} exclusion members", e.at),
                    ));
                }
            }
            if let Some(s) = &e.solid {
                use crate::store::Object;
                let fields = crate::rigid_body::layout::Solid::FIELDS.iter().chain(s.own_fields());
                out.extend(fields.map(|f| (e.at + f.at..e.at + f.at + f.len, format!("{} {}", s.name, f.name))));
            }
            if let Some(w) = &e.world {
                w.get().owned(e.at, &mut out);
            }
        }
        if self.car_at != 0 {
            out.push((self.car_at + SLOTS_AT..self.car_at + SLOTS_AT + 4 * SLOTS, "car body slots".to_string()));
        }
        out
    }

    /// Every owned word of the entity at `at` at its image address, in [`Entities::owned`]'s terms (the frame
    /// record's lay-over for the car and its wheels, whose spans it covers; the exclusion array's words lie
    /// outside every span and are not laid over). For the car, its body slots too.
    pub fn image_words_at(&self, at: u32) -> Vec<(u32, u32)> {
        let Some(id) = self.id(at) else { return Vec::new() };
        let e = &self.entries[id.index()];
        let mut out = Vec::new();
        self.each_word(e, &mut |addr, now| out.push((addr, now)));
        if at == self.car_at && self.car_at != 0 {
            for k in 0..SLOTS {
                out.push((at + SLOTS_AT + 4 * k, self.address_of(self.body_slot(k))));
            }
        }
        out
    }

    /// FNV-1a 64-bit hash over the heads, the body slots and every entry's address, list words, relations,
    /// exclusion set and solid words.
    pub fn words_hash(&self) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        let mut mix = |w: u32| h = (h ^ u64::from(w)).wrapping_mul(0x0000_0100_0000_01b3);
        mix(self.state);
        mix(self.car_at);
        self.heads.get().into_iter().for_each(|head| {
            mix(head.first.map_or(u32::MAX, |id| id.0));
            mix(head.last.map_or(u32::MAX, |id| id.0));
            mix(head.count);
        });
        self.slots.get().into_iter().for_each(|id| mix(id.map_or(u32::MAX, |id| id.0)));
        for e in &self.entries {
            mix(e.at);
            let links = e.lists.get();
            mix(links.next.map_or(u32::MAX, |id| id.0));
            mix(links.prev.map_or(u32::MAX, |id| id.0));
            mix(links.list);
            mix(links.child_head.map_or(u32::MAX, |id| id.0));
            mix(links.child_tail.map_or(u32::MAX, |id| id.0));
            mix(links.child_count);
            mix(e.flags.get());
            mix(e.grid.get());
            if has_bounds(e.kind) {
                e.bounds.get().into_iter().for_each(&mut mix);
            }
            mix(e.parent.get().map_or(u32::MAX, |id| id.0));
            mix(e.owner.get().map_or(u32::MAX, |id| id.0));
            e.frames.get().into_iter().for_each(&mut mix);
            mix(e.state_vtable.get());
            mix(e.state_owner.get());
            mix(e.excl_set);
            mix(e.excl_count.get());
            e.excl_members.iter().for_each(|m| mix(m.get().map_or(u32::MAX, |id| id.0)));
            if let Some(s) = &e.solid {
                s.for_each_word(&mut mix);
            }
            if let Some(w) = &e.world {
                w.get().mix(&mut mix);
            }
        }
        h
    }

    /// The flags word (+0x60) of `id`.
    #[inline]
    pub fn flags(&self, id: EntityId) -> u32 {
        self.entries[id.index()].flags.get()
    }

    /// The flags word (+0x60) of the entity at `at`, when held.
    #[inline]
    pub fn flags_at(&self, at: u32) -> Option<u32> {
        Some(self.flags(self.id(at)?))
    }

    /// The collision grid pointer (+0x64) of `id`.
    #[inline]
    pub fn grid(&self, id: EntityId) -> u32 {
        self.entries[id.index()].grid.get()
    }

    /// The definition pointer (+0x34) of the solid `id`.
    #[inline]
    pub fn definition(&self, id: EntityId) -> u32 {
        self.entries[id.index()].definition.get()
    }

    /// The scale word (+0xd0) of the solid `id`.
    #[inline]
    pub fn scale(&self, id: EntityId) -> u32 {
        self.entries[id.index()].scale.get()
    }

    /// The hook pointer (+0x3cc) of the solid `id`.
    #[inline]
    pub fn hook(&self, id: EntityId) -> u32 {
        self.entries[id.index()].hook.get()
    }

    /// The key (+0x30) of the solid `id`, a body of a kind that holds one.
    #[inline]
    pub fn key(&self, id: EntityId) -> u32 {
        debug_assert!(has_key(self.kind(id)), "{:?} holds no key", self.kind(id));
        self.entries[id.index()].key.get()
    }

    /// The collision grid pointer (+0x64) of the entity at `at`, when held.
    #[inline]
    pub fn grid_at(&self, at: u32) -> Option<u32> {
        Some(self.grid(self.id(at)?))
    }

    /// The AABB bounds (+0x80 lower, +0x90 upper) of the body at `at`, when held.
    #[inline]
    pub fn bounds_at(&self, at: u32) -> Option<([f32; 4], [f32; 4])> {
        let id = self.id(at)?;
        let e = &self.entries[id.index()];
        has_bounds(e.kind).then(|| {
            let w = e.bounds.get();
            ([w[0], w[1], w[2], w[3]].map(f32::from_bits), [w[4], w[5], w[6], w[7]].map(f32::from_bits))
        })
    }

    /// The typed world state of the entity at `at`, when it is a `Kind::World(_)`.
    #[inline]
    pub fn world_at(&self, at: u32) -> Option<HeldWorld> {
        let id = self.id(at)?;
        self.entries[id.index()].world.as_ref().map(Cell::get)
    }

    /// Every entity's id, in address order.
    pub fn ids(&self) -> impl Iterator<Item = EntityId> {
        (0..self.entries.len() as u32).map(EntityId)
    }

    /// The id of the entity at `at`.
    pub fn id(&self, at: u32) -> Option<EntityId> {
        self.starts.binary_search(&at).ok().map(|k| EntityId(k as u32))
    }

    /// The address of `id`.
    pub fn address(&self, id: EntityId) -> u32 {
        self.entries[id.index()].at
    }

    /// The kind of the entity at `at`, from the entry's lifted kind; `None` for an address that is not an entry.
    pub fn kind_at(&self, at: u32) -> Option<Kind> {
        self.id(at).map(|id| self.kind(id))
    }

    /// The kind of `id`.
    pub fn kind(&self, id: EntityId) -> Kind {
        self.entries[id.index()].kind
    }

    /// The address of `id`, 0 for none (as the image holds a relation).
    fn address_of(&self, id: Option<EntityId>) -> u32 {
        id.map_or(0, |id| self.address(id))
    }

    /// The parent of `id` (+0x44, every entry) as an id, or None.
    pub fn parent(&self, id: EntityId) -> Option<EntityId> {
        self.entries[id.index()].parent.get()
    }

    /// The owner of `id` (+0x3d0, hinged and mounted only) as an id, or None.
    pub fn owner(&self, id: EntityId) -> Option<EntityId> {
        self.entries[id.index()].owner.get()
    }

    /// The exclusion set of `id`: its live count and its member words as ids over the lifted count. None when the
    /// entity holds no set.
    pub fn exclusion(&self, id: EntityId) -> Option<Exclusion<'_>> {
        let e = &self.entries[id.index()];
        (e.excl_set != 0).then(|| Exclusion { set: e.excl_set, count: e.excl_count.get(), members: &e.excl_members })
    }

    /// Removes `value`'s first occurrence from `this`'s held exclusion set: the members after it shift down, the
    /// vacated last slot goes to 0 (None) and the count drops by one (`remove_exclusion_at`'s shift-and-zero
    /// semantics, on ids). Nothing held (no set, or no match) stores nothing.
    pub fn remove_exclusion(&self, this: EntityId, value: EntityId) {
        let e = &self.entries[this.index()];
        if e.excl_set == 0 {
            return;
        }
        let count = e.excl_count.get();
        let mut found = false;
        for i in 0..count {
            if found {
                let next = e.excl_members[i as usize].get();
                e.excl_members[(i - 1) as usize].set(next);
            }
            if e.excl_members[i as usize].get() == Some(value) {
                found = true;
            }
        }
        if found {
            e.excl_members[(count - 1) as usize].set(None);
            e.excl_count.set(count - 1);
        }
    }

    /// The typed state of the solid `id`, without a search.
    pub fn solid(&self, id: EntityId) -> Option<&HeldSolid> {
        self.entries.get(id.index()).and_then(|e| e.solid.as_ref())
    }

    /// The body's slot `i` (car+0x470 + 4 i: four wheels, four hinged, then four mounted) as an id, or None.
    fn body_slot(&self, i: u32) -> Option<EntityId> {
        self.slots.get()[i as usize]
    }

    /// Stores the car's body slot `i`.
    fn set_body_slot(&self, i: u32, body: Option<EntityId>) {
        let mut slots = self.slots.get();
        slots[i as usize] = body;
        self.slots.set(slots);
    }

    /// The hinged slot `i` (car+0x480 + 4 i) as an id, or None.
    pub fn hinged_slot(&self, i: u32) -> Option<EntityId> {
        self.body_slot(HINGED_FIRST + i)
    }

    /// Stores the hinged slot `i` (car+0x480 + 4 i).
    pub fn set_hinged_slot(&self, i: u32, body: Option<EntityId>) {
        self.set_body_slot(HINGED_FIRST + i, body);
    }

    /// The brake wall's address, where the stage has one.
    pub fn wall(&self) -> Option<u32> {
        self.entries.iter().find(|e| e.kind == Kind::World(super::World::Wall)).map(|e| e.at)
    }

    /// The entry holding `at` (whose extent covers it): the entry found last first, then the car's entries,
    /// then the last entry at or below `at`. Runs hit the first check; car words miss it and hit the car's.
    #[inline(always)]
    fn find(&self, at: u32) -> Option<(&Entity, u32)> {
        if !self.range.contains(&at) {
            return None;
        }
        if let Some(e) = self.entries.get(self.last.get()) {
            let off = at.wrapping_sub(e.at);
            if off < e.extent() {
                return Some((e, off));
            }
        }
        let (start, end) = self.gap.get();
        if (start..end).contains(&at) {
            return None;
        }
        if !self.car_range.contains(&at) {
            return self.search(at);
        }
        let next = self.car.partition_point(|&(start, _, _)| start <= at);
        if let Some(&(_, end, id)) = self.car[..next].last() {
            if at < end {
                let e = &self.entries[id.index()];
                let off = at - e.at;
                // The solid's last stays for solid words (runs); list words leave it.
                if off >= 0x100 {
                    self.last.set(id.index());
                }
                return Some((e, off));
            }
        }
        self.search(at)
    }

    /// [`Entities::find`] past the car's entries: the last entry at or below `at` is the only one whose extent can
    /// hold it.
    #[inline(never)]
    fn search(&self, at: u32) -> Option<(&Entity, u32)> {
        let next = self.starts.partition_point(|&start| start <= at);
        let found = next.checked_sub(1).map(|k| (k, &self.entries[k])).filter(|(_, e)| at - e.at < e.extent());
        let Some((k, e)) = found else {
            let start = next.checked_sub(1).map_or(self.range.start, |k| self.entries[k].at + self.entries[k].extent());
            let end = self.entries.get(next).map_or(self.range.end, |e| e.at);
            self.gap.set((start, end));
            return None;
        };
        let off = at - e.at;
        if off >= 0x100 {
            self.last.set(k);
        }
        Some((e, off))
    }

    /// Whether the `len` bytes from `at` reach a held solid span: a block that does not is the image's.
    #[inline]
    pub fn reaches(&self, at: u32, len: u32) -> bool {
        at < self.bounds.end && at.saturating_add(len) > self.bounds.start
    }

    /// The state list head word at `at`: (list, word) when `at` is a list's head, tail or count.
    #[inline(always)]
    fn head_slot(&self, at: u32) -> Option<(usize, usize)> {
        // The four heads span state+0x450..state+0x48c: words outside it are no head.
        if self.state == 0 || at.wrapping_sub(self.state + 0x450) >= 0x3c || !at.is_multiple_of(4) {
            return None;
        }
        LIST_OFFSETS.iter().enumerate().find_map(|(l, &off)| {
            let base = self.state + off;
            (base..base + 12).contains(&at).then(|| (l, ((at - base) / 4) as usize))
        })
    }

    fn slot_index(&self, at: u32) -> Option<u32> {
        if self.car_at == 0 || !at.is_multiple_of(4) {
            return None;
        }
        let off = at.wrapping_sub(self.car_at + SLOTS_AT);
        (off < 4 * SLOTS).then_some(off / 4)
    }

    /// The held word at `at`: a body slot's address, an entry's parent or owner, list word, solid's named word or
    /// list head.
    pub fn read(&self, at: u32) -> Option<u32> {
        if let Some(i) = self.slot_index(at) {
            return Some(self.address_of(self.body_slot(i)));
        }
        if let Some((e, off)) = self.find(at) {
            if off == FLAGS_AT {
                return Some(e.flags.get());
            }
            if off == GRID_AT {
                return Some(e.grid.get());
            }
            if has_bounds(e.kind) && (BOUNDS_AT..BOUNDS_END).contains(&off) && off.is_multiple_of(4) {
                return Some(e.bounds.get()[((off - BOUNDS_AT) / 4) as usize]);
            }
            if off == PARENT_AT {
                return Some(self.address_of(e.parent.get()));
            }
            if off == OWNER_AT && has_owner(e.kind) {
                return Some(self.address_of(e.owner.get()));
            }
            if has_owner(e.kind) {
                if let Some(k) = MARKS_AT.iter().position(|&m| m == off) {
                    return Some(e.marks.get()[k]);
                }
            }
            if off == STATE_AT {
                return Some(e.state_vtable.get());
            }
            if off == super::const_words::MOUNTED_STATE && e.kind == Kind::Body(Body::Mounted) {
                return Some(e.mounted_state.get());
            }
            if has_bounds(e.kind) && off == STATE_OWNER_AT {
                return Some(e.state_owner.get());
            }
            if let Some(k) = FRAME_OFFSETS.iter().position(|&f| f == off) {
                return Some(e.frames.get()[k]);
            }
            if e.solid.is_some() {
                match off {
                    DEF_AT => return Some(e.definition.get()),
                    SCALE_AT => return Some(e.scale.get()),
                    HOOK_AT => return Some(e.hook.get()),
                    _ => {}
                }
                if has_key(e.kind) && off == KEY_AT {
                    return Some(e.key.get());
                }
            }
            if off >= 0x100 {
                if let Some(s) = &e.solid {
                    return s.word(off);
                }
                return e.world.as_ref()?.get().read(off);
            }
            if let Some(w) = &e.world {
                if let Some(word) = w.get().read(off) {
                    return Some(word);
                }
            }
            return list_slot(off).map(|slot| e.lists.get().read(slot, self));
        }
        let (l, k) = self.head_slot(at)?;
        Some(self.heads.get()[l].read(k, self))
    }

    /// Stores the held word at `at`; false where no held word is. A relation address that is not in the table
    /// is a bug (the table holds every reachable entity).
    pub fn write(&self, at: u32, value: u32) -> bool {
        if let Some(i) = self.slot_index(at) {
            self.set_body_slot(i, id_in(&self.starts, value));
            return true;
        }
        if let Some((e, off)) = self.find(at) {
            if off == FLAGS_AT {
                e.flags.set(value);
                return true;
            }
            if off == GRID_AT {
                e.grid.set(value);
                return true;
            }
            if has_bounds(e.kind) && (BOUNDS_AT..BOUNDS_END).contains(&off) && off.is_multiple_of(4) {
                let mut bounds = e.bounds.get();
                bounds[((off - BOUNDS_AT) / 4) as usize] = value;
                e.bounds.set(bounds);
                return true;
            }
            if off == PARENT_AT {
                e.parent.set(id_in(&self.starts, value));
                return true;
            }
            if off == OWNER_AT && has_owner(e.kind) {
                e.owner.set(id_in(&self.starts, value));
                return true;
            }
            if has_owner(e.kind) {
                if let Some(k) = MARKS_AT.iter().position(|&m| m == off) {
                    let mut marks = e.marks.get();
                    marks[k] = value;
                    e.marks.set(marks);
                    return true;
                }
            }
            if off == STATE_AT {
                e.state_vtable.set(value);
                return true;
            }
            if off == super::const_words::MOUNTED_STATE && e.kind == Kind::Body(Body::Mounted) {
                e.mounted_state.set(value);
                return true;
            }
            if has_bounds(e.kind) && off == STATE_OWNER_AT {
                e.state_owner.set(value);
                return true;
            }
            if let Some(k) = FRAME_OFFSETS.iter().position(|&f| f == off) {
                let mut frames = e.frames.get();
                frames[k] = value;
                e.frames.set(frames);
                return true;
            }
            if e.solid.is_some() {
                match off {
                    DEF_AT => {
                        e.definition.set(value);
                        return true;
                    }
                    SCALE_AT => {
                        e.scale.set(value);
                        return true;
                    }
                    HOOK_AT => {
                        e.hook.set(value);
                        return true;
                    }
                    _ => {}
                }
                if has_key(e.kind) && off == KEY_AT {
                    e.key.set(value);
                    return true;
                }
            }
            if off >= 0x100 {
                if let Some(s) = &e.solid {
                    return s.set_word(off, value);
                }
                if let Some(w) = &e.world {
                    let mut val = w.get();
                    if val.write(off, value) {
                        w.set(val);
                        return true;
                    }
                }
                return false;
            }
            if let Some(w) = &e.world {
                let mut val = w.get();
                if val.write(off, value) {
                    w.set(val);
                    return true;
                }
            }
            let Some(slot) = list_slot(off) else {
                return false;
            };
            let mut words = e.lists.get();
            words.write(slot, value, &self.starts);
            e.lists.set(words);
            return true;
        }
        let Some((l, k)) = self.head_slot(at) else {
            return false;
        };
        let mut heads = self.heads.get();
        heads[l].write(k, value, &self.starts);
        self.heads.set(heads);
        true
    }

    /// A word of a held entity no span names reaches the image: a check build (`poison`) stops here, naming it. Every
    /// word a step reads or writes of a held entity is typed, or the entity's own span names it.
    #[inline]
    fn image_word(&self, _at: u32, _write: bool) {
        #[cfg(feature = "poison")]
        if let Some((e, off)) = self.find(_at) {
            panic!(
                "image {} of a held entity word no span names: {:?} {:#x} (+{off:#x})",
                if _write { "write" } else { "read" },
                e.kind,
                _at
            );
        }
    }

    /// The word at `at` as a step leaves it: a held word's typed state, else `mem`'s.
    #[inline]
    pub fn word(&self, mem: &Mem, at: u32) -> u32 {
        self.read(at).or_else(|| self.identity_word(at)).unwrap_or_else(|| {
            self.image_word(at, false);
            mem.u32(at)
        })
    }

    /// The root identity node's word at `at`, where `at` lies in it: the boot's, which no step writes.
    fn identity_word(&self, at: u32) -> Option<u32> {
        let k = at.wrapping_sub(self.identity_at);
        (self.identity_at != 0 && k < 16 && k.is_multiple_of(4)).then(|| self.identity_words[(k / 4) as usize])
    }

    /// Stores the word at `at`: into the held word where one names it, else into `mem`.
    #[inline]
    pub fn set_word(&self, mem: &mut Mem, at: u32, value: u32) {
        if !self.write(at, value) {
            self.image_word(at, true);
            mem.set_u32(at, value)
        }
    }

    /// The `N` words from `at` ([`Entities::word`]), the entry found once. A block no held span reaches is `mem`'s at
    /// once. A span is longer than any block, and two are further apart, so a block that starts outside every span and
    /// ends outside every span touches none.
    #[inline]
    pub fn words<const N: usize>(&self, mem: &Mem, at: u32) -> [u32; N] {
        const { assert!(4 * N < 0x100, "a block reaches past the solid it starts in into the next") };
        // Relations and body slots go word by word through the held ids; bulk blocks are solid vectors.
        if self.slot_index(at).is_some() {
            return std::array::from_fn(|k| self.word(mem, at.wrapping_add(4 * k as u32)));
        }
        match self.find(at) {
            Some((e, off))
                if off == PARENT_AT || (off == OWNER_AT && has_owner(e.kind)) || off < 0x100 || e.world.is_some() =>
            {
                std::array::from_fn(|k| self.word(mem, at.wrapping_add(4 * k as u32)))
            }
            // Bulk blocks are solid vectors (offsets at or past 0x100): no list word or head lies in one.
            Some((e, off)) => match e.solid.as_ref() {
                Some(s) => std::array::from_fn(|k| {
                    let k = 4 * k as u32;
                    s.word(off + k).unwrap_or_else(|| {
                        self.image_word(at.wrapping_add(k), false);
                        mem.u32(at.wrapping_add(k))
                    })
                }),
                None => std::array::from_fn(|k| mem.u32(at.wrapping_add(4 * k as u32))),
            },
            None if self.find(at.wrapping_add(4 * (N as u32).saturating_sub(1))).is_none() => mem.u32s(at),
            None => std::array::from_fn(|k| self.word(mem, at.wrapping_add(4 * k as u32))),
        }
    }

    /// Stores four words from `at` ([`Entities::set_word`]), the entry found once (see [`Entities::words`]).
    #[inline]
    pub fn set_words4(&self, mem: &mut Mem, at: u32, words: [u32; 4]) {
        if self.slot_index(at).is_some() {
            (0..16).step_by(4).zip(words).for_each(|(k, word)| self.set_word(mem, at.wrapping_add(k), word));
            return;
        }
        match self.find(at) {
            Some((e, off))
                if off == PARENT_AT || (off == OWNER_AT && has_owner(e.kind)) || off < 0x100 || e.world.is_some() =>
            {
                (0..16).step_by(4).zip(words).for_each(|(k, word)| self.set_word(mem, at.wrapping_add(k), word));
            }
            // Bulk blocks are solid vectors: no list word or head lies in one.
            Some((e, off)) => match e.solid.as_ref() {
                Some(s) => {
                    for (k, word) in (0..16).step_by(4).zip(words) {
                        if !s.set_word(off + k, word) {
                            self.image_word(at.wrapping_add(k), true);
                            mem.set_u32(at.wrapping_add(k), word)
                        }
                    }
                }
                None => (0..16).step_by(4).zip(words).for_each(|(k, word)| mem.set_u32(at.wrapping_add(k), word)),
            },
            None if self.find(at.wrapping_add(12)).is_none() => mem.set_u32s(at, &words),
            None => (0..16).step_by(4).zip(words).for_each(|(k, word)| self.set_word(mem, at.wrapping_add(k), word)),
        }
    }

    /// The typed state of the solid at `at` (its address) while it is held.
    #[inline]
    pub fn held(&self, at: u32) -> Option<&HeldSolid> {
        self.starts.binary_search(&at).ok().and_then(|k| self.entries[k].solid.as_ref())
    }

    /// The head of the bodies list (+0x450) of `state`.
    pub fn bodies_head(&self, state: u32) -> Option<u32> {
        (state == self.state).then(|| self.address_of(self.heads.get()[0].first))
    }

    /// The head of the end-step list (+0x480) of `state`.
    pub fn second_head(&self, state: u32) -> Option<u32> {
        (state == self.state).then(|| self.address_of(self.heads.get()[3].first))
    }

    /// The first body of the bodies list (+0x450) as an id; none while the state is not held.
    pub fn bodies_first(&self) -> Option<EntityId> {
        (self.state != 0).then(|| self.heads.get()[0].first).flatten()
    }

    /// The entity after `id` in its list (its link's next, +0x10) as an id.
    pub fn list_next(&self, id: EntityId) -> Option<EntityId> {
        self.entries[id.index()].lists.get().next
    }

    /// The entity after `node` in its list (its link's next, +0x10).
    pub fn node_next(&self, node: u32) -> Option<u32> {
        let k = self.starts.binary_search(&node).ok()?;
        Some(self.address_of(self.entries[k].lists.get().next))
    }

    /// The first child of `node` (its child head, +0x48).
    pub fn first_child(&self, node: u32) -> Option<u32> {
        let k = self.starts.binary_search(&node).ok()?;
        Some(self.address_of(self.entries[k].lists.get().child_head))
    }

    /// The child after `child` in its parent's list (its link's next, +0x10).
    pub fn next_sibling(&self, child: u32) -> Option<u32> {
        self.node_next(child)
    }
}

#[cfg(test)]
mod mesh_tests {
    use super::HeldMesh;

    /// A water mesh's four words at +0xb0 (its level words, the tags a ray hit on it reads) are held with the mesh: a
    /// ground probe through a puddle read them from the retired image and failed on an unmapped word.
    #[test]
    fn a_held_mesh_answers_the_tag_words_and_owns_them() {
        let mesh = HeldMesh { lower: [0; 4], upper: [0; 4], vertices: 0x100d_6460, tags: [1, 2, 3, 4] };
        let read = |off| mesh.read(off);
        assert_eq!([0xb0, 0xb4, 0xb8, 0xbc].map(read), [Some(1), Some(2), Some(3), Some(4)]);
        assert_eq!((read(0xa0), read(0xc0), read(0xa4)), (Some(0x100d_6460), None, None));
    }
}
