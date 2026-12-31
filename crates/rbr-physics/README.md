# rbr-physics

Bit-exact ports of the 1.02 physics functions, with NGP 7.4.778's own. The step in order, where each quantity is, the float
rules, the porting rules and the store seam: [notes/physics.md](../../notes/physics.md). NGP's side:
[notes/ngp.md](../../notes/ngp.md). What checks it: [notes/verification.md](../../notes/verification.md).

## Code style

The crate is physics code in its own terms that produces the original's bits, not a transcription of the
decompile. [`tyre/heat_transfer.rs`](src/tyre/heat_transfer.rs) is the reference.

- Model code (a subsystem's modules outside `layout`) names physical quantities and roles: `carcass_radius`, `spin`,
  `slip_ratio`, `heat_flow_to_air`, `TyreShape`, with units in the docs. Inputs that belong together are a type.
- No addresses, offsets, original function or class names, calling conventions, registers or `st0` in model code or
  its docs. They live in `layout`/`layout/` (memory), the step (`src/step`, named after the original's
  functions), `ports.csv` (address to Rust item), the tests and the notes.
- A name says what the evidence shows: a tweak key, the formula's role, units and values. Where the meaning is not
  known, a neutral role name (`blend_weight`) documented as named by use, never `f_1e8` or `w7c`, and no invented
  physics.
- Constants are plain literals or `std` constants (`TAU`, `293.14`, `0.78_f32 as f64`), not bit patterns, where the
  value is exactly the same.
- Exactness first: every kept computation keeps its operation order and rounding (`fpu` helpers for the x87 chains,
  comments for unordered compares like `maxss`).

## The original's classes by module

| Module | Ports |
| --- | --- |
| `vcu` | CVehicleControlUnit |
| `spring_damper` | CSpringDamper, E48 |
| `tyre` | CTyre and the CScratch step |
| `wheel` | CWheel, E51Wheel |
| `car_body` | CCar, CCarBody, damage, lights, aero |
| `engine_driveline` | CDrive, the drive line (in `rbr-world`), CEngine, E39-E43 |
| `rigid_body` | CSolid, E47 |
| `entities` | CEntity, frames, CGround, CHingedRigidBody |
| `physics_core` | CPhysics step, detectors, mounted bodies, passenger, E45/E46 |
| `collision` (in `rbr-world`) | E33 bodies, E34 brake walls, E36-E38 |
| `ntweak` (in `rbr-world`) | the walk that applies a `.lsp` file's keys |

`math` and `fpu` are in `rbr-math`; `mem`, the stage and the storage's foundation in `rbr-world`. This crate re-exports them.

## ports.csv

One row per ported function: `addr,module,rust_item`. Add the row in the commit that adds the port and keep rows
sorted by address. `tests/ports_manifest.rs` checks that each module and item exists, in this crate, `rbr-math` or `rbr-world`.
