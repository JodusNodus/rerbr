"""Two historic race cars' logs on the physical car, as `gt86_replay.py`: does ours need too little steering, and at which axle?

The cars are Stanford's Revs database's (`--logs`, by default the reference library's `revs-*`): a 1963 Corvette Grand Sport
and a 1965 Ferrari 250 LM, weighed at each wheel, their steering measured at the wheel against the road wheels', their
sideslip logged. Springs, CG height, tyres and suspension points are not published. The replay runs with the catalogue's
`classic-tarmac` tyre.

What it gives:

- The two disagree on steering give: with rigid mounts the 250 LM understeers too little below 0.8 g (front less rear axle
  slip 0.35 deg against 1.28 at 0.8 g), the Corvette slightly too much (0.77 against 0.54). So the physics has no general one.
- Front side force over load at 4, 6 and 8 deg: the Corvette 0.96, 1.07 and 1.14, ours 0.94, 1.05 and 1.07; the 250 LM 0.79,
  0.92 and 1.00, ours 0.99, 1.11 and 1.14. The real race tyres are not named, so this moves no grip.
- The answer to the wheel at 0.8-1.3 Hz takes 60-100 ms in both cars and in the GT86, ours within about 20 ms of each.
- The yaw error is no judge here: the car spins where the driver caught it.
- `--thermal`: a tenth of the road's heat conduction beside all of it. The logs hold neither tyre pressure nor temperature.

    cargo build --release -p rerbr-car-physics --example replay
    python3 harness/revs_replay.py                          # needs numpy and scipy
    scripts/heavy.sh python3 harness/revs_replay.py --sweep
    scripts/heavy.sh python3 harness/revs_replay.py --thermal
"""
import argparse
import multiprocessing
from concurrent.futures import ProcessPoolExecutor, ThreadPoolExecutor
from pathlib import Path

import numpy as np

import gt86_replay as gt86

LOGS = Path.home() / "rerbr-dev/references/datasets"
G = gt86.G

# (value, low, high) as in gt86_replay.py. M: weighed, or from the logs' suspension travel times the files' motion ratios.
SHARED = {
    "tyre_rate": (250e3, 200e3, 300e3), "camber_front": (-1.0, -2.5, 0.0), "camber_rear": (-1.0, -2.5, 0.0),
    "toe_rear": (0.10, 0.0, 0.25), "lock_power": (0.30, 0.0, 0.6), "damping": (0.5, 0.3, 0.8), "grip": (1.0, 0.9, 1.1),
    "compliance": (0.0, 0.05, 0.15),
}
CARS = {
    "Corvette Grand Sport": SHARED | {
        "mass": (1014, 960, 1070), "cg_height": (0.45, 0.40, 0.50), "front_share": (0.519, 0.51, 0.53),
        "yaw_inertia": (1490, 1270, 1710),  # G: 0.95 m a b
        "roll_front": (1.83, 1.65, 2.0), "roll_rear": (2.57, 2.3, 2.8), "front_transfer": (0.60, 0.45, 0.75),
        "spring_front": (26e3, 20e3, 32e3), "spring_rear": (18e3, 13e3, 25e3),  # D: dive and squat; past 18.7 kN/m the rear leans less than measured
        "rc_front": (0.08, 0.03, 0.12), "rc_rear": (0.19, 0.10, 0.22),
        "width_front": (0.230, 0.190, 0.270), "width_rear": (0.280, 0.230, 0.320),  # G
    },
    "Ferrari 250 LM": SHARED | {
        "mass": (982, 930, 1030), "cg_height": (0.42, 0.38, 0.47), "front_share": (0.446, 0.435, 0.455),
        "yaw_inertia": (1260, 1070, 1450),  # G: 0.9 m a b
        "roll_front": (2.83, 2.55, 3.1), "roll_rear": (2.72, 2.45, 3.0), "front_transfer": (0.48, 0.38, 0.58),
        "spring_front": (11.8e3, 9e3, 16e3), "spring_rear": (19e3, 14e3, 25e3),  # D: dive and squat
        "rc_front": (0.05, 0.0, 0.10), "rc_rear": (0.08, 0.02, 0.15),
        # Its rolling size is the Dunlop CR65's: 5.50L-15 and between 6.50L-15 and 7.00L-15 (dealers' tables).
        "width_front": (0.204, 0.187, 0.224), "width_rear": (0.250, 0.239, 0.259),
    },
}
COMMON = {"front": "wishbone", "damper_per_wheel": (1.0, 1.0), "unsprung": (40.0, 45.0), "steering_lock": 7.0,
          "steering_ratio": 13.5,  # of no effect: the road wheels' measured angle goes in
          "preload": 40.0, "lock_coast": 0.15}  # G, as lock_power
