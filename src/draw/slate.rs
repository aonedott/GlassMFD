//! A picture that a page draws itself, such as the star map, by plain sums like everything else here. Lengths are in the pages' pixels.
use super::paint::{over, soften, times};
use super::{Area, Canvas, Doc};
use std::rc::Rc;
use tiny_skia::{FillRule, LineCap, LineJoin, Mask, Stroke};
pub use tiny_skia::{Path, PathBuilder, Transform};

pub type Spot = (f32, f32);

/// The lines that a path's `d` stands for.
pub fn lines_of(d: &str) -> Option<Path> {
    super::paint::outline(d)
}

/// A color with how solid it is, ready to be put on something.
pub fn ink(hex: u32, solid: f32) -> u32 {
    times(hex | 0xff000000, (solid.clamp(0., 1.) * 255.).round() as u32)
}

#[derive(Default)]
pub struct Slate {
    pub px: Vec<u32>,
    pub w: i32, // in screen pixels
    pub h: i32,
    pub scale: f32,
}

/// A small picture that is made once and put down often, and where it lies from its middle or its start.
pub struct Cut {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
}

/// What a cut is made of: a shape, filled or drawn along its edge, with a glow round it or not.
pub struct Part<'a> {
    pub path: &'a Path,
    pub at: Transform,
    pub wide: Option<f32>, // of the line, before `at`
    pub color: u32,
    pub glow: Option<(u32, f32)>, // its color, and how far it reaches in screen pixels
}

impl Cut {
    pub fn new(parts: &[Part]) -> Option<Cut> {
        let shapes: Vec<(Path, u32, Option<(u32, f32)>)> = parts.iter().filter_map(|p| Some((match p.wide {
            Some(w) => p.path.stroke(&Stroke { width: w, line_join: LineJoin::Round, line_cap: LineCap::Round, ..Default::default() }, 2.)?,
            None => p.path.clone(),
        }.transform(p.at)?, p.color, p.glow))).collect();
        let (mut l, mut t, mut r, mut b) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
        for (p, _, glow) in &shapes {
            let (a, far) = (p.bounds(), glow.map_or(0., |g| g.1) + 1.);
            (l, t) = (l.min((a.left() - far).floor() as i32), t.min((a.top() - far).floor() as i32));
            (r, b) = (r.max((a.right() + far).ceil() as i32), b.max((a.bottom() + far).ceil() as i32));
        }
        let (w, h) = (r.checked_sub(l)?, b.checked_sub(t)?);
        if w <= 0 || h <= 0 || w > 4000 || h > 4000 {
            return None;
        }
        let mut px = vec![0u32; (w * h) as usize];
        for (p, color, glow) in &shapes {
            let mut m = Mask::new(w as u32, h as u32)?;
            m.fill_path(p, FillRule::Winding, true, Transform::from_translate(-l as f32, -t as f32));
            if let Some((c, far)) = glow {
                let mut soft = m.data().to_vec();
                soften(&mut soft, w as usize, h as usize, *far);
                px.iter_mut().zip(soft).filter(|k| k.1 > 0).for_each(|(p, k)| *p = over(*p, times(*c, k as u32)));
            }
            px.iter_mut().zip(m.data()).filter(|k| *k.1 > 0).for_each(|(p, &k)| *p = over(*p, times(*color, k as u32)));
        }
        Some(Cut { x: l, y: t, w, h, px })
    }
}

impl Slate {
    fn at(&self) -> Area {
        Area { l: 0, t: 0, r: self.w, b: self.h }
    }

