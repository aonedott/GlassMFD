"""Makes src/guide.json, what the star map's guide says about planets and places, and adds places src/map.json is missing:

    python tools/guide.py <starorg-lab folder> <uex folder>

- https://github.com/voidput/starorg-lab (MIT): planet facts, services, landing pads, law and ores from the game's files.
- https://uexcorp.space (its API may be used in any project): what each shop sells and for how much, as reported by players.
  Answers are kept in <uex folder>; empty it to fetch new prices.

What neither source gives stays out, and the page says it isn't known. Run it again after a game patch.
"""
import json, math, re, sys, time, urllib.request
from collections import Counter, defaultdict
from pathlib import Path

LAB, UEX, ROOT = Path(sys.argv[1]) / 'public', Path(sys.argv[2]), Path(__file__).resolve().parent.parent
API = 'https://api.uexcorp.uk/2.0/'


def load(p): return json.loads(Path(p).read_text(encoding='utf-8'))
def small(o): return json.dumps(o, ensure_ascii=False, separators=(',', ':'))


def uex(name):
    file = UEX / (re.sub(r'\W+', '_', name) + '.json')
    if not file.exists():
        UEX.mkdir(parents=True, exist_ok=True)
        with urllib.request.urlopen(urllib.request.Request(API + name, headers={'User-Agent': 'guide-builder/1.0', 'Accept': 'application/json'}), timeout=60) as r: file.write_bytes(r.read())
        time.sleep(.6)  # it allows 120 requests a minute
    return load(file).get('data') or []


lab, sites, chart = load(LAB / 'map.json'), load(LAB / 'map-sites.json'), load(ROOT / 'src/map.json')
locs = {l['id'].strip(): l for l in lab['locations']}

# ---------- places the map doesn't have yet ----------
SITES = {'cave': 'cave', 'derelict': 'derelict', 'bunker': 'bunker', 'outpost': 'outpost', 'science': 'science', 'security': 'security', 'hab': 'hab', 'farm': 'farm', 'mining': 'mining',
         'logistics': 'logistics', 'compound': 'compound', 'camp': 'camp', 'probe': 'probe', 'meteorite': 'meteorite', 'survey': 'survey', 'cache': 'cache', 'construction': 'construction',
         'terraformer': 'terraformer', 'graveyard': 'graveyard', 'memorial': 'poi', 'other': 'poi'}  # 'empty' is unoccupied ground
places = chart['places']; by_id = {p[0].strip(): p for p in places if p[0]}; around = defaultdict(list)
for p in places: around[p[4]].append(p)
added, pads, armistice, holders = Counter(), {}, set(), {}
def add(row): places.append(row); around[row[4]].append(row); by_id[row[0]] = row; added[row[3], row[2]] += 1

for body, v in sites['bodies'].items():
    system = re.match('[A-Z][a-z]+', body).group()
    for s in v['sites']:
        if s['c'] not in SITES: continue
        id = f"{body}:{s['id']}"; near = [p for p in around[body] if math.dist(p[5:8], s['loc']) < 300 and (not p[0] or s.get('g') or p[1] == s['n'])]
        if id not in by_id:
            if near and not near[0][0]: near[0][0] = id; by_id[id] = near[0]  # it was there without an id
            elif near: id = near[0][0].strip()
            else: add([id, 'Unnamed site' if s['n'] == 'Location' else re.sub(r' \d+$', '', s['n'].replace(' (occupied)', ', occupied')) if s.get('g') else s['n'], SITES[s['c']], system, body, *s['loc']])
        if s.get('pad'): pads[id] = s['pad']
        if s.get('az'): armistice.add(id)
        if s.get('fac'): holders[id] = s['fac']

for id, l in locs.items():
    if id in by_id or 'IasiPlatform' in id or id in ('AsteroidCluster_Nyx_Glaciem', 'AsteroidCluster_MiningBase_Nyx_Glaciem', 'AsteroidCluster_MiningBase_Nyx_Keeger'): continue  # event stages and templates
    kind = {'lagrange': 'lagrange', 'asteroid': 'cluster', 'outpost': 'derelict' if 'drlct' in id else 'outpost', 'jump': 'poi'}.get(l['k'])
    body = l.get('tw') if l.get('loc') else None; at = l.get('loc') or l.get('pos')
    if not kind or not at: continue
    if any(math.dist(p[5:8], at) < 300 for p in around[body]): continue
    if kind == 'lagrange' and any(p[2] == 'station' and p[3] == l['s'] and math.dist(p[5:8], at) < 1e8 for p in around[None]): continue  # the station there has its name
    name = l['n']
    if name in ('QV Breaker Station', 'QV Extraction Station'): kind = 'mining'
    add([id, name, kind, l['s'], body, *[round(x) for x in at]])

