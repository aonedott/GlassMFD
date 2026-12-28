//! Keeps one connection to the game alive and holds the latest merged telemetry.
use crate::atlas::{Atlas, Locator, now};
use crate::history::Journal;
use crate::http2::GrpcClient;
use crate::hub::Settings;
use crate::mock::{self, MockGame};
use crate::schema;
use crate::spotter;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::{Arc, Condvar, Mutex, OnceLock, Weak};
use std::thread;
use std::time::Duration;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

const SERVICE: &str = "/sc.game.telemetry.v1.GameTelemetryService/";

/// Never offered or forwarded: one stray tap would end the flight.
const BLOCKED: [&str; 3] = ["v_self_destruct", "v_eject", "v_emergency_exit"];

/// How long a section stays on the screens after the game last sent it.
const STALE: f64 = 3.0;

struct State {
    status: &'static str,
    message: String,
    sections: BTreeMap<String, (Value, f64)>, // with the time it arrived
    actions: HashMap<String, bool>,           // name -> holdable
    action_list: Vec<Value>,
    actions_version: i64,
    contract: Option<(i64, Value)>, // revision, details
    locator: Locator,
    ship: String,
    moves: BTreeMap<&'static str, [i32; 2]>,
    text: Option<(Arc<str>, f64)>, // the last snapshot and when it was made
    fresh: bool,                   // nothing arrived since
}

#[derive(Default)]
struct Control {
    generation: u32,
    client: Option<Arc<GrpcClient>>,
}

pub struct GameLink {
    settings: Arc<Settings>,
    state: Mutex<State>,
    control: Mutex<Control>,
    turn: Condvar, // the generation changed
    journal: Arc<Journal>,
    pretend: OnceLock<Arc<Journal>>, // the demo has its own, so nothing made up gets into the real one
    silenced: AtomicU32, // goes up with each tap on a warning, so that every screen goes quiet, not only the one that was touched
    pub screen: Mutex<&'static str>,
    pub reader: OnceLock<thread::Thread>,
}

impl GameLink {
    /// `history` is the folder for the trips; without one they are only kept in memory.
    pub fn new(settings: Arc<Settings>, history: Option<PathBuf>) -> Arc<GameLink> {
        let state = State {
            status: "connecting",
            message: String::new(),
            sections: BTreeMap::new(),
            actions: HashMap::new(),
            action_list: Vec::new(),
            actions_version: 0,
            contract: None,
            locator: Locator::new(Atlas::load()),
            ship: String::new(),
            moves: BTreeMap::new(),
            text: None,
            fresh: false,
        };
        let (keep, watch) = (settings.clone(), history.is_some());
        let journal = Arc::new(Journal::new(history, move || keep.lock().history, now()));
        if watch {
            journal.watch();
        }
        let link = Arc::new(GameLink {
            settings,
            journal,
            pretend: OnceLock::new(),
            silenced: AtomicU32::new(0),
            state: Mutex::new(state),
            control: Mutex::default(),
            turn: Condvar::new(),
            screen: Mutex::new("off"),
            reader: OnceLock::new(),
        });
        let me = link.clone();
        thread::spawn(move || me.run());
        link
    }

    fn demo(&self) -> &Arc<Journal> {
        self.pretend.get_or_init(|| Arc::new(Journal::pretend(now())))
    }

    /// The trip history the screens show.
    pub fn log(&self) -> &Journal {
        let demo = self.settings.lock().demo;
        if demo { self.demo() } else { &self.journal }
    }

    pub fn quit(&self) {
        self.journal.save(now());
    }

    pub fn reconnect(&self) {
        let mut c = self.control.lock().unwrap();
        c.generation += 1;
        if let Some(client) = c.client.take() {
            client.close();
        }
        self.turn.notify_all();
    }

