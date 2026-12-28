//! Draws the pages without a browser: the same elements and the same style sheet as the web pages, laid out and painted here.
//! It only knows what those pages use. Nothing in here depends on Windows except system.rs.
pub mod css;
mod flow;
mod letters;
mod paint;
pub mod slate;
pub mod style;
mod system;

use css::{Decl, Part, Sheet, Text, Tree};
use letters::{Fonts, Run};
pub use paint::Canvas;
use std::rc::Rc;
use style::{Around, Letters, Show, Style};

pub const TOP: usize = 0;

/// A rectangle of whole pixels: left, top, right, bottom.
#[derive(Clone, Copy, PartialEq, Debug, Default, Hash)]
pub struct Area {
    pub l: i32,
    pub t: i32,
    pub r: i32,
    pub b: i32,
}

impl Area {
    pub fn cut(self, o: Area) -> Area {
        Area { l: self.l.max(o.l), t: self.t.max(o.t), r: self.r.min(o.r), b: self.b.min(o.b) }
    }
    pub fn with(self, o: Area) -> Area {
        if self.empty() {
            o
        } else if o.empty() {
            self
        } else {
            Area { l: self.l.min(o.l), t: self.t.min(o.t), r: self.r.max(o.r), b: self.b.max(o.b) }
        }
    }
    pub fn empty(self) -> bool {
        self.l >= self.r || self.t >= self.b
    }
    pub fn size(self) -> i64 {
        if self.empty() { 0 } else { (self.r - self.l) as i64 * (self.b - self.t) as i64 }
    }
}

/// Left, top, width and height on the screen, in pixels.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Default)]
struct Node {
    tag: Text2,
    text: Text, // of a piece of text
    attrs: Vec<(Text, Text)>,
    classes: Vec<Text>,
    own: Vec<Decl>, // from its style attribute
    up: Option<usize>,
    kids: Vec<usize>,
    around: [Option<usize>; 2], // ::before and ::after
    style: Option<Box<Style>>,
    hidden: bool,
    // The boxes that the layout sees, and text that stands between them.
    boxes: Vec<usize>,
    between: Vec<usize>,
    run: Option<Box<Run>>,
    in_run: Option<usize>, // whose run this element's text is in
    flow: flow::Flow,
    // Where it ended up.
    at: Place,
    inner: (f32, f32), // the size inside, for lengths that depend on it
    asked: bool,       // whether anything in it depends on that size
    scroll: (f32, f32),
    long: (f32, f32), // how far it can be scrolled
    clip: Area,
    ink: Area,
    all: Area, // with everything in it
    stamp: u64,
    turn: u32, // goes up when it has to be painted again
    drawing: Option<Box<paint::Drawing>>,
    slate: Option<Box<slate::Slate>>,
}

type Text2 = &'static str;

/// Names of elements are few, so they are kept as plain words.
fn tag(name: &str) -> Text2 {
    const TAGS: [&str; 36] = [
        "html", "body", "main", "header", "section", "nav", "div", "span", "b", "i", "u", "em", "small", "p", "h1", "h2", "button", "svg", "g", "path", "text", "circle", "rect", "line", "output", "label", "input", "ol", "li", "br",
        "a", "dialog", "strong", "canvas", "s", "form",
    ];
    TAGS.iter().find(|t| **t == name).copied().unwrap_or("div")
}
const TEXT: Text2 = "#text";
const PART: Text2 = "#part"; // ::before or ::after
const RUN: Text2 = "#run"; // text among boxes

/// A page as written, before it is put into the document.
pub struct Written {
    tag: Text2,
    text: String,
    attrs: Vec<(String, String)>,
    kids: Vec<Written>,
}

impl Default for Doc {
    fn default() -> Doc {
        Doc::new("")
    }
}

pub struct Doc {
    nodes: Vec<Node>,
    free: Vec<usize>,
    sheet: Rc<Sheet>,
    fonts: Fonts,
    pub size: (f32, f32), // of the window, in screen pixels
    pub scale: f32,       // screen pixels for each pixel of the pages
    restyle: Vec<(usize, bool)>, // elements, and whether everything in them has to be looked at again
    reflow: bool,
    moved: bool,
    last: Vec<Area>,
    whole: bool,
}

impl Tree for Doc {
    fn tag(&self, n: usize) -> &str {
        self.nodes[n].tag
    }
    fn attr(&self, n: usize, name: &str) -> Option<&str> {
        self.nodes[n].attrs.iter().find(|a| *a.0 == *name).map(|a| &*a.1)
    }
    fn has_class(&self, n: usize, class: &str) -> bool {
        self.nodes[n].classes.iter().any(|c| **c == *class)
    }
    fn parent(&self, n: usize) -> Option<usize> {
        self.nodes[n].up
    }
    fn elements(&self, n: usize) -> Vec<usize> {
        self.nodes[n].kids.iter().copied().filter(|&k| self.nodes[k].tag != TEXT).collect()
    }
    fn is_empty(&self, n: usize) -> bool {
        self.nodes[n].kids.is_empty()
    }
}

