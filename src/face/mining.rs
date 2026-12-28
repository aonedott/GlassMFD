//! Mining: one page, with a mode for each kind. The game sends no laser, rock or cargo readings, so each mode has its buttons, what the
//! game does send, and the rocks the game's files list for a place.
use super::keys::*;
use super::read::*;
use super::{Face, shared};
use crate::draw::esc;
use serde_json::Value;

const LASER: &str = "Laser power, the rock's readings and your cargo aren't sent to other apps. Watch those in the game.";
const NAMES: [&str; 4] = ["Ship", "Vehicle", "Hand", "Salvage"];
const SALVAGE: usize = 3;
const PAD: [&str; 12] = ["1", "2", "3", "4", "5", "⌫", "6", "7", "8", "9", "0", "C"];

/// Lines of src/mining.js: a name in the game's files, a name, a system, and the rocks with kind, signature, how common, and what is in them.
pub struct Rocks {
    game: String,
    places: Vec<Value>,
}

impl Rocks {
    pub fn read() -> Rocks {
        let text = shared("/mining.js");
        let build = text.split_once("build: '").map_or("", |t| t.1);
        let game = build.split(['.', '\'']).take(2).collect::<Vec<_>>().join(".");
        Rocks { game, places: text.lines().filter(|l| l.starts_with("[\"")).filter_map(|l| serde_json::from_str(l.trim_end_matches(',')).ok()).collect() }
    }
}

