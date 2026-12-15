# Entity dispatch survey

Virtual-call facts for replacing the step's by-address dispatch with plain Rust dispatch on the
receiver kind. From a throwaway instrumented `rbr-step` (`Runner::call_at`, `call_direct` on its
plain-call hit, `call_in_place` on success): every by-address call counted as
`(caller, target, vtable, slot, via)` (`via`: 0 `call_at`/`call`, 1 `call_direct`, 2 `call_in_place`;
`vtable`/`slot` set only when `target` is found in the vtable at `[ecx]`, first/lowest slot on aliases).
Merged over the five full recorded drives (all physics PASS, instrumentation behaviour-neutral):
`rsf/ap-fwd-gravel/1` (19353 steps), `rsf/ap-awd-wet/1` (40392), `rsf/drive2/5` (84084),
`rsf/ap-rwd-gravel/1` (45485), `rsf/ap-fwd-fast/1` (40392).
Totals: 78940649 calls; 26664577 virtual, 52276072 static; 538 distinct tuples, 19 vtables,
108 caller bindings, 281 target addresses. `call_direct`'s plain path hit 6 times (all
`E45_M40C0` -> `CCellGrid::LookupTwin`); the rest went through `call_at` (38.2M) or `call_in_place` (40.7M).

Caveats. `trivial()` (`E43PairWalk::MFc00` 0x519c00, `MFc10` 0x519c10, `NTweak::CBase::Unk44` 0x52f480,
every `ret n` stand-in) resolves without a host call, so slots 0x30/0x34/0x24 and the `ret` constants never
appear here (section 2d lists them). An `Invoke`-trampoline call records the trampoline (static), not the
inner method. NGP image base is 0x791a0000 (file = image - base + 0x10000000). Vtable scans cover 2048
slots. One `caller=driver` row (9 calls, `CCar::UpdateA720` at boot) is boot, not step.
Class names come from the `*_VTABLE` constants in `rbr-physics`/`rbr-step` layout code; `?` = unknown.

## 1. Static table: vtables and their called slots

| vtable | class | slot | target | binding | Rust fn (file) |
| --- | --- | --- | --- | --- | --- |
| 0x00737e04 | E34WallVf | 0x00cc | 0x004e42f0 | E34WallVf::VfCC | collision/brake_wall.rs::wall_vf_cc |
| 0x00737e04 | E34WallVf | 0x00e8 | 0x004e3a10 | CBrakeWall::VfE8 | collision/brake_wall.rs::brake_wall_vf_e8 |
| 0x00737e04 | E34WallVf | 0x00f0 | 0x004e3970 | CBrakeWall::VfF0 | collision/brake_wall.rs::brake_wall_vf_f0 |
| 0x00737e04 | E34WallVf | 0x0110 | 0x004e3860 | CBrakeWall::Vf110 | collision/brake_wall.rs::brake_wall_is_active |
| 0x0073828c | CarSolidScr | 0x0004 | 0x004e5830 | stand-in Ret(0) | - |
| 0x00738b44 | CCar | 0x0000 | 0x00519950 | CEntity::Vf00 | physics_core/slots.rs::entity_vf00 |
| 0x00738b44 | CCar | 0x0020 | 0x004e72d0 | CCar::RefreshEdge | car_body/car_calls.rs::refresh_edge |
| 0x00738b44 | CCar | 0x0024 | 0x004e58e0 | CCar::Vf24x | car_body/members.rs::vf24x |
| 0x00738b44 | CCar | 0x0040 | 0x004e7fb0 | CCar::Vf40x | car_body/members.rs::car_vf40x |
| 0x00738b44 | CCar | 0x0048 | 0x00529dc0 | CSolid::E43Vf48 | rigid_body/window.rs::window_start |
| 0x00738b44 | CCar | 0x0054 | 0x004e7f90 | CCar::Vf54x | car_body/members.rs::reset_scratch_and_dispatch |
| 0x00738b44 | CCar | 0x0058 | 0x004e9930 | CCar::StepEngine | car_body/step.rs::step_controls |
| 0x00738b44 | CCar | 0x005c | 0x004e5c60 | CCar::Vf5cx | physics_core/slots.rs::dispatch_vf5c |
| 0x00738b44 | CCar | 0x0060 | 0x00529250 | CSolid::E43Vf60 | physics_core/slots.rs::accumulate_forces |
| 0x00738b44 | CCar | 0x0064 | 0x004e9020 | CCar::Vf64x | car_body/step.rs::apply_forces |
| 0x00738b44 | CCar | 0x006c | 0x004ea300 | CCar::Vf6cx | car_body/step.rs::step_car |
| 0x00738b44 | CCar | 0x0070 | 0x00529340 | CSolid::E43Vf70 | rigid_body/contact.rs::e43vf70 |
| 0x00738b44 | CCar | 0x0074 | 0x00529ea0 | CSolid::E43Vf74 | rigid_body/slots.rs::e43vf74 |
| 0x00738b44 | CCar | 0x0080 | 0x005293d0 | CSolid::E43Vf80 | physics_core/slots.rs::vf80 |
| 0x00738b44 | CCar | 0x008c | 0x005293e0 | CSolid::E43Vf8C | physics_core/slots.rs::vf8c |
| 0x00738b44 | CCar | 0x0090 | 0x0052bf30 | CSolid::E43Vf90 | rigid_body/window.rs::e43vf90 |
| 0x00738b44 | CCar | 0x0098 | 0x004e6dd0 | CCar::Vf98x | car_body/step.rs::run_countdown |
| 0x00738b44 | CCar | 0x00d0 | 0x004e1eb0 | CBody::VfD0 | collision/contacts.rs::body_vf_d0 |
| 0x00738b44 | CCar | 0x00d4 | 0x00519ae0 | CEntity::E43VfD4 | entities/entity_slots.rs::e43_vf_d4 |
| 0x00738b44 | CCar | 0x00d8 | 0x004eaf10 | CCar::VfD8x | car_body/members.rs::car_vf_d8x |
| 0x00738b44 | CCar | 0x00dc | 0x004e2850 | CBody::VfDC | collision/contacts.rs::body_vf_dc |
| 0x00738b44 | CCar | 0x00e8 | 0x004e2f50 | CBody::VfE8 | collision/contacts.rs::body_vf_e8 |
| 0x00738b44 | CCar | 0x00f4 | 0x004e2e90 | CBody::VfF4 | collision/contacts.rs::body_vf_f4 |
| 0x00738b44 | CCar | 0x010c | 0x004e11b0 | CBody::Vf10C | collision/bodies.rs::body_has_grid |
| 0x00738b44 | CCar | 0x0110 | 0x004e11c0 | CBody::Vf110 | collision/bodies.rs::body_grid_active |
| 0x00738b44 | CCar | 0x0114 | 0x004e11e0 | CBody::Vf114 | collision/bodies.rs::body_has_grid |
| 0x00738b44 | CCar | 0x0118 | 0x004e11f0 | CBody::Vf118 | collision/bodies.rs::body_grid |
| 0x00738b44 | CCar | 0x011c | 0x004e1200 | CBody::Vf11C | collision/bodies.rs::body_vf11c |
| 0x00738b44 | CCar | 0x0120 | 0x00519db0 | CEntity::Vf120 | entities/entity_slots.rs::vf120_run |
| 0x00738b44 | CCar | 0x0128 | 0x004e6100 | CCar::Vf128x | car_body/members.rs::vf128x |
| 0x00738b44 | CCar | 0x0138 | 0x0052b990 | CSolid::E43Vf138 | rigid_body/slots.rs::e43vf138 |
| 0x00738b44 | CCar | 0x013c | 0x005297d0 | CSolid::E43Vf13C | rigid_body/slots.rs::inverse_mass |
| 0x00738b44 | CCar | 0x0140 | 0x0052a570 | CSolid::E43Vf140 | rigid_body/force_pass.rs::response_run |
| 0x00738b44 | CCar | 0x0158 | 0x004e5ee0 | CCar::Vf158x | car_body/assist.rs::vf158x |
| 0x00738b44 | CCar | 0x0180 | 0x004e9660 | CCar::Vf180 | car_body/step.rs::respawn_car |
| 0x00738b44 | CCar | 0x0184 | 0x004e5270 | CCar::S184 | car_body/step.rs::s184 |
| 0x00738b44 | CCar | 0x03b8 | 0x00519b90 | CEntity::EmptyHook (ours) | entities/entity_slots.rs::empty_hook_run |
| 0x00738b44 | CCar | 0x04b0 | 0x00519aa0 | CEntity::E43Vf158 | physics_core/slots.rs::entity_vf158 |
| 0x00738e4c | CCarBody::CState | 0x0044 | 0x004eb6a0 | CCarBody::CState::Vf44x | car_body/members.rs::state_vf44x |
| 0x00738e9c | CCarBody | 0x0020 | 0x0051a3a0 | CEntity::E43Vf20 | entities/walks.rs::vf20 |
| 0x00738e9c | CCarBody | 0x0040 | 0x004eb960 | CCarBody::Vf40x | car_body/members.rs::body_vf40x |
| 0x00738e9c | CCarBody | 0x0048 | 0x0051a440 | CEntity::E43Vf48 | entities/walks.rs::vf48 |
| 0x00738e9c | CCarBody | 0x0058 | 0x0051a250 | CEntity::E43Vf58 | entities/walks.rs::vf58 |
| 0x00738e9c | CCarBody | 0x005c | 0x0051a290 | CEntity::E43Vf5C | entities/walks.rs::vf5c |
| 0x00738e9c | CCarBody | 0x0064 | 0x0051a2c0 | CEntity::E43Vf64 | entities/walks.rs::vf64 |
| 0x00738e9c | CCarBody | 0x006c | 0x0051a330 | CEntity::E43Vf6C | entities/walks.rs::integrate_run |
| 0x00738e9c | CCarBody | 0x0080 | 0x004eb7b0 | CCarBody::Vf80x | car_body/members.rs::body_vf80x |
| 0x00738e9c | CCarBody | 0x00d0 | 0x004e1eb0 | CBody::VfD0 | collision/contacts.rs::body_vf_d0 |
| 0x00738e9c | CCarBody | 0x00d4 | 0x00519ae0 | CEntity::E43VfD4 | entities/entity_slots.rs::e43_vf_d4 |
| 0x00738e9c | CCarBody | 0x00d8 | 0x004e3070 | CBody::VfD8 | collision/contacts.rs::body_vf_d8 |
| 0x00738e9c | CCarBody | 0x00dc | 0x004e2850 | CBody::VfDC | collision/contacts.rs::body_vf_dc |
| 0x00738e9c | CCarBody | 0x010c | 0x004e11b0 | CBody::Vf10C | collision/bodies.rs::body_has_grid |
| 0x00738e9c | CCarBody | 0x011c | 0x004e1200 | CBody::Vf11C | collision/bodies.rs::body_vf11c |
| 0x00738e9c | CCarBody | 0x0120 | 0x00519db0 | CEntity::Vf120 | entities/entity_slots.rs::vf120_run |
| 0x00739214 | E35DamageOps | 0x0004 | 0x004f12a0 | E36DamageOps::Slot1 | car_body/damage_ops.rs::damage_slot1 |
| 0x00739214 | E35DamageOps | 0x0008 | 0x004ec140 | CCarDamageHandler::ImpactScale | car_body/damage_ops.rs::damage_impact_scale |
| 0x00739214 | E35DamageOps | 0x0010 | 0x004f1000 | E36DamageOps::Slot4 | car_body/damage_ops.rs::damage_level_fractions |
| 0x00739978 | CCollisionSolver | 0x0004 | 0x004fc9a0 | CCollisionSolver::Vf04 | collision/solver.rs::solver_add_event |
| 0x00739978 | CCollisionSolver | 0x0008 | 0x004fc0b0 | CCollisionSolver::Vf08 | collision/solver.rs::drain_events |
| 0x007399f8 | CollSys | 0x0000 | 0x004fe810 | CCollisionSystem::Vf00 | collision/queries.rs::system_vf00 |
| 0x0073cf1c | CGround | 0x0080 | 0x00519a20 | CEntity::E43Vf80 | entities/entity_slots.rs::entity_vf80_run |
| 0x0073cf1c | CGround | 0x00cc | 0x0051bc70 | CGround::VfCC | entities/entity_slots.rs::ground_vf_cc |
| 0x0073cf1c | CGround | 0x00e8 | 0x0051c6f0 | CGround::VfE8 | entities/entity_slots.rs::ground_vf_e8 |
| 0x0073cf1c | CGround | 0x0110 | 0x0051bb70 | CGround::Vf110 | entities/entity_slots.rs::ground_present |
| 0x0073cf1c | CGround | 0x0114 | 0x0051bb80 | CGround::Vf114 | entities/entity_slots.rs::ground_present |
| 0x0073cf1c | CGround | 0x0118 | 0x00519ac0 | CEntity::Vf118 | entities/entity_slots.rs::vf118 |
| 0x0073cf1c | CGround | 0x0128 | 0x00519dd0 | stand-in Ret(0x20) | - |
| 0x0073cf1c | CGround | 0x0138 | 0x00519e10 | stand-in Ret(0x18) | - |
| 0x0073cf1c | CGround | 0x0140 | 0x00519e20 | CEntity::E43Vf140 | entities/entity_slots.rs::entity_vf140 |
| 0x0073d23c | CHingedRigidBody | 0x0020 | 0x00529200 | CSolid::E43Vf20 | rigid_body/slots.rs::vf20_jump |
| 0x0073d23c | CHingedRigidBody | 0x0040 | 0x0052b6d0 | E47_Vf16Helper | rigid_body/window.rs::vf16_helper |
| 0x0073d23c | CHingedRigidBody | 0x0048 | 0x00529dc0 | CSolid::E43Vf48 | rigid_body/window.rs::window_start |
| 0x0073d23c | CHingedRigidBody | 0x0058 | 0x0051a250 | CEntity::E43Vf58 | entities/walks.rs::vf58 |
| 0x0073d23c | CHingedRigidBody | 0x005c | 0x00529240 | CSolid::E43Vf5C | physics_core/slots.rs::dispatch_vf5c |
| 0x0073d23c | CHingedRigidBody | 0x0060 | 0x00529250 | CSolid::E43Vf60 | physics_core/slots.rs::accumulate_forces |
| 0x0073d23c | CHingedRigidBody | 0x0064 | 0x0051ead0 | CHingedRigidBody::SimEAD0 | entities/hinge.rs::sim_ead0_run |
| 0x0073d23c | CHingedRigidBody | 0x006c | 0x0051f950 | CHingedRigidBody::M51F950 (ours) | entities/hinge.rs::sim_f950_run |
| 0x0073d23c | CHingedRigidBody | 0x0080 | 0x005293d0 | CSolid::E43Vf80 | physics_core/slots.rs::vf80 |
| 0x0073d23c | CHingedRigidBody | 0x0090 | 0x0052bf30 | CSolid::E43Vf90 | rigid_body/window.rs::e43vf90 |
| 0x0073d23c | CHingedRigidBody | 0x00d0 | 0x004e1eb0 | CBody::VfD0 | collision/contacts.rs::body_vf_d0 |
| 0x0073d23c | CHingedRigidBody | 0x00d4 | 0x00519ae0 | CEntity::E43VfD4 | entities/entity_slots.rs::e43_vf_d4 |
| 0x0073d23c | CHingedRigidBody | 0x00d8 | 0x004e3070 | CBody::VfD8 | collision/contacts.rs::body_vf_d8 |
| 0x0073d23c | CHingedRigidBody | 0x00dc | 0x004e2850 | CBody::VfDC | collision/contacts.rs::body_vf_dc |
| 0x0073d23c | CHingedRigidBody | 0x00e8 | 0x004e2f50 | CBody::VfE8 | collision/contacts.rs::body_vf_e8 |
| 0x0073d23c | CHingedRigidBody | 0x00f4 | 0x004e2e90 | CBody::VfF4 | collision/contacts.rs::body_vf_f4 |
| 0x0073d23c | CHingedRigidBody | 0x010c | 0x004e11b0 | CBody::Vf10C | collision/bodies.rs::body_has_grid |
| 0x0073d23c | CHingedRigidBody | 0x0110 | 0x004e11c0 | CBody::Vf110 | collision/bodies.rs::body_grid_active |
| 0x0073d23c | CHingedRigidBody | 0x0114 | 0x004e11e0 | CBody::Vf114 | collision/bodies.rs::body_has_grid |
| 0x0073d23c | CHingedRigidBody | 0x0118 | 0x004e11f0 | CBody::Vf118 | collision/bodies.rs::body_grid |
| 0x0073d23c | CHingedRigidBody | 0x011c | 0x004e1200 | CBody::Vf11C | collision/bodies.rs::body_vf11c |
| 0x0073d23c | CHingedRigidBody | 0x0120 | 0x00519db0 | CEntity::Vf120 | entities/entity_slots.rs::vf120_run |
| 0x0073d23c | CHingedRigidBody | 0x0128 | 0x0051f350 | CHingedRigidBody::SimF350 | entities/hinge.rs::sim_f350_run |
| 0x0073d23c | CHingedRigidBody | 0x0138 | 0x0051e4f0 | CHingedRigidBody::SimE4F0 | entities/hinge.rs::sim_e4f0_run |
| 0x0073d23c | CHingedRigidBody | 0x013c | 0x005297d0 | CSolid::E43Vf13C | rigid_body/slots.rs::inverse_mass |
| 0x0073d23c | CHingedRigidBody | 0x0140 | 0x0051e5c0 | E44_JmpA570 | rigid_body/force_pass.rs::response_run |
| 0x0073e62c | CMountedRigidBody | 0x0020 | 0x00529200 | CSolid::E43Vf20 | rigid_body/slots.rs::vf20_jump |
| 0x0073e62c | CMountedRigidBody | 0x0040 | 0x0052b6d0 | E47_Vf16Helper | rigid_body/window.rs::vf16_helper |
| 0x0073e62c | CMountedRigidBody | 0x0048 | 0x00529dc0 | CSolid::E43Vf48 | rigid_body/window.rs::window_start |
| 0x0073e62c | CMountedRigidBody | 0x0054 | 0x0052b6b0 | E47_Vf54Helper | rigid_body/window.rs::scratch_reset_after_entity |
| 0x0073e62c | CMountedRigidBody | 0x0058 | 0x0051a250 | CEntity::E43Vf58 | entities/walks.rs::vf58 |
| 0x0073e62c | CMountedRigidBody | 0x005c | 0x00529240 | CSolid::E43Vf5C | physics_core/slots.rs::dispatch_vf5c |
| 0x0073e62c | CMountedRigidBody | 0x0060 | 0x00529250 | CSolid::E43Vf60 | physics_core/slots.rs::accumulate_forces |
| 0x0073e62c | CMountedRigidBody | 0x0064 | 0x00521740 | CMountedRigidBody::Vf64 | physics_core/mounted_body.rs::mounted_vf64 |
| 0x0073e62c | CMountedRigidBody | 0x006c | 0x00521d90 | CMountedRigidBody::Vf6c | physics_core/mounted_body.rs::mounted_vf6c |
| 0x0073e62c | CMountedRigidBody | 0x0070 | 0x00529340 | CSolid::E43Vf70 | rigid_body/contact.rs::e43vf70 |
| 0x0073e62c | CMountedRigidBody | 0x0074 | 0x00529ea0 | CSolid::E43Vf74 | rigid_body/slots.rs::e43vf74 |
| 0x0073e62c | CMountedRigidBody | 0x0080 | 0x005293d0 | CSolid::E43Vf80 | physics_core/slots.rs::vf80 |
| 0x0073e62c | CMountedRigidBody | 0x008c | 0x005293e0 | CSolid::E43Vf8C | physics_core/slots.rs::vf8c |
| 0x0073e62c | CMountedRigidBody | 0x0090 | 0x0052bf30 | CSolid::E43Vf90 | rigid_body/window.rs::e43vf90 |
| 0x0073e62c | CMountedRigidBody | 0x0094 | 0x0052c130 | CSolid::E43Vf94 | rigid_body/window.rs::e43vf94 |
| 0x0073e62c | CMountedRigidBody | 0x00d0 | 0x004e1eb0 | CBody::VfD0 | collision/contacts.rs::body_vf_d0 |
| 0x0073e62c | CMountedRigidBody | 0x00d4 | 0x00519ae0 | CEntity::E43VfD4 | entities/entity_slots.rs::e43_vf_d4 |
| 0x0073e62c | CMountedRigidBody | 0x00d8 | 0x004e3070 | CBody::VfD8 | collision/contacts.rs::body_vf_d8 |
| 0x0073e62c | CMountedRigidBody | 0x00dc | 0x004e2850 | CBody::VfDC | collision/contacts.rs::body_vf_dc |
| 0x0073e62c | CMountedRigidBody | 0x00e8 | 0x004e2f50 | CBody::VfE8 | collision/contacts.rs::body_vf_e8 |
| 0x0073e62c | CMountedRigidBody | 0x00f4 | 0x004e2e90 | CBody::VfF4 | collision/contacts.rs::body_vf_f4 |
| 0x0073e62c | CMountedRigidBody | 0x010c | 0x004e11b0 | CBody::Vf10C | collision/bodies.rs::body_has_grid |
| 0x0073e62c | CMountedRigidBody | 0x0110 | 0x004e11c0 | CBody::Vf110 | collision/bodies.rs::body_grid_active |
| 0x0073e62c | CMountedRigidBody | 0x0114 | 0x004e11e0 | CBody::Vf114 | collision/bodies.rs::body_has_grid |
| 0x0073e62c | CMountedRigidBody | 0x0118 | 0x004e11f0 | CBody::Vf118 | collision/bodies.rs::body_grid |
| 0x0073e62c | CMountedRigidBody | 0x011c | 0x004e1200 | CBody::Vf11C | collision/bodies.rs::body_vf11c |
| 0x0073e62c | CMountedRigidBody | 0x0120 | 0x00519db0 | CEntity::Vf120 | entities/entity_slots.rs::vf120_run |
| 0x0073e62c | CMountedRigidBody | 0x0128 | 0x00521b20 | CMountedRigidBody::Vf128 | rigid_body/force_pass.rs::mounted_vf128 |
| 0x0073e62c | CMountedRigidBody | 0x0138 | 0x00521a50 | CMountedRigidBody::Vf138 | entities/hinge.rs::sim_e4f0_run |
| 0x0073e62c | CMountedRigidBody | 0x013c | 0x005297d0 | CSolid::E43Vf13C | rigid_body/slots.rs::inverse_mass |
| 0x0073e62c | CMountedRigidBody | 0x0140 | 0x00521b40 | CMountedRigidBody::M1B40 | rigid_body/force_pass.rs::response_run |
| 0x0073e62c | CMountedRigidBody | 0x168c | 0x0052cb20 | CSolid::E43Vf64 | rigid_body/force_pass.rs::e43vf64 |
| 0x0073e62c | CMountedRigidBody | 0x1694 | 0x0052cc30 | CSolid::E43Vf6C | rigid_body/pose.rs::e43vf6c |
| 0x0073f5a8 | L2Det | 0x0004 | 0x005257e0 | E46L2Detector::Vf04 | physics_core/detection.rs::e46_l2_vf04 |
| 0x0073f5b4 | L1PenDet | 0x0004 | 0x00525a20 | E46L1PenDetector::Vf04 | physics_core/detection.rs::l1_pen_vf04 |
| 0x0073f5d0 | GiantDet | 0x0004 | 0x005242c0 | CL2GiganticPenetrationDetector::Vf04 | physics_core/detection.rs::giant_vf04 |
| 0x0073f7b0 | L1CollDet | 0x0004 | 0x00526ad0 | CL1CollisionDetector::Vf04 | physics_core/detection.rs::l1_collision_vf04 |
| 0x0073fc04 | E47SolidState | 0x0044 | 0x00529a50 | E47SolidState::Vf17x | rigid_body/window.rs::vf17x |
| 0x0073fc54 | CSolid | 0x0020 | 0x00529200 | CSolid::E43Vf20 | rigid_body/slots.rs::vf20_jump |
| 0x0073fc54 | CSolid | 0x0040 | 0x0052b6d0 | E47_Vf16Helper | rigid_body/window.rs::vf16_helper |
| 0x0073fc54 | CSolid | 0x0048 | 0x00529dc0 | CSolid::E43Vf48 | rigid_body/window.rs::window_start |
| 0x0073fc54 | CSolid | 0x0054 | 0x0052b6b0 | E47_Vf54Helper | rigid_body/window.rs::scratch_reset_after_entity |
| 0x0073fc54 | CSolid | 0x0058 | 0x0051a250 | CEntity::E43Vf58 | entities/walks.rs::vf58 |
| 0x0073fc54 | CSolid | 0x005c | 0x00529240 | CSolid::E43Vf5C | physics_core/slots.rs::dispatch_vf5c |
| 0x0073fc54 | CSolid | 0x0060 | 0x00529250 | CSolid::E43Vf60 | physics_core/slots.rs::accumulate_forces |
| 0x0073fc54 | CSolid | 0x0064 | 0x0052cb20 | CSolid::E43Vf64 | rigid_body/force_pass.rs::e43vf64 |
| 0x0073fc54 | CSolid | 0x006c | 0x0052cc30 | CSolid::E43Vf6C | rigid_body/pose.rs::e43vf6c |
| 0x0073fc54 | CSolid | 0x0070 | 0x00529340 | CSolid::E43Vf70 | rigid_body/contact.rs::e43vf70 |
| 0x0073fc54 | CSolid | 0x0074 | 0x00529ea0 | CSolid::E43Vf74 | rigid_body/slots.rs::e43vf74 |
| 0x0073fc54 | CSolid | 0x0080 | 0x005293d0 | CSolid::E43Vf80 | physics_core/slots.rs::vf80 |
| 0x0073fc54 | CSolid | 0x008c | 0x005293e0 | CSolid::E43Vf8C | physics_core/slots.rs::vf8c |
| 0x0073fc54 | CSolid | 0x0090 | 0x0052bf30 | CSolid::E43Vf90 | rigid_body/window.rs::e43vf90 |
| 0x0073fc54 | CSolid | 0x0094 | 0x0052c130 | CSolid::E43Vf94 | rigid_body/window.rs::e43vf94 |
| 0x0073fc54 | CSolid | 0x00d0 | 0x004e1eb0 | CBody::VfD0 | collision/contacts.rs::body_vf_d0 |
| 0x0073fc54 | CSolid | 0x00d4 | 0x00519ae0 | CEntity::E43VfD4 | entities/entity_slots.rs::e43_vf_d4 |
| 0x0073fc54 | CSolid | 0x00d8 | 0x004e3070 | CBody::VfD8 | collision/contacts.rs::body_vf_d8 |
| 0x0073fc54 | CSolid | 0x00dc | 0x004e2850 | CBody::VfDC | collision/contacts.rs::body_vf_dc |
| 0x0073fc54 | CSolid | 0x00e8 | 0x004e2f50 | CBody::VfE8 | collision/contacts.rs::body_vf_e8 |
| 0x0073fc54 | CSolid | 0x00f4 | 0x004e2e90 | CBody::VfF4 | collision/contacts.rs::body_vf_f4 |
| 0x0073fc54 | CSolid | 0x010c | 0x004e11b0 | CBody::Vf10C | collision/bodies.rs::body_has_grid |
| 0x0073fc54 | CSolid | 0x0110 | 0x004e11c0 | CBody::Vf110 | collision/bodies.rs::body_grid_active |
| 0x0073fc54 | CSolid | 0x0114 | 0x004e11e0 | CBody::Vf114 | collision/bodies.rs::body_has_grid |
| 0x0073fc54 | CSolid | 0x0118 | 0x004e11f0 | CBody::Vf118 | collision/bodies.rs::body_grid |
| 0x0073fc54 | CSolid | 0x011c | 0x004e1200 | CBody::Vf11C | collision/bodies.rs::body_vf11c |
| 0x0073fc54 | CSolid | 0x0120 | 0x00519db0 | CEntity::Vf120 | entities/entity_slots.rs::vf120_run |
| 0x0073fc54 | CSolid | 0x0128 | 0x0052a0e0 | CSolid::E43Vf128 | rigid_body/slots.rs::impulse_run |
| 0x0073fc54 | CSolid | 0x0138 | 0x0052b990 | CSolid::E43Vf138 | rigid_body/slots.rs::e43vf138 |
| 0x0073fc54 | CSolid | 0x013c | 0x005297d0 | CSolid::E43Vf13C | rigid_body/slots.rs::inverse_mass |
| 0x0073fc54 | CSolid | 0x0140 | 0x0052a570 | CSolid::E43Vf140 | rigid_body/force_pass.rs::response_run |
| 0x0074288c | CWheel | 0x0020 | 0x00539090 | CWheel::E43Vf20 | wheel/mod.rs::clear_and_forward |
| 0x0074288c | CWheel | 0x0040 | 0x0053b5b0 | E51Wheel::M3B5B0 | wheel/mod.rs::embedded_dispatch |
| 0x0074288c | CWheel | 0x0048 | 0x00529dc0 | CSolid::E43Vf48 | rigid_body/window.rs::window_start |
| 0x0074288c | CWheel | 0x0058 | 0x00539a20 | CWheel::E43Vf58 | wheel/mod.rs::hook |
| 0x0074288c | CWheel | 0x005c | 0x00539a90 | CWheel::E43Vf5C | wheel/mod.rs::forward_to_car_and_clear |
| 0x0074288c | CWheel | 0x0064 | 0x0052cb20 | CSolid::E43Vf64 | rigid_body/force_pass.rs::e43vf64 |
| 0x0074288c | CWheel | 0x006c | 0x00539eb0 | CWheel::E43Vf6C | wheel/mod.rs::forward_vf6c |
| 0x0074288c | CWheel | 0x00d0 | 0x004e1eb0 | CBody::VfD0 | collision/contacts.rs::body_vf_d0 |
| 0x0074288c | CWheel | 0x00d4 | 0x00519ae0 | CEntity::E43VfD4 | entities/entity_slots.rs::e43_vf_d4 |
| 0x0074288c | CWheel | 0x00d8 | 0x004e3070 | CBody::VfD8 | collision/contacts.rs::body_vf_d8 |
| 0x0074288c | CWheel | 0x00dc | 0x004e2850 | CBody::VfDC | collision/contacts.rs::body_vf_dc |
| 0x0074288c | CWheel | 0x010c | 0x004e11b0 | CBody::Vf10C | collision/bodies.rs::body_has_grid |
| 0x0074288c | CWheel | 0x011c | 0x004e1200 | CBody::Vf11C | collision/bodies.rs::body_vf11c |
| 0x0074288c | CWheel | 0x0120 | 0x00519db0 | CEntity::Vf120 | entities/entity_slots.rs::vf120_run |
| 0x0074288c | CWheel | 0x0180 | 0x0053dd30 | E51Wheel::M3DD30 | wheel/step.rs::wheel_step |
| 0x0074f64c | CDummyObject | 0x00cc | 0x006009b0 | CDummyObject::VfCC | entities/entity_slots.rs::dummy_vf_cc |
| 0x0074f64c | CDummyObject | 0x00d0 | 0x00519ea0 | CEntity::VfD0 | entities/entity_slots.rs::entity_vf_d0 |
| 0x0074f64c | CDummyObject | 0x00f0 | 0x00519eb0 | CEntity::VfF0 | entities/entity_slots.rs::entity_vf_f0 |
| 0x0074f64c | CDummyObject | 0x0110 | 0x00600c80 | CDummyObject::Vf110 | entities/entity_slots.rs::dummy_present |
| 0x0074f64c | CDummyObject | 0x0118 | 0x00519ac0 | CEntity::Vf118 | entities/entity_slots.rs::vf118 |
| 0x0074f64c | CDummyObject | 0x011c | 0x00600b20 | CDummyObject::Vf11C | entities/entity_slots.rs::dummy_vf11c |
| 0x0074f64c | CDummyObject | 0x0120 | 0x00519db0 | CEntity::Vf120 | entities/entity_slots.rs::vf120_run |

