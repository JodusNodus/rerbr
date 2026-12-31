# Choosing your physics

Open **Settings → General → Physics**. The line above **Start** tells you which model will drive the car.
If you're coming from RallySimFans and want familiar handling, choose **NGP 7**. To try ReRBR's own
suspension, tyres, engine and damage, choose **Experimental (Physical)**.

| | NGP 7 | Experimental (Physical) |
| --- | --- | --- |
| What you need | NGP 7.4.778 and data for the car. The launcher can download NGP. | ReRBR's own cars run on their own data. The original game's car slots need NGP's archive. |
| What changes | The simulation is frozen and checked against recorded NGP drives. | The model evolves as we test new measurements. See [recent changes](#recent-changes). |
| Tyres and setups | The car's NGP tyres and NGP setups | A shared tyre catalogue sized for the car, with Pro and Classic sets and Physical setups |
| Steering wheel | NGP's force by default, with a choice of feedback models | Forces at the front wheels acting through the steering geometry |

NGP 7 is the default when available. Without it, the launcher uses Physical. Some of our cars also
supply their own [NGP settings](cars.md) to apply over an installed NGP car.

[Tyre choices and grip chart](tyre-model.md) · [Setup help](#setting-up-a-car) ·
[How we test it](#what-it-is-based-on) · [Records and replays](#times-replays-and-setups)

## Why we make our own

NGP gives us a fixed reference for how a familiar car should drive. Reproducing its recordings leaves
no room to change how a tyre slides or a turbo builds boost. Physical lets us test those changes and
lets you drive our cars without installing the original game. You can compare the two on the same road.

## What you will notice

For a quick comparison, take the same car through a familiar bend twice. Keep the weather, surface
and driving aids fixed. Brake in a straight line on the first pass. On the second, carry some brake
into the bend. Watch where the front starts to run wide. Then repeat with the other model.
Changing physics also changes the car's setup and tyres, so this compares the whole car.

### Gravel and snow

A tyre on gravel pushes loose stones aside. It takes more slip to build cornering force on a deep
layer than on firm gravel. Once the car is sliding, much of that force remains. That makes a broad
slide possible, but you still need room to change direction.

Locking a wheel can pile gravel in front of it and shorten a straight stop. A locked front wheel
has very little steering authority. Ease off the brakes to get it turning again. On packed snow
there is no extra braking from that pile. We model studded tyres on snow and ice, with much less
evidence for the ice than for the snow.

The small bumps you feel through Physical's suspension have a mix of lengths. The tyre smooths
the shortest ones. NGP uses one wavelength per material. See [force feedback](force-feedback.md)
if you're comparing steering feel.

### Tarmac

On dry tarmac a tyre builds up cornering force, reaches a peak and loses some of it as you slide
further. Asking for braking or drive at the same time leaves less for turning. If the car goes
straight on with the front wheels turned, try releasing a little brake or unwinding some steering.

Water collects in ruts, dips and along edges. A deep puddle can briefly unload a tyre at speed.
A damp stage can have both drying patches and pools. A tyre that wins on a uniformly wet surface
may lose time elsewhere. [Choose a compound and see the measured differences](tyre-model.md).

### Pro and Classic tyres

Choose **Tyre set** on the Rally page. The launcher remembers the choice per car. The car can
specify a starting set. Our 1970s and 1980s cars start on Classic.

- **Pro** offers two dry tarmac compounds, a wet tyre, two gravel compounds and studded snow tyres.
- **Classic** offers one dry tarmac tyre, a separate wet, one gravel tyre and studs. Expect slower
  turn-in and a gentler slide. On their intended surfaces the design targets are about 15% less
  grip for dry tarmac tyres, 10% less for wets and gravel tyres, and 5% less for studs.

Those differences are estimates. We haven't found a comparable period rally tyre test.
Both sets work on any Physical car. Rally school uses Pro. A championship retains its starting set
and gives rivals the same pace on either set, making Classic more demanding.

Set each wheel’s [starting pressure](tyre-model.md#starting-pressure) in the garage.
Tarmac and gravel pressures then rise or fall as the tyres heat up or cool down.

### Engine

In NGP the pedal scales the torque curve immediately. In Physical the throttle opens, the engine fills
with air and a turbo takes time to spin up. Anti-lag, where fitted, helps keep it spinning off throttle.
At steady full throttle at sea level and 20 °C the model targets the car's specified torque curve.
Higher stages cost power. Cold air generally adds power, but warms up on its way into the cylinders.

![After a sudden full-throttle input, the non-turbo sample responds almost immediately. The turbo sample starts near half torque and builds over about a second.](images/engine-model/tip-in.png)

In this [engine bench example](../notes/engine-model.md), the 1.6 turbo at 3,000 rpm takes 0.64 s
to reach 90% torque. Partial throttle can also feel stronger. At the same speed and 40% pedal
this sample gives 315 N·m against 136 N·m with NGP's pedal rule. At low revs, a small pedal movement can give much
of the available torque. After a short lift at high revs, anti-lag keeps the turbo spinning.
Ease back onto the pedal for a gradual rise in pull or press quickly to use the available boost.
On the Saxo and Sierra, fuel returns just above 2% pedal on overrun. These
[pickup tests](../notes/part-throttle.md#anti-lag-release-in-0167)
describe Physical. An engine with a throttle for each cylinder picks up early in the pedal's travel,
then builds more evenly. The response of each real car remains uncertain.

On turbo cars with anti-lag, an amber **LAUNCH** outline above the gear means launch control is
armed. Hold the car on the brake with the clutch down and press past 90% throttle. **LAUNCH** fills
green as the lower limiter takes over to build boost. Wait for **GO** on the countdown before you
move. You can lift and try again while stationary, even after GO. The lower limit stays until one
second after you pass 10 km/h, as in the real cars, and then the badge goes out.

### Suspension, brakes and drivetrain

Suspension geometry changes the direction each wheel points as the car rolls or hits a bump.
On a car with [multilink geometry](cars.md#multilink-suspension-in-physical), five links guide each
wheel independently. The rear toe link can turn the wheel slightly as the suspension compresses.
Cars with [experimental bushing data](cars.md#experimental-suspension-bushings) can also change
alignment under braking or cornering, even at the same suspension travel. Cars without those data
keep rigid mounts.
On a bumpy exit the inside wheel can go light and spin. The differential affects how much torque
the other wheel can use. Cold pads bite less, repeated braking warms the discs and too much heat
causes fade.

Physical also adjusts the aerodynamics and drivetrain losses of cars imported from NGP packs.
For example, it uses half the pack's stated downforce. The [reason for that choice](../notes/physics-decisions.md#power-and-air)
comes from rally speeds and braking, with uncertainty about individual cars.

### Damage

A kerb can kick the steering, bend a suspension arm or cut a tyre. A puncture leaks until the car
runs on the rim. A radiator leak can turn into an overheated engine later in the stage.
**Realistic** aims at real component strengths. **Reduced** and **Safe** let the car take harder
hits before parts fail. Many thresholds are estimates.

## Setting up a car

Start with the surface preset. Save a copy, change one setting the car offers and repeat the same
short section. Match the tyre set, starting temperatures and damage. Compare the behaviour at the
same speed before looking at your time.

| Symptom | Try in Physical | Watch for the trade-off |
| --- | --- | --- |
| The rear comes round under straight braking | Move a little brake bias forward | Earlier front lock and less steering under braking |
| The nose runs wide in steady corners | Soften the front anti-roll bar if adjustable | More roll and a slower response to a quick direction change |
| An inside driven wheel spins on exit | Increase power locking on that axle a little | More resistance to the difference in wheel speed a tight turn needs |
| The car bottoms on a rough section | Add a little ride height | A higher centre of gravity and more weight transfer |
| The car skips over a string of bumps | Try less bump damping, then check a landing | More travel used on the biggest hits |
| The engine hits the limiter well before the braking point | Choose a taller final drive | Less wheel torque in the same gear |

These are starting points. For example, power locking on the front and rear axles can change the
car's balance in different directions. Some cars have fixed bars or limited adjustment ranges.

## What it is based on

| Check | What we learned | What it can't establish |
| --- | --- | --- |
| [Golf suspension tests](../crates/rerbr-car-physics/tests/validation_static.rs) | Predicted weight transfer, pitch, roll and spring frequencies agreed within 4% in the reference tests. | Accuracy of another car's geometry or dampers |
| [Sweden 2022 and 2023](../notes/tyre-realism.md#studded-tyres-on-snow) | Median cornering at 80–130 km/h was 0.85 g both years. Our three-car snow pad comparison gave 0.84–0.88 g. | A single tyre's force. The cars, lines and surfaces differ, and we used these runs to set the level. |
| [New Zealand 2022](../notes/tyre-realism.md#banking-at-puhoi) | Two crews cornered harder at Puhoi than our wet gravel estimate on level ground. Surveys show the road slopes into the bend, which helps the car turn. | How wet the line was, or the exact grip of either crew's tyres |
| [Recorded GT86 laps](../notes/gt86-replay.md) | Comparing the model with the recorded movement helped identify excess grip on lightly loaded wheels. | The exact behaviour of a rally tyre on a stage |

### What is still a guess

We have no published full force curve for the rally tyres in the game. Road and track tests help
with the shapes. Rally telemetry helps with the levels. Wear, period tyres, stud grip on ice and
the strength of damaged parts all need better measurements. Surface roughness still depends on
the material table. The engine's part-throttle response is uncertain, and stage heights lack a
known altitude above sea level.

If you have measurements, [tell us about them](https://github.com/JodusNodus/rerbr/issues/new/choose).
Knowing the tyre, load, surface, temperature and speed makes a comparison much more useful.

## Recent changes

### Physical 0.1.72

Launch control holds the engine at 78% of the rev limit, where rally crews wait, up from 60%. It keeps that limit until
one second after you pass 10 km/h.

Engines with one throttle and no turbo, as in the Golf, the Volvo and the Lancia 037, lose and regain their pull a little
more slowly when you lift and go back on the throttle.

Solid brake discs now run hotter than ventilated ones, which have vanes to cool them. Our cars with solid discs are the Golf,
Escort, Volvo and Saxo behind and the Alpine at both ends. On a long stage those discs get about 100 °C hotter than before.

### Physical 0.1.71

The steering pulls back to straight about 5% harder on every car and surface, as measured tyres ask for. You notice it
most in the force feedback in medium bends on dry tarmac. The tyre's contact patch is now as short as measured ones,
and a bent carcass puts the side force further behind its middle. Lap pace and grip on tarmac stay; peak
side grip on gravel is about 1% lower. [What rests on what](../notes/tyre-catalogue.md)

### Physical 0.1.70

Turbo engines breathe closer to measured ones between idle and full throttle, and their turbos are as heavy as the one in
a logged Citroën C3 R5. All our turbo cars wait about a tenth longer for full boost once it is gone, so keep the revs up in
hairpins. A short lift with anti-lag costs the Fabia R5 evo no more than before.

In the Fabia and other Rally2, R5 and 2011-on World Rally Cars the intercooler cools the air as it does on that Citroën, so
the same pull takes less boost. At 5000 rpm in third, half pedal pulls about 6% less. That leaves more travel to
work with. Cars with anti-lag and an electronic throttle no longer dump their boost when you lift.

Full throttle keeps its curve on all our cars, but for 3% at 2250 rpm on the Fabia. Cars without a turbo are the same.
[Boost](../notes/engine-model.md#boost-against-a-c3-r5s-log) and [anti-lag](../notes/engine-model.md#anti-lag-and-the-turbo-against-the-same-log)
beside the Citroën's log

### Physical 0.1.69

The Lancia 037 pulls much harder in the first half of the pedal. At 4000 rpm 20% pedal gives about three quarters
of its full torque, where it gave a little over a third. Feed it in gently out of slow corners. We now model
its two large throttle slides feeding one shared intake. [How far they open for your foot is our
guess](../notes/part-throttle.md#the-037s-slides-since-0169). Full throttle is the same.

Each of our own cars now states its engine's cylinders, compression, throttle, idle and turbo parts.
Physical used to guess some of them from the car's class and year, and still does for imported cars. The other
eight drive as they did.

### Physical 0.1.68

Cars with a throttle for each cylinder respond differently to part pedal. A light touch pulls more and
the middle of the pedal pulls less, so there is more travel to work with when you feed the power in.
Try the Escort RS1800, the Alpine A110 or the Saxo in third from about 4000 rpm. Imported cars without a
turbo from Group 4, Group B, Group A8, Super 2000 and later Group A7 change too, and so does the
Lancia 037. Full throttle is the same. [How it compares with two historic race
cars](../notes/part-throttle.md#individual-throttles-since-0168)

### Physical 0.1.67

On cars with anti-lag, easing back onto the throttle after a short lift should feel smoother.
In the Fabia R5 evo, try third gear at about 5000 rpm. Lift briefly, then take two seconds
to reach 40% pedal. The old surge and loss of pull just past 10% are gone in
[our test](../notes/part-throttle.md#anti-lag-release-in-0167). Launch control is unchanged.

### Physical 0.1.66

Under **Tyre warmers**, choose **Cold** or **35 °C**. The old 60 °C choice loads as 35 °C.
Rally school also starts at 35 °C. On a cool road, Auto may now pick a softer tyre and
you may need more braking distance on the first bends. The pressure you set still applies
at the line. [Choosing tyres and starting pressures](tyre-model.md#starting-pressure)

### Physical 0.1.65

The pressure you set in **Car setup → Tyres** is what you get on the start line after any
warmers. See all four pressures in bar on the **Tyres** HUD panel. The car can feel different
under braking and over bumps as the pressures change. Older setups keep your adjustments
relative to the new defaults. [Choosing a starting pressure](tyre-model.md#starting-pressure)

### Physical 0.1.64

Turbo cars now keep the right amount of air in the intake as its temperature changes. You may
feel a small difference when lifting and getting back on the power. The anti-lag settings stay
the same. [Intake air after a lift](../notes/engine-model.md#intake-temperature)

### Physical 0.1.63

Launch control works once per rally stage start. Stopping after a spin or calling for help leaves
you with the normal rev limit. Restarting the stage arms launch control again. Launch rpm and
ordinary anti-lag are unchanged. [Launch control](../notes/engine-model.md#launch-control)

### Physical 0.1.62

Cars without a simulated turbo gain less power in cold weather and lose less in the heat.
Expect a little less wheelspin when you get on the throttle on a cold stage. Power at 20 °C
and the behaviour of turbo engines stay the same. [Intake temperature](../notes/engine-model.md#intake-temperature)

### Physical 0.1.61

Pro and Classic full wets can brake harder and put more power down on damp tarmac.
The effect fades as the road dries out or becomes saturated. Cornering grip at steady
throttle is much the same. [How we checked the transition](../notes/tyre-realism.md#speed-wetness-and-standing-water)

| Earlier version | What changed for the driver |
| --- | --- |
| 0.1.60 | Pro and Classic full wets gained cornering grip on partially wet tarmac. |
| 0.1.59 | A [lightly loaded wheel](../notes/gt86-replay.md#held-on-the-real-motion) on hard ground contributes less cornering grip. |
| 0.1.58 | Dry tarmac tyres hold on longer just past the cornering peak. |
| 0.1.57 | Dry tarmac tyres gained cornering grip on wet roads. |
| 0.1.56 | The underside of our cars sits at the height of the visible model. |
| 0.1.55 | Normal landings stopped wearing out the top mounts. |
| 0.1.54 | A broken driveshaft leaves a turning stub in the differential. |
| 0.1.53 | A tyre straddling two surfaces uses each surface's grip for its share of the load. |
| 0.1.52 | Wheels follow bumps of several lengths, averaged across the tyre's footprint. |
| 0.1.51 | Each tyre gained a common way of looking up grip on every surface, affecting mixed contacts. |
| 0.1.50 | The back of a ground triangle can no longer pull the car into the road. |
| 0.1.49 | Studded tyres gained grip on packed snow after the Sweden comparison. |

[Earlier physics changes](../notes/physical-car.md#records-milestone-step-3)

## Times, replays and setups

NGP, Physical Pro and Physical Classic have separate times, records, ghosts and championships.
A patch within 0.1 keeps your times. A new minor or major series starts a fresh list.
Replays drive the stage again from your inputs and need the exact physics version, build and content.
The launcher links to the guide on the development branch, which can be ahead of your installed build.

Physical saves setups as JSON for a car and surface. NGP uses its own setup files. Switching models
doesn't convert a setup. The older experimental models that combined our parts with NGP were retired
in December 2026. Their times remain listed, and their replays need the build tagged `ngp-frozen`.

## Read more

[Tyres](tyre-model.md) · [Wheel feedback](force-feedback.md) · [Engineering reference](physical-reference.md) ·
[Decision register](../notes/physics-decisions.md) · [Evidence and open questions](../notes/physical-realism.md)
