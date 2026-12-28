//! The Power page, laid out like the game's own Power Management screen: a column of pips for each system, in the game's order. The game
//! sends on or off for each system and no pips, so the lit ones are an estimate: a starting split worked out from the ship's parts, plus
//! the moves made from here. Each move is one press of the game's own power key, and the hub keeps the count so that every screen agrees.
use super::keys::*;
use super::parts::{self, Column, From, Slot, Stats};
use super::read::*;
use super::{Ask, Face, ship};
use crate::draw::esc;
use serde_json::{Map, Value, json};

/// Name, and which switch of the ship's power belongs to it.
fn system(kind: &str) -> (&'static str, Option<&'static str>) {
    match kind {
        "weapons" => ("Weapons", Some("weapons")),
        "engines" => ("Thrusters", Some("engines")),
        "shields" => ("Shields", Some("shield_generators")),
        "quantum" => ("Quantum", None),
        "radar" => ("Radar", Some("sensors")),
        "life" => ("Life support", Some("life_support")),
        "cooler" => ("Cooler", Some("coolers")),
        "tractor" => ("Tractor beam", None),
        "tow" => ("Tow beam", None),
        "mining" => ("Mining laser", None),
        "salvage" => ("Salvage", None),
        _ => ("Quantum snare", None),
    }
}
/// What the parts of a kind are called.
fn gear_name(kind: &str) -> (&'static str, &'static str) {
    match kind {
        "plant" => ("Power plant", "power plants"),
        "weapons" => ("Weapons", "guns"),
        "shields" => ("Shields", "shield generators"),
        "quantum" => ("Quantum drive", "quantum drives"),
        "radar" => ("Radar", "radars"),
        "life" => ("Life support", "life support units"),
        "cooler" => ("Cooler", "coolers"),
        "tractor" => ("Tractor beam", "tractor beams"),
        "tow" => ("Tow beam", "tow beams"),
        "mining" => ("Mining laser", "mining lasers"),
        "salvage" => ("Salvage", "salvage heads"),
        "snare" => ("Quantum snare", "quantum snares"),
        _ => ("Thrusters", "flight blades"),
    }
}
const BLADES: [(&str, &str, &str); 3] = [("", "Standard blade", "Stock"), ("TSB", "TSB blade", "Higher top speed"), ("PHB", "PHB blade", "More precise handling")];

fn icon(name: &str) -> String {
    let d = match name {
        "weapons" => "M5 20v-9l2-5 2 5v9zM10.5 20v-9l2-5 2 5v9zM16 20v-9l2-5 2 5v9z",
        "engines" => "M4 5l6 7-6 7M10 5l6 7-6 7M16 5l5 7-5 7",
        "shields" => "M12 3l8 3v6c0 5-4 8-8 9-4-1-8-4-8-9V6zM12 7v10M12 7l4 2v3c0 3-2 4-4 5",
        "quantum" => "M12 12m-1.6 0a1.6 1.6 0 1 0 3.2 0a1.6 1.6 0 1 0-3.2 0M12 3c3 0 4 5 4 9s-1 9-4 9-4-5-4-9 1-9 4-9zM4.2 7.5c1.5-2.600 6.300-1 9.800 1s7.200 5.400 5.800 8-6.300 1-9.800-1-7.200-5.400-5.800-8z",
        "radar" => "M6 18a1 1 0 1 0 .1 0M5 12a7 7 0 0 1 7 7M5 8a11 11 0 0 1 11 11M5 4a15 15 0 0 1 15 15",
        "life" => "M12 20C5 15 3 12 3 8.500A4.500 4.500 0 0 1 12 7a4.500 4.500 0 0 1 9 1.500c0 3.500-2 6.500-9 11.500zM5 12h4l2-3 2 5 2-2h4",
        "cooler" => "M12 12c-1-4 0-8 3-8s3 5-3 8zM12 12c4-1 8 0 8 3s-5 3-8-3zM12 12c1 4 0 8-3 8s-3-5 3-8zM12 12c-4 1-8 0-8-3s5-3 8 3z",
        "ir" => "M7 4c-3 4 3 8 0 16M12 4c-3 4 3 8 0 16M17 4c-3 4 3 8 0 16",
        "em" => "M14 3L6 13h5l-1 8 8-11h-5z",
        "cs" => "M2 12l10-6 10 6-10 6zM8 12l4-2.500 4 2.500-4 2.500z",
        "plant" => "M7 4h10v16H7zM4 7v10M20 7v10M13 7l-3 5h4l-3 5",
        _ => "M4 6h5v12H4M9 9l11-4M9 12h11M9 15l11 4",
    };
    format!("<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linejoin=\"round\"><path d=\"{d}\"/></svg>")
}

