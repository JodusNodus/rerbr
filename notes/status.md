# Status

What is open, and the decisions that govern more than one area. A decision or a gap of one area is in that area's note; the
notes are listed in `AGENTS.md`. What plays today is in the [README](../README.md).

## Open: never compared with the original

These work and have tests, but no run of the original game has confirmed them. Recording one needs the tools on the tag
`ngp-frozen` ([verification.md](verification.md#original-recorded-drive)).

| Area | What |
| --- | --- |
| Damage | Levels 0 and 2 of the damage option |
| Penalties and ends | The 20 and 35 s for outside help; a retire in a championship; the end page of a wreck; a stop in the finish zone; a full 945 s replay buffer |
| Start | The frames the go lasts; a championship start; the start marshal; the moving start (seen in playback only) |
| Timing | A drive that beats a record; a ghost with a penalty |
| Championship | The service park's time-out and NGP's tyre rows in it; a season's results; the original reading our save |
| Setups and aids | A changed setup; a setup slot saved by the original; each driver aid changed |
| Rally school | The judging, the ghost's timing and the briefing's camera |
| Scenery and view | Animals, a bird hitting the car, the chase camera, the result page after a real finish |
| Community stages | Any RallySimFans or BTB stage |

The NGP gate drives one car on tarmac and gravel. A matrix over every car and surface, with damage and collisions, is not
driven on main.

## Open: missing or unfinished

| System | What |
| --- | --- |
| RallySimFans stages | Textures from a stage's other variants; encrypted stages are not read |
| BTB stages | Bump, specular and multiply-add materials ([btb.md](btb.md)) |
| Car packs | The option folders in a pack |
| Profile options | Which of the original's the launcher should show: the owner's choice |
| Sound | The extras (handbrake, fan, windows, thunder and others) and a co-driver pack against its plugin are not judged by ear; when the co-driver's options silence a call is inferred ([sound.md](sound.md)) |
| Particles | Rates against pictures of the original |
| Car lights | A recording without our live data shows the brake lamps only |
| Damage in view | Doors have not been seen to come off in a normal crash; the windscreen's cracks have no normal map; no dirt on the outside cameras |
| Stage lamps | Shadows, and light from fires |
| Mirrors | Set for the driver's eye, not as modelled; not anti-aliased; the Fiesta Rally2's is not found |
| Dials | RBRHUD's tyre health and NGP's oil stand still; its damage reading is unverified |
| Screens | Curved and triple screens have not been tried on a real rig |
| SimHub | Not tried in SimHub, nor registering its definition on Windows |
| Steering on a pad | To be tuned by hand ([gameplay.md](gameplay.md#steering-input)) |
| Circuits, HDR output | Not released: circuits need `RBR_CIRCUIT=1`, HDR on Windows and Linux `RERBR_HDR=1` |
| Championship | No recce and no shakedown. The rivals' pace does not know which tyre set the player drives ([season.md](season.md)) |
| Our packs | Times do not know when a car or stage drives differently ([sources.md](sources.md#open)) |
| Crate names | The older crates of ours still start with `rbr-` ([decision](#decisions)) |

Physical's open work is in its own notes.

## Next

1. A pack's `driving` counter in times, ghosts and replays: packs that raise it are published.
2. Runs of the original for the first table: damage levels 0 and 2, each driver aid, a changed setup, the go, a season, a
   retire, a drive that beats a record.
3. The NGP gate over whole stages for every car and surface, with damage and collisions.
4. Community content: textures from other variants, pack option folders, encrypted stages.
5. The damage in view: doors, the windscreen's cracks, dirt.

## Decisions

What the owner decided and still holds. A decision that is replaced is deleted here; git keeps it.

| Choice | Why, and what follows |
| --- | --- |
| A general rally simulation, which moves away from being a clone of RBR | The original is where it began. Its bit-exact copy proved the parts |
| Two physics: NGP 7 (the default) and Physical | The experimental profiles between them run only on the tag `ngp-frozen`. A new force goes into Physical |
| The NGP port is frozen and stays exact | It is a reference and what many players know. It keeps the original's layout and addresses: simplifying it was tried and deleted next to nothing |
| Gameplay may differ from the original | A rule that is wrong for our play is changed, named in its area's note and pinned by our own test |
| The reference is the official 1.02 program, not RallySimFans' build | A player's RallySimFans install is only read, never changed. Runs of the original use an install of our own |
| Sound, picture and HUD aim to be better than the original's | One replacement for everyone, with or without an install, and no branch for the retail look or sound. The owner judges it by eye and ear before the old one goes |
| The engine needs no install; content comes from sources | [sources.md](sources.md). Also: small game tables may be committed, assets never |
| Our assets are CC0, CC BY or non-commercial (CC BY-NC, CC BY-NC-SA), each with its credit | ReRBR stays non-commercial while it ships one non-commercial asset |
| This repository holds no car | rerbr-cars makes them, players get signed packs, the checks here drive the published Golf ([docs/cars.md](../docs/cars.md#the-checks-car)) |
| No import of Assetto Corsa cars, nor of Assetto Corsa Rally | Cars for our physics are written in our own format. Rally's mods need the installed game. Assetto Corsa tracks stay |
| rustyAC is read and run beside ours, never copied from | Its GPL files are translated from Kunos' program |
| Records, times and ghosts are kept for each major and minor version of a physics | A patch keeps them. A replay plays on its exact version only, since it is stepped again (`rbr_recording::physics`) |
| Checks are split by cost | Every merge runs `rust-check.sh`. Every crate's tests and both gates run once a day on main and before a release, so a driving fault can stand for a day; mending it comes first |
| Crate names say whose they are: `rbr-` implements or reads something of RBR's, `rerbr-` is ours | New crates follow it. The older ones are renamed in one change, when no long branch is open |
| An existing crate over a parser of our own | Less code to keep |
| No private path or host in the repository | Each developer's are in `dev.env` |
| Out of scope | The 1.02 menus, LocoMotion, music, unlocks, the RB Challenge and the hot seat, `.rpl` replays with their cameras and filters, RallySimFans ghosts and encrypted files, quality settings for particles and rendering (always the highest) |
