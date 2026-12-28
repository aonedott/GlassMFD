//! Where the player is, worked out from three sources: the telemetry's place names, speed and heading, the coordinates
//! /showlocation copies, and (when turned on) the game's r_DisplayInfo text. Only a reading is ever called exact.
use regex_lite::Regex;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::ops::{Add, Mul, Sub};
use std::sync::LazyLock;
use std::time::SystemTime;

/// Seconds since 1970, UTC.
pub fn now() -> f64 {
    SystemTime::UNIX_EPOCH.elapsed().map_or(0.0, |d| d.as_secs_f64())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

pub fn vec3(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3 { x, y, z }
}

impl Vec3 {
    pub fn length(self) -> f64 {
        (self.x * self.x + self.y * self.y + self.z * self.z).sqrt()
    }
    fn turn(self, degrees: f64) -> Vec3 {
        let (s, c) = degrees.to_radians().sin_cos();
        vec3(self.x * c - self.y * s, self.x * s + self.y * c, self.z)
    }
    fn list(self) -> Value {
        json!([self.x.round(), self.y.round(), self.z.round()])
    }
}
impl Add for Vec3 {
    type Output = Vec3;
    fn add(self, b: Vec3) -> Vec3 {
        vec3(self.x + b.x, self.y + b.y, self.z + b.z)
    }
}
impl Sub for Vec3 {
    type Output = Vec3;
    fn sub(self, b: Vec3) -> Vec3 {
        vec3(self.x - b.x, self.y - b.y, self.z - b.z)
    }
}
impl Mul<f64> for Vec3 {
    type Output = Vec3;
    fn mul(self, k: f64) -> Vec3 {
        vec3(self.x * k, self.y * k, self.z * k)
    }
}

pub struct Body {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub system: String,
    pub pos: Vec3,
    pub radius: f64,
    pub grid: f64,
    spin_hours: f64,
    offset: Option<f64>,
}

impl Body {
    /// How far it has turned. `correction` comes from a screen that showed both frames at once.
    pub fn angle(&self, at: f64, correction: f64) -> Option<f64> {
        const EPOCH: f64 = 1577836800.0; // 2020-01-01
        let offset = self.offset.filter(|_| self.spin_hours > 0.0)?;
        Some(offset + correction + ((at - EPOCH) / 3600.0 / self.spin_hours).rem_euclid(1.0) * 360.0)
    }
    pub fn to_local(&self, system: Vec3, at: f64, correction: f64) -> Option<Vec3> {
        self.angle(at, correction).map(|a| (system - self.pos).turn(-a))
    }
    pub fn to_system(&self, local: Vec3, at: f64, correction: f64) -> Option<Vec3> {
        self.angle(at, correction).map(|a| self.pos + local.turn(a))
    }
}

pub struct Place {
    body: Option<usize>,
    pos: Vec3, // turns with the body when there is one
}

pub struct Atlas {
    pub bodies: Vec<Body>,
    pub places: Vec<Place>,
    // By system and id, and by system and name. A name many places share, such as "Rock cave", says nothing about where it is, so it finds None.
    ids: HashMap<String, usize>,
    names: HashMap<String, Option<usize>>,
}

fn plain(s: &str) -> String {
    s.chars().map(|c| c.to_ascii_lowercase()).filter(|c| c.is_ascii_digit() || c.is_ascii_lowercase()).collect()
}

fn key(system: &str, what: &str) -> String {
    format!("{system}|{what}")
}

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap()
}

impl Atlas {
    pub fn load() -> Atlas {
        let all: Value = serde_json::from_slice(crate::web::built_in("/map.json").unwrap()).unwrap();
        let rows = |key| all[key].as_array().unwrap().iter();
        let s = |v: &Value| v.as_str().unwrap_or("").to_string();
        let n = |v: &Value| v.as_f64().unwrap_or(0.0);
        let point = |r: &Value| vec3(n(&r[5]), n(&r[6]), n(&r[7]));
        let bodies = rows("bodies").map(|b| Body {
            id: s(&b[0]),
            name: s(&b[1]),
            kind: s(&b[2]),
            system: s(&b[3]),
            pos: point(b),
            radius: n(&b[8]),
            grid: n(&b[9]),
            spin_hours: n(&b[10]),
            offset: b[11].as_f64(),
        });
        let mut atlas = Atlas { bodies: bodies.collect(), places: Vec::new(), ids: HashMap::new(), names: HashMap::new() };
        atlas.places = rows("places").map(|p| Place { body: p[4].as_str().and_then(|id| atlas.find(id)), pos: point(p) }).collect();
        for (i, p) in rows("places").enumerate() {
            let (id, name, system) = (s(&p[0]), s(&p[1]), s(&p[3]));
            if !id.is_empty() {
                atlas.ids.insert(key(&system, &id.to_ascii_lowercase()), i);
            }
            atlas.names.entry(key(&system, &plain(&name))).and_modify(|n| *n = None).or_insert(Some(i));
        }
        atlas
    }

