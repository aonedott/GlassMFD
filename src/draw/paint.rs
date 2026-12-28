//! Puts boxes, letters and drawings into a picture, all by plain sums on this side: nothing is asked of the graphics card.
use super::css::Tree;
use super::letters::{Line, Run};
use super::style::{Back, Color, Len, Picture, Shadow, Style};
use super::{Area, Doc, Place, TEXT};
use std::cell::RefCell;
use std::rc::Rc;
use tiny_skia::{FillRule, LineCap, LineJoin, Mask, Path, PathBuilder, Rect, Stroke, StrokeDash, Transform};

/// A picture, or a part of one: four bytes for each pixel (blue, green, red, how solid), the colors already multiplied.
pub struct Canvas<'a> {
    pub px: &'a mut [u32],
    pub at: Area,
}

/// A drawing, read once and kept: its lines with how each looks.
#[derive(Default)]
pub struct Drawing {
    size: (f32, f32),
    pub old: bool, // something in it changed, so its lines have to be read again
    parts: Vec<Piece>,
}

#[derive(PartialEq)]
struct Piece {
    path: Path, // in screen pixels, from the corner of its box
    fill: Option<Color>,
    even_odd: bool,
    stroke: Option<(Color, Stroke)>,
}

impl Piece {
    fn reach(&self, dx: f32, dy: f32) -> Area {
        let b = self.path.bounds();
        // Sharp corners stick out up to four times half the width.
        let far = self.stroke.as_ref().map_or(0., |s| s.1.width * if s.1.line_join == LineJoin::Round { 0.5 } else { 2. });
        Area { l: (b.left() + dx - far).floor() as i32, t: (b.top() + dy - far).floor() as i32, r: (b.right() + dx + far).ceil() as i32, b: (b.bottom() + dy + far).ceil() as i32 }
    }
}

pub(super) fn times(c: u32, by: u32) -> u32 {
    let two = |v: u32| {
        let t = (v & 0xff00ff) * by + 0x800080;
        ((t + ((t >> 8) & 0xff00ff)) >> 8) & 0xff00ff
    };
    two(c) | two(c >> 8) << 8
}
pub(super) fn over(under: u32, c: u32) -> u32 {
    match c >> 24 {
        255 => c,
        0 => under,
        a => c + times(under, 255 - a),
    }
}
fn ready(c: Color, opacity: f32) -> u32 {
    let [r, g, b, a] = c.0;
    let a = (a as f32 * opacity).round() as u32;
    times(u32::from_le_bytes([b, g, r, 255]), a)
}
fn mix(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

impl Canvas<'_> {
    pub(super) fn row(&mut self, y: i32, l: i32, r: i32) -> &mut [u32] {
        let wide = (self.at.r - self.at.l) as usize;
        let from = (y - self.at.t) as usize * wide;
        &mut self.px[from + (l - self.at.l) as usize..from + (r - self.at.l) as usize]
    }

    pub(super) fn fill(&mut self, a: Area, c: u32) {
        let a = a.cut(self.at);
        if a.empty() || c >> 24 == 0 {
            return;
        }
        for y in a.t..a.b {
            let row = self.row(y, a.l, a.r);
            if c >> 24 == 255 { row.fill(c) } else { row.iter_mut().for_each(|p| *p = over(*p, c)) }
        }
    }

    /// A color for each pixel, within a shape.
    fn pour(&mut self, a: Area, shape: &Round, mut color: impl FnMut(i32, i32) -> u32) {
        let a = a.cut(self.at).cut(shape.at);
        if a.empty() {
            return;
        }
        if shape.square() {
            for y in a.t..a.b {
                self.row(y, a.l, a.r).iter_mut().zip(a.l..).for_each(|(p, x)| *p = over(*p, color(x, y)));
            }
            return;
        }
        for y in a.t..a.b {
            let (from, to) = shape.full(y);
            for (p, x) in self.row(y, a.l, a.r).iter_mut().zip(a.l..) {
                let c = color(x, y);
                *p = over(*p, if x >= from && x < to { c } else { times(c, shape.cover(x, y)) });
            }
        }
    }

    fn mask(&mut self, m: &Mask, (x, y): (i32, i32), area: Area, c: u32) {
        let (w, h) = (m.width() as i32, m.height() as i32);
        let a = Area { l: x, t: y, r: x + w, b: y + h }.cut(area).cut(self.at);
        if !a.empty() {
            self.cover(m.data(), w, (x, y), a, c);
        }
    }
    fn cover(&mut self, data: &[u8], wide: i32, (x, y): (i32, i32), a: Area, c: u32) {
        for row in a.t..a.b {
            let from = ((row - y) * wide + a.l - x) as usize;
            for (p, &k) in self.row(row, a.l, a.r).iter_mut().zip(&data[from..]) {
                match k {
                    0 => {}
                    255 => *p = over(*p, c),
                    k => *p = over(*p, times(c, k as u32)),
                }
            }
        }
    }

    pub(super) fn path(&mut self, p: &Path, dx: f32, dy: f32, area: Area, rule: FillRule, c: u32) {
        let b = p.bounds();
        let a = Area { l: (b.left() + dx).floor() as i32, t: (b.top() + dy).floor() as i32, r: (b.right() + dx).ceil() as i32, b: (b.bottom() + dy).ceil() as i32 }.cut(area).cut(self.at);
        if a.empty() || c >> 24 == 0 {
            return;
        }
        if let Some(mut m) = Mask::new((a.r - a.l) as u32, (a.b - a.t) as u32) {
            m.fill_path(p, rule, true, Transform::from_translate(dx - a.l as f32, dy - a.t as f32));
            self.mask(&m, (a.l, a.t), area, c);
        }
    }
}

/// A rectangle of whole pixels with round corners: top left, top right, bottom right, bottom left.
struct Round {
    at: Area,
    r: [f32; 4],
}

