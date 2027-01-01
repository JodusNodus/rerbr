"""A real Toyota GT86's track logs replayed on the physical car: its yaw rate from the driver's steering alone.

The logs (`--logs`, by default the reference library's `m3rlin45-gt86-track-logs-2025-26`, MIT licence, from
https://github.com/m3rlin45/motorsports_data_notebook) are 125 sessions of one road car on Japanese circuits. Scored are 41
dry ones: 14 days from 2025-06 to 2026-01, 4,128 turns, one engine. The car ran track tyres (Yokohama A052 and A050,
Bridgestone RE-71RS, NS-4A, some unnamed), ours runs the catalogue's `rally-tarmac-dry` in 255/40 R17. So the
logs judge how force builds and falls and one axle against the other, which share a tyre. They say nothing of a rally tyre's
grip level, its best temperature or loose ground.

The free drive: steering, pedals and gears drive `examples/replay.rs`, which trims the pedals to the logged speed, and the car's
yaw rate is scored against the gyro in the turns, 100 sqrt(sum of squared error / sum of squared yaw), as the logs' own
project scores its models. Nobody catches a car that drives freely, so this score favours a rear that grips too well: in one trial 5 %
less rear side grip took it from 4 spins to 367. It does not see the grip level either: `grip` 0.95 to 1.1 leaves the error outside
slides between 14.7 and 14.9 % (16.0 at 0.9), and on a flat plane no guess of the physics at either end of its range moves it by 0.15.

All drives stand on the circuit's surveyed slopes (`on_the_ground`). Near the limit on the held-out days our car turned 6.7 % less
than the real one on a flat plane and turns 3.3 % less on these. They take 0.9 off the plane's 15.6 % outside slides. The same
slopes at wrong places of the lap move it by -0.1 to +0.3 (ten such roads). One gentle turn on 2026-01-05 begins in a slide of our
own: with it that class stands anywhere from 13.5 to 27.6 %, without it at 15.0.

Let go (`--check` and the report): the car is held on the real yaw rate alone, let go and scored over the next second (`let_go`,
`let_go_score`), so neither a slide of its own nor the driver's answer to the real one lasts. Artificial logs say what it can tell:
our own car with four known faults at once, driven round the logged speeds by a driver who corrects it, over a road whose unknown
unevenness is a guess. In six such worlds, the faults mended one by one in every order, this score falls in 24 to 32 of 32 steps
and the free drive's in 14 to 28. It reads the rear grip, the front brake share, the steering ratio and the form of a tyre's law.
Never choose the grip level or the yaw inertia by it: it leans to less grip, and with jolts as large as the real side g's at 2 to 4 Hz
a car too slow in yaw by a third beats the true one. A car exactly right then scores 6.5 to 8 %, and turns in too far by 1.4 %
at most under any pedal; ours against the real one scores 11. A change is judged first by the part it acts on, a brake by
`braking`: over all turns another fault can stand in for it.

The held drive (`--check`, all three kept in data/gt86-replay.csv): the car is kept on the real yaw rate and sideslip by side
forces at its axles, and what they have to be is our error in axle force (`axle_forces`). It judges the rear and the slides.
Our own drive put in as the real one comes back within 0.01, and 5 to 10 % more or less grip of ours moves the real rows with
over 100 corners by 0.009 at most. `calibrated` says what the car's numbers rest on.

The other 33 sessions judged the numbers once, when all were chosen, against the car of Physical 0.1.73 (free) and 0.1.74 (let go). On the
14 scored days the two errors had gone from 15.4 to 14.1 % and from 10.9 to 10.2, nearer on all 14. On 8 days of 2025-03 to 05 they went
from 15.8 to 15.3 and 11.6 to 11.3, nearer on 7 and on 5: about half of the gain or less is the car's, the rest those 14 days' own. On
5 days from 2026-06 on they went from 15.1 to 15.6 and 13.4 to 14.0, nearer on 1 and on none. That is another car, rebuilt after a crash:
at 0.4-0.7 g it turns 10 to 15 % less than ours for the same steering and a quarter less on full throttle, and its inner rear wheel
runs ahead of the outer one there, where the two were locked. Other differentials in ours do not mend it. So the numbers stand for
the car up to 2026-04 only, and no unseen day of it is left. The library's `hunt-2027-01/gt86-final-test`.

    cargo build --release -p rerbr-car-physics --example replay
    ./dev gt86                                              # --check: all drives beside the scores kept in data/gt86-replay.csv
    python3 harness/gt86_replay.py                          # calibrated GT86, needs harness/requirements.txt
    scripts/heavy.sh python3 harness/gt86_replay.py --compare  # compare with the earlier bushing trial on held-out days
    python3 harness/gt86_replay.py --set grip=0.9 --set mass=1400
    python3 harness/gt86_replay.py --sweep                  # each unknown to both ends of its range
    scripts/heavy.sh python3 harness/gt86_replay.py --bushing-trial  # same logs with and without front bushings
"""
import argparse
import csv
import json
import math
import os
import subprocess
import tempfile
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timedelta
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
REPLAY = ROOT / "target/release/examples/replay"
LOGS = Path(os.environ.get("RBR_DEV", Path.home() / "rerbr-dev")) / "references/datasets/m3rlin45-gt86-track-logs-2025-26"
# The circuits' slopes, made by the logs' project from public laser and elevation data (its notes beside the survey at commit
# c9cc011; VIRTUAL SHIZUOKA 2019, Shizuoka Prefecture, CC BY 4.0, and GSI's elevation tiles). No slope in them is from a lap: laps
# only led the search for the edges at Sodegaura, Motegi and Tsukuba.
SURVEY = LOGS / "data/lapsim/survey"
LAYOUTS = {"sodegaura": "sodegaura", "fuji": "fuji_gp", "motegi": "motegi_full", "tsukuba-2000": "tsukuba_2000"}
FLAT = (0., 0., 1.)  # down to the right of the path, up along it, the weight on the ground over the car's own
SCORES = ROOT / "data/gt86-replay.csv"
G = 9.80665

# Grades as in the cars' sources.md: M measured on this car, S published for the model, D derived, G guess. The second
# and third number are the range `--sweep` tries. Keep the original estimates as the reference
# for the two historical cars in --bushing-trial. The current GT86 uses calibrated() below.
VALUES = {
    "mass": (1300, 1200, 1400),  # kg with driver. G: road car 1240 (S, Toyota UK 2020 pack), driver 75, some trim out
    "cg_height": (0.45, 0.42, 0.48),  # m. S 0.460 (Toyota UK 2020 pack), lowered and with a driver
    "front_share": (0.53, 0.52, 0.55),  # S, Toyota UK 2020 pack
    "yaw_inertia": (2110, 1850, 2350),  # kg m2. D: Allen 2003's regression on 407 cars, sd 8 %
    # deg/g between body and wheels. M: damper pots, 2025-11-01 (not scored), the bars set 2/2 in front and 3/3 behind.
    # Scored sessions also ran 3/3 and 4/4 in front, 3/4 and 5/5 behind (notes_matches.parquet); the logs give neither the
    # bars' rates nor the roll with them.
    "roll_front": (0.952, 0.90, 1.02),
    "roll_rear": (1.286, 1.22, 1.35),  # M, the same
    "tyre_rate": (280e3, 230e3, 330e3),  # N/m, G for a 255/40 R17 at 2 bar; sets the front's share of the transfer
    "spring_front": (84e3, 60e3, 100e3),  # N/m at the wheel. D: pots, 11 mm/g of dive less a guessed 15 % anti-dive
    "spring_rear": (40e3, 30e3, 50e3),  # N/m at the wheel. D: under the rear's measured roll stiffness
    "rc_front": (0.060, 0.02, 0.09),  # m. G: owners' models 0.053-0.080
    "rc_rear": (0.095, 0.05, 0.13),  # m. G: owners' model 0.097
    "anti_squat": (0.0, 0.0, 0.57),  # of the load that power moves to the rear, what the rear's links carry past its springs
    "camber_front": (-3.0, -4.0, -2.0),  # deg, G: a track car's
    "camber_rear": (-2.0, -3.0, -1.0),  # deg, G
    "toe_rear": (0.10, 0.0, 0.25),  # deg a wheel, in. G
    "rear_rod_dz": (0., -.00412, .00412),  # m, sensitivity of toe in bump to the rear track rod height
    "steering_ratio": (13.1, 12.8, 15.6),  # S overall 13.1 (Toyota UK 2020 pack). Effective ratio below.
    # G: the logs' notes call it a limited slip, of no stated make. D on the development days, held on the real motion, from the
    # rear wheels' speed difference in steady turns: what the two wheels' drive may differ by is all of it on power and 0 to 0.3
    # of it coasting, over a preload of 20 to 35 N m. That is a plate differential with ramps for drive alone (Cusco sells 55/0
    # and 45/0 degrees and 29 to 147 N m, `cusco-lsd-guide`); a helical one's share, 0.6 at most (`jtekt-torsen-faq`), fits worse.
    # Full throttle says nothing: the axle is then locked with 0.3 already.
    "preload": (35., 20., 50.),
    "lock_power": (1.0, 0.6, 1.0),
    "lock_coast": (0.15, 0.0, 0.3),
    "damping": (0.6, 0.35, 0.9),  # of critical, G
    "grip": (1.0, 0.9, 1.1),  # G: tyre and road together, over the catalogue's rally-tarmac-dry on the checks' flat plane
    "toe_stiffness": (0., 20e3, 60e3),  # N m/rad, zero omits the hub yaw mode
    # Replay-only steering loss in deg of road wheel per kN of front axle side force. Zero for the bushing trial.
    # doi.org/10.3390/wevj17120668 (section 2.5) takes 0.15 as typical of a small strut car.
    "compliance": (0.0, 0.05, 0.15),
}
RADIUS = 0.2159 + 0.255 * 0.40  # 255/40 R17, stated by the owner (S)
# Toyota's FA20: 205 N m at 6400-6600 rpm and 147 kW at 7000 (S); the curve between, with its dip at 4000, G. The speed is
# held to the log's, so the engine only sets how much pedal that takes.
TORQUE = [[1000, 130], [2000, 165], [2800, 195], [3500, 185], [4000, 178], [4800, 192], [5600, 200], [6500, 205], [7000, 200],
          [7450, 185]]
