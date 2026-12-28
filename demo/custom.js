// The player's own pages: buttons and readouts picked from a list and arranged on a grid. The hub keeps them, so every
// paired device has them like any other page. This file loads before the script in index.html and uses its helpers,
// so nothing in here may touch those until that script calls in. One tap is always one action: there are no macros.
const custom = (() => {
  const pages = new Map(); // id: { id, name, tag, cols, items: [{ id, x, y, w, h, label }] }, with places and sizes in cells
  const MOST = 40, PAGES_MOST = 20, GAP = 8, ROWS = 6; // items on a page, pages, pixels between cells, rows a page always has
  let version, standard; // the hub's count of changes, and the app's own pages; both unset with a hub that keeps no pages
  let edit = null; // while a page is being changed on this device: { id, board, picked, undo }

  /* ---------- readouts ---------- */
  // id: [name, width, height, kind, what it shows, and for a gauge the level that counts as low]
  // value and text give [text, unit], state gives [text, lit], gauge gives 0 to 1, html gives markup, mount builds its own.
  const cut = t => { const k = t.lastIndexOf(' '); return k < 0 ? [t] : [t.slice(0, k), t.slice(k + 1)] }; // "1.2 km" in its two parts
  const onOff = v => v == null ? null : [v ? 'On' : 'Off', v], yesNo = v => v == null ? null : [v ? 'Yes' : 'No', v];
  const part = f => () => F()?.state?.[f] ? [deployed(f), F().state[f] === 3] : null;
  const drawing = html => html?.match(/<svg[^]*?<\/svg>/)?.[0]; // only the picture out of a standard page
  const me = () => S.actor?.state, body = f => () => ratio(S.actor?.vitals?.[f]), air = () => S.actor?.environment, pc = () => S.game?.debug, jump = () => V()?.quantum_travel;
  const decoys = t => () => S.weapons && [num(S.weapons.countermeasures.filter(c => c.type === t).reduce((a, c) => a + c.amount, 0))];
  const trip = f => () => S.log?.now ? f(S.log.now) : null; // the trip so far, from the hub's log
  const LEVELS = ['', 'up', 'warn', 'bad']; // how a warning's level looks
  const READOUTS = {
    Flight: {
      speed: ['Speed', 2, 1, 'value', () => I() && fast(I().speed)],
      heading: ['Heading', 1, 1, 'value', () => I()?.heading == null ? null : [String(Math.round(I().heading) % 360).padStart(3, '0') + '°']],
      tape: ['Heading tape', 4, 1, 'html', () => tape(I()?.heading)],
      ground: ['Above ground', 2, 1, 'value', () => I()?.radar_altitude ? cut(dist(I().radar_altitude)) : null],
      altitude: ['Altitude', 2, 1, 'value', () => I()?.altitude == null ? null : cut(dist(I().altitude))],
      climb: ['Climb', 1, 1, 'value', () => I() && [num(I().vertical_speed_indicator), 'm/s']],
      force: ['G-force', 1, 1, 'value', () => I()?.g_meter && [num(I().g_meter.current, 1), 'G']],
      peak: ['Peak G', 1, 1, 'value', () => I()?.g_meter && [num(I().g_meter.max, 1), 'G']],
      density: ['Air density', 1, 1, 'value', () => I() && [num(I().atmospheric_density, 2), 'kg/m³']],
      master: ['SCM or NAV', 1, 1, 'state', () => { const m = V()?.master_mode?.mode; return m ? [['', 'NAV', 'SCM', 'Stealth'][m] || '--', true] : null }],
      operator: ['Operator mode', 2, 1, 'state', () => me() && [MODES[me().operator_mode || 0] || '--', me().operator_mode > 1]],
      landed: ['Landed', 1, 1, 'state', () => yesNo(F()?.state?.is_landed)],
      gear: ['Landing gear', 1, 1, 'state', part('gear')], vtol: ['VTOL', 1, 1, 'state', part('vtol')], wings: ['Wings', 1, 1, 'state', part('transformation')]
    },
    'Fuel and boost': {
      hydrogen: ['Hydrogen', 2, 1, 'gauge', () => I()?.hydrogen_fuel], qfuel: ['Quantum fuel', 2, 1, 'gauge', () => I()?.quantum_fuel], boost: ['Boost', 2, 1, 'gauge', () => I()?.boost?.reserves]
    },
    Ship: {
      ship: ['Ship', 2, 1, 'text', () => V() && [V().name || V().class_name]],
      ring: ['Ship and shields from above', 2, 3, 'html', () => V() && drawing(shields())], scene: ['Ship and shields from behind', 4, 3, 'mount', m => mountShip(m)],
      hull: ['Hull', 2, 1, 'gauge', () => V()?.health, .4], shields: ['Shields', 2, 1, 'gauge', () => V()?.shields?.faces?.length ? V().shields.level : null],
      warn: ['Warnings', 4, 2, 'html', () => { const l = warnings.list(); return '<div class="lines now">' + (l?.length ? l.map(w => `<div class="row ${LEVELS[w.level]}"><span>${esc(w.text)}</span></div>`).join('') : `<p class="empty">${l ? 'No warnings right now.' : 'Warnings are off on this device.'}</p>`) + '</div>' }],
      lamps: ['Warning lights', 4, 1, 'html', () => '<div class="lights">' + [...LAMPS_L, ...LAMPS_R].map(lamp).join('') + '</div>'],
      systems: ['Power systems', 4, 2, 'html', () => P() && '<div class="cells">' + Object.entries({ powerplants: 'Power plant', shield_generators: 'Shields', weapons: 'Weapons', engines: 'Thrusters', coolers: 'Coolers', sensors: 'Radar', life_support: 'Life support', gravity_generators: 'Gravity' }).map(([k, n]) => `<div class="${P()[k] ? 'on' : ''}"><span>${n}</span><b>${P()[k] ? 'On' : 'Off'}</b></div>`).join('') + '</div>'],
      doors: ['Doors', 2, 1, 'state', () => { const d = V()?.doors; return d?.open_state ? [['', 'Open', 'Closed'][d.open_state] + ['', ', unlocked', ', locked'][d.lock_state || 0], d.open_state === 1] : null }],
      lit: ['Ship lights', 1, 1, 'state', () => onOff(V()?.lights_enabled)]
    },
    'Quantum drive': {
      qring: ['Drive rings', 2, 2, 'html', () => V() && drawing(quantum())],
      drive: ['Drive', 2, 1, 'state', () => jump() && [QUANTUM[jump().state] || '--', jump().state > 2]],
      dest: ['Destination', 2, 1, 'text', () => jump() && [jump().destination?.display_name || 'None set']],
      eta: ['Arrival', 1, 1, 'value', () => jump()?.eta_seconds == null ? null : [clock(jump().eta_seconds)]],
      left: ['Distance left', 1, 1, 'value', () => jump()?.remaining_distance_m == null ? null : cut(dist(jump().remaining_distance_m))],
      spool: ['Spool', 2, 1, 'gauge', () => jump()?.spool_ratio, 0], cal: ['Calibration', 2, 1, 'gauge', () => jump()?.calibration_ratio, 0]
    },
    Weapons: {
      group: ['Weapon group', 2, 1, 'text', () => S.weapons && [S.weapons.preset_name || 'None']],
      ready: ['Ready to fire', 1, 1, 'value', () => S.weapons && [num(S.weapons.weapons.filter(g => g.ready_to_fire).length), 'of ' + S.weapons.weapons.length]],
      decoys: ['Decoys', 1, 1, 'value', decoys(1)], noise: ['Noise', 1, 1, 'value', decoys(2)],
      guns: ['Weapon list', 4, 2, 'html', () => S.weapons && '<div class="lines">' + S.weapons.weapons.map(g => `<div class="row${g.ready_to_fire ? ' up' : ''}"><span>${esc(g.name)}</span><span>${g.ready_to_fire ? 'Ready' : g.is_powered ? 'Not ready' : 'Off'}</span></div>`).join('') + '</div>']
    },
    You: {
      health: ['Health', 2, 1, 'gauge', body('health')], oxygen: ['Oxygen', 2, 1, 'gauge', body('oxygen')], food: ['Food', 2, 1, 'gauge', body('hunger')], water: ['Water', 2, 1, 'gauge', body('thirst')],
      pulse: ['Pulse', 1, 1, 'value', () => S.actor?.vitals && [num(S.actor.vitals.heart_rate), 'bpm']],
      place: ['Where you are', 2, 1, 'text', () => { const l = me()?.location?.hierarchy; return l?.length ? [l[l.length - 1].display_name] : null }],
      law: ['Law', 2, 1, 'text', () => me() && [me().location?.jurisdiction?.display_name || 'None']],
      armistice: ['Armistice', 1, 1, 'state', () => yesNo(me()?.location && !!me().location.armistice_zone)],
      crime: ['CrimeStat', 1, 1, 'value', () => me() && [num(me().crime_stat || 0)]],
      balance: ['Balance', 2, 1, 'value', () => me() && [num(me().uec_balance), 'aUEC']],
      outside: ['Outside', 1, 1, 'value', () => air() && [num(air().external_temperature), '°C']],
      air: ['Air', 1, 1, 'state', () => air() && [air().breathable_atmosphere ? 'Breathable' : 'Not safe', air().breathable_atmosphere]],
      radiation: ['Radiation', 1, 1, 'value', () => air() && [num(air().ambient_radiation_rate, 2)]],
      contract: ['Contract', 4, 1, 'html', () => { const c = me()?.tracked_contract?.details; return c && `<div class="job"><b>${esc(c.title)}, ${c.objectives_completed} of ${c.objectives_total} done</b><span>${esc(c.current_objective?.text)}</span></div>` }]
    },
    'Trip and game': {
      gain: ['Profit', 2, 1, 'value', trip(t => [plus(profit(t)), 'aUEC'])], hourly: ['Profit per hour', 2, 1, 'value', trip(t => rate(t) && [rate(t), 'aUEC'])],
      earned: ['Earned', 2, 1, 'value', trip(t => [num(t.earned), 'aUEC'])], spent: ['Spent', 2, 1, 'value', trip(t => [num(t.spent), 'aUEC'])],
      played: ['Time played', 2, 1, 'value', trip(t => [span(t.seconds)])], far: ['Traveled', 2, 1, 'value', trip(t => cut(dist(t.far)))], jumps: ['Quantum trips', 2, 1, 'value', trip(t => [num(t.jumps)])],
      time: ['Clock', 1, 1, 'value', () => [new Date().toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' })]],
      fps: ['Frame rate', 1, 1, 'value', () => pc() && [num(pc().fps), 'fps']], ping: ['Ping', 1, 1, 'value', () => pc()?.network && [num(pc().network.ping_ms), 'ms']],
      server: ['Server rate', 1, 1, 'value', () => pc()?.server && [num(pc().server.fps), 'fps']], vram: ['Video memory', 2, 1, 'gauge', () => pc()?.vram?.budget_mb ? pc().vram.used_mb / pc().vram.budget_mb : null, 0],
      graph: ['Frame rate graph', 4, 1, 'html', () => pc() && drawing(perfPage())]
    },
    'Bigger panels': {
      power: ['Power columns', 4, 4, 'mount', m => mountPower(m)],
      map: ['Star map', 4, 4, 'mount', m => mountMap(m)]
    },
    Layout: { text: ['Heading', 2, 1, 'words', () => null] }
  };
  const READ = Object.assign({}, ...Object.values(READOUTS)), SMALLEST = { power: [3, 3], map: [2, 2], scene: [2, 2] };

  /* ---------- buttons ---------- */
  // The ones on the standard pages, each once, with a name that also makes sense away from its page.
  const NAMES = { v_power_set_weapons_on: 'Weapon power', v_power_set_thrusters_on: 'Thruster power', v_power_set_shields_on: 'Shield power', v_set_flight_mode: 'Flight mode', v_set_guns_mode: 'Guns mode', v_set_scan_mode: 'Scanning mode', v_set_quantum_mode: 'Quantum mode', v_set_mining_mode: 'Mining mode', v_set_salvage_mode: 'Salvage mode', v_set_refuel_mode: 'Refueling mode', v_starmap: 'Game star map', v_toggle_qdrive_engagement: 'Engage / stop jump', v_atc_request: 'Request landing' };
  const POWER = { weapons: 'Weapons', engines: 'Thrusters', shields: 'Shields' }, HOW = { up: '+', down: '−', max: 'max', min: 'min' };
  const HUB = { silence_warnings: 'Silence warnings', show_location: 'Show my location' }; // what the hub does itself
  let keys, groups; // what each button is, by its action's name; and [group, names]
  function buttons() {
    if (keys) return;
    keys = new Map(); groups = [];
    const more = { PWR: [...MAIN, ...['v_lock_all_doors', 'v_unlock_all_doors'].map(n => go(pretty(n), n))], CHAR: MINING[2].keys(), MINE: [0, 1, SALVAGE].flatMap(n => MINING[n].keys()) }; // the mining page has its own buttons for each mode
    for (const p of new Set(['FLT', 'PWR', 'WPN', 'CHAR', 'MINE', ...standard])) {
      const fresh = [...PAGES[p].keys, ...more[p] || []].filter(k => k.on && !keys.has(k.on) && keys.set(k.on, { ...k, label: NAMES[k.on] || k.label, hold: k.on === 'v_invoke_ping' ? 'Tap or hold' : k.hold }));
      if (fresh.length) groups.push([TITLES[p], fresh.map(k => k.on)]);
    }
    const priority = Object.keys(POWER).flatMap(s => Object.keys(HOW).map(h => [`power_${s}_${h}`, POWER[s] + ' ' + HOW[h]])).concat([['power_reset', 'Reset power']]);
    for (const [n, label] of priority) keys.set(n, { label, on: n });
    groups.splice(2, 0, ['Power priority', priority.map(p => p[0])]);
    for (const [n, label] of Object.entries(HUB)) keys.set(n, { label, on: n });
  }
  // Anything else the game offers right now, which depends on the ship and the game version.
  const others = () => { const known = new Set([...keys.values()].flatMap(k => [k.on, k.off])); return [...actions.values()].filter(a => !known.has(a.action_name)) };
  function what(id) {
    if (id.startsWith('key:')) {
      buttons(); const n = id.slice(4), key = keys.get(n) || { label: pretty(n), on: n, get hold() { return actions.get(n)?.holdable } };
      return { key, name: key.label, w: 1, h: 1, least: [1, 1] };
    }
    const [name, w, h, kind, show, low = .25] = READ[id] || [id, 1, 1, 'value', () => null]; // from a newer version: keep its place
    return { name, w, h, kind, show, low, least: SMALLEST[id] || [1, 1] };
  }

  /* ---------- the grid ---------- */
  const hits = (a, b) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
  const bottom = list => Math.max(0, ...list.map(i => i.y + i.h));
  // The free place closest to where an item is. There is always one, because a page can grow downwards.
  function nearest(i, taken, cols) {
    let best, near = Infinity;
    for (let y = 0; y <= bottom(taken); y++) for (let x = 0; x <= cols - i.w; x++) {
      const d = (y - i.y) ** 2 * 1.1 + (x - i.x) ** 2;
      if (d < near && !taken.some(t => hits({ ...i, x, y }, t))) { near = d; best = { x, y } }
    }
    return best;
  }
  function firstFree(i, taken, cols) { for (let y = 0; ; y++) for (let x = 0; x <= cols - i.w; x++) if (!taken.some(t => hits({ ...i, x, y }, t))) return { x, y } }
  // One item in a new place or size: whatever it covers goes to the nearest free place, and the rest stays put.
  function arrange(items, item, change, cols) {
    const first = { ...item, ...change }, out = items.map(i => i === item ? first : i), covered = out.filter(i => i !== first && hits(i, first)), taken = out.filter(i => !covered.includes(i));
    for (const c of covered) { const at = { ...c, ...nearest(c, taken, cols) }; taken.push(at); out[out.indexOf(c)] = at }
    return out;
  }
  const inOrder = (a, b) => a.y - b.y || a.x - b.x;
  // The same items in the same reading order on another number of columns.
  function reflow(items, cols) {
    const out = [];
    for (const i of [...items].sort(inOrder)) { const j = { ...i, w: Math.min(i.w, cols) }; out.push({ ...j, ...firstFree(j, out, cols) }) }
    return out;
  }
  // The hub checks that sizes and places make sense, but not that nothing overlaps.
  const tidy = p => { const out = []; for (const i of p.items) out.push(out.some(o => hits(i, o)) ? { ...i, ...nearest(i, out, p.cols) } : i); return { ...p, items: out } };
  function add(p, id, at) {
    const d = what(id), i = { id, w: Math.min(d.w, p.cols), h: d.h };
    Object.assign(i, at ? nearest({ ...i, x: Math.min(at.x, p.cols - i.w), y: at.y }, p.items, p.cols) : firstFree(i, p.items, p.cols));
    if (id === 'text') i.label = 'Heading';
    p.items.push(i); return i;
  }

  /* ---------- small helpers ---------- */
  const el = (tag, name, text) => { const e = document.createElement(tag); if (name) e.className = name; if (text != null) e.textContent = text; return e };
  const button = (text, act, name = 'act') => { const b = el('button', name, text); b.type = 'button'; b.onclick = act; return b };
  const within = (v, a, b) => Math.max(a, Math.min(b, v));
  const field = (name, input, hint) => { const l = el('label', '', name); l.append(input); if (hint) l.append(el('small', '', hint)); return l };
  const textbox = (value, most, holder = '') => { const i = el('input'); i.type = 'text'; i.maxLength = most; i.value = value; i.placeholder = holder; i.autocomplete = 'off'; return i };
  const row = (...b) => { const r = el('div', 'acts'); r.append(...b); return r };
  function popup(title, ...parts) {
    const d = el('dialog', 'popup'), s = el('div', 'stack'); if (title) s.append(el('h1', '', title)); s.append(...parts); d.append(s); document.body.append(d);
    d.addEventListener('close', () => d.remove()); d.showModal(); return d;
  }
  // A dialog with a form: ok saves, and the dialog closes either way.
  function form(title, ok, save, ...parts) {
    const f = el('form'), main = button(ok, null, 'act main'); main.type = 'submit';
    f.append(...parts, row(main, button('Cancel', () => d.close()))); f.onsubmit = e => { e.preventDefault(); d.close(); save() };
    const d = popup(title, f); return d;
  }
  // Two items on a page can only be the same when both are headings, so a count tells those apart.
  const names = list => { const seen = {}; return list.map(i => { const k = i.id + '|' + (i.label || ''); seen[k] = (seen[k] || 0) + 1; return k + '|' + seen[k] }) };

  const failed = new Set();
  function face(d, title) {
    let v; try { v = d.show?.() } catch (e) { if (!failed.has(d.name)) { failed.add(d.name); console.error('Readout ' + d.name, e) } }
    const head = `<span style="--l:${Math.max(6, title.length)}">${esc(title)}</span>`; // the lengths set the letter sizes, see .readout in the styles
    if (d.kind === 'words') return `<h2 style="--n:${Math.max(4, title.length)}">${esc(title)}</h2>`;
    if (d.kind === 'html' && v) return v;
    if (d.kind === 'gauge') return `<div class="bar${v != null && v < d.low ? ' low' : ''}">${head}<u><b style="width:${(within(v || 0, 0, 1) * 100).toFixed(2)}%"></b></u><span>${pct(v)}</span></div>`;
    const [text, more] = d.kind !== 'html' && v || ['--'], unit = d.kind === 'value' && more, long = text.length + (unit ? unit.length * .5 + .5 : 0);
    return head + `<b class="${d.kind === 'state' && more ? 'lit' : ''}" style="--n:${Math.max(4, d.kind === 'text' ? Math.min(long, 22) : long)}">${esc(text)}${unit ? `<small>${esc(unit)}</small>` : ''}</b>`;
  }

  /* ---------- keeping pages on the hub ---------- */
  const unsent = new Map(); // page id: timer, while a change still has to reach the hub
  let posts = 0;
  function save(id, wait = 400) {
    clearTimeout(unsent.get(id));
    const timer = setTimeout(async () => {
      try { const r = await api('page', pages.get(id)); posts++; if (r.error) note(r.error) }
      catch { if (unsent.get(id) === timer) { note("Couldn't save the page. Trying again."); save(id, 3000) } return }
      if (unsent.get(id) === timer) unsent.delete(id);
    }, wait);
    unsent.set(id, timer);
  }
  const labels = () => JSON.stringify([...pages.values()].map(p => [p.id, p.name, p.tag]));
  async function load() {
    const n = posts, r = await api('pages'); if (n !== posts) return load(); // a change of ours got there in the meantime
    version = r.version; standard ||= ORDER.slice();
    if (edit && !mfds.includes(edit.board?.m)) edit = null; // its display is gone
    const before = labels(), fresh = new Map(r.pages.map(p => [p.id, tidy(p)]));
    if (edit && !fresh.has(edit.id) && !unsent.has(edit.id)) { finish(); note('This page was deleted on another device.') }
    // The hub's order, with pages that still have to get there last. A page being changed here stays as it is here.
    const old = new Map(pages); pages.clear();
    for (const [id, p] of fresh) pages.set(id, old.has(id) && (unsent.has(id) || edit?.id === id) ? old.get(id) : p);
    for (const [id, p] of old) if (unsent.has(id)) pages.set(id, p);
    register(before !== labels());
    for (const m of mfds) m.board?.render();
  }
  // Puts the pages in the app's own lists, first on the bezel, and brings the displays up to date.
  function register(changed) {
    for (const id of Object.keys(PAGES)) if (/^OWN\d/.test(id) && !pages.has(id)) { delete PAGES[id]; delete TITLES[id] }
    for (const p of pages.values()) { PAGES[p.id] ||= { mount: m => mount(m, p.id), keys: [] }; TITLES[p.id] = p.name }
    ORDER.splice(0, ORDER.length, ...pages.keys(), ...standard);
    if (!changed) return;
    const now = saved(); mfds.forEach((m, i) => { fillTabs(m); if (now[i] && m.page !== now[i]) openPage(m, now[i]); else markPage(m) });
  }
  // Every change to a page goes through here, so that it can be undone, reaches the hub and shows on every display.
  function change(f) {
    const p = pages.get(edit.id); edit.undo.push(JSON.stringify(p)); if (edit.undo.length > 60) edit.undo.shift();
    f(p); save(p.id); shown(p.id);
  }
  const shown = id => { for (const m of mfds) if (m.board?.id === id) m.board.render() };
  function undo() {
    if (!edit?.undo.length) return;
    const p = JSON.parse(edit.undo.pop()); pages.set(p.id, p); edit.picked = null; register(true); save(p.id); shown(p.id);
  }

  /* ---------- one page on a display ---------- */
  function mount(m, id) {
    const box = el('div', 'own'), bench = el('div', 'bench'), about = el('div', 'chosen'), grid = el('div', 'grid'), slots = el('div', 'slots'), ghost = el('div', 'ghost'), empty = el('div', 'empty stack'), back = button('Undo', undo), tiles = new Map();
    bench.append(row(button('Add', () => picker()), back, button('Page', () => details(m, id)), button('Done', finish, 'act main')), about);
    empty.append(el('p', '', 'Nothing on this page yet.'), button('Add something', () => { begin(m, id); picker() }));
    ghost.hidden = true; grid.append(slots, ghost); box.append(bench, empty, grid); m.view.append(box);
    let across = 4, count = ROWS, holding = false; // the cells drawn now, and whether one is being dragged
    const page = () => pages.get(id), editing = () => edit?.board === board, wide = n => (box.clientWidth + GAP) / n - GAP;

    // Letters follow the size of a cell, so every label on a page has the same size. On a big window everything may grow, up to three times.
    const measure = () => {
      const h = (grid.clientHeight + GAP) / count - GAP, grow = within(Math.min(m.view.clientWidth / 900, m.view.clientHeight / 640), 1, 3);
      box.style.setProperty('--grow', grow.toFixed(2)); grid.style.setProperty('--unit', within(Math.min(wide(across) * .125, h * .25), 12, 20 * grow).toFixed(1) + 'px');
    };
    // A page made for a wide screen gets fewer, wider columns on a narrow one, in reading order.
    const fit = n => { while (n > 2 && wide(n) < 58) n = Math.ceil(n / 2); return n };

    function render(list = page()?.items, held) {
      if (!list || !box.isConnected) return;
      const p = page(), on = editing(), keyed = names(list), was = on && new Map([...tiles].map(([k, t]) => [k, t.getBoundingClientRect()]));
      across = on ? p.cols : fit(p.cols); const flow = across < p.cols;
      count = Math.max(ROWS, bottom(list) + (on ? 1 : 0), held ? count : 0);
      box.classList.toggle('editing', on); bench.hidden = !on; empty.hidden = on || list.length > 0; grid.hidden = !on && !list.length;
      grid.style.gridTemplateColumns = `repeat(${across},minmax(0,1fr))`;
      if (!held) { grid.style.gridTemplateRows = flow ? 'none' : `repeat(${count},minmax(var(--row-least),1fr))`; grid.style.gridAutoRows = flow ? 'minmax(58px,1fr)' : '' }
      for (const [k, t] of tiles) if (!keyed.includes(k)) { t.remove(); tiles.delete(k) }
      const order = list.map((i, n) => [i, keyed[n]]).sort(([a], [b]) => inOrder(a, b));
      order.forEach(([i, k], n) => {
        let t = tiles.get(k); if (!t) { tiles.set(k, t = tile(i, k)); grid.append(t); t.update() }
        const w = flow ? within(Math.round(i.w * across / p.cols), 1, across) : i.w;
        t.style.gridArea = flow ? `auto/auto/span ${i.h}/span ${w}` : `${i.y + 1}/${i.x + 1}/span ${i.h}/span ${w}`; t.style.order = n + 1; if (k !== held) t.style.transform = '';
        t.classList.toggle('picked', on && edit.picked === k); t.firstChild.inert = on;
        if (on) { t.tabIndex = 0; t.dataset.drag = ''; t.setAttribute('role', 'button'); t.setAttribute('aria-pressed', edit.picked === k); t.setAttribute('aria-label', `${i.label || what(i.id).name}, column ${i.x + 1}, row ${i.y + 1}, ${i.w} by ${i.h}`) }
        else for (const a of ['tabindex', 'data-drag', 'role', 'aria-pressed', 'aria-label']) t.removeAttribute(a);
      });
      // Tab goes through the page the way it reads. Not while something is held, because moving an element lets go of it.
      if (!on && order.some(([, k], n) => grid.children[n + 2] !== tiles.get(k))) grid.append(...order.map(([, k]) => tiles.get(k)));
      if (!held) slots.replaceChildren(...on ? Array.from({ length: count * across }, (_, n) => ({ x: n % across, y: Math.floor(n / across), w: 1, h: 1 })).filter(c => !list.some(i => hits(i, c))).map(c => {
        const s = button('+', () => { edit.picked = null; picker(c) }, 'slot'); s.style.gridArea = `${c.y + 1}/${c.x + 1}`; s.tabIndex = -1; s.setAttribute('aria-label', `Add something in column ${c.x + 1}, row ${c.y + 1}`); return s;
      }) : []);
      measure();
      if (was && !matchMedia('(prefers-reduced-motion:reduce)').matches) for (const [k, t] of tiles) {
        if (k === held || !was.has(k)) continue; for (const a of t.getAnimations()) a.cancel();
        const a = was.get(k), b = t.getBoundingClientRect(), x = a.x - b.x, y = a.y - b.y;
        if (Math.abs(x) + Math.abs(y) > 2) t.animate([{ transform: `translate(${x}px,${y}px)` }, { transform: 'none' }], { duration: 140, easing: 'ease-out' });
      }
      if (on) tools();
    }

    function tile(i, k) {
      const d = what(i.id), t = el('div', 'tile'), title = i.label || d.name, grip = el('span', 'grip');
      if (d.key) { const b = makeKey(Object.assign(Object.create(d.key), { label: title })); b.style.setProperty('--n', Math.max(5, ...title.split(/[ /]+/).map(w => w.length))); t.append(b); t.update = b.update }
      else if (d.kind === 'mount') {
        const r = el('div', 'panel'), none = el('div', 'readout'), inner = { view: r, keys: [] }; none.innerHTML = face({}, title); // for when there is no ship
        try { d.show(inner) } catch (e) { console.error('Panel ' + title, e) } r.append(none); t.append(r);
        t.update = () => { for (const b of inner.keys) b.update(); const shown = r.firstChild !== none && !r.firstChild.hidden; if (none.hidden !== shown) none.hidden = shown };
      }
      else { const r = el('div', 'readout ' + d.kind); let last; t.append(r); t.update = () => { const h = face(d, title); if (h !== last) swap(r, last = h) } }
      grip.dataset.drag = ''; t.append(grip);
      t.addEventListener('pointerdown', e => { if (editing()) grab(e, k, t, false) });
      grip.addEventListener('pointerdown', e => { if (editing()) { e.stopPropagation(); grab(e, k, grip, true) } });
      t.addEventListener('keydown', e => { if (editing() && e.target === t) press(e, k) });
      return t;
    }
    const find = k => { const p = page(); return p.items[names(p.items).indexOf(k)] };
    const pick = k => { edit.picked = edit.picked === k ? null : k; render() };
    const place = next => { if (JSON.stringify(next) === JSON.stringify(page().items)) render(); else change(p => { p.items = next }) };
    const remove = k => { edit.picked = null; change(p => { p.items.splice(p.items.indexOf(find(k)), 1) }) };
    // The sizes and places an item can have when it is changed by this many cells.
    const sized = (i, x, y) => { const least = what(i.id).least, room = page().cols - i.x; return { w: within(i.w + x, Math.min(least[0], room), room), h: within(i.h + y, least[1], 8) } };
    const moved = (i, x, y) => ({ x: within(i.x + x, 0, page().cols - i.w), y: within(i.y + y, 0, 40) });

    // Drag to move, or the corner to resize. The full-screen panel passes on the same events, but can't capture the pointer.
    function grab(e, k, target, sizing) {
      if (e.button > 0 || holding) return; holding = true;
      const p = page(), i = find(k), t = tiles.get(k), sx = wide(across) + GAP, sy = (grid.clientHeight + GAP) / count, from = m.scroll.scrollTop, x0 = e.clientX, y0 = e.clientY;
      let x = x0, y = y0, at = null, next;
      try { target.setPointerCapture(e.pointerId) } catch {}
      const go = () => {
        const dx = x - x0, dy = y - y0 + m.scroll.scrollTop - from;
        if (!at) {
          if (Math.hypot(dx, dy) < 8) return;
          at = {}; t.classList.add('held'); grid.style.gridTemplateRows = `repeat(${count},${sy - GAP}px)`; grid.style.gridAutoRows = sy - GAP + 'px'; // cells keep their size while something moves
        }
        if (!sizing) t.style.transform = `translate(${dx}px,${dy}px)`;
        const to = (sizing ? sized : moved)(i, Math.round(dx / sx), Math.round(dy / sy)); if (Object.keys(to).every(f => at[f] === to[f])) return;
        at = to; next = arrange(p.items, i, to, p.cols);
        if (sizing) return render(next, k);
        // The others make room, and this one follows the finger instead.
        ghost.hidden = false; ghost.style.gridArea = `${to.y + 1}/${to.x + 1}/span ${i.h}/span ${i.w}`; render(next.map((n, a) => p.items[a] === i ? i : n), k);
      };
      const move = e => { x = e.clientX; y = e.clientY; go() };
      const end = keep => () => {
        clearInterval(timer); target.removeEventListener('pointermove', move); target.removeEventListener('pointerup', up); target.removeEventListener('pointercancel', off);
        holding = false; t.classList.remove('held'); ghost.hidden = true; if (!editing()) return;
        if (at) place(keep && next || p.items); else if (keep) pick(k);
      }, up = end(true), off = end(false);
      // Near the top or bottom edge the page scrolls along.
      const timer = setInterval(() => {
        if (!t.isConnected) return off(); if (!at) return;
        const v = m.scroll.getBoundingClientRect(), was = m.scroll.scrollTop; m.scroll.scrollTop += y < v.top + 40 ? -7 : y > v.bottom - 40 ? 7 : 0; if (m.scroll.scrollTop !== was) go();
      }, 20);
      target.addEventListener('pointermove', move); target.addEventListener('pointerup', up); target.addEventListener('pointercancel', off);
    }

    // The same with a keyboard: arrows move, Shift and arrows resize, Delete removes.
    function press(e, k) {
      const by = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key], i = find(k);
      if (e.key === 'Enter' || e.key === ' ') pick(k); else if (e.key === 'Delete' || e.key === 'Backspace') remove(k);
      else if (by) place(arrange(page().items, i, (e.shiftKey ? sized : moved)(i, ...by), page().cols)); else return;
      e.preventDefault(); e.stopPropagation();
    }

    function tools() {
      back.disabled = !edit.undo.length;
      const i = edit.picked && find(edit.picked), now = i ? edit.picked : ''; if (about.dataset.now === now) return; about.dataset.now = now;
      if (!i) return about.replaceChildren(el('p', 'hint', 'Drag to move, pull a corner to resize, tap for more.'));
      about.replaceChildren(el('b', '', i.label || what(i.id).name), button('Rename', () => rename(edit.picked)), button('Remove', () => remove(edit.picked)));
    }
    function rename(k) {
      const i = find(k), text = i.id === 'text', name = textbox(i.label || '', 20, text ? 'Heading' : what(i.id).name);
      form(text ? 'Heading' : 'Rename', 'Save', () => { if (!edit || !find(k)) return; change(p => { const at = p.items.indexOf(find(k)), label = name.value.trim() || text && 'Heading'; if (label) p.items[at].label = label; else delete p.items[at].label; edit.picked = edit.picked && names(p.items)[at] }) },
        field(text ? 'Text' : 'Name on this page', name, text ? '' : 'Leave it empty for the usual name.')); name.select();
    }

    const board = m.board = { id, m, render, rename };
    if (edit?.id === id && !mfds.includes(edit.board?.m)) edit.board = board; // just opened, or the displays were built anew
    m.keys.push({ update() { for (const t of tiles.values()) t.update() } });
    new ResizeObserver(() => { if (!box.isConnected || holding || !page()) return; if (!editing() && fit(page().cols) !== across) render(); else measure() }).observe(box);
    render();
  }

  /* ---------- changing a page ---------- */
  function begin(m, id) { if (edit?.id === id && edit.board?.m === m) return; finish(); edit = { id, board: null, picked: null, undo: [] }; m.show(id) }
  const drop = () => { edit = null; for (const d of document.querySelectorAll('.popup')) d.close() };
  function finish() { if (!edit) return; const { id } = edit; drop(); shown(id); load().catch(() => {}) } // and fetch what others changed in the meantime

  // The list of everything that can go on a page. A tap puts it on, and another takes it off again.
  function picker(at) {
    let kind = 'readouts'; const p = () => pages.get(edit.id);
    const list = el('div', 'stack'), find = textbox('', 30, 'Search'), left = el('p', 'hint'), top = el('div', 'top stack'), title = el('div', 'heads');
    const kinds = row(...[['readouts', 'Readouts'], ['buttons', 'Buttons']].map(([k, name]) => { const b = button(name, () => { kind = k; find.value = ''; fill() }); b.dataset.kind = k; return b }));
    find.setAttribute('aria-label', 'Search'); find.oninput = () => fill(); left.setAttribute('role', 'status');
    const state = () => { left.textContent = p().items.length ? `${p().items.length} of ${MOST} on this page` : 'Tap what you want on the page. Tap again to take it off.' };
    const preview = id => {
      const d = what(id); if (d.key) return !actions.size || actions.has(d.key.on) ? GUARDED.test(d.key.on) ? 'Press and hold' : '' : 'Not offered right now';
      if (d.kind === 'words') return 'Your own text'; if (['html', 'mount'].includes(d.kind)) return `${d.w} by ${d.h}`;
      let v; try { v = d.show() } catch {} return v == null ? '--' : d.kind === 'gauge' ? pct(v) : d.kind === 'value' && v[1] ? v.join(' ') : v[0];
    };
    const choice = id => {
      const b = button('', () => {
        const on = p().items.findIndex(i => i.id === id); let i;
        if (id !== 'text' && on >= 0) change(p => { p.items.splice(on, 1) });
        else if (p().items.length >= MOST) return void (left.textContent = `A page holds up to ${MOST}. Take something off first.`);
        else change(p => { i = add(p, id, at); if (at) at = i.x + i.w < p.cols ? { x: i.x + i.w, y: i.y } : { x: 0, y: i.y + i.h } });
        mark(); state(); if (id === 'text') edit.board.rename(names(p().items)[p().items.indexOf(i)]);
      }), mark = () => b.setAttribute('aria-pressed', p().items.some(i => i.id === id));
      b.innerHTML = `${esc(what(id).name)}<small>${esc(preview(id))}</small>`; mark(); return b;
    };
    function fill() {
      buttons(); const text = find.value.trim().toLowerCase(), more = {};
      for (const a of others()) (more[a.category] ||= []).push('key:' + a.action_name);
      const readouts = Object.entries(READOUTS).map(([t, o]) => [t, Object.keys(o)]);
      const taps = [...groups.map(([t, l]) => [t, l.filter(n => !/^power_/.test(n) || actions.has(n)).map(n => 'key:' + n)]), ['Warnings and star map', Object.keys(HUB).filter(n => actions.has(n)).map(n => 'key:' + n)], ...Object.entries(more).map(([c, l]) => ['More: ' + pretty(c.replace(/^(spaceship|player|seat)_(?=.)/, '')), l])];
      for (const b of kinds.children) b.setAttribute('aria-pressed', !text && b.dataset.kind === kind);
      const hit = (text ? [...readouts, ...taps.map(([t, l]) => ['Buttons: ' + t, l])] : kind === 'buttons' ? taps : readouts).map(([t, ids]) => [t, ids.filter(id => !text || what(id).name.toLowerCase().includes(text))]).filter(g => g[1].length);
      list.replaceChildren(...hit.map(([t, ids]) => { const g = el('div'), c = el('div', 'pick'); c.append(...ids.map(choice)); g.append(el('h2', '', t), c); return g }));
      if (!hit.length) list.append(el('p', 'hint', 'Nothing by that name.'));
    }
    const d = popup('', top, list); d.classList.add('picker');
    title.append(el('h1', '', 'Add to ' + p().name), button('Done', () => d.close(), 'act main')); top.append(title, find, kinds, left);
    fill(); state();
  }

  /* ---------- making, copying and deleting pages ---------- */
  const k = a => 'key:v_' + a;
  const STARTS = {
    Blank: ['Add everything yourself', []],
    Cockpit: ['The ship, speed, fuel and the usual switches', [['scene', 0, 0, 4, 3], ['speed', 0, 3, 2, 1], ['ground', 2, 3, 2, 1], ['shields', 0, 4, 2, 1], ['hydrogen', 2, 4, 2, 1],
      [k('master_mode_set_scm'), 0, 5, 1, 1], [k('master_mode_set_nav'), 1, 5, 1, 1], [k('deploy_landing_system'), 2, 5, 1, 1], [k('lights_on'), 3, 5, 1, 1], [k('atc_request'), 0, 6, 2, 1], [k('toggle_qdrive_engagement'), 2, 6, 2, 1]]],
    Combat: ['Shields, hull, weapons and flight assists', [['ring', 0, 0, 2, 3], ['speed', 2, 0, 2, 1], ['hull', 2, 1, 2, 1], ['boost', 2, 2, 2, 1], ['ready', 0, 3, 1, 1], ['decoys', 1, 3, 1, 1], ['noise', 2, 3, 1, 1], ['force', 3, 3, 1, 1],
      [k('master_mode_set_scm'), 0, 4, 1, 1], [k('set_guns_mode'), 1, 4, 1, 1], [k('weapon_gimbals_state_set_unlocked'), 2, 4, 1, 1], [k('invoke_ping'), 3, 4, 1, 1], [k('ifcs_vector_decoupling_off'), 0, 5, 1, 1], [k('ifcs_gsafe_on'), 1, 5, 1, 1], [k('power_set_shields_on'), 2, 5, 1, 1], [k('power_set_weapons_on'), 3, 5, 1, 1]]],
    Landing: ['Height, climb, landing gear and hangar calls', [['ground', 0, 0, 2, 1], ['speed', 2, 0, 2, 1], ['tape', 0, 1, 4, 1], ['climb', 0, 2, 1, 1], ['force', 1, 2, 1, 1], ['landed', 2, 2, 1, 1], ['outside', 3, 2, 1, 1],
      [k('deploy_landing_system'), 0, 3, 2, 1], [k('atc_request'), 2, 3, 2, 1], [k('vtol_on'), 0, 4, 1, 1], [k('lights_on'), 1, 4, 1, 1], [k('ifcs_proximity_assist_on'), 2, 4, 1, 1], [k('ifcs_speed_limiter_on'), 3, 4, 1, 1], [k('toggle_docking_request'), 0, 5, 1, 1], [k('atc_loading_area_request'), 1, 5, 1, 1], [k('open_all_doors'), 2, 5, 1, 1], [k('close_all_doors'), 3, 5, 1, 1]]],
    Travel: ['Quantum drive, fuel and where you are', [['qring', 0, 0, 2, 2], ['dest', 2, 0, 2, 1], ['eta', 2, 1, 1, 1], ['left', 3, 1, 1, 1], ['qfuel', 0, 2, 2, 1], ['hydrogen', 2, 2, 2, 1], ['place', 0, 3, 2, 1], ['law', 2, 3, 2, 1],
      [k('master_mode_set_nav'), 0, 4, 1, 1], [k('set_quantum_mode'), 1, 4, 1, 1], [k('toggle_qdrive_engagement'), 2, 4, 2, 1], [k('master_mode_set_scm'), 0, 5, 1, 1], [k('starmap'), 1, 5, 1, 1], [k('atc_request'), 2, 5, 2, 1]]],
    Mining: ['Laser, modules and ship state', [[k('set_mining_mode'), 0, 0, 2, 1], [k('toggle_mining_laser_type'), 2, 0, 2, 1], [k('mining_use_consumable1'), 0, 1, 1, 1], [k('mining_use_consumable2'), 1, 1, 1, 1], [k('mining_use_consumable3'), 2, 1, 1, 1], [k('mining_use_permanent_modifier'), 3, 1, 1, 1],
      ['hull', 0, 2, 2, 1], ['shields', 2, 2, 2, 1], ['speed', 0, 3, 2, 1], ['ground', 2, 3, 2, 1], [k('set_scan_mode'), 0, 4, 1, 1], [k('invoke_ping'), 1, 4, 1, 1], [k('lights_on'), 2, 4, 1, 1], [k('ifcs_speed_limiter_on'), 3, 4, 1, 1], [k('jettison_volatile_cargo'), 0, 5, 2, 1], [k('deploy_landing_system'), 2, 5, 2, 1]]]
  };
  // The letters on the page's bezel key: the start of the name, or of its first two words, and never ones that are taken.
  function tagFor(name, id) {
    const words = name.toUpperCase().match(/[\p{L}\p{N}]+/gu) || ['PAGE'], taken = [...standard, ...[...pages.values()].filter(p => p.id !== id).map(p => p.tag)];
    const start = words.length > 1 ? words[0].slice(0, 3) + words[1][0] : words[0].slice(0, 4), base = { COCK: 'CKPT', ANAL: 'ANLS' }[start] || start; // Cockpit and Analysis
    for (let n = 1; ; n++) { const t = n === 1 ? base : base.slice(0, 4 - String(n).length) + n; if (!taken.includes(t)) return t }
  }
  function make(m, name, cols, items) {
    let id; do id = 'OWN' + Math.floor(1e5 + Math.random() * 9e5); while (pages.has(id));
    pages.set(id, { id, name, tag: tagFor(name, id), cols, items }); register(true); save(id, 0); begin(m, id);
  }
  const full = () => { const is = pages.size >= PAGES_MOST; if (is) note(`There can be ${PAGES_MOST} of your own pages. Delete one first.`); return is };
  function create(m) {
    if (full()) return;
    let from = 'Blank'; const name = textbox('', 24, 'My page'), g = el('div'), choices = el('div', 'pick');
    for (const s in STARTS) { const b = button('', () => { from = s; name.placeholder = s === 'Blank' ? 'My page' : s; for (const c of choices.children) c.setAttribute('aria-pressed', c === b) }); b.innerHTML = `${s}<small>${STARTS[s][0]}</small>`; b.setAttribute('aria-pressed', s === from); choices.append(b) }
    g.append(el('h2', '', 'Start with'), choices);
    form('New page', 'Make the page', () => {
      make(m, name.value.trim() || name.placeholder, from === 'Blank' && m.scroll.clientWidth > 900 ? 6 : 4, STARTS[from][1].map(([id, x, y, w, h]) => ({ id, x, y, w, h }))); if (from === 'Blank') picker();
    }, field('Name', name), g);
  }
  function details(m, id) {
    const p = pages.get(id), name = textbox(p.name, 24), tag = textbox(p.tag, 4), cols = el('select'); for (const n of new Set([3, 4, 5, 6, 8, p.cols])) cols.add(new Option(n + ' across', n)); cols.value = p.cols;
    let sure = false; const gone = button('Delete page', () => { if (!sure) { sure = true; gone.textContent = 'Tap again to delete it for good'; gone.classList.add('danger'); return } d.close(); erase(id) });
    const copy = button('Make a copy', () => { if (full()) return; d.close(); make(m, p.name.slice(0, 19) + ' copy', p.cols, JSON.parse(JSON.stringify(p.items))) });
    const d = form('This page', 'Save', () => {
      change(p => {
        const n = name.value.trim() || p.name, t = tag.value.trim().toUpperCase(), usual = p.tag === tagFor(p.name, id);
        p.tag = t && t !== p.tag ? t : usual ? tagFor(n, id) : p.tag; p.name = n; if (+cols.value !== p.cols) { p.items = reflow(p.items, +cols.value); p.cols = +cols.value }
      });
      register(true);
    }, field('Name', name), field('Letters on its key', tag, 'Up to four, for the keys that switch pages.'), field('Grid', cols, 'More columns make everything smaller. A narrow screen shows fewer.'), row(copy, gone));
  }
  function erase(id) {
    clearTimeout(unsent.get(id)); unsent.delete(id);
    api('page', { id, remove: true }).then(() => { pages.delete(id); register(true); finish() }).catch(() => note("Couldn't delete the page."));
  }

  return {
    load, create,
    get works() { return !!standard },
    /** The hub counts changes to the pages, so a new number means fetching them again. */
    follow(v) { if (v == null || v === version) return; version = v; load().catch(() => { version = null }) },
    /** The page list's own part: a button for each page with one beside it to change it, and one to make another. */
    menu(m) {
      $('ownBox').hidden = !standard; if (!standard) return;
      const close = f => () => { $('menu').close(); f() };
      $('ownPages').replaceChildren(...[...pages.values()].map(p => {
        const both = el('div', 'both'), b = button('', close(() => m.show(p.id))), c = button('', close(() => begin(m, p.id)));
        b.innerHTML = `${esc(p.name)}<small>${esc(p.tag)}</small>`; b.setAttribute('aria-pressed', p.id === m.page); c.setAttribute('aria-label', 'Change ' + p.name);
        c.innerHTML = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round"><path d="M4 20l1-5L16 4l4 4L9 19z"/></svg>'; both.append(b, c); return both;
      }), button('New page', close(() => create(m))));
    },
    is: id => pages.has(id),
    tag: id => pages.get(id)?.tag ?? id,
    editing: m => !!m && edit?.board?.m === m,
    /** A display is about to show another page. */
    leave(m, id) { if (edit?.board?.m === m) { if (edit.id === id) edit.board = null; else drop() } m.board = null }
  };
})();
