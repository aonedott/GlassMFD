//! What the panel shows when it is drawn here instead of in an Edge window: the frame with its lamps and page keys, and the pages.
//! It writes the same elements as src/index.html, so the names and the order of things here are the same as there.
use crate::draw::css::Tree;
use crate::draw::{Area, Canvas, Doc, TOP};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

/// A file that the web pages use too. The programs hold it once, for both.
fn shared(name: &str) -> &'static str {
    #[cfg(windows)]
    return std::str::from_utf8(crate::web::built_in(name).unwrap_or(crate::web::PAGE)).unwrap_or("");
    #[cfg(not(windows))]
    if name == "/ships.js" { include_str!("ships.js") } else { include_str!("index.html") }
}

const PAGES: [(&str, &str); 11] = [
    ("SHIP", "Ship overview"), ("FLT", "Flight"), ("PWR", "Power"), ("WPN", "Weapons"), ("CHAR", "Crew"), ("MAP", "Star map"), ("MINE", "Mining"), ("WARN", "Warnings"), ("LOG", "Trip log"), ("PERF", "Performance"), ("ALL", "All actions"),
];
const LAMPS: [&str; 10] = ["pwr", "wpn", "thr", "shld", "cool", "qdrv", "radr", "prox", "hit", "misl"];
const ALERTS: [&str; 10] = ["Power", "Weapons", "Thrusters", "Shields", "Cooling", "Quantum", "Radar", "Proximity", "Hits", "Missiles"];
/// Styles by ship: where the warning lamps sit, and the parts of class names that have these screens.
const STYLES: [(&str, &str, &str); 28] = [
    ("hornet", "top", "anvl_ tmbl_"), ("lightning", "top", "lightning"), ("paladin", "top", "asgard paladin"), ("gladius", "top", "aegs_"), ("sabre", "top", "aegs_sabre"), ("avenger", "below", "avenger"), ("mole", "top", "argo_ grin_"),
    ("mustang", "top", "cnou_"), ("ares", "side", "crus_starfighter"), ("spirit", "top", "crus_"), ("cutlass", "top", "drak_ glsn_ grey_"), ("caterpillar", "top", "caterpillar"), ("buccaneer", "top", "buccaneer"), ("talon", "top", "espr_ vncl_"),
    ("wolf", "top", "krig_"), ("guardian", "below", "mrai_ misc_fury"), ("guardianmx", "top", "guardian_mx"), ("starlancer", "top", "misc_"), ("m80", "side", "orig_"), ("m60", "top", "orig_m60"), ("aurora", "side", "aurora"),
    ("constellation", "top", "constellation"), ("zeus", "side", "rsi_"), ("perseus", "side", "perseus polaris"), ("defender", "top", "banu_"), ("santokyai", "top", "xnaa_"), ("khartual", "top", "xian_"), ("railen", "top", "gama_"),
];
const OLD: [(&str, &str); 9] = [("aegis", "gladius"), ("argo", "mole"), ("crusader", "spirit"), ("drake", "cutlass"), ("esperia", "talon"), ("misc", "starlancer"), ("origin", "m80"), ("rsi", "zeus"), ("xian", "railen")];
const THEMES: [(&str, &str); 7] = [("Amber", "#f0a63c"), ("Green", "#8fd694"), ("Blue", "#7fb8ff"), ("Teal", "#5fd3c4"), ("Violet", "#c3a6ff"), ("White", "#e8ece6"), ("Orange", "#ff8a5b")];
const MAKER: [(&str, &str); 8] = [("DRAK", "Amber"), ("ANVL", "Green"), ("RSI", "Blue"), ("AEGS", "Teal"), ("ORIG", "White"), ("CRUS", "Violet"), ("MISC", "Orange"), ("ARGO", "Amber")];
const MODES: [&str; 12] = ["Not seated", "None", "Flight", "Guns", "Turret", "Missiles", "Scanning", "Mining", "Quantum", "Refueling", "", "Salvage"];

/// What the panel asks the hub to do after a touch.
#[derive(Debug, PartialEq)]
pub enum Ask {
    Action(String, i64),
    Settings,
    Page(usize, String),
}

/// What the player chose for this display.
#[derive(Clone, PartialEq, Debug)]
pub struct Choice {
    pub skin: String,
    pub theme: String,
    pub count: i32, // -1 is one MFD that fills the window, 0 lets the size decide
    pub pages: Vec<String>,
}

