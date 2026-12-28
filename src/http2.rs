//! Minimal gRPC over plaintext HTTP/2: just what the game's API needs.
use std::collections::HashMap;
use std::io::{self, BufReader, Error, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread;
use std::time::Duration;

pub type Header = (String, String);

pub fn bad(why: &str) -> Error {
    Error::other(why.to_string())
}

/// RFC 7541 header compression. Decodes everything; encodes only plain literals.
pub struct Hpack {
    dynamic: Vec<Header>, // newest first
    size: usize,
    max: usize,
}

const STATIC_TABLE: &str = ":authority|;:method|GET;:method|POST;:path|/;:path|/index.html;:scheme|http;:scheme|https;\
:status|200;:status|204;:status|206;:status|304;:status|400;:status|404;:status|500;accept-charset|;\
accept-encoding|gzip, deflate;accept-language|;accept-ranges|;accept|;access-control-allow-origin|;age|;\
allow|;authorization|;cache-control|;content-disposition|;content-encoding|;content-language|;\
content-length|;content-location|;content-range|;content-type|;cookie|;date|;etag|;expect|;expires|;from|;\
host|;if-match|;if-modified-since|;if-none-match|;if-range|;if-unmodified-since|;last-modified|;link|;\
location|;max-forwards|;proxy-authenticate|;proxy-authorization|;range|;referer|;refresh|;retry-after|;\
server|;set-cookie|;strict-transport-security|;transfer-encoding|;user-agent|;vary|;via|;www-authenticate|";

/// The HPACK Huffman code is canonical, so code lengths (symbols 0-256) are enough to rebuild it.
const LENGTHS: [u8; 257] = [
    13, 23, 28, 28, 28, 28, 28, 28, 28, 24, 30, 28, 28, 30, 28, 28, 28, 28, 28, 28, 28, 28, 30, 28, 28, 28, 28, 28, 28, 28, 28, 28, //
    6, 10, 10, 12, 13, 6, 8, 11, 10, 10, 8, 11, 8, 6, 6, 6, 5, 5, 5, 6, 6, 6, 6, 6, 6, 6, 7, 8, 15, 6, 12, 10, //
    13, 6, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 8, 7, 8, 13, 19, 13, 14, 6, //
    15, 5, 6, 5, 6, 5, 6, 6, 6, 5, 7, 7, 6, 6, 6, 5, 6, 7, 6, 5, 5, 6, 7, 7, 7, 7, 7, 15, 11, 14, 13, 28, //
    20, 22, 20, 20, 22, 22, 22, 23, 22, 23, 23, 23, 23, 23, 24, 23, 24, 24, 22, 23, 24, 23, 23, 23, 23, 21, 22, 23, 22, 23, 23, 24, //
    22, 21, 20, 22, 22, 23, 23, 21, 23, 22, 22, 24, 21, 22, 23, 23, 21, 21, 22, 21, 23, 22, 23, 23, 20, 22, 22, 22, 23, 22, 22, 23, //
    26, 26, 20, 19, 22, 23, 22, 25, 26, 26, 26, 27, 27, 26, 24, 25, 19, 21, 26, 27, 27, 26, 27, 24, 21, 21, 26, 26, 28, 27, 27, 27, //
    20, 24, 20, 21, 22, 21, 21, 23, 22, 22, 25, 25, 24, 24, 26, 23, 26, 27, 26, 26, 27, 27, 27, 27, 27, 28, 27, 27, 27, 27, 27, 26, //
    30,
];

fn huffman_codes() -> &'static HashMap<(u8, u32), u16> {
    static CODES: OnceLock<HashMap<(u8, u32), u16>> = OnceLock::new();
    CODES.get_or_init(|| {
        let (mut map, mut code) = (HashMap::new(), 0u32);
        for len in 1..=30u8 {
            code <<= 1;
            for (sym, _) in LENGTHS.iter().enumerate().filter(|(_, l)| **l == len) {
                map.insert((len, code), sym as u16);
                code += 1;
            }
        }
        map
    })
}

impl Default for Hpack {
    fn default() -> Self {
        Hpack { dynamic: Vec::new(), size: 0, max: 4096 }
    }
}

impl Hpack {
    /// True when the table is a complete prefix code; a single wrong length breaks this.
    pub fn table_is_complete() -> bool {
        STATIC_TABLE.split(';').count() == 61 && LENGTHS.iter().map(|l| 1u64 << (30 - l)).sum::<u64>() == 1 << 30
    }