/// Reads the little HTML that the pages write.
pub fn read(html: &str) -> Vec<Written> {
    let mut open: Vec<Written> = vec![Written { tag: "", text: String::new(), attrs: vec![], kids: vec![] }];
    let mut rest = html;
    let close = |open: &mut Vec<Written>| {
        if open.len() > 1 {
            let w = open.pop().unwrap();
            open.last_mut().unwrap().kids.push(w);
        }
    };
    while !rest.is_empty() {
        let at = rest.find('<').unwrap_or(rest.len());
        if at > 0 {
            open.last_mut().unwrap().kids.push(Written { tag: TEXT, text: plain(&rest[..at]), attrs: vec![], kids: vec![] });
            rest = &rest[at..];
            continue;
        }
        if let Some(r) = rest.strip_prefix("</") {
            close(&mut open);
            rest = r.split_once('>').map_or("", |r| r.1);
            continue;
        }
        let end = rest.find([' ', '>', '/']).unwrap_or(rest.len());
        let mut w = Written { tag: tag(&rest[1..end]), text: String::new(), attrs: vec![], kids: vec![] };
        rest = &rest[end..];
        let mut done = w.tag == "br" || w.tag == "input";
        loop {
            rest = rest.trim_start();
            if let Some(r) = rest.strip_prefix('>') {
                rest = r;
                break;
            }
            if let Some(r) = rest.strip_prefix('/') {
                (rest, done) = (r, true);
                continue;
            }
            let end = rest.find(['=', ' ', '>', '/']).unwrap_or(rest.len());
            if end == 0 || rest.is_empty() {
                break;
            }
            let name = rest[..end].to_string();
            rest = &rest[end..];
            let mut value = String::new();
            if let Some(r) = rest.strip_prefix("=\"") {
                let (v, r) = r.split_once('"').unwrap_or((r, ""));
                (value, rest) = (plain(v), r);
            }
            w.attrs.push((name, value));
        }
        if w.tag == "br" {
            (w.tag, w.text) = (TEXT, letters::BREAK.to_string());
        }
        open.push(w);
        if done {
            close(&mut open);
        }
    }
    while open.len() > 1 {
        close(&mut open);
    }
    open.pop().unwrap().kids
}

fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out += &rest[..at];
        rest = &rest[at..];
        let (c, n) = match rest.find(';').filter(|&e| e < 9) {
            Some(e) => {
                let c = match &rest[1..e] {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    x => x.strip_prefix('#').and_then(|n| char::from_u32(n.parse().ok()?)),
                };
                (c.unwrap_or('&'), if c.is_some() { e + 1 } else { 1 })
            }
            None => ('&', 1),
        };
        out.push(c);
        rest = &rest[n..];
    }
    out + rest
}

pub fn esc(s: &str) -> String {
    s.replace('&', "&#38;").replace('<', "&#60;").replace('>', "&#62;").replace('"', "&#34;")
}

/// Attributes that only say how a drawing looks inside, which no rule asks about.
fn quiet(name: &str) -> bool {
    matches!(name, "d" | "transform" | "x" | "y" | "cx" | "cy" | "r" | "x1" | "y1" | "x2" | "y2" | "width" | "height" | "viewBox" | "aria-label" | "role")
}
fn paints(name: &str) -> bool {
    matches!(name, "fill" | "stroke" | "stroke-width" | "stroke-linejoin" | "stroke-linecap" | "stroke-dasharray" | "fill-opacity" | "stroke-opacity" | "fill-rule" | "opacity" | "font-size" | "font-weight" | "text-anchor")
}

impl Doc {
    /// `css` is the pages' style sheet.
    pub fn new(css: &str) -> Doc {
        let sheet = Rc::new(Sheet::read(css));
        let fonts = Fonts::new(&sheet.faces);
        let top = Node { tag: "html", ..Default::default() };
        Doc { nodes: vec![top], free: vec![], sheet, fonts, size: (0., 0.), scale: 1., restyle: vec![(TOP, true)], reflow: true, moved: true, last: vec![], whole: true }
    }

    /* ---------- changing it ---------- */

    fn add(&mut self, n: Node) -> usize {
        match self.free.pop() {
            Some(i) => {
                self.nodes[i] = n;
                i
            }
            None => {
                self.nodes.push(n);
                self.nodes.len() - 1
            }
        }
    }

    fn drop(&mut self, n: usize) {
        let mut node = std::mem::take(&mut self.nodes[n]);
        if !node.all.empty() {
            self.last.push(node.all);
        }
        for k in node.kids.drain(..).chain(node.between.drain(..)).chain(node.around.into_iter().flatten()) {
            self.drop(k);
        }
        self.free.push(n);
    }

