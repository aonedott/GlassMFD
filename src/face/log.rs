//! The trip log and history. The hub keeps them, so every screen shows the same trips. The updates hold the trip so far and a number that
//! changes when a past trip does; everything else is fetched when a page needs it.
use super::read::*;
use super::{Ask, Face};
use crate::draw::esc;
use crate::when::{MONTHS, day, here, midnight, month, time};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// What one place that shows the log is at.
pub struct Log {
    pub view: String, // now, past, sums, or the id of a past trip
    days: i64,
    bar: Option<usize>,
    shown: usize,
    sure: Option<Instant>,
}

impl Log {
    pub fn new(view: &str) -> Log {
        Log { view: view.into(), days: 30, bar: None, shown: 20, sure: None }
    }
    fn is_sure(&self) -> bool {
        self.sure.is_some_and(|t| t.elapsed() < Duration::from_secs(4))
    }
}

/// What was fetched, with the version of it, and what is on its way.
#[derive(Default)]
pub struct Book {
    pub got: HashMap<String, (String, Value)>,
    pub busy: HashMap<String, (String, Instant)>,
}

fn n(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.)
}
pub fn span(s: f64) -> String {
    let m = round(s / 60.);
    if m < 60 { format!("{m} min") } else { format!("{} h {} min", num((m / 60) as f64, 0), m % 60) }
}
pub fn plus(v: f64) -> String {
    format!("{}{}", if v > 0. { "+" } else if v < 0. { "\u{2212}" } else { "" }, num(v.abs(), 0))
}
fn short(v: f64) -> String {
    let a = v.abs();
    format!("{}{}", if v < 0. { "\u{2212}" } else { "" }, if a >= 1e6 { num(a / 1e6, (a < 1e7) as usize) + "M" } else if a >= 1e4 { num(a / 1e3, 0) + "K" } else { num(a, 0) })
}
fn hour(at: &Value) -> String {
    at.as_f64().map_or("--".into(), |t| time(t as i64, false))
}
pub fn profit(t: &Value) -> f64 {
    n(&t["earned"]) - n(&t["spent"])
}
pub fn rate(t: &Value) -> Option<String> {
    (n(&t["seconds"]) >= 600.).then(|| plus(round(profit(t) / n(&t["seconds"]) * 3600.) as f64)) // a few minutes say nothing about an hour
}

fn figures(t: &Value, more: &[(&str, Option<String>)]) -> String {
    let sum = profit(t);
    let count = |k: &str| t[k].as_i64().filter(|v| *v != 0).map(|v| v.to_string());
    let mut list = vec![
        ("Per hour", Some(rate(t).unwrap_or("After 10 min".into()))),
        ("Played", Some(span(n(&t["seconds"])))),
        ("Trips", t["trips"].as_i64().map(|v| v.to_string())),
        ("Earned", Some(num(n(&t["earned"]), 0))),
        ("Spent", Some(num(n(&t["spent"]), 0))),
        ("Traveled", Some(dist(n(&t["far"])))),
        ("Quantum trips", t["jumps"].as_i64().map(|v| v.to_string())),
        ("Top speed", Some(fast(&t["top"])).filter(|_| n(&t["top"]) != 0.).map(|f| format!("{} {}", f.0, f.1))),
        ("Deaths", count("deaths")),
    ];
    list.extend(more.iter().cloned());
    format!("<div class=\"take\"><b>{}</b> aUEC {}</div>{}", plus(sum), if sum < 0. { "loss" } else { "profit" }, pairs(&list))
}

fn contract(s: &Value) -> String {
    let c = &s["actor"]["state"]["tracked_contract"]["details"];
    if !c.is_object() {
        return String::new();
    }
    let left = c["ends_at_unix_ms"].as_f64().zip(s["header"]["game_time_unix_ms"].as_f64()).map(|(a, b)| (a - b) / 1000.).filter(|l| *l > 0.);
    let left = left.map_or(String::new(), |l| if l >= 3600. { format!(", {} h {} min left", (l / 3600.) as i64, (l % 3600. / 60.) as i64) } else { format!(", {} left", clock(&l.into())) });
    let word = |v: &Value| esc(v.as_str().unwrap_or(""));
    format!(
        "<div><h2>Contract{}</h2><p>{}, {} of {} done{left}</p><p class=\"hint\">{}</p></div>",
        text(&c["giver_name"]).map_or(String::new(), |g| " from ".to_string() + &esc(g)), word(&c["title"]), n(&c["objectives_completed"]), n(&c["objectives_total"]), word(&c["current_objective"]["text"])
    )
}

