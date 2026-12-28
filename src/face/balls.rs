//! Lit balls with their relief, for the star map: what the web page has the graphics card do, worked out here.
//! The maps are our own, made by tools/planets.py: colors on top, heights below.
use crate::draw::slate::Slate;
use serde_json::Value;
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::sync::mpsc::{Receiver, Sender, channel};

/// Heights are drawn four times too tall, or no mountain would show on a ball this small.
pub const RAISE: f64 = 4.;
/// How wide a picture is kept: for the small balls, and for the one globe that is looked at closely.
const SMALL: usize = 256;
const LARGE: usize = 2048;

/// A picture with smaller copies of itself, each half as wide. `N` bytes for each pixel.
struct Levels<const N: usize>(Vec<(usize, usize, Vec<[u8; N]>)>);

impl<const N: usize> Levels<N> {
    fn new(w: usize, h: usize, px: Vec<[u8; N]>, most: usize) -> Levels<N> {
        let mut all = vec![(w, h, px)];
        while all.last().unwrap().0 > 16 && all.last().unwrap().1 > 1 {
            let (w, h, px) = all.last().unwrap();
            let (w2, h2) = (w / 2, h / 2);
            let mut out = Vec::with_capacity(w2 * h2);
            for y in 0..h2 {
                for x in 0..w2 {
                    let i = y * 2 * w + x * 2;
                    out.push(std::array::from_fn(|k| ((px[i][k] as u32 + px[i + 1][k] as u32 + px[i + w][k] as u32 + px[i + w + 1][k] as u32 + 2) / 4) as u8));
                }
            }
            if *w > most {
                all.clear();
            }
            all.push((w2, h2, out));
        }
        all.shrink_to_fit();
        Levels(all)
    }
    fn wide(&self) -> f32 {
        self.0[0].0 as f32
    }
    fn level(&self, detail: f32) -> usize {
        (detail.round().max(0.) as usize).min(self.0.len() - 1)
    }
    /// `u` goes round, from -1 to 2.
    #[inline(always)]
    fn get(&self, level: usize, u: f32, v: f32) -> [f32; N] {
        let (w, h, px) = &self.0[level];
        let (w, h) = (*w, *h);
        // Never below zero, so that cutting off the fraction rounds down.
        let (x, y) = ((u + 1.) * w as f32 - 0.5, (v * h as f32 - 0.5).clamp(0., (h - 1) as f32));
        let (x0, y0) = (x as usize, y as usize);
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let x0 = if x0 >= 2 * w { x0 - 2 * w } else if x0 >= w { x0 - w } else { x0 };
        let x1 = if x0 + 1 >= w { 0 } else { x0 + 1 };
        let (top, low) = (&px[y0 * w..][..w], &px[(y0 + 1).min(h - 1) * w..][..w]);
        let (a, b, c, d) = (top[x0], top[x1], low[x0], low[x1]);
        let mut out = [0.; N];
        for i in 0..N {
            let (a, b, c, d) = (a[i] as f32, b[i] as f32, c[i] as f32, d[i] as f32);
            let (t, l) = (a + (b - a) * fx, c + (d - c) * fx);
            out[i] = (t + (l - t) * fy) * (1. / 255.);
        }
        out
    }
}

struct Map {
    color: Levels<3>,
    height: Option<Levels<1>>, // the player's own pictures have none
    full: bool,
}

struct Job {
    name: String,
    full: bool,
    own: Option<Vec<u8>>, // the file, if it is the player's
}

#[derive(Default)]
pub struct Balls {
    maps: HashMap<String, Map>,  // by body, and by body and "*" for the player's
    waits: HashMap<String, bool>, // what is on its way, and whether that is the full one
    todo: Option<Sender<Job>>,
    done: Option<Receiver<(String, Option<Map>)>>,
    ranges: Value,
    pub own: Value, // how the player's pictures lie on the bodies
    globe: Option<(Look, Vec<u32>)>,
    pub asks: Vec<String>, // the player's pictures to fetch
}