    fn change<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        let mut s = self.state.lock().unwrap();
        s.fresh = false;
        f(&mut s)
    }

    fn set(&self, status: &'static str, message: impl Into<String>) {
        self.change(|s| (s.status, s.message) = (status, message.into()));
    }

    /// The names of the planets, moons and stars on the map.
    pub fn bodies(&self) -> Vec<String> {
        self.state.lock().unwrap().locator.atlas.bodies.iter().map(|b| b.id.clone()).collect()
    }

    /// For the readers of the clipboard and the screen.
    pub fn locate<T>(&self, f: impl FnOnce(&mut Locator) -> T) -> T {
        self.change(|s| f(&mut s.locator))
    }

    fn run(self: Arc<Self>) {
        let mut mock = None;
        loop {
            let generation = self.control.lock().unwrap().generation;
            let hold = self.session(generation, &mut mock);
            self.change(|s| {
                s.sections.clear();
                s.locator.forget();
                s.contract = None;
                if !s.actions.is_empty() {
                    s.actions.clear();
                    s.action_list.clear();
                    s.actions_version += 1;
                }
            });
            // A rejected passphrase stays rejected, so hold still until the player changes something.
            let c = self.control.lock().unwrap();
            if hold {
                drop(self.turn.wait_while(c, |c| c.generation == generation));
            } else {
                drop(self.turn.wait_timeout_while(c, Duration::from_secs(2), |c| c.generation == generation));
            }
        }
    }

    /// Returns true when retrying is pointless until the settings change.
    fn session(self: &Arc<Self>, generation: u32, mock: &mut Option<MockGame>) -> bool {
        let (demo, mut pass, mut port) = {
            let s = self.settings.lock();
            (s.demo, s.passphrase.clone(), s.game_port)
        };
        if demo {
            let game = match mock {
                Some(m) => m,
                None => match MockGame::start() {
                    Ok(m) => mock.insert(m),
                    Err(e) => {
                        self.set("offline", format!("Connection problem: {e}"));
                        return false;
                    }
                },
            };
            (pass, port) = (mock::PASSPHRASE.into(), game.port);
        } else {
            *mock = None;
            if pass.is_empty() {
                self.set("setup", "Add the passphrase from the game to connect.");
                return true;
            }
        }

        // Stay on "offline" between retries so the screen does not flicker.
        if self.state.lock().unwrap().status != "offline" {
            self.set("connecting", "Connecting to the game");
        }
        let c = match GrpcClient::connect("127.0.0.1", port, &pass) {
            Ok(c) => Arc::new(c),
            Err(_) => {
                self.set("offline", "Can't reach the game. Start Star Citizen and set Game Telemetry to Yes.");
                return false;
            }
        };
        {
            let mut control = self.control.lock().unwrap();
            if control.generation != generation {
                return false;
            }
            control.client = Some(c.clone());
        }
        let (me, log): (Weak<GameLink>, _) = (Arc::downgrade(self), if demo { self.demo() } else { &self.journal }.clone());
        let frame = move |raw: &[u8]| {
            if let Some(link) = me.upgrade() {
                link.on_frame(raw, &log);
            }
        };
        let stream = c.start(&format!("{SERVICE}TelemetryStream"), &[], Some(Box::new(frame)));
        let mut pause = Duration::from_millis(200);
        let end = loop {
            if let Some(end) = stream.wait(pause) {
                break end;
            }
            let (live, listed) = {
                let s = self.state.lock().unwrap();
                (s.status == "live", !s.actions.is_empty())
            };
            if live && !listed {
                self.load_actions(&c);
                pause = Duration::from_secs(10);
            }
        };
        let mut control = self.control.lock().unwrap();
        if control.generation != generation {
            return false;
        }
        control.client = None;
        drop(control);
        match end.status {
            16 => {
                self.set("denied", "The game refused the passphrase. Copy it from the game's options again.");
                return true;
            }
            14 => self.set("offline", "Lost the game. Reconnecting."),
            n => self.set("offline", format!("The game ended the stream ({n}). {}", end.message)),
        }
        false
    }

    fn load_actions(&self, c: &GrpcClient) {
        let r = c.unary(&format!("{SERVICE}ListTriggerableActions"), &[], Duration::from_secs(5));
        let Some(mut list) = r.last.filter(|_| r.status == 0).and_then(|b| schema::decode("ActionList", &b).ok()) else { return };
        let Some(Value::Array(mut list)) = list.remove("actions") else { return };
        list.retain(|a| !BLOCKED.contains(&a["action_name"].as_str().unwrap_or("")));
        self.change(|s| {
            s.actions = list.iter().map(|a| (a["action_name"].as_str().unwrap_or("").into(), a["holdable"] == true)).collect();
            s.action_list = list;
            s.actions_version += 1;
        });
    }

    fn on_frame(&self, raw: &[u8], log: &Journal) {
        let Ok(mut f) = schema::decode("Frame", raw) else { return };
        log.frame(&f, now());
        self.change(|s| {
            let now = now();
            (s.status, s.message) = ("live", String::new());
            if let Some(ship) = f.get("vehicle").and_then(|v| v["state"]["class_name"].as_str()).filter(|n| *n != s.ship) {
                s.ship = ship.into();
                s.moved("power_reset"); // another ship starts from its own split
            }
            // Contract details arrive once per revision; keep them for the frames that follow.
            if let Some(t) = f.get_mut("actor").and_then(|a| a.pointer_mut("/state/tracked_contract")) {
                let revision = t["revision"].as_i64().unwrap_or(0);
                if let Some(d) = t.get("details") {
                    s.contract = Some((revision, d.clone()));
                } else if let Some((r, d)) = &s.contract
                    && *r == revision
                {
                    t["details"] = d.clone();
                }
            }
            for (k, v) in f {
                s.sections.insert(k, (v, now));
            }
            if let Some((actor, _)) = s.sections.get("actor").filter(|a| a.1 == now) {
                let craft = s.sections.get("vehicle").filter(|v| now - v.1 < STALE);
                s.locator.frame(actor, craft.map_or(&Value::Null, |v| &v.0["state"]), now);
            }
        });
    }

    /// Everything the screens show, as JSON. Made at most about ten times a second however many devices ask.
    pub fn text(&self) -> Arc<str> {
        let demo = self.settings.lock().demo;
        let mut s = self.state.lock().unwrap();
        let now = now();
        if let Some((text, at)) = &s.text
            && now - at < if s.fresh { 1.0 } else { 0.08 }
        {
            return text.clone();
        }
        let link = json!({ "status": s.status, "message": s.message, "demo": demo, "actions": s.actions_version });
        let mut o = format!("{{\"link\":{link},\"power_moves\":{},\"silenced\":{},\"log\":{}", json!(s.moves), self.silenced.load(SeqCst), self.log().state());
        let mut add = |k: &str, v: &dyn std::fmt::Display| std::fmt::Write::write_fmt(&mut o, format_args!(",\"{k}\":{v}")).unwrap();
        // A frame may carry only some sections, so each one expires on its own.
        for (k, (v, _)) in s.sections.iter().filter(|(_, v)| now - v.1 < STALE) {
            add(k, v);
        }
        if let Some(mut p) = s.locator.state(now).filter(|_| s.status == "live") {
            p.insert("screen".into(), (*self.screen.lock().unwrap()).into());
            add("position", &Value::Object(p));
        }
        o.push('}');
        let text: Arc<str> = o.into();
        (s.text, s.fresh) = (Some((text.clone(), now)), true);
        text
    }

    pub fn actions(&self) -> Value {
        let (demo, power, locate) = {
            let s = self.settings.lock();
            (s.demo, s.power_keys, s.locate)
        };
        let s = self.state.lock().unwrap();
        let mut all = s.action_list.clone();
        if power || demo {
            all.extend(POWER_KEYS.iter().map(|n| json!({ "action_name": n, "category": "power_priority", "holdable": false })));
        }
        if locate || demo {
            all.push(json!({ "action_name": "show_location", "category": "map", "holdable": false }));
        }
        all.push(json!({ "action_name": "silence_warnings", "category": "warnings", "holdable": false }));
        json!({ "version": s.actions_version, "actions": all })
    }

    /// Is the game on, whether it lets us in or not?
    pub fn playing(&self) -> bool {
        game_runs(None) || self.state.lock().unwrap().status == "live" && !self.settings.lock().demo
    }

    /// Makes every page fetch the action list again, and the readers look at their settings.
    pub fn changed(&self) {
        self.change(|s| s.actions_version += 1);
        if let Some(t) = self.reader.get() {
            t.unpark();
        }
    }

    pub fn trigger(&self, name: &str, hold_ms: i64) -> Value {
        match self.act(name, hold_ms) {
            Ok(()) => json!({ "ok": true, "text": "" }),
            Err(text) => json!({ "ok": false, "text": text }),
        }
    }

    fn act(&self, name: &str, hold_ms: i64) -> Result<(), String> {
        let (demo, power, locate) = {
            let s = self.settings.lock();
            (s.demo, s.power_keys, s.locate)
        };
        if POWER_KEYS.contains(&name) {
            if !demo {
                if !power {
                    return Err("Turn on power priority keys in the hub's settings".into());
                }
                press(name)?;
            }
            self.change(|s| s.moved(name));
            return Ok(());
        }
        if name == "show_location" {
            if demo {
                self.locate(|l| l.pretend(now()));
                return Ok(());
            }
            if !locate {
                return Err("Turn on the location button in the hub's settings".into());
            }
            return Ok(spotter::show_location()?);
        }
        if name == "silence_warnings" {
            self.change(|_| self.silenced.fetch_add(1, SeqCst)); // nothing is sent to the game
            return Ok(());
        }
        let known = self.state.lock().unwrap().actions.get(name).copied();
        let c = self.control.lock().unwrap().client.clone().ok_or("Not connected to the game")?;
        let holdable = known.ok_or("This action isn't available. Is Game Telemetry Actions set to Yes?")?;
        let mut request = json!({ "action_name": name });
        if holdable && hold_ms >= 300 {
            request["hold_ms"] = hold_ms.min(10000).into();
        }
        let r = c.unary(&format!("{SERVICE}TriggerGameAction"), &schema::encode("TriggerRequest", &request), Duration::from_secs(4));
        let answer = r.last.filter(|_| r.status == 0).and_then(|b| schema::decode("TriggerResponse", &b).ok());
        let Some(answer) = answer else { return Err(if r.message.is_empty() { "The game didn't answer".into() } else { r.message }) };
        match answer["status"].as_i64().unwrap_or(0) {
            1 => Ok(()),
            n => Err(RESULTS.get(n as usize).map_or(format!("Refused ({n})"), |s| s.to_string())),
        }
    }
}