fn entry(e: &Value) -> String {
    let (word, place) = (esc(e["text"].as_str().unwrap_or("")), text(&e["place"]).map(esc));
    let say = match e["kind"].as_str().unwrap_or("") {
        "money" => {
            let (skip, amount) = (e["skip"] == true, n(&e["amount"]));
            let more: Vec<String> = [Some(&word).filter(|w| !w.is_empty()).map(|w| format!("Likely for {w}")), place.map(|p| format!("At {p}")), skip.then(|| "Not counted".into())].into_iter().flatten().collect();
            let more = if more.is_empty() { String::new() } else { format!("<small>{}</small>", more.join(". ")) };
            return format!(
                "<button class=\"row entry{}\" data-do=\"log count {} {skip}\"><i>{}</i><em>{}{more}</em><b>{}</b></button>",
                if skip { " skip" } else if amount > 0. { " in" } else { "" }, e["n"], hour(&e["at"]), if amount > 0. { "Received" } else { "Paid" }, plus(amount)
            );
        }
        "ship" => format!("Boarded {word}"),
        "place" => format!("At {word}"),
        "jump" => format!("Quantum travel to {}", if word.is_empty() { "an unknown point" } else { &word }),
        "crime" => format!("CrimeStat is now {}", n(&e["amount"])),
        "death" => format!("Died{}", place.map_or(String::new(), |p| format!("<small>Near {p}</small>"))),
        _ => return String::new(),
    };
    format!("<div class=\"row entry\"><i>{}</i><em>{say}</em></div>", hour(&e["at"]))
}

fn trip_row(t: &Value) -> String {
    format!(
        "<button class=\"row entry past\" data-do=\"log see {}\"><em>{}<small>{}, {}</small></em><b>{}{}</b></button>",
        esc(t["id"].as_str().unwrap_or("")), day(n(&t["start"]) as i64), hour(&t["start"]), span(n(&t["seconds"])), plus(profit(t)), rate(t).map_or(String::new(), |r| format!("<small>{r} an hour</small>"))
    )
}

fn more(all: usize, shown: usize) -> String {
    if all > shown { format!("<button class=\"act\" data-do=\"log more\">Show {} more</button>", (all - shown).min(50)) } else { String::new() }
}
fn entries(f: &Value, shown: usize) -> String {
    let l = list(&f["entries"]);
    let tip = if l.iter().any(|e| e["kind"] == "money") { hint("Tap a payment to leave it out of the profit, such as a new ship.") } else { String::new() };
    format!("{tip}<div>{}</div>{}", l.iter().rev().take(shown).map(entry).collect::<String>(), more(l.len(), shown))
}

struct Bar {
    name: String,
    trips: usize,
    sum: f64,
    seconds: f64,
}
impl Bar {
    fn says(&self) -> String {
        if self.trips > 0 { format!("{}: {} aUEC in {}", self.name, plus(self.sum), span(self.seconds)) } else { format!("{}: no trips", self.name) }
    }
}

/// Trips added up, and put in days, weeks or months to draw.
struct Totals {
    sum: Value,
    unit: &'static str,
    bars: Vec<Bar>,
    jobs: Vec<(String, (i64, f64))>,
    ships: Vec<(String, f64)>,
}

