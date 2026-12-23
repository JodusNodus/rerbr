#!/usr/bin/env python3
"""A drive to listen to: `trace.py CAR.json OUT.csv` writes `t,rpm,throttle` at 200 Hz: idle, a blip, up through the gears
flat out, braking down with blips, a corner on part throttle, second gear to the limiter, a long lift, idle."""
import json, math, sys

car = json.load(open(sys.argv[1]))
points, dl = car["engine"]["torque"]["points"], car["driveline"]
gears, final, radius, mass = dl["gear_ratios"], dl["final_drive"], car["tyre_radius"], car["mass"]
limit, idle = car["engine"]["rev_limit_rpm"], car["engine"]["idle_rpm"]
if isinstance(radius, dict) or isinstance(radius, list):
    radius = 0.29
drag = 0.6 * car["aero"]["drag_coefficient"] * car["aero"]["frontal_area"]


def torque(rpm):
    for (x0, y0), (x1, y1) in zip(points, points[1:]):
        if rpm <= x1:
            return y0 + (y1 - y0) * max(0, (rpm - x0) / (x1 - x0))
    return points[-1][1]


rows, t, v, gear, rpm, pedal = [], 0.0, 0.0, 0, idle, 0.0
DT = 0.005


def step(want_pedal, target=None, brake=0.0, rate=9.0):
    """One step: the pedal moves, the car or (clutch in, `target`) the engine alone follows."""
    global t, v, rpm, pedal
    pedal += max(-rate * DT, min(rate * DT, want_pedal - pedal))
    ratio = gears[gear] * final
    cut = rpm > limit and target is None
    if target is None:
        drive = (torque(rpm) * pedal - 28 * (1 - pedal) * rpm / 6000) * (0 if cut else 1) * ratio * 0.9 / radius
        v = max(0.5, v + (drive - drag * v * v - 150 - brake) / mass / 1.06 * DT)
        aim = max(idle, v / radius * ratio * 9.5493)
        aim = max(aim, 3800 * pedal if v < 9 and gear == 0 else 0)  # the clutch slips off the line
        rpm += (aim - rpm) * min(1, DT * 30) - (140 if cut else 0)
    else:
        rpm += (target - rpm) * min(1, DT * 14)
        v = max(0.5, v - (drag * v * v + 150 + brake) / mass * DT)
    rows.append((t, max(rpm, 700), 0.0 if cut else pedal))
    t += DT


def hold(seconds, *a, **k):
    for _ in range(int(seconds / DT)):
        step(*a, **k)


def shift(to, blip):
    global gear
    gear = to
    target = v / radius * gears[to] * final * 9.5493
    hold(0.16 if not blip else 0.24, 0.55 if blip else 0.0, target=target, brake=6500 if blip else 0, rate=30)


hold(2.0, 0.0, target=idle)
hold(0.35, 0.7, target=5200, rate=20), hold(1.3, 0.0, target=idle, rate=20)
for g in range(4):
    while rpm < limit * 0.965:
        step(1.0)
    shift(g + 1, False)
hold(2.5, 1.0)
for g in (3, 2, 1):
    while v / radius * gears[g] * final * 9.5493 > limit * 0.82:
        step(0.0, brake=7000)
    shift(g, True)
hold(0.5, 0.0, brake=2500), hold(2.0, 0.35)
while rpm < limit:
    step(1.0)
hold(0.7, 1.0)
shift(2, False)
hold(3.0, 1.0), hold(5.0, 0.0), hold(1.2, 0.4), hold(1.5, 1.0), hold(1.5, 0.0, brake=5000)
hold(2.0, 0.0, target=idle, brake=4000)
with open(sys.argv[2], "w") as f:
    f.write("t,rpm,throttle\n" + "".join(f"{a:.3f},{b:.1f},{c:.3f}\n" for a, b, c in rows))
print(f"{t:.1f} s, up to {max(r[1] for r in rows):.0f} rpm")
