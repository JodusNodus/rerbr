# Physics: the step and exact ports

What a porter needs to keep `crates/rbr-physics` bit-exact against the original under NGP 7.4.778 (ports are of the
1.02 exe's functions with NGP's behaviour; no 1.02-only arm remains). Modules and `ports.csv`:
[crates/rbr-physics/README.md](../crates/rbr-physics/README.md); checks: [verification.md](verification.md); NGP:
[ngp.md](ngp.md). Per-subsystem field tables and asm notes: rbr-recomp `notes/physics/*.md`.

The original's physics is `NPhysics::` in the exe: each component (`CCar`, `CWheel`, `CTyre`, `CEngine`, `CDrive`,
`CSpringDamper`, ...) splits into `CDef`, `CSetup`/`CSetupOptions`, `CState` and `CScratch`, with values set through
the `NTweak` key tables from the per-car files in `physics.rbz`. `rbr-physics`'s step runs the ports (`crates/rbr-physics/src/step`) as plain Rust calls on the typed state; no function
runs by its original address (a host call by address, `Host::call_at`, `Regs` and the runner's stand-ins are gone,
2026-12-16). The `Host` (the `Runner`) gives them the run count, the allocator, the typed state and the events.

## Step

`TicPhysicsRecording` (0x47f420) calls `CPhysics::StepForward` (vtable slot 2, 0x5273a0) once per substep with
`p1 = 1`. `dt = CDef+0x1608c` (`MaxTimeStep`, 0.007 s retail, not 0.01). `CDef = *(g_1659b70+0x24)`. Collision
window `4*dt` (`0x72d150`). Per substep, in order:

1. First call only (`counter == 0`): S48 over list450.
2. `counter++` (CState `+0x18`), `Telem60`; S20 over list450.
3. `Work5500(dt)` (0x525500): all S5C, then all S64, then S6C(dt)+S58(dt) per node.
4. S24 over list450.
5. Unless `SUB_STEPPING` set and `counter & 3 != 0`: if `CHECK_COLL`, `CollideWork(4*dt)`; if `CHECK_PENETR`,
   `PenCheck` and on a hit (`0x4fbca0`) `FBC20`, `FC590X`, `FCA20`, solver S08; then solver S08 again, S54 and S48
   over list450.
6. S98 over list480; `sim_time` (CState `+0x20`, f64) `+= dt`, the sum rounded to f32 at PC=24
   (`physics::advance_time`).

After the loop: player car's `CDrive::Set4510` (0x504510), `g_1659b74++`.

CDef `+0x160cc` flags (exe names, table `0x7cbc10`): 0x10 `CHECK_COLL`, 0x20 `CHECK_PENETR`, 0x1000 `SUB_STEPPING`,
0x8000 `ENABLE_SINGLESTEPPING` (CPhysics `+0x5c` delay, `+0x60` pending). Bit 0x10000 (ground probe) read by the
wheel, 0x80000 by damage and gear logic. Debug `+0x160e0` bit 0x20000 writes the CPhysics `+4/+8/+0xc` counters;
log `+0x160f4` bit 0x4000 (`WHEEL_FORCES`).

`CState::RegWall` (0x5263d0): `S8C != 0` to list480 (`+0x480`), else `S80 != 0` to list450, else list460
(`S88 == 0`) or list470. List nodes: `+0x10` next, `+0x14` prev, `+0x18` list, `+0x60` bit 0x40 skips `Visit470`.

| Slot | CSolid (vtable 0x73fc54) | CCar |
| --- | --- | --- |
| S20 | 0x529200, jmp to child walk 0x51a3a0 | `Vf20x` 0x4e72d0 |
| S24 | 0x519bc0, `ret 4` | `Vf24x` 0x4e58e0 |
| S54 | 0x52b6b0 | `Vf54x` 0x4e7f90 |
| S58 | 0x51a250, child walk | `Hook` 0x4e9930 |
| S5C / S60 | 0x529240 (`E43Vf5C`, then S60 = `Accum250` 0x529250) | `Vf5cx` 0x4e5c60 |
| S64 | `Vf25x` 0x52cb20 | `Vf64x` 0x4e9020 |
| S6C | `Vf27x` 0x52cc30 | `Vf6cx` 0x4ea300 |
| S98 | 0x51a7c0 (unlink, slot 21 on the def) | `Vf98x` 0x4e6dd0 |

`CollideWork` (0x526d20) runs its body once per call (no slices): `Work6a70` detects, `FC500X` takes the minimum
event time (`Get94`, event `+0x94`; starts at 2.0, frees events with flags 0x6000); above 1.1 nothing happens. Else
`fc = clamp(t, 0, 1)`, `Work5640` (ignores its argument) back-steps each contact body (flag 0x4) to its event time,
`FCA20` solves every event with `time - 0.1 <= min(progress A, progress B)`, `Work5760` advances the rest. The dead
`f*0.0` term stays (NaN for inf/NaN `f`).

## x87 and float rules

1.02 physics runs the x87 at PC=24 (control word 0x007f on every captured call; `CreateDevice` at 0x40c418 omits
`FPU_PRESERVE`). 64-bit precision never occurs. Only `E09Timer` (0x465be0, 0x465c90) and two D3D `_controlfp`
scopes switch to 53 bits and restore. Under NGP the race runs at PC=53 (0x27f), the load at PC=24:
`fpu::precision()` is the thread's, set by the host (`fpu::set_precision`, `Precision::scope`).

| Class | Asm | Rust |
| --- | --- | --- |
| S | SSE scalar on f32 | `f32`, same operation order |
| M | one x87 op, then `fst dword` | `f32` at PC=24 (f64 then `as f32` at PC=53) |
| C | x87 chain, st0 carried | f64 with `fpu::round24` (or `round_x87(v)`) after each op |
| R | float returned in st0 | return the chain's type; caller stores or keeps it as the asm does |
| Q | `fsqrt` | correctly rounded at the precision (`f32::sqrt` at PC=24) |
| T | `fsin`/`fcos` (`__CIsin` 0x53f3b0, `__CIcos` 0x53f3a0) | `math::trig` (`X87Ext80`: 64 significand bits, 66-bit Pi reduction, `|x| >= 2^63` unchanged) |

- Precision control rounds arithmetic only: `fld`/`fst` of a double is exact. The x87 exponent range exceeds f64's;
  `round24` stays unbounded within f64, so check any new chain whose values can leave about 1e±308.
- Follow the asm's operation order, not the C++ expression (MSVC reassociates). An SSE result stored to f32 before
  an x87 part is a rounding point.
- SSE NaN and infinity: `math::sse::{add, sub, mul, div}` return the quieted NaN operand (right one first) and
  `0xffc00000` for invalid operations. Use them where an operand can be NaN or infinite.
- `rsqrtss`/`rcpss` are 12-bit table approximations: `math::rsqrt`, `math::rcp` (tables measured on the reference CPU).
- Comparisons copy the asm's branch sense so NaN goes the same way: `!(a > b)` is not `a <= b`; `comiss` + `jbe`
  is taken when unordered (`math::le_or_unordered`). No `f32::clamp`, `min`, `max` on values that can be NaN.
  `math::abs_by_subtraction`, `math::sign` copy the asm forms.
- Float to int: never `as`. `fpu::trunc_i32` (`cvttss2si`) gives `INT_INDEFINITE` (`i32::MIN`) for NaN and out of
  range; `math::ftol::trunc_i64` is `_ftol2` (0x70c2c4, low word of the int64).
- Constants keep the exe's bit patterns (some pools differ from the literal, e.g. 0x3d4cccd0 for 0.05). A punned
  word (float bits in an int) stays `u32`; build floats with `f32::from_bits`.
- Default NaN sign: an arm64 host makes `0x7fc00000` where the original wrote `0xffc00000`; a comparison accepts
  "NaN for NaN" only at a named site, never as a blanket tolerance.
