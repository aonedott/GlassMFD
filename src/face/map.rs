//! The star map: a camera over the places in map.json, drawn as the game's blue hologram. The same map as mountMap in src/index.html.
use super::balls::{Ball, Balls, RAISE};
use super::guide::{Around, Guide, kind};
use super::keys::{Def, go, nav};
use super::read::{dist, list, num, ship_of, text};
use super::{Ask, Face};
use crate::draw::slate::{Cut, Part, Path, PathBuilder, Slate, Spot, Transform, ink, lines_of};
use crate::draw::{Doc, esc};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::f64::consts::{PI, TAU};
use std::rc::Rc;
use std::time::{Duration, Instant};

pub type V = [f64; 3];

pub const KINDS: [(&str, &str); 31] = [
    ("star", "Star"), ("planet", "Planet"), ("moon", "Moon"), ("station", "Station"), ("city", "City"), ("jump", "Jump point"), ("cluster", "Asteroid cluster"), ("outpost", "Outpost"), ("comm", "Comm array"), ("hab", "Homestead"), ("security", "Security post"),
    ("science", "Research site"), ("mining", "Mining site"), ("farm", "Farm"), ("compound", "Compound"), ("guildhall", "Guild hall"), ("logistics", "Depot"), ("poi", "Landmark"), ("bunker", "Bunker"), ("cave", "Cave"), ("derelict", "Derelict"), ("camp", "Campsite"),
    ("probe", "Probe"), ("meteorite", "Meteorite site"), ("survey", "Survey site"), ("cache", "Outlaw stash"), ("construction", "Construction site"), ("terraformer", "Terraformer"), ("graveyard", "Ship graveyard"), ("lagrange", "Lagrange point"), ("me", ""),
];
/// In open space these show once you zoom in.
const FAR: [&str; 4] = ["cluster", "mining", "derelict", "lagrange"];
/// Sites there are hundreds of: tiny dots until you zoom in.
pub const SMALL: [&str; 10] = ["cave", "camp", "probe", "meteorite", "survey", "cache", "construction", "terraformer", "graveyard", "derelict"];

const LINE: u32 = 0x74c4f0;
const TEXT: u32 = 0xdff4ff;
const DIM: u32 = 0x8fb9d3;
const MINE: u32 = 0x4dff9e;
const ROUTE: u32 = 0xff9d2e;
const GUESS: u32 = 0xffd34d;
const INK: u32 = 0x04101a;

/// What the glyphs on the map look like, drawn on a field from -8 to 8. Ours, not the game's.
const GLYPHS: [(&str, &str); 13] = [
    ("city", "M-5 5V-1h3v6M-2 5V-5h4v10M2 5V-2h3v7M-6 5H6"), ("station", "M0-6V6M-3-3H3M-5 1H5M-5-1V3M5-1V3"), ("outpost", "M-5 4V0a5 5 0 0 1 10 0v4M-6 4H6M0 4V1"), ("bunker", "M-6 4l2-6h8l2 6zM-2 4V1h4v3"), ("cave", "M-6 5q1-9 6-10 5 1 6 10M-2 5q0-4 2-4t2 4"),
    ("comm", "M0 6V0M-3 6h6M-4-2a5 5 0 0 1 8 0M-2 0a2.5 2.5 0 0 1 4 0"), ("mining", "M-5 5L3-3M-3-5q6-1 8 7"), ("hab", "M-5 5V-1L0-5l5 4v6zM-1 5V2h2v3"), ("farm", "M0 6V-5M0 1q-5 0-5-5 5 0 5 5M0 3q5 0 5-5-5 0-5 5"), ("derelict", "M-6 3l4-6 2 3 2-4 4 7M-3 5h6"),
    ("guildhall", "M0-6l5 3v5l-5 4-5-4v-5z"), ("logistics", "M-5-3l5-3 5 3v6l-5 3-5-3zM-5-3l5 3 5-3M0 0v6"), ("other", "M0-4.5L4.5 0 0 4.5-4.5 0z"),
];
const LIKE: [(&str, &str); 10] = [
    ("compound", "bunker"), ("security", "guildhall"), ("science", "comm"), ("probe", "comm"), ("survey", "comm"), ("graveyard", "derelict"), ("terraformer", "farm"), ("camp", "hab"), ("construction", "logistics"), ("cache", "logistics"),
];
const BADGE: [(&str, &str); 6] = [
    ("star", "M0-5V5M-5 0H5M-3.5-3.5l7 7M3.5-3.5l-7 7"), ("planet", "M4 0a4 4 0 1 1-8 0 4 4 0 0 1 8 0M-7 2q7 1 14-5"), ("moon", "M3-5a6 6 0 1 0 3 8 5 5 0 0 1-3-8z"), ("cluster", "M1-2l4 1 1 4-3 3-4-1-1-4zM-5-4l2-1 1 2-2 1zM-5 3l2 0 0 2-2 0z"), ("jump", "M0-6a6 6 0 1 1-6 6M0-3a3 3 0 1 1-3 3"),
    ("me", "M0-6L5 5 0 2-5 5z"),
];
fn of(list: &[(&str, &'static str)], k: &str) -> Option<&'static str> {
    list.iter().find(|g| g.0 == k).map(|g| g.1)
}
fn glyph(k: &str) -> &'static str {
    of(&GLYPHS, k).or_else(|| of(&GLYPHS, of(&LIKE, k)?)).unwrap_or(GLYPHS[12].1)
}

/* ---------- what there is ---------- */
pub struct Thing {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub sys: String,
    pub at: V, // in metres, from the star or from the middle of its body
    pub r: f64,
    pub solid: bool, // a star, planet or moon
    pub parent: Option<usize>,
    pub body: Option<usize>,
}
/// Every body and then every place. Bodies hold still around their star but spin, so places on them are in the body's own turning frame.
pub struct Chart {
    pub all: Vec<Thing>,
    pub bodies: usize,
    on: Vec<Vec<usize>>, // the places on each body
    space: Vec<usize>,
    room: Vec<f64>,
    ring: Vec<Option<usize>>, // what each body goes round, other than its star
}
/// Your own position, beside the things on the chart.
const ME: usize = usize::MAX;

/// What the hub says about where you are.
#[derive(Default)]
pub struct Pos {
    pub system: String,
    pub at: Option<V>,
    local: Option<V>,
    pub body: Option<usize>,
    pub turned: HashMap<usize, f64>, // how far each body has turned, in degrees
    how: String,
    error: f64,
}

pub fn gap(a: V, b: V) -> f64 {
    len(sub(a, b))
}
fn sub(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] - b[i])
}
fn plus(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] + b[i])
}
fn len(v: V) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}
pub fn turn([x, y, z]: V, deg: f64) -> V {
    let (s, c) = deg.to_radians().sin_cos();
    [x * c - y * s, x * s + y * c, z]
}
fn by(m: &[V; 3], v: V) -> V {
    m.map(|r| r[0] * v[0] + r[1] * v[1] + r[2] * v[2])
}
fn unit(v: V) -> V {
    let l = len(v);
    if l == 0. { v } else { v.map(|x| x / l) }
}
/// Right, up and towards the viewer.
fn rows(a: f64, e: f64) -> [V; 3] {
    let ((sa, ca), (se, ce)) = (a.sin_cos(), e.sin_cos());
    [[ca, sa, 0.], [-sa * se, ca * se, ce], [sa * ce, -ca * ce, se]]
}
fn facing(p: V) -> (f64, f64) {
    let r = len(p).max(1e-9);
    (p[1].atan2(p[0]) + PI / 2., (p[2] / r).asin().clamp(-1.5, 1.5))
}
fn wrap(a: f64) -> f64 {
    (a + PI).rem_euclid(TAU) - PI
}
fn point(v: &Value) -> Option<V> {
    let l = list(v);
    (l.len() == 3).then(|| std::array::from_fn(|i| l[i].as_f64().unwrap_or(0.)))
}

impl Chart {
    pub fn load() -> Option<Chart> {
        let d: Value = serde_json::from_slice(super::file("/map.json")?).ok()?;
        let word = |v: &Value| v.as_str().unwrap_or("").to_string();
        let mut all: Vec<Thing> = vec![];
        let mut parents = vec![];
        for b in list(&d["bodies"]) {
            parents.push(word(&b[4]));
            all.push(Thing { id: word(&b[0]), name: word(&b[1]), kind: word(&b[2]), sys: word(&b[3]), at: std::array::from_fn(|i| b[5 + i].as_f64().unwrap_or(0.)), r: b[8].as_f64().unwrap_or(1.), solid: true, parent: None, body: None });
        }
        let bodies = all.len();
        let find = |all: &[Thing], id: &str| all[..bodies].iter().position(|b| b.id == id);
        for (i, p) in parents.iter().enumerate() {
            all[i].parent = find(&all, p);
        }
        for p in list(&d["places"]) {
            let body = p[4].as_str().and_then(|b| find(&all, b));
            all.push(Thing { id: word(&p[0]), name: word(&p[1]), kind: word(&p[2]), sys: word(&p[3]), at: std::array::from_fn(|i| p[5 + i].as_f64().unwrap_or(0.)), r: 0., solid: false, parent: None, body });
        }
        // Pyro IV goes round Pyro V on the game's map, though the files list it as a planet of its own.
        let ring: Vec<Option<usize>> = (0..bodies).map(|i| if all[i].kind == "moon" { all[i].parent } else if all[i].id == "Pyro4" { find(&all, "Pyro5") } else { None }).collect();
        let mut c = Chart { on: vec![vec![]; bodies], space: vec![], room: vec![], ring, bodies, all };
        for i in bodies..c.all.len() {
            match c.all[i].body {
                Some(b) => c.on[b].push(i),
                None => c.space.push(i),
            }
        }
        let moons = |b: usize| (0..bodies).filter(|&t| c.ring[t] == Some(b) && c.all[t].kind == "moon").map(|t| gap(c.all[t].at, c.all[b].at)).collect::<Vec<_>>();
        c.room = (0..bodies).map(|b| match &*c.all[b].kind {
            "star" => 1.2e9,
            "moon" => c.ring[b].map_or(3e7, |p| moons(p).into_iter().fold(0., f64::max) * 0.13),
            _ => moons(b).into_iter().reduce(f64::min).map_or(3e7, |m| m * 0.85),
        }).collect();
        Some(c)
    }
    /// Star-centred position of anything on the map. Without the body's turn, the body's middle has to do.
    pub fn spot(&self, t: &Thing, p: Option<&Pos>) -> V {
        let Some(b) = t.body else { return t.at };
        match p.and_then(|p| p.turned.get(&b)) {
            Some(a) => plus(turn(t.at, *a), self.all[b].at),
            None => self.all[b].at,
        }
    }
    fn body(&self, id: &str) -> Option<usize> {
        self.all[..self.bodies].iter().position(|b| b.id == id)
    }
    fn moons(&self, b: usize) -> impl Iterator<Item = usize> {
        (0..self.bodies).filter(move |&t| self.ring[t] == Some(b))
    }
    fn radius(&self, t: usize) -> f64 {
        let a = self.ring[t].map_or([0.; 3], |c| self.all[c].at);
        (self.all[t].at[0] - a[0]).hypot(self.all[t].at[1] - a[1])
    }
}

