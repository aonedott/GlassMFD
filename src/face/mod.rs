//! What the panel shows when it is drawn here instead of in an Edge window: the frame with its lamps and page keys, and the pages.
//! It writes the same elements as src/index.html, so the names and the order of things here are the same as there.
use crate::draw::css::Tree;
use crate::draw::{Area, Canvas, Doc, TOP};
use crate::when::now_ms;
use keys::*;
use panels::Read;
use read::*;
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

mod keys;
mod panels;
mod read;
mod ship;
pub mod warnings;

/// A file that the web pages use too. The programs hold it once, for both.
fn shared(name: &str) -> &'static str {
    #[cfg(windows)]
    return std::str::from_utf8(crate::web::built_in(name).unwrap_or(crate::web::PAGE)).unwrap_or("");
    #[cfg(not(windows))]
    if name == "/ships.js" { include_str!("../ships.js") } else { include_str!("../index.html") }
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

/// What the panel asks the program it runs in to do.
#[derive(Debug, PartialEq)]
pub enum Ask {
    Action(String, i64),
    Settings,
    Save, // the player's choices, in `prefs`
}

/// Pages that are now part of another one, so that a panel set to one of them still opens the right page.
const JOINED: [(&str, &str); 12] = [
    ("SYS", "PWR"), ("SELF", "SHIP"), ("SHLD", "SHIP"), ("DIAG", "SHIP"), ("IFCS", "FLT"), ("QTM", "FLT"), ("CONF", "FLT"), ("TGT", "WPN"), ("SCAN", "WPN"), ("COM", "CHAR"), ("CREW", "CHAR"), ("SALV", "MINE"),
];
fn known(id: &str) -> &str {
    if PAGES.iter().any(|p| p.0 == id) { id } else { JOINED.iter().find(|j| j.0 == id).map_or("FLT", |j| j.1) }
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
    over: Option<ship::Over>,
    reads: Vec<(usize, Read, String)>, // the elements that something writes, and what it wrote last
    board: Option<(usize, Vec<usize>)>, // with its panels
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

impl Face {
    pub fn new(prefs: Map<String, Value>) -> Face {
        let css = shared("/").split_once("<style>").unwrap().1.split_once("</style>").unwrap().0;
        let mut doc = Doc::new(css);
        doc.add_to(
            TOP,
            "<body><header><div class=\"ship\"><b id=\"ship\">Glasspit</b><span id=\"where\"></span></div><div class=\"lamps\" id=\"lamps\"></div><button id=\"gear\"><svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\"><path d=\"M4 7h9M19 7h1M4 17h1M11 17h9\"/><circle cx=\"16\" cy=\"7\" r=\"2.6\"/><circle cx=\"8\" cy=\"17\" r=\"2.6\"/></svg></button></header><main id=\"deck\"></main><section id=\"gate\"><div class=\"card\"><h1 id=\"gateTitle\"></h1><p id=\"gateText\"></p></div></section><div id=\"note\"></div><button id=\"warnBar\" data-do=\"silence\" hidden></button><div id=\"warnEdge\" hidden></div></body>",
        );
        let id = |n: &str| doc.by_id(n).unwrap();
        let gate = (id("gate"), id("gateTitle"), id("gateText"));
        let (ship, place, deck, note, lamps, bar, edge) = (id("ship"), id("where"), id("deck"), id("note"), id("lamps"), id("warnBar"), id("warnEdge"));
        doc.swap(lamps, &LAMPS.iter().map(|l| lamp(l)).collect::<String>());
        Face {
            doc, s: Value::Null, choice: Choice::read(&prefs), prefs, asks: vec![], now: 0, perf: vec![], perf_at: 0, watch: Default::default(), bar, edge, offered: vec![], actions: HashSet::new(), actions_version: -1, last_style: "hornet".into(), look: String::new(),
            mfds: vec![], before: None, ship, place, deck, gate, note, noted: None, lamps: vec![], fingers: HashMap::new(), lines: HashMap::new(),
        }
    }

    /// Takes in what the player chose, here or elsewhere.
    pub fn choose(&mut self, prefs: Map<String, Value>) {
        if prefs != self.prefs {
            let same = pages(&self.prefs) == pages(&prefs);
            self.prefs = prefs;
            self.chosen(!same);
        }
    }
    fn chosen(&mut self, again: bool) {
        let c = Choice::read(&self.prefs);
        if c != self.choice || again {
            self.choice = c;
            self.before = None;
            self.header();
            self.layout();
        }
    }
    fn keep(&mut self, name: &str, value: Value) {
        self.prefs.insert(name.into(), value);
        self.asks.push(Ask::Save);
    }

    /// What there is to do for the panel since it was last asked.
    pub fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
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
            if self.mfds[i].id == "ALL" {
                self.open(i, "ALL");
            }
        }
        self.draw_all();
    }

    /// Takes in what the hub just sent out.
    pub fn update(&mut self, s: Value) {
        self.s = s;
        self.now = now_ms();
        let link = &self.s["link"];
        let live = link["status"] == "live";
        self.doc.class(self.gate.0, "show", !live);
        if !live {
            let title = match link["status"].as_str() { Some("setup") => "Connect to Star Citizen", Some("denied") => "Passphrase refused", Some("offline") => "Waiting for Star Citizen", _ => "Connecting" };
            self.doc.write(self.gate.1, title);
            self.doc.write(self.gate.2, link["message"].as_str().unwrap_or(""));
        }
        if let Some(fps) = self.s["game"]["debug"]["fps"].as_f64().filter(|_| self.now - self.perf_at >= 1000) {
            self.perf_at = self.now;
            self.perf.push(fps);
            if self.perf.len() > 120 {
                self.perf.remove(0);
            }
        }
        if live {
            self.watch.update(&self.s, &warnings::Set::read(&self.prefs), self.now);
        } else {
            self.watch.clear();
        }
        self.header();
        self.show_warnings();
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
                let m = Mfd { view: get("view"), page: get("page"), tabs: get("tabs"), title: get("title"), id: String::new(), keys: vec![], over: None, reads: vec![], board: None, fitted: String::new(), checked: Instant::now(), zoom: 1. };
                self.mfds.push(m);
                let id = pages(&self.prefs)[i].clone();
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
        (m.keys, m.over, m.reads, m.board) = (vec![], None, vec![], None);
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
        } else if id == "ALL" {
            self.all_actions(i);
        } else {
            d.add_to(page, "<p class=\"empty\">This page isn't drawn without Edge yet.</p>");
        }
        let (d, m) = (&mut self.doc, &self.mfds[i]);
        let title = PAGES.iter().find(|p| p.0 == id).unwrap().1;
        d.write(m.title, title);
        for t in d.kids(m.tabs) {
            let now = d.value(t, "data-page") == Some(id);
            d.set(t, "aria-pressed", if now { "true" } else { "false" });
        }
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
            self.mfds[i].keys.push(Key { at, small, def });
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

    fn paint(&mut self, i: usize) {
        for n in 0..self.mfds[i].reads.len() {
            let html = self.mfds[i].reads[n].1(self);
            let r = &mut self.mfds[i].reads[n];
            if html != r.2 {
                self.doc.swap(r.0, &html);
                r.2 = html;
            }
        }
        let s = &self.s;
        if self.mfds[i].over.is_some() {
            let name = ship_of(s)["class_name"].as_str().unwrap_or("");
            if !self.lines.contains_key(name) {
                self.lines.insert(name.into(), ship::outline(name));
            }
            self.overview(i);
        }
        let (s, d, m) = (&self.s, &mut self.doc, &self.mfds[i]);
        for k in &m.keys {
            let st = k.def.state.as_ref().map(|f| f(s));
            let off = !self.actions.contains(k.def.target(s)) || st == Some(None);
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
    fn arrange(&mut self, i: usize, w: f32, h: f32) -> Option<f32> {
        if let Some(over) = self.mfds[i].over.as_ref().map(|o| o.over) {
            self.doc.class(over, "wide", w >= 640. && w > h * 0.85);
            self.doc.class(over, "narrow", w < 340.);
            self.doc.class(over, "short", h == 0.);
            self.even(over);
        }
        let (board, panels) = self.mfds[i].board.clone()?;
        Some(self.pack(board, &panels, w, h))
    }

    /// Makes a page as large as fits its screen. What doesn't fit even at the smallest size is scrolled.
    fn fit(&mut self, i: usize) {
        self.doc.settle();
        let (view, page) = (self.mfds[i].view, self.mfds[i].page);
        let (w, h) = self.doc.inside(view);
        let m = &self.mfds[i];
        let scroll = matches!(&*m.id, "ALL" | "LOG");
        if w <= 0. || !(scroll || m.over.is_some() || m.board.is_some()) {
            return;
        }
        let at = self.doc.scroll(view).1;
        let scale = self.doc.scale;
        let set = |f: &mut Face, z: f32, w: f32| f.doc.set(page, "style", &format!("zoom:{z};min-height:{}px;width:{}px", h / z, w / z));
        if scroll {
            let z = (w / 900.).min(h / 640.).clamp(1., 2.4);
            set(self, z, w);
            self.mfds[i].zoom = z;
            return;
        }
        let fits = |f: &mut Face, z: f32| {
            f.doc.set(page, "style", &format!("zoom:1;min-height:0;flex:none;width:{}px", w / z));
            let made = f.arrange(i, w / z, h / z);
            f.doc.settle();
            made.map_or_else(|| f.doc.tall(page) / scale - 0.5, |m| m - 10.) <= h / z
        };
        let (mut low, mut high) = (if self.mfds[i].over.is_some() { 0.8 } else { 0.9 }, 3.4); // the overview loses most when part of it is out of sight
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
        set(self, low, w);
        self.doc.settle();
        self.doc.measure();
        if self.doc.long(view).1 > scale && low <= 1. {
            // A page that scrolls loses the width of the scroll bar.
            let w = self.doc.inside(view).0;
            self.arrange(i, w, 0.);
            set(self, 1., w);
        }
        self.mfds[i].zoom = low;
        self.doc.scroll_to(view, 0., at);
    }

    fn settle(&mut self, i: usize) {
        let v = ship_of(&self.s);
        self.doc.settle();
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

    pub fn up(&mut self, id: u32, x: f32, y: f32) {
        if let Some(f) = self.fingers.remove(&id) {
            self.let_go(f, x, y);
        }
    }
    fn let_go(&mut self, f: Finger, x: f32, y: f32) -> Option<()> {
        self.release(f.on);
        let (dx, dy) = ((x - f.start.0) / self.doc.scale, (y - f.start.1) / self.doc.scale);
        if dx.abs() > 70. && dx.abs() > 2. * dy.abs() {
            let i = self.mfds.iter().position(|m| Some(m.view) == f.view)?;
            self.step(i, if dx < 0. { 1 } else { -1 });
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
            let ask = Ask::Action(target.into(), long);
            self.asks.push(ask);
            return None;
        }
        if self.doc.value(on, "id") == Some("gear") {
            self.asks.push(Ask::Settings);
            return None;
        }
        if let Some(what) = self.doc.value(on, "data-do").map(String::from) {
            self.does(&what);
            return None;
        }
        let i = self.mfds.iter().position(|m| self.doc.within(on, m.title) || self.doc.within(on, m.tabs) || self.doc.above(on) == self.doc.above(m.title))?;
        if let Some(id) = self.doc.value(on, "data-page").map(String::from) {
            self.show(i, &id);
            return None;
        }
        let by = self.doc.value(on, "data-step").and_then(|s| s.parse().ok()).unwrap_or(1);
        self.step(i, by);
        None
    }

    fn does(&mut self, what: &str) {
        match what {
            "silence" => {
                self.watch.silence(now_ms());
                // The hub passes it on, so that the other screens go quiet too.
                if self.actions.contains("silence_warnings") {
                    self.asks.push(Ask::Action("silence_warnings".into(), 0));
                }
                self.show_warnings();
                self.draw_all();
            }
            _ => self.asks.push(Ask::Settings),
        }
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
    pub fn held(&mut self) {
        let ready: Vec<u32> = self.fingers.iter().filter(|(_, f)| !f.fired && f.when.elapsed() >= Duration::from_millis(700)).map(|f| *f.0).collect();
        for id in ready {
            let Some(on) = self.fingers[&id].on else { continue };
            if let Some(target) = self.key(on).map(|k| k.def.target(&self.s).to_string()).filter(|t| guarded(t)) {
                self.fingers.get_mut(&id).unwrap().fired = true;
                self.doc.class(on, "arming", false);
                self.asks.push(Ask::Action(target, 0));
            }
        }
    }
    pub fn holding(&self) -> bool {
        !self.fingers.is_empty()
    }
    pub fn tell(&mut self, text: &str) {
        self.say(text);
    }

    fn step(&mut self, i: usize, by: i32) {
        let at = PAGES.iter().position(|p| p.0 == self.mfds[i].id).unwrap_or(0) as i32;
        self.show(i, PAGES[(at + by).rem_euclid(PAGES.len() as i32) as usize].0);
    }
    fn show(&mut self, i: usize, id: &str) {
        self.open(i, id);
        self.paint(i);
        self.settle(i);
        let mut all = pages(&self.prefs);
        all[i] = id.into();
        self.keep("pages", all.into());
    }
    /// The page that an MFD shows.
    pub fn page(&self, i: usize) -> &str {
        &self.mfds[i].id
    }
}

fn lamp(l: &str) -> String {
    format!("<div class=\"lamp\" data-lamp=\"{l}\">{}</div>", if l == "qdrv" { "QTM".into() } else { l.to_uppercase() })
}