impl Round {
    fn new(at: Area, r: [f32; 4]) -> Round {
        // Corners that would meet are made smaller together.
        let (w, h) = ((at.r - at.l) as f32, (at.b - at.t) as f32);
        let f = [(r[0] + r[1], w), (r[2] + r[3], w), (r[0] + r[3], h), (r[1] + r[2], h)].iter().map(|(a, b)| if a > b { b / a } else { 1. }).fold(1., f32::min);
        Round { at, r: r.map(|r| r * f) }
    }
    fn plain(at: Area) -> Round {
        Round { at, r: [0.; 4] }
    }
    fn square(&self) -> bool {
        self.r.iter().all(|&r| r < 0.5)
    }
    /// The pixels in this row that lie fully inside.
    fn full(&self, y: i32) -> (i32, i32) {
        if self.square() {
            return (self.at.l, self.at.r);
        }
        let (up, down) = ((y - self.at.t) as f32, (self.at.b - 1 - y) as f32);
        let side = |top: f32, low: f32| {
            let r = if up < top { top } else if down < low { low } else { 0. };
            r.ceil() as i32
        };
        (self.at.l + side(self.r[0], self.r[3]), self.at.r - side(self.r[1], self.r[2]))
    }
    fn cover(&self, x: i32, y: i32) -> u32 {
        (self.part(x as f32 + 0.5, y as f32 + 0.5) * 255.).round() as u32
    }
    fn part(&self, x: f32, y: f32) -> f32 {
        let a = self.at;
        let (l, t, r, b) = (x - a.l as f32, y - a.t as f32, a.r as f32 - x, a.b as f32 - y);
        if l < 0. || t < 0. || r < 0. || b < 0. {
            return 0.;
        }
        let corner = |dx: f32, dy: f32, r: f32| (dx < r && dy < r).then(|| (r - ((r - dx).powi(2) + (r - dy).powi(2)).sqrt() + 0.5).clamp(0., 1.));
        corner(l, t, self.r[0]).or_else(|| corner(r, t, self.r[1])).or_else(|| corner(r, b, self.r[2])).or_else(|| corner(l, b, self.r[3])).unwrap_or(1.)
    }
}

type Stops = Vec<(Color, Option<Len>)>;
thread_local!(static RAMPS: RefCell<Vec<(Stops, f32, bool, Rc<Ramp>)>> = const { RefCell::new(vec![]) });

/// The colors of a gradient by how far along it a pixel is.
struct Ramp {
    stops: Vec<(f32, [f32; 4])>,
    table: Vec<u32>, // for one that changes slowly
    repeat: Option<f32>,
    long: f32,
}

impl Ramp {
    /// The last few are kept, because the same ones come back for every spot that is painted.
    fn of(list: &Stops, long: f32, repeats: bool) -> Rc<Ramp> {
        RAMPS.with_borrow_mut(|all| {
            if let Some(r) = all.iter().find(|r| r.1 == long && r.2 == repeats && r.0 == *list) {
                return r.3.clone();
            }
            if all.len() > 40 {
                all.remove(0);
            }
            let r = Rc::new(Ramp::new(list, long, repeats));
            all.push((list.clone(), long, repeats, r.clone()));
            r
        })
    }
    fn new(list: &Stops, long: f32, repeats: bool) -> Ramp {
        let n = list.len();
        let mut at: Vec<Option<f32>> = list.iter().map(|s| s.1.as_ref().map(|l| l.of(long))).collect();
        at[0].get_or_insert(0.);
        at[n - 1].get_or_insert(long);
        let mut stops = vec![];
        for i in 0..n {
            let here = at[i].unwrap_or_else(|| {
                let next = (i..n).find(|&j| at[j].is_some()).unwrap();
                let prev = at[i - 1].unwrap();
                prev + (at[next].unwrap() - prev) / (next - i + 1) as f32
            });
            let here = stops.last().map_or(here, |s: &(f32, _)| here.max(s.0));
            at[i] = Some(here);
            stops.push((here, ready(list[i].0, 1.).to_le_bytes().map(|b| b as f32)));
        }
        let mut r = Ramp { repeat: repeats.then(|| stops[n - 1].0 - stops[0].0).filter(|r| *r > 0.), stops, table: vec![], long };
        if !repeats && long > 0. {
            r.table = (0..=1024).map(|i| r.exact(i as f32 / 1024. * long)).collect();
        }
        r
    }
    fn exact(&self, mut at: f32) -> u32 {
        let s = &self.stops;
        if let Some(r) = self.repeat {
            at = (at - s[0].0).rem_euclid(r) + s[0].0;
        }
        let i = s.iter().position(|s| at < s.0);
        let c = match i {
            Some(0) => s[0].1,
            None => s[s.len() - 1].1,
            Some(i) => mix(s[i - 1].1, s[i].1, (at - s[i - 1].0) / (s[i].0 - s[i - 1].0)),
        };
        u32::from_le_bytes(c.map(|v| (v + 0.5) as u8))
    }
    fn get(&self, at: f32) -> u32 {
        if self.table.is_empty() { self.exact(at) } else { self.table[(at / self.long * 1024. + 0.5).clamp(0., 1024.) as usize] }
    }
}

fn whole(p: Place) -> Area {
    Area { l: p.x.round() as i32, t: p.y.round() as i32, r: (p.x + p.w).round() as i32, b: (p.y + p.h).round() as i32 }
}

