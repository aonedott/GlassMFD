//! The hub runs on the Star Citizen PC. It reads the game's telemetry and serves it to paired devices.
use crate::game::GameLink;
use crate::http2::bad;
use crate::lan::{self, Closer};
use crate::pictures::{self, Pictures};
use crate::secret::{self, Identity, same};
use crate::web::{self, Out, Request, Store, Wire, refuse, reply, reply_json};
use crate::{glass, panel, spotter, ui};
use schannel::tls_stream;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::io::{self, BufReader};
use std::net::{IpAddr, Ipv4Addr, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicI32, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::AddClipboardFormatListener;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

#[derive(Clone)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub kind: String,
    token_hash: String,
    pub view: Value,        // what its screens show: screens (0 automatic, -1 one MFD filling the window) and pages
    view_version: i64,      // changes when the hub picks the view, so the device knows to follow
    online: Arc<AtomicI32>, // open live streams, not saved
}

#[derive(Default)]
pub struct Data {
    pub passphrase: String,
    pub demo: bool,
    pub lan: bool,
    pub power_keys: bool,
    pub locate: bool,
    pub read_screen: bool,
    pub history: bool,
    panel: Map<String, Value>, // the private panel window cannot remember these itself
    window: String,            // where the last small window stood
    pub game_port: u16,
    pub devices: Vec<Device>,
    pub own_pages: Vec<Value>, // the pages the player put together, the same for every device
    pub own_version: i64,      // changes with them, so the devices know to fetch them again
    pub loadouts: Map<String, Value>, // the parts the player says each ship has: ship to slot to part, the same for every device
    pub loadout_version: i64,
}

pub struct Settings {
    file: PathBuf,
    data: Mutex<Data>,
    certificate: Vec<u8>,
}

/// Whether this is the id of one of the player's own pages, such as OWN123.
fn own(id: &str) -> bool {
    id.strip_prefix("OWN").is_some_and(|n| (1..=6).contains(&n.len()) && n.bytes().all(|c| c.is_ascii_digit()))
}

/// Counts up by the time, so a new number also differs from any that a device saw before the settings were lost.
fn next(last: i64) -> i64 {
    (last + 1).max(crate::atlas::now() as i64)
}

/// Devices send this, so keep only what makes sense.
fn clean_view(m: &Value) -> Value {
    let name = |p: &&str| own(p) || (2..=5).contains(&p.len()) && p.bytes().all(|c| c.is_ascii_uppercase());
    let pages: Vec<&str> = m["pages"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(name).take(3).collect();
    json!({ "screens": m["screens"].as_i64().filter(|n| (-1..=3).contains(n)).unwrap_or(0), "pages": pages })
}

/// One of the player's own pages: a name, up to four letters for its key, a number of columns, and what stands where.
/// Any paired device can send one, and every other one shows it.
fn clean_page(m: &Value) -> Option<Value> {
    let text = |m: &Value, key: &str, most: usize| -> String {
        let s: String = m[key].as_str().unwrap_or("").chars().filter(|c| !c.is_control()).collect();
        s.trim().chars().take(most).collect()
    };
    let number = |m: &Value, key: &str, least: i64, most: i64| m[key].as_i64().unwrap_or(least).clamp(least, most);
    let or = |s: String, other: &str| if s.is_empty() { other.into() } else { s };
    let id = Some(text(m, "id", 20)).filter(|id| own(id))?;
    let cols = number(m, "cols", 2, 8);
    let item = |i: &Value| {
        let id = text(i, "id", 80);
        if id.is_empty() || !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b':') {
            return None;
        }
        let (w, label) = (number(i, "w", 1, cols), text(i, "label", 20));
        let mut c = json!({ "id": id, "x": number(i, "x", 0, cols - w), "y": number(i, "y", 0, 400), "w": w, "h": number(i, "h", 1, 8) });
        if !label.is_empty() {
            c["label"] = label.into();
        }
        Some(c)
    };
    let items: Vec<Value> = m["items"].as_array().into_iter().flatten().filter_map(item).take(40).collect();
    Some(json!({ "id": id, "name": or(text(m, "name", 24), "My page"), "tag": or(text(m, "tag", 4), "PAGE"), "cols": cols, "items": items }))
}

