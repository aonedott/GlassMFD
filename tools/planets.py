"""Draws src/planets/*.webp, the relief maps on the star map's globes: python tools/planets.py <starorg-lab folder>

Heights come from the public/terrain files of https://github.com/voidput/starorg-lab. The maps are drawn here from those
numbers: hill shading, seas, and a color for each height. No picture from the game is copied. For the bodies that have a
color picture there, the colors are its averages by height (or by latitude for Crusader and ArcCorp); for Pyro and Nyx they are a guess.

Each file holds the map, 2:1 with north up and longitude -180 at the left edge, then under it the heights in a strip half as wide.
Longitudes are those of src/map.json. src/planets/index.json has each body's lowest and highest point in meters.
"""
import json, sys
from pathlib import Path
import numpy as np
from PIL import Image

LAB, ROOT = Path(sys.argv[1]) / 'public', Path(__file__).resolve().parent.parent
OUT = ROOT / 'src/planets'
GUESS = {  # low to high, then sea
    'Pyro1': ['#3a302b', '#6d5344', '#a08064'], 'Pyro2': ['#6b4a35', '#a5764f', '#d2ab7e', '#4a3b35'], 'Pyro3': ['#5b5a4a', '#94805f', '#c9b899', '#2f4a50'],
    'Pyro4': ['#4a4440', '#7d6b5c', '#ab9985', '#33383a'], 'Pyro5a': ['#4f4a40', '#8b7f6a', '#bdb29b'], 'Pyro5b': ['#4b4d45', '#7f8572', '#b6b79f'],
    'Pyro5c': ['#554a45', '#8d7b70', '#c0b0a2'], 'Pyro5d': ['#4b5243', '#7f8868', '#b8ba98', '#2f4a4a'], 'Pyro5e': ['#3b2a26', '#73493a', '#ad7a58', '#6b2a18'],
    'Pyro5f': ['#4a4c50', '#7d8087', '#b4b6ba'], 'Pyro6': ['#4d5557', '#84898a', '#c3c6c4', '#33474f'], 'Nyx1': ['#464f52', '#7b8482', '#bcc1bb', '#26414b'],
    'Pyro5': ['#5f7f62', '#86a67c', '#6d8f6b']}


def rgb(h): return [int(h[i:i + 2], 16) for i in (1, 3, 5)]


def sample(a, lon, lat):
    """Bilinear, wrapping round the equator. Rows start at the north pole, columns at longitude 0."""
    h, w = a.shape[:2]
    u, v = (lon / 360 % 1) * w - .5, np.clip((90 - lat) / 180 * h - .5, 0, h - 1)
    x, y = np.floor(u).astype(int), np.floor(v).astype(int); fx, fy = u - x, v - y
    if a.ndim == 3: fx, fy = fx[..., None], fy[..., None]
    y1 = np.minimum(y + 1, h - 1)
    return (a[y, x % w] * (1 - fx) + a[y, (x + 1) % w] * fx) * (1 - fy) + (a[y1, x % w] * (1 - fx) + a[y1, (x + 1) % w] * fx) * fy


def heights(m):
    a = np.asarray(Image.open(LAB / 'terrain' / m.get('hi', m)['file']).convert('RGB'), dtype=np.float64)
    return ((a[..., 0] * 256 + a[..., 1]) / 65535 - m['offset']) * m['scale']


def picture(name):
    p = LAB / 'globe' / (name + '.webp')
    return np.asarray(Image.open(p).convert('RGB'), dtype=np.float64) if p.exists() else None


def ramp(x, stops):
    at = np.linspace(0, 1, len(stops)); return np.stack([np.interp(x, at, [s[i] for s in stops]) for i in range(3)], -1)


