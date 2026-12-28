//! Reads the pages' own style sheet, so that the panel drawn here gets every ship style from the same place as the web pages.
//! Only what that sheet uses is understood; anything else is passed over.
use std::collections::HashMap;
use std::rc::Rc;

pub type Text = Rc<str>;

#[derive(Default)]
pub struct Sheet {
    pub rules: Vec<Rule>,
    pub faces: Vec<Face>,
    by_key: HashMap<Text, Vec<(u32, u32)>>, // the class, id, tag or attribute that a selector's last part needs: rule, selector
    any: Vec<(u32, u32)>,
}

pub struct Rule {
    selectors: Vec<Selector>,
    pub decls: Vec<Decl>,
    pub media: Vec<Limit>,
    pub container: Option<(Option<Text>, Vec<Limit>)>,
}

#[derive(Clone, Debug)]
pub struct Decl {
    pub name: Text,
    pub value: Text,
    pub important: bool,
}

/// One of the pages' fonts: which file holds these weights, and how much larger its letters are drawn.
pub struct Face {
    pub family: String,
    pub from: u16,
    pub to: u16,
    pub file: String,
    pub adjust: f32,
}

/// Such as (max-width:520px).
#[derive(Clone, Debug)]
pub struct Limit {
    of: Side,
    least: bool,
    size: f32,
}

#[derive(Clone, Copy, Debug)]
enum Side {
    Width,
    Height,
    Ratio,
}

impl Limit {
    pub fn holds(&self, (w, h): (f32, f32)) -> bool {
        let size = match self.of { Side::Width => w, Side::Height => h, Side::Ratio => w / h.max(1.) };
        if self.least { size >= self.size } else { size <= self.size }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    Itself,
    Before,
    After,
}

/// Compound parts from right to left, each with how it relates to the one before it.
struct Selector {
    parts: Vec<(char, Vec<Simple>)>,
    part: Part,
    weight: u32,
}

enum Simple {
    Tag(Text),
    Id(Text),
    Class(Text),
    Attr(Text, Option<Text>),
    Is(Vec<Selector>),
    Not(Vec<Selector>),
    Has(Vec<Selector>),
    First,
    Last,
    Empty,
    Root,
    Never,
}

/// What selectors look at.
pub trait Tree {
    fn tag(&self, n: usize) -> &str;
    fn attr(&self, n: usize, name: &str) -> Option<&str>;
    fn has_class(&self, n: usize, class: &str) -> bool;
    fn parent(&self, n: usize) -> Option<usize>;
    fn elements(&self, n: usize) -> Vec<usize>;
    fn is_empty(&self, n: usize) -> bool;
}

/// Splits at a sign, but not inside brackets or quotes.
pub fn split(s: &str, at: impl Fn(char) -> bool) -> Vec<&str> {
    let (mut out, mut depth, mut quote, mut from) = (vec![], 0, None, 0);
    for (i, c) in s.char_indices() {
        match (quote, c) {
            (Some(q), _) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '(' | '[') => depth += 1,
            (None, ')' | ']') => depth -= 1,
            _ if depth == 0 && at(c) => {
                out.push(&s[from..i]);
                from = i + c.len_utf8();
            }
            _ => {}
        }
    }
    out.push(&s[from..]);
    out
}

pub fn commas(s: &str) -> Vec<&str> {
    split(s, |c| c == ',').into_iter().map(str::trim).collect()
}

pub fn words(s: &str) -> Vec<&str> {
    split(s, char::is_whitespace).into_iter().filter(|w| !w.is_empty()).collect()
}

/// name(inside)
pub fn call(s: &str) -> Option<(&str, &str)> {
    let open = s.find('(')?;
    s.ends_with(')').then(|| (&s[..open], &s[open + 1..s.len() - 1]))
}

pub fn decls(body: &str) -> Vec<Decl> {
    let one = |d: &str| {
        let (name, value) = d.split_once(':')?;
        let (value, important) = value.trim().strip_suffix("!important").map_or((value.trim(), false), |v| (v.trim(), true));
        Some(Decl { name: name.trim().into(), value: value.into(), important })
    };
    split(body, |c| c == ';').into_iter().filter_map(one).collect()
}

fn limits(s: &str) -> Option<Vec<Limit>> {
    s.split(" and ")
        .map(|l| {
            let (name, value) = l.trim().strip_prefix('(')?.strip_suffix(')')?.split_once(':')?;
            let (of, size) = if name.ends_with("ratio") {
                let (a, b) = value.split_once('/')?;
                (Side::Ratio, a.trim().parse::<f32>().ok()? / b.trim().parse::<f32>().ok()?)
            } else {
                (if name.ends_with("width") { Side::Width } else { Side::Height }, value.trim().strip_suffix("px")?.parse().ok()?)
            };
            Some(Limit { of, least: name.starts_with("min"), size })
        })
        .collect()
}

