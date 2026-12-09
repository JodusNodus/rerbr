# Car model (ours, design, not built)

One description of a car that every physics model can run from: NGP's (through an adapter that writes its pack), ReRBR's
own experimental models, an AC-style model, and models we have not written yet. It describes the car as built, not any
simulator's parameters. Agreed with the user 2026-12-09 as the direction; nothing here is implemented on `main`.

Starting point: `crates/rbr-car-spec` v1 (branch `tools/ac-car-poc`, the AC car work): a typed `CarSpec` in SI units and
ReRBR's frame, JSON, no NGP names; AC cars convert into it and an adapter writes an NGP pack from it
(`notes/ac-cars.md` "Car spec" on that branch). The design plans that motivated this note are on the same branch:
`notes/ac-physics-integration.md`, `notes/ac-physics-driveline.md`, `notes/ac-physics-suspension.md`.

## Principles

- The car, not a simulator: hardpoints, masses, characteristic curves, real component kinds. No strut fits, gear slots,
  type bitfields or other encodings of one simulator in the core.
- Every value has a source and a confidence: measured, published, derived (by a named rule), from an AC mod, from an NGP
  pack, or a guess. Per-value provenance is what makes a car "verified" and shows what is still borrowed.
- A subsystem can be described at the level its source gives: full hardpoints (AC), a few published figures (roll centre
  height, camber gain), or a fitted strut (NGP). An adapter uses the richest level present and derives the rest by
  documented rules, never silently.
- Curves are values: a scalar, a 1D or 2D table, each with units (torque against rpm and throttle, lift against ride
  height and pitch).
- SI units, ISO 8855 frame (x forward, y left, z up), as v1.
- Simulator namespaces hold what only one simulator needs (`ngp.*`: thermal constants, damage hinges, tyre tables;
  `ac.*`: AC-only extras). The core stays neutral; core plus a namespace round-trips that simulator's car losslessly.
- A setup is a patch over the car: each adjustable value names a field of the model with its range, step and default, so
  setups are not tied to one simulator.
- Overlays (the opt-in experiments on NGP cars with better data) are patches too, kept local, never committed.

## Sections

| Section | Content |
| --- | --- |
| Identity | name, year, class and regulations, sources |
| Mass | sprung body, each unsprung part, fuel and crew: mass, centre of gravity, inertia each |
| Suspension (per axle) | a kind (strut, double wishbone, multilink, semi-trailing arm, live axle, de Dion, leaf spring, ...) with its hardpoints; a generic rod-and-joint list as the fallback for any other linkage; force elements (spring, damper, bump stop, packer, anti-roll bar), each with its line of action and characteristic curve; bush compliance optional; steering rack and column |
| Powertrain (a graph) | engine (torque map, friction, inertia, turbo, limiter) → clutch (capacity curve) → gearbox (ratios, shift kind and times) → centre coupling or diff → axle diffs → shafts (compliance optional) → wheels; a diff is a kind (open, locked, plate with power/coast ramps and preload, viscous, torque-biasing, coupling, active map) plus a split ratio |
| Brakes (per wheel) | disc and caliper geometry, pad friction (optionally against temperature), bias, handbrake |
| Aero | elements (body, wings) at their positions, coefficient tables against ride height, pitch, yaw and angle |
| Tyres | the physical tyre (size, construction, compound, pressure); parameter sets per tyre model (brush, NGP, Pacejka, ...) |
| Controllers | ABS, traction control, launch control, anti-lag, active diff maps: inputs, outputs, tables (AC's `ctrl_*.ini` fit here) |
| Collision, damage | a collision mesh reference; damage optional and simulator-specific |

## End state (user, 2026-12-09)

The physics knows only this car model, not NGP's pack format. NGP packs become one import format among others (NGP pack
→ spec), as AC cars are. The car init builds the typed state from the spec; the faithful profile reads its NGP-only values
from `ngp.*`, and the round trip (test 1, plus bit-identical drives) is what keeps it bit-exact on the way. The writer
spec → NGP pack is temporary: it goes once the car init reads the spec directly.

## Use

- Importers fill it: AC car → spec, NGP pack → spec (core plus `ngp.*`), published data → spec.
- Adapters read it: spec → NGP pack (while NGP's physics runs), spec → kinematics tables for our suspension, spec →
  driveline rules, spec → multibody for an AC-style or future model. Each adapter declares what it reads and how it
  fills a gap.
- Our own models read the core only, never a simulator namespace.

## Tests that the design holds

1. NGP pack → spec → NGP pack is lossless (core plus `ngp.*`) for all 42 RSF cars.
2. AC car → spec keeps everything AC's physics reads (checked against rustyAC's loaders; rustyAC is a reference only,
   `notes/status.md` decisions).
3. Our models run from the core alone.
4. A car described only by published figures still gives a drivable car through documented derivations.

## From v1 to this

v1 lacks: suspension kinds beyond strut and double wishbone, the powertrain graph (it has a flat diff list), curves as
values, per-value provenance (the converter's report has it, the spec does not), description levels, simulator
namespaces, setup parameters. Evolve v1 rather than start over; first milestone test 1 (the NGP round trip), which proves
the format on 42 known cars without any new physics.

Prior art to read before the schema (from memory, not re-checked): MSC Adams/Car (templates per suspension and driveline
kind, hardpoints, subsystems), Project Chrono's vehicle JSON (modular suspension, driveline and tyre templates).

Timing (2026-12-09): after the suspension force-path proof of concept (branch `physics/suspension-force-path`) shows
whether deeper physics changes are worth it.
