//! The full-screen panel in a window of our own, drawn by face.rs, with no browser behind it. The window never becomes the active one,
//! so a touch on it leaves the game in front. Not every page is drawn yet, so panel.rs with Edge is still the one to use.
use crate::draw::{Area, Canvas};
use crate::face::{Ask, Face};
use crate::face::forms::Press;
use crate::panel::{self, Kind, Touch, quiet};
use crate::{sound, spotter, ui};
use serde_json::Value;
use std::cell::RefCell;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpStream};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

struct Glass {
    face: Face,
    port: u16,
    news: Arc<Mutex<Option<String>>>, // the latest from the game, until it is shown
    seen: Instant,
    lost: bool,
    asks: Sender<Ask>,
    dc: HDC, // holds the picture
    px: *mut u32,
    size: (i32, i32),
    pace: u32, // how often its clock ticks, in milliseconds
    before: Option<isize>, // the window that had the keyboard, while someone writes here
}

thread_local!(static GLASS: RefCell<Option<Glass>> = const { RefCell::new(None) });
static WINDOW: Mutex<isize> = Mutex::new(0);

const NEWS: u32 = WM_APP + 1;
const ANSWER: u32 = WM_APP + 2;
const PICTURE: u32 = WM_APP + 3; // one of a planet came in
type Answer = (Ask, Option<Value>);