/// What a globe looked like when it was drawn last, so that it is only drawn again when that changed.
#[derive(PartialEq)]
struct Look {
    name: String,
    full: (bool, bool),
    size: (i32, i32),
    at: [i32; 14],
}

/// How a ball is to be drawn.
pub struct Ball<'a> {
    pub id: &'a str,
    pub planet: bool,
    pub r: f64, // in metres
    pub at: (f64, f64, f64), // on the map: across, down, and how large
    pub turn: [[f64; 3]; 3], // body axes to view axes (right, up, towards you), by rows
    pub sun: [f64; 3],       // towards the star, in view axes
    pub glass: bool,
    pub quick: bool, // while the map moves
}

fn load(j: &Job) -> Option<Map> {
    let file = match &j.own {
        Some(f) => f,
        None => super::file(&format!("/planets/{}.webp", j.name))?,
    };
    let mut d = image_webp::WebPDecoder::new(std::io::Cursor::new(file)).ok()?;
    let (w, h) = d.dimensions();
    let (w, h) = (w as usize, h as usize);
    let each = if d.has_alpha() { 4 } else { 3 };
    let mut px = vec![0; d.output_buffer_size()?];
    d.read_image(&mut px).ok()?;
    let most = if j.full { LARGE } else { SMALL };
    let tall = w / 2;
    let color = |n: usize| px.chunks_exact(each).take(n).map(|p| [p[0], p[1], p[2]]).collect::<Vec<_>>();
    if j.own.is_some() {
        return (h * 2 >= w && w >= 32).then(|| Map { color: Levels::new(w, tall.min(h), color(w * tall.min(h)), most), height: None, full: j.full });
    }
    // The heights are half as wide.
    let mut low = Vec::with_capacity(tall * tall / 2);
    for y in 0..tall / 2 {
        let from = (tall + y) * w;
        low.extend((0..tall).map(|x| [px.get((from + x) * each).copied().unwrap_or(0)]));
    }
    Some(Map { color: Levels::new(w, tall, color(w * tall), most), height: Some(Levels::new(tall, tall / 2, low, most)), full: j.full })
}

