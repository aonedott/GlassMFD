"""Draws src/planets/*.webp, the relief maps on the star map's globes: python tools/planets.py <starorg-lab folder> <VerseTime folder>

Heights come from the public/terrain files of https://github.com/voidput/starorg-lab. The maps are drawn here from those
numbers: hill shading, seas, and a color for each height and latitude. No picture from the game is copied. The colors are
averages, over bands of height and latitude, of the surface pictures at https://github.com/dydrmr/VerseTime. Nyx I isn't
there, so its colors are picked by eye.

Each file holds the map, 2:1 with north up and longitude -180 at the left edge, then under it the heights in a strip half as wide.
Longitudes are those of src/map.json. src/planets/index.json has, for each body: its lowest and highest point in meters, how far
its own zero meridian is turned from that, and how steep its hills are, so that the page can shade a player's own picture.
"""
import json, sys
from pathlib import Path
import numpy as np
from PIL import Image

LAB, TIME, ROOT = Path(sys.argv[1]) / 'public', Path(sys.argv[2]) / 'textures/bodies', Path(__file__).resolve().parent.parent
OUT = ROOT / 'src/planets'
NYX = ['#5f6256', '#747160', '#867a65', '#94826c', '#a19888', '#f0f2f3'], '#557a96' # low to high, then sea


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
    p = TIME / (name.lower() + '.webp')
    return np.asarray(Image.open(p).convert('RGB'), dtype=np.float64) if p.exists() else None


def table(tint, x, lat, use, tall=24, wide=8):
    """Average color by latitude and height, spread softly over the cells that few dots fall in."""
    row, col = np.clip((90 - lat) / 180 * tall, 0, tall - 1e-6), np.clip(x * wide, 0, wide - 1e-6)
    cell = (row.astype(int) * wide + col.astype(int))[use]; total = np.stack([np.bincount(cell, tint[..., i][use], tall * wide) for i in range(3)], -1).reshape(tall, wide, 3)
    count = np.bincount(cell, minlength=tall * wide).reshape(tall, wide, 1).astype(float); flat = total.sum((0, 1)) / count.sum(); need = use.sum() / tall / wide / 6
    near = lambda a: sum(np.pad(a, ((1, 1), (1, 1), (0, 0)), 'edge')[1 + i:1 + i + tall, 1 + j:1 + j + wide] * w for i, j, w in ((0, 0, .4), (1, 0, .1), (-1, 0, .1), (0, 1, .2), (0, -1, .2)))
    t, c = total, count
    for _ in range(24): t2, c2 = near(t), near(c); few = c < need; t, c = np.where(few, t2, t), np.where(few, c2, c)
    t, c = near(t), near(c); out = (t + flat * need * .02) / (c + need * .02)
    y, z = np.clip(row - .5, 0, tall - 1), np.clip(col - .5, 0, wide - 1); y0, z0 = y.astype(int), z.astype(int); y1, z1 = np.minimum(y0 + 1, tall - 1), np.minimum(z0 + 1, wide - 1); fy, fz = (y - y0)[..., None], (z - z0)[..., None]
    return (out[y0, z0] * (1 - fz) + out[y0, z1] * fz) * (1 - fy) + (out[y1, z0] * (1 - fz) + out[y1, z1] * fz) * fy


def slopes(ground, lat, radius):
    """How much each dot faces the light, from the upper left."""
    step = 2 * np.pi * radius / ground.shape[1]
    east = (np.roll(ground, -1, 1) - np.roll(ground, 1, 1)) / (2 * step * np.maximum(.15, np.cos(np.radians(lat)))); north = -np.gradient(ground, axis=0) / step
    return east * .7 - north * .7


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
    bodies = json.loads((LAB / 'terrain/index.json').read_text())['bodies']; known = {b[0]: b for b in json.loads((ROOT / 'src/map.json').read_text())['bodies']}
    for name, m in bodies.items():
        w = 2048 if 'hi' in m else 1024; lon, lat = grid(w); z = heights(m); alt = sample(z, lon - m['yaw'], lat); low, high = float(z.min()), float(z.max())
        sea = alt <= 0 if m.get('sea') and low < -1 else np.zeros_like(alt, bool)
        if sea.any(): low_land = 0
        else: low_land = low
        # Spread the colors by how common a height is, so that a few peaks don't leave the rest one shade.
        land = np.sort(alt[~sea]); rank = np.interp(alt, land[::97], np.linspace(0, 1, len(land[::97])))
        x = .5 * rank + .5 * np.clip((alt - low_land) / (high - low_land), 0, 1)
        pic = picture(known[name][1])
        if pic is not None:
            tint = sample(pic, lon - m['yaw'], lat); water = tint[sea].mean(0) if sea.any() else None; color = table(tint, x, lat, ~sea)
        else: color = ramp(x, [rgb(c) for c in NYX[0]]); water = rgb(NYX[1])
        if sea.any(): deep = np.clip(alt / low, 0, 1)[..., None]; color = np.where(sea[..., None], np.asarray(water) * (1.05 - .2 * deep), color)
        lit = slopes(np.where(sea, 0, alt), lat, known[name][8]); lit /= max(1e-9, np.percentile(abs(lit[~sea]), 96))
        color = color * (1 + .42 * np.clip(lit, -1.4, 1.4))[..., None]
        mean = color.mean(); color = color * min(1.9, max(1, 118 / mean)) # dark bodies are lifted, to be readable beside a game
        lo, la = grid(w // 2); small = sample(np.maximum(z, 0) if sea.any() else z, lo - m['yaw'], la); base = 0 if sea.any() else low
        save(name, color, (small - base) / (high - base) * 255); index[name] = [round(base), round(high), m['yaw'], round(float(np.percentile(abs(slopes(small, la, known[name][8])[small > base]), 96)), 5)]
    for name in ('Stanton2', 'Stanton3', 'Pyro5'): # a gas giant and a city planet, without a height map
        lon, lat = grid(256); rows = picture(known[name][1]).mean(1)
        blur = np.exp(-(np.arange(-24, 25) / 9) ** 2); blur /= blur.sum(); rows = np.stack([np.convolve(np.pad(rows[:, i], 24, 'edge'), blur, 'valid') for i in range(3)], -1); 
        color = np.stack([np.interp(90 - lat, np.linspace(0, 180, len(rows)), rows[:, i]) for i in range(3)], -1); color *= min(max(1, 118 / color.mean()), 235 / color.max())
        save(name, color, np.zeros((64, 128))); index[name] = [0, 0, -85.23 if name == 'Pyro5' else 0, 1]
    (OUT / 'index.json').write_text(json.dumps(index, separators=(',', ':')) + '\n')


main()
