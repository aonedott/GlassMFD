//! The trip history: time played, money, ships and places, worked out from the telemetry. Each trip is one small file in the
//! history folder beside the hub. It stays on this PC; only paired devices can look at it.
use crate::web::{Store, built_in};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, Thread};
use std::time::Duration;
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Time::FileTimeToSystemTime;

const BREAK: f64 = 1800.0; // seconds away from the game that end a trip
const BRIEF: f64 = 60.0; // after a longer gap a different balance isn't counted: it may even be another game version's
const NEAR: f64 = 15.0; // seconds between a payment and the end of the contract it probably belongs to
const MOST: usize = 400; // entries in a trip; others make room beyond this, payments never do

/// One line of the log. Kinds: money, ship, place, jump, crime, death.
struct Entry {
    n: i64,
    at: i64,
    amount: i64,
    kind: String,
    text: String,
    place: String,
    skip: bool, // the player left this payment out of the profit
}

impl Entry {
    fn data(&self) -> Value {
        let mut m = json!({ "n": self.n, "at": self.at, "kind": self.kind });
        if !self.text.is_empty() {
            m["text"] = json!(self.text);
        }
        if !self.place.is_empty() {
            m["place"] = json!(self.place);
        }
        if self.kind == "money" || self.kind == "crime" {
            m["amount"] = self.amount.into();
        }
        if self.skip {
            m["skip"] = true.into();
        }
        m
    }
}

#[derive(Default)]
struct Trip {
    id: String,
    start: i64,
    end: i64,
    seconds: f64,
    far: f64,
    top: f64,
    jumps: i64,
    deaths: i64,
    version: i64,                // changes with the entries, so a page knows when to fetch them again
    ships: BTreeMap<String, f64>, // seconds in each
    entries: Vec<Entry>,
}

impl Trip {
    fn add(&mut self, kind: &str, now: f64, text: &str) -> &mut Entry {
        if self.entries.len() >= MOST
            && let Some(i) = self.entries.iter().position(|e| e.kind != "money")
        {
            self.entries.remove(i);
        }
        self.version += 1;
        let n = self.entries.last().map_or(1, |e| e.n + 1);
        self.entries.push(Entry { n, at: now as i64, amount: 0, kind: kind.into(), text: text.into(), place: String::new(), skip: false });
        self.entries.last_mut().unwrap()
    }

    fn paid(&self) -> bool {
        self.entries.iter().any(|e| e.kind == "money")
    }

    fn latest(&self, kind: &str) -> &str {
        self.entries.iter().rfind(|e| e.kind == kind).map_or("", |e| &e.text)
    }

    /// Everything but the entries, with what the money entries add up to.
    fn summary(&self) -> Value {
        let (mut earned, mut spent, mut jobs) = (0, 0, BTreeMap::<&str, [i64; 2]>::new());
        for e in self.entries.iter().filter(|e| e.kind == "money" && !e.skip) {
            if e.amount <= 0 {
                spent -= e.amount;
                continue;
            }
            earned += e.amount;
            if !e.text.is_empty() {
                let [count, sum] = jobs.entry(&e.text).or_default();
                (*count, *sum) = (*count + 1, *sum + e.amount);
            }
        }
        let whole = |d: f64| d.round() as i64;
        let ships: BTreeMap<_, _> = self.ships.iter().map(|(name, s)| (name, whole(*s))).collect();
        json!({ "id": self.id, "version": self.version, "start": self.start, "end": self.end, "seconds": whole(self.seconds), "earned": earned, "spent": spent,
            "far": whole(self.far), "top": whole(self.top), "jumps": self.jumps, "deaths": self.deaths, "ships": ships, "jobs": jobs })
    }

    fn data(&self) -> Value {
        let mut m = self.summary();
        m["entries"] = self.entries.iter().map(Entry::data).collect();
        m
    }

