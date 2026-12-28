//! The player's own pages: buttons and readouts on a grid, and changing them. The hub keeps the pages, so every device has the same ones.
//! It follows src/custom.js.
use super::dialogs::Kind;
use super::forms::act;
use super::keys::*;
use super::readouts::{self, buttons, face};
use super::{Ask, Face, Key, PAGES, ship};
use crate::draw::{TOP, esc};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

const GAP: f32 = 8.;
const ROWS: i32 = 6; // a page always has these
pub const MOST: usize = 40;
const PAGES_MOST: usize = 20;

#[derive(Clone, PartialEq, Debug)]
pub struct Item {
    pub id: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub label: Option<String>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Own {
    pub id: String,
    pub name: String,
    pub tag: String,
    pub cols: i32,
    pub items: Vec<Item>,
}

impl Own {
    fn read(p: &Value) -> Option<Own> {
        let word = |v: &Value| v.as_str().map(String::from);
        let n = |v: &Value| v.as_i64().map(|n| n as i32);
        let item = |i: &Value| Some(Item { id: word(&i["id"])?, x: n(&i["x"])?, y: n(&i["y"])?, w: n(&i["w"])?, h: n(&i["h"])?, label: word(&i["label"]) });
        let mut out: Vec<Item> = vec![];
        // The hub checks that sizes and places make sense, but not that nothing overlaps.
        for mut i in p["items"].as_array()?.iter().filter_map(item) {
            if out.iter().any(|o| hits(&i, o)) {
                (i.x, i.y) = nearest(&i, &out, n(&p["cols"])?);
            }
            out.push(i);
        }
        Some(Own { id: word(&p["id"])?, name: word(&p["name"])?, tag: word(&p["tag"])?, cols: n(&p["cols"])?, items: out })
    }
    fn json(&self) -> Value {
        let item = |i: &Item| {
            let mut v = json!({ "id": i.id, "x": i.x, "y": i.y, "w": i.w, "h": i.h });
            if let Some(l) = &i.label {
                v["label"] = l.clone().into();
            }
            v
        };
        json!({ "id": self.id, "name": self.name, "tag": self.tag, "cols": self.cols, "items": self.items.iter().map(item).collect::<Vec<_>>() })
    }
    /// Two items can only be the same when both are headings, so a count tells those apart.
    pub fn names(&self) -> Vec<String> {
        names(&self.items)
    }
}
fn names(items: &[Item]) -> Vec<String> {
    let same = |a: &Item, b: &Item| a.id == b.id && a.label == b.label;
    items.iter().enumerate().map(|(n, i)| format!("{}|{}|{}", i.id, i.label.as_deref().unwrap_or(""), items[..n].iter().filter(|o| same(o, i)).count())).collect()
}

/// What a new page can start with.
pub const STARTS: [Start; 6] = [
    ("Blank", "Add everything yourself", &[]),
    ("Cockpit", "The ship, speed, fuel and the usual switches", &[("scene", 0, 0, 4, 3), ("speed", 0, 3, 2, 1), ("ground", 2, 3, 2, 1), ("shields", 0, 4, 2, 1), ("hydrogen", 2, 4, 2, 1),
    ("key:v_master_mode_set_scm", 0, 5, 1, 1), ("key:v_master_mode_set_nav", 1, 5, 1, 1), ("key:v_deploy_landing_system", 2, 5, 1, 1), ("key:v_lights_on", 3, 5, 1, 1), ("key:v_atc_request", 0, 6, 2, 1), ("key:v_toggle_qdrive_engagement", 2, 6, 2, 1)]),
    ("Combat", "Shields, hull, weapons and flight assists", &[("ring", 0, 0, 2, 3), ("speed", 2, 0, 2, 1), ("hull", 2, 1, 2, 1), ("boost", 2, 2, 2, 1), ("ready", 0, 3, 1, 1), ("decoys", 1, 3, 1, 1), ("noise", 2, 3, 1, 1), ("force", 3, 3, 1, 1),
    ("key:v_master_mode_set_scm", 0, 4, 1, 1), ("key:v_set_guns_mode", 1, 4, 1, 1), ("key:v_weapon_gimbals_state_set_unlocked", 2, 4, 1, 1), ("key:v_invoke_ping", 3, 4, 1, 1), ("key:v_ifcs_vector_decoupling_off", 0, 5, 1, 1), ("key:v_ifcs_gsafe_on", 1, 5, 1, 1), ("key:v_power_set_shields_on", 2, 5, 1, 1), ("key:v_power_set_weapons_on", 3, 5, 1, 1)]),
    ("Landing", "Height, climb, landing gear and hangar calls", &[("ground", 0, 0, 2, 1), ("speed", 2, 0, 2, 1), ("tape", 0, 1, 4, 1), ("climb", 0, 2, 1, 1), ("force", 1, 2, 1, 1), ("landed", 2, 2, 1, 1), ("outside", 3, 2, 1, 1),
    ("key:v_deploy_landing_system", 0, 3, 2, 1), ("key:v_atc_request", 2, 3, 2, 1), ("key:v_vtol_on", 0, 4, 1, 1), ("key:v_lights_on", 1, 4, 1, 1), ("key:v_ifcs_proximity_assist_on", 2, 4, 1, 1), ("key:v_ifcs_speed_limiter_on", 3, 4, 1, 1), ("key:v_toggle_docking_request", 0, 5, 1, 1), ("key:v_atc_loading_area_request", 1, 5, 1, 1), ("key:v_open_all_doors", 2, 5, 1, 1), ("key:v_close_all_doors", 3, 5, 1, 1)]),
    ("Travel", "Quantum drive, fuel and where you are", &[("qring", 0, 0, 2, 2), ("dest", 2, 0, 2, 1), ("eta", 2, 1, 1, 1), ("left", 3, 1, 1, 1), ("qfuel", 0, 2, 2, 1), ("hydrogen", 2, 2, 2, 1), ("place", 0, 3, 2, 1), ("law", 2, 3, 2, 1),
    ("key:v_master_mode_set_nav", 0, 4, 1, 1), ("key:v_set_quantum_mode", 1, 4, 1, 1), ("key:v_toggle_qdrive_engagement", 2, 4, 2, 1), ("key:v_master_mode_set_scm", 0, 5, 1, 1), ("key:v_starmap", 1, 5, 1, 1), ("key:v_atc_request", 2, 5, 2, 1)]),
    ("Mining", "Laser, modules and ship state", &[("key:v_set_mining_mode", 0, 0, 2, 1), ("key:v_toggle_mining_laser_type", 2, 0, 2, 1), ("key:v_mining_use_consumable1", 0, 1, 1, 1), ("key:v_mining_use_consumable2", 1, 1, 1, 1), ("key:v_mining_use_consumable3", 2, 1, 1, 1), ("key:v_mining_use_permanent_modifier", 3, 1, 1, 1),
    ("hull", 0, 2, 2, 1), ("shields", 2, 2, 2, 1), ("speed", 0, 3, 2, 1), ("ground", 2, 3, 2, 1), ("key:v_set_scan_mode", 0, 4, 1, 1), ("key:v_invoke_ping", 1, 4, 1, 1), ("key:v_lights_on", 2, 4, 1, 1), ("key:v_ifcs_speed_limiter_on", 3, 4, 1, 1), ("key:v_jettison_volatile_cargo", 0, 5, 2, 1), ("key:v_deploy_landing_system", 2, 5, 2, 1)]),
];
type Start = (&'static str, &'static str, &'static [(&'static str, i32, i32, i32, i32)]);

