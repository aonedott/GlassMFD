//! Ship warnings, with the same rules as src/warnings.js: what counts as one, when it starts and ends, and the panel that lists them.
//! They only inform. Nothing in here presses a key or starts a game action.
use std::time::Instant;
use super::Face;
use super::read::*;
use crate::draw::esc;
use serde_json::{Map, Value, json};
use std::collections::HashMap;

pub const INFO: u8 = 1;
pub const CAUTION: u8 = 2;
pub const DANGER: u8 = 3;

/// Numbers that a rule keeps for itself. They start empty for each ship.
type Notes = HashMap<&'static str, f64>;

pub struct Rule {
    pub id: &'static str,
    pub group: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    pub you: bool, // about the player, not the ship
    pub at: Option<f64>,
    pub off: bool,
    pub tone: &'static str,
    hold: i64,   // how long it must last before it counts
    linger: i64, // how long it stays after it ends
    rest: i64,   // how soon it may sound again, unless it got worse
    renew: bool, // coming back is a new one, even while the last is still on show
    test: fn(&At) -> Vec<Found>,
}

/// What a rule looks at.
struct At<'a> {
    v: &'a Value, // the ship or the player
    s: &'a Value, // everything the hub sent
    notes: &'a std::cell::RefCell<Notes>,
    was: &'a dyn Fn(&str) -> u8, // how bad this one is now
    limit: f64,
    now: i64,
}

struct Found {
    key: &'static str,
    level: u8,
    step: f64,
    text: String,
    say: String,
}

fn found(level: u8, text: impl Into<String>, say: &str) -> Found {
    Found { key: "", level, step: level as f64, text: text.into(), say: say.into() }
}
fn one(level: u8, text: impl Into<String>, say: &str) -> Vec<Found> {
    vec![found(level, text, say)]
}
fn same(level: u8, text: &str) -> Vec<Found> {
    one(level, text, text)
}
/// At or below the limit. Once raised it stays until the value is clearly above the limit again, so it can't flicker.
fn below(v: f64, limit: f64, raised: bool, slack: f64) -> bool {
    v <= limit + if raised { slack } else { 0. }
}
fn low(v: f64, limit: f64, was: u8, name: &str, worse: &str) -> Vec<Found> {
    let level = if below(v, limit / 2., was == DANGER, 0.04) { DANGER } else if below(v, limit, was > 0, 0.04) { CAUTION } else { return vec![] };
    let name = if level == DANGER { worse } else { name };
    one(level, format!("{name}, {}", pct(Some(v))), name)
}

impl At<'_> {
    fn n(&self, path: &str) -> Option<f64> {
        path.split('.').fold(self.v, |v, k| &v[k]).as_f64()
    }
    fn more(&self, path: &str, than: f64) -> bool {
        self.n(path).is_some_and(|v| v > than)
    }
    fn flying(&self) -> bool {
        self.n("type").unwrap_or(0.) < 2. && self.v["flight"]["state"]["is_landed"] != true && self.v["quantum_travel"]["state"] != 4 // ground vehicles have other types
    }
    fn note(&self, k: &'static str) -> f64 {
        self.notes.borrow().get(k).copied().unwrap_or(0.)
    }
    fn keep(&self, k: &'static str, v: f64) {
        self.notes.borrow_mut().insert(k, v);
    }
    fn part(&self, k: &str) -> Option<f64> {
        ratio(&self.v["vitals"][k]).filter(|v| *v > 0.)
    }
    /// Shields are off by design in NAV.
    fn shields_off(&self) -> bool {
        self.v["master_mode"]["mode"] == 1 || self.v["power"]["shield_generators"] == false
    }
}

const RULE: Rule = Rule { id: "", group: "", name: "", about: "", you: false, at: None, off: false, tone: "", hold: 0, linger: 1000, rest: 5000, renew: false, test: |_| vec![] };

