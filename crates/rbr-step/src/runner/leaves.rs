//! The bindings that make no host call and read nothing of the stack but their arguments: their bodies call no host,
//! pass no `Ctx` on and use no `esp` (`scripts/leaves.py` lists them from the sources; `leaves_are_bound` checks
//! the list). The runner runs a call to one of them as a plain call ([`super::Runner::call_leaf`]).

pub(super) const LEAVES: [u32; 63] = [
    0x43c5b0, // E01Vec4::CopyFrom
    0x465d80, // E09Vec4::Clear
    0x4e41a0, // E34Link10::UnlinkA
    0x4e4d10, // E34Quat::ToQuat
    0x4ea980, // CCar::AppendA980
    0x4ef720, // E36DamageOps::AddFunctor
    0x4f1e00, // CCarLightSystem::Attach
    0x4f6740, // E38RayClear
    0x4f8280, // E37GridOps::EdgeEdge
    0x4fb070, // CCollisionMeshOpen::CopyBounds
    0x4fb0b0, // CCollisionMeshOpen::IsActive
    0x4fb890, // E38_004FB890
    0x4fc0b0, // CCollisionSolver::Vf08
    0x4fc500, // E38_004FC500
    0x4fc9a0, // CCollisionSolver::Vf04
    0x501fa0, // E39_MgrB_Word8
    0x501fb0, // E39_MgrB_Entry
    0x502060, // E39_MgrB_FieldAt
    0x502c00, // E39_ClearLanes
    0x503ab0, // E39_Link3AB0
    0x508770, // CDrive::M8770
    0x50d300, // E41Plain::NopD300
    0x50d310, // CEngine::Set48
    0x519950, // CEntity::Vf00
    0x519970, // CEntity::VfE8
    0x519c00, // E43PairWalk::MFc00
    0x519c10, // E43PairWalk::MFc10
    0x519e20, // CEntity::E43Vf140
    0x519e90, // CEntity::VfCC
    0x519ea0, // CEntity::VfD0
    0x519eb0, // CEntity::VfF0
    0x51a060, // CEntity::E43_ExclA060
    0x51a740, // CEntity::E43VfAC
    0x51ab10, // E43PairWalk::MAB10
    0x51ab20, // E43PairWalk::MAB20
    0x51ab30, // E43PairWalk::MAB30
    0x51ab40, // E43PairWalk::MAB40
    0x51ab70, // E33Mat34::CombineTwin
    0x51ab90, // E33Mat34::Combine
    0x51bc70, // CGround::VfCC
    0x51da50, // CHingedRigidBody::Set650
    0x520240, // E44MatTable::M520240 (ours)
    0x521910, // E45Smalls::M1910
    0x528c20, // E46Mat::Mul
    0x529100, // E46_RingAppend
    0x529640, // E46Impulse::Impulse640
    0x5297d0, // CSolid::E43Vf13C
    0x529c80, // CSolid::Step76
    0x529e60, // CSolid::E43ClearAcc (ours)
    0x52ac80, // CSolid::E43Vf9C
    0x52ad10, // CSolid::E43VfA0
    0x52ad40, // CSolid::E43VfAC
    0x52add0, // CSolid::E43VfB0
    0x52aec0, // CSolid::E43VfBC
    0x52b110, // CSolid::E43VfA4
    0x52b1f0, // CSolid::E43VfA8
    0x52b2e0, // CSolid::E43VfB4
    0x52b380, // CSolid::E43VfB8
    0x52b870, // CSolid::Vf85
    0x52b990, // CSolid::E43Vf138
    0x537c90, // CScratchSim::CopyDef
    0x53a860, // CWheel::UnkA860
    0x600b20, // CDummyObject::Vf11C
];