fn is_ship(name: &str) -> bool {
    (1..=80).contains(&name.len()) && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

/// The parts of one ship. An empty part means that nothing is fitted there. The page knows which parts fit where.
fn clean_fit(m: &Map<String, Value>) -> Map<String, Value> {
    let slot = |s: &str| {
        let kind = s.trim_end_matches(|c: char| c.is_ascii_digit());
        (1..=10).contains(&kind.len()) && kind.bytes().all(|c| c.is_ascii_lowercase()) && (1..=3).contains(&(s.len() - kind.len()))
    };
    let kept = m.iter().filter(|(s, part)| slot(s) && part.as_str().is_some_and(|p| p.is_empty() || is_ship(p)));
    kept.take(100).map(|(s, part)| (s.clone(), part.clone())).collect()
}

fn short(name: &str) -> String {
    name.trim().chars().take(40).collect()
}

impl Settings {
    pub fn load(file: PathBuf) -> Arc<Settings> {
        let f = Store::load(&file);
        let device = |m: &Value| {
            let text = |k: &str| m[k].as_str().map(String::from);
            Some(Device {
                id: text("id")?,
                name: text("name")?,
                kind: text("kind")?,
                token_hash: text("token_hash")?,
                view: m.get("view").map_or(json!({}), clean_view),
                view_version: m["view_version"].as_i64().unwrap_or(0),
                online: Arc::default(),
            })
        };
        let fit = |(ship, fit): (&String, &Value)| {
            let fit = clean_fit(fit.as_object()?);
            (is_ship(ship) && !fit.is_empty()).then(|| (ship.clone(), fit.into()))
        };
        let data = Data {
            passphrase: String::from_utf8(secret::unprotect(f.text("passphrase"))).unwrap_or_default(),
            demo: f.flag("demo"),
            lan: f.flag("lan"),
            power_keys: f.flag("power_keys"),
            locate: f.flag("locate"),
            read_screen: f.flag("read_screen"),
            history: f.on_unless_off("history"),
            panel: f.map("panel"),
            window: f.text("window").into(),
            game_port: f.number("game_port").and_then(|n| n.try_into().ok()).unwrap_or(2942),
            devices: f.list("devices").iter().filter_map(device).collect(),
            own_pages: f.list("own_pages").iter().filter_map(clean_page).collect(),
            own_version: f.number("own_version").unwrap_or(0),
            loadouts: f.map("loadouts").iter().filter_map(fit).collect(),
            loadout_version: f.number("loadout_version").unwrap_or(0),
        };
        let mut certificate = secret::unprotect(f.text("certificate"));
        if certificate.is_empty() {
            certificate = secret::new_certificate().unwrap_or_default();
        }
        let s = Arc::new(Settings { file, data: Mutex::new(data), certificate });
        s.save(&s.lock());
        s
    }

    pub fn lock(&self) -> MutexGuard<'_, Data> {
        self.data.lock().unwrap()
    }

    fn save(&self, d: &Data) {
        let device = |d: &Device| json!({ "id": d.id, "name": d.name, "kind": d.kind, "token_hash": d.token_hash, "view": d.view, "view_version": d.view_version });
        let all = json!({ "passphrase": secret::protect(d.passphrase.as_bytes()), "certificate": secret::protect(&self.certificate), "demo": d.demo, "lan": d.lan,
            "power_keys": d.power_keys, "locate": d.locate, "read_screen": d.read_screen, "history": d.history, "game_port": d.game_port, "panel": d.panel, "window": d.window,
            "own_pages": d.own_pages, "own_version": d.own_version, "loadouts": d.loadouts, "loadout_version": d.loadout_version,
            "devices": d.devices.iter().map(device).collect::<Vec<_>>() });
        let _ = Store::save(&self.file, &all);
    }

    pub fn change<T>(&self, f: impl FnOnce(&mut Data) -> T) -> T {
        let mut d = self.lock();
        let r = f(&mut d);
        self.save(&d);
        r
    }
}

