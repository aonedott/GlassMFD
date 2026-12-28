//! What opens over the pages: lists to choose from. Each is written again with every update, and only what differs is changed.
use super::{Face, Logged};
use super::power::Fitting;
use crate::draw::TOP;

pub enum Kind {
    Fit(Fitting),
    Trips(Logged),
}

pub struct Dialog {
    veil: usize,
    body: usize,
    kind: Kind,
}

impl Face {
    pub(super) fn ask(&mut self, kind: Kind) {
        let class = match kind {
            Kind::Fit(_) => "picker fitting",
            Kind::Trips(_) => "trips",
        };
        let body = self.doc.kids(TOP)[0];
        let veil = self.doc.add_to(body, &format!("<div data-pan style=\"position:fixed;inset:0;z-index:50;display:flex;background:#000a\"><dialog class=\"{class}\" style=\"position:relative\"></dialog></div>"))[0];
        let body = self.doc.kids(veil)[0];
        self.dialogs.push(Dialog { veil, body, kind });
        self.draw_dialogs();
    }

    /// The history, also while the game isn't there.
    pub(super) fn trips(&mut self) {
        let view = if self.s["log"]["count"].as_i64().unwrap_or(0) > 0 { "past" } else { "now" };
        self.ask(Kind::Trips(Logged { at: 0, log: super::log::Log::new(view), when: None }));
    }
    pub(super) fn logs(&mut self) -> impl Iterator<Item = &mut Logged> {
        let open = self.dialogs.iter_mut().filter_map(|d| match &mut d.kind { Kind::Trips(l) => Some(l), _ => None });
        self.mfds.iter_mut().filter_map(|m| m.log.as_mut()).chain(open)
    }

    pub(super) fn draw_dialogs(&mut self) {
        for mut d in std::mem::take(&mut self.dialogs) {
            let html = match &mut d.kind {
                Kind::Fit(f) => self.fitting(f),
                Kind::Trips(l) => {
                    if l.at == 0 {
                        self.doc.swap(d.body, "<div class=\"stack\"><h1>Trip history</h1><div></div><div class=\"acts\"><button class=\"act\" data-do=\"close\">Close</button></div></div>");
                        l.at = self.doc.kids(self.doc.kids(d.body)[0])[1];
                    }
                    self.paint_log(l);
                    self.dialogs.push(d);
                    continue;
                }
            };
            match html {
                Some(html) => {
                    self.doc.swap(d.body, &html);
                    self.dialogs.push(d);
                }
                None => self.doc.remove(d.veil),
            }
        }
    }

    /// A tap on a button in one of these. Says whether it was in one.
    pub(super) fn dialog_does(&mut self, on: usize, what: &str) -> bool {
        let Some(at) = self.dialogs.iter().position(|d| self.doc.within(on, d.veil)) else { return false };
        let mut d = self.dialogs.remove(at);
        let done = what == "close"
            || match &mut d.kind {
                Kind::Fit(f) => self.fit_does(f, what),
                Kind::Trips(l) => {
                    if self.log_does(&mut l.log, what.trim_start_matches("log ")) {
                        self.doc.scroll_to(d.body, 0., 0.);
                    }
                    l.when = None;
                    false
                }
            };
        if done {
            self.doc.remove(d.veil);
        } else {
            self.dialogs.insert(at, d);
        }
        self.draw_dialogs();
        true
    }
}
