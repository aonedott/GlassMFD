"""Draws src/planets/*.webp, the relief maps on the star map's globes: python tools/planets.py <starorg-lab folder> <sc-fleet-starmap-data folder> <VerseTime folder>

Heights come from the public/terrain files of https://github.com/voidput/starorg-lab. The maps are drawn here from those
numbers: hill shading, seas, and patches of color. No picture from the game is copied. What is measured from the pictures on the
game's own star map, as kept at https://github.com/elios134/sc-fleet-starmap-data, is each body's main colors and how much of
each there is at every latitude and height. Our own noise then decides where the patches go. Pyro V isn't there and some seas are
without water, so those bodies use the pictures at https://github.com/dydrmr/VerseTime instead. The picture of Nyx I doesn't fit its terrain, so its colors are picked by eye.

Each file holds the map, 2:1 with north up and longitude -180 at the left edge, then under it the heights in a strip half as wide.
Longitudes are those of src/map.json. src/planets/index.json has, for each body: its lowest and highest point in meters, how far
its own zero meridian is turned from that, and how steep its hills are, so that the page can shade a player's own picture.
"""
import json, sys
from pathlib import Path
import numpy as np
from PIL import Image

LAB, GAME, TIME, ROOT = Path(sys.argv[1]) / 'public', Path(sys.argv[2]) / 'planets', Path(sys.argv[3]) / 'textures/bodies', Path(__file__).resolve().parent.parent
OUT = ROOT / 'src/planets'
NYX = ['#46663a', '#6f8147', '#9a8a58', '#a98f6c', '#b7a68b', '#f0f2f3'], '#2c5f9e' # low to high, then sea
WET = {'Hurston', 'microTech', 'Clio', 'Euterpe', 'Bloom', 'Pyro IV', 'Pyro V', 'Daymar'} # better in VerseTime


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
    """The picture, turned so that column 0 is the body's own zero meridian."""
    p = GAME / (name.lower().replace(' ', '') + '.webp')
    if name not in WET: a = np.asarray(Image.open(p).convert('RGB'), dtype=np.float64); return np.roll(a, a.shape[1] // 4, 1)
    return np.asarray(Image.open(TIME / (name.lower() + '.webp')).convert('RGB'), dtype=np.float64)


def noise(lon, lat, size, seed, octaves=6):
    """Smooth noise on the ball, as evenly spread shares from 0 to 1. size: how many patches fit across the ball's radius."""
    la, lo = np.radians(lat), np.radians(lon); p = np.stack([np.cos(la) * np.cos(lo), np.cos(la) * np.sin(lo), np.sin(la)], -1) * size + seed * 17.3
    def one(p):
        c = np.floor(p).astype(np.int64); f = p - c; f = f * f * (3 - 2 * f); out = 0
        for i in range(8):
            d = np.array([i & 1, i >> 1 & 1, i >> 2]); q = c + d
            h = (q[..., 0] * 374761393 + q[..., 1] * 668265263 + q[..., 2] * 2147483647 + seed * 974711) & 0xffffffff; h = ((h ^ (h >> 13)) * 1274126177) & 0xffffffff
            out = out + ((h ^ (h >> 16)) & 0xffff) / 65535 * np.prod(np.where(d, f, 1 - f), -1)
        return out
    bend = np.stack([one(p * .9 + k) for k in (5.2, 9.7, 31.4)], -1) - .5; total = 0
    for o in range(octaves): total = total + one((p + bend * 1.6) * 2 ** o + o * 7.1) * .56 ** o
    order = np.sort(total.ravel()[::61]); return np.interp(total, order, np.linspace(0, 1, len(order)))


def palette(tint, count=7):
    """The main colors of a picture, in an order where neighbors look alike."""
    rng = np.random.default_rng(1); dots = tint.reshape(-1, 3)[rng.integers(0, tint.shape[0] * tint.shape[1], 20000)]; mid = dots[rng.integers(0, len(dots), 1)]
    for _ in range(count - 1): mid = np.vstack([mid, dots[np.argmax(((dots[:, None] - mid) ** 2).sum(-1).min(1) * rng.random(len(dots)))]])
    for _ in range(25): near = ((dots[:, None] - mid) ** 2).sum(-1).argmin(1); mid = np.stack([dots[near == i].mean(0) if (near == i).any() else mid[i] for i in range(count)])
    left, path = list(range(count)), []; at = int(mid.sum(1).argmin())
    while left: left.remove(at); path.append(at); at = min(left, key=lambda i: ((mid[i] - mid[path[-1]]) ** 2).sum()) if left else 0
    return mid[path]


def patches(tint, x, lat, use, share, tall=18, wide=6):
    """Colors in patches: for each band of latitude and height, the picture's main colors in the amounts they have there, placed by our own noise."""
    main = palette(tint[use][None] if use.any() else tint); count = len(main); kind = np.empty(x.shape, np.int8)
    for i in range(0, len(x), 64): kind[i:i + 64] = ((tint[i:i + 64, :, None] - main) ** 2).sum(-1).argmin(-1)
    row, col = np.clip((90 - lat) / 180 * tall, 0, tall - 1e-6), np.clip(x * wide, 0, wide - 1e-6)
    cell = (row.astype(int) * wide + col.astype(int))[use]; have = np.bincount(cell * count + kind[use], minlength=tall * wide * count).reshape(tall, wide, count).astype(float)
    rows = have.sum(1, keepdims=True); have += rows / rows.sum(-1, keepdims=True) * use.sum() / tall / wide / 12 # thin cells follow their latitude
    have /= have.sum(-1, keepdims=True)
    y, z = np.clip(row - .5, 0, tall - 1), np.clip(col - .5, 0, wide - 1); y0, z0 = y.astype(int), z.astype(int); y1, z1 = np.minimum(y0 + 1, tall - 1), np.minimum(z0 + 1, wide - 1); fy, fz = (y - y0)[..., None], (z - z0)[..., None]
    mix = (have[y0, z0] * (1 - fz) + have[y0, z1] * fz) * (1 - fy) + (have[y1, z0] * (1 - fz) + have[y1, z1] * fz) * fy
    end = np.cumsum(mix, -1); soft = .012; out = 0
    for i in range(count):
        low = end[..., i - 1] if i else -1; high = end[..., i] if i < count - 1 else 2
        out = out + (np.clip((share - low) / soft + .5, 0, 1) * np.clip((high - share) / soft + .5, 0, 1))[..., None] * main[i]
    return out


def rich(color, much=1.3):
    """Stronger colors at the same brightness. Greys stay grey."""
    grey = (color * [.3, .59, .11]).sum(-1, keepdims=True); return np.clip(grey + (color - grey) * much, 0, 255)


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
        sea = alt <= 0 if m.get('sea') and low < -1 and name != 'Pyro3' else np.zeros_like(alt, bool)
        if sea.any(): low_land = 0
        else: low_land = low
        # Spread the colors by how common a height is, so that a few peaks don't leave the rest one shade.
        land = np.sort(alt[~sea]); rank = np.interp(alt, land[::97], np.linspace(0, 1, len(land[::97])))
        x = .5 * rank + .5 * np.clip((alt - low_land) / (high - low_land), 0, 1)
        share = noise(lon, lat, 2.6, sum(map(ord, name)))
        if name != 'Nyx1':
            pic = picture(known[name][1])
            tint = sample(pic, lon - m['yaw'], lat); water = np.median(tint[sea], 0) if sea.any() else None; color = patches(tint, x, lat, ~sea, share)
        else: color = ramp(np.clip(x + (share - .5) * .5, 0, 1), [rgb(c) for c in NYX[0]]); water = rgb(NYX[1])
        if sea.any(): deep = np.clip(alt / low, 0, 1)[..., None]; color = np.where(sea[..., None], np.asarray(water) * (1.05 - .2 * deep), color)
        lit = slopes(np.where(sea, 0, alt), lat, known[name][8]); lit /= max(1e-9, np.percentile(abs(lit[~sea]), 96))
        color = color * (1 + .42 * np.clip(lit, -1.4, 1.4))[..., None]
        color = rich(color); mean = color.mean(); color = color * min(1.9, max(1, 118 / mean)) # dark bodies are lifted, to be readable beside a game
        lo, la = grid(w // 2); small = sample(np.maximum(z, 0) if sea.any() else z, lo - m['yaw'], la); base = 0 if sea.any() else low
        save(name, color, (small - base) / (high - base) * 255); index[name] = [round(base), round(high), m['yaw'], round(float(np.percentile(abs(slopes(small, la, known[name][8])[small > base]), 96)), 5)]
    for name in ('Stanton2', 'Stanton3', 'Pyro5'): # two gas giants and a city planet, without a height map
        lon, lat = grid(1024); seed = sum(map(ord, name)); pic = picture(known[name][1]); none = np.zeros_like(lat)
        if name == 'Stanton3':
            color = patches(sample(pic, lon, lat), none, lat, none == 0, noise(lon, lat, 9, seed)); fine = noise(lon, lat, 40, seed + 1, 3)
            blocks = np.minimum(abs((lon / 7.5) % 1 - .5), abs((lat / 7.5) % 1 - .5)) < .035; color = color * (.8 + .4 * fine)[..., None] * np.where(blocks, .8, 1)[..., None]
            color = np.where((fine > .93)[..., None], [226, 142, 84], color) # city lights
        else: # bands, stirred a little
            rows = pic.mean(1)
            if name == 'Stanton2': rows = rows * .5 + np.asarray(Image.open(TIME / 'crusader.webp').convert('RGB'), dtype=np.float64).mean(1) * .5 # deep bands of one, clouds of the other
            bend = (noise(lon, lat, 3, seed, 3) - .5) * 5 + (noise(lon, lat, 9, seed + 1, 3) - .5) * 1.6; color = np.stack([np.interp(90 - lat + bend, np.linspace(0, 180, len(rows)), rows[:, i]) for i in range(3)], -1)
            color = color * (.9 + .2 * noise(lon, lat * 6, 5, seed + 2, 4))[..., None]
        color = rich(color, 1.45 if name == 'Stanton3' else 1.3); color *= min(max(1, 124 / color.mean()), 1.9)
        save(name, color, np.zeros((256, 512))); index[name] = [0, 0, -85.23 if name == 'Pyro5' else 0, 1]
    (OUT / 'index.json').write_text(json.dumps(index, separators=(',', ':')) + '\n')


main()