pub struct Power {
    pub root: usize,
    strip: usize,
    cols_el: usize,
    pan: usize,
    signs: usize,
    out: usize,
    gives: usize,
    tell: usize,
    pub cols: Vec<Col>,
    built: String, // for which ship, parts and guns the columns were made
    fit: Fit,
}

#[derive(Default)]
struct Fit {
    line: Option<Value>,
    slots: Vec<Slot>,
    stats: Option<Stats>,
}

pub struct Col {
    c: Column,
    el: usize,
    pub track: usize,
    bits: Vec<usize>, // from the bottom
    mark: usize,
    say: Option<usize>,
    pub at: i64,
    pub shut: bool,
    was: String,
}

fn ready(f: &Face) -> bool {
    f.actions.contains("power_reset")
}

pub fn main_keys() -> [Def; 4] {
    let p = |what: &'static str| move |s: &Value| on(&ship_of(s)["power"][what]);
    [
        sw("Main power", p("powerplants"), "v_power_set_on", "v_power_set_off"),
        sw("Weapons", p("weapons"), "v_power_set_weapons_on", "v_power_set_weapons_off"),
        sw("Thrusters", p("engines"), "v_power_set_thrusters_on", "v_power_set_thrusters_off"),
        sw("Shields", p("shield_generators"), "v_power_set_shields_on", "v_power_set_shields_off"),
    ]
}

/// The name that stands under a column: the part, how many there are of it, or that they differ.
fn part_name(slots: &[&Slot], parts: &parts::Parts) -> String {
    let names: Vec<&str> = slots.iter().filter_map(|s| Some(&*parts.get(s)?.name)).collect();
    let n = names.len();
    match names.first() {
        None => "Nothing fitted".into(),
        Some(first) if names.iter().any(|x| x != first) => format!("{n}{}", if slots[0].kind == "weapons" { " guns" } else { " fitted" }),
        Some(first) if n > 1 => format!("{n} × {first}"),
        Some(first) => first.to_string(),
    }
}

fn dropdown(kind: &str, ids: &[String], text: &str, can: bool, mine: bool) -> String {
    if !can {
        return format!("<span class=\"part\">{}</span>", if kind == "engines" { String::new() } else { esc(text) });
    }
    format!(
        "<button class=\"part{}\" data-do=\"fit {kind} {}\"><span>{}</span><svg viewBox=\"0 0 12 8\"><path d=\"M1 1.500l5 5 5-5\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.800\"/></svg></button>",
        if mine { " mine" } else { "" }, ids.join(","), esc(text)
    )
}

impl Fit {
    fn hang(&self, kind: &str, slots: &[&Slot], parts: &parts::Parts) -> String {
        if slots.is_empty() || self.line.is_none() {
            return String::new();
        }
        let ids: Vec<String> = slots.iter().map(|s| s.id.clone()).collect();
        dropdown(kind, &ids, &part_name(slots, parts), slots.iter().any(|s| s.options(parts).len() > 1), slots.iter().any(|s| s.from == From::Pick))
    }
}