    fn insert(&mut self, w: Written, up: usize) -> usize {
        let n = self.add(Node { tag: w.tag, text: w.text.into(), up: Some(up), ..Default::default() });
        for (k, v) in w.attrs {
            self.store(n, &k, &v);
        }
        let kids = w.kids.into_iter().map(|k| self.insert(k, n)).collect();
        self.nodes[n].kids = kids;
        n
    }

    fn store(&mut self, n: usize, name: &str, value: &str) {
        let node = &mut self.nodes[n];
        match name {
            "class" => node.classes = value.split_whitespace().map(Into::into).collect(),
            "style" => node.own = css::decls(value),
            _ => {}
        }
        match node.attrs.iter_mut().find(|a| *a.0 == *name) {
            Some(a) => a.1 = value.into(),
            None => node.attrs.push((name.into(), value.into())),
        }
    }

    pub fn add_to(&mut self, up: usize, html: &str) -> Vec<usize> {
        let new: Vec<usize> = read(html).into_iter().map(|w| self.insert(w, up)).collect();
        self.nodes[up].kids.extend(&new);
        self.restyle.push((up, true));
        new
    }

    /// For rules that ask what is deeper in an element than the change was.
    pub fn look_again(&mut self, n: usize) {
        self.restyle.push((n, false));
    }
    pub fn remove(&mut self, n: usize) {
        self.leave(n);
        self.drop(n);
    }
    fn leave(&mut self, n: usize) {
        if let Some(up) = self.nodes[n].up.take() {
            self.nodes[up].kids.retain(|k| *k != n);
            self.restyle.push((up, true));
            self.reflow = true;
        }
    }
    /// Puts an element at the end of another one.
    pub fn move_to(&mut self, n: usize, up: usize) {
        self.leave(n);
        self.nodes[n].up = Some(up);
        self.nodes[up].kids.push(n);
        self.restyle.push((up, true));
    }

    /// Puts new contents in an element, but touches only the texts and attributes that differ.
    pub fn swap(&mut self, n: usize, html: &str) {
        self.blend(n, read(html));
    }

    fn blend(&mut self, n: usize, new: Vec<Written>) {
        let old = std::mem::take(&mut self.nodes[n].kids);
        let mut kids = Vec::with_capacity(new.len());
        let mut changed = old.len() != new.len();
        let mut old = old.into_iter();
        for w in new {
            let Some(k) = old.next() else {
                kids.push(self.insert(w, n));
                continue;
            };
            if self.nodes[k].tag != w.tag {
                self.drop(k);
                kids.push(self.insert(w, n));
                changed = true;
                continue;
            }
            kids.push(k);
            if w.tag == TEXT {
                self.write_piece(k, &w.text);
                continue;
            }
            for (name, value) in &w.attrs {
                self.set(k, name, value);
            }
            if self.nodes[k].attrs.len() > w.attrs.len() {
                let gone: Vec<Text> = self.nodes[k].attrs.iter().filter(|a| !w.attrs.iter().any(|b| *b.0 == *a.0)).map(|a| a.0.clone()).collect();
                gone.iter().for_each(|g| self.unset(k, g));
            }
            self.blend(k, w.kids);
        }
        old.collect::<Vec<_>>().into_iter().for_each(|k| self.drop(k));
        self.nodes[n].kids = kids;
        if changed {
            self.reflow = true;
            self.restyle.push((n, true));
        }
    }

    fn write_piece(&mut self, k: usize, text: &str) {
        if *self.nodes[k].text == *text {
            return;
        }
        self.nodes[k].text = text.into();
        self.retext(k);
    }

    /// The text of this piece is new, so its line has to be put together again.
    fn retext(&mut self, k: usize) {
        self.moved = true;
        match self.nodes[k].in_run {
            Some(r) => {
                if self.make_run(r) {
                    self.unsettle(r);
                }
                self.nodes[r].turn += 1;
            }
            None => self.redraw(k),
        }
    }

    /// Something in a drawing changed.
    fn redraw(&mut self, n: usize) {
        self.moved = true;
        let mut up = Some(n);
        while let Some(p) = up {
            if self.nodes[p].tag == "svg" {
                if let Some(d) = &mut self.nodes[p].drawing {
                    d.old = true;
                }
                break;
            }
            up = self.nodes[p].up;
        }
    }

