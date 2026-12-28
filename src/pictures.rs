//! Flat maps of the planets that the player added from their own files. They stay in a folder beside the hub and go only to paired devices.
use crate::atlas::now;
use crate::web::{Out, Request, Store, refuse, reply, reply_json};
use serde_json::{Map, Value, json};
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicI64, Ordering::SeqCst};

pub const LARGEST: usize = 16 << 20;

pub struct Pictures {
    dir: PathBuf,
    known: Vec<String>,
    gate: Mutex<()>,
    version: AtomicI64, // 0 when there are none; a change tells the pages to look again
}

fn kind(b: &[u8]) -> Option<&'static str> {
    match b {
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', _, ..] => Some("image/webp"),
        [0xFF, 0xD8, 0xFF, _, ..] => Some("image/jpeg"),
        [0x89, b'P', b'N', b'G', _, _, _, _, _, ..] => Some("image/png"),
        _ => None,
    }
}

impl Pictures {
    pub fn new(dir: PathBuf, bodies: &[String]) -> Pictures {
        let known = bodies.iter().flat_map(|b| [b.clone(), format!("{b}-small")]).collect();
        let p = Pictures { dir, known, gate: Mutex::new(()), version: AtomicI64::new(0) };
        p.count();
        p
    }

    pub fn version(&self) -> i64 {
        self.version.load(SeqCst)
    }

    /// How each picture lies on its body. The page works that out and only reads it back, so just numbers for known names are kept.
    fn layout(&self) -> PathBuf {
        self.dir.join("layout.json")
    }

    /// Only known names have one, so a made-up name can't lead out of the folder.
    fn file(&self, name: &str) -> Option<PathBuf> {
        self.known.iter().any(|k| k == name).then(|| self.dir.join(format!("{name}.img")))
    }

    fn count(&self) {
        let any = fs::read_dir(&self.dir).is_ok_and(|mut d| d.any(|f| f.is_ok_and(|f| f.path().extension().is_some_and(|e| e == "img"))));
        const NEW_YEAR: i64 = 1767225600; // 2026
        self.version.store(if any { (self.version() + 1).max(now() as i64 - NEW_YEAR) } else { 0 }, SeqCst);
    }

    /// For the PC and every paired device.
    pub fn read(&self, r: &Request, out: Out) -> io::Result<bool> {
        if r.is("GET", "/api/pictures") {
            let layout = Store::load(&self.layout());
            let there = self.known.iter().filter(|n| self.file(n).is_some_and(|f| f.exists()));
            let all: Map<String, Value> = there.map(|n| (n.clone(), layout.map(n).into())).collect();
            return reply_json(out, &all.into()).map(|_| true);
        }
        let Some(name) = r.path.strip_prefix("/api/picture/").filter(|_| r.method == "GET") else { return Ok(false) };
        let bytes = self.file(name).and_then(|f| fs::read(f).ok()).unwrap_or_default();
        match kind(&bytes) {
            Some(kind) => reply(out, "200 OK", kind, &bytes, "Cache-Control: private, max-age=31536000, immutable\r\n")?,
            None => refuse(out, "404 Not Found", "")?,
        }
        Ok(true)
    }

    /// Only for the page on this PC.
    pub fn write(&self, r: &Request, out: Out) -> io::Result<bool> {
        if r.method != "POST" {
            return Ok(false);
        }
        let gate = self.gate.lock().unwrap();
        if let Some(name) = r.path.strip_prefix("/api/picture/") {
            let Some(file) = self.file(name).filter(|_| kind(&r.body).is_some()) else {
                return refuse(out, "400 Bad Request", "Not a planet picture").map(|_| true);
            };
            fs::create_dir_all(&self.dir)?;
            fs::write(file, &r.body)?;
        } else if r.path == "/api/pictures" {
            let (m, old, mut keep) = (r.json()?, Store::load(&self.layout()), Map::new());
            for name in &self.known {
                let Some(v) = m.get(name).or(old.get(name)).filter(|v| v.is_object()) else { continue };
                let numbers = ["shift", "lift"].iter().filter(|k| v[**k].is_number()).map(|k| (k.to_string(), v[*k].clone()));
                keep.insert(name.clone(), numbers.collect::<Map<_, _>>().into());
            }
            fs::create_dir_all(&self.dir)?;
            Store::save(&self.layout(), &keep.into())?;
            self.count();
        } else if r.path == "/api/nopictures" {
            for file in self.known.iter().filter_map(|n| self.file(n)).chain([self.layout()]) {
                if file.exists() {
                    fs::remove_file(file)?;
                }
            }
            self.count();
        } else {
            return Ok(false);
        }
        drop(gate);
        reply_json(out, &json!({}))?;
        Ok(true)
    }
}