/* ---------- the grid ---------- */
fn hits(a: &Item, b: &Item) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}
fn bottom(l: &[Item]) -> i32 {
    l.iter().map(|i| i.y + i.h).max().unwrap_or(0)
}
fn free(i: &Item, x: i32, y: i32, taken: &[Item]) -> bool {
    !taken.iter().any(|t| hits(&Item { x, y, ..i.clone() }, t))
}
/// The free place closest to where an item is. There is always one, because a page can grow downwards.
fn nearest(i: &Item, taken: &[Item], cols: i32) -> (i32, i32) {
    let mut best = (f32::MAX, (0, bottom(taken)));
    for y in 0..=bottom(taken) {
        for x in 0..=(cols - i.w).max(0) {
            let d = ((y - i.y) * (y - i.y)) as f32 * 1.1 + ((x - i.x) * (x - i.x)) as f32;
            if d < best.0 && free(i, x, y, taken) {
                best = (d, (x, y));
            }
        }
    }
    best.1
}
fn first_free(i: &Item, taken: &[Item], cols: i32) -> (i32, i32) {
    (0..=bottom(taken)).flat_map(|y| (0..=(cols - i.w).max(0)).map(move |x| (x, y))).find(|&(x, y)| free(i, x, y, taken)).unwrap_or((0, bottom(taken)))
}
/// One item in a new place or size: whatever it covers goes to the nearest free place, and the rest stays put.
fn arrange(items: &[Item], at: usize, first: Item, cols: i32) -> Vec<Item> {
    let mut out = items.to_vec();
    out[at] = first.clone();
    let covered: Vec<usize> = (0..out.len()).filter(|&n| n != at && hits(&out[n], &first)).collect();
    let mut taken: Vec<Item> = (0..out.len()).filter(|n| !covered.contains(n)).map(|n| out[n].clone()).collect();
    for n in covered {
        (out[n].x, out[n].y) = nearest(&out[n], &taken, cols);
        taken.push(out[n].clone());
    }
    out
}
/// The same items in the same reading order on another number of columns.
fn reflow(items: &[Item], cols: i32) -> Vec<Item> {
    let mut all = items.to_vec();
    all.sort_by_key(|i| (i.y, i.x));
    let mut out: Vec<Item> = vec![];
    for mut i in all {
        i.w = i.w.min(cols);
        (i.x, i.y) = first_free(&i, &out, cols);
        out.push(i);
    }
    out
}

/* ---------- what is open ---------- */
#[derive(Default)]
pub struct Owns {
    pub list: Vec<Own>,
    pub ready: bool, // the hub keeps pages
    edit: Option<Edit>,
    unsent: Vec<(String, Instant)>, // changes that still have to reach the hub, and when
    flying: Vec<String>,            // on their way
    fresh: bool,                    // fetch them again
}

/// A page that is being changed here.
struct Edit {
    id: String,
    i: usize, // the MFD
    picked: Option<String>,
    undo: Vec<Own>,
    drag: Option<Drag>,
}

struct Drag {
    key: String,
    sizing: bool,
    start: (f32, f32),
    last: (f32, f32),
    from: f32, // how far the page was scrolled
    step: (f32, f32),
    to: Option<Item>,
    next: Vec<Item>,
}

/// One page on an MFD.
pub struct Board {
    pub id: String,
    root: usize,
    bench: usize,
    empty: usize,
    grid: usize,
    slots: usize,
    ghost: usize,
    tiles: Vec<Tile>,
    across: i32,
    count: i32,
}