/// In order of urgency.
pub static RULES: [Rule; 23] = [
    Rule { id: "missile", group: "Combat", name: "Missile warning", tone: "missile", rest: 0, renew: true, test: |a| if a.more("annunciators.misl", 2.) { one(DANGER, "Missile warning", "Missile") } else { vec![] }, ..RULE },
    Rule {
        id: "terrain", group: "Flying", name: "Pull up", about: "Five seconds from the ground and still sinking, with the gear up.", tone: "terrain", hold: 250, linger: 500,
        test: |a| {
            let (Some(sink), Some(high)) = (a.n("flight.instruments.vertical_speed_indicator").map(|v| -v), a.n("flight.instruments.radar_altitude")) else { return vec![] };
            let near = high > 0. && sink > 20. && a.flying() && !a.more("flight.state.gear", 1.) && high / sink < if (a.was)("") > 0 { 7. } else { 5. };
            if near { one(DANGER, "Pull up", "Pull up. Pull up.") } else { vec![] }
        }, ..RULE
    },
    Rule {
        id: "shields", group: "Combat", name: "Shields low or down", at: Some(0.25), hold: 200,
        // They climb from nothing after NAV, so they must have been up before low means anything.
        test: |a| {
            let level = a.n("shields.level").unwrap_or(0.);
            if list(&a.v["shields"]["faces"]).is_empty() || a.shields_off() {
                a.keep("up", 0.);
                return vec![];
            }
            if level > a.limit + 0.1 {
                a.keep("up", 1.);
            }
            let was = (a.was)("");
            if a.note("up") == 0. {
                vec![]
            } else if below(level, 0.03, was == DANGER, 0.1) {
                same(DANGER, "Shields down")
            } else if below(level, a.limit, was > 0, 0.04) {
                one(CAUTION, format!("Shields low, {}", pct(Some(level))), "Shields low")
            } else {
                vec![]
            }
        }, ..RULE
    },
    Rule { id: "hull", group: "Ship", name: "Hull damage", at: Some(0.5), hold: 300, test: |a| a.n("health").filter(|h| *h > 0.).map_or(vec![], |h| low(h, a.limit, (a.was)(""), "Hull damaged", "Hull critical")), ..RULE },
    Rule {
        id: "near", group: "Flying", name: "Proximity", about: "When the ship calls it major. Quiet while the landing gear is out.", hold: 300,
        test: |a| if a.more("annunciators.prox", 4.) && a.flying() && !a.more("flight.state.gear", 1.) { same(CAUTION, "Proximity") } else { vec![] }, ..RULE
    },
    Rule { id: "oxygen", group: "You", name: "Oxygen", you: true, hold: 1000, test: |a| a.part("oxygen").map_or(vec![], |v| low(v, 0.5, (a.was)(""), "Oxygen low", "Oxygen critical")), ..RULE },
    Rule { id: "health", group: "You", name: "Your health", you: true, hold: 300, test: |a| a.part("health").map_or(vec![], |v| low(v, 0.5, (a.was)(""), "Health low", "Health critical")), ..RULE },
    Rule {
        id: "systems", group: "Ship", name: "System faults", about: "Power, cooling, thrusters and the rest, when the ship calls it major.", hold: 500,
        test: |a| {
            let parts = [("pwr", "Power plant", DANGER), ("thr", "Thruster", DANGER), ("cool", "Cooling", DANGER), ("shld", "Shield generator", CAUTION), ("wpn", "Weapon", CAUTION), ("qdrv", "Quantum drive", CAUTION), ("radr", "Radar", CAUTION)];
            let bad = |k: &str| a.v["annunciators"][k].as_f64().is_some_and(|x| x > 4.) && !(k == "shld" && a.n("shields.level").is_some_and(|l| l < 0.25));
            parts.iter().filter(|p| bad(p.0)).map(|&(key, name, level)| Found { key, ..found(level, format!("{name} fault"), &format!("{name} fault")) }).collect()
        }, ..RULE
    },
    Rule {
        id: "fuel", group: "Ship", name: "Hydrogen low", at: Some(0.2), hold: 1500,
        // The game sends 0 both for an empty tank and for no reading, so a tank has to have held something first.
        test: |a| {
            let Some(f) = a.n("flight.instruments.hydrogen_fuel") else { return vec![] };
            if f > 0. {
                a.keep("had", 1.);
            }
            if a.note("had") > 0. { low(f, a.limit, (a.was)(""), "Hydrogen low", "Hydrogen critical") } else { vec![] }
        }, ..RULE
    },
    Rule {
        id: "stall", group: "Flying", name: "Stall", about: "When the game shakes the stick. Not every setup sends this.", hold: 250, linger: 500,
        test: |a| if a.s["force_feedback"]["stick_shaker"].as_f64().is_some_and(|v| v > 0.1) { one(CAUTION, "Stall warning", "Stall") } else { vec![] }, ..RULE
    },
    Rule {
        id: "gear", group: "Flying", name: "Landing with the gear up", about: "Low, slow and sinking.", hold: 1000, linger: 1500,
        test: |a| {
            let i = |k: &str| a.v["flight"]["instruments"][k].as_f64();
            let low = i("radar_altitude").is_some_and(|h| h > 0. && h < 60.) && i("speed").is_some_and(|s| s < 40.) && i("vertical_speed_indicator").is_some_and(|c| c < -0.5);
            if low && a.v["flight"]["state"]["gear"] == 1 && a.flying() { one(CAUTION, "Landing gear is up", "Landing gear") } else { vec![] }
        }, ..RULE
    },
    Rule { id: "hit", group: "Combat", name: "Taking hits", linger: 8000, test: |a| if a.more("annunciators.hit", 2.) { same(CAUTION, "Taking hits") } else { vec![] }, ..RULE },
    Rule {
        id: "side", group: "Combat", name: "One shield side down", hold: 200,
        test: |a| {
            let f: Vec<f64> = list(&a.v["shields"]["faces"]).iter().filter_map(Value::as_f64).collect();
            if f.len() < 2 || a.shields_off() {
                a.keep("up", 0.);
                return vec![];
            }
            if f.iter().all(|v| *v > 0.15) {
                a.keep("up", 1.);
            }
            if a.note("up") == 0. || a.n("shields.level").is_some_and(|l| l <= 0.03) {
                return vec![];
            }
            ["Front", "Rear", "Left", "Right"].into_iter().zip(f).filter(|(n, v)| below(*v, 0.02, (a.was)(n) > 0, 0.08)).map(|(key, _)| Found { key, ..found(CAUTION, format!("{key} shield down"), &format!("{key} shield down")) }).collect()
        }, ..RULE
    },
    Rule {
        id: "decoys", group: "Combat", name: "Decoys or noise running out", about: "At a quarter of what you had, and at none.",
        test: |a| {
            let mut out = vec![];
            for (key, kind) in [("Decoys", 1), ("Noise", 2)] {
                if !list(&a.s["weapons"]["countermeasures"]).iter().any(|c| c["type"] == kind) {
                    continue;
                }
                let left = super::panels::rounds(a.s, kind);
                let most = a.note(key).max(left as f64);
                a.keep(key, most);
                if most > 0. && left as f64 <= most / 4. {
                    out.push(if left > 0 {
                        Found { key, step: 2., ..found(CAUTION, format!("{key} low, {left} left"), &format!("{key} low")) }
                    } else {
                        Found { key, step: 2.5, ..found(CAUTION, format!("Out of {}", key.to_lowercase()), &format!("Out of {key}")) }
                    });
                }
            }
            out
        }, ..RULE
    },
    Rule {
        id: "jump", group: "Ship", name: "Quantum fuel low", at: Some(0.2), hold: 1500,
        test: |a| a.n("flight.instruments.quantum_fuel").filter(|f| below(*f, a.limit, (a.was)("") > 0, 0.04)).map_or(vec![], |f| one(CAUTION, format!("Quantum fuel low, {}", pct(Some(f))), "Quantum fuel low")), ..RULE
    },
    Rule {
        id: "doors", group: "Ship", name: "Doors open in flight", hold: 4000,
        test: |a| if a.v["doors"]["open_state"] == 1 && a.flying() && a.more("flight.instruments.speed", 50.) { same(CAUTION, "Doors open") } else { vec![] }, ..RULE
    },
    Rule { id: "boost", group: "Ship", name: "Boost used up", off: true, test: |a| if a.v["flight"]["instruments"]["boost"]["critical"] == true { one(CAUTION, "Boost used up", "Boost") } else { vec![] }, ..RULE },
    Rule {
        id: "heat", group: "You", name: "Body temperature", about: "Under 35 or over 39 °C.", you: true, hold: 3000,
        test: |a| {
            let Some(t) = a.n("vitals.body_temperature.current").filter(|t| *t > 20. && *t < 60.) else { return vec![] }; // 0 is no reading
            let (off, was) = ((t - 39.).max(35. - t), (a.was)(""));
            let level = if off > if was == DANGER { 0.7 } else { 1. } { DANGER } else if off > if was > 0 { -0.3 } else { 0. } { CAUTION } else { return vec![] };
            let (word, say) = if t > 37. { ("hot", "You are overheating") } else { ("cold", "You are freezing") };
            one(level, format!("Body too {word}, {t:.1} °C"), say)
        }, ..RULE
    },
    Rule {
        id: "rays", group: "You", name: "Radiation", about: "While you are out of your seat.", you: true, hold: 2000,
        test: |a| {
            let was = (a.was)("");
            match a.n("environment.ambient_radiation_rate").filter(|r| a.v["state"]["locomotion"] != 3 && *r > if was > 0 { 0.6 } else { 0.7 }) {
                Some(r) => same(if r > if was == DANGER { 1.3 } else { 1.5 } { DANGER } else { CAUTION }, "High radiation"),
                None => vec![],
            }
        }, ..RULE
    },
    Rule {
        id: "needs", group: "You", name: "Food and water", about: "At 20%.", you: true, hold: 3000,
        test: |a| [("Food", "hunger"), ("Water", "thirst")].into_iter().filter_map(|(key, n)| Some((key, a.part(n).filter(|v| below(*v, 0.2, (a.was)(key) > 0, 0.04))?))).map(|(key, v)| Found { key, ..found(CAUTION, format!("{key} low, {}", pct(Some(v))), &format!("{key} low")) }).collect(), ..RULE
    },
    Rule {
        id: "crime", group: "You", name: "CrimeStat goes up", you: true,
        test: |a| {
            let Some(c) = a.n("state.crime_stat") else { return vec![] };
            let before = a.notes.borrow().get("was").copied();
            if before.is_some_and(|b| c > b) {
                a.keep("until", (a.now + 10_000) as f64);
            }
            if before.is_some_and(|b| c < b) {
                a.keep("until", 0.);
            }
            a.keep("was", c);
            if (a.now as f64) < a.note("until") { one(CAUTION, format!("CrimeStat is now {c}"), &format!("Crime stat {c}")) } else { vec![] }
        }, ..RULE
    },
    Rule {
        id: "contract", group: "You", name: "Contract running out", about: "Five minutes before its time limit.", you: true,
        test: |a| {
            let (Some(end), Some(now)) = (a.n("state.tracked_contract.details.ends_at_unix_ms").filter(|e| *e > 0.), a.s["header"]["game_time_unix_ms"].as_f64().filter(|e| *e > 0.)) else { return vec![] };
            let left = ((end - now) / 1000.).ceil() as i64;
            if left > 0 && left <= 300 { one(CAUTION, format!("Contract ends in {}:{:02}", left / 60, left % 60), "Contract time is running out") } else { vec![] }
        }, ..RULE
    },
    Rule {
        id: "arrival", group: "Flying", name: "Quantum arrival", about: "15 seconds before you get there.",
        test: |a| {
            let q = &a.v["quantum_travel"];
            let Some(eta) = q["eta_seconds"].as_f64().filter(|_| q["state"] == 4) else {
                a.keep("far", 0.);
                return vec![];
            };
            if eta > 20. {
                a.keep("far", 1.);
            }
            let to = format!("Arriving at {}", text(&q["destination"]["display_name"]).unwrap_or("your destination"));
            if a.note("far") > 0. && eta <= 15. { same(INFO, &to) } else { vec![] }
        }, ..RULE
    },
];

