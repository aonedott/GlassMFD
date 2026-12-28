//! The Ship overview: the ship from behind and a little above, inside its ring of shields.
use super::keys::*;
use super::read::*;
use super::{ALERTS, Face, LAMPS, shared};
use crate::draw::Doc;
use serde_json::Value;
use std::collections::HashMap;

/// The Ship overview's own elements, with what was last written in each.
pub struct Over {
    pub over: usize,
    pub parts: HashMap<&'static str, usize>,
    pub was: HashMap<usize, String>,
    pub ring: String,
}

/* ---------- ship overview ---------- */
const TILT: f64 = 29. * std::f64::consts::PI / 180.;
const AWAY: f64 = 560.;
const RING: f64 = 126.;
const RING_PIECES: [f64; 5] = [0., 52., 26., 0., 13.]; // for each face, by how many faces there are

fn seen(x: f64, y: f64, z: f64) -> String {
    let s = AWAY / (AWAY + y * TILT.cos() - z * TILT.sin());
    format!("{:.1} {:.1}", x * s, -(y * TILT.sin() + z * TILT.cos()) * s)
}

fn drawing(ship: Option<&Vec<Value>>) -> String {
    let Some(ship) = ship.filter(|s| s.get(4).is_some_and(Value::is_string)) else {
        let points = [(0., 80.), (55., -60.), (0., -35.), (-55., -60.)].map(|(x, y)| seen(x, y, 0.));
        return format!("<path class=\"body\" d=\"M{}z\"/>", points.join("L"));
    };
    let half: String = ["body", "tone", "tone", "line", "rib", "edge"].iter().zip(&ship[4..]).map(|(c, d)| format!("<path class=\"{c}\" d=\"{}\"/>", d.as_str().unwrap_or(""))).collect();
    let mirror = if ship[3].as_i64() == Some(1) { format!("<g transform=\"scale(-.5 .5)\">{half}</g>") } else { String::new() };
    format!("<g transform=\"scale(.5)\">{half}</g>{mirror}")
}

/// Where each shield face sits, in degrees from the nose to starboard. The game sends front, back, left, right.
fn sides(n: usize) -> &'static [(&'static str, f64)] {
    match n {
        4 => &[("Front", 0.), ("Rear", 180.), ("Left", 270.), ("Right", 90.)],
        2 => &[("Front", 0.), ("Rear", 180.)],
        1 => &[("All round", 0.)],
        _ => &[],
    }
}
fn weak(v: f64) -> &'static str {
    if v < 0.25 { "bad" } else if v < 0.5 { "low" } else { "" }
}

fn ring(faces: &[f64]) -> (String, String) {
    let sides = sides(faces.len());
    let (n, wide) = (RING_PIECES[sides.len()] as usize, match sides.len() { 4 => 78., 2 => 170., _ => 360. });
    let p = |deg: f64, z: f64| {
        let t = deg.to_radians();
        seen(RING * t.sin(), RING * t.cos(), z)
    };
    let (mut far, mut near) = (String::new(), String::new());
    for ((_, turn), v) in sides.iter().zip(faces) {
        let v = v.clamp(0., 1.);
        let lit = if v > 0.01 { round(v * n as f64).max(1) as usize } else { 0 };
        let mut order: Vec<usize> = (0..n).collect();
        let off = |i: usize| (i as f64 - (n - 1) as f64 / 2.).abs();
        order.sort_by(|&a, &b| off(a).total_cmp(&off(b)));
        for i in 0..n {
            let a = turn - wide / 2. + i as f64 * wide / n as f64;
            let b = a + wide / n as f64 * 0.86;
            let m = (a + b) / 2.;
            let class = if !order[..lit].contains(&i) { "off" } else if weak(v).is_empty() { "lit" } else { weak(v) };
            let to = if m.to_radians().cos() > 0. { &mut far } else { &mut near };
            *to += &format!("<path class=\"{class}\" d=\"M{}L{}L{}L{}L{}L{}z\"/>", p(a, 13.), p(m, 13.), p(b, 13.), p(b, -13.), p(m, -13.), p(a, -13.));
        }
    }
    (far, near)
}