impl Face {
    pub(super) fn power_in(&mut self, i: usize, page: usize) {
        self.parts.get_or_insert_with(|| parts::Parts::read().into());
        let arrow = |d: &str| format!("<svg viewBox=\"0 0 8 12\"><path d=\"{d}\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.800\"/></svg>");
        let html = format!(
            "<div class=\"power\"><div class=\"pw\"><div class=\"signs\"></div><div class=\"plant\"><h2>{}Output</h2><p class=\"out\"></p><div class=\"gives\"></div></div><div class=\"strip2\"><div class=\"cols\"></div></div><div class=\"pan\" data-pan><button class=\"nudge\" data-do=\"nudge -1\">{}</button><div data-drag><b></b></div><button class=\"nudge\" data-do=\"nudge 1\">{}</button></div><div class=\"tell\"></div><div class=\"keys\"></div></div></div>",
            icon("plant"), arrow("M6.500 1l-5 5 5 5"), arrow("M1.500 1l5 5-5 5")
        );
        let root = self.doc.add_to(page, &html)[0];
        let q = |c: &str| self.doc.by_class(root, c).unwrap();
        let p = Power { root, strip: q("strip2"), cols_el: q("cols"), pan: q("pan"), signs: q("signs"), out: q("out"), gives: q("gives"), tell: q("tell"), cols: vec![], built: String::new(), fit: Fit::default() };
        let keys = q("keys");
        let [main, ..] = main_keys();
        let mut defs = vec![main, go("Reset pips", "power_reset"), go("Flight ready", "v_flightready"), scm(), nav(), go("Open doors", "v_open_all_doors"), go("Close doors", "v_close_all_doors"), go("Lock doors", "v_lock_all_doors"), go("Unlock doors", "v_unlock_all_doors")];
        // Any other power action that this ship or game version offers.
        let has = |n: &str| n == "v_flightready" || main_keys().iter().any(|k| k.on == n || k.off.as_deref() == Some(n));
        for a in self.offered.iter().filter(|a| a.group == "spaceship_power" && !has(&a.name)) {
            let def = go(pretty(&a.name), a.name.clone());
            defs.push(if a.holdable { def.hold(LET_GO) } else { def });
        }
        self.mfds[i].power = Some(p);
        self.add_keys(i, keys, defs);
    }
    pub(super) fn open_power(&mut self, i: usize) {
        self.power_in(i, self.mfds[i].page);
        self.reading(i, self.mfds[i].page, |f| {
            if !ship_of(&f.s).is_object() {
                empty("Take a pilot seat to see this page.")
            } else if ship_of(&f.s)["power"].is_object() {
                String::new()
            } else {
                empty("No power data for this vehicle.")
            }
        });
    }

    /// The names of the guns, from the game. It leaves them out for some seats, so the last ones of this ship stay.
    pub(super) fn follow_guns(&mut self) {
        let name = ship_of(&self.s)["class_name"].as_str().unwrap_or("");
        if self.guns.0 != name {
            self.guns = (name.into(), vec![]);
        }
        let w = list(&self.s["weapons"]["weapons"]);
        if !w.is_empty() {
            let mut names: Vec<String> = w.iter().map(|g| g["name"].as_str().unwrap_or("").into()).collect();
            names.sort();
            self.guns.1 = names;
        }
    }

    fn picks(&self) -> Map<String, Value> {
        let name = ship_of(&self.s)["class_name"].as_str().unwrap_or("");
        self.fitted[name].as_object().cloned().unwrap_or_default()
    }

    fn fits(&self) -> Fit {
        let parts = self.parts.as_ref().unwrap();
        let line = ship::closest("/power.js", ship_of(&self.s)["class_name"].as_str().unwrap_or("")).map(|mut l| l.remove(1));
        let slots = line.as_ref().map_or(vec![], |l| parts::mounts(l, &self.picks(), &self.guns.1, parts));
        let stats = line.as_ref().map(|l| parts::loadout(l, &slots, parts));
        Fit { line, slots, stats }
    }