FIXED = {
    "name": "Toyota GT86 track car (test)", "front": "strut",
    "wheelbase": 2.570, "track": (1.520, 1.540),  # m. S, Toyota UK 2020 pack
    "tyres": [{"width": 0.255, "radius": RADIUS, "rim_radius": 0.2159}] * 2,
    "damper_per_wheel": (0.997, 0.768),  # the logs' builtin_profiles.yaml
    "unsprung": (42.0, 40.0),  # kg a corner, G
    "roll_pitch_inertia": (475.0, 1980.0),  # D, Allen 2003
    "steering_lock": 7.8,  # rad of steering wheel
    # Area G. Cd from the v2 term of EPA's coast-down of the manual BRZ (`epa-2013-2014-test-car-list-road-load`: 0.0160 and 0.0167
    # lbf/mph2, Cd A 0.61-0.62 m2); Toyota's sheet says 0.27 for the body in the tunnel. Full throttle on the logs' straights, gear against
    # gear, reads 0.55 and 0.62 m2, each to 0.05. Historical lift estimate from damper travel against speed alone.
    "aero": {"drag_coefficient": 0.31, "frontal_area": 1.97, "downforce": {"front": -190.0, "rear": 0.0, "reference_speed": 27.78}},
    "torque": TORQUE, "engine": {"idle_rpm": 800.0, "rev_limit_rpm": 7450.0, "inertia": 0.15, "displacement": 0.001998},
    # Ratios S; the 4.3 final drive is stated by the logs' project.
    "gears": {"gear_ratios": [3.626, 2.188, 1.541, 1.213, 1.0, 0.767], "reverse_ratio": 3.437, "final_drive": 4.3},
    # Discs S; the torque at full pedal is the log's 1.3 g at 100 bar (D); the split G.
    "brakes": {"total_torque": 5200.0, "front_share": 0.68, "disc_radius": [0.147, 0.145], "disc_mass": [7.5, 5.5]},
}


def cross(a, b, c, d):
    """Where the lines a-b and c-d meet."""
    a, b, c, d = map(np.asarray, (a, b, c, d))
    k = np.linalg.solve(np.c_[b - a, c - d], c - a)
    return a + k[0] * (b - a)


def solve(f, low, high):
    """The root of a monotone f."""
    rising = f(high) > f(low)
    for _ in range(60):
        mid = (low + high) / 2
        low, high = (low, mid) if (f(mid) > 0) == rising else (mid, high)
    return (low + high) / 2


def strut_points(p):
    """A strut (G): caster 5.9 and inclination 15.5 deg (owners' figures), the rest placed for a roll centre at `rc` and no
    bump steer, the rack behind the axle."""
    half, x, rc = p["track"][0] / 2, p["wheelbase"], p["rc_front"]
    ball = np.array([x + 0.015, half - 0.075, 0.19])
    up = np.array([-math.tan(math.radians(5.9)), -math.tan(math.radians(15.5)), 1.0])
    top = ball + 0.61 * up
    across = top[1:] + [-up[2], up[1]]  # a point on the line square to the strut through its top

    def centre(z):
        ic = cross(ball[1:], (0.36, z), top[1:], across)
        return ic, ic[1] * half / (half - ic[0])

    z = solve(lambda z: centre(z)[1] - rc, 0.10, 0.23)
    ic = centre(z)[0]
    outer = np.array([x - 0.12, half - 0.10, 0.21])
    arm = ball[0] + (outer[2] - ball[2]) * up[0] - outer[0]
    if "rack_per_turn" in p:
        # The measured ratio near centre constrains the steering arm at the tie rod's height.
        # The rack sits directly inboard of the outer joint, with the same x.
        arm = p["rack_per_turn"] * p["steering_ratio"] / (2 * math.pi)
        outer[0] = ball[0] + (outer[2] - ball[2]) * up[0] - arm
    inner_y = 0.33
    inner_z = outer[2] + (ic[1] - outer[2]) * (inner_y - outer[1]) / (ic[0] - outer[1])
    unit = up / np.linalg.norm(up)
    return dict(ball=ball, top=top, pivot=(x + 0.015, 0.36, z), inner=(outer[0], inner_y, inner_z), outer=outer, axis=unit, arm=arm)


def wishbone_points(half, rc, lean=0.0):
    """A double wishbone (G; the GT86's rear stands for its multilink): a 2.2 m swing arm, the roll centre at `rc`, no toe
    with travel, the rod behind the axle and level with its ball joint: as a steering arm it is 0.15 m. The wheel goes back by
    `lean` of its bump: both arms' axes rise forward by it. The rod still points at the swing arm's centre from lower down, which
    takes out the steer that camber gives about a leant axis."""
    ic = np.array([half - 2.2, rc * 2.2 / half])
    on = lambda outer, y: [y, outer[1] + (ic[1] - outer[1]) * (y - outer[0]) / (ic[0] - outer[0])]
    leant = lambda x, y, z: [x, y, z + lean * x]
    low, high, link = (half - 0.08, 0.17), (half - 0.11, 0.46), (half - 0.09, 0.20 - 0.15 * lean)
    return {
        "lower_pivots": [leant(x, *on(low, 0.30)) for x in (0.17, -0.10)],
        "lower_ball_joint": [0.0, *low],
        "upper": {"pivots": [leant(x, *on(high, 0.40)) for x in (0.12, -0.10)], "ball_joint": [0.0, *high]},
        "track_rod": {"inner": [-0.15, *on(link, 0.30)], "outer": [-0.15, *link]},
    }


def roll_stiffness(p):
    """N m/rad of springs and bar at each axle's wheels, from the measured roll. The body leans as one, so where an axle's
    wheels move less against it, its tyres are squeezed more: that difference is the axles' difference in load transfer."""
    roll = np.radians([p["roll_front"], p["roll_rear"]])
    total = p["mass"] * G * p["cg_height"]  # N m per g
    track = np.array(p["track"])
    # An axle's transfer moment M leans it on its tyres by 2 M / (k t^2), and the body's lean is the same on both.
    a = 2 / (p["tyre_rate"] * track**2)
    front = p.get("front_transfer", 0) * total or (roll[1] - roll[0] + a[1] * total) / (a[0] + a[1])
    moment = np.array([front, total - front])
    weight = p["mass"] * G * np.array([p["front_share"], 1 - p["front_share"]])
    elastic = moment - weight * [p["rc_front"], p["rc_rear"]]
    return elastic / roll, front / total


