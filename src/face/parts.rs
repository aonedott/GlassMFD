//! What a ship has fitted, what its parts need and give, and how the power is split. The figures come from src/power.js, which the web pages use too.
use super::read::*;
use super::shared;
use serde_json::{Map, Value};
use std::collections::HashMap;

/// A part as in a line of PARTS there.
#[derive(Debug)]
pub struct Part {
    pub id: String,
    pub name: String,
    pub size: i64,
    pub class: String,
    pub least: f64,
    pub most: f64,
    pub em: f64,
    pub gives: f64,
    pub ir: f64,
    tags: String,
}

pub struct Parts(HashMap<&'static str, Vec<Part>>);

impl Parts {
    pub fn read() -> Parts {
        let mut all = HashMap::new();
        let mut kind = "";
        for l in shared("/power.js").lines() {
            if let Some(k) = l.strip_suffix(": [").filter(|k| k.bytes().all(|b| b.is_ascii_lowercase())) {
                kind = k;
            } else if l.starts_with("[\"")
                && let Ok(v) = serde_json::from_str::<Vec<Value>>(l.trim_end_matches(','))
            {
                let (word, n) = (|i: usize| v.get(i).and_then(Value::as_str).unwrap_or("").to_string(), |i: usize| v.get(i).and_then(Value::as_f64).unwrap_or(0.));
                let p = Part { id: word(0), name: word(1), size: n(2) as i64, class: word(3), least: n(4), most: n(5), em: n(6), gives: n(7), ir: n(8), tags: word(9) };
                all.entry(kind).or_insert(vec![]).push(p);
            }
        }
        Parts(all)
    }
    pub fn of(&self, kind: &str) -> &[Part] {
        self.0.get(kind).map_or(&[], |l| l)
    }
    pub fn get(&self, s: &Slot) -> Option<&Part> {
        self.of(&s.kind).get(s.part?)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum From {
    Stock,
    Game,
    Pick,
}

/// A place for a part. `stock` and `part` are places in the list of its kind.
#[derive(Clone, Debug)]
pub struct Slot {
    pub id: String,
    pub kind: String,
    pub low: i64,
    pub high: i64,
    pub fixed: bool,
    pub tags: String,
    pub stock: Option<usize>,
    pub part: Option<usize>,
    pub from: From,
}

impl Slot {
    fn takes(&self, p: &Part) -> bool {
        p.tags != "!" && p.size >= self.low && p.size <= self.high && p.tags.is_empty() == self.tags.is_empty() && p.tags.split(' ').all(|t| t.is_empty() || self.tags.split(' ').any(|s| s == t))
    }
    /// The parts to choose from, by their place in the list.
    pub fn options(&self, parts: &Parts) -> Vec<usize> {
        if self.fixed {
            return vec![];
        }
        parts.of(&self.kind).iter().enumerate().filter(|(i, p)| self.takes(p) || self.stock == Some(*i)).map(|(i, _)| i).collect()
    }
}

fn bare(t: &str) -> String {
    t.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect()
}

/// The slots of a ship, by its line of STOCK, with what the player picked and the guns that the game names.
pub fn mounts(line: &Value, picks: &Map<String, Value>, guns: &[String], parts: &Parts) -> Vec<Slot> {
    let mut out: Vec<Slot> = vec![];
    for s in list(&line[6]) {
        let (kind, n) = (s[0].as_str().unwrap_or(""), |i: usize| s[i].as_i64().unwrap_or(0));
        for _ in 0..n(4) {
            let stock = usize::try_from(n(3)).ok().filter(|&i| i < parts.of(kind).len());
            let id = format!("{kind}{}", out.iter().filter(|o| o.kind == kind).count());
            out.push(Slot { id, kind: kind.into(), low: n(1), high: n(2), fixed: n(5) != 0, tags: s[6].as_str().unwrap_or("").into(), stock, part: stock, from: From::Stock });
        }
    }
    // The game sends the names of the guns but not where they are, so each name goes to a mount that has it from the factory, else to the first it fits.
    let mut open: Vec<usize> = (0..out.len()).filter(|&i| out[i].kind == "weapons").collect();
    let all = parts.of("weapons");
    let mut left = vec![];
    for g in guns.iter().map(|g| bare(g)) {
        match open.iter().position(|&i| out[i].stock.is_some_and(|p| bare(&all[p].name) == g)) {
            Some(at) => out[open.remove(at)].from = From::Game,
            None => left.push(g),
        }
    }
    for g in left {
        let fits = |s: &Slot| if s.fixed { None } else { all.iter().position(|p| bare(&p.name) == g && s.takes(p)) };
        if let Some((at, p)) = open.iter().enumerate().find_map(|(at, &i)| Some((at, fits(&out[i])?))) {
            let s = &mut out[open.remove(at)];
            (s.part, s.from) = (Some(p), From::Game);
        }
    }
    for s in out.iter_mut().filter(|s| !s.fixed) {
        let Some(want) = picks.get(&s.id).and_then(Value::as_str) else { continue };
        let all = parts.of(&s.kind);
        let p = if want.is_empty() { None } else { s.stock.filter(|&i| all[i].id == want).or_else(|| all.iter().position(|p| p.id == want && s.takes(p))) };
        if p.is_some() || want.is_empty() {
            (s.part, s.from) = (p, From::Pick); // a part that no longer fits, after a game patch, is passed over
        }
    }
    out
}

/// The figures of a ship with those parts. tools/power.py works them out the same way and checked them against every stock ship.
pub struct Stats {
    pub total: i64,
    guns: Option<(i64, i64)>,
    thrust: Option<(f64, f64)>,
    shields: Option<(usize, Vec<(f64, f64)>)>,
    jump: Option<f64>,
    radars: Option<Vec<(f64, f64)>>,
    life: Vec<(f64, f64, f64)>,
    coolers: Vec<(f64, f64, f64)>,
    extra: Vec<(&'static str, f64)>,
    pub signs: [f64; 5], // IR and EM in SCM, the same in NAV, and the cross-section
}

const GEAR: [&str; 5] = ["tractor", "tow", "mining", "salvage", "snare"];

pub fn loadout(line: &Value, slots: &[Slot], parts: &Parts) -> Stats {
    let n = |v: &Value| v.as_f64().unwrap_or(0.);
    let (pool, run, least, most, em, ir, cs) = (n(&line[0]), line[1].as_i64().unwrap_or(0), n(&line[2][0]), n(&line[2][1]), n(&line[3]), n(&line[4]), n(&line[5]));
    let of = |kind: &str| slots.iter().filter(|s| s.kind == kind).collect::<Vec<_>>();
    let on = |kind: &str| slots.iter().filter(|s| s.kind == kind).filter_map(|s| parts.get(s)).collect::<Vec<_>>();
    let sum = |f: fn(&Part) -> f64, kinds: &[&str]| kinds.iter().flat_map(|k| on(k)).map(f).sum::<f64>();
    let plants = on("plant");
    // Two plants give less than twice one.
    let total: f64 = plants.iter().map(|p| (p.gives / plants.len() as f64 + p.size as f64 * (plants.len() as f64 - 1.) + 0.5).floor()).sum();
    let needs = sum(|p| p.most, &["weapons"]);
    let whole = (needs - 0.001).ceil();
    let size = if pool != 0. { pool } else { whole };
    let shields = on("shields");
    let fed = if run < 0 { shields.len() } else { shields.len().min(run as usize) };
    let share = if needs > 0. && pool > 0. { (pool / needs).min(1.) } else { 1. };
    let up = |f: fn(&Part) -> f64| shields[..fed].iter().map(|p| f(p)).sum::<f64>();
    let with = |more: &[&'static str], gear: bool| more.iter().copied().chain(GEAR.into_iter().filter(|_| gear)).collect::<Vec<_>>();
    let sign = |nav: bool| {
        let load = sum(|p| p.most, &with(&["cooler", "radar", "life"], true)) + needs * share + most + if nav { 0. } else { up(|p| p.most) };
        let heat = load + sum(|p| p.most, &with(&["radar", "life"], true)) + if nav { sum(|p| p.most, &["quantum"]) } else { up(|p| p.most) };
        let cools = sum(|p| p.gives, &["cooler"]);
        let own = if total > 0. { sum(|p| p.em, &["plant"]) / total * load } else { 0. };
        [
            ir * sum(|p| p.ir, &["cooler"]) * heat / if cools > 0. { cools } else { 1. },
            em * (own + sum(|p| p.em, &["cooler", "radar", "life", "snare"]) + sum(|p| p.em, &["weapons"]) * share + if nav { sum(|p| p.em, &["quantum"]) } else { up(|p| p.em) }),
        ]
    };
    let own = |kind: &str| of(kind).into_iter().filter(|s| s.part.or(s.stock).is_some()).map(|s| parts.get(s).map_or((0., 0., 0.), |p| (p.least, p.most, p.gives))).collect::<Vec<_>>();
    let range = |l: Vec<&Part>| l.iter().map(|p| (p.least, p.most)).collect::<Vec<_>>();
    let has = |kind: &str| slots.iter().any(|s| s.kind == kind);
    let ([a, b], [c, d]) = (sign(false), sign(true));
    Stats {
        total: total as i64,
        guns: (has("weapons") && size > 0.).then_some((whole.min(size) as i64, size as i64)),
        thrust: (most > 0.).then_some((least, most)),
        shields: has("shields").then(|| (fed, range(on("shields")))),
        jump: has("quantum").then(|| sum(|p| p.most, &["quantum"])),
        radars: has("radar").then(|| range(on("radar"))),
        life: own("life"),
        coolers: own("cooler"),
        extra: GEAR.into_iter().filter(|k| has(k)).map(|k| (k, sum(|p| p.most, &[k]))).collect(),
        signs: [a, b, c, d, cs],
    }
}

/// A column of pips. Its rungs, from the bottom, are how many pips each block stands for and whether it is spare: a part's least power is
/// one block, and spare pips have nothing to feed.
#[derive(Debug, Clone)]
pub struct Column {
    pub id: String,
    pub kind: &'static str,
    pub least: i64,
    pub cap: i64,
    pub rungs: Vec<(i64, bool)>,
    coolant: f64,
}

pub fn columns(r: Option<&Stats>) -> Vec<Column> {
    let Some(r) = r else { return ["weapons", "engines", "shields"].map(|kind| Column { id: kind.into(), kind, least: 0, cap: 6, rungs: vec![(1, false); 6], coolant: 0. }).into() };
    let mut out: Vec<Column> = vec![];
    if let Some((cap, size)) = r.guns {
        out.push(Column { id: "weapons".into(), kind: "weapons", least: 0, cap, rungs: (0..size).map(|i| (1, i >= cap)).collect(), coolant: 0. });
    }
    let mut add = |kind: &'static str, parts: &[(f64, f64)], fed: usize, coolant: f64| {
        let on = &parts[..fed.min(parts.len())];
        let (least, cap) = (on.iter().map(|p| p.0).sum::<f64>() as i64, on.iter().map(|p| p.1).sum::<f64>() as i64);
        let mut rungs: Vec<(i64, bool)> = on.iter().map(|p| (p.0 as i64, false)).filter(|p| p.0 > 0).collect();
        rungs.extend((least..cap).map(|_| (1, false)));
        parts.iter().skip(fed).for_each(|p| rungs.extend((0..p.1 as i64).map(|_| (1, true))));
        let id = if matches!(kind, "cooler" | "life") { format!("{kind}{}", out.len()) } else { kind.into() };
        out.push(Column { id, kind, least, cap, rungs, coolant });
    };
    if let Some(t) = r.thrust {
        add("engines", &[t], 1, 0.);
    }
    if let Some((fed, s)) = &r.shields {
        add("shields", s, *fed, 0.);
    }
    if let Some(j) = r.jump {
        add("quantum", &[(j, j)], 1, 0.);
    }
    if let Some(l) = &r.radars {
        add("radar", l, l.len(), 0.);
    }
    r.life.iter().for_each(|p| add("life", &[(p.0, p.1)], 1, 0.));
    r.coolers.iter().for_each(|p| add("cooler", &[(p.0, p.1)], 1, if p.1 > 0. { p.2 / p.1 } else { 0. }));
    r.extra.iter().for_each(|&(kind, n)| add(kind, &[(n, n)], 1, 0.));
    out
}

/// Can the game switch this off by itself?
fn switched(kind: &str) -> bool {
    matches!(kind, "weapons" | "engines" | "shields" | "radar" | "life" | "cooler")
}

/// Our own starting split, as the game's isn't in its files or its telemetry: the least each part runs on, enough cooling for that,
/// then a pip at a time to whichever of weapons, shields, thrusters and radar is lowest. The moves come on top, from free pips first.
/// Gives the pips of each column and how many are free.
pub fn split(r: Option<&Stats>, cols: &[Column], locked: &[bool], off: &[bool], moves: &Value) -> (Vec<i64>, i64) {
    let open: Vec<usize> = (0..cols.len()).filter(|&i| !locked[i]).collect();
    let of = |kinds: &[&str]| kinds.iter().flat_map(|k| open.iter().copied().filter(|&i| cols[i].kind == *k)).collect::<Vec<_>>();
    let mut at = vec![0i64; cols.len()];
    let total = r.map_or(i64::MAX, |r| r.total);
    if r.is_none() {
        open.iter().for_each(|&i| at[i] = 3);
    } else {
        let coolers = of(&["cooler"]);
        let extra: i64 = coolers.iter().map(|&i| cols[i].cap - cols[i].least).sum();
        for k in 0.. {
            at.fill(0);
            let (mut left, mut spare) = (total, k);
            let mut give = |at: &mut Vec<i64>, i: usize, n: i64| {
                let ok = n <= left && n > 0;
                if ok {
                    at[i] += n;
                    left -= n;
                }
                ok
            };
            for i in of(&["engines", "shields", "quantum", "radar", "life", "cooler"]) {
                give(&mut at, i, cols[i].least);
            }
            for &i in &coolers {
                while spare > 0 && at[i] > 0 && at[i] < cols[i].cap && give(&mut at, i, 1) {
                    spare -= 1;
                }
            }
            for &i in open.iter().filter(|&&i| !switched(cols[i].kind) && cols[i].kind != "quantum") {
                give(&mut at, i, cols[i].least);
            }
            loop {
                let fill = |i: usize| if cols[i].cap > 0 { at[i] as f64 / cols[i].cap as f64 } else { 1. };
                let next = of(&["weapons", "shields", "engines", "radar"]).into_iter().filter(|&i| fill(i) < 1. && (at[i] > 0 || cols[i].least == 0)).min_by(|&a, &b| fill(a).total_cmp(&fill(b)));
                if !next.is_some_and(|i| give(&mut at, i, 1)) {
                    break;
                }
            }
            let heat = total - left + of(&["shields", "quantum", "radar", "life"]).iter().map(|&i| at[i]).sum::<i64>();
            if k >= extra || coolers.iter().map(|&i| at[i] as f64 * cols[i].coolant).sum::<f64>() >= heat as f64 {
                break;
            }
        }
    }
    open.iter().filter(|&&i| off[i]).for_each(|&i| at[i] = 0); // switching something off frees its pips
    let mine: Vec<usize> = of(&["weapons", "engines", "shields"]).into_iter().filter(|&i| !off[i]).collect();
    let was = at.clone();
    for &i in &mine {
        let (c, m) = (&cols[i], &moves[&cols[i].id]);
        let from = match m[0].as_i64().unwrap_or(0) { 0 => was[i], f if f > 0 => c.cap, _ => c.least };
        at[i] = was[i].min(c.least).max(c.cap.min(from + m[1].as_i64().unwrap_or(0)));
    }
    let mut over = at.iter().sum::<i64>().saturating_sub(total);
    while over > 0 {
        let Some(i) = mine.iter().copied().filter(|&i| at[i] > cols[i].least).min_by_key(|&i| (at[i] > was[i], -at[i])) else { break };
        at[i] -= 1;
        over -= 1;
    }
    let free = total - at.iter().sum::<i64>();
    (at, free)
}