    pub fn set(&mut self, n: usize, name: &str, value: &str) {
        if self.attr(n, name) == Some(value) {
            return;
        }
        self.store(n, name, value);
        self.changed(n, name);
    }
    pub fn unset(&mut self, n: usize, name: &str) {
        let node = &mut self.nodes[n];
        let before = node.attrs.len();
        node.attrs.retain(|a| *a.0 != *name);
        if node.attrs.len() < before {
            match name {
                "class" => node.classes.clear(),
                "style" => node.own.clear(),
                _ => {}
            }
            self.changed(n, name);
        }
    }
    fn changed(&mut self, n: usize, name: &str) {
        if quiet(name) {
            return self.redraw(n);
        }
        if name == "style" || paints(name) {
            return self.restyle.push((n, false));
        }
        // Rules look at elements beside and around this one too.
        self.restyle.push((self.nodes[n].up.unwrap_or(n), true));
    }
    pub fn flag(&mut self, n: usize, name: &str, on: bool) {
        if on { self.set(n, name, "") } else { self.unset(n, name) }
    }
    pub fn class(&mut self, n: usize, class: &str, on: bool) {
        if self.has_class(n, class) != on {
            let mut list: Vec<&str> = self.nodes[n].classes.iter().map(|c| &**c).filter(|c| *c != class).collect();
            if on {
                list.push(class);
            }
            let list = list.join(" ");
            self.set(n, "class", &list);
        }
    }
    /// One of the lengths in the style attribute.
    pub fn put(&mut self, n: usize, name: &str, value: &str) {
        let mut own = self.nodes[n].own.clone();
        own.retain(|d| *d.name != *name);
        if !value.is_empty() {
            own.push(Decl { name: name.into(), value: value.into(), important: false });
        }
        let text: Vec<String> = own.iter().map(|d| format!("{}:{}", d.name, d.value)).collect();
        self.set(n, "style", &text.join(";"));
    }
    pub fn write(&mut self, n: usize, text: &str) {
        match self.nodes[n].kids[..] {
            [k] if self.nodes[k].tag == TEXT => self.write_piece(k, text),
            _ => self.swap(n, &esc(text)),
        }
    }

    pub fn find(&self, from: usize, test: impl Fn(&Doc, usize) -> bool + Copy) -> Vec<usize> {
        let mut out = vec![];
        for &k in &self.nodes[from].kids {
            if self.nodes[k].tag != TEXT {
                if test(self, k) {
                    out.push(k);
                }
                out.extend(self.find(k, test));
            }
        }
        out
    }
    pub fn by_class(&self, from: usize, class: &str) -> Option<usize> {
        self.find(from, |d, n| d.has_class(n, class)).first().copied()
    }
    pub fn by_id(&self, id: &str) -> Option<usize> {
        self.find(TOP, |d, n| d.attr(n, "id") == Some(id)).first().copied()
    }
    pub fn kids(&self, n: usize) -> Vec<usize> {
        self.elements(n)
    }
    /// All the text in an element.
    pub fn says(&self, n: usize) -> String {
        self.nodes[n].kids.iter().map(|&k| if self.nodes[k].tag == TEXT { self.nodes[k].text.to_string() } else { self.says(k) }).collect()
    }
    pub fn name(&self, n: usize) -> &str {
        self.nodes[n].tag
    }
    pub fn value(&self, n: usize, name: &str) -> Option<&str> {
        self.attr(n, name)
    }
    pub fn above(&self, n: usize) -> Option<usize> {
        self.nodes[n].up
    }
    pub fn within(&self, n: usize, of: usize) -> bool {
        n == of || self.nodes[n].up.is_some_and(|u| self.within(u, of))
    }
    /// Where things are on the screen, before anything is painted.
    pub fn measure(&mut self) {
        let mut spots = vec![];
        self.spread(TOP, (0., 0.), self.screen(), 1, &mut spots);
        self.last.extend(spots);
        self.moved = true;
    }
    fn screen(&self) -> Area {
        Area { l: 0, t: 0, r: self.size.0 as i32, b: self.size.1 as i32 }
    }
    pub fn place(&self, n: usize) -> Place {
        self.nodes[n].at
    }
    /// The size between the edges, in the units of the pages at this place.
    pub fn inside(&self, n: usize) -> (f32, f32) {
        let node = &self.nodes[n];
        let (z, (w, h)) = (node.style.as_ref().map_or(1., |s| s.zoom), node.flow.inside());
        (w / z, h / z)
    }
    /// The height with its edges, in screen pixels, as soon as things are settled.
    pub fn tall(&self, n: usize) -> f32 {
        self.nodes[n].flow.tall()
    }
    pub fn long(&self, n: usize) -> (f32, f32) {
        self.nodes[n].long
    }
    pub fn scroll(&self, n: usize) -> (f32, f32) {
        self.nodes[n].scroll
    }
    pub fn scroll_to(&mut self, n: usize, x: f32, y: f32) {
        let long = self.nodes[n].long;
        let to = (x.min(long.0).max(0.).round(), y.min(long.1).max(0.).round());
        if self.nodes[n].scroll != to {
            self.nodes[n].scroll = to;
            self.moved = true;
        }
    }
    /// The width with its edges, in screen pixels, as soon as things are settled.
    pub fn wide(&self, n: usize) -> f32 {
        self.nodes[n].flow.long()
    }
    /// The nearest thing around this one that scrolls and has more than it shows.
    pub fn scroller(&self, n: usize) -> Option<usize> {
        let node = &self.nodes[n];
        let on = node.style.as_ref().map_or((false, false), |s| s.scrolls);
        if on.0 && node.long.0 > 0. || on.1 && node.long.1 > 0. { Some(n) } else { self.scroller(node.up?) }
    }
    pub fn repaint(&mut self) {
        self.whole = true;
    }
    pub fn resize(&mut self, size: (f32, f32), scale: f32) {
        if (self.size, self.scale) != (size, scale) {
            (self.size, self.scale) = (size, scale);
            self.restyle.push((TOP, true));
            (self.reflow, self.whole) = (true, true);
            self.fonts.forget();
        }
    }

