# Choosing tyres in Physical

[Back to the physics guide](experimental-physics.md) · [Measured grip](#how-much-grip) ·
[How the tyre works](#what-the-tyre-is-doing)

On **Rally**, check **Tyre set** first, then **Tyres**. **Auto** shows its pick before the start.
If you're learning a stage, make one run on Auto and one on a different compound with the same
weather and starting temperature. Try a short braking zone, a long bend and a bumpy exit.

## Picking a compound

| Pro tyre | When to try it | What to watch |
| --- | --- | --- |
| Tarmac soft | A cool road or a cold start | The tread works best at 20–60 °C. Long slides can take it over the window. |
| Tarmac medium | A hot road, preheated start or long dry loop | It likes 50–90 °C. Allow for less grip in the opening bends if it starts cold. |
| Tarmac wet | Sustained rain on asphalt | The 20–60 °C window helps in the cold. Dry stretches cost grip and wear. |
| Gravel soft | Wet gravel or a short mixed stage | It has an advantage on wet gravel and wears faster. |
| Gravel hard | A long loop on dry stones | On dry gravel the two fresh compounds start with the same grip. Saving tread pays off over distance. |
| Snow | Packed snow and ice | Studs help on ice. Fresh powder and slush have no separate tyre calibration. |

**Classic** gives you Tarmac, Tarmac wet, Gravel and Snow. There is one dry tarmac compound
and one gravel compound. The [estimated period grip](experimental-physics.md#pro-and-classic-tyres)
and gentler breakaway apply even if you fit them to a modern car.

Use **Tyre warmers** to set the starting temperature where available. Cold starts at air temperature. The 35 °C
and 60 °C choices start at least that warm. On dry roads with temperature data, Pro Auto chooses
soft when the start and road temperatures add up to less than 90 °C. For example, a 33 °C road
favours soft from a 35 °C start and medium from a 60 °C start on tarmac. Auto doesn't know how
hard you'll drive or how far you need the tyres to last until service.

On loose gravel, soil shear sets the force. Warming the tread alone gives no bonus there.
Wear still matters, and the same tyre can meet hard ground on a mixed stage. Snow tyres have
no simulated tread heat or wear. In a championship, check wear between stages before choosing
what to replace at service.

## Experimental pressure comparison

Normally the setup gives the running pressure of an intact tyre. To try the temperature effect
in a development checkout, launch `./dev pressure fixed`, then close the launcher and repeat
with `./dev pressure dynamic`. Both start Physical. The tyre panel shows tread temperature in °C,
pressure in bar and wear in percent for each wheel. The front pair is on top.

Try a Volvo 242 or Escort Mk II on Classic Tarmac, or a Fabia R5 evo on Pro Tarmac medium.
Keep the stage, setup and weather the same. With 35 °C warmers and a 2.00 bar setting,
Dynamic starts at about 1.82 bar. Compare the first turn, steering corrections and a bumpy
braking zone. Repeat with 60 °C warmers to start slightly above the setting. The pressure
follows the slower heating of the tyre carcass. Snow tyres have no temperature model.

Dynamic has separate records, ghosts and replays. Fixed shares them with normal Physical.
Start normally to leave the trial. The [fill temperature is a guess](../notes/gt86-replay.md#playable-pressure-trial).

## How much grip?

![Peak cornering grip for eight tyre and surface pairs. The medium leads on dry asphalt, the full wet on saturated asphalt, the gravel hard on dry gravel and the studded tyre on packed snow. The bands show how uncertain the estimates are.](images/tyre-grip.svg)

Each dot is the highest sideways force one tyre produced, divided by its vertical load.
A reading of 1.0 at 4 kN means 4 kN sideways. A tyre on this rig can reach its best angle
independently. A car has four different loads, and steering, differential action, braking and
the driver's line all affect how much of that grip it can use.

The bars show the [plausible ranges](../data/tyre-ranges.csv) we use to check the model.
They come from other tyres or are inferred from whole cars. We used some of the same evidence
to choose the levels. Staying in a band tells us the result is plausible. It cannot prove the
tyre is accurate. [How we chose the ranges](../notes/tyre-realism.md#strongest-evidence)

### What if I leave tarmac tyres on for a gravel section?

On our dry reference gravel the medium gives about 85% of the gravel hard's peak cornering
force. On dry tarmac the gravel hard gives about 80% of the medium's. These are warm tyres
at one speed. A short patch of the wrong surface needn't decide the tyre for the whole stage.
Look at where you brake, turn and put the power down.

### When do wets become faster?

The wet tyre has less cornering grip on dry asphalt and more on saturated asphalt than the
medium. Between those two, tread temperature, speed and standing water matter. On damp tarmac
at 60 km/h, the two Pro tyres are within about 1% of each other for cornering on the rig.
At that speed the full wet also has almost the same peak braking grip on damp and saturated
tarmac. That transition is an estimate based on road tyres. We lack a controlled rally tyre test.
The chart doesn't predict the crossover on a particular bend.

## What the tyre is doing

**On hard ground** the brush model treats the tread as many flexible bristles. They enter
the contact patch, bend while sticking and slide when they run out of grip. As more of the
patch slides, the steering can lighten before cornering force has fallen much. A spinning
or heavily braked tyre has less grip left for turning.

**On loose ground** the tyre moves the material underneath it. A deeper layer needs more
slip to build force. A locked tyre can push up a ridge of gravel and brake harder while
losing most of its ability to steer. Packed snow has no such braking bonus.

**In rain** the road can be wet without water standing above its texture. A tyre hitting
a puddle at speed has to displace that extra water. A following wheel can meet less of it
when it runs in the leading wheel's track. The stage doesn't gradually dry as you drive.

For the numbers, see the [tyre catalogue and sources](../data/tyres/SOURCES.md),
[rig and vehicle tests](physical-reference.md#reproducing-a-result) and
[tyre decisions](../notes/physics-decisions.md#tarmac).
