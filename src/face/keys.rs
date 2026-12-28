//! The keys on the pages: what they are called, what they press and what state they show.
use super::read::*;
use serde_json::Value;
use std::borrow::Cow;

type Word = Cow<'static, str>;
type State = Box<dyn Fn(&Value) -> Option<Is>>;

/// What a key does. It is shut while `state` gives nothing, or while the game doesn't offer the action.
pub struct Def {
    pub label: Word,
    pub state: Option<State>,
    pub on: Word,
    pub off: Option<Word>,
    pub words: [&'static str; 3],
    pub hold: Option<&'static str>, // the game wants to know how long it was held
}

pub struct Key {
    pub at: usize,
    pub small: usize,
    pub def: Def,
    pub col: Option<usize>, // the column of the Power page that it is under
    pub end: bool,          // shut while that column is
}

const PLAIN: [&str; 3] = ["Off", "On", "Moving"];
const PICK: [&str; 3] = ["Select", "Active", "Moving"];
pub const LET_GO: &str = "Hold, then let go";

pub fn go(label: impl Into<Word>, on: impl Into<Word>) -> Def {
    Def { label: label.into(), state: None, on: on.into(), off: None, words: PLAIN, hold: None }
}
pub fn sw(label: &'static str, state: impl Fn(&Value) -> Option<Is> + 'static, on: &'static str, off: &'static str) -> Def {
    Def { state: Some(Box::new(state)), off: Some(off.into()), ..go(label, on) }
}
pub fn pick(label: &'static str, on: &'static str, state: impl Fn(&Value) -> Option<Is> + 'static) -> Def {
    Def { state: Some(Box::new(state)), words: PICK, ..go(label, on) }
}

/// These need a deliberate press and hold.
pub fn guarded(name: &str) -> bool {
    name == "v_power_set_off" || name == "v_power_toggle" || name.starts_with("v_jettison") || ["v_open_all_", "v_unlock_all_", "v_toggle_all_"].iter().any(|p| name.starts_with(p))
}

impl Def {
    pub fn words(self, off: &'static str, on: &'static str) -> Def {
        Def { words: [off, on, "Moving"], ..self }
    }
    pub fn hold(self, text: &'static str) -> Def {
        Def { hold: Some(text), ..self }
    }
    pub fn target(&self, s: &Value) -> &str {
        match (&self.off, &self.state) {
            (Some(off), Some(state)) if state(s) == Some(Is::On) => off,
            _ => &self.on,
        }
    }
    /// The small text under the name.
    pub fn says(&self, state: Option<Option<Is>>) -> &'static str {
        match state.flatten() {
            Some(Is::Off) => self.words[0],
            Some(Is::On) => self.words[1],
            Some(Is::Moving) => self.words[2],
            None => self.hold.unwrap_or(if guarded(&self.on) { "Hold" } else { "" }),
        }
    }
}

/* ---------- the ones on more than one page ---------- */
pub fn gear() -> Def {
    sw("Landing gear", |s| moving(s, "gear"), "v_deploy_landing_system", "v_retract_landing_system").words("Up", "Down")
}
pub fn lights() -> Def {
    sw("Lights", |s| on(&ship_of(s)["lights_enabled"]), "v_lights_on", "v_lights_off")
}
pub fn scm() -> Def {
    pick("SCM", "v_master_mode_set_scm", |s| mode(s, 2))
}
pub fn nav() -> Def {
    pick("NAV", "v_master_mode_set_nav", |s| mode(s, 1))
}
pub fn seat_key(label: &'static str, name: &'static str, n: i64) -> Def {
    pick(label, name, move |s| seat(s, n))
}

/// The name of an action as the game sends it, made easier to read.
pub fn pretty(name: &str) -> String {
    let n = name.strip_prefix("v_").or(name.strip_prefix("pc_")).unwrap_or(name);
    let n = ["ifcs_", "emote_", "weapon_", "salvage_", "mining_"].iter().find_map(|p| n.strip_prefix(p)).unwrap_or(n);
    let mut out = String::new();
    for c in n.chars() {
        if c.is_ascii_uppercase() && out.ends_with(|p: char| p.is_ascii_lowercase()) {
            out.push(' ');
        }
        out.push(if c == '_' { ' ' } else if out.is_empty() { c.to_ascii_uppercase() } else { c });
    }
    out
}