## 2a. Dynamic table: per slot, which classes receive it

| slot | class | target binding | calls |
| --- | --- | --- | --- |
| 0x0000 | CCar (0x00738b44) | 0x00519950 CEntity::Vf00 | 2 |
| 0x0000 | CollSys (0x007399f8) | 0x004fe810 CCollisionSystem::Vf00 | 617987 |
| 0x0004 | CarSolidScr (0x0073828c) | 0x004e5830 stand-in | 59238 |
| 0x0004 | E35DamageOps (0x00739214) | 0x004f12a0 E36DamageOps::Slot1 | 9074 |
| 0x0004 | CCollisionSolver (0x00739978) | 0x004fc9a0 CCollisionSolver::Vf04 | 5096 |
| 0x0004 | L2Det (0x0073f5a8) | 0x005257e0 E46L2Detector::Vf04 | 209006 |
| 0x0004 | L1PenDet (0x0073f5b4) | 0x00525a20 E46L1PenDetector::Vf04 | 209007 |
| 0x0004 | GiantDet (0x0073f5d0) | 0x005242c0 CL2GiganticPenetrationDetector::Vf04 | 775222 |
| 0x0004 | L1CollDet (0x0073f7b0) | 0x00526ad0 CL1CollisionDetector::Vf04 | 209006 |
| 0x0008 | E35DamageOps (0x00739214) | 0x004ec140 CCarDamageHandler::ImpactScale | 8741 |
| 0x0008 | CCollisionSolver (0x00739978) | 0x004fc0b0 CCollisionSolver::Vf08 | 88992 |
| 0x0010 | E35DamageOps (0x00739214) | 0x004f1000 E36DamageOps::Slot4 | 9 |
| 0x0020 | CCar (0x00738b44) | 0x004e72d0 CCar::RefreshEdge | 236914 |
| 0x0020 | CCarBody (0x00738e9c) | 0x0051a3a0 CEntity::E43Vf20 | 236914 |
| 0x0020 | CHingedRigidBody (0x0073d23c) | 0x00529200 CSolid::E43Vf20 | 244044 |
| 0x0020 | CMountedRigidBody (0x0073e62c) | 0x00529200 CSolid::E43Vf20 | 2748 |
| 0x0020 | CSolid (0x0073fc54) | 0x00529200 CSolid::E43Vf20 | 3531 |
| 0x0020 | CWheel (0x0074288c) | 0x00539090 CWheel::E43Vf20 | 947656 |
| 0x0024 | CCar (0x00738b44) | 0x004e58e0 CCar::Vf24x | 236914 |
| 0x0040 | CCar (0x00738b44) | 0x004e7fb0 CCar::Vf40x | 238362 |
| 0x0040 | CCarBody (0x00738e9c) | 0x004eb960 CCarBody::Vf40x | 475276 |
| 0x0040 | CHingedRigidBody (0x0073d23c) | 0x0052b6d0 E47_Vf16Helper | 245538 |
| 0x0040 | CMountedRigidBody (0x0073e62c) | 0x0052b6d0 E47_Vf16Helper | 2884 |
| 0x0040 | CSolid (0x0073fc54) | 0x0052b6d0 E47_Vf16Helper | 3662 |
| 0x0040 | CWheel (0x0074288c) | 0x0053b5b0 E51Wheel::M3B5B0 | 3796452 |
| 0x0044 | CCarBody::CState (0x00738e4c) | 0x004eb6a0 CCarBody::CState::Vf44x | 475276 |
| 0x0044 | E47SolidState (0x0073fc04) | 0x00529a50 E47SolidState::Vf17x | 1 |
| 0x0048 | CCar (0x00738b44) | 0x00529dc0 CSolid::E43Vf48 | 60039 |
| 0x0048 | CCarBody (0x00738e9c) | 0x0051a440 CEntity::E43Vf48 | 60039 |
| 0x0048 | CHingedRigidBody (0x0073d23c) | 0x00529dc0 CSolid::E43Vf48 | 61829 |
| 0x0048 | CMountedRigidBody (0x0073e62c) | 0x00529dc0 CSolid::E43Vf48 | 783 |
| 0x0048 | CSolid (0x0073fc54) | 0x00529dc0 CSolid::E43Vf48 | 970 |
| 0x0048 | CWheel (0x0074288c) | 0x00529dc0 CSolid::E43Vf48 | 240156 |
| 0x0054 | CCar (0x00738b44) | 0x004e7f90 CCar::Vf54x | 59238 |
| 0x0054 | CMountedRigidBody (0x0073e62c) | 0x0052b6b0 E47_Vf54Helper | 687 |
| 0x0054 | CSolid (0x0073fc54) | 0x0052b6b0 E47_Vf54Helper | 882 |
| 0x0058 | CCar (0x00738b44) | 0x004e9930 CCar::StepEngine | 236914 |
| 0x0058 | CCarBody (0x00738e9c) | 0x0051a250 CEntity::E43Vf58 | 236914 |
| 0x0058 | CHingedRigidBody (0x0073d23c) | 0x0051a250 CEntity::E43Vf58 | 244045 |
| 0x0058 | CMountedRigidBody (0x0073e62c) | 0x0051a250 CEntity::E43Vf58 | 2749 |
| 0x0058 | CSolid (0x0073fc54) | 0x0051a250 CEntity::E43Vf58 | 3530 |
| 0x0058 | CWheel (0x0074288c) | 0x00539a20 CWheel::E43Vf58 | 947656 |
| 0x005c | CCar (0x00738b44) | 0x004e5c60 CCar::Vf5cx | 236914 |
| 0x005c | CCarBody (0x00738e9c) | 0x0051a290 CEntity::E43Vf5C | 236914 |
| 0x005c | CHingedRigidBody (0x0073d23c) | 0x00529240 CSolid::E43Vf5C | 244044 |
| 0x005c | CMountedRigidBody (0x0073e62c) | 0x00529240 CSolid::E43Vf5C | 2748 |
| 0x005c | CSolid (0x0073fc54) | 0x00529240 CSolid::E43Vf5C | 3531 |
| 0x005c | CWheel (0x0074288c) | 0x00539a90 CWheel::E43Vf5C | 947656 |
| 0x0060 | CCar (0x00738b44) | 0x00529250 CSolid::E43Vf60 | 236914 |
| 0x0060 | CHingedRigidBody (0x0073d23c) | 0x00529250 CSolid::E43Vf60 | 244044 |
| 0x0060 | CMountedRigidBody (0x0073e62c) | 0x00529250 CSolid::E43Vf60 | 2748 |
| 0x0060 | CSolid (0x0073fc54) | 0x00529250 CSolid::E43Vf60 | 3531 |
| 0x0064 | CCar (0x00738b44) | 0x004e9020 CCar::Vf64x | 236914 |
| 0x0064 | CCarBody (0x00738e9c) | 0x0051a2c0 CEntity::E43Vf64 | 236914 |
| 0x0064 | CHingedRigidBody (0x0073d23c) | 0x0051ead0 CHingedRigidBody::SimEAD0 | 244044 |
| 0x0064 | CMountedRigidBody (0x0073e62c) | 0x00521740 CMountedRigidBody::Vf64 | 8604 |
| 0x0064 | CSolid (0x0073fc54) | 0x0052cb20 CSolid::E43Vf64 | 3531 |
| 0x0064 | CWheel (0x0074288c) | 0x0052cb20 CSolid::E43Vf64 | 947656 |
| 0x006c | CCar (0x00738b44) | 0x004ea300 CCar::Vf6cx | 236914 |
| 0x006c | CCarBody (0x00738e9c) | 0x0051a330 CEntity::E43Vf6C | 236914 |
| 0x006c | CHingedRigidBody (0x0073d23c) | 0x0051f950 CHingedRigidBody::M51F950 (ours) | 244044 |
| 0x006c | CMountedRigidBody (0x0073e62c) | 0x00521d90 CMountedRigidBody::Vf6c | 8605 |
| 0x006c | CSolid (0x0073fc54) | 0x0052cc30 CSolid::E43Vf6C | 3530 |
| 0x006c | CWheel (0x0074288c) | 0x00539eb0 CWheel::E43Vf6C | 947656 |
| 0x0070 | CCar (0x00738b44) | 0x00529340 CSolid::E43Vf70 | 16961 |
| 0x0070 | CMountedRigidBody (0x0073e62c) | 0x00529340 CSolid::E43Vf70 | 2511 |
| 0x0070 | CSolid (0x0073fc54) | 0x00529340 CSolid::E43Vf70 | 6861 |
| 0x0074 | CCar (0x00738b44) | 0x00529ea0 CSolid::E43Vf74 | 16961 |
| 0x0074 | CMountedRigidBody (0x0073e62c) | 0x00529ea0 CSolid::E43Vf74 | 2511 |
| 0x0074 | CSolid (0x0073fc54) | 0x00529ea0 CSolid::E43Vf74 | 3330 |
| 0x0080 | CCar (0x00738b44) | 0x005293d0 CSolid::E43Vf80 | 28813 |
| 0x0080 | CCarBody (0x00738e9c) | 0x004eb7b0 CCarBody::Vf80x | 1601447 |
| 0x0080 | CGround (0x0073cf1c) | 0x00519a20 CEntity::E43Vf80 | 308 |
| 0x0080 | CHingedRigidBody (0x0073d23c) | 0x005293d0 CSolid::E43Vf80 | 244591 |
| 0x0080 | CMountedRigidBody (0x0073e62c) | 0x005293d0 CSolid::E43Vf80 | 3938 |
| 0x0080 | CSolid (0x0073fc54) | 0x005293d0 CSolid::E43Vf80 | 13427 |
| 0x008c | CCar (0x00738b44) | 0x005293e0 CSolid::E43Vf8C | 1759 |
| 0x008c | CMountedRigidBody (0x0073e62c) | 0x005293e0 CSolid::E43Vf8C | 1 |
| 0x008c | CSolid (0x0073fc54) | 0x005293e0 CSolid::E43Vf8C | 1 |
| 0x0090 | CCar (0x00738b44) | 0x0052bf30 CSolid::E43Vf90 | 1 |
| 0x0090 | CHingedRigidBody (0x0073d23c) | 0x0052bf30 CSolid::E43Vf90 | 10 |
| 0x0090 | CMountedRigidBody (0x0073e62c) | 0x0052bf30 CSolid::E43Vf90 | 1 |
| 0x0090 | CSolid (0x0073fc54) | 0x0052bf30 CSolid::E43Vf90 | 1 |
| 0x0094 | CMountedRigidBody (0x0073e62c) | 0x0052c130 CSolid::E43Vf94 | 1 |
| 0x0094 | CSolid (0x0073fc54) | 0x0052c130 CSolid::E43Vf94 | 1 |
| 0x0098 | CCar (0x00738b44) | 0x004e6dd0 CCar::Vf98x | 362 |
| 0x00cc | E34WallVf (0x00737e04) | 0x004e42f0 E34WallVf::VfCC | 209007 |
| 0x00cc | CGround (0x0073cf1c) | 0x0051bc70 CGround::VfCC | 418013 |
| 0x00cc | CDummyObject (0x0074f64c) | 0x006009b0 CDummyObject::VfCC | 39479 |
| 0x00d0 | CCar (0x00738b44) | 0x004e1eb0 CBody::VfD0 | 72599 |
| 0x00d0 | CCarBody (0x00738e9c) | 0x004e1eb0 CBody::VfD0 | 35496 |
| 0x00d0 | CHingedRigidBody (0x0073d23c) | 0x004e1eb0 CBody::VfD0 | 61322 |
| 0x00d0 | CMountedRigidBody (0x0073e62c) | 0x004e1eb0 CBody::VfD0 | 3096 |
| 0x00d0 | CSolid (0x0073fc54) | 0x004e1eb0 CBody::VfD0 | 10916 |
| 0x00d0 | CWheel (0x0074288c) | 0x004e1eb0 CBody::VfD0 | 141984 |
| 0x00d0 | CDummyObject (0x0074f64c) | 0x00519ea0 CEntity::VfD0 | 602 |
| 0x00d4 | CCar (0x00738b44) | 0x00519ae0 CEntity::E43VfD4 | 42514 |
| 0x00d4 | CCarBody (0x00738e9c) | 0x00519ae0 CEntity::E43VfD4 | 29619 |
| 0x00d4 | CHingedRigidBody (0x0073d23c) | 0x00519ae0 CEntity::E43VfD4 | 30711 |
| 0x00d4 | CMountedRigidBody (0x0073e62c) | 0x00519ae0 CEntity::E43VfD4 | 2819 |
| 0x00d4 | CSolid (0x0073fc54) | 0x00519ae0 CEntity::E43VfD4 | 11179 |
| 0x00d4 | CWheel (0x0074288c) | 0x00519ae0 CEntity::E43VfD4 | 118476 |
| 0x00d8 | CCar (0x00738b44) | 0x004eaf10 CCar::VfD8x | 42514 |
| 0x00d8 | CCarBody (0x00738e9c) | 0x004e3070 CBody::VfD8 | 29619 |
| 0x00d8 | CHingedRigidBody (0x0073d23c) | 0x004e3070 CBody::VfD8 | 30711 |
| 0x00d8 | CMountedRigidBody (0x0073e62c) | 0x004e3070 CBody::VfD8 | 2819 |
| 0x00d8 | CSolid (0x0073fc54) | 0x004e3070 CBody::VfD8 | 11179 |
| 0x00d8 | CWheel (0x0074288c) | 0x004e3070 CBody::VfD8 | 118476 |
| 0x00dc | CCar (0x00738b44) | 0x004e2850 CBody::VfDC | 42356 |
| 0x00dc | CCarBody (0x00738e9c) | 0x004e2850 CBody::VfDC | 29619 |
| 0x00dc | CHingedRigidBody (0x0073d23c) | 0x004e2850 CBody::VfDC | 30689 |
| 0x00dc | CMountedRigidBody (0x0073e62c) | 0x004e2850 CBody::VfDC | 2769 |
| 0x00dc | CSolid (0x0073fc54) | 0x004e2850 CBody::VfDC | 11135 |
| 0x00dc | CWheel (0x0074288c) | 0x004e2850 CBody::VfDC | 118476 |
| 0x00e8 | E34WallVf (0x00737e04) | 0x004e3a10 CBrakeWall::VfE8 | 617994 |
| 0x00e8 | CCar (0x00738b44) | 0x004e2f50 CBody::VfE8 | 103456 |
| 0x00e8 | CGround (0x0073cf1c) | 0x0051c6f0 CGround::VfE8 | 617986 |
| 0x00e8 | CHingedRigidBody (0x0073d23c) | 0x004e2f50 CBody::VfE8 | 1664 |
| 0x00e8 | CMountedRigidBody (0x0073e62c) | 0x004e2f50 CBody::VfE8 | 34310 |
| 0x00e8 | CSolid (0x0073fc54) | 0x004e2f50 CBody::VfE8 | 148780 |
| 0x00f0 | E34WallVf (0x00737e04) | 0x004e3970 CBrakeWall::VfF0 | 617994 |
| 0x00f0 | CDummyObject (0x0074f64c) | 0x00519eb0 CEntity::VfF0 | 7810 |
| 0x00f4 | CCar (0x00738b44) | 0x004e2e90 CBody::VfF4 | 103456 |
| 0x00f4 | CHingedRigidBody (0x0073d23c) | 0x004e2e90 CBody::VfF4 | 1664 |
| 0x00f4 | CMountedRigidBody (0x0073e62c) | 0x004e2e90 CBody::VfF4 | 34310 |
| 0x00f4 | CSolid (0x0073fc54) | 0x004e2e90 CBody::VfF4 | 148780 |
| 0x010c | CCar (0x00738b44) | 0x004e11b0 CBody::Vf10C | 59238 |
| 0x010c | CCarBody (0x00738e9c) | 0x004e11b0 CBody::Vf10C | 59238 |
| 0x010c | CHingedRigidBody (0x0073d23c) | 0x004e11b0 CBody::Vf10C | 61018 |
| 0x010c | CMountedRigidBody (0x0073e62c) | 0x004e11b0 CBody::Vf10C | 686 |
| 0x010c | CSolid (0x0073fc54) | 0x004e11b0 CBody::Vf10C | 881 |
| 0x010c | CWheel (0x0074288c) | 0x004e11b0 CBody::Vf10C | 236952 |
| 0x0110 | E34WallVf (0x00737e04) | 0x004e3860 CBrakeWall::Vf110 | 299304 |
| 0x0110 | CCar (0x00738b44) | 0x004e11c0 CBody::Vf110 | 12135 |
| 0x0110 | CGround (0x0073cf1c) | 0x0051bb70 CGround::Vf110 | 418013 |
| 0x0110 | CHingedRigidBody (0x0073d23c) | 0x004e11c0 CBody::Vf110 | 191 |
| 0x0110 | CMountedRigidBody (0x0073e62c) | 0x004e11c0 CBody::Vf110 | 2454 |
| 0x0110 | CSolid (0x0073fc54) | 0x004e11c0 CBody::Vf110 | 10727 |
| 0x0110 | CDummyObject (0x0074f64c) | 0x00600c80 CDummyObject::Vf110 | 79564 |
| 0x0114 | CCar (0x00738b44) | 0x004e11e0 CBody::Vf114 | 12895 |
| 0x0114 | CGround (0x0073cf1c) | 0x0051bb80 CGround::Vf114 | 208876 |
| 0x0114 | CHingedRigidBody (0x0073d23c) | 0x004e11e0 CBody::Vf114 | 202 |
| 0x0114 | CMountedRigidBody (0x0073e62c) | 0x004e11e0 CBody::Vf114 | 2468 |
| 0x0114 | CSolid (0x0073fc54) | 0x004e11e0 CBody::Vf114 | 10603 |
| 0x0118 | CCar (0x00738b44) | 0x004e11f0 CBody::Vf118 | 84177 |
| 0x0118 | CGround (0x0073cf1c) | 0x00519ac0 CEntity::Vf118 | 208876 |
| 0x0118 | CHingedRigidBody (0x0073d23c) | 0x004e11f0 CBody::Vf118 | 18772 |
| 0x0118 | CMountedRigidBody (0x0073e62c) | 0x004e11f0 CBody::Vf118 | 7929 |
| 0x0118 | CSolid (0x0073fc54) | 0x004e11f0 CBody::Vf118 | 34201 |
| 0x0118 | CDummyObject (0x0074f64c) | 0x00519ac0 CEntity::Vf118 | 602 |
| 0x011c | CCar (0x00738b44) | 0x004e1200 CBody::Vf11C | 29619 |
| 0x011c | CCarBody (0x00738e9c) | 0x004e1200 CBody::Vf11C | 29619 |
| 0x011c | CHingedRigidBody (0x0073d23c) | 0x004e1200 CBody::Vf11C | 30509 |
| 0x011c | CMountedRigidBody (0x0073e62c) | 0x004e1200 CBody::Vf11C | 343 |
| 0x011c | CSolid (0x0073fc54) | 0x004e1200 CBody::Vf11C | 441 |
| 0x011c | CWheel (0x0074288c) | 0x004e1200 CBody::Vf11C | 118476 |
| 0x011c | CDummyObject (0x0074f64c) | 0x00600b20 CDummyObject::Vf11C | 39483 |
| 0x0120 | CCar (0x00738b44) | 0x00519db0 CEntity::Vf120 | 29619 |
| 0x0120 | CCarBody (0x00738e9c) | 0x00519db0 CEntity::Vf120 | 29619 |
| 0x0120 | CHingedRigidBody (0x0073d23c) | 0x00519db0 CEntity::Vf120 | 30509 |
| 0x0120 | CMountedRigidBody (0x0073e62c) | 0x00519db0 CEntity::Vf120 | 343 |
| 0x0120 | CSolid (0x0073fc54) | 0x00519db0 CEntity::Vf120 | 441 |
| 0x0120 | CWheel (0x0074288c) | 0x00519db0 CEntity::Vf120 | 118476 |
| 0x0120 | CDummyObject (0x0074f64c) | 0x00519db0 CEntity::Vf120 | 39483 |
| 0x0128 | CCar (0x00738b44) | 0x004e6100 CCar::Vf128x | 231 |
| 0x0128 | CGround (0x0073cf1c) | 0x00519dd0 stand-in | 75 |
| 0x0128 | CHingedRigidBody (0x0073d23c) | 0x0051f350 CHingedRigidBody::SimF350 | 49 |
| 0x0128 | CMountedRigidBody (0x0073e62c) | 0x00521b20 CMountedRigidBody::Vf128 | 102 |
| 0x0128 | CSolid (0x0073fc54) | 0x0052a0e0 CSolid::E43Vf128 | 131 |
| 0x0138 | CCar (0x00738b44) | 0x0052b990 CSolid::E43Vf138 | 560 |
| 0x0138 | CGround (0x0073cf1c) | 0x00519e10 stand-in | 150 |
| 0x0138 | CHingedRigidBody (0x0073d23c) | 0x0051e4f0 CHingedRigidBody::SimE4F0 | 98 |
| 0x0138 | CMountedRigidBody (0x0073e62c) | 0x00521a50 CMountedRigidBody::Vf138 | 204 |
| 0x0138 | CSolid (0x0073fc54) | 0x0052b990 CSolid::E43Vf138 | 262 |
| 0x013c | CCar (0x00738b44) | 0x005297d0 CSolid::E43Vf13C | 6038 |
| 0x013c | CHingedRigidBody (0x0073d23c) | 0x005297d0 CSolid::E43Vf13C | 213 |
| 0x013c | CMountedRigidBody (0x0073e62c) | 0x005297d0 CSolid::E43Vf13C | 2489 |
| 0x013c | CSolid (0x0073fc54) | 0x005297d0 CSolid::E43Vf13C | 5519 |
| 0x0140 | CCar (0x00738b44) | 0x0052a570 CSolid::E43Vf140 | 21193 |
| 0x0140 | CGround (0x0073cf1c) | 0x00519e20 CEntity::E43Vf140 | 3024 |
| 0x0140 | CHingedRigidBody (0x0073d23c) | 0x0051e5c0 E44_JmpA570 | 631 |
| 0x0140 | CMountedRigidBody (0x0073e62c) | 0x00521b40 CMountedRigidBody::M1B40 | 8432 |
| 0x0140 | CSolid (0x0073fc54) | 0x0052a570 CSolid::E43Vf140 | 9575 |
| 0x0158 | CCar (0x00738b44) | 0x004e5ee0 CCar::Vf158x | 1 |
| 0x0180 | CCar (0x00738b44) | 0x004e9660 CCar::Vf180 | 1 |
| 0x0180 | CWheel (0x0074288c) | 0x0053dd30 E51Wheel::M3DD30 | 947656 |
| 0x0184 | CCar (0x00738b44) | 0x004e5270 CCar::S184 | 1 |
| 0x03b8 | CCar (0x00738b44) | 0x00519b90 CEntity::EmptyHook (ours) | 236914 |
| 0x04b0 | CCar (0x00738b44) | 0x00519aa0 CEntity::E43Vf158 | 1 |
| 0x168c | CMountedRigidBody (0x0073e62c) | 0x0052cb20 CSolid::E43Vf64 | 2748 |
| 0x1694 | CMountedRigidBody (0x0073e62c) | 0x0052cc30 CSolid::E43Vf6C | 2749 |

