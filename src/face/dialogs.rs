//! What opens over the pages: lists to choose from. Each is written again with every update, and only what differs is changed.
use super::Face;
use super::power::Fitting;
use crate::draw::TOP;

pub enum Kind {
    Fit(Fitting),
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
        };
        let body = self.doc.kids(TOP)[0];
        let veil = self.doc.add_to(body, &format!("<div data-pan style=\"position:fixed;inset:0;z-index:50;display:flex;background:#000a\"><dialog class=\"{class}\" style=\"position:relative\"></dialog></div>"))[0];
        let body = self.doc.kids(veil)[0];
        self.dialogs.push(Dialog { veil, body, kind });
        self.draw_dialogs();
    }

    pub(super) fn draw_dialogs(&mut self) {
        for d in std::mem::take(&mut self.dialogs) {
            let html = match &d.kind {
                Kind::Fit(f) => self.fitting(f),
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