struct Tile {
    key: String,
    id: String,
    title: String,
    at: usize,
    inside: usize, // the button, the readout or the panel
    was: String,
    none: Option<usize>, // what a bigger panel shows while there is no ship
}

impl Face {
    pub(super) fn own_page(&self, id: &str) -> Option<&Own> {
        self.owns.list.iter().find(|p| p.id == id)
    }
    /// The pages in the order of the keys: the player's own ones first.
    pub(super) fn order(&self) -> Vec<String> {
        self.owns.list.iter().map(|p| p.id.clone()).chain(PAGES.iter().map(|p| p.0.into())).collect()
    }
    pub(super) fn title_of(&self, id: &str) -> String {
        self.own_page(id).map_or_else(|| PAGES.iter().find(|p| p.0 == id).map_or(String::new(), |p| p.1.into()), |p| p.name.clone())
    }
    pub(super) fn tag_of(&self, id: &str) -> String {
        self.own_page(id).map_or(id.into(), |p| p.tag.clone())
    }
    pub(super) fn editing(&self, i: usize) -> bool {
        self.owns.edit.as_ref().is_some_and(|e| e.i == i && self.mfds[i].own.as_ref().is_some_and(|b| b.id == e.id))
    }

    /* ---------- the hub's copy ---------- */
    pub(super) fn own_answered(&mut self, r: Option<Value>) {
        let Some(r) = r else {
            self.asked.remove("pages");
            return;
        };
        if !self.owns.unsent.is_empty() || !self.owns.flying.is_empty() {
            self.owns.fresh = true; // a change of ours is on its way, so look again after it
            return;
        }
        let edited = self.owns.edit.as_ref().map(|e| e.id.clone());
        let new: Vec<Own> = super::list(&r["pages"]).iter().filter_map(Own::read).map(|p| if Some(&p.id) == edited.as_ref() { self.own_page(&p.id).cloned().unwrap_or(p) } else { p }).collect();
        let first = !std::mem::replace(&mut self.owns.ready, true);
        if edited.is_some_and(|id| !new.iter().any(|p| p.id == id)) {
            self.leave();
            self.say("This page was deleted on another device.");
        }
        if first || new != self.owns.list {
            self.owns.list = new;
            self.renamed();
        }
    }
    /// Brings the keys and the open pages up to date with the list.
    fn renamed(&mut self) {
        let want = super::pages(&self.prefs);
        for i in 0..self.mfds.len() {
            self.fill_tabs(i);
            let id = want[i].clone();
            if self.mfds[i].own.as_ref().is_some_and(|b| b.id == id) && self.own_page(&id).is_some() {
                let title = self.title_of(&id);
                self.doc.write(self.mfds[i].title, &title);
                self.render(i, None, None);
            } else if self.mfds[i].id != id || self.mfds[i].own.is_some() || id.starts_with("OWN") {
                self.open(i, &id);
            }
            self.mark_tab(i);
        }
        self.draw_all();
    }
    fn save_page(&mut self, id: &str, wait: u64) {
        self.owns.unsent.retain(|u| u.0 != id);
        self.owns.unsent.push((id.into(), Instant::now() + Duration::from_millis(wait)));
    }
    /// Sends what has waited long enough, and scrolls while something is held at an edge. Called with every tick of the clock.
    pub(super) fn own_tick(&mut self) {
        let now = Instant::now();
        while let Some(at) = self.owns.unsent.iter().position(|u| u.1 <= now) {
            let (id, _) = self.owns.unsent.remove(at);
            if let Some(p) = self.own_page(&id).map(Own::json) {
                self.owns.flying.push(id);
                self.asks.push(Ask::Post("page".into(), p));
            }
        }
        if self.owns.fresh && self.owns.unsent.is_empty() && self.owns.flying.is_empty() {
            self.owns.fresh = false;
            self.asks.push(Ask::Get("pages".into()));
        }
        let Some((i, y)) = self.owns.edit.as_ref().and_then(|e| Some((e.i, e.drag.as_ref().filter(|d| d.to.is_some())?.last.1))) else { return };
        let v = self.mfds[i].view;
        let p = self.doc.place(v);
        let edge = 40. * self.doc.scale;
        let by = if y < p.y + edge { -7. } else if y > p.y + p.h - edge { 7. } else { return };
        let was = self.doc.scroll(v);
        self.doc.scroll_to(v, was.0, was.1 + by * self.doc.scale);
        if self.doc.scroll(v) != was {
            self.drag();
        }
    }
    pub(super) fn page_saved(&mut self, sent: &Value, r: Option<Value>) {
        let id = sent["id"].as_str().unwrap_or("");
        if sent["remove"] == true {
            if r.is_none() {
                return self.say("Couldn't delete the page.");
            }
            self.owns.list.retain(|p| p.id != id);
            self.leave();
            return self.renamed();
        }
        self.owns.flying.retain(|f| f != id);
        match r {
            None => {
                self.say("Couldn't save the page. Trying again.");
                if !self.owns.unsent.iter().any(|u| u.0 == id) {
                    self.save_page(id, 3000);
                }
            }
            Some(r) => r["error"].as_str().into_iter().for_each(|e| self.say(e)),
        }
    }

