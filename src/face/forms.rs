//! Switches, choices and text fields in the dialogs, and the letters to write with. The words come from src/index.html, so they are the same as there.
use super::dialogs::{Dialog, Kind};
use super::{Ask, Face, shared};
use crate::draw::{TOP, esc};
use serde_json::{Map, Value, json};

/// What the web page leaves to the browser: how its fields look, and room for the letters.
pub const LOOKS: &str = "
.veil{position:fixed;inset:0;z-index:50;display:flex;background:#000a} .veil dialog{position:relative}
.tick{width:24px;height:24px;border:2px solid var(--dim);border-radius:4px;display:grid;place-items:center} .tick svg{display:none;width:18px;height:18px}
.tick.on{background:var(--accent);border-color:var(--accent);color:var(--ink)} .tick.on svg{display:block}
.choice,.box{display:flex;align-items:center;gap:10px;height:48px;width:100%;padding:0 12px;border:1px solid var(--edge);border-radius:var(--r,8px);background:var(--hull);text-align:left}
.choice span,.box span{flex:1;min-width:0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis} .choice svg{flex:none;width:14px;height:10px} .rule .choice{width:104px;flex:none}
.box.now{border:2px solid var(--accent);padding:0 11px} .box.pale{color:var(--dim)} .box.now{gap:0} .box .so{flex:0 1 auto} .caret{width:2px;height:1.2em;background:var(--accent)}
.with{display:flex;gap:8px} .with .act{flex:none;min-height:48px}
.range{height:32px;display:flex;align-items:center} .range u{flex:1;height:8px;border-radius:4px;background:var(--key);display:block;text-decoration:none} .range b{display:block;position:relative;height:8px;border-radius:4px;background:var(--accent)} .range i{position:absolute;right:-10px;top:-6px;width:20px;height:20px;border-radius:50%;background:var(--accent)}
.letters{position:fixed;left:0;right:0;bottom:0;z-index:60;height:262px;zoom:var(--big,1);padding:8px;background:var(--glass);border-top:1px solid var(--edge);display:flex;flex-direction:column;align-items:center;gap:6px}
.letters div{display:flex;gap:6px;width:100%;max-width:640px;justify-content:center;flex:1} .letters .act{flex:1 1 0;min-width:0;min-height:0;max-width:60px;padding:0;font-size:19px;text-transform:none!important} .letters .wide{flex:1.6 1 0;max-width:100px;font-size:15px} .letters .space{flex:5 1 0;max-width:none}
[data-letters] .veil{bottom:calc(262px*var(--big,1))} [data-letters] .veil dialog{max-height:100%}
.about [aria-expanded] span:first-child{display:flex}
#warnBar.calm{background:var(--glass);color:var(--c)}
";

/// What is being written, before it goes where it belongs.
pub struct Writing {
    pub name: String,
    text: Vec<char>,
    at: usize,
    big: bool, // the next letter
}

/// A key on a real keyboard.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Press {
    Char(char),
    Back,
    Delete,
    Left,
    Right,
    Home,
    End,
    Enter,
}

/// A piece of the web page: what is between these two.
pub fn between(from: &str, to: &str) -> &'static str {
    shared("/").split_once(from).and_then(|p| p.1.split_once(to)).map_or("", |p| p.0)
}
/// The words beside the checkbox with this id.
pub fn words(id: &str) -> &'static str {
    between(&format!("<input type=\"checkbox\" id=\"{id}\"><span>"), "</span></label>")
}

pub fn check(name: &str, on: bool, words: &str) -> String {
    let on = if on { " on" } else { "" };
    format!("<label class=\"check\" data-do=\"toggle {name}\"><i class=\"tick{on}\"><svg viewBox=\"0 0 18 18\"><path d=\"M3 9.500l4 4 8-9\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"3\"/></svg></i><span>{words}</span></label>")
}
pub fn act(what: &str, text: &str, class: &str) -> String {
    format!("<button class=\"act{class}\" data-do=\"{what}\">{text}</button>")
}
/// A button in a list to pick from.
pub fn pick(what: &str, html: &str, now: bool) -> String {
    format!("<button class=\"act\" data-do=\"{}\" aria-pressed=\"{now}\">{html}</button>", esc(what))
}
/// What stands for a list that opens.
pub fn choice(name: &str, now: &str) -> String {
    format!("<button class=\"choice\" data-do=\"choose {name}\"><span>{}</span><svg viewBox=\"0 0 14 10\"><path d=\"M1.500 2l5.500 5.500 5.500-5.500\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\"/></svg></button>", esc(now))
}