## 2b. Dynamic table: per caller binding, the slots it calls and on which classes

`via` is `call_at/call: call_direct: call_in_place` counts. Slots are `offset[class:count, ...]`.

| caller | binding | Rust fn (file) | via | slots |
| --- | --- | --- | --- | --- |
| 0x0052cc30 CSolid::E43Vf6C [rigid-body] | rigid_body/pose.rs::e43vf6c | 961067:0:1895312 | 0x40[CCar:236914, CMountedRigidBody:2749, CSolid:3530, CWheel:947656]; 0x6c[CCarBody:236914, CHingedRigidBody:244044, CWheel:947656]; 0x80[CCarBody:236914]; 0x94[CMountedRigidBody:1, CSolid:1] |
| 0x004e5c60 CCar::Vf5cx [car_body] | physics_core/slots.rs::dispatch_vf5c | 954786:0:947656 | 0x5c[CCarBody:236914, CHingedRigidBody:244044, CWheel:947656]; 0x60[CCar:236914]; 0x80[CCarBody:236914] |
| 0x0052cb20 CSolid::E43Vf64 [rigid-body] | rigid_body/force_pass.rs::e43vf64 | 1719911:0:0 | 0x64[CCarBody:236914, CHingedRigidBody:244044, CWheel:947656]; 0x70[CCar:16961, CMountedRigidBody:2511, CSolid:3330]; 0x74[CCar:16961, CMountedRigidBody:2511, CSolid:3330]; 0x80[CCarBody:236914]; 0x140[CCar:8779] |
| 0x0052b6d0 E47_Vf16Helper [rigid-body] | rigid_body/window.rs::vf16_helper | 722216:0:953448 | 0x40[CCarBody:238362, CHingedRigidBody:245492, CWheel:953448]; 0x80[CCarBody:238362] |
| 0x004e9930 CCar::StepEngine [car_body] | car_body/step.rs::step_controls | 717873:0:947656 | 0x58[CCarBody:236914, CHingedRigidBody:244045, CWheel:947656]; 0x80[CCarBody:236914] |
| 0x00529200 CSolid::E43Vf20 [rigid-body] | rigid_body/slots.rs::vf20_jump | 717872:0:947656 | 0x20[CCarBody:236914, CHingedRigidBody:244044, CWheel:947656]; 0x80[CCarBody:236914] |
| 0x005273a0 CPhysics::StepForward [physics_core] | physics_core/step_forward.rs::step_forward_run | 1573384:0:0 | 0x8[CCollisionSolver:59328]; 0x20[CCar:236914, CMountedRigidBody:2748, CSolid:3531]; 0x24[CCar:236914]; 0x48[CCar:29628, CMountedRigidBody:343, CSolid:441]; 0x54[CCar:29619, CMountedRigidBody:343, CSolid:441]; 0x58[CCar:236914, CMountedRigidBody:2749, CSolid:3530]; 0x5c[CCar:236914, CMountedRigidBody:2748, CSolid:3531]; 0x64[CCar:236914, CMountedRigidBody:2748, CSolid:3531]; 0x6c[CCar:236914, CMountedRigidBody:2749, CSolid:3530]; 0x98[CCar:362] |
| 0x005242c0 CL2GiganticPenetrationDetector::Vf04 [physics_core] | physics_core/detection.rs::giant_vf04 | 1135332:0:0 | 0xcc[E34WallVf:209007, CGround:209007]; 0xd0[CCar:59238, CCarBody:35496, CHingedRigidBody:61018, CMountedRigidBody:686, CSolid:882, CWheel:141984]; 0x110[E34WallVf:209007, CGround:209007] |
| 0x004e1eb0 CBody::VfD0 [collision] | collision/contacts.rs::body_vf_d0 | 1093320:0:0 | 0x4[CCollisionSolver:4102]; 0x80[CCar:24192, CHingedRigidBody:392, CMountedRigidBody:2513, CSolid:10727]; 0xf0[E34WallVf:617994, CDummyObject:7810]; 0x110[E34WallVf:90297, CCar:12135, CHingedRigidBody:191, CMountedRigidBody:2454, CSolid:10727, CDummyObject:602]; 0x118[CCar:52643, CHingedRigidBody:18570, CMountedRigidBody:5416, CSolid:22946, CDummyObject:602]; 0x120[CCar:29619, CCarBody:29619, CHingedRigidBody:30509, CMountedRigidBody:343, CSolid:441, CWheel:118476] |
| 0x00525a20 E46L1PenDetector::Vf04 [physics_core] | physics_core/detection.rs::l1_pen_vf04 | 1043467:0:0 | 0x4[GiantDet:775222]; 0x80[CCarBody:59238]; 0x10c[CCar:29619, CCarBody:29619, CHingedRigidBody:30509, CMountedRigidBody:343, CSolid:441, CWheel:118476] |
| 0x0053b900 E51Wheel::M3B900 [wheel] | wheel/step.rs::refresh | 0:0:947692 | 0x40[CWheel:947692] |
| 0x00539090 CWheel::E43Vf20 [wheel] | wheel/mod.rs::clear_and_forward | 0:0:947656 | 0x40[CWheel:947656] |
| 0x00539a20 CWheel::E43Vf58 [wheel] | wheel/mod.rs::hook | 0:0:947656 | 0x180[CWheel:947656] |
| 0x00519ae0 CEntity::E43VfD4 [entities] | entities/entity_slots.rs::e43_vf_d4 | 705406:0:0 | 0xd8[CCar:42514, CCarBody:29619, CHingedRigidBody:30711, CMountedRigidBody:2819, CSolid:11179, CWheel:118476]; 0xdc[CCar:42356, CCarBody:29619, CHingedRigidBody:30689, CMountedRigidBody:2769, CSolid:11135, CWheel:118476]; 0x114[CCar:12895, CGround:208876, CHingedRigidBody:202, CMountedRigidBody:2468, CSolid:10603] |
| 0x005257e0 E46L2Detector::Vf04 [physics_core] | physics_core/detection.rs::e46_l2_vf04 | 627018:0:0 | 0xcc[CGround:209006]; 0xd4[CCar:29619, CCarBody:29619, CHingedRigidBody:30509, CMountedRigidBody:343, CSolid:440, CWheel:118476]; 0x110[CGround:209006] |
| 0x004e3970 CBrakeWall::VfF0 [collision] | collision/brake_wall.rs::brake_wall_vf_f0 | 617994:0:0 | 0xe8[E34WallVf:617994] |
| 0x0051c6f0 CGround::VfE8 [entities] | entities/entity_slots.rs::ground_vf_e8 | 617986:0:0 | 0x0[CollSys:617986] |
| 0x004eaf10 CCar::VfD8x [car_body] | car_body/members.rs::car_vf_d8x | 595354:0:0 | 0x4[CCollisionSolver:158]; 0xe8[CGround:414666, CMountedRigidBody:33838, CSolid:146692] |
| 0x004eb960 CCarBody::Vf40x [car_body] | car_body/members.rs::body_vf40x | 475276:0:0 | 0x44[CCarBody::CState:475276] |
| 0x00529dc0 CSolid::E43Vf48 [rigid-body] | rigid_body/window.rs::window_start | 422053:0:0 | 0x48[CCarBody:60039, CHingedRigidBody:61819, CWheel:240156]; 0x80[CCarBody:60039] |
| 0x00526ad0 CL1CollisionDetector::Vf04 [physics_core] | physics_core/detection.rs::l1_collision_vf04 | 418012:0:0 | 0x4[L2Det:209006]; 0x10c[CCar:29619, CCarBody:29619, CHingedRigidBody:30509, CMountedRigidBody:343, CSolid:440, CWheel:118476] |
| 0x004e3070 CBody::VfD8 [collision] | collision/contacts.rs::body_vf_d8 | 311140:0:0 | 0x4[CCollisionSolver:140]; 0xe8[CCar:103456, CGround:203320, CHingedRigidBody:1664, CMountedRigidBody:472, CSolid:2088] |
| 0x004e2f50 CBody::VfE8 [collision] | collision/contacts.rs::body_vf_e8 | 288210:0:0 | 0xf4[CCar:103456, CHingedRigidBody:1664, CMountedRigidBody:34310, CSolid:148780] |
| 0x004ea300 CCar::Vf6cx [car_body] | car_body/step.rs::step_car | 251660:0:0 | 0x6c[CMountedRigidBody:5856]; 0x80[CHingedRigidBody:244045]; 0x8c[CCar:1758]; 0x90[CHingedRigidBody:1] |
| 0x00529240 CSolid::E43Vf5C [physics_core] | physics_core/slots.rs::dispatch_vf5c | 250323:0:0 | 0x60[CHingedRigidBody:244044, CMountedRigidBody:2748, CSolid:3531] |
| 0x00519db0 CEntity::Vf120 [entities] | entities/entity_slots.rs::vf120_run | 248490:0:0 | 0x11c[CCar:29619, CCarBody:29619, CHingedRigidBody:30509, CMountedRigidBody:343, CSolid:441, CWheel:118476, CDummyObject:39483] |
| 0x00529250 CSolid::E43Vf60 [physics_core] | physics_core/slots.rs::accumulate_forces | 240445:0:0 | 0x70[CSolid:3531]; 0x3b8[CCar:236914] |
| 0x00526cc0 CPhysics::PenCheck [physics_core] | physics_core/detection.rs::penetration_check | 238626:0:0 | 0x4[L1PenDet:209007]; 0x80[CCarBody:29619] |
| 0x00526a70 CPhysics::Work6a70 [physics_core] | physics_core/detection.rs::run_collision_detectors | 238625:0:0 | 0x4[L1CollDet:209006]; 0x80[CCarBody:29619] |
| 0x004e2850 CBody::VfDC [collision] | collision/contacts.rs::body_vf_dc | 237132:0:0 | 0x4[CCollisionSolver:696]; 0x118[CCar:13590, CGround:208876, CHingedRigidBody:202, CMountedRigidBody:2513, CSolid:11255] |
| 0x0051a330 CEntity::E43Vf6C [entities] | entities/walks.rs::integrate_run | 236914:0:0 | 0x40[CCarBody:236914] |
| 0x004e0080 CBodyLink::NotifyFiltered [collision] | collision/bodies.rs::notify_filtered | 210947:0:0 | 0xcc[CDummyObject:39479]; 0xd0[CCar:13361, CHingedRigidBody:304, CMountedRigidBody:2410, CSolid:10034, CDummyObject:602]; 0xd4[CCar:12895, CHingedRigidBody:202, CMountedRigidBody:2476, CSolid:10739]; 0x110[CDummyObject:78962]; 0x120[CDummyObject:39483] |
| 0x00526d20 CPhysics::CollideWork [physics_core] | physics_core/detection.rs::collide_window | 91442:0:0 | 0x8[CCollisionSolver:29664]; 0x48[CCar:30409, CMountedRigidBody:438, CSolid:528]; 0x54[CCar:29619, CMountedRigidBody:343, CSolid:441] |
| 0x004e7f90 CCar::Vf54x [car_body] | car_body/members.rs::reset_scratch_and_dispatch | 59238:0:0 | 0x4[CarSolidScr:59238] |
| 0x0052b9f0 CSolid::BigA [rigid-body] | rigid_body/contact.rs::big_a | 32250:0:0 | 0x8[E35DamageOps:8741]; 0x140[CCar:8868, CHingedRigidBody:525, CMountedRigidBody:7240, CSolid:6876] |
| 0x004e6000 CCar::Collide6000 [car_body] | car_body/members.rs::collide6000 | 17482:0:0 | 0x118[CCar:17482] |
| 0x004fca20 E38_004FCA20 [collision] | collision/solver.rs::solve_due_events | 12145:0:0 | 0x80[CCar:2915, CHingedRigidBody:106, CMountedRigidBody:1192, CSolid:1018]; 0x8c[CSolid:1]; 0x90[CSolid:1]; 0x13c[CCar:2915, CHingedRigidBody:106, CMountedRigidBody:1192, CSolid:2699] |
| 0x004f40f0 E37EvOps::PlaneDiff [collision] | collision/solver.rs::plane_diff | 9936:0:0 | 0x140[CCar:2915, CGround:3024, CHingedRigidBody:106, CMountedRigidBody:1192, CSolid:2699] |
| 0x004ec140 CCarDamageHandler::ImpactScale [car_body] | car_body/damage_ops.rs::damage_impact_scale | 8741:0:0 | 0x4[E35DamageOps:8741] |
| 0x004fbc20 E38_004FBC20 [collision] | collision/solver.rs::refresh_events | 7149:0:0 | 0x13c[CCar:3024, CHingedRigidBody:107, CMountedRigidBody:1229, CSolid:2789] |
| 0x004e9020 CCar::Vf64x [car_body] | car_body/step.rs::apply_forces | 5856:0:0 | 0x64[CMountedRigidBody:5856] |
| 0x00521d90 CMountedRigidBody::Vf6c [physics_core] | physics_core/mounted_body.rs::mounted_vf6c | 2749:0:0 | 0x1694[CMountedRigidBody:2749] |
| 0x00521740 CMountedRigidBody::Vf64 [physics_core] | physics_core/mounted_body.rs::mounted_vf64 | 2748:0:0 | 0x168c[CMountedRigidBody:2748] |
| 0x00525640 CPhysics::Work5640 [physics_core] | physics_core/step_forward.rs::advance_contact_bodies | 1988:0:0 | 0x80[CCar:853, CGround:154, CHingedRigidBody:24, CMountedRigidBody:116, CSolid:841] |
| 0x00525760 CPhysics::Work5760 [physics_core] | physics_core/step_forward.rs::advance_contact_bodies_remainder | 1988:0:0 | 0x80[CCar:853, CGround:154, CHingedRigidBody:24, CMountedRigidBody:116, CSolid:841] |
| 0x004f4390 E37EvOps::Query4390 [collision] | collision/solver.rs::event_query_bodies | 1176:0:0 | 0x138[CCar:462, CGround:150, CHingedRigidBody:98, CMountedRigidBody:204, CSolid:262] |
| 0x0052cfd0 CSolid::VfDx [rigid-body] | rigid_body/window.rs::back_step | 917:0:0 | 0x40[CCar:749, CHingedRigidBody:24, CMountedRigidBody:73, CSolid:71] |
| 0x0052d110 CSolid::VfEx [rigid-body] | rigid_body/window.rs::advance_rest | 844:0:0 | 0x40[CCar:699, CHingedRigidBody:22, CMountedRigidBody:62, CSolid:61] |
| 0x0051e5c0 E44_JmpA570 [rigid-body] | rigid_body/force_pass.rs::response_run | 631:0:0 | 0x140[CCar:631] |
| 0x004f4dc0 E37EvOps::Emit4DC0 [collision] | collision/solver.rs::apply_event_impulse | 588:0:0 | 0x128[CCar:231, CGround:75, CHingedRigidBody:49, CMountedRigidBody:102, CSolid:131] |
| 0x004e6100 CCar::Vf128x [car_body] | car_body/members.rs::vf128x | 462:0:0 | 0x118[CCar:462] |
| 0x0052a0e0 CSolid::E43Vf128 [rigid-body] | rigid_body/slots.rs::impulse_run | 231:0:0 | 0x4[E35DamageOps:231] |
| 0x004fc590 E38_004FC590X [collision] | collision/solver.rs::correct_penetrations | 198:0:0 | 0x13c[CCar:99, CMountedRigidBody:68, CSolid:31] |
| 0x00521b20 CMountedRigidBody::Vf128 [rigid-body] | rigid_body/force_pass.rs::mounted_vf128 | 102:0:0 | 0x4[E35DamageOps:102] |
| 0x0051e4f0 CHingedRigidBody::SimE4F0 [entities] | entities/hinge.rs::sim_e4f0_run | 98:0:0 | 0x138[CCar:98] |
| 0x0052bf30 CSolid::E43Vf90 [rigid-body] | rigid_body/window.rs::e43vf90 | 13:0:0 | 0x48[CCar:1, CHingedRigidBody:10, CMountedRigidBody:1, CSolid:1] |
| 0x004ea720 CCar::UpdateA720 [car_body] | car_body/seed.rs::update_a720 | 9:0:0 | 0x10[E35DamageOps:9] |
| 0x0051efe0 CHingedRigidBody::SimEFE0 [entities] | entities/hinge.rs::sim_efe0_run | 9:0:0 | 0x90[CHingedRigidBody:9] |
| 0x00522100 CMountedRigidBody::StepBig [entities] | entities/hinge.rs::step_big_run | 3:0:0 | 0x48[CMountedRigidBody:1]; 0x54[CMountedRigidBody:1]; 0x90[CMountedRigidBody:1] |
| 0x004e6dd0 CCar::Vf98x [car_body] | car_body/step.rs::run_countdown | 3:0:0 | 0x0[CollSys:1]; 0x48[CCar:1]; 0x184[CCar:1] |
| 0x005263d0 CPhysics::CState::RegWall [physics_core] | physics_core/slots.rs::reg_wall | 2:0:0 | 0x80[CMountedRigidBody:1]; 0x8c[CMountedRigidBody:1] |
| 0x004e91f0 CCar::UpdateSeed [car_body] | car_body/seed.rs::update_seed | 2:0:0 | 0x8c[CCar:1]; 0x158[CCar:1] |
| 0x004e9660 CCar::Vf180 [car_body] | car_body/step.rs::respawn_car | 2:0:0 | 0x44[E47SolidState:1]; 0x90[CCar:1] |
| 0x0052c030 CSolid::E43Vf158 [rigid-body] | rigid_body/window.rs::e43vf158 | 2:0:0 | 0x0[CCar:1]; 0x4b0[CCar:1] |
| 0x004e5270 CCar::S184 [car_body] | car_body/step.rs::s184 | 1:0:0 | 0x180[CCar:1] |
| 0x004e5ee0 CCar::Vf158x [car_body] | car_body/assist.rs::vf158x | 1:0:0 | 0x0[CCar:1] |
| 0x00000000 driver | ? | 0:0:0 |  |
| 0x0048cd90 CMultiSignal1<CSigCarControl>::Emit [timing] | timekeeper.rs::<CONTROL_EMIT> | 0:0:0 |  |
| 0x004a0540 NRegulation::CTimeKeeper::Record [timing] | timekeeper.rs::record | 0:0:0 |  |
| 0x004e03b0 CCellGrid::LookupTwin [collision] | collision/bodies.rs::lookup_twin | 0:0:0 |  |
| 0x004e1120 CBody::Vf40 [collision] | collision/bodies.rs::body_vf40 | 0:0:0 |  |
| 0x004e58e0 CCar::Vf24x [car_body] | car_body/members.rs::vf24x | 0:0:0 |  |
| 0x004e6650 CCar::Fwd18E20 [car_body] | car_body/members.rs::fwd18e20 | 0:0:0 |  |
| 0x004e72d0 CCar::RefreshEdge [car_body] | car_body/car_calls.rs::refresh_edge | 0:0:0 |  |
| 0x004e7fb0 CCar::Vf40x [car_body] | car_body/members.rs::car_vf40x | 0:0:0 |  |
| 0x004e8130 CCar::Xform8130 [car_body] | car_body/car_calls.rs::compose_body_into_world | 0:0:0 |  |
| 0x004eb6a0 CCarBody::CState::Vf44x [car_body] | car_body/members.rs::state_vf44x | 0:0:0 |  |
| 0x004ef910 E36DamageOps::InitTables [car_body] | car_body/damage_ops.rs::damage_ops_init_tables | 0:0:0 |  |
| 0x004f1000 E36DamageOps::Slot4 [car_body] | car_body/damage_ops.rs::damage_level_fractions | 0:0:0 |  |
| 0x004f12a0 E36DamageOps::Slot1 [car_body] | car_body/damage_ops.rs::damage_slot1 | 0:0:0 |  |
| 0x004fc1a0 E38Ops::M_C1A0 [collision] | collision/solver.rs::solve_event | 0:0:0 |  |
| 0x004fe810 CCollisionSystem::Vf00 [collision] | collision/queries.rs::system_vf00 | 0:0:0 |  |
| 0x00509bc0 CDrive::M9BC0 [engine_driveline] | engine_driveline/workers.rs::wheel_worker | 0:0:0 |  |
| 0x0050a1e0 CDrive::Step1E0 [engine_driveline] | engine_driveline/workers.rs::step1e0 | 0:0:0 |  |
| 0x0050a4f0 CDriveLine::Thunk4F0 [engine_driveline] | engine_driveline/curves.rs::thunk_4f0 | 0:0:0 |  |
| 0x0051ead0 CHingedRigidBody::SimEAD0 [entities] | entities/hinge.rs::sim_ead0_run | 0:0:0 |  |
| 0x0051f950 CHingedRigidBody::M51F950 (ours) [entities] | entities/hinge.rs::sim_f950_run | 0:0:0 |  |
| 0x00521980 E45_M1980 [physics_core] | physics_core/mounted_body.rs::mounted_pose_update | 0:0:0 |  |
| 0x00523160 CPassenger::Step [physics_core] | physics_core/passenger_step.rs::step_run | 0:0:0 |  |
| 0x005240c0 E45_M40C0 [physics_core] | physics_core/slots.rs::m40c0 | 0:0:0 |  |
| 0x005246a0 E45_M46A0 [physics_core] | physics_core/slots.rs::m46a0 | 0:0:0 |  |
| 0x00525bd0 E46_Kernel5bd0 [physics_core] | physics_core/detection.rs::kernel_5bd0 | 0:0:0 |  |
| 0x00528880 E46ProfChan::Enter [physics_core] | physics_core/step_forward.rs::chan_enter | 0:0:0 |  |
| 0x00539900 CWheel::Unk9900 [wheel] | wheel/mod.rs::blend_tags | 0:0:0 |  |
| 0x00539eb0 CWheel::E43Vf6C [wheel] | wheel/mod.rs::forward_vf6c | 0:0:0 |  |
| 0x0053b5b0 E51Wheel::M3B5B0 [wheel] | wheel/mod.rs::embedded_dispatch | 0:0:0 |  |
| 0x0053cf30 E51Wheel::CopyCF30 [wheel] | wheel/mod.rs::copy_cf30 | 0:0:0 |  |
| 0x0053d030 E51Wheel::M3D030 [wheel] | wheel/step.rs::update_strut | 0:0:0 |  |
| 0x0053d520 E51Wheel::M3D520 [wheel] | wheel/step.rs::ground_probe | 0:0:0 |  |
| 0x0053dd30 E51Wheel::M3DD30 [wheel] | wheel/step.rs::wheel_step | 0:0:0 |  |
| 0x791e8d50 driver | ? | 0:0:0 |  |
| 0x0052c130 CSolid::E43Vf94 [rigid-body] | rigid_body/window.rs::e43vf94 | 0:0:0 |  |
| 0x0052c510 CSolid::Vf81x [rigid-body] | rigid_body/contact.rs::vf81x | 0:0:0 |  |
| 0x0051f350 CHingedRigidBody::SimF350 [entities] | entities/hinge.rs::sim_f350_run | 0:0:0 |  |
| 0x004e7910 CCar::Test7910 [car_body] | car_body/assist.rs::lane_test | 0:0:0 |  |
| 0x004f6610 E37GridOps::M6610 [collision] | collision/queries.rs::grid_ops_m6610 | 0:0:0 |  |
| 0x006009b0 CDummyObject::VfCC [entities] | entities/entity_slots.rs::dummy_vf_cc | 0:0:0 |  |
| 0x004ef5f0 E36DamageOps::RingStore [car_body] | car_body/damage_ops.rs::ring_store | 0:0:0 |  |

