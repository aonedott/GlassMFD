//! Letters: reads the unpacked fonts in letters.bin, breaks text into lines, and turns letters into small pictures of how much of each pixel they cover.
use super::css::Face;
use super::style::{Letters, Side, Tall};
use std::collections::HashMap;
use std::rc::Rc;
use tiny_skia::{FillRule, Mask, Path, PathBuilder, Transform};

static BIN: &[u8] = include_bytes!("../fonts/letters.bin");

fn u16_at(at: usize) -> u16 {
    u16::from_le_bytes([BIN[at], BIN[at + 1]])
}
fn u32_at(at: usize) -> u32 {
    u16_at(at) as u32 | (u16_at(at + 2) as u32) << 16
}

struct Font {
    units: f32,
    up: f32,
    down: f32,
    gap: f32,
    adjust: f32,
    glyphs: (usize, usize), // where and how many
    kerns: (usize, usize),
    lines: usize,
}

impl Font {
    fn at(at: usize, adjust: f32) -> Font {
        let n = |i: usize| u16_at(at + i * 2);
        let (count, pairs) = (n(4) as usize, n(5) as usize);
        let glyphs = at + 12;
        let kerns = glyphs + count * 10;
        Font { units: n(0) as f32, up: n(1) as i16 as f32, down: (n(2) as i16 as f32).abs(), gap: n(3) as i16 as f32, adjust, glyphs: (glyphs, count), kerns: (kerns, pairs), lines: kerns + pairs * 4 }
    }

    fn search(at: usize, count: usize, size: usize, key: impl Fn(usize) -> std::cmp::Ordering) -> Option<usize> {
        let (mut low, mut high) = (0, count);
        while low < high {
            let mid = (low + high) / 2;
            match key(at + mid * size) {
                std::cmp::Ordering::Less => low = mid + 1,
                std::cmp::Ordering::Greater => high = mid,
                std::cmp::Ordering::Equal => return Some(at + mid * size),
            }
        }
        None
    }

    /// The width in font units, and where the lines are.
    fn glyph(&self, c: char) -> Option<(f32, usize)> {
        let at = Font::search(self.glyphs.0, self.glyphs.1, 10, |a| u32_at(a).cmp(&(c as u32)))?;
        Some((u16_at(at + 4) as f32, self.lines + u32_at(at + 6) as usize))
    }

    fn kern(&self, a: char, b: char) -> f32 {
        if a as u32 > 127 || b as u32 > 127 {
            return 0.;
        }
        let key = (a as u8, b as u8);
        Font::search(self.kerns.0, self.kerns.1, 4, |k| (BIN[k], BIN[k + 1]).cmp(&key)).map_or(0., |k| u16_at(k + 2) as i16 as f32)
    }

    fn path(&self, mut at: usize, scale: f32) -> Option<Path> {
        let mut p = PathBuilder::new();
        let next = |at: &mut usize| {
            *at += 2;
            u16_at(*at - 2) as i16 as f32 * scale
        };
        loop {
            let op = BIN[at];
            at += 1;
            match op {
                1 | 2 => {
                    let (x, y) = (next(&mut at), -next(&mut at));
                    if op == 1 { p.move_to(x, y) } else { p.line_to(x, y) }
                }
                3 => {
                    let (a, b, x, y) = (next(&mut at), -next(&mut at), next(&mut at), -next(&mut at));
                    p.quad_to(a, b, x, y);
                }
                4 => p.close(),
                _ => return p.finish(),
            }
        }
    }
}

/// One letter as drawn: where it starts from the pen, and how much of each pixel it covers.
pub struct Stamp {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub cover: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glyph {
    pub c: char,
    pub font: u8,
    pub size: f32, // in screen pixels
    pub wide: f32, // with what follows it
    pub piece: u16,
}

pub struct Fonts {
    faces: Vec<(String, u16, u16, usize)>,
    fonts: Vec<Font>,
    stamps: HashMap<(char, u8, u32, u8), Option<Rc<Stamp>>>,
}

/// Arrows that none of the fonts have, drawn as plain shapes.
fn shape(c: char, size: f32) -> Option<Path> {
    let p: [(f32, f32); 3] = match c {
        '▲' => [(0.07, 0.04), (0.5, -0.76), (0.93, 0.04)],
        '▼' => [(0.07, -0.76), (0.93, -0.76), (0.5, 0.04)],
        '◀' => [(0.72, 0.02), (0.72, -0.66), (0.08, -0.32)],
        '▶' => [(0.08, 0.02), (0.08, -0.66), (0.72, -0.32)],
        _ => return None,
    };
    let mut b = PathBuilder::new();
    b.move_to(p[0].0 * size, p[0].1 * size);
    p[1..].iter().for_each(|p| b.line_to(p.0 * size, p.1 * size));
    b.close();
    b.finish()
}

impl Fonts {
    pub fn new(faces: &[Face]) -> Fonts {
        let mut index = HashMap::new();
        let mut at = 2;
        for _ in 0..u16_at(0) {
            let n = BIN[at] as usize;
            index.insert(std::str::from_utf8(&BIN[at + 1..at + 1 + n]).unwrap(), u32_at(at + 1 + n) as usize);
            at += n + 5;
        }
        let mut f = Fonts { faces: vec![], fonts: vec![], stamps: HashMap::new() };
        for face in faces {
            if let Some(&at) = index.get(&*face.file) {
                f.faces.push((face.family.clone(), face.from, face.to, f.fonts.len()));
                f.fonts.push(Font::at(at, face.adjust));
            }
        }
        f
    }

