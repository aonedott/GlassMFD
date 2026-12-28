#!/usr/bin/env python3
"""Makes src/power.js, the power figures of every ship and of the parts that fit it, from the Star Citizen Wiki's unpacked game data.

    git clone --depth 1 https://github.com/StarCitizenWiki/scunpacked-data somewhere
    python3 tools/power.py somewhere

It reads ships.json and items.json there. Run it again after a game patch. It works out each ship's stock output and signatures from
its parts, the way src/index.html does, and stops if one doesn't come out as in ships.json. That goes for SCM only: for NAV the figures
there count the quantum drive twice and the shields, which NAV turns off.
"""
import collections, json, math, pathlib, re, subprocess, sys

data = pathlib.Path(sys.argv[1])
ships = json.loads((data / 'ships.json').read_text('utf-8'))
items = {i['className'].lower(): i for i in json.loads((data / 'items.json').read_text('utf-8'))}
build = subprocess.run(['git', '-C', str(data), 'log', '-1', '--format=%s'], capture_output=True, text=True).stdout.strip()
half_up = lambda x: math.floor(x + .5)
KINDS = {'PowerPlant': 'plant', 'WeaponGun': 'weapons', 'Shield': 'shields', 'QuantumDrive': 'quantum', 'Radar': 'radar', 'LifeSupportGenerator': 'life', 'Cooler': 'cooler',
         'TractorBeam': 'tractor', 'TowingBeam': 'tow', 'WeaponMining': 'mining', 'SalvageHead': 'salvage', 'QuantumInterdictionGenerator': 'snare'}
# Parts made for tests, stations, capital ships of the story or a paint job. They stay out of the lists, unless a ship has one from the factory.
ODD = re.compile('template|test|dummy|lowpoly|securitynetwork|fake|bengal|gen2|_sm_te|fps_balance|default|pirate|resistgas|piercing|mpuv|_pdc_|cleanair|_mr0|shark|collector|'
                 'cutlass_steel|_atls|banu_energy|aagun|_mounted_|_turret|javelin|mauler|_idris_m', re.I)


def network(item):
    return (item.get('stdItem') or {}).get('ResourceNetwork') or {}


def numbers(item):
    """Fewest pips, most pips, EM, what it gives (output of a power plant, cooling of a cooler) and IR."""
    state = (network(item).get('States') or [{}])[0]
    rate, share = next(((d.get('Rate') or 0, d.get('MinimumFraction') or 0) for d in state.get('Deltas') or [] if d.get('Resource') == 'Power' and d['Type'] != 'Generation'), (0, 0))
    most = rate if item['type'] == 'WeaponGun' else half_up(rate)
    least = 0 if item['type'] == 'WeaponGun' else max(1, min(most, half_up(rate * share))) if most else 0
    gives, sign = network(item).get('Generation') or {}, state.get('Signature') or {}
    return [least, most, sign.get('EM') or 0, gives.get('Power') or gives.get('Coolant') or 0, sign.get('IR') or 0]


def tags(owner, key):
    return {t.lstrip('$') for t in owner.get(key) or []}


def walk(ports, outer=None):
    for p in ports:
        yield p, outer
        for value in p.values():
            if isinstance(value, list) and value and isinstance(value[0], dict) and 'HardpointName' in value[0]:
                yield from walk(value, p)


# ---- the parts ----
parts, place = {k: [] for k in KINDS.values()}, {}
flying = [s for s in ships if (s.get('Power') or {}).get('GenerationSegments')]
stock = {p['ClassName'].lower() for s in flying for p, _ in walk(s['Loadout']) if p.get('ClassName')}
def odd(item):
    name = item.get('name') or 'PLACEHOLDER'
    big = item['size'] > (7 if item['type'] == 'WeaponGun' else 3)
    return bool('PLACEHOLDER' in name or big or ODD.search(item['className']) or item['type'] == 'WeaponGun' and item['subType'] != 'Gun')