/// One short-lived code at a time, good for one device and a handful of tries.
#[derive(Default)]
struct Pairing(Mutex<Option<(String, Instant, u32)>>);

impl Pairing {
    fn start(&self) -> String {
        let code = secret::code();
        *self.0.lock().unwrap() = Some((code.clone(), Instant::now(), 0));
        code
    }

    /// Gives an answer and uses the code up when the check passes.
    fn redeem<T>(&self, check: impl FnOnce(&str) -> Option<T>) -> Option<T> {
        let mut now = self.0.lock().unwrap();
        let (code, made, tries) = now.as_mut()?;
        *tries += 1;
        if *tries > 6 || made.elapsed() > Duration::from_secs(300) {
            *now = None;
            return None;
        }
        let answer = check(code)?;
        *now = None;
        Some(answer)
    }
}

pub struct HubServer {
    settings: Arc<Settings>,
    link: Arc<GameLink>,
    pictures: Pictures,
    port: u16,
    only: Option<Ipv4Addr>, // tests use this instead of the real network addresses
    identity: Option<Identity>,
    machine: String,
    pairing: Pairing,
    lan: Mutex<(HashMap<Ipv4Addr, Closer>, Option<Closer>)>, // the web server on each address, and what answers searches
    local: OnceLock<Closer>,
}

impl HubServer {
    /// Planet pictures are kept beside the settings file.
    pub fn start(settings: Arc<Settings>, link: Arc<GameLink>, port: u16, only: Option<Ipv4Addr>) -> io::Result<Arc<HubServer>> {
        let identity = Identity::load(&settings.certificate).ok();
        let pictures = Pictures::new(settings.file.with_file_name("pictures"), &link.bodies());
        let hub = Arc::new(HubServer {
            settings,
            link,
            pictures,
            port,
            only,
            identity,
            machine: secret::machine(),
            pairing: Pairing::default(),
            lan: Mutex::default(),
            local: OnceLock::new(),
        });
        let _ = hub.local.set(hub.listen(Ipv4Addr::LOCALHOST, true)?);
        hub.refresh();
        let me = hub.clone();
        lan::on_change(move || me.refresh());
        Ok(hub)
    }

    fn listen(self: &Arc<Self>, ip: Ipv4Addr, exclusive: bool) -> io::Result<Closer> {
        let me = self.clone();
        lan::listen(ip, self.port, exclusive, move |c| _ = me.serve(c)) // a broken connection is nobody's problem
    }

    fn addresses(&self) -> Vec<Ipv4Addr> {
        self.only.map_or_else(|| lan::addresses().iter().map(|a| a.ip).collect(), |ip| vec![ip])
    }

    /// Listen on exactly the addresses this PC has now, and on none when other devices are not allowed.
    fn refresh(self: &Arc<Self>) {
        let mut lan = self.lan.lock().unwrap();
        let (servers, finder) = &mut *lan;
        let allowed = self.settings.lock().lan;
        let want = if allowed { self.addresses() } else { Vec::new() };
        servers.retain(|ip, _| want.contains(ip));
        for ip in want {
            if !servers.contains_key(&ip)
                && let Ok(l) = self.listen(ip, false)
            {
                servers.insert(ip, l);
            }
        }
        if !allowed {
            *finder = None;
        } else if finder.is_none() {
            // Answers companions that ask the network where the hub is.
            let id = self.fingerprint().get(..16).unwrap_or("");
            let reply = json!({ "app": "glasspit", "name": self.machine, "port": self.port, "id": id }).to_string();
            *finder = lan::answer(self.only.unwrap_or(Ipv4Addr::UNSPECIFIED), self.port, move |q| (q == b"glasspit?").then(|| reply.clone().into())).ok();
        }
    }

    fn fingerprint(&self) -> &str {
        self.identity.as_ref().map_or("", |i| &i.fingerprint)
    }