fn name(r: &Value) -> &str {
    r[3][0][0].as_str().unwrap_or("")
}
fn word(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
fn of(p: &Value, mode: usize) -> impl Iterator<Item = &Value> {
    list(&p[3]).iter().filter(move |r| r[0] == mode)
}

#[derive(Clone, PartialEq)]
enum Look {
    Here, // wherever you are
    Places,
    Place(usize, Option<String>), // and one of its rocks
}

pub struct Mining {
    modes: usize,
    state: usize,
    keys: usize,
    scan: usize,
    list: usize,
    board: usize,
    pub blocks: [usize; 3],
    mode: usize,
    open: bool,
    digits: String,
    look: Look,
    was: [String; 4],
}

pub fn keys(mode: usize) -> Vec<Def> {
    let mining = || pick("Mining mode", "v_set_mining_mode", |s| seat(s, 7));
    let scan = || pick("Scanning mode", "v_set_scan_mode", |s| seat(s, 6));
    let ping = || go("Radar ping", "v_invoke_ping").hold("Hold for a stronger ping");
    let more = || [go("Scan", "v_scanning_trigger_scan").hold(LET_GO), go("Narrow focus", "v_inc_scan_focus_level"), go("Widen focus", "v_dec_scan_focus_level"), lights()];
    let laser = || go("Fracture / extract", "v_toggle_mining_laser_type");
    match mode {
        0 => {
            let mut l = vec![mining(), laser(), go("Module 1", "v_mining_use_consumable1"), go("Module 2", "v_mining_use_consumable2"), go("Module 3", "v_mining_use_consumable3"), go("Permanent module", "v_mining_use_permanent_modifier"), scan(), ping()];
            l.extend(more());
            l.extend([gear(), go("Jettison volatile", "v_jettison_volatile_cargo")]);
            l
        }
        1 => {
            let mut l = vec![mining(), laser(), scan(), ping()];
            l.extend(more());
            l.push(go("Flashlight", "toggle_flashlight"));
            l
        }
        2 => vec![go("Flashlight", "toggle_flashlight"), go("Helmet", "toggleEquipHelmet"), go("Wipe visor", "visor_wipe"), go("Inventory", "pc_pit_inventory"), go("mobiGlas", "mobiglas"), go("Star map", "v_starmap")],
        _ => vec![
            pick("Salvage mode", "v_set_salvage_mode", |s| seat(s, 11)), go("All heads", "v_salvage_focus_all_heads"), go("Left head", "v_salvage_focus_left"), go("Right head", "v_salvage_focus_right"), go("Fracture", "v_salvage_focus_fracture"), go("Disintegrate", "v_salvage_focus_disintegrate"),
            go("Change modifier", "v_salvage_cycle_modifiers_focused"), go("Beams closer", "v_salvage_decrease_beam_spacing"), go("Beams wider", "v_salvage_increase_beam_spacing"), go("Turn beams", "v_salvage_toggle_beam_spacing_axis"), go("Gimbal mode", "v_salvage_toggle_gimbal_mode"), go("Center gimbal", "v_salvage_reset_gimbal"),
        ],
    }
}

fn seat_rows(s: &Value, mode: i64) -> String {
    let (v, m) = (ship_of(s), s["actor"]["state"]["operator_mode"].as_i64());
    let name = text(&v["name"]).or(text(&v["class_name"])).unwrap_or("None");
    in_rows(&[("Vehicle", Some(name.into()), false), ("Operator mode", Some(MODES[(m.unwrap_or(0) as usize).min(11)].into()), m == Some(mode))])
}

pub(super) fn reading(s: &Value, mode: usize) -> String {
    match mode {
        0 | 1 => seat_rows(s, 7) + &hint(LASER),
        2 => {
            let a = &s["actor"];
            if !a.is_object() {
                return empty("Your readings show here once you spawn.");
            }
            let (v, e) = (&a["vitals"], &a["environment"]);
            let there = |t: String| e.is_object().then_some(t);
            bar("Health", ratio(&v["health"]))
                + &bar("Oxygen", ratio(&v["oxygen"]))
                + &pairs(&[
                    ("Outside", there(some(&e["external_temperature"], 0) + " °C")),
                    ("Air", there(if e["breathable_atmosphere"] == true { "Breathable" } else { "Not safe" }.into())),
                    ("Gravity", v["gravity"].as_f64().map(|g| num(g, 2) + " g")),
                    ("Radiation", there(some(&e["ambient_radiation_rate"], 2))),
                ])
                + &hint("The game doesn't let other apps use the multi-tool or read the rock, so mine with your own controls.")
        }
        _ => seat_rows(s, 11) + &hint("Beam output, hull left and cargo aren't sent to other apps. Watch those in the game and use the buttons here."),
    }
}

/// Ground vehicles report type 2 and hover ones 3. Without a vehicle, a seat is most likely a laser seat on a ship.
fn follows(s: &Value) -> usize {
    let (v, a) = (ship_of(s), &s["actor"]["state"]);
    let class = word(&v["class_name"]).to_uppercase();
    if a["operator_mode"] == 11 {
        SALVAGE
    } else if v.is_object() {
        (v["type"] == 2 || v["type"] == 3 || class.starts_with("GRIN_ROC") || class.starts_with("ARGO_ATLS")) as usize
    } else if a["locomotion"] == 1 || a["locomotion"] == 2 {
        2
    } else {
        0
    }
}

/// The innermost place the game names that the files list rocks for, else the planet or moon the star map has you on.
fn here(s: &Value, r: &Rocks) -> Option<usize> {
    let names = list(&s["actor"]["state"]["location"]["hierarchy"]);
    let named = names.iter().rev().find_map(|n| r.places.iter().position(|p| word(&p[1]).eq_ignore_ascii_case(word(&n["display_name"]))));
    named.or_else(|| r.places.iter().position(|p| p[0] == s["position"]["body"]))
}

struct Fits {
    name: String,
    count: i64,
    sum: i64,
    kind: i64,
    here: bool,
}
/// A scan shows one number for a rock, and the sum for a group of the same rock. Says whether they fit it exactly.
fn signature(n: i64, kind: usize, here: Option<usize>, rocks: &Rocks) -> (bool, Vec<Fits>) {
    let mut kinds: Vec<(String, i64, Fits)> = vec![];
    for (i, p) in rocks.places.iter().enumerate() {
        for r in list(&p[3]) {
            let (k, sig) = (r[0].as_i64().unwrap_or(0), r[1].as_i64().unwrap_or(1));
            let id = if k > 0 { k.to_string() } else { format!("{sig}{}", name(r)) };
            match kinds.iter_mut().find(|x| x.0 == id) {
                Some(x) => x.2.here |= Some(i) == here,
                None => {
                    let count = ((n as f64 / sig as f64 + 0.5).floor() as i64).clamp(1, 30);
                    let name = if k > 0 { format!("{} mining gems", NAMES[k as usize]) } else { name(r).into() };
                    kinds.push((id, n - count * sig, Fits { name, count, sum: count * sig, kind: k, here: Some(i) == here }));
                }
            }
        }
    }
    let exact = kinds.iter().any(|k| k.1 == 0);
    if exact {
        kinds.retain(|k| k.1 == 0);
        kinds.sort_by_key(|k| (!k.2.here, k.2.kind != kind as i64, k.2.count));
    } else {
        kinds.sort_by_key(|k| (k.1.abs(), k.2.count));
        kinds.truncate(3);
    }
    (exact, kinds.into_iter().map(|k| k.2).collect())
}

/// Orders names the way people do, with 2 before 10.
fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    let key = |s: &str| {
        let mut out: Vec<(String, u64)> = vec![];
        for c in s.to_lowercase().chars() {
            match (c.to_digit(10), out.last_mut()) {
                (Some(d), Some(x)) => x.1 = x.1.wrapping_mul(10).wrapping_add(d as u64 + (x.1 == 0) as u64 * 10),
                (None, Some(x)) if x.1 == 0 => x.0.push(c),
                (None, _) => out.push((c.into(), 0)),
                (Some(d), None) => out.push((String::new(), 10 + d as u64)),
            }
        }
        out
    };
    key(a).cmp(&key(b))
}