fn meter(name: &str, value: Option<String>, v: Option<f64>, kind: &str, unit: &str) -> String {
    let Some(value) = value else { return String::new() };
    let unit = if unit.is_empty() { String::new() } else { format!(" <small>{unit}</small>") };
    let bar = v.map_or(String::new(), |v| format!("<u><i style=\"width:{}%\"></i></u>", part(v)));
    format!("<div class=\"meter {kind}\"><span>{name}</span><b>{value}{unit}</b>{bar}</div>")
}

/// What the ship says about each of its systems: name, class and word.
pub fn systems(v: &Value) -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    LAMPS.iter().zip(ALERTS).map(|(l, name)| {
        let x = v["annunciators"][l].as_i64().unwrap_or(0);
        let word = ["--", "Normal", "Off", "Caution", "Caution", "Critical", "Critical"].get(x as usize).unwrap_or(&"--");
        (name, match x { 1 => "up", 5.. => "bad", 3 | 4 => "warn", _ => "" }, *word)
    })
}

pub fn overview_keys() -> Vec<Def> {
    vec![
        sw("Shields", |s| on(&ship_of(s)["power"]["shield_generators"]), "v_power_set_shields_on", "v_power_set_shields_off"),
        scm(),
        nav(),
        gear(),
        lights(),
        go("Flight ready", "v_flightready"),
        go("Open doors", "v_open_all_doors"),
        go("Close doors", "v_close_all_doors"),
        seat_key("Flight mode", "v_set_flight_mode", 2),
        seat_key("Guns mode", "v_set_guns_mode", 3),
        seat_key("Quantum mode", "v_set_quantum_mode", 8),
        seat_key("Scan mode", "v_set_scan_mode", 6),
    ]
}

impl Over {
    pub fn new(d: &mut Doc, page: usize) -> Over {
        let html = "<div class=\"over\"><div class=\"states\"></div><div class=\"left\"></div><div class=\"mid\"><b class=\"course\"></b><div></div><span class=\"doing\"></span><svg class=\"scene\" viewBox=\"-138 -76 276 170\"><g></g><g></g><g></g></svg></div><div class=\"right\"></div><div class=\"systems\"></div><div class=\"keys\"></div></div>";
        let over = d.add_to(page, html)[0];
        let mut parts: HashMap<&str, usize> = ["states", "left", "course", "doing", "scene", "right", "systems", "keys", "mid"].iter().map(|&c| (c, d.by_class(over, c).unwrap())).collect();
        parts.insert("tape", d.kids(parts["mid"])[1]);
        let g = d.kids(parts["scene"]);
        (parts.insert("far", g[0]), parts.insert("ship", g[1]), parts.insert("near", g[2]));
        Over { over, parts, was: HashMap::new(), ring: String::new() }
    }
}