    fn serve(self: &Arc<Self>, c: TcpStream) -> io::Result<()> {
        // This PC always arrives through 127.0.0.1; every other address is the network side.
        let local = c.local_addr()?.ip() == IpAddr::V4(Ipv4Addr::LOCALHOST);
        if !local && (!self.settings.lock().lan || !lan::is_private(c.peer_addr()?.ip())) {
            return Ok(());
        }

        // Encrypted and plain connections share the port; 0x16 opens a TLS handshake.
        let mut first = [0];
        if c.peek(&mut first)? != 1 {
            return Ok(());
        }
        let tls = first[0] == 0x16;
        let raw: Box<dyn Wire> = if tls {
            let cred = self.identity.as_ref().ok_or_else(|| bad("no certificate"))?.cred.clone();
            Box::new(tls_stream::Builder::new().accept(cred, c).map_err(|e| bad(&e.to_string()))?)
        } else {
            Box::new(c)
        };
        let mut s = BufReader::with_capacity(2048, raw);
        let r = Request::read(&mut s, if local { pictures::LARGEST } else { 0 })?;
        let done = self.answer(&r, &mut **s.get_mut(), local, tls);
        s.get_mut().finish();
        done
    }

    fn answer(self: &Arc<Self>, r: &Request, out: Out, local: bool, tls: bool) -> io::Result<()> {
        if local && !r.loopback_host() || !r.from_our_page() {
            return refuse(out, "403 Forbidden", "Not allowed");
        }
        if web::static_file(r, out)? {
            return Ok(());
        }
        let device = if local { None } else { self.find(r.cookie("glasspit")) };
        if r.is("GET", "/api/me") {
            let (paired, role) = (local || device.is_some(), if local { "pc" } else if device.is_some() { "device" } else { "none" });
            let mut me = json!({ "role": role, "hub": self.machine, "paired": paired });
            // A companion from the C# branch goes to this version, and waits while the game runs.
            if paired {
                (me["version"], me["ready"], me["playing"]) = (web::NOW.into(), true.into(), self.link.playing().into());
            }
            return reply_json(out, &me);
        }
        if r.is("POST", "/api/pair") && !local {
            return self.pair(r, out, tls);
        }
        if !local && device.is_none() {
            return refuse(out, "401 Unauthorized", "Pair this device first");
        }
        match (r.method.as_str(), r.path.as_str(), device) {
            ("GET", "/events", d) => return self.events(out, d),
            ("GET", "/api/actions", _) => return reply_json(out, &self.link.actions()),
            ("POST", "/api/action", _) => {
                let b = r.json()?;
                return reply_json(out, &self.link.trigger(b["name"].as_str().unwrap_or(""), b["hold_ms"].as_i64().unwrap_or(0)));
            }
            ("POST", "/api/view", Some(d)) => {
                self.report(&d, &r.json()?);
                return reply_json(out, &json!({}));
            }
            ("GET", "/api/pages", _) => {
                let all = {
                    let s = self.settings.lock();
                    json!({ "version": s.own_version, "pages": s.own_pages })
                };
                return reply_json(out, &all);
            }
            ("POST", "/api/page", _) => return reply_json(out, &self.save_page(&r.json()?)),
            ("GET", "/api/loadouts", _) => {
                let all = {
                    let s = self.settings.lock();
                    json!({ "version": s.loadout_version, "ships": s.loadouts })
                };
                return reply_json(out, &all);
            }
            ("POST", "/api/loadout", _) => return reply_or_none(out, self.save_loadout(&r.json()?)),
            ("GET", "/api/history", _) => return reply_json(out, &self.link.log().list()),
            ("POST", "/api/history", _) => {
                let b = r.json()?;
                let (Some(id), Some(n), Some(counts)) = (b["id"].as_str(), b["n"].as_i64(), b["counts"].as_bool()) else { return refuse(out, "404 Not Found", "") };
                return reply_or_none(out, self.link.log().count(id, n, counts));
            }
            ("GET", path, _) if path.starts_with("/api/history/") => return reply_or_none(out, self.link.log().read(&path[13..])),
            _ if self.pictures.read(r, out)? => return Ok(()),
            _ => {}
        }
        let url = format!("http://127.0.0.1:{}/", self.port);
        let prefs = || self.settings.lock().panel.clone();
        if local && (self.manage(r, out)? || self.pictures.write(r, out)? || web::local_ui(r, out, &url, prefs, |m| self.settings.change(|d| d.panel = m))?) {
            return Ok(());
        }
        refuse(out, "404 Not Found", "")
    }

