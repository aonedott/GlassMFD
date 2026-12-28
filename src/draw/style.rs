//! Works out how one element looks from the rules that apply to it.
use super::css::{Decl, Text, call, commas, split, words};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use taffy::prelude::*;
use taffy::{CalcHandle, GridAutoFlow, Overflow, Point};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Color(pub [u8; 4]); // red, green, blue and how solid it is

impl Color {
    pub const NONE: Color = Color([0; 4]);

    pub fn read(s: &str) -> Option<Color> {
        let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
        if let Some(h) = s.strip_prefix('#') {
            let d: Vec<u8> = h.bytes().map(hex).collect::<Option<_>>()?;
            return Some(Color(match d[..] {
                [r, g, b] => [r * 17, g * 17, b * 17, 255],
                [r, g, b, a] => [r * 17, g * 17, b * 17, a * 17],
                [a, b, c, d, e, f] => [a * 16 + b, c * 16 + d, e * 16 + f, 255],
                [a, b, c, d, e, f, g, h] => [a * 16 + b, c * 16 + d, e * 16 + f, g * 16 + h],
                _ => return None,
            }));
        }
        match s {
            "transparent" => Some(Color::NONE),
            "white" => Some(Color([255; 4])),
            "black" => Some(Color([0, 0, 0, 255])),
            _ => None,
        }
    }
}

/// A length: pixels plus a share of something that is known later, or the least or most of several.
#[derive(Clone, PartialEq, Debug)]
pub enum Len {
    Sum(f32, f32),
    Least(Vec<Len>),
    Most(Vec<Len>),
    Add(Box<Len>, Box<Len>),
    Times(Box<Len>, f32),
}

impl Len {
    pub const ZERO: Len = Len::Sum(0., 0.);

    pub fn of(&self, whole: f32) -> f32 {
        match self {
            Len::Sum(px, share) => px + share * whole,
            Len::Least(l) => l.iter().map(|l| l.of(whole)).fold(f32::INFINITY, f32::min),
            Len::Most(l) => l.iter().map(|l| l.of(whole)).fold(f32::NEG_INFINITY, f32::max),
            Len::Add(a, b) => a.of(whole) + b.of(whole),
            Len::Times(a, n) => a.of(whole) * n,
        }
    }
    fn fixed(&self) -> Option<f32> {
        match self {
            Len::Sum(px, share) => (*share == 0.).then_some(*px),
            Len::Least(l) | Len::Most(l) => l.iter().all(|l| l.fixed().is_some()).then(|| self.of(0.)),
            Len::Add(a, b) => Some(a.fixed()? + b.fixed()?),
            Len::Times(a, n) => Some(a.fixed()? * n),
        }
    }
    fn simple(self) -> Len {
        self.fixed().map_or(self, |px| Len::Sum(px, 0.))
    }
    fn add(self, o: Len, sign: f32) -> Len {
        match (&self, &o) {
            (Len::Sum(a, b), Len::Sum(c, d)) => Len::Sum(a + c * sign, b + d * sign),
            _ => Len::Add(self.into(), Len::Times(o.into(), sign).into()),
        }
    }
    fn times(self, n: f32) -> Len {
        if let Len::Sum(a, b) = self { Len::Sum(a * n, b * n) } else { Len::Times(self.into(), n) }
    }
}