    fn huffman(b: &[u8]) -> io::Result<Vec<u8>> {
        let (mut out, mut code, mut bits) = (Vec::new(), 0u32, 0u8);
        for byte in b {
            for k in (0..8).rev() {
                code = code << 1 | (byte >> k & 1) as u32;
                bits += 1;
                if bits > 30 {
                    return Err(bad("bad huffman data"));
                }
                match huffman_codes().get(&(bits, code)) {
                    Some(256) => return Err(bad("bad huffman data")),
                    Some(sym) => (_, code, bits) = (out.push(*sym as u8), 0, 0),
                    None => {}
                }
            }
        }
        Ok(out)
    }

    fn evict(&mut self) {
        while self.size > self.max {
            let Some(h) = self.dynamic.pop() else { break };
            self.size -= h.0.len() + h.1.len() + 32;
        }
    }

    fn lookup(&self, i: usize) -> io::Result<Header> {
        if (1..=61).contains(&i) {
            let (name, value) = STATIC_TABLE.split(';').nth(i - 1).unwrap().split_once('|').unwrap();
            return Ok((name.into(), value.into()));
        }
        i.checked_sub(62).and_then(|i| self.dynamic.get(i)).cloned().ok_or_else(|| bad("bad header index"))
    }

    fn int(b: &mut &[u8], prefix: u32) -> io::Result<usize> {
        let mut next = || {
            let (first, rest) = b.split_first().ok_or_else(|| bad("bad header"))?;
            *b = rest;
            Ok::<usize, Error>(*first as usize)
        };
        let max = (1 << prefix) - 1;
        let mut v = next()? & max;
        if v < max {
            return Ok(v);
        }
        for shift in [0, 7, 14, 21] {
            let x = next()?;
            v += (x & 127) << shift;
            if x & 128 == 0 {
                return Ok(v);
            }
        }
        Err(bad("header integer too large"))
    }

    fn string(b: &mut &[u8]) -> io::Result<String> {
        let huffman = b.first().is_some_and(|c| c & 128 != 0);
        let len = Self::int(b, 7)?;
        let (s, rest) = b.split_at_checked(len).ok_or_else(|| bad("bad header string"))?;
        *b = rest;
        let s = if huffman { Self::huffman(s)? } else { s.to_vec() };
        Ok(String::from_utf8_lossy(&s).into_owned())
    }

    pub fn decode(&mut self, mut b: &[u8]) -> io::Result<Vec<Header>> {
        let mut list = Vec::new();
        while let Some(&c) = b.first() {
            if c & 128 != 0 {
                let i = Self::int(&mut b, 7)?;
                list.push(self.lookup(i)?);
                continue;
            }
            if c & 224 == 32 {
                self.max = Self::int(&mut b, 5)?.min(4096);
                self.evict();
                continue;
            }
            let store = c & 64 != 0;
            let i = Self::int(&mut b, if store { 6 } else { 4 })?;
            let name = if i == 0 { Self::string(&mut b)? } else { self.lookup(i)?.0 };
            let h = (name, Self::string(&mut b)?);
            if store {
                self.size += h.0.len() + h.1.len() + 32;
                self.dynamic.insert(0, h.clone());
                self.evict();
            }
            list.push(h);
        }
        Ok(list)
    }

    pub fn encode(headers: &[(&str, &str)]) -> Vec<u8> {
        let mut o = Vec::new();
        for (name, value) in headers {
            o.push(16); // literal, never indexed
            for s in [name, value] {
                if s.len() < 127 {
                    o.push(s.len() as u8);
                } else {
                    o.push(127);
                    let mut v = s.len() - 127;
                    while v >= 128 {
                        o.push((v % 128 + 128) as u8);
                        v /= 128;
                    }
                    o.push(v as u8);
                }
                o.extend_from_slice(s.as_bytes());
            }
        }
        o
    }
}

pub const DATA: u8 = 0;
pub const HEADERS: u8 = 1;
const RST: u8 = 3;
pub const SETTINGS: u8 = 4;
const PING: u8 = 6;
const GOAWAY: u8 = 7;
const WINDOW: u8 = 8;
const CONTINUATION: u8 = 9;
pub const END_STREAM: u8 = 1;
pub const END_HEADERS: u8 = 4;
pub const PREFACE: &[u8] = b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n";