    fn find(&self, token: &str) -> Option<Device> {
        if token.is_empty() {
            return None;
        }
        let hash = secret::hash(token.as_bytes());
        self.settings.lock().devices.iter().find(|d| same(&d.token_hash, &hash)).cloned()
    }

    /// A device says what it shows now. One that has not caught up with the hub's latest pick is ignored.
    fn report(&self, device: &Device, m: &Value) {
        self.settings.change(|s| {
            if let Some(d) = s.devices.iter_mut().find(|d| d.id == device.id)
                && (d.view_version == 0 || m["version"].as_i64() == Some(d.view_version))
            {
                d.view = clean_view(m);
            }
        });
    }

    /// Adds, replaces or removes one of the player's own pages.
    fn save_page(&self, m: &Value) -> Value {
        let Some(page) = clean_page(m) else { return json!({ "error": "That page can't be saved." }) };
        self.settings.change(|s| {
            match s.own_pages.iter().position(|p| p["id"] == page["id"]) {
                at if m["remove"] == true => _ = at.map(|at| s.own_pages.remove(at)),
                Some(at) => s.own_pages[at] = page,
                None if s.own_pages.len() < 20 => s.own_pages.push(page),
                None => return json!({ "error": "There can be 20 of your own pages. Delete one first." }),
            }
            s.own_version = next(s.own_version);
            json!({ "version": s.own_version })
        })
    }

    /// Keeps the parts the player says a ship has. None at all means the stock ship.
    fn save_loadout(&self, m: &Value) -> Option<Value> {
        let ship = m["ship"].as_str().filter(|s| is_ship(s))?;
        let fit = clean_fit(m["fit"].as_object()?);
        self.settings.change(|s| {
            if fit.is_empty() {
                s.loadouts.remove(ship);
            } else if s.loadouts.len() < 200 || s.loadouts.contains_key(ship) {
                s.loadouts.insert(ship.into(), fit.into());
            } else {
                return None;
            }
            s.loadout_version = next(s.loadout_version);
            Some(json!({ "version": s.loadout_version }))
        })
    }

    fn pair(&self, r: &Request, out: Out, tls: bool) -> io::Result<()> {
        let b = r.json()?;
        let text = |k: &str| b[k].as_str().unwrap_or("");
        let (proof, nonce) = (text("proof"), text("nonce"));
        let answer = self.pairing.redeem(|real| {
            if proof.is_empty() {
                return same(&secret::clean(text("code")), real).then(String::new);
            }
            if !tls || nonce.len() < 16 {
                return None;
            }
            let key = secret::pair_key(real, nonce);
            same(proof, &secret::proof(&key, "companion", nonce, self.fingerprint())).then(|| secret::proof(&key, "hub", nonce, self.fingerprint()))
        });
        let Some(answer) = answer else { return refuse(out, "403 Forbidden", "That code is wrong or has expired.") };

        let (token, name) = (secret::hex(&secret::random::<32>()), short(text("name")));
        let device = Device {
            id: secret::hex(&secret::random::<4>()),
            name: if name.is_empty() { "Device".into() } else { name },
            kind: if proof.is_empty() { "web" } else { "companion" }.into(),
            token_hash: secret::hash(token.as_bytes()),
            view: json!({}),
            view_version: 0,
            online: Arc::default(),
        };
        self.settings.change(|d| d.devices.push(device));
        if proof.is_empty() {
            let cookie = format!("Set-Cookie: glasspit={token}; Max-Age=31536000; Path=/; HttpOnly; SameSite=Strict\r\n");
            return reply(out, "200 OK", "application/json; charset=utf-8", b"{\"ok\":true}", &cookie);
        }
        reply_json(out, &json!({ "token": token, "proof": answer, "name": self.machine }))
    }

