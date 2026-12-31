# Force feedback

What the steering wheel does depends on the physics you drive.

- **NGP 7** sends NGP's own force by default. You can choose **From the tyres** instead.
- **Experimental (Physical)** always takes the force from its front tyres, so it has no such choice.

None of this changes how the car drives. Times, ghosts and championships are kept.

## NGP 7: choosing the force

NGP adds up the torque the suspension and tyres put on the steering rack, smooths it, and flattens it towards full force.
**From the tyres** takes only the sideways push of the front tyres and sends it in a straight line. Twice the torque
gives twice the force until the wheel is at its maximum.

A front tyre pushes a little behind its centre, and the steering geometry adds a lever of its own. As the tyre starts to
slide, its push moves towards the centre. The wheel gets heavier as you corner harder, peaks shortly before the front
tyres run out of grip and then goes light, which tells you the front is about to run wide.

| | NGP's force | From the tyres |
| --- | --- | --- |
| Near the front's grip limit | Keeps building on some cars | Peaks at 4 to 6° of slip, then goes light |
| Torque steer and the pull under braking | Felt | Absent |
| Bumps | Felt | Felt only when they change the tyres' grip, or with **Road texture** |
| Standing still | A small centring force | None |

Turn it on in **Settings → General → Physics** under **Experimental force feedback**, or while driving on the pause
menu's **Force feedback** page. A change on the pause menu starts when you resume, so you can compare both on the same
corner.

**Road texture** adds the bumps the front wheels ride over. Gravel and grass are rough, tarmac and snow are smooth. It
adds no steady pull, and it has a limit so a rock kicks the wheel without slamming it. It needs **From the tyres**. A high
**Smoothing** takes the texture away again.

## Physical

Physical works out the torque about each front wheel's real steering line. The sideways push acts at the car's caster
trail, braking and drive at its scrub radius, and the car's weight centres the wheel. So it pulls when one side brakes
on better grip, it centres at a standstill, and it carries the road's bumps without a switch. With
[multilink suspension](cars.md#multilink-suspension-in-physical) or
[bushings](cars.md#experimental-suspension-bushings) the steering line follows the loaded wheel.

When the front wheels lock, their sideways push collapses and the wheel goes light. Ease off the brakes to get it back.

## Setting the weight

Cars differ. The lever of the steering geometry runs from 15 mm on the Trabant to 43 mm on the Punto S2000 over 102 NGP
cars, so the Rally2, S2000 and kit cars are heavy and a Golf with its small caster is light. Every car goes lighter as
you turn the wheel further. A car that states its power steering is lighter by that share, half on the Fabia R5 evo.

- **Strength** is how strong the wheel is for every car. Set it once for your wheel.
- **Sensitivity** is per car and surface. Higher feels lighter. Raise it when the wheel often reaches its maximum. Set it
  again when you change the force, because both forces use the same value.
- **Smoothing** takes the rattle out of the wheel. The force then follows the car a few milliseconds later.

How NGP's force is built and what the tyres' force was compared with is in the engineering note on
[NGP's force feedback](../notes/ngp.md#force-feedback).
