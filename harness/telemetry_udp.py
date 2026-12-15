"""telemetry_udp.py: NGP's UDP telemetry packets (notes/ngp.md "UDP telemetry") off the wire: record a drive's, sum
them up per field, and set the original's beside ours.

  python3 -I -B harness/telemetry_udp.py capture OUT [--bind 127.0.0.1:6776] [--idle SECONDS]
  python3 -I -B harness/telemetry_udp.py stats FILE
  python3 -I -B harness/telemetry_udp.py compare REFERENCE OURS
  python3 -I -B harness/telemetry_udp.py exact REFERENCE OURS [--steps N] [--window STEPS]

`capture` listens where the game sends (RSF: `[NGP] udpTelemetry=1`, `udpTelemetryEndpoints`; ours: `rbr-standalone
--telemetry-udp`, the launcher's Settings page) and writes each 664-byte packet with its arrival time until Ctrl-C,
or until SECONDS pass without one after the first. OUT is `TLM1`, then per packet the arrival's Unix time (f64) and
the packet, little endian.

`stats` prints the packets' count and cadence (packets a second on the wire, `totalSteps` a packet and a second of
race time) and each field's least, median and greatest value. `compare` prints both files' side by side and marks
the fields that cannot be the same quantity in the same unit: `sign` (the two lie on opposite sides of 0), `scale`
(the 95th percentiles of the magnitudes differ by more than 3 times), `const` (one side never changes, the other
does). The two files are different drives of the same stage and car, so equal figures are not expected: a mark is a
field to look at, no mark is no proof.

`exact` is the proof, for one drive on both sides: REFERENCE the original's packets of an RSF session
(`scripts/rsf-session.sh` with `udpTelemetry=1`, the capture running), OURS the packets of `rbr-standalone --boot
--recording <the session's physics.bin> ... --telemetry-out OURS` (rsf_compare.py's command, which replays the
session bit for bit), one a driving step. NGP sends before a step and ours is written after one, so the original's
packet k (from 0) is ours N k - 1: N 1 for a drive at the game's pace, 8 for a playback (`PLAYBACK`, 8 steps a
frame, a packet a frame). It fails unless the car's position is equal bit for bit in every pair, then lists each
field that is not: in how many pairs it is equal, in how many it equals ours of up to `--window` steps earlier (NGP
takes speed, rpm, gear, race time and the driveline's from copies the game refreshes once a frame) and in how many
neither, with the greatest difference. `stats`, `compare` and `exact` need numpy (.venv)."""
import argparse
import signal
import socket
import struct
import sys
import time

MAGIC = b"TLM1"
PACKET_BYTES = 664
RECORD_BYTES = 8 + PACKET_BYTES

_MOTION = ["surge", "sway", "heave", "roll", "pitch", "yaw"]
_WHEEL = (
    ["springDeflection", "rollbarForce", "springForce", "damperForce", "strutForce", "helperSpringIsActive",
     "damper.damage", "damper.pistonVelocity", "brakeDisk.layerTemperature", "brakeDisk.temperature",
     "brakeDisk.wear", "tire.pressure", "tire.temperature", "tire.carcassTemperature", "tire.treadTemperature",
     "tire.currentSegment"]
    + [f"tire.segment{n}.{what}" for n in range(1, 9) for what in ("temperature", "wear")]
)
# The SDK's `TelemetryData` (`Plugins/NGP/sdk`), a 4-byte word a field, in order.
FIELDS = (
    ["totalSteps", "stage.index", "stage.progress", "stage.raceTime", "stage.driveLineLocation",
     "stage.distanceToEnd", "control.steering", "control.throttle", "control.brake", "control.handbrake",
     "control.clutch", "control.gear", "control.footbrakePressure", "control.handbrakePressure", "car.index",
     "car.speed", "car.positionX", "car.positionY", "car.positionZ", "car.roll", "car.pitch", "car.yaw"]
    + [f"car.velocities.{m}" for m in _MOTION]
    + [f"car.accelerations.{m}" for m in _MOTION]
    + [f"car.engine.{f}" for f in ("rpm", "radiatorCoolantTemperature", "engineCoolantTemperature",
                                   "engineTemperature")]
    + [f"car.suspension{w}.{f}" for w in ("LF", "RF", "LB", "RB") for f in _WHEEL]
)
assert len(FIELDS) * 4 == PACKET_BYTES
_INTEGERS = ("totalSteps", "stage.index", "control.gear", "car.index", "helperSpringIsActive", "currentSegment")
INTEGER = [name.endswith(_INTEGERS) for name in FIELDS]


