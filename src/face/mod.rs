//! What the panel shows when it is drawn here instead of in an Edge window: the frame with its lamps and page keys, and the pages.
//! It writes the same elements as src/index.html, so the names and the order of things here are the same as there.
use crate::draw::css::Tree;
use crate::draw::{Area, Canvas, Doc, TOP};
use crate::when::now_ms;
use keys::*;
use panels::Read;
use read::*;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::time::{Duration, Instant};

mod balls;
mod dialogs;
pub mod forms;
mod guide;
mod keys;
mod log;
mod map;
mod mining;
mod own;
mod panels;
mod parts;
mod power;
mod read;
mod readouts;
mod ship;
pub mod warnings;

/// A file that the web pages use too. The programs hold it once, for both.
fn shared(name: &str) -> &'static str {
    #[cfg(windows)]
    return std::str::from_utf8(crate::web::built_in(name).unwrap_or(crate::web::PAGE)).unwrap_or("");
    #[cfg(not(windows))]
    match name {
        "/ships.js" => include_str!("../ships.js"),
        "/mining.js" => include_str!("../mining.js"),
        "/power.js" => include_str!("../power.js"),
        _ => include_str!("../index.html"),
    }
}

/// One that isn't text.
fn file(name: &str) -> Option<&'static [u8]> {
    #[cfg(windows)]
    return crate::web::built_in(name);
    #[cfg(not(windows))]
    std::fs::read(format!("{}/src{name}", env!("CARGO_MANIFEST_DIR"))).ok().map(|f| &*f.leak())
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

/// What the panel asks the program it runs in, by the same names under /api as the web pages. `Face::answered` takes the answer.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Get(String),
    Post(String, Value),
    Picture(String), // of a planet, which `Face::pictured` takes
    Browser, // the settings, in the web browser
    Paste(String), // what was copied, for the field with this name
    Sound { tone: String, volume: f32, say: Option<String> },
    Quiet, // no more of it
    Close,
}

impl Ask {
    pub fn action(name: impl Into<String>, hold_ms: i64) -> Ask {
        Ask::Post("action".into(), json!({ "name": name.into(), "hold_ms": hold_ms }))
    }
}

/// Pages that are now part of another one, so that a panel set to one of them still opens the right page.
const JOINED: [(&str, &str); 12] = [
    ("SYS", "PWR"), ("SELF", "SHIP"), ("SHLD", "SHIP"), ("DIAG", "SHIP"), ("IFCS", "FLT"), ("QTM", "FLT"), ("CONF", "FLT"), ("TGT", "WPN"), ("SCAN", "WPN"), ("COM", "CHAR"), ("CREW", "CHAR"), ("SALV", "MINE"),
];
fn known(id: &str) -> &str {
    if id.starts_with("OWN") || PAGES.iter().any(|p| p.0 == id) { id } else { JOINED.iter().find(|j| j.0 == id).map_or("FLT", |j| j.1) }
}

/// What the player chose for this display.
#[derive(Clone, PartialEq, Debug)]
struct Choice {
    skin: String,
    theme: String,
    count: i32, // -1 is one MFD that fills the window, 0 lets the size decide
}

impl Choice {
    fn read(p: &Map<String, Value>) -> Choice {
        let text = |k: &str| p.get(k).and_then(Value::as_str);
        Choice { skin: text("skin").unwrap_or("hornet").into(), theme: text("theme").unwrap_or("").into(), count: p.get("count").and_then(Value::as_i64).unwrap_or(0).clamp(-1, 3) as i32 }
    }
}

/// Which page each MFD shows.
fn pages(p: &Map<String, Value>) -> Vec<String> {
    let mut want: Vec<String> = ["FLT", "SHIP", "PWR"].map(Into::into).into();
    for (i, id) in p.get("pages").map_or(&[][..], list).iter().enumerate().filter_map(|(i, v)| Some((i, v.as_str()?))) {
        want.resize(want.len().max(i + 1), "FLT".into());
        want[i] = id.into();
    }
    let out: Vec<String> = want.iter().map(|id| known(id).into()).collect();
    // Two pages that were joined into one would show it twice, so the second gives way to a page that isn't open yet.
    let twice = |i: usize| out[i] != want[i] && out[..i].contains(&out[i]);
    (0..out.len()).map(|i| if twice(i) { ["FLT", "WPN", "SHIP", "PWR", "CHAR"].into_iter().find(|q| !out.iter().any(|o| o == q)).unwrap_or("FLT").into() } else { out[i].clone() }).collect()
}

/// An action that the game offers.
struct Action {
    name: String,
    group: String,
    holdable: bool,
}

pub struct Face {
    pub doc: Doc,
    s: Value,
    pub prefs: Map<String, Value>,
    lone: Option<String>, // the page, in a small window
    asks: Vec<Ask>,
    now: i64, // when that came, in milliseconds
    perf: Vec<f64>, // one frame rate reading a second, for the last two minutes
    perf_at: i64,
    watch: warnings::Watch,
    bar: usize,
    edge: usize,
    offered: Vec<Action>,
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
    gate: [usize; 5], // the message over everything while there is no game
    note: usize,
    noted: Option<Instant>,
    lamps: Vec<(usize, usize)>,
    fingers: HashMap<u32, Finger>,
    lines: HashMap<String, Option<Vec<Value>>>, // ships found before, by class name
    at_hub: bool,
    asked: HashMap<&'static str, Value>, // the versions of the lists that were fetched last
    parts: Option<Rc<parts::Parts>>,
    fitted: Value, // the parts that the player picked, by ship
    guns: (String, Vec<String>),
    presses: VecDeque<String>,
    rocks: Option<Rc<mining::Rocks>>,
    book: log::Book,
    dialogs: Vec<dialogs::Dialog>,
    gliding: Option<(usize, f32, f32)>, // what still scrolls after a finger left, and how fast
    glided: Instant,
    flash: (Option<(String, i64)>, bool, Instant), // the warning on the bar, whether the edge flashes for it, and since when
    flashing: Vec<(usize, Instant)>, // lamps
    writing: Option<forms::Writing>,
    letters: Option<usize>, // to write with a finger
    by_finger: bool, // the last touch
    opening: bool,
    owns: own::Owns,
    located: Option<Instant>, // when the game was asked where you are
    big: f32,
    pictures: Value, // of planets, that the player added, and their version
    balls_version: i64,
    trying: Option<String>, // a style being looked at in the settings, before saving
}