    fn events(&self, out: Out, device: Option<Device>) -> io::Result<()> {
        struct Online(Option<Arc<AtomicI32>>);
        impl Drop for Online {
            fn drop(&mut self) {
                self.0.iter().for_each(|o| _ = o.fetch_sub(1, SeqCst));
            }
        }
        let online = Online(device.as_ref().map(|d| d.online.clone()));
        online.0.iter().for_each(|o| _ = o.fetch_add(1, SeqCst));

        web::start_events(out)?;
        let (mut before, mut picked, mut quiet) = (Arc::<str>::from(""), (0, 0, 0, 0), 0);
        loop {
            let (mut view, s) = (None, self.settings.lock());
            if let Some(d) = &device {
                // Removing a device, or closing the hub to the network, ends its stream at once.
                let Some(d) = s.devices.iter().find(|x| s.lan && x.id == d.id) else { return Ok(()) };
                view = Some(d).filter(|d| d.view_version != 0).map(|d| (d.view_version, d.view.clone()));
            }
            let version = (view.as_ref().map_or(0, |v| v.0), self.pictures.version(), s.own_version, s.loadout_version);
            drop(s);
            let now = self.link.text();
            quiet += 1;
            if *now != *before || version != picked || quiet >= 10 {
                // The hub's own part, some of it only for this device, goes in front of what the game sent.
                let mut own = format!("{{\"own_pages\":{},\"loadouts\":{},", version.2, version.3);
                if let Some((version, mut view)) = view {
                    view["version"] = version.into();
                    own += &format!("\"view\":{view},");
                }
                if version.1 != 0 {
                    own += &format!("\"pictures\":{},", version.1);
                }
                web::event(out, &(own + &now[1..]))?;
                (before, picked, quiet) = (now, version, 0);
            }
            thread::sleep(Duration::from_millis(100));
        }
    }

    /// Only the page on this PC gets here.
    fn manage(self: &Arc<Self>, r: &Request, out: Out) -> io::Result<bool> {
        match (r.method.as_str(), r.path.as_str()) {
            ("GET", "/api/settings") => {}
            ("POST", "/api/settings") => self.apply(&r.json()?)?,
            ("POST", "/api/unpair") => {
                let b = r.json()?;
                self.settings.change(|s| s.devices.retain(|d| b["id"] != d.id));
            }
            ("POST", "/api/device") => {
                let m = r.json()?;
                self.settings.change(|s| {
                    let Some(d) = s.devices.iter_mut().find(|d| m["id"] == d.id) else { return };
                    let name = short(m["name"].as_str().unwrap_or(""));
                    if !name.is_empty() {
                        d.name = name;
                    }
                    if m.get("pages").is_some() {
                        d.view = clean_view(&m);
                        d.view_version = next(d.view_version);
                    }
                });
            }
            ("POST", "/api/forget") => {
                let b = r.json()?;
                if b["all"] == true {
                    self.link.log().delete(None);
                } else if let Some(id) = b["id"].as_str() {
                    self.link.log().delete(Some(id));
                }
                reply_json(out, &self.link.log().list())?;
                return Ok(true);
            }
            ("POST", "/api/newcode") => {
                self.settings.change(|s| s.lan = true);
                self.refresh();
                let Some(ip) = self.addresses().first().copied() else {
                    reply_json(out, &json!({ "error": "This PC isn't on a home network. Connect it to your router first." }))?;
                    return Ok(true);
                };
                let (code, at) = (self.pairing.start(), format!("{ip}:{}", self.port));
                let (a, b) = code.split_at(4);
                reply_json(out, &json!({ "code": format!("{a}-{b}"), "address": at, "url": format!("http://{at}/#{code}"), "seconds": 300 }))?;
                return Ok(true);
            }
            _ => return Ok(false),
        }
        let s = self.settings.lock();
        let device = |d: &Device| json!({ "id": d.id, "name": d.name, "kind": d.kind, "online": d.online.load(SeqCst) > 0, "view": d.view });
        let public = json!({ "has_passphrase": !s.passphrase.is_empty(), "demo": s.demo, "lan": s.lan, "power_keys": s.power_keys, "locate": s.locate,
            "read_screen": s.read_screen, "history": s.history, "devices": s.devices.iter().map(device).collect::<Vec<_>>() });
        drop(s);
        reply_json(out, &public)?;
        Ok(true)
    }