chart['places'] = places
(ROOT / 'src/map.json').write_text('{"about":' + small(chart['about']) + ',\n"bodies":[\n' + ',\n'.join(map(small, chart['bodies'])) + '\n],\n"places":[\n' + ',\n'.join(map(small, places)) + '\n]}\n', encoding='utf-8')
print('added', sum(added.values()), dict(added))

# ---------- facts ----------
TYPES = [  # what the game's own id for a place says it is
    (r'^RR_JP_', 'Gateway station'), (r'^RR_.*_LEO$', 'Orbital station'), (r'^RR_', 'Rest stop'), (r'DistributionCentre', 'Distribution center'), (r'_UGF_|_UGF|hideout', 'Underground facility'),
    (r'EMShelter', 'Emergency shelter'), (r'FOB_Abandoned', 'Abandoned forward base'), (r'DrugLab', 'Drug lab'), (r'PrisonMine', 'Prison'), (r'Security_?Post|SecurityCenter', 'Security post'),
    (r'HurdynMining|_Shubin_|ArcCorp_?(Mining_)?Area|IndyMiner|_mng_', 'Mining outpost'), (r'Hydro', 'Research outpost'), (r'IndyFarm|_frm_', 'Farm'), (r'Junksite|JunkSite|_scrp_', 'Scrapyard'),
    (r'_trdpst_|_tsrpst_', 'Trading post'), (r'_hmstd_', 'Homestead'), (r'_dpt_', 'Depot'), (r'Stash', 'Stash'), (r'ShippingHub', 'Shipping hub'), (r'MiningBase|Rockcracker|QVExtraction', 'Asteroid mining base')]
NOTES = [  # by name, in our own words
    (r'^Onyx Facility', 'Abandoned research facility of Associated Sciences & Development. Missions give the quantum marker for it.'),
    (r'^Farro Data Center', 'Supports the science facilities of Associated Sciences & Development in the area.'),
    (r'^Lazarus Transport Hub', 'Transport center that takes Associated Sciences & Development staff to the Lazarus lab.'),
    (r'^Lazarus Complex', 'Research site of Associated Sciences & Development.'),
    (r' PAF-', 'Decommissioned Platform Alignment Facility, used to aim an orbital laser platform.'), (r' OLP$', 'Orbital laser platform. The PAF sites with the same name aim it.'),
    (r'^Area18$', 'Landing zone of ArcCorp.'), (r'^Lorville$', "Landing zone of Hurston, and Hurston Dynamics' company city."), (r'^New Babbage$', 'Landing zone of microTech.'), (r'^Orison$', 'Landing zone of Crusader, on platforms high in its clouds.'),
    (r'^Klescher', 'Where players serve their time after being caught with a CrimeStat.'), (r'^Levski$', "Home of the People's Alliance, inside the asteroid Delamar."), (r'^Grim HEX$', 'Station in an old asteroid mining habitat by Yela, outside the law.')]
LAW = {'UEE': 'UEE', 'HurstonDynamics': 'Hurston Dynamics', 'CrusaderIndustries': 'Crusader Industries', 'ArcCorp': 'ArcCorp', 'Microtech': 'microTech', 'KlescherPrison': 'Klescher prison', 'PeoplesAlliance': "People's Alliance",
       'RoughAndReady': 'Rough & Ready', 'CitizensForProsperity': 'Citizens for Prosperity', 'HeadHunters': 'Headhunters', 'XenoThreat': 'XenoThreat', 'UnclaimedSpace': 'Unclaimed space'}