impl Default for Choice {
    fn default() -> Choice {
        Choice { skin: "hornet".into(), theme: String::new(), count: 0, pages: ["FLT", "SHIP", "PWR"].map(Into::into).into() }
    }
}

pub struct Face {
    pub doc: Doc,
    s: Value,
    actions: HashSet<String>,
    actions_version: i64,
    choice: Choice,
    last_style: String,
    look: String,
    mfds: Vec<Mfd>,
    before: Option<(usize, bool, bool)>,
    ship: usize,
    place: usize,
    deck: usize,
    gate: (usize, usize, usize), // the message over everything while there is no game
    note: usize,
    noted: Option<Instant>,
    lamps: Vec<(usize, usize)>,
    fingers: HashMap<u32, Finger>,
    lines: HashMap<String, Option<Vec<Value>>>, // ships found before, by class name
}

struct Mfd {
    view: usize,
    page: usize,
    tabs: usize,
    title: usize,
    id: String,
    keys: Vec<Key>,
    over: Option<Over>,
    fitted: String,
    checked: Instant,
    zoom: f32,
}

struct Finger {
    on: Option<usize>, // the control under it
    view: Option<usize>,
    start: (f32, f32),
    last: (f32, f32),
    scrolling: bool,
    when: Instant,
    fired: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Is {
    Off,
    On,
    Moving,
}

struct Def {
    label: &'static str,
    state: Option<fn(&Value) -> Option<Is>>,
    on: &'static str,
    off: Option<&'static str>,
    words: [&'static str; 3],
}

struct Key {
    at: usize,
    small: usize,
    def: Def,
}

/// The Ship overview's own elements, with what was last written in each.
struct Over {
    over: usize,
    parts: HashMap<&'static str, usize>,
    was: HashMap<usize, String>,
    ring: String,
}

/* ---------- reading what the game sent ---------- */
fn ship_of(s: &Value) -> &Value {
    &s["vehicle"]["state"]
}
fn on(b: &Value) -> Option<Is> {
    b.as_bool().map(|b| if b { Is::On } else { Is::Off })
}
fn moving(s: &Value, what: &str) -> Option<Is> {
    match ship_of(s)["flight"]["state"][what].as_i64()? {
        0 => None,
        3 => Some(Is::On),
        1 => Some(Is::Off),
        _ => Some(Is::Moving),
    }
}
fn mode(s: &Value, n: i64) -> Option<Is> {
    ship_of(s)["master_mode"]["mode"].as_i64().map(|m| if m == n { Is::On } else { Is::Off })
}
fn seat(s: &Value, n: i64) -> Option<Is> {
    s["actor"]["state"]["operator_mode"].as_i64().map(|m| if m == n { Is::On } else { Is::Off })
}

/* ---------- formatting ---------- */
fn num(v: f64, d: usize) -> String {
    let s = format!("{v:.d$}");
    let (whole, rest) = s.split_once('.').map_or((&*s, None), |(a, b)| (a, Some(b)));
    let (sign, digits) = whole.strip_prefix('-').map_or(("", whole), |d| ("-", d));
    let mut out = String::from(sign);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    rest.map_or(out.clone(), |r| out + "." + r)
}
fn round(v: f64) -> i64 {
    (v + 0.5).floor() as i64
}
fn pct(v: Option<f64>) -> String {
    v.map_or("--".into(), |v| format!("{}%", round(v * 100.)))
}
fn dist(m: f64) -> String {
    if m >= 1e9 {
        num(m / 1e9, 1) + " Gm"
    } else if m >= 1e6 {
        num(m / 1e6, 1) + " Mm"
    } else if m >= 1e4 {
        num(m / 1e3, 1) + " km"
    } else {
        num(m, 0) + " m"
    }
}
fn part(v: f64) -> f64 {
    (v.clamp(0., 1.) * 1e4).round() / 100.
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

fn tape(h: f64) -> String {
    let mut t = String::new();
    let mut d = ((h - 40.) / 10.).ceil() as i64 * 10;
    while d as f64 <= h + 40. {
        let (x, n) = (d * 5, (d + 360) % 360);
        t += &format!("<path d=\"M{x} 0v{}\" stroke=\"var(--dim)\" stroke-width=\"1.5\"/>", if n % 30 != 0 { 7 } else { 12 });
        if n % 30 == 0 {
            let name = match n { 0 => "N".into(), 90 => "E".into(), 180 => "S".into(), 270 => "W".into(), n => n.to_string() };
            t += &format!("<text x=\"{x}\" y=\"29\" font-size=\"15\">{name}</text>");
        }
        d += 10;
    }
    format!("<svg class=\"tape\" viewBox=\"0 0 400 42\"><g transform=\"translate({})\">{t}</g><path d=\"M200 32l-7 9h14z\" fill=\"var(--accent)\"/></svg>", 200. - h * 5.)
}

fn overview_keys() -> Vec<Def> {
    const PLAIN: [&str; 3] = ["Off", "On", "Moving"];
    const PICK: [&str; 3] = ["Select", "Active", "Moving"];
    let go = |label, on| Def { label, state: None, on, off: None, words: PLAIN };
    let pick = |label, on, state| Def { label, state: Some(state), on, off: None, words: PICK };
    let sw = |label, state, on, off, words| Def { label, state: Some(state), on, off: Some(off), words };
    vec![
        sw("Shields", |s| on(&ship_of(s)["power"]["shield_generators"]), "v_power_set_shields_on", "v_power_set_shields_off", PLAIN),
        pick("SCM", "v_master_mode_set_scm", |s| mode(s, 2)),
        pick("NAV", "v_master_mode_set_nav", |s| mode(s, 1)),
        sw("Landing gear", |s| moving(s, "gear"), "v_deploy_landing_system", "v_retract_landing_system", ["Up", "Down", "Moving"]),
        sw("Lights", |s| on(&ship_of(s)["lights_enabled"]), "v_lights_on", "v_lights_off", PLAIN),
        go("Flight ready", "v_flightready"),
        go("Open doors", "v_open_all_doors"),
        go("Close doors", "v_close_all_doors"),
        pick("Flight mode", "v_set_flight_mode", |s| seat(s, 2)),
        pick("Guns mode", "v_set_guns_mode", |s| seat(s, 3)),
        pick("Quantum mode", "v_set_quantum_mode", |s| seat(s, 8)),
        pick("Scan mode", "v_set_scan_mode", |s| seat(s, 6)),
    ]
}

/// These need a deliberate press and hold.
fn guarded(name: &str) -> bool {
    name == "v_power_set_off" || name == "v_power_toggle" || name.starts_with("v_jettison") || ["v_open_all_", "v_unlock_all_", "v_toggle_all_"].iter().any(|p| name.starts_with(p))
}

impl Def {
    fn target(&self, s: &Value) -> &'static str {
        match (self.off, self.state) {
            (Some(off), Some(state)) if state(s) == Some(Is::On) => off,
            _ => self.on,
        }
    }
}

impl Face {
    pub fn new(choice: Choice) -> Face {
        let css = shared("/").split_once("<style>").unwrap().1.split_once("</style>").unwrap().0;
        let mut doc = Doc::new(css);
        doc.add_to(
            TOP,
            "<body><header><div class=\"ship\"><b id=\"ship\">Glasspit</b><span id=\"where\"></span></div><div class=\"lamps\" id=\"lamps\"></div><button id=\"gear\"><svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\"><path d=\"M4 7h9M19 7h1M4 17h1M11 17h9\"/><circle cx=\"16\" cy=\"7\" r=\"2.6\"/><circle cx=\"8\" cy=\"17\" r=\"2.6\"/></svg></button></header><main id=\"deck\"></main><section id=\"gate\"><div class=\"card\"><h1 id=\"gateTitle\"></h1><p id=\"gateText\"></p></div></section><div id=\"note\"></div></body>",
        );
        let id = |n: &str| doc.by_id(n).unwrap();
        let gate = (id("gate"), id("gateTitle"), id("gateText"));
        let (ship, place, deck, note, lamps) = (id("ship"), id("where"), id("deck"), id("note"), id("lamps"));
        doc.swap(lamps, &LAMPS.iter().map(|l| lamp(l)).collect::<String>());
        Face {
            doc, s: Value::Null, actions: HashSet::new(), actions_version: -1, choice, last_style: "hornet".into(), look: String::new(), mfds: vec![], before: None, ship, place, deck, gate, note, noted: None, lamps: vec![], fingers: HashMap::new(), lines: HashMap::new(),
        }
    }