seen = {}
for item in sorted(items.values(), key=lambda i: (odd(i), i['size'], i.get('grade') or 9, i.get('name') or '', len(i['className']), i['className'])):
    kind = KINDS.get(item['type'])
    if not kind or odd(item) and item['className'].lower() not in stock:
        continue
    about = (item.get('stdItem') or {}).get('DescriptionData') or {}
    name = item.get('name') if 'PLACEHOLDER' not in (item.get('name') or 'PLACEHOLDER') else 'Built-in'
    need = tags(item.get('stdItem') or {}, 'RequiredTags')
    # A gun has no grade. Its kind stands there instead, such as Laser Cannon.
    sort = about.get('Item Type', '') if kind == 'weapons' else 'ABCD'[item['grade'] - 1] + ' ' + about['Class'] if about.get('Class') and 0 < item.get('grade', 0) < 5 else ''
    row = [re.sub('_SCItem$', '', item['className']), name, item['size'], sort, *numbers(item)]
    same = (kind, name, item['size'], *row[4:])
    if same in seen and (odd(item) or not need):  # the same part under another name in the files, such as a gun with a paint job
        place[item['className'].lower()] = seen[same]
        continue
    if odd(item) or need:
        row.append('!' if odd(item) else ' '.join(sorted(need)))
    place[item['className'].lower()] = len(parts[kind])
    seen.setdefault(same, len(parts[kind]))
    parts[kind].append(row)


# ---- the ships ----
def slots(ship):
    """[kind, least size, largest size, stock part or -1, how many, 1 if it can't be changed, tags], in the order of the files.
    A slot with tags takes only parts that ask for tags, and only if it has all of theirs."""
    rows, own = [], {t.lstrip('$') for t in ship.get('PortTags') or []}
    for p, outer in walk(ship['Loadout']):
        made = (p.get('Type') or '').split('.')[0]
        takes = {t['Type']: t.get('SubTypes') or [] for t in p.get('CompatibleTypes') or []}
        kind = KINDS.get(made) or (KINDS.get(next((t for t in takes if t in KINDS), '')) if not p.get('ClassName') else None)
        if not kind:
            continue
        gun = kind == 'weapons'
        if gun and (not made and 'Gun' not in takes.get('WeaponGun', []) or made and items[p['ClassName'].lower()]['subType'] == 'Rocket' and 'Gun' not in takes.get('WeaponGun', [])):
            continue
        fixed = not p.get('Editable')
        if not made and (fixed or kind in ('tractor', 'tow', 'mining', 'salvage', 'snare')):
            continue
        low, high = p.get('MinSize') or 0, p.get('MaxSize') or 0
        if gun and outer and outer.get('Editable') and any(t['Type'] == 'WeaponGun' for t in outer.get('CompatibleTypes') or []):
            high = max(high, outer.get('MaxSize') or 0)  # without its gimbal the mount takes a gun of its own size
        if made:
            size = items[p['ClassName'].lower()]['size']
            low, high = min(low, size), max(high, size)
        low = max(low, high - 1)  # a few ports say they take any size
        rows.append([kind, low, high, place[p['ClassName'].lower()] if made else -1, 1, int(fixed), '' if fixed or not tags(p, 'RequiredTags') else ' '.join(sorted(tags(p, 'RequiredTags') | tags(p, 'PortTags') | own))])
    needed = {k: {t for r in parts[k] if len(r) > 9 for t in r[9].split()} for k in parts}
    out = []
    for r in rows:
        r[6] = ' '.join(t for t in r[6].split() if t in needed[r[0]])
        twin = next((o for o in out if o[:4] + o[5:] == r[:4] + r[5:]), None)
        if twin:
            twin[4] += 1
        else:
            out.append(r)
    return [r[:5] if not r[5] and not r[6] else r[:6] if not r[6] else r for r in out]


def figures(ship, rows, guns, shields):
    """Output and signatures of the stock ship, worked out like loadout() in src/index.html."""
    fitted = {k: [parts[k][r[3]] for r in rows if r[0] == k and r[3] >= 0 for _ in range(r[4])] for k in parts}
    plants, coolers = fitted['plant'], fitted['cooler']
    total = sum(half_up(p[7] / len(plants) + p[2] * (len(plants) - 1)) for p in plants)
    on = fitted['shields'] if shields < 0 else fitted['shields'][:shields]
    need = sum(p[5] for p in fitted['weapons'])
    gun = min(1, guns / need) if need and guns else 1
    add = lambda i, *kinds: sum(p[i] for k in kinds for p in (on if k == 'shields' else fitted[k]))
    gear = ('radar', 'life', 'tractor', 'tow', 'mining', 'salvage', 'snare')
    run = add(5, 'cooler', *gear) + need * gun + thrust(ship)[1]
    signs = []
    for more in ('shields', 'quantum'):
        load = run + (add(5, 'shields') if more == 'shields' else 0)
        em = add(6, 'plant') / total * load + add(6, 'cooler', 'radar', 'life', 'snare', more) + add(6, 'weapons') * gun
        heat = load + add(5, *gear, more) + (thrust(ship)[1] if wheels(ship) else 0)
        signs += [add(8, 'cooler') * heat / (add(7, 'cooler') or 1), em]
    return total, signs