    fn apply(self: &Arc<Self>, m: &Value) -> io::Result<()> {
        let passphrase = m["passphrase"].as_str().map_or("", str::trim);
        if passphrase.bytes().any(|c| !(32..=126).contains(&c)) {
            return Err(bad("bad passphrase"));
        }
        self.settings.change(|s| {
            if !passphrase.is_empty() {
                (s.passphrase, s.demo) = (passphrase.into(), false);
            }
            let switches = [("demo", &mut s.demo), ("lan", &mut s.lan), ("power_keys", &mut s.power_keys), ("locate", &mut s.locate),
                ("read_screen", &mut s.read_screen), ("history", &mut s.history)];
            for (key, value) in switches {
                *value = m[key].as_bool().unwrap_or(*value);
            }
        });
        self.refresh();
        self.link.changed();
        if !passphrase.is_empty() || m["demo"].is_boolean() {
            self.link.reconnect();
        }
        Ok(())
    }
}

fn reply_or_none(out: Out, v: Option<Value>) -> io::Result<()> {
    match v {
        Some(v) => reply_json(out, &v),
        None => refuse(out, "404 Not Found", ""),
    }
}

/// What the tray icon's window needs.
struct Tray {
    url: String,
    settings: Arc<Settings>,
    link: Arc<GameLink>,
    restarted: u32, // the message that says Windows' taskbar is new and has lost the icon
}

static TRAY: OnceLock<Tray> = OnceLock::new();
const ICON: u32 = WM_APP + 10;

pub fn main() -> i32 {
    ui::sharp_text();
    let (port, headless) = (ui::arg("port").and_then(|p| p.parse().ok()).unwrap_or(8950), ui::flag("--headless"));
    let settings = Settings::load(ui::data("settings.json"));
    let link = GameLink::new(settings.clone(), Some(ui::data("history")));
    let only = ui::arg("bind").and_then(|b| b.parse().ok());
    let Ok(hub) = HubServer::start(settings.clone(), link.clone(), port, only) else {
        if !headless {
            ui::message(&format!("Glasspit is already running, or something else uses port {port}.\n\nLook for its icon by the clock."), w!("Glasspit Hub"));
        }
        return 1;
    };
    if headless {
        loop {
            thread::park();
        }
    }

    spotter::watch_screen(settings.clone(), link.clone());
    let (last, keeper) = (settings.lock().window.clone(), settings.clone());
    panel::init("glasspit-hub-panel", &last, move |at| keeper.change(|d| d.window = at));
    let url = format!("http://127.0.0.1:{port}/");
    let restarted = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    let tray = TRAY.get_or_init(|| Tray { url: url.clone(), settings, link, restarted });
    let h = ui::window(w!("GlasspitHub"), w!("Glasspit Hub"), tray_proc, WS_EX_TOOLWINDOW, WS_POPUP, Default::default(), (0, 0));
    let _ = unsafe { AddClipboardFormatListener(h) };
    let spot = ui::arg("panel").and_then(|a| ui::area(&a));
    show_icon(h, spot.is_none());
    match spot {
        Some(area) if ui::flag("--no-edge") => glass::open(area, Arc::new(Desk { settings: tray.settings.clone(), link: tray.link.clone(), url: url.clone() })),
        Some(area) => _ = thread::spawn(move || panel::open(&tray.url, area)),
        None => ui::open(&url),
    }
    ui::run(None);
    tray.link.quit();
    panel::close_all();
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &icon_data(h));
    }
    hub.forget_key();
    0
}