    pub fn choose(&mut self, c: Choice) {
        if c != self.choice {
            self.choice = c;
            self.before = None;
            self.header();
            self.layout();
        }
    }

    /// `scale` is how many screen pixels stand for one of the pages'.
    pub fn resize(&mut self, w: i32, h: i32, scale: f32) {
        self.doc.resize((w as f32, h as f32), scale);
        self.header();
        self.layout();
    }

    pub fn actions(&mut self, names: impl Iterator<Item = String>) {
        self.actions = names.collect();
        self.actions_version += 1;
        self.draw_all();
    }

    /// Takes in what the hub just sent out.
    pub fn update(&mut self, s: Value) {
        self.s = s;
        let link = &self.s["link"];
        let live = link["status"] == "live";
        self.doc.class(self.gate.0, "show", !live);
        if !live {
            let title = match link["status"].as_str() { Some("setup") => "Connect to Star Citizen", Some("denied") => "Passphrase refused", Some("offline") => "Waiting for Star Citizen", _ => "Connecting" };
            self.doc.write(self.gate.1, title);
            self.doc.write(self.gate.2, link["message"].as_str().unwrap_or(""));
        }
        self.header();
        self.draw_all();
    }

    /// Paints what is new, and says where.
    pub fn draw(&mut self, to: &mut Canvas) -> Vec<Area> {
        if self.noted.is_some_and(|n| n.elapsed() > Duration::from_millis(2600)) {
            self.noted = None;
            self.doc.class(self.note, "show", false);
        }
        self.doc.draw(to)
    }