impl Mining {
    fn found(&self, rocks: &Rocks, here: Option<usize>) -> String {
        let n = self.digits.parse::<i64>().unwrap_or(0);
        let tell = |n: i64| num(n as f64, 0);
        let out = if n < 1000 {
            hint("Type the number your scan shows over a rock to see which rock it can be. A group of the same rock shows the sum.")
        } else {
            let (exact, all) = signature(n, self.mode, here, rocks);
            let rows: String = all.iter().take(6).map(|k| {
                let sub = if exact { String::new() } else { format!("<small class=\"hint\"> {}</small>", tell(k.sum)) };
                let times = if k.count > 1 { format!(" × {}", k.count) } else { String::new() };
                format!("<div class=\"row{}\"><span>{}{times}{sub}</span><span>{}</span></div>", if k.here { " up" } else { "" }, k.name, if k.here { "Found here" } else if here.is_some() { "Not listed here" } else { "" })
            }).collect();
            let more = if all.len() > 6 { hint(&format!("{} more are possible.", all.len() - 6)) } else { String::new() };
            if exact { rows + &more } else { hint(&format!("No rock adds up to {}. The closest:", tell(n))) + &rows }
        };
        let shown = if self.digits.is_empty() { "Type the number".into() } else { tell(n) };
        let pad: String = PAD.iter().map(|d| format!("<button class=\"key\" data-do=\"mine type {d}\"><span>{d}</span><small></small></button>")).collect();
        format!(
            "<h2><span>Scan signature</span><button class=\"act\" data-do=\"mine open\">{}</button></h2><div class=\"sig\"{}><output>{shown}</output><div class=\"pad\">{pad}</div><div class=\"rocks found\">{out}</div></div>",
            if self.open { "Close" } else { "Look up a number" }, if self.open { "" } else { " hidden" }
        )
    }

