# Choosing a physics model

Open **Settings > General > Physics** and choose a car model. Without NGP 7.4.778 there is nothing to choose: every car
drives on **Experimental (Physical)**, and the same panel downloads NGP. A choice of NGP 7 is kept and applies once NGP
is there. The line above Start names the physics a drive runs on.

| Model | Cars | How it drives |
| --- | --- | --- |
| **NGP 7** (default where NGP is installed) | Retail slots with NGP data, pack cars and spec cars with NGP data | ReRBR reproduces NGP 7.4.778. This requires the NGP archive and DLL. |
| **Experimental (Physical)** | Pack cars and spec cars, including cars without NGP data, and retail slots with NGP data | ReRBR uses its own suspension, drivetrain, [tyres](tyre-model.md) and damage simulation. It runs without the NGP DLL, and without the NGP archive except for retail slot cars. |

Both choices support rallies, circuits, school and championships. Each keeps separate times, records, ghosts
and championships. Replays use the physics version they were recorded with. See the [physical car design](../notes/physical-car.md)
and [validation results](../notes/physical-car-validation.md) for what we've tested.

If you had the experimental switch on, the launcher now selects **Experimental (Physical)**. Your previous
results remain under **ReRBR on NGP**. New Physical results appear under **ReRBR experimental**.

## The retired experimental profiles

The older NGP-based experimental profiles (`experimental`, `experimental-engine`, `ngp-brush`, `ngp-path`,
the two `-full` paths and their aliases) were retired on 2026-12-22. The launcher offers NGP 7 and the
physical car only, and `rerbr --physics <name>` refuses a retired name. Those profiles put our engine model,
brush tyre, aero and hub force path into NGP's car; that build is kept as the `ngp-frozen` tag, and replays
recorded under them play back there. Their times and records stay listed and labelled under their own
versions. The engine model those profiles used is the physical car's engine now: see
[notes/engine-model.md](../notes/engine-model.md).
