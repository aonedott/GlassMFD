//! A small web server: requests, answers, live streams and the files built into the program.
use crate::http2::bad;
use crate::panel;
use schannel::tls_stream::TlsStream;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::sync::mpsc::RecvTimeoutError;
use std::thread;
use std::time::Duration;

include!(concat!(env!("OUT_DIR"), "/files.rs"));
/// The version of these programs, as in the file VERSION.
pub const NOW: &str = env!("GLASSPIT_VERSION");
pub static PAGE: &[u8] = include_bytes!("index.html");
static ICON: &[u8] = include_bytes!("icon.png");

/// A file built into the program, by its address.
pub fn built_in(path: &str) -> Option<&'static [u8]> {
    FILES.iter().find(|f| f.0 == path).map(|f| f.2)
}

/// A connection, encrypted or not.
pub trait Wire: Read + Write + Send {
    /// Tells the other side that nothing more comes.
    fn finish(&mut self) {}
}
impl Wire for TcpStream {}
impl Wire for TlsStream<TcpStream> {
    fn finish(&mut self) {
        let _ = self.shutdown();
    }
}
pub type Out<'a> = &'a mut dyn Write;

pub struct Request {
    pub method: String,
    pub path: String,
    pub query: String,
    headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

impl Request {
    /// `picture` is how large a planet picture may be; everything else is small.
    pub fn read(s: &mut BufReader<Box<dyn Wire>>, picture: usize) -> io::Result<Request> {
        let mut s = s.take(16384);
        let mut line = || {
            let mut b = Vec::new();
            s.read_until(b'\n', &mut b)?;
            if b.pop() != Some(b'\n') {
                return Err(bad("bad request"));
            }
            Ok(String::from_utf8_lossy(&b).trim_end_matches('\r').to_string())
        };
        let first = line()?;
        let mut words = first.split(' ');
        let (Some(method), Some(path)) = (words.next(), words.next()) else { return Err(bad("bad request")) };
        let (path, query) = path.split_once('?').unwrap_or((path, ""));
        let mut r = Request { method: method.into(), path: path.into(), query: query.into(), headers: HashMap::new(), body: Vec::new() };
        loop {
            let l = line()?;
            if l.is_empty() {
                break;
            }
            if let Some((name, value)) = l.split_once(':') {
                r.headers.insert(name.to_ascii_lowercase(), value.trim().into());
            }
        }
        let length = r.header("content-length").parse().unwrap_or(0);
        let most = if r.method == "POST" && r.path.starts_with("/api/picture/") { picture.max(8192) } else { 8192 };
        if length > most {
            return Err(bad("too long"));
        }
        r.body.resize(length, 0);
        s.set_limit(length as u64);
        s.read_exact(&mut r.body)?;
        Ok(r)
    }

    pub fn is(&self, method: &str, path: &str) -> bool {
        self.method == method && self.path == path
    }

    fn header(&self, name: &str) -> &str {
        self.headers.get(name).map_or("", |v| v)
    }

    pub fn host(&self) -> &str {
        self.header("host")
    }

    pub fn json(&self) -> io::Result<Value> {
        if self.body.is_empty() {
            return Ok(json!({}));
        }
        serde_json::from_slice(&self.body).ok().filter(Value::is_object).ok_or_else(|| bad("bad request"))
    }

    pub fn cookie(&self, name: &str) -> &str {
        self.header("cookie").split(';').find_map(|p| p.trim().strip_prefix(name)?.strip_prefix('=')).unwrap_or("")
    }

    /// Pages opened on the same PC must use a loopback name, which stops DNS rebinding.
    pub fn loopback_host(&self) -> bool {
        matches!(self.header("host").split(':').next(), Some("127.0.0.1" | "localhost"))
    }