/* ---------- the map ---------- */
/// Where the camera stands. at: what it turns round; pan: how far the middle is from that, in metres; yaw and pitch in radians, turning
/// along with the ground when at is a planet or moon; scale: pixels a metre in the middle.
#[derive(Clone, Copy)]
struct Cam {
    at: usize,
    pan: V,
    yaw: f64,
    pitch: f64,
    scale: f64,
}
struct Flight {
    to: Cam,
    mid: V,
    path: V,
    far: f64,
    wide: (f64, f64),
    yaw: f64,
    turn: f64,
    pitch: f64,
    long: f64,
    time: f64,
    began: Instant,
}
/// The part of the window that the map is centred in.
#[derive(Clone, Copy, Default)]
struct Field {
    w: f64,
    h: f64,
    left: f64,
    x: f64,
    y: f64,
    half: f64,
    across: f64,
    tall: f64,
}
/// The elements that the map writes.
struct Parts {
    page: usize,
    canvas: usize,
    over: [usize; 4], // the zoom buttons, the card, the way there and the keys
    seeker: usize,
    state: usize,
    detail: usize,
    low: usize,
    target: usize,
    trail: usize,
    back: usize,
    locate: usize,
    side: usize,
    head: usize,
    find: usize,
    field: usize,
    chips: usize,
    hits: usize,
    about: usize,
    off: usize,
    title: usize,
    near: usize,
}
/// Something on the map that can be touched: what, where, how large, and how large its icon is.
type Drawn = (usize, f64, f64, f64, f64);
#[derive(Clone, Copy, PartialEq)]
enum Skip {
    None,
    Of(usize),
    Owned,
}
type Taken = ([f64; 4], Option<usize>);

pub struct Map {
    n: Parts,
    chart: Option<Rc<Chart>>,
    guide: Guide,
    p: Option<Pos>,
    heading: Option<f64>,
    cam: Option<Cam>,
    base: f64,
    follow: bool,
    picked: Option<usize>,
    other: Option<String>, // a star system you look at without being there
    drawn: Vec<Drawn>,
    size: (f32, f32),
    wide: bool,
    z: f64, // how much bigger text and icons are in a big window
    f: Field,
    flight: Option<Flight>,
    shown_sys: String,
    shown: String,
    drew: Option<Instant>,
    neared: Option<Instant>,
    around: Vec<usize>,
    balls: Balls,
    cuts: HashMap<String, Option<Rc<Cut>>>,
    backdrop: (i32, i32, Vec<u32>),
    fingers: Vec<(u32, Spot)>,
    moved: f64,
    last: (f64, f64, f64),
    tapped: Option<Instant>,
    stirred: Option<Instant>, // when it was last moved by hand
    dirty: bool,
    rough: bool, // drawn while it moved, so once more when it holds still
}

pub const HTML: &str = "<div class=\"map\"><canvas data-drag></canvas><div class=\"hud\"><button class=\"ic\" data-do=\"map find\" aria-expanded=\"false\"><svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\"><circle cx=\"10\" cy=\"10\" r=\"6\"/><path d=\"M15 15l6 6\"/></svg><span>Search locations</span></button><div class=\"fix\"><b></b><span></span></div></div>\
<div class=\"low\"><div class=\"target\"></div><nav class=\"trail\"></nav><div class=\"acts\"><button class=\"act\" data-do=\"map up\">Step back</button><button class=\"act\" data-do=\"map me\">My location</button></div></div>\
<div class=\"zoom\"><button data-do=\"map in\">+</button><button data-do=\"map out\">\u{2212}</button></div>\
<div class=\"side\" data-pan hidden><div class=\"head\"><b></b><button class=\"act\" data-do=\"map close\">\u{d7}</button></div><div class=\"find\" hidden><div></div><div class=\"chips\"></div><div class=\"hits\"></div></div><div class=\"about\"></div><div class=\"off stack\"></div><h2></h2><div class=\"near\"></div><div class=\"keys\"></div></div></div>";

impl Map {
    fn new(d: &mut Doc, page: usize) -> Map {
        let get = |c: &str| d.by_class(page, c).unwrap();
        let (fix, find, acts, side) = (d.kids(get("fix")), d.kids(get("find")), d.kids(get("acts")), get("side"));
        let n = Parts {
            page, canvas: d.kids(page)[0], over: ["zoom", "target", "trail", "acts"].map(&get), seeker: get("ic"), state: fix[0], detail: fix[1], low: get("low"), target: get("target"), trail: get("trail"), back: acts[0], locate: 0, side, head: d.kids(get("head"))[0], find: get("find"), field: find[0], chips: find[1], hits: find[2],
            about: get("about"), off: get("off"), title: d.kids(side)[4], near: get("near"),
        };
        Map {
            n, chart: Chart::load().map(Rc::new), guide: Guide::default(), p: None, heading: None, cam: None, base: 0., follow: true, picked: None, other: None, drawn: vec![], size: (0., 0.), wide: false, z: 1., f: Field::default(), flight: None, shown_sys: String::new(), shown: String::new(), drew: None, neared: None, around: vec![],
            balls: Balls::default(), cuts: HashMap::new(), backdrop: (0, 0, vec![]), fingers: vec![], moved: 0., last: (0., 0., 0.), tapped: None, stirred: None, dirty: false, rough: false,
        }
    }

    fn c(&self) -> Rc<Chart> {
        self.chart.clone().unwrap()
    }
    fn sys(&self) -> String {
        self.other.clone().or_else(|| self.p.as_ref().map(|p| p.system.clone()).filter(|s| !s.is_empty())).unwrap_or_else(|| "Stanton".into())
    }
    fn star(&self) -> usize {
        let sys = self.sys();
        self.c().all.iter().position(|b| b.kind == "star" && b.sys == sys).unwrap_or(0)
    }
    fn is_ball(&self, t: usize) -> bool {
        t != ME && self.c().all[t].solid && self.c().all[t].kind != "star"
    }
    fn is_star(&self, t: usize) -> bool {
        t != ME && self.c().all[t].kind == "star"
    }
    fn spin(&self, t: usize) -> f64 {
        if self.is_ball(t) { self.p.as_ref().and_then(|p| p.turned.get(&t)).map_or(0., |a| a.to_radians()) } else { 0. }
    }
    fn pos(&self, t: usize) -> V {
        if t == ME { self.p.as_ref().and_then(|p| p.at).unwrap_or_default() } else { self.c().spot(&self.c().all[t], self.p.as_ref()) }
    }
    fn round(&self, t: usize) -> Option<usize> {
        *self.c().ring.get(t)?
    }
    fn radius(&self, t: usize) -> f64 {
        if t == ME { 0. } else { self.c().all[t].r }
    }
    fn middle(&self) -> V {
        self.cam.map_or([0.; 3], |c| plus(self.pos(c.at), c.pan))
    }

    fn look(&mut self, d: &mut Doc) {
        d.settle();
        d.measure();
        let s = d.scale as f64;
        let c = d.place(self.n.canvas);
        let (w, h, z) = (c.w as f64 / s, c.h as f64 / s, self.z);
        let left = if self.wide && d.value(self.n.side, "hidden").is_none() { d.place(self.n.side).w as f64 / s + 8. * z } else { 0. };
        let top = 46. * z;
        let low = if self.wide { 70. * z } else { (h * 0.4).min(d.place(self.n.low).h as f64 / s + 6.) };
        let tall = (h - top - low).max(120.);
        let half = (w - left).min(tall) / 2.;
        self.f = Field { w, h, left, x: left + (w - left) / 2., y: top + tall / 2., half: if half == 0. { 100. } else { half }, across: (w - left) / 2., tall: tall / 2. };
    }
    /// How far off the eye is, in pixels: smaller is a stronger perspective.
    fn lens(&self) -> f64 {
        self.f.half * 3.2
    }
    /// The scale at which a circle on the orbit plane fills the view.
    fn fits(&self, r: f64, pitch: f64) -> f64 {
        let (e, c) = (pitch.sin().abs(), pitch.cos());
        let mut s = self.f.half / r;
        for _ in 0..12 {
            let k = 1. / (1. - (r * s * c / self.lens()).min(0.8));
            s *= (0.94 * (self.f.across / (r * s * k.sqrt())).min(self.f.tall / (r * s * e * k + 14.))).min(1.3);
        }
        s
    }
    fn system(&self) -> f64 {
        let (c, sys) = (self.c(), self.sys());
        1.06 * c.all[..c.bodies].iter().filter(|t| t.sys == sys).map(|t| t.at[0].hypot(t.at[1])).fold(1., f64::max)
    }
    fn outer(&self, b: usize) -> f64 {
        let c = self.c();
        1.1 * c.moons(b).filter(|&t| c.all[t].kind == "moon").map(|t| gap(c.all[t].at, c.all[b].at)).fold(0., f64::max)
    }
    /// Seen more from above on a tall screen.
    fn slant(&self) -> f64 {
        (0.6 + (self.f.tall / self.f.across - 0.75) * 0.8).clamp(0.6, 1.15)
    }
    /// The day side, a little from the side.
    fn lit(&self, b: usize) -> f64 {
        let at = self.c().all[b].at;
        (-at[1]).atan2(-at[0]) + PI / 2. + 0.6 - self.spin(b)
    }
    // Views to go to: a whole system, a planet with its moons, or one thing close by.
    fn whole(&self) -> Cam {
        Cam { at: self.star(), pan: [0.; 3], yaw: -0.35, pitch: self.slant(), scale: self.fits(self.system(), self.slant()) }
    }
    fn family(&self, b: usize) -> Cam {
        let pitch = self.slant() - 0.1;
        Cam { at: b, pan: [0.; 3], yaw: self.lit(b) + 0.25, pitch, scale: self.fits(self.outer(b), pitch) }
    }
    fn close(&self, b: usize, p: Option<V>, from: Option<Cam>) -> Cam {
        let (yaw, pitch) = match (p, from.or(self.cam)) {
            (Some(p), _) => facing(p),
            (_, Some(c)) if c.at == b => (c.yaw, c.pitch.clamp(-1.2, 1.2)),
            _ => (self.lit(b), 0.25),
        };
        Cam { at: b, pan: [0.; 3], yaw, pitch, scale: self.f.half * 0.84 / self.radius(b) }
    }
    fn around(&self, t: usize, p: V) -> Cam {
        let (c, sys) = (self.c(), self.sys());
        let d = c.all[..c.bodies].iter().filter(|b| b.sys == sys).map(|b| gap(p, b.at)).fold(f64::MAX, f64::min);
        Cam { at: t, pan: [0.; 3], yaw: -0.35, pitch: 0.5, scale: self.fits((d * 1.25).min(self.system()).max(2e8), 0.5) }
    }
    fn view_of(&self, t: usize) -> Cam {
        if t == ME {
            return self.around(ME, self.pos(ME));
        }
        let c = self.c();
        let o = &c.all[t];
        if o.kind == "star" {
            return self.whole();
        }
        if o.solid {
            return self.close(t, None, None);
        }
        match o.body {
            Some(b) => {
                let v = self.close(b, Some(o.at), None);
                Cam { scale: if SMALL.contains(&&*o.kind) { self.f.half * 3. / c.all[b].r } else { v.scale }, ..v }
            }
            None => self.around(t, o.at),
        }
    }