    fn build_power(&mut self, i: usize) {
        let fit = self.fits();
        let parts = self.parts.clone().unwrap();
        let mut p = self.mfds[i].power.take().unwrap();
        let all = parts::columns(fit.stats.as_ref());
        let of = |kind: &str| fit.slots.iter().filter(|s| s.kind == kind).collect::<Vec<_>>();
        let plants: Vec<&Slot> = of("plant").into_iter().filter(|s| s.part.or(s.stock).is_some() || of("plant").len() < 4).collect();
        let gives = if fit.line.is_some() { format!("{}<small>Power plant{}</small>", fit.hang("plant", &plants, &parts), if plants.len() > 1 { "s" } else { "" }) } else { String::new() };
        let most = all.iter().map(|c| c.rungs.iter().map(|r| r.0).sum::<i64>()).max().unwrap_or(0);
        self.mfds[i].keys.retain(|k| k.col.is_none());
        self.doc.swap(p.gives, &gives);
        self.doc.swap(p.cols_el, "");
        self.doc.set(p.cols_el, "style", &format!("--k:{}", all.len()));
        p.cols.clear();
        let mut met = (0, 0); // coolers and life support units before this one, as each has a column of its own
        for (n, c) in all.into_iter().enumerate() {
            let (name, _) = system(c.kind);
            let slots = match c.kind {
                "cooler" | "life" => {
                    let k = if c.kind == "life" { &mut met.0 } else { &mut met.1 };
                    *k += 1;
                    of(c.kind).into_iter().filter(|s| s.part.or(s.stock).is_some()).nth(*k - 1).into_iter().collect()
                }
                k => of(k),
            };
            let part = if c.kind == "engines" {
                let blades = fit.line.as_ref().map_or(0, |l| l[2][2].as_i64().unwrap_or(0));
                let pick = self.picks().get("engines0").and_then(Value::as_str).unwrap_or("").to_string();
                let text = BLADES.iter().find(|b| b.0 == pick).unwrap_or(&BLADES[0]).1;
                if fit.line.is_some() { dropdown("engines", &["engines0".into()], text, blades != 0, !pick.is_empty()) } else { String::new() }
            } else {
                fit.hang(c.kind, &slots, &parts)
            };
            let rungs: String = c.rungs.iter().rev().map(|&(n, spare)| format!("<i style=\"--p:{n}\" class=\"{}\">{}</i>", if spare { "spare" } else { "" }, "<s></s>".repeat(n.max(1) as usize - 1))).collect();
            let face = format!("{}<span>{name}</span>", icon(c.kind));
            let adjust = matches!(&*c.id, "weapons" | "engines" | "shields");
            let under = if adjust { format!("<button class=\"key face\">{face}<small></small><i></i></button><div class=\"ends\"></div>") } else { format!("<div class=\"face\">{face}</div><small class=\"state\"></small>") };
            let html = format!("<div class=\"col\"><div class=\"track\" style=\"--n:{most}\"{}>{rungs}<u></u><div class=\"lock\"><svg viewBox=\"0 0 24 24\"><path d=\"M12 3L2 20h20zM13 8l-4 6h3l-1 4 4-6h-3z\"/></svg></div></div>{under}{part}</div>", if adjust { " data-drag" } else { "" });
            let el = self.doc.add_to(p.cols_el, &html)[0];
            let track = self.doc.kids(el)[0];
            let inside = self.doc.kids(track);
            let bits: Vec<usize> = inside.iter().copied().filter(|&n| self.doc.name(n) == "i").rev().collect();
            let mark = inside.iter().copied().find(|&n| self.doc.name(n) == "u").unwrap();
            if adjust {
                let (at, ends) = (self.doc.kids(el)[1], self.doc.kids(el)[2]);
                let def = main_keys().into_iter().find(|k| k.label == name).unwrap();
                let small = self.doc.kids(at)[2];
                self.mfds[i].keys.push(Key { at, small, def, col: Some(n), end: false });
                for (label, how) in [("Min", "min"), ("Max", "max")] {
                    self.add_keys(i, ends, vec![go(label, format!("power_{}_{how}", c.id))]);
                    let k = self.mfds[i].keys.last_mut().unwrap();
                    (k.col, k.end) = (Some(n), true);
                }
            }
            let say = self.doc.by_class(el, "state");
            p.cols.push(Col { c, el, track, bits, mark, say, at: 0, shut: false, was: String::new() });
        }
        p.fit = fit;
        self.mfds[i].power = Some(p);
    }