def car(p, *, bushings=False):
    """The car spec of the values `p`, `VALUES`' and `FIXED`'s names."""
    stiffness, _ = roll_stiffness(p)
    strut, corners, axles = p["front"] == "strut", [], []
    f = strut_points(p) if strut else {"arm": 0.15}
    wheelbase, track, tyres = p["wheelbase"], p["track"], p["tyres"]
    for a, name in enumerate(("front", "rear")):
        r, share = p["damper_per_wheel"][a], (p["front_share"], 1 - p["front_share"])[a]
        wheel, sprung = p["spring_" + name], share * p["mass"] / 2 - p["unsprung"][a]
        rate, damping = wheel / r**2, 2 * p["damping"] * math.sqrt(wheel * sprung) / r**2
        bar = stiffness[a] / track[a] ** 2 - wheel / 2  # N/m of wheel travel between the sides
        axles.append({"anti_roll_bar": max(bar, 0.0) / r**2, "static_camber_deg": p["camber_" + name],
                      "static_toe_deg": p["toe_rear"] if a else 0.0})
        # The strut lengths are only told apart: 60 mm of bump and 50 of droop at the wheel about the rest pose.
        bump, droop = 0.4 - 0.06 * r, 0.4 + 0.05 * r
        corners += 2 * [{
            "unsprung_mass": p["unsprung"][a], "spring_rate": rate, "bump_damping": 0.7 * damping, "rebound_damping": 1.3 * damping,
            "spring_free_strut_length": 0.4 + sprung * G / r / rate, "bump_stop_length": bump, "droop_stop_length": droop,
            "bump_stop_rate": 250e3, "bump_stop_damping": 2000.0, "tyre_pressure": 200e3}]
    suspension = []
    for i in range(4):
        side, front = (1, -1)[i % 2], i < 2
        sliding = front and strut
        m = lambda q: [float(q[0]), side * float(q[1]), float(q[2])]
        hub = (wheelbase if front else 0.0, track[i // 2] / 2, tyres[i // 2]["radius"])
        c = corners[i]
        s = {"kind": "strut" if sliding else "double_wishbone", "motion_ratio_at_init": 1 / p["damper_per_wheel"][i // 2],
             "platform_height": 0.4 - 0.67 * c["droop_stop_length"] - 0.33 * c["bump_stop_length"],
             "at_init": {"hub": m(hub), "contact": m((*hub[:2], 0.0)), "spin_axis": [0.0, float(side), 0.0],
                         "strut_axis": m(f["axis"]) if sliding else [0.0, 0.0, 1.0], "camber": 0.0, "toe": 0.0}}
        if sliding:
            s |= {"lower_arm_pivot": m(f["pivot"]), "lower_arm_axis": [1.0, 0.0, 0.0], "top_mounts": [m(f["top"])],
                  "top_mount_choice": 0, "rack_end": m(f["inner"]), "rack_axis": [0.0, 1.0, 0.0]}
            s["at_init"] |= {"lower_ball_joint": m(f["ball"]), "strut_slide_axis": m(f["axis"]), "tie_rod_outer": m(f["outer"])}
        suspension.append(s)
    wishbones = lambda a, rc, lean=0.0: {"kind": "double_wishbone", "track": track[a], "hardpoints_origin": [(1 - a) * wheelbase, 0.0, 0.0],
                                         "hardpoints": wishbone_points(track[a] / 2, rc, lean)}
    spec = {
        "version": 5, "name": p["name"], "source": "guess", "mass": p["mass"],
        "inertia": [*p["roll_pitch_inertia"], p["yaw_inertia"]],
        "cg": [p["front_share"] * wheelbase, 0.0, p["cg_height"] + p["mass"] * G / 4 / p["tyre_rate"]],
        "wheelbase": wheelbase, "reference": {"rear_axle_x": 0.0}, "tyre_radius": tyres[0]["radius"], "aero": p["aero"],
        "engine": p["engine"] | {"turbo": False, "torque": {
            "x": {"name": "engine speed", "unit": "rpm"}, "y": {"name": "torque", "unit": "N m"}, "points": p["torque"]}},
        "driveline": p["gears"] | {
            "layout": "rwd", "efficiency": 0.88, "gearbox_kind": "h_pattern", "gear_engagement": "synchro",
            "diffs": {"rear": {"kind": "torque_biasing", "preload_torque": p["preload"], "lock_power": p["lock_power"],
                               "lock_coast": p["lock_coast"]}}},
        "brakes": p["brakes"] | {"wheels": [{}, {}, {}, {}], "max_pressure": [None, None]},
        "steering": {"steering_wheel_lock_rad": p["steering_lock"], "ratio": p["steering_ratio"],
                     "rack_travel_per_turn": 2 * math.pi * f["arm"] / p["steering_ratio"],
                     "road_wheel_lock_rad": p["steering_lock"] / p["steering_ratio"]},
        "corners": corners, "suspension": suspension, "axles": axles,
        "tyres": [t | {"spin_inertia": 1.15, "vertical_stiffness": p["tyre_rate"]} for t in tyres],
        "axle_geometry": [{"kind": "strut", "track": track[0]} if strut else wishbones(0, p["rc_front"]),
                          wishbones(1, p["rc_rear"], p["anti_squat"] * p["cg_height"] / wheelbase)],
    }
    spec["axle_geometry"][1]["hardpoints"]["track_rod"]["inner"][2] += p.get("rear_rod_dz", 0.)
    if bushings:
        # Guess for a sensitivity test. At equal loads, ignoring moments, 0.5 mm/kN and -0.10 deg/kN
        # per wheel give the earlier 0.05 deg/kN axle trial's steer loss. No GT86 bush measurements.
        spec["axle_geometry"][0]["bushings"] = {
            "model": "wheel", "time_constant": 0.02,
            "modes": [{"translation": [0, 1, 0], "rotation": [0, 0, -3.4906585], "stiffness": 2e6}],
        }
    elif p.get("toe_stiffness"):
        # G: the front wheels yield in yaw under the tyre aligning moment. With a one-metre
        # lever the numerical spring rate in N/m equals the torsional rate in N m/rad.
        spec["axle_geometry"][0]["bushings"] = {
            "model": "wheel", "time_constant": 0.02,
            "modes": [{"translation": [0, 0, 0], "rotation": [0, 0, 1], "stiffness": p["toe_stiffness"]}],
        }
    return spec


def values(changes):
    return FIXED | {k: v[0] for k, v in VALUES.items()} | changes


def calibrated(changes):
    """The logged track car. The guesses were chosen on `DEVELOPMENT`'s days; `VALIDATION`'s judge them."""
    return values({
        # S Toyota ZN6 service manual: 149 mm of rack travel in 2.48 turns, overall ratio 13.1.
        "steering_lock": math.pi * 2.48, "rack_per_turn": .149 / 2.48,
        # D from slow turns in earlier sessions, gt86_calibration.py. It holds the tyres' scrub and the steering's geometry.
        "steering_ratio": 15.1,
        # D gt86_calibration.py from the Fuji pots, 33 and 63 N of lift, under the wheel rates and drag height assumed above.
        "aero": FIXED["aero"] | {"downforce": {"front": -35., "rear": -65., "reference_speed": 27.78}},
        "engine": FIXED["engine"] | {
            "inlet_area": math.pi * .0325**2,  # S nominal 65 mm, gt86_pressure.py
            # M: at full pedal it pulls to 7500-7750 rpm and its log of 2025-11-01 reads 8088 once. Ours cuts over the 200 rpm under
            # its limit, so 7450 took the top of fourth and fifth away.
            "rev_limit_rpm": 8100.,
            # D: the standard FA20 flywheel alone is 0.124 (Cusco's 1242.6, read as kg cm2), the rest of a road 1.4's crank 0.057
            # (`mrda-2018-engine-inertia-estimation`, table 3).
            "inertia": .19,
            # Keeps the drag of a shut pedal at the fallback's, 43 N m at 6000 rpm: it follows the limit above and the peak below.
            # Coasting on straights the real car slows by a fifth more. 0.5 here would close that, over any road engine's 0.27
            # (`FALLBACK_BRAKE_COEFFICIENT`).
            "brake_coefficient": .29},
        # D 0.94 of the book's in the day's air (`air`), from full pedal on the development days' straights: 0.942 by time, 0.945 by
        # day, the days' sd 0.035; 0.93 on the validation days. Every gear asks for the same. It holds the mass, a guess which cannot
        # be told from it, and what of EPA's road load `aero` leaves out. The mean of a year: what is left follows the heat, 0.27 % more
        # of ours over the real pull per degree, 4 % less at 8 C and 5 % more at 34 C. Past 7450 rpm G.
        # The library's `hunt-2027-01/gt86-pull`, final.py.
        "torque": [[n, .94 * t] for n, t in (*TORQUE, (8000, 160))],
        # D from the four wheels' slips, our tyre's force at them and the braking they have to add up to, on `DEVELOPMENT`'s days. The
        # share is not known closer than .56 to .66: .61 (.59 to .62, a day left out at a time) where the rear wheels' zero is read off our
        # own tyre, .57 where it is fitted to each session, .64 to .66 by the pistons' sizes as owners give them. The speed alone asks for
        # 7500 N m at 100 bar, 6500 to 8400 by the day, and the speed hold trims the pedal to it: 8400 leaves it room on every day.
        "brakes": FIXED["brakes"] | {"total_torque": 8400.0, "front_share": 0.583},
        # D, the same, chosen on the wheels' forces alone. The real rear takes little over 3 kN however hard the pedal (at 0.9 g along
        # the front has .72 of it), and in a turn less slip still, so that its inner wheel does next to nothing and the front's outer one
        # most: 1.3 to 2.9 kN m against the turn at over 45 bar and 0.55 g. That Toyota's unit does this is in its manuals (electronic
        # distribution between front and rear, and right and left while cornering); by what rule is G, a slip limit for each wheel that
        # falls with the side g at the rear. A limit on the pressure beside it fits the wheels' forces better still (193 N off for 226).
        # A day left out at a time, the front's is 0.056 to 0.065, the rear's 0.031 to 0.035 less 0.016 to 0.019 for each g.
        # The library's `hunt-2027-01/gt86-brakes`, its round4 folder.
        "brake_unit": {"front_slip": 0.065, "rear_slip": 0.033, "rear_turn": 0.018},
        # G 255/40 R17 at 2 bar, from similar tyres: a narrower 225/45 R17 has 204 kN/m (doi.org/10.3390/electronics10111359,
        # equation 5), and a 255/40 R17 on a rig 216-293 (`kktse-2021-re71r-tire-vertical-stiffness`).
        "tyre_rate": 230e3,
        # D gt86_calibration.py from the Fuji log: the front axle leans on its tyres by 0.80 deg/g and the rear by 0.50, which is
        # this share of the load transfer with the same tyre at both ends. Known to 0.57-0.66: one day, the roll gyro's scale and the
        # rear pots' motion ratio (5 % of it is 0.03) deciding. So the 0.64 of the tyre rate and the pots' roll alone is not ruled out.
        "front_transfer": .61,
        "cg_height": .43, "yaw_inertia": 2300.,  # G lowered track car, within the regression uncertainty
        # D from 11 mm/g of dive at the Fuji pots, the front having no anti-dive: -3.5 % in the maker's CAD as read by FDF Raceshop,
        # fdfraceshop.com/blogs/news/brz-gr86-track-and-drift-suspension-guide.
        "spring_front": 97e3,
        # S 0.57 at the GR86's stock height, 0.31 lowered 25 mm, the same reading of the maker's CAD; this car's height is not known.
        # The Fuji pots take the first: over means of 1 s, off the brakes, the real rear squats by 9.5 mm for each g of pull, ours by 19
        # without, 14 with 0.31 and 10 with 0.57. One day. The pitch gyro does not decide: from the pedal on, the real nose comes up
        # as far as ours with 0 to 0.31.
        "anti_squat": 0.57,
        # G, the end of its range, which the pitch and roll gyros on `DEVELOPMENT`'s days lean to: on every one of them ours follows both
        # nearer than at 0.6. Between 0.3 and 4 Hz ours rolls 1.5 times as fast as the roll gyro reads at 0.6, 1.2 times at 0.9, and 1.3
        # and 1.1 times if that gyro reads 0.875 as the yaw gyro does. A car of ours with 0.9, read the same way, is found at 0.9 to 1.2
        # and some 40 ms late in roll, so neither the wish for more damping nor most of ours' 50 to 70 ms lag says anything of the car.
        "damping": 0.9,
        # G effective torsional stiffness at each front hub. A separate input loss replaces it. It brings the gentle and medium
        # turns' error down from a rigid front's 27.1 and 11.1 % to 15.0 and 9.2 % and stands for no single rubber's rate.
        "toe_stiffness": 0. if changes.get("compliance") else 30e3,
    } | changes)


def fuji_channels(path, *channels):
    """The unscored Fuji session, with lap boundaries in seconds and channels at 20 Hz."""
    with path.open(newline="") as stream:
        rows = csv.reader(stream)
        marks = next(row for row in rows if row and row[0] == "Beacon Markers")
        header = next(row for row in rows if row and row[0] == "Time" and "PPS" in row)
        next(rows)  # units
        indices = [header.index(c) for c in channels]
        return np.array(marks[1:], float), np.array([[float(row[i]) for i in indices] for row in rows if row]).T


def mean_over(x, n):
    """The mean over the `n` samples about each."""
    return np.convolve(x, np.ones(n) / n, "same")


def spans(mask):
    """Where `mask` holds, a row of start and end for each stretch."""
    return np.flatnonzero(np.diff(np.r_[False, mask, False])).reshape(-1, 2)


def full_laps(logs):
    """Each session's full laps, (start, end) in s."""
    import duckdb

    laps = {}
    for s, a, b in duckdb.connect().execute(
            "select session_id, start_ms, end_ms from read_parquet(?) where lap_type = 'full'",
            [str(logs / "data/telemetry/laps.parquet")]).fetchall():
        laps.setdefault(s, []).append((a / 1000, b / 1000))
    return laps


def sessions(logs, first, last, grip, *, extra=()):
    """The logs to score: dry (`grip`: the least 99th percentile of lateral g), on one engine and before the crash of
    2026-04-06, and not the day the damper pots gave the car's roll."""
    import duckdb

    notes = duckdb.connect().execute(
        "select session_id, tire_compound_fl, track_condition from read_parquet(?)",
        [str(logs / "data/tire_dataset/notes_matches.parquet")]).fetchall()
    tyre, wet = {n[0]: n[1] for n in notes}, {n[0] for n in notes if n[2] in ("wet", "damp", "snow")}
    files = [f for f in sorted(logs.glob("data/tire_dataset/timeseries/*/*_Inferno-86_*.parquet"))
             if first <= f.stem[:10] <= last and f.stem not in wet and f.stem[:10] != "2025-11-01"]
    with ThreadPoolExecutor(8) as pool:
        read = pool.map(lambda f: load(f, tyre.get(f.stem) or "?", extra), files)
    return [s | {"air": air(logs, s["id"])} for s in read if s and np.percentile(np.abs(s["lat"][s["v"] > 12]), 99) > grip]


def weather(logs, session, *fields):
    """The circuit's weather in the hour nearest the session's start, None for a circuit without."""
    import duckdb

    start = datetime.strptime(session[:17], "%Y-%m-%d_%H%M%S") - timedelta(hours=9)  # the id's clock is Japan's
    track = next((t for t in ("fuji", "sodegaura", "tsukuba_2000", "motegi") if t[:7] in session), None)
    if track is None:
        return None
    hour = (start + timedelta(minutes=30)).strftime("%Y-%m-%dT%H:00")
    file = logs / f"data/tire_dataset/weather_hourly/{track}/{start.year}.parquet"
    return duckdb.connect().execute(
        f"select {', '.join(fields)} from read_parquet(?) where ts_utc = ?", [str(file), hour]).fetchone()


def air(logs, session):
    """The air our engine breathes, as the replay takes it: its temperature (°C), and the height (m) where the standard pressure is
    the dry air's of the day, water vapour burning nothing. The circuits lie up to 600 m high and the days reach 36 °C: our engine
    gets 0.89 to 1.00 of what it gets at the sea and 20 °C. What a car at the sea pulled too much at full pedal follows it over the 14
    scored days, 1.2 (sd 0.24) for each 1 (r 0.83). On 2025-11-01 the car's barometer agrees within 5 hPa; its outside thermometer
    reads 11 K less. At the sea where the circuit has no weather."""
    hour = weather(logs, session, "temperature_2m", "relative_humidity_2m", "surface_pressure")
    if hour is None:
        return {}
    celsius, humidity, hpa = hour
    dry = hpa - humidity / 100 * 6.112 * math.exp(17.62 * celsius / (243.12 + celsius))  # Magnus
    return {"outside": celsius, "altitude": (1 - (dry / 1013.25) ** (1 / 5.25588)) / 2.25577e-5}  # ISO 2533, as the crate's `Air`


def load(path, tyre, extra=()):
    """A log on one 50 Hz clock: SI, to the right."""
    import duckdb

    db = duckdb.connect()

    def channel(name, smooth=0.0):
        a = db.execute(f"select t_session_s as t, {name} as x from read_parquet(?) where {name} is not null and "
                       "t_session_s is not null order by 1", [str(path)]).fetchnumpy()
        a = np.c_[a["t"], a["x"]].astype(float)
        if len(a) < 500:
            return None
        a = a[np.unique(a[:, 0], return_index=True)[1]]
        n = max(1, round(smooth / np.median(np.diff(a[:, 0]))))
        return a[:, 0], mean_over(a[:, 1], n)

    raw = {k: channel(k, w) for k, w in (("speed_ms", 0), ("steer_deg", 0), ("throttle_pct", 0), ("brake_bar", 0),
                                         ("gear", 0), ("lat_g", 0.1), ("yaw_rate_dps", 0.1), ("gps_yaw_rate_dps", 0))}
    raw.update({name: channel(name) for name in ("gps_lat", "gps_lon", *extra)})
    if any(v is None for v in raw.values()):
        return None
    t = np.arange(raw["speed_ms"][0][0], raw["speed_ms"][0][-1], 0.02)
    on = {k: np.interp(t, *v) for k, v in raw.items()}
    gear = raw["gear"][1][np.clip(np.searchsorted(raw["gear"][0], t, "right") - 1, 0, None)]
    s = {"id": path.stem, "tyre": tyre, "t": t, "v": on["speed_ms"], "lat": on["lat_g"], "gear": gear,
         "throttle": np.clip(on["throttle_pct"] / 100, 0, 1), "brake": np.clip(on["brake_bar"] / 100, 0, 1),
         "gps_yaw_rate_dps": on["gps_yaw_rate_dps"]}
    s.update({name: on[name] for name in extra})
    s["ground"] = on_the_ground(path.stem.split("_")[3], on["speed_ms"], on["gps_lat"], on["gps_lon"])
    s["gyro"] = np.radians(on["yaw_rate_dps"])
    straight = (s["v"] > 12) & (np.abs(s["lat"]) < 0.05)
    s["steer"] = np.radians(on["steer_deg"] - np.median(on["steer_deg"][straight])) if straight.sum() > 200 else None
    return s if s["steer"] is not None else None


def on_the_ground(track, v, lat, lon):
    """The circuit under each GPS fix of a log, as the replay takes it (`FLAT`'s three): the survey's side slope and grade turned to
    the path, and the weight with what crests, dips and a banked turn add at the speed. Off the circuit it is flat.

    On 24 cross-sections Tsukuba's operator prints (tsukuba-circuit.jp/guide/img/course-spec_2000.pdf) up to 9.7 %, the survey's side
    slope is within 0.5 points in the middle and 2.5 at most. The logs' accelerometers, which it does not know, read 1.02 (Sodegaura),
    1.09 (Fuji), 1.05 (Motegi) and 1.18 times it in the turns (Tsukuba, whose 5 m grid blunts the hairpins)."""
    from scipy.spatial import cKDTree

    ground = np.tile(FLAT, (len(v), 1))
    if track not in LAYOUTS:
        return ground
    path = SURVEY / f"{LAYOUTS[track]}.npz"
    if not path.exists():
        raise SystemExit(f"no survey of the road, {path}: scripts/gt86-logs.sh fetches it with the logs")
    with np.load(path, allow_pickle=False) as z:
        (curvature, grade, sag, side, _, _, _, twist), gps, ds = z["surface"].T, z["gps"], float(z["ds"])
    metres = 111_320 * np.array([1, np.cos(np.radians(gps[0, 0, 0]))])
    line, fix = (gps[:, :2, 0] - gps[0, :2, 0]) * metres, (np.c_[lat, lon] - gps[0, :2, 0]) * metres
    unit = lambda x: x / np.maximum(np.hypot(*x.T), 1e-9)[:, None]
    ahead = unit(np.roll(line, -1, 0) - np.roll(line, 1, 0))
    way = unit(np.c_[[mean_over(x, 11) for x in np.gradient(fix, axis=0).T]].T)
    i = cKDTree(np.c_[line, 30 * ahead]).query(np.c_[fix, 30 * way])[1]  # a radian of heading counts as 30 m: a hairpin's two legs
    for _ in range(5):  # along the line until the fix is square to it
        i = (i + np.rint(np.clip(((fix - line[i]) * ahead[i]).sum(1) / ds, -5, 5)).astype(int)) % len(line)
    off = fix - line[i]
    left = ahead[i, 0] * -off[:, 1] + ahead[i, 1] * off[:, 0]  # north and east, so this is m to the left
    # The path's turn to the left of the line.
    across = np.arctan2(ahead[i, 1] * way[:, 0] - ahead[i, 0] * way[:, 1], (ahead[i] * way).sum(1))
    rise = (grade[i] + twist[i] * left) / (1 + curvature[i] * left)
    down, up = side[i] * np.cos(across) - rise * np.sin(across), rise * np.cos(across) + side[i] * np.sin(across)
    on = (np.abs(left) < 15) & (np.abs((off * ahead[i]).sum(1)) < 2 * ds) & (np.abs(across) < .6)
    ground[on] = np.c_[down, up, 1 / np.sqrt(1 + down**2 + up**2) + v**2 * (sag[i] + curvature[i] * down) / G][on]
    return ground


def countersteering(s):
    """Where the driver catches a slide: the wheel past 30 deg against a turn of over 5 deg/s."""
    return (s["steer"] * s["yaw"] < 0) & (np.abs(s["steer"]) > math.radians(30)) & (np.abs(s["yaw"]) > math.radians(5))


def turns(s):
    """The turns of the logs' project: steering past 10 deg over 12 m/s, gaps under 1 s joined, 1 s
    or longer; its classes by the 95th percentile of lateral g over the car's 1.2512."""
    joined, catching = [], countersteering(s)
    for a, b in spans((np.abs(s["steer"]) > math.radians(10)) & (s["v"] > 12)):
        if joined and a - joined[-1][1] < 50 and (s["v"][joined[-1][1]:a] > 12).all():
            joined[-1][1] = b
        else:
            joined.append([a, b])
    for a, b in joined:
        if b - a < 50:
            continue
        steer, yaw = np.degrees(s["steer"][a:b]), np.degrees(s["yaw"][a:b])
        demand = np.percentile(np.abs(s["lat"][a:b]), 95) / 1.2512
        if catching[a:b].sum() > 10:
            kind = "slide"
        elif steer.min() < -30 and steer.max() > 30 and (yaw > 5).sum() > 10 and (yaw < -5).sum() > 10:
            kind = "direction change"
        else:
            kind = "gentle" if demand < 0.5 else "medium" if demand < 0.8 else "near limit"
        yield slice(a, b), kind


WHEELS = ("fl", "fr", "rl", "rr")
OUT = ("v", "yaw_rate", "lat_g", "beta", "roll_front", "roll_rear", "stopped")
OUT += tuple(f"{layer}_{wheel}" for wheel in WHEELS for layer in ("skin", "tread", "carcass"))
OUT += tuple(f"kpa_{wheel}" for wheel in WHEELS)
OUT += tuple(f"{x}_{axle}" for x in ("push", "side", "load", "drive") for axle in ("front", "rear")) + ("held",)
OUT += tuple(f"rim_{wheel}" for wheel in WHEELS) + ("hold_force",)


def replay(s, spec, folder, **options):
    log, out = Path(folder) / f"{s['id']}.in", Path(folder) / f"{s['id']}.out"
    real = s.get("hold", np.full((len(s["t"]), 2), np.nan))  # nothing to hold the car on
    ground = s.get("ground", np.tile(FLAT, (len(s["t"]), 1)))
    np.c_[s["t"], s["v"], s["steer"], s["throttle"], s["brake"], s["gear"], real, ground].astype("<f4").tofile(log)
    subprocess.run([REPLAY, spec, log, out, *(f"{k}={x}" for k, x in options.items())], check=True)
    return dict(zip(OUT, np.fromfile(out, "<f4").reshape(len(s["t"]), len(OUT)).T.astype(float), strict=True))


def shifted(x, lag):
    """`x` read `lag` samples later."""
    return np.roll(x, -lag)


def fitted(log, train):
    """What the logs' project calls the simple formula, on our turns: steering = scale x path curvature + extra x
    mu atanh(g / mu), fitted to the training sessions' own steering; its yaw rate for `log`."""
    mu, rows, want = 1.2512, [], []
    for s in train:
        for w, _ in turns(s):
            v, yaw = s["v"][w][::10], s["yaw"][w][::10]
            g = np.clip(v * yaw / G, -1.2, 1.2)
            rows.append(np.c_[yaw / v, mu * np.arctanh(g / mu)])
            want.append(s["steer"][w][::10])
    scale, extra = np.linalg.lstsq(np.concatenate(rows), np.concatenate(want), rcond=None)[0]
    low, high = np.full(len(log["t"]), -mu + 1e-6), np.full(len(log["t"]), mu - 1e-6)
    v = np.maximum(log["v"], 5)
    for _ in range(40):
        mid = (low + high) / 2
        over = scale * mid * G / v**2 + extra * mu * np.arctanh(mid / mu) > log["steer"]
        low, high = np.where(over, low, mid), np.where(over, mid, high)
    return (low + high) / 2 * G / v


KINDS = ("gentle", "medium", "near limit", "direction change", "slide")


def score(logs, predictions):
    """Error over rotation in the turns, 100 sqrt(E / R), by kind; the turns each prediction shares."""
    e, r, n = {}, {}, {}
    for s, p in zip(logs, predictions, strict=True):
        for w, kind in turns(s):
            for k in (kind, "all") + (("all but slides",) if kind != "slide" else ()):
                e[k] = e.get(k, 0) + np.sum((p[w] - s["yaw"][w]) ** 2)
                r[k] = r.get(k, 0) + np.sum(s["yaw"][w] ** 2)
                n[k] = n.get(k, 0) + 1
    return {k: (100 * math.sqrt(e[k] / r[k]), n[k]) for k in (*KINDS, "all but slides", "all") if k in e}


def balance(logs, yaw, lat):
    """Steering past the geometric angle, deg of wheel, at steady lateral g: the understeer in the driver's hands."""
    bins = {}
    for s, y, g in zip(logs, yaw, lat):
        steady = (s["v"] > 15) & (np.abs(np.gradient(s["yaw"], s["t"])) < 0.1) & (np.abs(np.gradient(s["steer"], s["t"])) < 0.5)
        extra = np.degrees(s["steer"] - VALUES["steering_ratio"][0] * FIXED["wheelbase"] * y / np.maximum(s["v"], 5)) * np.sign(g)
        for b in np.arange(0.2, 1.3, 0.2):
            m = steady & (np.abs(np.abs(g) - b) < 0.05)
            bins.setdefault(round(b, 1), []).append(extra[m])
    return {b: (float(np.median(x)), len(x)) for b, v in bins.items() if len(x := np.concatenate(v)) > 200}


def shift_gaps(gear):
    """Only gaps bounded by different forward gears are identifiable changes."""
    for a, b in spans(gear == 0):
        if a and b < len(gear) and gear[a - 1] > 0 and gear[b] > 0 and gear[a - 1] != gear[b]:
            yield a, b


def shift_requests(gear, dt):
    """The gear channel reports a completed shift. Start the model's shift within the intervening neutral gap."""
    request = gear.copy()
    # Rear wheel and engine speeds already agree about half a second before the report (gt86_calibration.py).
    # An H-pattern request takes another 0.325 s to the middle of clutch engagement.
    lead = round(.84 / dt)
    for a, b in shift_gaps(gear):
        request[max(a, b - lead):b] = gear[b]
    return request


# s, the car's pull behind its pedal (the throttle body, the engine, the driveline), beyond what our engine has. Chosen on the
# development days by the pull alone: over 786 openings and 136 lifts with the brake off and in one gear, the box's longitudinal g and
# our car's differ least with 0.14 s at the openings (0.069 g rms over 0.9 s; 0.077 with 0.20 s, 0.077 with 0.08 s) and with 0.12 s at
# the lifts (0.049 g; 0.070 with 0.20 s). The real pull is a ramp from 0.13 to 0.36 s, ours a sharper one from 0.18 s.
# The brakes' pressure is measured and has none.
PULL_LAG = .14


def track_drive(logs, params, *, bushings=False, **options):
    """Match shift requests and the throttle to what the car did with them, and tighten the speed hold. The steering samples stay
    untouched."""
    inputs = [s | {"gear": shift_requests(s["gear"], s["t"][1] - s["t"][0]),
                   "throttle": np.interp(s["t"] - PULL_LAG, s["t"], s["throttle"])} for s in logs]
    return drive(inputs, params, bushings=bushings, kp=.8, ki=.25, **options)


def run(logs, changes, **options):
    return track_drive(logs, calibrated(changes), **options)


def drive(logs, p, *, bushings=False, **options):
    given = math.radians(p["compliance"] * p["steering_ratio"]) / 1000
    with tempfile.TemporaryDirectory() as folder:
        spec = Path(folder) / "car.json"
        spec.write_text(json.dumps(car(p, bushings=bushings)))
        with ThreadPoolExecutor(os.cpu_count()) as pool:
            return list(pool.map(lambda s: replay(
                s, spec, folder, grip=p["grip"], compliance=given, **p.get("brake_unit", {}), **options, **s.get("air", {}),
                **s.get("conditions", {})), logs))


# s, the GPS's course behind the gyro, known to 0.01-0.02 s: 0.01 s moves the real surplus at 3-5 deg by 0.03 at either axle, the
# other rows by 0.02 at most.
COURSE_LAG = .08
ANTENNA = 2.15  # m ahead of the rear axle, fitted


def on_real_motion(s):
    """The log with the motion to hold the car on: the real yaw rate, and the sideslip at the rear axle. That is the GPS's
    course less the gyro's heading, less what the turning adds at the antenna. Both straights a corner lies between set it
    to zero; it is unknown (NaN) where they are 25 s apart, the GPS lost its course, or the two disagree by 6 % of the turn.
    The id is its own: a session's free and held drive share a folder. On the Revs cars, whose sideslip was measured
    (revs_replay.py), this reading is within 0.5 and 0.7 deg 90 % of the time, up to 7 deg."""
    t, yaw, v, course = s["t"], s["yaw"], s["v"], s["gps_yaw_rate_dps"]
    lost = np.abs(course) >= 75  # a lost fix reads up to thousands
    course = np.radians(np.interp(t + COURSE_LAG, t[~lost], course[~lost]))
    lost = np.interp(t + COURSE_LAG, t, lost) > 0
    straight = (v > 12) & (np.abs(mean_over(course, 15)) < .02) & (np.abs(mean_over(yaw, 15)) < .02) & ~lost
    slip, middles = np.full(len(t), np.nan), spans(mean_over(straight, 15) > .95).sum(1) // 2
    for a, b in zip(middles, middles[1:]):
        if not 40 <= b - a <= 1250 or lost[a:b].any() or v[a:b].min() < 10:
            continue
        way, heading = np.cumsum(course[a:b]) * .02, np.cumsum(yaw[a:b]) * .02
        # What is left at the second straight grows with the turn (the gyro's scale), or with time where there was none.
        turned = abs(way[-1]) > .5
        part, most = (heading / heading[-1], .06 * abs(heading[-1])) if turned else (np.linspace(0, 1, b - a), .02)
        left = way[-1] - heading[-1]
        if abs(left) <= most:
            slip[a:b] = way - heading - left * part
    slip = mean_over(slip - np.arctan(ANTENNA * yaw / np.maximum(v, 5)), 7)
    hold = np.c_[mean_over(yaw, 5), slip]
    hold[np.isnan(slip)] = np.nan
    return s | {"id": s["id"] + "-held", "hold": hold}


STRETCH = 50  # samples: our car is held for 1 s and then let go for 1 s


def let_go(logs):
    """The logs with our car held on the real yaw rate alone for a `STRETCH` and let go for the next, over and over; then the logs once
    more, let go where the first hold, so that the two together score every moment once. Held so, the car takes the sideslip its own
    tyres need to go round, and a right car has nothing to settle when it is let go. Put on the real sideslip too it would start half
    a degree off, the reading's error, which weighs more than the faults looked for."""
    def phase(s, first):
        held = (np.arange(len(s["t"])) // STRETCH + first) % 2 == 0
        yaw = np.where(held, mean_over(s["yaw"], 5), np.nan)
        return s | {"id": f"{s['id']}-let-go-{first}", "hold": np.c_[yaw, np.full(len(yaw), np.nan)]}
    return [phase(s, first) for first in (0, 1) for s in logs]


SLIPS = ((3, 5), (5, 7), (7, 9))  # deg
SIDEWAYS = ((.3, .5), (.5, .7), (.7, .9), (.9, 1.3))  # g
CORNERING = (1.0, 1.2)  # g


def axle_forces(logs, out):
    """The held car's side force over load at each axle, (ours, the real car's, how many corners or slides it rests on). The
    real one is ours with the holding force, the car's motion and the road under it being the real ones.

    Steady and coasting: the brakes off, both axles' drive under 0.12 of their load, the slip changing by less than 3 deg/s, for
    0.1 s of the corner or more. A figure is the median over the corners of each one's own median, so a long corner counts once.
    One axle against the other, and the level of both: the rows at the same side acceleration, both axles in the same moments. Not by
    the rows at a slip angle: the rear comes to 5-7 deg mostly where the road gives less, and the slip itself is known to 0.7 deg at best.
    Artificial logs of our own car with 0.9 of its side grip at both axles and a driver who corrects it (two of 17 h, their road's
    unevenness a guess) read our rear 0.07 too strong against our front there, and 0.01 too weak at the same side acceleration (0.04
    on a road twice as uneven), where 5 % less grip of the rear alone reads 0.02. Their side force seems to level off past 7 deg
    as the real one's does, though their tyre's curve is ours and rises on.
    Gained on the brakes: with over 30 bar less without any, at the same side acceleration, the throttle shut. Side acceleration
    is measured; picking braked samples by slip angle instead picks the errors of that reading where ours comes out too strong.
    In the slides every sample within 0.25 s of countersteering counts, the rest of those turns being ordinary driving, and the
    error is against the real force as the yaw error's is. The push also makes up for brakes that turn our car otherwise than the real
    one's: put right with the real wheels' forces, the real rear gains 0.02 to 0.05 less on the brakes than it reads without the test
    car's `brake_unit`, and up to 0.02 more than it reads with it."""
    p, corners = calibrated({}), {(axle, band): [] for axle in ("front", "rear") for band in SLIPS}
    slides = {"front": [], "rear": []}
    pedal = {(axle, band): ([], []) for axle in slides for band in SIDEWAYS}  # off the brakes, on them
    alike = {"front": [], "rear": []}  # at the same side acceleration, in the same moments
    for s, o in zip(logs, out, strict=True):
        yaw, slip = s["hold"].T
        turn = np.sign(mean_over(s["lat"], 25))
        steer = s["steer"] / p["steering_ratio"] - p["wheelbase"] * yaw / np.maximum(s["v"], 5)
        at_axle = {axle: [mean_over(o[f"{x}_{axle}"], 5) for x in ("push", "side", "load", "drive")] for axle in slides}
        known = (o["held"] > .6) & (o["stopped"] == 0) & (s["v"] > 13)
        steady = (np.abs(np.gradient(yaw, .02)) < .6) & (s["brake"] < .02)
        for _, _, load, drive in at_axle.values():
            steady &= np.abs(drive) < .12 * load
        catching = mean_over(countersteering(s), 25) > 0
        sideways, lifted = np.abs(mean_over(s["lat"], 9)), known & ~catching & (s["throttle"] < .2)
        angles = {"front": np.degrees(steer - slip) * turn, "rear": -np.degrees(slip) * turn}
        tyres = {axle: known & (np.abs(push) < load) for axle, (push, _, load, _) in at_axle.items()}  # a larger push is a jump in the log
        calm = {axle: tyres[axle] & steady & (np.abs(np.gradient(angle, .02)) < 3) for axle, angle in angles.items()}
        cornering = calm["front"] & calm["rear"] & (sideways >= CORNERING[0]) & (sideways < CORNERING[1])
        for axle, angle in angles.items():
            push, ours, load, _ = at_axle[axle]
            tyre, real = tyres[axle], ours + push
            force = np.array([ours, real]) * turn
            for a, b in spans(np.abs(mean_over(s["lat"], 5)) > .3):
                coasting = a + np.flatnonzero(calm[axle][a:b])
                for low, high in SLIPS:
                    at = coasting[(angle[coasting] >= low) & (angle[coasting] < high)]
                    if len(at) >= 5:
                        corners[axle, (low, high)].append(np.median(force[:, at] / load[at], axis=1))
                at = a + np.flatnonzero(cornering[a:b])
                if len(at) >= 5:
                    alike[axle].append(np.median(force[:, at] / load[at], axis=1))
                for low, high in SIDEWAYS:
                    off = (tyre & lifted & (sideways >= low) & (sideways < high))[a:b]
                    for found, brake in zip(pedal[axle, (low, high)], (s["brake"] < .01, s["brake"] > .3)):
                        at = a + np.flatnonzero(off & brake[a:b])
                        if len(at) >= 5:
                            found.append(np.median(force[:, at] / load[at], axis=1))
            for w, kind in turns(s):
                at = w.start + np.flatnonzero((tyre & catching)[w])
                if kind == "slide" and len(at):
                    slides[axle].append((*force[:, at].sum(1), load[at].sum(), np.sum((real - ours)[at] ** 2), np.sum(real[at] ** 2)))
    rows = {f"side force over load, {axle}, {low}-{high} deg": (*np.median(x, axis=0).round(3), len(x))
            for (axle, (low, high)), x in corners.items() if x}
    rows |= {f"side force over load, {axle}, {CORNERING[0]}-{CORNERING[1]} g": (*np.median(x, axis=0).round(3), len(x))
             for axle, x in alike.items() if x}
    for axle in slides:
        bands = [(np.median(on, axis=0) - np.median(off, axis=0), len(on)) for off, on in (pedal[axle, b] for b in SIDEWAYS) if off and on]
        if bands:
            gained, count = zip(*bands)
            rows[f"side force over load gained on the brakes, {axle}"] = (*np.average(gained, axis=0, weights=count).round(3), sum(count))
    for axle, x in slides.items():
        if not x:
            continue
        ours, real, load, error, total = np.sum(x, axis=0)
        rows[f"side force over load, {axle}, slides"] = (round(ours / load, 3), round(real / load, 3), len(x))
        rows[f"side force error, {axle}, slides, %"] = (round(100 * math.sqrt(error / total), 2), "", len(x))
    return rows


def on_the_pedal(logs):
    """The logs with our car kept on the real yaw rate and, in a drive with `hold="force"`, on the logged pedals: the pull alone."""
    return [s | {"id": s["id"] + "-pedal", "hold": np.c_[mean_over(s["yaw"], 5), np.full(len(s["t"]), np.nan)]} for s in logs]


def pull(logs, out, mass):
    """How much harder our car pulls than the real one at full pedal on straights, g over its weight by gear (`out`, the drives of
    `on_the_pedal(logs)`): what the force that holds the log's speed takes off. From 0.7 s after the gear or the pedal changed to 0.5 s
    before it does again. The other drives trim the pedal to the speed, which hides a wrong engine from every other score."""
    by = {}
    for s, o in zip(logs, out, strict=True):
        late = np.interp(s["t"] - PULL_LAG, s["t"], s["throttle"])
        full = (np.minimum(late, s["throttle"]) > .95) & (s["brake"] < .005) & (np.abs(s["lat"]) < .15) & (o["stopped"] == 0)
        for gear in (3, 4, 5):
            for a, b in spans(full & (s["gear"] == gear)):
                by.setdefault(gear, []).append(-o["hold_force"][a + 35:b - 25] / (mass * G))
    return {gear: float(np.mean(np.concatenate(x))) for gear, x in sorted(by.items())}


PEDALS = ("braking", "coasting", "part pedal", "full pedal")


def driving(s):
    """The samples of the turns by kind of turn, by pedal, and before and after the driver first catches the car in one. Only the log
    decides, so every car is scored on the same ones."""
    parts = {name: np.zeros(len(s["t"]), bool) for name in (*KINDS, "before the catch", "after the catch", "all")}
    catching = countersteering(s)
    for w, kind in turns(s):
        parts[kind][w] = parts["all"][w] = True
        if catching[w].any():
            first = w.start + np.argmax(catching[w])
            parts["before the catch"][w.start:first] = parts["after the catch"][first:w.stop] = True
    brake, coast, full = s["brake"] >= .03, s["throttle"] < .05, s["throttle"] >= .8
    pedals = brake, ~brake & coast, ~(brake | coast | full), ~brake & full
    return parts | {name: parts["all"] & pedal for name, pedal in zip(PEDALS, pedals)}


def let_go_score(logs, out):
    """What our car's yaw rate is off within the second after it is let go (`out`, the drives of `let_go(logs)`), in % of the real one,
    by `driving`'s parts: (the error's mean size, how much of it turns the car in too far). Sizes and not squares, which a few slides
    would settle. Nothing is scored where the log went under 12 m/s in the second before."""
    sums = {}
    for s, first, second in zip(logs, out[:len(logs)], out[len(logs):], strict=True):
        stretch = np.arange(len(s["t"])) // STRETCH
        ours = np.where(stretch % 2 == 1, first["yaw_rate"], second["yaw_rate"])
        slow = np.bincount(stretch, s["v"] <= 12) > 0
        held = ~np.r_[True, slow][stretch]
        for name, part in driving(s).items():
            real = s["yaw"][part & held]
            off = ours[part & held] - real
            sums[name] = sums.get(name, 0) + np.array([np.abs(off).sum(), (off * np.sign(real)).sum(), np.abs(real).sum()])
    return {name: (100 * size / total, 100 * lean / total) for name, (size, lean, total) in sums.items() if total}


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("--logs", type=Path, default=LOGS)
    a.add_argument("--set", action="append", default=[], metavar="NAME=VALUE", help="one of VALUES")
    a.add_argument("--first", default="2025-06-01")
    a.add_argument("--last", default="2026-04-05")
    a.add_argument("--least-grip", type=float, default=1.2)
    a.add_argument("--every", type=int, default=1, help="every nth session")
    a.add_argument("--sweep", action="store_true")
    a.add_argument("--compare", action="store_true", help="compare the calibrated car with the original front bushing trial")
    a.add_argument("--bushing-trial", action="store_true", help="compare rigid and compliant front mounts on the same turns")
    a.add_argument("--check", action="store_true", help="fail when the held-out days' yaw rate or the held car's side force is further off than kept")
    a.add_argument("--write", action="store_true", help="with --check: keep the new scores")
    a.add_argument("--spec", action="store_true", help="print the car and stop")
    o = a.parse_args()
    changes = {k: float(v) for k, v in (x.split("=") for x in o.set)}
    if o.bushing_trial and (o.sweep or changes.get("compliance") or "toe_stiffness" in changes):
        a.error("--bushing-trial requires zero replay steering loss and a fixed set of car parameters")
    if o.compare and (o.bushing_trial or o.sweep or o.spec or changes):
        a.error("--compare uses fixed reference and calibrated configurations")
    if o.spec:
        params = values(changes) if o.bushing_trial else calibrated(changes)
        return print(json.dumps(car(params, bushings=o.bushing_trial), indent=1))
    logs = sessions(o.logs, o.first, o.last, o.least_grip)[:: o.every]
    calibrate_gyro(logs)
    if o.check:
        return check(logs, o.write)
    if o.compare:
        return compare(logs)
    if o.bushing_trial:
        return bushing_trial(logs, changes)
    report(logs, changes)
    if o.sweep:
        sweep(logs, changes)


def gyro_line(s):
    """The gyro against the GPS's course rate: (its scale, what it reads (rad/s) going straight for the scale given)."""
    from scipy.signal import butter, sosfiltfilt

    low, t, course = butter(2, .5, fs=50, output="sos"), s["t"], s["gps_yaw_rate_dps"]
    lost = np.abs(course) >= 75  # a lost fix reads up to thousands
    there = (mean_over((np.interp(t + COURSE_LAG, t, lost) > 0).astype(float), 201) == 0) & (s["v"] > 12)
    course = sosfiltfilt(low, np.radians(np.interp(t + COURSE_LAG, t[~lost], course[~lost])))
    gyro, straight = sosfiltfilt(low, s["gyro"]), there & (np.abs(course) < math.radians(1))
    return np.polyfit(course[there], gyro[there], 1)[0], lambda scale: np.median((gyro - scale * course)[straight])


def calibrate_gyro(logs):
    """One scale for the sessions, which share a mounting: 0.875, sd 0.002 over the 41 scored. The zero is each session's own,
    -0.17 to +0.17 deg/s. Over a lap of 130 s that is up to 6 % of its 360 deg, so laps alone would mix it with the scale."""
    lines = [gyro_line(s) for s in logs]
    scale = np.median([x for x, _ in lines])
    zeros = [zero(scale) for _, zero in lines]
    for s, zero in zip(logs, zeros, strict=True):
        s["yaw"] = (s["gyro"] - zero) / scale
    print(f"{len(logs)} sessions, {len({s['id'][:10] for s in logs})} days; gyro scale {scale:.4f}, sd "
          f"{np.std([x for x, _ in lines]):.4f}, zero {np.degrees(min(zeros)):+.2f} to {np.degrees(max(zeros)):+.2f} deg/s")


def sweep(logs, changes):
    for name, (_, low, high) in VALUES.items():
        if name == "toe_stiffness" and changes.get("compliance"):
            continue
        for x in (low, high):
            e = score(logs, [p["yaw_rate"] for p in run(logs, changes | {name: x})])
            print(f"{name:16s} {x:>9g}  medium {e['medium'][0]:6.2f}  near limit {e['near limit'][0]:6.2f}  all but slides {e['all but slides'][0]:6.2f}")


def stops(out):
    return tuple(sum(int(np.sum(p["stopped"] == k)) for p in out) for k in (2, 3))


# Alternating whole days in the original 14-day set. Filtering sessions must never move a day between sets.
DEVELOPMENT = {"2025-06-09", "2025-07-24", "2025-08-08", "2025-08-16", "2025-10-05", "2025-11-18", "2026-01-11"}
VALIDATION = {"2025-07-07", "2025-07-26", "2025-08-09", "2025-10-04", "2025-10-13", "2026-01-05", "2026-01-12"}


def by_day(logs, yaw):
    days = {}
    for s, y in zip(logs, yaw, strict=True):
        days.setdefault(s["id"][:10], []).append((s, y))
    return [score(*zip(*day)) for day in days.values()]


def phases(logs, yaw):
    """Match phases by recorded samples only, including failures at those times in every prediction."""
    errors = {}
    for s, prediction in zip(logs, yaw, strict=True):
        regular = np.zeros(len(prediction), bool)
        for w, kind in turns(s):
            if kind != "slide":
                regular[w] = True
        fast = abs(np.gradient(s["steer"], s["t"])) >= math.pi / 2
        for label, mask in (("braking ≥5 bar", s["brake"] >= .05),
                            ("pedal ≥50%", (s["brake"] < .05) & (s["throttle"] >= .5)),
                            ("steer ≥90°/s", fast), ("lateral ≥0.95g", abs(s["lat"]) >= .95)):
            m = regular & mask
            actual = s["yaw"][m]
            err, total = errors.get(label, (0., 0.))
            errors[label] = err + np.sum((prediction[m] - actual)**2), total + np.sum(actual**2)
    return {name: 100 * math.sqrt(e / r) for name, (e, r) in errors.items() if r}


def prediction(output, *, thermal=False):
    """Copy only the scored channels so the full histories can be released between runs."""
    keep = {"v", "yaw_rate", "stopped"}
    if thermal:
        keep.update(k for k in OUT if k.startswith(("skin_", "kpa_")))
    return [{k: r[k].copy() for k in keep} for r in output]


def compare(logs):
    """Use exactly the same scored samples for all runs. Isolate input timing and speed control from the car change."""
    results = [prediction(drive(logs, values({}), bushings=True)),
               prediction(track_drive(logs, values({}), bushings=True)),
               prediction(run(logs, {}))]
    compare_results(logs, ["trial", "+inputs", "+car"], results)


def compare_results(logs, names, results):
    """Report each alternative on matching corners, including spins and departures from target speed."""
    for label, days in [("Development", DEVELOPMENT), ("Validation", VALIDATION), ("All", None)]:
        indices = [i for i, s in enumerate(logs) if days is None or s["id"][:10] in days]
        if not indices:
            continue
        selected = [logs[i] for i in indices]
        scores, daily, speeds, losses, samples = [], [], [], [], []
        for result in results:
            chosen = [result[i] for i in indices]
            yaw = [r["yaw_rate"] for r in chosen]
            scores.append(score(selected, yaw))
            daily.append(by_day(selected, yaw))
            samples.append(phases(selected, yaw))
            losses.append(stops(chosen))
            dv = [r["v"][w] - s["v"][w] for s, r in zip(selected, chosen) for w, _ in turns(s)]
            if dv:
                speeds.append(np.sqrt(np.mean(np.concatenate(dv)**2)))
        if not scores[0]:
            continue
        print(f"{label}   {len(indices)} sessions   {len(daily[0])} days")
        columns = " ".join(f"{name:>8s}" for name in names)
        print(f"{'yaw error, %':18s} {'turns':>6s} {columns}")
        for kind, (_, n) in scores[0].items():
            row = " ".join(f"{e[kind][0]:8.2f}" for e in scores)
            print(f"{kind:18s} {n:6d} {row}")
        print(f"Days improved vs {names[0]}")
        for kind in scores[0]:
            reference = [d[kind][0] for d in daily[0] if kind in d]
            wins = []
            for run in daily:
                trial = [d[kind][0] for d in run if kind in d]
                n = sum(b < a for a, b in zip(reference, trial, strict=True))
                wins.append(f"{n}/{len(reference)}")
            print(f"{kind:25s} " + " ".join(f"{w:>8s}" for w in wins))
        print("Non-slide samples")
        for kind in samples[0]:
            print(f"{kind:25s} " + " ".join(f"{e[kind]:8.2f}" for e in samples))
        print("Speed RMS error (m/s)   " + "  ".join(f"{x:.3f}" for x in speeds))
        print("Spins / speed losses    " + "  ".join(f"{a}/{b}" for a, b in losses))


def check(logs, write):
    """Hold the calibrated car to the scores kept with the code: driving freely and let go from the real yaw rate on the held-out
    days, and held on the real motion on all days. The held-out days have only 95 of the 200 corners behind the rear at 5-7 deg and 16
    of the 30 slides whose sideslip is known, and bins and axles compare only over the same days."""
    held = [on_real_motion(s) for s in logs]
    logs = [s for s in logs if s["id"][:10] in VALIDATION]
    n, out = len(logs), run(logs + let_go(logs) + held, {})
    free, after, out = out[:n], let_go_score(logs, out[n:3 * n]), out[3 * n:]
    pulls = pull(logs, run(on_the_pedal(logs), {}, hold="force"), calibrated({})["mass"])
    # Ours, the real car's where there is one, and the corners or slides behind it.
    now = {f"yaw error, {k}, %": (round(e, 2), "", "") for k, (e, _) in score(logs, [p["yaw_rate"] for p in free]).items()}
    now |= {name: (n, "", "") for name, n in zip(("spins", "speed losses"), stops(free))}
    now |= {f"let go, {part}, %": (round(size, 2), "", "") for part, (size, _) in after.items()}
    now |= {f"let go, turned in too far, {part}, %": (round(after[part][1], 2), 0., "") for part in PEDALS}
    now |= {f"pull over the real car's, full pedal, gear {gear}, g": (round(x, 4), 0., "") for gear, x in pulls.items()}
    now |= axle_forces(held, out)
    kept = {name: row for name, *row in list(csv.reader(SCORES.open(newline="")))[1:]} if SCORES.exists() else {}
    off = lambda row: abs(float(row[0]) - float(row[1] or 0))  # how far from the real car
    # What must not get worse, and by how much it may: under every difference between cars that the note draws a conclusion
    # from, and for the held car over what the hold's own quickness moves. A slip bin on fewer than 100 corners is only shown.
    slack = {"yaw error, all but slides, %": .1, "yaw error, all, %": .1, "spins": 0, "speed losses": 0,
             "let go, all, %": .05}
    slack |= {name: .5 if name.endswith("%") else .01 for name, (_, _, corners) in now.items()
              if name.startswith("side force") and ("slides" in name or corners >= 100)}
    slack |= {name: .005 for name in now if name.startswith("pull")}  # g, over the 0.003 its mean over seven days is known to
    worse = []
    for name, row in now.items():
        ours, real, corners = row
        change = off(row) - off(kept[name]) if name in kept else 0
        print(f"{name:40s} {float(kept[name][0]) if name in kept else math.nan:8g} -> {ours:<8g}"
              + (f" real {real:<6g}" if real != "" else " " * 12) + (f" {corners:5d} corners" if corners != "" else " " * 14)
              + ("  nearer" if change < -1e-9 else "  further" if change > 1e-9 else ""))
        if change > slack.get(name, math.inf) + 1e-9:
            worse.append(name)
    if write:
        with SCORES.open("w", newline="") as stream:
            csv.writer(stream, lineterminator="\n").writerows([("score", "ours", "real", "corners"), *((k, *row) for k, row in now.items())])
        print(f"wrote {SCORES.relative_to(ROOT)}")
    elif worse:
        raise SystemExit(f"gt86: FAIL, further from the real car: {'; '.join(worse)}. Find out why; when it is taken on purpose, the "
                         "owner decides, and ./dev gt86 --write keeps the new scores with the change")
    elif {k: [str(x) for x in row] for k, row in now.items()} != kept:
        print("gt86: PASS, but the scores moved: ./dev gt86 --write keeps them with the change that moved them")
    else:
        print("gt86: PASS")


def bushing_trial(logs, changes):
    """Keep the steering input unchanged. The front axle's compliance is the only difference."""
    params = values(changes | {"compliance": 0.0})
    results = []
    for bushings in (False, True):
        out = drive(logs, params, bushings=bushings)
        yaw = [p["yaw_rate"] for p in out]
        # A long session can dominate the pooled error. Compare matched days as well.
        daily = by_day(logs, yaw)
        results.append((score(logs, yaw), balance(logs, yaw, [p["lat_g"] for p in out]), stops(out), daily))
    (rigid, base, stops_a, days_a), (elastic, trial, stops_b, days_b) = results
    if not rigid:
        raise SystemExit("No turns to compare in the selected logs.")
    if rigid == elastic:
        raise SystemExit("Identical yaw errors in both runs. Check that the release replay supports bushings.")
    print(f"{'yaw error, %':18s} {'turns':>6s} {'rigid':>9s} {'bushings':>9s} {'change, pp':>11s}  days improved")
    for kind, (error, count) in rigid.items():
        other = elastic[kind][0]
        better = [b[kind][0] < a[kind][0] for a, b in zip(days_a, days_b) if kind in a]
        print(f"{kind:18s} {count:6d} {error:9.2f} {other:9.2f} {other - error:+11.2f}  {sum(better)}/{len(better)}")
    print(f"spins / speed losses    rigid {stops_a[0]} / {stops_a[1]}    bushings {stops_b[0]} / {stops_b[1]}")
    real = balance(logs, [s["yaw"] for s in logs], [s["lat"] for s in logs])
    print(f"{'extra steer, deg':18s} {'real':>6s} {'rigid':>9s} {'bushings':>9s}")
    for g in real:
        if g in base and g in trial:
            print(f"{g:>4.1f} g             {real[g][0]:6.1f} {base[g][0]:9.1f} {trial[g][0]:9.1f}")


def report(logs, changes):
    out = run(logs, changes)
    yaw = [p["yaw_rate"] for p in out]
    days = {s["id"][:10] for s in logs}
    formula = {d: [s for s in logs if s["id"][:10] != d] for d in days}
    simple = [fitted(s, formula[s["id"][:10]][::3]) for s in logs] if len(days) > 1 else None
    neutral = [s["steer"] * s["v"] / VALUES["steering_ratio"][0] / FIXED["wheelbase"] for s in logs]
    rows = [score(logs, p) if p is not None else {} for p in (yaw, simple, neutral)]
    print(f"{'yaw error, %':18s} {'turns':>6s} {'car':>7s} {'fitted formula':>15s} {'geometry':>9s}")
    for k in rows[0]:
        fit = f"{rows[1][k][0]:.2f}" if simple is not None else "need other days"
        print(f"{k:18s} {rows[0][k][1]:6d} {rows[0][k][0]:7.2f} {fit:>15s} {rows[2][k][0]:9.2f}")
    lags = {lag: score(logs, [shifted(y, lag) for y in yaw])["all but slides"][0] for lag in range(-10, 11, 2)}
    best = min(lags, key=lags.get)
    print(f"best clock: the car {-best * 20} ms ahead of the log, {lags[best]:.2f} %")
    sets = [[s for s in logs if s["id"][:10] in days] for days in (DEVELOPMENT, VALIDATION)]
    after = [let_go_score(chosen, run(let_go(chosen), changes)) for chosen in sets if chosen]
    print("let go from the real yaw rate, error % (turned in too far), development and validation days:")
    for part in after[0]:
        print(f"  {part:18s}" + "".join(f"{a[part][0]:7.2f} ({a[part][1]:+6.2f})" for a in after if part in a))
    spun, off = stops(out)
    print(f"spun {spun} times, fell off the log's speed {off} times")
    ours, real = balance(logs, yaw, [p["lat_g"] for p in out]), balance(logs, [s["yaw"] for s in logs], [s["lat"] for s in logs])
    print("steering past the geometric angle at steady g, deg of wheel: " + "  ".join(
        f"{b} g: {ours[b][0]:.0f} (real {real[b][0]:.0f})" for b in ours if b in real))
    for t in sorted({s["tyre"] for s in logs}):
        i = [i for i, s in enumerate(logs) if s["tyre"] == t]
        r = score([logs[j] for j in i], [yaw[j] for j in i])["all but slides"]
        print(f"  tyre {t}: {r[0]:.2f} % over {r[1]} turns")
    return rows


if __name__ == "__main__":
    main()