fn background(b: &Back, inner: Area, shape: &Round, area: Area, to: &mut Canvas) {
    let (w, h) = ((inner.r - inner.l) as f32, (inner.b - inner.t) as f32);
    let (tw, th) = b.size.as_ref().map_or((w, h), |s| (s.0.of(w), s.1.of(h)));
    if tw <= 0. || th <= 0. {
        return;
    }
    let (px, py) = (inner.l as f32 + b.at.0.of(w - tw), inner.t as f32 + b.at.1.of(h - th));
    // Where within one copy of the picture a pixel is, or none if it isn't in any.
    let tiled = b.size.is_some() || b.at != (Len::ZERO, Len::ZERO);
    let once = b.once;
    let spot = move |x: i32, y: i32| {
        let (x, y) = (x as f32 + 0.5 - px, y as f32 + 0.5 - py);
        if !tiled {
            Some((x, y))
        } else if once {
            (x >= 0. && y >= 0. && x < tw && y < th).then_some((x, y))
        } else {
            Some((x.rem_euclid(tw), y.rem_euclid(th)))
        }
    };
    match &b.picture {
        Picture::Plain(c) => {
            let c = ready(*c, 1.);
            if shape.square() { to.fill(shape.at.cut(area), c) } else if c >> 24 > 0 { to.pour(area, shape, |_, _| c) }
        }
        Picture::Linear(angle, stops, repeats) => {
            let (s, c) = angle.to_radians().sin_cos();
            let (s, c) = (if s.abs() < 1e-5 { 0. } else { s }, if c.abs() < 1e-5 { 0. } else { c });
            let long = (tw * s).abs() + (th * c).abs();
            let ramp = Ramp::of(stops, long, *repeats);
            let along = |x: f32, y: f32| (x - tw / 2.) * s - (y - th / 2.) * c + long / 2.;
            if s == 0. && !tiled && shape.square() {
                let a = shape.at.cut(area);
                (a.t..a.b).for_each(|y| to.fill(Area { t: y, b: y + 1, ..a }, ramp.exact(along(0., y as f32 + 0.5 - py))));
            } else {
                to.pour(area, shape, |x, y| spot(x, y).map_or(0, |(x, y)| ramp.get(along(x, y))));
            }
        }
        Picture::Radial(cx, cy, stops) => {
            let (cx, cy) = (cx.of(tw), cy.of(th));
            let far = |c: f32, w: f32| c.abs().max((w - c).abs()) * std::f32::consts::SQRT_2;
            let (rx, ry) = (far(cx, tw), far(cy, th));
            let ramp = Ramp::of(stops, rx, false);
            to.pour(area, shape, |x, y| spot(x, y).map_or(0, |(x, y)| ramp.get((((x - cx) / rx).powi(2) + ((y - cy) / ry).powi(2)).sqrt() * rx)));
        }
    }
}

fn erf(x: f32) -> f32 {
    let t = 1. / (1. + 0.3275911 * x.abs());
    let y = 1. - ((((1.0614054 * t - 1.4531521) * t + 1.4214138) * t - 0.28449672) * t + 0.2548296) * t * (-x * x).exp();
    y * x.signum()
}

fn shadow(s: &Shadow, shape: &Round, area: Area, to: &mut Canvas) {
    let c = ready(s.color, 1.);
    let grow = if s.inside { -s.spread } else { s.spread };
    let a = shape.at;
    let (l, t, r, b) = (a.l as f32 + s.x - grow, a.t as f32 + s.y - grow, a.r as f32 + s.x + grow, a.b as f32 + s.y + grow);
    let snapped = Round::new(Area { l: l.round() as i32, t: t.round() as i32, r: r.round() as i32, b: b.round() as i32 }, shape.r.map(|r| if r > 0. { (r + grow).max(0.) } else { 0. }));
    let deep = s.blur / 2. * std::f32::consts::SQRT_2;
    // How much of it there is along each side. The two together say how much there is at a pixel.
    let along = |from: i32, to: i32, a: f32, b: f32| -> Vec<f32> {
        let to = if s.blur <= 0. { from } else { to };
        (from..to).map(|v| v as f32 + 0.5).map(|v| (erf((v - a) / deep) - erf((v - b) / deep)) / 2.).collect()
    };
    let (across, down) = (along(area.l, area.r, l, r), along(area.t, area.b, t, b));
    let there = |x: i32, y: i32| if s.blur <= 0. { snapped.cover(x, y) } else { (across[(x - area.l) as usize] * down[(y - area.t) as usize] * 255.).round() as u32 };
    let far = s.blur.ceil() as i32;
    let round = shape.r.iter().chain(&snapped.r).fold(0f32, |a, r| a.max(*r)).ceil() as i32;
    let less = |a: Area, by: i32| Area { l: a.l + by, t: a.t + by, r: a.r - by, b: a.b - by };
    if s.inside {
        // Far from the edges there is none.
        return around(area.cut(a), less(snapped.at, far + round), |part| to.pour(part, shape, |x, y| times(c, 255 - there(x, y))));
    }
    let all = less(snapped.at, -far);
    // Nothing is painted under the box itself.
    around(area.cut(all), less(a, round), |part| {
        to.pour(part, &Round::plain(all), |x, y| {
            let mine = if x >= a.l && x < a.r && y >= a.t && y < a.b { shape.cover(x, y) } else { 0 };
            if mine == 255 { 0 } else { times(times(c, there(x, y)), 255 - mine) }
        })
    });
}

/// The parts of an area that lie around a hole.
pub(super) fn around(a: Area, hole: Area, mut each: impl FnMut(Area)) {
    let h = hole.cut(a);
    if h.empty() {
        return each(a);
    }
    for part in [Area { b: h.t, ..a }, Area { t: h.b, ..a }, Area { t: h.t, b: h.b, r: h.l, ..a }, Area { t: h.t, b: h.b, l: h.r, ..a }] {
        if !part.empty() {
            each(part);
        }
    }
}

/// Softens a mask, by averaging three times, which is close to how browsers do it.
pub(super) fn soften(m: &mut [u8], w: usize, h: usize, blur: f32) {
    let wide = ((blur / 2. * 1.88).floor() as usize).max(1);
    if wide < 2 {
        return;
    }
    let mut line = vec![0u8; w.max(h)];
    let mut pass = |m: &mut [u8], from: usize, step: usize, n: usize, left: usize| {
        (0..n).for_each(|i| line[i] = m[from + i * step]);
        let mut sum = 0u32;
        for i in 0..n + left {
            if i < n {
                sum += line[i] as u32;
            }
            if i >= left {
                let at = i - left;
                m[from + at * step] = (sum / wide as u32) as u8;
                if i + 1 >= wide {
                    sum -= line.get(i + 1 - wide).filter(|_| i + 1 - wide < n).copied().unwrap_or(0) as u32;
                }
            } else if i + 1 >= wide {
                sum -= line[i + 1 - wide] as u32;
            }
        }
    };
    for turn in 0..3 {
        let left = if wide % 2 == 1 || turn == 1 { wide / 2 } else { (wide - 1) / 2 };
        (0..h).for_each(|y| pass(m, y * w, 1, w, left));
        (0..w).for_each(|x| pass(m, x, w, h, left));
    }
}

