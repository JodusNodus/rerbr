"""An engine's induction noise at a steady rpm, seamless: each cylinder's inflow (the piston's draw through the valve) as
its change, ringing the runner's quarter waves, with the flow's own turbulence through the same pipe. Ours."""
import numpy as np

import engines

RATE = 44100

# runner: metres from valve to mouth; q: the ring's sharpness; hiss: the turbulence's share; box: the airbox's low-pass, Hz
# (none: open trumpets); mouth: the trumpets' or snorkel's distance apart, metres.
INTAKES = {
    "golf": dict(runner=0.42, q=5, hiss=0.30, box=900, valves_open=(-28, 238)),
    "a110": dict(runner=0.36, q=9, hiss=0.55, box=None, valves_open=(-36, 252)),
    "sierra": dict(runner=0.38, q=4, hiss=0.35, box=600, valves_open=(-14, 230)),
    # A turbo's inlet is heard through its compressor and the intercooler: dull.
    "i3t": dict(runner=0.40, q=4, hiss=0.35, box=600, valves_open=(-14, 226)),
    "i4": dict(runner=0.30, q=9, hiss=0.55, box=2200, valves_open=(-38, 256)),
    "i4t": dict(runner=0.38, q=4, hiss=0.35, box=600, valves_open=(-16, 230)),
    "boxer4t": dict(runner=0.38, q=4, hiss=0.35, box=600, valves_open=(-14, 230)),
    "i5t": dict(runner=0.36, q=4, hiss=0.35, box=600, valves_open=(-20, 236)),
    "i6": dict(runner=0.30, q=8, hiss=0.50, box=None, valves_open=(-32, 252)),
    "v8": dict(runner=0.34, q=6, hiss=0.40, box=1200, valves_open=(-28, 246)),
}


def loop(car, rpm, cycles, seed):
    c = INTAKES[car]
    rng = np.random.default_rng(seed)
    n = int(round(cycles * 120 / rpm * RATE))
    phase = np.arange(n) / n * cycles
    opens, closes = c["valves_open"]
    out = np.zeros(n)
    f = np.fft.rfftfreq(n, 1 / RATE)
    white = lambda: np.fft.irfft(np.fft.rfft(rng.standard_normal(n)) * (f > 200) / (1 + (f / 3500) ** 2), n)
    count = engines.count(car)
    for i, place in enumerate(engines.places(car)):
        turn = (phase - place / count) % 1 * 720
        cycle = np.floor(phase - place / count).astype(int) % cycles
        each = 1 + 0.05 * rng.standard_normal(cycles)
        x = (turn - opens) % 720
        span = closes - opens
        lift = np.where(x < span, np.sin(np.pi * np.clip(x / span, 0, 1)) ** 1.4, 0)
        speed = np.clip(np.sin(np.radians(turn)), -0.25, 1) * (turn < closes) + (turn > 720 + opens) * -0.1
        q = lift * speed * each[cycle]
        runner = c["runner"] * (1 + 0.015 * (i - (count - 1) / 2))
        # The runner: open at its mouth, shut by the valve: odd quarter waves.
        h = 0.25 * np.ones(len(f), dtype=complex)
        for k in range(1, 12, 2):
            f0 = k * 345 / (4 * (runner + 0.02))
            h += (1 / k ** 0.6) / (1 - (f / f0) ** 2 + 1j * f / f0 / (c["q"] / k ** 0.3)) * (f / f0)
        change = np.gradient(q) * RATE / (rpm / 60)
        rough = white() * np.abs(q) ** 1.5 * c["hiss"] * 6
        out += np.fft.irfft(np.fft.rfft(change / 40 + rough / 6) * h, n)
    s = np.fft.rfft(out)
    if c["box"]:
        s *= 1 / (1 + (1j * f / c["box"])) ** 2 * (1 + 1.2 / (1 + ((f - 170) / 60) ** 2))
    s *= (f / 60) ** 2 / (1 + (f / 60) ** 2) / (1 + (f / 7000) ** 4)
    return np.fft.irfft(s, n)