- Stack residue is behaviour. Callees that leave arguments on the stack feed the next call: the slot-12 identity
  getter (0x519c00, `mov eax, ecx; ret`) keeps its pushes for the following `ComposeA`; `MB560` (0x51b560) and
  `ComposeA` (0x51b4c0) are thiscall `ret 0xc` with three arguments, some callers reuse earlier pushes, and
  `CSolid::E43Vf6C` leaves three words for 0x51b4c0 (the only argument-word reuse on drive2 attempt 5: 4 a step).
  Unwritten lanes (a w lane after a three-float write, then a four-lane `CopyFrom`) hold stack garbage; the
  recording compare excludes those words by name ([verification.md](verification.md#masks)). A direct Rust call
  (`rbr_step::enter`) writes no call words (2026-12-09): gate, five drives and school sweep unchanged without them,
  so no recorded run reads them; an unrecorded path that reads one sees other garbage than the original.
- Residue rule: a stack word the original reads without anything having written it in the step is
  `rbr_step::RESIDUE` (0), held and per call. 0 because a lane of 0.0 makes no NaN, infinity or denormal in lanewise
  arithmetic; it changes only words that carry garbage. Evidence for each site: a build that filled the word with a
  NaN changed nothing but the words below on drive2 attempt 5 (aids off, on, `--damage realistic`). Sites:
  - `CPassenger::Step`'s walk point, lane 3 (`physics_core/passenger_step.rs`): `MB560` copies it to car `+0x8ec`
    (`STALE_CAR`), which is 0 in the recording too.
  - `E38Ops::M_C1A0`'s relative velocity, lane 3 (`collision/solver.rs`; `PlaneDiff` writes three lanes): the slip and
    the impulse carry it to car `+0x8c`, `+0x9c`, `+0x14c`, `+0x1cc`, `+0x22c`, `+0x33c`, `+0x34c`, `+0x161c`
    (`STALE_CAR`) and wheel `+0x6ec` (`HEAP_WHEEL`), nothing else.
  - `E09Vec4::Sub`/`E21Vec3::Add` out.w, `E33MakeEvent`'s data[15] (stays in the event pool), `M3DD30`'s frame lane
    `+0x6c`: reached every run, reach no car or wheel word.
  - `CCar::Xform68E0`'s (`to_world`, `step/wheel/step.rs`) out.w (`f + 0x1CC`): the wheel frame never writes it, and it
    holds 0 on the recorded drives (drive2 3000 steps: every `dead_bits` 0x0, the signal's word 19 0x0).
  - The respawn countdown (`CCar::Vf98x`, `car_body/layout/car_calls.rs`, `run_countdown`): the drive-line sample, the
    probe and the vote's output are written in three lanes and read in four (the vote, `Normalize`, the hit's copy,
    slot 97 `Vf180`: car `+0x14c`); lane 3 of each is `RESIDUE`. Slot 97's basis `b` lane 3 (`respawn_pose`'s `b_w`:
    the pose frame's `+0x3c`, never written) is `RESIDUE` too: a NaN fill there changed only masked words on drive2
    attempt 5 (aids off full PASS, aids on time card equal full; the branch runs once there, holding `0xc48fa0d3`;
    ap-awd-wet never reaches it). The countdown also read `CollideWork`'s 0x499e90
    return slot (the word at `StepForward`'s slot-0x74): that call leaves it unwritten (drive2 step 19211 differed
    when the frame's `0xfeed2000` stood there).
  - Payload and block words the original never writes are filled `RESIDUE` before the emit or call on the runner
    (`fill_residue`): `Assist8DF0`'s seed block `+0`, `+0x1c`, the car step's emit payload word 0, `Snap9360`'s first
    16 bytes, `SimF950`'s and the body state's words 1..3, the mounted state's words 1..3, DampingCollision `+0x08`,
    `+0x40`, the contact hook's offset lane 3, the mounted pull's gap lane 3 (`MountedPullHost::gap_lane`).
  - Three-lane walk rows' lane 3 (frames slice step 0 evidence): the wheel's `WalkVec::walk_vector` staged row
    (`step/wheel/step.rs`), `CarWalk`'s scratch row (`step/car_body/car_calls.rs`) and the hinge `D860Host::carry` row
    (`step/entities/hinge.rs`) each write three lanes and carry four. NaN-filling all three lane-3 words at once
    changed nothing: drive2 attempt 5 aids off bit-identical (gate quick PASS), ap-awd-wet bit-identical
    (40392/40392), aids-on output identical (time card and state lines; timing counters aside). Lane 3 is `RESIDUE`
    at all three.
  - Still the stack's: the detach locals (`SimFD00`, `StepBig`: the event's unwritten words, the to-world outputs'
    lane 3; no detach on drive2), `CWheel::Vf28`'s payload (does not run in a step), `UpdateMrr`'s block word,
    `Unk94d0`'s remainder lane (not reached on drive2).
- Residue candidates, settled (a build NaN-filled all of them at once and changed nothing: drive2 attempt 5, ap-awd-wet
  40392, ap-fwd-gravel 19353, ap-rwd-gravel 45485 and the tarmac drive to step 48000 all bit-identical; each site was
  reached in those runs). Dead, their reads deleted: the probe-miss `normal` and `point` (`ground_probe`'s early return;
  the miss's contact is all zero), the slot-80 responses' lane 3 (`force_pass.rs`, `contact.rs`: `RESIDUE`), the walks'
  `point_mid`/`edge_mid` lane w before a write (`RESIDUE`), `cast_ray`'s start lane w (`RESIDUE`), the picked-contact
  store at `PROBE_MESH_OUT` (deleted), the held dummy's box corners lane w (`RESIDUE`). The three-lane walk rows' lane 3
  (above) stood NaN-filled in the same run.
  - The wheel probe's eight ray objects (`PROBE_RAY_BLOCKS`, the E46 collect's record slots): their array constructor's
    seeds and destructor's clears were filled with a NaN, which changed nothing on the five drives; deleted, the
    eight runs of each stay counted.
  - `E36Collect`'s box input half extents lane 3 is not a candidate: the box test reads x, y, z only.

## Memory and porting rules

- Ports are pure functions over typed values; raw offsets and `Mem` only in the subsystem's `layout.rs` or
  `layout/`. `Mem` panics on an unmapped byte; a skipped read or a write outside the recorded windows is caught only
  by reading the asm.
- Block copies use `Mem::copy` (a `memmove`, read then write) or `Mem::copy_words` (forward `rep movsd`);
  halfwords `Mem::u16`. On pages they are one range check and a word loop (tanner boot: 7 % fewer instructions).
  The page marks stay: with unmapped reads as zero only 1178 of the tanner boot's 13000 steps are equal.
- Grep `src/` for the address before porting: a ported function is called, not copied (pure math in `src/math/`).
- Another subsystem's callee is called through its typed function when it has a `ports.csv` row, else it is a host
  method (one per callee, address in the doc comment). A subsystem's own functions are ported, not hosted.
- The `ports.csv` row goes in the port's commit. No rows (no records): 0x51c810, 0x51be56, 0x51bf3c.
- The asm decides, not the C++: where the reconstruction has a bug (uninitialised arrays in the E38 ray worklist,
  indeterminate scales in `E36Collect`), port what the original does.
- Dispatch slots and signal emits go through a host trait in the original's call order; tests check that order.

## Exe data

The boot maps the 1.02 exe's `.rdata` and `.data` as zeros and over them the words a run reads before writing them
(`rbr_formats::exe_data` with the season table, the renderer's and the tyre sound's tables), no `.text` or patch
array; NGP callees and boot settings are in [ngp.md](ngp.md) (no exe code mapped; the load budget is NGP's 1500).
The words come from `exe-reads` builds (`cargo build --release -p rbr-standalone --features rbr-physics/exe-reads`, a
run with `RBR_EXE_READS=FILE` writes them; `scripts/gen-exe-data.py --reads FILE --write` merges them into
`data/exe-words.txt`): drive2 attempt 5 and 140 autopilot boots (8 retail cars, 16 stages, weathers, damage, a
championship stage). A port that reads a word not listed reads 0: rerun the sweep after porting new exe reads.
- A run reads only the virtual-table slots it calls, so the generator takes every virtual table whole
  (`whole_vtables`): the 937 the code installs (their addresses are `.text` operands) and each one a listed word lies
  in. A part coming off (`StepBig`, 0x522100) stopped the physics with `unbound 0x0` while `CMountedRigidBody`'s table
  (0x73e62c) had 9 of 95 slots and its scratch's (0x73fb6c) none (El Cubilete).
- A replay is a sweep over its drive: an El Condor drive (RSF Audi quattro A2, `--tyre 3`) differed at frame 0 on the
  tables alone until merged with `--reads` (`viewer --replay` on an `exe-reads` build): the tyre class of tyre 3
  (`g_e09CloudTable` 0x7c12f0) and the fence types 2 and 5 (`g_fenceTypes` rows, 0x7d81fc, 0x7d8288) had not been read.
- Instruction operands are decoded only for captured-memory validation.

## Store seam

The standalone gameplay adapter samples a typed `CarState`; backend memory reads, gear lookup, tyre-noise attribution
and control encoding stay in `rbr-standalone/src/physics/layout.rs`.

One physics code over two storages. A subsystem's store trait names its layout's load and store groups; `Mem`
implements the ones that need it with the layout's bodies, a view over the typed state is the path a step runs.
Sequence functions are generic over the trait, never `dyn` (the VCU's, the tyres', the drive's and the engine's sequences take their views concretely).

| Trait | File | Implementors |
| --- | --- | --- |
| `store::Raw` (supertrait: words, `mem()`) | `store/mod.rs` | `Mem`, the views |
| `DamperBlocks` (the struts have no store trait: `StrutView`'s inherent methods) | `spring_damper/store.rs` | `DamperBlocks` on every `Raw` (`spring_damper/layout.rs`) |
| `DriveBlocks` (the VCU has no store trait: one unit, `VcuView`'s inherent methods) | `vcu/store.rs` | `DriveBlocks`: the drive's typed state (`DriveRef`), on `VcuView` and `DriveView` |
| (no trait: `TyreView`'s inherent methods, handle `TyreId`) | `tyre/layout/typed.rs` | `TyreView`; the callers' blocks: `tyre/layout/kernels.rs` |
| `WheelStore` (by `Slot`; the image's words as default methods) | `wheel/layout/store.rs` | `Mem` (`wheel/layout/fields.rs`), `WheelView` |
| `CarStore` | `car_body/store.rs` | every `CarFields` (`car_body/layout/car.rs`): `Mem`, `CarView` |
| (no trait: `DriveView`'s inherent methods, one drive, no handle; `word`/`set_word` for the index arithmetic) | `engine_driveline/layout/drive_typed.rs` | `DriveView` (over typed storage, or per access on the image) |
| `EngineTables` (every `Raw`; the engine's records load/store through `Raw`) | `engine_driveline/store.rs` | every `Raw` (the blanket impl there): `Mem`, `EngineView` (`layout/engine_typed.rs`) |
| `RigidStore` | `rigid_body/store.rs` | every `SolidWords` (`rigid_body/layout/mem_store.rs`): `Mem`, `SolidView` |
| `CoreStore` | `physics_core/store.rs` | every `CoreFields` (`physics_core/layout/mem_store.rs`, `layout/typed.rs`): `Mem`, `CoreView` |
| `HingeStore` (by `EntityId`, no `Raw`), `EntityStore: Raw` | `entities/store.rs` | `SolidView` alone for `HingeStore` (`entities/layout/hinge_state.rs`: the body's `Solid` and `Hinged` fields, the entity's definition, key and grid by id; only the link flag stays by address, the car's state words, the car's `CarOwn`), `layout/store_mem.rs` (`Mem`) for `EntityStore` |
| `StageStore` (the drive line, the material table and its sheets) | `stage/store.rs` | `Mem` (`stage/layout/queries.rs`), `StageView` |
| `Words` (the NTweak walk, the definitions' and setups' constructors, `Heap<W>`, `ApplyHost<W>`) | `store/records.rs` | `Mem`, `Records` (the walk's records) |
| `CollisionStore` (by address; every method defaults to its body over `Raw`) | `collision/store.rs` | `Mem` (`collision/layout/mem_store.rs`, the image-only ones), `CollisionView` (`layout/typed.rs`, the held words and the stage blocks) |

- Simplification pass, solids (`simplify/solids`): `HingeStore` is the first solids port off the address (the word-offset routing of `SolidView`). What still needs `SolidView`'s `Raw`/`SolidWords`: the row, out and `this`-relative pointers of the original's ABI (`RigidStore::row(at)`, the frame scratch the runner owns), the car's and the damage handler's address-keyed homes (`CarView`, `CoreView` implement `SolidWords` too), the boot's `Mem` constructors (the poison build), and the link flags keyed by address. Readers between steps (`awake_bodies_held`, `step::read::scenery`) take a body by its `EntityId` (`Body::of_entity`).
- Retired from the image (the struts, the VCU, the tyres, the drive, the engine, the car's own words, the wheels, the collision's boot state, its event records (the 128 pool events, heap events, the free list and the solver's list, held typed by address; an event as a frame node is read through `SolidWords::record_word`), the stage's collision blocks, and the entity world's held words): a subsystem whose
  `Typed::retired()` ranges are its owned words is never lowered (`Typed::lower`/`CarTyped::lower` skip it; nothing
  lowers at boot either: `UpdateMrr` runs on the held state). The boot's handover (`Runner::set_typed`, S7c-4)
  captures the pointer globals (`exe_view::Singletons`), checks the exe's static data, and replaces the image with
  the constant blocks alone (`store::const_blocks::ConstBlocks`, read-only, named per owner: the car's member words
  and its engine's exhaust word `+0x818`, the flow object's, the bodies' `+0x5c` vtables, a mounted body's state, a
  car body's definition and state owner, the contact hooks' vtables and the collect extents (the NGP collision
  system copies and the wall's root node are stage blocks since T1); `const_words.rs` in `car_body`, `entities` and `collision`
  layouts). After it a read outside them, and any write, panics in every build; the boot stack is gone too (the
  mounted pull and the detaches stage nothing: their frame lanes nobody writes are `RESIDUE`). Readers between steps
  (`step::read`) take the typed state or the constant blocks (`State::consts`), in the handover's scopes
  (`Runner::with_held`). `poison` still guards the boot (its construction and `UpdateMrr`); its image comparisons
  (`defs::checked`, the stage view's) skip after the handover. The frame record (`step::read::frame_bytes`, also
  the recording compare's words) is the boot's car and wheel spans (`Typed::frame_boot`, taken once at
  `Typed::finish_boot`) with every typed home's words laid over (`image_words`/`state_image_words`, the same encoding
  as their lowers). The tyre lab's footprint capture (`tyre_probe_image`, `--tyre-image`) is likewise the spans the
  handover keeps when asked (`Runner::keep_tyre_image`; the tyre setups from the definition blocks) with the held
  tyres, wheels, car words, atmosphere and setups laid over. NSD1's three NGP words are `CarTuning::sound`. The
  drive's and engine's per-call image path (held `None`) remains for tests and unheld readers only; no step runs it.
  Held since S7b-1 (each with its range retired): every solid's sampled/tweak-b dirty, ring tail and key (`+0x30`); the
  hinged rate dirty (`+0x408`); the wheel's own state (orientation, matrix); the core's counter dirty; the brake wall's
  leaf collector; the CarBody state flag and bounds; the contact rows' composed points; the fence groups' `+0x3c` (the
  `Fences` map); the hinged and mounted bodies' walker marks (`+0x4/+0x8/+0x20/+0x24`, the frame nodes of a walk).
  Held since S7b-2 (boot constants, each retired): the car's collision grids whole (bank ids 0-9 in
  `CollisionTyped::car_grids`, re-lifted at `Typed::at_boot` after setup adoption moved the hinged grids;
  their pointed-to arrays are stage blocks like the bank grids'); every entity's two frame objects, state
  vtable and (bodies) state-owner words in `Entities` (a hinged or mounted body's four walker-mark words
  stay in its marks cell; `node_at` delegates to `frame_at`); the wheels' state diagonal and gate and aero
  arm in the held wheel state; the replay stand-in's state word on `Typed`.
- A calls trait takes the store as a parameter defaulting to `Mem` (`ForcesCalls<S = Mem>`); clashing names use UFCS;
  what a trait does not name yet goes through `Raw`. Generic sequences sit outside the layouts
  (`rigid_body::{solid_rows, solid_contacts, solid_window}`, `physics_core::{step, contact_loop, passenger_step, pose,
  emit, mounted, accumulate}`, `entities::hinge_step`, `ntweak::plan`, `collision::{solver_pass, entry, events,
  body_contact, grid_edge, mesh, wall, body}`). `object!` (`store/layout.rs`) tables an object once (struct, `Field`
  per row, `lift`/`lower`, `word_of`); `store::car_objects` lists the car's.
- Stay on `Mem` (the image): constructors, setup copies, `load` and the stage's load (image construction); code
  writing at computed addresses in the original's stack frames (detector walks, `notify`, `prof_calls`,
  `collide_init`, detach events, `build_hinge_axes`); rigid_body wake, sleep, `Vf158` (`FilingHost`); NTweak apply and
  parse; the collision event pool and free list, grid construction, `brake_wall_contact`; the entity walks' marks
  (`+0x4`/`+0x20`, serials), tree links (`+0x48` first child, `+0x10` sibling) and exclusion sets (`[count,
  members...]` arrays from `E43_ExclA000`; a member is removed by `exclusion::remove_exclusion_at` when a hinge
  breaks); the `.col` tree, mesh grids and water meshes;
  props. The wheel step (`wheel/layout/step.rs`) runs on locals with value calls; its `StepCalls` impl
  (`rbr-step/src/wheel/step.rs`) keeps the original's frame as scratch for the callees still run by address (the
  vtable slots and NGP wrappers, the signal emits, sin/cos, the boot transforms). The point velocity, the table
  lerp's sector pick, the blend coefficients, the segment/box queries (centre and half extents as values) and the
  tyre-particle payload (built as a value, its unwritten lanes `RESIDUE`) run with values; the probe's kernel
  collect, edge tests and sweep still stage below its frame. The
  probe and its callees now go direct: the table lerp, the blend (the tyre's `BlendTable` plus the blend ops), the
  contact pick, the ray block and refresh, the spin cross, the carcass edges, the edge forces, the top mount, the
  hub torque, the world compose and to-world, the mesh ray, the box and segment tests, the edge sweep and the
  entity collect (the last five through `collision`/`physics_core` helpers reusing their hosts), the binary load
  and the setup copies; the boot strut shares one `refresh_in` with the step, and `M3B900`'s binding is gone.
  The tyre step's no-contact path leaves the sticking load (`+0x2c`) unwritten, so the impl zeroes
  it first (dropping the zero diverges, drive2/5 step 18959; `frame-reads`: 418 of 8328 wheel steps read the zero).
  The step's direct calls assert that the car's state is held and that NGP's strut and tyre steps run: their
  fallbacks (host calls of 1.02's or NGP's bindings) never ran on a recorded drive or a test and are gone.
  `edge_forces` leaves its torque argument as given. A fourth lane the original takes from an unwritten stack word is
  0.0 (`RESIDUE`). By-address calls whose target is one fixed function instead run the callee's port, sharing one
  `*_at` function with the binding: non-leaf callees first write the call's words (`enter`), leaves only count the
  run (`ran_direct`). A direct call runs no binding frame, so nested calls the original placed below the callee's
  frame take the original depth as a parameter (the collide passes' solid walks thread it through `Solids`).
  A binding is deleted when no source calls its address and the 1.02 exe holds the address in no table
  (`data/call-survey.md` A1: a slot read from the image can still reach an address an exe table holds).
  In collision and entities the calls that only needed a stack pointer to be placed take none: their
  impls hold the binding's entry `esp` and place each call at the original's offset. The calls that pass addresses in
  the caller's frame still take `sp`, and so do those one method serves from several frames (the body walks'
  `transform`, `grid`, `append`; the event bodies' `transform`). The collision helpers'
  calls take and return values, their impls staging the vectors in the original frame's slots: the collect
  (`CollectHost`: grids, transforms, cells, lengths), the wall queries, the event's impulse (`EventImpulseHost`, one
  `Impulse` from the solver to the bodies), the point velocity, the contact row's compose and the solver's event
  (`ImpulseHost`). Still by address there: the event bodies' query (`EventBodyHost`) and the two body walks.
  EdgeEdge, the segment sweep and the cell query take and return values (`EdgeEdgeHit`, the sweep's distance and
  tags; the binding stages the sweep's box and heads in its scratch and writes the hit's words in the sweep's order),
  and the contact walks' host calls that placed only take no `sp` (`GridContactHost`/`PairContactHost` minus the
  entity ops and slots). A frame whose slots stay live across a nested call keeps its entry threaded (the body
  walks, the box and edge tests, the solver event chain, the make-event payload): a fresh `call_esp(0)` placement
  would stage the nested call's scratch over the live slots.
  The solver passes run their callees directly (clear, refresh, correct, due events, the solve; the query bodies,
  the impulse, the rows, the result notify), as do the contact walks' grid copy, the force pass's and `BigB`'s
  collect, the vote's `BigA`, the rays and the material samples (their bindings stay for unheld bodies, vtable
  slots and the no-table case). The same in entities: the dummy's span test (`DummyCalls`), the
  ground's box probe (`ProbeCalls`), the fence builds (particle positions, the normalise), the hinge's impulse
  (`ImpulseCalls`) and the detaches (`DetachCalls`, `PoseToWorldCalls`, `MountedDetachCalls`: one `DetachEvent` with
  the pose before and after; `DetachSlots` gives each of the three frames' slots). The detaches' pointer locals are
  no longer written (stack only). Still by address there: `CollideInit` (its contacts overlap frame words that
  `InitFull` reads: `InitFull` has to take a contact value first; a conversion without that stopped the full drives
  at their first prop contact, where 3000-step runs passed) and the hinge's car path (`CarPathCalls`, five buffers).
  `CollideInit`'s queries, events and grid copy run directly, as do the detaches' move-to-cell, wall filing and
  quaternion multiply and normalise, the hinge's scale and grid-edge calls and the mounted pull's force pass. Unlink
  keeps its call (it answers with the caller's eax), the lookup twin its image fallback, and the car-body, vtable
  and signal calls theirs. No recording reaches `SimFD00` and `SimDA60`, the impulse's car call and break, `Clear480`'s detach or the cloth and
  segment pools' owned storage: those are checked by reading only. The same in physics_core: one calls trait per
  detector (`GiantHost`, `L1PenHost`, `L1CollHost`, `L2PenHost`, `L2CollHost`, `KernelHost` over the shared
  `EntityGates`; `PenCheckHost` and `CollisionRunHost` for the two passes) on boxes, cells and grids as values; the
  impl (`rbr-step/src/physics_core/detection.rs`: `Detector`, `Passes`) holds the frame and names each detector's
  slots. `Visit470` and `M4250` are ports called directly (`visit_walls`, `body_pair_detect`). The step, contact
  loop, mounted and refile calls take no `sp`. StepForward and CollideWork run their callees directly (the
  profiler, the penetrations, the solver passes, the contact-body advances, the detector and solver sweeps); nested
  solid calls re-enter at the original's frame depth. The L2 constructor runs directly, as does the grid sync behind
  `Vf40`. The detectors' vtable resets of their stack objects and the pair
  temporaries are no longer written (stack only). Every detector call ran on the five full drives. And in car_body:
  the edge probe (`EdgeProbeCalls`), the car's impulse and soften, the sampler's vote (`VoteCalls`, one
  `Option<Vec4>`), the countdown, the respawn pose and worker and the replay snapshot (`SnapshotPayload`) take and
  return values; their impls (`CountdownHost`, `SamplerHost`, `PoseHost`, `WorkerHost`, `SnapshotHost`,
  `Collide6000Host`) hold the frames. The countdown fills its vote's output lane 3 with the residue (it reaches car
  `+0x14c` through slot 97; drive2/5 step 19210); the respawn pose's basis lane 3 (`b_w`) is the residue too (see
  "Stack residue is behaviour"). No drive reaches the snapshot (its flag is never set) or the motion probe's vote:
  read only. The respawn branch runs once on drive2/5 and never on ap-awd-wet. The timekeeper record/update, the graph pushes, the gear request and gate tests, the body compose/to-world/edge adds, the seed nop and the car slot-12 getters run directly with no stack words. Still by
  address: the damage hit's calls (`DamageHitCalls`: its emit takes stack words and a heap block alike), and the seed. The car entries (the step, forces and controls, the members, the transforms, the assist and retire) take no caller's `sp`: each derives its frame from the host's call below its running frame, and the assist/retire models take their code and seed block as values (the block's words 0 and 7 are the residue 0; the binding stages them for the seed port).
- Virtual slots by kind: `entities::layout::kind_of` gives an entity's kind from its vtable word (`Body`: car, solid,
  car body, hinged, mounted, wheel; `World`: ground, brake wall, dummy, mesh, open and water alike), and
  `rbr-step/src/entities/dispatch.rs` answers a slot with a `match` on it in place of a call by address: 0x80 takes
  part, 0x88 is wall, 0x8c end step, 0x10c has grid, 0x110 grid active, 0x114 contact check, 0x118 grid. Which class
  holds what is from the vtables: the recorded drives miss receivers the old fast paths took without a call (wheels,
  the car body's grid), the car's 0x8c from the retire check and the school's water meshes. An unknown vtable
  panics. The ports ask by name, not by slot or target (`WakeHost` for the solver's wake tests, `ListTest` for
  `RegWall`), so these slots' bindings are deleted. Also by kind: 0x30/0x34 frames, 0xcc to 0xf4 contact slots,
  0x11c/0x120 boxes, 0x128 impulse, 0x138, 0x13c inverse mass, 0x140. The step phases (0x20, 0x24, 0x48, 0x54,
  0x58, 0x5c, 0x64, 0x6c, 0x98), window refresh (0x40), sleep (0x94), force/torque applies (0x70/0x74), name (0)
  and parent refile (0x158) also dispatch by kind; their existing ports keep the run counts and original call depths
  (drive2/5 84084/84084 and poison, aids 84084 steps). The body-list phases no longer fetch vtable targets;
  unsupported slots that had no port still stop. Still by address (`vtable_target`): the walks' child calls and the
  frame hooks. The collision system's slot 0 is a direct call with a
  vtable check. Ports dispatched without the original's frame read other stale stack in their nested calls: no
  recorded drive differs (final images word-identical on five drives, 2026-12-09), an unrecorded contact may.
- Typed allocations go through the stand-in allocator (`runner/heap.rs`: placement and log).

### Typed storage

- `store::typed::Typed`: `car: CarTyped` (`struts`, `vcu`, `drive`, `engine`, `tyres`, `wheels`, `own`, `collision`),
  `core` (one per world), `stage` (an `Arc`, one per loaded stage), `defs` (read only) and `solids` (with the hinged
  and mounted bodies' own words).
- The car's constant pointer words (set by the boot's constructors and `UpdateA720`, never written by a step) are captured
  once at boot into the subsystem that uses them, and step-time readers take them from there, not from the image:
  `CarOwn::def` (`car+0x34`), `CarWheels::pointers` (`WheelPointers`: wheel `+0x34`, `+0x7f0`, `+0x7f4`, `+0xf10`, `+0xeb4`),
  `DriveImage`/`EngineImage` (`def`, `damage`/`options`; `EngineView` serves the engine's pointer words), `StrutImage`
  (`owner`, `owner_id`), `TyreImage`, `VcuImage`; `CarTyped::body_def` answers `+0x34` of the car and its wheels for the core.
  Checked by logging every image read of these words over 400 steps of drive2/5 (a local experiment): only the frame
  record's span reads (`frame_bytes`: the `car+0x470` wheel list and the words inside its spans) still read them; the boot
  and the setup copies between steps (`seed.rs`, `copy_and_emit`) also stay on the image.
- The bindings always run on it: a step lifts it when nothing is held, runs on it and leaves it held (stale); they
  reach it through `Host::typed()`. The stage is lifted once (`OnceLock`), the definitions every step (setup, respawn
  and restart write them between steps); neither is lowered.
- Between steps: `Runner::image()` lowers a stale state (it stays held), `image_mut()` lowers and drops it (the next
  step lifts the writer's words), `snapshot` lowers, `restore` drops; the runs between steps (`notify_a_vector`,
  `Playback::emit`, `reset_strut_dampers`) run on the held state and mark it stale. A held solid's image copy follows
  each lower (else a word back at its lifted value stays unlowered: drive2 frame 920). Every reader and writer
  between steps goes through the gate (`Runner`'s image is private); with `poison` every image clone panics at a held
  word while stale, and at a retired word always ("Store seam"). A retired subsystem is not lowered by any of
  these (`Runner::image` included); its words come from the typed state. Per-step and per-frame readers (`layout::{car_state, accumulate_tyre_terms, drive_gear}`, live
  `poll`, the wheel force, the picture's strut pointers) read `Runner::with_held` or `Runner::unheld_image` and do not
  lower; live does not lower per answer: the body bytes, the SND1/FMB1 records and the particle payloads answer
  from the held state where it holds the word, else the unheld image.
- Readers outside the physics go through `rbr_step::read` (`rbr-step/src/read/`, a file per area): functions on
  `&Runner` that return plain values (the car's state, gear, engine and gearbox figures, tyre terms and
  temperatures, force feedback inputs, dampers, the picture's records, the dash, telemetry, poll, steer and trace
  inputs); `rbr-standalone`'s live play, autopilot, rally, force feedback, telemetry and traces take those and hold
  no offsets. Inside `read` every reader runs on one `read::State` (`read/mod.rs`: the car, the typed state the
  runner holds, the unheld image): its car, wheel, tyre, strut, drive and engine accessors answer from the typed
  state where it holds the value, else from the image through the subsystems' `layout` readers. Only the body bytes
  (by lowering, on their way out), the SND1/FMB1 records, the particle payloads and developer tyre-image
  captures still lower into the runtime image (`frame_bytes` lowers the not-yet-retired subsystems through
  `runner.image()` and lays every retired subsystem's owned words over from the typed state
  (`CarTyped::image_words`: the struts', the VCU's, the tyres' state words, the drive's, the engine's and the wheels'; the
  spans read behind the gate, `Runner::frame_record_image`); `sound_record`, `fmod_block` and
  `particle_state` answer from the held state where they hold the word (the engine noise payload, the drive
  word gaps and the damage, sensor and lamp blocks stay on the unheld image), and `tyre_probe_image` lowers
  the tyres and the wheels explicitly for the complete binary footprints). Checked by equal picture records, telemetry,
  steer and event files against the build before on two recorded drives, and live
  `presentation_records_match_the_lowered_image_at_every_frame` (the SND1/FMB1/particle records against an
  explicit lower) at every frame. Still on the image in `rbr-standalone`: the
  boot, `handles.rs` (the boot's exe tables), the headless image compare and tests.
- The tyre lab's text probe reads held frames and unheld material words through `rbr_physics::step::read::tyre_probe`;
  `tyre_probe_image` lowers the tyres explicitly (a step never lowers them) for the complete binary footprints. Probe, footprint, sidecar and frame bytes are equal
  to the previous build on 9000-step snow, tarmac and gravel autopilot drives (2026-12-10); the held/image capture test
  passes under poison and covers the step/frame dump intervals. Outside-physics burndown: 60 image reads, 26 `Mem` parameters, by file (`boot/mod.rs` 36/5 and `boot/hosts.rs` 2/16 and
  `handles.rs` 6/3 at boot, `headless/image_hash.rs` 0/1 the image-hash compare tool, `live/tests.rs` 16/1 tests; no runtime reader).
- The boot's `CCar::UpdateA720` is two runs in its frame: the setups' adoption on the image (`Runner::adopt_setups`,
  nothing held), then `Typed::at_boot` (the constructors' state, `CarBoot::new`, and the definitions as adoption
  leaves them, a staging snapshot of the definition store) held (`Runner::hold_for_boot`, poisoned like a step's) and `UpdateMrr`
  (`Runner::update_mrr`) on it: no lift, no lower. Its attaches set each pointer in its typed capture only
  (`step::car_body::attach`: the handler `car+0x9f4`, the drive's damage block `+0x170` (the car's sensor block
  `car+0x620`), the engine's options `+0x48`, the wheel's record, fade and wear); the frame record lays them over
  (`CarTyped::pointer_words`), and readers take them from the captures. The handler is built from its
  writers (`DamageHandlerOwn::built` from the constructor, the reset or the carried words and the level, no read of the image's span; its words other homes hold released at their attach); the options from the
  attaches (`DamageOptions::attach_engine`/`attach_drive`). Then `ngp_init` on the held car: it drops the staging
  snapshot first (`Typed::drop_mrr_defs`) and captures the final ones; `finish_boot` takes them and recaptures the stage blocks (`ngp_init`
  writes the material manager's entries). Equal to the old lift/lower path on every typed field over maps 11/54/41,
  every car on 54, four damage levels, fresh and carried damage (2026-12-15).
- `CarBoot` holds the constructors' state (`construct_car`'s and the subsystems' zero-filled defaults, loaded
  definitions and setups); `UpdateMrr`'s neutral packet, wheel refresh and damage wiring run on it. NGP's init
  updates the typed drive, engine and tyre state from the typed captures, with no image mirrors (`car+0x148` through
  the entity table); `car+0xfe8` stays an image word (not a mirror); `car+0xfec` is the drive state's engine speed. No
  `CarBoot`-owned state is read by the constructors, NGP init or the finalized definition capture (`Defs::capture`): guarded
  equivalence before/after init over four NGP slots, four damage levels, seven tyre choices and fresh/carried damage,
  including hub/top-mount/steering damage and tread wear (`boot::tests::the_car_state_reads_no_owned_word_with_fresh_and_carried_damage`).
- Views compose: `with_defs`, `with_core` (the car's clock, `CarFields: CoreFields`), `with_solids` (car, wheel,
  collision, core); an address a view does not hold (another car, a prop) is the image's.
- Readers outside the bindings during a step (NGP's wrappers, the hinged and mounted bodies, `CCar::ToWorld`) use
  `rbr_step`'s accessors: `vcu::unit_of`, `wheel::read_wheel`, `engine_driveline::on_drive_in`,
  `on_engine_in`, `car_body::{on_car, read_car}`, `physics_core::{on_core, read_core}`,
  `collision::on_grids`, `rigid_body::{on_solids, with_solids, solid_word, set_solid_word}`; and `rbr_physics`'s on
  `Host::typed`: `tyre::layout::car::read`, `stage::layout::on_stage`.

### Calls between bindings

- `Runner::call_at` runs a callee as a plain call (`Runner::call_plain`) when its binding is a leaf (`runner/leaves.rs`,
  from `scripts/leaves.py`: no host call, nothing of the stack but its arguments) or passes exactly the words the
  callee pops (`Runner::stack_words`, learned per binding); watched emits and tyre steps always take the host path
  (`NOT_DIRECT`); `Host::call_direct` skips the call's words where the callee reads only its arguments.
- Callers on held state skip the call's words and sometimes the call itself where no later reader reads them (the
  residue rule above; evidence: the recordings stay equal with the words filled with a NaN, and the gate): `crate::enter`
  (call's words written, run counted), `crate::enter_leaf` (not written), `Host::call_in_place` (the binding in a frame of
  its own, none of the call's words), `Host::with_image` (a Rust port with values on the image), `crate::step::call_trivial`
  (the slot-12 getter 0x519c00 (eax `this`), the slot-13 getter 0x519c10 (`this + 0x1c`), the empty hook 0x52f480, the
  `ret n` stand-ins whose eax no caller reads; it takes no sp and no arguments, and any other target panics).
- Host calls by address are gone (2026-12-16). The slots the step still reads and calls, each with every value the
  exe's `.rdata` holds there for the classes that reach it (all twelve entity vtables, `kind_of`'s ten plus `CEntity`'s
  and the `CEntityFrame` ones; dumped from `RichardBurnsRally_SSE.exe`):
  - vtable slots 0x30 and 0x34 of every entity class: 0x519c00 and 0x519c10 (the identity and old-frame getters);
  - slot 0x44 of the state at an entity's `+0x38`: every constructor leaves the `CBase` state there (0x73cc6c, slot
    0x44 0x52f480, the empty hook); a class's own state is elsewhere (car `+0xa00`, wheel `+0x3d0`, solid `+0xe0`,
    car body `+0xd0`, hinged `+0x3d4`, mounted `+0x3d4`), whose slot 0x44 is 0x4eb6a0, 0x529a50 and 0x52f480;
  - slot 1 of the scratch at an entity's `+0x5c`: `CEntity`'s scratch (0x73cbb4, slot 1 0x519b80, a `ret`);
  - the four telemetry calls, fixed `ret n` stand-ins; the damage functors, the 27 of the original's table
    (`FUNCTORS`), all of them ports (`functor_at`); the contact hook's slots 1 and 2 are the damage handler's
    (`E36DamageOps`, the one hook class the game's loaders set at `+0x3cc`: not proven from the exe, the placement
    word is the loader's).
  `call_trivial` answers the getters, the empty hook and the `ret`s and panics on any other target, as do the damage
  functor and the contact hook of another class. The caller's stack addresses still matter in one place:
  `collision/bodies.rs`'s VfCC corner cache keys on the entry sp and the run count (`Host::entered`).
- Where the callees are direct: the VCU's calls of the drive, engine and car (`vcu::VcuCallees`), its light setters and
  slip query; the car's `Get4540` and `SetDirty`; the wheel's calls of the tyre's setters, relaxation and tail getters,
  the strut (NGP's spring step, `GetName`) and the tyre step (NGP's wrapper, `ngp::tyre_step`; its term through
  `Host::tyre_stepped`); the wheel binding's own calls (`wheel::call_wheel`); the wheel step's `Fwd6DB0`, `Fwd6DD0`,
  `Fwd43C0`, `GetA48`, `SetA1C`, `AddADC` (`car_body::on_held_car`); a solid's gate `CSolid::E43Vf80`
  (`rigid_body::solid_gate_direct`); `E43Vf70`/`E43Vf74` from the wheel, the car's drag and the gravity pass while the
  flush gate is clear (`rigid_body::accumulate_direct`); `Vf81x` from the force pass and the hinge solve at the call's
  esp (`contact_vote_direct`); `M_D760X`'s material samples on the held stage; the hinged body's own bindings from
  `SimF950` etc. (`entities/hinge.rs`, `enter_hinge`); `SetDirty` (0x52f450: `m_dirty = 1`) from `M3DD30`, `M3B900` (the
  wheel's four reals' dirty words held: `CarWheels::set_dirty`) and `SimF950`; leaf math (`collision::{copy_vec4,
  length}`). Host calls remain for `CWheel::E43Vf20`/`E43Vf6C`'s jumps, `WorldCompose`, `ToWorld` (untyped walks whose
  calls in place would land elsewhere on the stack), `CopyCF30`, `M3D030` (boot's first step only, before the car's
  lift), `E45_M1980`, `ResetOutputs`/`UpdateAndReset` (`CWheel::Vf28` never runs in a step; `Runner::reset_strut_dampers`
  is the held reset), `VfE070` (writes the definition) and the hinge's walks and detaches.
- Entities' matrix and pair-walk ops (map in "Entities"): `entities::{compose_a, compose_b, mb560, fetch_x, fetch_y,
  copy_blocks}` (`rbr-step/src/entities/matrices.rs`) carry rows as `Vec4` values in and out, with the receiver and
  the destination's address (named only for the passage test's range); no call, no frame, no `Mem` clone. The walk
  models every passage on held state (inventory: no back-out on the recorded drives); an unmodelled passage panics.
  `Combine` is a direct `store_pair`. The tree walks run as Rust calls at the call's entry esp
  (`entities::walk_at`, `EntityWalk::{Gated, Integrate, PreOrder, Name}`: `CEntity::Vf40`, `E43_Walk1F0`, `E43Vf20`,
  `Vf48`, `Vf58`, `Vf5C`, `Vf64`, `Vf6C`), `CBody::CState::Unk44` (`collision::reset_state_at`),
  `E38RaySeeds`/`E38RayClear` (counted runs on the values that replace the grids) and `CollideInit` (`entities::collide_init`).
  `route_pair_grids_at` (WB410) stays a boundary entry at its caller's `sp`.
- The cell grid: `E45_M40C0` reads `LookupTwin`'s link from the held `CellTable` (`collision::held_cell_link`; a cell
  with no link block yet goes through the binding, which allocates through the stand-in and fills the held slot);
  `E45_M40C0`, `E45_M46A0`, `M_D760X`, `CColGrid::SyncGrid`, `E37GridOps::M6610` and `CLink::Unlink` (0x47d160) run in
  place on held state (`collision::call_grid`; `SyncGrid` declines only over 127 edges, `M6610` only a one-point
  source). `CellLinks` (`collision/layout/cell_links.rs`, beside `CellTable`) holds the cells' lists and bodies' cell
  links as records of three words (next or first, previous or last, the cell or the count) from their first write,
  keyed by address (the boot's are the typed state's alone, those filed later lowered where they differ from the image); the list code is `car_body::links::Links` (`HeldLinks`)
  in the original's write order (`CBodyLink::Unlink`/`CLink::Unlink`, `MoveToCell`, `CCar::AppendA980`). Registration
  (`LookupTwin` + `AppendA980`) is `collision::register_cell_direct`; `E45_M40C0` returns its four cells as values
  (`collision::box_cells_direct`), `E45_M46A0`'s best hit is a value (`sweep_edges_of`) but its out-pointer result
  object stays (the wheel probe reads it). Not typed: a link's fourth word, a head's spare word, the registration
  zones (no site in the step).

### Per subsystem

Evidence for every row: drive2 attempt 5 held (84084/84084), the poison build (and `round_trip` on the snapshots, retired).

| Typed state (storage) | What is typed | On the image, why |
| --- | --- | --- |
| Struts, `spring_damper::strut::Struts` (`RefCell`, per run), retired from the image (not lowered, gate-poisoned permanently) | controller mode, latch, signal; effective dampings; fade pair; NGP diagnostics (strut scratch `+0x30..+0x38`, wheel copies `+0xe80..+0xe90`); the frame record lays them over from the typed struts | definition, headers, pointers (definition/state/fade pointers, the state's owner and the wheel's index, the name word) and the out pointers (the binding writes them); the definition's setup copy |
| VCU, `vcu::layout::Unit` (`Cell`) | pedals, clutch, launch, slip, lockout, gear timer, cooldown; the drive's gear words through `DriveBlocks`; not lowered (the image keeps its boot words; the frame record lays the owned words over from `CarVcu::image_words`) | definition, pointers, owner car; CopyDef's maps, ReadPacket's packet (boot constructors and the boot image only) |
| Tyres, `tyre::tyres::Tyres` (`RefCell`, per run) | contact, patch, forces, slips, outputs, heat, soil, wear; relaxation, deflections, temperatures; not lowered (the image keeps its boot words; the frame record lays the state words over from `TyreImage::state_image_words`, the state object sitting in the wheel's bytes) | setup, pointers; the callers' words (`Locate`, `TyreClamp`, the friction curve, getters) |
| Stage, `stage::typed::Stage` (read only, `Arc`) and `stage::blocks`' `Blocks` (read only, `Arc` on `Typed`, watched) | drive line, material table, sheets; the `.col` image whole (tree, mesh objects, water/wet lists, brake-wall tree), the grid bank's populated grids from id 10, every collision mesh's face rows and shape record, NGP's three collision system copies, the wall's root node (`+0x64`, whose first word is also the wall entity's grid word: the entities do not own it), the material manager's entries, and the car grids' arrays (all in the one `Blocks` store with `Defs`; built as values by the boot where the stage load makes them and held read only by the boot store (`BootStore::hold`; the boot's route starts at the grid bank so the boot reads them there; `UpdateMrr` runs on them, from `Typed::at_boot`): `load_col` (the `.col` relocated, `AddCount` on its bytes), `load_collision_meshes` and `NotifyHost::store_grid` (rows, shapes, grids through `mesh_grid`), `set_wall`, `collision_copies`, and NGP's `stage_init` (the manager's entries: the physics files' words with the stage table's applied); the car grids' arrays are held where `load::emit_car_meshes` emits them (`CarMeshHeap`; the sample data at its own length, not the 512 bytes the capture took past it) and grid 9's shape record from the exe's constants (`load::mesh_params`); a captured grid's hit bytes `+0x688` are its one mutable part, held beside the car grids' in `CollisionTyped::bank_hits` (by value, so a snapshot clones them); `CollisionView`'s `Raw` serves a block-owned address from the blocks — a partial overlap or a write to a held block panics — and every other address, the frame grid copies included, from the image) | collision system and copies, per-query scratch (frame grids, ray objects, the mesh objects' own lists; no step path writes one on a held object — the view's write guard refuses it) |
| Wheels, `wheel::layout::Wheel` (field at a time) | refresh and axes pose, walk, probe, sectors, ground copies, spin, forces, flags, four reals' dirty words and values, knuckle axis, axle row, car force and scratch sums, last tag blend; not lowered and retired from the image (the image keeps its boot words; the frame record lays the owned words over from `CarTyped::image_words`; `tyre_probe_image` lowers them for a capture through the raw image) | pointers, damage record, reals' other header words and NGP's strut words. The probe's world words (the ray blocks, the world hub, axle across, probe direction, the hub velocity, the carcass edges) are typed fields now: their callees that still take addresses (`mesh_ray_query`'s segment and record, the sweep's and the edge sweep's segments, the kernel collect's centre and half extents) stage the values in the probe's frame scratch in the binding |
| Drive, `engine_driveline::layout::DriveTyped` (`RefCell`, per access) | lanes, pair, pack, bias, gear steps; locks, gains, ring, clutch and pair matrices, gear fields, wheel blocks; the state's car word, the worker step matrix/vector and the MatVec solution; not lowered (the image keeps its boot words; the frame record lays the owned words over from `CarDrive::image_words`) | definition, damage block (its functors, incl. the per-gear scale words), pointers |
| Engine, `engine_driveline::layout::EngineTyped` (`RefCell`, per word; a word store via `word_of`) | crank, pedal, heat, stall, misfire; radiator, coolant, turbo, boost, dampers, intake, cut flags, torque terms; not lowered (the image keeps its boot words; the frame record lays the owned words over from `CarEngine::image_words`) | option block (damage handler's, NGP's wrapper writes it), roll table and seed, `EngineNoise` payload (listeners read it at its address; the misfire output word stays with it, written through the view) |
| Car's own, `car_body::layout::CarState` (field at a time) | control update and kept controls, contact times, value cells (`CarStore::cell`), speeds, respawn, overload, assistance, the damage handler pointer (`+0x9f4`, boot-synced); not lowered (the image keeps its boot words, retired and gate-poisoned; the frame record lays the owned words over from `CarOwn::image_words`; the tyre probe reads the forward speed from the typed car) | pointers, parts, cell headers (`SetDirty`), `+0xaa0`/`+0xac0`, `+0x1600`/`+0x1610` (hinged bodies read them at their address) |
| Damage handler, `car_body::layout::DamageHandlerOwn` (the whole object by address, 0x3eb0 bytes, on `Typed`; its span retired; the host's handlers 1-3 held read only after it, `damage_host_neighbours`: `Slot1` reads a zone id past the table's 64 into them) | zones, damage floats, changed words, hit block, speech ring, wheel damage records, the carried-damage words; served by the car, engine, wheel, core and solid views' word and byte routes (byte routes matter: the damage functors touch handler bytes); the impact path's functors and hit-vector copies run on the caller's store, never an image clone; every reader goes through a view: the downforce's aero words (`+0x3db4`/`+0x3dbc`) and the mounted bodies' state words (`*(body+0x580)`, the same words) through the car view (read on the image they missed the functors' writes: ap-awd-wet diverged at 19212 and 25068) | every word another typed home holds inside the span, left out at the lift (one home per word): the engine and drive option blocks and the seed (`DamageOptions`, `+0x3aac`/`+0x3a18`/`+0x3de8`; `DriveView` reads and writes the drive block, the gear scales included, there only), the tyres' wear (`+0x3d04`), the struts' fade (`+0x3ce4`), the hinge link targets (`+0x3d84`, the hinged body words the break functors clear; one registered at attach is released from the handler with its value; the car view routes them) |
| Core, `physics_core::layout::Core` (`Cell`) | hit and pass counters, single stepper, substep and step counters, clock, step globals; never lowered and retired from the image (gate-poisoned permanently; no frame-record overlay: its words lie outside the car and wheel spans; `step::read::clock` reads it) | pointers, the counter's NTweak header, the solver and its event list |
| Collision, `collision::layout::CarCollision` | solver counts, all 64 contact and 64 offset rows, car grids' (ids 1-9) and the bank grids' hit bytes, the cell grid's header and slots (`CellTable`), `CellLinks`' records the boot filed; never lowered (retired and gate-poisoned: `CarCollision::retired`; the frame record lays the held link records over from the typed state, `CarCollision::image_words` — the bodies' links at `+0x160` are the collision words inside its car and wheel spans). Lowered still: heap events' body and partner words (the pool events' are retired with the boot state) and the links filed after the boot (their words are in no retired range) | rows' composed point `+0x40` (read at its address), body link, car grids' other words, events' other words, pool, free list (the props' grids are read-only blocks, the Stage row; only their hit bytes are here) |
| Definitions, `store::defs::Defs` (read only, watched) | decoded definitions, each a named-field struct of the words a step reads, found by the definition's address, lifted at the capture (`Defs::capture`, after `ngp_init`; the mounted ones at `at_boot` and `finish_boot`) and `checked` against the image under `poison`: `PhysicsDef` (the keeper's tail `+0x1608c..+0x16150`), `rigid_body::layout::Def` (every solid definition, the props' included), `CarDef`, `WheelDef`, `MountedDef`, `HingeDef`, the strut `Definition`, `TyreDef`, `vcu::layout::Def`, `DriveDefinition` (`DriveTables`: brakes, curve rows and tables, type and axle words), `EngineDefinition` (its exhaust rows and turbo blend tables included). No raw definition bytes are held: `Defs.guarded` lists the boot's definition ranges for the poison write watch, and `Defs.tyre_setup_bytes` keeps the tyre setups' bytes for the developer's tyre image alone (`--tyre-image`); NGP's per-car `.data` floats and the settings and game words a step reads (`ngp::layout::address::CarTuning`, captured with them at the end of `ngp_init`, watched); NGP's step-written `.data` words (`ngp::layout::address::NgpAir` on `Typed`: the atmosphere's six words and the drag factor, built from what `car_init::init` computes; `NgpEngine` beside it from `car_init::speed_ring` and the init; retired from the image; a construction frame holds neither); the words a step writes inside the definitions (the wheel definitions' frames `+0x880..+0x900` in `CarWheels::frames`, the tyre setups' by-load tables `+0x204..+0x284` in the held `TyreDef`, both retired, the wrapper's scale threaded through the tyre step); the car's decoded complete setup and setup options on `Typed` beside them (C3: the fields the selections, `car_init` and presentation read; the tyre types stay on the image) | its tables and rings (`10176xxx`), the settings and game objects' contents |
| Hinged and mounted bodies' own words, `entities::layout::Hinged`, `physics_core::layout::mounted_body::Mounted` (held with their solid in `Entities`, `OwnTable`) | limit springs' positions, angle, rate, pose matrices, hinge rotation, refresh copies, pivot outputs, solve value, the walks' outputs (`Xform8130`'s `+0x5c0`, `MB560`'s `+0x5f0`, `+0x610`: the hosts store the walked row through `store_row`, which the held span takes), the link pointer (`+0x650`; the boot's attach writes the image before the lift); the mounted body's event-sent flag | enable pointer; NTweak headers; exclusion sets; the mounted state and scratch objects |
| Entity lists, `entities::layout::Entities` (per entity: six list words, one search with the solid's) | the four state lists' head, tail and count (+0x450 bodies, +0x460 the rest, +0x470 walls, +0x480 end step); per linked entity its links (+0x10/+0x14/+0x18) and, for a parent, its child head, tail and count (+0x48/+0x4c/+0x50); never lowered, retired and gate-poisoned with every other owned entity word (`Entities::owned`; the frame record lays the car and wheel entities' words over from `Entities::image_words_at`) | the lists' flag words (+0xc), every other entity word |
| Solids, `rigid_body::layout::Solid` (per solid in `Entities`: the car's, the wheels', the hinged and mounted bodies' and the props'; the car's ids first, one search with the lists') | pose, velocities, acceleration estimates, sleep and window state, scratch, accumulators | pointers, flags byte, NTweak headers, scale, state's diagonal and gate, other scratch words |

### Rules

- Borrow per access, never over a host call, where runs re-enter through the host (drive, engine, wheel, car, core);
  struts and tyres borrow per run. No lift or lower inside a step: image round trips around nested runs broke
  orderings (the force pass after `MB560`'s copy, `E43Vf70` after `E43Vf60`).
- Lazy for large state: leave on the image (the exhaust table's lift cost +0.76 % a step, an eager event pool
  +23.9 %). A retired subsystem holds all of it (the collision's 128 rows), never lifts on touch.
- Values over pointers: entries take the callers' blocks as values and return outputs the binding writes after
  (`RigidStore::contact_input` takes a `Contact`); a pointer into the subsystem's own words keeps its write.
- Readers at an address (NGP's wrappers, hinged bodies, `CopyFrom`) show only under poison, rarely in the drive: each
  needs an accessor. A run in place on held words calls `ran_direct`.
- Per-word cost: a held word read was a span search, a borrow and a field lookup where the image read was one load
  (+12 % a step for the solids). Held solids keep their span as one cell array and a copy as lifted; lookups try the
  bounds, the last solid, the last gap, then a binary search over a dense vector of start addresses; lower writes only
  the changed runs (`Mem::set_u32s`) of the solids a step stored into, which is sound because poison forbids image
  writes to held words in a step (+5.8 % instructions, +8.9 % cycles a step against holding only the car's, with the
  stage's props held: drive2 attempt 5, `scripts/perf-step.sh`).
- Definitions are constant after the boot's `ngp_init` (a restart restores them with the snapshot): the boot captures
  them at their last writers and hands them to `Typed::finish_boot` (`typed::Initialized`); `UpdateMrr` reads the capture
  after setup adoption (a staging snapshot, dropped before `ngp_init`). A step reads a definition's
  words only as named fields of the decoded definitions (`Defs`, found by address; checked against the image,
  `defs::checked`; no raw definition bytes are held). They are
  watched, not poisoned: a write panics (`Mem::watch_writes`).
- The definition walk's records (C4, `store::records`; `boot::walk`, its car files from the car's spec since C5,
  `notes/car-model.md`): the physics files' walk (prime, `physics.lsp`, common,
  surface), the setup's and the options' run with no `Mem`: the walk (`ntweak`), the definitions' and setups'
  constructors and their hosts are generic over `Words` (`Heap<W>`, `ApplyHost<W>`, `MountedHost<W>`,
  `PhysicsDefHost<W>`, `PassengerHost<W>`; `Mem` keeps them for the instance constructors and tests) and write a
  `Records`: one word record per allocation in the original's layout, keyed by its address (the boot's `Files` takes
  the boot heap's next address, so the addresses are the original's), an access outside every record or across an
  edge panics. The computed words are values from the allocator (names, item blocks, the engine's sub-blocks), the
  registry (a value built by the walk, never read back), `material::entry`, the record's own words (the drive's last
  default) and constants (CarBody `+0x140`); the after-parse slot is looked up in `exe_data` by the record's vtable
  word. After the walk `BootStore::absorb` takes the records as its blocks (no copy). Their decoders read them
  through the store's view (`BootStore::view`, the records without the pages): the bodies' solid definitions
  (`Blocks::add_solid_def`), the setup and the options (C3's lifts), `Defs::build_image` (the car's, the wheels' and
  the engine's records) and `Defs::capture` (solids, physics definition, the step flags; the physics object's pointer
  and NGP's words from the boot `Mem`). Adoption, the car's constructors, the physics object and `stage_init` still
  reach them through the boot `Mem`'s route until C2/C6.
- The boot's definition store (`store::boot_store::BootStore`, boot only): the walk's records (above) and every
  other store block (`BootHeap::take_stored`, `take_built`) at their boot-heap addresses (the frame record and
  carried damage compare them). The boot's `Mem` routes the stack's start to NGP's `.data` end to it, and the
  store is that range's only memory (R2, 2026-12-16): fixed-address blocks for the stack, the build's scratch, the
  exe's `.data` (with the car grids' bank, `RUNS` mapped in) and NGP's `.rdata`/`.data`, registered up front; the
  exe's `.rdata` read from `exe_view::read_rdata` (a write panics); a read outside every block finds nothing, a write
  there or an access across a block's edge panics. The stack block is the boot's alone (`boot::cut_stack` before
  `finish_boot`): the step's stack is zero in the pages (zeroing `UpdateMrr`'s leftovers is bit-exact on drive2 and
  awd). The compare's relocation regions are the store's blocks and the build blocks. Setup
  adoption, `UpdateMrr` and `ngp_init` read and write it there. The complete setup and the options are decoded
  from their records right after the files' walks (`load::CompleteSetup`/`SetupOptions::lift`, slice C3): the
  race's selections (gear rows, top mounts, tyre type, aids) are pure functions of the decoded structs
  (`select_gear_rows`, `select_top_mount`, `tyre_type_offset`), stored back into the image blocks for setup
  adoption, which still copies the image (R2); NGP's `car_init`, the engine figures and presentation read
  the decoded structs, held on `Typed` (`setup`, `setup_options`) in place of the options block. The seven tyre
  types stay image-only (adoption dereferences the selected one). `Typed::finish_boot` captures `Defs` (with the
  hinged bodies' decoded definitions, `HingeDef`, after `UpdateMrr`'s refresh built their frames), freezes the
  store without copying its blocks into the pages, and
  `Runner::end_boot` drops the route. The store's ranges are retired from the image (`Typed::boot_store` in
  `retired()`/`watched()`): the captures are the blocks' only copies, and under `poison` any image access to them
  panics. Every step reader takes its definition words from the decoded definitions (the engine's `EngineDefinition`
  with its exhaust rows and blend tables, the drive's `DriveDefinition` worker, the VCU's `Def`, the struts' and
  tyres' definitions, the solids' settings and debug words through `SolidView`'s blocks, the hinged bodies'
  `HingeDef`; S5b, 2026-12-15). A car body's solid definition is 0x150 bytes, not 0x1f0 (`Blocks::add_solid_def`
  takes the block's length).
- The stage world's build blocks (T2): the props, the meshes, the wall, the ground, the fence, the cell grid, its
  table and every link block (the car's filing's too) are allocated as store blocks (`BuildHeap`, `BootHeap::take_built`),
  never mapped in the pages; a range the stage load holds as a value (faces, shapes, the wall's root) is cut out of its
  block first (`BootStore::cut`). The boot's end decodes them once from `BootStore::view` (the store read only: a read outside every block or across an edge, and any write, panics): `EntitySeed::decode` per constructor
  record (`BootEntity`: address and parent, or a world record's values) gives every entity word, its cell link record
  and its constant member words (`+0x5c`, the hook's vtable; `Entities::const_words`, inserted into the constant
  blocks at the handover); `CellTable::finish_boot` and `CellLinks::new_at_boot` read the table and the link blocks
  there. Their ranges retire with the store's. The compare's relocation regions add the build blocks' pages (`boot::regions`).
- The rest of the boot's world (R1): the physics object, its state, scratch (the solver), time keeper and card, the
  replay stand-in, the application, the signal manager, the flow object and its host, and the stage's
  drive line, track state, mesh list and `.mat` image are build blocks too. The boot's end decodes `Core::decode`,
  `TimeKeeperOwn::decode` and `CollisionTyped::decode` (the solver's words and the stage grids' hit bytes from the
  view; the event pool and the collect object's entry slots built as values, `exe_objects`: the exe's file data with
  `prefill_pool`'s free list); the fences' headers are the fence load's values. They reach `Typed::at_boot` whole
  (`BootWorld`). The handover takes `Typed::handover`: the pointer globals (`Singletons`) from the boot's values and
  the decoded physics object, the application's state, and the flow object's constant words as values; the collect
  object's extents are values (`collision::layout::const_words`). The boot builds no season daemon: the flow's mode
  word (`flow_holds`, the daemon's +0x8e84) is `Singletons::season_skill`, the race's. The boot digest proves these
  (`handover_*` and `replay` sections, `store::digest::handover`). `check_static_data` runs at the build's end.
- The car (C6): its placements (car, wheels, hinged, mounted, car body), the damage host, the mesh names and the
  `UpdateA720` seed are build blocks; the car grids 0-9 are one store block at the bank, which the car's meshes build
  in and adoption moves, decoded from the view at `Typed::at_boot` (`decode_car_grids`). The car's seeds decode from
  the view at the build's end; `read_boot_inputs` reads the view after adoption (the game mode's engine start a
  value, `starts_off`); `frame_boot` is the car's and wheels' bytes from the view (`frame_bytes_of`). Every body's
  constant member words are its seed's (the car's tree's too, its mounted states typed since C7); the car's own
  constant words are taken from the view at `Typed::finish_boot` into `Typed::handover`; the handover reads no image, and the tyre lab's spans are taken before
  the route ends (`Runner::end_boot`). The boot's `Mem` still serves adoption, `UpdateMrr` and NGP's init (C2, C7),
  `Defs::capture` and the walk (C2, C4) and the damage handler (C8); in the pages are NGP's speed ring and idle table (C2).
- The car calls its parts directly: its step and seed run the VCU (`vcu::step`, `vcu::read_packet`), the drive's
  step (`engine_driveline::step_drive`, with NGP's engine wrapper as the car forwarder), the passenger's step
  (`physics_core::passenger_step`) and the drive line's value; an impact runs the handler's functors through a Rust
  enum dispatch (`damage_ops::functor_at`'s match of table addresses to variants; the speech functor's ring store
  runs on the held car). The control seed takes the payload's eight words by value (the neutral block is a word
  array in the model) and the damage emits take their payloads by value; `apply_control`, `apply_impact`,
  `ring_store` and `impact_scale` run on the held car in their bindings, so `CarStore`/`CarFields` on `Mem` has no
  step-time user left (boot construction and tests still instantiate it). Their bindings are deleted (42).
- A slice replaces, it does not add beside: one path, not a second next to the first; one encoder per layout,
  shared by the lowering and the frame record's words, never a second offset table; what it makes dead goes in the
  same slice. A diff that is mostly additions states why.

### Checks

- `scripts/gate.sh`: drive2 attempt 5, the poison build (`rbr-step/poison`: held words poisoned, definitions watched,
  held across steps) and the drive with every aid on ([verification.md](verification.md#drives-and-the-gate-matrix)).
- `scripts/physics-burndown.py`: per module, the frame slots, image accesses (in the model code and in the
  `layout` files apart), stack-pointer arguments, calls by address and bindings left, and the image's readers
  outside the physics (2026-12-08 morning: frame 174, image 2907, sp 512, host 329, bind 458; evening: frame 19,
  model 384, layout 2473, sp 238, host 316, bind 454, 168 reads outside); `--against FILE` fails when a count grows.
  The image-retirement baseline is `data/physics-burndown.json` (saved on `refactor/image-retire`, 2026-12-10:
  spring_damper layout 56); every retirement slice must pass `--against` it (no count grows).
- `scripts/same-image.py BASE_BIN NEW_BIN [--steps N] [--physics NAME]` (advisory): whether two builds leave the same
  typed state and constant blocks after every step of a drive (`RBR_TYPED_HASH`, a section per subsystem plus
  `consts`), and the sections of the first step that differs. The image hash (`RBR_IMAGE_HASH`) is gone with the
  image (S7c-4).
- `scripts/same-build.sh [BASE_REV]`: presentation's reads on two full drives (each picture's field hashes, `RBR_PICTURE_HASH`; telemetry; steer breakdown; events) against BASE_REV's build (default
  main). The check for a refactor: the gate alone missed dropped HUD and race-flow events (2026-12-09). The image is
  no longer compared there (the image after the handover is the constant blocks alone); same-image hashes the typed
  state on demand.
- `scripts/frame-reads.py` on a `frame-reads` build's dump (`--features rbr-physics/frame-reads`,
  `RBR_FRAME_READS=FILE`, `RBR_FRAME_READS_OWNERS=ADDR,...`): who writes and reads each word of a binding's stack
  frame, by native call path, and for a read where its value came from (`stale`: no write of this run). The map for
  turning a frame into locals: 600 steps take 10 s.

## Physics core

`src/physics_core/` (model per quantity in the file headers; everything touching memory or calling the original in
`layout/`; logs in `src/game_log/`, table search in `src/math/table.rs`). Detector vtables `PenCheck`/`Work6a70`
take `0x73f5b4`/`0x73f7b0` (structure in `layout/detector_calls.rs`). Handler-stack base `+0xe848` (top `+0xe888`,
-1 empty). The row/column helpers are `mul_rows`/`transform_xyz`, not the exe's `XformRows`/`MulVec` names. The emit
guard's `int3` sits at entry + 0x3d.
The step's node slots by when it calls them (names ours): S20 `PRE_STEP_SLOT`, S24 `POST_BODIES_SLOT`, S48
`INIT_PASS_SLOT`, S54 `POST_CONTACT_SLOT`, S98 `END_STEP_SLOT`; the solids' S80 `TAKES_PART_SLOT`. The mounted pull
subtracts the definition's `vecGravity`: its key at `+0x160a0`, the vector at `+0x10` of it, the `+0x160b0` the
accumulate reads (`CoreStore::gravity_key`). The contact loop's hit counts read `DbgFlags` (`+0x160e0`, bit 0x20000).
The profiler (`E46ProfChan::Enter`, `ProfExit`, the queue and the samples in `.data`) is write-only state with no consumer: the boot enters the frame sample once (`prof_enter`), the steps run only the profiled bodies (`scope`, eax 0x100).

## Rigid body

`src/rigid_body/` (`layout/` offsets; contact record in `layout::contacts::load_contact`; behavior per function in
the file docs: `force.rs`, `integrate.rs`, `impulse.rs`, `contact.rs`, `contact_list.rs`, `window.rs`). The step's
S60/S64/S6C are slots 25/27 (code: `Vf25x`/`Vf27x`, no S-numbers). Flag 0x4 at `+0x60` is the parent-updates-child
bit, not a "contact body" name. Flag 0x8 there is `layout::CONTACT_LIST_FLAG` (named by use: the contact list step,
the slow-velocity clears, the pose step's drive-line sample, the contact sample hook, the placement's hook).

## Car body

`src/car_body/` (module per function in the file headers; offsets and callee addresses in `layout/`; `ports.csv`
maps each address). `Xform6870` calls `ComposeA` with no pushes of its own.

## Jointed bodies

Hinged model per quantity in `src/entities/hinge_*.rs`, offsets in `layout/`; mounted and passenger in
`src/physics_core/`. All sizes, offsets and rules in the file docs. The bodies' own words a step writes are typed with
their solids ("Store seam"); the angle's and the rate's NTweak headers sit inside the end stops' window (`+0x3f4..`)
and the refresh's angle block, so a store of either writes two header words on the image and the value held.

## Wheel

`src/wheel/` (quantities in the model modules, memory and calls out in `layout/`; CDef-key reals in `refresh.rs`
and `refresh_pose.rs`, NGP damage keys in `data/ngp-lsp-keys.md`). The asm has no int conversions.

Layout, from the asm (`layout/fields.rs`): the three ray blocks (0x70 each, centre `+0xc20`, edges `+0xc90` minus and
`+0xd00` plus) hold the cast's hit words at `+0x10` (point, normal `+0x20`) and the offset across the tyre at `+0x50`;
the damage record at `+0x7f0` (top mount up and side, steering, hub, two sector tables); `CopyCF30`
(`layout::apply_setup`) copies the `CSetup` into the CDef and stores `StrutDimZ + StrutPlatformHeight` at `def+0x3fc`.

### Force path (ours, experimental)

NGP's wheel is one coordinate, the strut's travel `q` (`STRUT_LENGTH`). `spring_and_slip` splits the tyre force `F` by
the knuckle's z negated (`NEG_KNUCKLE_Z`, a unit vector, rotating with the steering): `t = roll bar + spring + breakpoint
+ n·F`, `v' = (v + m⁻¹ t dt) / (1 + m⁻¹ c dt)`, the hub's velocity is `n·q̇` (`ground_contact`), the body gets `F - n(n·F)`
and `n(n·F - m a)` at the hub (`m⁻¹` the def's inverse mass), and FFB takes `hub_force`. The pose function moves the hub
along the wishbone's arc, not along `n`: `d(hub)/dq` is `J`, not `n`. Virtual work needs `Q = J·F` as the force on `q`
and the hub's velocity `J q̇`. Verified on every RSF NGP car (42), steer 0, the pose's own finite difference at the
static travel and ±50 mm:

- the angle between `J` and `n`: front 7.6-16.2° at the static travel (9-23° worst of ±50 mm), rear 3.9-11.4° (6-19°);
  `k = |J|` 1.04-1.13 front, 1.03-1.09 rear (the hub moves more than the strut does); lateral/vertical `n` +0.10 to +0.24
  front, `J` -0.01 to -0.12 (not the same sign). Largest: the Fiat 131 and E30 fronts (16°, `k` 1.13, `n`
  lateral/vertical 0.24), the Rally3, S2000 and kit-car rears (11°); smallest: Alpine A110 (7.6°/3.9°). 17 cars have a
  rear of 3.9-4.3°.
- Formulation (`Models::set_force_path`, `ForcePath`, `StepCalls::force_path`; NGP's code is untouched when off). After the refresh `wheel_step` stores `J` (`refresh::hub_path`, a central difference of the pose
  at `q ± 2.5 mm`, same damage and steering target) in `NEG_KNUCKLE_Z`, so the hub's velocity, the split and the FFB sum all
  read it, and scales the two vector uses by `1/|J|²`: `Q = J·F` is the force on `q`, the strut takes `J(J·F)/k²` of `F`,
  the body gets `F` minus the hub's inertia `J (M q̈)/k²`. Momentum is the body's in both. The hub's centre is the path
  (the tyre's `HubOffset` along the axle is left out; the hub's rotation does no work here).
  - `Full` (`*-path-full`): the pack's spring, damper, bump stops and roll bar act on `q` as they are. Energy: the
    power in is `F·(J q̇) = Q q̇`; the wheel then moves `x = k q`, so its rate is the pack's over `k²` where NGP's was over
    `k` (NGP loads the spring with `n·F` and moves the wheel `k` per `q`): `1/k` of NGP's, 4-13 % softer.
  - `RatePreserving` (`experimental` since 0.3.0, `ngp-path`): the strut's generalised forces and
    damping are multiplied by `k` and the travel's inverse mass divided by it (`PathUse::strut`), i.e. the pack's spring
    force `F_s(q)` acts on the unit direction `J/k` through the wheel's own arc length `x = k q`: `U(x) = ∫ F_s dx =
    ∫ k F_s dq`, a potential of `q` (so energy is conserved with the spring alone, whatever `k(q)`), damping dissipates
    `c ẋ²`, the kinetic energy `½ (M k) q̇² = ½ (M/k) ẋ²`. At every pose the wheel's rate, damping and mass seen at `x`
    are NGP's (`k_s/k`, `c/k`, `M/k`, test `the_rate_preserving_strut_keeps_…`) and a load along the unit direction
    stands where `F_u = F_s`, as NGP's does. What stays different is the direction only.
- Measured (headless, `ngp` against `ngp-path` against `ngp-path-full`, the 42 RSF cars on the car pace sweep's map-85
  circle, r 40 m, ramp to 70 km/h, at the same speed all three (85 % of the slowest's top); means, ranges in brackets;
  changes against `ngp`):

  | | roll | front / rear struts in the corner (mm) | strut travel at rest, front / rear (mm) | heave rate | steering | top speed |
  | --- | --- | --- | --- | --- | --- | --- |
  | `ngp-path` | -20 % (-12 to -26) | -0.9 (-2.5 to +0.8) / +0.4 (-0.7 to +2.4) | -10.7 (-7 to -22) / -3.8 (-1 to -14) | NGP's | +0.8 % | 0.0 km/h (-0.2 to +0.3) |
  | `ngp-path-full` | -18 % (-10 to -23) | -6.2 (-9.1 to -2.5) / -3.0 (-6.1 to -0.3) | -15.2 (-12 to -25) / -7.1 (-4 to -18) | 1/k: front 0.89-0.96, rear 0.92-0.97 of NGP's | +0.8 % | 0.0 (-0.1 to +0.3) |

  Yaw rate against v/R is unchanged (±0.5 %) in both. Roll goes down with either: it is the direction (the lateral
  force no longer loads the strut through a 0.1-0.24 lean). The extra compression in the corner is the wheel's `k`
  softness: `ngp-path` has none. The strut's travel at rest still drops 7-22 mm front with the rate kept: NGP's tyres hold
  a lateral force at rest (2.5 kN on the Fiat's front in a debug print) and its lean `n_x` of 0.1-0.24 carries a part of it
  into the spring; the hub's path has less lean, so the car settles lower (the vertical part alone, `n_z` against
  `J_z/k`, is about 1 %). It cannot be preserved without per-car data. The packs'
  heave rate is NGP's; the ride height is not. Correlation with the angle (cars): roll against the rear angle -0.77, the
  front's static drop against the front angle -0.70, front jacking against it -0.66.
  Ranking by change (`ngp-path`): most, Fiat 131 Abarth Grp4 (16°/11°, roll -21 %, rest -22/-14 mm), the S2000 and kit
  cars (Xsara Kit Car, 207 S2000, Fiesta S2000, 306 Maxi, roll -22 to -25 %), Toyota GR Yaris Rally2 (-26 % roll);
  least, Alpine A110 Rally RGT (7.6°/3.9°, roll -12 %, -10/-2 mm), Escort Mk II (-15 %, but steering +3.8 %), the
  Porsche 911 SCs (-15 %, steering +2 %).
  First 2 km of RSF 345 with the autopilot's line (gravel, 42 cars, 100000 steps): time -0.01 % (-0.05 to +0.03) for `ngp-path`,
  -0.02 % (-0.14 to +0.02) for `-full`, roll rms -11.5 % and -10.5 %, no NaN, no panic, the car never more than 1.2 m off the line in any.
- Select it: the rate-preserving path is part of `experimental` (0.3.0, user 2026-12-10; its drive hashes as
  `experimental-path` 0.2.0 did, now a retired alias); `ngp-path` (0.2.0) is it alone over NGP's, `ngp-path-full` and
  `experimental-path-full` (0.1.0) the full path, versioned dev profiles reachable by `rbr-standalone --physics NAME`,
  `rerbr --physics NAME` or `[launcher] physics = NAME`, not on the Settings page.
  `--trace-body` (with `--trace-speed`) adds the body's roll and pitch and the struts' travel to the speed trace.

## Tyre

`src/tyre/` (stage order and name map in `entries.rs`, record layouts in `layout/`, the typed state in `tyres.rs`
and `layout/typed.rs`, see "Store seam"). 1.02 multiplies the static
friction (`F[0x7A]`, `+0x1e8`) by the temperature grip (`+0x4bc`) twice (NGP the kinetic one the second time); the
sticking load `normal_force*0.1` (`F[0xC5]`; NGP 0.025) rounds before `*sticking_weight` (`F[0xFC]`).

## Spring-damper

`src/spring_damper/` (lifecycle in `suspension.rs`, typed state and its updates in `strut.rs`, kernels in the model
docs, `Mem` edge in `layout.rs`; damper events via `Host::emit_damper`). `CSpringDamper`'s fade pointer `+0x10` is
read without a check; its writer is `CState::SetUnk10` (0x52da40, writes `this+0x10`), which `E51Wheel::UnkA860`
calls on the strut (record: ecx the controller, vtable 0x7401e8), not the state: `layout::set_fade_pointer`. The fade
pair is the damage handler's wheel damper pair (`+0x3ce4 + 8k`, `+0` 0.5 the test multiplier from
`E36DamageOps::Slot4`, `+4` the amount, cleared by `ResetDamage`'s `CU32Value::Clear`, `ntweak::layout`).

## Engine and driveline

`src/engine_driveline/` (model in `engine.rs`/`drive_line.rs`/`sim.rs`, drive-line table in
`layout/drive_line.rs`, offsets in `layout/`). `Set4570` (0x504570): a NaN lock takes the upper clamp and stays
NaN. `SimE010` sets a cut flag when `x <= limit` or unordered. `Sim8E20` (0x518e20) returns the clamped `b` in st0
(callers multiply by `0x73a2e0`). Clutch `M93A0` (0x5093a0): lock and slip with latch `+0x368`, slip `+0x60`.
`CDriveLine::Sample` (0x50b180): the first entry from 1 whose distance is above `d` (`comiss`+`ja`, so NaN finds
none) gives `BlendB` at `(d - d0) / (d1 - d0)`; otherwise the last entry's position (`this - 0x20` when empty).
The `test eax,eax` after a hit is dead (`k >= 1`, direct-call branch cover).
The table holds 10000 entries (count at `+0x75310`, block 0x75330; retail's longest line is map 61's 1711) and the
original traps past them. Ours, 2026-11-20: a longer line carries on after the count (entry 10000 at `+0x75320`,
`entry_at` for indices below 2^20, so wrapped negative ones address as before), filled to one entry past its count,
in a block the boot sizes from the `.trk` (`block_size`); 10000 or fewer are laid out and filled as before (gate PASS
84084/84084, poison and aids). Portugal SS2 (37.1 km, 14,841 points at 2.5 m) finishes headless at 12 m/s (3201.9 s,
`cause=Marker`). The arc position is an f32 index: past 16,384 points its fraction halves to 2^-9.
The drive's `+0x170` and the engine's `+0x48` (the option block) point at the damage handler's drive and engine
blocks (`+0x3a18`, `+0x3aac`: `layout::DriveDamage`, `EngineOptions`; rbr-recomp `notes/physics/damage.md` 1a).

## VCU

`src/vcu/` (`CScratchSim::Step` 0x537f50 sequence, tables and locks in the file docs; typed state in "Store seam"). RSF drive2 attempt 5 parted at its first launch without PC53 rounding of the pedal and speed tables.

## Ground and surfaces

`src/entities/ground.rs` (queries to the host at `g_7c755c`; `VfE8` 0x51c6f0 record; `CollideInit` 0x51bd30 second
pass on bit 3 of `bodyA+0x60`).

## Collision and contacts

`src/collision/` (geometry in physical terms; game memory, calls and sequencing in `layout/`) and
`src/rigid_body/` contact files. The wall table is read eight floats at an 8-byte stride (original; keep).
`Impulse640` (0x529640): 4th argument a time (`dt`), 3rd unused. `E36SphereBox` sums `dz + dy + dx` in x87.
`BoxHit` sets only `AL`.
`E37GridOps::Get00`-`Get2C`, `T04_2`, `Valid5990` (0x4f5950-0x4f5a60) read a `CSigCollisionMesh` descriptor: the
offsets and widths of `load_mesh_desc` (`layout::grid_elems::desc_*`). `CColGrid` names its vertices (+0x40) `edge`,
its edges (+0x484) `pair` and its vertex count (+0x68d) `edge_count` (`layout::ColGrid`, the stores); `MeshGrid` and
`grid_elems` say vertices and edges.
A mesh with vertices and no faces (Pascoenea, RSF 643, `.trk` mesh `Cube.004`, 12 vertices, 0 faces) builds a grid with no BSP: `Build9CD0` (0x4f9cd0) still runs its tree test, on the bytes where a zero-length face array would be (a NaN plane, the back child, false), so `mesh_grid::build` skips the test and its status stays 0. The test only sets the build's error word `+0x67c`, which the penetration detectors read; unproven which bytes the original's heap held there.
The body-contact walks (`VfD0`, `VfDC`, `VfD8`) hold their frame grids (the point/edge walk's two, the pair walk's three, VfD8's
two rays) as `GridCopy` values (`collision/grid_copy.rs`): a snapshot of the source's words, its points carried by
`copy_blocks`/`fetch_grid` and rebounded where the copy rebounds; the hit bytes are the value's. A query's end (the
original's `Combine` pair) is a `ContactEnd` (point and node), which the wall, ground and body box tests (`VfE8`, `VfF4`)
take instead of the descriptors' addresses. `E33Mat34::CollideInit` (`entities/layout/collide_init.rs`) holds its grid, its
query hit records (`SurfaceRecord`), its query point and the contact's twenty words as values; `InitFull` takes its payload
as `[u32; 16]`. NaN-filling the contact's never-written words (the hit's lane w, the last word, the pair direction's lane w)
changed none of the five drives (first-pass, pair and cancelled-pair contacts reached; the fallback contacts were not).
The detectors hold theirs as values too: `M6610` is `copy_grid_value_at`/`carry_grid_copy` (`E38RaySeeds`/`E38RayClear` run
counted, nothing reads their words), the grid a response takes is a `FramedGrid` (the original's `(matrix, node)` pair
object), an `E46L2Detector`'s two grids (+0x18/+0x1c) and its box ends ride the visit as `Option<&L2Held>` (`physics_core/layout/detector_hosts.rs`) (`visit`,
`dispatch_detector_vf04`, `notify_filtered_at`, `EntityWalk::PreOrder`), and the probe kernel's output (`E46_Kernel5bd0`'s
count, entities and 0x6b0-byte records) is a `Vec<KernelHit>` the wheel probe holds for its edge casts. The penetration
detector's sub-grid (+0x30) and the stack words the response staged for its arguments are read by nothing (the five drives
are identical without them). All the detector paths (giant, L1/L2 collision, L2 penetration both sides, the kernel, the edge
casts) are reached on every drive. `FetchY`'s address form and its entity-table binding are gone (no step caller; none
reached on the drives). The brake-wall raycast's 28-byte hit is a `[u32; 7]` the car step fills in place. A cell's link block built in a step is an allocation id (`alloc_link_block`) with its heads held as zero records: the step writes nothing to the runner heap (survey: scratch heap 0). The box tests' pair objects (`overlaps_box`'s `lo`/`hi`) are `ContactEnd`s. The address grid copy (`copy_grid`, `GridOpsHost`, `bounds_union`) is deleted: no step caller. The wheel probe's mesh record, cast hit and sweep, the grid sync's transformed vectors and the damping event's payload are values; the probe's sweep result was never read.
Scratch as values (S7b-3): the row ops (`mb560`, `compose_a`/`compose_b`, `fetch_x`) return their rows; the car's
world and body composes, the hinge pivot's and slip's carries, the force pass's and impulse's transforms, the
accumulate's gravity walk, the snapshot and respawn composes, the engine's transform point and `notify_a_vector` take
and return `Vec4`s and stage nothing (the hinge's angular acceleration is `Hinged::angular_acceleration`, stored after
the carry, not before). NGP's operator new in a step is `Host::alloc` (no by-address call left on drive2). The blend
ops' surface class word (wheel `+0xbec`, 0 on every drive) is `Wheel::patch_class`, synced at `at_boot`; the light
system's block pointers (car `+0x840`, `+0x84c`) are `CarOwn::lights`; both retired.
The collision queries return values: the brake wall probe's leaves, VfF0's segment hit (its point's w `RESIDUE`, was a
stack leftover), the cell queries' cells, the segment query's ray and nearest face (`CCollisionSystem::Vf00`'s record),
`E36Collect`'s list and count. The detectors are `DetectorValue`s (giant, L2/L1 penetration and collision) through the
walk, the cell notify and the dispatch; the name walk's functor is a `Functor` value. The ground probe's copy (w
`RESIDUE`), the car votes' records, the wheel's `to_world` row and the hinge state payload are values. The collect's
entry frame (centre, axes) is the transforms' output, the OBB tests take it. The playback hands the control payload to
the control input as a value; `StepForward`'s and `CollideWork`'s own frame words (prologue, locals, argument slot,
return addresses, profiler entries) are not staged: nothing read them. `Vf44x`'s grid bounds are values
(`grid_edge_bounds`, else plus/minus with w `RESIDUE`: the 3-lane stage left the boot stack's zero). The mounted body's
`Vf6c` emits build no payload (no reader). `E36Collect`'s contact slots (`EntryBox` `+0x90`, 8 x 0x40, exe) are state,
not scratch: they carry the normal's w, the box position's w and the kind's upper bytes across calls, held in
`CollisionTyped::entry` and retired. The lamp event reads the light pointers through the held `CarOwn::lights`
(presentation, `lamp_words`). Staged still: the contact frame's record (`sub_block_init`, filled in place by the three
`ends_test` writers and read by the compose and `InitFull`), the sampler's raw block (its `+0x44`/`+0x48` verdict words
are past the record, the frame's leftover; no recorded drive runs the motion probe), the mounted pull's frame (no
recorded drive has a mounted body). The grid bank is S7b-2's. drive2: stack scratch 756 to 228 accesses (full drive),
466 to 26 (3000 steps); the rest is the contact paths (entity slots, solver stage, rigid body contact, hinge, edge,
timekeeper).

## Entities

`src/entities/` (hooks, `E90SegPool`, walks in the file docs; fence cloth in `layout/fence.rs`). `E90SegPool::Init`
(0x601270) owns a `new[]` array with the count word before it. A group's block is `n` posts of `0x140 + 0x34 * layers *
rows` and `n - 1` spans of `0x78 + layers * (rows * (0x24 + 0x2c * (cols - 2)) + 0x24 * (cols - 4 + 4 * (rows - 1) *
(cols - 1)))` (segment 0x78, particle 0x28, spring 0x20, bend 0xc, pointer 4). Walks are pre-order over children whose
`S80() != 0`.

Matrix and pair-walk ops (`walk.rs`, `transform.rs`; bindings `rbr-step/src/entities/{walks,matrices,frame}.rs`):
- A node is a frame: the entity itself (`CEntityFrame` 0x73cb64: `+4` parent, `+8` depth, `+0xc` owner) or its old
  frame (`+0x1c`, `CEntityOldFrame` 0x73cb84, slot 13 `MFc10` 0x519c10). The root is the world frame (`*0x7cbb00`,
  `WALKER`). A walker climbs the deeper node's parents to equal depth, then both until they meet, calling the frame
  hooks (slots 1-6) on the way up (One, Three, Five) and down (Two, Four, Six); a frame forwards to its owner's slot
  0x9c..0xc0 (an old frame picks 0xa4..0xc8 by the owner's gate, slot 0x80). CSolid's: 0x9c `scale_add_rows`, 0xac
  `transform_body_rows`, 0xb0 `transform_body_rows3` on the rows in place; CEntity's 0x9c/0xa0/0xb0 return `a`.
- `MB560` (0x51b560, `(a, b, c)`): `a` copied to `c`, carried from `this`'s frame to `b`'s (Three-Four). `ComposeA`
  (0x51b4c0, `(src, o2, out)`) and `FetchX` (0x51b6c0, on a `{matrix, node}`): One-Two; `ComposeB` (0x51b600):
  Five-Six; `M51B460`/`M51B500`: `n` blocks, One-Two/Three-Four; `FetchY` (0x51b780): a grid copy and `WB410`'s grid
  hooks over its box tables; `Combine` (0x51ab90, twin 0x51ab70): the pair `(a, b)` at `this`. eax the output.
- Inputs: the frames' words and the owners' vtables (image, set at construction), the owners' poses (held solids'
  through `SolidView`), the rows (`a`, `out`: mostly the caller's frame). No typed state of their own.
- As values on held state (`entities::carry`): the rows a local copy, each frame a `Passage` (unchanged, or the owner
  body's `RowMap`: 0x9c points out, 0xa0 points in, 0xac rows, 0xb0 three-lane rows, 0xa4..0xb8 the same with the pose
  at the step's start); a walk's `b` is its row count (the shallower walkers pass 1). A scatter (`CCarBody::Vf9Cx`/
  `VfA0x`: base subtracted/added, gate clear) is `Passage::Points`; its hook call's words stay unwritten (no reader
  reads them: the tyre noise payload's `+0x46c` is `RESIDUE`, see `to_world` above).
- Residue: the child walks' words reached `CPassenger::Step`'s `MB560` source, lane 3 unwritten, copied into car
  `+0x8ec`; that lane is `RESIDUE` on the runner and the words are not written. No reader of the hooks', the
  identity walks' or the ops' own call words.

### Entity world (plan, 2026-12-09)

Now: the four state lists (`CState` +0x450 bodies, +0x470 walls, +0x480 end step, +0x460 the rest) and the child
lists (parent +0x48/+0x4c/+0x50) are intrusive image lists, the entity being the node (+0x10 next, +0x14 previous,
+0x18 list); a step refiles entities (sleep, wake, soften, detach: unlink, push at the tail), and a walk reads next
after the call, so a refile mid-walk ends that walk. Entity addresses sit in list links, child lists, event records
(+0xa0, +0x98), solver rows, cell-link items, the car's slots, exclusion sets and the hinged and mounted owners.
Stages, each bit-exact and on the poison build; after the dispatch round (slots by kind):
1. Lists typed: done. The state and child lists are held in `Typed` (`EntityLists`, links per entity), lifted and
   lowered; push, unlink, refile and every walk go through them, same order and same refile behaviour.
2. Ids: done. One entity table (`Entities`: address, kind, six list words and the solid's held words per entry, `EntityId` its position); the car's solids checked first, one search for both stores.
3. Records hold ids: event records, solver rows, cell-link items, the car's slots, child lists, exclusion sets, owners.
   Done for hinged bodies (2026-12-10, `refactor/entity-hinged`): the parent (+0x44), the owner (+0x3d0) and the
   car's hinged slots (+0x480..+0x48c) are held as ids in `Entities` (lowered only when changed); hinged own
   words go through `HeldSolid::own`/`set_own`, never `Solid::get`/`set` (those index the solid span 0x100..0x3b8,
   so a `Hinged` field at +0x3e8 read index 186 of 174 words and broke the boot in `SimEFE0` during `UpdateA720`'s
   wire damage). Done for mounted bodies (2026-12-10, `refactor/entity-mounted`): the car's body slots
   (car+0x480..+0x49c, four hinged then four mounted — `Vf64x`, `Vf6cx`, the step and the wiring all loop over
   four mounted bodies, so the lift names four, not three) are one held array with one lower loop; `CoreStore`'s
   mounted methods take the body as `EntityId` (the unit pose tests lift a table now), the owner via
   `Entities::owner`, `event_sent` via `HeldSolid::own`/`set_own`, the position/linear/mount velocities via
   `HeldSolid::get`/`set` on their `Solid` fields. Done for wheels (2026-12-10, `refactor/entity-wheel-slots`):
   the held slots cover car+0x470..+0x49c (four wheels, four hinged, four mounted, one array) with
   `wheel_slot`/`set_wheel_slot` beside the hinged and mounted accessors; every wheel-slot reader (the car's
   `wheel`/`wheel_contact`/`wheel_pointers`, the wiring, the snapshot, the read API, the step's wheel speeds, the
   downforce arms and the frame compare) goes through them, the arm's offset living in the wheel's layout; the boot
   (attach, the constructor clear, lifts, defs) stays on the image. Done for exclusion sets (2026-12-10,
   `refactor/entity-exclusion`): each entry holds its set as ids (array address, count, member words as
   `Option<EntityId>` over the lifted count, dirty flag; lowered as count + members), the test compares ids
   (parents through held ids, smaller set searched, tie rule kept) and step removals go through the held set;
   the lift also holds every body filed in the collision cells (`CellLinks::bodies`, e.g. fence-post dummies),
   which the detectors pair but no state list holds. Done for solver rows (2026-12-10, `refactor/entity-solver-rows`):
   `ContactRows` and `HeldOffsetRow` hold their body as `Option<EntityId>` (resolved on lift/open, lowered back to
   the image address on lower). Done for state lists and child lists (2026-12-10, `refactor/entity-child-lists`):
   `Entities` holds the four state list heads (`ListHead`) and every entity's link and child list pointers
   (`EntityLinks`: `next`, `prev`, `child_head`, `child_tail`) as `Option<EntityId>`, lowering to addresses only when
   dirty. Done for cell-link items (2026-12-10, `refactor/entity-cell-links`): `CellLinks` holds each listed link's
   body (+12) as an `EntityId` bound from `Entities` at lift (`bind_entities`) and serves `node_owner` through
   `CellLinks::item`. Done for event records (2026-12-10, `refactor/entity-event-records`): `CarCollision` holds
   active collision events' `+0xa0` (body) and `+0x98` (partner) as `EventEntities` (`Option<EntityId>`), updated on
   `init_event`, dropped on `release_event`, lowered on lower, and served to both `CollisionView` (including
   `refresh_event_materials`) and `CoreView::event_solid`; `step::collision::solver` routes `init_full_at`,
   `drain_events_at`, `refresh_events_at`, `query_bodies_at`, `apply_impulse_at`, and `relative_velocity_at` through
   `on_collision`. Stage 3 complete.
4. Per-entity words typed: flags +0x60, grid +0x64, bounds +0x80; the world entities (ground, wall, dummy, mesh).
   Done for flags +0x60 and grid +0x64 (2026-12-10, `refactor/entity-flags`): `Entities` holds every entity's
   `flags` (+0x60) and `grid` (+0x64) words (owned, poisoned, lowered when dirty), routed through `Entities::read`/`write`
   and `flags_at`/`grid_at` across `car_body`, `wheel`, `rigid_body`, `collision`, and `physics_core`,
   and `step::entities::dispatch`. Done for bounds +0x80..+0xa0 (2026-12-10, `refactor/entity-bounds`): `Entities`
   holds every body's (`Kind::Body(_)`) lower/upper AABB bounds (+0x80..+0xa0, owned, poisoned, lowered when dirty),
   served through `Entities::bounds_at` / `read` / `write` across `CollisionView` (`body_bounds`, `vec4`,
   `store_vec4`), `reset_bounds`, `sync_grid_at`, `body_vf_cc_direct`, `body_box_direct`, and `kernel_entity`.
   Done for world entities (2026-12-10, `refactor/entity-world-kinds`): `Entities` holds per-kind world fields
   (`HeldWorld`: `HeldWall` brake-wall bounds `+0x80..+0xa0` & enabled `+0xc0`, `HeldDummy` fence links `+0x64/+0x68`,
   pos `+0x6c..+0x78`, segments `+0x7c/+0x80`, radius `+0x84`, group `+0xb0`, `HeldMesh` collision mesh bounds
   `+0x70..+0x90`, vertex base `+0xa0` and the ray test's tags `+0xb0..+0xc0`, which `CollisionView::mesh_tag` reads
   through the table since the boot store's blocks retired (issue 25: the step failed on a wheel crossing a stream)),
   owned, poisoned, and lowered when dirty; `CGround` has no extra fields beyond flags/grid.
   Stage 4 complete.
5. Boot builds the world from the game files; the lift from the image goes.
   Done (2026-12-10): `Stage`, `Core`, `CarCollision` (`CellTable` + `CellLinks`), `Entities`, and all seven
   `CarTyped` subsystems (`CarBoot`: `CarStruts`, `CarVcu`, `CarDrive`, `CarEngine`, `CarTyres`, `CarWheels`,
   `CarOwn`) are built directly at boot, updated through `ngp_init(&mut Typed)`, and installed once via
   `Runner::set_typed` (and cloned across `snapshot`/`restore` and `set_app_state`). Runtime stepping, `assist`, and
   `reset_strut_dampers` never lift from the image (nor does the boot's `UpdateA720`, 2026-12-15). The boot records explicit entity membership and world fields from the ground,
   wall, water, prop, car and fence constructors (`BootEntity`); state/child lists, parents, owners and exclusions
   are built from constructor order. `CellTable` takes the grid constructor's header and flat filled slots;
   `CellLinks` takes the known blocks and entities' fixed links, with no image graph walk. Nothing refreshes them
   from the image after `UpdateA720`/`ngp_init` (`UpdateMrr` runs on the held ones); the owned entity/link words match
   the lift before setup and the same entities after it on dry snow, wet gravel and wet tarmac
   (`the_boot_world_has_every_owned_word_before_and_after_setup`),
   and all seven car subsystems match with zero owned-state reads across 224 boot combinations
   (`the_car_state_reads_no_owned_word_with_fresh_and_carried_damage`). Stage 5 complete.

## Scenery

Scenery collision comes from the `.trk` collision meshes (kind `0x16`, loader 0x46e300), not `.col`, emitted at
load as hard collision. Placements to solids in `stage/layout/placement.rs` (`E46_Notify67d0` 0x5267d0,
`E39_EntfCreate` 0x502070; index = `physics.lsp` `DefManager` order: 1 `GENERIC`, 13 `STREET_SIGN`, 21
`BANNER_FENCE`, 24 `PIG`, 25 `TRAFFIC_CONE`, 28 `LOG`, 30 `LOG_POLE`, 31/32 wooden fence bar/pole). `GENERIC`
has inverse mass 0 and never wakes; props sleep in list460 until a contact wakes them (`E38_004FCA20` 0x4fca20),
then emit `CSigSolidGeneralState` from `CSolid::Vf28` (0x52c620), id = handle `0x9c40` + the `.lbs` (1,6) record
index. A contact's surface is the mesh material byte (`0x79` Bendable_Tree, tested by `E37Flag4AC0` 0x4f4ac0).
Surface wetness: the `.mat` entry named with the race's wear and wetness words maps cells to material tags (wet tarmac
37/38/39 dry/damp/wet); `CWheel::Unk9900` passes each tag's class (`entry+0x148`) and `WaterFactor` (`entry+0xe8`, 0
dry to 1 wet) to `CScratch::BlendTable` and blends the same `+0xe8` into the tyre's copy (`scratch+0x288`), so there is
no second wetness. RSF 122 / 117 wet: tags 39 / 71, WaterFactor 1. 12 RSF stages (457 460 468 479 480 553 554 564 568
569 584 585) have no wet entry: wet builds no table and every cell is tag 0 (μs 0.95, class 0, WaterFactor 0: on the tarmac tyre, class base factor 0.90,
a static 0.83 after the temperature grip) (`--tyre-probe`, `materials` example).
Fences (`.fnc`) are cloth and never touch the car.

## Damage

`src/car_body/damage*.rs` (offsets, functor tables, levels and clamp in the file docs). Four table values at
`+0x2a88..+0x2b90` are 0.1f: `load_defs::damage_ops_tables_match_lcb1_load_dump`.
Each functor is named after the part whose handler word it changes: the word's `NRepair::C*Damage` reader (RTTI names,
rbr-recomp `RBR_E39_Damage*.cpp`: radiator `+0x3b00`, oil cooler `+0x3b0c`, oil pressure `+0x3b08`, clutch `+0x3a9c`,
water pump `+0x3af4`, hydraulics `+0x3aa8`, starter `+0x3a94`, brake circuit `+0x3a98`, gearbox factor `+0x3aa0`,
driveshafts `+0x3a30`, differentials `+0x3a1c`, windshield chips `+0x3dc4` and cracks `+0x3dd8`) or the light block's
lamp kind (`notes/renderer.md`). The reconstruction's own functor comments (gearbox, head gasket, suspension arm, ...)
disagree with those readers and are not used.

## Tweak keys

The `.lsp` keys per class: [data/physics-lsp-fields.md](../data/physics-lsp-fields.md); the exe's NTweak key tables
come from rbr-recomp's `scripts/tweak-keys.py`.

`CBase::Parse` (0x52f0c0) runs at load (setup 0x48d940, tyres 0x48d9f0, `E46_InitPhysics` 0x5266d0, file emits of
`CMultiSignal1<char *>` 0x47e840), in the season (0x5d6310, 0x5d6450) and in the tweak menus (bit-field menu
0x530233). The load builds from the reader's items (`ntweak::plan`); the token-table binding was dropped unused (the original's tokenizer, 0x52ec80, is described in `notes/formats.md`). The class is the object's vtable (RTTI; `CLASSES` in `rbr-step` `ntweak.rs`); the
season's two classes have no key table and decline.

## Coverage gaps

No recorded drive reaches, so nothing checks: damage and crash paths (wall penetration, retire, detach, `Impulse640`),
VCU aids with the gate's aids-off drive (the aids-on drive reaches them without a recording), load and teardown
(`tests/load_*.rs` compare the load dumps), snow and tarmac data, replay and ghost paths, NTweak menus. The original's
traps: a signal index at or past 0x20 (`CMultiSignal1::Emit`, int3) and a drive-line index at or past the count
(`CDriveLine::LerpAt`, int3; `Split17C`, `Vf98x`, `Test7910` decline there).