    pub fn find(&self, id: &str) -> Option<usize> {
        self.bodies.iter().position(|b| b.id.eq_ignore_ascii_case(id))
    }

    fn find_body(&self, system: &str, id: &str, name: &str) -> Option<usize> {
        let n = plain(name);
        self.bodies.iter().position(|b| b.system == system && b.kind != "star" && (b.id.eq_ignore_ascii_case(id) || !n.is_empty() && plain(&b.name) == n))
    }

    pub fn find_place(&self, system: &str, id: &str, name: &str) -> Option<usize> {
        let by_id = self.ids.get(&key(system, &id.to_ascii_lowercase())).copied();
        by_id.or_else(|| {
            let n = plain(name);
            if n.is_empty() { None } else { *self.names.get(&key(system, &n))? }
        })
    }

    /// The body whose turning zone holds a point.
    fn around(&self, system: &str, at: Vec3) -> Option<usize> {
        let near = |b: &Body| b.system == system && b.kind != "star" && (at - b.pos).length() < b.grid;
        (0..self.bodies.len()).filter(|i| near(&self.bodies[*i])).min_by(|a, b| self.bodies[*a].grid.total_cmp(&self.bodies[*b].grid))
    }

    /// The exact text /showlocation copies, and nothing else.
    pub fn coordinates(text: &str) -> Option<Vec3> {
        static COPIED: LazyLock<Regex> =
            LazyLock::new(|| re(r"^\s*Coordinates:\s*x:\s*(-?\d+(?:\.\d+)?)\s+y:\s*(-?\d+(?:\.\d+)?)\s+z:\s*(-?\d+(?:\.\d+)?)\s*$"));
        if text.len() > 200 {
            return None;
        }
        let m = COPIED.captures(text)?;
        Some(vec3(m[1].parse().ok()?, m[2].parse().ok()?, m[3].parse().ok()?))
    }
}

/// The position lines of r_DisplayInfo, as text recognition gives them. Each line is in its own frame:
///   Zone: OOC_Stanton_2b_Daymar Pos: 12.3456km ...   turning with the planet or moon
///   Zone: Root Pos: -18930539.5400km ...             star centred
///   CamPos Planet Zone: 12345.678901 ...             turning with the planet or moon, metres
///   Planet: OOC Stanton 2b Daymar  (Load Complete)
#[derive(Default, Clone, Copy)]
pub struct Readout {
    pub body: Option<usize>,
    pub local: Option<Vec3>,
    pub system: Option<Vec3>,
    pub agrees: bool,
    pub seen: bool,
}