    /// Fly there: out, across and in again, so that you see where you end up. After van Wijk and Nuij's smooth zooming and panning.
    fn fly(&mut self, to: Cam, still: bool) {
        self.follow = false;
        self.flight = None;
        self.dirty = true;
        let c = self.c();
        let sys = |t: usize| if t == ME { None } else { Some(&c.all[t].sys) };
        let Some(a) = self.cam.filter(|a| !still && a.scale > 0. && !matches!((sys(a.at), sys(to.at)), (Some(a), Some(b)) if a != b)) else {
            self.cam = Some(to);
            return;
        };
        let mid = self.middle();
        let path = sub(plus(self.pos(to.at), to.pan), mid);
        let (far, wide, rho) = (len(path), (2. * self.f.half / a.scale, 2. * self.f.half / to.scale), RHO);
        let yaw = a.yaw + self.spin(a.at) - self.spin(to.at);
        let long = if far < wide.0 * 1e-4 {
            (wide.1 / wide.0).ln().abs() / rho
        } else {
            let (r0, r1) = bend(far, wide);
            (r1 - r0) / rho
        };
        self.flight = Some(Flight { to, mid, path, far, wide, yaw, turn: wrap(to.yaw - yaw), pitch: a.pitch, long, time: (450. + long * 130.).min(1500.), began: Instant::now() });
        self.step();
    }
    /// Puts the camera where it is by now on its way.
    fn step(&mut self) {
        let Some(f) = &self.flight else { return };
        let t = f.began.elapsed().as_secs_f64() * 1000. / f.time;
        if t >= 1. {
            self.cam = Some(f.to);
            self.flight = None;
            self.dirty = true;
            return;
        }
        let e = if t < 0.5 { 4. * t * t * t } else { 1. - (2. - 2. * t).powi(3) / 2. };
        let s = e * f.long;
        let (k, wide) = if f.far < f.wide.0 * 1e-4 {
            (0., f.wide.0 * ((if f.wide.1 < f.wide.0 { -1. } else { 1. }) * RHO * s).exp())
        } else {
            let (r0, _) = bend(f.far, f.wide);
            let z = RHO * s + r0;
            (f.wide.0 / (RHO * RHO) / f.far * (r0.cosh() * z.tanh() - r0.sinh()), f.wide.0 * r0.cosh() / z.cosh())
        };
        let here = self.pos(f.to.at);
        let pan = std::array::from_fn(|i| f.mid[i] + f.path[i] * k.min(1.) - here[i]);
        self.cam = Some(Cam { at: f.to.at, pan, yaw: f.yaw + f.turn * e, pitch: f.pitch + (f.to.pitch - f.pitch) * e, scale: 2. * self.f.half / wide });
        self.dirty = true;
    }
    /// Turn round something else without the picture moving.
    fn hold(&mut self, t: usize) {
        let (mid, p, Some(c)) = (self.middle(), self.pos(t), self.cam) else { return };
        let yaw = c.yaw + self.spin(c.at) - self.spin(t);
        self.cam = Some(Cam { at: t, pan: sub(mid, p), yaw, ..c });
    }

    /// Zooming out goes from a place to its planet, its moons and the system; zooming in goes to what you picked, or what is under your finger.
    fn zoom_by(&mut self, mut k: f64, at: Option<(f64, f64)>, quick: bool) {
        self.flight = None;
        let Some(c) = self.cam else { return };
        let (f, t) = (self.f, c.at);
        let inner = if self.is_ball(t) { f.half / self.radius(t) * 330. } else { self.base * 2e5 };
        if quick && self.is_ball(t) && self.radius(t) * c.scale < f.half * 0.3 && c.scale > self.base * 6. {
            k *= k; // hurry through the empty space round a planet
        }
        if k > 1. && !self.is_ball(t) {
            let chart = self.c();
            let mut to = self.picked.filter(|&p| p != t && p != ME && chart.all[p].body.is_none());
            if to.is_none() {
                let mut best = (f.half * 0.35).max(70.);
                let (x, y) = at.unwrap_or((f.x, f.y));
                for &(o, a, b, r, _) in &self.drawn {
                    let d = (a - x).hypot(b - y) - r;
                    if o != t && o != ME && chart.all[o].solid && d < best {
                        (best, to) = (d, Some(o));
                    }
                }
            }
            if let Some(to) = to {
                self.hold(to);
                self.follow = false;
            }
        }
        let next = (c.scale * k).min(inner).max(self.base * 0.7);
        let real = next / c.scale;
        let mut cam = self.cam.unwrap();
        cam.scale = next;
        let size = self.radius(cam.at) * next;
        if self.is_ball(cam.at) && size > f.half * 0.55 {
            // Keep the ground under the finger, or the picked place, where it is.
            let (part, r) = (1. - 1. / real, size / real);
            let go = self.picked.filter(|&p| p != ME && at.is_none() && k > 1.).and_then(|p| {
                let p = &self.chart.as_ref()?.all[p];
                (p.body == Some(cam.at)).then(|| facing(p.at))
            });
            if let Some((yaw, pitch)) = go {
                cam.yaw += wrap(yaw - cam.yaw) * part;
                cam.pitch += (pitch - cam.pitch) * part;
                self.follow = false;
            } else if let Some((x, y)) = at.filter(|(x, y)| (x - f.x).hypot(y - f.y) < r) {
                cam.yaw += (x - f.x) / r * part / cam.pitch.cos().max(0.2);
                cam.pitch = (cam.pitch - (y - f.y) / r * part).clamp(-1.5, 1.5);
                self.follow = false;
            }
        }
        let glide = if k > 1. { real.powi(-2) } else { real.powf(1.4) };
        cam.pan = cam.pan.map(|v| v * glide); // glide to the middle
        self.cam = Some(cam);
        if k < 1. {
            let chart = self.c();
            let up = if t == ME || !chart.all[t].solid { Some(self.star()) } else if self.is_star(t) { None } else { self.round(t).or(Some(self.star())) };
            if let Some(up) = up {
                let least = if self.is_star(up) { self.base * 6. } else { self.fits(self.outer(up), 0.5) };
                if cam.scale < least && cam.scale < f.half * 0.3 / self.radius(t).max(1.) {
                    self.hold(up);
                    self.follow = false;
                }
            }
        }
        if !self.is_ball(self.cam.unwrap().at) {
            let c = self.cam.as_mut().unwrap();
            c.pitch = c.pitch.max(0.12);
        }
        self.dirty = true;
        self.stirred = Some(Instant::now());
    }
    fn set_base(&mut self) {
        self.base = self.fits(self.system(), self.slant());
    }
    fn reach(&mut self, t: usize) {
        if t != ME {
            let to = self.c().all[t].sys.clone();
            let here = self.p.as_ref().map(|p| p.system.clone()).filter(|s| !s.is_empty()).unwrap_or_else(|| "Stanton".into());
            self.other = (to != here).then_some(to);
        }
        self.set_base();
    }
    fn pick(&mut self, t: usize) {
        self.picked = Some(t);
        self.reach(t);
        self.fly(self.view_of(t), false);
    }
    /// What a step back leads to: from a place to its planet, from a planet to its moons, then the system.
    fn parent(&self) -> Option<Cam> {
        let c = self.flight.as_ref().map(|f| f.to).or(self.cam)?;
        let t = c.at;
        if t == ME {
            return Some(self.whole());
        }
        if self.is_star(t) {
            return (c.scale > self.base * 1.2 || len(c.pan) * c.scale > 20.).then(|| self.whole());
        }
        let chart = self.c();
        let o = &chart.all[t];
        if !o.solid {
            return Some(self.whole());
        }
        if c.scale > self.f.half * 1.3 / o.r {
            return Some(self.close(t, None, Some(c)));
        }
        if let Some(up) = self.round(t).filter(|_| o.kind == "moon") {
            return Some(self.family(up));
        }
        let outer = self.outer(t);
        Some(if outer > 0. && c.scale > self.fits(outer, 0.5) * 1.5 { self.family(t) } else { self.whole() })
    }
    /// Your spot: the globe with you in the middle, or the space round you.
    fn home(&mut self, still: bool) {
        self.other = None;
        self.set_base();
        let p = self.p.as_ref();
        let to = match p {
            Some(p) if p.how != "jump" => match (p.body, p.local, p.at) {
                (Some(b), Some(l), _) => self.close(b, Some(l), None),
                (_, _, Some(at)) => self.around(ME, at),
                (Some(b), _, _) => self.close(b, None, None),
                _ => self.whole(),
            },
            _ => self.whole(),
        };
        let still = still || self.cam.is_none();
        self.fly(to, still);
        self.follow = true;
    }

    /* ---------- fingers ---------- */
    fn grip(&self) -> (f64, f64, f64) {
        let n = self.fingers.len().max(1) as f64;
        let l: Vec<(f64, f64)> = self.fingers.iter().map(|f| (f.1.0 as f64, f.1.1 as f64)).collect();
        (l.iter().map(|p| p.0).sum::<f64>() / n, l.iter().map(|p| p.1).sum::<f64>() / n, if l.len() > 1 { (l[0].0 - l[1].0).hypot(l[0].1 - l[1].1) } else { 0. })
    }
    fn here(&self, d: &Doc, x: f32, y: f32) -> Spot {
        let p = d.place(self.n.canvas);
        ((x - p.x) / d.scale, (y - p.y) / d.scale)
    }
    fn down(&mut self, id: u32, at: Spot) {
        if self.fingers.is_empty() {
            self.moved = 0.;
        }
        self.fingers.push((id, at));
        self.last = self.grip();
    }
    fn drag(&mut self, id: u32, at: Spot) {
        let Some(f) = self.fingers.iter_mut().find(|f| f.0 == id) else { return };
        f.1 = at;
        let now = self.grip();
        let (dx, dy) = (now.0 - self.last.0, now.1 - self.last.1);
        self.moved += dx.hypot(dy) + if self.fingers.len() > 1 { 99. } else { 0. };
        if self.moved < 8. {
            return;
        }
        self.flight = None;
        self.follow = false;
        let Some(mut c) = self.cam else { return };
        let r = if self.is_ball(c.at) { self.radius(c.at) * c.scale } else { 0. };
        let globe = r > self.f.half * 0.55;
        if !globe && self.fingers.len() > 1 {
            let (sa, ca) = (c.yaw + self.spin(c.at)).sin_cos();
            let (u, v) = (-dx / c.scale, dy / c.scale / c.pitch.sin().abs().max(0.3));
            c.pan = plus(c.pan, [ca * u - sa * v, sa * u + ca * v, 0.]);
        } else {
            let k = r.max(140.);
            c.yaw -= dx / k / if globe { c.pitch.cos().max(0.2) } else { 1. };
            c.pitch = (c.pitch + dy / k).clamp(if self.is_ball(c.at) { -1.5 } else { 0.12 }, 1.5);
        }
        self.cam = Some(c);
        if self.last.2 > 0. && now.2 > 0. {
            self.zoom_by(now.2 / self.last.2, Some((now.0, now.1)), false);
        }
        self.dirty = true;
        self.last = now;
    }
    /// Says whether something may have been picked.
    fn lift(&mut self, id: u32, at: Spot, real: bool) -> bool {
        let before = self.fingers.len();
        self.fingers.retain(|f| f.0 != id);
        if self.fingers.len() == before {
            return false;
        }
        if !self.fingers.is_empty() {
            self.last = self.grip();
            return false;
        }
        if !real || self.moved >= 8. {
            return false;
        }
        let c = self.c();
        let (x, y) = (at.0 as f64, at.1 as f64);
        let (mut best, mut near) = (None, 24.);
        for &(t, a, b, s, _) in &self.drawn {
            let ball = t != ME && c.all[t].solid && s > self.f.half * 0.5;
            let d = ((a - x).hypot(b - y) - s).max(0.) + if ball { 12. } else { 0. };
            if d <= near {
                (near, best) = (d, Some(t));
            }
        }
        let twice = best.is_some() && best == self.picked && self.tapped.is_some_and(|t| t.elapsed() < Duration::from_millis(600));
        self.tapped = Some(Instant::now());
        if best.is_some_and(|b| self.cam.is_some_and(|c| c.at == b) && self.is_ball(b) && !twice && self.drawn.iter().find(|o| o.0 == b).is_some_and(|o| o.3 > self.f.half * 0.5)) {
            best = None; // the globe itself
        }
        self.picked = best;
        if let Some(b) = best.filter(|_| twice) {
            self.fly(self.view_of(b), false);
        }
        self.dirty = true;
        true
    }