impl super::Node {
    /// The part of an element where nothing is painted, if only its edges show, with the shadow inside them.
    pub(super) fn hole(&self) -> Option<Area> {
        let s = self.style.as_deref()?;
        if !(s.back.is_empty() && s.round.iter().all(|r| *r == Len::ZERO) && self.boxes.is_empty() && self.run.as_ref().is_none_or(|r| r.glyphs.is_empty()) && self.slate.is_none() && self.tag != "svg") {
            return None;
        }
        let far = s.shadow.iter().filter(|s| s.inside).map(|s| s.blur + s.spread.abs() + s.x.abs().max(s.y.abs())).fold(0., f32::max) + 1.;
        let (a, w) = (self.at, s.line.map(|w| w + far));
        Some(Area { l: (a.x + w[3]).ceil() as i32, t: (a.y + w[0]).ceil() as i32, r: (a.x + a.w - w[1]).floor() as i32, b: (a.y + a.h - w[2]).floor() as i32 })
    }
}

impl Doc {
    /// Paints an element and what is in it, but only the part within the area.
    pub(super) fn paint(&mut self, n: usize, area: Area, to: &mut Canvas) {
        let node = &self.nodes[n];
        let area = area.cut(node.all);
        if area.empty() {
            return;
        }
        let s = node.style.as_deref().unwrap();
        let shape = Round::new(whole(node.at), std::array::from_fn(|i| s.round[i].of(node.at.w)));
        let polygon = polygon(s, node.at);
        let clipped = polygon.as_ref().is_some_and(|p| !holds(p, area)) || s.hides && !shape.square() && !node.boxes.is_empty() && [(area.l, area.t), (area.r - 1, area.t), (area.l, area.b - 1), (area.r - 1, area.b - 1)].iter().any(|&(x, y)| shape.cover(x, y) < 255);
        if !(s.opacity < 1. || s.bright != 1. || s.mask.is_some() || clipped) {
            return self.inside_of(n, &shape, area, to);
        }
        if s.opacity <= 0. {
            return;
        }
        if let Some(h) = node.hole().filter(|h| !h.cut(area).empty()) {
            return around(area, h, |part| self.paint(n, part, to));
        }
        // Painted apart first, then put on as a whole.
        let (opacity, bright, mask) = (s.opacity, s.bright, s.mask.clone());
        let mut px = vec![0u32; area.size() as usize];
        self.inside_of(n, &shape, area, &mut Canvas { px: &mut px, at: area });
        if bright != 1. {
            for p in &mut px {
                let a = *p >> 24;
                let up = |s: u32| (((*p >> s & 255) as f32 * bright) as u32).min(a) << s;
                *p = up(0) | up(8) | up(16) | a << 24;
            }
        }
        let all = Round::plain(area);
        if let Some(m) = mask {
            let mut cover = vec![0u32; px.len()];
            background(&m, shape.at, &all, area, &mut Canvas { px: &mut cover, at: area });
            px.iter_mut().zip(cover).for_each(|(p, c)| *p = times(*p, c >> 24));
        }
        if clipped {
            if let Some(p) = polygon.and_then(|p| lines(&p))
                && let Some(mut m) = Mask::new((area.r - area.l) as u32, (area.b - area.t) as u32)
            {
                m.fill_path(&p, FillRule::Winding, true, Transform::from_translate(-area.l as f32, -area.t as f32));
                px.iter_mut().zip(m.data()).for_each(|(p, c)| *p = times(*p, *c as u32));
            } else {
                let wide = area.r - area.l;
                px.iter_mut().zip(0..).for_each(|(p, i): (_, i32)| *p = times(*p, shape.cover(area.l + i % wide, area.t + i / wide)));
            }
        }
        let part = (opacity * 255.).round() as u32;
        let mut from = px.iter();
        to.pour(area, &all, |_, _| times(*from.next().unwrap(), part));
    }

    fn inside_of(&mut self, n: usize, shape: &Round, area: Area, to: &mut Canvas) {
        let node = &self.nodes[n];
        let s = node.style.as_deref().unwrap();
        let mine = area.cut(node.clip);
        let mut kids = self.stack(n);
        // What stands behind something that hides all of it isn't painted.
        let from = kids.iter().rposition(|&k| self.hides(k, area)).unwrap_or(0);
        if s.letters.seen && !mine.empty() && !kids.first().is_some_and(|&k| from > 0 || self.hides(k, area)) {
            self.box_of(n, s, shape, mine, to);
        }
        if s.letters.seen && !mine.empty() {
            if self.nodes[n].tag == "svg" {
                self.sketch(n, mine, to);
            } else if self.nodes[n].slate.is_some() {
                self.slated(n, mine, to);
            } else if let Some(run) = self.nodes[n].run.take() {
                self.text(n, &run, mine, to);
                self.nodes[n].run = Some(run);
            }
        }
        for k in kids.drain(from..) {
            self.paint(k, area, to);
        }
        let node = &self.nodes[n];
        let s = node.style.as_deref().unwrap();
        if s.scrolls.1 && node.long.1 > 0. && s.letters.seen {
            // A thin bar that shows how far down this is.
            let (h, long) = (node.at.h - 4., node.long.1);
            let part = h * node.at.h / (node.at.h + long);
            let top = node.at.y + 2. + (h - part) * node.scroll.1 / long;
            let z = s.zoom.max(1.);
            let color = s.vars.get("--edge").and_then(|c| super::style::fill_in(c, &s.vars)).and_then(|c| Color::read(&c)).unwrap_or(Color([128; 4]));
            let bar = whole(Place { x: node.at.x + node.at.w - 6. * z, y: top, w: 4. * z, h: part });
            to.pour(mine, &Round::new(bar, [2. * z; 4]), |_, _| ready(color, 1.));
        }
        if let Some((w, away, c, broken)) = s.outline {
            let a = whole(node.at);
            let (o, w) = (away.round() as i32, w.round().max(1.) as i32);
            let far = Area { l: a.l - o - w, t: a.t - o - w, r: a.r + o + w, b: a.b + o + w };
            (if broken { dashes } else { frame })(far, [w; 4], [ready(c, 1.); 4], area, to);
        }
    }