    /// Every change to a page goes through here, so that it can be undone, reaches the hub and shows on every MFD.
    pub(super) fn change(&mut self, f: impl FnOnce(&mut Own)) {
        let Some(e) = &mut self.owns.edit else { return };
        let Some(p) = self.owns.list.iter_mut().find(|p| p.id == e.id) else { return };
        e.undo.push(p.clone());
        if e.undo.len() > 60 {
            e.undo.remove(0);
        }
        f(p);
        let id = p.id.clone();
        self.save_page(&id, 400);
        self.shown(&id);
    }
    fn shown(&mut self, id: &str) {
        for i in 0..self.mfds.len() {
            if self.mfds[i].own.as_ref().is_some_and(|b| b.id == id) {
                self.render(i, None, None);
            }
        }
        self.draw_all();
    }

    /* ---------- one page on an MFD ---------- */
    pub(super) fn open_own(&mut self, i: usize, id: &str) {
        let html = format!(
            "<div class=\"own\"><div class=\"bench\"></div><div class=\"empty stack\"><p>Nothing on this page yet.</p>{}</div><div class=\"grid\"><div class=\"slots\"></div><div class=\"ghost\" hidden></div></div></div>",
            act("own fill", "Add something", "")
        );
        let page = self.mfds[i].page;
        let root = self.doc.add_to(page, &html)[0];
        let k = self.doc.kids(root);
        let g = self.doc.kids(k[2]);
        self.mfds[i].own = Some(Board { id: id.into(), root, bench: k[0], empty: k[1], grid: k[2], slots: g[0], ghost: g[1], tiles: vec![], across: 4, count: ROWS });
        self.render(i, None, None);
    }

    /// Letters follow the size of a cell, so every label on a page has the same size. On a big window everything may grow, up to three times.
    pub(super) fn measure_own(&mut self, i: usize) {
        let Some(b) = &self.mfds[i].own else { return };
        let (root, grid, across, count) = (b.root, b.grid, b.across, b.count);
        self.doc.settle();
        let (w, h) = self.doc.inside(self.mfds[i].view);
        let grow = (w / 900.).min(h / 640.).clamp(1., 3.);
        self.doc.put(root, "--grow", &format!("{grow:.2}"));
        self.doc.settle();
        // While a page is being changed or has got another width, the number of columns can be another too.
        if !self.editing(i) && self.fit_across(i) != across {
            return self.render(i, None, None);
        }
        let cell = (self.wide(i, across), (self.doc.inside(grid).1 + GAP) / count as f32 - GAP);
        self.doc.put(grid, "--unit", &format!("{:.1}px", (cell.0 * 0.125).min(cell.1 * 0.25).max(12.).min(20. * grow)));
    }
    fn wide(&self, i: usize, n: i32) -> f32 {
        (self.doc.inside(self.mfds[i].own.as_ref().unwrap().root).0 + GAP) / n as f32 - GAP
    }
    /// A page made for a wide screen gets fewer, wider columns on a narrow one, in reading order.
    fn fit_across(&self, i: usize) -> i32 {
        let mut n = self.own_page(&self.mfds[i].own.as_ref().unwrap().id).map_or(4, |p| p.cols);
        while n > 2 && self.wide(i, n) < 58. {
            n = (n + 1) / 2;
        }
        n
    }

    /// Puts the tiles in their places. `held` is the one a finger has, while the others make room.
    fn render(&mut self, i: usize, list: Option<Vec<Item>>, held: Option<&str>) {
        let Some(mut b) = self.mfds[i].own.take() else { return };
        let Some(p) = self.own_page(&b.id).cloned() else {
            self.mfds[i].own = Some(b);
            return;
        };
        let items = list.unwrap_or(p.items);
        let keyed = names(&items);
        self.mfds[i].own = Some(b);
        let on = self.editing(i);
        self.doc.settle();
        let across = if on { p.cols } else { self.fit_across(i) };
        b = self.mfds[i].own.take().unwrap();
        let flow = across < p.cols;
        b.across = across;
        b.count = ROWS.max(bottom(&items) + on as i32).max(if held.is_some() { b.count } else { 0 });
        let picked = self.owns.edit.as_ref().filter(|_| on).and_then(|e| e.picked.clone());
        let d = &mut self.doc;
        d.class(b.root, "editing", on);
        d.flag(b.bench, "hidden", !on);
        d.flag(b.empty, "hidden", on || !items.is_empty());
        d.flag(b.grid, "hidden", !on && items.is_empty());
        d.put(b.grid, "grid-template-columns", &format!("repeat({across},minmax(0,1fr))"));
        if held.is_none() {
            d.put(b.grid, "grid-template-rows", &if flow { "none".into() } else { format!("repeat({},minmax(var(--row-least),1fr))", b.count) });
            d.put(b.grid, "grid-auto-rows", if flow { "minmax(58px,1fr)" } else { "" });
        }
        let (gone, stay) = std::mem::take(&mut b.tiles).into_iter().partition(|t| !keyed.contains(&t.key));
        b.tiles = stay;
        self.mfds[i].own = Some(b);
        for t in gone {
            self.drop_tile(i, t);
        }
        for (item, key) in items.iter().zip(&keyed) {
            if !self.mfds[i].own.as_ref().unwrap().tiles.iter().any(|t| t.key == *key) {
                let t = self.tile(i, item, key);
                self.mfds[i].own.as_mut().unwrap().tiles.push(t);
            }
        }
        let b = self.mfds[i].own.as_ref().unwrap();
        let mut order: Vec<(&Item, &String)> = items.iter().zip(&keyed).collect();
        order.sort_by_key(|(i, _)| (i.y, i.x));
        let d = &mut self.doc;
        for (n, (item, key)) in order.iter().enumerate() {
            let t = b.tiles.iter().find(|t| t.key == **key).unwrap();
            let w = if flow { ((item.w * across) as f32 / p.cols as f32).round().clamp(1., across as f32) as i32 } else { item.w };
            d.put(t.at, "grid-area", &if flow { format!("auto/auto/span {}/span {w}", item.h) } else { format!("{}/{}/span {}/span {w}", item.y + 1, item.x + 1, item.h) });
            d.put(t.at, "order", &(n + 1).to_string());
            if held != Some(&***key) {
                d.put(t.at, "transform", "");
            }
            d.class(t.at, "picked", picked.as_ref() == Some(*key));
            d.flag(t.at, "data-tile", on);
        }
        if held.is_none() {
            let empty = |x: i32, y: i32| free(&Item { id: String::new(), x, y, w: 1, h: 1, label: None }, x, y, &items);
            let slots: String = if on { (0..b.count).flat_map(|y| (0..across).map(move |x| (x, y))).filter(|&(x, y)| empty(x, y)).map(|(x, y)| format!("<button class=\"slot\" data-do=\"own slot {x} {y}\" style=\"grid-area:{}/{}\">+</button>", y + 1, x + 1)).collect() } else { String::new() };
            d.swap(b.slots, &slots);
        }
        if on {
            self.tools(i);
        }
        if held.is_none() {
            self.measure_own(i);
        }
        self.paint_own(i);
        self.gather_lamps();
    }

