# NGP's physics: the step and the exact ports

`crates/rbr-physics` holds the 1.02 executable's physics functions with NGP 7.4.778's behaviour, bit for bit: where NGP
edits or replaces a function the port has NGP's version, and no 1.02-only arm is left. It is frozen at tag
`ngp-frozen`. What NGP itself does is in [ngp.md](ngp.md), the crate's style rules and modules in its
[README](../crates/rbr-physics/README.md), the checks in [verification.md](verification.md). ReRBR's own physics
(Physical) is a car of its own outside this crate ([reference](../docs/physical-reference.md)).

The asm notes and field tables of each subsystem are `rbr-recomp/notes/physics/*.md`, the original's sources by address
`rbr-recomp/src/`.

- `rbr-world` holds what the port and the physical car share: the stage, entities, collision, drive line, memory and
  storage. `rbr-physics` depends on it; the physical car depends on it and not on `rbr-physics`.
- `rbr-math` holds the float helpers, `rbr-formats` the parsers and the exe's data words.
- `rbr-standalone` boots a car on a stage and runs the step; `rbr_gameplay::game::Game::frame_with` asks for the steps
  through `PhysicsStep`, which ends in `step::runner::Playback::step`.

## Units and frames

- SI: m, s, m/s, rad/s (engine speed too), N, N/m, K, Pa. Mass and inertia are stored inverted (`InverseMass`,
  `vecLocalInverseInertiaDiagonal`).
- The world is z up, right handed. The stage files are y up, left handed; the renderer swaps y and z
  (`crates/rbr-render/src/coords.rs`).