HOLD = {'citizensforpyro': 'Citizens for Prosperity', 'headhunters': 'Headhunters', 'outcasts': 'Outlaws', 'privatesecurity': 'Private security', 'xenothreat': 'XenoThreat'}
AIR = {**dict.fromkeys(['Stanton1', 'Stanton3', 'Stanton4', 'Pyro3'], 'Breathable'), 'Stanton2': 'Breathable high up, where Orison floats', 'Pyro6': 'Breathable, harmful over time', 'Pyro2': 'Carbon monoxide, sources disagree',
       **dict.fromkeys(['Stanton1a', 'Stanton1b', 'Stanton1c', 'Stanton1d', 'Stanton2a', 'Stanton2b', 'Stanton4a', 'Stanton4b', 'Stanton4c', 'Pyro1', 'Pyro4', 'Pyro5a', 'Pyro5b', 'Pyro5c', 'Pyro5d', 'Pyro5e', 'Pyro5f'], 'Not breathable')}
TEXT = {
    'Stanton1': 'Rocky world stripped by the mines and weapons plants of its owner, Hurston Dynamics. The air is polluted and most of the native life is gone.',
    'Stanton1a': 'Hot, hazy moon with toxic air.', 'Stanton1b': 'Scorching moon with toxic sulfur air. The Klescher prison is here.', 'Stanton1c': 'Cold, dry moon with toxic air.', 'Stanton1d': 'Cool moon with thin, toxic air.',
    'Stanton2': 'Gas giant with no ground to land on. Crusader Industries builds ships on platforms floating in its upper clouds.',
    'Stanton2a': 'Volcanic moon with dormant volcanoes, geysers and very thin air.', 'Stanton2b': 'Desert moon with toxic air and dust storms that cut visibility.', 'Stanton2c': 'Icy, rocky moon inside an asteroid ring. Grim HEX is hidden in that ring.',
    'Stanton3': 'A city that covers almost the whole planet: factories, offices and homes owned by ArcCorp.', 'Stanton3a': 'Icy moon with Shubin Interstellar mines and ArcCorp security posts.', 'Stanton3b': 'Small moon with ArcCorp mining areas and processing centers.',
    'Stanton4': 'Cold planet of snow, forests and lakes. A terraforming mistake left thick clouds, which suits the computing company that owns it.',
    'Stanton4a': 'Freezing moon with strong winds, low clouds and ground fog.', 'Stanton4b': 'Freezing moon of oceans, icebergs and snowy mountains.', 'Stanton4c': 'The coldest moon of Stanton: frozen seas, ice sheets and scattered islands.',
    'Pyro1': 'Scorched world closest to the star, with crushing air, strong winds and lightning.', 'Pyro2': 'Dry, mined-out world named after the carbon monoxide in its air. Outlaws settled here.',
    'Pyro3': 'Cold, rocky world and once a mining hub, now home to outlaws, squatters and former miners.', 'Pyro4': 'Knocked out of its own path long ago. It now circles Pyro V and is slowly falling towards it.',
    'Pyro5': 'Gas giant with green and yellow bands, and the largest planet in Pyro. There is no ground to land on.', 'Pyro5a': 'Dried-out moon with deep canyons and old riverbeds.', 'Pyro5b': 'Bitterly cold moon with thick air and lakes of hydrocarbons.',
    'Pyro5c': 'Heavily cratered moon with a streak of obsidian across the south.', 'Pyro5e': 'Moon with a yellow-black crust rich in iron and sulfur.', 'Pyro5f': 'Cold moon, rich in carbon and little else.',
    'Pyro6': 'Frigid, barely livable world at the edge of the system. Ruin Station orbits it.', 'Nyx1': 'Newly terraformed planet, open since Alpha 5.0, with settlements, farms, mines and guild halls across eight regions.'}
AMENITY = {'Commodity Trading - Freight Elevator': 'Freight elevator', 'Commodity Trading - Loading Dock': 'Loading dock', 'Vehicle Services': 'Repair, refuel and rearm', 'Buy Ship Items and Weapons': 'Ship parts and weapons', 'Buy Armor': 'Armor',
           'Buy Clothing': 'Clothing', 'Buy Weapons': 'Personal weapons', 'Buy Vehicles': 'Ships for sale', 'Rent Vehicles': 'Ship rental', 'Buy and Rent Vehicles': 'Ships for sale and rent', 'Food Court': 'Food', 'Docking': 'Docking port'}
def first(table, s): return next((t for r, t in table if re.search(r, s)), None)
def kept(d): return {k: v for k, v in d.items() if v not in (None, '', [], 0)}