    /// Reads what data wrote. shift moves all its times, for the pretend trips.
    fn read(id: String, m: &Value, shift: i64) -> Option<Trip> {
        let real = |k: &str| m[k].as_f64().unwrap_or(0.0);
        let whole = |k: &str| real(k) as i64;
        let entry = |e: &Value| {
            let (whole, text) = (|k: &str| e[k].as_f64().unwrap_or(0.0) as i64, |k: &str| words(&e[k]).to_string());
            Entry { n: whole("n"), at: whole("at") + shift, amount: whole("amount"), kind: text("kind"), text: text("text"), place: text("place"), skip: e["skip"] == true }
        };
        let t = Trip {
            id,
            start: whole("start") + shift,
            end: whole("end") + shift,
            seconds: real("seconds"),
            far: real("far"),
            top: real("top"),
            jumps: whole("jumps"),
            deaths: whole("deaths"),
            version: whole("version"),
            ships: m["ships"].as_object().into_iter().flatten().map(|(name, s)| (name.clone(), s.as_f64().unwrap_or(0.0))).collect(),
            entries: m["entries"].as_array().into_iter().flatten().map(entry).collect(),
        };
        (t.start > 0 && t.end >= t.start).then_some(t)
    }
}

/// A reading that has to hold still for a moment before it counts. Loading and borders between places make values flicker.
struct Steady<T> {
    value: Option<T>,
    next: Option<T>,
    since: f64,
    first: f64,
}

impl<T> Default for Steady<T> {
    fn default() -> Self {
        Steady { value: None, next: None, since: 0.0, first: 0.0 }
    }
}

impl<T: PartialEq> Steady<T> {
    /// True once, when a new value has settled. One that never settles counts after 20 seconds.
    fn change(&mut self, now: T, at: f64, seconds: f64) -> bool {
        if self.value.as_ref() == Some(&now) {
            self.next = None;
            return false;
        }
        if self.next.is_none() {
            self.first = at;
        }
        if self.next.as_ref() != Some(&now) {
            (self.next, self.since) = (Some(now), at);
        }
        if at - self.since < seconds && at - self.first < 20.0 {
            return false;
        }
        self.value = self.next.take();
        true
    }
}

/// What the ship last said.
struct Craft {
    name: String,
    speed: f64,
    quantum: i64, // the drive's state
    to: String,
}

#[derive(Default)]
struct Book {
    past: Vec<Trip>, // newest first
    trip: Option<Trip>,
    version: i64,
    dirty: bool,
    saved: f64,

    // What the game sent, as far as the next frame needs it.
    ship: Steady<String>,
    place: Steady<String>,
    money: Steady<i64>,
    crime: Steady<i64>,
    last: Option<f64>,
    craft: Option<(Craft, f64)>,
    here: String,
    target: String,
    contract: String,
    contract_at: f64,
    ended: Option<(String, f64)>, // a contract that no payment came for yet
    paid: Option<(i64, f64)>,     // a payment that no contract ended for yet, by its number
    traveling: bool,
    sequence: i64,
}

pub struct Journal {
    folder: Option<PathBuf>, // None keeps everything in memory
    keep: Box<dyn Fn() -> bool + Send + Sync>,
    book: Mutex<Book>,
    writing: Mutex<()>, // taken before the book when both are needed
    failed: AtomicBool,
    saver: OnceLock<Thread>,
}