    fn rocks(&self, r: &Rocks, here: Option<usize>) -> String {
        let line = |name: &str, sub: String, right: String, to: String| {
            let sub = if sub.is_empty() { sub } else { format!("<small>{}</small>", esc(&sub)) };
            format!("<button class=\"row\" data-do=\"mine {to}\"><span>{}{sub}</span><span>{right}</span></button>", esc(name))
        };
        let all = |title: String, back: &str, to: String, tip: Option<String>, rows: String| {
            let tip = tip.map_or("<p class=\"hint\" hidden></p>".into(), |t| hint(&t));
            format!("<h2><span>{title}</span><button class=\"act\" data-do=\"mine {to}\">{back}</button></h2>{tip}<div class=\"rocks list\">{rows}</div>")
        };
        let (place, rock) = match &self.look { Look::Place(p, rock) => (Some(*p), rock.as_deref()), _ => (here, None) };
        let see = |p: Option<usize>| match p { Some(p) if Some(p) != here => format!("place {p}"), _ => "here".into() };
        if self.look == Look::Places || rock.is_some() {
            let mut fits: Vec<usize> = (0..r.places.len()).filter(|&p| of(&r.places[p], self.mode).any(|x| rock.is_none_or(|n| name(x) == n))).collect();
            let system = |p: usize| ["Stanton", "Pyro", "Nyx", ""].iter().position(|s| *s == word(&r.places[p][2]));
            fits.sort_by(|&a, &b| system(a).cmp(&system(b)).then_with(|| natural(word(&r.places[a][1]), word(&r.places[b][1]))));
            let rows = fits.iter().map(|&p| {
                let l = &r.places[p];
                line(word(&l[1]), if Some(p) == here { "You are here".into() } else { String::new() }, text(&l[2]).unwrap_or("Several systems").into(), see(Some(p)))
            });
            let tip = fits.iter().any(|&p| word(&r.places[p][1]).contains("group")).then(|| "The game's files don't say which Lagrange point or asteroid field is in which group.".to_string());
            return all(rock.map_or("Choose a place".into(), |n| format!("{n} rocks")), "Back", if rock.is_some() { see(place) } else { "here".into() }, tip, rows.collect());
        }
        let Some(at) = place else { return all("What to mine".into(), "Choose a place", "places".into(), Some("No rocks are listed for where you are now. Choose a place to see its rocks.".into()), String::new()) };
        let p = &r.places[at];
        let rows: String = of(p, self.mode).map(|x| {
            let with: Vec<&str> = list(&x[3]).iter().skip(1).map(|o| word(&o[0])).collect();
            let sub: Vec<String> = [text(&x[2]).map(Into::into), (!with.is_empty()).then(|| format!("with {}", with.join(", ")))].into_iter().flatten().collect();
            line(name(x), sub.join(", "), if x[0] == 0 { num(x[1].as_f64().unwrap_or(0.), 0) } else { String::new() }, format!("rock {at} {}", name(x)))
        }).collect();
        let tip = if rows.is_empty() {
            format!("No rocks for {} mining are listed here.", NAMES[self.mode].to_lowercase())
        } else if p[0] == "Nyx1" {
            format!("From the game's Alpha {} files, which don't say how common each one is here. Tap a rock to see where else it is found.", r.game)
        } else {
            format!("From the game's Alpha {} files, most common first. Tap a rock to see where else it is found.", r.game)
        };
        all(format!("{}{}", if place == here { "Here: " } else { "" }, esc(word(&p[1]))), "Choose a place", "places".into(), Some(tip), rows)
    }
}

impl Face {
    pub(super) fn open_mining(&mut self, i: usize) {
        self.rocks.get_or_insert_with(|| Rocks::read().into());
        let page = self.mfds[i].page;
        let d = &mut self.doc;
        let root = d.add_to(page, "<div class=\"mine\"><div class=\"modes\"></div><div class=\"board\"><div class=\"stackcol\"><section class=\"block\"><div class=\"stack state\"></div><div class=\"keys\"></div></section><section class=\"block scan\"></section><section class=\"block\"></section></div></div></div>")[0];
        let q = |c: &str| d.by_class(root, c).unwrap();
        let blocks: [usize; 3] = d.kids(q("stackcol")).try_into().unwrap();
        let open = d.size.0 / d.scale > 700.;
        self.mfds[i].mining = Some(Mining { modes: q("modes"), state: q("state"), keys: q("keys"), scan: blocks[1], list: blocks[2], board: q("board"), blocks, mode: usize::MAX, open, digits: String::new(), look: Look::Here, was: Default::default() });
    }

