#!/usr/bin/env python3
"""Makes src/power.js, the stock power figures of every ship, from the Star Citizen Wiki's unpacked game data.

    git clone --depth 1 https://github.com/StarCitizenWiki/scunpacked-data somewhere
    python3 tools/power.py somewhere

It reads ships.json and items.json there. Run it again after a game patch.
"""
import json, math, pathlib, subprocess, sys

data = pathlib.Path(sys.argv[1])
ships = json.loads((data / 'ships.json').read_text('utf-8'))
items = {i['className'].lower(): i for i in json.loads((data / 'items.json').read_text('utf-8'))}
build = subprocess.run(['git', '-C', str(data), 'log', '-1', '--format=%s'], capture_output=True, text=True).stdout.strip()
half_up = lambda x: math.floor(x + .5)


def network(name):
    return (items.get(name.lower(), {}).get('stdItem') or {}).get('ResourceNetwork') or {}


def pips(name):
    """The fewest pips a part runs on, and the most it takes."""
    for state in (network(name).get('States') or [])[:1]:
        for d in state.get('Deltas') or []:
            if d.get('Resource') == 'Power' and d.get('Type') != 'Generation':
                most = half_up(d.get('Rate') or 0)
                return [max(1, min(most, half_up((d.get('Rate') or 0) * (d.get('MinimumFraction') or 0)))), most] if most else None


def line(ship):
    power, systems = ship.get('Power') or {}, ship['Systems']
    if not power.get('GenerationSegments'):
        return None
    ports = lambda kind: [p['ClassName'] for p in (systems.get(kind) or {}).get('Ports', [])]
    parts = lambda kind: [p for p in map(pips, ports(kind)) if p]
    pools, used, emission = ship.get('PowerPools') or {}, power.get('UsedSegmentsGrouped') or {}, ship.get('Emission') or {}
    pool = lambda kind: (pools.get(kind) or {}).get('Size', -1)
    plants = {}
    for name in ports('PowerPlants'):
        item = items[name.lower()]
        label = item['name'] if item.get('name') and 'PLACEHOLDER' not in item['name'] else 'Built-in'
        plants[label] = plants.get(label, 0) + 1
    need = math.ceil((used.get('WeaponGun') or 0) - .001)
    size = max(pool('WeaponGun'), 0) or need
    thrust = parts('FlightControllers')
    if not thrust and used.get('WheeledController'):
        thrust = [[1, half_up(used['WheeledController'])]]
    shields = parts('Shields')
    fed = len(shields) if pool('Shield') < 0 else min(pool('Shield'), len(shields))
    coolers = []
    for name in ports('Coolers'):
        p = pips(name)
        if p:
            coolers.append(p + [half_up((network(name).get('Generation') or {}).get('Coolant') or 0)])
    extra = [[key, half_up(used[name])] for name, key in (
        ('TractorBeam', 'tractor'), ('TowingBeam', 'tow'), ('WeaponMining', 'mining'), ('SalvageHead', 'salvage'),
        ('QuantumInterdictionGenerator', 'snare')) if half_up(used.get(name) or 0)]
    signs = [emission.get(k) or 0 for k in ('IrShields', 'EmShields', 'IrQuantum', 'EmQuantum')]
    return [power['GenerationSegments'], [[n, name] for name, n in plants.items()], [min(need, size), size] if need and size else 0, thrust[0] if thrust else 0,
            [fed, shields] if shields else 0, sum(p[1] for p in parts('QuantumDrives')), parts('Radars'), parts('LifeSupport'), coolers, extra,
            signs + [max((ship.get('CrossSection') or {'X': 0}).values())]]


same = {}
for ship in ships:
    row = line(ship)
    if row:
        same.setdefault(json.dumps(row, separators=(',', ':'), ensure_ascii=False), []).append(ship['ClassName'].lower())
rows = sorted((' '.join(sorted(names)), row) for row, names in same.items())
out = pathlib.Path(__file__).resolve().parent.parent / 'src' / 'power.js'
out.write_text(f'''// Stock power figures of each ship, for the Power page. Made by tools/power.py from the Star Citizen Wiki's unpacked game data,
// build {build}. The numbers are facts from the game, which belongs to Cloud Imperium Games.
// Each line: class names in the game, then [pips the power plants give together, [[how many, power plant], ...],
// weapons [needed, pool], thrusters [least, most], shields [generators that can run at once, [[least, most], ...]], quantum drive,
// radars, life support, coolers [least, most, coolant], other gear, [IR and EM in SCM, IR and EM in NAV, cross-section]].
const POWER_BUILD = {json.dumps(build.split('-')[0])}, STOCK = [
''' + ',\n'.join(f"['{names}',{row}]" for names, row in rows) + '\n];\n', 'utf-8')
print(len(rows), 'lines for', sum(len(n) for n in same.values()), 'ships,', out.stat().st_size, 'bytes')