pub const GROUPS: [&str; 4] = ["Combat", "Ship", "Flying", "You"];
pub const LIMITS: [f64; 10] = [0.1, 0.15, 0.2, 0.25, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8];

/// What the player chose about warnings, as kept with the panel's other choices.
#[derive(Clone)]
pub struct Set(Map<String, Value>);

impl Set {
    pub fn read(prefs: &Map<String, Value>) -> Set {
        let mut m = json!({ "on": true, "edge": true, "sound": "off", "volume": 0.6, "pick": {}, "at": {} }).as_object().unwrap().clone();
        prefs.get("warnings").and_then(Value::as_object).into_iter().flatten().for_each(|(k, v)| _ = m.insert(k.clone(), v.clone()));
        Set(m)
    }
    pub fn get(&self, k: &str) -> &Value {
        self.0.get(k).unwrap_or(&Value::Null)
    }
    pub fn all(self) -> Map<String, Value> {
        self.0
    }
    pub fn is(&self, k: &str) -> bool {
        self.get(k) == true
    }
    pub fn picked(&self, r: &Rule) -> bool {
        self.get("pick")[r.id].as_bool().unwrap_or(!r.off)
    }
    pub fn at(&self, r: &Rule) -> f64 {
        self.get("at")[r.id].as_f64().or(r.at).unwrap_or(0.)
    }
}