    fn drop_tile(&mut self, i: usize, t: Tile) {
        self.mfds[i].keys.retain(|k| !self.doc.within(k.at, t.at));
        match &*t.id {
            "scene" => self.mfds[i].over = None,
            "power" => self.mfds[i].power = None,
            "map" => self.mfds[i].map = None,
            _ => {}
        }
        self.doc.remove(t.at);
    }
    /// What an item is called when it has no name of its own.
    pub(super) fn usual_name(&self, id: &str) -> String {
        match id.strip_prefix("key:") {
            Some(n) => self.def(n).label.into_owned(),
            None => readouts::readouts().find(|r| r.id == id).map_or(id, |r| r.name).into(),
        }
    }
    fn def(&self, n: &str) -> Def {
        buttons().into_iter().flat_map(|g| g.1).find(|k| k.on == n).unwrap_or_else(|| {
            let d = go(pretty(n), n.to_string());
            if self.offered.iter().any(|a| a.name == n && a.holdable) { d.hold(LET_GO) } else { d }
        })
    }
    fn tile(&mut self, i: usize, item: &Item, key: &str) -> Tile {
        let grid = self.mfds[i].own.as_ref().unwrap().grid;
        let at = self.doc.add_to(grid, "<div class=\"tile\"></div>")[0];
        let title = item.label.clone().unwrap_or_else(|| self.usual_name(&item.id));
        let mut none = None;
        let inside = if let Some(n) = item.id.strip_prefix("key:") {
            let def = Def { label: title.clone().into(), ..self.def(n) };
            let long = title.split([' ', '/']).map(|w| w.chars().count()).max().unwrap_or(5).max(5);
            self.add_keys(i, at, vec![def]);
            let b = self.doc.kids(at)[0];
            self.doc.put(b, "--n", &long.to_string());
            b
        } else {
            let kind = readouts::readouts().find(|r| r.id == item.id).map_or("value", |r| r.kind);
            if kind == "mount" {
                let r = self.doc.add_to(at, "<div class=\"panel\"></div>")[0];
                match &*item.id {
                    "scene" => self.mfds[i].over = Some(ship::Over::new(&mut self.doc, r)),
                    "power" => self.mount_power(i, r),
                    "map" => self.open_map(i, r),
                    _ => {}
                }
                let html = face(self, "", &title).0;
                none = Some(self.doc.add_to(r, &format!("<div class=\"readout\">{html}</div>"))[0]);
                r
            } else {
                self.doc.add_to(at, &format!("<div class=\"readout {kind}\"></div>"))[0]
            }
        };
        self.doc.add_to(at, "<span class=\"grip\" data-grip></span>");
        Tile { key: key.into(), id: item.id.clone(), title, at, inside, was: String::new(), none }
    }

    /// The readouts, with what they show now. The keys and bigger panels are painted like those on other pages.
    pub(super) fn paint_own(&mut self, i: usize) {
        let Some(mut b) = self.mfds[i].own.take() else { return };
        if b.tiles.iter().any(|t| t.id == "ring") {
            self.know_ship();
        }
        for t in &mut b.tiles {
            if t.id.starts_with("key:") {
                continue;
            }
            if let Some(none) = t.none {
                let first = self.doc.kids(t.inside)[0];
                let shows = first != none && self.doc.value(first, "hidden").is_none();
                self.doc.flag(none, "hidden", shows);
                continue;
            }
            let html = face(self, &t.id, &t.title).0;
            if html != t.was {
                self.doc.swap(t.inside, &html);
                t.was = html;
            }
        }
        self.mfds[i].own = Some(b);
    }

