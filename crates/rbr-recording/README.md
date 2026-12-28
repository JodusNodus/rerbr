# rbr-recording

Readers and writers for the harness recordings and for the live records `rbr-standalone --live` sends the viewer.
FRM1 layout: `src/lib.rs`; context: [notes/verification.md](../../notes/verification.md#recordings).

## Record tags

FRM1 frames are the recordings (`drive-*.bin`). A live process answers each control payload with an FRM1 frame,
then HUD1 or HUD2 and DMG1, then the tagged records, and last SCN1, which ends them (`live::Answer`).

| Tag | Module | Payload |
| --- | --- | --- |
| `FRM1` | `lib` | one physics step: counters, substeps, control, `CCar`, four `CWheel` blocks |
| `HUD1`, `HUD2` | `hud` | gear, engine speed, car speed; HUD2 adds the race clock |
| `DMG1` | `damage` | damage zones |
| `SCN1` | `live` | awake scenery poses (a count, 32 bytes each); always last |
| `STP1` | `realtime` | one step's force and control, between the answers |
| `INP2` | `input` | the viewer's device input, sent to the process |
| `PEK1` | `peek` | harness pointer-probe log |

A tagged record (4-byte tag, u32 length, payload) is a type with its tag (`live::Record`): the trait's implementations
are the list of them, each documented in its module. To add one, implement `Record` for its type, push it in
`rbr-standalone`'s `live::answer_bytes` and take it where it is used with `Records::get`. Readers skip tags they do not
know, and a record may be missing.

`pose` reads car and wheel poses from a frame (offsets with evidence in `src/pose.rs`).

## Tools

- `rec_info <file>`: frame count, substeps, first and last steps.
- `drive_path <file> [--every N] [--csv out.csv]`: position, speed and heading every N steps.
- `peek_info <file>`: summary of a peek log.

## Checks

`cargo test -p rbr-recording`. `tests/drives.rs` needs `RBR_RECORDINGS` (and `RBR_DATA` for the start check): every
frame finite, unit quaternions, wheel anchors within 3 m, speed under 100 m/s, start within 3 m, and the body frame
(z-up, forward is body -Y, front wheels at y ≈ -1.09).