    fn say(&mut self, text: &str) {
        self.doc.write(self.note, text);
        self.doc.class(self.note, "show", true);
        self.noted = Some(Instant::now());
    }

    fn draw_all(&mut self) {
        for i in 0..self.mfds.len() {
            self.paint(i);
        }
        for i in 0..self.mfds.len() {
            self.settle(i);
        }
    }

    /* ---------- style and header ---------- */
    fn style(&mut self) -> String {
        let real = |s: &str| OLD.iter().find(|o| o.0 == s).map_or(s, |o| o.1).to_string();
        let known = |s: &str| s == "plain" || STYLES.iter().any(|x| x.0 == s);
        let want = real(&self.choice.skin);
        if want != "ship" {
            return if known(&want) { want } else { "hornet".into() };
        }
        let name = ship_of(&self.s)["class_name"].as_str().unwrap_or("").to_lowercase() + "_";
        // The most exact match wins.
        let mut best: Option<(&str, usize)> = None;
        for (id, _, parts) in STYLES {
            for p in parts.split(' ').filter(|p| name.contains(p)) {
                if best.is_none_or(|b| p.len() > b.1) {
                    best = Some((id, p.len()));
                }
            }
        }
        if let Some((id, _)) = best {
            self.last_style = id.into();
        }
        self.last_style.clone()
    }

    fn header(&mut self) {
        let v = ship_of(&self.s);
        let actor = &self.s["actor"]["state"];
        let text = |v: &Value| v.as_str().filter(|s| !s.is_empty()).map(String::from);
        let name = if v.is_object() { text(&v["name"]).or_else(|| text(&v["class_name"])).unwrap_or_default() } else { ["Glasspit", "On foot", "EVA", "Seated"].get(actor["locomotion"].as_u64().unwrap_or(0) as usize).unwrap_or(&"Glasspit").to_string() };
        let place = actor["location"]["hierarchy"].as_array().and_then(|p| text(&p.last()?["display_name"]));
        let demo = self.s["link"]["demo"] == true;
        let list: Vec<String> = [demo.then(|| "Demo".into()), place, (actor["location"]["armistice_zone"] == true).then(|| "Armistice zone".into())].into_iter().flatten().collect();
        let lights: Vec<i64> = LAMPS.iter().map(|l| v["annunciators"][l].as_i64().unwrap_or(0)).collect();
        let maker = v["class_name"].as_str().unwrap_or("").split('_').next().unwrap_or("").to_string();
        self.doc.write(self.ship, &name);
        self.doc.write(self.place, &list.join(", "));
        for (n, i) in self.lamps.clone() {
            let kind = ["", "ok", "", "minor flash", "minor", "major flash", "major"].get(lights[i] as usize).unwrap_or(&"");
            self.doc.set(n, "class", format!("lamp {kind}").trim_end());
        }
        let look = self.style();
        let plain = look == "plain";
        let theme = if self.choice.theme.is_empty() { MAKER.iter().find(|m| m.0 == maker).map_or("Amber", |m| m.1) } else { &self.choice.theme };
        let accent = if !plain && self.choice.theme.is_empty() { "" } else { THEMES.iter().find(|t| t.0 == theme).map_or("", |t| t.1) };
        self.doc.put(TOP, "--accent", accent);
        self.doc.flag(TOP, "data-demo", demo);
        if self.look != look {
            self.doc.set(TOP, "data-look", &look);
            self.doc.set(TOP, "data-lamps", STYLES.iter().find(|s| s.0 == look).map_or("top", |s| s.1));
            self.doc.set(TOP, "data-skin", if plain { "plain" } else { "hornet" });
            self.look = look;
            self.mfds.iter_mut().for_each(|m| m.fitted.clear());
        }
    }

