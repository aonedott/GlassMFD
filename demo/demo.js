// Stands in for the hub on the website: answers the page's requests with a pretend ship, so the panels run
// in any browser with nothing installed. Not used by the apps, which have their own demo in src/Game.cs.
(() => {
  const switches = { lights: ['v_lights', 1], power: ['v_power_set', 1], shields: ['v_power_set_shields', 1], thrusters: ['v_power_set_thrusters', 1], weapons: ['v_power_set_weapons', 1], decoupled: ['v_ifcs_vector_decoupling', 0], gsafe: ['v_ifcs_gsafe', 1], prox: ['v_ifcs_proximity_assist', 1], grav: ['v_ifcs_gravity_compensation', 1], wind: ['v_ifcs_wind_compensation', 1], stab: ['v_ifcs_stability', 1], limiter: ['v_ifcs_speed_limiter', 0], core: ['v_ifcs_core', 1], nv: ['v_light_amplification', 0], vtol: ['v_vtol', 0], stagger: ['v_weapon_staggered_fire', 0], command: ['v_ifcs_command', 1], hud: ['v_flight_advanced_hud', 1], lines: ['v_weapon_pip_prec_line', 0], fade: ['v_weapon_pip_fade', 0], large: ['v_weapon_ui_scale', 0] };
  const others = 'v_deploy_landing_system v_retract_landing_system v_master_mode_set_nav v_master_mode_set_scm v_weapon_gimbals_state_set_locked v_weapon_gimbals_state_set_unlocked v_ifcs_toggle_esp v_toggle_qdrive_engagement v_atc_request v_atc_loading_area_request v_flightready v_starmap mobiglas v_target_hail v_toggle_docking_request v_ifcs_reset_gmeter_max v_ifcs_throttle_swap_mode v_set_flight_mode v_set_guns_mode v_set_quantum_mode v_set_scan_mode v_set_mining_mode v_set_salvage_mode v_set_refuel_mode v_operator_mode_cycle_back v_operator_mode_cycle_forward v_enter_remote_turret_1 v_open_all_doors v_close_all_doors v_lock_all_doors v_unlock_all_doors toggle_flashlight toggleEquipHelmet visor_wipe pc_pit_inventory foip_cyclechannel emote_wave emote_salute v_inc_scan_focus_level v_dec_scan_focus_level v_weapon_pip_set_lag v_weapon_pip_set_lead v_weapon_pip_combination_type_toggle v_toggle_mining_laser_type v_mining_use_consumable1 v_mining_use_consumable2 v_mining_use_consumable3 v_mining_use_permanent_modifier v_jettison_volatile_cargo v_salvage_focus_all_heads v_salvage_focus_left v_salvage_focus_right v_salvage_focus_fracture v_salvage_focus_disintegrate v_salvage_cycle_modifiers_focused v_salvage_increase_beam_spacing v_salvage_decrease_beam_spacing v_salvage_toggle_beam_spacing_axis v_salvage_toggle_gimbal_mode v_salvage_reset_gimbal v_invoke_ping v_scanning_trigger_scan'.split(' ');
  const priority = ['weapons', 'engines', 'shields'].flatMap(s => ['up', 'down', 'max', 'min'].map(h => `power_${s}_${h}`)).concat('power_reset');
  const seats = { v_set_flight_mode: 2, v_set_guns_mode: 3, v_set_scan_mode: 6, v_set_mining_mode: 7, v_set_quantum_mode: 8, v_set_refuel_mode: 9, v_set_salvage_mode: 11 };
  const stops = [['microTech', 'Port Tressler'], ['Hurston', 'Everus Harbor']];
  const on = { gear: false, locked: false, esp: true, lag: false, open: false, bolted: true }, moving = {};
  for (const k in switches) on[k] = !!switches[k][1];
  let speed = 180, heading = 40, quantum = -1, mode = 2, seat = 3, stop = 0, seq = 0, last = Date.now();
  const start = last;

  const category = n => n === 'show_location' ? 'map' : n === 'silence_warnings' ? 'warnings' : n.startsWith('power_') ? 'power_priority' : n.startsWith('emote_') ? 'player_emotes' : n.startsWith('v_power') ? 'spaceship_power' : n.startsWith('v_weapon') ? 'spaceship_weapons' : /mining|jettison/.test(n) ? 'spaceship_mining' : n.startsWith('v_salvage') ? 'spaceship_salvage' : n.startsWith('v_set') ? 'seat_general' : 'spaceship_movement';
  const actions = [...Object.values(switches).flatMap(s => [s[0] + '_on', s[0] + '_off']), ...others, ...priority, 'show_location', 'silence_warnings'].map(n => ({ action_name: n, category: category(n), holdable: n === 'v_invoke_ping' || n === 'v_scanning_trigger_scan' }));

  let silenced = 0;
  const moves = { weapons: [0, 0], engines: [0, 0], shields: [0, 0] };
  function trigger(n) {
    const p = n.match(/^power_(weapons|engines|shields)_(up|down|max|min)$/);
    if (n === 'show_location') fixed = Date.now();
    if (n === 'silence_warnings') silenced++;
    if (n === 'power_reset') for (const k in moves) moves[k] = [0, 0];
    if (p) { let [from, steps] = moves[p[1]]; if (p[2] === 'max' || p[2] === 'min') { from = p[2] === 'max' ? 1 : -1; steps = 0 } else steps += p[2] === 'up' ? 1 : -1; moves[p[1]] = [from, from > 0 ? Math.min(steps, 0) : from < 0 ? Math.max(steps, 0) : steps] }
    for (const k in switches) if (n === switches[k][0] + '_on' || n === switches[k][0] + '_off') { on[k] = n.endsWith('_on'); if (k === 'vtol') moving.vtol = Date.now() + 2000 }
    if (/_landing_system$/.test(n)) { on.gear = n.startsWith('v_deploy'); moving.gear = Date.now() + 2500 }
    if (n === 'v_master_mode_set_nav') mode = 1;
    if (n === 'v_master_mode_set_scm') { mode = 2; quantum = -1 }
    if (n.startsWith('v_weapon_gimbals')) on.locked = n.endsWith('_locked');
    if (n.startsWith('v_weapon_pip_set_l')) on.lag = n.endsWith('_lag');
    if (/^v_(open|close)_all/.test(n)) on.open = n.startsWith('v_open');
    if (/^v_(un)?lock_all/.test(n)) on.bolted = n.startsWith('v_lock');
    if (n === 'v_ifcs_toggle_esp') on.esp = !on.esp;
    if (seats[n]) seat = seats[n];
    if (n === 'v_toggle_qdrive_engagement') { if (mode !== 1) return { ok: false, text: 'Not available right now' }; quantum = quantum < 0 ? 0 : -1 }
    return { ok: true, text: '' };
  }

  // Where the pretend ship is, worked out the way the hub does it: a place the game names, the distance left in a jump, or a reading.
  const web = window.fetch.bind(window); let chart, fixed = 0;
  web('map.json').then(r => r.json()).then(d => { chart = d }).catch(() => {});
  function position(q, now) {
    if (!chart) return;
    const turned = {}, spin = (p, a) => { const c = Math.cos(a * Math.PI / 180), s = Math.sin(a * Math.PI / 180); return [p[0] * c - p[1] * s, p[0] * s + p[1] * c, p[2]] };
    const hours = (now - Date.UTC(2020, 0, 1)) / 36e5;
    for (const b of chart.bodies) if (b[3] === 'Stanton' && b[10] && b[11] != null) turned[b[0]] = (b[11] + 360 * (hours / b[10] % 1)) % 360;
    const at = n => { const p = chart.places.find(p => p[1] === stops[n][1]), b = chart.bodies.find(b => b[0] === p[4]), local = p.slice(5, 8), v = spin(local, turned[b[0]]); return { local, body: b[0], r: b[8], at: v.map((x, i) => x + b[5 + i]) } };
    const o = { system: 'Stanton', place: stops[stop][1], turned, screen: 'off' };
    if (fixed) { o.read_by = 'command'; o.read_age = Math.round((now - fixed) / 1000) }
    if (q.state === 4) { const a = at(stop).at, b = at(1 - stop).at, k = (28 - quantum) / 20; fixed = 0; return { ...o, how: 'jump', at: b.map((x, i) => x + (a[i] - x) * k), error: 3e8 } }
    const h = at(stop), r = Math.hypot(...h.local), age = fixed ? (now - fixed) / 1000 : 0;
    return { ...o, how: !fixed ? 'place' : age < 3 ? 'exact' : 'estimate', at: h.at, local: h.local, body: h.body, height: r - h.r, error: !fixed ? 5000 : age < 3 ? 10 : 10 + 28 * age };
  }

  // The trip log, which the hub keeps in the app: made-up past trips, and one under way.
  let trips = [], trip = null, version = 0, balance = 1284500, arrived = Infinity, was;
  web('demo-trips.json').then(r => r.json()).then(all => {
    const midnight = new Date().setHours(0, 0, 0, 0) / 1000;
    all.forEach((t, i) => { const by = t.live ? Math.round(start / 1000) : midnight, o = { ...t, id: 'demo' + i, version: 1, start: t.start + by, end: t.end + by, entries: t.entries.map(e => ({ ...e, at: e.at + by })) }; if (t.live) trip = o; else trips.push(o) });
    trips.sort((a, b) => b.start - a.start); version++;
  }).catch(() => {});
  const summary = ({ entries, ...t }) => {
    const paid = entries.filter(e => e.kind === 'money' && !e.skip), jobs = {}, add = (a, e) => a + Math.abs(e.amount);
    for (const e of paid) if (e.amount > 0 && e.text) { const j = jobs[e.text] ||= [0, 0]; j[0]++; j[1] += e.amount }
    return { ...t, seconds: Math.round(t.seconds), far: Math.round(t.far), earned: paid.filter(e => e.amount > 0).reduce(add, 0), spent: paid.filter(e => e.amount < 0).reduce(add, 0), jobs };
  };
  const full = t => t && { ...summary(t), entries: t.entries }, find = id => trip?.id === id ? trip : trips.find(t => t.id === id);
  const line = o => { trip.entries.push({ n: trip.entries.length + 1, at: Math.round(Date.now() / 1000), ...o }); trip.version++ };
  function log(dt, flying) {
    if (Date.now() > arrived + 6000) { arrived = Infinity; balance += 24500; if (trip) line({ kind: 'money', amount: 24500, place: stops[stop][1] }) }
    if (!trip) return;
    trip.seconds += dt; trip.far += speed * dt; trip.end = Math.round(Date.now() / 1000);
    if (flying && !was) { trip.jumps++; line({ kind: 'jump', text: stops[1 - stop][1] }) }
    if (!flying && was) line({ kind: 'place', text: stops[stop][1] });
    was = flying;
  }
  function history(id, body) {
    if (body) { const t = find(body.id), e = t?.entries.find(e => e.n === body.n); if (!e) return {}; e.skip = !body.counts; t.version++; if (t !== trip) version++; return full(t) }
    return id ? full(find(id)) || {} : { version, trips: trips.map(summary) };
  }

  // Pages the player puts together, which the hub keeps in the app and this browser keeps here. It starts with one to look at.
  let own = { version: 1, pages: [{ id: 'OWN1', name: 'Cockpit', tag: 'CKPT', cols: 4, items: [['scene', 0, 0, 4, 3], ['speed', 0, 3, 2, 1], ['ground', 2, 3, 2, 1], ['shields', 0, 4, 2, 1], ['hydrogen', 2, 4, 2, 1],
    ...['master_mode_set_scm', 'master_mode_set_nav', 'deploy_landing_system', 'lights_on'].map((n, i) => ['key:v_' + n, i, 5, 1, 1]), ['key:v_atc_request', 0, 6, 2, 1], ['key:v_toggle_qdrive_engagement', 2, 6, 2, 1]].map(([id, x, y, w, h]) => ({ id, x, y, w, h })) }] };
  const kept = () => { try { own = JSON.parse(localStorage.getItem('demo pages')) || own } catch {} }; kept(); addEventListener('storage', kept);
  function savePage({ remove, ...page }) {
    const at = own.pages.findIndex(p => p.id === page.id); if (remove) own.pages.splice(at, at < 0 ? 0 : 1); else if (at < 0) own.pages.push(page); else own.pages[at] = page;
    own.version++; try { localStorage.setItem('demo pages', JSON.stringify(own)) } catch {} return { version: own.version };
  }

  // What is fitted to each ship, picked on the power page.
  let fits = { version: 1, ships: {} };
  const keptFits = () => { try { fits = JSON.parse(localStorage.getItem('demo loadouts')) || fits } catch {} }; keptFits(); addEventListener('storage', keptFits);
  function saveFit({ ship, fit }) {
    if (Object.keys(fit).length) fits.ships[ship] = fit; else delete fits.ships[ship];
    fits.version++; try { localStorage.setItem('demo loadouts', JSON.stringify(fits)) } catch {} return { version: fits.version };
  }

  const { sin, cos, abs, min, max } = Math, place = n => ({ id: n, display_name: n }), avail = active => ({ enabled: true, active });
  const deploy = k => { const busy = moving[k] > Date.now(); return on[k] ? busy ? 2 : 3 : busy ? 4 : 1 };
  function frame() {
    const now = Date.now(), dt = min(1, (now - last) / 1000), t = (now - start) / 1000; last = now;
    const thr = on.power && on.thrusters;
    if (quantum >= 0) { if (quantum <= 28 && quantum + dt > 28) { stop = 1 - stop; arrived = now } quantum += dt; if (quantum > 34) quantum = -1 }
    const flying = quantum > 8 && quantum <= 28;
    speed += ((flying ? 82e6 : !thr ? 0 : on.limiter ? 60 : (mode === 1 ? 820 : 190) + 25 * sin(t / 5)) - speed) * min(1, dt * 1.2);
    heading = (heading + dt * (thr && !flying ? 5 * sin(t / 9) : 0) + 360) % 360;
    log(dt, flying);
    const up = on.power && on.shields && mode === 2, faces = [0, 1, 2, 3].map(i => up ? max(.05, min(1, .72 + .4 * sin(t / (7 + i * 2) + i * 2))) : 0);
    const raid = t % 92; if (up && raid > 22 && raid < 28) faces[1] = 0; // now and then somebody attacks, for the warnings
    const lamp = ok => on.power && ok ? 1 : 2, armed = on.power && on.weapons;
    const q = { state: !on.power ? 1 : quantum < 0 ? 2 : quantum <= 8 ? 3 : flying ? 4 : 5, spool_ratio: quantum < 0 ? 0 : min(1, quantum / 5), calibration_ratio: quantum < 0 ? 0 : min(1, quantum / 8) };
    if (quantum >= 0 && quantum <= 28) q.destination = place(stops[1 - stop][1]);
    if (flying) { q.eta_seconds = 28 - quantum; q.remaining_distance_m = (28 - quantum) * 1.4e9 }
    const ms = 13.5 + 2 * sin(t / 7) + sin(t / 2.3) + (t % 23 < 1.5 ? 9 : 0);
    return {
      own_pages: own.version, loadouts: fits.version, log: { version, count: trips.length, saving: 'demo', now: trip && summary(trip) }, power_moves: moves, silenced, position: position(q, now), link: { status: 'live', message: '', demo: true, actions: 1 }, header: { sequence: ++seq, game_time_unix_ms: now },
      vehicle: { state: {
        name: 'Anvil F7C Hornet Mk II', class_name: 'ANVL_Hornet_F7C_Mk2', manufacturer: 'Anvil Aerospace', type: 1, lights_enabled: on.power && on.lights, health: .93,
        doors: { open_state: on.open ? 1 : 2, lock_state: on.bolted ? 2 : 1 },
        annunciators: { pwr: lamp(true), wpn: lamp(on.weapons), thr: lamp(on.thrusters), shld: lamp(on.shields), cool: on.power ? 4 : 2, qdrv: lamp(true), radr: lamp(true), prox: 1, hit: up && t % 23 > 21 ? 5 : 1, misl: raid > 20 && raid < 23 ? 5 : 1 },
        power: { powerplants: on.power, engines: thr, weapons: armed, coolers: on.power, life_support: on.power, gravity_generators: on.power, sensors: on.power, shield_generators: on.power && on.shields, shield_emitters: on.power && on.shields },
        shields: { level: faces.reduce((a, b) => a + b) / 4, faces }, master_mode: { mode, spooled: true }, quantum_travel: q,
        flight: {
          state: { is_landed: false, gear: deploy('gear'), vtol: deploy('vtol') },
          settings: { ifcs_coupled: avail(!on.decoupled), ifcs_esp: avail(on.esp), ifcs_g_safe: avail(on.gsafe), ifcs_proximity_assist: avail(on.prox), ifcs_gravity_compensation: avail(on.grav), ifcs_wind_compensation: avail(on.wind), ifcs_stability: avail(on.stab), ifcs_speed_limiter: avail(on.limiter), ifcs_core: avail(on.core), ifcs_cruise_mode: avail(false), ifcs_command_behaviour: avail(on.command), advanced_hud_enabled_scm: on.hud, advanced_hud_enabled_nav: on.hud, advanced_hud_labels: false, course_prediction: false, ifcs_spacebreak_enables_boost: false, ifcs_g_safe_disabled_by_boost: false, flight_light_amplification: on.nv },
          instruments: { speed, hydrogen_fuel: max(.1, .81 - t / 4000), quantum_fuel: .64, g_meter: { current: 1 + 1.4 * abs(sin(t / 4)), max: 5.2 }, boost: { reserves: .65 + .35 * cos(t / 6) }, altitude: 12400 + 600 * sin(t / 12), radar_altitude: 9800 + 600 * sin(t / 12), vertical_speed_indicator: 50 * cos(t / 12), atmospheric_density: 0, heading } } } },
      weapons: { settings: { gimbals_locked: on.locked, staggered_fire: on.stagger, precision_lines: on.lines, use_fading_pips: on.fade, magnified_ui: on.large, use_lag_pips: on.lag, use_single_pips: false }, preset_name: 'Repeaters',
        weapons: ['CF-337 Panther Repeater', 'CF-337 Panther Repeater', 'M5A Cannon', 'M5A Cannon'].map(name => ({ name, is_powered: armed, ready_to_fire: armed && mode === 2, contained_in_preset: name[0] === 'C' })), countermeasures: [{ type: 1, amount: 48 }, { type: 2, amount: 12 }] },
      actor: {
        vitals: { health: { current: 100, max: 100 }, oxygen: { current: 96, max: 100 }, hunger: { current: 68, max: 100 }, thirst: { current: 41, max: 100 }, heart_rate: 74 + 8 * sin(t / 8), gravity: 1 },
        environment: { external_temperature: 21, ambient_radiation_rate: 0, breathable_atmosphere: true },
        state: { locomotion: 3, crew_role: 1, seat_name: 'Pilot', uec_balance: balance, operator_mode: seat, crime_stat: 0, location: { hierarchy: [place('Stanton'), ...stops[stop].map(place)], jurisdiction: place(stops[stop][0]), armistice_zone: false },
          tracked_contract: { revision: 1, details: { title: 'Local Delivery Run', giver_name: 'Demo Logistics', objectives_completed: 1, objectives_total: 3, current_objective: { text: 'Deliver 2/5 boxes to Port Tressler' } } } } },
      game: { state: 3, debug: { fps: 1000 / ms, frame_time_ms: ms, main_thread_ms: ms - .6, render_thread_ms: ms * .55, gpu_ms: ms * .8, vram: { used_mb: 9420, budget_mb: 11264 }, shard_name: 'Demo shard', network: { ping_ms: 42 + 4 * sin(t / 5), packet_loss_percent: .2, bits_per_second_in: 1850000, bits_per_second_out: 240000 }, server: { fps: 28 + 2 * sin(t / 9), max_frame_time_ms: 58, hitch_count: 3 } } }
    };
  }

  window.EventSource = class {
    readyState = 1;
    constructor() { this.timer = setInterval(() => { if (!document.hidden) this.onmessage?.({ data: JSON.stringify(frame()) }) }, 100) }
    close() { this.readyState = 2; clearInterval(this.timer) }
  };
  window.fetch = async (url, options) => {
    if (!String(url).startsWith('/api/')) return web(url, options);
    const body = options?.body ? JSON.parse(options.body) : {}, path = String(url).replace('/api/', '');
    const answer = path === 'me' ? { role: 'device', hub: 'Demo', paired: true } : path === 'actions' ? { version: 1, actions } : path === 'action' ? trigger(body.name) : path === 'pages' ? own : path === 'page' ? savePage(body) : path === 'loadouts' ? fits : path === 'loadout' ? saveFit(body) : /^history/.test(path) ? history(path.slice(8), options?.body && body) : {};
    return new Response(JSON.stringify(answer), { headers: { 'Content-Type': 'application/json' } });
  };
  window.showPage = id => mfds[0]?.show(id); // the site's tiles use this
  window.newPage = () => { if (mfds[0] && !document.querySelector('dialog[open]')) custom.create(mfds[0]) }; // and its button for own pages
})();