    pub fn path(&mut self, p: &Path, c: u32) {
        let at = self.at();
        if let Some(p) = p.clone().transform(Transform::from_scale(self.scale, self.scale)) {
            Canvas { px: &mut self.px, at }.path(&p, 0., 0., at, FillRule::Winding, c);
        }
    }
    pub fn stroke(&mut self, p: &Path, wide: f32, c: u32) {
        if let Some(p) = p.stroke(&Stroke { width: wide, line_join: LineJoin::Round, ..Default::default() }, self.scale) {
            self.path(&p, c);
        }
    }
    pub fn disc(&mut self, x: f32, y: f32, r: f32, c: u32) {
        if let Some(p) = PathBuilder::from_circle(x, y, r) {
            self.path(&p, c);
        }
    }
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: u32) {
        let (s, at) = (self.scale, self.at());
        let edge = |v: f32| (v * s).round() as i32;
        Canvas { px: &mut self.px, at }.fill(Area { l: edge(x), t: edge(y), r: edge(x + w), b: edge(y + h) }, c);
    }

    /// A thin line, by how far each pixel is from it. Its ends are cut straight, so that pieces of a curve join without dots.
    pub fn line(&mut self, a: Spot, b: Spot, wide: f32, c: u32) {
        let s = self.scale;
        let Some((a, b)) = within((a.0 * s, a.1 * s), (b.0 * s, b.1 * s), wide * s + 2., (self.w as f32, self.h as f32)) else { return };
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let long = dx.hypot(dy);
        if long < 1e-3 {
            return;
        }
        let (ux, uy, half) = (dx / long, dy / long, wide * s / 2. + 0.5);
        let steep = dy.abs() > dx.abs();
        // Along the longer way, a few pixels across at each step.
        let (from, to, u, v) = if steep { (a.1.min(b.1), a.1.max(b.1), uy, ux) } else { (a.0.min(b.0), a.0.max(b.0), ux, uy) };
        let (most, other) = if steep { (self.h, self.w) } else { (self.w, self.h) };
        let reach = half / u.abs() + 1.;
        for m in ((from - 1.).floor() as i32).max(0)..((to + 1.).ceil() as i32).min(most) {
            let along = m as f32 + 0.5;
            let mid = if steep { a.0 + (along - a.1) * v / u } else { a.1 + (along - a.0) * v / u };
            for n in ((mid - reach).floor() as i32).max(0)..((mid + reach).ceil() as i32).min(other) {
                let (x, y) = if steep { (n as f32 + 0.5, along) } else { (along, n as f32 + 0.5) };
                let (px, py) = (x - a.0, y - a.1);
                let (t, d) = (px * ux + py * uy, (px * uy - py * ux).abs());
                let k = (half - d).clamp(0., 1.) * (t + 0.5).clamp(0., 1.) * (long - t + 0.5).clamp(0., 1.);
                if k > 0.004 {
                    let i = if steep { m * self.w + n } else { n * self.w + m } as usize;
                    self.px[i] = over(self.px[i], times(c, (k * 255.) as u32));
                }
            }
        }
    }
    /// A line in pieces: how long each is, and the room after it.
    pub fn dashes(&mut self, a: Spot, b: Spot, wide: f32, c: u32, (on, off): (f32, f32)) {
        let long = (b.0 - a.0).hypot(b.1 - a.1);
        let far = 3. * (self.w + self.h) as f32 / self.scale;
        let to = |t: f32| (a.0 + (b.0 - a.0) * t / long, a.1 + (b.1 - a.1) * t / long);
        let mut t = 0.;
        while t < long.min(far) {
            self.line(to(t), to((t + on).min(long)), wide, c);
            t += on + off;
        }
    }
    pub fn ring(&mut self, x: f32, y: f32, r: f32, wide: f32, c: u32, dash: Option<(f32, f32)>) {
        let Some((on, off)) = dash else {
            if let Some(p) = PathBuilder::from_circle(x, y, r) {
                self.stroke(&p, wide, c);
            }
            return;
        };
        let n = (std::f32::consts::TAU * r / (on + off)).round().max(3.);
        for i in 0..n as i32 {
            let (a, b) = (i as f32 / n * std::f32::consts::TAU, (i as f32 + on / (on + off)) / n * std::f32::consts::TAU);
            self.line((x + r * a.cos(), y + r * a.sin()), (x + r * b.cos(), y + r * b.sin()), wide, c);
        }
    }

    pub fn put(&mut self, c: &Cut, x: f32, y: f32) {
        self.lay(&c.px, ((x * self.scale).round() as i32 + c.x, (y * self.scale).round() as i32 + c.y, c.w, c.h));
    }
    fn lay(&mut self, px: &[u32], (x, y, w, h): (i32, i32, i32, i32)) {
        let (l, r) = (x.max(0), (x + w).min(self.w));
        if l >= r {
            return;
        }
        for row in y.max(0)..(y + h).min(self.h) {
            let from = ((row - y) * w + l - x) as usize;
            let to = (row * self.w + l) as usize;
            let n = (r - l) as usize;
            self.px[to..to + n].iter_mut().zip(&px[from..from + n]).for_each(|(p, &c)| *p = over(*p, c));
        }
    }

    /// Puts a picture down at another size: `each` is how many screen pixels one of its pixels stands for.
    pub fn stretch(&mut self, px: &[u32], w: i32, h: i32, (x, y): (i32, i32), each: f32) {
        if each == 1. {
            return self.lay(px, (x, y, w, h));
        }
        // Where between two pixels each one here lies: the first, the second, and how much of the second.
        let between = |i: i32, n: i32| {
            let v = (i as f32 + 0.5) / each - 0.5;
            let a = (v.floor() as i32).clamp(0, n - 1);
            (a as usize, (a + (v >= 0.) as i32).min(n - 1) as usize, ((v - v.floor()) * 255.) as u32)
        };
        let mix = |a: u32, b: u32, part: u32| if a == b { a } else { times(a, 255 - part) + times(b, part) };
        let (l, r) = (x.max(0), ((x as f32 + w as f32 * each) as i32).min(self.w));
        if l >= r {
            return;
        }
        let across: Vec<_> = (l..r).map(|c| between(c - x, w)).collect();
        // Each row is made as wide as it gets once, and used for all the rows it is near.
        let widen = |v: usize, to: &mut Vec<u32>| {
            let row = &px[v * w as usize..][..w as usize];
            to.clear();
            to.extend(across.iter().map(|&(a, b, part)| mix(row[a], row[b], part)));
        };
        let (mut top, mut low, mut has) = (vec![], vec![], (usize::MAX, usize::MAX));
        for row in y.max(0)..((y as f32 + h as f32 * each) as i32).min(self.h) {
            let (a, b, part) = between(row - y, h);
            if has.1 == a {
                std::mem::swap(&mut top, &mut low);
                has = (a, usize::MAX);
            }
            if has.0 != a {
                widen(a, &mut top);
            }
            if has.1 != b {
                widen(b, &mut low);
            }
            has = (a, b);
            let to = &mut self.px[(row * self.w + l) as usize..][..top.len()];
            to.iter_mut().zip(top.iter().zip(&low)).for_each(|(p, (&t, &l))| if t | l != 0 { *p = over(*p, mix(t, l, part)) });
        }
    }

    /// Light around a point: how much of it at each distance, from 0 to 1. It is added to what is there, or covers it.
    pub fn light(&mut self, x: f32, y: f32, r: f32, adds: bool, color: impl Fn(f32) -> u32) {
        let (cx, cy, r) = (x * self.scale, y * self.scale, r * self.scale);
        let all: Vec<u32> = (0..=255).map(|i| color(i as f32 / 255.)).collect();
        for row in ((cy - r).floor() as i32).max(0)..((cy + r).ceil() as i32).min(self.h) {
            for col in ((cx - r).floor() as i32).max(0)..((cx + r).ceil() as i32).min(self.w) {
                let d = (col as f32 + 0.5 - cx).hypot(row as f32 + 0.5 - cy);
                let k = (r - d + 0.5).clamp(0., 1.);
                if k > 0. {
                    let c = times(all[(d / r * 255.).min(255.) as usize], (k * 255.) as u32);
                    let p = &mut self.px[(row * self.w + col) as usize];
                    *p = if adds { add(*p, c) } else { over(*p, c) };
                }
            }
        }
    }
}

