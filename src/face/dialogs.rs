//! What opens over the pages: lists to choose from and the settings. Each is written again with every update, and only what differs is changed.
use super::forms::*;
use super::power::Fitting;
use super::own::{MOST, STARTS};
use super::readouts::{buttons, preview, readouts};
use super::read::list;
use super::warnings::{self, DANGER, GROUPS, LIMITS, RULES, SOUNDS, Set};
use super::{Ask, Choice, Face, Logged, OLD, PAGES, STYLES, THEMES, shared};
use crate::draw::{TOP, esc};
use serde_json::{Map, Value, json};
use std::time::{Duration, Instant};

pub enum Kind {
    Fit(Fitting),
    Trips(Logged),
    Menu(usize),
    /// What the hub has now, and when "Delete all trips" was tapped once.
    Settings(Value, Option<Instant>),
    Warnings,
    Choose(String),
    /// What can go on the player's own page: buttons or readouts, where the next one goes, and whether the page is full.
    Picker { buttons: bool, at: Option<(i32, i32)>, full: bool },
    New(usize),
    Page(Option<Instant>),
    Rename(String),
}

pub struct Dialog {
    pub veil: usize,
    pub body: usize,
    pub kind: Kind,
    pub vals: Map<String, Value>, // what was filled in
}

/// What the page list says under a page that holds several of the game's screens.
const HOLDS: [(&str, &str); 6] = [
    ("SHIP", "Self status, shields, diagnostics"), ("FLT", "IFCS, quantum, configuration"), ("WPN", "Weapon config, target, scanning"), ("CHAR", "Character, comms, crew seat"), ("MINE", "Mining, salvage"), ("WARN", "Warnings, systems, doors"),
];
const COUNTS: [(i64, &str); 5] = [(0, "Automatic"), (-1, "One MFD filling the window"), (1, "1"), (2, "2"), (3, "3")];
/// The hub's switches: the name there, and the id in the web page.
const SWITCHES: [(&str, &str); 6] = [("demo", "demo"), ("lan", "lan"), ("power_keys", "powerKeys"), ("locate", "locate"), ("read_screen", "readScreen"), ("history", "keepTrips")];

/// The name of a style and who makes the ship, from the list in the web page.
fn style_name(id: &str) -> (String, String) {
    fn word(s: &str) -> Option<(String, &str)> {
        let (mut out, mut all) = (String::new(), s.split_once('\'')?.1.char_indices());
        let s = s.split_once('\'')?.1;
        while let Some((i, c)) = all.next() {
            match c {
                '\'' => return Some((out, &s[i + 1..])),
                '\\' => out.extend(all.next().map(|c| c.1)),
                c => out.push(c),
            }
        }
        None
    }
    let line = shared("/").split_once("const STYLES = {").and_then(|p| p.1.split_once(&format!(" {id}: ["))).map_or("", |p| p.1);
    word(line).and_then(|(name, rest)| Some((name, word(rest)?.0))).unwrap_or_default()
}

impl Face {
    pub(super) fn ask(&mut self, kind: Kind) {
        let class = match kind {
            Kind::Fit(_) => "class=\"picker fitting\"",
            Kind::Trips(_) => "class=\"trips\"",
            Kind::Menu(_) => "id=\"menu\"",
            Kind::Warnings => "id=\"warn\"",
            Kind::Picker { .. } => "class=\"popup picker\"",
            _ => "class=\"popup\"",
        };
        let vals = match &kind {
            Kind::Settings(hub, _) => {
                let c = Choice::read(&self.prefs);
                let mut v = json!({ "count": c.count, "theme": c.theme, "skin": OLD.iter().find(|o| o.0 == c.skin).map_or(&*c.skin, |o| o.1), "pass": "" }).as_object().unwrap().clone();
                SWITCHES.iter().for_each(|s| _ = v.insert(s.0.into(), hub[s.0].clone()));
                v
            }
            Kind::Warnings => self.warning_vals(),
            Kind::New(_) => json!({ "from": 0 }).as_object().unwrap().clone(),
            Kind::Page(_) => self.edited().map_or(Map::new(), |p| json!({ "name": p.name, "tag": p.tag, "cols": p.cols }).as_object().unwrap().clone()),
            Kind::Rename(k) => self.edited().and_then(|p| p.items[p.names().iter().position(|n| n == k)?].label.clone()).map_or(Map::new(), |l| json!({ "label": l }).as_object().unwrap().clone()),
            _ => Map::new(),
        };
        let body = self.doc.kids(TOP)[0];
        let veil = self.doc.add_to(body, &format!("<div data-pan class=\"veil\"><dialog {class}></dialog></div>"))[0];
        let body = self.doc.kids(veil)[0];
        self.dialogs.push(Dialog { veil, body, kind, vals });
        self.draw_dialogs();
    }