fn whole(v: &Value) -> i64 {
    v.as_i64().unwrap_or(0)
}
fn words(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

/// "20261227-200000", in UTC.
fn stamp(now: f64) -> String {
    let ticks = ((now + 11644473600.0) * 1e7) as u64; // since 1601
    let (file, mut t) = (FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 }, SYSTEMTIME::default());
    let _ = unsafe { FileTimeToSystemTime(&file, &mut t) };
    format!("{:04}{:02}{:02}-{:02}{:02}{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

impl Journal {
    pub fn new(folder: Option<PathBuf>, keep: impl Fn() -> bool + Send + Sync + 'static, now: f64) -> Journal {
        let mut b = Book { sequence: -1, ..Book::default() };
        for file in folder.iter().filter_map(|f| fs::read_dir(f).ok()).flatten().flatten().map(|f| f.path()) {
            // A damaged file stays where it is and is left out.
            if file.extension().is_some_and(|e| e == "json")
                && let Some(id) = file.file_stem().and_then(|s| s.to_str())
            {
                b.past.extend(fs::read(&file).ok().and_then(|t| Trip::read(id.into(), &serde_json::from_slice(&t).ok()?, 0)));
            }
        }
        b.sort();
        // The hub was restarted in the middle of a trip.
        if b.past.first().is_some_and(|t| now - t.end as f64 <= BREAK) {
            b.trip = Some(b.past.remove(0));
        }
        Journal { folder, keep: Box::new(keep), book: Mutex::new(b), writing: Mutex::new(()), failed: AtomicBool::new(false), saver: OnceLock::new() }
    }

    /// Made-up trips for the demo. Their times count from last midnight, and those of the one under way from now.
    pub fn pretend(now: f64) -> Journal {
        let (j, clock) = (Journal::new(None, || false, now), unsafe { GetLocalTime() });
        let midnight = now as i64 - clock.wHour as i64 * 3600 - clock.wMinute as i64 * 60 - clock.wSecond as i64;
        let all: Vec<Value> = built_in("/demo-trips.json").and_then(|b| serde_json::from_slice(b).ok()).unwrap_or_default();
        let mut b = j.book.lock().unwrap();
        for t in all {
            if t.get("live").is_some() {
                b.trip = Trip::read("live".into(), &t, now as i64);
            } else {
                let id = format!("demo{}", b.past.len());
                b.past.extend(Trip::read(id, &t, midnight));
            }
        }
        b.sort();
        drop(b);
        j
    }

    /// Saves now and then. Run once by the hub. The thread sleeps while no trip is under way.
    pub fn watch(self: &Arc<Self>) {
        let me = self.clone();
        let t = thread::spawn(move || {
            loop {
                if me.tick(crate::atlas::now()) { thread::park_timeout(Duration::from_secs(5)) } else { thread::park() }
            }
        });
        let _ = self.saver.set(t.thread().clone());
    }

    /// Returns whether a trip is under way.
    pub fn tick(&self, now: f64) -> bool {
        let mut b = self.book.lock().unwrap();
        if b.over(now) {
            self.close(&mut b);
        }
        let (under_way, due) = (b.trip.is_some(), b.dirty && now - b.saved >= 30.0);
        drop(b);
        if due {
            self.save(now);
        }
        under_way
    }

    pub fn save(&self, now: f64) {
        let _writing = self.writing.lock().unwrap();
        let mut b = self.book.lock().unwrap();
        (b.saved, b.dirty) = (now, false);
        let Some((id, data)) = b.trip.as_ref().map(|t| (t.id.clone(), t.data())) else { return };
        drop(b); // the disk can take a while
        if (self.keep)() { self.write(&id, &data) } else { self.erase(&id) }
    }

    fn write(&self, id: &str, data: &Value) {
        let Some(folder) = &self.folder else { return };
        let done = fs::create_dir_all(folder).and_then(|_| Store::save(&folder.join(format!("{id}.json")), data));
        self.failed.store(done.is_err(), SeqCst);
    }

    fn erase(&self, id: &str) {
        let Some(file) = self.folder.as_ref().map(|f| f.join(format!("{id}.json"))) else { return };
        if file.exists() && fs::remove_file(file).is_err() {
            self.failed.store(true, SeqCst);
        }
    }

    /// Ends the trip. One that never got going isn't worth a line.
    fn close(&self, b: &mut Book) {
        let Some(t) = b.trip.take() else { return };
        b.version += 1;
        if self.folder.is_some() && !(self.keep)() || t.seconds < 60.0 && !t.paid() {
            return self.erase(&t.id);
        }
        self.write(&t.id, &t.data());
        b.past.insert(0, t);
    }

    /// Every frame as it arrives.
    pub fn frame(&self, f: &Map<String, Value>, now: f64) {
        let part = |k: &str| f.get(k).unwrap_or(&Value::Null);
        let (game, who, vehicle) = (part("game"), &part("actor")["state"], &part("vehicle")["state"]);
        // Menus and loading screens don't count, and neither does Arena Commander, whose modes start with EA_.
        if who.is_null() || matches!(whole(&game["state"]), 1 | 2) || words(&game["game_mode"]).starts_with("EA_") {
            return;
        }
        let mut guard = self.book.lock().unwrap();
        let b = &mut *guard;
        if b.over(now) {
            self.close(b);
        }
        if b.trip.is_none() {
            b.begin(now);
            self.saver.get().iter().for_each(|t| t.unpark());
        }
        let gap = b.last.replace(now).map_or(f64::MAX, |l| (now - l).max(0.0));
        if gap > BRIEF {
            (b.money, b.crime) = Default::default();
            (b.ended, b.paid, b.craft, b.traveling) = (None, None, None, false);
            b.contract.clear();
        }
        let dt = if gap > 2.0 { 0.0 } else { gap };
        let Some(t) = &mut b.trip else { return };
        (t.seconds, t.end, b.dirty) = (t.seconds + dt, t.end.max(now as i64), true);

        b.fly(vehicle, dt, now);
        b.visit(who, now);
        b.contract(&who["tracked_contract"], now);
        b.pay(whole(&who["uec_balance"]), now);
        let (level, known) = (whole(&who["crime_stat"]), b.crime.value.is_some());
        let Some(t) = &mut b.trip else { return };
        if b.crime.change(level, now, 3.0) && known {
            t.add("crime", now, "").amount = level;
        }
        // A repeated number means the same frame was sent again.
        let number = whole(&part("header")["sequence"]);
        if number != b.sequence {
            for _ in part("events")["events"].as_array().into_iter().flatten().filter(|e| e["type"] == 2) {
                t.deaths += 1;
                t.add("death", now, "").place = b.here.clone();
            }
        }
        b.sequence = number;
    }

    /// Goes out with the live data: the trip so far, and a number that changes when a past trip does.
    pub fn state(&self) -> Value {
        let saving = match () {
            _ if self.folder.is_none() => "demo",
            _ if !(self.keep)() => "off",
            _ if self.failed.load(SeqCst) => "failed",
            _ => "on",
        };
        let b = self.book.lock().unwrap();
        json!({ "version": b.version, "count": b.past.len(), "saving": saving, "now": b.trip.as_ref().map(Trip::summary) })
    }

    pub fn list(&self) -> Value {
        let b = self.book.lock().unwrap();
        json!({ "version": b.version, "trips": b.past.iter().map(Trip::summary).collect::<Vec<_>>() })
    }

    /// One trip with its entries.
    pub fn read(&self, id: &str) -> Option<Value> {
        self.book.lock().unwrap().find(id).map(|t| t.data())
    }

    /// Leaves one payment out of the profit, or counts it again.
    pub fn count(&self, id: &str, n: i64, counts: bool) -> Option<Value> {
        let _writing = self.writing.lock().unwrap();
        let mut b = self.book.lock().unwrap();
        let t = b.find(id)?;
        t.entries.iter_mut().find(|e| e.n == n && e.kind == "money")?.skip = !counts;
        t.version += 1;
        let data = t.data();
        if b.trip.as_ref().is_some_and(|t| t.id == id) {
            b.dirty = true;
        } else {
            b.version += 1;
            drop(b);
            self.write(id, &data);
        }
        Some(data)
    }

    /// Deletes one trip, or all of them. A trip under way starts again from nothing.
    pub fn delete(&self, id: Option<&str>) {
        let _writing = self.writing.lock().unwrap();
        let mut b = self.book.lock().unwrap();
        let gone = |t: &Trip| id.is_none_or(|id| t.id == id);
        b.past.iter().chain(&b.trip).filter(|t| gone(t)).for_each(|t| self.erase(&t.id));
        b.past.retain(|t| !gone(t));
        if b.trip.as_ref().is_some_and(gone) {
            (b.trip, b.paid) = (None, None);
        }
        b.version += 1;
    }
}

impl Book {
    fn sort(&mut self) {
        self.past.sort_by_key(|t| std::cmp::Reverse(t.start));
    }

    fn find(&mut self, id: &str) -> Option<&mut Trip> {
        self.trip.iter_mut().chain(&mut self.past).find(|t| t.id == id)
    }

    fn over(&self, now: f64) -> bool {
        self.trip.as_ref().is_some_and(|t| now - t.end as f64 > BREAK)
    }

    fn begin(&mut self, now: f64) {
        let mut id = stamp(now);
        while self.past.iter().any(|t| t.id == id) {
            id.push('b');
        }
        self.trip = Some(Trip { id, start: now as i64, end: now as i64, ..Trip::default() });
        (self.ship, self.place, self.money, self.crime) = Default::default();
    }

    fn fly(&mut self, v: &Value, dt: f64, now: f64) {
        if !v.is_null() {
            let q = &v["quantum_travel"];
            let (name, to) = (words(&v["name"]).to_string(), words(&q["destination"]["display_name"]).to_string());
            let speed = v["flight"]["instruments"]["speed"].as_f64().unwrap_or(0.0);
            self.craft = Some((Craft { name, speed, quantum: whole(&q["state"]), to }, now));
        } else if self.craft.as_ref().is_some_and(|c| now - c.1 > 1.0) {
            self.craft = None;
        }
        // A jump goes on while the pilot walks around, so it isn't over yet.
        let (Some((c, _)), Some(t)) = (&self.craft, &mut self.trip) else { return };
        t.far += c.speed * dt;
        // The drive also reports huge speeds just after a jump.
        if c.quantum != 4 && c.quantum != 5 && c.speed < 5000.0 {
            t.top = t.top.max(c.speed);
        }
        if !c.name.is_empty() {
            *t.ships.entry(c.name.clone()).or_default() += dt;
            if self.ship.change(c.name.clone(), now, 2.0) && t.latest("ship") != c.name {
                t.add("ship", now, &c.name);
            }
        }
        if !c.to.is_empty() {
            self.target.clone_from(&c.to);
        }
        if c.quantum == 4 && !self.traveling {
            t.jumps += 1;
            t.add("jump", now, &self.target);
        }
        self.traveling = c.quantum == 4;
        if c.quantum != 3 && c.quantum != 4 {
            self.target.clear();
        }
    }

    fn visit(&mut self, who: &Value, now: f64) {
        let levels = who["location"]["hierarchy"].as_array().into_iter().flatten();
        let names: Vec<&str> = levels.map(|p| words(&p["display_name"])).filter(|n| !n.is_empty()).collect();
        let (Some(here), Some(t)) = (names.last(), &mut self.trip) else { return };
        let path: String = names.iter().flat_map(|n| [n, "\n"]).collect();
        // Leaving a station for the space around it isn't an arrival.
        let left = self.place.value.as_ref().is_some_and(|before| before.starts_with(&path));
        if !self.place.change(path, now, 2.0) {
            return;
        }
        self.here = here.to_string();
        if !left && t.latest("place") != *here {
            t.add("place", now, here);
        }
    }

    /// Only the tracked contract is known, and only while it is on the HUD. Its details come once and are kept here.
    fn contract(&mut self, tracked: &Value, now: f64) {
        let title = words(&tracked["details"]["title"]);
        if !tracked.is_null() {
            self.contract_at = now;
        }
        let another = if tracked.is_null() { now - self.contract_at > 1.0 } else { !title.is_empty() && title != self.contract };
        if !self.contract.is_empty() && another {
            let ended = std::mem::take(&mut self.contract);
            let paid = self.paid.filter(|p| now - p.1 < NEAR);
            let entry = self.trip.as_mut().and_then(|t| t.entries.iter_mut().find(|e| Some(e.n) == paid.map(|p| p.0) && e.text.is_empty()));
            if let Some(e) = entry {
                e.text = ended;
                self.trip.iter_mut().for_each(|t| t.version += 1);
            } else {
                self.ended = Some((ended, now));
            }
        }
        if !title.is_empty() {
            self.contract = title.into();
        }
    }

    fn pay(&mut self, balance: i64, now: f64) {
        let before = self.money.value;
        // Zero is also what a balance that hasn't loaded yet looks like.
        if balance == 0 || !self.money.change(balance, now, 1.5) {
            return;
        }
        let (Some(before), Some(t)) = (before, &mut self.trip) else { return };
        let e = t.add("money", now, "");
        (e.amount, e.place) = (balance - before, self.here.clone());
        if e.amount <= 0 {
            return;
        }
        match self.ended.take_if(|e| now - e.1 < NEAR) {
            Some((contract, _)) => e.text = contract,
            None => self.paid = Some((e.n, now)),
        }
    }
}