def capture(out, bind, idle):
    host, _, port = bind.rpartition(":")
    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    # A drive stepped faster than the clock sends in bursts.
    sock.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 1 << 24)
    sock.bind((host, int(port)))
    sock.settimeout(1.0)

    def stop(*_):
        raise KeyboardInterrupt
    signal.signal(signal.SIGTERM, stop)
    packets = other = 0
    last = None
    print(f"listening on {bind}; Ctrl-C ends the capture", file=sys.stderr)
    with open(out, "wb") as f:
        f.write(MAGIC)
        try:
            while True:
                try:
                    data = sock.recv(2048)
                except socket.timeout:
                    if idle and last is not None and time.time() - last > idle:
                        break
                    continue
                last = time.time()
                if len(data) != PACKET_BYTES:
                    other += 1
                    continue
                f.write(struct.pack("<d", last) + data)
                packets += 1
                if packets % 1000 == 0:
                    steps, race = struct.unpack_from("<I", data, 0)[0], struct.unpack_from("<f", data, 12)[0]
                    print(f"\r{packets} packets, totalSteps {steps}, race time {race:.1f} s  ", end="",
                          file=sys.stderr)
        except KeyboardInterrupt:
            pass
    print(f"\n{out}: {packets} packets" + (f", {other} datagrams of another length left out" if other else ""),
          file=sys.stderr)