    /// The innermost element at a spot.
    pub fn hit(&self, x: f32, y: f32) -> Option<usize> {
        self.hit_in(TOP, x, y)
    }
    fn hit_in(&self, n: usize, x: f32, y: f32) -> Option<usize> {
        let node = &self.nodes[n];
        let a = node.all;
        if (x as i32) < a.l || x as i32 >= a.r || (y as i32) < a.t || y as i32 >= a.b {
            return None;
        }
        if let Some(k) = self.stack(n).into_iter().rev().find_map(|k| self.hit_in(k, x, y)) {
            return Some(k);
        }
        let p = node.at;
        let mine = x >= p.x && x < p.x + p.w && y >= p.y && y < p.y + p.h && node.clip.cut(Area { l: x as i32, t: y as i32, r: x as i32 + 1, b: y as i32 + 1 }).size() > 0;
        (mine && node.tag != PART && node.tag != RUN && node.style.as_ref().is_some_and(|s| s.letters.seen && s.letters.touch)).then_some(n)
    }

    /* ---------- working out how it looks ---------- */

    /// The boxes in the order they are painted.
    fn stack(&self, n: usize) -> Vec<usize> {
        let mut list = self.nodes[n].boxes.clone();
        let key = |&k: &usize| self.nodes[k].style.as_ref().map_or((0, false), |s| (s.z, s.layout.position != taffy::Position::Static));
        if list.iter().any(|k| key(k) != (0, false)) {
            list.sort_by_key(key);
        }
        list
    }

    fn holder(&self, n: usize, name: Option<&str>) -> Option<usize> {
        let mut up = self.nodes[n].up;
        while let Some(p) = up {
            if let Some(c) = self.nodes[p].style.as_ref().and_then(|s| s.container.as_ref())
                && name.is_none_or(|n| **c == *n)
            {
                return Some(p);
            }
            up = self.nodes[p].up;
        }
        None
    }

    fn compute(&mut self, n: usize, part: Part) -> Style {
        let screen = (self.size.0 / self.scale, self.size.1 / self.scale);
        let sheet = self.sheet.clone();
        let mut keys: Vec<&str> = vec![self.nodes[n].tag];
        keys.extend(self.nodes[n].classes.iter().map(|c| &**c));
        keys.extend(self.attr(n, "id"));
        let mut held = None;
        let paint: Vec<Decl> = if part == Part::Itself && self.nodes[n].attrs.iter().any(|a| paints(&a.0)) {
            self.nodes[n].attrs.iter().filter(|a| paints(&a.0)).map(|a| Decl { name: a.0.clone(), value: a.1.clone(), important: false }).collect()
        } else {
            vec![]
        };
        let mut list: Vec<&Decl> = paint.iter().collect();
        for r in sheet.matching(self, n, &keys, part) {
            if !r.media.iter().all(|l| l.holds(screen)) {
                continue;
            }
            if let Some((name, limits)) = &r.container {
                // An element's own rules look at what it is in, and those of ::before at the element.
                let from = if part == Part::Itself { self.holder(n, name.as_deref()) } else { self.nodes[n].style.as_ref().and_then(|s| s.container.as_ref()).map(|_| n).or_else(|| self.holder(n, name.as_deref())) };
                let Some(c) = from else { continue };
                held = Some(c);
                if !limits.iter().all(|l| l.holds(self.inside(c))) {
                    continue;
                }
            }
            list.extend(&r.decls);
        }
        if part == Part::Itself {
            list.extend(&self.nodes[n].own);
        }
        let near = if part == Part::Itself { self.holder(n, None) } else { None };
        let mut up = if part == Part::Itself { self.nodes[n].up } else { Some(n) };
        let parent = up.and_then(|p| self.nodes[p].style.as_deref());
        // Boxes in a group without a box of its own belong to the grid around it.
        while let Some(p) = up.filter(|&p| self.nodes[p].style.as_ref().is_some_and(|s| s.show == Show::Contents)) {
            up = self.nodes[p].up;
        }
        let areas = up.and_then(|p| self.nodes[p].style.as_ref()).map(|s| s.areas.clone());
        let a = Around { parent, screen, container: near.map_or((screen.0 * self.scale, screen.1 * self.scale), |c| self.nodes[c].inner), areas: areas.as_deref() };
        let mut s = Style::new(if part == Part::Itself { self.nodes[n].tag } else { "" }, &list, &a);
        if n == TOP && part == Part::Itself {
            s.zoom *= self.scale;
        }
        if self.nodes[n].tag == "svg" && part == Part::Itself {
            if s.show == Show::Inline {
                s.show = Show::Block;
            }
        }
        let asks = list.iter().any(|d| d.value.contains("cq")) || held.is_some() || s.vars.values().any(|v| v.contains("cq"));
        if asks && let Some(c) = held.or(near) {
            self.nodes[c].asked = true;
        }
        s
    }