/// Three numbers with their units. Text recognition loses points and adds spaces, so the known number of decimals puts them back.
fn three(text: &str, decimals: usize) -> Option<Vec3> {
    let mut t: Vec<char> = text
        .chars()
        .map(|c| match c {
            'e' | 'E' | 'o' | 'O' | 'ø' | 'Ø' | 'Q' | 'a' => '0', // a slashed zero often comes out as e, a or ø
            'l' | 'I' | '|' | '!' | 'ł' => '1',
            's' | 'S' => '5',
            'B' => '8',
            ',' => '.',
            '\u{2212}' | '\u{2013}' | '\u{2014}' => '-',
            c => c,
        })
        .collect();
    let digit = |t: &[char], i: usize| t.get(i).is_some_and(|c| c.is_ascii_digit());
    let past = |t: &[char], mut i: usize| {
        while t.get(i).is_some_and(|c| c.is_whitespace()) {
            i += 1;
        }
        i
    };
    // Close the gaps in "12 . 5" and "- 3".
    let mut i = 0;
    while i < t.len() {
        if t[i] == '-' {
            let end = past(&t, i + 1);
            if digit(&t, end) {
                t.drain(i + 1..end);
            }
        } else if digit(&t, i) {
            let dot = past(&t, i + 1);
            let end = past(&t, dot + 1);
            if t.get(dot) == Some(&'.') && digit(&t, end) {
                t.drain(dot + 1..end);
                t.drain(i + 1..dot);
            }
        }
        i += 1;
    }

    let (mut l, mut i) = (Vec::new(), 0);
    while i < t.len() {
        let first = i + (t[i] == '-') as usize;
        let mut end = first;
        while digit(&t, end) {
            end += 1;
        }
        if end == first {
            i += 1;
            continue;
        }
        let whole = end;
        if t.get(end) == Some(&'.') && digit(&t, end + 1) {
            end += 1;
            while digit(&t, end) {
                end += 1;
            }
        }
        let free = |i: usize| !digit(&t, i) && t.get(i) != Some(&'.');
        let is = |i: usize, c: char| t.get(i).is_some_and(|x| x.eq_ignore_ascii_case(&c));
        let gap = past(&t, end);
        let (km, next) = if is(gap, 'k') && is(gap + 1, 'm') && free(gap + 2) {
            (true, gap + 2)
        } else if is(gap, 'm') && free(gap + 1) {
            (false, gap + 1)
        } else if free(gap) || gap > end {
            (false, gap)
        } else {
            i += 1;
            continue;
        };
        let mut v: f64 = t[i..end].iter().collect::<String>().parse().ok()?;
        if whole == end {
            let d = if decimals > 0 { decimals } else if km { 4 } else { 2 };
            if end - first <= d {
                return None;
            }
            v /= 10f64.powi(d as i32);
        }
        l.push(if km { v * 1000.0 } else { v });
        i = next;
    }
    if l.len() == 3 { Some(vec3(l[0], l[1], l[2])) } else { None }
}

impl Readout {
    pub fn parse<S: AsRef<str>>(lines: &[S], atlas: &Atlas, system: Option<&str>) -> Readout {
        static CAM: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)p[l1i]anet\s*z[o0]ne\s*[:;.il1]?\s*(.*)$"));
        static ZONE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)z[o0]ne\s*[:;.]?\s*(.+?)\s*p[o0]s(?:e[.:]?\s|\s*[:;.•])?\s*(.*)$"));
        static ROOT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^r[o0][o0]t$|s[o0][l1i]arsystem"));
        static PLANET: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^p[l1i]anet\s*[:;.]\s*([^(]+)"));
        let mut r = Readout::default();
        let (mut cam, mut zone, mut zone_body, mut planet) = (None, None, None, None);
        for line in lines {
            let line = line.as_ref().trim();
            if let Some(m) = CAM.captures(line) {
                r.seen = true;
                cam = three(&m[1], 6);
            } else if let Some(m) = ZONE.captures(line) {
                r.seen = true;
                let at = three(&m[2], 0);
                if ROOT.is_match(&m[1]) {
                    r.system = at.or(r.system);
                } else if let Some(b) = Self::name(&m[1], atlas, system) {
                    (zone_body, zone) = (Some(b), at);
                }
            } else if let Some(m) = PLANET.captures(line) {
                r.seen = true;
                planet = Self::name(&m[1], atlas, system);
            }
        }
        let Some(b) = zone_body.or(planet) else { return r };
        if planet.is_some_and(|p| p != b) {
            return r;
        }
        r.body = Some(b);
        let b = &atlas.bodies[b];
        r.local = cam.or(zone);
        if let (Some(c), Some(z)) = (cam, zone) {
            r.agrees = (c - z).length() < 20.0;
            if !r.agrees {
                r.local = None; // one of them was misread
            }
        }
        if let (Some(here), Some(there)) = (r.local, r.system.map(|s| s - b.pos)) {
            // Both frames put the player at the same height and distance from the middle.
            let same = (there.z - here.z).abs() < 50.0 && (there.length() - here.length()).abs() < 50.0;
            r.agrees |= same;
            if !same {
                r.system = None;
            }
        }
        r.local = r.local.filter(|l| (b.radius * 0.97..=b.grid * 1.3).contains(&l.length()));
        r
    }

    /// "OOC_Stanton_2b_Daymar", "nyx1" and "OOC Pyro 5a" all name a body.
    fn name(text: &str, atlas: &Atlas, system: Option<&str>) -> Option<usize> {
        let t = plain(text);
        let (mut best, mut length) = (None, 0);
        for (i, b) in atlas.bodies.iter().enumerate() {
            if b.kind == "star" || system.is_some_and(|s| b.system != s) {
                continue;
            }
            let (id, name) = (b.id.to_ascii_lowercase(), plain(&b.name));
            let score = if name.len() > 3 && t.ends_with(&name) {
                name.len() + 100
            } else if t.strip_prefix("ooc").unwrap_or(&t) == id {
                id.len()
            } else {
                0
            };
            if score > length {
                (best, length) = (Some(i), score);
            }
        }
        best
    }
}

