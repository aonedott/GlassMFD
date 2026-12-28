"""Makes src/mining.js, the rocks listed on the Mining page: python tools/mining.py <starorg-lab folder>

Reads the "mining" part of public/map.json in https://github.com/voidput/starorg-lab (MIT license), which comes from the game's files.
Each place is [id, name, system, rocks] with its most common rocks first, and each rock is
[kind, signature, rarity, ores], with its main ore first and each ore as [name, least %, most %].
"""
import json, sys
from pathlib import Path

LAB, ROOT = Path(sys.argv[1]) / 'public', Path(__file__).resolve().parent.parent
KINDS, TIERS = ['ship', 'vehicle', 'hand'], ['Common', 'Uncommon', 'Rare', 'Epic', 'Legendary']


def place_name(name):
    """The files put some areas in groups, such as Lagrange points (A), and don't say which area is in which group."""
    return name.replace(' (', ', group ').rstrip(')')


chart = json.loads((LAB / 'map.json').read_text(encoding='utf-8'))
data = chart['mining']
places = []
for p in data['providers']:
    rocks, seen = [], set()
    order = lambda r: (KINDS.index(r['kind']), -(r.get('share') or 0), TIERS.index(r['tier']) if r.get('tier') else 0)
    for r in sorted(p['rows'], key=order):
        main = sorted(r['ores'], key=lambda o: -o[2])
        key = (r['kind'], r['sig'], main[0][0])
        if key in seen: continue  # the same rock on another kind of ground
        seen.add(key)
        rocks.append([KINDS.index(r['kind']), r['sig'], r.get('tier', ''), [[data['ores'][o]['n'], round(a), round(b)] for o, a, b in main]])
    places.append([p['key'], place_name(p['place']), p.get('s') or '', rocks])

lines = ',\n'.join(json.dumps(p, ensure_ascii=False, separators=(',', ':')) for p in places)
note = '// Rocks per place, made by tools/mining.py from StarOrg Lab (MIT, Copyright (c) 2026 voidput, see THIRD-PARTY.md in github.com/aonedott/GlassMFD).\n'
(ROOT / 'src/mining.js').write_text(f"{note}const ROCKS = {{ build: '{chart['build']}', places: [\n{lines}\n] }};\n", encoding='utf-8', newline='\n')
print(len(places), 'places,', sum(len(p[3]) for p in places), 'rocks')