    /// Whether this element, or one in it, covers all of an area.
    fn hides(&self, n: usize, area: Area) -> bool {
        let node = &self.nodes[n];
        let s = node.style.as_deref().unwrap();
        let at = whole(node.at);
        if at.cut(area).cut(node.clip) != area || !s.letters.seen || s.opacity < 1. || s.bright != 1. || s.mask.is_some() || !s.clip.is_empty() || s.skew != 0. {
            return false;
        }
        let full = |stops: &[(Color, Option<Len>)]| stops.iter().all(|s| s.0.0[3] == 255);
        let covers = s.back.iter().any(|b| match &b.picture { Picture::Plain(c) => c.0[3] == 255, Picture::Linear(_, stops, _) | Picture::Radial(_, _, stops) => !b.once && full(stops) });
        let r = (0..4).map(|i| s.round[i].of(node.at.w)).fold(0., f32::max).ceil() as i32;
        let whole_of = r == 0 || Area { l: at.l + r, r: at.r - r, ..at }.cut(area) == area || Area { t: at.t + r, b: at.b - r, ..at }.cut(area) == area;
        covers && whole_of || node.slate.is_some() || (whole_of || !s.hides) && node.boxes.iter().any(|&k| self.hides(k, area))
    }

    fn box_of(&self, n: usize, s: &Style, shape: &Round, area: Area, to: &mut Canvas) {
        let at = shape.at;
        if s.skew != 0. {
            // The styles only slant plain bars.
            let half = (at.b - at.t) as f32 / 2. * s.skew;
            let (l, t, r, b) = (at.l as f32, at.t as f32, at.r as f32, at.b as f32);
            if let Some(p) = lines(&[(l - half, t), (r - half, t), (r + half, b), (l + half, b)]) {
                for b in s.back.iter().rev() {
                    let c = match &b.picture { Picture::Plain(c) => *c, Picture::Linear(_, stops, _) | Picture::Radial(_, _, stops) => stops[0].0 };
                    to.path(&p, 0., 0., area, FillRule::Winding, ready(c, 1.));
                }
            }
            let (w, mid) = (s.line, (t + b) / 2.);
            for (i, (l, t, r, b)) in [(l, t, r, t + w[0]), (r - w[1], t, r, b), (l, b - w[2], r, b), (l, t, l + w[3], b)].into_iter().enumerate() {
                let lean = |x: f32, y: f32| (x + (y - mid) * s.skew, y);
                if let Some(p) = lines(&[lean(l, t), lean(r, t), lean(r, b), lean(l, b)]).filter(|_| w[i] > 0.) {
                    to.path(&p, 0., 0., area, FillRule::Winding, ready(s.edge[i], 1.));
                }
            }
            return;
        }
        s.shadow.iter().rev().filter(|s| !s.inside).for_each(|s| shadow(s, shape, area, to));
        if at.cut(area).empty() {
            return;
        }
        let w = s.line.map(|w| w as i32);
        let inner = Area { l: at.l + w[3], t: at.t + w[0], r: at.r - w[1], b: at.b - w[2] };
        let within = Round::new(inner, std::array::from_fn(|i| (shape.r[i] - w[if i == 0 || i == 3 { 3 } else { 1 }] as f32).max(0.)));
        for b in s.back.iter().rev() {
            background(b, inner, if b.inner { &within } else { shape }, area, to);
        }
        if s.shadow.iter().any(|s| s.inside) {
            let r = shape.r.map(|r| (r - w[0] as f32).max(0.));
            s.shadow.iter().rev().filter(|s| s.inside).for_each(|s| shadow(s, &Round::new(inner, r), area, to));
        }
        if w == [0; 4] {
            return;
        }
        let c = s.edge.map(|c| ready(c, 1.));
        if (inner.r <= inner.l || inner.b <= inner.t) && c.iter().any(|x| *x != c[0]) {
            // Nothing but edges, which makes a triangle.
            let (o, i) = ([(at.l, at.t), (at.r, at.t), (at.r, at.b), (at.l, at.b)], [(inner.l, inner.t), (inner.r, inner.t), (inner.r, inner.b), (inner.l, inner.b)]);
            for side in 0..4 {
                let next = (side + 1) % 4;
                if let Some(p) = lines(&[o[side], o[next], i[next], i[side]].map(|(x, y)| (x as f32, y as f32))).filter(|_| w[side] > 0 && c[side] >> 24 > 0) {
                    to.path(&p, 0., 0., area, FillRule::Winding, c[side]);
                }
            }
            return;
        }
        if s.dashed {
            return dashes(at, w, c, area, to);
        }
        if shape.square() {
            return frame(at, w, c, area, to);
        }
        let hole = Round::new(inner, std::array::from_fn(|i| (shape.r[i] - if i == 0 || i == 3 { w[3] } else { w[1] }.max(w[if i < 2 { 0 } else { 2 }]) as f32).max(0.)));
        let _ = n;
        to.pour(area, shape, |x, y| {
            let side = if y < inner.t && w[0] > 0 { 0 } else if y >= inner.b && w[2] > 0 { 2 } else if x < at.l + (at.r - at.l) / 2 { 3 } else { 1 };
            let c = if w[side] > 0 { c[side] } else { 0 };
            if c == 0 { 0 } else { times(c, 255 - hole.cover(x, y)) }
        });
    }