#[derive(Clone)]
pub struct Warning {
    pub id: String,
    pub rule: &'static Rule,
    pub from: i64,
    pub quiet: bool,
    pub turn: i64, // when it came on the bar
    pub level: u8,
    pub text: String,
    pub say: String,
    mute: bool,
    step: f64,
    seen: i64,
    over: bool,
}

/// Each one is on the bar for two flashes, with one sound, and then goes away even if it is still true.
const TURN: i64 = 2000;

#[derive(Default)]
pub struct Watch {
    live: Vec<Warning>,
    pub log: Vec<(i64, String)>,
    since: HashMap<String, i64>,
    sounded: HashMap<String, (i64, f64)>,
    notes: HashMap<&'static str, (String, std::cell::RefCell<Notes>)>, // by rule, with whose they are
}

impl Watch {
    /// Looks at the newest state. Gives the warning whose sound is due now, if any.
    pub fn update(&mut self, s: &Value, set: &Set, now: i64) -> Option<Warning> {
        let mut seen: Vec<String> = vec![];
        for rule in &RULES {
            let v = if rule.you { &s["actor"] } else { ship_of(s) };
            let who = if !v.is_object() { "" } else if rule.you { "you" } else { v["class_name"].as_str().unwrap_or("?") };
            if self.notes.get(rule.id).is_none_or(|n| n.0 != who) {
                self.notes.insert(rule.id, (who.into(), Default::default()));
            }
            if who.is_empty() || !set.is("on") || !set.picked(rule) {
                continue;
            }
            let name = |key: &str| if key.is_empty() { rule.id.to_string() } else { format!("{}:{key}", rule.id) };
            let was = |key: &str| self.live.iter().find(|w| w.id == name(key)).map_or(0, |w| w.level);
            let all = (rule.test)(&At { v, s, notes: &self.notes[rule.id].1, was: &was, limit: set.at(rule), now });
            for f in all {
                let id = name(f.key);
                seen.push(id.clone());
                let mut at = self.live.iter().position(|w| w.id == id);
                if at.is_none_or(|i| self.live[i].over && rule.renew || f.step > self.live[i].step) {
                    let since = *self.since.entry(id.clone()).or_insert(now);
                    if now - since < rule.hold {
                        if let Some(i) = at {
                            self.live[i].seen = now;
                        }
                        continue;
                    }
                    let mute = self.sounded.get(&id).is_some_and(|h| f.step <= h.1 && now - h.0 < rule.rest);
                    let new = Warning { id: id.clone(), rule, from: now, quiet: false, turn: 0, level: f.level, text: String::new(), say: String::new(), mute, step: f.step, seen: now, over: false };
                    match at {
                        Some(i) => self.live[i] = new,
                        None => {
                            self.live.push(new);
                            at = Some(self.live.len() - 1);
                        }
                    }
                    self.log.insert(0, (now, f.text.clone()));
                    self.log.truncate(30);
                } else {
                    self.since.remove(&id);
                }
                let w = &mut self.live[at.unwrap()];
                (w.level, w.step, w.text, w.say, w.seen, w.over) = (f.level, f.step, f.text, f.say, now, false);
            }
        }
        self.since.retain(|id, _| seen.contains(id));
        self.live.retain_mut(|w| {
            w.quiet |= w.turn != 0 && now - w.turn >= TURN;
            if seen.contains(&w.id) {
                return true;
            }
            w.over = true;
            now - w.seen < w.rule.linger || !(w.quiet || w.turn == 0)
        });
        // One at a time, the worst first. The others wait for their turn.
        let first = self.list().first().filter(|w| !w.quiet && w.turn == 0)?.id.clone();
        let w = self.live.iter_mut().find(|w| w.id == first)?;
        w.turn = now;
        if w.mute {
            return None;
        }
        self.sounded.insert(first, (now, w.step));
        Some(w.clone())
    }