fn add(a: u32, b: u32) -> u32 {
    let b = b.to_le_bytes();
    let mut a = a.to_le_bytes();
    a.iter_mut().zip(b).for_each(|(a, b)| *a = a.saturating_add(b));
    u32::from_le_bytes(a)
}

/// The part of a line that is in sight, or a little outside.
fn within(a: Spot, b: Spot, more: f32, (w, h): (f32, f32)) -> Option<(Spot, Spot)> {
    let (mut from, mut to) = (0f32, 1f32);
    for (p, d, most) in [(a.0, b.0 - a.0, w), (a.1, b.1 - a.1, h)] {
        let (low, high) = (-more - p, most + more - p);
        if d.abs() < 1e-6 {
            if low > 0. || high < 0. {
                return None;
            }
            continue;
        }
        let (s, e) = if d > 0. { (low / d, high / d) } else { (high / d, low / d) };
        (from, to) = (from.max(s), to.min(e));
    }
    let at = |t: f32| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
    (from < to).then(|| (if from > 0. { at(from) } else { a }, if to < 1. { at(to) } else { b }))
}

impl Doc {
    /// The picture that an element shows, taken out to draw on it: as large as the element, with what was on it.
    pub fn slate(&mut self, n: usize) -> Slate {
        let p = self.nodes[n].at;
        let (w, h) = (p.w.round() as i32, p.h.round() as i32);
        let mut s = self.nodes[n].slate.take().map_or_else(Slate::default, |s| *s);
        if (s.w, s.h) != (w, h) {
            s = Slate { px: vec![0; (w * h).max(0) as usize], w, h, scale: 1. };
        }
        s.scale = self.scale;
        s
    }
    pub fn show(&mut self, n: usize, s: Slate) {
        self.nodes[n].slate = Some(Box::new(s));
        self.nodes[n].turn += 1;
        self.moved = true;
    }
    pub(super) fn slated(&self, n: usize, area: Area, to: &mut Canvas) {
        let node = &self.nodes[n];
        let Some(s) = &node.slate else { return };
        let (x, y) = (node.at.x.round() as i32, node.at.y.round() as i32);
        let a = area.cut(Area { l: x, t: y, r: x + s.w, b: y + s.h }).cut(to.at);
        if a.empty() {
            return;
        }
        for row in a.t..a.b {
            let from = ((row - y) * s.w + a.l - x) as usize;
            to.row(row, a.l, a.r).copy_from_slice(&s.px[from..from + (a.r - a.l) as usize]);
        }
    }

    /// The lines of a word written from (0, 0), and how long it is.
    pub fn word(&self, family: &str, weight: u16, (size, gap): (f32, f32), text: &str) -> (Option<Path>, f32) {
        let (font, mut b, mut x) = (self.fonts.find(family, weight), PathBuilder::new(), 0.);
        for g in self.fonts.plain(text, font, size) {
            if let Some(p) = self.fonts.outline(&g).and_then(|p| p.transform(Transform::from_translate(x, 0.))) {
                b.push_path(&p);
            }
            x += g.wide + gap;
        }
        (b.finish(), x)
    }
    /// The fonts that an element asks for, and the room it wants between letters.
    pub fn family(&self, n: usize) -> (Rc<str>, f32) {
        self.nodes[n].style.as_ref().map_or_else(|| ("".into(), 0.), |s| (s.letters.family.clone(), s.letters.gap))
    }
}
