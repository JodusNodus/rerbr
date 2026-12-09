//! The bindings that make no host call and read nothing of the stack but their arguments: their bodies call no host,
//! pass no `Ctx` on and use no `esp` (`scripts/leaves.py` lists them from the sources; `leaves_are_bound` checks
//! the list). The runner runs a call to one of them as a plain call ([`super::Runner::call_leaf`]).

pub(super) const LEAVES: [u32; 9] = [
    0x519c00, // E43PairWalk::MFc00
    0x519c10, // E43PairWalk::MFc10
    0x51a740, // CEntity::E43VfAC
    0x51ab10, // E43PairWalk::MAB10
    0x51ab20, // E43PairWalk::MAB20
    0x51ab30, // E43PairWalk::MAB30
    0x51ab40, // E43PairWalk::MAB40
    0x51ab70, // E33Mat34::CombineTwin
    0x51ab90, // E33Mat34::Combine
];
