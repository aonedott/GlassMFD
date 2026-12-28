// Run with: node tests/warnings.mjs
// Checks the rules in src/warnings.js against made-up telemetry, 10 states a second as the hub sends them.
import { readFileSync } from 'node:fs';
const { RULES, DEFAULTS, TONES, watch } = new Function(readFileSync(new URL('../src/warnings.js', import.meta.url), 'utf8') + '\nreturn warnings')();
let failed = 0;
const check = (name, ok, got) => { console.log((ok ? 'ok    ' : 'FAIL  ') + name + (ok ? '' : ': ' + JSON.stringify(got))); if (!ok) failed++ };

// A healthy ship and player. Each test changes only what it is about.
const calm = () => ({
  header: { game_time_unix_ms: 1e12 },
  vehicle: { state: { class_name: 'ANVL_Hornet_F7C_Mk2', type: 1, health: 1, doors: { open_state: 2 }, master_mode: { mode: 2, spooled: true }, power: { shield_generators: true },
    annunciators: { pwr: 1, wpn: 1, thr: 1, shld: 1, cool: 4, qdrv: 1, radr: 1, prox: 1, hit: 1, misl: 1 }, shields: { level: 1, faces: [1, 1, 1, 1] }, quantum_travel: { state: 2 },
    flight: { state: { is_landed: false, gear: 1 }, instruments: { speed: 200, hydrogen_fuel: .9, quantum_fuel: .9, radar_altitude: 5000, vertical_speed_indicator: 0, boost: { critical: false } } } } },
  weapons: { countermeasures: [{ type: 1, amount: 24 }, { type: 1, amount: 24 }, { type: 2, amount: 12 }] },
  actor: { vitals: { health: { current: 100, max: 100 }, oxygen: { current: 1, max: 1 }, hunger: { current: 80, max: 100 }, thirst: { current: 80, max: 100 }, body_temperature: { current: 36.8, max: 45 } },
    environment: { ambient_radiation_rate: 0 }, state: { locomotion: 3, crime_stat: 0 } }
});
/** Plays scenes one after another: [seconds, change to the calm state]. Returns what happened. */
function play(scenes, set = {}, w = watch(), start = 1e6) {
  const o = { w, at: start, texts: [], sounds: [], set: { ...DEFAULTS, ...set } };
  o.go = (seconds, change) => { for (let i = 0; i < seconds * 10; i++) { const s = calm(); change?.(s.vehicle.state, s.actor, s, i / 10); const due = w.update(s, o.set, o.at); if (due) o.sounds.push(due.text); for (const x of w.list()) if (!o.texts.includes(x.text)) o.texts.push(x.text); o.at += 100 } return o };
  for (const [seconds, change] of scenes) o.go(seconds, change);
  return o;
}
const names = o => o.w.list().map(x => x.text);
const fly = v => v.flight.instruments;

check('a healthy ship is quiet', !play([[30]]).texts.length, play([[30]]).texts);
check('no ship and no player is quiet', !play([[5, (v, a, s) => { delete s.vehicle; delete s.actor }]]).texts.length);
check('a bare ship with nothing filled in is quiet', !play([[5, (v, a, s) => { s.vehicle.state = { class_name: 'x', type: 0 }; s.actor = {}; delete s.weapons }]]).texts.length);
check('every rule has a group, a name and a tone it can play', RULES.every(r => r.group && r.name && (!r.tone || TONES[r.tone])) && new Set(RULES.map(r => r.id)).size === RULES.length);

let o = play([[2], [4, v => { v.annunciators.misl = 5 }]]);
check('a missile sounds once and leaves the bar by itself', names(o)[0] === 'Missile warning' && o.sounds.length === 1 && o.w.list()[0].quiet, o.sounds);
o.go(1.2); check('and it leaves when it is over', !names(o).length, names(o));
o.go(.2, v => { v.annunciators.misl = 3 }); check('the next missile warns again', o.sounds.length === 2 && !o.w.list()[0].quiet);
o.go(.8, v => { v.annunciators.misl = 3 }); o.w.silence(o.at); o.go(1, v => { v.annunciators.misl = 3 }); check('a tap clears it sooner', o.sounds.length === 2 && o.w.list()[0].quiet);
o = play([[1], [1, v => { v.annunciators.misl = 5 }], [1], [.2, v => { v.annunciators.misl = 5 }]]);
check('also when it comes while the last is still on show', o.sounds.length === 2, o.sounds);
o = play([[1], [.3, v => { v.annunciators.misl = 5 }]]); o.w.silence(o.at);
check("a tap can't silence what just appeared", !o.w.list()[0].quiet);