/// Keeps the best known position. Between readings it moves the last one along by speed and heading, and says how far off that may be.
pub struct Locator {
    pub atlas: Atlas,
    correction: Vec<Option<f64>>, // for each body
    pub system: Option<&'static str>,
    place_name: Option<String>,
    how: &'static str,
    source: Option<&'static str>,
    named: Option<usize>,
    body: Option<usize>,
    place: Option<usize>,
    place_key: String,
    known: bool,
    at: Vec3, // turning with the body when there is one, else star centred
    error: f64,
    last: Option<f64>,
    read_at: f64,
    jump_from: Option<Vec3>,
    jump_to: String,
    before: Option<(Readout, f64)>,
    same: u32,
}

const NOWHERE: Vec3 = Vec3 { x: 0.0, y: 0.0, z: 0.0 };

impl Locator {
    pub fn new(atlas: Atlas) -> Locator {
        Locator {
            correction: vec![None; atlas.bodies.len()],
            atlas,
            system: None,
            place_name: None,
            how: "",
            source: None,
            named: None,
            body: None,
            place: None,
            place_key: String::new(),
            known: false,
            at: NOWHERE,
            error: 0.0,
            last: None,
            read_at: 0.0,
            jump_from: None,
            jump_to: String::new(),
            before: None,
            same: 0,
        }
    }

    fn to_system(&self, body: usize, local: Vec3, now: f64) -> Option<Vec3> {
        self.atlas.bodies[body].to_system(local, now, self.correction[body].unwrap_or(0.0))
    }

    fn in_system(&self, now: f64) -> Option<Vec3> {
        if !self.known {
            return None;
        }
        self.body.map_or(Some(self.at), |b| self.to_system(b, self.at, now))
    }

    fn put(&mut self, system_pos: Vec3, now: f64) {
        let b = self.system.and_then(|s| self.atlas.around(s, system_pos));
        let local = b.and_then(|b| Some((b, self.atlas.bodies[b].to_local(system_pos, now, self.correction[b].unwrap_or(0.0))?)));
        (self.body, self.at) = local.map_or((None, system_pos), |(b, l)| (Some(b), l));
        self.known = true;
    }

    fn set(&mut self, body: Option<usize>, at: Vec3, how: &'static str, error: f64) {
        (self.body, self.at, self.known, self.how, self.error) = (body, at, true, how, error);
    }