#[inline(always)]
fn atan(y: f32, x: f32) -> f32 {
    let (a, b) = (x.abs(), y.abs());
    let t = a.min(b) / a.max(b).max(1e-12);
    let s = t * t;
    let mut r = ((-0.046_496_473 * s + 0.159_314_22) * s - 0.327_622_76) * s * t + t;
    if b > a {
        r = PI / 2. - r;
    }
    if x < 0. {
        r = PI - r;
    }
    if y < 0. { -r } else { r }
}
/// Where a point on a body is on its map, and how far it is from the middle.
#[inline(always)]
fn spot(v: [f32; 3]) -> (f32, f32, f32) {
    let flat = v[0] * v[0] + v[1] * v[1];
    (atan(v[1], v[0]) / TAU + 0.5, atan(flat.sqrt(), v[2]) / PI, (flat + v[2] * v[2]).sqrt())
}
fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl Balls {
    /// Starts loading a map, off to the side, unless it is on its way.
    fn want(&mut self, name: &str, full: bool, own: Option<Vec<u8>>) {
        if self.waits.get(name).is_some_and(|f| *f || !full) {
            return;
        }
        if self.todo.is_none() {
            let (todo, jobs) = channel::<Job>();
            let (ready, done) = channel();
            std::thread::spawn(move || {
                for j in jobs {
                    let m = load(&j);
                    if ready.send((if j.own.is_some() { j.name + "*" } else { j.name }, m)).is_err() {
                        break;
                    }
                }
            });
            (self.todo, self.done) = (Some(todo), Some(done));
        }
        self.waits.insert(name.into(), full);
        _ = self.todo.as_ref().unwrap().send(Job { name: name.trim_end_matches('*').into(), full, own });
    }
    /// Takes in maps that were loaded. Says whether there were any.
    pub fn arrived(&mut self) -> bool {
        let new: Vec<_> = self.done.iter().flat_map(|d| d.try_iter()).collect();
        let any = !new.is_empty();
        for (name, m) in new {
            if let Some(m) = m {
                self.waits.remove(&name);
                self.maps.insert(name, m);
            } // what can't be read is not asked for again
        }
        any
    }
    pub fn waiting(&self) -> bool {
        self.waits.keys().any(|k| !self.maps.contains_key(k))
    }
    /// Which pictures the player added.
    pub fn owned(&mut self, own: Value) {
        self.own = own;
        self.maps.retain(|k, _| !k.ends_with('*'));
        self.waits.retain(|k, _| !k.ends_with('*'));
        self.globe = None;
    }
    pub fn pictured(&mut self, name: &str, file: Vec<u8>) {
        let id = name.trim_end_matches("-small");
        let full = id == name;
        self.waits.remove(&format!("{id}*"));
        self.want(&format!("{id}*"), full, Some(file));
    }

    /// Whether it could be drawn. Until its map is there it can't.
    pub fn draw(&mut self, to: &mut Slate, b: &Ball) -> bool {
        if self.ranges.is_null() {
            self.ranges = super::file("/planets/index.json").and_then(|f| serde_json::from_slice(f).ok()).unwrap_or_default();
        }
        let Some(range) = self.ranges[b.id].as_array().map(|r| [0, 1, 3].map(|i| r[i].as_f64().unwrap_or(0.))) else { return false };
        let full = !b.glass;
        if !self.maps.get(b.id).is_some_and(|m| m.full || !full) {
            self.want(b.id, full, None);
        }
        // Only one of the large ones is kept.
        if full {
            self.maps.retain(|k, m| !m.full || k.trim_end_matches('*') == b.id);
        }
        let mine = format!("{}*", b.id);
        if self.own[b.id].is_object() && !self.maps.get(&mine).is_some_and(|m| m.full || !full) && self.waits.get(&mine).is_none_or(|f| !*f && full) {
            self.waits.insert(mine.clone(), full);
            self.asks.push(if full { b.id.into() } else { format!("{}-small", b.id) });
        }
        let Some(map) = self.maps.get(b.id) else { return false };
        let pic = self.maps.get(&mine);
        let scale = to.scale as f64;
        let (x, y, r) = (b.at.0 * scale, b.at.1 * scale, b.at.2 * scale);
        let out = r * (1. + RAISE * range[1].max(0.) / b.r) + if b.planet { r * 0.12 } else { 0. } + 2.;
        let (l, t) = ((x - out).floor().max(0.), (y - out).floor().max(0.));
        let (wide, tall) = ((x + out).ceil().min(to.w as f64) - l, (y + out).ceil().min(to.h as f64) - t);
        if wide < 1. || tall < 1. {
            return true;
        }
        // While it moves, and on large screens, each pixel worked out stands for more than one.
        let most = if b.quick { 45e3 } else { 420e3 };
        let each = (wide * tall / most).sqrt().max(1.);
        let (w, h) = ((wide / each).ceil() as i32, (tall / each).ceil() as i32);
        let hills = range[1] > range[0];
        let shape = Shape {
            mid: [((x - l) / each) as f32, ((y - t) / each) as f32], r: (r / each) as f32,
            to_body: std::array::from_fn(|j| std::array::from_fn(|i| b.turn[i][j] as f32)), sun: b.sun.map(|v| v as f32),
            low: (RAISE * range[0] / b.r) as f32, high: (RAISE * range[1] / b.r) as f32,
            steps: if b.at.2 > 40. && !b.glass && hills { if b.quick { 10 } else { 24 } } else { 0 },
            glass: b.glass, air: b.planet as u8 as f32,
            shift: if pic.is_some() { self.own[b.id]["shift"].as_f64().unwrap_or(0.) as f32 } else { 0. },
            lift: if pic.is_some() { self.own[b.id]["lift"].as_f64().unwrap_or(1.) as f32 } else { 1. },
            hills: if pic.is_some() && hills { range[2] as f32 } else { 0. },
            color: &pic.unwrap_or(map).color, height: map.height.as_ref(),
        };
        if b.glass {
            to.stretch(&shape.draw(w, h), w, h, (l as i32, t as i32), each as f32);
            return true;
        }
        let m = |v: f64, by: f64| (v * by) as i32;
        let t3 = |i: usize, j: usize| m(b.turn[i][j], r.min(4e4));
        let look = Look {
            name: b.id.into(), full: (map.full, pic.is_some_and(|p| p.full)), size: (w, h),
            at: [m(x, 2.), m(y, 2.), m(r, 2.), t3(0, 0), t3(0, 1), t3(0, 2), t3(1, 0), t3(1, 1), t3(1, 2), m(b.sun[0], 200.), m(b.sun[1], 200.), m(b.sun[2], 200.), b.quick as i32, pic.is_some() as i32],
        };
        if self.globe.as_ref().is_none_or(|g| g.0 != look) {
            let px = shape.draw(w, h);
            self.globe = Some((look, px));
        }
        to.stretch(&self.globe.as_ref().unwrap().1, w, h, (l as i32, t as i32), each as f32);
        true
    }
}

