//! The panels in windows of our own, drawn by the face folder, with no browser behind them. The windows never become the active one,
//! so a touch on them leaves the game in front. Each has a thread of its own.
use crate::draw::{Area, Canvas};
use crate::face::{Ask, Face};
use crate::face::forms::Press;
use crate::panel::{self, Drag, Kind, Part, Touch, outside, quiet};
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
    picture: Picture,
    area: ui::Area, // where the page shows on the screen
    size: (i32, i32), // of the picture
    small: bool, // one MFD, with a frame round it
    drag: Option<Drag>, // a finger on the frame
    pace: u32, // how often its clock ticks, in milliseconds
    before: Option<isize>, // the window that had the keyboard, while someone writes here
}

/// A picture in memory that Windows can put on the screen.
struct Picture {
    dc: HDC,
    px: *mut u32,
}

thread_local!(static GLASS: RefCell<Option<Glass>> = const { RefCell::new(None) });
/// The windows, the oldest first, with where the page of a small one is.
static WINDOWS: Mutex<Vec<(isize, Option<ui::Area>)>> = Mutex::new(Vec::new());

const NEWS: u32 = WM_APP + 1;
const ANSWER: u32 = WM_APP + 2;
const PICTURE: u32 = WM_APP + 3; // one of a planet came in
const CHOSEN: u32 = WM_APP + 4; // another window changed what the player chose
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
    if matches!(&ask, Ask::Post(p, _) if p == "prefs") {
        let all = WINDOWS.lock().unwrap().clone();
        all.iter().filter(|w| w.0 != h).for_each(|w| tell(w.0, CHOSEN));
    }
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

fn tell(h: isize, what: u32) {
    let _ = unsafe { PostMessageW(Some(HWND(h as _)), what, WPARAM(0), LPARAM(0)) };
}

/// Fills a display, or moves the panel there if it is open. `url` is where the program answers on this PC.
pub fn open(url: &str, area: ui::Area) {
    close();
    start(url, area, None);
}

/// A small window with one MFD.
pub fn window(url: &str, page: &str, area: ui::Area) {
    start(url, area, Some(page.to_uppercase()));
}

fn start(url: &str, area: ui::Area, page: Option<String>) {
    let port = url.trim_end_matches('/').rsplit(':').next().and_then(|p| p.parse().ok()).unwrap_or(80);
    thread::spawn(move || {
        let small = page.is_some();
        let h = ui::window(w!("GlasspitGlass"), w!("Glasspit"), act, WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST, WS_POPUP, HBRUSH::default(), (0, 0));
        let id = h.0 as isize;
        WINDOWS.lock().unwrap().push((id, small.then_some(area)));
        let Some(picture) = picture(area.w, area.h) else { return forget(id) };
        let prefs = fetch(port, &Ask::Get("prefs".into())).and_then(|p| p.as_object().cloned()).unwrap_or_default();
        let mut face = page.map_or_else(|| Face::new(prefs.clone()), |p| Face::small(prefs.clone(), &p));
        face.resize(area.w, area.h, ui::zoom(area));
        let news = Arc::new(Mutex::new(None));
        let (asks, todo) = channel();
        // One after the other, so that what is saved last is what stays.
        thread::spawn(move || todo.into_iter().for_each(|a| answer(port, id, a)));
        GLASS.set(Some(Glass { face, port, news: news.clone(), seen: Instant::now(), lost: false, asks, picture, area, size: (area.w, area.h), small, drag: None, pace: 250, before: None }));
        thread::spawn(move || listen(port, id, news));
        with(|g| g.show(h));
        let a = if small { outside(area) } else { area };
        unsafe {
            let _ = SetWindowPos(h, Some(HWND_TOPMOST), a.x, a.y, a.w, a.h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            SetTimer(Some(h), 1, 250, None);
        }
        ui::run(None);
        GLASS.set(None);
        forget(id);
    });
}

fn forget(h: isize) {
    WINDOWS.lock().unwrap().retain(|w| w.0 != h);
}

/// Closes the panel that fills a display.
pub fn close() {
    let mut all = WINDOWS.lock().unwrap();
    all.iter().filter(|w| w.1.is_none()).for_each(|w| tell(w.0, WM_CLOSE));
    all.retain(|w| w.1.is_some());
}
pub fn close_all() {
    WINDOWS.lock().unwrap().iter().for_each(|w| tell(w.0, WM_CLOSE));
}

/// The windows, the oldest first.
pub fn windows() -> Vec<HWND> {
    WINDOWS.lock().unwrap().iter().map(|w| HWND(w.0 as _)).collect()
}
/// Where the pages of the small windows are.
pub fn small() -> Vec<ui::Area> {
    WINDOWS.lock().unwrap().iter().filter_map(|w| w.1).collect()
}

fn picture(w: i32, h: i32) -> Option<Picture> {
    let info = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
    let info = BITMAPINFO { bmiHeader: info, ..Default::default() };
    unsafe {
        let dc = CreateCompatibleDC(None);
        let mut px = std::ptr::null_mut();
        let b = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut px, None, 0).ok()?;
        SelectObject(dc, b.into());
        Some(Picture { dc, px: px.cast() })
    }
}