    /* ---------- changing a page ---------- */
    pub(super) fn begin(&mut self, i: usize, id: &str) {
        if self.editing(i) && self.mfds[i].id == id {
            return;
        }
        self.leave();
        self.owns.edit = Some(Edit { id: id.into(), i, picked: None, undo: vec![], drag: None });
        self.show(i, id);
        self.shown(id);
    }
    /// Ends changing a page, and fetches what others changed in the meantime.
    pub(super) fn leave(&mut self) {
        let Some(e) = self.owns.edit.take() else { return };
        self.drop_editor();
        self.shown(&e.id);
        self.owns.fresh = true;
    }
    /// An MFD is about to show another page.
    pub(super) fn leaving(&mut self, i: usize, id: &str) {
        if self.owns.edit.as_ref().is_some_and(|e| e.i == i && e.id != id) {
            self.owns.edit = None;
            self.owns.fresh = true;
        }
    }
    fn tools(&mut self, i: usize) {
        let e = self.owns.edit.as_ref().unwrap();
        let p = self.own_page(&e.id).unwrap();
        let item = e.picked.as_ref().and_then(|k| Some(&p.items[p.names().iter().position(|n| n == k)?]));
        let about = match item {
            None => "<p class=\"hint\">Drag to move, pull a corner to resize, tap for more.</p>".into(),
            Some(i) => format!("<b>{}</b>{}{}", esc(&i.label.clone().unwrap_or_else(|| self.usual_name(&i.id))), act("own rename", "Rename", ""), act("own remove", "Remove", "")),
        };
        let undo = format!("<button class=\"act\" data-do=\"own undo\"{}>Undo</button>", if e.undo.is_empty() { " disabled" } else { "" });
        let html = format!("<div class=\"acts\">{}{undo}{}{}</div><div class=\"chosen\">{about}</div>", act("own add", "Add", ""), act("own page", "Page", ""), act("own done", "Done", " main"));
        let bench = self.mfds[i].own.as_ref().unwrap().bench;
        self.doc.swap(bench, &html);
    }
    fn picked(&self) -> Option<(usize, String)> {
        let e = self.owns.edit.as_ref()?;
        let k = e.picked.clone()?;
        Some((self.own_page(&e.id)?.names().iter().position(|n| *n == k)?, k))
    }

    /// The buttons over a page that is being changed.
    pub(super) fn own_does(&mut self, i: usize, what: &str) {
        let mut w = what.split(' ');
        let (verb, x, y) = (w.next().unwrap_or(""), w.next().and_then(|n| n.parse().ok()), w.next().and_then(|n| n.parse().ok()));
        match verb {
            "fill" => {
                let id = self.mfds[i].id.clone();
                self.begin(i, &id);
                self.ask(Kind::Picker { buttons: false, at: None, full: false });
            }
            "add" => self.ask(Kind::Picker { buttons: false, at: None, full: false }),
            "slot" => {
                if let Some(e) = &mut self.owns.edit {
                    e.picked = None;
                }
                self.ask(Kind::Picker { buttons: false, at: x.zip(y), full: false });
            }
            "undo" => {
                let Some(p) = self.owns.edit.as_mut().and_then(|e| { e.picked = None; e.undo.pop() }) else { return };
                let id = p.id.clone();
                if let Some(old) = self.owns.list.iter_mut().find(|o| o.id == id) {
                    *old = p;
                }
                self.renamed();
                self.save_page(&id, 400);
                self.shown(&id);
            }
            "page" => self.ask(Kind::Page(None)),
            "rename" => self.picked().into_iter().for_each(|(_, k)| self.ask(Kind::Rename(k))),
            "remove" => {
                if let Some((n, _)) = self.picked() {
                    self.owns.edit.as_mut().unwrap().picked = None;
                    self.change(|p| _ = p.items.remove(n));
                }
            }
            _ => self.leave(),
        }
    }

    /// Puts something on the page, or takes it off again. Gives the new item's name, if its text is still to be written.
    pub(super) fn put_on(&mut self, id: &str, at: &mut Option<(i32, i32)>) -> Option<String> {
        let p = self.own_page(&self.owns.edit.as_ref()?.id)?.clone();
        if id != "text" && let Some(n) = p.items.iter().position(|i| i.id == id) {
            self.change(|p| _ = p.items.remove(n));
            return None;
        }
        let (w, h) = readouts::readouts().find(|r| r.id == id).map_or((1, 1), |r| (r.w, r.h));
        let mut i = Item { id: id.into(), x: 0, y: 0, w: w.min(p.cols), h, label: (id == "text").then(|| "Heading".into()) };
        (i.x, i.y) = match *at {
            Some((x, y)) => {
                (i.x, i.y) = (x.min(p.cols - i.w), y);
                nearest(&i, &p.items, p.cols)
            }
            None => first_free(&i, &p.items, p.cols),
        };
        if at.is_some() {
            *at = Some(if i.x + i.w < p.cols { (i.x + i.w, i.y) } else { (0, i.y + i.h) });
        }
        self.change(|p| p.items.push(i));
        let e = self.owns.edit.as_ref()?;
        (id == "text").then(|| self.own_page(&e.id)?.names().pop()).flatten()
    }
    pub(super) fn relabel(&mut self, key: &str, label: &str) {
        let Some(e) = &self.owns.edit else { return };
        let Some(n) = self.own_page(&e.id).and_then(|p| p.names().iter().position(|k| k == key)) else { return };
        let picked = e.picked.is_some();
        let label = label.trim();
        self.change(|p| {
            let i = &mut p.items[n];
            i.label = if label.is_empty() { (i.id == "text").then(|| "Heading".into()) } else { Some(label.into()) };
        });
        if picked {
            let now = self.own_page(&self.owns.edit.as_ref().unwrap().id).unwrap().names()[n].clone();
            self.owns.edit.as_mut().unwrap().picked = Some(now);
            let i = self.owns.edit.as_ref().unwrap().i;
            self.render(i, None, None);
        }
    }
    pub(super) fn edited(&self) -> Option<&Own> {
        self.own_page(&self.owns.edit.as_ref()?.id)
    }