impl Sheet {
    pub fn read(css: &str) -> Sheet {
        let mut clean = String::with_capacity(css.len());
        let mut rest = css;
        while let Some((before, after)) = rest.split_once("/*") {
            clean += before;
            rest = after.split_once("*/").map_or("", |a| a.1);
        }
        clean += rest;
        let mut s = Sheet::default();
        s.block(&clean, &[], None);
        for (r, rule) in s.rules.iter().enumerate() {
            for (n, sel) in rule.selectors.iter().enumerate() {
                let key = sel.parts[0].1.iter().rev().find_map(|p| match p {
                    Simple::Tag(t) | Simple::Class(t) | Simple::Id(t) => Some(t.clone()),
                    _ => None,
                });
                match key {
                    Some(k) => s.by_key.entry(k).or_default().push((r as u32, n as u32)),
                    None => s.any.push((r as u32, n as u32)),
                }
            }
        }
        s
    }

    fn block(&mut self, css: &str, media: &[Limit], container: Option<(Option<Text>, Vec<Limit>)>) {
        let mut rest = css;
        while let Some(open) = rest.find('{') {
            let head = rest[..open].trim();
            let (mut depth, mut end) = (0, rest.len());
            for (i, c) in rest[open..].char_indices() {
                depth += (c == '{') as i32 - (c == '}') as i32;
                if depth == 0 {
                    end = open + i;
                    break;
                }
            }
            let body = &rest[open + 1..end];
            if let Some(m) = head.strip_prefix("@media") {
                if let Some(l) = limits(m) {
                    self.block(body, &[media, &l].concat(), container.clone());
                }
            } else if let Some(c) = head.strip_prefix("@container") {
                let (name, l) = c.split_at(c.find('(').unwrap_or(0));
                if let Some(l) = limits(l) {
                    self.block(body, media, Some((Some(name.trim()).filter(|n| !n.is_empty()).map(Into::into), l)));
                }
            } else if head == "@font-face" {
                self.faces.extend(face(&decls(body)));
            } else if !head.starts_with('@') {
                let selectors = commas(head).into_iter().filter_map(selector).collect();
                self.rules.push(Rule { selectors, decls: decls(body), media: media.to_vec(), container: container.clone() });
            }
            rest = rest.get(end + 1..).unwrap_or("");
        }
    }

    /// The rules for an element or for what stands before or after its contents, weakest first.
    pub fn matching(&self, t: &impl Tree, n: usize, keys: &[&str], part: Part) -> Vec<&Rule> {
        let mut found: Vec<(u32, u32)> = vec![];
        let mut look = |list: &[(u32, u32)]| {
            for &(r, s) in list {
                let sel = &self.rules[r as usize].selectors[s as usize];
                if sel.part == part && sel.matches(t, n) {
                    match found.iter_mut().find(|f| f.1 == r) {
                        Some(f) => f.0 = f.0.max(sel.weight),
                        None => found.push((sel.weight, r)),
                    }
                }
            }
        };
        look(&self.any);
        for k in keys {
            if let Some(list) = self.by_key.get(*k) {
                look(list);
            }
        }
        found.sort_unstable();
        found.into_iter().map(|(_, r)| &self.rules[r as usize]).collect()
    }
}

fn face(d: &[Decl]) -> Option<Face> {
    let get = |n: &str| d.iter().find(|d| *d.name == *n).map(|d| &*d.value);
    let mut weights = get("font-weight")?.split(' ').filter_map(|w| w.parse().ok());
    let file = get("src")?.split_once("fonts/")?.1.split_once(".woff2")?.0.into();
    let adjust = get("size-adjust").and_then(|a| a.strip_suffix('%')?.parse::<f32>().ok()).unwrap_or(100.) / 100.;
    Some(Face { family: get("font-family")?.trim_matches('"').into(), from: weights.next()?, to: weights.next()?, file, adjust })
}

fn selector(s: &str) -> Option<Selector> {
    let (s, part) = match (s.strip_suffix("::before"), s.strip_suffix("::after")) {
        (Some(s), _) => (s, Part::Before),
        (_, Some(s)) => (s, Part::After),
        _ => (s, Part::Itself),
    };
    let (mut parts, mut join, mut weight) = (vec![], ' ', (part != Part::Itself) as u32);
    let mut rest = s.trim();
    // A leading > or + belongs to :has().
    if let Some(r) = rest.strip_prefix('>') {
        (join, rest) = ('>', r.trim_start());
    }
    let mut chain = vec![];
    while !rest.is_empty() {
        let mut depth = 0;
        let end = rest.char_indices().find(|&(_, c)| {
            depth += matches!(c, '(' | '[') as i32 - matches!(c, ')' | ']') as i32;
            depth == 0 && matches!(c, ' ' | '>' | '+' | '~')
        });
        let end = end.map_or(rest.len(), |e| e.0);
        let list = compound(&rest[..end], &mut weight)?;
        chain.push((join, list));
        let gap = &rest[end..];
        rest = gap.trim_start_matches([' ', '>', '+', '~']);
        join = gap[..gap.len() - rest.len()].trim().chars().next().unwrap_or(' ');
    }
    // Each part keeps how it relates to the one on its left.
    while let Some(p) = chain.pop() {
        parts.push(p);
    }
    if parts.is_empty() {
        parts.push((' ', vec![]));
    }
    Some(Selector { parts, part, weight })
}