FIXED = {
    "Corvette Grand Sport": COMMON | {
        "files": "*grandsport", "name": "Corvette Grand Sport (test)", "wheelbase": 2.49, "track": (1.45, 1.45),
        "radius": (0.310, 0.333), "tread": 0.70, "roll_pitch_inertia": (300.0, 1300.0),
        # The lift is the logs' (M): 5.6 mm of front rise and 1.3 of rear at 100 km/h.
        "aero": {"drag_coefficient": 0.45, "frontal_area": 1.85, "downforce": {"front": -290.0, "rear": -60.0, "reference_speed": 27.78}},
        "torque": [[1000, 400], [2500, 560], [4000, 640], [5000, 620], [6000, 576], [6500, 500]],  # 362 kW at 6000 (S)
        "engine": {"idle_rpm": 900.0, "rev_limit_rpm": 6800.0, "inertia": 0.25, "displacement": 0.006178},
        "gears": {"gear_ratios": [2.43, 1.61, 1.23, 1.0], "reverse_ratio": 2.4, "final_drive": 3.77},
        "brakes": {"total_torque": 4300.0, "front_share": 0.65, "disc_radius": [0.15, 0.15], "disc_mass": [8.0, 7.0]},
    },
    "Ferrari 250 LM": COMMON | {
        "files": "*250lm", "name": "Ferrari 250 LM (test)", "wheelbase": 2.40, "track": (1.35, 1.35),
        "radius": (0.3295, 0.353), "tread": 0.625, "roll_pitch_inertia": (250.0, 1200.0),
        "aero": {"drag_coefficient": 0.35, "frontal_area": 1.5, "downforce": {"front": -60.0, "rear": 75.0, "reference_speed": 27.78}},
        "torque": [[1500, 200], [3000, 260], [4500, 300], [5500, 320], [7500, 304], [8000, 270]],  # 239 kW at 7500 (S)
        "engine": {"idle_rpm": 1100.0, "rev_limit_rpm": 8200.0, "inertia": 0.15, "displacement": 0.003286},
        "gears": {"gear_ratios": [2.21, 1.67, 1.25, 1.0, 0.82], "reverse_ratio": 2.2, "final_drive": 5.12},
        "brakes": {"total_torque": 4300.0, "front_share": 0.55, "disc_radius": [0.15, 0.15], "disc_mass": [7.0, 6.0]},
    },
}


def values(name, changes):
    p = FIXED[name] | {k: v[0] for k, v in CARS[name].items()} | changes
    p["tyres"] = [{"width": w, "tread_width": p["tread"] * w, "radius": r, "rim_radius": 0.1905}
                  for w, r in zip((p["width_front"], p["width_rear"]), p["radius"])]
    return p


