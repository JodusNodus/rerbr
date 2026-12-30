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
| Tarmac medium | A hot road or long dry loop | It likes 50–90 °C. Allow for less grip in the opening bends if it starts cold. |
| Tarmac wet | Sustained rain on asphalt | The 20–60 °C window helps in the cold. Dry stretches cost grip and wear. |
| Gravel soft | Wet gravel or a short mixed stage | It has an advantage on wet gravel and wears faster. |
| Gravel hard | A long loop on dry stones | On dry gravel the two fresh compounds start with the same grip. Saving tread pays off over distance. |
| Snow | Packed snow and ice | Studs help on ice. Fresh powder and slush have no separate tyre calibration. |

**Classic** gives you Tarmac, Tarmac wet, Gravel and Snow. There is one dry tarmac compound
and one gravel compound. The [estimated period grip](experimental-physics.md#pro-and-classic-tyres)
and gentler breakaway apply even if you fit them to a modern car.

In Rally and Circuit, set **Tyre warmers** to **Cold** to start at air temperature or leave
it at **35 °C**. On hotter days the tyres start at air temperature either way. Rally school,
championships and setup test drives use 35 °C warmers.

On dry roads with temperature data, Pro Auto chooses soft when the start and road temperatures
add up to less than 90 °C. From a 35 °C start on tarmac, a 33 °C road favours soft and a
55 °C road favours medium. Auto doesn't know how hard you'll drive or how far you need the
tyres to last until service.

On loose gravel, soil shear sets the force. Warming the tread alone gives no bonus there.
Wear still matters, and the same tyre can meet hard ground on a mixed stage. Snow tyres have
no simulated tread heat or wear. In a championship, check wear between stages before choosing
what to replace at service.

## Starting pressure

In Physical, open **Car setup → Tyres**. Each wheel has a **Starting pressure** in kPa.
Setting 180 kPa gives 1.80 bar on the start line, whether you start cold or use warmers.
Choose **Tyres** on the HUD to see tread temperature in °C, pressure in bar and wear in percent.
The front wheels are on top.

On a cool stage, tyres that start at 35 °C can lose pressure. In a [dry stage test](../notes/gt86-replay.md#cold-and-35-c-starts)
with 10 °C air, the 037 started at 1.90 bar all round and finished near 1.88 with warmers.
With Cold it started at the same pressure and finished near 2.00. Your pace and the road
temperature will affect the result.

Start with the car’s default for the surface. Run a stage at your usual pace, check front and
rear pressure at the finish, then try changing one axle by 10 kPa (0.10 bar). Keep the weather,
compound and warmers the same. A lower pressure lets the tyre flex more and brings the rim
closer to the road on hard impacts. Higher pressure firms up the ride and changes how the
steering responds. The best setting depends on the stage, tyre and driver.

The air inside follows the slower heating and cooling of the tyre carcass. Pressure can fall
after a warm start on a wet road. Switching compounds keeps the pressure you chose. A fresh
start resets the temperature and fill. A carried puncture still loses air. Snow tyres hold
their starting pressure unless damaged.

Older Physical setups keep each wheel’s adjustment relative to the car’s old default, within
the car’s limits. A saved +10 kPa on the left front still adds 10 kPa to its new default.
Loading the setup leaves your original file alone. NGP keeps its own pressure settings.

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