impl Face {
    pub(super) fn overview(&mut self, i: usize) {
        let s = &self.s;
        let v = ship_of(s);
        let o = self.mfds[i].over.as_mut().unwrap();
        let d = &mut self.doc;
        d.flag(o.over, "hidden", !v.is_object());
        if !v.is_object() {
            return;
        }
        let (parts, was) = (&o.parts, &mut o.was);
        let mut put = |at: &str, html: String| {
            let n = parts[at];
            if was.get(&n) != Some(&html) {
                d.swap(n, &html);
                was.insert(n, html);
            }
        };
        let f = |v: &Value| v.as_f64();
        let (inst, doors, shield, w, st) = (&v["flight"]["instruments"], &v["doors"], &v["shields"], &s["weapons"], &v["flight"]["state"]);
        let faces: Vec<f64> = shield["faces"].as_array().map_or(vec![], |a| a.iter().map(|v| v.as_f64().unwrap_or(0.)).collect());
        let sides = sides(faces.len());
        let chip = |name: &str, is: Option<Is>| is.map_or(String::new(), |is| format!("<span class=\"{}\">{name}</span>", match is { Is::Moving => "busy", Is::On => "on", Is::Off => "" }));
        let same = |v: &Value, n: i64| v.as_i64().filter(|&v| v != 0).map(|v| if v == n { Is::On } else { Is::Off });
        put("states", chip("Landed", on(&st["is_landed"])) + &chip("Gear", moving(s, "gear")) + &chip("VTOL", moving(s, "vtol")) + &chip("Wings out", moving(s, "transformation")) + &chip("Doors open", same(&doors["open_state"], 1)) + &chip("Locked", same(&doors["lock_state"], 2)) + &chip("Lights", on(&v["lights_enabled"])));

        let level = f(&shield["level"]);
        let mut left = if sides.is_empty() { meter("Shields", Some("None".into()), None, "", "") } else { meter("Shields", Some(pct(level)), level, &format!("main {}", weak(level.unwrap_or(0.))), "") };
        let order: &[usize] = match faces.len() { 4 => &[0, 3, 1, 2], 2 => &[0, 1], _ => &[] };
        for &n in order {
            left += &meter(sides[n].0, Some(pct(Some(faces[n]))), Some(faces[n]), weak(faces[n]), "");
        }
        let hull = f(&v["health"]);
        left += &meter("Hull", hull.map(|h| pct(Some(h))), hull, if hull.is_some_and(|h| h < 0.4) { "bad" } else { "" }, "");
        let power = &v["power"];
        if power.is_object() && !sides.is_empty() {
            left += &format!("<div class=\"states\">{}{}</div>", chip("Generator", on(&power["shield_generators"])), chip("Emitter", on(&power["shield_emitters"])));
        }
        if let Some(guns) = w["weapons"].as_array() {
            left += &meter("Guns ready", Some(format!("{} of {}", guns.iter().filter(|g| g["ready_to_fire"] == true).count(), guns.len())), None, "", "");
        }
        for (name, kind) in [("Decoys", 1), ("Noise", 2)] {
            let count = w["countermeasures"].as_array().map(|c| c.iter().filter(|c| c["type"] == kind).filter_map(|c| c["amount"].as_i64()).sum::<i64>());
            left += &meter(name, count.map(|c| c.to_string()), None, "", "");
        }
        put("left", left);

        let (speed, unit) = match f(&inst["speed"]) { Some(v) if v >= 1e5 => (num(v / 1000., 0), "km/s"), Some(v) => (num(v, 0), "m/s"), None => ("--".into(), "m/s") };
        let fuel = |v: Option<f64>| if v.is_some_and(|v| v < 0.25) { "bad" } else { "" };
        let climb = f(&inst["vertical_speed_indicator"]).map(|c| (if round(c) == 0 { "" } else if c > 0. { "▲ " } else { "▼ " }).to_string() + &num(c.abs(), 0));
        let (hydrogen, quantum, boost) = (f(&inst["hydrogen_fuel"]), f(&inst["quantum_fuel"]), &inst["boost"]);
        let reserves = f(&boost["reserves"]);
        put("right", meter("Speed", Some(speed), None, "main", unit) + &meter("Climb", climb, None, "", "m/s") + &meter("Ground", f(&inst["radar_altitude"]).filter(|a| *a != 0.).map(dist), None, "", "")
            + &meter("G-force", inst["g_meter"].is_object().then(|| f(&inst["g_meter"]["current"]).map_or("--".into(), |g| num(g, 1))), None, "", "") + &meter("Hydrogen", hydrogen.map(|h| pct(Some(h))), hydrogen, fuel(hydrogen), "")
            + &meter("Quantum", quantum.map(|h| pct(Some(h))), quantum, fuel(quantum), "") + &meter("Boost", boost.is_object().then(|| pct(reserves)), reserves, fuel(reserves), ""));

        put("systems", systems(v).map(|(name, kind, word)| format!("<div class=\"{kind}\"><span>{name}</span><b>{word}</b></div>")).collect());

        let h = f(&inst["heading"]);
        put("course", h.map_or(String::new(), |h| format!("{:03}", round(h) % 360)));
        put("tape", h.map_or(String::new(), tape));
        let mode = v["master_mode"]["mode"].as_u64().and_then(|m| ["", "NAV", "SCM", "Stealth"].get(m as usize)).copied().unwrap_or("");
        let doing = MODES.get(s["actor"]["state"]["operator_mode"].as_u64().filter(|m| *m > 0).unwrap_or(1) as usize).copied().unwrap_or("");
        put("doing", [mode, doing].into_iter().filter(|x| !x.is_empty() && *x != "None").collect::<Vec<_>>().join(" "));
        // Making the ring takes longest, and it only changes when another piece of it is lit.
        let lit: Vec<(i64, &str)> = faces.iter().map(|&v| (round(v.clamp(0., 1.) * RING_PIECES[sides.len().min(4)]), if v > 0.01 { weak(v) } else { "none" })).collect();
        let lit = format!("{lit:?}");
        if o.ring != lit {
            let (far, near) = ring(&faces);
            put("far", far);
            put("near", near);
            o.ring = lit;
        }
        put("ship", drawing(self.lines[v["class_name"].as_str().unwrap_or("")].as_ref()));
        d.flag(parts["course"], "hidden", h.is_none());
    }
}