def load(path, *, powertrain=False):
    """A log on a 50 Hz clock, to the right, as `gt86_replay.load` has it; and the rear axle's sideslip."""
    from scipy.io import loadmat

    channels = {}
    for group in loadmat(path, squeeze_me=True, struct_as_record=False).values():
        channels |= {n: getattr(group, n) for n in getattr(group, "_fieldnames", ())}
    p = lambda n: float(channels[n].value)
    clock = np.asarray(channels["vxCG"].time, float)
    t = np.arange(clock[0], clock[-1], 0.02)

    def read(name, smooth=0.1):
        at, x = np.asarray(channels[name].time, float), np.asarray(channels[name].value, float)
        n = max(1, round(smooth / np.median(np.diff(at))))
        return np.interp(t, at, np.convolve(x, np.ones(n) / n, "same"))

    v, yaw, lat = read("vxCG"), np.radians(read("yawRate")), read("ayCG") / G
    table = np.genfromtxt(next(path.parent.glob("*.csv")), delimiter=",", skip_header=2, usecols=(-3, -2, -1))
    hand = read("handwheelAngle")
    hand -= np.median(hand[(v > 12) & (np.abs(lat) < 0.05)])
    road = np.radians(np.interp(hand, table[:, 0], table[:, 1:].mean(1)))
    # No gear is logged: the ratio nearest to engine over wheel speed, the last one while none is near.
    final = p("diffRatio")
    ratios = [p(f"gearRatio{i}") for i in range(1, 6) if f"gearRatio{i}" in channels]
    rpm = read("engineSpeed")
    now = rpm / 60 * p("rollingCircumferenceRL") / np.maximum(v, 3) / final
    off = np.abs(now[:, None] / np.array(ratios) - 1)
    known = np.where(off.min(1) < 0.06, off.argmin(1) + 1, 0)
    if powertrain:
        # Keep unknown ratios through shifts out of loaded comparisons. Use the actual brake
        # channel even when the car accelerates, as the driver may have both pedals down.
        return {"id": path.stem, "v": v, "gear": known, "rpm": rpm, "lat": lat, "ax": read("axCG"),
                "linkage": read("throttle") / 100, "brake": read("brake") / 100}
    last = np.maximum.accumulate(np.where(known > 0, np.arange(len(t)), 0))
    slowing = np.clip(-read("axCG") / G, 0, 1)
    throttle = np.clip(read("throttle") / 100, 0, 1)
    braked = read("brake") > 3
    # The channel is dead in the February 2013 Corvette and some 21 February 2014 250 LM outings: nothing on it while the car
    # slows by over .4 g. There a shut throttle and more slowing than engine and air give (.15 g) is the brake.
    if np.median(braked[slowing > 0.4]) < 1:
        braked = (throttle < 0.12) & (slowing > 0.15)
    return {"id": path.stem, "t": t - t[0], "v": v, "road": -road, "steer": -road * COMMON["steering_ratio"],
            "yaw": -yaw, "lat": -lat, "gear": np.maximum(known[last], 1), "throttle": throttle, "brake": np.where(braked, slowing / 1.3, 0),
            "beta_rear": -np.arctan2(read("vyCG") - p("wheelbaseRear_b") * yaw, np.maximum(v, 3))}


def slips(s, yaw, beta_rear, p):
    """Each axle's slip at steady cornering by lateral g, deg: the front's by the steering wheel, so what gives is in it."""
    front = s["road"] - beta_rear - p["wheelbase"] * yaw / np.maximum(s["v"], 3)
    return s["v"] * yaw / G, np.degrees(front), np.degrees(-beta_rear)


BINS = np.arange(0.2, 1.05, 0.2)