fn compound(s: &str, weight: &mut u32) -> Option<Vec<Simple>> {
    let (mut out, mut rest) = (vec![], s);
    let name = |s: &str| s.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_')).unwrap_or(s.len());
    while let Some(c) = rest.chars().next() {
        let after = &rest[1..];
        match c {
            '*' => rest = after,
            '.' | '#' => {
                let n = name(after);
                let t: Text = after[..n].into();
                *weight += if c == '.' { 1 << 10 } else { 1 << 20 };
                out.push(if c == '.' { Simple::Class(t) } else { Simple::Id(t) });
                rest = &after[n..];
            }
            '[' => {
                let end = after.find(']')?;
                let (key, value) = after[..end].split_once('=').map_or((&after[..end], None), |(k, v)| (k, Some(v.trim_matches('"').into())));
                out.push(Simple::Attr(key.into(), value));
                *weight += 1 << 10;
                rest = &after[end + 1..];
            }
            ':' => {
                let n = name(after);
                let (word, tail) = after.split_at(n);
                let mut inside = "";
                rest = tail;
                if tail.starts_with('(') {
                    let mut depth = 0;
                    let end = tail.find(|c| {
                        depth += (c == '(') as i32 - (c == ')') as i32;
                        depth == 0
                    })?;
                    inside = &tail[1..end];
                    rest = &tail[end + 1..];
                }
                let list = || commas(inside).into_iter().filter_map(selector).collect::<Vec<_>>();
                let heaviest = |l: &[Selector]| l.iter().map(|s| s.weight).max().unwrap_or(0);
                out.push(match word {
                    "is" | "not" | "has" => {
                        let l = list();
                        *weight += heaviest(&l);
                        match word {
                            "is" => Simple::Is(l),
                            "not" => Simple::Not(l),
                            _ => Simple::Has(l),
                        }
                    }
                    _ => {
                        *weight += 1 << 10;
                        match word {
                            "first-child" => Simple::First,
                            "last-child" => Simple::Last,
                            "empty" => Simple::Empty,
                            "root" => Simple::Root,
                            "disabled" => Simple::Attr("disabled".into(), None),
                            "active" => Simple::Class("tap".into()),
                            _ => Simple::Never,
                        }
                    }
                });
            }
            _ => {
                let n = name(rest);
                if n == 0 {
                    return None;
                }
                *weight += 1;
                out.push(Simple::Tag(rest[..n].into()));
                rest = &rest[n..];
            }
        }
    }
    Some(out)
}

impl Selector {
    fn matches(&self, t: &impl Tree, n: usize) -> bool {
        self.parts[0].1.iter().all(|p| p.matches(t, n)) && self.left(t, n, 0)
    }

    fn left(&self, t: &impl Tree, n: usize, at: usize) -> bool {
        let Some((_, list)) = self.parts.get(at + 1) else { return true };
        let fits = |n: usize| list.iter().all(|p| p.matches(t, n)) && self.left(t, n, at + 1);
        match self.parts[at].0 {
            '>' => t.parent(n).is_some_and(fits),
            '+' => {
                let Some(p) = t.parent(n) else { return false };
                let all = t.elements(p);
                all.iter().position(|&e| e == n).and_then(|i| all.get(i.checked_sub(1)?)).is_some_and(|&e| fits(e))
            }
            _ => {
                let mut up = t.parent(n);
                while let Some(p) = up {
                    if fits(p) {
                        return true;
                    }
                    up = t.parent(p);
                }
                false
            }
        }
    }
}

impl Simple {
    fn matches(&self, t: &impl Tree, n: usize) -> bool {
        match self {
            Simple::Tag(x) => t.tag(n) == &**x,
            Simple::Id(x) => t.attr(n, "id") == Some(x),
            Simple::Class(x) => t.has_class(n, x),
            Simple::Attr(k, v) => t.attr(n, k).is_some_and(|a| v.as_ref().is_none_or(|v| a == &**v)),
            Simple::Is(l) => l.iter().any(|s| s.matches(t, n)),
            Simple::Not(l) => !l.iter().any(|s| s.matches(t, n)),
            Simple::Has(l) => l.iter().any(|s| inside(t, n, s, if s.parts.last().is_some_and(|p| p.0 == '>') { s.parts.len() } else { 0 })),
            Simple::First => t.parent(n).is_some_and(|p| t.elements(p).first() == Some(&n)),
            Simple::Last => t.parent(n).is_some_and(|p| t.elements(p).last() == Some(&n)),
            Simple::Empty => t.is_empty(n),
            Simple::Root => t.parent(n).is_none(),
            Simple::Never => false,
        }
    }
}

/// Whether something in an element fits, at any depth or, for a list that starts with >, exactly this far down.
fn inside(t: &impl Tree, n: usize, s: &Selector, deep: usize) -> bool {
    t.elements(n).into_iter().any(|e| deep < 2 && s.matches(t, e) || deep != 1 && inside(t, e, s, deep.saturating_sub(1)))
}
