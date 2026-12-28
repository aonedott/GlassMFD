// Ship warnings: what counts as one, when it starts and ends, its sound, and the bar that shows it.
// They only inform. Nothing in here presses a key or starts a game action, and all of it happens on this device.
// The tones are made here, because the game's own sounds can't be shared.
// RULES and watch() touch neither the page nor the speaker, so tests/warnings.mjs can run them.
const warnings = (() => {
const INFO = 1, CAUTION = 2, DANGER = 3;

/* ---------- what to warn about ---------- */
const percent = v => Math.round(v * 100) + '%';
const part = g => g && g.max ? g.current / g.max : null;
// At or below the limit. Once raised it stays until the value is clearly above the limit again, so it can't flicker.
const below = (v, limit, raised, slack = .04) => v <= limit + (raised ? slack : 0);
const stage = (v, limit, was, slack) => below(v, limit / 2, was === DANGER, slack) ? DANGER : below(v, limit, was, slack) ? CAUTION : 0;
const low = (v, limit, was, name, worse) => { const level = stage(v, limit, was); return level ? [{ level, text: `${level === DANGER ? worse : name}, ${percent(v)}`, say: level === DANGER ? worse : name }] : [] };
const one = (level, text, say) => [{ level, text, say: say || text }];
const flying = v => (v.type || 0) < 2 && !v.flight?.state?.is_landed && v.quantum_travel?.state !== 4; // ground vehicles have other types

// In order of urgency. test() gets the ship (or the player for of: 'you'), the rule's own notes, which start empty for each ship,
// and { s: everything the hub sent, was: how bad this one is now, limit: the player's setting, now }. It gives a list, empty when all is well.
// hold: how long it must last before it counts. linger: how long it stays after it ends. every: time between repeats of its sound.
// rest: how soon it may sound again, unless it got worse. renew: coming back is a new one, even while the last is still on show. All in milliseconds.
const RULES = [
  { id: 'missile', group: 'Combat', name: 'Missile warning', tone: 'missile', every: 1600, rest: 0, renew: true,
    test: v => v.annunciators?.misl > 2 ? one(DANGER, 'Missile warning', 'Missile') : [] },
  { id: 'terrain', group: 'Flying', name: 'Pull up', about: 'Five seconds from the ground and still sinking, with the gear up.', tone: 'terrain', every: 2000, hold: 250, linger: 500,
    test(v, m, { was }) {
      const i = v.flight?.instruments, sink = -i?.vertical_speed_indicator, high = i?.radar_altitude;
      return high > 0 && sink > 20 && flying(v) && !(v.flight.state?.gear > 1) && high / sink < (was() ? 7 : 5) ? one(DANGER, 'Pull up', 'Pull up. Pull up.') : [];
    } },
  { id: 'shields', group: 'Combat', name: 'Shields low or down', at: .25, hold: 200,
    // Shields are off by design in NAV and climb from nothing after it, so they must have been up before low means anything.
    test(v, m, { was, limit }) {
      const s = v.shields; if (!s?.faces?.length || v.master_mode?.mode === 1 || v.power?.shield_generators === false) { m.up = false; return [] }
      if (s.level > limit + .1) m.up = true; if (!m.up) return [];
      if (below(s.level, .03, was() === DANGER, .1)) return one(DANGER, 'Shields down');
      return below(s.level, limit, was()) ? one(CAUTION, 'Shields low, ' + percent(s.level), 'Shields low') : [];
    } },
  { id: 'hull', group: 'Ship', name: 'Hull damage', at: .5, hold: 300,
    test: (v, m, { was, limit }) => v.health > 0 ? low(v.health, limit, was(), 'Hull damaged', 'Hull critical') : [] },
  { id: 'near', group: 'Flying', name: 'Proximity', about: 'When the ship calls it major. Quiet while the landing gear is out.', hold: 300, linger: 1000,
    test: v => v.annunciators?.prox > 4 && flying(v) && !(v.flight?.state?.gear > 1) ? one(CAUTION, 'Proximity') : [] },
  { id: 'oxygen', group: 'You', name: 'Oxygen', of: 'you', hold: 1000,
    test(a, m, { was }) { const v = part(a.vitals?.oxygen); return v > 0 ? low(v, .5, was(), 'Oxygen low', 'Oxygen critical') : [] } },
  { id: 'health', group: 'You', name: 'Your health', of: 'you', hold: 300,
    test(a, m, { was }) { const v = part(a.vitals?.health); return v > 0 ? low(v, .5, was(), 'Health low', 'Health critical') : [] } },
  { id: 'systems', group: 'Ship', name: 'System faults', about: 'Power, cooling, thrusters and the rest, when the ship calls it major.', hold: 500,
    test(v) {
      const parts = { pwr: ['Power plant', DANGER], thr: ['Thruster', DANGER], cool: ['Cooling', DANGER], shld: ['Shield generator', CAUTION], wpn: ['Weapon', CAUTION], qdrv: ['Quantum drive', CAUTION], radr: ['Radar', CAUTION] };
      return Object.entries(parts).filter(([k]) => v.annunciators?.[k] > 4 && !(k === 'shld' && v.shields?.level < .25)).map(([key, [name, level]]) => ({ key, level, text: name + ' fault', say: name + ' fault' }));
    } },
  { id: 'fuel', group: 'Ship', name: 'Hydrogen low', at: .2, hold: 1500,
    // The game sends 0 both for an empty tank and for no reading, so a tank has to have held something first.
    test(v, m, { was, limit }) { const f = v.flight?.instruments?.hydrogen_fuel; if (f > 0) m.had = true; return m.had && f != null ? low(f, limit, was(), 'Hydrogen low', 'Hydrogen critical') : [] } },
  { id: 'stall', group: 'Flying', name: 'Stall', about: "When the game shakes the stick. Not every setup sends this.", hold: 250, linger: 500,
    test: (v, m, { s }) => s.force_feedback?.stick_shaker > .1 ? one(CAUTION, 'Stall warning', 'Stall') : [] },
  { id: 'gear', group: 'Flying', name: 'Landing with the gear up', about: 'Low, slow and sinking.', hold: 1000, linger: 1500,
    test(v) { const f = v.flight, i = f?.instruments; return f?.state?.gear === 1 && flying(v) && i?.radar_altitude > 0 && i.radar_altitude < 60 && i.speed < 40 && i.vertical_speed_indicator < -.5 ? one(CAUTION, 'Landing gear is up', 'Landing gear') : [] } },
  { id: 'hit', group: 'Combat', name: 'Taking hits', linger: 8000,
    test: v => v.annunciators?.hit > 2 ? one(CAUTION, 'Taking hits') : [] },
  { id: 'side', group: 'Combat', name: 'One shield side down', hold: 200,
    test(v, m, { was }) {
      const s = v.shields, f = s?.faces || []; if (f.length < 2 || v.master_mode?.mode === 1 || v.power?.shield_generators === false) { m.up = false; return [] }
      if (Math.min(...f) > .15) m.up = true; if (!m.up || s.level <= .03) return [];
      return ['Front', 'Rear', 'Left', 'Right'].flatMap((n, i) => f[i] != null && below(f[i], .02, was(n), .08) ? [{ key: n, level: CAUTION, text: n + ' shield down', say: n + ' shield down' }] : []);
    } },
  { id: 'decoys', group: 'Combat', name: 'Decoys or noise running out', about: 'At a quarter of what you had, and at none.',
    test(v, m, { s }) {
      return [['Decoys', 1], ['Noise', 2]].flatMap(([key, type]) => {
        const pods = (s.weapons?.countermeasures || []).filter(c => c.type === type); if (!pods.length) return [];
        const left = pods.reduce((a, c) => a + c.amount, 0), most = m[key] = Math.max(m[key] || 0, left);
        return !most || left > most / 4 ? [] : left ? [{ key, level: CAUTION, step: 2, text: `${key} low, ${left} left`, say: key + ' low' }] : [{ key, level: CAUTION, step: 2.5, text: 'Out of ' + key.toLowerCase(), say: 'Out of ' + key }];
      });
    } },
  { id: 'jump', group: 'Ship', name: 'Quantum fuel low', at: .2, hold: 1500,
    test(v, m, { was, limit }) { const f = v.flight?.instruments?.quantum_fuel; return f != null && below(f, limit, was()) ? one(CAUTION, 'Quantum fuel low, ' + percent(f), 'Quantum fuel low') : [] } },
  { id: 'doors', group: 'Ship', name: 'Doors open in flight', hold: 4000,
    test: v => v.doors?.open_state === 1 && flying(v) && v.flight?.instruments?.speed > 50 ? one(CAUTION, 'Doors open') : [] },
  { id: 'boost', group: 'Ship', name: 'Boost used up', off: true,
    test: v => v.flight?.instruments?.boost?.critical ? one(CAUTION, 'Boost used up', 'Boost') : [] },
  { id: 'heat', group: 'You', name: 'Body temperature', about: 'Under 35 or over 39 °C.', of: 'you', hold: 3000,
    test(a, m, { was }) {
      const t = a.vitals?.body_temperature?.current; if (!(t > 20 && t < 60)) return []; // 0 is no reading
      const off = Math.max(t - 39, 35 - t), hot = t > 37, level = off > (was() === DANGER ? .7 : 1) ? DANGER : off > (was() ? -.3 : 0) ? CAUTION : 0;
      return level ? one(level, `Body too ${hot ? 'hot' : 'cold'}, ${t.toFixed(1)} °C`, hot ? 'You are overheating' : 'You are freezing') : [];
    } },
  { id: 'rays', group: 'You', name: 'Radiation', about: 'While you are out of your seat.', of: 'you', hold: 2000,
    test(a, m, { was }) { const r = a.environment?.ambient_radiation_rate; return a.state?.locomotion !== 3 && r > (was() ? .6 : .7) ? one(r > (was() === DANGER ? 1.3 : 1.5) ? DANGER : CAUTION, 'High radiation') : [] } },
  { id: 'needs', group: 'You', name: 'Food and water', about: 'At 20%.', of: 'you', hold: 3000,
    test: (a, m, { was }) => [['Food', 'hunger'], ['Water', 'thirst']].flatMap(([key, n]) => { const v = part(a.vitals?.[n]); return v > 0 && below(v, .2, was(key)) ? [{ key, level: CAUTION, text: `${key} low, ${percent(v)}`, say: key + ' low' }] : [] }) },
  { id: 'crime', group: 'You', name: 'CrimeStat goes up', of: 'you',
    test(a, m, { now }) { const c = a.state?.crime_stat; if (c == null) return []; if (c > m.was) m.until = now + 10000; if (c < m.was) m.until = 0; m.was = c; return now < m.until ? one(CAUTION, 'CrimeStat is now ' + c, 'Crime stat ' + c) : [] } },
  { id: 'contract', group: 'You', name: 'Contract running out', about: 'Five minutes before its time limit.', of: 'you',
    test(a, m, { s }) {
      const end = a.state?.tracked_contract?.details?.ends_at_unix_ms, left = end && s.header?.game_time_unix_ms ? Math.ceil((end - s.header.game_time_unix_ms) / 1000) : 0;
      return left > 0 && left <= 300 ? one(CAUTION, `Contract ends in ${Math.floor(left / 60)}:${String(left % 60).padStart(2, '0')}`, 'Contract time is running out') : [];
    } },
  { id: 'arrival', group: 'Flying', name: 'Quantum arrival', about: '15 seconds before you get there.',
    test(v, m) {
      const q = v.quantum_travel; if (q?.state !== 4 || q.eta_seconds == null) { m.far = false; return [] }
      if (q.eta_seconds > 20) m.far = true; return m.far && q.eta_seconds <= 15 ? one(INFO, 'Arriving at ' + (q.destination?.display_name || 'your destination')) : [];
    } }
];
const GROUPS = ['Combat', 'Ship', 'Flying', 'You'], LIMITS = [.1, .15, .2, .25, .3, .4, .5, .6, .7, .8];
const DEFAULTS = { on: true, edge: true, sound: 'off', volume: .6, pick: {}, at: {} };

/* ---------- keeping track of them ---------- */
const TIMES = { [INFO]: 1, [CAUTION]: 1, [DANGER]: 6 }; // how often each kind sounds before it only shows
function watch() {
  const live = new Map(), since = new Map(), sounded = new Map(), log = []; let notes = {}, whose = {}, busy = 0;
  return {
    live, log,
    /** Looks at the newest state. Gives the warning whose sound is due now, if any. */
    update(s, set, now) {
      const seen = new Set(), ship = s.vehicle?.state, subject = { ship, you: s.actor };
      for (const rule of RULES) {
        const of = rule.of || 'ship', who = subject[of] && (of === 'you' ? 'you' : ship.class_name);
        if (whose[rule.id] !== who) { whose[rule.id] = who; notes[rule.id] = {} }
        if (who == null || !set.on || !(set.pick[rule.id] ?? !rule.off)) continue;
        const name = key => key ? rule.id + ':' + key : rule.id;
        for (const f of rule.test(subject[of], notes[rule.id], { s, now, limit: set.at[rule.id] ?? rule.at, was: key => live.get(name(key))?.level || 0 })) {
          const id = name(f.key), step = f.step || f.level; let w = live.get(id); seen.add(id);
          if (!w || w.over && rule.renew || step > w.step) {
            if (!since.has(id)) since.set(id, now);
            if (now - since.get(id) < (rule.hold || 0)) { if (w) w.seen = now; continue }
            const heard = sounded.get(id), again = heard && step <= heard.step && now - heard.at < (rule.rest ?? 5000);
            live.set(id, w = { id, rule, from: now, quiet: false, left: again ? 0 : TIMES[f.level], next: now, played: 0 });
            log.unshift({ at: now, level: f.level, text: f.text }); log.length = Math.min(log.length, 30);
          } else since.delete(id);
          Object.assign(w, { level: f.level, step, text: f.text, say: f.say, seen: now, over: false });
        }
      }
      for (const id of since.keys()) if (!seen.has(id)) since.delete(id);
      for (const [id, w] of live) {
        if (!seen.has(id)) { w.over = true; if (now - w.seen >= (w.rule.linger ?? (w.quiet ? 0 : 1000)) && (w.quiet || now - w.from >= 3000)) live.delete(id) }
        else if (w.level === CAUTION && now - w.from > 12000) w.quiet = true; // it has been seen or it isn't going to be: make room
      }
      // One sound at a time, the worst first. Lesser ones wait until the worse ones have had their say.
      const due = [...live.values()].filter(w => !w.quiet && !w.over && w.left > 0), worst = Math.max(...due.map(w => w.level));
      const w = now >= busy && due.filter(w => w.level === worst && now >= w.next).sort((a, b) => a.played - b.played)[0]; if (!w) return;
      w.left--; w.played++; w.next = now + (w.rule.every || 3000); busy = now + Math.min(w.rule.every || 2200, 2200); sounded.set(w.id, { at: now, step: w.step }); return w;
    },
    /** What to show, the worst and then the newest first. */
    list() { return [...live.values()].sort((a, b) => a.quiet - b.quiet || b.level - a.level || b.from - a.from) },
    /** One tap quiets everything on show. What came up in the last moment stays, as nobody can have read it yet. */
    silence(now) { for (const w of live.values()) if (now - w.from >= 400) w.quiet = true },
    clear() { live.clear(); since.clear(); notes = {}; whose = {} }
  };
}

/* ---------- sound ---------- */
// Notes as [hertz, start, length, hertz at the end], times in seconds.
const TONES = {
  [INFO]: [[660, 0, .16], [880, .17, .34]],
  [CAUTION]: [[620, 0, .14], [620, .22, .24]],
  [DANGER]: [[920, 0, .16], [690, .18, .16], [920, .36, .16], [690, .54, .16]],
  missile: Array.from({ length: 10 }, (_, i) => [i % 2 ? 1050 : 1400, i * .07, .06]),
  terrain: [[420, 0, .32, 980], [420, .4, .32, 980]]
};
function score(tone, c, to, volume, at) {
  const out = c.createGain(); out.gain.value = volume * volume * .9; out.connect(to); let end = 0;
  for (const [f, start, long, last] of TONES[tone]) {
    const o = c.createOscillator(), g = c.createGain(), t = at + start; end = Math.max(end, start + long);
    o.type = +tone === INFO ? 'sine' : 'triangle'; o.frequency.setValueAtTime(f, t); if (last) o.frequency.exponentialRampToValueAtTime(last, t + long);
    g.gain.setValueAtTime(0, t); g.gain.linearRampToValueAtTime(1, t + .008); g.gain.setValueAtTime(1, t + long - .02); g.gain.linearRampToValueAtTime(0, t + long);
    o.connect(g).connect(out); o.start(t); o.stop(t + long);
  }
  return end;
}
let context;
const audio = () => { try { return context ||= new AudioContext() } catch {} };
// Some browsers' nicer voices are spoken by a server. Only voices on the device itself are used, so nothing about the flight leaves it.
const voice = () => { const all = (window.speechSynthesis?.getVoices() || []).filter(v => v.localService && /^en([-_]|$)/i.test(v.lang)); return all.find(v => v.lang.replace('_', '-') === navigator.language) || all[0] };
function sound(w, set) {
  const c = audio(); if (c?.state !== 'running') return;
  const long = score(w.rule?.tone || w.level, c, c.destination, set.volume, c.currentTime + .02), v = set.sound === 'voice' && voice(); if (!v) return;
  setTimeout(() => { const u = new SpeechSynthesisUtterance(w.say); u.voice = v; u.lang = v.lang; u.rate = 1.1; u.volume = Math.min(1, set.volume * 1.3); speechSynthesis.cancel(); speechSynthesis.speak(u) }, long * 1000 + 60);
}
// With several windows open on one device, only one of them makes the sound.
const me = Math.random().toString(36).slice(2);
function speaker(now) {
  if (panel) return true;
  try {
    const [id, at] = JSON.parse(localStorage.getItem('speaker')) || []; if (id !== me && now - at < 3000) return false;
    if (id !== me || now - at > 1000) localStorage.setItem('speaker', JSON.stringify([me, now])); return id === me;
  } catch { return true }
}

/* ---------- on the page ---------- */
let kept, heard, asked, last = '', bar, tag, edge, words, dialog;
const watcher = watch();
const settings = () => { if (kept) return kept; const s = store.get('warnings', {}); return kept = { ...DEFAULTS, ...s, pick: { ...s.pick }, at: { ...s.at } } };
const save = change => { kept = { ...settings(), ...change }; store.set('warnings', kept); if (kept.sound === 'off') context?.suspend() };
const sign = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linejoin="round" stroke-linecap="round" aria-hidden="true"><path d="M12 3.5 2.5 20h19zM12 10v4.6M12 17.4v.1"/></svg>';

function silence() {
  watcher.silence(Date.now()); window.speechSynthesis?.cancel(); show();
  // The hub passes it on, so that the other screens go quiet too.
  if (actions.has('silence_warnings')) api('action', { name: 'silence_warnings' }).catch(() => {});
}
function update(s) {
  const now = Date.now(), set = settings(), loud = set.on && set.sound !== 'off';
  if (loud && audio()?.state !== 'running' && !asked) { asked = true; context.resume(); setTimeout(() => { if (context.state !== 'running') note('Tap the screen once so this device can play warning sounds.') }, 1500) }
  const mine = loud && context?.state === 'running' && speaker(now), due = watcher.update(s, set, now);
  if (s.silenced !== heard) { if (heard != null) watcher.silence(now); heard = s.silenced }
  if (due && mine && !due.quiet) sound(due, set);
  show(now);
}
function show(now = Date.now()) {
  const list = watcher.list(), top = list[0] && !list[0].quiet ? list[0] : null, glow = top?.level === DANGER && settings().edge;
  // The bar covers the ship's name, or the page's name when one MFD fills the window, so nothing on the pages moves or hides.
  const host = single() ? document.querySelector('.foot') : document.querySelector('.ship'); if (host && bar.parentNode !== host) host.append(bar, tag);
  host?.classList.toggle('warned', !top && list.length > 0);
  const flash = !!top && top.level > INFO && (top.level === DANGER || now - top.from < 6000), more = list.filter(w => w !== top && !w.quiet);
  const is = [top?.level, top?.text, ...more.map(w => w.text), flash, list.length, list[0]?.level, glow].join('|'); if (is === last) return; last = is;
  bar.hidden = !top; tag.hidden = !!top || !list.length; edge.hidden = !glow;
  if (top) { bar.dataset.level = top.level; bar.classList.toggle('flash', flash); bar.innerHTML = `${sign}<strong>${esc(top.text)}</strong>${more.length ? `<i>${more.map(w => esc(w.text)).join(', ')}</i><em>+${more.length}</em>` : ''}<em class="tap">Tap to silence</em>`; bar.setAttribute('aria-label', top.text + '. Silence warnings.') }
  if (!tag.hidden) { tag.dataset.level = Math.max(...list.map(w => w.level)); tag.innerHTML = sign + list.length; tag.setAttribute('aria-label', list.length + (list.length === 1 ? ' warning' : ' warnings') + ' still on. Show them.') }
  if (words.textContent !== (top?.say || '')) words.textContent = top?.say || ''; // for screen readers, once each
}
function clear() { watcher.clear(); show() }

/* ---------- the WARN page ---------- */
const CLASS = { [INFO]: 'up', [CAUTION]: 'warn', [DANGER]: 'bad' }, SOUNDS = { off: 'Off', tones: 'Tones', voice: 'Tones and voice' };
const at = t => new Date(t).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' });
function page(m) {
  const box = document.createElement('div'), keys = document.createElement('div'); box.className = 'read'; keys.className = 'keys';
  const key = (label, act) => { const b = document.createElement('button'); b.className = 'key'; b.innerHTML = `<span>${label}</span><small></small>`; b.onclick = act; keys.append(b); return b };
  const quiet = key('Silence', silence), sounds = key('Sound', () => { const all = Object.keys(SOUNDS), next = all[(all.indexOf(settings().sound) + 1) % all.length]; save({ sound: next === 'voice' && !voice() ? 'off' : next }); if (settings().sound !== 'off') test() });
  key('Set up', open).lastChild.textContent = 'Choose warnings'; m.view.append(box, keys); let was;
  m.keys.push({ update() {
    const list = watcher.list(), set = settings(), now = Date.now();
    quiet.disabled = !list.some(w => !w.quiet); quiet.lastChild.textContent = quiet.disabled ? 'Nothing to silence' : ''; sounds.lastChild.textContent = SOUNDS[set.sound]; sounds.classList.toggle('on', set.sound !== 'off');
    const old = watcher.log.filter(l => !list.some(w => w.from === l.at)).slice(0, 12);
    const html = (!set.on ? '<p class="empty">Warnings are off on this device.</p>' : list.length ? '<div class="now">' + list.map(w => `<div class="row ${CLASS[w.level]}"><span>${esc(w.text)}</span><span>${Math.floor((now - w.from) / 1000)} s</span></div>`).join('') + '</div>' : '<p class="empty">No warnings right now.</p>') +
      (old.length ? '<div><h2>Earlier</h2>' + old.map(l => `<div class="row"><span>${esc(l.text)}</span><span>${at(l.at)}</span></div>`).join('') + '</div>' : '');
    if (html !== was) box.innerHTML = was = html;
  } });
}

/* ---------- choosing them ---------- */
const test = () => { audio()?.resume().then(() => sound({ level: DANGER, say: 'Shields down' }, settings())) };
function open() {
  const set = settings(), list = watcher.list(), row = r => {
    const w = list.find(w => w.rule === r), small = w ? `<small class="${CLASS[w.level]}">Now: ${esc(w.text)}</small>` : r.about ? `<small>${r.about}</small>` : '';
    return `<div class="rule"><label class="check"><input type="checkbox" data-rule="${r.id}"${set.pick[r.id] ?? !r.off ? ' checked' : ''}><span>${r.name}${small && '<br>' + small}</span></label>` +
      (r.at ? `<select data-at="${r.id}" aria-label="${r.name}, warn at">${LIMITS.map(l => `<option value="${l}"${l === (set.at[r.id] ?? r.at) ? ' selected' : ''}>at ${percent(l)}</option>`).join('')}</select>` : '') + '</div>';
  };
  dialog.innerHTML = `<div class="stack"><h1>Warnings</h1>
<label class="check"><input type="checkbox" data-set="on"${set.on ? ' checked' : ''}><span>Show warnings on this device<br><small>They only tell you. They never press anything in the game.</small></span></label>
<label class="check"><input type="checkbox" data-set="edge"${set.edge ? ' checked' : ''}><span>Flash the edge of the screen for serious ones</span></label>
<label>Sound on this device<select data-set="sound">${Object.entries(SOUNDS).map(([v, t]) => `<option value="${v}"${v === set.sound ? ' selected' : ''}>${t}</option>`).join('')}</select><small data-hint></small></label>
<label>Volume<input type="range" data-set="volume" min="0.1" max="1" step="0.05" value="${set.volume}"></label>
${GROUPS.map(g => `<div><h2>${g}</h2>${RULES.filter(r => r.group === g).map(row).join('')}</div>`).join('')}
<div class="acts"><button class="act main" data-act="done">Done</button><button class="act" data-act="test">Test the sound</button><button class="act" data-act="reset">Back to defaults</button></div></div>`;
  hint(); if (panel && !dialog.open) api('typing', { on: true }).catch(() => {}); if (!dialog.open) dialog.showModal();
}
function hint() {
  const on = settings().sound, h = dialog.querySelector('[data-hint]'); if (!h) return;
  h.textContent = on === 'voice' && !voice() ? 'This device has no English voice of its own, so you only hear the tones.' : on === 'off' ? 'Turn it on where you want to hear it. Each device has its own setting.' : 'Serious warnings repeat until you tap the bar, for up to 20 seconds.';
}
function changed(e) {
  const t = e.target, set = settings(), { rule, at, set: name } = t.dataset;
  if (rule) save({ pick: { ...set.pick, [rule]: t.checked } });
  if (at) save({ at: { ...set.at, [at]: +t.value } });
  if (name) { save({ [name]: t.type === 'checkbox' ? t.checked : t.type === 'range' ? +t.value : t.value }); if (name === 'volume' || name === 'sound' && t.value !== 'off') test(); hint() }
}

if (typeof document !== 'undefined') {
  const make = (tag, id) => { const e = document.createElement(tag); e.id = id; e.hidden = tag !== 'dialog'; return e };
  bar = make('button', 'warnBar'); tag = make('button', 'warnTag'); edge = make('div', 'warnEdge'); dialog = make('dialog', 'warn');
  words = document.createElement('div'); words.className = 'unseen'; words.setAttribute('role', 'alert'); document.body.append(edge, words, dialog);
  bar.onclick = () => { navigator.vibrate?.(15); silence() }; tag.onclick = open; document.getElementById('warnOpen').onclick = open;
  dialog.addEventListener('change', changed);
  dialog.addEventListener('click', e => { const a = e.target.dataset.act; if (a === 'done') dialog.close(); if (a === 'test') test(); if (a === 'reset') { save({ ...DEFAULTS, sound: settings().sound, volume: settings().volume }); open() } });
  dialog.addEventListener('close', () => { if (panel && !document.getElementById('dlg').open) api('typing', { on: false }).catch(() => {}); last = ''; show() });
  // Browsers keep a page silent until it has been touched once.
  for (const e of ['pointerup', 'keydown']) addEventListener(e, () => { if (context && context.state !== 'running' && settings().sound !== 'off') context.resume() }, true);
  window.speechSynthesis?.addEventListener?.('voiceschanged', () => dialog.open && hint()); window.speechSynthesis?.getVoices();
  addEventListener('storage', e => { if (e.key === 'warnings') kept = null });
  addEventListener('pagehide', () => { try { if (JSON.parse(localStorage.getItem('speaker'))?.[0] === me) localStorage.removeItem('speaker') } catch {} });
}
/** What is wrong right now, the worst first. Nothing when warnings are off on this device. */
const list = () => settings().on ? watcher.list() : null;
return { RULES, DEFAULTS, TONES, watch, score, update, clear, page, list };
})();