## 2c. Static targets: by-address calls not from a vtable

One row per (caller, target); `kind` is the target binding or the stand-in it runs as.

| caller binding | target | kind | calls |
| --- | --- | --- | --- |
| 0x0053b5b0 E51Wheel::M3B5B0 [wheel] | 0x004f7090 CColGrid::SyncGrid [collision] | 3796452 |
| 0x0053d520 E51Wheel::M3D520 [wheel] | 0x004fd760 M_D760X [collision] | 2842968 |
| 0x0053d520 E51Wheel::M3D520 [wheel] | 0x005246a0 E45_M46A0 [physics_core] | 2842968 |
| 0x0053d520 E51Wheel::M3D520 [wheel] | 0x0053d460 E51Wheel::M3D460 [wheel] | 2818079 |
| 0x004e1eb0 CBody::VfD0 [collision] | 0x004fd760 M_D760X [collision] | 1202053 |
| 0x0052cc30 CSolid::E43Vf6C [rigid-body] | 0x0051f700 CMultiSignal1<CSigMrRBodyState>::Emit (ours) [entities] | 1190849 |
| 0x00539090 CWheel::E43Vf20 [wheel] | 0x00529200 CSolid::E43Vf20 [rigid-body] | 947656 |
| 0x00539eb0 CWheel::E43Vf6C [wheel] | 0x0052cc30 CSolid::E43Vf6C [rigid-body] | 947656 |
| 0x0053d520 E51Wheel::M3D520 [wheel] | 0x004ff170 E39_SegTest170 [collision] | 947656 |
| 0x0053d520 E51Wheel::M3D520 [wheel] | 0x00525bd0 E46_Kernel5bd0 [physics_core] | 947656 |
| 0x0053d520 E51Wheel::M3D520 [wheel] | 0x005396e0 CWheel::Unk96e0 [wheel] | 947656 |
| 0x0053dd30 E51Wheel::M3DD30 [wheel] | 0x004e6950 CCar::WorldCompose [car_body] | 947656 |
| 0x0053dd30 E51Wheel::M3DD30 [wheel] | 0x00539180 CWheel::Blend4 [wheel] | 947656 |
| 0x0053dd30 E51Wheel::M3DD30 [wheel] | 0x0053ac50 E51Wheel::M3AC50 [wheel] | 947656 |
| 0x0053dd30 E51Wheel::M3DD30 [wheel] | 0x0053afb0 E51Wheel::M3AFB0 [wheel] | 947656 |
| 0x0053dd30 E51Wheel::M3DD30 [wheel] | 0x0053b900 E51Wheel::M3B900 [wheel] | 947656 |
| 0x0053dd30 E51Wheel::M3DD30 [wheel] | 0x0053d520 E51Wheel::M3D520 [wheel] | 947656 |
| 0x00539a20 CWheel::E43Vf58 [wheel] | 0x0047d160 CLink<CConnection<VCRegistrationZone>>::Unlink [collision] | 947647 |
| 0x0053d520 E51Wheel::M3D520 [wheel] | 0x004fad90 E38SegmentSweep [collision] | 939362 |
| 0x00539900 CWheel::Unk9900 [wheel] | 0x00534e70 CScratch::BlendTable [tyre] | 925780 |
| 0x00539900 CWheel::Unk9900 [wheel] | 0x005381f0 E50BlendOps::Blend [wheel] | 925780 |
| 0x0053d520 E51Wheel::M3D520 [wheel] | 0x00539900 CWheel::Unk9900 [wheel] | 925780 |
| 0x0053dd30 E51Wheel::M3DD30 [wheel] | 0x004e68e0 CCar::ToWorld [car_body] | 925780 |
| 0x0053dd30 E51Wheel::M3DD30 [wheel] | 0x005397a0 CWheel::Unk97a0 [wheel] | 925780 |
| 0x0053dd30 E51Wheel::M3DD30 [wheel] | 0x791ff8a0 NGP-tramp/emit->0x53d0d0 | 925780 |
| 0x005242c0 CL2GiganticPenetrationDetector::Vf04 [physics_core] | 0x004f6610 E37GridOps::M6610 [collision] | 836028 |
| 0x00525a20 E46L1PenDetector::Vf04 [physics_core] | 0x004e0080 CBodyLink::NotifyFiltered [collision] | 821371 |
| 0x00526ad0 CL1CollisionDetector::Vf04 [physics_core] | 0x004e0080 CBodyLink::NotifyFiltered [collision] | 821367 |
| 0x004e9020 CCar::Vf64x [car_body] | 0x00521920 E45_M1920 [physics_core] | 693937 |
| 0x004ea300 CCar::Vf6cx [car_body] | 0x00521920 E45_M1920 [physics_core] | 693937 |
| 0x004ea300 CCar::Vf6cx [car_body] | 0x00521940 E45_M1940 [physics_core] | 688081 |
| 0x0053d520 E51Wheel::M3D520 [wheel] | 0x004f3d20 NTweak::CFloat3::LoadBinary [car_body] | 501876 |
| 0x0052b6d0 E47_Vf16Helper [rigid-body] | 0x004f7090 CColGrid::SyncGrid [collision] | 490446 |
| 0x004e1120 CBody::Vf40 [collision] | 0x004f7090 CColGrid::SyncGrid [collision] | 475276 |
| 0x004eb6a0 CCarBody::CState::Vf44x [car_body] | 0x004f7090 CColGrid::SyncGrid [collision] | 475276 |
| 0x004eb960 CCarBody::Vf40x [car_body] | 0x004e1120 CBody::Vf40 [collision] | 475276 |
| 0x0053d520 E51Wheel::M3D520 [wheel] | 0x00539290 CWheel::Unk9290 [wheel] | 423904 |
| 0x005242c0 CL2GiganticPenetrationDetector::Vf04 [physics_core] | 0x004e0ae0 E33Vec4::MinMaxA [collision] | 418014 |
| 0x005257e0 E46L2Detector::Vf04 [physics_core] | 0x004f6610 E37GridOps::M6610 [collision] | 418012 |
| 0x00526ad0 CL1CollisionDetector::Vf04 [physics_core] | 0x004f6610 E37GridOps::M6610 [collision] | 418012 |
| 0x005273a0 CPhysics::StepForward [physics_core] | 0x0047d160 CLink<CConnection<VCRegistrationZone>>::Unlink [collision] | 259356 |
| 0x00529250 CSolid::E43Vf60 [physics_core] | 0x00519b90 CEntity::EmptyHook (ours) [entities] | 250323 |
| 0x004e8130 CCar::Xform8130 [car_body] | 0x004e6a30 CCar::BodyCompose [car_body] | 244081 |
| 0x0051ead0 CHingedRigidBody::SimEAD0 [entities] | 0x004e6a30 CCar::BodyCompose [car_body] | 244044 |
| 0x0051f950 CHingedRigidBody::M51F950 (ours) [entities] | 0x00473cd0 CFloat3::Scale [collision] | 244044 |
| 0x0051f950 CHingedRigidBody::M51F950 (ours) [entities] | 0x004e4d10 E34Quat::ToQuat [car_body] | 244044 |
| 0x0051f950 CHingedRigidBody::M51F950 (ours) [entities] | 0x004e8130 CCar::Xform8130 [car_body] | 244044 |
| 0x0051f950 CHingedRigidBody::M51F950 (ours) [entities] | 0x0051f700 CMultiSignal1<CSigMrRBodyState>::Emit (ours) [entities] | 244044 |
| 0x004e7fb0 CCar::Vf40x [car_body] | 0x0052b6d0 E47_Vf16Helper [rigid-body] | 238362 |
| 0x004e58e0 CCar::Vf24x [car_body] | 0x00503860 E39_Nop3860 [engine_driveline] | 236914 |
| 0x004e6650 CCar::Fwd18E20 [car_body] | 0x7928e000 NGP-tramp/emit->0x50ef50 | 236914 |
| 0x004e72d0 CCar::RefreshEdge [car_body] | 0x00529200 CSolid::E43Vf20 [rigid-body] | 236914 |
| 0x004e9020 CCar::Vf64x [car_body] | 0x005224f0 E45_P24F0 [physics_core] | 236914 |
| 0x004e9020 CCar::Vf64x [car_body] | 0x0052cb20 CSolid::E43Vf64 [rigid-body] | 236914 |
| 0x004e9930 CCar::StepEngine [car_body] | 0x0050a1e0 CDrive::Step1E0 [engine_driveline] | 236914 |
| 0x004e9930 CCar::StepEngine [car_body] | 0x00537f50 CScratchSim::Step [vcu] | 236914 |
| 0x004ea300 CCar::Vf6cx [car_body] | 0x004a0320 NRegulation::CTimeKeeper::Update [timing] | 236914 |
| 0x004ea300 CCar::Vf6cx [car_body] | 0x004a0540 NRegulation::CTimeKeeper::Record [timing] | 236914 |
| 0x004ea300 CCar::Vf6cx [car_body] | 0x004e4960 CBrakeWallManager::RaycastEntry [collision] | 236914 |
| 0x004ea300 CCar::Vf6cx [car_body] | 0x004e8b30 CSigCarPosition emit [car_body] | 236914 |
| 0x004ea300 CCar::Vf6cx [car_body] | 0x004e8bf0 CSigMrRCarState emit [car_body] | 236914 |
| 0x004ea300 CCar::Vf6cx [car_body] | 0x005043b0 CDrive::Nop3B0 [engine_driveline] | 236914 |
| 0x004ea300 CCar::Vf6cx [car_body] | 0x0050a4f0 CDriveLine::Thunk4F0 [engine_driveline] | 236914 |
| 0x004ea300 CCar::Vf6cx [car_body] | 0x00523160 CPassenger::Step [physics_core] | 236914 |
| 0x004ea300 CCar::Vf6cx [car_body] | 0x0052cc30 CSolid::E43Vf6C [rigid-body] | 236914 |
| 0x004ea300 CCar::Vf6cx [car_body] | 0x00536f70 CScratchSim::NopA [vcu] | 236914 |
| 0x0050a1e0 CDrive::Step1E0 [engine_driveline] | 0x004e6650 CCar::Fwd18E20 [car_body] | 236914 |
| 0x0050a1e0 CDrive::Step1E0 [engine_driveline] | 0x791e8d50 NGP NGP CDrive::M9BC0 wrapper (diffs) | 236914 |
| 0x0050a4f0 CDriveLine::Thunk4F0 [engine_driveline] | 0x00475ea0 E12_SampleX [engine_driveline] | 236914 |
| 0x00523160 CPassenger::Step [physics_core] | 0x005229e0 E45PSmalls::M29E0 [physics_core] | 236914 |
| 0x00523160 CPassenger::Step [physics_core] | 0x00522bc0 E45PSmalls::M2BC0 [physics_core] | 236914 |
| 0x0052cb20 CSolid::E43Vf64 [rigid-body] | 0x004f3950 E36Collect [collision] | 236914 |
| 0x0052cc30 CSolid::E43Vf6C [rigid-body] | 0x791b5fc0 NGP NGP drive line sampler (SampleBig) | 236914 |
| 0x004e9930 CCar::StepEngine [car_body] | 0x0047d160 CLink<CConnection<VCRegistrationZone>>::Unlink [collision] | 236905 |
| 0x005273a0 CPhysics::StepForward [physics_core] | 0x00504510 CDrive::Set4510 [engine_driveline] | 229710 |
| 0x004e91f0 CCar::UpdateSeed [car_body] | 0x00499900 E19IsState2 [car_body] | 229527 |
| 0x004e91f0 CCar::UpdateSeed [car_body] | 0x00505970 CDrive::M5970 [engine_driveline] | 229527 |
| 0x004e91f0 CCar::UpdateSeed [car_body] | 0x00537f20 CScratchSim::ReadPacket [vcu] | 229527 |
| 0x0048cd90 CMultiSignal1<CSigCarControl>::Emit [timing] | 0x004e91f0 CCar::UpdateSeed [car_body] | 229517 |
| 0x004e1eb0 CBody::VfD0 [collision] | 0x004ff070 E39_SegTest70 [collision] | 209007 |
| 0x00525a20 E46L1PenDetector::Vf04 [physics_core] | 0x005235b0 CL2PenetrationDetector::Ctor [physics_core] | 209007 |
| 0x791e8d50 driver | 0x791e5df0 NGP-tramp/emit->0x509bc0 | 127118 |
| 0x00509bc0 CDrive::M9BC0 [engine_driveline] | 0x00502400 E39_MgrD_Mat4Vec4 [engine_driveline] | 103209 |
| 0x005246a0 E45_M46A0 [physics_core] | 0x004f8280 E37GridOps::EdgeEdge [collision] | 102669 |
| 0x004ea300 CCar::Vf6cx [car_body] | 0x00529640 E46Impulse::Impulse640 [rigid-body] | 84710 |
| 0x004ea300 CCar::Vf6cx [car_body] | 0x7928d470 NGP-tramp/emit->0x4e4490 | 84710 |
| 0x004e9020 CCar::Vf64x [car_body] | 0x004e68e0 CCar::ToWorld [car_body] | 84708 |
| 0x004e0080 CBodyLink::NotifyFiltered [collision] | 0x004f6610 E37GridOps::M6610 [collision] | 79335 |
| 0x004e1eb0 CBody::VfD0 [collision] | 0x004f6610 E37GridOps::M6610 [collision] | 71642 |
| 0x004e1eb0 CBody::VfD0 [collision] | 0x004febc0 E38Ops::M_EBC0 [collision] | 44405 |
| 0x004e6650 CCar::Fwd18E20 [car_body] | 0x005180d0 E43EngineSim::Sim80D0 [engine_driveline] | 38066 |
| 0x00525bd0 E46_Kernel5bd0 [physics_core] | 0x004f6610 E37GridOps::M6610 [collision] | 34223 |
| 0x00526d20 CPhysics::CollideWork [physics_core] | 0x004fbc20 E38_004FBC20 [collision] | 29664 |
| 0x00526d20 CPhysics::CollideWork [physics_core] | 0x004fc500 E38_004FC500 [collision] | 29664 |
| 0x00526d20 CPhysics::CollideWork [physics_core] | 0x00526a70 CPhysics::Work6a70 [physics_core] | 29664 |
| 0x00526d20 CPhysics::CollideWork [physics_core] | 0x00528690 ProfExit [physics_core] | 29664 |
| 0x00526d20 CPhysics::CollideWork [physics_core] | 0x00528880 E46ProfChan::Enter [physics_core] | 29664 |
| 0x005273a0 CPhysics::StepForward [physics_core] | 0x004fb7f0 E38_004FB7F0 [collision] | 29664 |
| 0x005273a0 CPhysics::StepForward [physics_core] | 0x004fbca0 E38_004FBCA0 [collision] | 29664 |
| 0x005273a0 CPhysics::StepForward [physics_core] | 0x00526cc0 CPhysics::PenCheck [physics_core] | 29664 |
| 0x005273a0 CPhysics::StepForward [physics_core] | 0x00526d20 CPhysics::CollideWork [physics_core] | 29664 |
| 0x00528880 E46ProfChan::Enter [physics_core] | 0x0047d160 CLink<CConnection<VCRegistrationZone>>::Unlink [collision] | 29655 |
| 0x004e2850 CBody::VfDC [collision] | 0x004f6610 E37GridOps::M6610 [collision] | 26168 |
| 0x004f12a0 E36DamageOps::Slot1 [car_body] | 0x004ec660 CCarDamageHandler::Dmg660 [car_body] | 23833 |
| 0x0052cb20 CSolid::E43Vf64 [rigid-body] | 0x0052b9f0 CSolid::BigA [rigid-body] | 21959 |
| 0x004f12a0 E36DamageOps::Slot1 [car_body] | 0x004ed020 CCarDamageHandler::DmgD020 [car_body] | 12141 |
| 0x004e6000 CCar::Collide6000 [car_body] | 0x004f8280 E37GridOps::EdgeEdge [collision] | 8741 |
| 0x0052b9f0 CSolid::BigA [rigid-body] | 0x004e6000 CCar::Collide6000 [car_body] | 8741 |
| 0x0052cb20 CSolid::E43Vf64 [rigid-body] | 0x0052be70 CSolid::Emit [rigid-body] | 8478 |
| 0x0052c510 CSolid::Vf81x [rigid-body] | 0x0052b9f0 CSolid::BigA [rigid-body] | 7072 |
| 0x004f12a0 E36DamageOps::Slot1 [car_body] | 0x004ef5f0 E36DamageOps::RingStore [car_body] | 6085 |
| 0x004f12a0 E36DamageOps::Slot1 [car_body] | 0x004ec820 CCarDamageHandler::Dmg820 [car_body] | 6012 |
| 0x00521740 CMountedRigidBody::Vf64 [physics_core] | 0x004e6950 CCar::WorldCompose [car_body] | 5856 |
| 0x00521d90 CMountedRigidBody::Vf6c [physics_core] | 0x0051f700 CMultiSignal1<CSigMrRBodyState>::Emit (ours) [entities] | 5856 |
| 0x004fc1a0 E38Ops::M_C1A0 [collision] | 0x004f40f0 E37EvOps::PlaneDiff [collision] | 4968 |
| 0x004fca20 E38_004FCA20 [collision] | 0x004fc1a0 E38Ops::M_C1A0 [collision] | 4968 |
| 0x004e1eb0 CBody::VfD0 [collision] | 0x004f4f10 E36AllocEvent [collision] | 4102 |
| 0x004e1eb0 CBody::VfD0 [collision] | 0x004f50e0 CCollisionEvent::InitFull [collision] | 4102 |
| 0x004fc590 E38_004FC590X [collision] | 0x004fbd30 E38Ops::M_BD30 [collision] | 3908 |
| 0x004f12a0 E36DamageOps::Slot1 [car_body] | 0x0043c5b0 E01Vec4::CopyFrom [collision] | 3894 |
| 0x0052cb20 CSolid::E43Vf64 [rigid-body] | 0x0052c510 CSolid::Vf81x [rigid-body] | 3531 |
| 0x005273a0 CPhysics::StepForward [physics_core] | 0x004fbc20 E38_004FBC20 [collision] | 2368 |
| 0x005273a0 CPhysics::StepForward [physics_core] | 0x004fc590 E38_004FC590X [collision] | 2368 |
| 0x005273a0 CPhysics::StepForward [physics_core] | 0x004fca20 E38_004FCA20 [collision] | 2368 |
| 0x004ea300 CCar::Vf6cx [car_body] | 0x004a0290 CTimeKeeper::Diff [timekeeper] | 2150 |
| 0x004e1eb0 CBody::VfD0 [collision] | 0x004e0950 CColGrid::SampleB [collision] | 2082 |
| 0x004f12a0 E36DamageOps::Slot1 [car_body] | 0x004ef1d0 CSigCarDamage emit [car_body] | 1947 |
| 0x004ea300 CCar::Vf6cx [car_body] | 0x00504840 CDrive::Test4840 [engine_driveline] | 1758 |
| 0x004ea300 CCar::Vf6cx [car_body] | 0x0050ecf0 CEngine::SimECF0 [engine_driveline] | 1758 |
| 0x004f12a0 E36DamageOps::Slot1 [car_body] | 0x004eca00 CCarDamageHandler::DmgA00 [car_body] | 1472 |
| 0x004fc590 E38_004FC590X [collision] | 0x004fb890 E38_004FB890 [collision] | 1231 |
| 0x004ea300 CCar::Vf6cx [car_body] | 0x7928da50 NGP-tramp/emit->0x4e88f0 | 1219 |
| 0x00525760 CPhysics::Work5760 [physics_core] | 0x0052d110 CSolid::VfEx [rigid-body] | 1110 |
| 0x00525640 CPhysics::Work5640 [physics_core] | 0x0052cfd0 CSolid::VfDx [rigid-body] | 1108 |
| 0x004f12a0 E36DamageOps::Slot1 [car_body] | 0x004ecbb0 CCarDamageHandler::DmgBB0 [car_body] | 1082 |
| 0x004f12a0 E36DamageOps::Slot1 [car_body] | 0x004ecc30 CCarDamageHandler::DmgCC30 [car_body] | 1082 |
| 0x004f12a0 E36DamageOps::Slot1 [car_body] | 0x004ed200 CCarDamageHandler::DmgD200 [car_body] | 1082 |
| 0x004f12a0 E36DamageOps::Slot1 [car_body] | 0x004ec890 CCarDamageHandler::Dmg890 [car_body] | 915 |
| 0x004f12a0 E36DamageOps::Slot1 [car_body] | 0x004ed300 CCarDamageHandler::DmgD300 [car_body] | 915 |
| 0x004e1eb0 CBody::VfD0 [collision] | 0x0043c6a0 E01Vec4::Normalize [collision] | 807 |
| 0x004e1eb0 CBody::VfD0 [collision] | 0x00473c90 E11_VecLerp [engine_driveline] | 807 |
| 0x004e1eb0 CBody::VfD0 [collision] | 0x004e0840 CColGrid::SampleA [collision] | 807 |
| 0x00526d20 CPhysics::CollideWork [physics_core] | 0x004fca20 E38_004FCA20 [collision] | 790 |
| 0x00526d20 CPhysics::CollideWork [physics_core] | 0x00525640 CPhysics::Work5640 [physics_core] | 790 |
| 0x00526d20 CPhysics::CollideWork [physics_core] | 0x00525760 CPhysics::Work5760 [physics_core] | 790 |
| 0x004f12a0 E36DamageOps::Slot1 [car_body] | 0x004ecfa0 CCarDamageHandler::DmgCFA0 [car_body] | 749 |
| 0x004f12a0 E36DamageOps::Slot1 [car_body] | 0x004eceb0 CCarDamageHandler::DmgCEB0 [car_body] | 699 |
| 0x004e2850 CBody::VfDC [collision] | 0x004f4f10 E36AllocEvent [collision] | 696 |
| 0x004e2850 CBody::VfDC [collision] | 0x004f50e0 CCollisionEvent::InitFull [collision] | 696 |
| 0x0051ead0 CHingedRigidBody::SimEAD0 [entities] | 0x0052b9f0 CSolid::BigA [rigid-body] | 636 |
| 0x004f12a0 E36DamageOps::Slot1 [car_body] | 0x004ec9a0 CCarDamageHandler::Dmg9A0 [car_body] | 603 |
| 0x004f12a0 E36DamageOps::Slot1 [car_body] | 0x004ecf20 CCarDamageHandler::DmgCF20 [car_body] | 603 |
| 0x004f6610 E37GridOps::M6610 [collision] | 0x004f6550 E38RaySeeds [collision] | 602 |
| 0x004fc1a0 E38Ops::M_C1A0 [collision] | 0x004f4390 E37EvOps::Query4390 [collision] | 588 |
| 0x004f12a0 E36DamageOps::Slot1 [car_body] | 0x004ec7b0 CCarDamageHandler::Dmg7B0 [car_body] | 405 |
| 0x004f12a0 E36DamageOps::Slot1 [car_body] | 0x004ecfe0 CCarDamageHandler::DmgCFE0 [car_body] | 364 |
| 0x004f12a0 E36DamageOps::Slot1 [car_body] | 0x004ec930 CCarDamageHandler::Dmg930 [car_body] | 354 |
| 0x004fe810 CCollisionSystem::Vf00 [collision] | 0x00520240 E44MatTable::M520240 (ours) [entities] | 310 |
| 0x004fc1a0 E38Ops::M_C1A0 [collision] | 0x004f4dc0 E37EvOps::Emit4DC0 [collision] | 294 |
| 0x004e6100 CCar::Vf128x [car_body] | 0x004f8280 E37GridOps::EdgeEdge [collision] | 231 |
| 0x004e6100 CCar::Vf128x [car_body] | 0x0052a0e0 CSolid::E43Vf128 [rigid-body] | 231 |
| 0x0051c6f0 CGround::VfE8 [entities] | 0x0043c5b0 E01Vec4::CopyFrom [collision] | 154 |
| 0x0053d030 E51Wheel::M3D030 [wheel] | 0x004e69c0 CCar::BodyToWorldPair [car_body] | 144 |
| 0x0053d030 E51Wheel::M3D030 [wheel] | 0x004e6a30 CCar::BodyCompose [car_body] | 144 |
| 0x004f12a0 E36DamageOps::Slot1 [car_body] | 0x004ecb20 CCarDamageHandler::DmgB20 [car_body] | 125 |
| 0x004ef910 E36DamageOps::InitTables [car_body] | 0x004ef720 E36DamageOps::AddFunctor [car_body] | 117 |
| 0x0050a1e0 CDrive::Step1E0 [engine_driveline] | 0x004e67f0 CCar::Get30 [car_body] | 100 |
| 0x0050a1e0 CDrive::Step1E0 [engine_driveline] | 0x00506f20 CSigMrRCarGearChange emit [engine_driveline] | 100 |
| 0x004f12a0 E36DamageOps::Slot1 [car_body] | 0x004ecaa0 CCarDamageHandler::DmgAA0 [car_body] | 78 |
| 0x0053d030 E51Wheel::M3D030 [wheel] | 0x0052db10 NTweak::CBase::GetName [tyre] | 72 |
| 0x00521980 E45_M1980 [physics_core] | 0x0043c5b0 E01Vec4::CopyFrom [collision] | 54 |
| 0x0051f350 CHingedRigidBody::SimF350 [entities] | 0x00473cd0 CFloat3::Scale [collision] | 49 |
| 0x0051f350 CHingedRigidBody::SimF350 [entities] | 0x004e68e0 CCar::ToWorld [car_body] | 49 |
| 0x0051f350 CHingedRigidBody::SimF350 [entities] | 0x0052f090 NTweak::CBase::CBase [ntweak] | 49 |
| 0x004e6650 CCar::Fwd18E20 [car_body] | 0x792bfe32 stand-in Allocate (NGP new) | 45 |
| 0x004ea720 CCar::UpdateA720 [car_body] | 0x0051da50 CHingedRigidBody::Set650 [entities] | 36 |
| 0x004ea720 CCar::UpdateA720 [car_body] | 0x0051efe0 CHingedRigidBody::SimEFE0 [entities] | 36 |
| 0x004ea720 CCar::UpdateA720 [car_body] | 0x0053a860 CWheel::UnkA860 [wheel] | 36 |
| 0x004ea720 CCar::UpdateA720 [car_body] | 0x0053cf30 E51Wheel::CopyCF30 [wheel] | 36 |
| 0x004ea720 CCar::UpdateA720 [car_body] | 0x0053d030 E51Wheel::M3D030 [wheel] | 36 |
| 0x0051efe0 CHingedRigidBody::SimEFE0 [entities] | 0x004e4d10 E34Quat::ToQuat [car_body] | 36 |
| 0x0051efe0 CHingedRigidBody::SimEFE0 [entities] | 0x004e6a30 CCar::BodyCompose [car_body] | 36 |
| 0x0051efe0 CHingedRigidBody::SimEFE0 [entities] | 0x004e8130 CCar::Xform8130 [car_body] | 36 |
| 0x0051efe0 CHingedRigidBody::SimEFE0 [entities] | 0x004f65b0 E37GridOps::AddEdge [collision] | 36 |
| 0x0053cf30 E51Wheel::CopyCF30 [wheel] | 0x0052dbd0 CSpringDamper::CopyStateToDef [spring_damper] | 36 |
| 0x0053cf30 E51Wheel::CopyCF30 [wheel] | 0x0052f450 NTweak::CBase::SetDirty [ntweak] | 36 |
| 0x0053cf30 E51Wheel::CopyCF30 [wheel] | 0x00534760 CScratch::CopyDefFrom [tyre] | 36 |
| 0x0053cf30 E51Wheel::CopyCF30 [wheel] | 0x0053f3a0 stand-in Sin | 36 |
| 0x0053cf30 E51Wheel::CopyCF30 [wheel] | 0x0053f3b0 stand-in Cos | 36 |
| 0x0053d030 E51Wheel::M3D030 [wheel] | 0x0052e060 CSpringDamper::UpdateAndReset [spring_damper] | 36 |
| 0x0053d030 E51Wheel::M3D030 [wheel] | 0x0053b900 E51Wheel::M3B900 [wheel] | 36 |
| 0x0053d030 E51Wheel::M3D030 [wheel] | 0x0053f3a0 stand-in Sin | 36 |
| 0x0053d030 E51Wheel::M3D030 [wheel] | 0x0053f3b0 stand-in Cos | 36 |
| 0x004ea720 CCar::UpdateA720 [car_body] | 0x00521910 E45Smalls::M1910 [physics_core] | 27 |
| 0x004ea720 CCar::UpdateA720 [car_body] | 0x00521980 E45_M1980 [physics_core] | 27 |
| 0x00521980 E45_M1980 [physics_core] | 0x004e6a30 CCar::BodyCompose [car_body] | 27 |
| 0x00521980 E45_M1980 [physics_core] | 0x0052f450 NTweak::CBase::SetDirty [ntweak] | 27 |
| 0x004f1000 E36DamageOps::Slot4 [car_body] | 0x0043c5b0 E01Vec4::CopyFrom [collision] | 18 |
| 0x004e03b0 CCellGrid::LookupTwin [collision] | 0x0070bec2 stand-in Allocate (CRT new) | 13 |
| 0x005240c0 E45_M40C0 [physics_core] | 0x004e03b0 CCellGrid::LookupTwin [collision] | 13 |
| 0x0052bf30 CSolid::E43Vf90 [rigid-body] | 0x0051f7c0 CMultiSignal1<CSigMrRBodyEvent>::Emit (ours) [rigid-body] | 13 |
| 0x00000000 driver | 0x004ea720 CCar::UpdateA720 [car_body] | 9 |
| 0x004e72d0 CCar::RefreshEdge [car_body] | 0x004e6a30 CCar::BodyCompose [car_body] | 9 |
| 0x004e72d0 CCar::RefreshEdge [car_body] | 0x004f65b0 E37GridOps::AddEdge [collision] | 9 |
| 0x004ea720 CCar::UpdateA720 [car_body] | 0x004e8cb0 CMultiSignal1<CSigMrRCarInit>::Emit [car_body] | 9 |
| 0x004ea720 CCar::UpdateA720 [car_body] | 0x004e91f0 CCar::UpdateSeed [car_body] | 9 |
| 0x004ea720 CCar::UpdateA720 [car_body] | 0x004f1e00 CCarLightSystem::Attach [car_body] | 9 |
| 0x004ea720 CCar::UpdateA720 [car_body] | 0x00503ab0 E39_Link3AB0 [engine_driveline] | 9 |
| 0x004ea720 CCar::UpdateA720 [car_body] | 0x00508770 CDrive::M8770 [engine_driveline] | 9 |
| 0x004ea720 CCar::UpdateA720 [car_body] | 0x0050d300 E41Plain::NopD300 [engine_driveline] | 9 |
| 0x004ea720 CCar::UpdateA720 [car_body] | 0x0050d310 CEngine::Set48 [engine_driveline] | 9 |
| 0x004ea720 CCar::UpdateA720 [car_body] | 0x00537c90 CScratchSim::CopyDef [vcu] | 9 |
| 0x004f1000 E36DamageOps::Slot4 [car_body] | 0x00465d80 E09Vec4::Clear [collision] | 9 |
| 0x004f1000 E36DamageOps::Slot4 [car_body] | 0x004ef1d0 CSigCarDamage emit [car_body] | 9 |
| 0x004f1000 E36DamageOps::Slot4 [car_body] | 0x004ef350 CMultiSignal1<CSigCarDamageHandlerInit>::Emit [car_body] | 9 |
| 0x004f1000 E36DamageOps::Slot4 [car_body] | 0x004ef910 E36DamageOps::InitTables [car_body] | 9 |
| 0x004a0540 NRegulation::CTimeKeeper::Record [timing] | 0x004a0390 CMultiSignal1<CSigCheckPointTime>::Emit [timing] | 7 |
| 0x00526ad0 CL1CollisionDetector::Vf04 [physics_core] | 0x005240c0 E45_M40C0 [physics_core] | 7 |
| 0x006009b0 CDummyObject::VfCC [entities] | 0x0070bec2 stand-in Allocate (CRT new) | 4 |
| 0x00522100 CMountedRigidBody::StepBig [entities] | 0x004e68e0 CCar::ToWorld [car_body] | 2 |
| 0x0052c130 CSolid::E43Vf94 [rigid-body] | 0x0051f7c0 CMultiSignal1<CSigMrRBodyEvent>::Emit (ours) [rigid-body] | 2 |
| 0x00521d90 CMountedRigidBody::Vf6c [physics_core] | 0x0051f7c0 CMultiSignal1<CSigMrRBodyEvent>::Emit (ours) [rigid-body] | 1 |
| 0x004ea300 CCar::Vf6cx [car_body] | 0x0051a060 CEntity::E43_ExclA060 [entities] | 1 |
| 0x004ea300 CCar::Vf6cx [car_body] | 0x00522100 CMountedRigidBody::StepBig [entities] | 1 |
| 0x00522100 CMountedRigidBody::StepBig [entities] | 0x00483dd0 E15Shell::M83DD0 [rigid-body] | 1 |
| 0x00522100 CMountedRigidBody::StepBig [entities] | 0x004e03b0 CCellGrid::LookupTwin [collision] | 1 |
| 0x00522100 CMountedRigidBody::StepBig [entities] | 0x004e41a0 E34Link10::UnlinkA [physics_core] | 1 |
| 0x00522100 CMountedRigidBody::StepBig [entities] | 0x004e4c70 E34Quat::Norm [rigid-body] | 1 |
| 0x00522100 CMountedRigidBody::StepBig [entities] | 0x004e6950 CCar::WorldCompose [car_body] | 1 |
| 0x00522100 CMountedRigidBody::StepBig [entities] | 0x004faeb0 CBodyLink::MoveToCell (ours) [collision] | 1 |
| 0x00522100 CMountedRigidBody::StepBig [entities] | 0x0051f580 CMultiSignal1<CSigDetachFromParent>::Emit (ours) [rigid-body] | 1 |
| 0x00522100 CMountedRigidBody::StepBig [entities] | 0x0051f7c0 CMultiSignal1<CSigMrRBodyEvent>::Emit (ours) [rigid-body] | 1 |
| 0x00522100 CMountedRigidBody::StepBig [entities] | 0x005263d0 CPhysics::CState::RegWall [physics_core] | 1 |
| 0x004e5ee0 CCar::Vf158x [car_body] | 0x0052c030 CSolid::E43Vf158 [rigid-body] | 1 |
| 0x004e6dd0 CCar::Vf98x [car_body] | 0x00506840 CDrive::M6840 [vcu] | 1 |
| 0x004e7910 CCar::Test7910 [car_body] | 0x004e68e0 CCar::ToWorld [car_body] | 1 |
| 0x004e91f0 CCar::UpdateSeed [car_body] | 0x004e7910 CCar::Test7910 [car_body] | 1 |
| 0x004e91f0 CCar::UpdateSeed [car_body] | 0x004e89b0 CSigOutsideAssistance emit [car_body] | 1 |
| 0x004e9660 CCar::Vf180 [car_body] | 0x004e8130 CCar::Xform8130 [car_body] | 1 |
| 0x004e9660 CCar::Vf180 [car_body] | 0x004e8830 CSigRespawn::Emit [car_body] | 1 |
| 0x004e9660 CCar::Vf180 [car_body] | 0x00529e60 CSolid::E43ClearAcc (ours) [entities] | 1 |
| 0x0052c030 CSolid::E43Vf158 [rigid-body] | 0x0051f7c0 CMultiSignal1<CSigMrRBodyEvent>::Emit (ours) [rigid-body] | 1 |
| 0x004ef5f0 E36DamageOps::RingStore [car_body] | 0x004ae0d0 CSigCarDamageSpeech emit [car_body] | 1 |