    /* ---------- MFDs ---------- */
    fn layout(&mut self) {
        let (w, h) = (self.doc.size.0 / self.doc.scale, self.doc.size.1 / self.doc.scale);
        if w < 1. || h < 1. {
            return;
        }
        let (tall, one) = (h > w, self.choice.count == -1);
        self.doc.flag(TOP, "data-single", one);
        let n = match self.choice.count {
            -1 => 1,
            0 if tall => ((h / 540.) as usize).clamp(1, 2),
            0 => ((w / 440.) as usize).clamp(1, 3),
            n => n as usize,
        };
        let grid = if tall { format!("grid-template:repeat({n},minmax(0,1fr)) / minmax(0,1fr)") } else { format!("grid-template:minmax(0,1fr) / repeat({n},minmax(0,1fr))") };
        self.doc.set(self.deck, "style", &grid);
        let big = ((if tall { w } else { w / n as f32 }) / 900.).min((if tall { h / n as f32 } else { h }) / 640.).clamp(1., 2.4);
        self.doc.put(TOP, "--big", &format!("{big:.2}"));
        if self.before != Some((n, tall, one)) {
            self.before = Some((n, tall, one));
            self.doc.swap(self.deck, "");
            self.mfds.clear();
            for i in 0..n {
                let lamps = if n == 1 { &LAMPS[..] } else if i == 0 { &LAMPS[..5] } else if i == n - 1 { &LAMPS[5..] } else { &[] };
                let lamps: String = lamps.iter().map(|l| lamp(l)).collect();
                let side = if !tall && n > 1 && i == 0 { "left" } else { "right" };
                let tabs: String = PAGES.iter().map(|p| format!("<button data-page=\"{0}\"><i></i>{0}</button>", p.0)).collect();
                let step = |d: &str, by: &str| format!("<button class=\"step\" data-step=\"{by}\"><svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\"><path d=\"{d}\"/></svg></button>");
                let html = format!(
                    "<section class=\"mfd\" data-side=\"{side}\"><div class=\"strip\">{lamps}</div><div class=\"view\"><div class=\"page\"></div></div><div class=\"foot\">{}<button class=\"title\"></button>{}</div><nav class=\"tabs\">{tabs}</nav></section>",
                    step("M15 5l-7 7 7 7", "-1"), step("M9 5l7 7-7 7", "1")
                );
                let el = self.doc.add_to(self.deck, &html)[0];
                let get = |c: &str| self.doc.by_class(el, c).unwrap();
                let m = Mfd { view: get("view"), page: get("page"), tabs: get("tabs"), title: get("title"), id: String::new(), keys: vec![], over: None, fitted: String::new(), checked: Instant::now(), zoom: 1. };
                self.mfds.push(m);
                let id = self.choice.pages.get(i).filter(|id| PAGES.iter().any(|p| p.0 == **id)).cloned().unwrap_or_else(|| ["FLT", "SHIP", "PWR"][i.min(2)].into());
                self.open(i, &id);
            }
            let d = &self.doc;
            self.lamps = d.find(TOP, |d, n| d.has_class(n, "lamp")).into_iter().map(|n| (n, LAMPS.iter().position(|l| d.value(n, "data-lamp") == Some(l)).unwrap())).collect();
            self.header();
        }
        self.mfds.iter_mut().for_each(|m| m.fitted.clear());
        self.draw_all();
    }

