# Choosing your physics

Open **Settings → General → Physics**. The line above **Start** tells you which model will drive the car.
Choose **NGP 7** if you come from RallySimFans and want familiar handling. Choose **Experimental (Physical)** for
ReRBR's own suspension, tyres, engine and damage.

| | NGP 7 | Experimental (Physical) |
| --- | --- | --- |
| What you need | NGP 7.4.778 and data for the car. The launcher can download NGP. | ReRBR's own cars run on their own data. The original game's car slots need NGP's archive. |
| What changes | Nothing. The simulation is frozen and checked against recorded NGP drives. | The model changes as we find better measurements. See [recent changes](#recent-changes). |
| Tyres and setups | The car's NGP tyres and NGP setups | Tyres shared by all cars and sized for each, in a Pro and a Classic set, and Physical setups |
| Steering wheel | NGP's force by default, with a choice of feedback models | The force of the front wheels through the car's steering geometry. See [force feedback](force-feedback.md) |

NGP 7 is the default when it is available. Without it, the launcher uses Physical. Some of our cars also
bring their own [NGP settings](cars.md), laid over an installed NGP car.

To compare the two, take the same car through a familiar bend twice with the same weather, surface and driving aids.
Brake in a straight line on the first pass, carry some brake into the bend on the second, and watch where the front
starts to run wide. A change of physics also changes the car's setup and tyres, so you compare the whole car.

## What the model does

### Gravel and snow

A tyre on gravel pushes loose stones aside. It needs more slip to build cornering force on a deep layer than on firm
gravel. Much of that force stays once the car slides, so a broad slide works, but you need room to change direction.

A locked wheel piles gravel in front of it and shortens a straight stop. A locked front wheel hardly steers. Ease off
the brakes to get it turning again. Packed snow has no such braking bonus. Studs work on snow and ice, and we know much
less about them on ice.

### Tarmac

On dry tarmac a tyre builds up cornering force, reaches a peak and loses some of it as you slide further. Braking or
drive at the same time leaves less for turning. The steering goes lighter before the front tyres run out of grip. If the
car goes straight on with the front wheels turned, release a little brake or unwind some steering.

Water collects in ruts, dips and along edges, and a deep puddle can briefly lift a tyre off the road at speed. A damp
stage can have drying patches and pools. It does not dry while you drive.

### Engine

NGP's pedal scales the torque curve at once. In Physical the throttle opens, the engine fills with air and a turbo takes
time to spin up. At full throttle, at sea level and 20 °C, the engine gives the car's own torque curve. High stages cost
power. Cold air adds some, less than its temperature suggests because it warms up on the way into the cylinders.

![Torque after the pedal goes to the floor at a held speed. The engine without a turbo follows at once. The turbo engine starts at 150 to 170 N·m and needs under a second for the rest at 5000 rpm, two seconds at 3000 and longer at 2500. NGP's torque jumps.](images/engine-model/tip-in.png)

Both engines start from no boost here. Keep a turbo engine above 4000 rpm and its pull comes back soonest.

At low revs a small pedal movement already gives much of the torque there is, more than in NGP. An engine with a
throttle for each cylinder picks up early in the pedal's travel and then builds evenly. Anti-lag, where the car has it,
keeps the turbo spinning over a short lift. Ease back onto the pedal for a gradual pull, or press quickly to use the
boost at once.

An amber **LAUNCH** outline above the gear means launch control is armed. Hold the car on the brake with the clutch down
and press past 90% throttle. **LAUNCH** fills green when the lower rev limit builds boost. Wait for **GO** on the
countdown before you move. You can lift and try again while you stand still, even after GO. The lower limit ends one
second after you pass 10 km/h, and the badge goes out. It works once per stage start.

### Suspension, brakes and drivetrain

The suspension changes where each wheel points as the car rolls or hits a bump. On a car with
[multilink geometry](cars.md#multilink-suspension-in-physical) five links guide each wheel. A car with
[bushing data](cars.md#experimental-suspension-bushings) also gives a little under braking and cornering. The other cars
have rigid mounts.

On a bumpy exit the inside wheel can go light and spin, and the differential decides how much torque the other wheel can
use. Cold brake pads bite less, repeated braking warms the discs, and too much heat causes fade.

In a jump the pedals still turn the car. Take off in second at about 50 km/h, and 0.7 seconds of full throttle lifts the
nose of our cars by 1 to 4 degrees, while the brakes drop it by 4 to 9. An engine mounted lengthwise also leans the car by
4 to 8 degrees, to the right on the throttle and to the left on the brakes. The Alpine's engine points the other way, so
it leans the other way. Press the clutch as you brake and the car leans only 1 or 2 degrees, as it does when you lift.

A car from an NGP pack drives with half the downforce its pack states and with our drivetrain losses.
[Why](../notes/physics-decisions.md#power-and-air)

### Damage

A kerb can kick the steering, bend a suspension arm or cut a tyre. A puncture leaks until the car runs on the rim. A
leaking radiator can overheat the engine later in the stage. **Realistic** aims at the strength of real parts.
**Reduced** and **Safe** let the car take harder hits before parts fail.

## Pro and Classic tyres

Choose **Tyre set** on the Rally page. The launcher remembers it per car. Our 1970s and 1980s cars start on Classic.

- **Pro** has two dry tarmac compounds, a wet tyre, two gravel compounds and studded snow tyres.
- **Classic** has one dry tarmac tyre, a wet, one gravel tyre and studs. It turns in more slowly and slides more gently.
  It has about 15% less grip on tarmac, 10% less for wets and gravel tyres and 5% less for studs.

Those differences are estimates, because we found no comparable test of period rally tyres. Both sets fit any Physical
car. Rally school uses Pro. A championship keeps the set it started with and gives rivals the same pace on either, so
Classic is the harder one.

## Choosing tyres

On **Rally**, check **Tyre set** first, then **Tyres**. **Auto** shows its pick before the start. To learn a stage, make
one run on Auto and one on another compound with the same weather and starting temperature.

| Pro tyre | When to try it | What to watch |
| --- | --- | --- |
| Tarmac soft | A cool road or a cold start | The tread works best at 20 to 60 °C. Long slides can take it over that. |
| Tarmac medium | A hot road or a long dry loop | It likes 50 to 90 °C. Allow for less grip in the opening bends if it starts cold. |
| Tarmac wet | Sustained rain on asphalt | It likes 20 to 60 °C. Dry stretches cost grip and wear. |
| Gravel soft | Wet gravel or a short mixed stage | It grips better on wet gravel and wears faster. |
| Gravel hard | A long loop on dry stones | Fresh, it has the same grip as the soft on dry gravel. It keeps its tread longer. |
| Snow | Packed snow and ice | Fresh powder and slush count as packed snow. |

Under **Tyre warmers**, **Cold** starts the tyres at air temperature and **35 °C** warms them first. On a hotter day they
start at air temperature either way. Rally school, championships and setup test drives use the warmers.

On a dry road Auto picks the soft when the temperatures of the tyres at the start and of the road add up to less than
90 °C. After the warmers a 33 °C road gives the soft and a 55 °C road the medium. Auto doesn't know how hard you will
drive or how far the tyres must last.

On loose gravel the ground gives way before the tread does, so a warm tread gains nothing there. Wear still matters. Snow
tyres neither warm up nor wear. In a championship, check the wear between stages before you choose what to replace.

### Starting pressure

Open **Car setup → Tyres**. Each wheel has a **Starting pressure** in kPa. 180 kPa gives 1.80 bar on the start line, with
or without warmers. The **Tyres** panel of the HUD shows each tyre's tread temperature, pressure in bar and wear.

Pressures rise as the tyres heat up and fall as they cool. After the warmers a tyre can lose pressure on a cold or wet
stage. From a cold start it usually gains.

Start with the car's default for the surface. Run a stage at your usual pace, look at the front and rear pressures at the
finish, then change one axle by 10 kPa (0.10 bar). A lower pressure lets the tyre flex more and brings the rim closer to
the road on hard hits. A higher one firms up the ride and changes how the steering responds.

Another compound keeps the pressure you chose. A carried puncture still loses air. Snow tyres hold their pressure unless
damaged.

### How much grip

![Peak cornering grip for eight tyre and surface pairs. The medium leads on dry asphalt, the full wet on saturated asphalt, the gravel hard on dry gravel and the studded tyre on packed snow. The bands show how uncertain the estimates are.](images/tyre-grip.svg)

Each dot is the highest sideways force one new, warm tyre gives, divided by the load on it. The bars are the ranges we
think a real tyre can lie in. They come from other tyres and from whole cars, and some of the same evidence set our
levels. A dot in its bar is plausible, which doesn't prove it right. The chart doesn't tell you a car's cornering speed,
which also depends on its four loads, the differentials and your line.

- **Tarmac tyres on gravel.** On dry gravel the medium has about 85% of the gravel hard's cornering grip.
- **Gravel tyres on tarmac.** On dry tarmac the gravel hard has about 80% of the medium's.
- **Wets.** The wet has less grip than the medium on dry asphalt and more on soaked asphalt. On damp asphalt at 60 km/h
  they are within 1% in corners, and the wet brakes about as well there as on a soaked road.

## Setting up a car

Start with the surface's preset. Save a copy, change one setting and repeat the same short section with the same tyres,
starting temperatures and damage. Compare how the car behaves at the same speed before you look at your time.

| Symptom | Try in Physical | Watch for the trade-off |
| --- | --- | --- |
| The rear comes round under straight braking | Move a little brake bias forward | Earlier front lock and less steering under braking |
| The nose runs wide in steady corners | Soften the front anti-roll bar if adjustable | More roll and a slower response to a quick direction change |
| An inside driven wheel spins on exit | Increase power locking on that axle a little | More resistance to the difference in wheel speed a tight turn needs |
| The car bottoms on a rough section | Add a little ride height | A higher centre of gravity and more weight transfer |
| The car skips over a string of bumps | Try less bump damping, then check a landing | More travel used on the biggest hits |
| The engine hits the limiter well before the braking point | Choose a taller final drive | Less wheel torque in the same gear |

These are starting points. Power locking on the front and on the rear axle, for example, can move the car's balance in
different directions. Some cars have fixed bars or a small range.

## What is still a guess

We check the model against measured tyres and engines, onboard data of rally cars and the recorded laps of a real GT86.
No one has published the full force curves of a rally tyre, so road and track tyres give the shapes and rally cars the
levels. These parts need better measurements most:

- how rally tyres wear, how period tyres differ and how studs grip on ice
- how an engine pulls at part throttle
- how strong the parts are that damage breaks
- how rough each surface is, which comes from the game's material table
- how high a stage lies above the sea

If you have measurements, [tell us about them](https://github.com/JodusNodus/rerbr/issues/new/choose). The tyre, load,
surface, temperature and speed make a comparison much more useful.

## Recent changes

### Physical 0.1.73

- Cars roll less freely. The gearbox, the axles and the brake pads now drag when no power goes through them. Out of gear
  you lose 0.5 to 0.7 km/h more in the first five seconds from 100 km/h, and 0 to 100 km/h takes up to 0.06 seconds
  longer.
- An engine mounted lengthwise leans the car on the throttle and the brakes, which shows most in a jump. The Sierra and the
  Alpine get theirs with their next update.
- Turbos take longer to spin up at low revs: about a quarter longer in Group A cars, a twentieth in Rally2 cars.
- Older turbo cars from NGP packs pull less at part throttle, some by a third.
- Cars from NGP packs stand at the ride height their pack states. That is 7 to 24 mm lower on gravel and 5 to 11 mm lower
  on tarmac. A setup you saved with its own ride height keeps it.

| Earlier version | What changed for the driver |
| --- | --- |
| 0.1.72 | Launch control holds the engine at 78% of the rev limit, up from 60%, until one second after you pass 10 km/h. The engines of the Golf, the Volvo and the Lancia 037 lose and regain their pull a little more slowly. Solid brake discs run about 100 °C hotter on a long stage. |
| 0.1.71 | The steering pulls back to straight about 5% harder. Peak side grip on gravel is about 1% lower. |
| 0.1.70 | Turbo cars wait about a tenth longer for full boost once it is gone. At part throttle the Rally2, R5 and later World Rally Cars pull a little less. |
| 0.1.69 | The Lancia 037 pulls much harder in the first half of the pedal. |
| 0.1.68 | Cars with a throttle for each cylinder pull more on a light touch and less in the middle of the pedal. |
| 0.1.67 | Easing back onto the throttle with anti-lag no longer surges. |
| 0.1.66 | Tyre warmers are Cold or 35 °C. An old 60 °C choice loads as 35 °C. |
| 0.1.65 | The pressure you set is the pressure on the start line. Older setups keep their adjustment relative to the new default. |
| 0.1.64 | Turbo cars respond slightly differently when you lift and get back on the power. |
| 0.1.63 | Launch control works once per stage start. |
| 0.1.62 | Cars without a turbo gain less power in cold weather and lose less in the heat. |
| 0.1.61 | Full wets brake harder and put more power down on damp tarmac. |
| 0.1.60 | Full wets gained cornering grip on partly wet tarmac. |
| 0.1.59 | A lightly loaded wheel on hard ground gives less cornering grip. |
| 0.1.58 | Dry tarmac tyres hold on longer just past the cornering peak. |
| 0.1.57 | Dry tarmac tyres gained cornering grip on wet roads. |
| 0.1.56 | The underside of our cars sits at the height of the visible model. |
| 0.1.55 | Normal landings no longer wear out the top mounts. |
| 0.1.54 | A broken driveshaft leaves a turning stub in the differential. |
| 0.1.53 | A tyre across two surfaces uses each one's grip for its share of the load. |
| 0.1.52 | Wheels follow bumps of several lengths, averaged over the tyre's footprint. Gravel's are 40% lower than NGP's. |
| 0.1.51 | A tyre partly on another surface grips differently, because every surface looks up its grip the same way. |
| 0.1.50 | The car is no longer pulled into the road or an object from behind. |
| 0.1.49 | Studded tyres gained grip on packed snow. |
| 0.1.48 | Wheels ride the road's small bumps. Engine, cooling and downforce depend on the stage's height and air temperature. |

## Times, replays and setups

NGP, Physical Pro and Physical Classic have separate times, records, ghosts and championships. A new version within 0.1
keeps your times. A new 0.2 or 1.0 would start a fresh list. A replay drives the stage again from your inputs and needs
the exact physics version, build and content. The launcher opens this guide as it is on the development branch, which can
be ahead of your build.

Physical saves setups as JSON for a car and surface. NGP uses its own setup files. A switch of models doesn't convert a
setup. The older experimental models that mixed our parts with NGP are gone. Their times stay listed, and their replays
need the build tagged `ngp-frozen`.

## Read more

[Force feedback](force-feedback.md) · [Our cars](cars.md) · For the engineering, the
[reference](physical-reference.md), the [decisions](../notes/physics-decisions.md) and
[how it compares with the real thing](../notes/physical-realism.md)