/// The writing half of a connection, shared by the client and by the simulated game used in demo mode.
pub struct Conn {
    out: Mutex<TcpStream>,
    tcp: TcpStream,
    closed: AtomicBool,
}

/// What a connection does with the frames that arrive.
pub trait Handler {
    fn on_headers(&self, id: u32, headers: Vec<Header>, end: bool) -> io::Result<()>;
    fn on_data(&self, id: u32, data: &[u8], end: bool) -> io::Result<()>;
    fn on_reset(&self, _id: u32, _code: u32) {}
    fn on_closed(&self, _why: &str) {}
}

impl Conn {
    pub fn new(tcp: &TcpStream) -> io::Result<Arc<Conn>> {
        Ok(Arc::new(Conn { out: Mutex::new(tcp.try_clone()?), tcp: tcp.try_clone()?, closed: AtomicBool::new(false) }))
    }

    pub fn closed(&self) -> bool {
        self.closed.load(SeqCst)
    }

    pub fn close(&self) {
        self.closed.store(true, SeqCst);
        let _ = self.tcp.shutdown(Shutdown::Both);
    }

    pub fn send(&self, kind: u8, flags: u8, id: u32, body: &[u8]) -> io::Result<()> {
        let mut f = Vec::with_capacity(9 + body.len());
        f.extend_from_slice(&(body.len() as u32).to_be_bytes()[1..]);
        f.extend_from_slice(&[kind, flags]);
        f.extend_from_slice(&id.to_be_bytes());
        f.extend_from_slice(body);
        self.out.lock().unwrap().write_all(&f)
    }

    /// Reads frames until the connection ends, then closes it.
    pub fn read_loop(&self, input: impl Read, handler: &impl Handler) {
        let why = self.read_frames(input, handler).unwrap_err().to_string();
        self.close();
        handler.on_closed(&why);
    }

    fn read_frames(&self, input: impl Read, handler: &impl Handler) -> io::Result<std::convert::Infallible> {
        const BATCH: u32 = 32 << 10; // hand back receive space in batches: fewer packets for both sides
        let mut input = BufReader::with_capacity(16 << 10, input);
        let (mut hpack, mut b) = (Hpack::default(), Vec::new());
        let mut block: Option<(Vec<u8>, bool)> = None;
        let mut owed: HashMap<u32, u32> = HashMap::new(); // stream 0 is the whole connection
        loop {
            let mut h = [0; 9];
            input.read_exact(&mut h).map_err(|e| if e.kind() == io::ErrorKind::UnexpectedEof { bad("connection closed") } else { e })?;
            let len = u32::from_be_bytes([0, h[0], h[1], h[2]]) as usize;
            let (kind, flags, id) = (h[3], h[4], u32::from_be_bytes([h[5], h[6], h[7], h[8]]) & 0x7fffffff);
            if len > 1 << 20 {
                return Err(bad("oversized frame"));
            }
            b.resize(len, 0);
            input.read_exact(&mut b)?;
            let (mut start, mut end) = (0, len);
            if (kind == DATA || kind == HEADERS) && flags & 8 != 0 {
                start = 1;
                end = end.wrapping_sub(*b.first().ok_or_else(|| bad("bad padding"))? as usize);
            }
            if kind == HEADERS && flags & 32 != 0 {
                start += 5;
            }
            let body = b.get(start..end).ok_or_else(|| bad("bad padding"))?;
            let last = flags & END_STREAM != 0;
            match kind {
                DATA => {
                    for stream in [0, id] {
                        let n = owed.entry(stream).or_default();
                        *n += len as u32;
                        if *n >= BATCH && (stream == 0 || !last) {
                            self.send(WINDOW, 0, stream, &n.to_be_bytes())?;
                            *n = 0;
                        }
                    }
                    if last {
                        owed.remove(&id);
                    }
                    handler.on_data(id, body, last)?;
                }
                HEADERS | CONTINUATION => {
                    if kind == HEADERS {
                        block = Some((Vec::new(), last));
                    }
                    let (bytes, ends) = block.as_mut().filter(|b| b.0.len() <= 1 << 18).ok_or_else(|| bad("bad header block"))?;
                    bytes.extend_from_slice(body);
                    if flags & END_HEADERS != 0 {
                        let (headers, ends) = (hpack.decode(bytes)?, *ends);
                        block = None;
                        if ends {
                            owed.remove(&id);
                        }
                        handler.on_headers(id, headers, ends)?;
                    }
                }
                SETTINGS if flags & 1 == 0 => self.send(SETTINGS, 1, 0, &[])?,
                PING if flags & 1 == 0 => self.send(PING, 1, 0, body)?,
                RST => {
                    owed.remove(&id);
                    handler.on_reset(id, body.first_chunk().map_or(0, |c| u32::from_be_bytes(*c)))
                }
                GOAWAY => return Err(bad("closed by the other side")),
                _ => {}
            }
        }
    }
}

