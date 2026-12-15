# Call survey: bindings reached by address, signal listeners

372 bindings (`scripts/call-survey.py --exe <1.02 exe>`, section-1 table
verified against the exe: all 188 mappings match; vtable routes are the
section-1 slots plus the exe-held slots inside each table's called range).
`entered` sums `run_bound`/`run_plain` entries (`note_enter` in
`crates/rbr-step/src/runner/mod.rs`); `ran_direct()` runs are not entries.
`runs` counts the runs with at least one entry, of 22: 5 drives
(harness `rsf_compare.py`, physics PASS each: `dump-<session>-<attempt>`
drives ap-fwd-gravel/1, ap-awd-wet/1, drive2/5, ap-rwd-gravel/1, ap-awd-fast/1)
and 17 school lessons (`scripts/school-sweep.sh`). Each drive also spawns a
probe process (`--steps 1`); its entries merge into the drive's run. Totals:
204 distinct bound addresses entered on the drives, 208 with the sweep,
149,845,069 entries. Signal `signal`/`invoke` pairs: 0 in all 22 runs
(`note_signal`/`note_invoke` in `crates/rbr-step/src/runner/survey.rs`).
Instrumentation is temporary (`scripts/call-survey-instrumentation.patch`,
applied in a scratch worktree); the patched tree is not committed.
`scripts/dead-bindings.py` lists the bindings no route reaches from its dumps. No repo test enters a list-1 binding by address
(only the generated boot data embeds the addresses).

`static`: `const` = the address (or its named constant, as seen from that
file) passed toward a host call (`call_at`/`call_direct`/`call_in_place`/
`call_or_trivial`/`call(`/`enter(`/`call_*` helper/`LEAVES`), except
`with_frame` labels, `use` lines, const definitions and `trivial(`;
`vtable` = an exe vtable slot holds it (`(exe)` = a slot the section-1 runs
never called, inside the table's called range); `ngp` = reached from
NGP.dll (`TRAMPOLINES`/`EMIT_WRAPPERS` in `ngp/address.rs`, or the binding
is an NGP address); `table` = a function pointer the game data holds at run
time (`damage_tables.rs`); `entry` = the boot or a runner path enters it
(`runner/playback.rs`, `crates/rbr-standalone`). `none` = none of these in
the sources.

## A. Per-binding table

| subsystem | address | name | static | entered | runs |
| --- | --- | --- | --- | --- | --- |
| car_body | 0x004ae0d0 | CSigCarDamageSpeech emit | none | 1 | 1 |
| car_body | 0x004e4d10 | E34Quat::ToQuat | const | 758148 | 22 |
| car_body | 0x004e5270 | CCar::S184 | vtable | 1 | 1 |
| car_body | 0x004e58e0 | CCar::Vf24x | vtable | 750914 | 22 |
| car_body | 0x004e58f0 | CCar::Clear480 | const | 0 | 0 |
| car_body | 0x004e5c60 | CCar::Vf5cx | vtable | 750914 | 22 |
| car_body | 0x004e5ee0 | CCar::Vf158x | vtable | 1 | 1 |
| car_body | 0x004e6000 | CCar::Collide6000 | const | 8741 | 4 |
| car_body | 0x004e6100 | CCar::Vf128x | vtable | 2268 | 12 |
| car_body | 0x004e6600 | CCar::Fwd6DB0 | none | 0 | 0 |
| car_body | 0x004e6610 | CCar::Fwd6DD0 | none | 0 | 0 |
| car_body | 0x004e6620 | CCar::Fwd43C0 | none | 0 | 0 |
| car_body | 0x004e6650 | CCar::Fwd18E20 | const | 0 | 0 |
| car_body | 0x004e6660 | CCar::AddADC | const | 0 | 0 |
| car_body | 0x004e66a0 | CCar::SetA1C | const | 0 | 0 |
| car_body | 0x004e6730 | CCar::GetA48 | const | 0 | 0 |
| car_body | 0x004e6770 | CCar::Get15F8 | const | 0 | 0 |
| car_body | 0x004e68e0 | CCar::ToWorld | const | 84765 | 5 |
| car_body | 0x004e6950 | CCar::WorldCompose | const | 5857 | 1 |
| car_body | 0x004e69c0 | CCar::BodyToWorldPair | none | 416 | 22 |
| car_body | 0x004e6a30 | CCar::BodyCompose | const | 758668 | 22 |
| car_body | 0x004e6dd0 | CCar::Vf98x | vtable | 362 | 1 |
| car_body | 0x004e72d0 | CCar::RefreshEdge | vtable | 750914 | 22 |
| car_body | 0x004e7910 | CCar::Test7910 | const | 1 | 1 |
| car_body | 0x004e7f90 | CCar::Vf54x | vtable | 187752 | 22 |
| car_body | 0x004e7fb0 | CCar::Vf40x | vtable | 753430 | 22 |
| car_body | 0x004e8130 | CCar::Xform8130 | const | 758149 | 22 |
| car_body | 0x004e85b0 | CSigCarStateAnimatedReplay emit | const | 0 | 0 |
| car_body | 0x004e8770 | CSigRetireCar emit | ngp | 0 | 0 |
| car_body | 0x004e8830 | CSigRespawn::Emit | const+ngp | 1 | 1 |
| car_body | 0x004e88f0 | CSigCarStandStill emit | ngp | 1224 | 8 |
| car_body | 0x004e89b0 | CSigOutsideAssistance emit | const | 1 | 1 |
| car_body | 0x004e8a70 | CSigCarProblem emit | ngp | 0 | 0 |
| car_body | 0x004e8b30 | CSigCarPosition emit | const | 750914 | 22 |
| car_body | 0x004e8bf0 | CSigMrRCarState emit | const | 750914 | 22 |
| car_body | 0x004e8cb0 | CMultiSignal1<CSigMrRCarInit>::Emit | const | 26 | 22 |
| car_body | 0x004e8fa0 | E34_RetireA | const | 0 | 0 |
| car_body | 0x004e9020 | CCar::Vf64x | vtable | 750914 | 22 |
| car_body | 0x004e91f0 | CCar::UpdateSeed | const+entry | 717703 | 22 |
| car_body | 0x004e9660 | CCar::Vf180 | vtable | 1 | 1 |
| car_body | 0x004e9930 | CCar::StepEngine | vtable | 750914 | 22 |
| car_body | 0x004ea300 | CCar::Vf6cx | vtable | 750914 | 22 |
| car_body | 0x004ea720 | CCar::UpdateA720 | entry | 26 | 22 |
| car_body | 0x004ea980 | CCar::AppendA980 | const | 0 | 0 |
| car_body | 0x004eaf10 | CCar::VfD8x | vtable | 121522 | 22 |
| car_body | 0x004eb6a0 | CCarBody::CState::Vf44x | vtable | 1504344 | 22 |
| car_body | 0x004eb820 | CCarBody::Vf9Cx | vtable | 0 | 0 |
| car_body | 0x004eb960 | CCarBody::Vf40x | vtable | 1504344 | 22 |
| car_body | 0x004ec140 | CCarDamageHandler::ImpactScale | vtable | 8741 | 4 |
| car_body | 0x004ef1d0 | CSigCarDamage emit | ngp | 2196 | 22 |
| car_body | 0x004ef290 | CSigEngineFire emit | ngp | 0 | 0 |
| car_body | 0x004ef350 | CMultiSignal1<CSigCarDamageHandlerInit>::Emit | none | 26 | 22 |
| car_body | 0x004ef5f0 | E36DamageOps::RingStore | table | 6939 | 8 |
| car_body | 0x004ef720 | E36DamageOps::AddFunctor | const | 338 | 22 |
| car_body | 0x004ef910 | E36DamageOps::InitTables | none | 26 | 22 |
| car_body | 0x004f1000 | E36DamageOps::Slot4 | vtable | 26 | 22 |
| car_body | 0x004f12a0 | E36DamageOps::Slot1 | vtable | 11111 | 12 |
| car_body | 0x004f1e00 | CCarLightSystem::Attach | const | 26 | 22 |
| car_body | 0x004f1e40 | CCarLightSystem::Set1e40 | const | 0 | 0 |
| car_body | 0x004f1ed0 | CCarLightSystem::Set1ed0 | const | 0 | 0 |
| car_body | 0x004f3d20 | NTweak::CFloat3::LoadBinary | const | 0 | 0 |
| collision | 0x0043c5b0 | E01Vec4::CopyFrom | const | 6990 | 22 |
| collision | 0x0043c630 | E01VecSetA::Cross | const | 0 | 0 |
| collision | 0x0043c6a0 | E01Vec4::Normalize | const | 807 | 2 |
| collision | 0x00465d80 | E09Vec4::Clear | const | 26 | 22 |
| collision | 0x00473b30 | CFloat3::Length | const | 0 | 0 |
| collision | 0x00473cd0 | CFloat3::Scale | const | 758098 | 22 |
| collision | 0x0047d160 | CLink<CConnection<VCRegistrationZone>>::Unlink | const | 4660798 | 22 |
| collision | 0x004e0080 | CBodyLink::NotifyFiltered | const | 5430716 | 22 |
| collision | 0x004e03b0 | CCellGrid::LookupTwin | const | 56 | 18 |
| collision | 0x004e0840 | CColGrid::SampleA | const | 807 | 2 |
| collision | 0x004e0950 | CColGrid::SampleB | const | 55392 | 11 |
| collision | 0x004e0ae0 | E33Vec4::MinMaxA | const | 1384660 | 22 |
| collision | 0x004e1120 | CBody::Vf40 | none | 1504344 | 22 |
| collision | 0x004e1200 | CBody::Vf11C | vtable | 692330 | 22 |
| collision | 0x004e1230 | CBody::VfCC | vtable | 0 | 0 |
| collision | 0x004e1eb0 | CBody::VfD0 | vtable | 989244 | 22 |
| collision | 0x004e2850 | CBody::VfDC | vtable | 738141 | 22 |
| collision | 0x004e2e90 | CBody::VfF4 | vtable | 565836 | 18 |
| collision | 0x004e2f50 | CBody::VfE8 | vtable | 565836 | 18 |
| collision | 0x004e3070 | CBody::VfD8 | vtable | 632044 | 22 |
| collision | 0x004e33e0 | CBody::CState::Unk44 | none | 0 | 0 |
| collision | 0x004e3970 | CBrakeWall::VfF0 | vtable | 2219390 | 22 |
| collision | 0x004e3a10 | CBrakeWall::VfE8 | vtable | 2219390 | 22 |
| collision | 0x004e42f0 | E34WallVf::VfCC | vtable | 692330 | 22 |
| collision | 0x004e4490 | CMultiSignal1<CSigCarBrakeWallPenetration const &>::Emit | ngp | 85201 | 6 |
| collision | 0x004e4960 | CBrakeWallManager::RaycastEntry | const | 750914 | 22 |
| collision | 0x004f3950 | E36Collect | const | 750914 | 22 |
| collision | 0x004f40f0 | E37EvOps::PlaneDiff | const | 70557 | 12 |
| collision | 0x004f4390 | E37EvOps::Query4390 | const | 7420 | 12 |
| collision | 0x004f4dc0 | E37EvOps::Emit4DC0 | const | 3710 | 12 |
| collision | 0x004f4f10 | E36AllocEvent | const | 64921 | 12 |
| collision | 0x004f50e0 | CCollisionEvent::InitFull | const | 64921 | 12 |
| collision | 0x004f6550 | E38RaySeeds | const | 4557 | 7 |
| collision | 0x004f65b0 | E37GridOps::AddEdge | const | 130 | 22 |
| collision | 0x004f6610 | E37GridOps::M6610 | const | 5985211 | 22 |
| collision | 0x004f6740 | E38RayClear | const | 0 | 0 |
| collision | 0x004f7090 | CColGrid::SyncGrid | const | 16834720 | 22 |
| collision | 0x004f8280 | E37GridOps::EdgeEdge | const | 156620 | 14 |
| collision | 0x004faeb0 | CBodyLink::MoveToCell (ours) | const | 1 | 1 |
| collision | 0x004fb070 | CCollisionMeshOpen::CopyBounds | const | 9339 | 2 |
| collision | 0x004fb0b0 | CCollisionMeshOpen::IsActive | const | 0 | 0 |
| collision | 0x004fb7f0 | E38_004FB7F0 | const | 93921 | 22 |
| collision | 0x004fb890 | E38_004FB890 | const | 21654 | 12 |
| collision | 0x004fbc20 | E38_004FBC20 | const | 110197 | 22 |
| collision | 0x004fbca0 | E38_004FBCA0 | const | 93921 | 22 |
| collision | 0x004fbd30 | E38Ops::M_BD30 | const | 57572 | 12 |
| collision | 0x004fc0b0 | CCollisionSolver::Vf08 | const+vtable | 281763 | 22 |
| collision | 0x004fc1a0 | E38Ops::M_C1A0 | const | 70557 | 12 |
| collision | 0x004fc500 | E38_004FC500 | const | 93921 | 22 |
| collision | 0x004fc590 | E38_004FC590X | const | 16276 | 12 |
| collision | 0x004fc9a0 | CCollisionSolver::Vf04 | const+vtable | 71950 | 12 |
| collision | 0x004fca20 | E38_004FCA20 | const | 20967 | 12 |
| collision | 0x004fd760 | M_D760X | const | 2670114 | 19 |
| collision | 0x004fe810 | CCollisionSystem::Vf00 | vtable | 2299441 | 22 |
| collision | 0x004febc0 | E38Ops::M_EBC0 | const | 87145 | 17 |
| collision | 0x004ff070 | E39_SegTest70 | const | 692330 | 22 |
| collision | 0x004ff170 | E39_SegTest170 | none | 0 | 0 |
| engine_driveline | 0x00473c90 | E11_VecLerp | const | 807 | 2 |
| engine_driveline | 0x00501fa0 | E39_MgrB_Word8 | const | 0 | 0 |
| engine_driveline | 0x00501fb0 | E39_MgrB_Entry | const | 0 | 0 |
| engine_driveline | 0x00502060 | E39_MgrB_FieldAt | const | 0 | 0 |
| engine_driveline | 0x00502c00 | E39_ClearLanes | const | 0 | 0 |
| engine_driveline | 0x00503ab0 | E39_Link3AB0 | const | 26 | 22 |
| engine_driveline | 0x00504510 | CDrive::Set4510 | const | 718516 | 22 |
| engine_driveline | 0x00504520 | CDrive::Get4520 | const | 0 | 0 |
| engine_driveline | 0x00504540 | CDrive::Get4540 | const | 0 | 0 |
| engine_driveline | 0x00504570 | CDrive::Set4570 | const | 0 | 0 |
| engine_driveline | 0x00504820 | CDrive::Set4820 | const | 0 | 0 |
| engine_driveline | 0x00504840 | CDrive::Test4840 | const | 5357 | 19 |
| engine_driveline | 0x00506f20 | CSigMrRCarGearChange emit | const | 457 | 21 |
| engine_driveline | 0x00508770 | CDrive::M8770 | const | 26 | 22 |
| engine_driveline | 0x00509bc0 | CDrive::M9BC0 | ngp | 641118 | 19 |
| engine_driveline | 0x0050d300 | E41Plain::NopD300 | const | 26 | 22 |
| engine_driveline | 0x0050d310 | CEngine::Set48 | const | 26 | 22 |
| engine_driveline | 0x0050d340 | CEngine::SetState4 | const | 0 | 0 |
| engine_driveline | 0x0050e9a0 | CEngine::SimE9A0 | const | 0 | 0 |
| engine_driveline | 0x0050eb90 | CEngine::SetScratch08 | const | 0 | 0 |
| engine_driveline | 0x0050ecf0 | CEngine::SimECF0 | const | 5357 | 19 |
| engine_driveline | 0x0050ef50 | E41EngineNoiseSignal::Emit | ngp | 750914 | 22 |
| engine_driveline | 0x005180d0 | E43EngineSim::Sim80D0 | none | 0 | 0 |
| engine_driveline | 0x00518cf0 | E43EngineSim::Sim8CF0 | none | 0 | 0 |
| entities | 0x00519530 | CEntityFrame::Vf04 | vtable | 0 | 0 |
| entities | 0x00519560 | CEntityFrame::Vf08 | vtable | 0 | 0 |
| entities | 0x00519590 | CEntityFrame::Vf0C | vtable | 0 | 0 |
| entities | 0x005195c0 | CEntityFrame::Vf10 | vtable | 0 | 0 |
| entities | 0x005195f0 | CEntityFrame::Vf14 | vtable | 0 | 0 |
| entities | 0x005196d0 | CEntityOldFrame::Vf04 | none | 0 | 0 |
| entities | 0x00519720 | CEntityOldFrame::Vf08 | none | 0 | 0 |
| entities | 0x00519770 | CEntityOldFrame::Vf0C | none | 0 | 0 |
| entities | 0x005197c0 | CEntityOldFrame::Vf10 | none | 0 | 0 |
| entities | 0x00519970 | CEntity::VfE8 | const+vtable | 90672 | 2 |
| entities | 0x00519ae0 | CEntity::E43VfD4 | vtable | 753566 | 22 |
| entities | 0x00519b90 | CEntity::EmptyHook (ours) | const+vtable | 1783209 | 22 |
| entities | 0x00519c00 | E43PairWalk::MFc00 | const+vtable | 0 | 0 |
| entities | 0x00519c10 | E43PairWalk::MFc10 | const+vtable | 0 | 0 |
| entities | 0x00519db0 | CEntity::Vf120 | vtable | 990829 | 22 |
| entities | 0x00519e20 | CEntity::E43Vf140 | const+vtable | 62153 | 12 |
| entities | 0x00519e90 | CEntity::VfCC | const | 9342 | 2 |
| entities | 0x00519ea0 | CEntity::VfD0 | const+vtable | 4557 | 7 |
| entities | 0x00519eb0 | CEntity::VfF0 | const+vtable | 56802 | 7 |
| entities | 0x00519f80 | CEntity::E43_ExclF80 | const | 0 | 0 |
| entities | 0x0051a060 | CEntity::E43_ExclA060 | const | 1 | 1 |
| entities | 0x0051a120 | CPlainUnaryFunction::Vf04x | none | 0 | 0 |
| entities | 0x0051a1f0 | CEntity::E43_Walk1F0 | none | 0 | 0 |
| entities | 0x0051a250 | CEntity::E43Vf58 | vtable | 1783128 | 22 |
| entities | 0x0051a290 | CEntity::E43Vf5C | vtable | 750914 | 22 |
| entities | 0x0051a2c0 | CEntity::E43Vf64 | vtable | 750914 | 22 |
| entities | 0x0051a330 | CEntity::E43Vf6C | vtable | 750914 | 22 |
| entities | 0x0051a3a0 | CEntity::E43Vf20 | vtable | 750914 | 22 |
| entities | 0x0051a440 | CEntity::E43Vf48 | vtable | 192471 | 22 |
| entities | 0x0051a4b0 | CEntity::Vf40 | vtable | 0 | 0 |
| entities | 0x0051a700 | CEntity::E43Vf9C | vtable | 0 | 0 |
| entities | 0x0051a710 | CEntity::E43VfA0 | vtable | 0 | 0 |
| entities | 0x0051a740 | CEntity::E43VfAC | const+vtable | 0 | 0 |
| entities | 0x0051a750 | CEntity::E43VfB0 | vtable | 0 | 0 |
| entities | 0x0051a9d0 | E43PairWalk::W9D0 | none | 0 | 0 |
| entities | 0x0051aa20 | E43PairWalk::WA20 | none | 0 | 0 |
| entities | 0x0051aa70 | E43PairWalk::WA70 | none | 0 | 0 |
| entities | 0x0051aac0 | E43PairWalk::WAC0 | none | 0 | 0 |
| entities | 0x0051ab10 | E43PairWalk::MAB10 | const | 0 | 0 |
| entities | 0x0051ab20 | E43PairWalk::MAB20 | const | 0 | 0 |
| entities | 0x0051ab30 | E43PairWalk::MAB30 | const | 0 | 0 |
| entities | 0x0051ab40 | E43PairWalk::MAB40 | const | 0 | 0 |
| entities | 0x0051ab70 | E33Mat34::CombineTwin | const | 0 | 0 |
| entities | 0x0051ab90 | E33Mat34::Combine | const | 0 | 0 |
| entities | 0x0051afe0 | E43PairWalk::WFE0 | none | 0 | 0 |
| entities | 0x0051b050 | E43PairWalk::WB050 | none | 0 | 0 |
| entities | 0x0051b0c0 | E43PairWalk::WB0C0 | none | 0 | 0 |
| entities | 0x0051b130 | E43PairWalk::WB130 | none | 0 | 0 |
| entities | 0x0051b1a0 | E43PairWalk::WB1A0 | none | 0 | 0 |
| entities | 0x0051b210 | E43PairWalk::WB210 | none | 0 | 0 |
| entities | 0x0051b280 | E43PairWalk::WB280 | none | 0 | 0 |
| entities | 0x0051b2d0 | E43PairWalk::WB2D0 | none | 0 | 0 |
| entities | 0x0051b320 | E43PairWalk::WB320 | none | 0 | 0 |
| entities | 0x0051b370 | E43PairWalk::WB370 | none | 0 | 0 |
| entities | 0x0051b3c0 | E43PairWalk::WB3C0 | none | 0 | 0 |
| entities | 0x0051b410 | E43PairWalk::WB410 | const | 0 | 0 |
| entities | 0x0051b460 | E43PairWalk::M51B460 (ours) | none | 0 | 0 |
| entities | 0x0051b4c0 | E33Mat34::M51B4C0 (ours) | const+ngp | 0 | 0 |
| entities | 0x0051b500 | E43PairWalk::M51B500 (ours) | none | 0 | 0 |
| entities | 0x0051b560 | E43PairWalk::MB560 | none | 0 | 0 |
| entities | 0x0051b600 | E33Mat34::ComposeB | none | 0 | 0 |
| entities | 0x0051b6c0 | E33Mat34::FetchX | none | 0 | 0 |
| entities | 0x0051b780 | E33Mat34::FetchY | none | 0 | 0 |
| entities | 0x0051bc70 | CGround::VfCC | const+vtable | 1384610 | 22 |
| entities | 0x0051bd30 | E33Mat34::CollideInit | const | 0 | 0 |
| entities | 0x0051c6f0 | CGround::VfE8 | vtable | 2299440 | 22 |
| entities | 0x0051c8c0 | E44Shell::M51C8C0 | const | 0 | 0 |
| entities | 0x0051da50 | CHingedRigidBody::Set650 | const | 104 | 22 |
| entities | 0x0051e4f0 | CHingedRigidBody::SimE4F0 | vtable | 108 | 3 |
| entities | 0x0051ead0 | CHingedRigidBody::SimEAD0 | vtable | 758044 | 22 |
| entities | 0x0051efe0 | CHingedRigidBody::SimEFE0 | none | 104 | 22 |
| entities | 0x0051f350 | CHingedRigidBody::SimF350 | vtable | 54 | 3 |
| entities | 0x0051f700 | CMultiSignal1<CSigMrRBodyState>::Emit (ours) | const | 4792639 | 22 |
| entities | 0x0051f950 | CHingedRigidBody::M51F950 (ours) | vtable | 758044 | 22 |
| entities | 0x0051fd00 | CHingedRigidBody::SimFD00 | const | 0 | 0 |
| entities | 0x00520240 | E44MatTable::M520240 (ours) | const | 13566 | 11 |
| entities | 0x00521a50 | CMountedRigidBody::Vf138 | vtable | 204 | 1 |
| entities | 0x00522100 | CMountedRigidBody::StepBig | const | 1 | 1 |
| entities | 0x00529e60 | CSolid::E43ClearAcc (ours) | const | 1 | 1 |
| entities | 0x006009b0 | CDummyObject::VfCC | vtable | 289142 | 9 |
| entities | 0x00600b20 | CDummyObject::Vf11C | const+vtable | 289160 | 9 |
| entities | 0x00600ff0 | E90Seg::E90Seg | const | 0 | 0 |
| entities | 0x00601030 | E90Seg::~E90Seg | const | 0 | 0 |
| game_log | 0x0043c8e0 | E01Log | const | 0 | 0 |
| graph | 0x00494cf0 | CGraph1D::Push | const | 0 | 0 |
| graph | 0x00495090 | CGraph2D::Push | const | 0 | 0 |
| ngp | 0x10015fc0 | NGP drive line sampler (SampleBig) | ngp | 750914 | 22 |
| ngp | 0x100456c0 | NGP starter (M6C90) | ngp | 0 | 0 |
| ngp | 0x100458c0 | NGP CDrive::M5FE0 | ngp | 0 | 0 |
| ngp | 0x10045b80 | NGP CDrive::M6260 | ngp | 0 | 0 |
| ngp | 0x10046880 | NGP E39_Hook4160 rewrite (curve term and heat) | ngp | 0 | 0 |
| ngp | 0x10047040 | NGP downforce | ngp | 0 | 0 |
| ngp | 0x10047300 | NGP CDrive::M93A0 | ngp | 0 | 0 |
| ngp | 0x100487f0 | NGP axle worker (drive types 4 and 5) | ngp | 0 | 0 |
| ngp | 0x10048d50 | NGP CDrive::M9BC0 wrapper (diffs) | ngp | 750914 | 22 |
| ngp | 0x1004b5a0 | NGP atmosphere | ngp | 0 | 0 |
| ngp | 0x1004b8e0 | NGP engine wrapper (Fwd18E20's jmp) | ngp | 0 | 0 |
| ngp | 0x1004d2f0 | NGP DamperStep1 | ngp | 0 | 0 |
| ngp | 0x1004d380 | NGP DamperStep2 | ngp | 0 | 0 |
| ngp | 0x1004d3c0 | NGP DamperStep1 (scratch factor) | ngp | 0 | 0 |
| ngp | 0x1004d410 | NGP tyre convection (RelaxStep's DamperStep1) | ngp | 0 | 0 |
| ngp | 0x1004df40 | NGP E44MatTable slot lookup | ngp | 0 | 0 |
| ngp | 0x10059f70 | NGP CSpringDamper::Step wrapper (bump stop) | ngp | 0 | 0 |
| ngp | 0x1005b4a0 | NGP ComputeOutputs wrapper | ngp | 0 | 0 |
| ngp | 0x1005b660 | NGP CScratch::Step wrapper | ngp | 0 | 0 |
| ngp | 0x1005e8a0 | NGP E51Wheel::M3D230 | ngp | 0 | 0 |
| ngp | 0x10060230 | NGP DamperSolve (pressure limit) | ngp | 0 | 0 |
| ntweak | 0x0052f090 | NTweak::CBase::CBase | const | 54 | 3 |
| ntweak | 0x0052f0c0 | NTweak::CBase::Parse | vtable | 0 | 0 |
| ntweak | 0x0052f450 | NTweak::CBase::SetDirty | const | 182 | 22 |
| ntweak | 0x0052f480 | NTweak::CBase::Unk44 | vtable | 0 | 0 |
| physics_core | 0x004e41a0 | E34Link10::UnlinkA | const | 1 | 1 |
| physics_core | 0x00519950 | CEntity::Vf00 | const+vtable | 2 | 1 |
| physics_core | 0x00519aa0 | CEntity::E43Vf158 | const+vtable | 1 | 1 |
| physics_core | 0x00521740 | CMountedRigidBody::Vf64 | const+vtable | 8604 | 1 |
| physics_core | 0x00521910 | E45Smalls::M1910 | const | 78 | 22 |
| physics_core | 0x00521920 | E45_M1920 | const | 0 | 0 |
| physics_core | 0x00521940 | E45_M1940 | const | 0 | 0 |
| physics_core | 0x00521980 | E45_M1980 | none | 78 | 22 |
| physics_core | 0x00521d90 | CMountedRigidBody::Vf6c | const+vtable | 8605 | 1 |
| physics_core | 0x005235b0 | CL2PenetrationDetector::Ctor | const | 692330 | 22 |
| physics_core | 0x005240c0 | E45_M40C0 | const | 21 | 18 |
| physics_core | 0x005242c0 | CL2GiganticPenetrationDetector::Vf04 | vtable | 2512952 | 22 |
| physics_core | 0x00524480 | CL2PenetrationDetector::Vf04 | vtable | 0 | 0 |
| physics_core | 0x005246a0 | E45_M46A0 | none | 0 | 0 |
| physics_core | 0x00525640 | CPhysics::Work5640 | const | 4691 | 11 |
| physics_core | 0x00525760 | CPhysics::Work5760 | const | 4691 | 11 |
| physics_core | 0x005257e0 | E46L2Detector::Vf04 | vtable | 692280 | 22 |
| physics_core | 0x00525a20 | E46L1PenDetector::Vf04 | vtable | 692330 | 22 |
| physics_core | 0x005263d0 | CPhysics::CState::RegWall | const | 1 | 1 |
| physics_core | 0x00526a70 | CPhysics::Work6a70 | const | 93921 | 22 |
| physics_core | 0x00526ad0 | CL1CollisionDetector::Vf04 | vtable | 692280 | 22 |
| physics_core | 0x00526cc0 | CPhysics::PenCheck | const | 93921 | 22 |
| physics_core | 0x00526d20 | CPhysics::CollideWork | const | 93921 | 22 |
| physics_core | 0x005273a0 | CPhysics::StepForward | const+vtable+entry | 718516 | 22 |
| physics_core | 0x00528690 | ProfExit | const | 93921 | 22 |
| physics_core | 0x00528880 | E46ProfChan::Enter | const | 93921 | 22 |
| physics_core | 0x00528c20 | E46Mat::Mul | const | 0 | 0 |
| physics_core | 0x00529240 | CSolid::E43Vf5C | vtable | 1032295 | 22 |
| physics_core | 0x00529250 | CSolid::E43Vf60 | vtable | 1783209 | 22 |
| rigid-body | 0x00483dd0 | E15Shell::M83DD0 | const | 1 | 1 |
| rigid-body | 0x004e4c70 | E34Quat::Norm | const | 1 | 1 |
| rigid-body | 0x0051e5c0 | E44_JmpA570 | vtable | 639 | 3 |
| rigid-body | 0x0051f580 | CMultiSignal1<CSigDetachFromParent>::Emit (ours) | const+ngp | 1 | 1 |
| rigid-body | 0x0051f7c0 | CMultiSignal1<CSigMrRBodyEvent>::Emit (ours) | const | 133 | 22 |
| rigid-body | 0x00521b20 | CMountedRigidBody::Vf128 | vtable | 102 | 1 |
| rigid-body | 0x00521b40 | CMountedRigidBody::M1B40 | vtable | 8432 | 1 |
| rigid-body | 0x00529100 | E46_RingAppend | const | 0 | 0 |
| rigid-body | 0x00529200 | CSolid::E43Vf20 | const+vtable | 4786865 | 22 |
| rigid-body | 0x00529340 | CSolid::E43Vf70 | vtable | 527898 | 12 |
| rigid-body | 0x00529640 | E46Impulse::Impulse640 | const | 84710 | 4 |
| rigid-body | 0x005297d0 | CSolid::E43Vf13C | const+vtable | 168874 | 12 |
| rigid-body | 0x00529a50 | E47SolidState::Vf17x | vtable | 1 | 1 |
| rigid-body | 0x00529c80 | CSolid::Step76 | const | 0 | 0 |
| rigid-body | 0x00529d30 | CSolid::Step77 | const | 0 | 0 |
| rigid-body | 0x00529dc0 | CSolid::E43Vf48 | vtable | 1237490 | 22 |
| rigid-body | 0x00529ea0 | CSolid::E43Vf74 | vtable | 256395 | 12 |
| rigid-body | 0x0052a0e0 | CSolid::E43Vf128 | const+vtable | 5857 | 12 |
| rigid-body | 0x0052a570 | CSolid::E43Vf140 | vtable | 500807 | 12 |
| rigid-body | 0x0052ac80 | CSolid::E43Vf9C | const+vtable | 0 | 0 |
| rigid-body | 0x0052ad10 | CSolid::E43VfA0 | const+vtable | 0 | 0 |
| rigid-body | 0x0052ad40 | CSolid::E43VfAC | const+vtable | 0 | 0 |
| rigid-body | 0x0052add0 | CSolid::E43VfB0 | const+vtable | 0 | 0 |
| rigid-body | 0x0052aec0 | CSolid::E43VfBC | const+vtable | 0 | 0 |
| rigid-body | 0x0052b110 | CSolid::E43VfA4 | const+vtable | 0 | 0 |
| rigid-body | 0x0052b1f0 | CSolid::E43VfA8 | const+vtable | 0 | 0 |
| rigid-body | 0x0052b2e0 | CSolid::E43VfB4 | const+vtable | 0 | 0 |
| rigid-body | 0x0052b380 | CSolid::E43VfB8 | const+vtable | 0 | 0 |
| rigid-body | 0x0052b6b0 | E47_Vf54Helper | vtable | 68621 | 9 |
| rigid-body | 0x0052b6d0 | E47_Vf16Helper | vtable | 1801240 | 22 |
| rigid-body | 0x0052b740 | CSolid::Vf24x | none | 0 | 0 |
| rigid-body | 0x0052b870 | CSolid::Vf85 | const+vtable | 1345 | 3 |
| rigid-body | 0x0052b8b0 | CSolid::NewDef | none | 0 | 0 |
| rigid-body | 0x0052b990 | CSolid::E43Vf138 | const+vtable | 11822 | 12 |
| rigid-body | 0x0052b9f0 | CSolid::BigA | const | 453708 | 12 |
| rigid-body | 0x0052be70 | CSolid::Emit | const+ngp | 8478 | 1 |
| rigid-body | 0x0052bf30 | CSolid::E43Vf90 | const+vtable | 83 | 22 |
| rigid-body | 0x0052c030 | CSolid::E43Vf158 | const+vtable | 1 | 1 |
| rigid-body | 0x0052c130 | CSolid::E43Vf94 | vtable | 47 | 7 |
| rigid-body | 0x0052c220 | CSolid::BigB | none | 0 | 0 |
| rigid-body | 0x0052c510 | CSolid::Vf81x | const | 271503 | 9 |
| rigid-body | 0x0052cb20 | CSolid::E43Vf64 | const+vtable | 4028821 | 22 |
| rigid-body | 0x0052cc30 | CSolid::E43Vf6C | const+vtable | 4028739 | 22 |
| rigid-body | 0x0052cfd0 | CSolid::VfDx | const | 10878 | 11 |
| rigid-body | 0x0052d110 | CSolid::VfEx | const | 11002 | 11 |
| rigid-body | 0x0052d280 | E47SolidState::ctor | const | 0 | 0 |
| spring_damper | 0x0052dbd0 | CSpringDamper::CopyStateToDef | const | 0 | 0 |
| spring_damper | 0x0052e010 | CSpringDamper::ResetOutputs | const | 0 | 0 |
| spring_damper | 0x0052e060 | CSpringDamper::UpdateAndReset | const | 104 | 22 |
| timekeeper | 0x004a0290 | CTimeKeeper::Diff | const | 6545 | 21 |
| timing | 0x0048cd90 | CMultiSignal1<CSigCarControl>::Emit | none | 0 | 0 |
| timing | 0x004a0320 | NRegulation::CTimeKeeper::Update | const | 750914 | 22 |
| timing | 0x004a0390 | CMultiSignal1<CSigCheckPointTime>::Emit | const | 34 | 21 |
| timing | 0x004a0540 | NRegulation::CTimeKeeper::Record | const | 750914 | 22 |
| tyre | 0x0052db10 | NTweak::CBase::GetName | const | 0 | 0 |
| tyre | 0x00532470 | CScratch::SetStateField | const | 0 | 0 |
| tyre | 0x005326b0 | TyreTail_Get10 | const | 0 | 0 |
| tyre | 0x005326c0 | TyreTail_Get14 | const | 0 | 0 |
| tyre | 0x00533490 | CScratch::SetState48 | const | 0 | 0 |
| tyre | 0x00534760 | CScratch::CopyDefFrom | const | 0 | 0 |
| tyre | 0x00534e70 | CScratch::BlendTable | const | 0 | 0 |
| tyre | 0x00534f80 | CMultiSignal1<CSigTyreNoise>::Emit | ngp | 0 | 0 |
| tyre | 0x00535890 | CScratch::EmitNoise | const | 0 | 0 |
| tyre | 0x005358c0 | CScratch::RelaxCount | none | 0 | 0 |
| vcu | 0x00506840 | CDrive::M6840 | const | 1 | 1 |
| vcu | 0x00536880 | NPhysics::LookupPairTable | const | 0 | 0 |
| vcu | 0x00536950 | E49Proxy::VcuTableBlend | const | 0 | 0 |
| vcu | 0x00536ee0 | CScratchSim::RevLimitCut | none | 0 | 0 |
| vcu | 0x00536fe0 | CVehicleControlUnit::E50_QuerySlip | none | 0 | 0 |
| vcu | 0x00537110 | CScratchSim::CheckSlip | const | 0 | 0 |
| vcu | 0x00537160 | CScratchSim::GearboxUpdate | none | 0 | 0 |
| vcu | 0x005375b0 | CScratchSim::LaunchClutch | none | 0 | 0 |
| vcu | 0x005376e0 | CScratchSim::LockMax | const | 0 | 0 |
| vcu | 0x00537a80 | CScratchSim::FlagDispatch | none | 0 | 0 |
| vcu | 0x00537b70 | CScratchSim::DiffLocks | none | 0 | 0 |
| vcu | 0x00537c90 | CScratchSim::CopyDef | const | 26 | 22 |
| vcu | 0x005380a0 | CScratchSim::StepBasic | none | 0 | 0 |
| wheel | 0x00539090 | CWheel::E43Vf20 | vtable | 3003656 | 22 |
| wheel | 0x00539a20 | CWheel::E43Vf58 | vtable | 3003656 | 22 |
| wheel | 0x00539a90 | CWheel::E43Vf5C | vtable | 3003656 | 22 |
| wheel | 0x00539eb0 | CWheel::E43Vf6C | const+vtable | 3003656 | 22 |
| wheel | 0x0053a860 | CWheel::UnkA860 | const | 104 | 22 |
| wheel | 0x0053b5b0 | E51Wheel::M3B5B0 | vtable | 12024792 | 22 |
| wheel | 0x0053b6e0 | E51Wheel::Ctor | const | 0 | 0 |
| wheel | 0x0053cf30 | E51Wheel::CopyCF30 | none | 104 | 22 |
| wheel | 0x0053d030 | E51Wheel::M3D030 | none | 104 | 22 |
| wheel | 0x0053d0d0 | CMultiSignal1<CSigTireParticles>::Emit | const+ngp | 2973189 | 22 |
| wheel | 0x0053d1c0 | E51Wheel::M3D1C0 | none | 0 | 0 |
| wheel | 0x0053dd30 | E51Wheel::M3DD30 | vtable | 3003656 | 22 |
| wheel | 0x0053f230 | CWheel::Vf28 | vtable | 0 | 0 |

## A1. Dead (static = none, entered = 0)

No textual route in the sources, no repo test enters them, and none of the
19 known vtables holds the address. A scan of the whole 1.02 exe for each
address as a data word (2026-12-09) splits the list: an address the exe
holds nowhere has no route left, an address in an exe table keeps its
binding (a slot read from the image can still reach it).

Deleted (the exe holds the address nowhere):

- `E39_SegTest170` (0x4ff170): the mesh ray goes direct
  (`wheel/step.rs`, `rbr_physics::collision::mesh::seg_test`).
- `CEntity::E43_Walk1F0` (0x51a1f0): detection `visit()` uses `walk_at`
  direct (`detection.rs`, `walks.rs`).
- `E43PairWalk::W*` (15: 0x51a9d0-0x51b3c0, not WB410): the pair walk runs
  its child walks itself (`PairWalk::walk`).
- `CPlainUnaryFunction::Vf04x` (0x51a120): the pre-order walk runs the
  functor itself (`apply_functor`, `walks.rs`). The exe holds it in the
  functor's vtable (0x73cbe8 + 4), which only that walk reads.
- `CSolid::Vf24x` (0x52b740): `CSolid+0x24` is `Ret`; the S24 slot only
  ever yields the car binding or `Ret`.
- `CSolid::BigB` (0x52c220): no caller; the force pass runs its own
  contact list step.

- `CCar::Fwd6DB0/Fwd6DD0/Fwd43C0` (0x4e6600/10/20): the wheel step runs them
  direct on the held drive (`wheel/step.rs`, `on_held_car`).
- `E43EngineSim::Sim80D0` (0x5180d0): the port resets the table entry
  direct (`engine_sim.rs`, `ran_direct`).
- `E43EngineSim::Sim8CF0` (0x518cf0): the exhaust path; the engine never
  dies on the runs and no source calls it.
- tyre `CScratch::RelaxCount` (0x5358c0): the wheel step runs it direct
  (`wheel/step.rs`, `tyre::thermal_in`).
- VCU `DiffLocks/FlagDispatch/GearboxUpdate/LaunchClutch/RevLimitCut/
  StepBasic/QuerySlip`: sub-steps of the old `CScratchSim::Step`; the car
  step runs the VCU port direct (`vcu.rs`, `ran_direct`).
- `E37GridOps::AddEdge` (0x4f65b0): the car's and the hinge's edge adds run
  the port (`car_calls.rs`, `hinge.rs`).

Kept (an exe table holds the address):

- `CBody::CState::Unk44` (0x4e33e0): the state's vtable slot 0x44 (file
  0x337c78), which the name walk's state pass reads (`walks.rs`).
- `CEntityOldFrame::Vf04/08/0C/10` (0x5196d0/20/70/c0): the old frame's
  vtable (file 0x33cb88), which the pair walk's hook call can read.
- `CSolid::NewDef` (0x52b8b0): file 0x3c7fd8.
- `E51Wheel::M3D1C0` (0x53d1c0): file 0x34286c.
- `E45_M46A0` (0x5246a0) has no binding any more.
- `CMultiSignal1<CSigCarControl>::Emit` (0x48cd90): the exe holds it nowhere, but it stays with the other emits
  until they become events (`runner/playback.rs` names its frame).

## A1b. Second measurement (2026-12-09, after the direct calls)

The entry counters again on the gate's drives (drive2/5 plain, with aids and
poisoned, drive1/2, ngp-pair1, the five autopilot playbacks) and the 17
school lessons: 158 bound addresses entered. A binding was deleted when no
run entered it, the 1.02 exe holds its address in no data word, and no
source in `crates/` names the address outside its bind row, a constant's
definition, the leaves table, a `use` line or a comment (emits left out,
they become events). 57 bindings:

`` (0x43c630), `` (0x473b30), `` (0x473c90), `` (0x473cd0), `` (0x47d160),
`` (0x483dd0), `` (0x4e0080), `` (0x4e4c70), `` (0x4e6660), `` (0x4e66a0),
`` (0x4e6730), `` (0x4e6770), `` (0x4f1e40), `` (0x4f1ed0), `` (0x4f3950),
`` (0x4f3d20), `` (0x4f4390), `(ours)` (0x4faeb0), `` (0x4fb7f0),
`` (0x4fbc20), `` (0x4fbca0), `` (0x4fc590), `` (0x4fca20), `` (0x4fd760),
`` (0x4febc0), `` (0x4ff070), `` (0x504520), `` (0x504540), `` (0x504570),
`` (0x504820), `` (0x50d340), `` (0x50e9a0), `` (0x50eb90), `` (0x51c8c0),
`` (0x521920), `` (0x521940), `` (0x525640), `` (0x525760), `` (0x5263d0),
`` (0x526a70), `` (0x526cc0), `` (0x526d20), `` (0x528690), `` (0x528880),
`` (0x52b9f0), `` (0x52d280), `` (0x52db10), `` (0x52dbd0), `` (0x532470),
`` (0x5326c0), `` (0x533490), `` (0x534760), `` (0x534e70), `` (0x536880),
`` (0x536950), `` (0x537110), `` (0x5376e0).

The tables above this section are the first measurement and list bindings
that no longer exist.

## A2. Unreached by the runs but with a static route (entered = 0)

- `CBody::VfCC` (0x4e1230): vtable `CCar/CCarBody/CSolid/Hinged/Mounted/
  CWheel+0xcc` (exe); only the `overlaps_box` fallback calls it when the
  direct path declines (`body_vf_cc_direct`, `physics_core/slots.rs`).
- `CCarBody::Vf9Cx` (0x4eb820): vtable `CCar+0x3f4`, `CCarBody+0x9c` (exe);
  the frame-hook call when the owner misses the direct set (`frame.rs`).
- `CEntity::E43Vf9C/VfA0/VfB0` (0x51a700/10/50): vtable `Wall/Ground/
  Dummy+0x9c/0xa0/0xb0` (exe); the frame-hook call when the owner misses the
  direct set (`frame.rs`).
- `CEntityFrame::Vf04/08/0C/10/14` (0x519530-0x5195f0): vtable slots
  `+0x4`-`+0x14` of every entity class (exe); the walk frame-slot fallback
  only calls them with `sp == 0` (`walks.rs`).
- `CEntity::Vf40` (0x51a4b0): vtable `Wall/Ground/Dummy+0x40` (exe); the
  name-walk slot-0x40 call (`walks.rs`), never taken on the runs.
- `CSolid::Vf24x` is list A1 (no table holds it); `CCar::Vf24x` (0x4e58e0)
  is vtable `CCar+0x24`, entered.
- `CWheel::Vf28` (0x53f230): vtable `CWheel+0x28` (exe); no reader in the
  sources, the wheel finish runs direct.
- `CL2PenetrationDetector::Vf04` (0x524480): vtable `CMounted+0xf98` (exe);
  the grid-notify visitor slot-1 call (`Notify::visit`, `collision/
  bodies.rs`), direct on the runs (`detector_vf04`).
- `NTweak::CBase::Parse/Unk44` (0x52f0c0/80): vtable slots incl.
  `E47SolidState+0x8` (exe); the load chain (`member_parse`/`after_parse`
  variable slots) the boot's `ntweak::plan` never enters.
- Matrices backout (6): `MB560/ComposeB/FetchX/FetchY/CopyBlocks x2`
  (0x51b560/0x51b600/0x51b6c0/0x51b780/0x51b460/0x51b500): `entities/
  matrices.rs::op` calls them in place (or at) when the value walk backs
  out; the runs never back out.
- The other 110: the route the table's `static` column gives (leaf never
  called, NGP wrapper never taken, boot/entry path not on the runs).

## A3. Static = none but entered (forwarded calls)

The address reaches the runner through a variable the sources forward, not
a literal passed to a call:

- `CSigCarDamageSpeech` emit (0x4ae0d0, 1): `DamageHit::emit` forwards it.
- `CCar::BodyToWorldPair` (0x4e69c0, 416): `Strut::transform` forwards the
  `BODY_TO_WORLD_PAIR` const (`wheel/step.rs`).
- `DamageHandlerInit` emit (0x4ef350, 26) and `InitTables` (0x4ef910, 26):
  the boot forwards them (`InitTables` emission, `car_body/damage_ops.rs`).
- `CBody::Vf40` (0x4e1120, 1504344): `helper_then_slot17` forwards the
  literal (`car_body/members.rs`).
- `CHingedRigidBody::SimEFE0` (0x51efe0, 104), `E45_M1980` (0x521980, 78),
  `E51Wheel::CopyCF30` (0x53cf30, 104), `E51Wheel::M3D030` (0x53d030, 104):
  the boot forwards them (`UpdateA720` chain).
- `M_D760X` (0x4fd760, 2673707), `M6610` (0x4f6610, 45057), `SyncGrid`
  (0x4f7090, 787031), `NotifyFiltered` (0x4e0080, 5511061): forwarded grid
  queries (`call_grid` with the `RAY_QUERY` const, `collide_init.rs`;
  detection/collision variable slots).

## B. Signals

The emits below are typed events now (`refactor/events`): no emit runs
by address, so there are no emit bindings, no `Watch::watch`/`WATCHED`
path, no `SignalCallees`/`EMIT_NAMES` machinery and no NGP emit-wrapper
rows; each signal's port call site stores a plain `events::Event` payload
through `Host::event` into the runner's `Watch` captures, which every
`Runner::take_*` drains unchanged (physics and gameplay output bit-exact:
the gate and the read check pass on the final state).

Per emit (address, name): emitting bindings, payload words, listeners seen
as `Invoke` targets. `signal`/`invoke` pairs observed: 0. No emit ever
called a listener's `Invoke` on the runs: the booted image holds no
connections on the emitted signals (the boot makes only the car's five
control links, `car_body/layout/construct.rs`: `(0x3d0/0x3f0/0x410,
0x738b1c, 0x4e91f0 UpdateSeed)`, `(0x430, 0x738b28, 0x4ea720)`,
`(0x450, 0x738b34, 0x4e9590)`), and the runs' listeners are host-side:
`runner/stand_in.rs` (Listener stand-ins, skipped in place) and
`runner/watch.rs` (Watch captures). Listener effects below come from the
stand-in/watch documentation and the notes; every listener is "not observed
in a run".

| emit | emitters (bindings) | payload words | listeners (module/binding or runner handling, file:line, effect) |
| --- | --- | --- | --- |
| 0x48cd90 CarControl | none (playback replaces it) | 8 (`CONTROL_BYTES`) | `CCar::UpdateSeed` 0x4e91f0 (physics, car control seed; connected at boot; playback calls it direct, `runner/playback.rs:39`) |
| 0x4a0390 CheckPointTime | timing `emit` 0x4a0390 (`timekeeper.rs:97`) | 5 (kind, time, index, fired) | none connected; race flow reads it via Watch (`watch.rs`) |
| 0x4e4490 BrakeWall | collision emit (`brake_wall.rs:20`) | 7 (WallHit record) | 0x476f10 school Checkpoint input (gameplay), via Listener stand-in (`stand_in.rs`, school lesson judging) |
| 0x4e8830 Respawn | car_body emit (`step.rs:427`) | 1 | 0x493c80 ghost (presentation, replay), Listener stand-in |
| 0x4e8b30 CarPosition | car_body emit (`step.rs:145`) | 18 (SolidGeneralState; words 2,3 unwritten) | 0x4996b0 replay PosFwd (presentation), Listener stand-in |
| 0x4e88f0 StandStill | car_body emit (`step.rs:145`) | 2 (state, timer) | 0x5735b0 menu mode map (presentation), Listener stand-in |
| 0x4e8bf0 MrRCarState | car_body emit (`step.rs:145`) | 18 (HingedBodySignal snapshot) | replay (presentation), not observed |
| 0x4e8770 RetireCar | never entered (retire path) | 1 | 0x5662c0 race flow (gameplay, replay flag + rally incident) + HUD/FFB via incident bus (presentation), Listener stand-ins |
| 0x4e89b0 OutsideAssistance | car_body emit (assists; entered 1) | 1 | 0x573900 HUD + 0x6157e0 replay assist (presentation), Listener stand-ins |
| 0x4e8a70 CarProblem | never entered | 1 | HUD message (presentation), not observed |
| 0x4ef1d0 CarDamage | damage emit (`damage_ops.rs`, entered 2196) | 16 (CarDamage ring record) | 0x491b10 FFB + 0x61f7a0 replay + 0x5e3e50 debris + 0x4b3120 damage sound + HedgeHog3D (all presentation), Listener stand-ins |
| 0x4ef290 EngineFire | never entered | 1 (float) | particles + `CCarSound` (presentation, `notes/sound.md`), not observed |
| 0x4ae0d0 DamageSpeech | `RingStore` table call (entered 1) | 1 (speech frame counter) | `CCarSound::OnSpeech` 0x4ab940 (presentation, co-driver), Listener stand-in |
| 0x4ef350 DamageHandlerInit | boot emit (entered 26) | 4 (`InitTables` args) | boot only, none |
| 0x4e8cb0 MrRCarInit | boot emit (entered 26) | unknown (spawn record) | boot only, none |
| 0x4e85b0 AnimatedReplay | never entered | 3 (SolidGeneralState) | replay (presentation), not observed |
| 0x506f20 GearChange | engine emit (`workers.rs:195`, entered 457) | 4 (gear words) | 0x61f4d0 replay (presentation), Listener stand-in |
| 0x50ef50 EngineNoise | engine emit (`engine_sim.rs`, entered 750914) | 12 (0x30 noise bytes) | 0x4b06a0 sound + 0x5dd400 particles + 0x5fe250 replay (presentation); wrapper 0x100ee000 takes it 750914 times |
| 0x51f700 MrRBodyState | hinge `StateEmit::invoke` (`hinge.rs:87`, entered 4792639) | 4 (owner + 3 residue; pose variants) | 0x61fc10 replay (presentation), Invoke target in-game |
| 0x51f580 Detach | hinge emit (`collide_init.rs`, entered 1) | 1 (detached pointer) | 0x1cdb0 LocoMotion + 0x16ed0 HedgeHog (presentation) |
| 0x51f7c0 BodyEvent | hinge emit (`hinge.rs:626`, entered 133) | 18 (event record) | 0x61fcf0 replay (presentation), Invoke target in-game |
| 0x52be70 Damping | `force_pass.rs:266` (entered 8478) | 16 (DampingEvent) | 0x5dd460 particles (presentation) |
| 0x534f80 TyreNoise | never entered (wrapper 0x100ee970 never taken) | 24 (scratch signal block) | tyre sound loops (presentation, `rbr-sound/src/tyre.rs`); the runs emit no noise by address (`emit_noise` never runs) |
| 0x535890 EmitNoise | never entered | same block | same as TyreNoise (emits with TyreNoise's name) |
| 0x53d0d0 TireParticles | wheel `emit` (`step.rs:586`, entered 2973189) | 44 (`TYRE_PARTICLES_BYTES`) | 0x4d6560 sound + particles + 0x5fe2b0 replay (presentation); wrapper 0x1005f8a0 takes it 2973189 times |
| 0x4e8330/0x4e84b0/0x4f2000/0x506e60/0x50ee90 unbound | NGP wrappers, never taken | unknown | none (cameras/replay/exhaust/gear-mesh listeners in-game only) |
| 0x51f640 unbound | NGP wrapper, never taken | unknown | none (global body state, in-game only) |
| 0x523010 IncarShake | NGP wrapper (`EMIT_NAMES`), never taken | unknown | none (passenger shake, in-game only) |
| 0x52de60 DamperSignal unbound | host sink `emit_damper` (never fires on the runs) | 5 (DamperSignal struct) | none (the live viewer drains them, `rbr-standalone/src/live/start.rs`) |
| 0x4e83f0 unbound (EMIT_WRAPPERS, no bound emitter) | never taken | unknown | none |

Wrapper traffic (NGP emit wrapper to exe emit, drives + sweep):
0x10045df0 to 0x509bc0: 641118; 0x1005f8a0 to 0x53d0d0: 2973189;
0x100ed470 to 0x4e4490: 85201; 0x100eda50 to 0x4e88f0: 1224;
0x100ee000 to 0x50ef50: 750914.

## B1. Emits with no listener in any run

All of them: no `signal`/`invoke` pair was observed in 22 runs. The booted
game holds no connections on the emitted signals; the runners' listeners
are host-side (Watch/Listener stand-ins).

## B2. Emits with presentation-only listeners

BrakeWall (school checkpoint ghost excluded: gameplay), Respawn,
CarPosition, StandStill, MrRCarState, RetireCar (race-flow excluded),
OutsideAssistance, CarProblem, CarDamage, EngineFire, DamageSpeech,
AnimatedReplay, GearChange, EngineNoise, MrRBodyState, Detach, BodyEvent,
Damping, TyreNoise/EmitNoise, TireParticles.

## B3. Emits with physics/gameplay listeners

- 0x48cd90 CarControl: physics (`CCar::UpdateSeed`; connected at boot, but
  the runs never invoke it: playback calls `UpdateSeed` direct).
- 0x4e4490 BrakeWall: gameplay (school Checkpoint input 0x476f10).
- 0x4e8770 RetireCar: gameplay (race flow 0x5662c0).
- 0x4a0390 CheckPointTime: gameplay (race flow via Watch; no connection).

## Undetermined

- `CMountedRigidBody+0xf98` holding `CL2PenetrationDetector::Vf04`: inside
  the table's called range but no reader in the sources; kept in A2.
- `CWheel::Vf28` at `CWheel+0x28`: same; kept in A2.
- The 9 unbound emits' in-game listeners (cameras, replay, menus): named
  from `stand_in.rs`/`ngp.md` where documented, else unknown.
- The season (0x5d6310/0x5d6450) and tweak menus also emit/parse; the runs
  below do not cover them.