const RESULTS: [&str; 8] = [
    "The game gave no reason",
    "",
    "This game version doesn't have that action",
    "Not available right now",
    "Too fast, try again",
    "The game couldn't do that",
    "That action can't be held",
    "Blocked by the game for now",
];

impl State {
    /// The game never sends its power split. This counts the moves made through the hub: [from, steps], where from is
    /// 1 after a hold to the maximum, -1 after a hold to the minimum and 0 after a reset.
    fn moved(&mut self, name: &str) {
        const PARTS: [&str; 3] = ["weapons", "engines", "shields"];
        if name == "power_reset" {
            self.moves = PARTS.map(|p| (p, [0, 0])).into();
            return;
        }
        let mut words = name.split('_').skip(1);
        let (part, how) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
        let Some(part) = PARTS.into_iter().find(|p| *p == part) else { return };
        let [from, steps] = self.moves.entry(part).or_default();
        match how {
            "max" => (*from, *steps) = (1, 0),
            "min" => (*from, *steps) = (-1, 0),
            "up" => *steps += 1,
            _ => *steps -= 1,
        }
        if *from > 0 {
            *steps = (*steps).min(0);
        }
        if *from < 0 {
            *steps = (*steps).max(0);
        }
    }
}

// The API has no power assignment, so these press the game's own default keys: one short press or one hold per touch,
// only from this fixed list, and only while the game is the active window.
pub const POWER_KEYS: [&str; 13] = [
    "power_weapons_up",
    "power_weapons_down",
    "power_weapons_max",
    "power_weapons_min",
    "power_engines_up",
    "power_engines_down",
    "power_engines_max",
    "power_engines_min",
    "power_shields_up",
    "power_shields_down",
    "power_shields_max",
    "power_shields_min",
    "power_reset",
];