    fn mining_choice(&self) -> Option<usize> {
        self.prefs.get("mining").and_then(Value::as_u64).map(|m| m as usize).filter(|m| *m < NAMES.len())
    }

    pub(super) fn paint_mining(&mut self, i: usize) {
        let Some(mut m) = self.mfds[i].mining.take() else { return };
        let (choice, auto) = (self.mining_choice(), follows(&self.s));
        let mode = choice.unwrap_or(auto);
        if mode != m.mode {
            m.mode = mode;
            if let Look::Place(..) = m.look {
                m.look = Look::Here;
            }
            m.blocks[1..].iter().for_each(|&b| self.doc.flag(b, "hidden", mode == SALVAGE)); // salvage has no rocks
            self.doc.swap(m.keys, "");
            self.mfds[i].keys.clear();
            self.add_keys(i, m.keys, keys(mode));
            self.mfds[i].fitted.clear();
        }
        let modes = std::iter::once(None).chain((0..4).map(Some)).map(|id| {
            let small = if id.is_some() { String::new() } else if choice.is_some() { "Off".into() } else { format!("{} now", NAMES[mode]) };
            let (at, name) = id.map_or(("auto".into(), "Auto"), |n| (n.to_string(), NAMES[n]));
            format!("<button class=\"key{}\" data-do=\"mine mode {at}\"><span>{name}</span><small>{small}</small></button>", if id == choice { " on" } else { "" })
        });
        let rocks = self.rocks.clone().unwrap();
        let at = here(&self.s, &rocks);
        let now = [modes.collect::<String>(), reading(&self.s, mode), m.found(&rocks, at), m.rocks(&rocks, at)];
        for (n, (new, old)) in [m.modes, m.state, m.scan, m.list].into_iter().zip(now.iter().zip(&m.was)) {
            if new != old {
                self.doc.swap(n, new);
            }
        }
        m.was = now;
        self.mfds[i].mining = Some(m);
    }

    pub(super) fn mining_does(&mut self, i: usize, what: &str) {
        let (verb, rest) = what.split_once(' ').unwrap_or((what, ""));
        if verb == "mode" {
            self.keep("mining", rest.parse::<u64>().map_or("auto".into(), Into::into));
        }
        let Some(m) = &mut self.mfds[i].mining else { return };
        let (list, had) = (m.list, m.look.clone());
        match verb {
            "mode" | "here" => m.look = Look::Here,
            "places" => m.look = Look::Places,
            "place" => m.look = Look::Place(rest.parse().unwrap_or(0), None),
            "rock" => {
                let (p, name) = rest.split_once(' ').unwrap_or((rest, ""));
                m.look = Look::Place(p.parse().unwrap_or(0), Some(name.into()));
            }
            "open" => m.open ^= true,
            _ => match rest {
                "⌫" => _ = m.digits.pop(),
                "C" => m.digits.clear(),
                d => m.digits = (m.digits.clone() + d).trim_start_matches('0').chars().take(6).collect(),
            },
        }
        let moved = had != m.look;
        if verb == "open" || moved {
            self.mfds[i].fitted.clear();
        }
        self.draw_all();
        if moved {
            // Its start comes into sight again.
            self.doc.measure();
            let view = self.mfds[i].view;
            let (at, top) = (self.doc.scroll(view), self.doc.place(list).y - self.doc.place(view).y);
            if top < 0. {
                self.doc.scroll_to(view, at.0, at.1 + top);
            }
        }
    }

    pub(super) fn arrange_mining(&mut self, i: usize, w: f32, h: f32) -> Option<f32> {
        let m = self.mfds[i].mining.as_ref()?;
        let (modes, board) = (m.modes, m.board);
        let blocks: Vec<usize> = m.blocks.iter().copied().take(if m.mode == SALVAGE { 1 } else { 3 }).collect();
        self.doc.settle();
        let top = self.doc.tall(modes) / self.doc.scale + 10.;
        Some(top + self.pack(board, &blocks, w, if h > 0. { h - top } else { 0. }))
    }
}