    fn view_box(&self, n: usize) -> Option<[f32; 4]> {
        let v: Vec<f32> = self.attr(n, "viewBox")?.split_whitespace().filter_map(|w| w.parse().ok()).collect();
        v.try_into().ok()
    }

    /// Looks up the style of an element again, and of those in it if that is asked for or if they take something from it.
    fn look(&mut self, n: usize, all: bool) {
        if self.nodes[n].tag == TEXT {
            return;
        }
        let new = self.compute(n, Part::Itself);
        let old = self.nodes[n].style.take();
        let (mut down, mut boxes) = (all, false);
        match old {
            Some(old) if *old == new => {}
            old => {
                let hand = |s: &Style| (s.letters.clone(), s.vars.clone(), s.zoom);
                let shape = |s: &Style| (s.show, s.order, s.areas.clone());
                down |= old.as_ref().is_none_or(|o| hand(o) != hand(&new) || o.areas != new.areas);
                boxes = old.as_ref().is_none_or(|o| shape(o) != shape(&new) || (o.layout.position != new.layout.position && self.nodes[n].tag != "svg"));
                let same = old.as_ref().is_some_and(|o| o.layout == new.layout);
                if self.in_drawing(n) {
                    self.redraw(n);
                } else {
                    self.nodes[n].turn += 1;
                    if !same || boxes {
                        self.unsettle(n);
                    }
                }
                self.moved = true;
            }
        }
        let hidden = new.show == Show::None;
        let was = std::mem::replace(&mut self.nodes[n].hidden, hidden);
        self.nodes[n].style = Some(Box::new(new));
        if hidden && !was {
            self.vanish(n);
        }
        let all = all || was && !hidden; // what is in it wasn't kept up to date
        down = (down || all) && !hidden;
        if self.nodes[n].style.as_ref().unwrap().show == Show::None && !boxes {
            return; // what is in it is looked at when it is shown
        }
        if self.nodes[n].style.as_ref().unwrap().show != Show::None && (all || down || boxes) && !self.in_drawing(n) {
            for (i, part) in [Part::Before, Part::After].into_iter().enumerate() {
                let s = self.compute(n, part);
                let there = self.nodes[n].around[i];
                if s.content.is_none() || s.show == Show::None {
                    if let Some(p) = there {
                        self.drop(p);
                        self.nodes[n].around[i] = None;
                        boxes = true;
                    }
                    continue;
                }
                let p = there.unwrap_or_else(|| {
                    boxes = true;
                    self.add(Node { tag: PART, up: Some(n), ..Default::default() })
                });
                self.nodes[n].around[i] = Some(p);
                let old = self.nodes[p].style.take();
                if old.as_ref().is_none_or(|o| **o != s) {
                    boxes |= old.as_ref().is_none_or(|o| (o.show, o.order, o.layout.position, &o.content) != (s.show, s.order, s.layout.position, &s.content));
                    self.nodes[p].text = s.content.clone().unwrap();
                    self.nodes[p].turn += 1;
                    self.unsettle(p);
                }
                self.nodes[p].style = Some(Box::new(s));
            }
        }
        if boxes {
            // The box around it holds the list that this one is in.
            let mut up = Some(n);
            while let Some(p) = up {
                self.nodes[p].boxes.clear();
                self.nodes[p].flow.stale = true;
                if p != n && self.nodes[p].style.as_ref().is_some_and(|s| s.show != Show::Contents && s.show != Show::Inline) {
                    break;
                }
                up = self.nodes[p].up;
            }
            self.unsettle(n);
        }
        if down {
            // Letters that look different may need other room.
            if let Some(r) = self.nodes[n].in_run.or(self.nodes[n].run.is_some().then_some(n)) {
                self.nodes[r].flow.stale = true;
            }
            self.nodes[n].flow.stale = true;
            // Without a box of its own, its parts are listed further up.
            let mut at = n;
            while self.nodes[at].style.as_ref().is_some_and(|s| matches!(s.show, Show::Contents | Show::Inline))
                && let Some(up) = self.nodes[at].up
            {
                self.nodes[up].flow.stale = true;
                at = up;
            }
            for k in self.nodes[n].kids.clone() {
                self.look(k, all);
            }
        }
    }

    /// Has the place where this was painted again.
    fn vanish(&mut self, n: usize) {
        let node = &mut self.nodes[n];
        (node.stamp, node.ink) = (0, Area::default());
        self.last.push(std::mem::take(&mut node.all));
        for k in std::mem::take(&mut self.nodes[n].boxes) {
            self.vanish(k);
        }
        self.nodes[n].flow.stale = true;
    }