def wheels(ship):
    return half_up(ship['Power']['UsedSegmentsGrouped'].get('WheeledController') or 0)


def thrust(ship):
    for p, _ in walk(ship['Loadout']):
        if (p.get('Type') or '').startswith('FlightController'):
            n = numbers(items[p['ClassName'].lower()])
            if n[1]:
                return n[:2]
    return [1, wheels(ship)] if wheels(ship) else [0, 0]


def blades(ship):
    """1 for a TSB flight blade, 2 for a PHB one, 3 for both. They take the same power as the standard blade."""
    for p, _ in walk(ship['Loadout']):
        if (p.get('Type') or '').startswith('FlightController') and p.get('Editable'):
            fit = tags(p, 'RequiredTags') | tags(p, 'PortTags')
            mine = [i for i in items.values() if i['type'] == 'FlightController' and tags(i.get('stdItem') or {}, 'RequiredTags') & fit]
            assert all(numbers(i)[:2] in ([0, 0], thrust(ship)) for i in mine), ship['ClassName']
            return sum(n for n, end in ((1, '_SPD'), (2, '_HND')) if any(i['className'].endswith(end) for i in mine))
    return 0


same = {}
for ship in flying:
    rows, pools, armor = slots(ship), ship.get('PowerPools') or {}, (ship.get('Armor') or {}).get('SignalMultipliers') or {}
    pool = lambda kind: (pools.get(kind) or {}).get('Size', -1)
    guns, shields = max(pool('WeaponGun'), 0), pool('Shield')
    em, ir = armor.get('Electromagnetic', 1), armor.get('Infrared', 1)
    total, signs = figures(ship, rows, guns, shields)
    if total != ship['Power']['GenerationSegments']:
        sys.exit(f"{ship['ClassName']}: {total} pips, not {ship['Power']['GenerationSegments']}")
    # The files leave out the shields of ground vehicles.
    if ship['Power']['UsedSegmentsGrouped'].get('Shield') or not any(r[0] == 'shields' for r in rows):
        for name, mine in zip(('IrShields', 'EmShields'), (signs[0] * ir, signs[1] * em)):
            if abs(mine - (ship['Emission'].get(name) or 0)) > max(8, mine * .005):
                sys.exit(f"{ship['ClassName']}: {name} {mine:.0f}, not {ship['Emission'].get(name)}")
    row = [guns, shields, thrust(ship) + [blades(ship)], em, ir, max((ship.get('CrossSection') or {'X': 0}).values()), rows]
    same.setdefault(json.dumps(row, separators=(',', ':'), ensure_ascii=False), []).append(ship['ClassName'].lower())
lines = sorted((' '.join(sorted(names)), row) for row, names in same.items())
short = lambda x: json.dumps(x, separators=(',', ':'), ensure_ascii=False)
out = pathlib.Path(__file__).resolve().parent.parent / 'src' / 'power.js'
out.write_text(f'''// Power figures of each ship and of the parts that fit it, for the Power page. Made by tools/power.py from the Star Citizen Wiki's
// unpacked game data, build {build}. The numbers are facts from the game, which belongs to Cloud Imperium Games.
// PARTS: [name in the game's files, name, size, grade and class or kind of gun, fewest pips, most pips, EM, what it gives (pips of a power
// plant, cooling of a cooler), IR, the tags its slot must have, or ! for a part that only comes with its ship].
// Each line of STOCK: class names in the game, then [pips the weapons can take together, shield generators that can run at once or -1 for all,
// thrusters [least, most, flight blades: 1 TSB, 2 PHB, 3 both], EM and IR multipliers of the armor, cross-section,
// slots [[kind, smallest size, largest size, stock part or -1, how many, 1 if it can't be changed, tags], ...]]. A slot with tags
// takes only parts that have tags too, and only if it has all of theirs.
const POWER_BUILD = {json.dumps(build.split('-')[0])}, PARTS = {{
''' + ',\n'.join(f'{k}: [\n' + ',\n'.join(map(short, rows)) + ']' for k, rows in parts.items()) + '\n}, STOCK = [\n' + ',\n'.join(f"['{names}',{row}]" for names, row in lines) + '\n];\n', 'utf-8')
print(len(lines), 'lines for', sum(map(len, same.values())), 'ships,', {k: len(v) for k, v in parts.items()}, out.stat().st_size, 'bytes')