    /// What to show, the worst first, and the one on the bar before others as bad.
    pub fn list(&self) -> Vec<&Warning> {
        let mut l: Vec<&Warning> = self.live.iter().collect();
        l.sort_by_key(|w| (w.quiet, std::cmp::Reverse(w.level), w.turn == 0, std::cmp::Reverse(w.from)));
        l
    }

    /// One tap quiets everything on show. What came up in the last moment stays, as nobody can have read it yet.
    pub fn silence(&mut self, now: i64) {
        self.live.iter_mut().filter(|w| now - w.from >= 400).for_each(|w| w.quiet = true);
    }

    pub fn clear(&mut self) {
        self.live.clear();
        self.since.clear();
        self.notes.clear();
    }
}

/* ---------- the panel on the WARN page ---------- */
pub const SOUNDS: [(&str, &str); 3] = [("off", "Off"), ("tones", "Tones"), ("voice", "Tones and voice")];

pub fn class(level: u8) -> &'static str {
    ["", "up", "warn", "bad"][level as usize]
}

pub(super) fn page(f: &Face) -> String {
    let set = Set::read(&f.prefs);
    let (list, now) = (f.watch.list(), f.now);
    let mut out = if !set.is("on") {
        empty("Warnings are off on this device.")
    } else if list.is_empty() {
        empty("No warnings right now.")
    } else {
        format!("<div class=\"now\">{}</div>", list.iter().map(|w| row(&w.text, &format!("{} s", (now - w.from) / 1000), class(w.level))).collect::<String>())
    };
    let old: String = f.watch.log.iter().filter(|l| !list.iter().any(|w| w.from == l.0)).take(12).map(|l| row(&l.1, &crate::when::time(l.0 / 1000, true), "")).collect();
    if !old.is_empty() {
        out += &format!("<div><h2>Earlier</h2>{old}</div>");
    }
    out
}