fn totals(trips: &[&Value], days: i64, now: i64) -> Totals {
    let start = |t: &Value| n(&t["start"]) as i64;
    let from = midnight(now, (days - 1).max(0));
    let list: Vec<&Value> = trips.iter().copied().filter(|t| days == 0 || start(t) >= from).collect();
    let add = |k: &str| list.iter().map(|t| n(&t[k])).sum::<f64>();
    let top = list.iter().map(|t| n(&t["top"])).fold(0., f64::max);
    let sum = json!({ "trips": list.len(), "seconds": add("seconds"), "earned": add("earned"), "spent": add("spent"), "far": add("far"), "top": top, "jumps": add("jumps") as i64, "deaths": add("deaths") as i64 });
    let (mut jobs, mut ships): (Vec<(String, (i64, f64))>, Vec<(String, f64)>) = (vec![], vec![]);
    for t in &list {
        for (name, j) in t["jobs"].as_object().into_iter().flatten() {
            let (times, paid) = (j[0].as_i64().unwrap_or(0), n(&j[1]));
            match jobs.iter_mut().find(|x| x.0 == *name) {
                Some(x) => x.1 = (x.1.0 + times, x.1.1 + paid),
                None => jobs.push((name.clone(), (times, paid))),
            }
        }
        for (name, s) in t["ships"].as_object().into_iter().flatten() {
            match ships.iter_mut().find(|x| x.0 == *name) {
                Some(x) => x.1 += n(s),
                None => ships.push((name.clone(), n(s))),
            }
        }
    }
    jobs.sort_by(|a, b| b.1.1.total_cmp(&a.1.1));
    ships.sort_by(|a, b| b.1.total_cmp(&a.1));
    let bar = |a: i64, b: i64, name: String| {
        let l: Vec<_> = list.iter().filter(|t| (a..b).contains(&start(t))).collect();
        Bar { name, trips: l.len(), sum: l.iter().map(|t| profit(t)).sum(), seconds: l.iter().map(|t| n(&t["seconds"])).sum() }
    };
    let today = midnight(now, 0);
    let back = |k: i64| midnight(now + if k < 0 { 86400 } else { 0 }, k.max(0));
    let weeks = list.iter().map(|t| start(t)).min().map_or(1, |f| ((today - f) as f64 / 604_800.).ceil() as i64 + 1);
    let (unit, bars) = if days > 0 {
        ("day", (0..days).rev().map(|k| bar(back(k), back(k - 1), day(back(k)))).collect())
    } else if weeks <= 26 {
        let name = |at: i64| day(at).split_once(", ").map_or(String::new(), |d| format!("Week to {}", d.1));
        ("week", (0..weeks.max(4)).rev().map(|k| bar(back(k * 7 + 6), back(k * 7 - 1), name(back(k * 7)))).collect())
    } else {
        let next = |k: i64| if k > 0 { month(now, k - 1) } else { i64::MAX };
        let name = |at: i64| format!("{} {}", MONTHS[here(at)[1] as usize - 1], here(at)[0]);
        ("month", (0..((weeks as f64 / 4.3).ceil() as i64 + 1).min(24)).rev().map(|k| bar(month(now, k), next(k), name(month(now, k)))).collect())
    };
    Totals { sum, unit, bars, jobs, ships }
}

fn chart(t: &Totals, pick: Option<usize>) -> String {
    let (top, low) = t.bars.iter().fold((0f64, 0f64), |(a, b), x| (a.max(x.sum), b.min(x.sum)));
    let all = if top == low { 1. } else { top - low };
    let at = |v: f64| (top - v) / all * 100.;
    let bars: String = t.bars.iter().enumerate().map(|(i, b)| {
        let line = if b.sum != 0. { format!("<i class=\"{}\" style=\"top:{:.3}%;height:{:.3}%\"></i>", if b.sum < 0. { "loss" } else { "" }, at(b.sum.max(0.)), b.sum.abs() / all * 100.) } else { String::new() };
        format!("<button data-do=\"log bar {i}\"{}>{line}</button>", if pick == Some(i) { " class=\"pick\"" } else { "" })
    }).collect();
    format!(
        "<div><h2>Profit by {}</h2><div class=\"profits\"><u style=\"top:{:.3}%\"></u>{}{}{bars}</div><p class=\"hint ends2\"><span>{}</span><span>{}</span></p></div>",
        t.unit, at(0.), if top > 0. { format!("<span>{}</span>", short(top)) } else { String::new() }, if low < 0. { format!("<span class=\"low\">{}</span>", short(low)) } else { String::new() }, t.bars[0].name, t.bars[t.bars.len() - 1].name
    )
}

impl Face {
    /// Something from the history: what is here already, and it is fetched when it isn't or has changed.
    fn from_book(&mut self, path: &str, key: &str) -> Option<Value> {
        let got = self.book.got.get(path);
        if got.is_none_or(|g| g.0 != key) && self.book.busy.get(path).is_none_or(|b| b.1.elapsed() > Duration::from_secs(5)) {
            self.book.busy.insert(path.into(), (key.into(), Instant::now()));
            self.asks.push(Ask::Get(path.into()));
        }
        self.book.got.get(path).map(|g| g.1.clone())
    }
    fn past_trips(&mut self) -> Option<Value> {
        let key = format!("{}{}", if self.s["link"]["demo"] == true { "demo" } else { "real" }, self.s["log"]["version"]);
        if self.book.got.get("history").is_some_and(|g| g.0[..4] != key[..4]) {
            self.book.got.remove("history");
        }
        self.from_book("history", &key)
    }
    fn full_trip(&mut self, t: &Value) -> Option<Value> {
        self.from_book(&format!("history/{}", t["id"].as_str().unwrap_or("")), &t["version"].to_string())
    }