/// One thing to choose: its group, what is kept, and its name.
pub type Option3 = (String, Value, String);

impl Face {
    /// A text field. `holder` is what it says while it is empty.
    pub(super) fn text_box(&self, name: &str, value: &str, holder: &str) -> String {
        let show = |c: &[char]| if name == "pass" { "•".repeat(c.len()) } else { esc(&c.iter().collect::<String>()).replace(' ', "\u{a0}") };
        if let Some(w) = self.writing.as_ref().filter(|w| w.name == name) {
            // The end of a long text stays in sight.
            let from = w.at.saturating_sub(self.fits_in(name));
            return format!("<div class=\"box now\" data-do=\"write {name}\"><span class=\"so\">{}</span><s class=\"caret\"></s><span>{}</span></div>", show(&w.text[from..w.at]), show(&w.text[w.at..]));
        }
        let (class, text) = if value.is_empty() { (" pale", esc(holder)) } else { ("", show(&value.chars().collect::<Vec<_>>())) };
        format!("<div class=\"box{class}\" data-do=\"write {name}\"><span>{text}</span></div>")
    }
    fn fits_in(&self, name: &str) -> usize {
        self.doc.find(TOP, |d, n| d.value(n, "data-do").and_then(|v| v.strip_prefix("write ")) == Some(name)).first().map_or(24, |&n| ((self.doc.inside(n).0 / 10.) as usize).max(8))
    }

    /// Starts writing in a field, or stops with None.
    pub(super) fn write_in(&mut self, name: Option<&str>, value: &str) {
        self.writing = name.map(|n| {
            let text: Vec<char> = value.chars().collect();
            Writing { name: n.into(), at: text.len(), big: false, text }
        });
        self.show_letters();
    }
    /// Whether the window needs the real keyboard.
    pub fn typing(&self) -> bool {
        self.writing.is_some()
    }

    fn show_letters(&mut self) {
        let on = self.writing.is_some() && self.by_finger;
        self.doc.flag(TOP, "data-letters", on);
        let body = self.doc.kids(TOP)[0];
        if !on {
            if let Some(n) = self.letters.take() {
                self.doc.remove(n);
            }
            return;
        }
        let at = *self.letters.get_or_insert_with(|| self.doc.add_to(body, "<div class=\"letters\" data-pan></div>")[0]);
        let big = self.writing.as_ref().is_some_and(|w| w.big);
        let key = |c: char| {
            let c = if big { c.to_ascii_uppercase() } else { c };
            act(&format!("type {}", c as u32), &esc(&c.to_string()), "")
        };
        let row = |s: &str| s.chars().map(key).collect::<String>();
        let shift = format!("<button class=\"act wide\" data-do=\"type shift\" aria-pressed=\"{big}\">Shift</button>");
        let html = format!(
            "<div>{}</div><div>{}</div><div>{}</div><div>{shift}{}{}</div><div>{}{}{}{}{}</div>",
            row("1234567890"), row("qwertyuiop"), row("asdfghjkl"), row("zxcvbnm"), act("type back", "Delete", " wide"),
            row("-'"), act("type 32", "Space", " wide space"), row(",."), act("type left", "&lt;", ""), act("type done", "Done", " main wide")
        );
        self.doc.swap(at, &html);
    }