    pub(super) fn paint_power(&mut self, i: usize) {
        let Some(root) = self.mfds[i].power.as_ref().map(|p| p.root) else { return };
        let on = ship_of(&self.s)["power"].is_object();
        self.doc.flag(root, "hidden", !on);
        if !on {
            return;
        }
        let v = ship_of(&self.s);
        let now = format!("{} {} {:?}", v["class_name"], Value::Object(self.picks()), self.guns.1);
        if now != self.mfds[i].power.as_ref().unwrap().built {
            self.build_power(i);
            self.mfds[i].power.as_mut().unwrap().built = now;
        }
        let (v, ready) = (ship_of(&self.s), ready(self));
        let mut p = self.mfds[i].power.take().unwrap();
        let d = &mut self.doc;
        let (nav, power) = (v["master_mode"]["mode"] == 1, &v["power"]);
        let dead = power["powerplants"] == false;
        let locked: Vec<bool> = p.cols.iter().map(|c| match c.c.kind { "quantum" => !nav, "shields" => nav, _ => false }).collect();
        let off: Vec<bool> = p.cols.iter().map(|c| dead || system(c.c.kind).1.is_some_and(|k| power[k] == false)).collect();
        let cols: Vec<Column> = p.cols.iter().map(|c| c.c.clone()).collect();
        let stats = p.fit.stats.as_ref();
        let (at, free) = parts::split(stats, &cols, &locked, &off, &self.s["power_moves"]);
        for (n, c) in p.cols.iter_mut().enumerate() {
            (c.shut, c.at) = (locked[n] || off[n], at[n]);
            let now = format!("{} {} {} {ready}", c.at, locked[n], off[n]);
            if c.was == now {
                continue;
            }
            c.was = now;
            let mut up = 0;
            for (b, r) in c.bits.iter().zip(&c.c.rungs) {
                up += r.0;
                d.class(*b, "lit", !c.shut && up <= c.at);
            }
            d.put(c.mark, "--at", &c.at.to_string());
            d.class(c.el, "shut", c.shut);
            d.class(c.el, "locked", locked[n] && !dead);
            d.set(c.track, "aria-disabled", if c.shut || !ready { "true" } else { "false" });
            if let Some(say) = c.say {
                let text = if stats.is_some() && c.c.cap == 0 {
                    "Empty".into()
                } else if off[n] {
                    "Off".into()
                } else if locked[n] {
                    if nav { "SCM only" } else { "NAV only" }.into()
                } else if stats.is_some() {
                    format!("{} of {}", c.at, c.c.cap)
                } else {
                    "On".into()
                };
                d.write(say, &text);
            }
        }
        let kilo = |v: f64| if v != 0. { format!("{:.1}K", v / 1000.) } else { "--".into() };
        d.swap(p.signs, &stats.map_or(String::new(), |s| {
            let n = if nav { 2 } else { 0 };
            [("ir", "IR", s.signs[n]), ("em", "EM", s.signs[n + 1]), ("cs", "CS", s.signs[4])].map(|(i, n, v)| format!("<div>{}<b>{}</b><small>{n} max</small></div>", icon(i), kilo(v))).concat()
        }));
        d.swap(p.out, &match stats {
            Some(s) if !dead => format!("<b>{free}</b> / {}<small>pips free</small>", s.total),
            _ => format!("<b>{}</b>", if dead { "Offline" } else { "Online" }),
        });
        let mut note = match stats {
            None => "There are no power figures for this ship yet, so the bars only count the moves made here. ".to_string(),
            Some(_) => format!("Pips are an estimate for the parts shown{}, plus the moves made here. Fitted something else? Pick it under its column. ", if p.fit.slots.iter().any(|s| s.from == From::Game) { ", with the guns the game names" } else { "" }),
        };
        note += if ready {
            "Drag a column to move power."
        } else if self.at_hub {
            "To move power from here, let the hub press the game’s keys, F5 to F8."
        } else {
            "To move power from here, turn on <b>Power priority keys</b> in the hub settings on the gaming PC."
        };
        let turn = if !ready && self.at_hub { "<button class=\"act\" data-do=\"power keys\">Turn on power keys</button>" } else { "" };
        d.swap(p.tell, &format!("<p class=\"hint\">{note}</p>{turn}"));
        self.mfds[i].power = Some(p);
    }