services = [AMENITY.get(a, a) for a in lab['amenities']]
bodies = {}
for b in chart['bodies']:
    l = locs.get(b[0]);
    if not l or b[2] == 'star': continue
    f, air = l.get('body') or {}, (l.get('body') or {}).get('atmo') or {}; ores = defaultdict(dict); plants = []
    for p in lab['mining']['providers']:
        if p.get('at') != b[0]: continue
        for r in p['rows']: ores[r['kind']].setdefault(lab['mining']['ores'][r['ores'][0][0]]['n'], r.get('tier') or '')
        plants += [h['n'] for h in p.get('harv', [])]
    rank = ['Legendary', 'Epic', 'Rare', 'Uncommon', 'Common', '']
    bodies[b[0]] = kept({'text': TEXT.get(b[0]), 'air': AIR.get(b[0]), 'g': f.get('g') and round(f['g'] / 9.81, 2), 'day': b[10] and round(b[10], 2), 'bar': air.get('p'), 'temp': air.get('T') and round(air['T'] - 273.15), 'sky': air.get('h'),
        'qt': air.get('qAlt'), 'law': LAW.get(l.get('jur')), 'regions': [r['n'] for r in sites['bodies'].get(b[0], {}).get('regions', [])], 'plants': sorted(set(plants)),
        **{k: sorted(ores[n].items(), key=lambda o: (rank.index(o[1]), o[0])) for n, k in (('ship', 'ship'), ('vehicle', 'roc'), ('hand', 'hand'))}})

facts = {}
for id, p in by_id.items():
    l = locs.get(id, {})
    f = kept({'type': None if p[2] in ('city', 'cluster', 'jump', 'lagrange') else first(TYPES, id), 'note': first(NOTES, p[1]), 'has': sorted(set(l.get('am', []))), 'law': LAW.get(l.get('jur')), 'by': HOLD.get(l.get('aff')) or holders.get(id),
              'safe': 1 if l.get('arm') or id in armistice else None, 'jam': 1 if l.get('jam') else None, 'pad': pads.get(id)})
    if f: facts[p[0]] = f

# ---------- shops ----------
old = {t['id']: t for t in lab['uex']['terminals']}
terms = {t['id']: t for t in uex('terminals')}
SPOT = ('id_space_station', 'id_outpost', 'id_city', 'id_poi'); votes = defaultdict(Counter)
def keys(t): return [(k, t[k]) for k in SPOT if t.get(k)]
for i, t in terms.items():
    if (old.get(i, {}).get('at') or '').strip() in by_id:
        for k in keys(t): votes[k][old[i]['at'].strip()] += 1
plain = lambda s: re.sub('[^a-z0-9]|station$', '', re.sub(r' \(\w+\)$', '', s or '').lower().replace('centre', 'center'))  # UEX adds "Station" and the system to some names
names = {}
for p in places: names.setdefault((p[3], plain(p[1])), []).append(p[0])
def where(t):
    a = old.get(t['id'], {}).get('at')
    if a and a.strip() in by_id: return by_id[a.strip()][0]
    for k in keys(t):
        if votes[k]: return by_id.get(votes[k].most_common(1)[0][0], [None])[0]
    for n in ('space_station_name', 'outpost_name', 'city_name', 'poi_name'):
        hit = names.get((t.get('star_system_name'), plain(t.get(n))), [])
        if t.get(n) and len(hit) == 1: return hit[0]

rows = defaultdict(list); index = {}; groups = []; groupof = []
def good(name, group):
    if (name, group) not in index:
        if group not in groups: groups.append(group)
        index[name, group] = len(index); groupof.append(groups.index(group))
    return index[name, group]
RENAME = {'Attachments': 'Weapon attachments', 'Guns': 'Ship guns', 'Turrets': 'Ship turrets', 'Module': 'Ship modules', 'Container': 'Containers', 'Surface': 'Flair', 'Vehicles': 'Ships and vehicles'}
section = {c['id']: f"{c['section']}: {c['name'].lower()}" if c['section'] in ('Armor', 'Clothing', 'Data') else RENAME.get(c['name'], c['name']) for c in uex('categories')}
dates, newest = [], Counter()
YEAR = time.time() - 365 * 86400  # older reports say little about today's prices
def sell(file, name, group, buy='price_buy', out='price_sell'):
    for r in uex(file):
        b, s = round(r.get(buy) or 0), round(r.get(out) or 0) if out else 0
        if (b > 0 or s > 0) and r['id_terminal'] in terms and r.get(name) and (r.get('date_modified') or 0) > YEAR: rows[r['id_terminal']].append((good(r[name].strip(), group(r)), b, s)); dates.append(r.get('date_modified') or 0); newest[r['id_terminal']] = max(newest[r['id_terminal']], dates[-1])