/// The keys under that list.
pub fn keys() -> String {
    ["Silence", "Sound", "Set up"].map(|n| format!("<button class=\"key\" data-do=\"{}\"><span>{n}</span><small></small></button>", match n { "Silence" => "silence", "Sound" => "sound", _ => "warnings" })).concat()
}

impl Face {
    pub(super) fn warning_keys(&mut self) {
        let sound = Set::read(&self.prefs).get("sound").as_str().unwrap_or("off").to_string();
        let calm = self.watch.list().iter().all(|w| w.quiet);
        for n in self.doc.find(crate::draw::TOP, |d, n| d.name(n) == "button" && d.value(n, "data-do").is_some()) {
            let small = self.doc.kids(n).get(1).copied();
            let (text, Some(small)) = (match self.doc.value(n, "data-do") {
                Some("silence") => {
                    self.doc.flag(n, "disabled", calm);
                    if calm { "Nothing to silence" } else { "" }
                }
                Some("sound") => {
                    self.doc.class(n, "on", sound != "off");
                    SOUNDS.iter().find(|s| s.0 == sound).map_or("Off", |s| s.1)
                }
                Some("warnings") => "Choose warnings",
                _ => continue,
            }, small) else { continue };
            self.doc.write(small, text);
        }
    }

    /// The bar on top of the ship's name, or of the page's name when one MFD fills the window, so nothing on the pages moves or hides.
    pub(super) fn show_warnings(&mut self) {
        let list = self.watch.list();
        let top = list.first().filter(|w| !w.quiet).map(|w| (*w).clone());
        let more: Vec<String> = list.iter().skip(1).filter(|w| !w.quiet).map(|w| esc(&w.text)).collect();
        // Each one gets its own two flashes.
        let now = top.as_ref().map(|w| (w.id.clone(), w.from));
        if self.flash.0 != now {
            let edge = top.as_ref().is_some_and(|w| w.level == DANGER) && Set::read(&self.prefs).is("edge");
            self.flash = (now, edge, Instant::now());
        }
        let html = top.as_ref().map_or(String::new(), |w| {
            let others = if more.is_empty() { String::new() } else { format!("<i>{}</i><em>+{}</em>", more.join(", "), more.len()) };
            format!("<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2.4\" stroke-linejoin=\"round\" stroke-linecap=\"round\"><path d=\"M12 3.5 2.5 20h19zM12 10v4.6M12 17.4v.1\"/></svg><strong>{}</strong>{others}<em class=\"tap\">Tap to silence</em>", esc(&w.text))
        });
        let host = if self.choice.count == -1 { self.mfds.first().and_then(|m| self.doc.above(m.title)) } else { self.doc.above(self.ship) };
        if let Some(h) = host.filter(|&h| self.doc.above(self.bar) != Some(h)) {
            self.doc.move_to(self.bar, h);
        }
        self.doc.flag(self.bar, "hidden", top.is_none());
        if let Some(w) = top {
            self.doc.set(self.bar, "data-level", &w.level.to_string());
            self.doc.swap(self.bar, &html);
        }
        self.flash();
    }

    /// The bar and the edge of the screen, at this moment of their flashes.
    pub(super) fn flash(&mut self) {
        let t = self.flash.2.elapsed().as_secs_f32();
        self.doc.class(self.bar, "calm", t >= 2. || t % 1. >= 0.5);
        let on = self.flash.1 && t < 2.;
        self.doc.flag(self.edge, "hidden", !on);
        if on {
            self.doc.set(self.edge, "style", &format!("opacity:{:.2}", 0.9 * (1. - (t % 1.).powf(1.7))));
        }
    }
}