    /// The font for a list of families. Fonts of Windows itself count from 254 down; see system.rs.
    pub fn find(&self, families: &str, weight: u16) -> u8 {
        for name in families.split(',') {
            let name = name.trim().trim_matches(['"', '\'']);
            if let Some(f) = self.faces.iter().find(|f| f.0 == name && (f.1..=f.2).contains(&weight)) {
                return f.3 as u8;
            }
            if name == "Bahnschrift" && super::system::HAS {
                break;
            }
        }
        if super::system::HAS { if weight >= 600 { 253 } else { 254 } } else { self.find("'Barlow Semi Condensed'", weight) }
    }

    /// How far letters reach above and below the line, and the extra room between lines, in whole pixels.
    pub fn reach(&self, font: u8, size: f32) -> (f32, f32, f32) {
        match self.fonts.get(font as usize) {
            Some(f) => {
                let s = size * f.adjust / f.units;
                ((f.up * s).round(), (f.down * s).round(), f.gap * s)
            }
            None => ((size * 0.952).round(), (size * 0.248).round(), 0.),
        }
    }

    fn width(&self, font: u8, c: char, size: f32) -> f32 {
        if let Some(f) = self.fonts.get(font as usize)
            && let Some((wide, _)) = f.glyph(c)
        {
            return wide * size * f.adjust / f.units;
        }
        if shape(c, 1.).is_some() { size } else { super::system::width(font, c, size) }
    }

    /// Adds the letters of a text to a line that is being put together.
    pub fn lay(&self, text: &str, l: &Letters, zoom: f32, piece: u16, out: &mut Vec<Glyph>) {
        self.lay_in(text, l.upper, (self.find(&l.family, l.weight), l.size * zoom, l.gap * zoom), piece, out);
    }
    pub fn plain(&self, text: &str, font: u8, size: f32) -> Vec<Glyph> {
        let mut out = vec![];
        self.lay_in(text, false, (font, size, 0.), 0, &mut out);
        out
    }
    fn lay_in(&self, text: &str, upper: bool, (font, size, gap): (u8, f32, f32), piece: u16, out: &mut Vec<Glyph>) {
        let mut add = |c: char| {
            if let Some(last) = out.last_mut().filter(|g| g.piece == piece)
                && let Some(f) = self.fonts.get(font as usize)
            {
                last.wide += f.kern(last.c, c) * size * f.adjust / f.units;
            }
            out.push(Glyph { c, font, size, wide: if c == BREAK { 0. } else { self.width(font, c, size) + gap }, piece });
        };
        for c in text.chars() {
            if upper { c.to_uppercase().for_each(&mut add) } else { add(c) }
        }
    }

    /// The picture of a letter, for one of four places between two pixels.
    pub fn stamp(&mut self, g: &Glyph, quarter: u8) -> Option<Rc<Stamp>> {
        let key = (g.c, g.font, g.size.to_bits(), quarter);
        if let Some(s) = self.stamps.get(&key) {
            return s.clone();
        }
        if self.stamps.len() > 1500 {
            self.stamps.clear();
        }
        let s = self.outline(g).and_then(|p| stamp(&p, quarter as f32 / 4., 0.)).map(Rc::new);
        self.stamps.insert(key, s.clone());
        s
    }

    pub fn outline(&self, g: &Glyph) -> Option<Path> {
        if let Some(f) = self.fonts.get(g.font as usize)
            && let Some((_, at)) = f.glyph(g.c)
        {
            return f.path(at, g.size * f.adjust / f.units);
        }
        shape(g.c, g.size).or_else(|| super::system::outline(g.font, g.c, g.size))
    }