struct Shape<'a> {
    mid: [f32; 2],
    r: f32,
    to_body: [[f32; 3]; 3],
    sun: [f32; 3],
    low: f32,
    high: f32,
    steps: u32,
    glass: bool,
    air: f32,
    shift: f32,
    lift: f32,
    hills: f32,
    color: &'a Levels<3>,
    height: Option<&'a Levels<1>>,
}

impl Shape<'_> {
    #[inline(always)]
    fn body(&self, x: f32, y: f32, z: f32) -> [f32; 3] {
        let [a, b, c] = &self.to_body;
        [a[0] * x + a[1] * y + a[2] * z, b[0] * x + b[1] * y + b[2] * z, c[0] * x + c[1] * y + c[2] * z]
    }

    fn draw(&self, w: i32, h: i32) -> Vec<u32> {
        let mut out = vec![0u32; (w * h) as usize];
        if out.len() < 20_000 {
            self.rows(&mut out, w, 0);
            return out;
        }
        // Large ones are shared out, so that a finger doesn't have to wait for them.
        let hands = std::thread::available_parallelism().map_or(1, |n| n.get().clamp(1, 4)) as i32;
        let each = (h + hands - 1) / hands;
        std::thread::scope(|s| {
            for (i, part) in out.chunks_mut((w * each) as usize).enumerate() {
                s.spawn(move || self.rows(part, w, i as i32 * each));
            }
        });
        out
    }

    /// Draws some of the rows, from the one with this number.
    fn rows(&self, out: &mut [u32], w: i32, from: i32) {
        let detail = |wide: f32| (wide / TAU / self.r).log2();
        let fine = self.height.map_or(0., |h| detail(h.wide()));
        let (level, near) = (self.color.level(detail(self.color.wide()) + 0.3), self.height.map_or(0, |h| h.level(fine)));
        let (top, low) = (1. + self.high.max(0.), 1. + self.low.min(0.));
        let mean = 1. + (self.low + self.high) / 2.;
        let ground = |v: [f32; 3]| {
            let (a, b, long) = spot(v);
            (1. + self.low + (self.high - self.low) * self.height.map_or(0., |h| h.get(near, a, b)[0]), long)
        };
        let px = 1. / self.r;
        for (i, p) in out.chunks_exact_mut(w as usize).enumerate().flat_map(|(y, row)| row.iter_mut().enumerate().map(move |(x, p)| ((x, y), p))) {
            let (qx, qy) = ((i.0 as f32 + 0.5 - self.mid[0]) * px, (self.mid[1] - (i.1 as i32 + from) as f32 - 0.5) * px);
            let d2 = qx * qx + qy * qy;
            let d = d2.sqrt();
            let (mut z, mut edge, mut hit) = (0., 1., false);
            if self.steps > 0 && d < top {
                if d < low * 0.92 {
                    // Where it is seen from above, a few guesses are enough to find the ground.
                    z = (mean * mean - d2).sqrt();
                    for _ in 0..3 {
                        let g = ground(self.body(qx, qy, z)).0;
                        z = (g * g - d2).max(0.).sqrt();
                    }
                    hit = true;
                } else {
                    let a = (top * top - d2).sqrt();
                    let b = if d < low { (low * low - d2).sqrt() } else { -0.3 * a };
                    let s = (a - b) / self.steps as f32;
                    z = a;
                    for _ in 0..self.steps {
                        z -= s;
                        let (g, long) = ground(self.body(qx, qy, z));
                        if long < g {
                            let (mut hi, mut lo) = (z + s, z);
                            for _ in 0..5 {
                                let m = (hi + lo) / 2.;
                                let (g, long) = ground(self.body(qx, qy, m));
                                if long < g { lo = m } else { hi = m }
                            }
                            (z, hit) = (lo, true);
                            break;
                        }
                    }
                    if !hit && d < low {
                        (z, hit) = (b, true);
                    }
                }
            } else if self.steps == 0 && d < 1. + px {
                (hit, edge) = (true, ((1. - d) / px + 0.5).clamp(0., 1.));
                z = (1. - d2.min(1.)).max(0.).sqrt();
            }
            if !hit {
                if !self.glass && self.air > 0. && d < 1.12 {
                    let g = ((-(d - 1.).max(0.) * 26.).exp() - 0.05).max(0.) * 0.6;
                    *p = pack([0.55 * g, 0.75 * g, g], g);
                }
                continue;
            }
            let v = self.body(qx, qy, z);
            let long = (d2 + z * z).sqrt().max(1e-6);
            let n = [qx / long, qy / long, z / long];
            let day = n[0] * self.sun[0] + n[1] * self.sun[1] + n[2] * self.sun[2];
            let (a, b, _) = spot(v);
            let mut c = self.color.get(level, a - self.shift, b).map(|c| c * self.lift);
            if self.hills > 0. && let Some(h) = self.height {
                // A player's own picture has no hills drawn in, so shade it from the heights.
                let one = 1.5 * fine.max(0.).exp2();
                let (sx, sy) = (one / h.0[0].0 as f32, one / h.0[0].1 as f32);
                let k = (self.high - self.low) / 4.;
                let up = v[2] / long;
                let east = (h.get(near, a + sx, b)[0] - h.get(near, a - sx, b)[0]) * k / (4. * PI * sx * (1. - up * up).max(0.).sqrt().max(0.15));
                let north = (h.get(near, a, b - sy)[0] - h.get(near, a, b + sy)[0]) * k / (2. * PI * sy);
                let by = 1. + 0.42 * ((east - north) * 0.7 / self.hills).clamp(-1.4, 1.4);
                c = c.map(|c| c * by);
            }
            let side = 1. - n[2].max(0.);
            if self.glass {
                // Small ones are see-through on the night side with a thin bright rim, as on the game's map.
                let (lit, rim) = (smooth(-0.05, 0.35, day), side * side * side.sqrt().sqrt());
                let (by, more) = (0.66 + 0.69 * lit, rim * (0.55 + 0.25 * lit));
                let solid = 0.74 + 0.26 * lit.max(rim * 0.7);
                let c = [c[0] * by + 0.3 * more, c[1] * by + 0.55 * more, c[2] * by + 0.72 * more];
                *p = pack(c.map(|c| c.min(1.) * solid * edge), solid * edge);
                continue;
            }
            let by = (0.74 + 0.42 * smooth(-0.12, 0.7, day)) * (1. - 0.38 * side * side * side.sqrt());
            let haze = self.air * side * side * side * 0.5 * smooth(-0.3, 0.4, day);
            *p = pack([c[0] * by + 0.35 * haze, c[1] * by + 0.55 * haze, c[2] * by + 0.85 * haze].map(|c| c.min(1.) * edge), edge);
        }
    }
}

fn pack([r, g, b]: [f32; 3], a: f32) -> u32 {
    let a = (a * 255. + 0.5) as u32;
    let one = |v: f32| ((v * 255. + 0.5) as u32).min(a);
    a << 24 | one(r) << 16 | one(g) << 8 | one(b)
}