    /* ---------- drawing ---------- */
    fn cut(&mut self, key: String, make: impl FnOnce() -> Option<Cut>) -> Option<Rc<Cut>> {
        if self.cuts.len() > 400 {
            self.cuts.clear();
        }
        self.cuts.entry(key).or_insert_with(|| make().map(Rc::new)).clone()
    }
    fn icon(&mut self, kind: &str, r: f64, white: bool, scale: f32) -> Option<Rc<Cut>> {
        self.cut(format!("i{kind} {r:.1} {white}"), || icon(kind, r as f32, ink(if white { 0xffffff } else { 0xe6f6ff }, 1.), scale))
    }

    fn draw(&mut self, d: &mut Doc) {
        if self.chart.is_none() || self.f.w < 1. || self.f.h < 1. {
            return;
        }
        if self.cam.is_none() {
            self.home(true);
        }
        self.dirty = false;
        let quick = self.moving();
        self.rough = quick;
        self.show_trail(d);
        if !quick {
            d.settle();
            d.measure();
        }
        let mut to = d.slate(self.n.canvas);
        self.behind(&mut to);
        self.draw_on(&mut to, d, quick);
        d.show(self.n.canvas, to);
    }
    fn moving(&self) -> bool {
        self.flight.is_some() || !self.fingers.is_empty() && self.moved >= 8. || self.stirred.is_some_and(|s| s.elapsed() < Duration::from_millis(150))
    }

    /// The dark room and the light of the projector, fanning out from below. Kept at half the size, since all of it is soft.
    fn behind(&mut self, to: &mut Slate) {
        let (w, h) = ((to.w + 1) / 2, (to.h + 1) / 2);
        if (self.backdrop.0, self.backdrop.1) != (w, h) {
            const FAN: [(f32, f32, [f32; 3]); 7] = [(-0.95, 0.16, [40., 120., 190.]), (-0.62, 0.1, [50., 140., 210.]), (-0.3, 0.05, [70., 150., 190.]), (-0.05, 0.04, [150., 100., 70.]), (0.16, 0.06, [60., 150., 200.]), (0.45, 0.12, [45., 125., 200.]), (0.85, 0.17, [35., 110., 180.])];
            const DARK: [(f32, [f32; 3]); 3] = [(0., [13., 44., 66.]), (0.45, [7., 25., 42.]), (1., [2., 6., 11.])];
            let (fw, fh) = (w as f32, h as f32);
            let mut px = Vec::with_capacity((w * h) as usize);
            for y in 0..h {
                for x in 0..w {
                    let (x, y) = (x as f32 + 0.5 - fw / 2., y as f32 + 0.5);
                    let t = (x.hypot(y - fh * 0.57) / (fw.max(fh) * 0.75)).min(1.);
                    let i = (t > DARK[1].0) as usize;
                    let part = (t - DARK[i].0) / (DARK[i + 1].0 - DARK[i].0);
                    let mut c: [f32; 3] = std::array::from_fn(|k| DARK[i].1[k] + (DARK[i + 1].1[k] - DARK[i].1[k]) * part);
                    let down = fh + 3. - y;
                    let (angle, far) = (x.atan2(down), x.hypot(down));
                    let t = far / (fw.hypot(fh) * 0.8);
                    let light = if t < 0.5 { 0.23 - 0.16 * t * 2. } else { (0.07 * (2. - t * 2.)).max(0.) } * 0.34;
                    for (a, n, col) in FAN {
                        let off = (angle - a).abs();
                        for k in 0..4 {
                            let k = ((n * (1. - k as f32 / 5.) - off) * far + 0.5).clamp(0., 1.);
                            (0..3).for_each(|i| c[i] += col[i] * light * k);
                        }
                    }
                    px.push(0xff000000 | (c[0].min(255.) as u32) << 16 | (c[1].min(255.) as u32) << 8 | c[2].min(255.) as u32);
                }
            }
            self.backdrop = (w, h, px);
        }
        let from = &self.backdrop.2;
        for (y, row) in to.px.chunks_exact_mut(to.w.max(1) as usize).enumerate() {
            let half = &from[y / 2 * w as usize..];
            row.chunks_mut(2).zip(half).for_each(|(p, c)| p.fill(*c));
        }
    }

    fn draw_on(&mut self, c: &mut Slate, d: &mut Doc, quick: bool) {
        let (f, cam, chart, z, sys) = (self.f, self.cam.unwrap(), self.c(), self.z, self.sys());
        let (w, h, s) = (f.w, f.h, cam.scale);
        let view = View { m: rows(cam.yaw + self.spin(cam.at), cam.pitch), mid: self.middle(), s, eye: self.lens(), f };
        let flat = cam.pitch.sin().abs().max(0.5);
        // Names keep clear of the buttons and the card that lie over the map.
        let (o, dots) = (d.place(self.n.canvas), c.scale);
        let mut labels: Vec<Taken> = self.n.over.iter().map(|&n| d.place(n)).filter(|p| p.w > 0.).map(|p| {
            let at = |v: f32, more: f32| (v / dots + more) as f64;
            ([at(p.x - o.x, -4.), at(p.y - o.y, -4.), at(p.x + p.w - o.x, 4.), at(p.y + p.h - o.y, 4.)], None)
        }).collect();
        self.drawn.clear();
        let (picked, here) = (self.picked, cam.at);
        let kind_of = |t: usize| if t == ME { "me" } else { &*chart.all[t].kind };
        let solid = |t: usize| t != ME && chart.all[t].solid;

        // Bodies are drawn far bigger than they are, or you would see nothing: they grow with the space round them up to a set size, then stay until they are really that big.
        struct Seen { t: usize, x: f64, y: f64, r: f64, z: f64 }
        let mut seen: Vec<Seen> = vec![];
        for (t, o) in chart.all[..chart.bodies].iter().enumerate().filter(|o| o.1.sys == sys) {
            let Some([x, y, k, near]) = view.land(o.at) else { continue };
            if chart.ring[t].is_some_and(|c| gap(o.at, chart.all[c].at) * s < 24.) && t != here && picked != Some(t) {
                continue;
            }
            let (cap, least) = match &*o.kind { "star" => (0.2, 20. * z), "moon" => (0.2, 6. * z), _ => (0.36, (f.half * 0.06).max(13.)) };
            let r = (o.r * s * k).max((chart.room[t] * s).max(least).min(f.half * cap) * k.sqrt().min(1.5));
            seen.push(Seen { t, x, y, r: r.min(1e6), z: near });
        }
        let big = seen.iter().find(|o| o.t == here && self.is_ball(here) && o.r > f.half * 0.55).map(|o| o.t); // looking at one globe
        if big.is_none() {
            // The game's cross through the middle, with where that is.
            let reach = 1.5 * w.max(h) / s;
            for (dx, dy) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
                let mut end = None;
                for i in 1..=12 {
                    let Some(b) = view.land(plus(view.mid, [dx * reach * i as f64 / 12., dy * reach * i as f64 / 12., 0.])) else { break };
                    end = Some(b);
                }
                if let (Some(a), Some(b)) = (view.land(view.mid), end) {
                    c.dashes(spot(a), spot(b), 1., ink(LINE, 0.2), (5., 6.));
                }
            }
        }
        for (t, o) in chart.all[..chart.bodies].iter().enumerate().filter(|o| o.1.sys == sys && o.1.kind != "star") {
            match chart.ring[t] {
                Some(up) => {
                    if seen.iter().any(|s| s.t == t) {
                        let a = chart.all[up].at;
                        view.orbit(c, [a[0], a[1], o.at[2]], chart.radius(t), picked == Some(t));
                    }
                }
                None if big.is_none() => view.orbit(c, [0., 0., o.at[2]], chart.radius(t), picked == Some(t)),
                _ => {}
            }
        }
        // Straight to the picked place, like the game's route line.
        let mine = self.p.as_ref().and_then(|p| p.at);
        let route = picked.filter(|&t| t != ME && self.other.is_none() && self.p.as_ref().is_some_and(|p| p.system == chart.all[t].sys)).and_then(|t| Some((mine?, self.pos(t))));