    pub fn forget(&mut self) {
        self.stamps.clear();
    }
}

fn stamp(p: &Path, dx: f32, dy: f32) -> Option<Stamp> {
    let b = p.bounds();
    let (x, y) = ((b.left() + dx).floor() as i32, (b.top() + dy).floor() as i32);
    let (w, h) = ((b.right() + dx).ceil() as i32 - x, (b.bottom() + dy).ceil() as i32 - y);
    let mut m = Mask::new(w.max(1) as u32, h.max(1) as u32)?;
    m.fill_path(p, FillRule::Winding, true, Transform::from_translate(dx - x as f32, dy - y as f32));
    Some(Stamp { x, y, w: m.width() as i32, h: m.height() as i32, cover: m.data().to_vec() })
}

/// Stands for the start of a new line in a text.
pub const BREAK: char = '\u{2028}';

/// What a line of text needs from each piece it is made of.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Room {
    up: f32,
    down: f32,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Line {
    pub from: usize,
    pub to: usize,
    pub x: f32,
    pub base: f32, // from the top of the text
    pub cut: bool, // ends in dots
}

/// A stretch of text, which may be made of several pieces that look different.
#[derive(Default, Debug)]
pub struct Run {
    pub pieces: Vec<usize>, // the elements whose looks the letters have
    pub glyphs: Vec<Glyph>,
    pub lines: Vec<Line>,
    pub cut: Option<Glyph>, // the dots at the end of text that doesn't fit
    pub rooms: Vec<Room>,
    pub one_line: bool,
    pub broken: bool, // has more than one line whatever the room
    pub clamp: usize, // the most lines, or 0
    pub anywhere: bool,
    pub balance: bool,
    pub side: Side,
    pub least: f32,
    pub most: f32,
}

impl Default for Side {
    fn default() -> Side {
        Side::Start
    }
}

impl Run {
    /// Works out the letters again. Says whether the room the text needs may have changed.
    pub fn set(&mut self, fonts: &Fonts, own: &super::style::Style, pieces: &[(usize, &super::style::Style, &str)], cuts: bool) -> bool {
        let before = (self.least, self.most, std::mem::take(&mut self.rooms), self.one_line, self.anywhere);
        let l = &own.letters;
        self.pieces.clear();
        self.glyphs.clear();
        let room = |s: &super::style::Style| {
            let l = &s.letters;
            let (up, down, gap) = fonts.reach(fonts.find(&l.family, l.weight), l.size * s.zoom);
            let tall = match l.tall { Tall::Normal => up + down + gap, Tall::Times(n) => n * l.size * s.zoom, Tall::Px(n) => n * s.zoom };
            let more = tall - up - down;
            Room { up: up + (more / 2.).floor(), down: tall - up - (more / 2.).floor() }
        };
        self.rooms.push(room(own));
        self.broken = false;
        let mut spaced = true; // a space at the start is dropped, and several in a row count as one
        for (i, (n, s, text)) in pieces.iter().enumerate() {
            let mut clean = String::with_capacity(text.len());
            for c in text.chars() {
                if c == BREAK {
                    self.broken = true;
                    if clean.ends_with(' ') || clean.is_empty() && self.glyphs.last().is_some_and(|g| g.c == ' ') {
                        _ = clean.pop().is_none().then(|| self.glyphs.pop());
                    }
                }
                let space = c.is_ascii_whitespace();
                if c == BREAK {
                    clean.push(c);
                    spaced = true;
                    continue;
                }
                if !space || !spaced {
                    clean.push(if space { ' ' } else { c });
                }
                spaced = space;
            }
            // Room before an element that stands in a line of text.
            let before = s.layout.margin.left.into_raw();
            if i > 0 && !std::ptr::eq(*s, pieces[i - 1].1) && before.tag() == taffy::CompactLength::LENGTH_TAG
                && let Some(g) = self.glyphs.last_mut()
            {
                g.wide += before.value();
            }
            if !clean.is_empty() {
                fonts.lay(&clean, &s.letters, s.zoom, i as u16, &mut self.glyphs);
            }
            self.pieces.push(*n);
            self.rooms.push(room(s));
        }
        if self.glyphs.last().is_some_and(|g| g.c == ' ') {
            self.glyphs.pop();
        }
        (self.one_line, self.anywhere, self.balance, self.side) = (l.one_line, l.break_words, l.balance, l.side);
        self.clamp = own.clamp;
        self.cut = (cuts || own.clamp > 0).then(|| {
            let mut dots = vec![];
            fonts.lay("…", l, own.zoom, 0, &mut dots);
            dots[0]
        });
        self.most = self.glyphs.split(|g| g.c == BREAK).map(|l| l.iter().map(|g| g.wide).sum()).fold(0., f32::max);
        self.least = if self.one_line {
            self.most
        } else {
            let mut least = 0f32;
            let mut word = 0.;
            for (i, g) in self.glyphs.iter().enumerate() {
                if g.c == ' ' || g.c == BREAK {
                    word = 0.;
                    continue;
                }
                word = if self.anywhere { g.wide } else { word + g.wide };
                least = least.max(word);
                if self.breaks(i) {
                    word = 0.;
                }
            }
            least
        };
        self.lines.clear();
        before != (self.least, self.most, self.rooms.clone(), self.one_line, self.anywhere) || !self.one_line && before.0 != before.1
    }