    /* ---------- moving and resizing ---------- */
    pub(super) fn grab(&mut self, tile: usize, sizing: bool, x: f32, y: f32) -> bool {
        let Some(i) = self.mfds.iter().position(|m| m.own.as_ref().is_some_and(|b| b.tiles.iter().any(|t| t.at == tile))) else { return false };
        if !self.editing(i) || self.owns.edit.as_ref().unwrap().drag.is_some() {
            return false;
        }
        let b = self.mfds[i].own.as_ref().unwrap();
        let key = b.tiles.iter().find(|t| t.at == tile).unwrap().key.clone();
        let scale = self.doc.scale;
        let step = ((self.wide(i, b.across) + GAP) * scale, (self.doc.inside(b.grid).1 + GAP) / b.count as f32 * scale);
        let from = self.doc.scroll(self.mfds[i].view).1;
        self.owns.edit.as_mut().unwrap().drag = Some(Drag { key, sizing, start: (x, y), last: (x, y), from, step, to: None, next: vec![] });
        true
    }
    pub(super) fn drag_to(&mut self, x: f32, y: f32) {
        if let Some(d) = self.owns.edit.as_mut().and_then(|e| e.drag.as_mut()) {
            d.last = (x, y);
            self.drag();
        }
    }
    fn drag(&mut self) {
        let Some(e) = &self.owns.edit else { return };
        let (i, Some(d), Some(p)) = (e.i, &e.drag, self.edited()) else { return };
        let scroll = self.doc.scroll(self.mfds[i].view).1;
        let (dx, dy) = (d.last.0 - d.start.0, d.last.1 - d.start.1 + scroll - d.from);
        let scale = self.doc.scale;
        if d.to.is_none() && dx.hypot(dy) < 8. * scale {
            return;
        }
        let Some(n) = p.names().iter().position(|k| *k == d.key) else { return };
        let (item, key, sizing, step) = (p.items[n].clone(), d.key.clone(), d.sizing, d.step);
        let (cx, cy) = ((dx / step.0).round() as i32, (dy / step.1).round() as i32);
        let to = if sizing {
            let least = match &*item.id { "power" => (3, 3), "map" | "scene" => (2, 2), _ => (1, 1) };
            let room = p.cols - item.x;
            Item { w: (item.w + cx).clamp(least.0.min(room), room), h: (item.h + cy).clamp(least.1, 8), ..item.clone() }
        } else {
            Item { x: (item.x + cx).clamp(0, p.cols - item.w), y: (item.y + cy).clamp(0, 40), ..item.clone() }
        };
        let next = arrange(&p.items, n, to.clone(), p.cols);
        let first = d.to.is_none();
        let same = d.to.as_ref() == Some(&to);
        let b = self.mfds[i].own.as_ref().unwrap();
        let (grid, ghost, count, tile) = (b.grid, b.ghost, b.count, b.tiles.iter().find(|t| t.key == key).unwrap().at);
        if first {
            // Cells keep their size while something moves.
            let row = step.1 / scale - GAP;
            self.doc.class(tile, "held", true);
            self.doc.put(grid, "grid-template-rows", &format!("repeat({count},{row}px)"));
            self.doc.put(grid, "grid-auto-rows", &format!("{row}px"));
        }
        if !sizing {
            self.doc.put(tile, "transform", &format!("translate({}px,{}px)", dx / scale, dy / scale));
        }
        if same {
            return;
        }
        let d = self.owns.edit.as_mut().unwrap().drag.as_mut().unwrap();
        (d.to, d.next) = (Some(to.clone()), next.clone());
        let mut show = next;
        if !sizing {
            // The others make room, and this one follows the finger instead.
            show[n] = item;
            self.doc.flag(ghost, "hidden", false);
            self.doc.put(ghost, "grid-area", &format!("{}/{}/span {}/span {}", to.y + 1, to.x + 1, to.h, to.w));
        }
        self.render(i, Some(show), Some(&key));
    }
    pub(super) fn dropped(&mut self, keep: bool) {
        let Some(e) = &mut self.owns.edit else { return };
        let (i, Some(d)) = (e.i, e.drag.take()) else { return };
        if d.to.is_none() && keep {
            e.picked = if e.picked.as_ref() == Some(&d.key) { None } else { Some(d.key.clone()) };
        }
        let b = self.mfds[i].own.as_ref().unwrap();
        let ghost = b.ghost;
        if let Some(t) = b.tiles.iter().find(|t| t.key == d.key) {
            self.doc.class(t.at, "held", false);
        }
        self.doc.flag(ghost, "hidden", true);
        if keep && d.to.is_some() && self.edited().is_some_and(|p| p.items != d.next) {
            self.change(|p| p.items = d.next);
        } else {
            self.render(i, None, None);
        }
    }