    /// A key, on the screen or a real one.
    pub fn typed(&mut self, p: Press) {
        let Some(w) = &mut self.writing else { return };
        match p {
            Press::Char(c) if !c.is_control() => {
                if w.text.len() < 120 {
                    w.text.insert(w.at, c);
                    w.at += 1;
                }
            }
            Press::Back if w.at > 0 => {
                w.at -= 1;
                w.text.remove(w.at);
            }
            Press::Delete if w.at < w.text.len() => _ = w.text.remove(w.at),
            Press::Left => w.at = w.at.saturating_sub(1),
            Press::Right => w.at = (w.at + 1).min(w.text.len()),
            Press::Home => w.at = 0,
            Press::End => w.at = w.text.len(),
            Press::Enter => return self.done_writing(),
            _ => return,
        }
        w.big = false;
        let (name, text) = (w.name.clone(), w.text.iter().collect::<String>());
        self.show_letters();
        self.wrote(&name, text);
        self.draw_all();
    }
    pub(super) fn type_key(&mut self, what: &str) {
        match what {
            "shift" => {
                if let Some(w) = &mut self.writing {
                    w.big = !w.big;
                }
                self.show_letters();
            }
            "back" => self.typed(Press::Back),
            "left" => self.typed(Press::Left),
            "done" => self.typed(Press::Enter),
            n => self.typed(Press::Char(n.parse().ok().and_then(char::from_u32).unwrap_or(' '))),
        }
    }
    fn done_writing(&mut self) {
        self.write_in(None, "");
        self.wrote_find(None);
        self.draw_all();
    }
    /// What was copied, for a field that asked for it.
    pub fn pasted(&mut self, name: &str, text: &str) {
        let text: String = text.trim().chars().filter(|c| !c.is_control()).take(200).collect();
        if let Some(w) = self.writing.as_mut().filter(|w| w.name == name) {
            w.text.splice(w.at..w.at, text.chars());
            w.at += text.chars().count();
            let all = w.text.iter().collect();
            self.wrote(name, all);
        } else {
            self.wrote(name, text);
        }
        self.draw_all();
    }
    /// The same, where someone is writing.
    pub fn paste(&mut self, text: &str) {
        if let Some(name) = self.writing.as_ref().map(|w| w.name.clone()) {
            self.pasted(&name, text);
        }
    }
    fn wrote(&mut self, name: &str, text: String) {
        if name == "find" && self.dialogs.is_empty() {
            return self.wrote_find(Some(text));
        }
        if let Some(mut d) = self.dialogs.pop() {
            d.vals.insert(name.into(), text.into());
            self.form_changed(&mut d, name);
            self.dialogs.push(d);
        }
    }

    /// The parts that every dialog can have. Says whether it was one of them.
    pub(super) fn form_does(&mut self, d: &mut Dialog, what: &str) -> bool {
        let (verb, name) = what.split_once(' ').unwrap_or((what, ""));
        match verb {
            "toggle" => {
                let on = d.vals.get(name) == Some(&true.into());
                d.vals.insert(name.into(), (!on).into());
                self.form_changed(d, name);
            }
            "choose" => self.ask(Kind::Choose(name.into())),
            "write" => {
                let now = d.vals.get(name).and_then(Value::as_str).unwrap_or("").to_string();
                self.write_in(Some(name), &now);
            }
            "paste" => self.asks.push(Ask::Paste(name.into())),
            _ => return false,
        }
        if verb != "write" && verb != "paste" {
            self.write_in(None, "");
        }
        true
    }

    /// A finger on a volume bar.
    pub(super) fn slide_to(&mut self, bar: usize, x: f32, last: bool) {
        let Some(at) = self.dialogs.iter().position(|d| self.doc.within(bar, d.veil)) else { return };
        let mut d = self.dialogs.remove(at);
        let p = self.doc.place(bar);
        let v = (((x - p.x) / p.w.max(1.)).clamp(0., 1.) as f64 * 18.).round() / 20. + 0.1;
        let v = Value::from((v * 100.).round() / 100.);
        let name = self.doc.value(bar, "data-slide").unwrap_or("").to_string();
        if last || d.vals.get(&name) != Some(&v) {
            d.vals.insert(name.clone(), v);
            if last {
                self.form_changed(&mut d, &name);
            }
        }
        self.dialogs.insert(at, d);
        self.draw_dialogs();
    }
}

pub fn flag(vals: &Map<String, Value>, name: &str) -> bool {
    vals.get(name) == Some(&true.into())
}
pub fn slider(name: &str, v: f64) -> String {
    let part = ((v - 0.1) / 0.9 * 100.).clamp(0., 100.);
    format!("<div class=\"range\" data-drag data-pan data-slide=\"{name}\"><u><b style=\"width:{part:.1}%\"><i></i></b></u></div>")
}
pub fn options(list: &[(&str, &str)]) -> Vec<Option3> {
    list.iter().map(|(v, t)| (String::new(), json!(v), t.to_string())).collect()
}
