//! The full-screen panel in a window of our own, drawn by face.rs, with no browser behind it. The window never becomes the active one,
//! so a touch on it leaves the game in front. Only the Ship overview is drawn so far; panel.rs with Edge is still the one to use.
use crate::draw::{Area, Canvas};
use crate::face::{Ask, Choice, Face};
use crate::panel::{Kind, Touch, quiet};
use crate::ui;
use serde_json::{Map, Value};
use std::cell::RefCell;
use std::sync::{Arc, Mutex};
use std::thread;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

/// What the panel needs from the program it runs in.
pub trait Source: Send + Sync + 'static {
    fn text(&self) -> Arc<str>;
    fn actions(&self) -> Value;
    fn trigger(&self, name: &str, hold_ms: i64) -> Value;
    fn prefs(&self) -> Map<String, Value>;
    fn save(&self, prefs: Map<String, Value>);
    fn settings(&self);
}

struct Glass {
    face: Face,
    from: Arc<dyn Source>,
    seen: Arc<str>,
    version: i64,
    dc: HDC, // holds the picture
    px: *mut u32,
    size: (i32, i32),
    prefs: Map<String, Value>,
    quick: bool,
}

thread_local!(static GLASS: RefCell<Option<Glass>> = const { RefCell::new(None) });
static WINDOW: Mutex<isize> = Mutex::new(0);

const SAY: u32 = WM_APP + 1;

/// Fills a display, or moves the panel there if it is open.
pub fn open(area: ui::Area, from: Arc<dyn Source>) {
    close();
    thread::spawn(move || {
        let h = ui::window(w!("GlasspitGlass"), w!("Glasspit"), act, WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST, WS_POPUP, HBRUSH::default(), (0, 0));
        *WINDOW.lock().unwrap() = h.0 as isize;
        let Some((dc, px)) = picture(area.w, area.h) else { return };
        let prefs = from.prefs();
        let mut face = Face::new(choice(&prefs));
        face.resize(area.w, area.h, ui::zoom(area));
        GLASS.set(Some(Glass { face, from, seen: "".into(), version: -1, dc, px, size: (area.w, area.h), prefs, quick: false }));
        with(|g| g.look(h));
        unsafe {
            let _ = SetWindowPos(h, Some(HWND_TOPMOST), area.x, area.y, area.w, area.h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            SetTimer(Some(h), 1, 100, None);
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

fn choice(p: &Map<String, Value>) -> Choice {
    let text = |k: &str| p.get(k).and_then(Value::as_str).map(String::from);
    let first = Choice::default();
    Choice {
        skin: text("skin").unwrap_or(first.skin),
        theme: text("theme").unwrap_or_default(),
        count: p.get("count").and_then(Value::as_i64).unwrap_or(0).clamp(-1, 3) as i32,
        pages: p.get("pages").and_then(Value::as_array).map_or(first.pages, |l| l.iter().map(|v| v.as_str().unwrap_or("").into()).collect()),
    }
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
        let now = self.from.text();
        if *now != *self.seen {
            if let Ok(s) = serde_json::from_str::<Value>(&now) {
                let version = s["link"]["actions"].as_i64().unwrap_or(0);
                if version != self.version {
                    self.version = version;
                    let list = self.from.actions();
                    let names = list["actions"].as_array().into_iter().flatten().filter_map(|a| a["action_name"].as_str().map(String::from)).collect::<Vec<_>>();
                    self.face.actions(names.into_iter());
                }
                self.face.update(s);
            }
            self.seen = now;
            let prefs = self.from.prefs();
            if prefs != self.prefs {
                self.face.choose(choice(&prefs));
                self.prefs = prefs;
            }
        }
        for a in self.face.held() {
            self.act(h, a);
        }
        self.show(h);
    }

    fn show(&mut self, h: HWND) {
        // While a finger is down the panel follows it more often than the game sends.
        let quick = self.face.holding();
        if quick != self.quick {
            self.quick = quick;
            unsafe { SetTimer(Some(h), 1, if quick { 16 } else { 100 }, None) };
        }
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

    fn act(&mut self, h: HWND, ask: Ask) {
        match ask {
            Ask::Action(name, hold) => {
                let (from, h) = (self.from.clone(), h.0 as isize);
                // Some actions wait for the game, and the panel goes on meanwhile.
                thread::spawn(move || {
                    let r = from.trigger(&name, hold);
                    if r["ok"] != true {
                        let text = Box::new(r["text"].as_str().unwrap_or("").to_string());
                        let _ = unsafe { PostMessageW(Some(HWND(h as _)), SAY, WPARAM(0), LPARAM(Box::into_raw(text) as isize)) };
                    }
                });
            }
            Ask::Settings => self.from.settings(),
            Ask::Page(i, id) => {
                let mut pages = choice(&self.prefs).pages;
                while pages.len() <= i {
                    pages.push("FLT".into());
                }
                pages[i] = id;
                self.prefs.insert("pages".into(), pages.into());
                self.from.save(self.prefs.clone());
            }
        }
    }

    fn touch(&mut self, h: HWND, t: Touch, (left, top): (i32, i32)) {
        let (x, y) = ((t.x - left) as f32, (t.y - top) as f32);
        match t.kind {
            Kind::Down => self.face.down(t.id, x, y),
            Kind::Move => self.face.moved(t.id, x, y),
            Kind::Cancel => self.face.cancel(t.id),
            Kind::Wheel(by) => self.face.wheel(x, y, by as f32),
            Kind::Up => {
                if let Some(a) = self.face.up(t.id, x, y) {
                    self.act(h, a);
                }
            }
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
        WM_TIMER => with(|g| g.look(h)),
        SAY => {
            let text = unsafe { Box::from_raw(l.0 as *mut String) };
            with(|g| {
                g.face.tell(&text);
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