/// The ship from above in the middle of its shields, for the player's own pages.
pub fn above(v: &Value, ship: Option<&Vec<Value>>) -> String {
    let faces = list(&v["shields"]["faces"]);
    let n = faces.len();
    // Face order from the API: front, back, left, right.
    let (spans, spots): (&[(f64, f64)], [(i32, i32); 4]) = match n {
        4 => (&[(-41., 41.), (139., 221.), (229., 311.), (49., 131.)], [(150, -1), (150, 273), (-2, 136), (302, 136)]),
        2 => (&[(-86., 86.), (94., 266.)], [(150, -1), (150, 273), (0, 0), (0, 0)]),
        1 => (&[(0., 359.9)], [(150, -1); 4]),
        _ => (&[], [(0, 0); 4]),
    };
    let mut g = String::new();
    for (i, &(a, b)) in spans.iter().enumerate() {
        let v = faces[i].as_f64().unwrap_or(0.).clamp(0., 1.);
        let color = if v < 0.25 { "--danger" } else if v < 0.5 { "--caution" } else { "--accent" };
        let piece = |a: f64, b: f64, c: &str| format!("<path class=\"arc\" d=\"{}\" stroke=\"var({c})\" stroke-width=\"16\" fill=\"none\"/>", arc(116., a, b));
        let (mid, half) = ((a + b) / 2., (b - a) / 2. * v);
        g += &piece(a, b, "--key");
        if v > 0.01 {
            g += &piece(mid - half, mid + half, color);
        }
        g += &format!("<text x=\"{}\" y=\"{}\" font-size=\"18\">{}</text>", spots[i].0, spots[i].1, pct(Some(v)));
    }
    let middle = match ship {
        Some(ship) => format!("<g class=\"hull\" transform=\"translate(150 130) scale(.94)\"><path d=\"{}\"/><path class=\"in\" d=\"{}\"/></g>", ship[1].as_str().unwrap_or(""), ship[2].as_str().unwrap_or("")),
        None => format!(
            "<text x=\"150\" y=\"134\" font-size=\"42\" font-weight=\"600\" style=\"fill:var(--accent)\">{}</text><text class=\"soft\" x=\"150\" y=\"156\" font-size=\"15\">{}</text>",
            if n > 0 { pct(v["shields"]["level"].as_f64()) } else { "--".into() }, if n > 0 { "shields" } else { "no shields" }
        ),
    };
    format!("<svg class=\"dial\" viewBox=\"-36 -18 372 296\">{g}{middle}</svg>")
}

pub fn outline(name: &str) -> Option<Vec<Value>> {
    closest("/ships.js", name)
}
/// The line in a list for a class name such as ANVL_Hornet_F7C_Mk2. A version without its own line gets the closest one of the same ship.
pub fn closest(file: &str, name: &str) -> Option<Vec<Value>> {
    let name = name.to_lowercase();
    let parts: Vec<&str> = name.split('_').filter(|p| *p != "gs").collect();
    let lines: Vec<(&str, &str)> = shared(file).lines().filter_map(|l| l.strip_prefix("['")?.split_once('\'').map(|(ids, _)| (ids, l))).collect();
    let mut found = None;
    for n in (2..=parts.len()).rev() {
        let id = parts[..n].join("_");
        let more = id.clone() + "_";
        let exact = lines.iter().find(|l| l.0.split(' ').any(|i| i == id));
        if let Some(l) = exact.or_else(|| lines.iter().find(|l| l.0.split(' ').any(|i| i.starts_with(&more)))) {
            found = Some(l.1);
            break;
        }
    }
    let line = found?.trim_end().trim_end_matches([',', ';']);
    serde_json::from_str(&line.replace('\'', "\"")).ok()
}