    fn text(&mut self, n: usize, run: &Run, area: Area, to: &mut Canvas) {
        let node = &self.nodes[n];
        let l = node.style.as_deref().unwrap();
        let edge = |p: taffy::LengthPercentage| super::flow::padding(p, node.at.w);
        let (x, y) = (node.at.x + l.line[3] + edge(l.layout.padding.left), node.at.y + l.line[0] + edge(l.layout.padding.top));
        let looks: Vec<(u32, std::rc::Rc<[Shadow]>, bool, f32)> = run
            .pieces
            .iter()
            .map(|&p| {
                let whose = if self.nodes[p].tag == TEXT { self.nodes[p].up.unwrap() } else { p };
                let s = self.nodes[whose].style.as_deref().unwrap();
                (if s.letters.seen { ready(s.letters.color, 1.) } else { 0 }, s.letters.shadow.clone(), s.struck, s.zoom)
            })
            .collect();
        // Text in a slanted box leans with it.
        let (mut slant, mut middle, mut up) = (0., 0., Some(n));
        while let Some(p) = up.filter(|_| slant == 0.) {
            let node = &self.nodes[p];
            (slant, middle) = (node.style.as_deref().unwrap().skew, node.at.y + node.at.h / 2.);
            up = node.up;
        }
        for line in &run.lines {
            if slant != 0. {
                let mut pen = x + line.x;
                for g in &run.glyphs[line.from..line.to] {
                    let lean = Transform::from_row(1., 0., slant, 1., pen + (y + line.base - middle) * slant, (y + line.base).round());
                    if let Some(p) = self.fonts.outline(g).and_then(|p| p.transform(lean)) {
                        to.path(&p, 0., 0., area, FillRule::Winding, looks[g.piece as usize].0);
                    }
                    pen += g.wide;
                }
                continue;
            }
            self.line_of(run, line, x, y, &looks, area, to);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn line_of(&mut self, run: &Run, line: &Line, x: f32, y: f32, looks: &[(u32, std::rc::Rc<[Shadow]>, bool, f32)], area: Area, to: &mut Canvas) {
        let base = (y + line.base).round() as i32;
        let mut pen = x + line.x;
        let mut spots = vec![];
        let cut = run.cut.filter(|_| line.cut);
        for g in run.glyphs[line.from..line.to].iter().chain(&cut) {
            if g.c != ' ' {
                let at = (pen * 4.).round() / 4.;
                if let Some(s) = self.fonts.stamp(g, ((at - at.floor()) * 4.) as u8) {
                    spots.push((at.floor() as i32 + s.x, base + s.y, s, g.piece as usize));
                }
            }
            if looks[g.piece as usize].2 {
                let thick = (g.size * 0.07).round().max(1.) as i32;
                let top = base - (g.size * 0.27) as i32;
                to.fill(Area { l: pen.floor() as i32, t: top, r: (pen + g.wide).ceil() as i32, b: top + thick }.cut(area), looks[g.piece as usize].0);
            }
            pen += g.wide;
        }
        if looks.iter().any(|l| !l.1.is_empty()) && !spots.is_empty() {
            let all = spots.iter().fold(Area::default(), |a, s| a.with(Area { l: s.0, t: s.1, r: s.0 + s.2.w, b: s.1 + s.2.h }));
            for sh in looks[spots[0].3].1.iter().rev() {
                let far = sh.blur.ceil() as i32 + 1;
                let a = Area { l: all.l - far, t: all.t - far, r: all.r + far, b: all.b + far };
                let (w, h) = ((a.r - a.l) as usize, (a.b - a.t) as usize);
                let mut m = vec![0u8; w * h];
                for (x, y, s, _) in &spots {
                    for row in 0..s.h {
                        let from = ((y - a.t + row) as usize) * w + (x - a.l) as usize;
                        let line = &s.cover[(row * s.w) as usize..((row + 1) * s.w) as usize];
                        m[from..from + s.w as usize].iter_mut().zip(line).for_each(|(m, c)| *m = (*m).max(*c));
                    }
                }
                soften(&mut m, w, h, sh.blur);
                let (dx, dy) = (sh.x.round() as i32, sh.y.round() as i32);
                let moved = Area { l: a.l + dx, t: a.t + dy, r: a.r + dx, b: a.b + dy };
                let seen = moved.cut(area).cut(to.at);
                if !seen.empty() {
                    to.cover(&m, w as i32, (moved.l, moved.t), seen, ready(sh.color, 1.));
                }
            }
        }
        for (x, y, s, p) in &spots {
            let a = Area { l: *x, t: *y, r: x + s.w, b: y + s.h }.cut(area).cut(to.at);
            if !a.empty() {
                to.cover(&s.cover, s.w, (*x, *y), a, looks[*p].0);
            }
        }
    }

    fn sketch(&mut self, n: usize, area: Area, to: &mut Canvas) {
        let at = self.nodes[n].at;
        let (iw, ih) = self.nodes[n].inner;
        let (dx, dy) = (at.x + (at.w - iw) / 2., at.y + (at.h - ih) / 2.);
        let clip = area.cut(whole(at));
        for p in self.nodes[n].drawing.iter().flat_map(|d| &d.parts) {
            if p.reach(dx, dy).cut(clip).empty() {
                continue;
            }
            if let Some(c) = p.fill {
                to.path(&p.path, dx, dy, clip, if p.even_odd { FillRule::EvenOdd } else { FillRule::Winding }, ready(c, 1.));
            }
            if let Some((c, s)) = &p.stroke
                && let Some(line) = s.dash.as_ref().and_then(|d| p.path.dash(d, 1.)).as_ref().unwrap_or(&p.path).stroke(s, 1.)
            {
                to.path(&line, dx, dy, clip, FillRule::Winding, ready(*c, 1.));
            }
        }
    }

    /// Reads the lines of a drawing again if something in it changed, and collects the spots where it looks different now.
    pub(super) fn redrawn(&mut self, n: usize, spots: &mut Vec<Area>) {
        let at = self.nodes[n].at;
        let (iw, ih) = self.nodes[n].inner;
        if self.nodes[n].drawing.as_ref().is_none_or(|d| d.old || d.size != (iw, ih)) {
            let mut d = Drawing { size: (iw, ih), old: false, parts: vec![] };
            let [bx, by, bw, bh] = self.view_box(n).unwrap_or([0., 0., iw, ih]);
            let scale = (iw / bw).min(ih / bh);
            let t = Transform::from_row(scale, 0., 0., scale, (iw - bw * scale) / 2. - bx * scale, (ih - bh * scale) / 2. - by * scale);
            for k in self.elements(n) {
                self.trace(k, t, 1., &mut d);
            }
            let old = self.nodes[n].drawing.take().unwrap_or_default();
            let (dx, dy) = (at.x + (at.w - iw) / 2., at.y + (at.h - ih) / 2.);
            let clip = self.nodes[n].ink;
            for i in 0..old.parts.len().max(d.parts.len()) {
                let (a, b) = (old.parts.get(i), d.parts.get(i));
                if a != b {
                    spots.extend(a.into_iter().chain(b).map(|p| p.reach(dx, dy).cut(clip)));
                }
            }
            self.nodes[n].drawing = Some(Box::new(d));
        }
    }

    /// Collects the lines of a drawing.
    fn trace(&self, n: usize, t: Transform, opacity: f32, d: &mut Drawing) {
        let Some(s) = self.nodes[n].style.as_deref().filter(|s| s.show != super::Show::None) else { return };
        let t = self.attr(n, "transform").map_or(t, |a| t.pre_concat(moves(a)));
        let opacity = opacity * s.opacity;
        let num = |k: &str| self.attr(n, k).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.);
        let path = match self.nodes[n].tag {
            "g" => {
                self.elements(n).into_iter().for_each(|k| self.trace(k, t, opacity, d));
                return;
            }
            "path" => self.attr(n, "d").and_then(outline),
            "circle" => PathBuilder::from_circle(num("cx"), num("cy"), num("r")),
            "rect" => Rect::from_xywh(num("x"), num("y"), num("width"), num("height")).map(PathBuilder::from_rect),
            "line" => lines(&[(num("x1"), num("y1")), (num("x2"), num("y2"))]),
            "text" => return self.words(n, s, t, opacity, d),
            _ => None,
        };
        let l = &s.letters;
        let faint = |c: Color, o: f32| Color([c.0[0], c.0[1], c.0[2], (c.0[3] as f32 * o * opacity).round() as u8]);
        let Some(path) = path.and_then(|p| p.transform(t)).filter(|_| l.seen) else { return };
        let scale = (t.sx * t.sy - t.kx * t.ky).abs().sqrt();
        let wide = l.stroke_width * if s.fixed_stroke { s.zoom } else { scale };
        d.parts.push(Piece {
            path,
            fill: l.fill.map(|c| faint(c, l.fill_opacity)),
            even_odd: l.even_odd,
            stroke: l.stroke.filter(|_| wide > 0.).map(|c| {
                let dash = l.dash.and_then(|(a, b)| StrokeDash::new(vec![a * scale, b * scale], 0.));
                (faint(c, l.stroke_opacity), Stroke { width: wide, line_join: if l.round { LineJoin::Round } else { LineJoin::Miter }, line_cap: if l.round_ends { LineCap::Round } else { LineCap::Butt }, dash, ..Default::default() })
            }),
        });
    }

    fn words(&self, n: usize, s: &Style, t: Transform, opacity: f32, d: &mut Drawing) {
        let l = &s.letters;
        let at = |k: &str| self.attr(n, k).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.);
        let mut out = vec![];
        for k in &self.nodes[n].kids {
            self.fonts.lay(&self.nodes[*k].text, l, 1., 0, &mut out);
        }
        let long: f32 = out.iter().map(|g| g.wide).sum();
        let mut x = at("x") - if l.middle { long / 2. } else { 0. };
        let Some(c) = l.fill.filter(|_| l.seen) else { return };
        let mut all = PathBuilder::new();
        for g in &out {
            if let Some(p) = self.fonts.outline(g).and_then(|p| p.transform(t.pre_translate(x, at("y")))) {
                all.push_path(&p);
            }
            x += g.wide;
        }
        if let Some(path) = all.finish() {
            let c = Color([c.0[0], c.0[1], c.0[2], (c.0[3] as f32 * opacity * l.fill_opacity).round() as u8]);
            d.parts.push(Piece { path, fill: Some(c), even_odd: false, stroke: None });
        }
    }
}