        enum Item { Body(usize), Place(usize, f64, f64) }
        let mut items: Vec<(bool, f64, Item)> = seen.iter().enumerate().map(|(i, o)| (true, o.z, Item::Body(i))).collect();
        if big.is_none() {
            for &t in chart.space.iter().filter(|&&t| chart.all[t].sys == sys && t != here) {
                if FAR.contains(&kind_of(t)) && picked != Some(t) && s <= self.base * 5. {
                    continue;
                }
                if let Some([x, y, _, near]) = view.land(chart.all[t].at) {
                    items.push((false, near, Item::Place(t, x, y)));
                }
            }
            if here != ME && !solid(here) && chart.all[here].body.is_none() && let Some([x, y, ..]) = view.land(chart.all[here].at) {
                items.push((false, 0., Item::Place(here, x, y)));
            }
        }
        let bodies_last = s < self.base * 3.5;
        items.sort_by(|a, b| (bodies_last && a.0).cmp(&(bodies_last && b.0)).then(a.1.total_cmp(&b.1)));
        let mut names: Vec<(usize, f64, f64, f64)> = vec![];
        let mut me: Option<(f64, f64, Option<f64>, f64)> = None;
        let mut crowd: Vec<(f64, f64)> = vec![];
        for (_, _, item) in items {
            let i = match item {
                Item::Place(t, x, y) => {
                    let k = kind_of(t);
                    if picked != Some(t) && t != here && k != "jump" {
                        if crowd.iter().any(|q| (q.0 - x).abs() < 13. * z && (q.1 - y).abs() < 13. * z) || (FAR.contains(&k) || k == "comm") && seen.iter().any(|o| (o.x - x).hypot(o.y - y) < o.r + 9. * z) {
                            continue;
                        }
                        crowd.push((x, y));
                    }
                    let n = match k { "cluster" | "mining" => "cluster", "station" => "orbital", k => k };
                    self.put(c, &mut labels, (t, x, y), n, if n == "cluster" { 8. } else if n == "jump" { 9. } else if s > self.base * 3.5 { 10. } else { 7. });
                    if picked == Some(t) || t == here || n != "cluster" && n != "comm" && s > self.base * 3.5 {
                        names.push((t, x, y, 14. * z));
                    }
                    continue;
                }
                Item::Body(i) => i,
            };
            let &Seen { t, x, y, r, .. } = &seen[i];
            let o = &chart.all[t];
            self.drawn.push((t, x, y, r, r));
            if x < -r * 1.3 || y < -r * 1.3 || x > w + r * 1.3 || y > h + r * 1.3 {
                continue;
            }
            if o.kind == "star" {
                let (hot, halo) = match &*o.sys { "Pyro" => (0xffe2b0, 0xff6a1f), "Nyx" => (0xffffff, 0xa9c8ff), _ => (0xfff6dc, 0xffcf6b) };
                let stops = [(0., 0.8), (0.2, 0.333), (0.5, 0.094), (1., 0.)];
                c.light(x as f32, y as f32, r as f32 * 4.5, true, |t| ink(halo, along(&stops, (t * 4.5 - 0.6) / 3.9)));
                c.light(x as f32, y as f32, r as f32, false, |t| if t < 0.6 { between(0xffffff, hot, t / 0.6) } else { between(hot, halo, (t - 0.6) / 0.4) });
            } else {
                let turned = self.p.as_ref().and_then(|p| p.turned.get(&t));
                let (sa, ca) = self.spin(t).sin_cos();
                let spun = view.m.map(|q| [q[0] * ca + q[1] * sa, q[1] * ca - q[0] * sa, q[2]]);
                let globe = big == Some(t);
                // Lit from where the star stands. Close up that needs the body's turn; without it the light comes from the upper left.
                let sun = if globe && turned.is_none() { unit([-0.5, 0.5, 0.75]) } else { unit(by(&view.m, o.at.map(|v| -v))) };
                if !self.balls.draw(c, &Ball { id: &o.id, planet: o.kind == "planet", r: o.r, at: (x, y, r), turn: spun, sun, glass: !globe, quick }) {
                    c.disc(x as f32, y as f32, r.min(4000.) as f32, ink(0x29465a, 1.));
                    c.ring(x as f32, y as f32, r.min(4000.) as f32, 1.5, ink(DIM, 1.), None);
                }
                if r > f.half * 0.2 && (t == here || r > f.half * 0.55) {
                    self.surface(c, &mut labels, &mut names, &mut me, t, (x, y, r), &spun);
                }
            }
            if picked == Some(t) {
                mark(c, x, y, r + 5.);
            }
        }
        if let (Some(route), Some(t)) = (route, picked) {
            let at = self.drawn.iter().find(|o| o.0 == t).map(|o| (o.1 as f32, o.2 as f32)).or_else(|| view.land(route.1).map(spot));
            let from = me.map(|m| (m.0 as f32, m.1 as f32)).or_else(|| view.land(route.0).map(spot));
            if let (Some(a), Some(b)) = (from, at) && (big.is_none() || me.is_some()) {
                c.line(a, b, 5., ink(ROUTE, 0.33));
                c.dashes(a, b, 3., ink(ROUTE, 1.), (3., 5.));
            }
        }
        if let Some(p) = &self.p {
            let sure = p.how == "exact";
            if let Some((x, y, course, margin)) = me {
                you(c, &mut labels, (x, y), course, margin, sure, z);
            } else if self.other.is_none() && big.is_none() {
                if let Some(at) = p.at {
                    if let Some([mut x, mut y, k, _]) = view.land(at) {
                        // Beside the enlarged planet you're at, not hidden in it.
                        if let Some((b, o)) = p.body.and_then(|b| Some((b, seen.iter().find(|o| o.t == b)?))).filter(|(_, o)| (x - o.x).hypot(y - o.y) < o.r + 4.) {
                            let a = p.local.map_or(-0.8, |l| {
                                let g = by(&view.m, turn(l, p.turned.get(&b).copied().unwrap_or(0.)));
                                (-g[1]).atan2(g[0])
                            });
                            (x, y) = (o.x + a.cos() * (o.r + 4.), o.y + a.sin() * (o.r + 4.));
                        }
                        you(c, &mut labels, (x, y), None, if sure { 0. } else { p.error * s * k }, sure, z);
                    }
                } else if let Some(o) = p.body.and_then(|b| seen.iter().find(|o| o.t == b)) {
                    c.ring(o.x as f32, o.y as f32, o.r as f32 + 7., 2., ink(GUESS, 1.), Some((5., 5.)));
                }
            }
        }
        // Names: bodies first, from the biggest, then places.
        if big.is_none() {
            seen.sort_by(|a, b| (picked == Some(b.t)).cmp(&(picked == Some(a.t))).then((kind_of(a.t) == "moon").cmp(&(kind_of(b.t) == "moon"))).then(b.r.total_cmp(&a.r)));
            for o in seen.iter().filter(|o| o.x > -o.r && o.x < w + o.r && o.y > 0. && o.y < h) {
                let (r, moon) = (o.r.min(f.half), kind_of(o.t) == "moon");
                let px = (z * (if moon { 9. } else { 12. } + r / z * 0.12).clamp(13., 30.)).round();
                self.lay(c, d, &mut labels, &chart.all[o.t].name.to_uppercase(), (o.x, o.y + r * 0.8), px, if moon { 0xbfe4f8 } else { TEXT }, r, flat);
            }
        }
        let order = |t: usize| if picked == Some(t) { 0 } else { match kind_of(t) { "jump" | "city" => 1, "station" => 2, _ => 3 } };
        names.sort_by_key(|n| order(n.0));
        let (family, room) = d.family(self.n.canvas);
        for (t, x, y, r) in names {
            let (name, weight, size) = (&chart.all[t].name, if picked == Some(t) { 600 } else { 500 }, 13. * z);
            let (path, long) = d.word(&family, weight, (size as f32, room), name);
            let long = long as f64;
            let Some(l) = [x + r + 5., x - r - 5. - long].into_iter().find(|&l| !self.blocked(&labels, [l - 3., y - 8. * z, l + long + 3., y + 8. * z], Skip::Of(t))) else { continue };
            labels.push(([l - 3., y - 8. * z, l + long + 3., y + 8. * z], None));
            let scale = c.scale;
            let word = path.and_then(|p| self.cut(format!("n{name} {weight} {size}"), || {
                let at = Transform::from_scale(scale, scale).pre_translate(0., size as f32 * 0.35);
                Cut::new(&[Part { path: &p, at, wide: Some(3.5), color: ink(INK, 1.), glow: None }, Part { path: &p, at, wide: None, color: ink(TEXT, 1.), glow: None }])
            }));
            if let Some(w) = word {
                c.put(&w, l as f32, y as f32);
            }
        }
    }

    fn blocked(&self, labels: &[Taken], [l, t, r, b]: [f64; 4], skip: Skip) -> bool {
        let f = &self.f;
        l < f.left + 2. || r > f.w - 2. || t < 48. * self.z || b > f.h || labels.iter().any(|(o, own)| !(skip == Skip::Owned && own.is_some() || own.is_some_and(|w| skip == Skip::Of(w))) && l < o[2] && r > o[0] && t < o[3] && b > o[1])
    }
    /// Names of planets and moons lie on the orbit plane, as they do in the game.
    #[allow(clippy::too_many_arguments)]
    fn lay(&mut self, c: &mut Slate, d: &Doc, labels: &mut Vec<Taken>, name: &str, (x, y): (f64, f64), px: f64, color: u32, r: f64, flat: f64) {
        const LEAN: f64 = 0.3;
        const WIDE: f64 = 1.22;
        let flat = (flat * 100.).round() / 100.;
        let (a, b) = (LEAN.cos(), LEAN.sin() * flat);
        let (path, long) = d.word("Oxanium, sans-serif", 700, (px as f32, d.family(self.n.canvas).1), name);
        let long = long as f64 * WIDE;
        // Clear of icons if that can be.
        let spots = [(x - long * a * 0.5, y + px * 0.9), (x - long * a * 0.1, y + px * 0.9), (x - long * a * 0.85, y + px * 0.7), (x - long * a * 0.5, y - r * 1.8 - long * b - 4.), (x + r + 4., y - r * 0.8)];
        let Some((l, t)) = [Skip::None, Skip::Owned].into_iter().find_map(|skip| spots.into_iter().find(|&(l, t)| !self.blocked(labels, [l - 2., t - px * flat, l + long * a, t + long * b + 2.], skip))) else { return };
        for i in 0..4 {
            let (i, j) = (i as f64 / 4., (i + 1) as f64 / 4.);
            labels.push(([l + long * a * i, t + long * b * i - px * flat * 0.9, l + long * a * j, t + long * b * j + 3.], None));
        }
        let scale = c.scale;
        let word = path.and_then(|p| self.cut(format!("b{name} {px} {color} {flat}"), || {
            let at = Transform::from_row((a * WIDE) as f32, (b * WIDE) as f32, -LEAN.sin() as f32, (a * flat) as f32, 0., 0.).post_scale(scale, scale);
            Cut::new(&[Part { path: &p, at, wide: Some(3.), color: ink(0x030c14, 0.75), glow: None }, Part { path: &p, at, wide: None, color: ink(color, 1.), glow: Some((ink(0x6ec8ff, 0.8), 6. * scale)) }])
        }));
        if let Some(w) = word {
            c.put(&w, l as f32, t as f32);
        }
    }
    fn put(&mut self, c: &mut Slate, labels: &mut Vec<Taken>, (t, x, y): (usize, f64, f64), kind: &str, r: f64) {
        let r = r * self.z;
        if x < -20. || y < -20. || x > self.f.w + 20. || y > self.f.h + 20. {
            return;
        }
        let white = self.picked == Some(t);
        if let Some(i) = self.icon(kind, r, white, c.scale) {
            c.put(&i, x as f32, y as f32);
        }
        self.drawn.push((t, x, y, 0., r));
        if kind != "cluster" {
            labels.push(([x - r, y - r, x + r, y + r], Some(t)));
        }
        if white {
            mark(c, x, y, r + 4.);
        }
    }
    /// What stands on a globe, and you on it.
    #[allow(clippy::too_many_arguments)]
    fn surface(&mut self, c: &mut Slate, labels: &mut Vec<Taken>, names: &mut Vec<(usize, f64, f64, f64)>, me: &mut Option<(f64, f64, Option<f64>, f64)>, b: usize, (cx, cy, r): (f64, f64, f64), spun: &[V; 3]) {
        let chart = self.c();
        let (size, f, z) = (chart.all[b].r, self.f, self.z);
        // Terrain is drawn taller than it is, so what stands on it has to go up with it.
        let lift = |p: V| {
            let r = len(p);
            let h = r - size;
            let k = (size + if h < 1e4 { h * RAISE } else { h + 1e4 * (RAISE - 1.) }) / r.max(1.);
            p.map(|v| v * k)
        };
        let (k, tight, few) = (r / size, r > f.half * 2.2, r < f.half * 0.55);
        let mut spots: Vec<(usize, f64, f64, f64, bool)> = vec![];
        for &t in &chart.on[b] {
            let o = &chart.all[t];
            if few && o.kind != "station" && o.kind != "city" && self.picked != Some(t) {
                continue;
            }
            let g = by(spun, lift(o.at));
            if g[2] < 0. && g[0].hypot(g[1]) < size {
                continue;
            }
            let (x, y) = (cx + g[0] * k, cy - g[1] * k);
            if x > -20. && y > -20. && x < f.w + 20. && y < f.h + 20. {
                spots.push((t, x, y, g[2], false));
            }
        }
        let small = |t: usize| SMALL.contains(&&*chart.all[t].kind);
        let rank = |t: usize| if self.picked == Some(t) { 0 } else { match &*chart.all[t].kind { "city" => 1, "station" => 2, _ if small(t) => 4, _ => 3 } };
        spots.sort_by(|a, z| rank(z.0).cmp(&rank(a.0)).then(a.3.total_cmp(&z.3)));
        let mut taken: Vec<(f64, f64)> = vec![];
        for o in spots.iter_mut().rev() {
            // The most important first; a crowded icon becomes a dot.
            let mine = self.picked == Some(o.0);
            o.4 = mine || (tight || !small(o.0)) && !taken.iter().any(|q| (q.0 - o.1).abs() < 15. * z && (q.1 - o.2).abs() < 15. * z);
            if o.4 {
                taken.push((o.1, o.2));
            }
        }
        for &(t, x, y, _, full) in &spots {
            if full {
                let kind = &*chart.all[t].kind;
                self.put(c, labels, (t, x, y), if kind == "station" { "orbital" } else { kind }, if kind == "city" || kind == "station" { 10. } else { 8.5 });
            } else {
                c.rect(x as f32 - 1., y as f32 - 1., 2., 2., ink(0xdcf4ff, 0.7));
                if tight {
                    self.drawn.push((t, x, y, 0., 3.));
                }
            }
        }
        if let Some(p) = self.p.as_ref().filter(|p| p.body == Some(b) && self.other.is_none()) && let Some(l) = p.local {
            let g = by(spun, lift(l));
            if g[2] > 0. || g[0].hypot(g[1]) > size {
                *me = Some((cx + g[0] * k, cy - g[1] * k, self.heading, if p.how == "exact" { 0. } else { p.error * k }));
            }
        }
        names.extend(spots.iter().rev().filter(|o| o.4).map(|o| (o.0, o.1, o.2, 11. * z)));
    }

    /* ---------- the words around it ---------- */
    fn chain(&self) -> Vec<usize> {
        let (star, t) = (self.star(), self.cam.map_or(ME, |c| c.at));
        let mut all = vec![star];
        if t != star {
            let up = if t == ME { None } else { self.c().all[t].body.or_else(|| self.round(t)) };
            if let Some(b) = up {
                all.extend(self.round(b));
                all.push(b);
            }
            all.push(t);
        }
        all
    }
    fn name(&self, t: usize) -> String {
        if t == ME { "Your position".into() } else { self.c().all[t].name.clone() }
    }
    fn show_trail(&self, d: &mut Doc) {
        let v = self.middle();
        let far = len(v);
        let deg = |x: f64| format!("{:.2}\u{b0}", x.to_degrees());
        d.flag(self.n.back, "disabled", self.parent().is_none());
        let chain: Vec<String> = self.chain().into_iter().enumerate().map(|(i, t)| format!("<button data-do=\"map trail {i}\">{}</button>", esc(&self.name(t)))).collect();
        let end = if far < 1e6 { String::new() } else { format!("<i>\u{203a}</i><span>{} {} {:.2} Gm</span>", deg((v[2] / far).asin()), deg(v[1].atan2(v[0])), far / 1e9) };
        d.swap(self.n.trail, &format!("<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\"><path d=\"M12 15s-5-4.5-5-8a5 5 0 0 1 10 0c0 3.5-5 8-5 8zM5 17l-1 4h16l-1-4\"/></svg>{}{end}", chain.join("<i>\u{203a}</i>")));
    }
    fn show_target(&mut self, d: &mut Doc, s: &Value) {
        let Some(cam) = self.cam else { return };
        let (chart, star) = (self.c(), self.star());
        let t = self.picked.or((cam.at != ME).then_some(cam.at));
        let sub = t.unwrap_or(star);
        if d.value(self.n.side, "hidden").is_none() {
            if self.guide.ready() {
                let looking = d.value(self.n.find, "hidden").is_none();
                let a = Around { chart: &chart, p: self.p.as_ref(), s };
                d.swap(self.n.about, &if looking || sub == ME { String::new() } else { self.guide.about(&a, sub, false) });
                if looking {
                    d.swap(self.n.chips, &self.guide.chips());
                    d.swap(self.n.hits, &self.guide.results(&a));
                }
            }
            d.write(self.n.head, &(self.name(sub) + if self.is_star(sub) && self.picked.is_none() { " system" } else { "" }));
        }
        let mut h = String::new();
        if let Some(t) = t.filter(|&t| t != ME) {
            let o = &chart.all[t];
            let badge = of(&BADGE, &o.kind).or_else(|| if o.kind == "mining" || o.kind == "lagrange" { of(&BADGE, "cluster") } else { None }).unwrap_or_else(|| glyph(&o.kind));
            let on = o.body.map_or(String::new(), |b| format!(" on {}", esc(&chart.all[b].name)));
            h = format!("<svg viewBox=\"-9 -9 18 18\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.5\" stroke-linejoin=\"round\" stroke-linecap=\"round\"><path d=\"{badge}\"/></svg><div><b>{}</b><span>{}{on}</span></div>", esc(&o.name), kind(o));
            if let Some((p, at)) = self.p.as_ref().and_then(|p| Some((p, p.at?))).filter(|(p, _)| p.system == o.sys && t != star) {
                h += &format!("<div class=\"far\"><b>{}{}</b><span>straight line</span></div>", if p.how == "exact" { "" } else { "About " }, dist(gap(at, self.pos(t))));
            }
            if self.picked == Some(t) && cam.at != t && o.body != Some(cam.at) {
                h += "<button class=\"act\" data-do=\"map go\">Go to</button>";
            }
            if !self.wide {
                h += "<button class=\"act\" data-do=\"map more\">Details</button>";
            }
        }
        d.swap(self.n.target, &h);
    }
    /// The panel with the facts: always there beside a wide map, over a narrow one when asked for.
    fn slide(&mut self, d: &mut Doc, show: bool) {
        let on = self.wide || show;
        d.flag(self.n.side, "hidden", !on);
        if on { d.scroll_to(self.n.side, 0., 0.) } else { self.seek(d, false) }
        self.dirty = true;
    }
    fn seek(&mut self, d: &mut Doc, on: bool) {
        d.flag(self.n.find, "hidden", !on);
        d.set(self.n.seeker, "aria-expanded", if on { "true" } else { "false" });
        d.flag(self.n.page, "data-seek", on);
    }
    fn nearby(&mut self, d: &mut Doc) {
        let chart = self.c();
        let mut l: Vec<(usize, f64)> = vec![];
        let mut title = String::new();
        let mut named = false;
        if let Some(p) = &self.p && let Some(from) = p.at.or_else(|| Some(chart.all[p.body?].at)) {
            named = p.at.is_none();
            l = chart.all.iter().enumerate().filter(|(_, t)| t.sys == p.system && !["cluster", "lagrange", "star"].contains(&&*t.kind) && (!named || t.body == p.body)).map(|(i, t)| (i, gap(from, chart.spot(t, Some(p))))).collect();
            l.sort_by(|a, z| if named { chart.all[a.0].name.cmp(&chart.all[z.0].name) } else { a.1.total_cmp(&z.1) });
            l.truncate(12);
            if !l.is_empty() {
                title = if named { format!("On {}", chart.all[p.body.unwrap()].name) } else if p.how == "exact" { "Nearest places".into() } else { "Nearest places, by the estimate".into() };
            }
        }
        d.write(self.n.title, &title);
        let h: String = l.iter().map(|&(t, far)| format!("<button class=\"row\" data-do=\"map pick {t}\"><span>{}</span><span>{}</span></button>", esc(&chart.all[t].name), if named { kind(&chart.all[t]).into() } else { dist(far) })).collect();
        self.around = l.into_iter().map(|t| t.0).collect();
        d.swap(self.n.near, &h);
    }

    /// Whether it wants to be drawn again soon, and in how many milliseconds.
    fn pace(&self) -> Option<u32> {
        if self.f.w < 1. { None } else if self.flight.is_some() || self.dirty { Some(16) } else if self.rough { Some(60) } else if self.balls.waiting() { Some(100) } else { None }
    }
}