struct Mfd {
    view: usize,
    page: usize,
    title: usize,
    id: String,
    keys: Vec<Key>,
    over: Option<ship::Over>,
    power: Option<power::Power>,
    mining: Option<mining::Mining>,
    log: Option<Logged>,
    map: Option<Box<map::Map>>,
    own: Option<own::Board>,
    reads: Vec<(usize, Read, String)>, // the elements that something writes, and what it wrote last
    board: Option<(usize, Vec<usize>)>, // with its panels
    fitted: String,
    checked: Instant,
    zoom: f32,
}

/// The log on a page or over it, and when it was written last.
struct Logged {
    at: usize,
    log: log::Log,
    when: Option<Instant>,
}

struct Finger {
    on: Option<usize>, // the control under it
    at: Option<usize>,
    view: Option<usize>, // what it scrolls
    grip: Option<Grip>,
    start: (f32, f32),
    last: (f32, f32),
    fast: (f32, f32), // in pixels a millisecond
    moved: bool,
    when: Instant,
    since: Instant, // its last move
    fired: bool,
}

/// What a finger has hold of, other than a key or something that scrolls.
#[derive(Clone, Copy)]
enum Grip {
    Track { i: usize, col: usize, from: i64, sent: i64, held: bool, firm: bool },
    Pan { i: usize, hold: f32 },
    Slide(usize),
    Map(usize),
    Tile, // on a page that is being changed
}

/// The finger that stands for the mouse.
const MOUSE: u32 = 0;

impl Face {
    /// The face of a small window with one MFD. It remembers its page apart from the other windows.
    pub fn small(prefs: Map<String, Value>, page: &str) -> Face {
        let mut f = Face::new(prefs);
        f.lone = Some(if page.is_empty() { "SHIP" } else { known(page) }.into());
        f.choice.count = -1;
        f
    }
    pub fn new(prefs: Map<String, Value>) -> Face {
        let css = shared("/").split_once("<style>").unwrap().1.split_once("</style>").unwrap().0;
        let mut doc = Doc::new(&(css.to_string() + forms::LOOKS));
        doc.add_to(
            TOP,
            "<body><header><div class=\"ship\"><b id=\"ship\">Glasspit</b><span id=\"where\"></span></div><div class=\"lamps\" id=\"lamps\"></div><button id=\"gear\"><svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\"><path d=\"M4 7h9M19 7h1M4 17h1M11 17h9\"/><circle cx=\"16\" cy=\"7\" r=\"2.6\"/><circle cx=\"8\" cy=\"17\" r=\"2.6\"/></svg></button></header><main id=\"deck\"></main><section id=\"gate\"><div class=\"card\"><h1 id=\"gateTitle\"></h1><p id=\"gateText\"></p><ol id=\"gateSteps\"></ol><div class=\"acts\" id=\"gateActs\"></div></div></section><div id=\"note\"></div><button id=\"warnBar\" data-do=\"silence\" hidden></button><div id=\"warnEdge\" hidden></div></body>",
        );
        let id = |n: &str| doc.by_id(n).unwrap();
        let gate = ["gate", "gateTitle", "gateText", "gateSteps", "gateActs"].map(id);
        let (ship, place, deck, note, lamps, bar, edge) = (id("ship"), id("where"), id("deck"), id("note"), id("lamps"), id("warnBar"), id("warnEdge"));
        doc.swap(gate[3], forms::between("<ol id=\"gateSteps\">", "</ol>"));
        doc.swap(lamps, &LAMPS.iter().map(|l| lamp(l)).collect::<String>());
        Face {
            doc, s: Value::Null, choice: Choice::read(&prefs), prefs, lone: None, asks: vec![Ask::Get("me".into())], now: 0, perf: vec![], perf_at: 0, watch: Default::default(), bar, edge, offered: vec![], actions: HashSet::new(), actions_version: -1, last_style: "hornet".into(), look: String::new(),
            mfds: vec![], before: None, ship, place, deck, gate, note, noted: None, lamps: vec![], fingers: HashMap::new(), lines: HashMap::new(),
            at_hub: true, asked: HashMap::new(), parts: None, fitted: Value::Null, guns: Default::default(), presses: VecDeque::new(), rocks: None, book: Default::default(), dialogs: vec![], gliding: None, glided: Instant::now(), flash: (None, false, Instant::now()), flashing: vec![], writing: None, letters: None, by_finger: false, opening: false, owns: Default::default(), located: None, big: 1., pictures: Value::Null, balls_version: 0, trying: None,
        }
    }

    /// Takes in what the player chose, here or elsewhere.
    pub fn choose(&mut self, prefs: Map<String, Value>) {
        if prefs != self.prefs {
            let same = self.lone.is_some() || pages(&self.prefs) == pages(&prefs);
            self.prefs = prefs;
            self.chosen(!same);
        }
    }
    fn chosen(&mut self, again: bool) {
        let mut c = Choice::read(&self.prefs);
        if self.lone.is_some() {
            c.count = -1;
        }
        if c != self.choice || again {
            self.choice = c;
            self.before = None;
            self.header();
            self.layout();
        }
    }
    fn keep(&mut self, name: &str, value: Value) {
        self.prefs.insert(name.into(), value);
        self.asks.push(Ask::Post("prefs".into(), self.prefs.clone().into()));
    }