thread_local!(static KEPT: RefCell<Vec<&'static Len>> = const { RefCell::new(vec![]) });

/// The layout sums carry a mixed length around as a number. There are few different ones, so they are kept for good.
fn keep(l: Len) -> CalcHandle {
    KEPT.with_borrow_mut(|kept| {
        let at = kept.iter().position(|k| **k == l).unwrap_or_else(|| {
            kept.push(Box::leak(Box::new(l)));
            kept.len() - 1
        });
        CalcHandle::from_bits((at as u64 + 1) << 3)
    })
}

pub fn kept(h: CalcHandle, whole: f32) -> f32 {
    KEPT.with_borrow(|k| k[(h.to_bits() >> 3) as usize - 1].of(whole))
}

trait FromLen: Sized {
    fn px(v: f32) -> Self;
    fn share(v: f32) -> Self;
    fn sum(h: CalcHandle) -> Self;
    fn from_len(l: Len) -> Self {
        match l.simple() {
            Len::Sum(px, 0.) => Self::px(px),
            Len::Sum(0., s) => Self::share(s),
            l => Self::sum(keep(l)),
        }
    }
}
macro_rules! from_len {
    ($($t:ty),*) => {$(impl FromLen for $t {
        fn px(v: f32) -> Self { Self::length(v) }
        fn share(v: f32) -> Self { Self::percent(v) }
        fn sum(h: CalcHandle) -> Self { Self::calc(h) }
    })*};
}
from_len!(LengthPercentage, LengthPercentageAuto, Dimension);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Show {
    None,
    Contents,
    Inline,
    Block,
    Flex,
    Grid,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Picture {
    Plain(Color),
    /// Degrees; stops; whether it repeats.
    Linear(f32, Vec<(Color, Option<Len>)>, bool),
    /// Center; stops.
    Radial(Len, Len, Vec<(Color, Option<Len>)>),
}

/// One layer of a background.
#[derive(Clone, PartialEq, Debug)]
pub struct Back {
    pub picture: Picture,
    pub at: (Len, Len),
    pub size: Option<(Len, Len)>,
    pub once: bool,
    pub inner: bool, // not under the border
}

#[derive(Clone, PartialEq, Debug)]
pub struct Shadow {
    pub inside: bool,
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    pub color: Color,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tall {
    Normal,
    Times(f32),
    Px(f32), // before zoom
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Side {
    Start,
    Middle,
    End,
}

/// What an element hands down to the ones inside it.
#[derive(Clone, PartialEq, Debug)]
pub struct Letters {
    pub size: f32, // before zoom, as are the lengths below
    pub family: Text,
    pub weight: u16,
    pub tall: Tall,
    pub gap: f32,
    pub upper: bool,
    pub side: Side,
    pub one_line: bool,
    pub break_words: bool,
    pub balance: bool,
    pub color: Color,
    pub shadow: Rc<[Shadow]>,
    pub seen: bool,
    pub touch: bool, // whether a finger finds it
    pub fill: Option<Color>,
    pub stroke: Option<Color>,
    pub fill_opacity: f32,
    pub stroke_opacity: f32,
    pub stroke_width: f32,
    pub round: bool,
    pub round_ends: bool,
    pub dash: Option<(f32, f32)>,
    pub even_odd: bool,
    pub middle: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Style {
    pub letters: Letters,
    pub vars: Rc<HashMap<Text, Text>>,
    pub zoom: f32, // with the zoom of everything around it
    pub show: Show,
    pub layout: taffy::Style,
    pub order: i32,
    pub z: i32,
    pub back: Vec<Back>,
    pub edge: [Color; 4], // top, right, bottom, left
    pub line: [f32; 4],
    pub dashed: bool,
    pub round: [Len; 4],
    pub shadow: Vec<Shadow>,
    pub opacity: f32,
    pub bright: f32,
    pub clip: Vec<(Len, Len)>,
    pub mask: Option<Back>,
    pub hides: bool,
    pub thin: bool, // as wide as it is told, whatever is in it
    pub flat: bool, // and as high
    pub clamp: usize, // the most lines, or 0
    pub scrolls: (bool, bool),
    pub ellipsis: bool,
    pub shift: (Len, Len),
    pub skew: f32, // how far each pixel down moves to the right
    pub container: Option<Text>, // named or ""
    pub outline: Option<(f32, f32, Color, bool)>, // width, distance, color, dashed
    pub content: Option<Text>, // what ::before or ::after says
    pub areas: Rc<Areas>,
    pub inline_box: bool,
    pub button: bool, // puts text in the middle by itself, but lays it out as lines
    pub struck: bool,
    pub fixed_stroke: bool,
}

/// Where an element stands, for lengths that depend on it.
pub struct Around<'a> {
    pub parent: Option<&'a Style>,
    pub screen: (f32, f32),
    pub container: (f32, f32),
    pub areas: Option<&'a Areas>, // the named places of the grid it is in
}

pub type Areas = Vec<(Text, [i16; 4])>;

impl Letters {
    fn plain() -> Letters {
        Letters {
            size: 16., family: "".into(), weight: 400, tall: Tall::Normal, gap: 0., upper: false, side: Side::Start, one_line: false, break_words: false, balance: false,
            color: Color([0, 0, 0, 255]), shadow: Rc::new([]), seen: true, touch: true, fill: Some(Color([0, 0, 0, 255])), stroke: None, fill_opacity: 1., stroke_opacity: 1., stroke_width: 1.,
            round: false, round_ends: false, dash: None, even_odd: false, middle: false,
        }
    }
}

struct Reader<'a> {
    a: &'a Around<'a>,
    em: f32, // with zoom
    zoom: f32,
}

impl Reader<'_> {
    fn len(&self, s: &str) -> Option<Len> {
        self.sum(s).map(Len::simple)
    }
    fn px(&self, s: &str) -> Option<f32> {
        self.len(s).map(|l| l.of(0.))
    }

    fn sum(&self, s: &str) -> Option<Len> {
        let s = s.trim();
        // Only a sign with spaces around it adds or takes away.
        let (mut depth, mut at) = (0, None);
        let b = s.as_bytes();
        for (i, c) in b.iter().enumerate() {
            match c {
                b'(' => depth += 1,
                b')' => depth -= 1,
                b'+' | b'-' if depth == 0 && i > 0 && b[i - 1] == b' ' && b.get(i + 1) == Some(&b' ') => at = Some(i),
                _ => {}
            }
        }
        if let Some(i) = at {
            return Some(self.sum(&s[..i])?.add(self.sum(&s[i + 1..])?, if b[i] == b'-' { -1. } else { 1. }));
        }
        depth = 0;
        for (i, c) in b.iter().enumerate().rev() {
            match c {
                b')' => depth += 1,
                b'(' => depth -= 1,
                b'*' | b'/' if depth == 0 => {
                    let (l, r) = (self.sum(&s[..i])?, self.sum(&s[i + 1..])?);
                    return Some(match (*c, number(&s[..i])) {
                        (b'/', _) => l.times(1. / r.of(0.)),
                        (_, Some(n)) => r.times(n),
                        _ => l.times(r.of(0.)),
                    });
                }
                _ => {}
            }
        }
        if let Some((name, inside)) = call(s) {
            let list = || commas(inside).into_iter().map(|l| self.sum(l)).collect::<Option<Vec<_>>>();
            return match name {
                "" | "calc" => self.sum(inside),
                "min" => Some(Len::Least(list()?)),
                "max" => Some(Len::Most(list()?)),
                "clamp" => {
                    let mut l = list()?.into_iter();
                    let (least, value, most) = (l.next()?, l.next()?, l.next()?);
                    Some(Len::Most(vec![least, Len::Least(vec![value, most])]))
                }
                "env" => Some(Len::ZERO),
                _ => None,
            };
        }
        let end = s.find(|c: char| c.is_ascii_alphabetic() || c == '%').unwrap_or(s.len());
        let n: f32 = s[..end].parse().ok()?;
        let ((w, h), (cw, ch)) = (self.a.screen, self.a.container);
        Some(Len::Sum(
            n * match &s[end..] {
                "" => 1.,
                "px" => self.zoom,
                "em" => self.em,
                "ch" => self.em * 0.55,
                "vw" => w / 100. * self.zoom,
                "vh" => h / 100. * self.zoom,
                "vmin" => w.min(h) / 100. * self.zoom,
                "cqw" | "cqi" => cw / 100.,
                "cqh" | "cqb" => ch / 100.,
                "%" => return Some(Len::Sum(0., n / 100.)),
                _ => return None,
            },
            0.,
        ))
    }

    fn back(&self, s: &str) -> Option<Back> {
        let mut b = Back { picture: Picture::Plain(Color::NONE), at: (Len::ZERO, Len::ZERO), size: None, once: false, inner: false };
        let (mut place, mut size) = (vec![], vec![]);
        for (n, part) in split(s, |c| c == '/').into_iter().enumerate() {
            for w in words(part) {
                if let Some(c) = Color::read(w) {
                    b.picture = Picture::Plain(c);
                } else if let Some((name, inside)) = call(w).filter(|c| c.0.ends_with("gradient")) {
                    b.picture = self.gradient(name, inside)?;
                } else if w == "no-repeat" {
                    b.once = true;
                } else if w == "padding-box" {
                    b.inner = true;
                } else if let Some(l) = self.place(w) {
                    if n == 0 { &mut place } else { &mut size }.push(l);
                }
            }
        }
        let mut place = place.into_iter();
        if let Some(x) = place.next() {
            b.at = (x, place.next().unwrap_or(Len::Sum(0., 0.5)));
        }
        let mut size = size.into_iter();
        if let Some(w) = size.next() {
            b.size = Some((w, size.next().unwrap_or(Len::Sum(0., 1.))));
        }
        Some(b)
    }

    fn place(&self, s: &str) -> Option<Len> {
        match s {
            "left" | "top" => Some(Len::ZERO),
            "center" => Some(Len::Sum(0., 0.5)),
            "right" | "bottom" => Some(Len::Sum(0., 1.)),
            _ => self.len(s),
        }
    }

    fn gradient(&self, name: &str, inside: &str) -> Option<Picture> {
        let mut parts = commas(inside);
        let first = parts[0];
        let mut angle = 180.;
        let mut center = (Len::Sum(0., 0.5), Len::Sum(0., 0.5));
        if name == "radial-gradient" {
            if let Some((_, at)) = first.split_once("at ") {
                let at = words(at);
                center = (self.place(at[0])?, self.place(at.get(1)?)?);
                parts.remove(0);
            }
        } else if let Some(d) = first.strip_suffix("deg") {
            angle = d.parse().ok()?;
            parts.remove(0);
        } else if let Some(to) = first.strip_prefix("to ") {
            angle = match to { "right" => 90., "left" => 270., "top" => 0., _ => 180. };
            parts.remove(0);
        }
        let mut stops = vec![];
        for p in parts {
            let w = words(p);
            let c = Color::read(w[0])?;
            stops.push((c, w.get(1).and_then(|w| self.len(w))));
            if let Some(l) = w.get(2) {
                stops.push((c, self.len(l)));
            }
        }
        Some(if name == "radial-gradient" { Picture::Radial(center.0, center.1, stops) } else { Picture::Linear(angle, stops, name.starts_with("repeating")) })
    }

    fn shadow(&self, s: &str, now: Color) -> Option<Shadow> {
        let (mut l, mut color, mut inside) = (vec![], now, false);
        for w in words(s) {
            match Color::read(w) {
                Some(c) => color = c,
                None if w == "inset" => inside = true,
                None => l.push(self.px(w)?),
            }
        }
        Some(Shadow { inside, x: *l.first()?, y: *l.get(1)?, blur: l.get(2).copied().unwrap_or(0.), spread: l.get(3).copied().unwrap_or(0.), color })
    }

    fn least(&self, s: &str) -> Option<MinTrackSizingFunction> {
        Some(match s {
            "auto" => auto(),
            "min-content" => min_content(),
            "max-content" => max_content(),
            _ if s.ends_with("fr") => auto(),
            _ => MinTrackSizingFunction::from(LengthPercentage::from_len(self.len(s)?)),
        })
    }
    fn most(&self, s: &str) -> Option<MaxTrackSizingFunction> {
        Some(match s {
            "auto" => auto(),
            "min-content" => min_content(),
            "max-content" => max_content(),
            _ => match s.strip_suffix("fr") {
                Some(n) => fr(n.parse::<f32>().ok()?),
                None => MaxTrackSizingFunction::from(LengthPercentage::from_len(self.len(s)?)),
            },
        })
    }
    fn track(&self, s: &str) -> Option<TrackSizingFunction> {
        let (a, b) = match call(s) {
            Some(("minmax", inside)) => {
                let c = commas(inside);
                (c[0], *c.get(1)?)
            }
            _ => (s, s),
        };
        Some(minmax(self.least(a)?, self.most(b)?))
    }
    fn tracks(&self, s: &str) -> Option<Vec<GridTemplateComponent<String>>> {
        if s == "none" {
            return Some(vec![]);
        }
        let mut out = vec![];
        for w in words(s) {
            if let Some(("repeat", inside)) = call(w) {
                let (n, list) = inside.split_once(',')?;
                let list: Vec<_> = words(list).into_iter().map(|t| self.track(t)).collect::<Option<_>>()?;
                match n.trim() {
                    "auto-fit" => out.push(repeat(RepetitionCount::AutoFit, list)),
                    "auto-fill" => out.push(repeat(RepetitionCount::AutoFill, list)),
                    // The number can be a sum, such as one from a variable.
                    n => (0..self.px(n)? as usize).for_each(|_| out.extend(list.iter().map(|t| GridTemplateComponent::Single(*t)))),
                }
            } else {
                out.push(GridTemplateComponent::Single(self.track(w)?));
            }
        }
        Some(out)
    }

    fn line(&self, s: &str) -> Option<GridPlacement<String>> {
        if s == "auto" {
            return Some(GridPlacement::Auto);
        }
        Some(match s.strip_prefix("span ") {
            Some(n) => GridPlacement::Span(n.trim().parse().ok()?),
            None => line(self.px(s)? as i16),
        })
    }
    fn lines(&self, s: &str) -> Option<Line<GridPlacement<String>>> {
        let mut p = split(s, |c| c == '/').into_iter().map(str::trim);
        Some(Line { start: self.line(p.next()?)?, end: self.line(p.next().unwrap_or("auto"))? })
    }
}

fn number(s: &str) -> Option<f32> {
    s.trim().parse().ok()
}

/// "a a" "b c" as names with the lines around them.
pub fn areas(s: &str) -> Areas {
    let mut out: Areas = vec![];
    for (r, row) in s.split('"').skip(1).step_by(2).enumerate() {
        for (c, name) in row.split_whitespace().enumerate() {
            let (r, c) = (r as i16 + 1, c as i16 + 1);
            match out.iter_mut().find(|a| *a.0 == *name) {
                Some((_, a)) => (a[2], a[3]) = (a[2].max(r + 1), a[3].max(c + 1)),
                None => out.push((name.into(), [r, c, r + 1, c + 1])),
            }
        }
    }
    out
}

/// Puts in the values of variables. None if one is missing.
pub fn fill_in(s: &str, vars: &HashMap<Text, Text>) -> Option<String> {
    let Some(at) = s.find("var(") else { return Some(s.into()) };
    let (mut depth, mut end) = (0, s.len());
    for (i, c) in s[at + 3..].char_indices() {
        depth += (c == '(') as i32 - (c == ')') as i32;
        if depth == 0 {
            end = at + 3 + i;
            break;
        }
    }
    let inside = &s[at + 4..end];
    let (name, other) = inside.split_once(',').map_or((inside.trim(), None), |(n, o)| (n.trim(), Some(o.trim())));
    let value = match vars.get(name).filter(|v| !v.is_empty()) {
        Some(v) => fill_in(v, vars),
        None => None,
    };
    let value = value.or_else(|| fill_in(other?, vars))?;
    fill_in(&format!("{}{}{}", &s[..at], value, &s[end + 1..]), vars)
}

fn four<T: Clone>(v: Vec<T>) -> Option<[T; 4]> {
    Some(match &v[..] {
        [a] => [a.clone(), a.clone(), a.clone(), a.clone()],
        [a, b] => [a.clone(), b.clone(), a.clone(), b.clone()],
        [a, b, c] => [a.clone(), b.clone(), c.clone(), b.clone()],
        [a, b, c, d] => [a.clone(), b.clone(), c.clone(), d.clone()],
        _ => return None,
    })
}

impl Style {
    /// `decls` are weakest first; `tag` brings what a browser does by itself.
    pub fn new(tag: &str, decls: &[&Decl], a: &Around) -> Style {
        let mut s = match a.parent {
            Some(p) => Style { letters: p.letters.clone(), vars: p.vars.clone(), zoom: p.zoom, ..Style::bare() },
            None => Style::bare(),
        };
        s.by_tag(tag);
        let mut order: Vec<&Decl> = decls.iter().copied().filter(|d| !d.important).collect();
        order.extend(decls.iter().copied().filter(|d| d.important));
        if order.iter().any(|d| d.name.starts_with("--")) {
            let mut vars = (*s.vars).clone();
            order.iter().filter(|d| d.name.starts_with("--")).for_each(|d| _ = vars.insert(d.name.clone(), d.value.clone()));
            s.vars = Rc::new(vars);
        }
        let vars = s.vars.clone();
        let values: Vec<(&str, String)> = order.iter().filter(|d| !d.name.starts_with("--")).filter_map(|d| Some((&*d.name, fill_in(&d.value, &vars)?))).collect();
        // Zoom and letter size come first, because other lengths build on them.
        let around = a.parent.map_or(1., |p| p.zoom);
        for (name, v) in &values {
            let r = Reader { a, em: 0., zoom: 1. };
            if *name == "zoom" {
                s.zoom = around * r.px(v).unwrap_or(1.);
            }
        }
        let above = a.parent.map_or(16., |p| p.letters.size);
        for (name, v) in &values {
            // Sizes are kept without zoom, so that a zoomed part inside starts from the right one.
            let r = Reader { a: &Around { parent: None, container: (a.container.0 / s.zoom, a.container.1 / s.zoom), areas: None, ..*a }, em: above, zoom: 1. };
            let size = |v: &str| r.len(v).map(|l| l.of(above));
            match *name {
                "font-size" => s.letters.size = size(v).unwrap_or(s.letters.size),
                "font" if v == "inherit" => {
                    if let Some(p) = a.parent {
                        let (l, p) = (&mut s.letters, &p.letters);
                        (l.size, l.weight, l.tall) = (p.size, p.weight, p.tall);
                        l.family = p.family.clone();
                    }
                }
                "font" => {
                    let mut w = split(v, char::is_whitespace).into_iter();
                    s.letters.weight = w.next().and_then(|w| w.parse().ok()).unwrap_or(400);
                    if let Some((a, b)) = w.next().and_then(|w| w.split_once('/')) {
                        s.letters.size = size(a).unwrap_or(16.);
                        s.letters.tall = Tall::Times(b.parse().unwrap_or(1.3));
                    }
                    s.letters.family = w.collect::<Vec<_>>().join(" ").into();
                }
                _ => {}
            }
        }
        let r = Reader { a, em: s.letters.size * s.zoom, zoom: s.zoom };
        for (name, v) in &values {
            let _ = s.apply(name, v, &r);
        }
        s
    }

    fn bare() -> Style {
        Style {
            letters: Letters::plain(), vars: Rc::default(), zoom: 1., show: Show::Inline, layout: taffy::Style { display: Display::Block, ..Default::default() }, order: 0, z: 0, back: vec![],
            edge: [Color::NONE; 4], line: [0.; 4], dashed: false, round: [Len::ZERO; 4], shadow: vec![], opacity: 1., bright: 1., clip: vec![], mask: None, hides: false, thin: false, flat: false, clamp: 0, scrolls: (false, false),
            ellipsis: false, shift: (Len::ZERO, Len::ZERO), skew: 0., container: None, outline: None, content: None, areas: Rc::default(), inline_box: false, button: false, struck: false, fixed_stroke: false,
        }
    }

    fn by_tag(&mut self, tag: &str) {
        match tag {
            "html" | "body" | "main" | "header" | "div" | "section" | "nav" | "p" | "h1" | "h2" | "ol" | "li" | "form" | "dialog" | "label" => self.show = Show::Block,
            "button" => {
                self.show = Show::Flex;
                self.button = true;
                self.layout.display = Display::Flex;
                self.layout.flex_direction = FlexDirection::Column;
                self.layout.justify_content = AlignContent::CENTER;
                self.letters.side = Side::Middle;
                self.letters.gap = 0.;
            }
            "b" | "strong" => self.letters.weight = 700,
            "small" => self.letters.size *= 0.8333,
            "head" | "script" | "style" | "template" => self.show = Show::None,
            _ => {}
        }
    }

    fn apply(&mut self, name: &str, v: &str, r: &Reader) -> Option<()> {
        if v == "inherit" {
            if let ("color", Some(p)) = (name, r.a.parent) {
                self.letters.color = p.letters.color;
            }
            return Some(());
        }
        let l = &mut self.layout;
        let t = &mut self.letters;
        let color = |v: &str, now: Color| if v == "currentColor" { Some(now) } else { Color::read(v) };
        let limit = |v: &str| Some(if v == "auto" || v == "none" { LengthPercentageAuto::AUTO } else { LengthPercentageAuto::from_len(r.len(v)?) });
        let dim = |v: &str| {
            Some(match v {
                "auto" => Dimension::AUTO,
                "min-content" => Dimension::min_content(),
                "max-content" => Dimension::max_content(),
                "fit-content" => Dimension::fit_content(),
                _ => Dimension::from_len(r.len(v)?),
            })
        };
        let pad = |v: &str| Some(LengthPercentage::from_len(r.len(v)?));
        let two = |v: &str| {
            let w = words(v);
            (w[0].to_string(), w.get(1).unwrap_or(&w[0]).to_string())
        };
        match name {
            "display" => {
                if self.button && matches!(v, "flex" | "inline-flex" | "grid" | "inline-grid") {
                    self.button = false;
                    (l.flex_direction, l.justify_content) = (FlexDirection::Row, AlignContent::NORMAL);
                }
                self.show = match v {
                    "none" => Show::None,
                    "contents" => Show::Contents,
                    "inline" => Show::Inline,
                    "flex" | "inline-flex" => Show::Flex,
                    "grid" | "inline-grid" => Show::Grid,
                    // A button puts its contents in the middle by itself.
                    _ if l.display == Display::Flex => Show::Flex,
                    _ => Show::Block,
                };
                self.inline_box = v.starts_with("inline-");
                l.display = match self.show { Show::Flex => Display::Flex, Show::Grid => Display::Grid, _ => Display::Block };
            }
            "position" => l.position = match v { "relative" => Position::Relative, "absolute" => Position::Absolute, "fixed" => Position::Fixed, "sticky" => Position::Sticky, _ => Position::Static },
            "inset" => {
                let [a, b, c, d] = four(words(v).into_iter().map(limit).collect::<Option<_>>()?)?;
                l.inset = Rect { top: a, right: b, bottom: c, left: d };
            }
            "top" => l.inset.top = limit(v)?,
            "right" => l.inset.right = limit(v)?,
            "bottom" => l.inset.bottom = limit(v)?,
            "left" => l.inset.left = limit(v)?,
            "width" => l.size.width = dim(v)?,
            "height" => l.size.height = dim(v)?,
            "min-width" => l.min_size.width = limit(v)?,
            "min-height" => l.min_size.height = limit(v)?,
            "max-width" => l.max_size.width = limit(v)?,
            "max-height" => l.max_size.height = limit(v)?,
            "margin" => {
                let [a, b, c, d] = four(words(v).into_iter().map(limit).collect::<Option<_>>()?)?;
                l.margin = Rect { top: a, right: b, bottom: c, left: d };
            }
            "margin-top" => l.margin.top = limit(v)?,
            "margin-right" => l.margin.right = limit(v)?,
            "margin-bottom" => l.margin.bottom = limit(v)?,
            "margin-left" => l.margin.left = limit(v)?,
            "margin-inline" => (l.margin.left, l.margin.right) = (limit(&two(v).0)?, limit(&two(v).1)?),
            "margin-block" => (l.margin.top, l.margin.bottom) = (limit(&two(v).0)?, limit(&two(v).1)?),
            "padding" => {
                let [a, b, c, d] = four(words(v).into_iter().map(pad).collect::<Option<_>>()?)?;
                l.padding = Rect { top: a, right: b, bottom: c, left: d };
            }
            "padding-top" => l.padding.top = pad(v)?,
            "padding-right" => l.padding.right = pad(v)?,
            "padding-bottom" => l.padding.bottom = pad(v)?,
            "padding-left" => l.padding.left = pad(v)?,
            "padding-inline" => (l.padding.left, l.padding.right) = (pad(&two(v).0)?, pad(&two(v).1)?),
            "padding-block" => (l.padding.top, l.padding.bottom) = (pad(&two(v).0)?, pad(&two(v).1)?),
            "gap" => (l.gap.height, l.gap.width) = (pad(&two(v).0)?, pad(&two(v).1)?),
            "column-gap" => l.gap.width = pad(v)?,
            "flex" => {
                let w = words(v);
                (l.flex_grow, l.flex_shrink, l.flex_basis) = match w[..] {
                    ["none"] => (0., 0., Dimension::AUTO),
                    [g] => (number(g)?, 1., Dimension::length(0.)),
                    [g, s] => (number(g)?, number(s)?, Dimension::length(0.)),
                    [g, s, b, ..] => (number(g)?, number(s)?, dim(b)?),
                    _ => return None,
                }
            }
            "flex-basis" => l.flex_basis = dim(v)?,
            "flex-direction" | "flex-wrap" | "flex-flow" => {
                for w in words(v) {
                    match w {
                        "row" => l.flex_direction = FlexDirection::Row,
                        "column" => l.flex_direction = FlexDirection::Column,
                        "row-reverse" => l.flex_direction = FlexDirection::RowReverse,
                        "wrap" => l.flex_wrap = FlexWrap::Wrap,
                        _ => l.flex_wrap = FlexWrap::NoWrap,
                    }
                }
            }
            "align-items" => l.align_items = items(v)?,
            "align-self" => l.align_self = Some(items(v)?),
            "justify-items" => l.justify_items = items(v)?,
            "justify-self" => l.justify_self = Some(items(v)?),
            "place-items" => (l.align_items, l.justify_items) = (items(&two(v).0)?, items(&two(v).1)?),
            "align-content" => l.align_content = content(v)?,
            "justify-content" => l.justify_content = content(v)?,
            "order" => self.order = r.px(v)? as i32,
            "z-index" => self.z = v.parse().ok()?,
            "grid-template-columns" => l.grid_template_columns = r.tracks(v)?.into(),
            "grid-template-rows" => l.grid_template_rows = r.tracks(v)?.into(),
            "grid-template" => {
                let (rows, columns) = v.split_once('/')?;
                (l.grid_template_rows, l.grid_template_columns) = (r.tracks(rows)?.into(), r.tracks(columns)?.into());
            }
            "grid-auto-columns" => l.grid_auto_columns = [r.track(v)?].into_iter().collect(),
            "grid-auto-rows" => l.grid_auto_rows = [r.track(v)?].into_iter().collect(),
            "grid-auto-flow" => l.grid_auto_flow = match v { "column" => GridAutoFlow::Column, "row dense" => GridAutoFlow::RowDense, _ => GridAutoFlow::Row },
            "grid-row" => l.grid_row = r.lines(v)?,
            "grid-column" => l.grid_column = r.lines(v)?,
            "grid-area" => {
                let p: Vec<&str> = split(v, |c| c == '/').into_iter().map(str::trim).collect();
                if let [name] = p[..]
                    && !name.starts_with(|c: char| c.is_ascii_digit())
                {
                    let at = r.a.areas.and_then(|a| a.iter().find(|a| *a.0 == *name))?.1;
                    l.grid_row = Line { start: line(at[0]), end: line(at[2]) };
                    l.grid_column = Line { start: line(at[1]), end: line(at[3]) };
                } else {
                    let get = |n: usize| r.line(p.get(n).unwrap_or(&"auto"));
                    l.grid_row = Line { start: get(0)?, end: get(2)? };
                    l.grid_column = Line { start: get(1)?, end: get(3)? };
                }
            }
            "overflow" => {
                let (x, y) = two(v);
                let kind = |v: &str| if v == "visible" { Overflow::Visible } else { Overflow::Hidden };
                l.overflow = Point { x: kind(&x), y: kind(&y) };
                self.hides = v != "visible";
                self.scrolls = (x == "auto", y == "auto");
            }
            "-webkit-line-clamp" => self.clamp = v.parse().unwrap_or(0),
            "contain" => self.thin = v == "inline-size",
            "text-overflow" => self.ellipsis = v == "ellipsis",
            "visibility" => t.seen = v == "visible",
            "pointer-events" => t.touch = v != "none",
            "opacity" => self.opacity = r.px(v)?,
            "filter" => self.bright = v.strip_prefix("brightness(").and_then(|v| v.strip_suffix(')')?.parse().ok()).unwrap_or(1.),
            "translate" => {
                let w = words(v);
                self.shift = (r.len(w[0])?, w.get(1).map_or(Some(Len::ZERO), |w| r.len(w))?);
            }
            "transform" => {
                let (name, inside) = call(v)?;
                match name {
                    "translateX" => self.shift = (r.len(inside)?, Len::ZERO),
                    "translateY" => self.shift = (Len::ZERO, r.len(inside)?),
                    "translate" => {
                        let c = commas(inside);
                        self.shift = (r.len(c[0])?, c.get(1).map_or(Some(Len::ZERO), |w| r.len(w))?);
                    }
                    "skewX" => self.skew = inside.strip_suffix("deg")?.parse::<f32>().ok()?.to_radians().tan(),
                    _ => {}
                }
            }
            "container" | "container-type" => {
                self.container = Some(v.split_once('/').map_or("", |v| v.0).into());
                (self.thin, self.flat) = (true, v == "size");
            }
            "content" => {
                let text = v.trim_matches('"');
                self.content = Some(if text == "\\2212" { "\u{2212}" } else { text }.into());
            }
            "grid-template-areas" => self.areas = Rc::new(areas(v)),
            "outline" => {
                let w = words(v);
                let away = self.outline.map_or(0., |o| o.1);
                self.outline = Some((r.px(w[0])?, away, color(w.get(2)?, t.color)?, w[1] == "dashed"));
            }
            "outline-offset" => self.outline.as_mut()?.1 = r.px(v)?,
            "text-decoration" => self.struck = v == "line-through",
            "color" => t.color = color(v, t.color)?,
            "font-weight" => t.weight = match v { "bold" => 700, "normal" => 400, _ => v.parse().ok()? },
            "font-family" => t.family = v.into(),
            "line-height" => t.tall = if v == "normal" { Tall::Normal } else { number(v).map_or_else(|| Some(Tall::Px(r.len(v)?.of(r.em) / r.zoom)), |n| Some(Tall::Times(n)))? },
            "letter-spacing" => t.gap = if v == "normal" { 0. } else { r.px(v)? / r.zoom },
            "text-transform" => t.upper = v == "uppercase",
            "text-align" => t.side = match v { "center" => Side::Middle, "right" | "end" => Side::End, _ => Side::Start },
            "white-space" => t.one_line = v == "nowrap",
            "overflow-wrap" => t.break_words = v == "anywhere",
            "text-wrap" => t.balance = v == "balance",
            "text-shadow" => t.shadow = if v == "none" { Rc::new([]) } else { commas(v).into_iter().map(|s| r.shadow(s, t.color)).collect::<Option<Vec<_>>>()?.into() },
            "fill" => t.fill = color(v, t.color),
            "stroke" => t.stroke = color(v, t.color),
            "fill-opacity" => t.fill_opacity = number(v)?,
            "stroke-opacity" => t.stroke_opacity = number(v)?,
            "stroke-width" => t.stroke_width = v.trim_end_matches("px").parse().ok()?,
            "stroke-linejoin" => t.round = v == "round",
            "stroke-linecap" => t.round_ends = v == "round",
            "stroke-dasharray" => {
                let w: Vec<f32> = words(v).into_iter().filter_map(number).collect();
                t.dash = w.first().map(|a| (*a, w.get(1).copied().unwrap_or(*a)));
            }
            "fill-rule" => t.even_odd = v == "evenodd",
            "text-anchor" => t.middle = v == "middle",
            "vector-effect" => self.fixed_stroke = true,
            "background" => {
                self.back = commas(v).into_iter().map(|b| if b == "none" { None } else { r.back(b) }).collect::<Option<_>>().unwrap_or_default();
            }
            "background-color" => {
                let inner = self.back.iter().any(|b| b.inner);
                self.back.retain(|b| !matches!(b.picture, Picture::Plain(_)));
                self.back.extend(r.back(v).map(|b| Back { inner, ..b }));
            }
            "mask" | "mask-image" | "-webkit-mask" | "-webkit-mask-image" => self.mask = if v == "none" { None } else { r.back(v) },
            "clip-path" => {
                self.clip = match call(v) {
                    Some(("polygon", inside)) => {
                        let point = |p: &str| {
                            let w = words(p);
                            Some((r.len(w[0])?, r.len(w.get(1)?)?))
                        };
                        commas(inside).into_iter().map(point).collect::<Option<_>>()?
                    }
                    _ => vec![],
                }
            }
            "box-shadow" => self.shadow = if v == "none" { vec![] } else { commas(v).into_iter().map(|s| r.shadow(s, t.color)).collect::<Option<_>>()? },
            "border-radius" => self.round = four(words(v).into_iter().map(|w| r.len(w)).collect::<Option<_>>()?)?,
            "border-width" => self.line = four(words(v).into_iter().map(|w| r.px(w)).collect::<Option<_>>()?)?,
            "border-color" => self.edge = four(words(v).into_iter().map(|w| color(w, t.color)).collect::<Option<_>>()?)?,
            "border-style" => self.dashed = v == "dashed",
            "border-left-color" => self.edge[3] = color(v, t.color)?,
            "border-left-width" => self.line[3] = r.px(v)?,
            "border" | "border-top" | "border-right" | "border-bottom" | "border-left" => {
                let (mut wide, mut c) = (0., t.color);
                for w in words(v) {
                    match w {
                        "solid" | "none" => {}
                        "dashed" => self.dashed = true,
                        _ => match color(w, t.color) {
                            Some(x) => c = x,
                            None => wide = r.px(w)?,
                        },
                    }
                }
                let sides = match name { "border" => 0..4, "border-top" => 0..1, "border-right" => 1..2, "border-bottom" => 2..3, _ => 3..4 };
                sides.for_each(|i| (self.line[i], self.edge[i]) = (wide, c));
            }
            _ => return None,
        }
        if name.starts_with("border") {
            // Lines are whole pixels, and at least one.
            self.line = self.line.map(|w| if w > 0. { w.floor().max(1.) } else { 0. });
            let [a, b, c, d] = self.line.map(LengthPercentage::length);
            self.layout.border = Rect { top: a, right: b, bottom: c, left: d };
        }
        Some(())
    }
}

fn items(v: &str) -> Option<AlignItems> {
    Some(match v {
        "start" => AlignItems::START,
        "end" => AlignItems::END,
        "flex-start" => AlignItems::FLEX_START,
        "flex-end" => AlignItems::FLEX_END,
        "center" => AlignItems::CENTER,
        "baseline" => AlignItems::BASELINE,
        "stretch" => AlignItems::STRETCH,
        _ => return None,
    })
}

fn content(v: &str) -> Option<AlignContent> {
    Some(match v {
        "start" => AlignContent::START,
        "end" => AlignContent::END,
        "flex-start" => AlignContent::FLEX_START,
        "flex-end" => AlignContent::FLEX_END,
        "center" => AlignContent::CENTER,
        "safe center" => AlignContent::CENTER.with_safety(taffy::AlignmentSafety::Safe),
        "space-between" => AlignContent::SPACE_BETWEEN,
        "space-around" => AlignContent::SPACE_AROUND,
        "space-evenly" => AlignContent::SPACE_EVENLY,
        "stretch" => AlignContent::STRETCH,
        _ => return None,
    })
}