const RHO: f64 = 1.3;
fn bend(u: f64, (w0, w1): (f64, f64)) -> (f64, f64) {
    let p2 = RHO * RHO;
    let b0 = (w1 * w1 - w0 * w0 + p2 * p2 * u * u) / (2. * w0 * p2 * u);
    let b1 = (w1 * w1 - w0 * w0 - p2 * p2 * u * u) / (2. * w1 * p2 * u);
    (-b0.asinh(), -b1.asinh())
}
fn spot(v: [f64; 4]) -> Spot {
    (v[0] as f32, v[1] as f32)
}
fn along(stops: &[(f32, f32)], t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    let i = stops.iter().rposition(|s| s.0 <= t).unwrap_or(0).min(stops.len() - 2);
    let (a, b) = (stops[i], stops[i + 1]);
    a.1 + (b.1 - a.1) * (t - a.0) / (b.0 - a.0)
}
fn between(a: u32, b: u32, t: f32) -> u32 {
    let one = |s: u32| { let (a, b) = ((a >> s & 255) as f32, (b >> s & 255) as f32); ((a + (b - a) * t) as u32) << s };
    0xff000000 | one(0) | one(8) | one(16)
}

struct View {
    m: [V; 3],
    mid: V,
    s: f64,
    eye: f64,
    f: Field,
}
impl View {
    /// Where a star-centred point lands: across, down, how much nearer things look there, and how near it is. Nothing behind the eye.
    fn land(&self, v: V) -> Option<[f64; 4]> {
        let [x, y, z] = by(&self.m, sub(v, self.mid));
        let d = 1. - z * self.s / self.eye;
        (d >= 0.12).then(|| [self.f.x + x * self.s / d, self.f.y - y * self.s / d, 1. / d, z])
    }
    /// A ring on the orbit plane, brighter where it is nearer.
    fn orbit(&self, c: &mut Slate, mid: V, r: f64, strong: bool) {
        let px = r * self.s;
        if px < 5. {
            return;
        }
        let near = (self.mid[1] - mid[1]).atan2(self.mid[0] - mid[0]);
        let arc = if px > 4000. { PI.min(7. * self.f.w.max(self.f.h) / px) } else { PI };
        let n = if arc == PI { ((60. + px / 4.) as i32).min(220) } else { 90 };
        let at = |j: i32| {
            let a = near - arc + 2. * arc * j as f64 / n as f64;
            self.land([mid[0] + r * a.cos(), mid[1] + r * a.sin(), mid[2]])
        };
        let mut from = at(0);
        for j in 1..=n {
            let to = at(j);
            if let (Some(a), Some(b)) = (from, to) {
                c.line(spot(a), spot(b), if strong { 2. } else { 1.4 }, ink(LINE, ((if strong { 0.95 } else { 0.62 }) * b[2].powf(1.7)).clamp(0.22, 1.) as f32));
            }
            from = to;
        }
    }
}