/// The only program that ever gets a key press.
pub static GAME: Mutex<&str> = Mutex::new("StarCitizen.exe");

pub fn game_in_front() -> bool {
    let mut id = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut id)) };
    game_runs(Some(id))
}

/// Is the game on, as the program with this number if one is given?
fn game_runs(id: Option<u32>) -> bool {
    let mut found = false;
    unsafe {
        // Reads the list of programs instead of opening the game, which its protection could refuse.
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return false };
        let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(list, &mut p);
        while more.is_ok() {
            if id.is_none_or(|id| p.th32ProcessID == id) {
                let name = String::from_utf16_lossy(&p.szExeFile);
                let name = name.split('\0').next().unwrap_or_default();
                found = name.eq_ignore_ascii_case(&GAME.lock().unwrap());
                if found || id.is_some() {
                    break;
                }
            }
            more = Process32NextW(list, &mut p);
        }
        let _ = CloseHandle(list);
    }
    found
}

/// Presses or releases a key by its scan code.
pub fn send(scan: u16, down: bool) -> bool {
    let flags = if down { KEYEVENTF_SCANCODE } else { KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP };
    let ki = KEYBDINPUT { wScan: scan, dwFlags: flags, ..Default::default() };
    let i = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } };
    unsafe { SendInput(&[i], size_of::<INPUT>() as i32) == 1 }
}

pub fn wait_ms(ms: u64) {
    thread::sleep(Duration::from_millis(ms));
}

fn press(name: &str) -> Result<(), &'static str> {
    const LEFT_ALT: u16 = 0x38;
    const F5: u16 = 0x3F; // scan codes; F6, F7 and F8 follow F5
    static BUSY: Mutex<()> = Mutex::new(());
    let mut words = name.split('_').skip(1);
    let key = F5 + match words.next() {
        Some("weapons") => 0,
        Some("engines") => 1,
        Some("shields") => 2,
        _ => 3,
    };
    let how = words.next().unwrap_or("up");
    let (alt, hold) = (how == "down" || how == "min", how == "max" || how == "min");
    let Ok(_busy) = BUSY.try_lock() else { return Err("Still pressing the last one") };
    if !game_in_front() {
        return Err("Click into the game first. Power keys only work while it is the active window.");
    }
    let mut ok = true;
    if alt {
        ok = send(LEFT_ALT, true);
        wait_ms(30);
    }
    ok &= send(key, true);
    wait_ms(if hold { 800 } else { 60 });
    send(key, false);
    if alt {
        wait_ms(30);
        send(LEFT_ALT, false);
    }
    if ok { Ok(()) } else { Err("Windows blocked the key press") }
}