    /// Shows how much of the columns is out of sight, once their places are known.
    pub(super) fn slide(&mut self, i: usize) {
        let Some(p) = &self.mfds[i].power else { return };
        let (strip, pan) = (p.strip, p.pan);
        let (all, shown) = (self.doc.wide(p.cols_el), self.doc.wide(strip));
        let more = all - shown > 2.;
        self.doc.class(pan, "on", more);
        self.doc.flag(strip, "data-pan", more);
        if !more {
            return;
        }
        let at = self.doc.scroll(strip).0;
        let kids = self.doc.kids(pan);
        let b = self.doc.kids(kids[1])[0];
        self.doc.set(b, "style", &format!("width:{:.2}%;left:{:.2}%", shown / all * 100., at / all * 100.));
        self.doc.flag(kids[0], "disabled", at < 2.);
        self.doc.flag(kids[2], "disabled", at > all - shown - 2.);
    }
    pub(super) fn nudge(&mut self, i: usize, by: f32) {
        let Some(strip) = self.mfds[i].power.as_ref().map(|p| p.strip) else { return };
        let to = self.doc.scroll(strip).0 + by * self.doc.wide(strip) * 0.7;
        self.doc.scroll_to(strip, to, 0.);
        self.slide(i);
    }
    /// A finger on the bar under the columns. `hold` is where it has hold of the thumb.
    pub(super) fn seek(&mut self, i: usize, x: f32, hold: Option<f32>) -> f32 {
        let Some(p) = &self.mfds[i].power else { return 0. };
        let (strip, all) = (p.strip, self.doc.wide(p.cols_el));
        let bar = self.doc.kids(p.pan)[1];
        let (r, b) = (self.doc.place(bar), self.doc.place(self.doc.kids(bar)[0]));
        let hold = hold.unwrap_or(if x >= b.x && x <= b.x + b.w { x - b.x } else { b.w / 2. });
        self.doc.scroll_to(strip, (x - r.x - hold) / r.w * all, 0.);
        self.slide(i);
        hold
    }

    /// The column that is dragged by this element.
    pub(super) fn track(&self, n: usize) -> Option<(usize, usize)> {
        self.mfds.iter().enumerate().find_map(|(i, m)| Some((i, m.power.as_ref()?.cols.iter().position(|c| c.track == n)?)))
    }
    pub(super) fn strip(&self, i: usize) -> Option<usize> {
        self.mfds[i].power.as_ref().map(|p| p.strip)
    }
    pub(super) fn pips(&self, i: usize, col: usize) -> i64 {
        self.mfds[i].power.as_ref().unwrap().cols[col].at
    }
    /// No finger holds a column any more.
    pub(super) fn loose(&mut self, i: usize) {
        for c in self.mfds[i].power.iter().flat_map(|p| &p.cols) {
            self.doc.class(c.track, "held", false);
        }
    }
    fn can(&self, i: usize, col: usize, n: i64) -> bool {
        let c = &self.mfds[i].power.as_ref().unwrap().cols[col];
        ready(self) && !c.shut && n >= c.c.least && n <= c.c.cap
    }
    fn press(&mut self, i: usize, col: usize, up: bool) {
        let name = format!("power_{}_{}", self.mfds[i].power.as_ref().unwrap().cols[col].c.id, if up { "up" } else { "down" });
        // One after the other, as each is a press of a key in the game.
        if self.presses.len() < 8 {
            self.presses.push_back(name.clone());
            if self.presses.len() == 1 {
                self.asks.push(Ask::action(name, 0));
            }
        }
    }
    /// How far a drag of `by` pixels moved this column, after it had been moved by `sent` already.
    pub(super) fn pull(&mut self, i: usize, col: usize, from: i64, mut sent: i64, by: f32) -> i64 {
        let c = &self.mfds[i].power.as_ref().unwrap().cols[col];
        let notch = c.bits.last().map_or(0., |b| self.doc.place(*b).h).max(16. * self.doc.scale);
        let to = (by / notch) as i64;
        while sent != to {
            let next = sent + (to - sent).signum();
            if !self.can(i, col, from + next) {
                break;
            }
            self.press(i, col, next > sent);
            sent = next;
        }
        sent
    }
    pub(super) fn poke(&mut self, i: usize, col: usize, y: f32) {
        let c = &self.mfds[i].power.as_ref().unwrap().cols[col];
        let (at, up) = (c.at, y < self.doc.place(c.mark).y);
        if self.can(i, col, at + if up { 1 } else { -1 }) {
            self.press(i, col, up);
        }
    }

    /* ---------- choosing the parts ---------- */

    /// Saves the picks for the ship being flown on the hub. A slot without a value goes back to stock.
    fn refit(&mut self, change: Vec<(String, Option<String>)>) {
        let ship = ship_of(&self.s)["class_name"].as_str().unwrap_or("").to_string();
        let mut all = self.picks();
        for (k, v) in change {
            match v {
                Some(v) => _ = all.insert(k, v.into()),
                None => _ = all.remove(&k),
            }
        }
        if !self.fitted.is_object() {
            self.fitted = json!({});
        }
        self.fitted[&ship] = all.clone().into();
        self.asks.push(Ask::Post("loadout".into(), json!({ "ship": ship, "fit": all })));
        self.draw_all();
    }

