"""Draws the ships of the Ship overview page and adds them to src/ships.js: python tools/ships.py [cache folder]

Each ship is our own shape and our own drawing. The plain top, front and side views on fleetyards.net are used for their
silhouettes only: where all three overlap is a solid close to the ship's size and outline. That solid is seen from behind and
above, inside the shield ring, and drawn with a few lines and shades. No picture or model of the game is copied.

Each ship line gets, after its two outlines: 1 if the drawing is the right half to be mirrored, then hull, shade, light, lines,
ribs and rim. Coordinates are half units of the page's scene. TILT, AWAY and FIT must match the page.
Needs Pillow, numpy, scipy, scikit-image and opencv-python-headless. Run it again after adding a ship; it takes a few minutes.
"""
import json, os, re, sys, tempfile, urllib.request
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import cv2
import numpy as np
from PIL import Image
from scipy.ndimage import distance_transform_edt as distance
from skimage.morphology import skeletonize

FILE = Path(__file__).resolve().parent.parent / 'src/ships.js'
CACHE = Path(sys.argv[1] if len(sys.argv) > 1 else Path(tempfile.gettempdir()) / 'ship-views')
API = 'https://api.fleetyards.net'
TILT, AWAY, FIT = np.radians(29), 560, 76  # camera angle and distance; ships taller than FIT are drawn smaller
BOX, PIXELS, PAD = (-138, -76, 276, 170), 4, 40  # the part of the scene that is drawn, pixels for one unit, margin in pixels
C, S = np.cos(TILT), np.sin(TILT)


def fetch(url):
    # Some links name the website instead of the API, which serves the same files.
    url = url.replace('https://fleetyards.net/', API + '/')
    with urllib.request.urlopen(urllib.request.Request(url, headers={'User-Agent': 'ship-drawings'}), timeout=60) as r: return r.read()


def plain(name): return '_'.join(p for p in name.split('_') if p not in ('gs', 'pu', 'ai', 'uee'))


def models():
    found, page = {}, 1
    while True:
        items = json.loads(fetch(f'{API}/v1/models?perPage=100&page={page}'))['items']
        for m in items:
            if m.get('scIdentifier'): found[plain(m['scIdentifier'].lower())] = m
        if len(items) < 100: return found
        page += 1


def silhouette(m, kind):
    file = CACHE / f"{m['slug']}.{kind}.webp"
    if not file.exists():
        CACHE.mkdir(parents=True, exist_ok=True); file.write_bytes(fetch(m['media'][kind]['mediumUrl']))
    solid = np.asarray(Image.open(file).convert('RGBA'))[:, :, 3] > 100
    rows, cols = np.flatnonzero(solid.any(1)), np.flatnonzero(solid.any(0))
    return solid[rows[0]:rows[-1] + 1, cols[0]:cols[-1] + 1]


def field(solid, unit):
    """Distance to the edge in ship units, negative inside, without aerials, slits and rivets under about one unit."""
    r = max(3, round(1.1 / unit)); disc = lambda n: cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (n, n))
    m = np.pad(solid, PAD).astype(np.uint8)
    m = cv2.morphologyEx(cv2.morphologyEx(m, cv2.MORPH_CLOSE, disc(2 * r + 1)), cv2.MORPH_OPEN, disc(r | 1)) > 0
    return cv2.GaussianBlur(((distance(~m) - distance(m)) * unit).astype(np.float32), (0, 0), max(1.5, .5 / unit))


def sample(f, r, c):
    r, c = np.clip(r, 0, f.shape[0] - 1.001), np.clip(c, 0, f.shape[1] - 1.001)
    i, j, g, w = r.astype(int), c.astype(int), f.ravel(), f.shape[1]; u, v, k = r - i, c - j, i * w + j
    return (g[k] * (1 - v) + g[k + 1] * v) * (1 - u) + (g[k + w] * (1 - v) + g[k + w + 1] * v) * u


def smooth_max(a, b):
    h = np.clip(.5 + .5 * (a - b), 0, 1)
    return b + (a - b) * h + h * (1 - h)