    /// What there is to do for the panel since it was last asked.
    pub fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }

    /// Takes in what came back for one of those, or nothing if that failed.
    pub fn answered(&mut self, ask: &Ask, r: Option<Value>) {
        let (path, sent) = match ask {
            Ask::Get(p) => (&**p, &Value::Null),
            Ask::Post(p, v) => (&**p, v),
            _ => return,
        };
        match (path, r) {
            ("me", Some(r)) => {
                self.at_hub = r["role"] == "pc";
                self.draw_all();
            }
            ("actions", Some(r)) => self.actions(&r),
            ("loadouts", Some(r)) => {
                self.fitted = r["ships"].clone();
                self.draw_all();
            }
            ("loadout", Some(r)) => _ = self.asked.insert("loadouts", r["version"].clone()),
            // Fetched again with the next update.
            ("actions" | "loadouts", None) => _ = self.asked.remove(path),
            ("loadout", None) => {
                self.asked.remove("loadouts");
                self.say("Couldn't save that.");
            }
            ("pages", r) => self.own_answered(r),
            ("pictures", Some(r)) => self.pictures = r,
            ("prefs", Some(Value::Object(p))) if matches!(ask, Ask::Get(_)) => self.choose(p),
            ("page", r) => self.page_saved(sent, r),
            ("action", r) => {
                let ok = r.as_ref().is_some_and(|r| r["ok"] == true);
                if !ok {
                    self.say(r.as_ref().map_or("Lost contact with the hub.", |r| r["text"].as_str().unwrap_or("")));
                }
                if self.presses.front().is_some_and(|p| sent["name"] == **p) {
                    self.presses.pop_front();
                    if !ok {
                        self.presses.clear();
                    }
                    self.asks.extend(self.presses.front().map(|p| Ask::action(p, 0)));
                }
            }
            (p, r) if p.starts_with("history") || p == "forget" => self.log_answered(p, sent, r),
            ("settings", r) if matches!(ask, Ask::Get(_)) => {
                if std::mem::take(&mut self.opening) {
                    match r {
                        Some(r) => self.ask(dialogs::Kind::Settings(r, None)),
                        None => self.say("Lost contact with the hub."),
                    }
                }
            }
            ("settings", None) => self.say("Couldn't save. Check the passphrase and try again."),
            ("window", None) => self.say("Couldn't open a window."),
            _ => {}
        }
    }

    /// Fetches a list when the version of it that the hub names is new.
    fn follow(&mut self, list: &'static str, version: Value) {
        if !version.is_null() && self.asked.get(list) != Some(&version) {
            self.asked.insert(list, version);
            self.asks.push(Ask::Get(list.into()));
        }
    }

    /// `scale` is how many screen pixels stand for one of the pages'.
    pub fn resize(&mut self, w: i32, h: i32, scale: f32) {
        self.doc.resize((w as f32, h as f32), scale);
        self.header();
        self.layout();
    }

    /// Takes in the list of actions that the game offers.
    pub fn actions(&mut self, all: &Value) {
        let word = |a: &Value, k: &str| a[k].as_str().unwrap_or("").to_string();
        self.offered = list(&all["actions"]).iter().map(|a| Action { name: word(a, "action_name"), group: word(a, "category"), holdable: a["holdable"] == true }).collect();
        self.actions = self.offered.iter().map(|a| a.name.clone()).collect();
        self.actions_version += 1;
        for i in 0..self.mfds.len() {
            if matches!(&*self.mfds[i].id, "ALL" | "PWR") {
                self.open(i, &self.mfds[i].id.clone());
            }
        }
        self.draw_all();
    }

    /// Takes in what the hub just sent out.
    pub fn update(&mut self, s: Value) {
        self.s = s;
        self.now = now_ms();
        self.follow("actions", self.s["link"]["actions"].clone());
        self.follow("loadouts", self.s["loadouts"].clone());
        self.follow("pages", self.s["own_pages"].clone());
        self.follow_guns();
        let link = &self.s["link"];
        let live = link["status"] == "live";
        self.doc.class(self.gate[0], "show", !live);
        if !live {
            let status = link["status"].as_str().unwrap_or("");
            let title = match status { "setup" => "Connect to Star Citizen", "denied" => "Passphrase refused", "offline" => "Waiting for Star Citizen", _ => "Connecting" };
            self.doc.write(self.gate[1], title);
            self.doc.write(self.gate[2], link["message"].as_str().unwrap_or(""));
            self.doc.flag(self.gate[3], "hidden", !["setup", "denied", "offline"].contains(&status));
            let mut acts = if self.at_hub { forms::act("settings", "Enter passphrase", " main") + &forms::act("demo", "Try the demo", "") } else { String::new() };
            if self.s["log"]["count"].as_i64().unwrap_or(0) > 0 || self.s["log"]["now"].is_object() {
                acts += &forms::act("trips", "Trip history", "");
            }
            self.doc.swap(self.gate[4], &acts);
        }
        if let Some(fps) = self.s["game"]["debug"]["fps"].as_f64().filter(|_| self.now - self.perf_at >= 1000) {
            self.perf_at = self.now;
            self.perf.push(fps);
            if self.perf.len() > 120 {
                self.perf.remove(0);
            }
        }
        if live {
            if let Some(w) = self.watch.update(&self.s, &warnings::Set::read(&self.prefs), self.now) {
                self.sound(if w.rule.tone.is_empty() { w.level.to_string() } else { w.rule.tone.into() }, &w.say);
            }
        } else {
            self.watch.clear();
        }
        self.header();
        self.show_warnings();
        self.draw_all();
    }

    /// Nothing came from the hub for some time.
    pub fn lost(&mut self) {
        self.watch.clear();
        self.doc.class(self.gate[0], "show", true);
        self.doc.swap(self.gate[4], "");
        self.doc.flag(self.gate[3], "hidden", true);
        self.doc.write(self.gate[1], "Lost contact with the PC");
        self.doc.write(self.gate[2], "Check that Glasspit Hub is still running and both devices are on the same network. This page will reconnect when it can.");
        self.show_warnings();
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
        self.draw_dialogs();
    }

    /* ---------- style and header ---------- */
    fn style(&mut self) -> String {
        let real = |s: &str| OLD.iter().find(|o| o.0 == s).map_or(s, |o| o.1).to_string();
        let known = |s: &str| s == "plain" || STYLES.iter().any(|x| x.0 == s);
        let want = real(self.trying.as_ref().unwrap_or(&self.choice.skin));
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
            let class = format!("lamp {kind}");
            if self.doc.value(n, "class") != Some(class.trim_end()) {
                self.doc.set(n, "class", class.trim_end());
                self.flashing.retain(|f| f.0 != n);
                self.doc.put(n, "opacity", "");
                if kind.ends_with("flash") {
                    self.flashing.push((n, Instant::now()));
                }
            }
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
        self.big = big;
        self.doc.put(TOP, "--big", &format!("{big:.2}"));
        if self.before != Some((n, tall, one)) {
            self.before = Some((n, tall, one));
            self.flashing.clear();
            self.doc.swap(self.deck, "");
            self.mfds.clear();
            for i in 0..n {
                let lamps = if n == 1 { &LAMPS[..] } else if i == 0 { &LAMPS[..5] } else if i == n - 1 { &LAMPS[5..] } else { &[] };
                let lamps: String = lamps.iter().map(|l| lamp(l)).collect();
                let side = if !tall && n > 1 && i == 0 { "left" } else { "right" };
                let step = |d: &str, by: &str| format!("<button class=\"step\" data-step=\"{by}\"><svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\"><path d=\"{d}\"/></svg></button>");
                let html = format!(
                    "<section class=\"mfd\" data-side=\"{side}\"><div class=\"strip\">{lamps}</div><div class=\"view\"><div class=\"page\"></div></div><div class=\"foot\">{}<button class=\"title\"></button>{}</div></section>",
                    step("M15 5l-7 7 7 7", "-1"), step("M9 5l7 7-7 7", "1")
                );
                let el = self.doc.add_to(self.deck, &html)[0];
                let get = |c: &str| self.doc.by_class(el, c).unwrap();
                let m = Mfd { view: get("view"), page: get("page"), title: get("title"), id: String::new(), keys: vec![], over: None, power: None, mining: None, log: None, map: None, own: None, reads: vec![], board: None, fitted: String::new(), checked: Instant::now(), zoom: 1. };
                self.mfds.push(m);
                let id = self.wanted()[i].clone();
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
        // Before the hub has sent the player's pages, and after one was deleted, another page stands in for it.
        let id = if id.starts_with("OWN") && self.own_page(id).is_none() { "FLT" } else { id };
        self.leaving(i, id);
        let m = &mut self.mfds[i];
        let d = &mut self.doc;
        m.id = id.into();
        d.swap(m.page, "");
        d.unset(m.page, "style");
        d.scroll_to(m.view, 0., 0.);
        (m.keys, m.over, m.power, m.mining, m.log, m.map, m.own, m.reads, m.board) = (vec![], None, None, None, None, None, None, vec![], None);
        m.fitted.clear();
        let page = m.page;
        if id == "SHIP" {
            m.over = Some(ship::Over::new(d, page));
            let keys = m.over.as_ref().unwrap().parts["keys"];
            self.add_keys(i, keys, ship::overview_keys());
            self.reading(i, page, |f| if ship_of(&f.s).is_object() { String::new() } else { empty("Take a pilot seat to see this page.") });
        } else if let Some(list) = panels::on_page(id) {
            let board = d.add_to(page, "<div class=\"board\"><div class=\"stackcol\"></div></div>")[0];
            let column = d.kids(board)[0];
            let mut all = vec![];
            for p in list {
                // The columns come when the page is made to fit.
                let el = self.doc.add_to(column, &format!("<section class=\"block{}\"><h2>{}</h2></section>", if p.roomy { " roomy" } else { "" }, p.title))[0];
                if let Some(read) = p.read {
                    self.reading(i, el, read);
                }
                if p.title == "Warnings" {
                    self.doc.add_to(el, &format!("<div class=\"keys\">{}</div>", warnings::keys()));
                }
                if !p.keys.is_empty() {
                    let g = self.doc.add_to(el, "<div class=\"keys\"></div>")[0];
                    self.add_keys(i, g, p.keys);
                }
                all.push(el);
            }
            self.mfds[i].board = Some((board, all));
        } else if id.starts_with("OWN") {
            self.open_own(i, id);
        } else if id == "PWR" {
            self.open_power(i);
        } else if id == "MINE" {
            self.open_mining(i);
        } else if id == "LOG" {
            let at = d.add_to(page, "<div></div>")[0];
            m.log = Some(Logged { at, log: log::Log::new("now"), when: None });
            let keys = d.add_to(page, "<div class=\"keys\"></div>")[0];
            self.add_keys(i, keys, vec![go("mobiGlas", "mobiglas"), go("Star map", "v_starmap")]);
        } else if id == "ALL" {
            self.all_actions(i);
        } else {
            self.open_map(i, page);
        }
        self.doc.look_again(self.mfds[i].view);
        let title = self.title_of(id);
        self.doc.write(self.mfds[i].title, &title);
    }

    /// An element that `read` fills with every update.
    fn reading(&mut self, i: usize, up: usize, read: Read) {
        let n = self.doc.add_to(up, "<div class=\"read\"></div>")[0];
        self.mfds[i].reads.push((n, read, String::new()));
    }

    fn add_keys(&mut self, i: usize, up: usize, defs: Vec<Def>) {
        for def in defs {
            let at = self.doc.add_to(up, &format!("<button class=\"key\"><span>{}</span><small></small><i></i></button>", crate::draw::esc(&def.label)))[0];
            let small = self.doc.kids(at)[1];
            self.mfds[i].keys.push(Key { at, small, def, col: None, end: false });
        }
    }

    fn all_actions(&mut self, i: usize) {
        let page = self.mfds[i].page;
        let mut groups: Vec<(String, Vec<Def>)> = vec![];
        for a in &self.offered {
            let def = go(pretty(&a.name), a.name.clone());
            let def = if a.holdable { def.hold(LET_GO) } else { def };
            match groups.iter_mut().find(|g| g.0 == a.group) {
                Some(g) => g.1.push(def),
                None => groups.push((a.group.clone(), vec![def])),
            }
        }
        if groups.is_empty() {
            self.doc.add_to(page, &empty("No actions yet. Check that Game Telemetry Actions is set to Yes in the game."));
        }
        for (name, defs) in groups {
            let short = ["spaceship_", "player_", "seat_"].iter().find_map(|p| name.strip_prefix(p)).filter(|n| !n.is_empty()).unwrap_or(&name);
            let g = self.doc.add_to(page, &format!("<h2>{}</h2><div class=\"keys\"></div>", crate::draw::esc(&pretty(short))))[1];
            self.add_keys(i, g, defs);
        }
    }

    fn know_ship(&mut self) {
        let name = ship_of(&self.s)["class_name"].as_str().unwrap_or("");
        if !self.lines.contains_key(name) {
            self.lines.insert(name.into(), ship::outline(name));
        }
    }

    fn paint(&mut self, i: usize) {
        for n in 0..self.mfds[i].reads.len() {
            let html = self.mfds[i].reads[n].1(self);
            let r = &mut self.mfds[i].reads[n];
            if html != r.2 {
                self.doc.swap(r.0, &html);
                r.2 = html;
            }
        }
        if self.mfds[i].over.is_some() {
            self.know_ship();
            self.overview(i);
        }
        self.paint_power(i);
        self.paint_mining(i);
        self.paint_own(i);
        self.paint_map(i);
        if let Some(mut l) = self.mfds[i].log.take() {
            self.paint_log(&mut l);
            self.mfds[i].log = Some(l);
        }
        let (s, d, m) = (&self.s, &mut self.doc, &self.mfds[i]);
        for k in &m.keys {
            let st = k.def.state.as_ref().map(|f| f(s));
            let off = !self.actions.contains(k.def.target(s)) || st == Some(None) || k.end && k.col.is_some_and(|c| m.power.as_ref().is_some_and(|p| p.cols[c].shut));
            d.flag(k.at, "disabled", off);
            d.class(k.at, "on", st == Some(Some(Is::On)));
            d.class(k.at, "busy", st == Some(Some(Is::Moving)));
            d.write(k.small, k.def.says(st));
        }
        if self.mfds[i].id == "WARN" {
            self.warning_keys();
        }
    }

    /* ---------- making a page fit ---------- */

    /// Spreads the keys of each group evenly over its rows, so that none is left alone on the last one.
    fn even(&mut self, within: usize) {
        self.doc.settle();
        for g in self.doc.find(within, |d, n| d.value(n, "class") == Some("keys")) {
            let keys = self.doc.kids(g);
            let n = keys.len();
            let rows = n.div_ceil((((self.doc.inside(g).0.round() + 7.) / 105.) as usize).max(1)).max(1);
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
    }

    /// Lets the page order its parts for this size. Gives how tall it became, if it knows.
    fn arrange(&mut self, i: usize, w: f32, h: f32, tall: f32) -> Option<f32> {
        if let Some(over) = self.mfds[i].over.as_ref().map(|o| o.over) {
            let beside = w >= 380. && w > tall * 0.8;
            self.doc.class(over, "wide", beside);
            self.doc.class(over, "tight", beside && w < 640.);
            self.doc.class(over, "slim", w < 520.);
            self.doc.class(over, "narrow", w < 340.);
            self.doc.class(over, "short", h == 0.);
            self.even(over);
        }
        if self.mfds[i].mining.is_some() {
            return self.arrange_mining(i, w, h);
        }
        let (board, panels) = self.mfds[i].board.clone()?;
        Some(self.pack(board, &panels, w, h))
    }

    /// Makes a page as large as fits its screen. What doesn't fit even at the smallest size is scrolled.
    fn fit(&mut self, i: usize) {
        self.doc.settle();
        let (view, page) = (self.mfds[i].view, self.mfds[i].page);
        let (w, h) = self.doc.inside(view);
        if self.mfds[i].own.is_some() {
            return self.measure_own(i);
        }
        let m = &self.mfds[i];
        let scroll = matches!(&*m.id, "ALL" | "LOG");
        if w <= 0. || !(scroll || m.over.is_some() || m.board.is_some() || m.mining.is_some()) {
            return;
        }
        let at = self.doc.scroll(view).1;
        let scale = self.doc.scale;
        let set = |f: &mut Face, z: f32, w: f32| f.doc.set(page, "style", &format!("zoom:{z};min-height:{}px;width:{}px", h / z, w / z));
        if scroll {
            let z = (w / 900.).min(h / 640.).clamp(1., 2.4);
            set(self, z, w);
            self.doc.settle();
            self.doc.measure();
            let w = self.doc.inside(view).0;
            set(self, z, w);
            self.mfds[i].zoom = z;
            return;
        }
        let fits = |f: &mut Face, z: f32| {
            f.doc.set(page, "style", &format!("zoom:1;min-height:0;flex:none;width:{}px", w / z));
            let made = f.arrange(i, w / z, h / z, h / z);
            f.doc.settle();
            made.map_or_else(|| f.doc.tall(page) / scale - 0.5, |m| m - 10.) <= h / z
        };
        let (mut low, mut high) = (if self.mfds[i].over.is_some() { 0.77 } else { 0.9 }, 3.4); // the overview loses most when part of it is out of sight
        if fits(self, low) {
            for _ in 0..6 {
                let z = (low + high) / 2.;
                if fits(self, z) { low = z } else { high = z }
            }
        } else {
            // A small window shows more of the page, as long as the keys stay large enough to press.
            low = (h / 620.).clamp(0.88, 1.);
        }
        low = (low * 100f32 + 0.001).floor() / 100.;
        let whole = fits(self, low);
        set(self, low, w);
        self.doc.settle();
        self.doc.measure();
        if !whole || self.doc.long(view).1 > scale && low <= 1. {
            // A page that scrolls loses the width of the scroll bar.
            let w = self.doc.inside(view).0;
            self.arrange(i, w / low, 0., h / low);
            set(self, low, w);
        }
        self.mfds[i].zoom = low;
        self.doc.scroll_to(view, 0., at);
    }

    fn settle(&mut self, i: usize) {
        self.doc.settle();
        self.slide(i);
        self.fit_map(i);
        let v = ship_of(&self.s);
        let m = &self.mfds[i];
        let rows = self.doc.find(m.page, |d, n| d.value(n, "class").is_some_and(|c| c.starts_with("row"))).len();
        let kind = format!("{} {} {} {} {} {} {rows} {:?}", v.is_object(), v["class_name"], self.s["weapons"].is_object(), self.s["actor"].is_object(), self.s["game"]["debug"].is_object(), self.actions_version, self.doc.inside(m.view));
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
            if self.doc.name(n) == "button" || self.doc.value(n, "data-do").is_some() {
                return (self.doc.value(n, "disabled").is_none()).then_some(n);
            }
            at = self.doc.above(n);
        }
        None
    }

    pub fn down(&mut self, id: u32, x: f32, y: f32) {
        self.gliding = None;
        self.by_finger = id != MOUSE;
        let at = self.doc.hit(x, y);
        let tile = self.under(at, "data-tile").is_some_and(|t| self.grab(t, self.under(at, "data-grip").is_some(), x, y));
        let on = self.control(at).filter(|_| !tile);
        if let Some(n) = on {
            self.doc.class(n, "tap", true);
            if self.key(n).is_some_and(|k| guarded(k.def.target(&self.s))) {
                self.doc.class(n, "arming", true);
            }
        }
        let grip = self.under(at, "data-drag").and_then(|n| {
            if self.doc.value(n, "data-slide").is_some() {
                return Some(Grip::Slide(n));
            }
            if let Some(i) = self.map_at(n) {
                self.map_finger(i, id, x, y, map::Move::Down);
                return Some(Grip::Map(i));
            }
            if let Some((i, col)) = self.track(n) {
                let held = self.doc.value(n, "aria-disabled") == Some("false");
                self.doc.class(n, "held", held);
                return Some(Grip::Track { i, col, from: self.pips(i, col), sent: 0, held, firm: false });
            }
            let i = self.mfds.iter().position(|m| self.doc.within(n, m.page))?;
            Some(Grip::Pan { i, hold: self.seek(i, x, None) })
        });
        let grip = if tile { Some(Grip::Tile) } else { grip };
        let now = Instant::now();
        self.fingers.insert(id, Finger { on, at, view: at.and_then(|n| self.doc.scroller(n)), grip, start: (x, y), last: (x, y), fast: (0., 0.), moved: false, when: now, since: now, fired: false });
    }

    /// The element with this attribute that this one is in.
    fn under(&self, mut at: Option<usize>, name: &str) -> Option<usize> {
        while let Some(n) = at {
            if self.doc.value(n, name).is_some() {
                return at;
            }
            at = self.doc.above(n);
        }
        None
    }

    fn key(&self, n: usize) -> Option<&Key> {
        self.mfds.iter().flat_map(|m| &m.keys).find(|k| k.at == n)
    }
    fn release(&mut self, n: Option<usize>) {
        if let Some(n) = n {
            self.doc.class(n, "tap", false);
            if self.doc.has_class(n, "arming") {
                self.doc.class(n, "arming", false);
                self.doc.unset(*self.doc.kids(n).last().unwrap(), "style");
            }
        }
    }

    pub fn moved(&mut self, id: u32, x: f32, y: f32) {
        let scale = self.doc.scale;
        let Some(f) = self.fingers.get_mut(&id) else { return };
        let (dx, dy) = ((x - f.start.0) / scale, (y - f.start.1) / scale);
        match f.grip {
            Some(Grip::Slide(n)) => self.slide_to(n, x, false),
            Some(Grip::Tile) => self.drag_to(x, y),
            Some(Grip::Map(i)) => self.map_finger(i, id, x, y, map::Move::On),
            Some(Grip::Pan { i, hold }) => _ = self.seek(i, x, Some(hold)),
            // The first few pixels decide between scrolling sideways and moving power up or down.
            Some(Grip::Track { i, .. }) if matches!(f.grip, Some(Grip::Track { firm: false, sent: 0, .. })) && f.view.is_some() && dx.abs() >= 10. && dx.abs() >= dy.abs() => {
                (f.grip, f.moved) = (None, true);
                self.loose(i);
                self.moved(id, x, y);
            }
            Some(Grip::Track { i, col, from, sent, held, firm }) => {
                let (by, firm) = (f.start.1 - y, firm || dy.abs() > 14.);
                let sent = if held { self.pull(i, col, from, sent, by) } else { 0 };
                self.fingers.get_mut(&id).unwrap().grip = Some(Grip::Track { i, col, from, sent, held, firm });
            }
            None => {
                let mut let_go = None;
                if !f.moved && dx.hypot(dy) > 14. {
                    f.moved = true;
                    let_go = f.on.take();
                }
                let (now, by) = (Instant::now(), (x - f.last.0, y - f.last.1));
                let ms = (now - f.since).as_secs_f32().max(0.001) * 1000.;
                if f.moved {
                    f.fast = (f.fast.0 + (by.0 / ms - f.fast.0) * 0.4, f.fast.1 + (by.1 / ms - f.fast.1) * 0.4);
                }
                (f.last, f.since) = ((x, y), now);
                let view = f.view.filter(|_| f.moved);
                self.release(let_go);
                if let Some(v) = view {
                    self.scroll_by(v, -by.0, -by.1);
                }
            }
        }
    }
    fn scroll_by(&mut self, v: usize, x: f32, y: f32) {
        let at = self.doc.scroll(v);
        self.doc.scroll_to(v, at.0 + x, at.1 + y);
        if let Some(i) = (0..self.mfds.len()).find(|&i| self.strip(i) == Some(v)) {
            self.slide(i);
        }
    }

    pub fn up(&mut self, id: u32, x: f32, y: f32) {
        if let Some(f) = self.fingers.remove(&id) {
            if let Some(Grip::Map(i)) = f.grip {
                return self.map_finger(i, id, x, y, map::Move::Up(true));
            }
            self.let_go(f, x, y);
        }
    }
    fn let_go(&mut self, f: Finger, x: f32, y: f32) -> Option<()> {
        self.release(f.on);
        let (dx, dy) = ((x - f.start.0) / self.doc.scale, (y - f.start.1) / self.doc.scale);
        match f.grip {
            Some(Grip::Track { i, col, sent, held, .. }) => {
                self.loose(i);
                if held && sent == 0 && dy.abs() < 10. {
                    self.poke(i, col, f.start.1);
                }
                return None;
            }
            Some(Grip::Slide(n)) => {
                self.slide_to(n, x, true);
                return None;
            }
            Some(Grip::Tile) => {
                self.drag_to(x, y);
                self.dropped(true);
                return None;
            }
            Some(Grip::Pan { .. } | Grip::Map(_)) => return None,
            None => {}
        }
        if f.moved || dx.hypot(dy) > 14. {
            if f.since.elapsed() < Duration::from_millis(60) {
                (self.gliding, self.glided) = (f.view.map(|v| (v, f.fast.0, f.fast.1)), Instant::now());
            }
            if dx.abs() > 70. && dx.abs() > 2. * dy.abs() && self.under(f.at, "data-pan").is_none() {
                let i = self.mfds.iter().position(|m| self.doc.within(f.at.unwrap_or(TOP), m.view))?;
                self.gliding = None;
                self.step(i, if dx < 0. { 1 } else { -1 });
            }
            return None;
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
            let long = if k.def.hold.is_some() { f.when.elapsed().as_millis() as i64 } else { 0 };
            let ask = Ask::action(target, long);
            if target == "show_location" {
                self.located = Some(Instant::now());
            }
            self.asks.push(ask);
            return None;
        }
        if self.doc.value(on, "id") == Some("gear") {
            self.settings();
            return None;
        }
        if let Some(what) = self.doc.value(on, "data-do").map(String::from) {
            self.does(on, &what);
            return None;
        }
        let i = self.mfds.iter().position(|m| self.doc.within(on, m.title) || self.doc.above(on) == self.doc.above(m.title))?;
        if on == self.mfds[i].title {
            self.ask(dialogs::Kind::Menu(i));
            return None;
        }
        let by = self.doc.value(on, "data-step").and_then(|s| s.parse().ok()).unwrap_or(1);
        self.step(i, by);
        None
    }

    fn does(&mut self, on: usize, what: &str) {
        if self.dialog_does(on, what) {
            return;
        }
        let (verb, rest) = what.split_once(' ').unwrap_or((what, ""));
        let i = self.mfds.iter().position(|m| self.doc.within(on, m.page));
        match verb {
            "type" => self.type_key(rest),
            "settings" => self.settings(),
            "demo" => self.asks.push(Ask::Post("settings".into(), json!({ "demo": true }))),
            "trips" => self.trips(),
            "sound" => self.next_sound(),
            "warnings" => self.ask(dialogs::Kind::Warnings),
            "silence" => {
                self.asks.push(Ask::Quiet);
                self.watch.silence(now_ms());
                // The hub passes it on, so that the other screens go quiet too.
                if self.actions.contains("silence_warnings") {
                    self.asks.push(Ask::action("silence_warnings", 0));
                }
                self.show_warnings();
                self.draw_all();
            }
            "own" => self.own_does(i.unwrap_or(0), rest),
            "map" => self.map_does(i.unwrap_or(0), rest),
            "write" => self.write_on_map(),
            "nudge" => self.nudge(i.unwrap_or(0), rest.parse().unwrap_or(1.)),
            "mine" => self.mining_does(i.unwrap_or(0), rest),
            "log" => {
                let i = i.unwrap_or(0);
                if let Some(mut l) = self.mfds[i].log.take() {
                    if self.log_does(&mut l.log, rest) {
                        self.doc.scroll_to(self.mfds[i].view, 0., 0.);
                    }
                    l.when = None;
                    self.mfds[i].log = Some(l);
                    self.draw_all();
                }
            }
            "power" => self.asks.push(Ask::Post("settings".into(), json!({ "power_keys": true }))),
            "fit" => {
                let (kind, ids) = rest.split_once(' ').unwrap_or((rest, ""));
                let ship = ship_of(&self.s)["class_name"].as_str().unwrap_or("").to_string();
                self.ask(dialogs::Kind::Fit(power::Fitting { ship, kind: kind.into(), ids: ids.split(',').map(Into::into).collect(), group: 0, which: None }));
            }
            _ => self.asks.push(Ask::Browser),
        }
    }

    pub fn cancel(&mut self, id: u32) {
        if let Some(f) = self.fingers.remove(&id) {
            self.release(f.on);
            match f.grip {
                Some(Grip::Track { i, .. }) => self.loose(i),
                Some(Grip::Tile) => self.dropped(false),
                Some(Grip::Map(i)) => self.map_finger(i, id, 0., 0., map::Move::Up(false)),
                _ => {}
            }
        }
    }

    pub fn wheel(&mut self, x: f32, y: f32, by: f32) {
        if let Some(i) = self.doc.hit(x, y).and_then(|n| self.map_at(n)) {
            return self.map_finger(i, MOUSE, x, y, map::Move::Wheel(by / 1.2));
        }
        let Some(v) = self.doc.hit(x, y).and_then(|n| self.doc.scroller(n)) else { return };
        let was = self.doc.scroll(v);
        // Most mice only scroll up and down, so their wheel moves the power columns sideways until the end is reached.
        if (0..self.mfds.len()).any(|i| self.strip(i) == Some(v)) {
            self.scroll_by(v, -by / 1.2, 0.);
            if self.doc.scroll(v) == was {
                let up = self.doc.above(v).and_then(|n| self.doc.scroller(n));
                up.into_iter().for_each(|v| self.scroll_by(v, 0., -by / 1.2));
            }
        } else {
            self.scroll_by(v, 0., -by / 1.2);
        }
    }

    /// Keeps something scrolling for a moment after the finger left.
    fn glide(&mut self) {
        let Some((v, x, y)) = self.gliding else { return };
        let ms = self.glided.elapsed().as_secs_f32() * 1000.;
        self.glided = Instant::now();
        let slow = (-ms / 325.).exp();
        self.gliding = (x.hypot(y) >= 0.05 * self.doc.scale).then_some((v, x * slow, y * slow));
        self.scroll_by(v, -x * ms, -y * ms);
    }

    /// Looks whether a key that needs holding has been held for long enough.
    pub fn held(&mut self) {
        self.glide();
        self.flicker();
        self.own_tick();
        self.step_maps();
        let ready: Vec<u32> = self.fingers.iter().filter(|(_, f)| !f.fired && f.when.elapsed() >= Duration::from_millis(700)).map(|f| *f.0).collect();
        for id in ready {
            let Some(on) = self.fingers[&id].on else { continue };
            if let Some(target) = self.key(on).map(|k| k.def.target(&self.s).to_string()).filter(|t| guarded(t)) {
                self.fingers.get_mut(&id).unwrap().fired = true;
                self.doc.class(on, "arming", false);
                self.asks.push(Ask::action(target, 0));
            }
        }
    }
    /// How many milliseconds may pass before `held` is called again.
    pub fn pace(&self) -> u32 {
        self.map_pace().map_or(250, |p| p.max(1)).min(self.own_pace())
    }
    fn own_pace(&self) -> u32 {
        if !self.fingers.is_empty() || self.gliding.is_some() {
            16
        } else if !self.flashing.is_empty() || self.flash.0.is_some() && self.flash.2.elapsed() < Duration::from_millis(2100) {
            80
        } else {
            250
        }
    }
    /// What flashes, and the bar in a key that has to be held.
    fn flicker(&mut self) {
        for (n, since) in std::mem::take(&mut self.flashing) {
            let t = since.elapsed().as_secs_f32();
            let on = t < 1.;
            self.doc.put(n, "opacity", if on && t % 0.5 >= 0.25 { "0.35" } else { "" });
            if on {
                self.flashing.push((n, since));
            }
        }
        if self.flash.0.is_some() {
            self.flash();
        }
        let arming: Vec<(usize, f32)> = self.fingers.values().filter(|f| !f.fired).filter_map(|f| Some((f.on?, f.when.elapsed().as_secs_f32() / 0.7))).collect();
        for (n, part) in arming {
            if self.doc.has_class(n, "arming") {
                let bar = *self.doc.kids(n).last().unwrap();
                self.doc.set(bar, "style", &format!("width:{:.0}%", part.min(1.) * 100.));
            }
        }
    }

    fn step(&mut self, i: usize, by: i32) {
        let all = self.order();
        let at = all.iter().position(|p| *p == self.mfds[i].id).unwrap_or(0) as i32;
        self.show(i, &all[(at + by).rem_euclid(all.len() as i32) as usize]);
    }
    fn show(&mut self, i: usize, id: &str) {
        self.open(i, id);
        self.paint(i);
        self.settle(i);
        if self.lone.is_some() {
            self.lone = Some(id.into());
            return;
        }
        let mut all = pages(&self.prefs);
        all[i] = id.into();
        self.keep("pages", all.into());
    }
    /// The page that belongs on each MFD.
    fn wanted(&self) -> Vec<String> {
        let mut all = pages(&self.prefs);
        if let Some(page) = &self.lone {
            all[0] = page.clone();
        }
        all
    }
    /// The page that an MFD shows.
    pub fn page(&self, i: usize) -> &str {
        &self.mfds[i].id
    }
}

fn lamp(l: &str) -> String {
    format!("<div class=\"lamp\" data-lamp=\"{l}\">{}</div>", if l == "qdrv" { "QTM".into() } else { l.to_uppercase() })
}
