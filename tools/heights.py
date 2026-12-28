"""Adds ship heights to src/ships.js, for the angled drawing on the Ship overview page: python tools/heights.py [cache folder]

The outlines in src/ships.js are flat. This measures how tall each ship is along its length and across its width, from the plain
side and front views on fleetyards.net, and keeps only those numbers. Each ship line gets, after its two outlines:
height, side, front. Height is in the units of the outline. Side goes from nose to tail and front from port to starboard, in
STEPS steps of two letters, the lowest and the highest point, from A (the ship's lowest) to / (its highest).
Needs Pillow and numpy. Run it again after adding a ship.
"""
import io, json, re, sys, tempfile, urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import numpy as np
from PIL import Image

FILE = Path(__file__).resolve().parent.parent / 'src/ships.js'
CACHE = Path(sys.argv[1] if len(sys.argv) > 1 else Path(tempfile.gettempdir()) / 'ship-views')
API, STEPS = 'https://api.fleetyards.net', 40
LETTERS = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/'


def fetch(url):
    # Some links name the website instead of the API, which serves the same files.
    url = url.replace('https://fleetyards.net/', API + '/')
    with urllib.request.urlopen(urllib.request.Request(url, headers={'User-Agent': 'ship-heights'}), timeout=60) as r: return r.read()


def models():
    all, page = {}, 1
    while True:
        items = json.loads(fetch(f'{API}/v1/models?perPage=100&page={page}'))['items']
        for m in items:
            if m.get('scIdentifier'): all[plain(m['scIdentifier'].lower())] = m
        if len(items) < 100: return all
        page += 1


def plain(name): return '_'.join(p for p in name.split('_') if p not in ('gs', 'pu', 'ai', 'uee'))


def view(m, kind):
    file = CACHE / f"{m['slug']}.{kind}.webp"
    if not file.exists():
        CACHE.mkdir(parents=True, exist_ok=True); file.write_bytes(fetch(m['media'][kind]['mediumUrl']))
    solid = np.asarray(Image.open(file).convert('RGBA'))[:, :, 3] > 100
    rows, cols = np.flatnonzero(solid.any(1)), np.flatnonzero(solid.any(0))
    return solid[rows[0]:rows[-1] + 1, cols[0]:cols[-1] + 1]


def profile(solid):
    """The lowest and highest point in each step, from 0 to 1. Medians, so one antenna doesn't raise a whole step."""
    h, w = solid.shape
    has, top, low = solid.any(0), solid.argmax(0), h - 1 - solid[::-1].argmax(0)
    out = []
    for i in range(STEPS):
        a, b = i * w // STEPS, max(i * w // STEPS + 1, (i + 1) * w // STEPS)
        c = np.flatnonzero(has[a:b]) + a
        out.append((1 - (np.median(low[c]) + 1) / h, 1 - np.median(top[c]) / h) if len(c) else out[-1] if out else (.4, .6))
    return ''.join(LETTERS[round(float(v) * 63)] for pair in out for v in pair)


def size(path):
    """Width and length of an outline, whose steps are all relative after the first point of each part."""
    x = y = 0; xs, ys = [], []
    for cmd, numbers in re.findall(r'([Mlz])([^Mlz]*)', path):
        n = [float(v) for v in re.findall(r'-?\d*\.?\d+', numbers)]
        for i in range(0, len(n), 2):
            x, y = (n[i], n[i + 1]) if cmd == 'M' and i == 0 else (x + n[i], y + n[i + 1])
            xs.append(x); ys.append(y)
    return max(xs) - min(xs), max(ys) - min(ys)


if __name__ == '__main__':
    lines, known, jobs = FILE.read_text(encoding='utf-8').split('\n'), models(), []
    for i, line in enumerate(lines):
        if not line.startswith("['"): continue
        ids, hull, inner = re.findall(r"'([^']*)'", line)[:3]
        m = next((known[plain(n)] for n in ids.split(' ') if plain(n) in known), None)
        if m: jobs.append((i, ids, hull, inner, m))
        else: print('no views for', ids)

    def measure(job):
        i, ids, hull, inner, m = job
        side, front = view(m, 'portView'), view(m, 'frontView')[:, ::-1]  # seen from the front, port is on the right
        wide, long = size(hull)
        a, b = side.shape[0] / side.shape[1] * long, front.shape[0] / front.shape[1] * wide
        if abs(a - b) > .15 * max(a, b): print(f'{ids}: side says {a:.0f} tall, front says {b:.0f}')
        return i, f"['{ids}','{hull}','{inner}',{round(a)},'{profile(side)}','{profile(front)}'],"

    with ThreadPoolExecutor(8) as pool:
        for i, line in pool.map(measure, jobs): lines[i] = line
    FILE.write_text('\n'.join(lines), encoding='utf-8', newline='\n')
    print(len(jobs), 'ships measured')