## 2d. Virtual call sites in source that never ran on the five drives

Computed-target `call_at`/`call_direct`/`call_in_place` sites (`crates/rbr-step/src`).
`trivial()` = resolved without a host call (`MFc00`/`MFc10`/`Unk44`, every `ret n` stand-in).

### A. Ran only via `trivial()`: slots 0x30 (`this`), 0x34 (`this + 0x1c`), `ret` constants

- `car_body/car_calls.rs:111` `identity` `.call_or_trivial` NODE_OF | NODE_OF [trivial(): this / this+0x1c]
- `car_body/members.rs:275` `grid` `.call_or_trivial` target | target | self.mem.u32(self.mem.u32(owner) + 0x30) [trivial(): this / this+0x1c]
- `car_body/seed.rs:45` `engine_idle` `.call_or_trivial` NOP_D570 | NOP_D570 [ret stand-in via trivial()]
- `collision/bodies.rs:27` `owner_transform` `.call_or_trivial` slot | slot | self.mem.u32(self.mem.u32(owner) + 0x30) [trivial(): this / this+0x1c]
- `collision/brake_wall.rs:65` `frame` `.call_or_trivial` target | target | self.mem.u32(self.mem.u32(wall) + 0x30) [trivial(): this / this+0x1c]
- `collision/contacts.rs:65` `other_transform` `.call_or_trivial` target | target | layout::vtable_slot(self.mem, self.other, VF30_SLOT) [trivial(): this / this+0x1c]
- `collision/contacts.rs:70` `this_transform` `.call_or_trivial` target | target | layout::vtable_slot(self.mem, self.this, VF30_SLOT) [trivial(): this / this+0x1c]
- `collision/contacts.rs:158` `transform` `.call_or_trivial` target | target | self.mem.u32(self.mem.u32(entity) + 0x30) [trivial(): this / this+0x1c]
- `collision/contacts.rs:265` `second_transform` `.call_or_trivial` target | target | self.mem.u32(self.mem.u32(entity) + 0x34) [trivial(): this / this+0x1c]
- `collision/contacts.rs:377` `transform` `.call_or_trivial` target | target | layout::vtable_slot(self.mem, self.this, VF30_SLOT) [trivial(): this / this+0x1c]
- `engine_driveline/engine_sim.rs:58` `walk_object` `.call_or_trivial` slot12 | slot12 [trivial(): this / this+0x1c]
- `entities/collide_init.rs:58` `transform` `.call_or_trivial` target | target | layout::vtable_target(&self.mem, body, 0x30) [trivial(): this / this+0x1c]
- `entities/hinge.rs:417` `car_frame` `.call_or_trivial` target | target | self.mem.u32(self.mem.u32(car) + 0x30) [trivial(): this / this+0x1c]
- `entities/hinge.rs:422` `body_frame` `.call_or_trivial` target | target | self.mem.u32(self.mem.u32(self.this) + 0x30) [trivial(): this / this+0x1c]
- `physics_core/detection.rs:65` `frame_of` `.call_or_trivial` vslot(&self.mem, entity, 0x30) | vslot(&self.mem, entity, 0x30) [trivial(): this / this+0x1c]
- `physics_core/detection.rs:69` `second_frame_of` `.call_or_trivial` vslot(&self.mem, entity, 0x34) | vslot(&self.mem, entity, 0x34) [trivial(): this / this+0x1c]
- `physics_core/detection.rs:367` `other_grids` `.call_or_trivial` vslot(&self.mem, other, 0x30) | vslot(&self.mem, other, 0x30) [trivial(): this / this+0x1c]
- `physics_core/detection.rs:489` `telemetry_events` `.call_or_trivial` 0x499e70 | 0x499e70 [ret stand-in via trivial()]
- `physics_core/slots.rs:201` `point` `.call_or_trivial` vslot(&self.mem, body, 0x30) | vslot(&self.mem, body, 0x30) [trivial(): this / this+0x1c]
- `physics_core/step_forward.rs:121` `telemetry_substep` `.call_or_trivial` 0x499e60 | 0x499e60 [ret stand-in via trivial()]
- `physics_core/step_forward.rs:145` `penetration_scope` `.call_or_trivial` 0x499e70 | 0x499e70 [ret stand-in via trivial()]
- `physics_core/step_forward.rs:176` `telemetry_after_solve` `.call_or_trivial` 0x499e90 | 0x499e90 [ret stand-in via trivial()]
- `rigid_body/contact.rs:166` `transform` `.call` slot12 | slot12 [trivial(): this / this+0x1c]
- `rigid_body/force_pass.rs:130` `vcall` `.call_or_trivial` layout::vtable_target(mem, this, SLOT_S30) | layout::vtable_target(mem, this, SLOT_S30) [trivial(): this / this+0x1c]
- `wheel/mod.rs:627` `frame_of` `.call` vtable_target(&self.mem, ent, 0x30) | vtable_target(&self.mem, ent, 0x30) [trivial(): this / this+0x1c]
- `wheel/mod.rs:631` `old_frame_of` `.call` vtable_target(&self.mem, ent, 0x34) | vtable_target(&self.mem, ent, 0x34) [trivial(): this / this+0x1c]