/// gRPC message framing: 1 flag byte + 4 length bytes + payload.
pub fn wrap(msg: &[u8]) -> Vec<u8> {
    let mut b = Vec::with_capacity(5 + msg.len());
    b.push(0);
    b.extend_from_slice(&(msg.len() as u32).to_be_bytes());
    b.extend_from_slice(msg);
    b
}

/// Takes the first whole message out of the bytes received so far.
pub fn take_message(pending: &mut Vec<u8>) -> io::Result<Option<Vec<u8>>> {
    let Some(head) = pending.first_chunk::<5>() else { return Ok(None) };
    if head[0] != 0 {
        return Err(bad("compressed message not supported"));
    }
    let n = u32::from_be_bytes([head[1], head[2], head[3], head[4]]) as usize;
    if n > 1 << 22 {
        return Err(bad("oversized message"));
    }
    if pending.len() < 5 + n {
        return Ok(None);
    }
    let rest = pending.split_off(5 + n);
    let mut whole = std::mem::replace(pending, rest);
    whole.drain(..5);
    Ok(Some(whole))
}

type OnMessage = Box<dyn Fn(&[u8]) + Send + Sync>;

#[derive(Clone)]
pub struct Outcome {
    pub status: i32, // gRPC status code
    pub message: String,
    pub last: Option<Vec<u8>>, // the most recent message, kept only when nobody listens
}

pub struct Call {
    outcome: Mutex<(Option<Outcome>, Option<Vec<u8>>)>,
    done: Condvar,
    pending: Mutex<Vec<u8>>,
    on_message: Option<OnMessage>,
}

impl Call {
    fn finish(&self, status: i32, message: &str) {
        let mut o = self.outcome.lock().unwrap();
        if o.0.is_none() {
            o.0 = Some(Outcome { status, message: message.into(), last: o.1.take() });
            self.done.notify_all();
        }
    }

    /// Waits for the call to end. None means it is still going.
    pub fn wait(&self, time: Duration) -> Option<Outcome> {
        self.done.wait_timeout_while(self.outcome.lock().unwrap(), time, |o| o.0.is_none()).unwrap().0.0.clone()
    }
}

pub struct GrpcClient {
    conn: Arc<Conn>,
    calls: Arc<Mutex<HashMap<u32, Arc<Call>>>>,
    next: Mutex<u32>,
    authority: String,
    passphrase: String,
}

struct ClientSide(Arc<Mutex<HashMap<u32, Arc<Call>>>>);

impl ClientSide {
    fn end(&self, id: u32, status: i32, message: &str) {
        let call = self.0.lock().unwrap().remove(&id);
        if let Some(c) = call {
            c.finish(status, message);
        }
    }
}

impl Handler for ClientSide {
    fn on_headers(&self, id: u32, headers: Vec<Header>, end: bool) -> io::Result<()> {
        let find = |name| headers.iter().find(|h| h.0 == name).map(|h| h.1.as_str());
        if let Some(status) = find("grpc-status").and_then(|s| s.parse().ok()) {
            self.end(id, status, &unescape(find("grpc-message").unwrap_or("")));
        } else if let Some(http) = find(":status").filter(|s| *s != "200" && !s.starts_with('1')) {
            self.end(id, if http == "401" { 16 } else { 2 }, &format!("HTTP {http}"));
        } else if end {
            self.end(id, 2, "stream ended without a status");
        }
        Ok(())
    }

