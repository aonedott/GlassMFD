//! The companion runs on a second Windows device. It finds the hub, pairs with it, and shows the same
//! panels full screen. All traffic to the hub is encrypted and tied to that hub's certificate.
use crate::http2::bad;
use crate::lan;
use crate::secret::{self, same};
use crate::web::{self, Request, Store, Wire, refuse, reply_json};
use crate::{panel, ui, window};
use schannel::schannel_cred::{Direction, Protocol, SchannelCred};
use schannel::tls_stream::{self, TlsStream};
use serde_json::{Map, Value, json};
use std::io::{self, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};
use windows::core::w;

#[derive(Clone, Default)]
pub struct Data {
    pub host: String,
    pub port: u16,
    pub hub: String,
    pin: String,
    pub token: String,
    pub auto_full: bool,
    pub display: usize,
    panel: Map<String, Value>,
    window: String, // where the last small window stood
}

impl Data {
    pub fn paired(&self) -> bool {
        !self.token.is_empty() && !self.pin.is_empty()
    }
    pub fn forget(&mut self) {
        self.token.clear();
        self.pin.clear();
    }
}

pub struct Settings {
    file: PathBuf,
    data: Mutex<Data>,
}

impl Settings {
    pub fn load(file: PathBuf) -> Settings {
        let f = Store::load(&file);
        let data = Data {
            host: f.text("host").into(),
            port: f.number("port").and_then(|n| n.try_into().ok()).unwrap_or(8950),
            hub: f.text("hub").into(),
            pin: f.text("pin").into(),
            token: String::from_utf8(secret::unprotect(f.text("token"))).unwrap_or_default(),
            auto_full: f.flag("auto_full"),
            display: f.number("display").and_then(|n| n.try_into().ok()).unwrap_or(0),
            panel: f.map("panel"),
            window: f.text("window").into(),
        };
        Settings { file, data: Mutex::new(data) }
    }

    pub fn lock(&self) -> MutexGuard<'_, Data> {
        self.data.lock().unwrap()
    }

    pub fn change(&self, f: impl FnOnce(&mut Data)) {
        let mut d = self.lock();
        f(&mut d);
        let all = json!({ "host": d.host, "port": d.port, "hub": d.hub, "pin": d.pin, "token": secret::protect(d.token.as_bytes()),
            "auto_full": d.auto_full, "display": d.display, "panel": d.panel, "window": d.window });
        let _ = Store::save(&self.file, &all);
    }
}

#[derive(Clone, Debug)]
pub struct Found {
    pub name: String,
    pub host: String,
    pub port: u16,
    pub id: String,
}

pub struct HubLink {
    pub settings: Settings,
    ask: Option<Ipv4Addr>, // tests ask one address instead of the whole network
    ask_port: u16,
    searched: Mutex<Option<Instant>>,
}

type Secure = TlsStream<TcpStream>;

/// Opens an encrypted connection and says whose certificate is at the other end. With a pin, only that one will do.
fn dial(host: &str, port: u16, pin: Option<&str>) -> io::Result<(Secure, String)> {
    let at = (host, port).to_socket_addrs()?.find(SocketAddr::is_ipv4).ok_or_else(|| bad("no address"))?;
    let tcp = TcpStream::connect_timeout(&at, Duration::from_millis(2500))?;
    tcp.set_nodelay(true)?;
    tcp.set_read_timeout(Some(Duration::from_secs(6)))?;
    tcp.set_write_timeout(Some(Duration::from_secs(5)))?;
    let cred = SchannelCred::builder().enabled_protocols(&[Protocol::Tls12]).acquire(Direction::Outbound)?;
    // The certificate is the hub's own, so Windows' opinion of it doesn't matter; the pin below does.
    let tls = tls_stream::Builder::new().domain("glasspit").verify_callback(|_| Ok(())).connect(cred, tcp).map_err(|e| bad(&e.to_string()))?;
    let print = secret::hash(tls.peer_certificate()?.to_der());
    if pin.is_some_and(|p| !same(p, &print)) {
        return Err(bad("That isn't your hub."));
    }
    Ok((tls, print))
}