### B. Never fired: no dynamic rows for the slot/target

- `car_body/assist.rs:62` `emit_retire` `.call` NGP::Retire (no rows for image target)
- `car_body/seed.rs:76` `emit_problem` `.call_at` NGP::CarProblem (no rows for image target)
- `car_body/step.rs:495` `emit_retire` `.call` NGP::Retire (no rows for image target)
- `ntweak.rs:118` `inner_group_item` `.call_at` slot | slot | mem.u32(mem.u32(this) + SLOT_UNK14) (ntweak load path; no tweak-vtable rows)
- `ntweak.rs:123` `member_parse` `.call_at` slot | slot | mem.u32(mem.u32(member) + SLOT_PARSE) (ntweak load path; no tweak-vtable rows)
- `ntweak.rs:128` `after_parse` `.call_at` slot | slot | mem.u32(mem.u32(this) + SLOT_AFTER_PARSE) (ntweak load path; no tweak-vtable rows)
- `rigid_body/contact.rs:205` `emit` `.call` NGP::BodyEvent (no rows for image target)
- `spring_damper.rs:56` `reset_outputs` `.call` NGP::DamperSignal (no rows for image target)
- `tyre.rs:190` `emit_noise` `.call` NGP::TyreNoise (no rows for image target)
- `wheel/step.rs:148` `hit_flag` `.call` slot 0x154 (no rows)