class Ship:
    """x is to starboard, y to the nose and z up. The longest side is 200 units, as in the outlines."""
    def __init__(self, top, front, side):
        same = lambda m: (m & m[:, ::-1]).sum() / (m | m[:, ::-1]).sum()
        self.even = bool(min(same(top), same(front)) > .93)
        if self.even: top, front = top | top[:, ::-1], front | front[:, ::-1]
        self.u = 200 / max(top.shape); self.long, self.wide = top.shape[0] * self.u, top.shape[1] * self.u
        self.uf, self.us = self.wide / front.shape[1], self.long / side.shape[1]
        self.tall = front.shape[0] * self.uf; self.uz = self.tall / side.shape[0]; self.fit = min(1, FIT / self.tall)
        self.top, self.front, self.side = field(top, self.u), field(front, self.uf), field(side, self.us)

    def edge(self, x, y, z):
        a = sample(self.top, (self.long / 2 - y) / self.u + PAD, (x + self.wide / 2) / self.u + PAD)
        b = sample(self.front, (self.tall / 2 - z) / self.uf + PAD, (x + self.wide / 2) / self.uf + PAD)
        c = sample(self.side, (self.tall / 2 - z) / self.uz + PAD, (self.long / 2 - y) / self.us + PAD)
        return smooth_max(smooth_max(a, b), c)


def look(ship):
    """What the camera sees: where it hits the ship, how far away that is, which way the surface faces and where it is."""
    w, h = BOX[2] * PIXELS, BOX[3] * PIXELS
    px, py = np.meshgrid((np.arange(w) + .5) / PIXELS + BOX[0], (np.arange(h) + .5) / PIXELS + BOX[1])
    ray = np.stack([px / AWAY, C - py / AWAY * S, -S - py / AWAY * C]); ray /= np.linalg.norm(ray, axis=0)
    eye = np.array([0, -AWAY * C, AWAY * S]) / ship.fit
    t = np.full(px.shape, (AWAY - 150) / ship.fit); hit = np.zeros(px.shape, bool); going = np.arange(px.size)
    for _ in range(110):
        if not len(going): break
        d = ship.edge(*(eye[i] + t.flat[going] * ray[i].flat[going] for i in range(3))); on = d < .06
        hit.flat[going[on]] = True; t.flat[going] += np.maximum(d * .95, .05) * ~on
        going = going[~on & (t.flat[going] < (AWAY + 150) / ship.fit)]
    at = [eye[i] + t * ray[i] for i in range(3)]
    way = lambda a, b, c: ship.edge(at[0] + a, at[1] + b, at[2] + c) - ship.edge(at[0] - a, at[1] - b, at[2] - c)
    n = np.stack([way(.5, 0, 0), way(0, .5, 0), way(0, 0, .5)], -1)
    return hit, t * ship.fit, n / (np.linalg.norm(n, axis=-1, keepdims=True) + 1e-9), at


def trace(thin):
    """Follows a drawing one pixel wide and gives its lines."""
    left, lines = set(map(tuple, np.argwhere(thin))), []
    near = lambda p: [q for a, b in ((0, 1), (1, 0), (0, -1), (-1, 0), (1, 1), (1, -1), (-1, 1), (-1, -1)) if (q := (p[0] + a, p[1] + b)) in left]

    def walk(p):
        line = [p]; left.discard(p)
        while n := near(line[-1]):
            if len(line) > 4:  # go straight on where lines cross
                d = np.subtract(line[-1], line[-5]); n.sort(key=lambda q: -np.dot(np.subtract(q, line[-1]), d) / np.hypot(*np.subtract(q, line[-1])))
            line.append(n[0]); left.discard(n[0])
        return [(c, r) for r, c in line]

    for p in sorted(p for p in left if len(near(p)) == 1):
        if p in left: lines.append(walk(p))
    while left: lines.append(walk(min(left)))
    return lines


def path(lines, closed, slack):
    d = ''
    for line in lines:
        p = cv2.approxPolyDP(np.array(line, np.float32).reshape(-1, 1, 2), slack, closed)[:, 0]
        p = np.round((p + .5) / PIXELS * 2 + np.array(BOX[:2]) * 2).astype(int); p = p[np.r_[True, (np.diff(p, axis=0) != 0).any(1)]]
        if len(p) > (2 if closed else 1): d += 'M%d %dl' % tuple(p[0]) + ' '.join('%d %d' % tuple(q) for q in np.diff(p, axis=0)) + ('z' if closed else '')
    return d.replace(' -', '-')