/// What the panel without Edge gets from the hub.
struct Desk {
    settings: Arc<Settings>,
    link: Arc<GameLink>,
    url: String,
}

impl glass::Source for Desk {
    fn text(&self) -> Arc<str> {
        self.link.text()
    }
    fn actions(&self) -> Value {
        self.link.actions()
    }
    fn trigger(&self, name: &str, hold_ms: i64) -> Value {
        self.link.trigger(name, hold_ms)
    }
    fn prefs(&self) -> Map<String, Value> {
        self.settings.lock().panel.clone()
    }
    fn save(&self, prefs: Map<String, Value>) {
        self.settings.change(|d| d.panel = prefs);
    }
    fn settings(&self) {
        ui::open(&self.url);
    }
}

impl HubServer {
    /// Call it when the hub ends.
    pub fn forget_key(&self) {
        self.identity.iter().for_each(Identity::forget);
    }
}

fn icon_data(h: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 1, ..Default::default() }
}

fn fill(to: &mut [u16], text: &str) {
    to.iter_mut().zip(text.encode_utf16()).for_each(|(a, b)| *a = b);
}

fn show_icon(h: HWND, hello: bool) {
    let mut d = icon_data(h);
    d.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE;
    d.uCallbackMessage = ICON;
    d.hIcon = ui::icon(unsafe { GetSystemMetrics(SM_CXSMICON) });
    fill(&mut d.szTip, "Glasspit Hub");
    if hello {
        d.uFlags |= NIF_INFO;
        d.dwInfoFlags = NIIF_INFO;
        fill(&mut d.szInfoTitle, "Glasspit Hub is running");
        fill(&mut d.szInfo, "Right-click this icon to add a device or use a touchscreen.");
    }
    unsafe {
        let _ = Shell_NotifyIconW(NIM_ADD, &d);
        let _ = DestroyIcon(d.hIcon);
    }
}

fn show_menu(h: HWND, t: &'static Tray) {
    let screens = ui::screens();
    let mut lines: Vec<String> = ["Open in the browser", "Open a single MFD window", "Add a device", ""].map(String::from).into();
    lines.extend(screens.iter().enumerate().map(|(i, s)| format!("Full screen on {}", s.describe(i + 1).replace("Display", "display"))));
    lines.extend(["Close full screen", "Test: full screen without Edge, only Ship overview", "", "Quit"].map(String::from));
    match ui::menu(h, &lines) {
        0 => {}
        1 => ui::open(&t.url),
        2 => _ = thread::spawn(|| panel::window(&t.url, "")),
        3 => ui::open(&format!("{}?add", t.url)),
        n if n > 4 && n <= 4 + screens.len() => {
            let area = screens[n - 5].area;
            thread::spawn(move || panel::open(&t.url, area));
        }
        n if n == 5 + screens.len() => {
            panel::close_full();
            glass::close();
        }
        n if n == 6 + screens.len() => {
            if let Some(s) = screens.iter().find(|s| s.primary) {
                panel::close_full();
                glass::open(s.area, Arc::new(Desk { settings: t.settings.clone(), link: t.link.clone(), url: t.url.clone() }));
            }
        }
        _ => unsafe { PostQuitMessage(0) },
    }
}

unsafe extern "system" fn tray_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if let Some(t) = TRAY.get() {
        match (m, l.0 as u32) {
            (ICON, WM_RBUTTONUP) => show_menu(h, t),
            (ICON, WM_LBUTTONDBLCLK) => ui::open(&t.url),
            (WM_CLIPBOARDUPDATE, _) => spotter::clipboard(&t.settings, &t.link),
            (m, _) if m == t.restarted => show_icon(h, false),
            _ => return unsafe { DefWindowProcW(h, m, w, l) },
        }
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(h, m, w, l) }
}