### C. Enclosing binding never called (its sites never fired)

- `car_body/car_calls.rs:107` `body_compose` `.call` BODY_COMPOSE | BODY_COMPOSE (binding never called: 0x4e6a30 CCar::BodyCompose)
- `car_body/car_calls.rs:121` `body_compose` `.call` BODY_COMPOSE | BODY_COMPOSE (binding never called: 0x4e6a30 CCar::BodyCompose)
- `car_body/car_calls.rs:169` `to_world` `.call` TO_WORLD | TO_WORLD (binding never called: 0x4e68e0 CCar::ToWorld)
- `car_body/car_calls.rs:238` `to_world` `.call` TO_WORLD | TO_WORLD (binding never called: 0x4e68e0 CCar::ToWorld)
- `car_body/seed.rs:53` `replay_is_state2` `.call_at` E19_IS_STATE2 | E19_IS_STATE2 (binding never called: 0x499900 E19IsState2)
- `collision/queries.rs:360` `ray_seeds` `.call_at` RAY_SEEDS | RAY_SEEDS (binding never called: 0x4f6550 E38RaySeeds)
- `collision/solver.rs:118` `contact_rows` `.call` E38_CONTACT_ROWS | E38_CONTACT_ROWS (binding never called: 0x4fbd30 E38Ops::M_BD30)
- `collision/solver.rs:122` `apply_offsets` `.call` E38_APPLY_OFFSETS | E38_APPLY_OFFSETS (binding never called: 0x4fb890 E38_004FB890)
- `collision/solver.rs:152` `contact_rows` `.call_at` E38_CONTACT_ROWS | E38_CONTACT_ROWS (binding never called: 0x4fbd30 E38Ops::M_BD30)
- `collision/solver.rs:156` `apply_offsets` `.call_at` E38_APPLY_OFFSETS | E38_APPLY_OFFSETS (binding never called: 0x4fb890 E38_004FB890)
- `collision/solver.rs:361` `alloc_event` `.call_at` E36_ALLOC_EVENT | E36_ALLOC_EVENT (binding never called: 0x4f4f10 E36AllocEvent)
- `collision/solver.rs:377` `init_full` `.call_at` COLL_EVENT_INIT_FULL | COLL_EVENT_INIT_FULL (binding never called: 0x4f50e0 CCollisionEvent::InitFull)
- `engine_driveline/engine_sim.rs:79` `intake_state_reset` `.call` SIM80D0 | SIM80D0 (binding never called: 0x5180d0 E43EngineSim::Sim80D0)
- `ngp/engine.rs:102` `engine_wrapper` `.call` at(OPERATOR_NEW).unwrap() | at(OPERATOR_NEW).unwrap() (binding never called: 0x1004b8e0 NGP engine wrapper (Fwd18E20's jmp))
- `rigid_body/slots.rs:95` `ring_append` `.call_at` RING_APPEND | RING_APPEND (binding never called: 0x529100 E46_RingAppend)

### D. Ambiguous: variable slot or forwarded target, enclosing code ran (see 2b for the caller rows)

- `call_memo.rs:309` `call` `.call` host | host (forwarded target)
- `car_body/assist.rs:107` `entity_name` `.call_at` target | target | None (forwarded target)
- `car_body/car_calls.rs:56` `?` `.call` target | target | self.mem.u32(self.mem.u32(obj) + offset) (forwarded target)
- `car_body/damage_ops.rs:136` `call` `.call_at` target | target | None (forwarded target)
- `car_body/damage_ops.rs:145` `functor` `.call_at` function | function (forwarded target)
- `car_body/damage_ops.rs:153` `emit` `.call_at` emit | emit (forwarded target)
- `car_body/damage_ops.rs:177` `call` `.call` callee | callee | None (forwarded target)
- `car_body/members.rs:34` `grid` `.call_at` target | target | None (forwarded target)
- `car_body/members.rs:131` `helper_then_slot17` `.call` helper | helper (forwarded target)
- `car_body/members.rs:311` `entity_name` `.call` target | target | self.mem.u32(self.mem.u32(body)) (forwarded target)
- `car_body/members.rs:356` `init_sub_block` `.call_or_trivial` slot(&ctx.mem, car) | slot(&ctx.mem, car) (forwarded target)
- `car_body/members.rs:357` `init_sub_block` `.call_or_trivial` slot(&ctx.mem, body) | slot(&ctx.mem, body) (forwarded target)
- `car_body/seed.rs:35` `slot` `.call_at` target | target | self.mem.u32(self.mem.u32(obj) + offset) (forwarded target)
- `car_body/seed.rs:149` `call` `.call` callee | callee | None (forwarded target)
- `car_body/seed.rs:186` `call` `.call_or_trivial` callee | callee | None (forwarded target)
- `car_body/step.rs:400` `vote` `.call_at` target | target | mem.u32(mem.u32(obj)) (forwarded target)
- `car_body/step.rs:423` `respawn_car` `.call_at` target | target | mem.u32(mem.u32(car) + 0x180) (forwarded target)
- `car_body/step.rs:431` `refresh_rotation` `.call_at` target | target | mem.u32(mem.u32(obj) + 0x44) (forwarded target)
- `car_body/step.rs:444` `wake` `.call_at` target | target | mem.u32(mem.u32(car) + 0x90) (forwarded target)
- `car_body/step.rs:459` `respawn_pose` `.call_at` target | target | mem.u32(mem.u32(car) + 0x184) (forwarded target)
- `car_body/step.rs:468` `start_window` `.call_at` target | target | mem.u32(mem.u32(car) + 0x48) (forwarded target)
- `collision/bodies.rs:344` `visit` `.call_at` target | target | mem.u32(mem.u32(visitor) + 4) (forwarded target)
- `collision/brake_wall.rs:36` `emit_penetration` `.call` self.1 | self.1 (forwarded target)
- `collision/contacts.rs:46` `virtual_call` `.call_or_trivial` target | target | layout::vtable_slot(self.mem, object, slot) (forwarded target)
- `collision/contacts.rs:137` `slot` `.call_at` target | target | self.mem.u32(self.mem.u32(entity) + slot) (forwarded target)
- `collision/contacts.rs:364` `virtual_call` `.call_or_trivial` target | target | layout::vtable_slot(self.mem, self.this, slot) (forwarded target)
- `collision/mod.rs:140` `on_grids` `.call_at` target | target | None (forwarded target)
- `collision/mod.rs:146` `call_grid` `.call_in_place` target | target | None (forwarded target)
- `collision/queries.rs:49` `getter` `.call_at` target | target | None (forwarded target)
- `collision/queries.rs:61` `transform` `.call_at` target | target | None (forwarded target)
- `collision/solver.rs:106` `inverse_mass` `.call` target | target | None (forwarded target)
- `collision/solver.rs:110` `body_test` `.call` target | target | None (forwarded target)
- `collision/solver.rs:114` `body_wake` `.call` target | target | None (forwarded target)
- `collision/solver.rs:140` `inverse_mass` `.call_at` target | target | None (forwarded target)
- `collision/solver.rs:203` `transform` `.call_or_trivial` target | target | None (forwarded target)
- `collision/solver.rs:215` `dot_products` `.call_at` target | target | None (forwarded target)
- `collision/solver.rs:357` `body_grid` `.call_at` target | target | layout::vtable_slot(mem.mem(), body, 0x118) (forwarded target)
- `engine_driveline/engine_sim.rs:120` `signal` `.call` self.emit | self.emit (forwarded target)
- `engine_driveline/workers.rs:184` `ngp_curve_term` `.call` target | target | crate::ngp::at(crate::ngp::CURVE_TERM).expect("NGP drive step") (forwarded target)
- `entities/collide_init.rs:31` `slot` `.call_at` target | target | layout::vtable_target(&self.mem, entity, slot) (forwarded target)
- `entities/entity_slots.rs:102` `exclusion_test_direct` `.call_at` target | target | ctx.mem.query_slot_target(r.ecx) (variable slot)
- `entities/frame.rs:43` `hook` `.call_at` target | target | layout::vtable_target(self.mem, owner, layout::frame_slot(hook, form)) (variable slot)
- `entities/hinge.rs:113` `invoke` `.call_at` slot | slot | mem.u32(mem.u32(conn) + 4) (forwarded target)
- `entities/hinge.rs:579` `slot` `.call_at` target | target | layout::vtable_target(mem, body, slot) (forwarded target)
- `entities/matrices.rs:80` `op` `.call_in_place` target | target | None (forwarded target)
- `entities/matrices.rs:83` `op` `.call_at` target | target | None (forwarded target)
- `entities/matrices.rs:86` `op` `.call_at` target | target | None (forwarded target)
- `entities/matrices.rs:89` `in_place_or_call` `.call_in_place` target | target | None (forwarded target)
- `entities/walks.rs:124` `apply_functor` `.call_at` target | target | None (forwarded target)
- `entities/walks.rs:188` `run_walk` `.call`  (forwarded target)
- `entities/walks.rs:306` `walk` `.call_at` rbr_physics::entities::layout::walker_address(which) | rbr_physics::entities::layout::walker_address(which) (forwarded target)
- `lib.rs:100` `call` `.call_at` addr | addr | None (forwarded target)
- `lib.rs:123` `call_direct` `.call_at` addr | addr | None (forwarded target)
- `lib.rs:169` `fill_residue` `.call_at` ? | ? (forwarded target)
- `lib.rs:206` `trivial` `.call_at` target | target | None (forwarded target)
- `lib.rs:208` `call_or_trivial` `.call_at` target | target | None (forwarded target)
- `lib.rs:265` `invoke` `.call` target | target | mem.u32(mem.u32(conn) + 4) (forwarded target)
- `lib.rs:288` `invoke` `.call_at` target | target | mem.u32(mem.u32(conn) + 4) (forwarded target)
- `lib.rs:316` `get_f32` `.call` addr | addr | None (forwarded target)
- `ngp/engine.rs:209` `engine_dies` `.call` at(ENGINE_FIRE_EMIT).unwrap() | at(ENGINE_FIRE_EMIT).unwrap() (forwarded target)
- `ngp/steps.rs:160` `drive_wrapper` `.call` at(WHEEL_WORKER).unwrap() | at(WHEEL_WORKER).unwrap() (forwarded target)
- `physics_core/detection.rs:50` `slot` `.call_at` vslot(&self.mem, entity, offset) | vslot(&self.mem, entity, offset) (forwarded target)
- `physics_core/detection.rs:515` `solver_post` `.call_at` target | target | None (forwarded target)
- `physics_core/detection.rs:527` `init_pass` `.call_at` target | target | None (forwarded target)
- `physics_core/detection.rs:531` `post_contact` `.call_at` target | target | None (forwarded target)
- `physics_core/slots.rs:71` `parent_refile` `.call_at` target | target | None (forwarded target)
- `physics_core/slots.rs:95` `parent_refile` `.call_at` target | target | mem.u32(mem.u32(object) + slot) (forwarded target)
- `physics_core/slots.rs:193` `hook` `.call` vslot(&self.mem, body, 0) | vslot(&self.mem, body, 0) (forwarded target)
- `physics_core/step_forward.rs:101` `pre_step` `.call_at` target | target | None (forwarded target)
- `physics_core/step_forward.rs:105` `post_bodies` `.call_or_trivial` target | target | None (forwarded target)
- `physics_core/step_forward.rs:109` `init_pass` `.call_at` target | target | None (forwarded target)
- `physics_core/step_forward.rs:113` `post_contact` `.call_at` target | target | None (forwarded target)
- `physics_core/step_forward.rs:117` `end_step` `.call_at` target | target | None (forwarded target)
- `physics_core/step_forward.rs:172` `solver_post` `.call_at` target | target | None (forwarded target)
- `physics_core/step_forward.rs:190` `takes_part` `.call` target | target | None (forwarded target)
- `rigid_body/contact.rs:158` `response` `.call` slot80 | slot80 (forwarded target)
- `rigid_body/force_pass.rs:125` `vcall` `.call_at` mem.u32(mem.u32(this) + slot) | mem.u32(mem.u32(this) + slot) (forwarded target)
- `rigid_body/force_pass.rs:173` `apply` `.call_at` target | target | layout::vtable_target(&self.mem, self.body, slot) (forwarded target)
- `rigid_body/pose.rs:67` `to_parent_frame` `.call` s30 | s30 (forwarded target)
- `rigid_body/slots.rs:203` `flush` `.call` target | target | self.mem.u32(self.mem.u32(self.this)) (forwarded target)
- `rigid_body/window.rs:47` `refresh_state` `.call` slot16 | slot16 (forwarded target)
- `rigid_body/window.rs:99` `parent_refile` `.call_at` target | target | None (forwarded target)
- `rigid_body/window.rs:106` `start_window` `.call_at` slot18 | slot18 (forwarded target)
- `rigid_body/window.rs:191` `entity_scratch_tail` `.call_or_trivial` slot1 | slot1 (forwarded target)
- `runner/mod.rs:834` `vector_ctor` `.call_direct` ctor | ctor (forwarded target)
- `runner/mod.rs:846` `vector_dtor` `.call_direct` dtor | dtor (forwarded target)
- `runner/mod.rs:1052` `call_direct` `.call_at` addr | addr | None (forwarded target)
- `runner/tests.rs:92` `call` `.call` addr | addr | None (forwarded target)
- `wheel/mod.rs:118` `holds_wheel` `.call_at` target | target | None (forwarded target)
- `wheel/mod.rs:123` `call_wheel` `.call_in_place` target | target | None (forwarded target)
- `wheel/mod.rs:124` `call_wheel` `.call_at` target | target | None (forwarded target)
- `wheel/mod.rs:168` `slot` `.call` target | target | self.mem.u32(self.mem.u32(obj) + offset) (forwarded target)
- `wheel/mod.rs:259` `call` `.call` addr | addr | None (forwarded target)
- `wheel/step.rs:226` `on` `.call_at` addr | addr | None (forwarded target)
- `wheel/step.rs:260` `car_slot` `.call_or_trivial` slot | slot | self.mem.u32(vtable + 0x30) (forwarded target)
- `wheel/step.rs:498` `transform` `.call` callee | callee | None (forwarded target)

## 3. Shape proposal (facts only)

### Kinds that cover every receiver

Called-slot sets per class (from section 1; `r` = `ret`/empty override on that class only):

- Step core `{0x20,0x40,0x58,0x5c,0x6c}` + collision family `{0xd0,0xd4,0xd8,0xdc,0x10c,0x11c,0x120}` on:
  CCar, CSolid, CCarBody, CHingedRigidBody, CMountedRigidBody, CWheel (all six share these).
- Full entity set adds `{0x48,0x60,0x64,0x70,0x74,0x80,0x8c,0xe8,0xf4,0x110,0x114,0x118,0x13c,0x140}` with
  per-class targets on CCar, CSolid, CHingedRigidBody, CMountedRigidBody (CSolid extras over CHinged: 0x54, 0x8c,
  0x90, 0x94; Mounted extras: 0x168c, 0x1694; CCar extras: 0x24,0x54,0x98,0xe8,0xf4,0x128,0x138,0x13c,0x140 as own
  targets plus 0x158,0x180,0x184,0x3b8,0x4b0).
- Wheels add `{0x180}` (M3DD30) and share the step core with own targets.
- Ground/Wall/Dummy share `{0xcc}` (VfCC) and the presence slots `{0x110,0x114,0x118}`; Wall adds `{0xe8,0xf0}`,
  Ground `{0x80,0x140}`, Dummy `{0xd0,0xf0,0x11c,0x120}`.
- Detectors (L1Pen, L1Coll, L2, Giant) receive only `{0x4}` (Vf04); solver `{0x4,0x8}`; DmgOps `{0x4,0x8,0x10}`;
  CarSolidScr `{0x4}`; BodyState and E47State `{0x44}`; CollSys `{0x0}`.

So two enums cover all 19 vtables: `Body { Car, Solid, CarBody, Hinged, Mounted, Wheel }` switching on the
step/collision slots (one shared arm each where the target coincides: 0xd0/0x11c/0x120 all CBody::*, 0x60
accumulate, 0xe8/0xf4 contact queries), and `World { Ground, Wall, Dummy, CollSys, Solver, Damage, Detectors,
Scratch, State }` on `{0x0,0x4,0x8,0x10,0x44,0x80,0xcc,0xe8,0xf0,0x110,0x114,0x118,0x11c,0x120,0x128r,0x138r,0x140}`.

### Trivial getters (no host call on any drive)

- 0x30 returns `this` (0x519c00), 0x34 `this + 0x1c` (0x519c10): 17 + 5 sites, all via `trivial()`, zero rows.
- 0x24 does nothing (0x519bc0 `ret 4`); 0x1 (slot 1) does nothing on CarSolidScr (0x4e5830); 0x128/0x138 do
  nothing on CGround (0x519dd0/0x519e10); 0x3b8 does nothing on CCar (`empty_hook_run`, ours).
- Constant 1: 0x110 on Ground/Wall/Dummy, 0x114 on Ground, 0xcc on Ground. Constant 0: 0x114/0x118 on
  Ground/Dummy (`vf118`), 0xd0/0xf0 on Dummy. Field bits: 0x10c/0x114 (has grid), 0x110 (grid active),
  0x13c (inverse mass, float).

### Slot families by caller count (best first Rust-dispatch candidates)

0x80 takes-part (16 caller bindings, 1.9M calls), 0x4 construction (12, 1.5M), 0x40 walk/integrate (7, 4.8M),
0x48 window/init (6, 424k), 0x110/0x118 grid predicates (4 each, 822k/355k), 0x8c (4, 1761),
0x140 contact response (4, 43k). Slots 0x30/0x34 need nothing (already `trivial()`).
Static calls (52.3M of 79.4M) already resolve to constants; the remaining virtual traffic is 26.6M calls
over the 191 (vtable, slot) rows above.