def read(path):
    """The arrival times and the packets' words as floats and as integers, a row a packet."""
    import numpy as np
    with open(path, "rb") as f:
        if f.read(4) != MAGIC:
            sys.exit(f"{path}: not a capture (TLM1)")
        body = f.read()
    body = body[:len(body) // RECORD_BYTES * RECORD_BYTES]
    records = np.frombuffer(body, dtype=np.dtype([("at", "<f8"), ("packet", "V664")]))
    words = np.frombuffer(records["packet"].tobytes(), dtype="<u4").reshape(-1, len(FIELDS))
    if not len(words):
        sys.exit(f"{path}: no packets")
    return records["at"], words.view("<f4"), words.view("<i4")


def columns(path):
    """Each field's values in a float64 row, with the cadence's line."""
    import numpy as np
    at, floats, integers = read(path)
    values = np.where(np.array(INTEGER), integers.astype(np.float64), floats.astype(np.float64))
    steps, race = values[:, 0], values[:, FIELDS.index("stage.raceTime")]
    seconds = at[-1] - at[0]
    line = f"{len(at)} packets over {seconds:.1f} s"
    if seconds > 0 and len(at) > 1:
        line += f", {(len(at) - 1) / seconds:.1f} a second, totalSteps {np.median(np.diff(steps)):g} a packet"
    running = np.diff(race) > 0
    if running.any():
        line += f", {np.diff(steps)[running].sum() / np.diff(race)[running].sum():.1f} a second of race time"
    line += f"; race time 0 in {int((race == 0).sum())} packets, {race.max():.1f} s at most"
    return values, line


def summary(values):
    import numpy as np
    low, mid, high = np.nanpercentile(values, [0, 50, 100], axis=0)
    return low, mid, high, np.nanpercentile(np.abs(values), 95, axis=0)


def stats(path):
    values, line = columns(path)
    print(f"{path}: {line}")
    low, mid, high, _ = summary(values)
    print(f"{'offset':>6} {'field':<46} {'least':>13} {'median':>13} {'greatest':>13}")
    for k, name in enumerate(FIELDS):
        print(f"{4 * k:>6} {name:<46} {low[k]:>13.6g} {mid[k]:>13.6g} {high[k]:>13.6g}")


def marks(a, b):
    """Why two fields' summaries (least, median, greatest, the magnitudes' 95th percentile) cannot be one quantity."""
    out = []
    (alow, _, ahigh, amag), (blow, _, bhigh, bmag) = a, b
    if (alow == ahigh) != (blow == bhigh):
        out.append("const")
    elif (ahigh <= 0 < -alow and blow >= 0 < bhigh) or (alow >= 0 < ahigh and bhigh <= 0 < -blow):
        out.append("sign")
    if min(amag, bmag) > 0 and max(amag, bmag) / min(amag, bmag) > 3:
        out.append("scale")
    elif (amag == 0) != (bmag == 0) and "const" not in out:
        out.append("scale")
    return " ".join(out)


def compare(reference, ours):
    (a, aline), (b, bline) = columns(reference), columns(ours)
    print(f"reference {reference}: {aline}\nours      {ours}: {bline}")
    a, b = summary(a), summary(b)
    print(f"{'offset':>6} {'field':<46} {'reference: least':>17} {'median':>12} {'greatest':>12}"
          f" {'ours: least':>14} {'median':>12} {'greatest':>12}  marks")
    marked = 0
    for k, name in enumerate(FIELDS):
        mark = marks([s[k] for s in a], [s[k] for s in b])
        marked += bool(mark)
        print(f"{4 * k:>6} {name:<46} {a[0][k]:>17.6g} {a[1][k]:>12.6g} {a[2][k]:>12.6g}"
              f" {b[0][k]:>14.6g} {b[1][k]:>12.6g} {b[2][k]:>12.6g}  {mark}")
    print(f"{marked} of {len(FIELDS)} fields marked")


def exact(reference, ours, steps, window):
    import numpy as np
    (_, af, ai), (_, bf, bi) = read(reference), read(ours)
    k = np.arange(1, len(ai))
    j = steps * k - 1
    k, j = k[j < len(bi)], j[j < len(bi)]
    position = slice(FIELDS.index("car.positionX"), FIELDS.index("car.positionZ") + 1)
    apart = np.nonzero((ai[k, position] != bi[j, position]).any(axis=1))[0]
    print(f"{len(k)} pairs of {len(ai)} reference and {len(bi)} of our packets, {steps} of our steps a packet")
    if len(apart):
        sys.exit(f"the car's position differs in {len(apart)} pairs, first the reference's packet {k[apart[0]]}: "
                 "not one drive, or another --steps")
    equal_fields = 0
    for c, name in enumerate(FIELDS):
        a = ai[k, c]
        same = a == bi[j, c]
        if same.all():
            equal_fields += 1
            continue
        earlier = np.zeros(len(k), dtype=bool)
        for lag in range(1, window + 1):
            earlier |= ~same & (a == bi[np.clip(j - lag, 0, None), c])
        x, y = ((ai, bi) if INTEGER[c] else (af, bf))
        x, y = x[k, c].astype(np.float64), y[j, c].astype(np.float64)
        worst = int(np.nanargmax(np.abs(x - y)))
        print(f"{4 * c:>4} {name:<34} equal {int(same.sum()):>6}, ours earlier {int(earlier.sum()):>6}, neither "
              f"{int((~same & ~earlier).sum()):>6}; greatest difference {abs(x[worst] - y[worst]):.6g} (reference "
              f"{x[worst]:.9g}, ours {y[worst]:.9g}, the reference's packet {k[worst]})")
    print(f"{equal_fields} of {len(FIELDS)} fields equal bit for bit in every pair")


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    commands = parser.add_subparsers(dest="command", required=True)
    p = commands.add_parser("capture")
    p.add_argument("out")
    p.add_argument("--bind", default="127.0.0.1:6776")
    p.add_argument("--idle", type=float, default=0, help="end after this many seconds without a packet")
    p = commands.add_parser("stats")
    p.add_argument("file")
    p = commands.add_parser("compare")
    p.add_argument("reference")
    p.add_argument("ours")
    p = commands.add_parser("exact")
    p.add_argument("reference")
    p.add_argument("ours")
    p.add_argument("--steps", type=int, default=1, help="our steps a reference packet (8 for a playback)")
    p.add_argument("--window", type=int, default=320, help="how many steps back a copied value may lie")
    args = parser.parse_args()
    if args.command == "capture":
        capture(args.out, args.bind, args.idle)
    elif args.command == "stats":
        stats(args.file)
    elif args.command == "exact":
        exact(args.reference, args.ours, args.steps, args.window)
    else:
        compare(args.reference, args.ours)


if __name__ == "__main__":
    main()
