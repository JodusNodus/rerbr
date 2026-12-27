# ReRBR's own physics and NGP 7

ReRBR has two car models. **NGP 7** is the physics mod RallySimFans players know, reproduced bit for bit.
**Experimental (Physical)** is ReRBR's own. This page explains why we make our own, what you will notice when you drive
it, and which parts are still guesses.

You choose in **Settings > General > Physics**. The line above Start names the physics a drive runs on.

| | NGP 7 | Experimental (Physical) |
| --- | --- | --- |
| Needs | NGP 7.4.778, which the launcher can download | Nothing extra, except for the original game's own cars, which need NGP's archive |
| Cars | Every car with NGP data. ReRBR's own cars get theirs filled in from the NGP car packs you have | Every car |
| Changes | Finished. It stays as it is | Often |

NGP 7 is the default once it is installed. Pick it for the handling you know from RBR. Without it, every car drives on
Experimental (Physical).

## Why we make our own

**NGP 7 has to stay NGP 7.** Ours is checked against recordings of the original. If we changed how its tyres slide or
gave its engines turbo lag, it would stop being NGP, and your times on it would mean something else. New ideas need a
car model of their own.

**It runs without RBR or NGP.** ReRBR's own cars bring everything our physics needs, so you can install ReRBR, download
a car and a stage, and drive.

**We can say where the numbers come from.** Each value in it has a source in our notes, or a label that says it is a
guess. When a better measurement turns up, we can put it in and test what it changes.

## What you will notice

The tyre figures below are for one tyre on a Ford Fiesta Rally2, at 4 kN of load, on physics version 0.1.41.

### Gravel and snow

On gravel a tyre gets its grip by shearing the loose layer under it. Our side force climbs as the car slides and then
stays there. On firm gravel the tyre has 90 % of its side grip at 9° of slip, and at 40° it has lost none. NGP's tyre has
90 % at 7.5° and has lost 9 % by 40°. On deep, loose gravel ours needs about 18°. Expect bigger slip angles, and
grip that doesn't drop away when you go past them.

A locked wheel pushes up a pile of gravel in front of it and brakes harder than a rolling one, by 5 % on firm gravel and
18 % on the deepest. In NGP it brakes less. A locked front wheel still won't steer, so ease off the pedal to turn in.

Snow holds its grip in a slide the same way, without the pile in front of a locked wheel.

The wheels ride small bumps, about 1 to 3 mm high on gravel and up to 1 mm on tarmac. NGP gives each surface one wave
length, so its road hums at one pitch. Here the bumps have every length from 2 m down to 12 cm, as real roads do, and the
tyre evens out the ones shorter than its contact patch.

### Tarmac

Lock a wheel at speed and it costs you more. At 32 km/h a locked tyre keeps 80 % of its best braking force, and at
100 km/h 67 %. NGP's keeps 78 % at any speed.

Tarmac tyres also need heat. They start cold, or warmed if you choose so, and grip best in the temperature range the tyre
maker gives. Tyres wear as they slide, soft ones faster, and in a championship the wear stays until the next service.

On a wet road ReRBR works out where the water stands, in ruts, dips and along the edges. The puddles you see are the
ones you drive through, and at speed a deep one can lift the tyre.

### Pro and Classic tyres

**Tyre set** on the Rally page picks which tyres the car runs, on Experimental (Physical) only. ReRBR's own cars of the 1970s
and 80s start on Classic and every other car on Pro. The launcher remembers your pick for each car.

- **Pro** is today's rally tyres, with a soft and a harder compound for tarmac and for gravel.
- **Classic** is like the tyres of the 1970s and 80s, one compound for each surface. It has about 15 % less grip on tarmac, 10 %
  less on gravel and in the wet, and 5 % less on snow. The car turns in slower and slides at bigger angles, and the grip fades more
  gently past the limit. It suits older cars best, but any car can run it.

The Fiesta needs 33.9 m to stop from 100 km/h on tarmac with Classic tyres and 29.4 m with Pro.

We found no published grip test of a period rally tyre, so the Classic levels are estimates. Each set has its own times,
records, ghosts and championships. A championship keeps the set it started on, and rally school always uses Pro. The rivals in a
championship do not get slower on Classic, so it is harder there.

### Engine

NGP scales the car's torque curve with the pedal, and the torque is there at once. In ours the pedal opens a throttle, air
has to fill the engine, and a turbo has to spin up first. At full throttle and a steady speed both give the same torque
curve.