    /// Writes it again once a second, or at once when `when` is empty.
    pub(super) fn paint_log(&mut self, l: &mut super::Logged) {
        if l.when.is_none_or(|t| t.elapsed() > Duration::from_millis(950)) {
            l.when = self.s.is_object().then(Instant::now);
            let html = self.log_html(&l.log);
            self.doc.swap(l.at, &html);
        }
    }

    fn log_html(&mut self, g: &Log) -> String {
        let (l, live) = (self.s["log"].clone(), self.s["link"]["status"] == "live");
        let note = match l["saving"].as_str() {
            Some("off") => "Trip history is turned off in the hub’s settings, so new trips aren’t kept.",
            Some("failed") => "The hub can’t save the trip history. Check that it may write to its own folder.",
            _ => "",
        };
        let now = &l["now"];
        let (mut a, mut b, mut c, mut t) = (String::new(), String::new(), String::new(), String::new());
        if !l.is_object() {
            a = empty(if self.s["link"].is_object() { "Glasspit Hub on the gaming PC is an older version. Update it to see your trips." } else { "Loading" });
        } else if g.view == "now" {
            t = note.into();
            if !now.is_object() {
                a = empty("A trip starts once you spawn. Payments, arrivals and quantum trips then show up here by themselves.");
            } else {
                let f = self.full_trip(now);
                let net = &self.s["game"]["debug"];
                let part = |v: &Value, unit: &str| v.as_f64().filter(|v| live && *v != 0.).map(|v| num(v, 0) + unit);
                a = figures(now, &[("Ping", part(&net["network"]["ping_ms"], " ms")), ("Server rate", part(&net["server"]["fps"], " fps"))]);
                if live {
                    a += &contract(&self.s);
                }
                c = f.map_or(String::new(), |f| entries(&f, g.shown));
            }
        } else if let Some(r) = self.past_trips() {
            let trips = list(&r["trips"]);
            let one = trips.iter().find(|t| t["id"] == *g.view);
            if let Some(one) = one {
                let f = self.full_trip(one);
                let mut ships: Vec<(&String, f64)> = one["ships"].as_object().into_iter().flatten().map(|(k, v)| (k, n(v))).filter(|s| s.1 >= 60.).collect();
                ships.sort_by(|a, b| b.1.total_cmp(&a.1));
                let start = n(&one["start"]) as i64;
                a = format!("<button class=\"act\" data-do=\"log see past\">Back to past trips</button><h2 class=\"date\">{} {}, {} to {}</h2>{}", day(start), here(start)[0], hour(&one["start"]), hour(&one["end"]), figures(one, &[]));
                if !ships.is_empty() {
                    a += &in_rows(&ships.iter().map(|(k, s)| (&***k, Some(span(*s)), false)).collect::<Vec<_>>());
                }
                c = f.map_or(String::new(), |f| entries(&f, g.shown));
                if self.at_hub {
                    c += &format!("<button class=\"act\" data-do=\"log forget\">{}</button>", if g.is_sure() { "Tap again to delete it for good" } else { "Delete this trip" });
                }
            } else if g.view != "sums" {
                t = note.into();
                if trips.is_empty() {
                    a = empty("Finished trips are kept here. A trip ends once you have been out of the game for half an hour.");
                } else {
                    c = format!("<div>{}</div>{}", trips.iter().take(g.shown).map(trip_row).collect::<String>(), more(trips.len(), g.shown));
                }
            } else {
                let all: Vec<&Value> = Some(now).filter(|n| n.is_object()).into_iter().chain(trips).collect();
                let sums = totals(&all, g.days, self.now / 1000);
                a = format!("<div class=\"seg\">{}</div>", [(7, "7 days"), (30, "30 days"), (0, "All")].map(|(n, t)| format!("<button class=\"act\" data-do=\"log days {n}\" aria-pressed=\"{}\">{t}</button>", n == g.days)).concat());
                if sums.sum["trips"] == 0 {
                    b = empty("No trips in this time.");
                } else {
                    b = figures(&sums.sum, &[]) + &chart(&sums, g.bar);
                    let best = sums.bars.iter().reduce(|a, b| if b.sum > a.sum { b } else { a }).unwrap();
                    t = match g.bar.and_then(|i| sums.bars.get(i)) {
                        Some(b) => b.says(),
                        None if best.sum > 0. => format!("Best: {}", best.says()),
                        None => String::new(),
                    };
                }
                let part = |title: &str, l: Vec<(String, String)>| if l.is_empty() { String::new() } else { format!("<div><h2>{title}</h2>{}</div>", in_rows(&l.iter().map(|(a, b)| (&**a, Some(b.clone()), false)).collect::<Vec<_>>())) };
                c = part("Contracts that likely paid", sums.jobs.iter().take(8).map(|(name, (k, v))| (if *k > 1 { format!("{name} ×{k}") } else { name.clone() }, plus(*v))).collect());
                c += &part("Ships flown", sums.ships.iter().take(8).map(|(name, s)| (name.clone(), span(*s))).collect());
            }
        } else {
            a = empty("Loading");
        }
        let on = if matches!(&*g.view, "now" | "sums") { &*g.view } else { "past" };
        let tabs = [("now", "This trip"), ("past", "Past trips"), ("sums", "Totals")].map(|(v, t)| format!("<button class=\"act\" data-do=\"log see {v}\" aria-pressed=\"{}\">{t}</button>", v == on)).concat();
        let off = |s: &str| if s.is_empty() { " hidden" } else { "" };
        format!(
            "<div class=\"log\"><div class=\"seg\">{tabs}</div><div class=\"stack\"{}>{a}</div><div class=\"stack\"{}>{b}</div><p class=\"hint\"{}>{}</p><div class=\"stack\"{}>{c}</div></div>",
            off(&a), off(&b), off(&t), esc(&t), off(&c)
        )
    }