const shields = (level, faces) => v => { v.shields = { level, faces: faces || [level, level, level, level] } };
o = play([[1], [1, shields(.2)], [1, shields(.01)]]);
check('shields go from low to down', o.texts[0] === 'Shields low, 20%' && names(o)[0] === 'Shields down' && o.w.list().length === 1, o.texts);
o.go(.5, shields(.01)); check('it stays on the bar for two flashes', !o.w.list()[0].quiet); o.go(1, shields(.01)); check('and no longer', o.w.list()[0].quiet);
o.go(60, shields(.01)); check('a lasting problem does not come back', o.sounds.join() === 'Shields low,Shields down'.replace(/low/, 'low, 20%') && o.w.list()[0].quiet, o.sounds);
o.go(8); o.go(1, shields(.01)); check('unless it had cleared', o.sounds.length === 3 && !o.w.list()[0].quiet, o.sounds);
o = play([[5, shields(0)], [5, shields(.1)], [5, shields(.6)]]);
check('shields still charging are no warning', !o.texts.length, o.texts);
o = play([[2], [10, v => { v.master_mode.mode = 1; shields(0)(v) }], [2, shields(.1)]]);
check('nor are shields that NAV mode turned off', !o.texts.length, o.texts);
o = play([[2], [10, v => { v.power.shield_generators = false; shields(0)(v) }]]);
check('nor ones the player turned off', !o.texts.length, o.texts);
o = play([[2], [2, shields(.75, [1, 0, 1, 1])]]);
check('one side down says which', names(o).join() === 'Rear shield down', names(o));
o = play([[2], [2, shields(1, [1])], [2, shields(.1, [.1])]]);
check('a bubble shield has no sides', names(o).join() === 'Shields low, 10%', names(o));
o = play([[2], ...Array(10).fill().flatMap(() => [[.5, shields(.24)], [.5, shields(.26)]])]);
check('hovering around the limit warns once', o.sounds.length === 1, o.sounds);

o = play([[1, v => { v.health = .48 }], [1, v => { v.health = .2 }]]);
check('hull damage gets worse', o.texts.join() === 'Hull damaged, 48%,Hull critical, 20%', o.texts);
o = play([[2, v => { v.health = .65 }]], { at: { hull: .7 } }); check('the limit can be changed', names(o)[0] === 'Hull damaged, 65%', names(o));
o = play([[3, v => { v.health = .1; v.annunciators.misl = 5 }]], { pick: { hull: false } }); check('a warning can be turned off', names(o).join() === 'Missile warning', names(o));
o = play([[3, v => { v.health = .1 }]], { on: false }); check('so can all of them', !names(o).length);
o = play([[20, v => { v.health = .4 }]]); check('a yellow warning goes away too', o.w.list()[0].quiet && o.sounds.length === 1);

o = play([[1, v => { fly(v).hydrogen_fuel = .15 }]]); check('fuel has to stay low for a moment', !o.texts.length); o.go(1, v => { fly(v).hydrogen_fuel = .15 });
check('then it warns', names(o)[0] === 'Hydrogen low, 15%', names(o));
o = play([[5, v => { fly(v).hydrogen_fuel = 0 }]]); check('a ship that sends no fuel reading is quiet', !o.texts.length, o.texts);
o = play([[1], [3, v => { fly(v).hydrogen_fuel = 0 }]]); check('a tank that runs dry is not', names(o)[0] === 'Hydrogen critical, 0%', names(o));
o = play([[5, v => { delete fly(v).quantum_fuel }]]); check('no quantum tank, no warning', !o.texts.length);

const sinking = (high, sink, more) => v => { fly(v).radar_altitude = high; fly(v).vertical_speed_indicator = -sink; more?.(v) };
check('diving at the ground says pull up', names(play([[1, sinking(400, 100)]]))[0] === 'Pull up');
check('a fast descent from high up does not', !play([[1, sinking(4000, 100)]]).texts.length);
check('nor does landing', !play([[3, sinking(90, 25, v => { v.flight.state.gear = 3 })]]).texts.length && !play([[3, sinking(2, 21, v => { v.flight.state.is_landed = true })]]).texts.length);
check('nor space, where there is no ground', !play([[3, sinking(null, 100)]]).texts.length && !play([[3, sinking(0, 100)]]).texts.length);
check('landing with the gear up', names(play([[2, sinking(20, 3, v => { fly(v).speed = 10 })]]))[0] === 'Landing gear is up');
check('open doors only matter in flight', names(play([[5, v => { v.doors.open_state = 1 }]]))[0] === 'Doors open' && !play([[9, v => { v.doors.open_state = 1; fly(v).speed = 0 }]]).texts.length);
check('a ground vehicle never needs to pull up', !play([[3, sinking(20, 30, v => { v.type = 2; v.doors.open_state = 1 })]]).texts.length);