    /// The history, also while the game isn't there.
    pub(super) fn trips(&mut self) {
        let view = if self.s["log"]["count"].as_i64().unwrap_or(0) > 0 { "past" } else { "now" };
        self.ask(Kind::Trips(Logged { at: 0, log: super::log::Log::new(view), when: None }));
    }
    pub(super) fn logs(&mut self) -> impl Iterator<Item = &mut Logged> {
        let open = self.dialogs.iter_mut().filter_map(|d| match &mut d.kind { Kind::Trips(l) => Some(l), _ => None });
        self.mfds.iter_mut().filter_map(|m| m.log.as_mut()).chain(open)
    }

    /// Opens the settings, once the hub has told what they are now.
    pub(super) fn settings(&mut self) {
        if self.at_hub {
            self.opening = true;
            self.asks.push(Ask::Get("settings".into()));
        } else {
            self.ask(Kind::Settings(Value::Null, None));
        }
    }

    pub(super) fn draw_dialogs(&mut self) {
        for mut d in std::mem::take(&mut self.dialogs) {
            let html = match &mut d.kind {
                Kind::Fit(f) => self.fitting(f),
                Kind::Trips(l) => {
                    if l.at == 0 {
                        self.doc.swap(d.body, "<div class=\"stack\"><h1>Trip history</h1><div></div><div class=\"acts\"><button class=\"act\" data-do=\"close\">Close</button></div></div>");
                        l.at = self.doc.kids(self.doc.kids(d.body)[0])[1];
                    }
                    self.paint_log(l);
                    self.dialogs.push(d);
                    continue;
                }
                Kind::Menu(i) => {
                    let now = self.mfds.get(*i).map_or("", |m| &m.id);
                    let pages: String = PAGES.iter().map(|p| pick(&format!("open {}", p.0), &format!("{}<small>{}</small>", p.1, HOLDS.iter().find(|h| h.0 == p.0).map_or(p.0, |h| h.1)), p.0 == now)).collect();
                    let own = if self.owns.ready {
                        let page = |p: &super::own::Own| format!("<div class=\"both\">{}<button class=\"act\" data-do=\"change {}\"><svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linejoin=\"round\"><path d=\"M4 20l1-5L16 4l4 4L9 19z\"/></svg></button></div>", pick(&format!("open {}", p.id), &format!("{}<small>{}</small>", esc(&p.name), esc(&p.tag)), p.id == *now), p.id);
                        format!("<div><h2>Your pages</h2><div class=\"pick\" id=\"ownPages\">{}{}</div></div>", self.owns.list.iter().map(page).collect::<String>(), act("new", "New page", ""))
                    } else {
                        String::new()
                    };
                    Some(format!("<div class=\"stack\">{own}<div><h2>Pages</h2><div class=\"pick\">{pages}</div></div><div class=\"acts\">{}{}{}</div></div>", act("close", "Close", ""), act("settings", "Settings", ""), act("window", "Open in its own window", "")))
                }
                Kind::Settings(hub, sure) => {
                    if sure.is_some_and(|s| s.elapsed() > Duration::from_secs(4)) {
                        *sure = None;
                    }
                    let sure = sure.is_some();
                    Some(self.settings_page(hub, sure, &d.vals))
                }
                Kind::Warnings => Some(self.warning_page(&d.vals)),
                Kind::Picker { buttons, full, .. } => Some(self.picker(*buttons, *full, &d.vals)),
                Kind::New(_) => {
                    let from = d.vals["from"].as_u64().unwrap_or(0) as usize;
                    let starts: String = STARTS.iter().enumerate().map(|(i, s)| pick(&format!("from {i}"), &format!("{}<small>{}</small>", s.0, s.1), i == from)).collect();
                    let name = self.text_box("name", d.vals.get("name").and_then(Value::as_str).unwrap_or(""), if from == 0 { "My page" } else { STARTS[from].0 });
                    Some(format!("<div class=\"stack\"><h1>New page</h1><form><label>Name{name}</label><div><h2>Start with</h2><div class=\"pick\">{starts}</div></div><div class=\"acts\">{}{}</div></form></div>", act("make", "Make the page", " main"), act("close", "Cancel", "")))
                }
                Kind::Page(sure) => {
                    if sure.is_some_and(|s| s.elapsed() > Duration::from_secs(4)) {
                        *sure = None;
                    }
                    let word = |k: &str| self.text_box(k, d.vals.get(k).and_then(Value::as_str).unwrap_or(""), "");
                    let gone = if sure.is_some() { act("delete", "Tap again to delete it for good", " danger") } else { act("delete", "Delete page", "") };
                    Some(format!(
                        "<div class=\"stack\"><h1>This page</h1><form><label>Name{}</label><label>Letters on its key{}<small>Up to four, for the keys that switch pages.</small></label><label>Grid{}<small>More columns make everything smaller. A narrow screen shows fewer.</small></label><div class=\"acts\">{}{gone}</div><div class=\"acts\">{}{}</div></form></div>",
                        word("name"), word("tag"), self.chosen_now("cols", &d.vals), act("copy", "Make a copy", ""), act("save", "Save", " main"), act("close", "Cancel", "")
                    ))
                }
                Kind::Rename(k) => {
                    let id = k.split('|').next().unwrap_or("");
                    let is = id == "text";
                    let usual = if is { "Heading".into() } else { self.usual_name(id) };
                    let word = self.text_box("label", d.vals.get("label").and_then(Value::as_str).unwrap_or(""), &usual);
                    Some(format!(
                        "<div class=\"stack\"><h1>{}</h1><form><label>{}{word}{}</label><div class=\"acts\">{}{}</div></form></div>",
                        if is { "Heading" } else { "Rename" }, if is { "Text" } else { "Name on this page" }, if is { "" } else { "<small>Leave it empty for the usual name.</small>" }, act("save", "Save", " main"), act("close", "Cancel", "")
                    ))
                }
                Kind::Choose(name) => {
                    let now = self.dialogs.last().and_then(|d| d.vals.get(name)).cloned().unwrap_or_default();
                    let (title, all) = self.choices(name);
                    let mut groups: Vec<(&str, String)> = vec![];
                    for (i, (group, value, text)) in all.iter().enumerate() {
                        let b = pick(&format!("pick {i}"), &esc(text), *value == now);
                        match groups.iter_mut().find(|g| g.0 == group) {
                            Some(g) => g.1 += &b,
                            None => groups.push((group, b)),
                        }
                    }
                    let groups: String = groups.iter().map(|(g, b)| format!("<div>{}<div class=\"pick\">{b}</div></div>", if g.is_empty() { String::new() } else { format!("<h2>{}</h2>", esc(g)) })).collect();
                    Some(format!("<div class=\"stack\"><h1>{title}</h1>{groups}<div class=\"acts\">{}</div></div>", act("close", "Close", "")))
                }
            };
            match html {
                Some(html) => {
                    self.doc.swap(d.body, &html);
                    self.dialogs.push(d);
                }
                None => self.doc.remove(d.veil),
            }
        }
    }