    /// A /showlocation result. It doesn't name the star system, so the telemetry has to.
    pub fn fix(&mut self, p: Vec3, now: f64) -> Result<(), &'static str> {
        if self.system.is_none() {
            return Err("The game hasn't said which star system you're in yet");
        }
        self.put(p, now);
        (self.how, self.source, self.read_at) = ("exact", Some("command"), now);
        // How far each body has turned comes from a clock that can be a third of a degree out.
        let sure = self.body.is_none_or(|b| self.correction[b].is_some());
        self.error = if sure { 10.0 } else { 10.0 + 0.006 * self.at.x.hypot(self.at.y) };
        Ok(())
    }

    /// One look at the screen. It counts once two lines agree, or three looks in a row do.
    pub fn seen(&mut self, r: Readout, now: f64) -> bool {
        let (Some(local), Some(b)) = (r.local, r.body) else { return false };
        let near = self.before.is_some_and(|(old, at)| {
            let since = now - at;
            old.body == r.body && since < 15.0 && (old.local.unwrap() - local).length() < 2000.0 + 1500.0 * since
        });
        self.same = if near { self.same + 1 } else { 1 };
        self.before = Some((r, now));
        if self.same < if r.agrees { 2 } else { 3 } {
            return false;
        }
        let body = &self.atlas.bodies[b];
        self.system = SYSTEMS.into_iter().find(|s| *s == body.system);
        if let (Some(s), Some(angle)) = (r.system, body.angle(now, self.correction[b].unwrap_or(0.0))) {
            let d = s - body.pos;
            let mut off = (d.y.atan2(d.x) - local.y.atan2(local.x)).to_degrees() - angle;
            off -= 360.0 * (off / 360.0).round();
            if off.abs() < 5.0 {
                *self.correction[b].get_or_insert(0.0) += off;
            }
        }
        self.set(Some(b), local, "exact", 10.0);
        (self.source, self.read_at) = (Some("screen"), now);
        true
    }

    pub fn forget(&mut self) {
        (self.system, self.known, self.named, self.body, self.place) = (None, false, None, None, None);
        (self.jump_from, self.last, self.before) = (None, None, None);
        self.place_key.clear();
    }

    /// Every telemetry frame with an actor in it. `vehicle` is null on foot.
    pub fn frame(&mut self, actor: &Value, vehicle: &Value, now: f64) {
        let mut dt = self.last.map_or(0.0, |l| (now - l).clamp(0.0, 5.0));
        self.last = Some(now);
        let (mut b, mut p, mut sys, mut name, mut key) = (None, None, None, None, String::new());
        for level in actor["state"]["location"]["hierarchy"].as_array().into_iter().flatten() {
            let (id, n) = (level["id"].as_str().unwrap_or(""), level["display_name"].as_str().unwrap_or(""));
            name = Some(n.to_string());
            let Some(s) = sys else {
                let starts = |text: &str, s: &str| text.get(..s.len()).is_some_and(|t| t.eq_ignore_ascii_case(s));
                sys = SYSTEMS.into_iter().rfind(|s| starts(id, s) || starts(n, s));
                if sys.is_none() {
                    name = None;
                    break;
                }
                continue;
            };
            b = self.atlas.find_body(s, id, n).or(b);
            p = self.atlas.find_place(s, id, n);
            key = format!("{id}|{n}");
        }
        self.place_name = name;
        let Some(sys) = sys else { return }; // unknown for a moment, such as while loading
        if self.system != Some(sys) {
            (self.system, self.known, self.jump_from) = (Some(sys), false, None);
            self.place_key.clear();
        }
        (self.named, self.place) = (b, p);

        let (dials, q) = (&vehicle["flight"]["instruments"], &vehicle["quantum_travel"]);
        let (speed, left, to) = (dials["speed"].as_f64().unwrap_or(0.0), q["remaining_distance_m"].as_f64().unwrap_or(-1.0), &q["destination"]);
        if q["state"].as_f64() == Some(4.0) && left >= 0.0 && !to.is_null() {
            let (id, n) = (to["id"].as_str().unwrap_or(""), to["display_name"].as_str().unwrap_or(""));
            let (end, to) = (self.where_is(sys, id, n, now), format!("{id}{n}"));
            if self.jump_from.is_none() || self.jump_to != to {
                (self.jump_from, self.jump_to) = (self.in_system(now), to);
            }
            match (end, self.jump_from) {
                (Some(end), Some(from)) => {
                    let (way, length) = (from - end, (from - end).length());
                    if length > 1.0 {
                        self.set(None, end + way * (left / length).min(1.0), "jump", 1e5 + 0.02 * left.min((length - left).abs()));
                    }
                }
                (Some(end), None) if left < 1e6 => self.set(None, end, "jump", 1e6),
                _ => self.known = false,
            }
            return;
        }
        if self.jump_from.is_some() || self.how == "jump" {
            self.jump_from = None;
            if self.known {
                self.put(self.in_system(now).unwrap_or(self.at), now);
                (self.how, self.error) = ("estimate", self.error.max(2e5));
            }
        }

        if let Some(p) = p {
            let (pos, on) = (self.atlas.places[p].pos, self.atlas.places[p].body);
            let spot = on.map_or(Some(pos), |b| self.to_system(b, pos, now));
            let gap = spot.zip(self.in_system(now)).map_or(f64::MAX, |(a, b)| (a - b).length());
            let arrived = key != self.place_key;
            // Being told the name is worth more than an old estimate, and less than a reading.
            if !self.known || self.how != "exact" && (gap > 60000.0 || arrived && self.error > 5000.0) {
                self.set(on, pos, "place", 5000.0);
                dt = 0.0;
            }
        }
        self.place_key = key;

        if self.known && dt > 0.0 {
            let (walking, moved) = (vehicle.is_null(), if vehicle.is_null() { 0.0 } else { speed * dt });
            if moved > 0.5 * dt && speed < 5000.0 {
                match (self.body, dials["heading"].as_f64()) {
                    (Some(b), Some(heading)) if self.at.length() > 1.0 => {
                        let up = dials["vertical_speed_indicator"].as_f64().unwrap_or(0.0);
                        let (flat, (sin, cos)) = ((speed * speed - up * up).max(0.0).sqrt() * dt, heading.to_radians().sin_cos());
                        let (at, r, rho) = (self.at, self.at.length(), self.at.x.hypot(self.at.y).max(1.0));
                        let east = vec3(-at.y / rho, at.x / rho, 0.0);
                        let north = vec3(-at.x * at.z / (rho * r), -at.y * at.z / (rho * r), rho / r);
                        let next = at + east * (flat * sin) + north * (flat * cos);
                        self.at = next * ((r + up * dt) / next.length());
                        self.error += moved * 0.15; // the ship doesn't always fly where its nose points
                        if self.at.length() > self.atlas.bodies[b].grid {
                            self.put(self.to_system(b, self.at, now).unwrap_or(self.atlas.bodies[b].pos), now);
                        }
                    }
                    _ => self.error += moved, // out in space the heading doesn't give a direction
                }
                if self.how == "exact" || self.how == "place" {
                    self.how = "estimate";
                }
            } else if walking {
                self.error += 3.0 * dt;
                if self.how == "exact" && now - self.read_at > 60.0 {
                    self.how = "estimate";
                }
            }
        }

        // Give up on an estimate the telemetry contradicts or that has drifted too far to mean anything.
        if self.known && self.how != "exact" {
            if let (Some(b), Some(here)) = (b.map(|b| &self.atlas.bodies[b]), self.in_system(now))
                && (here - b.pos).length() > b.grid * 3.0 + self.error
            {
                self.known = false;
            }
            if self.error > self.body.map_or(1e9, |b| self.atlas.bodies[b].radius) {
                self.known = false;
            }
        }
    }

    fn where_is(&self, system: &str, id: &str, name: &str, now: f64) -> Option<Vec3> {
        if let Some(p) = self.atlas.find_place(system, id, name) {
            return self.place_at(p, now);
        }
        self.atlas.find_body(system, id, name).map(|b| self.atlas.bodies[b].pos)
    }

    fn place_at(&self, p: usize, now: f64) -> Option<Vec3> {
        let p = &self.atlas.places[p];
        p.body.map_or(Some(p.pos), |b| self.to_system(b, p.pos, now))
    }

    /// In demo mode there is no game to ask.
    pub fn pretend(&mut self, now: f64) {
        let p = if self.known { self.in_system(now) } else { self.place.and_then(|p| self.place_at(p, now)) };
        if let Some(p) = p {
            let _ = self.fix(p, now);
        }
    }

    pub fn state(&self, now: f64) -> Option<Map<String, Value>> {
        let system = self.system?;
        let digits = |v: f64, d: i32| (v * 10f64.powi(d)).round() / 10f64.powi(d);
        let id = |b: usize| self.atlas.bodies[b].id.as_str();
        let mut turned = Map::new(); // so the page can draw places that turn
        for (i, b) in self.atlas.bodies.iter().enumerate().filter(|(_, b)| b.system == system) {
            if let Some(a) = b.angle(now, self.correction[i].unwrap_or(0.0)) {
                turned.insert(b.id.clone(), digits(a % 360.0, 2).into());
            }
        }
        let body = self.named.or(self.body.filter(|_| self.known)).map(id);
        let mut m = json!({ "system": system, "place": self.place_name, "body": body, "how": if self.known { self.how } else { "name" }, "turned": turned });
        if let Some(source) = self.source {
            m["read_by"] = source.into();
            m["read_age"] = (now - self.read_at).round().into();
        }
        if self.known {
            if let Some(s) = self.in_system(now) {
                m["at"] = s.list();
            }
            if let Some(b) = self.body {
                let at = self.at;
                m["body"] = id(b).into();
                m["local"] = at.list();
                m["lat"] = digits((at.z / at.length()).asin().to_degrees(), 3).into();
                m["lon"] = digits(at.y.atan2(at.x).to_degrees(), 3).into();
                m["height"] = (at.length() - self.atlas.bodies[b].radius).round().into();
            }
            m["error"] = self.error.round().into();
        }
        match m {
            Value::Object(m) => Some(m),
            _ => None,
        }
    }
}

const SYSTEMS: [&str; 3] = ["Stanton", "Pyro", "Nyx"];