fn write(s: &mut Secure, method: &str, path: &str, cookie: &str, body: &[u8]) -> io::Result<()> {
    let cookie = if cookie.is_empty() { String::new() } else { format!("Cookie: glasspit={cookie}\r\n") };
    let mut all = format!("{method} {path} HTTP/1.1\r\nHost: glasspit\r\nX-Glasspit: 1\r\n{cookie}Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    all.extend_from_slice(body);
    s.write_all(&all)?;
    s.flush()
}

/// For short answers: the status code and the body.
fn read_answer(s: &mut Secure) -> io::Result<(u32, String)> {
    let mut all = Vec::new();
    // A connection that breaks off after the answer is fine.
    if let Err(e) = s.take(1 << 16).read_to_end(&mut all)
        && all.is_empty()
    {
        return Err(e);
    }
    let all = String::from_utf8_lossy(&all);
    let parts = all.split_once("\r\n\r\n").and_then(|(head, body)| Some((head.split(' ').nth(1)?.parse().ok()?, body.to_string())));
    parts.ok_or_else(|| bad("The hub sent an incomplete answer."))
}

impl HubLink {
    pub fn new(settings: Settings, ask: Option<(Ipv4Addr, u16)>) -> HubLink {
        HubLink { settings, ask: ask.map(|a| a.0), ask_port: ask.map_or(8950, |a| a.1), searched: Mutex::new(None) }
    }

    /// Asks the network where hubs are, and listens for a little over a second.
    pub fn search(&self) -> Vec<Found> {
        const QUESTION: &[u8] = b"glasspit?";
        let open = |from: Ipv4Addr, to: &[Ipv4Addr]| {
            let u = UdpSocket::bind((from, 0))?;
            u.set_broadcast(true)?;
            u.set_nonblocking(true)?;
            for ip in to {
                u.send_to(QUESTION, (*ip, self.ask_port))?;
            }
            Ok::<_, io::Error>(u)
        };
        let sockets: Vec<UdpSocket> = match self.ask {
            Some(ip) => open(Ipv4Addr::LOCALHOST, &[ip]).into_iter().collect(),
            None => lan::addresses().iter().flat_map(|a| open(a.ip, &[a.broadcast, Ipv4Addr::BROADCAST])).collect(),
        };
        let (mut found, mut b) = (Vec::<Found>::new(), [0; 1024]);
        for _ in 0..24 {
            thread::sleep(Duration::from_millis(50));
            for u in &sockets {
                while let Ok((n, from)) = u.recv_from(&mut b) {
                    let m: Value = serde_json::from_slice(&b[..n]).unwrap_or_default();
                    let text = |k: &str| m[k].as_str().unwrap_or("").to_string();
                    let port = m["port"].as_u64().and_then(|p| p.try_into().ok()).unwrap_or(0);
                    let f = Found { name: text("name"), host: from.ip().to_string(), port, id: text("id") };
                    if m["app"] == "glasspit" && port > 0 && !found.iter().any(|x| x.id == f.id) {
                        found.push(f);
                    }
                }
            }
        }
        found
    }

    /// Opens an encrypted connection to our hub, looking it up again if its address changed.
    fn connect(&self) -> io::Result<Secure> {
        let (host, port, pin) = {
            let s = self.settings.lock();
            (s.host.clone(), s.port, s.pin.clone())
        };
        dial(&host, port, Some(&pin)).map(|d| d.0).or_else(|e| {
            let mut last = self.searched.lock().unwrap();
            if last.is_some_and(|l| l.elapsed() < Duration::from_secs(5)) {
                return Err(e);
            }
            *last = Some(Instant::now());
            let f = self.search().into_iter().find(|f| f.id.len() == 16 && pin.starts_with(&f.id));
            let Some(f) = f.filter(|f| (&f.host, f.port) != (&host, port)) else { return Err(e) };
            let (tls, _) = dial(&f.host, f.port, Some(&pin))?;
            self.settings.change(|s| (s.host, s.port) = (f.host, f.port));
            Ok(tls)
        })
    }

    pub fn pair(&self, host: &str, port: u16, code: &str) -> Result<(), String> {
        if secret::clean(code).len() != 8 {
            return Err("The code has 8 letters and numbers.".into());
        }
        let (mut s, seen) =
            dial(host, port, None).map_err(|_| format!("No answer from {host}. Is the hub running, and allowed through Windows Firewall?"))?;
        let nonce = secret::hex(&secret::random::<16>());
        let key = secret::pair_key(code, &nonce);
        let ask = json!({ "name": secret::machine(), "nonce": nonce, "proof": secret::proof(&key, "companion", &nonce, &seen) });
        write(&mut s, "POST", "/api/pair", "", ask.to_string().as_bytes()).map_err(|e| e.to_string())?;
        let (status, answer) = read_answer(&mut s).map_err(|e| e.to_string())?;
        if status != 200 {
            return Err(if status == 403 { answer } else { format!("The hub refused ({status}).") });
        }
        let m: Value = serde_json::from_str(&answer).unwrap_or_default();
        let text = |k: &str| m[k].as_str().unwrap_or("").to_string();
        if !same(&text("proof"), &secret::proof(&key, "hub", &nonce, &seen)) {
            return Err("That isn't your hub. Something on this network is posing as it.".into());
        }
        self.settings.change(|d| (d.host, d.port, d.pin, d.token, d.hub) = (host.into(), port, seen, text("token"), text("name")));
        Ok(())
    }

    /// Some(false) when the hub no longer knows us, or None when it can't be reached.
    pub fn check(&self) -> Option<bool> {
        let token = self.settings.lock().token.clone();
        let ask = || {
            let mut s = self.connect()?;
            write(&mut s, "GET", "/api/me", &token, &[])?;
            read_answer(&mut s)
        };
        serde_json::from_str::<Value>(&ask().ok()?.1).ok()?["paired"].as_bool()
    }

    /// The page on this device talks to us on 127.0.0.1; we pass its requests to the hub.
    pub fn serve(&self, c: TcpStream) -> io::Result<()> {
        let mut s = BufReader::with_capacity(2048, Box::new(c) as Box<dyn Wire>);
        let r = Request::read(&mut s, 0)?;
        let out = &mut **s.get_mut();
        if !r.loopback_host() || !r.from_our_page() {
            return refuse(out, "403 Forbidden", "Not allowed");
        }
        let prefs = || self.settings.lock().panel.clone();
        let url = format!("http://{}/", r.host());
        if web::static_file(&r, out)? || web::local_ui(&r, out, &url, prefs, |m| self.settings.change(|d| d.panel = m))? {
            return Ok(());
        }
        if r.is("GET", "/api/me") {
            let (paired, hub) = {
                let s = self.settings.lock();
                (s.paired(), s.hub.clone())
            };
            return reply_json(out, &json!({ "role": "companion", "hub": hub, "paired": paired && self.check() != Some(false), "version": web::NOW, "ready": true }));
        }
        let passed = match r.method.as_str() {
            "GET" => ["/events", "/api/actions", "/api/pictures", "/api/loadouts", "/api/pages", "/api/history"].contains(&&*r.path) || ["/api/picture/", "/api/history/"].iter().any(|p| r.path.starts_with(p)),
            "POST" => ["/api/action", "/api/view", "/api/loadout", "/api/page", "/api/history"].contains(&&*r.path),
            _ => false,
        };
        if !passed {
            return refuse(out, "404 Not Found", "");
        }
        let Ok(mut hub) = self.connect() else { return refuse(out, "502 Bad Gateway", "Can't reach the hub") };
        let token = self.settings.lock().token.clone();
        write(&mut hub, &r.method, &r.path, &token, &r.body)?;
        let mut b = vec![0; 16384];
        loop {
            let n = hub.read(&mut b)?;
            if n == 0 {
                return Ok(());
            }
            out.write_all(&b[..n])?;
        }
    }
}

pub fn main() -> i32 {
    ui::sharp_text();
    let (port, headless) = (ui::arg("local-port").and_then(|p| p.parse().ok()).unwrap_or(8960), ui::flag("--headless"));
    // --ask=address:port looks for the hub there instead of across the network.
    let ask = ui::arg("ask").and_then(|a| a.parse().ok()).map(|a: std::net::SocketAddrV4| (*a.ip(), a.port()));
    let link = Arc::new(HubLink::new(Settings::load(ui::data("companion.json")), ask));
    let me = link.clone();
    let Ok(_server) = lan::listen(Ipv4Addr::LOCALHOST, port, true, move |c| _ = me.serve(c)) else {
        if !headless {
            ui::message("Glasspit Companion is already running.", w!("Glasspit Companion"));
        }
        return 1;
    };
    // --pair=address:port,code
    if let Some(pair) = ui::arg("pair") {
        let parts = pair.split_once(',').and_then(|(at, code)| Some((at.parse::<std::net::SocketAddrV4>().ok()?, code)));
        let paired = parts.ok_or("Use --pair=address:port,code".to_string()).and_then(|(at, code)| link.pair(&at.ip().to_string(), at.port(), code));
        if let Err(e) = paired {
            let _ = std::fs::write(ui::data("pair-error.txt"), e);
            return 2;
        }
    }
    if headless {
        loop {
            thread::park();
        }
    }

    let (last, keeper) = (link.settings.lock().window.clone(), link.clone());
    panel::init("glasspit-companion-panel", &last, move |at| keeper.settings.change(|d| d.window = at));
    let url = format!("http://127.0.0.1:{port}/");
    if let Some(area) = ui::arg("panel").and_then(|a| ui::area(&a)) {
        let url = url.clone();
        thread::spawn(move || panel::full(&url, area));
    }
    window::run(link, url);
    panel::close_all();
    0
}