fn frame(at: Area, w: [i32; 4], c: [u32; 4], area: Area, to: &mut Canvas) {
    let (top, low) = (at.t + w[0], at.b - w[2]);
    // Where two edges of different colors meet, the seam runs across the corner.
    let sides = [w[0] > 0 && w[3] > 0 && c[0] != c[3], w[0] > 0 && w[1] > 0 && c[0] != c[1], w[2] > 0 && w[1] > 0 && c[2] != c[1], w[2] > 0 && w[3] > 0 && c[2] != c[3]];
    let _ = sides;
    to.fill(Area { b: top, ..at }.cut(area), c[0]);
    to.fill(Area { t: low, ..at }.cut(area), c[2]);
    to.fill(Area { t: top, b: low, r: at.l + w[3], ..at }.cut(area), c[3]);
    to.fill(Area { t: top, b: low, l: at.r - w[1], ..at }.cut(area), c[1]);
}

fn dashes(at: Area, w: [i32; 4], c: [u32; 4], area: Area, to: &mut Canvas) {
    let along = |from: i32, to: i32, w: i32| {
        let dash = (w * 2).max(3);
        (from..to).step_by(dash as usize * 2).map(move |a| (a, (a + dash).min(to))).collect::<Vec<_>>()
    };
    for (l, r) in along(at.l, at.r, w[0].max(w[2])) {
        to.fill(Area { l, r, t: at.t, b: at.t + w[0] }.cut(area), c[0]);
        to.fill(Area { l, r, t: at.b - w[2], b: at.b }.cut(area), c[2]);
    }
    for (t, b) in along(at.t, at.b, w[1].max(w[3])) {
        to.fill(Area { t, b, l: at.l, r: at.l + w[3] }.cut(area), c[3]);
        to.fill(Area { t, b, l: at.r - w[1], r: at.r }.cut(area), c[1]);
    }
}

fn polygon(s: &Style, at: Place) -> Option<Vec<(f32, f32)>> {
    (!s.clip.is_empty()).then(|| s.clip.iter().map(|(x, y)| (at.x + x.of(at.w), at.y + y.of(at.h))).collect())
}

/// Whether an area lies fully in a shape without inward corners.
fn holds(p: &[(f32, f32)], a: Area) -> bool {
    let corners = [(a.l, a.t), (a.r, a.t), (a.r, a.b), (a.l, a.b)];
    corners.iter().all(|&(x, y)| {
        let (x, y) = (x as f32, y as f32);
        let mut sides = (0..p.len()).map(|i| {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0)
        });
        sides.all(|s| s >= -0.01)
    })
}

fn lines(p: &[(f32, f32)]) -> Option<Path> {
    let mut b = PathBuilder::new();
    b.move_to(p[0].0, p[0].1);
    p[1..].iter().for_each(|p| b.line_to(p.0, p.1));
    if p.len() > 2 {
        b.close();
    }
    b.finish()
}

