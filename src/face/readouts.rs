//! What can go on the player's own pages: readouts and buttons, by the same names as in src/custom.js.
use super::keys::*;
use super::log::{plus, profit, rate, span};
use super::read::*;
use super::{Face, LAMPS, PAGES, lamp, mining, panels, power, ship, warnings};
use crate::draw::esc;
use serde_json::Value;

/// One of the readouts.
pub struct Readout {
    pub group: &'static str,
    pub id: &'static str,
    pub name: &'static str,
    pub w: i32,
    pub h: i32,
    pub kind: &'static str,
    pub low: f64, // the level of a gauge that counts as low
}
const fn r(group: &'static str, id: &'static str, name: &'static str, w: i32, h: i32, kind: &'static str) -> Readout {
    Readout { group, id, name, w, h, kind, low: 0.25 }
}
const fn low(r: Readout, low: f64) -> Readout {
    Readout { low, ..r }
}
const FLIGHT: &str = "Flight";
const FUEL: &str = "Fuel and boost";
const SHIP: &str = "Ship";
const DRIVE: &str = "Quantum drive";
const GUNS: &str = "Weapons";
const YOU: &str = "You";
const TRIP: &str = "Trip and game";

pub static READOUTS: [Readout; 61] = [
    r(FLIGHT, "speed", "Speed", 2, 1, "value"), r(FLIGHT, "heading", "Heading", 1, 1, "value"), r(FLIGHT, "tape", "Heading tape", 4, 1, "html"), r(FLIGHT, "ground", "Above ground", 2, 1, "value"), r(FLIGHT, "altitude", "Altitude", 2, 1, "value"),
    r(FLIGHT, "climb", "Climb", 1, 1, "value"), r(FLIGHT, "force", "G-force", 1, 1, "value"), r(FLIGHT, "peak", "Peak G", 1, 1, "value"), r(FLIGHT, "density", "Air density", 1, 1, "value"), r(FLIGHT, "master", "SCM or NAV", 1, 1, "state"),
    r(FLIGHT, "operator", "Operator mode", 2, 1, "state"), r(FLIGHT, "landed", "Landed", 1, 1, "state"), r(FLIGHT, "gear", "Landing gear", 1, 1, "state"), r(FLIGHT, "vtol", "VTOL", 1, 1, "state"), r(FLIGHT, "wings", "Wings", 1, 1, "state"),
    r(FUEL, "hydrogen", "Hydrogen", 2, 1, "gauge"), r(FUEL, "qfuel", "Quantum fuel", 2, 1, "gauge"), r(FUEL, "boost", "Boost", 2, 1, "gauge"),
    r(SHIP, "ship", "Ship", 2, 1, "text"), r(SHIP, "ring", "Ship and shields from above", 2, 3, "html"), r(SHIP, "scene", "Ship and shields from behind", 4, 3, "mount"), low(r(SHIP, "hull", "Hull", 2, 1, "gauge"), 0.4), r(SHIP, "shields", "Shields", 2, 1, "gauge"),
    r(SHIP, "warn", "Warnings", 4, 2, "html"), r(SHIP, "lamps", "Warning lights", 4, 1, "html"), r(SHIP, "systems", "Power systems", 4, 2, "html"), r(SHIP, "doors", "Doors", 2, 1, "state"), r(SHIP, "lit", "Ship lights", 1, 1, "state"),
    r(DRIVE, "qring", "Drive rings", 2, 2, "html"), r(DRIVE, "drive", "Drive", 2, 1, "state"), r(DRIVE, "dest", "Destination", 2, 1, "text"), r(DRIVE, "eta", "Arrival", 1, 1, "value"), r(DRIVE, "left", "Distance left", 1, 1, "value"),
    low(r(DRIVE, "spool", "Spool", 2, 1, "gauge"), 0.), low(r(DRIVE, "cal", "Calibration", 2, 1, "gauge"), 0.),
    r(GUNS, "group", "Weapon group", 2, 1, "text"), r(GUNS, "ready", "Ready to fire", 1, 1, "value"), r(GUNS, "decoys", "Decoys", 1, 1, "value"), r(GUNS, "noise", "Noise", 1, 1, "value"), r(GUNS, "guns", "Weapon list", 4, 2, "html"),
    r(YOU, "health", "Health", 2, 1, "gauge"), r(YOU, "oxygen", "Oxygen", 2, 1, "gauge"), r(YOU, "food", "Food", 2, 1, "gauge"), r(YOU, "water", "Water", 2, 1, "gauge"), r(YOU, "pulse", "Pulse", 1, 1, "value"),
    r(YOU, "place", "Where you are", 2, 1, "text"), r(YOU, "law", "Law", 2, 1, "text"), r(YOU, "armistice", "Armistice", 1, 1, "state"), r(YOU, "crime", "CrimeStat", 1, 1, "value"), r(YOU, "balance", "Balance", 2, 1, "value"),
    r(YOU, "outside", "Outside", 1, 1, "value"), r(YOU, "air", "Air", 1, 1, "state"), r(YOU, "radiation", "Radiation", 1, 1, "value"), r(YOU, "contract", "Contract", 4, 1, "html"),
    r(TRIP, "gain", "Profit", 2, 1, "value"), r(TRIP, "hourly", "Profit per hour", 2, 1, "value"), r(TRIP, "earned", "Earned", 2, 1, "value"), r(TRIP, "spent", "Spent", 2, 1, "value"), r(TRIP, "played", "Time played", 2, 1, "value"),
    r(TRIP, "far", "Traveled", 2, 1, "value"), r(TRIP, "jumps", "Quantum trips", 2, 1, "value"),
];
/// The rest of the last group, and those that stand alone.
pub static MORE: [Readout; 9] = [
    r(TRIP, "time", "Clock", 1, 1, "value"), r(TRIP, "fps", "Frame rate", 1, 1, "value"), r(TRIP, "ping", "Ping", 1, 1, "value"), r(TRIP, "server", "Server rate", 1, 1, "value"), low(r(TRIP, "vram", "Video memory", 2, 1, "gauge"), 0.), r(TRIP, "graph", "Frame rate graph", 4, 1, "html"),
    r("Bigger panels", "power", "Power columns", 4, 4, "mount"), r("Bigger panels", "map", "Star map", 4, 4, "mount"), r("Layout", "text", "Heading", 2, 1, "words"),
];
pub fn readouts() -> impl Iterator<Item = &'static Readout> {
    READOUTS.iter().chain(&MORE)
}