    fn open(&mut self, i: usize, id: &str) {
        let m = &mut self.mfds[i];
        let d = &mut self.doc;
        m.id = id.into();
        d.swap(m.page, "");
        d.unset(m.page, "style");
        d.scroll_to(m.view, 0., 0.);
        (m.keys, m.over) = (vec![], None);
        m.fitted.clear();
        if id == "SHIP" {
            let html = "<div class=\"over\"><div class=\"states\"></div><div class=\"left\"></div><div class=\"mid\"><b class=\"course\"></b><div></div><span class=\"doing\"></span><svg class=\"scene\" viewBox=\"-138 -76 276 170\"><g></g><g></g><g></g></svg></div><div class=\"right\"></div><div class=\"systems\"></div><div class=\"keys\"></div></div>";
            let over = d.add_to(m.page, html)[0];
            let mut parts: HashMap<&str, usize> = ["states", "left", "course", "doing", "scene", "right", "systems", "keys", "mid"].iter().map(|&c| (c, d.by_class(over, c).unwrap())).collect();
            parts.insert("tape", d.kids(parts["mid"])[1]);
            let g = d.kids(parts["scene"]);
            (parts.insert("far", g[0]), parts.insert("ship", g[1]), parts.insert("near", g[2]));
            for def in overview_keys() {
                let at = d.add_to(parts["keys"], &format!("<button class=\"key\"><span>{}</span><small></small><i></i></button>", def.label))[0];
                m.keys.push(Key { at, small: d.kids(at)[1], def });
            }
            m.over = Some(Over { over, parts, was: HashMap::new(), ring: String::new() });
        } else {
            d.add_to(m.page, "<p class=\"empty\">This page isn't drawn without Edge yet.</p>");
        }
        let title = PAGES.iter().find(|p| p.0 == id).unwrap().1;
        d.write(m.title, title);
        for t in d.kids(m.tabs) {
            let now = d.value(t, "data-page") == Some(id);
            d.set(t, "aria-pressed", if now { "true" } else { "false" });
        }
    }

    fn paint(&mut self, i: usize) {
        let s = &self.s;
        if self.mfds[i].over.is_some() {
            let name = ship_of(s)["class_name"].as_str().unwrap_or("");
            if !self.lines.contains_key(name) {
                self.lines.insert(name.into(), outline(name));
            }
            self.overview(i);
        }
        let (s, d, m) = (&self.s, &mut self.doc, &self.mfds[i]);
        for k in &m.keys {
            let st = k.def.state.map(|f| f(s));
            let off = !self.actions.contains(k.def.target(s)) || st == Some(None);
            d.flag(k.at, "disabled", off);
            let st = st.flatten();
            d.class(k.at, "on", st == Some(Is::On));
            d.class(k.at, "busy", st == Some(Is::Moving));
            let text = match st {
                Some(Is::Off) => k.def.words[0],
                Some(Is::On) => k.def.words[1],
                Some(Is::Moving) => k.def.words[2],
                None if guarded(k.def.on) => "Hold",
                None => "",
            };
            d.write(k.small, text);
        }
    }