/// Asks the program that this panel belongs to, hub or companion, the same way as its web pages do.
fn request(port: u16, method: &str, path: &str, body: &str) -> io::Result<BufReader<TcpStream>> {
    let mut c = TcpStream::connect((Ipv4Addr::LOCALHOST, port))?;
    c.write_all(format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Glasspit: 1\r\nContent-Length: {}\r\n\r\n{body}", body.len()).as_bytes())?;
    let mut r = BufReader::with_capacity(8192, c);
    let mut line = String::new();
    r.read_line(&mut line)?;
    if line.split(' ').nth(1) != Some("200") {
        return Err(io::Error::other(line));
    }
    while line.trim_end() != "" {
        line.clear();
        r.read_line(&mut line)?;
    }
    Ok(r)
}
fn fetch(port: u16, ask: &Ask) -> Option<Value> {
    let mut r = match ask {
        Ask::Get(path) => request(port, "GET", &format!("/api/{path}"), ""),
        Ask::Post(path, body) => request(port, "POST", &format!("/api/{path}"), &body.to_string()),
        _ => return None,
    }
    .ok()?;
    let mut all = vec![];
    r.read_to_end(&mut all).ok()?;
    serde_json::from_slice(&all).ok()
}
fn answer(port: u16, h: isize, ask: Ask) {
    let r = fetch(port, &ask);
    let all: *mut Answer = Box::into_raw(Box::new((ask, r)));
    if unsafe { PostMessageW(Some(HWND(h as _)), ANSWER, WPARAM(0), LPARAM(all as isize)) }.is_err() {
        drop(unsafe { Box::from_raw(all) });
    }
}

/// Hears what is new from the game for as long as the window is there.
fn listen(port: u16, h: isize, news: Arc<Mutex<Option<String>>>) {
    let there = || unsafe { IsWindow(Some(HWND(h as _))) }.as_bool();
    while there() {
        if let Ok(mut r) = request(port, "GET", "/events", "") {
            let _ = r.get_ref().set_read_timeout(Some(Duration::from_secs(12)));
            let mut line = String::new();
            while there() && r.read_line(&mut line).is_ok_and(|n| n > 0) {
                if let Some(s) = line.strip_prefix("data: ") {
                    // Only the first one has to say so, as the window takes the last.
                    if news.lock().unwrap().replace(s.into()).is_none() {
                        let _ = unsafe { PostMessageW(Some(HWND(h as _)), NEWS, WPARAM(0), LPARAM(0)) };
                    }
                }
                line.clear();
            }
        }
        thread::sleep(Duration::from_millis(1500));
    }
}

/// Fills a display, or moves the panel there if it is open. `port` is where the program answers on this PC.
pub fn open(area: ui::Area, port: u16) {
    close();
    thread::spawn(move || {
        let h = ui::window(w!("GlasspitGlass"), w!("Glasspit"), act, WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST, WS_POPUP, HBRUSH::default(), (0, 0));
        *WINDOW.lock().unwrap() = h.0 as isize;
        let Some((dc, px)) = picture(area.w, area.h) else { return };
        let prefs = fetch(port, &Ask::Get("prefs".into())).and_then(|p| p.as_object().cloned()).unwrap_or_default();
        let mut face = Face::new(prefs);
        face.resize(area.w, area.h, ui::zoom(area));
        let (news, id) = (Arc::new(Mutex::new(None)), h.0 as isize);
        let (asks, todo) = channel();
        // One after the other, so that what is saved last is what stays.
        thread::spawn(move || todo.into_iter().for_each(|a| answer(port, id, a)));
        GLASS.set(Some(Glass { face, port, news: news.clone(), seen: Instant::now(), lost: false, asks, dc, px, size: (area.w, area.h), pace: 250, before: None }));
        thread::spawn(move || listen(port, id, news));
        with(|g| g.show(h));
        unsafe {
            let _ = SetWindowPos(h, Some(HWND_TOPMOST), area.x, area.y, area.w, area.h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            SetTimer(Some(h), 1, 250, None);
        }
        ui::run(None);
        GLASS.set(None);
    });
}

pub fn close() {
    let h = std::mem::take(&mut *WINDOW.lock().unwrap());
    if h != 0 {
        let _ = unsafe { PostMessageW(Some(HWND(h as _)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
}

pub fn window() -> HWND {
    HWND(*WINDOW.lock().unwrap() as _)
}

/// A picture in memory that Windows can put on the screen.
fn picture(w: i32, h: i32) -> Option<(HDC, *mut u32)> {
    let info = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
    let info = BITMAPINFO { bmiHeader: info, ..Default::default() };
    unsafe {
        let dc = CreateCompatibleDC(None);
        let mut px = std::ptr::null_mut();
        let b = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut px, None, 0).ok()?;
        SelectObject(dc, b.into());
        Some((dc, px.cast()))
    }
}

impl Drop for Glass {
    fn drop(&mut self) {
        unsafe {
            let b = GetCurrentObject(self.dc, OBJ_BITMAP);
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(b);
        }
    }
}

impl Glass {
    /// Takes what is new from the game and puts it on the screen.
    fn look(&mut self, h: HWND) {
        let news = self.news.lock().unwrap().take();
        if let Some(s) = news.and_then(|s| serde_json::from_str(&s).ok()) {
            (self.seen, self.lost) = (Instant::now(), false);
            self.face.update(s);
        } else if !self.lost && self.seen.elapsed() > Duration::from_secs(4) {
            self.lost = true;
            self.face.lost();
        }
        self.face.held();
        self.show(h);
    }

    fn show(&mut self, h: HWND) {
        for a in self.face.asks() {
            self.act(h, a);
        }
        let pace = self.face.pace();
        if pace != self.pace {
            self.pace = pace;
            unsafe { SetTimer(Some(h), 1, pace, None) };
        }
        self.keyboard(h);
        let (w, tall) = self.size;
        let _ = unsafe { GdiFlush() };
        let px = unsafe { std::slice::from_raw_parts_mut(self.px, (w * tall) as usize) };
        let spots = self.face.draw(&mut Canvas { px, at: Area { l: 0, t: 0, r: w, b: tall } });
        if spots.is_empty() {
            return;
        }
        unsafe {
            let dc = GetDC(Some(h));
            for s in spots {
                let _ = BitBlt(dc, s.l, s.t, s.r - s.l, s.b - s.t, Some(self.dc), s.l, s.t, SRCCOPY);
            }
            ReleaseDC(Some(h), dc);
        }
    }

    /// Writing in a text field needs the real keyboard, so only then this window gets it. Afterwards it goes back to the game.
    fn keyboard(&mut self, h: HWND) {
        let front = unsafe { GetForegroundWindow() };
        match (self.face.typing(), self.before) {
            (true, None) => {
                self.before = Some(front.0 as isize);
                panel::give_focus(h);
            }
            (false, Some(before)) => {
                self.before = None;
                if front == h {
                    panel::give_focus(HWND(before as _));
                }
            }
            _ => {}
        }
    }
    fn key(&mut self, h: HWND, k: Press) {
        self.face.typed(k);
        self.show(h);
    }

    fn act(&mut self, h: HWND, ask: Ask) {
        match &ask {
            Ask::Paste(name) => self.face.pasted(name, &spotter::copied_text().unwrap_or_default()),
            Ask::Sound { tone, volume, say } => sound::play(tone.clone(), *volume, say.clone()),
            Ask::Quiet => sound::hush(),
            // If the window went at once, Windows would finish the touch on whatever is behind it.
            Ask::Close => _ = unsafe { SetTimer(Some(h), 2, 400, None) },
            Ask::Browser => ui::open(&format!("http://127.0.0.1:{}/", self.port)),
            Ask::Picture(name) => {
                let (port, h, name) = (self.port, h.0 as isize, name.clone());
                thread::spawn(move || {
                    let mut file = vec![];
                    if request(port, "GET", &format!("/api/picture/{name}"), "").is_ok_and(|mut r| r.read_to_end(&mut file).is_ok()) {
                        let all: *mut (String, Vec<u8>) = Box::into_raw(Box::new((name, file)));
                        if unsafe { PostMessageW(Some(HWND(h as _)), PICTURE, WPARAM(0), LPARAM(all as isize)) }.is_err() {
                            drop(unsafe { Box::from_raw(all) });
                        }
                    }
                });
            }
            // Some actions wait for the game, and the rest goes on meanwhile.
            Ask::Post(p, _) if p == "action" => {
                let (port, h) = (self.port, h.0 as isize);
                thread::spawn(move || answer(port, h, ask));
            }
            _ => _ = self.asks.send(ask),
        }
    }

    fn touch(&mut self, h: HWND, t: Touch, (left, top): (i32, i32)) {
        let (x, y) = ((t.x - left) as f32, (t.y - top) as f32);
        match t.kind {
            Kind::Down => self.face.down(t.id, x, y),
            Kind::Move => self.face.moved(t.id, x, y),
            Kind::Cancel => self.face.cancel(t.id),
            Kind::Wheel(by) => self.face.wheel(x, y, by as f32),
            Kind::Up => self.face.up(t.id, x, y),
        }
        // Moves come faster than the screen shows them, so they wait for the clock.
        if t.kind != Kind::Move {
            self.show(h);
        }
    }
}

fn with(f: impl FnOnce(&mut Glass)) {
    GLASS.with(|g| {
        if let Ok(mut g) = g.try_borrow_mut()
            && let Some(g) = g.as_mut()
        {
            f(g);
        }
    });
}

unsafe extern "system" fn act(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_TIMER if w.0 == 2 => close(),
        WM_TIMER => with(|g| g.look(h)),
        WM_CHAR => {
            let c = match w.0 { 8 => Some(Press::Back), 13 => Some(Press::Enter), _ => char::from_u32(w.0 as u32).map(Press::Char) };
            with(|g| {
                if w.0 == 22 {
                    let copied = spotter::copied_text().unwrap_or_default();
                    g.face.paste(&copied);
                    g.show(h);
                } else if let Some(c) = c {
                    g.key(h, c);
                }
            });
        }
        WM_KEYDOWN => {
            let k = match VIRTUAL_KEY(w.0 as u16) { VK_LEFT => Press::Left, VK_RIGHT => Press::Right, VK_HOME => Press::Home, VK_END => Press::End, VK_DELETE => Press::Delete, VK_ESCAPE => Press::Enter, _ => return LRESULT(0) };
            with(|g| g.key(h, k));
        }
        NEWS => with(|g| g.look(h)),
        ANSWER => {
            let (ask, r) = *unsafe { Box::from_raw(l.0 as *mut Answer) };
            with(|g| {
                g.face.answered(&ask, r);
                g.show(h);
            });
        }
        PICTURE => {
            let (name, file) = *unsafe { Box::from_raw(l.0 as *mut (String, Vec<u8>)) };
            with(|g| {
                g.face.pictured(&name, file);
                g.show(h);
            });
        }
        WM_PAINT => unsafe {
            let mut p = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut p);
            let r = p.rcPaint;
            with(|g| _ = BitBlt(dc, r.left, r.top, r.right - r.left, r.bottom - r.top, Some(g.dc), r.left, r.top, SRCCOPY));
            let _ = EndPaint(h, &p);
        },
        WM_ERASEBKGND => return LRESULT(1),
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => {
            return unsafe {
                quiet(h, m, w, l, |t| {
                    let at = crate::panel::bounds(h);
                    with(|g| g.touch(h, t, (at.x, at.y)));
                })
            };
        }
    }
    LRESULT(0)
}