    fn on_data(&self, id: u32, data: &[u8], end: bool) -> io::Result<()> {
        let call = self.0.lock().unwrap().get(&id).cloned();
        if let Some(c) = call {
            let mut pending = c.pending.lock().unwrap();
            pending.extend_from_slice(data);
            while let Some(m) = take_message(&mut pending)? {
                match &c.on_message {
                    Some(f) => f(&m),
                    None => c.outcome.lock().unwrap().1 = Some(m),
                }
            }
        }
        if end {
            self.end(id, 2, "stream ended without a status");
        }
        Ok(())
    }

    fn on_reset(&self, id: u32, code: u32) {
        self.end(id, 14, &format!("stream reset ({code})"));
    }

    fn on_closed(&self, why: &str) {
        let open = std::mem::take(&mut *self.0.lock().unwrap());
        open.values().for_each(|c| c.finish(14, why));
    }
}

fn unescape(s: &str) -> String {
    let (b, mut o, mut i) = (s.as_bytes(), Vec::new(), 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
        o.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&o).into_owned()
}

impl GrpcClient {
    pub fn connect(host: &str, port: u16, passphrase: &str) -> io::Result<GrpcClient> {
        let addr = std::net::ToSocketAddrs::to_socket_addrs(&(host, port))?.find(|a| a.is_ipv4()).ok_or_else(|| bad("no address"))?;
        let mut tcp = TcpStream::connect_timeout(&addr, Duration::from_secs(3))?;
        tcp.set_nodelay(true)?;
        tcp.set_read_timeout(Some(Duration::from_secs(15)))?; // pings below keep a healthy link well inside this
        tcp.set_write_timeout(Some(Duration::from_secs(5)))?;
        tcp.write_all(PREFACE)?;
        let (conn, calls) = (Conn::new(&tcp)?, Arc::new(Mutex::new(HashMap::new())));
        conn.send(SETTINGS, 0, 0, &[0, 2, 0, 0, 0, 0, 0, 4, 0, 16, 0, 0])?; // ENABLE_PUSH = 0, INITIAL_WINDOW_SIZE = 1 MiB
        let (reader, side) = (conn.clone(), ClientSide(calls.clone()));
        thread::spawn(move || {
            let (ended, pause) = (Mutex::new(false), Condvar::new());
            thread::scope(|s| {
                s.spawn(|| {
                    while pause.wait_timeout_while(ended.lock().unwrap(), Duration::from_secs(5), |e| !*e).unwrap().1.timed_out() {
                        if reader.send(PING, 0, 0, &[0; 8]).is_err() {
                            reader.close();
                        }
                    }
                });
                reader.read_loop(&tcp, &side);
                *ended.lock().unwrap() = true;
                pause.notify_all();
            })
        });
        Ok(GrpcClient { conn, calls, next: Mutex::new(1), authority: format!("{host}:{port}"), passphrase: passphrase.into() })
    }

    pub fn start(&self, path: &str, request: &[u8], on_message: Option<OnMessage>) -> Arc<Call> {
        let call = Arc::new(Call { outcome: Mutex::default(), done: Condvar::new(), pending: Mutex::default(), on_message });
        let bearer = format!("Bearer {}", self.passphrase);
        let mut h = vec![
            (":method", "POST"),
            (":scheme", "http"),
            (":path", path),
            (":authority", &self.authority),
            ("content-type", "application/grpc"),
            ("te", "trailers"),
            ("user-agent", "glasspit/1.0"),
        ];
        if !self.passphrase.is_empty() {
            h.push(("authorization", &bearer));
        }
        let mut next = self.next.lock().unwrap(); // stream ids must reach the wire in increasing order
        let id = *next;
        *next += 2;
        self.calls.lock().unwrap().insert(id, call.clone());
        let sent = self.conn.send(HEADERS, END_HEADERS, id, &Hpack::encode(&h)).and_then(|_| self.conn.send(DATA, END_STREAM, id, &wrap(request)));
        if let Err(e) = sent {
            call.finish(14, &e.to_string());
        }
        if self.conn.closed() {
            call.finish(14, "connection closed");
        }
        call
    }

    pub fn unary(&self, path: &str, request: &[u8], time: Duration) -> Outcome {
        let c = self.start(path, request, None);
        c.wait(time).unwrap_or_else(|| {
            c.finish(4, "no answer from the game");
            c.wait(Duration::ZERO).unwrap()
        })
    }

    pub fn close(&self) {
        self.conn.close();
    }
}

impl Drop for GrpcClient {
    fn drop(&mut self) {
        self.close();
    }
}