def shapes(mask, least=60):
    found, _ = cv2.findContours(mask.astype(np.uint8), cv2.RETR_CCOMP, cv2.CHAIN_APPROX_NONE)
    return [c[:, 0] for c in found if cv2.contourArea(c) > least]


def rim(mask, middle):
    """The outline as open lines, without the cut down the middle of a half ship."""
    out = []
    for c in shapes(mask):
        p = [tuple(q) for q in c]; cut = [q[0] == middle for q in p]
        if not any(cut): out.append(p + [p[0]]); continue
        k = cut.index(True); p = p[k:] + p[:k] + [p[k]]; run = []
        for a, b in zip(p, p[1:]):
            if a[0] == middle == b[0]: out.append(run); run = []
            else: run = (run or [a]) + [b]
        out.append(run)
    return [r for r in out if len(r) > 1]


def draw(m):
    top = np.rot90(silhouette(m, 'topView'), -1)  # nose up
    ship = Ship(top, silhouette(m, 'frontView')[:, ::-1], silhouette(m, 'portView'))  # seen from the front, port is on the right
    hit, far, n, at = look(ship); shape, middle = hit.shape, hit.shape[1] // 2
    light = np.clip(n @ np.array([0, -.35, .94]), 0, 1); light[~hit] = 0; light = cv2.medianBlur((light * 255).astype(np.uint8), 9)
    # Lines go where the distance jumps and where the surface bends sharply.
    depth = np.where(hit, far, 900.); soft = np.stack([cv2.GaussianBlur(n[..., i] * hit, (0, 0), 1.2) for i in range(3)], -1)
    soft /= np.linalg.norm(soft, axis=-1, keepdims=True) + 1e-9; lines = np.zeros(shape, bool)
    for axis in (0, 1):
        step = lambda a, k: np.roll(a, k, axis)
        lines |= (np.abs(step(depth, -1) - step(depth, 1)) > 3.2) & (np.abs(step(depth, -3) + step(depth, 3) - 2 * depth) > 2.5)
        lines |= 1 - (step(soft, -3) * step(soft, 3)).sum(-1) > .22
    shrink = lambda k: cv2.erode(hit.astype(np.uint8), np.ones((k, k))) > 0
    lines = cv2.morphologyEx((lines & shrink(5)).astype(np.uint8), cv2.MORPH_CLOSE, np.ones((5, 5))) > 0
    keep = np.ones(shape, bool)
    if ship.even: keep[:, :middle] = False
    # A few faint ribs across and along the hull show how it curves.
    free = (n[..., 2] > .35) & shrink(9) & ~(cv2.dilate(lines.astype(np.uint8), np.ones((7, 7))) > 0); step, ribs = 22 / ship.fit, []
    for v, axis in ((at[1], 0), (np.abs(at[0]), 1)):
        k = np.floor(v / step + .5); ribs += trace(skeletonize((k != np.roll(k, 1, axis)) & (np.abs(v - np.roll(v, 1, axis)) < step / 3) & free) & keep)
    return [int(ship.even), path(shapes(hit & keep), True, 1.6), path(shapes((light > 150) & keep, 90), True, 2.2), path(shapes((light > 215) & keep, 90), True, 2.2),
            path([l for l in trace(skeletonize(lines) & keep) if len(l) > 16], False, 1.7), path([l for l in ribs if len(l) > 24], False, 1.5), path(rim(hit & keep, middle if ship.even else -1), False, 1.6)]


if __name__ == '__main__':
    lines, known, jobs = FILE.read_text(encoding='utf-8').split('\n'), models(), []
    for i, line in enumerate(lines):
        if not line.startswith("['"): continue
        ids, hull, inner = re.findall(r"'([^']*)'", line)[:3]
        m = next((known[plain(n)] for n in ids.split(' ') if plain(n) in known), None)
        if m: jobs.append((i, f"['{ids}','{hull}','{inner}'", m))
        else: print('no views for', ids)
    with ProcessPoolExecutor(os.cpu_count()) as pool:
        for (i, start, m), drawn in zip(jobs, pool.map(draw, [j[2] for j in jobs])):
            lines[i] = start + ',' + str(drawn[0]) + ''.join(f",'{d}'" for d in drawn[1:]) + '],'
    FILE.write_text('\n'.join(lines), encoding='utf-8', newline='\n')
    print(len(jobs), 'ships drawn')