    fn in_drawing(&self, n: usize) -> bool {
        let mut up = self.nodes[n].up;
        while let Some(p) = up {
            if self.nodes[p].tag == "svg" {
                return true;
            }
            up = self.nodes[p].up;
        }
        false
    }

    /// Forgets what the layout worked out for this box and those around it.
    fn unsettle(&mut self, n: usize) {
        self.reflow = true;
        let mut up = Some(n);
        while let Some(p) = up {
            self.nodes[p].flow.cache.clear();
            up = self.nodes[p].up;
        }
    }

    /// Lists the boxes in an element, with text that stands between them in boxes of its own.
    fn boxed(&mut self, n: usize) {
        for b in std::mem::take(&mut self.nodes[n].between) {
            self.drop(b);
        }
        let mut up = Some(n);
        while let Some(p) = up {
            self.nodes[p].flow.cache.clear();
            up = self.nodes[p].up;
        }
        self.nodes[n].flow.stale = false;
        self.nodes[n].run = None;
        self.nodes[n].boxes.clear();
        if self.nodes[n].tag == "svg" {
            return;
        }
        // The text and boxes in order, with the insides of elements that have no box.
        let mut list = vec![];
        self.gather(n, n, &mut list);
        let button = self.nodes[n].style.as_ref().is_some_and(|s| s.button);
        let blocky = self.nodes[n].style.as_ref().is_some_and(|s| matches!(s.show, Show::Flex | Show::Grid)) && !button;
        let has_box = list.iter().any(|&(_, b)| b);
        let mut boxes: Vec<usize> = vec![];
        let mut text: Vec<usize> = vec![];
        if !has_box && !blocky && !button {
            self.nodes[n].run = Some(Box::new(Run { pieces: list.iter().map(|l| l.0).collect(), ..Default::default() }));
            list.iter().for_each(|l| self.nodes[l.0].in_run = Some(n));
            self.make_run(n);
        } else {
            let end = |d: &mut Doc, text: &mut Vec<usize>, boxes: &mut Vec<usize>| {
                let pieces = std::mem::take(text);
                if pieces.iter().all(|&t| d.nodes[t].text.trim().is_empty()) {
                    return;
                }
                let l = d.nodes[n].style.as_ref().unwrap();
                let plain = Style { letters: Letters { ..l.letters.clone() }, vars: l.vars.clone(), zoom: l.zoom, show: Show::Block, ..Style::new("div", &[], &Around { parent: None, screen: (0., 0.), container: (0., 0.), areas: None }) };
                let r = d.add(Node { tag: RUN, up: Some(n), style: Some(Box::new(plain)), ..Default::default() });
                pieces.iter().for_each(|&t| d.nodes[t].in_run = Some(r));
                d.nodes[r].run = Some(Box::new(Run { pieces, ..Default::default() }));
                d.make_run(r);
                d.nodes[n].between.push(r);
                boxes.push(r);
            };
            for (k, is_box) in list {
                if is_box {
                    if self.nodes[k].style.as_ref().is_some_and(|s| !s.layout.position.is_out_of_flow()) {
                        end(self, &mut text, &mut boxes);
                    }
                    boxes.push(k);
                } else {
                    text.push(k);
                }
            }
            end(self, &mut text, &mut boxes);
        }
        if boxes.iter().any(|&b| self.nodes[b].style.as_ref().unwrap().order != 0) {
            boxes.sort_by_key(|&b| self.nodes[b].style.as_ref().unwrap().order);
        }
        for &b in &boxes {
            if self.nodes[b].boxes.is_empty() || self.nodes[b].flow.stale {
                if self.nodes[b].tag != RUN {
                    self.boxed(b);
                }
            }
        }
        self.nodes[n].boxes = boxes;
    }

    fn gather(&self, n: usize, top: usize, out: &mut Vec<(usize, bool)>) {
        let node = &self.nodes[n];
        let blocky = self.nodes[top].style.as_ref().is_some_and(|s| matches!(s.show, Show::Flex | Show::Grid) && !s.button);
        if node.tag == PART {
            if !node.text.is_empty() {
                out.push((n, false));
            }
            return;
        }
        for k in node.around[0].into_iter().chain(node.kids.iter().copied()).chain(node.around[1]) {
            let kid = &self.nodes[k];
            if kid.tag == TEXT {
                out.push((k, false));
                continue;
            }
            let Some(s) = &kid.style else { continue };
            match s.show {
                Show::None => {}
                Show::Contents => self.gather(k, top, out),
                Show::Inline if !blocky && !s.layout.position.is_out_of_flow() => {
                    if kid.tag == PART { out.push((k, false)) } else { self.gather(k, top, out) }
                }
                _ => out.push((k, true)),
            }
        }
    }