    /* ---------- making, copying and deleting pages ---------- */
    /// The letters on the page's key: the start of the name, or of its first two words, and never ones that are taken.
    fn tag_for(&self, name: &str, id: &str) -> String {
        let up = name.to_uppercase();
        let words: Vec<Vec<char>> = up.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(|w| w.chars().collect()).collect();
        let start: String = match &words[..] {
            [] => "PAGE".into(),
            [one] => one.iter().take(4).collect(),
            [a, b, ..] => a.iter().take(3).chain(&b[..1]).collect(),
        };
        let base = match &*start { "COCK" => "CKPT".into(), "ANAL" => "ANLS".into(), _ => start };
        let taken = |t: &str| PAGES.iter().any(|p| p.0 == t) || self.owns.list.iter().any(|p| p.id != id && p.tag == t);
        (1..).map(|n: usize| if n == 1 { base.clone() } else { base.chars().take(4 - n.to_string().len()).collect::<String>() + &n.to_string() }).find(|t| !taken(t)).unwrap()
    }
    fn full(&mut self) -> bool {
        let is = self.owns.list.len() >= PAGES_MOST;
        if is {
            self.say(&format!("There can be {PAGES_MOST} of your own pages. Delete one first."));
        }
        is
    }
    pub(super) fn new_page(&mut self, i: usize) {
        if !self.full() {
            self.ask(Kind::New(i));
        }
    }
    pub(super) fn make(&mut self, i: usize, name: &str, start: usize) {
        let blank = start == 0;
        let cols = if blank && self.doc.inside(self.mfds[i].view).0 > 900. { 6 } else { 4 };
        let items = STARTS[start].2.iter().map(|&(id, x, y, w, h)| Item { id: id.into(), x, y, w, h, label: None }).collect();
        self.add_page(i, name, cols, items);
        if blank {
            self.ask(Kind::Picker { buttons: false, at: None, full: false });
        }
    }
    fn add_page(&mut self, i: usize, name: &str, cols: i32, items: Vec<Item>) {
        let mut n = Instant::now().elapsed().as_nanos() as i64 + crate::when::now_ms() * 7919;
        let id = loop {
            let id = format!("OWN{}", 100_000 + n % 900_000);
            if self.own_page(&id).is_none() {
                break id;
            }
            n += 1;
        };
        let tag = self.tag_for(name, &id);
        self.owns.list.push(Own { id: id.clone(), name: name.into(), tag, cols, items });
        self.save_page(&id, 0);
        (0..self.mfds.len()).for_each(|i| self.fill_tabs(i));
        self.begin(i, &id);
    }
    pub(super) fn copy_page(&mut self) {
        let Some((p, i)) = self.edited().cloned().zip(self.owns.edit.as_ref().map(|e| e.i)) else { return };
        if !self.full() {
            let name = p.name.chars().take(19).collect::<String>() + " copy";
            self.add_page(i, &name, p.cols, p.items);
        }
    }
    pub(super) fn delete_page(&mut self) {
        if let Some(id) = self.edited().map(|p| p.id.clone()) {
            self.owns.unsent.retain(|u| u.0 != id);
            self.asks.push(Ask::Post("page".into(), json!({ "id": id, "remove": true })));
        }
    }
    pub(super) fn page_details(&mut self, name: &str, tag: &str, cols: i32) {
        let Some(p) = self.edited().cloned() else { return };
        let (name, tag) = (name.trim(), tag.trim().to_uppercase());
        let name = if name.is_empty() { p.name.clone() } else { name.into() };
        let usual = p.tag == self.tag_for(&p.name, &p.id);
        let tag = if !tag.is_empty() && tag != p.tag { tag.chars().take(4).collect() } else if usual { self.tag_for(&name, &p.id) } else { p.tag.clone() };
        self.change(|p| {
            (p.name, p.tag) = (name, tag);
            if cols != p.cols {
                (p.items, p.cols) = (reflow(&p.items, cols), cols);
            }
        });
        self.renamed();
    }
    fn drop_editor(&mut self) {
        let (gone, stay) = std::mem::take(&mut self.dialogs).into_iter().partition(|d| matches!(d.kind, Kind::Picker { .. } | Kind::Page(_) | Kind::Rename(_)));
        self.dialogs = stay;
        for d in Vec::from_iter::<Vec<super::dialogs::Dialog>>(gone) {
            self.doc.remove(d.veil);
        }
        self.write_in(None, "");
    }

    /* ---------- keys on the frame ---------- */
    pub(super) fn fill_tabs(&mut self, i: usize) {
        let html: String = self.order().iter().map(|id| format!("<button data-page=\"{id}\"><i></i>{}</button>", esc(&self.tag_of(id)))).collect();
        self.doc.swap(self.mfds[i].tabs, &html);
        self.mark_tab(i);
    }
    /// Shows which page is open, and scrolls its key into sight.
    pub(super) fn mark_tab(&mut self, i: usize) {
        let (tabs, id) = (self.mfds[i].tabs, self.mfds[i].id.clone());
        let mut open = None;
        for t in self.doc.kids(tabs) {
            let now = self.doc.value(t, "data-page") == Some(&id);
            self.doc.set(t, "aria-pressed", if now { "true" } else { "false" });
            if now {
                open = Some(t);
            }
        }
        if let Some(t) = open {
            self.doc.settle();
            self.doc.measure();
            let (a, b, s) = (self.doc.place(tabs), self.doc.place(t), self.doc.scroll(tabs));
            self.doc.scroll_to(tabs, s.0 + b.x + b.w / 2. - a.x - a.w / 2., s.1 + b.y + b.h / 2. - a.y - a.h / 2.);
        }
    }
    fn gather_lamps(&mut self) {
        let d = &self.doc;
        let all: Vec<(usize, usize)> = d.find(TOP, |d, n| d.value(n, "data-lamp").is_some()).into_iter().filter_map(|n| Some((n, super::LAMPS.iter().position(|l| d.value(n, "data-lamp") == Some(l))?))).collect();
        if all != self.lamps {
            self.lamps = all;
            self.header();
        }
    }
    fn mount_power(&mut self, i: usize, r: usize) {
        self.power_in(i, r);
        let keys = &mut self.mfds[i].keys;
        keys.retain(|k: &Key| !self.doc.within(k.at, r));
    }
}