/// Little lines round what is picked.
fn mark(c: &mut Slate, x: f64, y: f64, r: f64) {
    for i in 0..24 {
        let (s, k) = (i as f64 * TAU / 24.).sin_cos();
        let (n, solid) = if i % 6 == 0 { (7., 1.) } else { (3.5, 0.55) };
        c.line(((x + k * r) as f32, (y + s * r) as f32), ((x + k * (r + n)) as f32, (y + s * (r + n)) as f32), 2., ink(MINE, solid));
    }
}
/// You: a green ring with an arrow when your spot was just read, yellow with its margin round it when it is an estimate.
fn you(c: &mut Slate, labels: &mut Vec<Taken>, (x, y): (f64, f64), course: Option<f64>, margin: f64, sure: bool, z: f64) {
    let col = if sure { MINE } else { GUESS };
    labels.push(([x - 13., y - 13., x + 13., y + 13.], None));
    let (px, py, z) = (x as f32, y as f32, z as f32);
    if margin > 14. {
        let r = margin.min(3000.) as f32;
        c.disc(px, py, r, ink(col, 0.12));
        c.ring(px, py, r, 1.5, ink(col, 1.), Some((5., 5.)));
    }
    c.disc(px, py, 11. * z, ink(0x020e0e, 0.7));
    c.ring(px, py, 11. * z, 2., ink(col, 1.), None);
    let mut b = PathBuilder::new();
    b.move_to(0., -7.);
    [(5., 5.), (0., 2.5), (-5., 5.)].iter().for_each(|p| b.line_to(p.0, p.1));
    b.close();
    if let Some(p) = b.finish().and_then(|p| p.transform(Transform::from_translate(px, py).pre_scale(z, z).pre_rotate(course.unwrap_or(0.) as f32))) {
        c.path(&p, ink(col, 1.));
    }
}

/// Small pictures of the icons, kept so that a hundred of them cost little.
fn icon(kind: &str, r: f32, color: u32, scale: f32) -> Option<Cut> {
    let tau = std::f32::consts::TAU;
    let mut full = PathBuilder::new();
    let mut thin = PathBuilder::new();
    let hex = |b: &mut PathBuilder, x: f32, y: f32, s: f32| {
        for k in 0..6 {
            let a = k as f32 * tau / 6. + 0.3;
            let p = (x + s * a.cos(), y + s * a.sin());
            if k == 0 { b.move_to(p.0, p.1) } else { b.line_to(p.0, p.1) }
        }
        b.close();
    };
    let bow = |b: &mut PathBuilder, (rx, ry): (f32, f32), lean: f32, from: f32, to: f32| {
        for k in 0..=16 {
            let a = from + (to - from) * k as f32 / 16.;
            let (x, y) = (rx * a.cos(), ry * a.sin());
            let p = (x * lean.cos() - y * lean.sin(), x * lean.sin() + y * lean.cos());
            if k == 0 { b.move_to(p.0, p.1) } else { b.line_to(p.0, p.1) }
        }
    };
    let at = Transform::from_scale(scale, scale);
    let glow = Some((ink(0x96d7ff, 0.75), 7. * scale));
    let two = |full: PathBuilder, thin: PathBuilder, wide: f32| {
        let (full, thin) = (full.finish(), thin.finish());
        let mut parts = vec![];
        parts.extend(thin.as_ref().map(|path| Part { path, at, wide: Some(wide), color, glow }));
        parts.extend(full.as_ref().map(|path| Part { path, at, wide: None, color, glow: if thin.is_some() && kind != "jump" { None } else { glow } }));
        Cut::new(&parts)
    };
    match kind {
        "cluster" => {
            hex(&mut full, r * 0.28, r * 0.1, r * 0.56);
            hex(&mut full, -r * 0.52, -r * 0.45, r * 0.27);
            hex(&mut full, -r * 0.42, r * 0.62, r * 0.33);
            two(full, thin, 1.)
        }
        // A rest stop or gas pocket out in space.
        "lagrange" | "orbital" => {
            (0..4).for_each(|k| bow(&mut thin, (r, r), 0., k as f32 * tau / 4. + 0.22, (k + 1) as f32 * tau / 4. - 0.22));
            if r > 8. {
                bow(&mut thin, (r * 1.25, r * 0.34), 0.1, 0., tau);
            }
            if kind == "orbital" {
                hex(&mut full, 0., 0., r * 0.42);
            } else {
                hex(&mut full, r * 0.1, r * 0.05, r * 0.3);
                hex(&mut full, -r * 0.3, -r * 0.22, r * 0.15);
                hex(&mut full, -r * 0.22, r * 0.32, r * 0.15);
            }
            two(full, thin, 1.4)
        }
        "jump" => {
            for k in 0..3 {
                for j in 0..=14 {
                    let (a, s) = (k as f32 * tau / 3. + j as f32 * 0.2, r * (1. - j as f32 / 16.));
                    if j == 0 { thin.move_to(s * a.cos(), s * a.sin()) } else { thin.line_to(s * a.cos(), s * a.sin()) }
                }
            }
            full.push_circle(0., 0., r * 0.16);
            two(full, thin, 1.7)
        }
        _ => {
            let disc: Path = PathBuilder::from_circle(0., 0., r)?;
            let sign = lines_of(glyph(kind))?;
            let k = r / 12.;
            Cut::new(&[
                Part { path: &disc, at, wide: None, color: ink(0x081622, 0.88), glow: None },
                Part { path: &disc, at, wide: Some(1.4), color, glow: None },
                Part { path: &sign, at: at.pre_scale(k, k), wide: Some(1.6 / k * (r / 9.).min(1.)), color, glow: None },
            ])
        }
    }
}

/// How sure the position is, in words.
fn status(s: &Value) -> (String, String) {
    let p = &s["position"];
    if !p.is_object() {
        return ("No position yet".into(), if s["actor"]["state"].is_object() { "The game hasn't said where you are." } else { "This starts once you spawn." }.into());
    }
    let here = text(&p["place"]).or(text(&p["system"])).unwrap_or("");
    let error = dist(p["error"].as_f64().unwrap_or(0.));
    let age = p["read_age"].as_f64();
    match p["how"].as_str().unwrap_or("") {
        "exact" => ("Exact".into(), format!("Read {} ago from {}, within {error}", since(age.unwrap_or(0.)), if p["read_by"] == "screen" { "the screen" } else { "/showlocation" })),
        "estimate" => ("Estimate".into(), format!("Could be off by {error}{}", age.map_or(String::new(), |a| format!(", last read {} ago", since(a))))),
        "jump" => ("Estimate".into(), "In a quantum jump, placed by the distance left".into()),
        "place" => ("Estimate".into(), format!("The game says you're at {here}")),
        _ => ("Area only".into(), format!("The game says {here}. Your exact spot isn't known.")),
    }
}
fn since(s: f64) -> String {
    if s < 60. { num(s, 0) + " s" } else if s < 3600. { num(s / 60., 0) + " min" } else { num(s / 3600., 0) + " h" }
}

/// The two ways to get an exact position are off until turned on, on the gaming PC.
fn offers(s: &Value, button: bool, at_hub: bool) -> String {
    if s["link"]["demo"] == true {
        return String::new();
    }
    let text = match s["position"]["screen"].as_str().unwrap_or("off") {
        "waiting" => "Screen reading is waiting for the game to be the active window.",
        "nothing" => "Screen reading finds no position text. Open the game\u{2019}s console with the ~ key, type r_DisplayInfo 2 and press Enter. The game must run in borderless window mode.",
        "unclear" => "Screen reading sees the position text but can't read it reliably here.",
        "missing" => "Windows has no English text recognition installed. Add English under Settings, Time and language, Language.",
        _ => "",
    };
    let mut h = String::new();
    if !button {
        h += "<p class=\"hint\">For an exact position, the hub can type /showlocation into the game\u{2019}s chat when you tap, then read the coordinates the game copies.";
        h += if at_hub { "</p><button class=\"act\" data-do=\"map locate\">Turn on the location button</button>" } else { " Turn on <b>Location button</b> in the hub settings on the gaming PC.</p>" };
    }
    if !text.is_empty() {
        h += &format!("<p class=\"hint\">{text}</p>");
    }
    h
}

impl Face {
    pub(super) fn open_map(&mut self, i: usize, up: usize) {
        let page = self.doc.add_to(up, HTML)[0];
        let mut m = Map::new(&mut self.doc, page);
        let acts = self.doc.by_class(page, "acts").unwrap();
        let keys = self.doc.by_class(page, "keys").unwrap();
        self.add_keys(i, acts, vec![go("Show my location", "show_location")]);
        m.n.locate = self.mfds[i].keys.last().unwrap().at;
        let more: Vec<Def> = vec![go("Game star map", "v_starmap"), go("Engage / stop jump", "v_toggle_qdrive_engagement"), nav()];
        self.add_keys(i, keys, more);
        self.mfds[i].map = Some(Box::new(m));
    }