![Engine torque after flooring the pedal at a fixed engine speed. The non-turbo engine follows NGP's line almost at once. The turbo engine jumps to about half its torque and builds the rest over about a second.](images/engine-model/tip-in.png)

These are two sample engines, a 1.6 without a turbo and a 1.6 turbo like a Rally2 car's. At 3000 rpm the turbo engine
takes 0.65 s to reach 90 % of its torque. On cars that had anti-lag, it keeps the turbo spinning while you are off the
pedal.

Part throttle is stronger. At 3000 rpm and 40 % pedal the same turbo engine gives 315 N·m, where NGP's formula gives 136.
Off the pedal, turbo engines slow the car about half as hard as NGP's.

### Suspension, brakes and drivetrain

Each wheel moves the way the car's own suspension makes it move, whether that is a strut, a double wishbone, a swing axle,
a twist beam or a live axle. The camber and toe you get over a bump or in a corner come from where the joints sit.

Brake discs heat up and cool down. Cold pads bite less, and pads fade once the discs pass about 700 °C.

Cars that come from NGP packs get half the downforce their files state and more drag. Four-wheel-drive ones lose 17 % of
their power on the way to the wheels, where NGP's files say 12 %. All three follow the telemetry of real World Rally Cars.

### Damage

Rocks and kerbs hit the wheels. They kick the steering, and a hard enough hit bends an arm or folds the wheel. A hard
landing or a square edge can cut a tyre, which goes flat over some seconds until you drive on the rim. NGP has no
punctures. A split radiator leaks, and the engine overheats if you keep going.

The damage setting decides how much a car takes. Realistic aims at real strength. On Reduced and Safe the same things
break, but later.

## What it is based on

- **Textbook mechanics.** We compare the car with calculations it should match, such as how much weight moves forward
  under braking. Weight transfer, pitch, roll and spring frequencies come out within 4 %. Understeer was twice what the
  simplest calculation gives, and a fuller one brings the difference down to 6 %. We tested this on one car, the Golf II
  GTI.
- **Published measurements.** These include skid tests of car tyres on dry and wet roads, tyre tests on loose stone, brake
  pad charts and coast-down tests.
- **Rally telemetry.** The speed, acceleration and pedals of the 2017-21 World Rally Cars set how much grip there is on
  gravel and snow, and the drag, downforce and drivetrain loss above.

We also run NGP through the same tests and look into where the two differ.

## What is still a guess

- We found no published force curve of a rally tyre. The shapes of ours come from road and track tyres, and the main
  gravel test ran at walking pace.
- The small bumps of each surface are NGP's, the same regular waves all along a stage. We have no measurement of a rally
  road that fine.
- The basic grip of each surface still comes from NGP's table. On gravel and snow we scale it to the telemetry. Cars from
  NGP packs also bring NGP's weight, suspension, brakes and gearing.
- On tarmac our tyre holds on past its limit more than most measured tyres do. We chose the forgiving side because no
  rally tyre has been measured there.
- How much grip a worn tyre loses, how studs grip on ice, and many of the damage limits are guesses.
- At part throttle our turbo engine makes more torque than the road engines we could compare it with.
- The air thins as a stage climbs, and the engine and the drag with it. The game's stages don't say how high they really
  are, so we count from each stage's own zero.

Do you know of measurements of a rally tyre or a rally car? Please
[tell us](https://github.com/JodusNodus/rerbr/issues/new/choose). It is the biggest gap we have.

## Times, replays and setups

Both models work in rallies, circuits, rally school and championships. Each keeps its own times, records, ghosts,
championships and setups. Times on ours are listed as **ReRBR experimental** with the version. Updates within 0.1 keep
them, and 0.2 will start a new list.

A replay drives the stage again from your inputs, so it plays only on the exact physics version it was recorded on. Ours
changes often, so its replays stop playing sooner than NGP's.

Until December 2026 ReRBR also had experimental profiles that put our engine and tyres into NGP's car. They are retired.
Their times are still listed, most of them as **ReRBR on NGP**, and their replays play on the build tagged `ngp-frozen`.
If you had that switch on, the launcher now selects Experimental (Physical).

## Read more

- [ReRBR's tyre model](tyre-model.md) and [force feedback](force-feedback.md)
- [Physical car against reality](../notes/physical-realism.md): each part with its evidence, its scores and its gaps
- [Validation results](../notes/physical-car-validation.md) and the [design](../notes/physical-car.md)
- [Engine model](../notes/engine-model.md), [damage](../notes/physical-damage.md) and [water](../notes/water.md)
