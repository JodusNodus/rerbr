//! The world's definitions from the generated tables alone: `prime.lsp`'s and `physics.lsp`'s embedded trees
//! (`rbr_formats::prime_lsp::nodes`, `rbr_formats::world::nodes`) walked on a new physics definition, with no game
//! file. The material manager's words, the scenery solids' definitions, the time step and the gravity then are the
//! tables' (`rbr_formats::world_tables`), as the stage boot would find them with no `physics.rbz`. An `NGP.dll` that
//! is there, whichever it is, is not read.

use std::cell::Cell;
use std::rc::Rc;

use rbr_formats::lsp::Node;
use rbr_formats::lsp_keys::Class;
use rbr_formats::{prime_lsp, world};
use rbr_physics::load;
use rbr_physics::mem::Mem;
use rbr_physics::ntweak::{ApplyHost, Unsupported};
use rbr_physics::physics_core::layout::construct::Heap;
use rbr_physics::rigid_body::layout::Def;
use rbr_physics::store::records::{Records, Words};

/// The walk's heap: 16-byte aligned blocks from a cursor, as the boot's `Files`.
struct Files(Rc<Cell<u32>>);

impl Heap<Records> for Files {
    fn alloc(&mut self, records: &mut Records, size: u32) -> u32 {
        let at = self.0.get();
        let span = size.max(1).next_multiple_of(0x10);
        self.0.set(at + span);
        records.add(at, span);
        at
    }
}

impl ApplyHost<Records> for Files {
    fn alloc_name(&mut self, records: &mut Records, len: u32) -> u32 {
        self.alloc(records, len)
    }
    fn after_parse(&mut self, _: &mut Records, _: u32) {}
    fn def_index(&mut self, _: &Records, _: &str) -> Option<u32> {
        None
    }
    fn define(&mut self, _: &mut Records, _: &str, _: u32, _: &str, _: &[Node]) -> Result<(), Unsupported> {
        unreachable!("the setup owners have no definition manager")
    }
}

/// The root group's items of an embedded tree.
fn root(file: &[Node]) -> Vec<Node> {
    load::root(file).expect("a root group").to_vec()
}

const MANAGER: u32 = 0x18;
const FIRST_ENTRY: u32 = 0xc;
const ENTRY: u32 = 0x160;

#[test]
fn the_embedded_trees_walk_to_the_tables_words() {
    // A DLL that cannot be read: this file, the only test in its process.
    std::env::set_var("RBR_NGP_DLL", file!());
    let mut files = Files(Rc::new(Cell::new(0x1000_0000)));
    let mut records = Records::default();
    let mut registry = load::Registry::default();
    let def = load::new_physics_def(&mut records, &mut files);
    for tree in [prime_lsp::nodes(), world::nodes()] {
        load::physics_file(&mut records, &mut files, &mut registry, def, &root(&tree)).expect("the walk");
    }

    // The material manager: the keys the file names, the type and the flags; the rest of an entry stays zero. The
    // surfaces NGP.dll appends to the manager's key table (`Bendable_01_NGP`, ...) are unknown to the walk without
    // the DLL: their entries stay zero here, and the tables' (not the manager) are what the world reads.
    let (mut named, mut ngp_only) = (0, 0);
    for (tag, m) in world::MATERIALS.iter().enumerate() {
        let entry = def + MANAGER + FIRST_ENTRY + tag as u32 * ENTRY;
        let m = &if rbr_formats::lsp_keys::key_offset(Class::MaterialManager, m.name).is_some() {
            *m
        } else {
            ngp_only += usize::from(!m.name.is_empty());
            world::Material { name: "", ..*m }
        };
        for (k, real) in m.reals.iter().enumerate() {
            let walked = records.u32(entry + 0x18 + 16 * k as u32);
            let want = if m.name.is_empty() || world::REAL_KEYS[k].is_none() { 0 } else { real.to_bits() };
            assert_eq!(walked, want, "material {tag} ({}) real {k}", m.name);
        }
        let (class, flags) = (records.u32(entry + 0x148), records.u32(entry + 0x158));
        assert_eq!((class, flags), if m.name.is_empty() { (0, 0) } else { (m.class, m.flags) }, "material {tag}");
        named += usize::from(!m.name.is_empty());
    }
    assert!(named > 100 && ngp_only < 20, "{named} named materials, {ngp_only} only NGP's");

    // The scenery solids, in registry order but for `GROUND` (the Ground factory's entry).
    let mut mem = Mem::new();
    for range in records.ranges() {
        mem.map(range.start, records.slice(range.start, (range.end - range.start) as usize).expect("a record"));
    }
    for solid in world::solids().iter().skip(1) {
        let at = registry.def("Solid", solid.name).unwrap_or_else(|| panic!("{}: no definition", solid.name));
        let d = Def::lift(&mem, at);
        let i = d.local_inverse_inertia;
        assert_eq!(d.inverse_mass.to_bits(), solid.inverse_mass.to_bits(), "{}", solid.name);
        assert_eq!([i.x, i.y, i.z].map(f32::to_bits), solid.inverse_inertia.map(f32::to_bits), "{}", solid.name);
        assert_eq!(d.sleepable, solid.sleepable, "{}", solid.name);
        let sleep = [d.sleep_delay, d.linear_sleep_velocity, d.angular_sleep_velocity];
        assert_eq!(sleep.map(f32::to_bits), solid.sleep.map(f32::to_bits), "{}", solid.name);
        assert_eq!(d.very_soft, solid.very_soft, "{}", solid.name);
    }
    assert!(registry.def("Ground", "GROUND").is_some(), "the ground's definition");

    // The definition's own words: the time step and the gravity.
    assert_eq!(records.u32(def + 0x1608c), world::MAX_TIME_STEP.to_bits());
    for k in 0..3 {
        assert_eq!(records.u32(def + 0x160b0 + 4 * k), world::GRAVITY[k as usize].to_bits(), "gravity {k}");
    }
}