    /// Whether a new line may start after this letter.
    fn breaks(&self, i: usize) -> bool {
        match self.glyphs[i].c {
            ' ' => true,
            '-' => i > 0 && self.glyphs[i - 1].c.is_alphanumeric() && self.glyphs.get(i + 1).is_some_and(|g| g.c.is_alphabetic()),
            '—' | '–' => true,
            _ => false,
        }
    }

    fn split(&self, wide: f32) -> Vec<(usize, usize, f32)> {
        let g = &self.glyphs;
        let end = |from: usize, mut to: usize| {
            while to > from && matches!(g[to - 1].c, ' ' | BREAK) {
                to -= 1;
            }
            (from, to, g[from..to].iter().map(|g| g.wide).sum::<f32>())
        };
        if !self.broken && (self.one_line || self.most <= wide + 0.02) {
            return vec![end(0, g.len())];
        }
        let (mut out, mut from, mut good, mut w) = (vec![], 0, None, 0.);
        let mut i = 0;
        while i < g.len() {
            if g[i].c == BREAK {
                out.push(end(from, i));
                (from, i, w, good) = (i + 1, i + 1, 0., None);
                continue;
            }
            w += g[i].wide;
            if w > wide + 0.02 && g[i].c != ' ' && i > from {
                let cut = good.or(self.anywhere.then_some(i));
                if let Some(at) = cut {
                    out.push(end(from, at));
                    (from, i, w, good) = (at, at, 0., None);
                    continue;
                }
            }
            if self.breaks(i) {
                good = Some(i + 1);
            }
            i += 1;
        }
        out.push(end(from, g.len()));
        if self.clamp > 0 && out.len() > self.clamp {
            out.truncate(self.clamp);
            let last = out.last_mut().unwrap();
            *last = end(last.0, g.len()); // too long, so dots end it
        }
        out
    }

    fn room_of(&self, from: usize, to: usize) -> Room {
        let mut r = self.rooms[0];
        let mut last = u16::MAX;
        for g in &self.glyphs[from..to] {
            if g.piece != last {
                last = g.piece;
                let o = self.rooms[last as usize + 1];
                r = Room { up: r.up.max(o.up), down: r.down.max(o.down) };
            }
        }
        r
    }

    /// Width and height when there is this much room.
    pub fn measure(&self, wide: f32) -> (f32, f32) {
        if self.glyphs.is_empty() {
            return (0., 0.);
        }
        let lines = self.split(wide.max(self.least.min(wide)));
        let tall = lines.iter().map(|l| self.room_of(l.0, l.1)).map(|r| r.up + r.down).sum();
        (lines.iter().map(|l| if self.clamp > 0 { l.2.min(wide) } else { l.2 }).fold(0., f32::max), tall)
    }
    pub fn least(&self) -> f32 {
        self.least
    }
    pub fn first_base(&self) -> f32 {
        self.rooms.first().map_or(0., |_| self.room_of(0, self.glyphs.len()).up)
    }

    /// Settles the lines for a box of this width.
    pub fn place(&mut self, wide: f32) {
        if self.glyphs.is_empty() {
            return self.lines.clear();
        }
        let mut lines = self.split(wide);
        if self.balance && lines.len() > 1 {
            let (mut low, mut high) = (wide / 2., wide);
            for _ in 0..8 {
                let mid = (low + high) / 2.;
                if self.split(mid).len() > lines.len() { low = mid } else { high = mid }
            }
            lines = self.split(high);
        }
        let mut top = 0.;
        self.lines = lines
            .into_iter()
            .map(|(from, mut to, mut w)| {
                let r = self.room_of(from, to);
                let mut cut = false;
                if let Some(dots) = self.cut.filter(|_| w > wide + 0.5) {
                    cut = true;
                    while to > from && w + dots.wide > wide {
                        to -= 1;
                        w -= self.glyphs[to].wide;
                    }
                }
                let x = if cut || w > wide { 0. } else { match self.side { Side::Start => 0., Side::Middle => (wide - w) / 2., Side::End => wide - w } };
                top += r.up + r.down;
                Line { from, to, x, base: top - r.down, cut }
            })
            .collect();
        if self.clamp == 0 && self.lines.last().is_some_and(|l| !l.cut) {
            self.cut = None;
        }
    }
}
