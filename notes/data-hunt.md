# The data hunt of 2026-12: what it was worth

Eleven searches for rally data (about 1250 readings), sorted by what they change in Physical, with the checks run on
them. Reports and readings: `~/rerbr-dev/references/hunt-2026-12/<area>/`; sources beside our own in
`~/rerbr-dev/references/sources/`. Our analysis scripts: `~/rerbr-dev/hunt-analysis/scripts/`.

## Where Physical agrees with the new data

| What | Real | Ours |
| --- | --- | --- |
| Gravel braking force against slip, Finland 2022 at 3-6 / 6-10 / 10-15 % | 0.49 / 0.61 / 0.68 g | 0.45 / 0.60 / 0.72 g (three cars, RSF 524) |
| Its shape past that | no peak, no fall to 65 % of slip (ten gravel rallies) | none (loose-v1) |
| Studs on snow, saturated | 0.70-0.74 g at 60-100 km/h, downforce included (Sweden 2022-23) | 0.61-0.67 of the load by depth |
| Tarmac braking at 3-6 % of slip | 0.92-1.06 g (Catalunya 2022) | 0.95 g (three cars, RSF 504) |
| Tyre's vertical stiffness | two rallycross tyres on a plate (KTH 2015) | 9 % under to 2 % over |
| CG height, cars on their gravel setups | 0.51-0.54 m (208 R2, Starlet, Favorit) | the packs' 0.47-0.55 |
| Weight in front, Fabia RS Rally2 with crew | 56.1 %, 55.4 with 35 l of fuel | the pack's 55.5 |
| Gravel springs, front / rear N/mm | i20 R5 23 / 20, Polo R5 22 / 18, Fiesta Rally2 29 / 23 | packs at the wheel 28.5 / 24.5, 28.5 / 24.5, 25.7 / 21.1 |
| Tarmac springs | 46 / 43, 55 / 47.5, 60 / 60 | 49.8 / 38.9, 50.2 / 38.8, 51.7 / 57.6 |
| Bump force of the i20 R5's gravel damper at 0.4 m/s | 1.67-1.93 kN on a dyno | 1.9 kN |
| Total size of NGP's bumps under 2 m, as a road's IRI | graded gravel 4-6, used 8, rough 12-16; minor tarmac roads 2.7 | gravel shallow 6, Hassi's (49) 11, deeper 18-21; tarmac 2-4 |

The packs' springs are 10-36 % off their makers' base sheets either way, inside what a crew changes: no correction.

## What was wrong and is changed

- The rim of a squeezed tyre was met at the bead seat, not at the flange 17.5 mm above it (`flat.rs`): the measured tyre
  bottoms at 57-62 mm, ours did at 78, now at 59. Hard hits cut tyres sooner and a flat runs on its rim. RSF 524 at three
  paces with two cars: none cut at the slow pace before or after, 3 against 6 over the six runs.
- One rolling radius for every tyre: now by type (`data/tyres/SOURCES.md`). Gravel gearing is 1.4 % shorter, tarmac 0.8 %
  longer.

## Tried or read, and left

- Tread depth and groove share by type (makers: tarmac 5.5-5.8 mm, gravel 11-12): 1-2 °C and 0.3 % of grip.
- A peak in gravel's braking force, a locked wheel under the rolling one (Sato, Harned): walking speed, not rally tyres.
- Softer gravel slip stiffness: the wheel's curve is steep against the crews', the car's on a stage is not.
- Pad friction at 900 °C (0.91 on Hawk's chart, ours 0.70): the discs reach 330-400 °C on the stages run.
- Fallback damper, linear bump stop: only cars that state none.
- Rejected sources: Gerotek's "class H" rally track, the Fabia Rally2's 622 / 826 mm CG, the Octavia WRC's CG arithmetic,
  the "i20 Rally2 bumpy tarmac" sheet (generated text), Group B "2.1-2.5 s on gravel".

## Open, for the owner

1. **The road's texture in the force feedback counts the ground twice on Physical.** Since 0.1.48 the wheels ride NGP's bumps;
   `rbr-ffb`'s texture adds 3-4 mm rms more on gravel (`class_roughness` 512e-6, rising with depth), an IRI of 13 by itself
   and 19 with Hassi's bumps. 100-190e-6 is a graded to used road.
2. **Studs on ice, 0.77.** VTI's road stud law put on a rally stud gives 0.47-0.78 by three routes, the middle 0.63; low
   confidence.
3. **Road position.** Rally1 times 2022-26 (8300, places 8 and later as the base): on gravel the first car loses 1.0 % of the
   time, the second 0.8, the third 0.6, the seventh none; Sweden's second pass 1.9 % for the first; on tarmac the first
   passes gain 0.6 %. Ours has none in the driving.
4. **NGP's bumps are one wave each** (0.35-1 m). A road of the same roughness has about half of that height within an octave of
   one length and the rest spread over the others.
5. **Our cars** (rerbr-cars):
   - 205 T16: Peugeot's 1984 sheet (`pts-1984-205-t16-technical`, evolution 1) has camber -2.33 / -2.5° on tarmac and
     -1.5 / -1.5 on gravel (ours -2.2 / -1.6 and -1.0 / -0.8), caster 2.5° (ours 6), toe-in 2.5 mm front and 3.5 rear in
     total. Our 50 mm between tarmac and gravel ride is the sheet's.
   - Saxo S1600: Citroën's C2 S1600 differential has a 90° coast ramp, so no lock but the preload when the throttle closes
     (ours 0.15-0.20), and 30° of power ramp on tarmac, 40 on gravel. Our springs and 80 N·m are its makers'.
   - Golf II: Bilstein's rally dampers make 0.9 kN in bump and 2.3 in rebound at 0.52 m/s, ours on gravel 2.0 and 2.8 front.
   - Lancia 037: Pininfarina's tunnel, a prototype with a wheel on its roof: Cx 0.558, lift 0.244 front and 0.109 rear. Ours
     has no lift; for the Evolution's spoiler there is no figure.
   - Playground's washboard is 25 mm at 2 m; measured corrugation is 17 mm (mean) at 0.8-0.9 m (Paige-Green 1989).
6. Smaller terms with one source each: peak side grip against camber (`PDY3` 2.5, slicks' 3.4-3.8), 2 % less peak per 10 % of
   pressure over the best, 0.3-0.65 bar gained over a stage, water clearing by groove depth (8 mm for every tyre).

## Held now, unused

Differential ramps by car and surface (`hunt-2026-12/driveline-brakes/curves/lsd-ramps-by-car.csv`), Mitsubishi's centre
clutch 2000 N·m, a 208 R2's scanned front suspension with its camber and bump steer curve (a test for the strut fit), Bilstein's
rally ratings by car, a T1 damper to 3 m/s, 12 corner weights.

## Still missing

A rally tyre on any rig; a 7 mm stud's force on ice; a locked rally tyre on gravel at speed; any rally car's inertia; damper
travel logged on a stage; a rally stage's height profile. Closest known sources, all behind a login or a robot check: SAE
690214; Rantonen, Tuononen and Sainio 2012 (stud force, ResearchGate 264819084); Pegram 2025 (10.1080/00423114.2025.2501989)
and O'Neill 2021 (10.1080/00423114.2021.1893766), both open access; Poiret, KTH 2017 (Peugeot DKR).