    /// A tap in the log. Says whether it now shows something else, which starts at the top.
    pub(super) fn log_does(&mut self, g: &mut Log, what: &str) -> bool {
        let (verb, rest) = what.split_once(' ').unwrap_or((what, ""));
        match verb {
            "see" => {
                *g = Log { days: g.days, ..Log::new(rest) };
                return true;
            }
            "days" => (g.days, g.bar) = (rest.parse().unwrap_or(30), None),
            "bar" => g.bar = rest.parse().ok(),
            "more" => g.shown += 50,
            "count" => {
                let (n, skip) = rest.split_once(' ').unwrap_or((rest, "false"));
                let id = if g.view == "now" { self.s["log"]["now"]["id"].clone() } else { g.view.clone().into() };
                self.asks.push(Ask::Post("history".into(), json!({ "id": id, "n": n.parse::<i64>().unwrap_or(0), "counts": skip == "true" })));
            }
            "forget" if g.is_sure() => {
                self.asks.push(Ask::Post("forget".into(), json!({ "id": g.view })));
                *g = Log { days: g.days, ..Log::new("past") };
                return true;
            }
            _ => g.sure = Some(Instant::now()),
        }
        false
    }

    pub(super) fn log_answered(&mut self, path: &str, sent: &Value, r: Option<Value>) {
        match (path, r) {
            ("forget", None) => self.say("Couldn't delete it."),
            ("forget", _) => {}
            ("history", None) if sent.is_object() => self.say("Couldn't change that."),
            ("history", Some(r)) if sent.is_object() => {
                self.book.got.insert(format!("history/{}", sent["id"].as_str().unwrap_or("")), (r["version"].to_string(), r));
                self.say(if sent["counts"] == true { "Counted in the profit again." } else { "Left out of the profit. Tap it again to count it." });
            }
            (_, r) => {
                let was = self.book.busy.remove(path);
                if let (Some((key, _)), Some(r)) = (was, r) {
                    // A trip that is changing says itself which version it is.
                    let key = r["version"].as_i64().filter(|_| path != "history").map_or(key, |v| v.to_string());
                    self.book.got.insert(path.into(), (key, r));
                }
            }
        }
        for l in self.logs() {
            l.when = None;
        }
        self.draw_all();
    }
}