- The car's axes: x lateral, left positive; y longitudinal, forward negative; z up. The origin is each pack's own, not the
  ground ([ngp-fill.md](ngp-fill.md#frames)).
- A step is 1/720 s (`MaxTimeStep`, written by NGP's `stage::layout::init::stage_init`). Retail 1.02's is 0.007 s
  (`rbr_recording::STEP_SECONDS`).

## Step

`physics_core::step::step_forward` (`CPhysics::StepForward`, 0x5273a0) runs one step a call. The hooks below are virtual
slots of the entities; `step/entities/dispatch.rs` says what each class does in each.

1. **Controls.** `car_body::control::apply_control` takes the step's payload (`rbr_gameplay::control::CarControl`). While
   the car's override timer runs, a neutral block with the handbrake on takes its place.
2. **First step only:** the init pass (slot 0x48) on every active body.
3. **Pre-step** (0x20): the step counter goes up; the car refreshes its collision grid's edge.
4. **Bodies**, `physics_core::step::step_bodies`, three walks over the active bodies (the car and woken props):
   1. the children's force input, then gravity (`physics_core::accumulate::accumulate_forces`);
   2. force to acceleration. The car: drag and spin damping, brake-wall friction, the gyroscopic torque
      (`car_body::forces::apply_forces`), then `rigid_body::force::force_pass`;
   3. per body, its integration and right after it its child walk. The car's integration is `car_body::step::step_car`:
      passenger, rigid body (`rigid_body::integrate::integrate`), brake-wall raycast and impulse, hinged and mounted
      parts, timekeeper, retire check. Its child walk is `car_body::controls::step_controls`: steering slew and rack, the
      VCU (`vcu::step::step`), the drive (below), the wheels (below), the anti-roll bars, the force-feedback torque.
5. **Post-bodies hook** (0x24).
6. **Contacts**, on every step unless `SUB_STEPPING` is set (`physics_core::pacing::contact_due`; off on every recorded drive).
   With `CHECK_COLL`, `physics_core::contact_loop::collide_window` over a window of 20 steps: detect, take the earliest
   event, step the touching bodies back to it, solve, advance the rest; an event later than 1.1 of the window ends it.
   With `CHECK_PENETR`, the penetration check, and on a hit the solver's correction and solve. Then the solver's pass over
   its rows, the post-contact hook (0x54) and the init pass (0x48) on the active bodies.
7. **End of step**: hook 0x98 on the bodies that have one (the car's respawn countdown), then the clock
   (`physics_core::pacing::advance_time`: the sum rounds to f32 at 24-bit precision, to f64 at 53).

The forces of the wheels, tyres and struts (4.3) reach the body's velocity in the next step's force walk (4.2).

**Drive**, `engine_driveline::layout::step_drive`: the engine through NGP's wrapper (wear and death in `engine_output`,
the air from `car_body::atmosphere`, `layout::engine_step`, NGP's torque `engine_output::torque`); the starter; each
wheel's brake (`brake::brake_step`); gear and clutch (`drive_worker::clutch_torque`); NGP's downforce; the losses and the
diffs' lock torques (`diff`); the driven wheels (`axle::axle_worker` for drivetrain types 4 and 5, else
`drive_worker::wheel_worker`; `DriveType` 3 runs `drive_worker::pair_worker` in place of all of it).

**Wheel**, `wheel::layout::wheel_step`: the suspension's geometry at the strut's travel (`wheel::layout::refresh`), the
ground probe (three rays, their surfaces blended by `wheel::tag_blend`), the tyre (`tyre::step::step`, inside NGP's speed
and surface scaling `tyre::step_scale`), the strut (`spring_damper::layout::step` with NGP's `bump_stop`), the tyre's
temperature relaxation.

Nothing is returned: the step leaves the state held in the runner. Code outside the physics reads it through
`step::read` (plain values, one file per area) and never writes.

### Where a quantity is

What the step above does not name (paths under `crates/rbr-physics/src/`, `world:` under `crates/rbr-world/src/`).

| Quantity | File |
| --- | --- |
| Tyre slip, sticking against sliding | `tyre/slip.rs` |
| Contact patch, normal force | `tyre/contact_patch.rs`, `tyre/solve.rs`, `tyre/forces.rs` |
| Friction curve, grip limits, friction circle | `tyre/friction_curve.rs`, `tyre/friction_limits.rs`, `tyre/end_slips.rs`, `tyre/grip.rs` |
| Surface friction, soil drag, inclination | `tyre/surface.rs`, `tyre/soil.rs`, `tyre/inclination.rs` |
| Tyre heat and wear | `tyre/heat.rs`, `tyre/relax.rs`, `tyre/heat_transfer.rs` |
| Torque curve, engine heat and turbo | `engine_driveline/engine.rs`, `engine_driveline/layout/engine_sim.rs` |
| Gear ratios, gear logic, torque split | `engine_driveline/drive.rs`, `engine_driveline/drive_worker.rs`, `engine_driveline/drive_wheels.rs` |
| Automatic shifting, launch clutch, rev cut, diff maps | `vcu/gear.rs`, `vcu/clutch.rs`, `vcu/cut.rs`, `vcu/locks.rs` |
| Damage | `car_body/damage*.rs`, `engine_driveline/engine_output.rs` (`damage_factor`), `wheel/axes.rs` |
| Force feedback | `car_body/steering_ffb.rs`, `world:ffb_curve.rs` |
| Collision grids and queries, contact solver | `world:collision/`, `physics_core/detect.rs`, `rigid_body/contact.rs` |
| Ground, materials, drive line | `entities/ground.rs`, `world:stage/`, `world:entities/`, `world:drive_line.rs`, `world:line_search.rs` |
| Values from `.lsp` | `load/`, `world:ntweak/`, `store/defs.rs`; keys: [1.02's](../data/physics-lsp-fields.md), [NGP's](../data/ngp-lsp-keys.md) |

`ports.csv` maps each original address to its Rust item.

## x87 and float rules

NGP's own functions are SSE on f32. The 1.02 functions run the x87. In the race they run on NGP's own thread at Windows'
default control word 0x27f, 53-bit precision; the load runs on the game's thread at 0x7f, 24-bit, which Direct3D 9 sets.
`fpu::precision()` is the thread's, set by the host (`fpu::set_precision`, `Precision::scope`).

| Asm | Rust |
| --- | --- |
| SSE scalar on f32 | `f32`, same operation order |
| one x87 op, then `fst dword` | `f32` at 24 bits (f64 then `as f32` at 53) |
| x87 chain, st0 carried | f64 with `fpu::round_x87` after each op (`round24` where the precision is always 24) |
| float returned in st0 | return the chain's type; the caller stores or keeps it as the asm does |
| `fsqrt` | correctly rounded at the precision (`f32::sqrt` at 24 bits) |
| `fsin`/`fcos` | `math::trig` |

- Precision control rounds arithmetic only: `fld` and `fst` of a double are exact. The x87's exponent range exceeds f64's:
  check a new chain whose values can leave about 1e±308.
- Follow the asm's operation order, not the reconstructed C++ (the compiler reassociates). An SSE result stored to f32
  before an x87 part is a rounding point.
- SSE NaN and infinity: `math::sse::{add, sub, mul, div}` return the quieted NaN operand (the right one first) and
  `0xffc00000` for an invalid operation. Use them where an operand can be NaN or infinite.
- `rsqrtss` and `rcpss` are 12-bit table approximations: `math::rsqrt`, `math::rcp`.
- Comparisons copy the asm's branch sense, so a NaN goes the same way: `!(a > b)` is not `a <= b`; `comiss` with `jbe` is
  taken when unordered (`math::le_or_unordered`). No `f32::clamp`, `min` or `max` on a value that can be NaN.
- Float to int is never `as`: `fpu::trunc_i32` (`cvttss2si`), `math::ftol::trunc_i64` (`_ftol2`).
- Constants keep the exe's bits (some differ from the literal: 0x3d4cccd0 for 0.05). Float bits held in an int stay `u32`.
- An arm64 host's default NaN is `0x7fc00000` where the original wrote `0xffc00000`. A comparison accepts "NaN for NaN" only
  at a named site, never as a blanket tolerance.

### Stack residue

The original reads stack words nothing has written in the step: the w lane of a vector stored as three floats and copied as
four, the argument slots a callee leaves for the next call. The port gives such a word `mem::RESIDUE` (0): a lane of 0.0
makes no NaN, infinity or denormal in lanewise arithmetic. Every site was filled with a NaN on recorded drives, which
changed only words that carry garbage in the original too; those are masked by name (`step/runner/compare.rs`,
[verification.md](verification.md#masks)). A site no recorded drive reaches is unproven ("Open points").

## Porting rules

- Ports are pure functions over typed values. Raw offsets and `Mem` stay in the subsystem's `layout.rs` or `layout/`.
- The asm decides, not the C++ reconstruction: where that has a bug (uninitialised arrays, indeterminate scales), port what
  the original does.
- Look the address up in `ports.csv` before porting: a ported function is called, not copied. The row goes in the port's
  commit.
- Hooks and signal emits run in the original's call order.
- A refile (sleep, wake, detach) during a walk ends that walk, as in the original: a walk reads the next link after the
  call.
- A virtual slot is a `match` on the entity's kind (`entities::layout::kind_of`); an unknown vtable panics.

## Exe data

The boot maps the 1.02 exe's `.rdata` and `.data` as zeros and lays over them the words a run reads before writing them
(`rbr_formats::exe_data`, generated from `data/exe-words.txt`). No exe code is mapped. A port that reads a word not listed
reads 0. After porting a new exe read, and when a drive differs from its recording at frame 0, run the drive on an
`exe-reads` build and merge its dump: `scripts/gen-exe-data.py`'s docstring has the commands. A tyre class or a fence type no
earlier run had used is such a word.

## Store seam

The boot builds the original's objects at their original addresses, because recordings and carried damage hold pointers. The
step runs on typed state.

- `store::typed::Typed` is what a step holds: the car's subsystems (`CarTyped`), the physics core, the stage, the entity
  table and the definitions. Each subsystem's `layout/typed.rs` (or `*_typed.rs`) tables its words once, by offset.
- `store::boot_store::BootStore` holds every object the boot builds, by address. The boot's end decodes them into `Typed`,
  and `Runner::set_typed` takes it over. From there the image is the constant blocks alone (`store::const_blocks`): a read
  outside them, and any write, panics.
- Definitions are constant after NGP's init (`store::defs::Defs`, found by the definition's address). A restart installs the
  snapshot's `Typed`.
- A subsystem's store trait names its load and store groups where it has more than one store: `Mem` for the boot and the
  tests, a view over `Typed` for the step. Sequences are generic over the trait, never `dyn`.
- State whose runs re-enter through the host (drive, engine, wheel, car, core) is borrowed per access, never over a host
  call; struts and tyres per run.
- Entities are `EntityId`s in one table (`rbr_world::entities::layout::Entities`): lists, parents, owners, exclusion sets,
  solver rows and events hold ids. Addresses remain where the recording compares them.
- The frame record a recording is compared with (`frame_bytes`) is the boot's car and wheel bytes with every typed word laid
  over.

## Wheel

### Force path

NGP's wheel has one coordinate, the strut's travel `q`. `spring_and_slip` loads it with the tyre force along the knuckle's
slide axis `n` and moves the hub along `n`, while the pose moves it along the wishbone's arc: the force and the motion do not
share a direction. Over 42 RSF cars at the static travel the angle between them is 7.6 to 16.2° at the front and 3.9 to
11.4° at the rear, and the hub moves 1.04 to 1.13 m per metre of `q` at the front, 1.03 to 1.09 at the rear. So the slide
axis's lean sets jacking and roll; `rbr-ngp-car` lays it along the contact patch's path for a filled car.

## Collision and contacts

- The wall table is read eight floats at a time at an 8-byte stride, as the original does.
- `ColGrid` names its vertices `edge`, its edges `pair` and its vertex count `edge_count`; `MeshGrid` says vertices and edges.
- The collect's contact slots (`E36Collect`, 8 of 0x40 bytes) are state, not scratch: they carry lanes from one call to the
  next.
- The drive line's table holds 10,000 points and the original traps past them. A longer line goes on after the count
  (`drive_line::entry_at`). The arc position is an f32 index: past 16,384 points its fraction is 2^-9.

## Scenery

- Scenery collides with the `.trk` meshes (kind 0x16), not the `.col`.
- Props sleep until a contact wakes them (`stage/layout/placement.rs`). `GENERIC` props have inverse mass 0 and never wake. A
  prop's kind is its index in `physics.lsp`'s `DefManager`.
- A contact's surface is the mesh's material byte.
- A `.mat` entry is picked by the race's wear and wetness words, and its cells' material tags carry the wetness: the tag's
  `WaterFactor` (0 dry to 1 wet) reaches the tyre through the wheel's blend, and there is no second wetness. A stage without
  an entry for a wetness gets no table, so every cell is tag 0 and dry. Twelve RSF stages have no wet entry: 457, 460, 468,
  479, 480, 553, 554, 564, 568, 569, 584, 585.
- Fences (`.fnc`) are cloth and never touch the car.

## Damage

Each damage functor (`car_body/damage_functors.rs`) is named after the part whose handler word it changes, taken from that
word's `NRepair::C*Damage` reader or its lamp kind. The reconstruction's own comments on the functors (gearbox, head gasket,
suspension arm) disagree with those readers and are not used.

## Decisions

| Choice | Reason | What would change it |
| --- | --- | --- |
| The port stays bit-exact, NGP's oddities included | NGP is the reference, and a recording can only prove equality | Nothing. A different behaviour goes into Physical |
| NGP's strut keeps its slide-axis load | The hub's own path was tried on 42 cars (40 m circle to 70 km/h): roll 12 to 26 % less, the front 7 to 22 mm lower at rest, stage time within 0.1 %. It is another car, not a mend | Nothing. Physical has its own suspension |
| Residue is 0, not the stack's bytes | No recorded drive reads another value from those words | A drive that differs from its recording at a word fed by one |
| The step runs on typed state, not on a memory image | The image hid who owns a word, and a stale one went unseen | Nothing |
| Memory the original reads and never writes is 0 in our load | It read whatever its heap held, so there is no right value to copy | A recording that needs another value |

## Open points

- Code no recorded drive reaches is unchecked: wall penetration, the brake-wall impulse, retire, detaching parts and their
  residue lanes, the replay snapshot, a mounted body's pull, the motion probe's vote. No recording has the VCU's aids on. A new
  recording from tag `ngp-frozen` covers a branch.
- A collision mesh with vertices and no faces (RSF 643's `Cube.004`) builds a grid without a BSP. The original runs its tree
  test on whatever its heap held there; `mesh_grid::build` leaves the status 0.
- The original traps on a signal index past 0x1f and on a drive-line index past the count; the port declines or panics there.