o = play([[1, v => { v.annunciators.hit = 5 }], [6], [1, v => { v.annunciators.hit = 5 }], [6], [1, v => { v.annunciators.hit = 5 }]]);
check('one fight is one warning', o.sounds.length === 1, o.sounds); o.w.silence(o.at); o.go(4); o.go(1, v => { v.annunciators.hit = 5 });
check('and stays silenced until it is over', o.sounds.length === 1 && o.w.list()[0].quiet); o.go(10); check('then it is gone', !names(o).length);
o = play([[2, v => { v.annunciators.cool = 5; v.annunciators.radr = 6 }]]);
check('major system faults warn, minor ones only light the lamp', names(o).join() === 'Cooling fault,Radar fault', names(o));

const pods = (d, n) => (v, a, s) => { s.weapons.countermeasures = [{ type: 1, amount: d }, { type: 2, amount: n }] };
o = play([[1, pods(48, 12)], [2, pods(12, 12)], [6, pods(5, 12)], [2, pods(0, 12)]]);
check('decoys run low, then out', o.texts.join() === 'Decoys low, 12 left,Decoys low, 5 left,Out of decoys' && o.sounds.length === 2, o.sounds);
check('a ship that never had any is quiet', !play([[5, pods(0, 0)]]).texts.length);
o = play([[1, pods(48, 12)], [3, (v, a, s) => { v.class_name = 'RSI_Aurora_MR'; pods(8, 4)(v, a, s) }]]); check('another ship starts afresh', !o.texts.length, o.texts);

const jump = eta => (v, a, s, t) => { v.quantum_travel = { state: 4, eta_seconds: eta - t, destination: { display_name: 'Port Tressler' } } };
o = play([[30, jump(30)], [4]]); check('quantum arrival, once', o.texts.join() === 'Arriving at Port Tressler' && o.sounds.length === 1 && !names(o).length, o);
check('a short hop needs no reminder', !play([[8, jump(8)]]).texts.length);

o = play([[2, (v, a) => { a.vitals.oxygen.current = .4 }], [2, (v, a) => { a.vitals.oxygen.current = .2 }]]); check('oxygen', o.texts.join() === 'Oxygen low, 40%,Oxygen critical, 20%', o.texts);
check('the dead need no warnings', !play([[3, (v, a) => { a.vitals.health.current = 0; a.vitals.oxygen.current = 0 }]]).texts.length);
o = play([[4, (v, a) => { a.vitals.body_temperature.current = 39.5 }], [5, (v, a) => { a.vitals.body_temperature.current = 40.4 }]]); check('heat', o.w.list()[0].level === 3 && o.texts[0] === 'Body too hot, 39.5 °C', o.texts);
check('cold, and no reading', names(play([[4, (v, a) => { a.vitals.body_temperature.current = 34.6 }]]))[0] === 'Body too cold, 34.6 °C' && !play([[4, (v, a) => { a.vitals.body_temperature = { current: 0, max: 0 } }]]).texts.length);
check('radiation, but not in a seat', names(play([[3, (v, a) => { a.environment.ambient_radiation_rate = .9; a.state.locomotion = 1 }]]))[0] === 'High radiation' && !play([[3, (v, a) => { a.environment.ambient_radiation_rate = .9 }]]).texts.length);
check('thirst', names(play([[4, (v, a) => { a.vitals.thirst.current = 15 }]]))[0] === 'Water low, 15%');
o = play([[2], [3, (v, a) => { a.state.crime_stat = 2 }]]); check('CrimeStat going up', names(o)[0] === 'CrimeStat is now 2', names(o)); o.go(15, (v, a) => { a.state.crime_stat = 2 }); check('is told once', !names(o).length && o.sounds.length === 1);
check('an old CrimeStat is no news', !play([[5, (v, a) => { a.state.crime_stat = 3 }]]).texts.length);
check('a contract with four minutes left', names(play([[1, (v, a, s) => { a.state.tracked_contract = { details: { ends_at_unix_ms: s.header.game_time_unix_ms + 245000 } } }]]))[0] === 'Contract ends in 4:05');

o = play([[1], [10, v => { v.health = .1; v.health = .2; v.annunciators.wpn = 5; v.annunciators.cool = 5 }]]);
check('several take turns, the worst first', o.sounds.join() === 'Hull critical, 20%,Cooling fault,Weapon fault' && o.w.list().every(w => w.quiet), o.sounds);
check('each is logged once', o.w.log.length === 3, o.w.log);
o.w.clear(); check('clearing empties it', !o.w.list().length);
console.log('warnings: ' + (failed ? failed + ' failed' : 'all passed')); process.exitCode = failed ? 1 : 0;