    /// With every update from the hub.
    pub(super) fn paint_map(&mut self, i: usize) {
        let Some(mut m) = self.mfds[i].map.take() else { return };
        let s = &self.s["position"];
        let (state, detail) = status(&self.s);
        self.doc.write(m.n.state, &state);
        self.doc.write(m.n.detail, if m.chart.is_some() { &detail } else { "Couldn't load the map. Open this page again to retry." });
        self.doc.set(m.n.page, "data-how", s["how"].as_str().unwrap_or("none"));
        let button = self.actions.contains("show_location");
        self.doc.flag(m.n.locate, "hidden", !button);
        let off = offers(&self.s, button, self.at_hub);
        self.doc.flag(m.n.off, "hidden", off.is_empty());
        self.doc.swap(m.n.off, &off);
        if let Some(c) = m.chart.clone() {
            m.p = s.is_object().then(|| Pos {
                system: s["system"].as_str().unwrap_or("").into(), at: point(&s["at"]), local: point(&s["local"]), body: s["body"].as_str().and_then(|b| c.body(b)), how: s["how"].as_str().unwrap_or("").into(), error: s["error"].as_f64().unwrap_or(0.),
                turned: s["turned"].as_object().map_or(HashMap::new(), |t| t.iter().filter_map(|(k, v)| Some((c.body(k)?, v.as_f64()?))).collect()),
            });
            m.heading = ship_of(&self.s)["flight"]["instruments"]["heading"].as_f64();
            if self.balls_version != self.s["pictures"].as_i64().unwrap_or(0) {
                self.balls_version = self.s["pictures"].as_i64().unwrap_or(0);
                if self.balls_version == 0 {
                    self.pictures = Value::Null;
                } else {
                    self.asks.push(Ask::Get("pictures".into()));
                }
            }
            if m.balls.own != self.pictures {
                m.balls.owned(self.pictures.clone());
                m.dirty = true;
            }
            if m.f.w >= 1. {
                self.tick_map(&mut m);
            }
        }
        self.mfds[i].map = Some(m);
    }
    fn tick_map(&mut self, m: &mut Map) {
        let d = &mut self.doc;
        if let Some(sys) = m.p.as_ref().map(|p| p.system.clone()).filter(|s| *s != m.shown_sys) {
            m.shown_sys = sys;
            m.picked = None;
            m.look(d);
            m.home(true);
        } else if m.cam.is_none() {
            m.look(d);
            m.home(true);
        }
        if m.flight.is_none() && m.drew.is_none_or(|t| t.elapsed() > Duration::from_millis(230)) {
            m.drew = Some(Instant::now());
            if m.follow && let Some((how, local, at, body)) = m.p.as_ref().map(|p| (p.how.clone(), p.local, p.at, p.body)) {
                let cam = m.cam.unwrap();
                // Stay with the player.
                if how == "jump" {
                    if !m.is_star(cam.at) {
                        m.home(false);
                    }
                } else if let Some((b, l)) = body.zip(local).filter(|b| b.0 == cam.at) {
                    let (yaw, pitch) = facing(l);
                    m.cam = Some(Cam { at: b, yaw, pitch, pan: [0.; 3], ..cam });
                } else if at.is_some() && (body.is_some() && local.is_some() || cam.at != ME) {
                    m.home(false);
                }
            }
            // Redrawn only when something on it moved.
            let s = m.cam.unwrap().scale;
            let near = |v: Option<V>| v.map(|v| v.map(|v| (v * s * 2.).round() as i64));
            let now = m.p.as_ref().map_or(String::new(), |p| format!("{} {:?} {:?} {} {}", p.how, near(p.at), near(p.local), (p.error * s).round(), (m.heading.unwrap_or(0.) / 2.).round()));
            let now = format!("{now} {}", self.now / 10000);
            if now != m.shown {
                m.shown = now;
                m.dirty = true;
            }
            m.show_target(d, &self.s);
            if m.neared.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
                m.neared = Some(Instant::now());
                m.nearby(d);
            }
        }
        if m.dirty {
            m.look(d);
            m.draw(d);
        }
    }
    /// Between updates: flights, fingers, and maps that came in.
    pub(super) fn step_maps(&mut self) {
        for i in 0..self.mfds.len() {
            let Some(mut m) = self.mfds[i].map.take() else { continue };
            if m.chart.is_some() && m.cam.is_some() {
                let was = m.flight.is_some();
                m.step();
                if m.balls.arrived() || m.rough && !m.moving() {
                    m.dirty = true;
                }
                if m.dirty {
                    m.look(&mut self.doc);
                    m.draw(&mut self.doc);
                    if was && m.flight.is_none() {
                        m.show_target(&mut self.doc, &self.s);
                    }
                }
                self.asks.extend(m.balls.asks.drain(..).map(|p| Ask::Picture(format!("{p}?v={}", self.balls_version))));
            }
            self.mfds[i].map = Some(m);
        }
        if self.located.is_some_and(|t| t.elapsed() > Duration::from_secs(5)) {
            self.located = None;
            let p = &self.s["position"];
            // The hub can type the command but only the game can answer it, so say when no coordinates came back.
            if self.noted.is_none() && !(p["read_by"] == "command" && p["read_age"].as_f64().is_some_and(|a| a < 8.)) {
                self.say("No coordinates came back. Check the game's chat.");
            }
        }
    }
    pub(super) fn map_pace(&self) -> Option<u32> {
        self.mfds.iter().filter_map(|m| m.map.as_ref()?.pace()).min()
    }
    /// Whether everything on the maps is there.
    pub fn resting(&self) -> bool {
        self.map_pace().is_none()
    }
    /// A picture that the player added.
    pub fn pictured(&mut self, name: &str, file: Vec<u8>) {
        let name = name.split('?').next().unwrap_or("");
        for m in self.mfds.iter_mut().filter_map(|m| m.map.as_mut()) {
            m.balls.pictured(name, file.clone());
        }
    }

    /// Lays the map out for its size.
    pub(super) fn fit_map(&mut self, i: usize) {
        let Some(mut m) = self.mfds[i].map.take() else { return };
        self.doc.settle();
        self.doc.measure();
        let p = self.doc.place(m.n.page);
        if m.chart.is_some() && p.w >= 1. && (p.w, p.h) != m.size {
            let d = &mut self.doc;
            let first = m.size == (0., 0.);
            m.size = (p.w, p.h);
            m.z = self.big as f64;
            m.cuts.clear();
            let (w, h, z, was) = ((p.w / d.scale) as f64, (p.h / d.scale) as f64, m.z, m.wide);
            m.wide = w >= 720. * z && h >= 380. * z;
            if m.wide { d.set(m.n.page, "data-wide", if w < 1250. * z { "short" } else { "" }) } else { d.unset(m.n.page, "data-wide") }
            d.flag(m.n.page, "data-slim", w < 420. * z);
            if h < 440. * z || w < 330. * z { d.set(m.n.page, "data-tight", if w > 560. * z { "row" } else { "" }) } else { d.unset(m.n.page, "data-tight") }
            if m.wide != was || first {
                d.flag(m.n.side, "hidden", !m.wide);
            }
            m.look(d);
            if m.cam.is_some() {
                let old = m.base;
                m.set_base();
                m.cam.as_mut().unwrap().scale *= m.base / old;
                m.show_target(d, &self.s);
                m.dirty = true;
            }
            self.write_find(&m);
            self.tick_map(&mut m);
        }
        self.mfds[i].map = Some(m);
    }
    fn write_find(&mut self, m: &Map) {
        let html = self.text_box("find", &m.guide.text, "Place, planet, or something to buy");
        self.doc.swap(m.n.field, &html);
    }
    /// What is looked for on the map, while it is being written.
    pub(super) fn wrote_find(&mut self, text: Option<String>) {
        for i in 0..self.mfds.len() {
            let Some(mut m) = self.mfds[i].map.take() else { continue };
            if let Some(t) = &text {
                (m.guide.text, m.guide.seek, m.guide.good) = (t.clone(), None, None);
                m.show_target(&mut self.doc, &self.s);
            }
            self.write_find(&m);
            self.mfds[i].map = Some(m);
        }
    }

    pub(super) fn map_does(&mut self, i: usize, what: &str) {
        let (verb, rest) = what.split_once(' ').unwrap_or((what, ""));
        let n = rest.parse::<usize>().unwrap_or(0);
        if verb == "locate" {
            return self.asks.push(Ask::Post("settings".into(), json!({ "locate": true })));
        }
        let Some(mut m) = self.mfds[i].map.take() else { return };
        if m.chart.is_none() || m.cam.is_none() {
            self.mfds[i].map = Some(m);
            return;
        }
        let looking = self.doc.value(m.n.find, "hidden").is_none();
        let mut lost = false;
        let d = &mut self.doc;
        match verb {
            "find" => {
                if looking {
                    m.slide(d, false);
                } else {
                    m.slide(d, true);
                }
                m.seek(d, !looking);
            }
            "close" => if m.wide { m.seek(d, false) } else { m.slide(d, false) },
            "more" => {
                m.seek(d, false);
                m.slide(d, true);
            }
            "pick" => {
                m.seek(d, false);
                m.slide(d, false);
                m.look(d);
                if n < m.c().all.len() {
                    m.pick(n);
                }
            }
            "go" => m.picked.into_iter().for_each(|t| m.fly(m.view_of(t), false)),
            "up" => {
                if let Some(to) = m.parent() {
                    m.picked = None;
                    m.fly(to, false);
                }
            }
            "me" => {
                if m.p.as_ref().is_some_and(|p| p.at.is_some()) {
                    m.picked = None;
                    m.home(false);
                } else {
                    lost = true;
                }
            }
            "trail" => {
                if let Some(&t) = m.chain().get(n) {
                    m.picked = None;
                    if t == ME { m.home(false) } else { m.fly(m.view_of(t), false) }
                }
            }
            "in" => m.zoom_by(1.8, None, true),
            "out" => m.zoom_by(1. / 1.8, None, true),
            "fold" => {
                if !m.guide.open.remove(rest) {
                    m.guide.open.insert(rest.into());
                }
            }
            "seek" => {
                (m.guide.seek, m.guide.good) = (if m.guide.seek == Some(n) { None } else { Some(n) }, None);
                m.guide.text.clear();
            }
            "good" => m.guide.good = Some(n),
            "back" => m.guide.good = None,
            _ => {}
        }
        if verb != "fold" {
            self.write_in(None, "");
            // At a desk the field is ready to write in at once.
            if verb == "find" && !looking && !self.by_finger {
                let now = m.guide.text.clone();
                self.write_in(Some("find"), &now);
            }
        }
        if verb == "pick" {
            m.guide.open.clear();
        }
        self.write_find(&m);
        m.show_target(&mut self.doc, &self.s);
        m.dirty = true;
        if lost {
            self.say("Your exact spot isn't known yet.");
        }
        self.mfds[i].map = Some(m);
        self.step_maps();
    }
    pub(super) fn write_on_map(&mut self) {
        let now = self.mfds.iter().find_map(|m| Some(m.map.as_ref()?.guide.text.clone())).unwrap_or_default();
        self.write_in(Some("find"), &now);
        self.wrote_find(None);
    }

    /* ---------- fingers ---------- */
    /// The MFD whose map this is.
    pub(super) fn map_at(&self, n: usize) -> Option<usize> {
        self.mfds.iter().position(|m| m.map.as_ref().is_some_and(|m| m.n.canvas == n && m.cam.is_some()))
    }
    pub(super) fn map_finger(&mut self, i: usize, id: u32, x: f32, y: f32, what: Move) {
        let Some(mut m) = self.mfds[i].map.take() else { return };
        let at = m.here(&self.doc, x, y);
        match what {
            Move::Down => m.down(id, at),
            Move::On => m.drag(id, at),
            Move::Up(real) => {
                if m.lift(id, at, real) {
                    m.show_target(&mut self.doc, &self.s);
                }
                m.dirty = true;
            }
            Move::Wheel(by) => m.zoom_by((by.clamp(-200., 200.) as f64 / 420.).exp(), Some((at.0 as f64, at.1 as f64)), true),
        }
        self.mfds[i].map = Some(m);
    }
}

pub enum Move {
    Down,
    On,
    Up(bool),
    Wheel(f32),
}