impl Drop for Picture {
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
        if self.resizing() {
            return;
        }
        let (w, tall) = self.size;
        let _ = unsafe { GdiFlush() };
        let px = unsafe { std::slice::from_raw_parts_mut(self.picture.px, (w * tall) as usize) };
        let spots = self.face.draw(&mut Canvas { px, at: Area { l: 0, t: 0, r: w, b: tall } });
        if spots.is_empty() {
            return;
        }
        unsafe {
            let (dc, (x, y)) = (GetDC(Some(h)), self.within());
            for s in spots {
                let _ = BitBlt(dc, x + s.l, y + s.t, s.r - s.l, s.b - s.t, Some(self.picture.dc), s.l, s.t, SRCCOPY);
            }
            ReleaseDC(Some(h), dc);
        }
    }

    /// Where the page starts in the window.
    fn within(&self) -> (i32, i32) {
        let a = if self.small { outside(self.area) } else { self.area };
        (self.area.x - a.x, self.area.y - a.y)
    }
    fn resizing(&self) -> bool {
        self.drag.is_some_and(|d| d.part == Part::Resize)
    }

    /// Paints the window, with the frame of a small one.
    fn paint(&self, dc: HDC, r: RECT) {
        let (x, y) = self.within();
        let (w, tall) = self.size;
        unsafe {
            if self.small {
                let a = outside(self.area);
                if !self.resizing() {
                    ExcludeClipRect(dc, x, y, x + w, y + tall);
                }
                let hull = CreateSolidBrush(panel::HULL);
                FillRect(dc, &RECT { left: 0, top: y, right: a.w, bottom: a.h }, hull);
                let _ = DeleteObject(hull.into());
                panel::draw_bar(dc, a.w, ui::zoom(self.area));
                SelectClipRgn(dc, None);
            }
            if !self.resizing() {
                let (l, t) = (r.left.max(x), r.top.max(y));
                let _ = BitBlt(dc, l, t, r.right.min(x + w) - l, r.bottom.min(y + tall) - t, Some(self.picture.dc), l - x, t - y, SRCCOPY);
            }
        }
    }

    /// A finger on the frame: drag the bar to move, drag its left corner to resize, tap its cross to close.
    fn on_frame(&mut self, h: HWND, t: Touch) {
        let Some(d) = self.drag else {
            if t.kind == Kind::Down {
                self.drag = Some(Drag::new(&t, self.area));
            }
            return;
        };
        if t.id != d.finger {
            return;
        }
        match (t.kind, d.part) {
            (Kind::Down | Kind::Wheel(_), _) | (Kind::Move, Part::Close) => {}
            (Kind::Move, _) => self.put(h, d.to(&t)),
            (_, Part::Close) => {
                self.drag = None;
                if t.kind == Kind::Up && d.stayed(&t) {
                    self.act(h, Ask::Close);
                }
            }
            _ => {
                self.drag = None;
                self.fit(h);
                panel::keep(self.area);
                WINDOWS.lock().unwrap().iter_mut().filter(|w| w.0 == h.0 as isize).for_each(|w| w.1 = Some(self.area));
            }
        }
    }
    fn put(&mut self, h: HWND, to: ui::Area) {
        self.area = to;
        let a = outside(to);
        unsafe {
            let _ = SetWindowPos(h, None, a.x, a.y, a.w, a.h, SWP_NOZORDER | SWP_NOACTIVATE);
            if self.resizing() {
                let _ = InvalidateRect(Some(h), None, false);
            }
        }
    }
    /// Makes the page as large as its place, on the display that it is on now.
    fn fit(&mut self, h: HWND) {
        let a = self.area;
        if self.size != (a.w, a.h) {
            let Some(new) = picture(a.w, a.h) else { return };
            self.picture = new;
            self.size = (a.w, a.h);
        }
        self.face.resize(a.w, a.h, ui::zoom(a));
        self.put(h, a);
        self.show(h);
        let _ = unsafe { InvalidateRect(Some(h), None, false) };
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
        // With more than one window open, only the oldest speaks.
        let speaks = || WINDOWS.lock().unwrap().first().is_none_or(|w| w.0 == h.0 as isize);
        match &ask {
            Ask::Sound { .. } if !speaks() => {}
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

    fn touch(&mut self, h: HWND, t: Touch) {
        let a = self.area;
        if self.small && (self.drag.is_some_and(|d| d.finger == t.id) || t.kind == Kind::Down && !a.contains(t.x, t.y)) {
            return self.on_frame(h, t);
        }
        let (x, y) = ((t.x - a.x) as f32, (t.y - a.y) as f32);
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
        WM_TIMER if w.0 == 2 => _ = unsafe { DestroyWindow(h) },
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
        CHOSEN => with(|g| _ = g.asks.send(Ask::Get("prefs".into()))),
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
            with(|g| g.paint(dc, p.rcPaint));
            let _ = EndPaint(h, &p);
        },
        WM_ERASEBKGND => return LRESULT(1),
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => {
            return unsafe {
                quiet(h, m, w, l, |t| with(|g| g.touch(h, t)))
            };
        }
    }
    LRESULT(0)
}
