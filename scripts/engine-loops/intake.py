"""An engine's induction noise at a steady rpm, seamless: each cylinder's inflow (the piston's draw through the valve) as
its change, ringing the runner's quarter waves, with the flow's own turbulence through the same pipe. Ours."""
import numpy as np

import engines

RATE = 44100

# [intake]: runner: metres from valve to mouth; q: the ring's sharpness; hiss: the turbulence's share; box: the airbox's low-pass, Hz
# (none: open trumpets; a turbo's inlet is heard through its compressor and the intercooler: dull); valves_open: degrees of the crank.


def loop(car, rpm, cycles, seed):
    c = car["intake"]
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
    if "box" in c:
        s *= 1 / (1 + (1j * f / c["box"])) ** 2 * (1 + 1.2 / (1 + ((f - 170) / 60) ** 2))
    s *= (f / 60) ** 2 / (1 + (f / 60) ** 2) / (1 + (f / 7000) ** 4)
    return np.fft.irfft(s, n)