fn moves(s: &str) -> Transform {
    let mut t = Transform::identity();
    for part in s.split(')') {
        let Some((name, n)) = part.split_once('(') else { continue };
        let n: Vec<f32> = n.split([' ', ',']).filter_map(|n| n.parse().ok()).collect();
        let get = |i: usize| n.get(i).copied();
        t = t.pre_concat(match name.trim() {
            "translate" => Transform::from_translate(n[0], get(1).unwrap_or(0.)),
            "scale" => Transform::from_scale(n[0], get(1).unwrap_or(n[0])),
            "rotate" => Transform::from_rotate_at(n[0], get(1).unwrap_or(0.), get(2).unwrap_or(0.)),
            _ => Transform::identity(),
        });
    }
    t
}

/// Reads the d of a path.
pub(super) fn outline(d: &str) -> Option<Path> {
    let b = d.as_bytes();
    let mut p = PathBuilder::new();
    let (mut i, mut op) = (0, b'M');
    let (mut x, mut y, mut sx, mut sy) = (0f32, 0f32, 0f32, 0f32);
    let mut last = (0f32, 0f32); // the control point before, for S and T
    let mut open = false;
    let skip = |i: &mut usize| {
        while *i < b.len() && matches!(b[*i], b' ' | b',' | b'\n') {
            *i += 1;
        }
    };
    let number = |i: &mut usize| {
        skip(i);
        let from = *i;
        let mut dot = false;
        while *i < b.len() {
            match b[*i] {
                b'-' | b'+' if *i == from => {}
                b'0'..=b'9' => {}
                b'.' if !dot => dot = true,
                _ => break,
            }
            *i += 1;
        }
        d[from..*i].parse::<f32>().ok()
    };
    let flag = |i: &mut usize| {
        skip(i);
        *i += 1;
        b.get(*i - 1) == Some(&b'1')
    };
    loop {
        skip(&mut i);
        if i >= b.len() {
            break;
        }
        if b[i].is_ascii_alphabetic() {
            op = b[i];
            i += 1;
        }
        let near = op.is_ascii_lowercase();
        let (ox, oy) = if near { (x, y) } else { (0., 0.) };
        if !matches!(op, b'z' | b'Z' | b'M' | b'm') && !open {
            p.move_to(x, y);
            open = true;
        }
        match op.to_ascii_uppercase() {
            b'M' => {
                (x, y) = (number(&mut i)? + ox, number(&mut i)? + oy);
                (sx, sy) = (x, y);
                p.move_to(x, y);
                open = true;
                op = if near { b'l' } else { b'L' };
            }
            b'L' => {
                (x, y) = (number(&mut i)? + ox, number(&mut i)? + oy);
                p.line_to(x, y);
            }
            b'H' => {
                x = number(&mut i)? + ox;
                p.line_to(x, y);
            }
            b'V' => {
                y = number(&mut i)? + oy;
                p.line_to(x, y);
            }
            c @ (b'C' | b'S') => {
                let first = if c == b'C' { (number(&mut i)? + ox, number(&mut i)? + oy) } else { (2. * x - last.0, 2. * y - last.1) };
                let second = (number(&mut i)? + ox, number(&mut i)? + oy);
                (x, y) = (number(&mut i)? + ox, number(&mut i)? + oy);
                p.cubic_to(first.0, first.1, second.0, second.1, x, y);
                last = second;
                continue;
            }
            b'Q' => {
                let c = (number(&mut i)? + ox, number(&mut i)? + oy);
                (x, y) = (number(&mut i)? + ox, number(&mut i)? + oy);
                p.quad_to(c.0, c.1, x, y);
                last = c;
                continue;
            }
            b'A' => {
                let (rx, ry, turn) = (number(&mut i)?, number(&mut i)?, number(&mut i)?);
                let (large, sweep) = (flag(&mut i), flag(&mut i));
                let to = (number(&mut i)? + ox, number(&mut i)? + oy);
                arc(&mut p, (x, y), (rx, ry), turn, large, sweep, to);
                (x, y) = to;
            }
            b'Z' => {
                p.close();
                (x, y) = (sx, sy);
                open = false;
            }
            _ => return None,
        }
        last = (x, y);
    }
    p.finish()
}

/// A part of an ellipse, as a few curves.
fn arc(p: &mut PathBuilder, from: (f32, f32), (mut rx, mut ry): (f32, f32), turn: f32, large: bool, sweep: bool, to: (f32, f32)) {
    if rx == 0. || ry == 0. || from == to {
        return p.line_to(to.0, to.1);
    }
    let (s, c) = turn.to_radians().sin_cos();
    let (dx, dy) = ((from.0 - to.0) / 2., (from.1 - to.1) / 2.);
    let (x, y) = (c * dx + s * dy, c * dy - s * dx);
    let grow = (x / rx).powi(2) + (y / ry).powi(2);
    if grow > 1. {
        (rx, ry) = (rx * grow.sqrt(), ry * grow.sqrt());
    }
    let (a, b) = ((rx * y).powi(2) + (ry * x).powi(2), (rx * ry).powi(2));
    let f = ((b - a) / a).max(0.).sqrt() * if large == sweep { -1. } else { 1. };
    let (mx, my) = (f * rx * y / ry, -f * ry * x / rx);
    let mid = (c * mx - s * my + (from.0 + to.0) / 2., s * mx + c * my + (from.1 + to.1) / 2.);
    let start = ((y - my) / ry).atan2((x - mx) / rx);
    let mut sweep_by = ((-y - my) / ry).atan2((-x - mx) / rx) - start;
    if sweep && sweep_by < 0. {
        sweep_by += std::f32::consts::TAU;
    } else if !sweep && sweep_by > 0. {
        sweep_by -= std::f32::consts::TAU;
    }
    let n = (sweep_by.abs() / 1.6).ceil().max(1.);
    let step = sweep_by / n;
    let k = 4. / 3. * (step / 4.).tan();
    let put = |ex: f32, ey: f32| (mid.0 + c * rx * ex - s * ry * ey, mid.1 + s * rx * ex + c * ry * ey);
    for i in 0..n as i32 {
        let (s1, c1) = (start + step * i as f32).sin_cos();
        let (s2, c2) = (start + step * (i + 1) as f32).sin_cos();
        let (a, b, e) = (put(c1 - k * s1, s1 + k * c1), put(c2 + k * s2, s2 - k * c2), put(c2, s2));
        p.cubic_to(a.0, a.1, b.0, b.1, e.0, e.1);
    }
}
