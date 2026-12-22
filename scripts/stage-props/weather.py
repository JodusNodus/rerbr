"""Baked wear for manufactured props. Coordinates are local to the material."""
import hashlib
import numpy as np
from PIL import Image


def age(image, key, model):
    seed = hashlib.blake2s(f"{model}/{key}".encode(), digest_size=8).digest()
    rng = np.random.default_rng(int.from_bytes(seed, "little"))
    w, h = image.size
    rgb = np.asarray(image, dtype=np.float32).copy()

    def noise(cols, rows):
        samples = rng.standard_normal((rows, cols), dtype=np.float32)
        return np.asarray(Image.fromarray(samples).resize((w, h), Image.Resampling.BICUBIC))

    def ramp(x):
        t = np.clip(x, 0, 1)
        return t * t * (3 - 2 * t)

    def mix(colour, weight):
        rgb[:] += (np.asarray(colour) - rgb) * np.asarray(weight)[..., None]

    y, x = np.mgrid[0:h, 0:w]
    x, y = (x + 0.5) / w, (y + 0.5) / h
    edge = np.minimum.reduce([x, y, 1-x, 1-y])
    cloud = noise(6, 5)
    grit = noise(63, 58)
    speck = noise(w, h)
    runoff = ramp(noise(78, 4) + 0.36 * grit - 0.8) * ramp(0.7 + cloud)
    dirt = ramp((y - 0.72) * 3.4 + cloud * 0.32 + grit * 0.14)
    flecks = ramp(0.8 * speck + grit * 0.72 + cloud * 0.44 - 1.65)
    abrasion = ramp(1.3 - edge * 19 + 0.35 * cloud + 0.47 * grit + 0.27 * speck)
    dust = [126, 111, 87]
    if key.startswith("be_") or key in ("panel", "danger", "label", "distance"):
        # Keep ink contrast high at the reading distance.
        mix(dust, 0.095*dirt + 0.09*runoff + 0.12*abrasion + 0.18*flecks)
        rgb *= (1 + 0.018 * cloud + 0.018 * speck)[..., None]
    elif key in ("rubber", "tread", "black"):
        mud = ramp(0.64*cloud + 0.52*grit + 0.24*speck + 0.32)
        mix([109, 89, 64], (0.56 if key == "tread" else 0.34)*mud + 0.25*flecks)
        mix([69, 64, 56], 0.33*abrasion)
    elif key == "cab":
        mix([159, 154, 131], 0.29*dirt + 0.12*runoff + 0.18*flecks)
    elif key in ("oak", "pine", "tar", "end", "bark"):
        mix([128, 125, 113], 0.4*ramp(0.55 + cloud*0.53 + noise(4, 56)*0.43))
        rgb *= (1 - 0.21*ramp(noise(4, 107) + grit*0.36 - 0.93))[..., None]
    elif key in ("stone", "brick", "lime", "slate"):
        mix([72, 77, 50], 0.38*ramp(cloud + 0.42*grit + dirt - 0.94))
        mix([68, 61, 53], 0.33*runoff + 0.24*dirt)
    elif key != "straw":
        # Chalking on exposed paint, chips concentrated at worn edges,
        # oxidised steel and a little dried clay on machinery.
        metal = key in ("iron", "rust", "zinc")
        mix([171, 162, 140], (0.08 if metal else 0.16)*ramp(0.6 + cloud*0.65))
        rust = ramp(0.54*cloud + 0.56*grit + 0.39*speck + 1.08*abrasion - 1.36)
        mix([111, 67, 42], (0.35 if key == "zinc" else 0.8)*rust)
        mix([64, 59, 49], 0.24*runoff + 0.28*dirt)
        if model.startswith("farm_"):
            mix(dust, 0.24*dirt + 0.36*flecks + 0.06*abrasion)
    return Image.fromarray(np.clip(rgb, 0, 255).astype("uint8"))
