# The car file (`car.json`)

`rbr_car_spec::car::Car` describes a car as it is built: masses, hardpoints, characteristic curves, real component kinds. The
fields, their units, the frame, what an absent one means, provenance, variants, setups and namespaces are documented on the types
in `crates/rbr-car-spec`; a car's folder and what is checked of its file in [cars.md](../docs/cars.md#carjson).

| Reader | Takes |
| --- | --- |
| Physical (`rerbr-car-physics`) | The core alone: it clears the namespaces before it builds the car |
| NGP | A pack's own files. For a car with no pack, the files `rbr_ngp_car::init_nodes` makes from the core and the `ngp` namespace; a car without the namespace is refused |
| The game around Physical (`physics/physical/rest.rs`) | The core, and from an imported pack's namespace the force feedback's sensitivity and the whine's peak torque |
| The viewer | `lights` |

`rbr_ngp_car::read_car` is the way to read a file: it also places a double wishbone's or a multilink's hardpoints in the frame of
the car's pack and gives a garage range kept in NGP's name its core field.

## Adding a field

- It says what the car is, in SI units, and never one simulator's encoding (a fit, a slot, a packed word). What only one simulator
  needs goes in its namespace.
- Every rate is along its element's own line. No field's meaning depends on where the car came from: a source that knows wheel
  rates states an element at the wheel with a motion ratio of 1.
- It is optional and left out of the file while unset, so a file without it reads and writes as it did and `VERSION` stays. A
  change of what an existing field means raises `VERSION`: a file of another version is refused, not converted.
- A variant or a setup may patch it where the car leaves it out: `Car::resolve` puts the key in and refuses one the format does
  not know.
- Where an NGP key means the same, the pair goes into `rbr_ngp_car::slots`, the one table the import, the export and
  `init_nodes` use.

## An NGP pack as a car file

`ngp-car import PACK OUT.json`, `export`, `coverage` and `pose` show it on a pack.

- **Text with holes.** The namespace holds the pack's files as lines of text, `{{field}}` where the core owns the value. NGP's reader is
  a token stream without a schema (comments count, tables are bare rows of numbers), so records of keys could cut it wrongly; text
  cannot. An export differs from its pack only in how a number is written (`1395.0` as `1395`) and in the white space inside a
  claimed value.
- **Claims.** A key belongs to the core only if its value, converted there and back, reads as the same `f32`; the import checks each.
  The rest stays text: `Features_NGP` (drive, differential kinds and feature bits in one word), the strut's own numbers
  (`StrutDimX/Z`, the `_SF` points: what they mean as a car is the derived pose), thermal and damage constants, the tyre model's
  tables.
- **A surface's own body.** NGP loads the surface file over the common one, so a mass, a centre of gravity or an inertia it restates
  is what drives: the Audi quattro A2 is 1200 kg on tarmac and 1300 kg on gravel. 11 of the 42 RSF packs restate one. These become
  the variant's patch.
- **Strut rates.** NGP loads its strut along the knuckle's slide axis ([Force path](physics.md#force-path)), so its rates are not
  the element's. The import multiplies them by a factor of 1.04 to 1.27 over the 42 packs, and the export divides by it
  (`strut_rates.rs`).
- **Ride height.** NGP's springs carry the hubs, ours the car above them. The import shortens each spring's free length by
  what its hub's weight presses together, 5 to 22 mm, so the car stands as high on both, and the export adds it back.
- **The pose at init** (`suspension[w].at_init`) stands at the travel the physics starts the struts at, near full extension: a pack's
  front wheel can show positive camber there. At a live wheel's travel (`ngp-car pose`) the view gives the live wheel's camber, toe
  and hub (Fiesta Rally2: front -1.66° against -1.67°, rear -2.24° both).
- **Held by** `rbr-ngp-car/tests/roundtrip.rs` over every pack under `RBR_CAR_PACKS`, by the boot's
  `the_walk_from_the_spec_is_the_walk_from_the_files` over the retail slots and the RSF packs, and in drives by
  `scripts/ngp-car-drive-check.sh` and `scripts/ngp-car-spec-drive-check.sh`.

Our own cars go the other way, from the core to NGP's values: [ngp-fill.md](ngp-fill.md).

## Decisions

| Choice | Why | What would change it |
| --- | --- | --- |
| NGP boots from a pack's own files, not through the car file (owner) | Fewer steps between the pack and a physics kept exact | NGP's port no longer kept exact |
| One version is read, no converters of older ones (owner) | A car can be installed or converted again | Files players make by hand |
| No loaded pose beside `at_init` | It needs the strut's whole force model; from the spring rate and the weight alone the travel is 5 to 35 mm off | A reader that needs one before the car has settled |
| No bite window of the clutch, no road-wheel lock of an NGP pack | No source states the first; the pack's linkage gives the second (0.39 to 0.59 rad inner over the 42 packs) | A source |

## Open points

- `at_init.contact`: its place across the car is not verified, only its height.
- 27 of a pack's 79 garage ranges have no core field and keep NGP's name (`ngp:<group>.<name>`; Lancia Delta HF 4WD): spring lengths,
  the drop and final drive rows, gear torques, the map ranges.