    /// Puts the letters of a stretch of text together again. Says whether it may need other room.
    fn make_run(&mut self, n: usize) -> bool {
        let Some(mut run) = self.nodes[n].run.take() else { return false };
        self.nodes[n].flow.stale = false;
        let pieces = std::mem::take(&mut run.pieces);
        let list: Vec<(usize, &Style, &str)> = pieces
            .iter()
            .map(|&p| {
                let whose = if self.nodes[p].tag == PART { p } else { self.nodes[p].up.unwrap() };
                (p, self.nodes[whose].style.as_deref().unwrap(), &*self.nodes[p].text)
            })
            .collect();
        let own = self.nodes[n].style.as_deref().unwrap();
        // The dots belong to the box that hides what is too long, which can be the one around this text.
        let cuts = |s: &Style| s.ellipsis && s.hides;
        let changed = run.set(&self.fonts, own, &list, cuts(own) || self.nodes[n].tag == RUN && self.nodes[n].up.is_some_and(|u| cuts(self.nodes[u].style.as_ref().unwrap())));
        let wide = self.nodes[n].flow.wide;
        if !changed {
            run.place(wide);
        }
        self.nodes[n].run = Some(run);
        changed
    }

    /// Brings styles and places up to date after changes.
    pub fn settle(&mut self) {
        for _ in 0..4 {
            let list = std::mem::take(&mut self.restyle);
            if !list.is_empty() {
                let mut done: Vec<usize> = vec![];
                // Those that look at everything inside them first, so that nothing is done twice.
                let mut sorted: Vec<(usize, bool)> = list;
                sorted.sort_by_key(|&(n, all)| (!all, n));
                sorted.dedup();
                for &(n, all) in &sorted {
                    let mut up = Some(n);
                    let mut skip = false;
                    while let Some(p) = up {
                        skip |= done.contains(&p) || (p != n && sorted.iter().any(|&(o, a)| a && o == p));
                        up = self.nodes[p].up;
                    }
                    // An element that is gone, or that is in one that is hidden, needs nothing.
                    if skip || (n != TOP && self.nodes[n].up.is_none()) || self.nodes[n].up.is_some_and(|u| self.nodes[u].style.is_none()) {
                        continue;
                    }
                    self.look(n, all);
                    if all {
                        done.push(n);
                    }
                }
            }
            if !self.reflow {
                break;
            }
            self.reflow = false;
            self.moved = true;
            self.refresh(TOP);
            self.flow();
            if !self.containers(TOP) {
                break;
            }
        }
    }

    /// Lists boxes and letters again where that is needed.
    fn refresh(&mut self, n: usize) {
        if self.nodes[n].flow.stale || n == TOP && self.nodes[n].boxes.is_empty() {
            if self.nodes[n].tag == RUN {
                let up = self.nodes[n].up.unwrap();
                let l = self.nodes[up].style.as_ref().unwrap().letters.clone();
                self.nodes[n].style.as_mut().unwrap().letters = l;
                self.make_run(n);
            } else {
                self.boxed(n);
            }
        }
        for k in self.nodes[n].boxes.clone() {
            self.refresh(k);
        }
    }

    /// Finds elements whose size changed while something in them depends on that size.
    fn containers(&mut self, n: usize) -> bool {
        let mut any = false;
        for k in self.nodes[n].boxes.clone() {
            let node = &mut self.nodes[k];
            if node.style.as_ref().is_some_and(|s| s.container.is_some()) {
                let now = node.flow.inside();
                let was = std::mem::replace(&mut node.inner, now);
                if node.asked && ((was.0 - now.0).abs() > 0.1 || (was.1 - now.1).abs() > 0.1) {
                    self.restyle.push((k, true));
                    any = true;
                }
            }
            any |= self.containers(k);
        }
        any
    }

    /// Paints what changed since the last time, and says where.
    pub fn draw(&mut self, to: &mut Canvas) -> Vec<Area> {
        self.settle();
        if !self.moved && !self.whole {
            return vec![];
        }
        self.moved = false;
        let screen = self.screen();
        let mut spots = std::mem::take(&mut self.last);
        self.spread(TOP, (0., 0.), screen, 1, &mut spots);
        if std::mem::take(&mut self.whole) {
            spots = vec![screen];
        }
        let spots = join(spots, screen);
        for &s in &spots {
            self.paint(TOP, s, to);
        }
        spots
    }
}

/// Puts changed spots together where one larger one costs less.
fn join(mut spots: Vec<Area>, screen: Area) -> Vec<Area> {
    let mut out: Vec<Area> = vec![];
    if spots.len() > 2000 {
        spots = vec![spots.into_iter().fold(Area::default(), Area::with)];
    }
    for s in spots {
        let mut s = s.cut(screen);
        if s.empty() {
            continue;
        }
        while let Some(i) = out.iter().position(|o| o.with(s).size() <= o.size() + s.size() + 1500) {
            s = s.with(out.swap_remove(i));
        }
        out.push(s);
    }
    out
}