sell('items_prices_all', 'item_name', lambda r: section.get(r.get('id_category'), 'Other'))
sell('commodities_prices_all', 'commodity_name', lambda r: 'Commodities, per SCU')
sell('commodities_raw_prices_all', 'commodity_name', lambda r: 'Raw materials, per SCU')
sell('vehicles_purchases_prices_all', 'vehicle_name', lambda r: 'Ships and vehicles', out=None)
sell('vehicles_rentals_prices_all', 'vehicle_name', lambda r: 'Ships to rent', 'price_rent', None)
sell('fuel_prices_all', 'commodity_name', lambda r: 'Fuel, per SCU', out=None)

day = lambda s: time.strftime('%Y-%m-%d', time.gmtime(s))
shops, lost = defaultdict(list), []
for i, l in rows.items():
    t = terms[i]; at = where(t)
    if t.get('is_available_live') == 0: continue
    if not at: lost.append(t.get('fullname') or t['name']); continue
    shop = re.sub(r' - .*$', '', t['name']).strip(); shop = 'Trade terminal' if plain(shop) == plain(by_id[at.strip()][1]) else shop
    shops[at].append([shop, day(newest[i]), [x for r in sorted(set(l)) for x in r]])
for l in shops.values(): l.sort(key=lambda s: s[0].lower())
print('shops', sum(map(len, shops.values())), 'at', len(shops), 'places,', len(index), 'goods; no place on the map for', len(lost), sorted(set(lost)))

# Players' reports on services fill in what the game's files leave out.
PADS = {'XS', 'S', 'M', 'L', 'XL'}
for file, key in (('space_stations', 'id_space_station'), ('outposts', 'id_outpost'), ('cities', 'id_city'), ('poi', 'id_poi')):
    for r in uex(file):
        if r.get('is_available_live') == 0: continue
        c = votes.get((key, r['id'])); hit = names.get((r.get('star_system_name'), plain(r.get('name'))), [])
        id = by_id.get(c.most_common(1)[0][0], [None])[0] if c else hit[0] if len(hit) == 1 else None
        if not id: continue
        f = facts.setdefault(id, {}); sizes = [s for s in re.split(r'[,\s]+', r.get('pad_types') or '') if s in PADS]
        if sizes: f['pads'] = sorted(set(sizes), key=['XS', 'S', 'M', 'L', 'XL'].index)
        extra = [n for k, n in (('has_refinery', 'Refinery'), ('has_cargo_center', 'Cargo center'), ('has_clinic', 'Clinic'), ('has_food', 'Food'), ('has_refuel', 'Refuel'), ('has_repair', 'Repair'), ('has_docking_port', 'Docking port'), ('has_freight_elevator', 'Freight elevator'), ('has_loading_dock', 'Loading dock')) if r.get(k)]
        have = {services[a] for a in f.get('has', [])}
        extra = [n for n in extra if n not in have and not (n in ('Refuel', 'Repair') and 'Repair, refuel and rearm' in have) and not (n == 'Clinic' and 'Hospital' in have)]
        if extra: f['told'] = extra
        if not f: del facts[id]

out = {'about': 'Facts from StarOrg Lab (MIT, Copyright (c) 2026 voidput). Shops, prices and some services from UEX (https://uexcorp.space), reported by players. See THIRD-PARTY.md in github.com/aonedott/GlassMFD',
       'build': lab['build'], 'prices': day((UEX / 'terminals.json').stat().st_mtime), 'services': services, 'groups': groups}
text = small(out)[:-1]
for name, table in (('bodies', bodies), ('places', facts), ('shops', dict(sorted(shops.items())))):
    text += f',\n"{name}":{{\n' + ',\n'.join(small(k) + ':' + small(v) for k, v in table.items()) + '\n}'
goods = [None] * len(index)
for (n, g), i in index.items(): goods[i] = n
text += ',\n"goods":' + small(goods) + ',\n"goodGroup":' + small(groupof) + '}\n'
(ROOT / 'src/guide.json').write_text(text, encoding='utf-8')
print('guide.json', len(text) // 1024, 'KB; newest report', day(max(dates)) if dates else '-', '; facts for', len(facts), 'places')