/// What a readout shows now.
pub enum Shown {
    Nothing,
    Html(String),
    Gauge(f64),
    Text(String, String), // with its unit
    State(String, bool),
}
use Shown::*;

/// "1.2 km" in its two parts.
fn cut(t: String) -> Shown {
    match t.rsplit_once(' ') {
        Some((a, b)) => Text(a.into(), b.into()),
        None => Text(t, String::new()),
    }
}
/// Only the picture out of a standard page.
fn picture(html: &str) -> Shown {
    html.find("<svg").zip(html.find("</svg>")).map_or(Nothing, |(a, b)| Html(html[a..b + 6].into()))
}

pub fn show(f: &Face, id: &str) -> Shown {
    let s = &f.s;
    let v = ship_of(s);
    let i = &v["flight"]["instruments"];
    let (st, q, me, w, trip, pc) = (&v["flight"]["state"], &v["quantum_travel"], &s["actor"]["state"], &s["weapons"], &s["log"]["now"], &s["game"]["debug"]);
    let (vitals, air) = (&s["actor"]["vitals"], &s["actor"]["environment"]);
    let value = |on: &Value, t: String, unit: &str| if on.is_object() { Text(t, unit.into()) } else { Nothing };
    let gauge = |v: Option<f64>| v.map_or(Nothing, Gauge);
    let flag = |v: &Value, yes: &str, no: &str| v.as_bool().map_or(Nothing, |b| State(if b { yes } else { no }.into(), b));
    let count = |v: usize| num(v as f64, 0);
    let moved = |k: &str| st[k].as_u64().map_or(Nothing, |n| State(["Not fitted", "In", "Moving", "Out", "Moving"].get(n as usize).unwrap_or(&"Not fitted").to_string(), n == 3));
    let name = |v: &Value| text(v).unwrap_or("None").to_string();
    match id {
        "speed" if i.is_object() => {
            let (a, b) = fast(&i["speed"]);
            Text(a, b.into())
        }
        "heading" => i["heading"].as_f64().map_or(Nothing, |h| Text(format!("{:03}°", round(h) % 360), String::new())),
        "tape" => i["heading"].as_f64().map_or(Nothing, |h| Html(tape(h))),
        "ground" => i["radar_altitude"].as_f64().filter(|a| *a != 0.).map_or(Nothing, |a| cut(dist(a))),
        "altitude" => i["altitude"].as_f64().map_or(Nothing, |a| cut(dist(a))),
        "climb" => value(i, some(&i["vertical_speed_indicator"], 0), "m/s"),
        "force" => value(&i["g_meter"], some(&i["g_meter"]["current"], 1), "G"),
        "peak" => value(&i["g_meter"], some(&i["g_meter"]["max"], 1), "G"),
        "density" => value(i, some(&i["atmospheric_density"], 2), "kg/m³"),
        "master" => v["master_mode"]["mode"].as_u64().filter(|m| *m > 0).map_or(Nothing, |m| State(["", "NAV", "SCM", "Stealth"].get(m as usize).unwrap_or(&"--").to_string(), true)),
        "operator" if me.is_object() => {
            let m = me["operator_mode"].as_u64().unwrap_or(0);
            State(MODES.get(m as usize).filter(|t| !t.is_empty()).unwrap_or(&"--").to_string(), m > 1)
        }
        "landed" => flag(&st["is_landed"], "Yes", "No"),
        "gear" | "vtol" => moved(id),
        "wings" => moved("transformation"),
        "hydrogen" => gauge(i["hydrogen_fuel"].as_f64()),
        "qfuel" => gauge(i["quantum_fuel"].as_f64()),
        "boost" => gauge(i["boost"]["reserves"].as_f64()),
        "ship" if v.is_object() => Text(text(&v["name"]).or(text(&v["class_name"])).unwrap_or("").into(), String::new()),
        "ring" if v.is_object() => Html(ship::above(v, f.lines.get(v["class_name"].as_str().unwrap_or("")).and_then(|l| l.as_ref()))),
        "hull" => gauge(v["health"].as_f64()),
        "shields" if !list(&v["shields"]["faces"]).is_empty() => gauge(v["shields"]["level"].as_f64()),
        "warn" => {
            let (on, all) = (warnings::Set::read(&f.prefs).is("on"), f.watch.list());
            let lines: String = all.iter().map(|w| format!("<div class=\"row {}\"><span>{}</span></div>", warnings::class(w.level), esc(&w.text))).collect();
            Html(format!("<div class=\"lines now\">{}</div>", if on && !all.is_empty() { lines } else { empty(if on { "No warnings right now." } else { "Warnings are off on this device." }) }))
        }
        "lamps" => Html(format!("<div class=\"lights\">{}</div>", LAMPS.iter().map(|l| lamp(l)).collect::<String>())),
        "systems" if v["power"].is_object() => {
            let all = [("powerplants", "Power plant"), ("shield_generators", "Shields"), ("weapons", "Weapons"), ("engines", "Thrusters"), ("coolers", "Coolers"), ("sensors", "Radar"), ("life_support", "Life support"), ("gravity_generators", "Gravity")];
            let cell = |(k, n): (&str, &str)| {
                let on = v["power"][k] == true;
                format!("<div class=\"{}\"><span>{n}</span><b>{}</b></div>", if on { "on" } else { "" }, if on { "On" } else { "Off" })
            };
            Html(format!("<div class=\"cells\">{}</div>", all.map(cell).concat()))
        }
        "doors" => {
            let d = &v["doors"];
            let word = |v: &Value, l: [&'static str; 3]| l[(v.as_u64().unwrap_or(0) as usize).min(2)];
            match d["open_state"].as_u64().filter(|o| *o > 0) {
                Some(o) => State(word(&d["open_state"], ["", "Open", "Closed"]).to_string() + word(&d["lock_state"], ["", ", unlocked", ", locked"]), o == 1),
                None => Nothing,
            }
        }
        "lit" => flag(&v["lights_enabled"], "On", "Off"),
        "qring" if v.is_object() => picture(&(panels::quantum().read.unwrap())(f)),
        "drive" if q.is_object() => {
            let n = q["state"].as_u64().unwrap_or(0);
            State(panels::QUANTUM.get(n as usize).unwrap_or(&"--").to_string(), n > 2)
        }
        "dest" if q.is_object() => Text(text(&q["destination"]["display_name"]).unwrap_or("None set").into(), String::new()),
        "eta" if q["eta_seconds"].is_number() => Text(clock(&q["eta_seconds"]), String::new()),
        "left" => q["remaining_distance_m"].as_f64().map_or(Nothing, |m| cut(dist(m))),
        "spool" => gauge(q["spool_ratio"].as_f64()),
        "cal" => gauge(q["calibration_ratio"].as_f64()),
        "group" => value(w, name(&w["preset_name"]), ""),
        "ready" => {
            let all = list(&w["weapons"]);
            value(w, count(all.iter().filter(|g| g["ready_to_fire"] == true).count()), &format!("of {}", all.len()))
        }
        "decoys" => value(w, count(panels::rounds(s, 1) as usize), ""),
        "noise" => value(w, count(panels::rounds(s, 2) as usize), ""),
        "guns" if w.is_object() => {
            let line = |g: &Value| {
                let ready = g["ready_to_fire"] == true;
                row(g["name"].as_str().unwrap_or(""), if ready { "Ready" } else if g["is_powered"] == true { "Not ready" } else { "Off" }, if ready { "up" } else { "" })
            };
            Html(format!("<div class=\"lines\">{}</div>", list(&w["weapons"]).iter().map(line).collect::<String>()))
        }
        "health" | "oxygen" => gauge(ratio(&vitals[id])),
        "food" => gauge(ratio(&vitals["hunger"])),
        "water" => gauge(ratio(&vitals["thirst"])),
        "pulse" => value(vitals, some(&vitals["heart_rate"], 0), "bpm"),
        "place" => list(&me["location"]["hierarchy"]).last().and_then(|p| text(&p["display_name"])).map_or(Nothing, |p| Text(p.into(), String::new())),
        "law" => value(me, name(&me["location"]["jurisdiction"]["display_name"]), ""),
        "armistice" if me["location"].is_object() => {
            let on = me["location"]["armistice_zone"] == true;
            State(if on { "Yes" } else { "No" }.into(), on)
        }
        "crime" => value(me, num(me["crime_stat"].as_f64().unwrap_or(0.), 0), ""),
        "balance" => value(me, some(&me["uec_balance"], 0), "aUEC"),
        "outside" => value(air, some(&air["external_temperature"], 0), "°C"),
        "air" if air.is_object() => {
            let on = air["breathable_atmosphere"] == true;
            State(if on { "Breathable" } else { "Not safe" }.into(), on)
        }
        "radiation" => value(air, some(&air["ambient_radiation_rate"], 2), ""),
        "contract" => {
            let c = &me["tracked_contract"]["details"];
            let t = |v: &Value| esc(v.as_str().unwrap_or(""));
            if c.is_object() { Html(format!("<div class=\"job\"><b>{}, {} of {} done</b><span>{}</span></div>", t(&c["title"]), c["objectives_completed"], c["objectives_total"], t(&c["current_objective"]["text"]))) } else { Nothing }
        }
        "gain" => value(trip, if trip.is_object() { plus(profit(trip)) } else { String::new() }, "aUEC"),
        "hourly" if trip.is_object() => rate(trip).map_or(Nothing, |r| Text(r, "aUEC".into())),
        "earned" | "spent" => value(trip, some(&trip[id], 0), "aUEC"),
        "played" => value(trip, span(trip["seconds"].as_f64().unwrap_or(0.)), ""),
        "far" if trip.is_object() => cut(dist(trip["far"].as_f64().unwrap_or(0.))),
        "jumps" => value(trip, some(&trip["jumps"], 0), ""),
        "time" => Text(crate::when::time(f.now / 1000, false), String::new()),
        "fps" => value(pc, some(&pc["fps"], 0), "fps"),
        "ping" => value(&pc["network"], some(&pc["network"]["ping_ms"], 0), "ms"),
        "server" => value(&pc["server"], some(&pc["server"]["fps"], 0), "fps"),
        "vram" => gauge(pc["vram"]["budget_mb"].as_f64().filter(|b| *b > 0.).map(|b| pc["vram"]["used_mb"].as_f64().unwrap_or(0.) / b)),
        "graph" if pc.is_object() => picture(&panels::rate(f)),
        _ => Nothing,
    }
}

/// What a tile holds.
pub fn face(f: &Face, id: &str, title: &str) -> (String, &'static str) {
    let what = readouts().find(|r| r.id == id);
    let (kind, low) = what.map_or(("value", 0.25), |r| (r.kind, r.low));
    let long = title.chars().count();
    if kind == "words" {
        return (format!("<h2 style=\"--n:{}\">{}</h2>", long.max(4), esc(title)), kind);
    }
    let head = format!("<span style=\"--l:{}\">{}</span>", long.max(6), esc(title)); // the lengths set the letter sizes, see .readout in the styles
    let shown = show(f, id);
    if kind == "gauge" {
        let v = if let Gauge(v) = shown { Some(v) } else { None };
        return (format!("<div class=\"bar{}\">{head}<u><b style=\"width:{:.2}%\"></b></u><span>{}</span></div>", if v.is_some_and(|v| v < low) { " low" } else { "" }, v.unwrap_or(0.).clamp(0., 1.) * 100., pct(v)), kind);
    }
    let (text, unit, lit) = match shown {
        Html(h) => return (h, kind),
        Text(t, u) => (t, u, false),
        State(t, lit) => (t, String::new(), lit),
        _ => ("--".into(), String::new(), false),
    };
    let long = text.chars().count() as f64 + if unit.is_empty() { 0. } else { unit.chars().count() as f64 * 0.5 + 0.5 };
    let long = if kind == "text" { long.min(22.) } else { long }.max(4.);
    let unit = if unit.is_empty() { unit } else { format!("<small>{}</small>", esc(&unit)) };
    (format!("{head}<b class=\"{}\" style=\"--n:{long}\">{}{unit}</b>", if lit { "lit" } else { "" }, esc(&text)), kind)
}

/// What the list to pick from says about it.
pub fn preview(f: &Face, r: &Readout) -> String {
    if r.kind == "words" {
        return "Your own text".into();
    }
    if matches!(r.kind, "html" | "mount") {
        return format!("{} by {}", r.w, r.h);
    }
    match show(f, r.id) {
        Gauge(v) => pct(Some(v)),
        Text(t, u) => format!("{t} {u}").trim_end().into(),
        State(t, _) => t,
        _ => "--".into(),
    }
}

/* ---------- buttons ---------- */
/// The ones on the standard pages get a name that also makes sense away from its page.
const NAMES: [(&str, &str); 13] = [
    ("v_power_set_weapons_on", "Weapon power"), ("v_power_set_thrusters_on", "Thruster power"), ("v_power_set_shields_on", "Shield power"), ("v_set_flight_mode", "Flight mode"), ("v_set_guns_mode", "Guns mode"), ("v_set_scan_mode", "Scanning mode"), ("v_set_quantum_mode", "Quantum mode"),
    ("v_set_mining_mode", "Mining mode"), ("v_set_salvage_mode", "Salvage mode"), ("v_set_refuel_mode", "Refueling mode"), ("v_starmap", "Game star map"), ("v_toggle_qdrive_engagement", "Engage / stop jump"), ("v_atc_request", "Request landing"),
];
/// What the hub does itself.
const HUB: [(&str, &str); 2] = [("silence_warnings", "Silence warnings"), ("show_location", "Show my location")];

/// Every button there is a name for, in groups, each once.
pub fn buttons() -> Vec<(String, Vec<Def>)> {
    let panels = |p: &str| panels::on_page(p).into_iter().flatten().flat_map(|p| p.keys).collect::<Vec<Def>>();
    let mut met: Vec<String> = vec![];
    let mut out = vec![];
    for page in ["FLT", "PWR", "WPN", "CHAR", "MINE", "WARN", "LOG"] {
        let mut keys = panels(page);
        match page {
            "PWR" => {
                keys.extend(power::main_keys());
                keys.extend(["v_lock_all_doors", "v_unlock_all_doors"].map(|n| go(pretty(n), n)));
            }
            "CHAR" => keys.extend(mining::keys(2)),
            "MINE" => [0, 1, 3].into_iter().for_each(|n| keys.extend(mining::keys(n))),
            "LOG" => keys.extend([go("mobiGlas", "mobiglas"), go("Star map", "v_starmap")]),
            _ => {}
        }
        keys.retain(|k| !met.iter().any(|m| *m == k.on) && { met.push(k.on.to_string()); true });
        for k in &mut keys {
            if let Some(n) = NAMES.iter().find(|n| n.0 == k.on) {
                k.label = n.1.into();
            }
            if k.on == "v_invoke_ping" {
                k.hold = Some("Tap or hold");
            }
        }
        if !keys.is_empty() {
            out.push((PAGES.iter().find(|p| p.0 == page).unwrap().1.to_string(), keys));
        }
    }
    let mut pips: Vec<Def> = [("weapons", "Weapons"), ("engines", "Thrusters"), ("shields", "Shields")].iter().flat_map(|(s, n)| [("up", "+"), ("down", "−"), ("max", "max"), ("min", "min")].map(|(h, t)| go(format!("{n} {t}"), format!("power_{s}_{h}")))).collect();
    pips.push(go("Reset power", "power_reset"));
    out.insert(2, ("Power priority".into(), pips));
    out.push(("Warnings and star map".into(), HUB.map(|(n, l)| go(l, n)).into()));
    out
}