    fn overview(&mut self, i: usize) {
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

        put("systems", LAMPS.iter().zip(ALERTS).map(|(l, name)| {
            let x = v["annunciators"][l].as_i64().unwrap_or(0);
            let kind = match x { 1 => "up", 5.. => "bad", 3 | 4 => "warn", _ => "" };
            format!("<div class=\"{kind}\"><span>{name}</span><b>{}</b></div>", ["--", "Normal", "Off", "Caution", "Caution", "Critical", "Critical"].get(x as usize).unwrap_or(&"--"))
        }).collect());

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

    /* ---------- making a page fit ---------- */

    /// Spreads the keys of a group evenly over its rows, so that none is left alone on the last one.
    fn even(&mut self, i: usize) {
        self.doc.settle();
        let Some(o) = &self.mfds[i].over else { return };
        let g = o.parts["keys"];
        let keys = self.doc.kids(g);
        let n = keys.len();
        let rows = n.div_ceil((((self.doc.inside(g).0 + 7.) / 105.) as usize).max(1));
        let (each, more) = (n / rows, n % rows);
        let mut at = 0;
        for row in 0..rows {
            let size = each + (row < more) as usize;
            for &k in &keys[at..at + size] {
                self.doc.put(k, "flex-basis", &format!("calc({}% - 7px)", 100. / size as f32));
            }
            at += size;
        }
    }

    fn arrange(&mut self, i: usize, w: f32, h: f32) {
        if let Some(o) = &self.mfds[i].over {
            let over = o.over;
            self.doc.class(over, "wide", w >= 640. && w > h * 0.85);
            self.doc.class(over, "narrow", w < 340.);
            self.doc.class(over, "short", h == 0.);
            self.even(i);
        }
    }

    /// Makes a page as large as fits its screen. What doesn't fit even at the smallest size is scrolled.
    fn fit(&mut self, i: usize) {
        self.doc.settle();
        let (view, page) = (self.mfds[i].view, self.mfds[i].page);
        let (w, h) = self.doc.inside(view);
        if w <= 0. || self.mfds[i].over.is_none() {
            return;
        }
        let at = self.doc.scroll(view).1;
        let scale = self.doc.scale;
        let fits = |f: &mut Face, z: f32| {
            f.doc.set(page, "style", &format!("zoom:1;min-height:0;flex:none;width:{}px", w / z));
            f.arrange(i, w / z, h / z);
            f.doc.settle();
            f.doc.tall(page) / scale <= h / z + 0.5
        };
        let (mut low, mut high) = (0.8, 3.4);
        if fits(self, low) {
            for _ in 0..6 {
                let z = (low + high) / 2.;
                if fits(self, z) { low = z } else { high = z }
            }
        } else {
            low = 1.;
        }
        low = (low * 100f32).floor() / 100.;
        fits(self, low);
        let set = |f: &mut Face, z: f32| f.doc.set(page, "style", &format!("zoom:{z};min-height:{}px;width:{}px", h / z, w / z));
        set(self, low);
        self.doc.settle();
        self.doc.measure();
        if self.doc.long(view).1 > scale && low <= 1. {
            self.arrange(i, w, 0.);
            set(self, 1.);
        }
        self.mfds[i].zoom = low;
        self.doc.scroll_to(view, 0., at);
    }

    fn settle(&mut self, i: usize) {
        let v = ship_of(&self.s);
        self.doc.settle();
        let m = &self.mfds[i];
        let kind = format!("{} {} {} {} {} {:?}", v.is_object(), v["class_name"], self.s["weapons"].is_object(), self.s["actor"].is_object(), self.actions_version, self.doc.inside(m.view));
        if kind != m.fitted {
            (self.mfds[i].fitted, self.mfds[i].checked) = (kind, Instant::now());
            self.fit(i);
        } else if m.checked.elapsed() > Duration::from_millis(500) {
            self.mfds[i].checked = Instant::now();
            if self.doc.long(self.mfds[i].view).1 > 2. && self.mfds[i].zoom > 1. {
                self.fit(i);
            }
        }
    }

    /* ---------- touches ---------- */
    fn control(&self, n: Option<usize>) -> Option<usize> {
        let mut at = n;
        while let Some(n) = at {
            if self.doc.name(n) == "button" {
                return (self.doc.value(n, "disabled").is_none()).then_some(n);
            }
            at = self.doc.above(n);
        }
        None
    }

    pub fn down(&mut self, id: u32, x: f32, y: f32) {
        let hit = self.doc.hit(x, y);
        let on = self.control(hit);
        let view = self.mfds.iter().map(|m| m.view).find(|&v| {
            let p = self.doc.place(v);
            x >= p.x && x < p.x + p.w && y >= p.y && y < p.y + p.h
        });
        if let Some(n) = on {
            self.doc.class(n, "tap", true);
            if self.key(n).is_some_and(|k| guarded(k.def.target(&self.s))) {
                self.doc.class(n, "arming", true);
            }
        }
        self.fingers.insert(id, Finger { on, view, start: (x, y), last: (x, y), scrolling: false, when: Instant::now(), fired: false });
    }

    fn key(&self, n: usize) -> Option<&Key> {
        self.mfds.iter().flat_map(|m| &m.keys).find(|k| k.at == n)
    }
    fn release(&mut self, n: Option<usize>) {
        if let Some(n) = n {
            self.doc.class(n, "tap", false);
            self.doc.class(n, "arming", false);
        }
    }

    pub fn moved(&mut self, id: u32, x: f32, y: f32) {
        let Some(f) = self.fingers.get_mut(&id) else { return };
        let far = (y - f.start.1).abs();
        let by = f.last.1 - y;
        f.last = (x, y);
        if !f.scrolling && far > 10. * self.doc.scale {
            f.scrolling = true;
            let on = f.on.take();
            self.release(on);
        }
        let f = &self.fingers[&id];
        if let Some(v) = f.view.filter(|_| f.scrolling) {
            let (sx, sy) = self.doc.scroll(v);
            self.doc.scroll_to(v, sx, sy + by);
        }
    }

    pub fn up(&mut self, id: u32, x: f32, y: f32) -> Option<Ask> {
        let f = self.fingers.remove(&id)?;
        self.release(f.on);
        let (dx, dy) = ((x - f.start.0) / self.doc.scale, (y - f.start.1) / self.doc.scale);
        if dx.abs() > 70. && dx.abs() > 2. * dy.abs() {
            let i = self.mfds.iter().position(|m| Some(m.view) == f.view)?;
            return self.step(i, if dx < 0. { 1 } else { -1 });
        }
        let on = f.on?;
        if f.fired || self.control(self.doc.hit(x, y)) != Some(on) {
            return None;
        }
        if let Some(k) = self.key(on) {
            let target = k.def.target(&self.s);
            if guarded(target) {
                self.say("Hold to confirm.");
                return None;
            }
            return Some(Ask::Action(target.into(), 0));
        }
        if self.doc.value(on, "id") == Some("gear") {
            return Some(Ask::Settings);
        }
        let i = self.mfds.iter().position(|m| self.doc.within(on, m.title) || self.doc.within(on, m.tabs) || self.doc.above(on) == self.doc.above(m.title))?;
        if let Some(id) = self.doc.value(on, "data-page").map(String::from) {
            return self.show(i, &id);
        }
        let by = self.doc.value(on, "data-step").and_then(|s| s.parse().ok()).unwrap_or(1);
        self.step(i, by)
    }

    pub fn cancel(&mut self, id: u32) {
        if let Some(f) = self.fingers.remove(&id) {
            self.release(f.on);
        }
    }

    pub fn wheel(&mut self, x: f32, y: f32, by: f32) {
        let over = |p: crate::draw::Place| x >= p.x && x < p.x + p.w && y >= p.y && y < p.y + p.h;
        if let Some(v) = self.mfds.iter().map(|m| m.view).find(|&v| over(self.doc.place(v))) {
            let (sx, sy) = self.doc.scroll(v);
            self.doc.scroll_to(v, sx, sy - by / 1.2);
        }
    }

    /// Looks whether a key that needs holding has been held for long enough.
    pub fn held(&mut self) -> Vec<Ask> {
        let mut out = vec![];
        let ready: Vec<u32> = self.fingers.iter().filter(|(_, f)| !f.fired && f.when.elapsed() >= Duration::from_millis(700)).map(|f| *f.0).collect();
        for id in ready {
            let Some(on) = self.fingers[&id].on else { continue };
            if let Some(target) = self.key(on).map(|k| k.def.target(&self.s)).filter(|t| guarded(t)) {
                self.fingers.get_mut(&id).unwrap().fired = true;
                self.doc.class(on, "arming", false);
                out.push(Ask::Action(target.into(), 0));
            }
        }
        out
    }
    pub fn holding(&self) -> bool {
        !self.fingers.is_empty()
    }
    pub fn tell(&mut self, text: &str) {
        self.say(text);
    }

    fn step(&mut self, i: usize, by: i32) -> Option<Ask> {
        let at = PAGES.iter().position(|p| p.0 == self.mfds[i].id)? as i32;
        self.show(i, PAGES[(at + by).rem_euclid(PAGES.len() as i32) as usize].0)
    }
    fn show(&mut self, i: usize, id: &str) -> Option<Ask> {
        self.open(i, id);
        self.paint(i);
        self.settle(i);
        Some(Ask::Page(i, id.into()))
    }
}

fn lamp(l: &str) -> String {
    format!("<div class=\"lamp\" data-lamp=\"{l}\">{}</div>", if l == "qdrv" { "QTM".into() } else { l.to_uppercase() })
}

/// The line in ships.js for a class name such as ANVL_Hornet_F7C_Mk2. A version without its own line gets the closest one of the same ship.
fn outline(name: &str) -> Option<Vec<Value>> {
    let name = name.to_lowercase();
    let parts: Vec<&str> = name.split('_').filter(|p| *p != "gs").collect();
    let lines: Vec<(&str, &str)> = shared("/ships.js").lines().filter_map(|l| l.strip_prefix("['")?.split_once('\'').map(|(ids, _)| (ids, l))).collect();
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