    pub(super) fn fitting(&self, f: &Fitting) -> Option<String> {
        let parts = self.parts.clone()?;
        let picks = self.picks();
        if ship_of(&self.s)["class_name"].as_str()? != f.ship {
            return None;
        }
        let head = |title: &str| format!("<div class=\"heads\"><h1>{title}</h1><button class=\"act\" data-do=\"close\">Close</button></div>");
        let (title, many) = gear_name(&f.kind);
        let button = |what: String, html: String, on: Option<bool>| format!("<button class=\"act\" data-do=\"{what}\"{}>{html}</button>", on.map_or(String::new(), |o| format!(" aria-pressed=\"{o}\"")));
        let undo = |mine: usize| {
            let a = if mine > 0 { button("undo mine".into(), format!("Undo my {many}"), None) } else { String::new() };
            let b = if picks.len() > mine { button("undo all".into(), "Undo all my picks for this ship".into(), None) } else { String::new() };
            format!("<div class=\"acts\">{a}{b}</div>")
        };
        if f.kind == "engines" {
            let line = self.fits().line?;
            let (blades, pick) = (line[2][2].as_i64()?, picks.get("engines0").and_then(Value::as_str).unwrap_or(""));
            let list: String = BLADES.iter().enumerate().filter(|(i, _)| *i == 0 || blades & *i as i64 != 0).map(|(_, b)| button(format!("part {}", b.0), format!("{}<small>{}</small>", b.1, b.2), Some(b.0 == pick))).collect();
            let now = BLADES.iter().find(|b| b.0 == pick).unwrap_or(&BLADES[0]).1;
            let hint = format!("Pick what you have fitted. All blades take the same power. This only changes the figures here, not your ship. Now: {now} (stock).").replace(if pick.is_empty() { "\0" } else { " (stock)" }, "");
            return Some(format!("<div class=\"top\">{}<p class=\"hint\">{hint}</p></div><div class=\"stack\"><div class=\"pick\">{list}</div>{}</div>", head(title), undo(!pick.is_empty() as usize)));
        }
        let fit = self.fits();
        let all: Vec<&Slot> = fit.slots.iter().filter(|s| f.ids.contains(&s.id)).collect();
        let sets = sets(&all, &parts);
        let g = sets.get(f.group)?;
        let name = |s: &Slot| parts.get(s).map(|p| p.name.clone());
        let mut top = head(title);
        if sets.len() > 1 {
            let size = |g: &[&Slot]| format!("Size {}{}", if g[0].low < g[0].high { format!("{} or ", g[0].low) } else { String::new() }, g[0].high);
            top += &format!("<div class=\"seg\">{}</div>", sets.iter().enumerate().map(|(i, x)| button(format!("set {i}"), format!("{} <small>{}</small>", size(x), x.len()), Some(i == f.group))).collect::<String>());
        }
        if g.len() > 1 {
            let each: String = g.iter().enumerate().map(|(i, s)| button(format!("one {i}"), format!("{}<small>{}</small>", i + 1, esc(&name(s).unwrap_or("Empty".into()))), Some(f.which == Some(i)))).collect();
            top += &format!("<div class=\"mountlist\">{}{each}</div>", button("each".into(), if g.len() == 2 { "Both".into() } else { format!("All {}", g.len()) }, Some(f.which.is_none())));
        }
        let aim: Vec<&Slot> = f.which.map_or(g.clone(), |w| g.get(w).copied().into_iter().collect());
        let first = *aim.first()?;
        let now = aim.iter().all(|s| s.part == first.part).then_some(first);
        let built = all.len() - sets.iter().map(Vec::len).sum::<usize>();
        let mut hint = "Pick what you have fitted. This only changes the figures here, not your ship.".to_string();
        if let Some(n) = now {
            hint += &format!(" Now: {}{}.", esc(&name(n).unwrap_or("nothing".into())), match n.from { From::Pick => "", From::Game => " (from the game)", From::Stock => " (stock)" });
        }
        if built > 0 {
            hint += &format!(" {built} more {} built in and can’t be changed.", if built == 1 { "is" } else { "are" });
        }
        let list = parts.of(&f.kind);
        let mut options = first.options(&parts);
        options.sort_by_key(|&i| -list[i].size);
        let pips = |p: &parts::Part| match &*f.kind {
            "plant" => num(p.gives, 0) + " pips out",
            "weapons" => num(p.most, 1) + " pips",
            _ => format!("{}{}{}", if p.least < p.most { format!("{} to ", p.least) } else { String::new() }, p.most, if p.most == 1. { " pip" } else { " pips" }),
        };
        let mut rows: String = options.iter().map(|&i| {
            let p = &list[i];
            let about: Vec<String> = [aim.iter().any(|s| s.stock == Some(i)).then(|| "Stock".into()), (first.low < first.high).then(|| format!("Size {}", p.size)), Some(esc(&p.class))].into_iter().flatten().filter(|s: &String| !s.is_empty()).collect();
            let em = if p.em > 0. { format!(" · EM {}", num(p.em, 0)) } else { String::new() };
            let cools = if f.kind == "cooler" { format!(" · cools {}", num(p.gives, 0)) } else { String::new() };
            button(format!("part {}", p.id), format!("{}<small>{}</small><small>{}{em}{cools}</small>", esc(&p.name), about.join(" · "), pips(p)), Some(now.is_some_and(|n| n.part == Some(i))))
        }).collect();
        rows += &button("part ".into(), "Nothing fitted".into(), Some(now.is_some_and(|n| n.part.is_none())));
        let mine = all.iter().filter(|s| picks.contains_key(&s.id)).count();
        Some(format!("<div class=\"top\">{top}<p class=\"hint\">{hint}</p></div><div class=\"stack\"><div class=\"pick\">{rows}</div>{}</div>", undo(mine)))
    }