def steady(logs, p, out=None):
    """Median front and rear slip (deg) in the g bins, both ways round, over the logs or the replays."""
    rows = []
    for i, s in enumerate(logs):
        yaw, beta = (s["yaw"], s["beta_rear"]) if out is None else (out[i]["yaw_rate"], out[i]["beta"])
        g, front, rear = slips(s, yaw, beta, p)
        calm = (s["v"] > 15) & (np.abs(np.gradient(yaw, s["t"])) < 0.15) & (np.abs(np.gradient(s["road"], s["t"])) < 0.04)
        if out is not None:  # not the 2 s after it was put back on the road either
            calm &= np.convolve(out[i]["stopped"] != 0, np.ones(100))[:len(yaw)] < 0.5
        rows.append(np.c_[np.abs(g), front * np.sign(g), rear * np.sign(g)][calm])
    rows = np.concatenate(rows)
    return [(np.median(rows[m, 1]), np.median(rows[m, 2]), int(m.sum())) if (m := np.abs(rows[:, 0] - b) < 0.07).sum() > 200
            else (np.nan, np.nan, 0) for b in BINS]


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("--logs", type=Path, default=LOGS)
    group = a.add_mutually_exclusive_group()
    group.add_argument("--sweep", action="store_true")
    group.add_argument("--thermal", action="store_true", help="compare handling with the GT86 pressure and road trials")
    a.add_argument("--set", action="append", default=[], metavar="NAME=VALUE")
    o = a.parse_args()
    changes = {k: float(v) for k, v in (x.split("=") for x in o.set)}
    for name in CARS:
        p = values(name, changes)
        # A file unpacks to some gigabytes: three at a time.
        with ProcessPoolExecutor(3, mp_context=multiprocessing.get_context("fork")) as pool:
            logs = list(pool.map(load, sorted(o.logs.glob(f"revs-*/{p['files']}.mat"))))
        if o.thermal:
            thermal(name, logs, p)
            continue
        report(name, logs, changes)
        if o.sweep:
            tries = [(k, x) for k, (_, *ends) in CARS[name].items() for x in ends]
            with ThreadPoolExecutor(4) as pool:
                for (k, x), row in zip(tries, pool.map(lambda c: balance(logs, *test(name, logs, changes | dict([c]))), tries)):
                    print(f"  {k:15s}{x:>8g}  {row}")


def thermal(name, logs, p):
    """These outings have no temperature or pressure records. Compare handling only."""
    print(f"{name}, {len(logs)} outings")
    print("Recorded front less rear slip, deg", *(f"{a-b:.2f}" for a, b, _ in steady(logs, p)))
    for start, conditions in (("warm", {}), ("cold", dict(start=20, air=20, road=30))):
        for label, options in (("fixed", {}), ("road", dict(skin="road")),
                               ("gas", dict(inflation="carcass")), ("both", dict(inflation="carcass", skin="road"))):
            out = gt86.drive(logs, p, tyre="classic-tarmac", **conditions, **options)
            print(f"{start} {label:6s} {balance(logs, p, out)}")


def test(name, logs, changes):
    p = values(name, changes)
    return p, gt86.drive(logs, p, tyre="classic-tarmac")


def balance(logs, p, out):
    e = gt86.score(logs, [x["yaw_rate"] for x in out])["all but slides"][0]
    under = "".join(f"{front - rear:7.2f}" for front, rear, _ in steady(logs, p, out))
    spins, losses = gt86.stops(out)
    return f"front less rear slip, deg {under}   yaw error outside slides {e:6.2f} %, spins / losses {spins}/{losses}"


def report(name, logs, changes):
    p, out = test(name, logs, changes)
    yaw = [x["yaw_rate"] for x in out]
    rows = [gt86.score(logs, x) for x in (yaw, [s["road"] * s["v"] / p["wheelbase"] for s in logs])]
    print(f"\n{name}: {len(logs)} outings, {sum(len(s['t']) for s in logs) / 3000:.0f} min")
    print(f"{'yaw error, %':18s} {'turns':>6s} {'car':>7s} {'geometry':>9s}")
    for k in rows[0]:
        print(f"{k:18s} {rows[0][k][1]:6d} {rows[0][k][0]:7.2f} {rows[1][k][0]:9.2f}")
    print("Spins / speed losses", *gt86.stops(out))
    print("slip at steady g, deg  " + "".join(f"{b:8.1f} g" for b in BINS))
    for label, x in (("real", steady(logs, p)), ("ours", steady(logs, p, out))):
        for j, axle in enumerate(("front", "rear")):
            print(f"  {label} {axle:14s}" + "".join(f"{v[j]:10.2f}" for v in x))
        print(f"  {label} front less rear" + "".join(f"{v[0] - v[1]:10.2f}" for v in x))


if __name__ == "__main__":
    main()
