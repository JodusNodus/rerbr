//! The solids' words as a rigid store finds them ([`SolidWords`]): the image's (`Mem`, per call) or
//! a solid held in typed storage (`SolidView` in `rbr-physics`). Every other word (pointers, flags,
//! settings, rings) is read on the image.

use crate::entities::layout::solid::HeldSolid;
use crate::math::vec::Vec4;
use crate::mem::Mem;
use crate::store::defs::{Def, WorldDefs};
use crate::store::Raw;

/// The settings' `MaxTimeStep`, and the two limits the velocity clamp reads.
const MAX_TIME_STEP: u32 = 0x1608C;
const CLAMP_LIMIT: u32 = 0x1610c;
const CLAMP_SCALE: u32 = 0x1611c;

/// The solids' words as a rigid store finds them: the image's (`Mem`, per call) or, for a solid held in typed storage,
/// its typed state's (`SolidView`). Every other word (pointers, flags, settings, rings) is read on the image.
pub trait SolidWords: Raw {
    /// The step's held definitions, where the store holds them (a view in a step); a store without them (the per-call
    /// image path) reads no definition, and the physics definition's words come from the image chain.
    #[inline]
    fn held_defs(&self) -> Option<&WorldDefs> {
        None
    }
    /// The held definitions: a definition read outside a held run would read stale image words, so it panics.
    #[inline]
    fn defs(&self) -> &WorldDefs {
        self.held_defs().expect("a definition read holds the step's definitions")
    }
    /// The physics definition's `MaxTimeStep` (`keeper+0x1608c`): the held tail's where held, else the image chain's.
    #[inline]
    fn def_max_time_step(&self) -> f32 {
        match self.held_defs().and_then(|d| d.physics_def()) {
            Some(physics) => physics.max_time_step,
            None => f32::from_bits(self.word(settings(self.mem()) + MAX_TIME_STEP)),
        }
    }
    /// The velocity clamp's limit and scale (`keeper+0x1610c`/`+0x1611c`): the held tail's where held,
    /// else the image chain's.
    #[inline]
    fn impulse_clamps(&self) -> (f32, f32) {
        match self.held_defs().and_then(|d| d.physics_def()) {
            Some(physics) => (physics.clamp_limit, physics.clamp_scale),
            None => {
                let at = settings(self.mem());
                (f32::from_bits(self.word(at + CLAMP_LIMIT)), f32::from_bits(self.word(at + CLAMP_SCALE)))
            }
        }
    }
    /// The physics definition's log and drag-gate flags (`keeper+0x160f4`): the held tail's where held,
    /// else the image chain's.
    #[inline]
    fn def_log_flags(&self) -> u32 {
        match self.held_defs().and_then(|d| d.physics_def()) {
            Some(physics) => physics.log_flags,
            None => self.word(settings(self.mem()) + 0x160f4),
        }
    }
    /// The solid definition (`CSolid::CDef`) at `def`: the held definitions', decoded.
    #[inline]
    fn solid_definition(&self, def: u32) -> Def {
        *self.defs().solid(def).unwrap_or_else(|| panic!("{def:#x} is no held solid definition"))
    }
    /// The hinged definition (`CHingedRigidBody::CDef`) at `def`: the held definitions', decoded.
    #[inline]
    fn hinge_definition(&self, def: u32) -> &crate::store::defs::HingeDef {
        self.defs().hinge(def).unwrap_or_else(|| panic!("{def:#x} is no held hinged definition"))
    }
    /// The word at `at` where the collision's held records hold it (an event record, a frame node of a walk).
    #[inline]
    fn record_word(&self, _at: u32) -> Option<u32> {
        None
    }
    /// The walk node at `at` where the held entity table holds it (the root identity node, a hinged or mounted frame).
    #[inline]
    fn node_at(&self, _at: u32) -> Option<crate::entities::walk::Node> {
        None
    }
    #[inline]
    fn word(&self, at: u32) -> u32 {
        self.mem().u32(at)
    }
    #[inline]
    fn set_word(&mut self, at: u32, value: u32) {
        self.mem_mut().set_u32(at, value)
    }
    /// `N` words from `at` (the image's at once where its pages hold them).
    #[inline]
    fn words<const N: usize>(&self, at: u32) -> [u32; N] {
        self.mem().u32s(at)
    }
    /// Four words from `at`, written as a vector.
    #[inline]
    fn set_words4(&mut self, at: u32, words: [u32; 4]) {
        Vec4::from(words.map(f32::from_bits)).store(self.mem_mut(), at)
    }
    /// The image when it has every word (nothing held), for a caller that reads or writes many at once.
    #[inline]
    fn image(&mut self) -> Option<&mut Mem> {
        None
    }
    /// [`SolidWords::image`], to read.
    #[inline]
    fn image_ref(&self) -> Option<&Mem> {
        None
    }
    /// The typed state of the solid at `this` while it is held, for a caller that reads or writes a whole body.
    #[inline]
    fn held(&self, _this: u32) -> Option<&HeldSolid> {
        None
    }
    /// The physics definition's debug flags word (`keeper+0x160e0`): the held definitions' lifted copy
    /// where the store holds it (`SolidView`), else the image chain through the physics global.
    #[inline]
    fn debug_flags_word(&self) -> u32 {
        self.mem().u32(crate::exe_view::keeper(self.mem()) + 0x160e0)
    }
    /// The drag gate's word (`CPhysics+0x38`): the held core's where the store holds it, else the image's.
    #[inline]
    fn drag_flags(&self) -> u32 {
        let mem = self.mem();
        mem.u32(crate::exe_view::physics(mem) + 0x38)
    }
    /// The car's sort key at `this` where the store holds the car (the +0x30 word's one home);
    /// `None` elsewhere (the image's word stands).
    #[inline]
    fn sort_key_word(&self, _this: u32) -> Option<u32> {
        None
    }
    /// The hinge link target's word at `at` where the store holds the targets (the per-call image
    /// path holds none: `None` reads the image's).
    #[inline]
    fn link_target_word(&self, _at: u32) -> Option<u32> {
        None
    }
    /// Stores the hinge link target's word at `at` where held; false on the image path.
    #[inline]
    fn set_link_target_word(&mut self, _at: u32, _value: u32) -> bool {
        false
    }
}

impl SolidWords for Mem {
    #[inline]
    fn image(&mut self) -> Option<&mut Mem> {
        Some(self)
    }
    #[inline]
    fn image_ref(&self) -> Option<&Mem> {
        Some(self)
    }
}

fn settings(mem: &Mem) -> u32 {
    crate::exe_view::keeper(mem)
}