    /// A tap in that list. Says whether it is done with.
    pub(super) fn fit_does(&mut self, f: &mut Fitting, what: &str) -> bool {
        let (verb, rest) = what.split_once(' ').unwrap_or((what, ""));
        let parts = self.parts.clone().unwrap();
        let slots = self.fits().slots;
        let all: Vec<&Slot> = slots.iter().filter(|s| f.ids.contains(&s.id)).collect();
        let sets = sets(&all, &parts);
        match verb {
            "set" => (f.group, f.which) = (rest.parse().unwrap_or(0), None),
            "each" => f.which = None,
            "one" => f.which = rest.parse().ok(),
            "undo" => {
                let picks = self.picks();
                f.which = None;
                self.refit(picks.keys().filter(|k| rest == "all" || f.ids.contains(k)).map(|k| (k.clone(), None)).collect());
            }
            "part" if f.kind == "engines" => {
                self.refit(vec![("engines0".into(), Some(rest.to_string()).filter(|r| !r.is_empty()))]);
                return true;
            }
            "part" => {
                let Some(g) = sets.get(f.group) else { return true };
                let aim: Vec<&Slot> = f.which.map_or(g.clone(), |w| g.get(w).copied().into_iter().collect());
                let list = parts.of(&f.kind);
                let change = aim.iter().map(|s| {
                    let same = rest == s.stock.map_or("", |i| &list[i].id);
                    (s.id.clone(), (!same || s.kind == "weapons" && !self.guns.1.is_empty()).then(|| rest.to_string()))
                });
                let change = change.collect();
                let done = all.len() == 1 || f.which.is_none() && sets.len() == 1;
                self.refit(change);
                return done;
            }
            _ => return true,
        }
        false
    }
}

/// The list under a heading, to say what is really fitted. The ship may change while it is open, and then it closes.
pub struct Fitting {
    pub ship: String,
    pub kind: String,
    pub ids: Vec<String>,
    pub group: usize,
    pub which: Option<usize>,
}

/// Slots of the same size that take the same parts, without those that can't be changed.
fn sets<'a>(all: &[&'a Slot], parts: &parts::Parts) -> Vec<Vec<&'a Slot>> {
    let mut out: Vec<Vec<&Slot>> = vec![];
    for &s in all.iter().filter(|s| s.options(parts).len() > 1) {
        match out.iter_mut().find(|g| (g[0].low, g[0].high, &g[0].tags) == (s.low, s.high, &s.tags)) {
            Some(g) => g.push(s),
            None => out.push(vec![s]),
        }
    }
    out
}