def grid(w):
    return np.meshgrid((np.arange(w) + .5) / w * 360 - 180, 90 - (np.arange(w // 2) + .5) / (w // 2) * 180)


def save(name, color, height):
    h, w = color.shape[:2]; sheet = np.zeros((h + h // 2, w, 3), np.uint8)
    sheet[:h] = np.clip(color, 0, 255); sheet[h:, :w // 2] = np.clip(height, 0, 255)[..., None]
    Image.fromarray(sheet).save(OUT / (name + '.webp'), quality=82, method=6)


def main():
    OUT.mkdir(exist_ok=True); index = {}
    bodies = json.loads((LAB / 'terrain/index.json').read_text())['bodies']; radius = {b[0]: b[8] for b in json.loads((ROOT / 'src/map.json').read_text())['bodies']}
    for name, m in bodies.items():
        w = 2048 if 'hi' in m else 1024; lon, lat = grid(w); z = heights(m); alt = sample(z, lon - m['yaw'], lat); low, high = float(z.min()), float(z.max())
        sea = alt <= 0 if m.get('sea') and low < -1 else np.zeros_like(alt, bool)
        if sea.any(): low_land = 0
        else: low_land = low
        # Spread the colors by how common a height is, so that a few peaks don't leave the rest one shade.
        land = np.sort(alt[~sea]); rank = np.interp(alt, land[::97], np.linspace(0, 1, len(land[::97])))
        x = .5 * rank + .5 * np.clip((alt - low_land) / (high - low_land), 0, 1)
        pic = picture(name)
        if pic is not None:
            tint = sample(pic, lon - m['yaw'], lat); stops = []
            for i in range(9): near = ~sea & (abs(x - i / 8) < .09); stops.append(tint[near].mean(0) if near.sum() > 200 else (stops[-1] if stops else tint[~sea].mean(0)))
            water = tint[sea].mean(0) if sea.any() else None
        else: stops = [rgb(c) for c in GUESS[name][:3]]; water = rgb(GUESS[name][3]) if len(GUESS[name]) > 3 else [50, 70, 78]
        color = ramp(x, stops)
        if sea.any(): deep = np.clip(alt / low, 0, 1)[..., None]; color = np.where(sea[..., None], np.asarray(water) * (1.12 - .45 * deep), color)
        ground = np.where(sea, 0, alt); step = 2 * np.pi * radius[name] / w
        east = (np.roll(ground, -1, 1) - np.roll(ground, 1, 1)) / (2 * step * np.maximum(.15, np.cos(np.radians(lat)))); north = -np.gradient(ground, axis=0) / step
        lit = (east * .7 - north * .7); lit /= max(1e-9, np.percentile(abs(lit[~sea]), 96))
        color = color * (1 + .42 * np.clip(lit, -1.4, 1.4))[..., None]
        mean = color.mean(); color = color * min(1.9, max(1, 118 / mean)) # dark bodies are lifted, to be readable beside a game
        lo, la = grid(w // 2); small = sample(np.maximum(z, 0) if sea.any() else z, lo - m['yaw'], la); base = 0 if sea.any() else low
        save(name, color, (small - base) / (high - base) * 255); index[name] = [round(base), round(high)]
    for name in ('Stanton2', 'Stanton3', 'Pyro5'): # a gas giant and a city planet, without a height map
        lon, lat = grid(256); pic = picture(name)
        rows = pic.mean(1) if pic is not None else ramp(np.linspace(0, 1, 512) * 1.0, [rgb(c) for c in GUESS[name]] * 3)
        blur = np.exp(-(np.arange(-24, 25) / 9) ** 2); blur /= blur.sum(); rows = np.stack([np.convolve(np.pad(rows[:, i], 24, 'edge'), blur, 'valid') for i in range(3)], -1); rows = rows.mean(0) + (rows - rows.mean(0)) * .6
        color = np.stack([np.interp(90 - lat, np.linspace(0, 180, len(rows)), rows[:, i]) for i in range(3)], -1); color *= min(max(1, 118 / color.mean()), 235 / color.max())
        save(name, color, np.zeros((64, 128))); index[name] = [0, 0]
    (OUT / 'index.json').write_text(json.dumps(index, separators=(',', ':')) + '\n')


main()