    /// A tap on a button in one of these. Says whether it was in one.
    pub(super) fn dialog_does(&mut self, on: usize, what: &str) -> bool {
        let Some(at) = self.dialogs.iter().position(|d| self.doc.within(on, d.veil)) else { return false };
        let mut d = self.dialogs.remove(at);
        let (verb, rest) = what.split_once(' ').unwrap_or((what, ""));
        let mut then = None;
        let done = what == "close"
            || !self.form_does(&mut d, what)
                && match &mut d.kind {
                    Kind::Fit(f) => self.fit_does(f, what),
                    Kind::Trips(l) => {
                        if self.log_does(&mut l.log, what.trim_start_matches("log ")) {
                            self.doc.scroll_to(d.body, 0., 0.);
                        }
                        l.when = None;
                        false
                    }
                    Kind::Menu(i) => {
                        match verb {
                            "open" => self.show(*i, rest),
                            "change" => self.begin(*i, rest),
                            "new" => self.new_page(*i),
                            "window" => self.asks.push(Ask::Post("window".into(), json!({ "page": self.mfds[*i].id }))),
                            _ => self.settings(),
                        }
                        true
                    }
                    Kind::Settings(hub, sure) => match verb {
                        "save" => {
                            self.save_settings(hub, &d.vals);
                            true
                        }
                        "forget" => {
                            if sure.take().is_some() {
                                self.asks.push(Ask::Post("forget".into(), json!({ "all": true })));
                            } else {
                                *sure = Some(Instant::now());
                            }
                            false
                        }
                        "browser" => {
                            self.asks.push(Ask::Browser);
                            false
                        }
                        "leave" => {
                            self.asks.push(Ask::Close);
                            true
                        }
                        _ => {
                            then = Some(Kind::Warnings);
                            false
                        }
                    },
                    Kind::Warnings => match verb {
                        "test" => {
                            self.test_sound();
                            false
                        }
                        "reset" => {
                            let set = Set::read(&self.prefs);
                            self.keep("warnings", json!({ "sound": set.get("sound"), "volume": set.get("volume") }));
                            d.vals = self.warning_vals();
                            false
                        }
                        _ => true,
                    },
                    Kind::Picker { buttons, at, full } => match verb {
                        "put" => {
                            let on = self.edited().is_some_and(|p| p.items.iter().any(|i| i.id == rest));
                            *full = self.edited().is_some_and(|p| p.items.len() >= MOST) && (!on || rest == "text");
                            if !*full {
                                then = self.put_on(rest, at).map(Kind::Rename);
                            }
                            false
                        }
                        "kind" => {
                            *buttons = rest == "buttons";
                            d.vals.clear();
                            self.doc.scroll_to(d.body, 0., 0.);
                            false
                        }
                        _ => true,
                    },
                    Kind::New(i) => {
                        if verb == "from" {
                            d.vals.insert("from".into(), rest.parse::<usize>().unwrap_or(0).into());
                            false
                        } else {
                            let from = d.vals["from"].as_u64().unwrap_or(0) as usize;
                            let name = d.vals.get("name").and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty()).unwrap_or(if from == 0 { "My page" } else { STARTS[from].0 });
                            self.make(*i, &name.chars().take(24).collect::<String>(), from);
                            true
                        }
                    }
                    Kind::Page(sure) => match verb {
                        "delete" if sure.is_none() => {
                            *sure = Some(Instant::now());
                            false
                        }
                        "delete" => {
                            self.delete_page();
                            true
                        }
                        "copy" => {
                            self.copy_page();
                            true
                        }
                        _ => {
                            let word = |k: &str| d.vals[k].as_str().unwrap_or("").to_string();
                            self.page_details(&word("name").chars().take(24).collect::<String>(), &word("tag"), d.vals["cols"].as_i64().unwrap_or(4) as i32);
                            true
                        }
                    },
                    Kind::Rename(k) => {
                        let label: String = d.vals.get("label").and_then(Value::as_str).unwrap_or("").chars().take(20).collect();
                        self.relabel(k, &label);
                        true
                    }
                    Kind::Choose(name) => {
                        let value = rest.parse().ok().and_then(|i: usize| self.choices(name).1.get(i).map(|c| c.1.clone()));
                        if let (Some(v), Some(mut up)) = (value, at.checked_sub(1).map(|i| self.dialogs.remove(i))) {
                            up.vals.insert(name.clone(), v);
                            self.form_changed(&mut up, name);
                            self.dialogs.insert(at - 1, up);
                        }
                        true
                    }
                };
        if done {
            self.doc.remove(d.veil);
            // A page that opens with this has its own field.
            if self.dialogs.len() <= at {
                self.write_in(None, "");
            }
            if let Kind::Settings(..) = d.kind {
                self.trying = None;
                self.header();
            }
        } else {
            self.dialogs.insert(at, d);
        }
        then.into_iter().for_each(|k| self.ask(k));
        self.draw_dialogs();
        true
    }

    /// Something in a dialog has another value now.
    pub(super) fn form_changed(&mut self, d: &mut Dialog, name: &str) {
        match &d.kind {
            Kind::Settings(..) if name == "skin" => {
                self.trying = d.vals["skin"].as_str().map(Into::into);
                self.header();
            }
            Kind::Warnings => {
                let mut set = Set::read(&self.prefs).all();
                let v = d.vals[name].clone();
                match name.split_once(':') {
                    Some((group, id)) => set[group][id] = v,
                    None => _ = set.insert(name.into(), v),
                }
                self.keep("warnings", set.into());
                if name == "volume" || name == "sound" {
                    self.test_sound();
                }
            }
            _ => {}
        }
    }

    /// The title of a list to choose from, and what is in it.
    fn choices(&self, name: &str) -> (&'static str, Vec<Option3>) {
        match name {
            "count" => ("Screens on this device", COUNTS.iter().map(|c| (String::new(), json!(c.0), c.1.into())).collect()),
            "theme" => ("Color", std::iter::once(("", "Automatic")).chain(THEMES.iter().map(|t| (t.0, t.0))).map(|(v, t)| (String::new(), json!(v), t.into())).collect()),
            "skin" => {
                let mut all = vec![(String::new(), json!("ship"), "Match the ship I fly".into()), (String::new(), json!("plain"), "Plain".into())];
                all.extend(STYLES.iter().map(|s| {
                    let (name, maker) = style_name(s.0);
                    (maker, json!(s.0), name)
                }));
                ("Style", all)
            }
            "sound" => ("Sound on this device", options(&SOUNDS)),
            "cols" => ("Grid", [3, 4, 5, 6, 8].iter().map(|n| (String::new(), json!(n), format!("{n} across"))).collect()),
            _ => ("Warn", LIMITS.iter().map(|l| (String::new(), json!(l), format!("at {}%", (l * 100.).round()))).collect()),
        }
    }
    /// A label with what is chosen now, which opens the list.
    fn chosen_now(&self, name: &str, vals: &Map<String, Value>) -> String {
        choice(name, &self.choices(name).1.into_iter().find(|c| Some(&c.1) == vals.get(name)).map_or(String::new(), |c| c.2))
    }

    /// The list of everything that can go on a page. A tap puts it on, and another takes it off again.
    fn picker(&self, taps: bool, full: bool, v: &Map<String, Value>) -> String {
        let Some(p) = self.edited() else { return String::new() };
        let find = v.get("find").and_then(Value::as_str).unwrap_or("").trim().to_lowercase();
        let on = |id: &str| p.items.iter().any(|i| i.id == id);
        let mut groups: Vec<(String, String)> = vec![];
        let mut add = |group: String, id: &str, name: &str, small: &dyn Fn() -> String| {
            if find.is_empty() || name.to_lowercase().contains(&find) {
                let b = pick(&format!("put {id}"), &format!("{}<small>{}</small>", esc(name), esc(&small())), on(id));
                match groups.iter_mut().find(|g| g.0 == group) {
                    Some(g) => g.1 += &b,
                    None => groups.push((group, b)),
                }
            }
        };
        if !taps || !find.is_empty() {
            readouts().for_each(|r| add(r.group.into(), r.id, r.name, &|| preview(self, r)));
        }
        if taps || !find.is_empty() {
            let mut met = vec![];
            let title = |t: &str| if find.is_empty() { t.to_string() } else { format!("Buttons: {t}") };
            let small = |n: &str| if !self.actions.is_empty() && !self.actions.contains(n) { "Not offered right now" } else if super::guarded(n) { "Press and hold" } else { "" }.to_string();
            for (group, keys) in buttons() {
                for k in keys {
                    met.extend([Some(k.on.to_string()), k.off.as_ref().map(|o| o.to_string())]);
                    // What the hub itself does is only there when it is turned on.
                    if self.actions.contains(&*k.on) || !(k.on.starts_with("power_") || group.starts_with("Warnings")) {
                        add(title(&group), &format!("key:{}", k.on), &k.label, &|| small(&k.on));
                    }
                }
            }
            // Anything else the game offers right now, which depends on the ship and the game version.
            for a in self.offered.iter().filter(|a| !met.contains(&Some(a.name.clone()))) {
                let short = ["spaceship_", "player_", "seat_"].iter().find_map(|p| a.group.strip_prefix(p)).filter(|n| !n.is_empty()).unwrap_or(&a.group);
                add(title(&format!("More: {}", super::pretty(short))), &format!("key:{}", a.name), &super::pretty(&a.name), &|| small(&a.name));
            }
        }
        let list: String = groups.iter().map(|(g, b)| format!("<div><h2>{}</h2><div class=\"pick\">{b}</div></div>", esc(g))).collect();
        let list = if list.is_empty() { "<p class=\"hint\">Nothing by that name.</p>".into() } else { list };
        let left = if full { format!("A page holds up to {MOST}. Take something off first.") } else if p.items.is_empty() { "Tap what you want on the page. Tap again to take it off.".into() } else { format!("{} of {MOST} on this page", p.items.len()) };
        format!(
            "<div class=\"stack\"><div class=\"top stack\"><div class=\"heads\"><h1>Add to {}</h1>{}</div>{}<div class=\"acts\">{}{}</div><p class=\"hint\">{left}</p></div><div class=\"stack\">{list}</div></div>",
            esc(&p.name), act("done", "Done", " main"), self.text_box("find", v.get("find").and_then(Value::as_str).unwrap_or(""), "Search"),
            pick("kind readouts", "Readouts", !taps && find.is_empty()), pick("kind buttons", "Buttons", taps && find.is_empty())
        )
    }

    /* ---------- settings ---------- */
    fn settings_page(&self, hub: &Value, sure: bool, v: &Map<String, Value>) -> String {
        let mut out = "<form><h1>Settings</h1>".to_string();
        if !hub.is_null() {
            let saved = if hub["has_passphrase"] == true { "Saved. Leave empty to keep it." } else { "Copy it from the game under Options, Comms, FOIP, VR &amp; Head Tracking." };
            out += &format!("<label>Game Telemetry Passphrase<div class=\"with\">{}{}</div><small>{saved}</small></label>", self.text_box("pass", v["pass"].as_str().unwrap_or(""), ""), act("paste pass", "Paste", ""));
            out += &SWITCHES.iter().map(|(name, id)| check(name, flag(v, name), words(id))).collect::<String>();
            if hub["demo"] != true {
                out += &act("forget", if sure { "Tap again to delete them for good" } else { "Delete all trips" }, "");
            }
            let n = list(&hub["devices"]).len();
            let devices = match n { 0 => "No paired devices yet.".into(), 1 => "1 paired device.".into(), n => format!("{n} paired devices.") };
            out += &format!("<div class=\"stack\"><h2>Devices and pictures</h2><p class=\"hint\">{devices} Adding and setting up devices, and your own planet pictures, are in the settings in your browser.</p>{}</div>", act("browser", "Open in the browser", ""));
        }
        if self.lone.is_none() {
            out += &format!("<label>Screens on this device{}</label>", self.chosen_now("count", v));
        }
        out += &format!("<label>Style{}<small>{}</small></label>", self.chosen_now("skin", v), between("<option value=\"ship\">Match the ship I fly</option></select><small>", "</small>"));
        out += &format!("<label>Color{}</label>", self.chosen_now("theme", v));
        out + &act("warnings", "Warnings and sounds", "")
            + &format!("<div class=\"acts\">{}{}{}</div><p class=\"hint\">Unofficial fan project, not affiliated with Cloud Imperium Games.</p></form>", act("save", "Save", " main"), act("close", "Cancel", ""), act("leave", if self.lone.is_some() { "Close this window" } else { "Leave full screen" }, ""))
    }
    fn save_settings(&mut self, hub: &Value, v: &Map<String, Value>) {
        self.trying = None;
        // A small window always has one.
        for name in ["count", "theme", "skin"].into_iter().skip(self.lone.is_some() as usize) {
            self.prefs.insert(name.into(), v[name].clone());
        }
        self.asks.push(Ask::Post("prefs".into(), self.prefs.clone().into()));
        self.chosen(false);
        let mut change: Map<String, Value> = SWITCHES.iter().filter(|s| v[s.0] != hub[s.0]).map(|s| (s.0.into(), v[s.0].clone())).collect();
        if let Some(p) = v["pass"].as_str().map(str::trim).filter(|p| !p.is_empty()) {
            change.insert("passphrase".into(), p.into());
        }
        if !change.is_empty() && !hub.is_null() {
            self.asks.push(Ask::Post("settings".into(), change.into()));
        }
    }

    /* ---------- choosing warnings ---------- */
    fn warning_vals(&self) -> Map<String, Value> {
        let set = Set::read(&self.prefs);
        let mut v: Map<String, Value> = ["on", "edge", "sound", "volume"].iter().map(|k| (k.to_string(), set.get(k).clone())).collect();
        for r in &RULES {
            v.insert(format!("pick:{}", r.id), set.picked(r).into());
            if r.at.is_some() {
                v.insert(format!("at:{}", r.id), set.at(r).into());
            }
        }
        v
    }
    fn warning_page(&self, v: &Map<String, Value>) -> String {
        let live = self.watch.list();
        let row = |r: &warnings::Rule| {
            let small = match live.iter().find(|w| w.rule.id == r.id) {
                Some(w) => format!("<br><small class=\"{}\">Now: {}</small>", warnings::class(w.level), esc(&w.text)),
                None if r.about.is_empty() => String::new(),
                None => format!("<br><small>{}</small>", r.about),
            };
            let (pick, at) = (format!("pick:{}", r.id), format!("at:{}", r.id));
            format!("<div class=\"rule\">{}{}</div>", check(&pick, flag(v, &pick), &format!("{}{small}", r.name)), if r.at.is_some() { self.chosen_now(&at, v) } else { String::new() })
        };
        let groups: String = GROUPS.iter().map(|g| format!("<div><h2>{g}</h2>{}</div>", RULES.iter().filter(|r| r.group == *g).map(row).collect::<String>())).collect();
        let hint = if v["sound"] == "off" { "Turn it on where you want to hear it. Each device has its own setting." } else { "Each warning sounds once, when it starts." };
        format!(
            "<div class=\"stack\"><h1>Warnings</h1>{}{}<label>Sound on this device{}<small>{hint}</small></label><label>Volume{}</label>{groups}<div class=\"acts\">{}{}{}</div></div>",
            check("on", flag(v, "on"), "Show warnings on this device<br><small>They only tell you. They never press anything in the game.</small>"),
            check("edge", flag(v, "edge"), "Flash the edge of the screen for serious ones"),
            self.chosen_now("sound", v), slider("volume", v["volume"].as_f64().unwrap_or(0.6)),
            act("done", "Done", " main"), act("test", "Test the sound", ""), act("reset", "Back to defaults", "")
        )
    }
    pub(super) fn test_sound(&mut self) {
        self.sound(DANGER.to_string(), "Shields down");
    }
    pub(super) fn sound(&mut self, tone: String, say: &str) {
        let set = Set::read(&self.prefs);
        let how = set.get("sound").as_str().unwrap_or("off");
        if how != "off" && set.is("on") {
            let volume = set.get("volume").as_f64().unwrap_or(0.6) as f32;
            self.asks.push(Ask::Sound { tone, volume, say: (how == "voice").then(|| say.into()) });
        }
    }
    /// The next way to sound, from the key on the Warnings page.
    pub(super) fn next_sound(&mut self) {
        let mut set = Set::read(&self.prefs).all();
        let at = SOUNDS.iter().position(|s| set["sound"] == s.0).unwrap_or(0);
        set.insert("sound".into(), SOUNDS[(at + 1) % SOUNDS.len()].0.into());
        self.keep("warnings", set.into());
        self.test_sound();
        self.draw_all();
    }
}