    /// Other websites cannot send this header, so they cannot press buttons.
    pub fn from_our_page(&self) -> bool {
        self.method != "POST" || !self.header("x-glasspit").is_empty()
    }
}

pub fn reply(out: Out, status: &str, kind: &str, body: &[u8], extra: &str) -> io::Result<()> {
    let keep = if extra.starts_with("Cache-Control") { "" } else { "Cache-Control: no-store\r\n" };
    let mut all = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n{extra}{keep}Referrer-Policy: no-referrer\r\n\
         X-Frame-Options: DENY\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    // Short answers leave in one packet; long ones are not copied first.
    let rest = if body.len() < 16384 { &[] } else { body };
    if rest.is_empty() {
        all.extend_from_slice(body);
    }
    out.write_all(&all)?;
    out.write_all(rest)?;
    out.flush()
}

pub fn reply_json(out: Out, v: &Value) -> io::Result<()> {
    reply(out, "200 OK", "application/json; charset=utf-8", v.to_string().as_bytes(), "")
}

pub fn refuse(out: Out, status: &str, why: &str) -> io::Result<()> {
    reply(out, status, "text/plain; charset=utf-8", why.as_bytes(), "")
}

pub fn start_events(out: Out) -> io::Result<()> {
    out.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n")?;
    out.flush()
}

pub fn event(out: Out, data: &str) -> io::Result<()> {
    out.write_all(format!("data: {data}\n\n").as_bytes())?;
    out.flush()
}

/// Files that hold nothing private. Only names built into the program exist, so a made-up path finds nothing.
pub fn static_file(r: &Request, out: Out) -> io::Result<bool> {
    if r.method != "GET" {
        return Ok(false);
    }
    match r.path.as_str() {
        "/" => reply(out, "200 OK", "text/html; charset=utf-8", PAGE, "")?,
        "/icon.png" => reply(out, "200 OK", "image/png", ICON, "")?,
        "/manifest.json" => {
            let m = json!({ "name": "Glasspit", "short_name": "Glasspit", "start_url": "/", "display": "fullscreen", "background_color": "#0c0f0e",
                "theme_color": "#0c0f0e", "icons": [{ "src": "/icon.png", "sizes": "192x192", "type": "image/png" }] });
            reply(out, "200 OK", "application/manifest+json", m.to_string().as_bytes(), "")?
        }
        path => {
            let Some((_, kind, bytes)) = FILES.iter().find(|f| f.0 == path) else { return Ok(false) };
            reply(out, "200 OK", kind, bytes, "")?
        }
    }
    Ok(true)
}

/// Requests about the panel windows on this PC, answered the same way by hub and companion.
pub fn local_ui(r: &Request, out: Out, url: &str, prefs: impl Fn() -> Map<String, Value>, save: impl Fn(Map<String, Value>)) -> io::Result<bool> {
    let done = json!({});
    let id = |b: &Value| b["id"].as_str().unwrap_or("").to_string();
    match (r.method.as_str(), r.path.as_str()) {
        ("GET", "/taps") => {
            // The touches on one panel window, named by its id.
            let Some(taps) = panel::listen(&r.query) else { return refuse(out, "404 Not Found", "").map(|_| true) };
            start_events(out)?;
            loop {
                match taps.recv_timeout(Duration::from_secs(1)) {
                    Ok(t) => event(out, &t)?,
                    Err(RecvTimeoutError::Timeout) => {
                        out.write_all(b":\n\n")?;
                        out.flush()?;
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            }
        }
        ("GET", "/api/prefs") => reply_json(out, &prefs().into())?,
        ("POST", "/api/prefs") => {
            if let Value::Object(m) = r.json()? {
                save(m);
            }
            reply_json(out, &done)?
        }
        ("POST", "/api/typing") => {
            let b = r.json()?;
            panel::allow_typing(id(&b), b["on"].as_bool().ok_or_else(|| bad("bad request"))?);
            reply_json(out, &done)?
        }
        ("POST", "/api/panel") => {
            let b = r.json()?;
            if let (Some(top), Some(side)) = (b["top"].as_i64(), b["side"].as_i64()) {
                panel::trim(id(&b), top as i32, side as i32);
            }
            reply_json(out, &done)?
        }
        ("POST", "/api/closepanel") => {
            reply_json(out, &done)?;
            panel::close(id(&r.json()?));
        }
        ("POST", "/api/window") => {
            let (url, page) = (url.to_string(), r.json()?["page"].as_str().unwrap_or("").to_string());
            thread::spawn(move || panel::window(&url, &page));
            reply_json(out, &done)?
        }
        ("POST", "/api/fill") => {
            let (url, here) = (url.to_string(), panel::here());
            thread::spawn(move || panel::open(&url, here));
            reply_json(out, &done)?
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// A JSON file whose missing or damaged entries fall back to defaults.
pub struct Store(Value);

impl Store {
    pub fn load(file: &std::path::Path) -> Store {
        let text = std::fs::read_to_string(file).unwrap_or_default();
        Store(serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default())
    }
    pub fn text(&self, key: &str) -> &str {
        self.0[key].as_str().unwrap_or("")
    }
    pub fn flag(&self, key: &str) -> bool {
        self.0[key].as_bool().unwrap_or(false)
    }
    pub fn on_unless_off(&self, key: &str) -> bool {
        self.0[key].as_bool().unwrap_or(true)
    }
    pub fn number(&self, key: &str) -> Option<i64> {
        self.0[key].as_i64()
    }
    pub fn list(&self, key: &str) -> &[Value] {
        self.0[key].as_array().map_or(&[], |l| l)
    }
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0.get(key)
    }
    pub fn map(&self, key: &str) -> Map<String, Value> {
        self.0[key].as_object().cloned().unwrap_or_default()
    }
    pub fn save(file: &std::path::Path, m: &Value) -> io::Result<()> {
        let mut temp = file.as_os_str().to_owned();
        temp.push(".new");
        std::fs::write(&temp, m.to_string())?;
        std::fs::rename(&temp, file)
    }
}
