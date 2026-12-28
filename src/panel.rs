//! The panels on this PC: one that fills a display, and any number of small windows with one MFD each. glass.rs draws them.
//! With --edge the page is shown in Edge windows instead, under an invisible touch layer. Edge would take focus from the
//! game on every tap; the layer refuses focus and passes the touches to the page.
use crate::glass;
use crate::game::wait_ms;
use crate::secret;
use crate::ui::{self, Area};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, w};

type Save = Box<dyn Fn(String) + Send + Sync>;

/// What all the windows share, on the thread that runs the program's windows.
struct Desk {
    window: isize, // hidden; it runs the jobs that belong on that thread
    profile: &'static str,
    save: Save,
}

static DESK: OnceLock<Desk> = OnceLock::new();
static PANES: Mutex<Vec<Arc<Pane>>> = Mutex::new(Vec::new());
static LAST: Mutex<Option<Area>> = Mutex::new(None); // where the newest small window stood

const JOB: u32 = WM_APP;
type Job = Box<dyn FnOnce() + Send>;

/// Called once on the thread that runs the program's windows. The hub and the companion each need their own Edge profile.
/// `save` keeps the place of the last small window, which comes back as `last`.
pub fn init(profile: &'static str, last: &str, save: impl Fn(String) + Send + Sync + 'static) {
    *LAST.lock().unwrap() = ui::area(last);
    let h = ui::window(w!("GlasspitPanes"), w!(""), desk_proc, WS_EX_TOOLWINDOW, WS_POPUP, Default::default(), (0, 0));
    let _ = DESK.set(Desk { window: h.0 as isize, profile, save: Box::new(save) });
}

fn on_desk(wait: bool, job: impl FnOnce() + Send + 'static) {
    let Some(desk) = DESK.get() else { return };
    let (h, job) = (HWND(desk.window as _), Box::into_raw(Box::new(Box::new(job) as Job)));
    unsafe {
        if wait {
            SendMessageW(h, JOB, None, Some(LPARAM(job as isize)));
        } else if PostMessageW(Some(h), JOB, WPARAM(0), LPARAM(job as isize)).is_err() {
            drop(Box::from_raw(job));
        }
    }
}

unsafe extern "system" fn desk_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        JOB => unsafe { Box::from_raw(l.0 as *mut Job)() },
        WM_TIMER => all().iter().filter(|p| !p.check()).for_each(drop_pane),
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    }
    LRESULT(0)
}

pub fn all() -> Vec<Arc<Pane>> {
    PANES.lock().unwrap().clone()
}

fn get(id: &str) -> Option<Arc<Pane>> {
    PANES.lock().unwrap().iter().find(|p| p.id == id).cloned()
}

/// Looks after the windows a few times a second, for as long as there are any.
fn attend() {
    let Some(desk) = DESK.get() else { return };
    let h = HWND(desk.window as _);
    unsafe {
        if PANES.lock().unwrap().is_empty() {
            let _ = KillTimer(Some(h), 1);
        } else {
            SetTimer(Some(h), 1, 300, None);
        }
    }
}

pub fn edge_path() -> Option<PathBuf> {
    let (mut b, mut size) = ([0u16; 512], 1024);
    let key = w!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\msedge.exe");
    unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key, None, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut size)) }.ok().ok()?;
    let path = PathBuf::from(String::from_utf16_lossy(&b[..size as usize / 2]).trim_end_matches('\0'));
    path.exists().then_some(path)
}

/// Whether the panels are shown in Edge, as they were before glass.rs drew them.
fn in_edge() -> bool {
    ui::flag("--edge")
}

/// The panel that fills a display. `url` is where the program answers on this PC.
pub fn full(url: &str, area: Area) {
    if in_edge() { open(url, area) } else { glass::open(url, area) }
}

/// A small window with one MFD. Open as many as you like; each keeps its own page.
pub fn small(url: &str, page: &str) {
    if in_edge() {
        window(url, page);
    } else if let Some(area) = spot() {
        glass::window(url, page, area);
    }
}

/// Fills a display with Edge. Call open and window from a background thread: they wait for Edge.
pub fn open(url: &str, area: Area) {
    if let Some(p) = all().into_iter().find(|p| !p.small) {
        return on_desk(true, move || {
            p.change(|s| s.area = area);
            p.place();
        });
    }
    start(url, "", area, false);
}

/// The display the browser is on, when someone asks for the full-screen panel from a browser tab.
pub fn here() -> Area {
    ui::screen_of(unsafe { GetForegroundWindow() }).area
}

pub fn window(url: &str, page: &str) {
    if let Some(area) = spot() {
        start(url, page, area, true);
    }
}

/// Where a new small window goes: where the last one was, but not right over one that is open.
fn spot() -> Option<Area> {
    let screens = ui::screens();
    let main = screens.iter().find(|s| s.primary).or(screens.first())?;
    let (work, zoom) = (main.work, ui::zoom(main.area));
    let scale = |n: i32| (n as f32 * zoom) as i32;
    // The bar above the page must stay within reach.
    let seen = |a: &Area| screens.iter().any(|s| s.work.contains(a.x + a.w / 2, a.y + 1));
    let last = LAST.lock().unwrap().filter(|a| a.w >= LEAST && a.h >= LEAST && seen(a));
    let mut area = last.unwrap_or_else(|| {
        let (w, h) = (scale(560), scale(680).min(work.h - scale(80)));
        Area { x: work.x + (work.w - w) / 2, y: work.y + (work.h - h) / 2, w, h }
    });
    let taken: Vec<Area> = all().iter().filter(|p| p.small).map(|p| p.now().area).chain(glass::small()).collect();
    if taken.iter().any(|p| (p.x - area.x).abs() < 20 && (p.y - area.y).abs() < 20) {
        let on = screens.iter().find(|s| s.work.contains(area.x + area.w / 2, area.y + 1)).map_or(work, |s| s.work);
        (area.x, area.y) = free(area, on, scale(48), &taken);
    }
    Some(area)
}

/// Where the last window's place is taken: the spot on the same screen that covers the least of the others, the nearest of those.
/// All of the window stays on the screen, with room for its bar above.
pub fn free(area: Area, screen: Area, bar: i32, taken: &[Area]) -> (i32, i32) {
    let (right, low) = ((screen.x + screen.w - area.w).max(screen.x), (screen.y + screen.h - area.h).max(screen.y + bar));
    let steps = |from: i32, to: i32| (from..to).step_by(bar.max(1) as usize).chain([to]);
    let both = |a: i32, long: i32, b: i32, wide: i32| ((a + long).min(b + wide) - a.max(b)).max(0) as f64;
    let cost = |&(x, y): &(i32, i32)| {
        let covered: f64 = taken.iter().map(|p| both(x, area.w, p.x, p.w) * both(y, area.h, p.y - bar, p.h + bar)).sum();
        covered + ((x - area.x).abs() + (y - area.y).abs()) as f64 / 1e6
    };
    steps(screen.y + bar, low).flat_map(|y| steps(screen.x, right).map(move |x| (x, y))).min_by(|a, b| cost(a).total_cmp(&cost(b))).unwrap()
}

/// Remembers where the last small window was left.
pub fn keep(a: Area) {
    *LAST.lock().unwrap() = Some(a);
    DESK.get().iter().for_each(|d| (d.save)(format!("{},{},{},{}", a.x, a.y, a.w, a.h)));
}

/// Leaves out what this one page never needs, and lets all windows share one process for it, which saves memory.
const LIGHTER: [&str; 7] = [
    "--process-per-site",
    "--disable-extensions",
    "--disable-component-extensions-with-background-pages",
    "--disable-background-networking",
    "--disable-component-update",
    "--disable-default-apps",
    "--disable-features=msImplicitSignin,SpareRendererForSitePerProcess,Translate,OptimizationHints,MediaRouter",
];

fn start(url: &str, page: &str, area: Area, small: bool) {
    let Some(desk) = DESK.get() else { return }; // running without windows
    let page: String = page.chars().filter(char::is_ascii_alphanumeric).collect();
    let Some(edge) = edge_path() else {
        return ui::open(&if small { format!("{url}?single={page}") } else { url.into() });
    };
    let (before, old) = (unsafe { GetForegroundWindow() }, browsers());
    let p = Arc::new(Pane { id: secret::hex(&secret::random::<4>()), small, shown: Mutex::new(Shown { area, ..Shown::default() }), listeners: Mutex::default() });
    let me = p.clone();
    on_desk(true, move || {
        me.build();
        PANES.lock().unwrap().push(me);
        attend();
    });
    let id = &p.id;
    let (single, size) = if small { (format!("&single={page}"), &["--window-size=560,680"][..]) } else { (String::new(), &[][..]) };
    // Private window, sign-in off: a plain new profile makes Edge sign in with the Windows account and sync into it.
    // Touches passed on by the layer don't count as touches to Edge, so it has to be told that warnings may make a sound.
    let profile = std::env::temp_dir().join(desk.profile);
    let started = Command::new(edge)
        .raw_arg(format!("--app=\"{url}?panel={id}{single}\" --user-data-dir=\"{}\"", profile.display()))
        .args(["--inprivate", "--disable-sync", "--allow-browser-signin=false"])
        .args(["--no-first-run", "--no-default-browser-check", "--autoplay-policy=no-user-gesture-required"])
        .args(LIGHTER)
        .args(size)
        .spawn();
    // A new Edge window takes focus when it opens, and sometimes again a moment later. Return it to whatever had it.
    let (mut found, mut clear) = (false, 0);
    for _ in 0..if started.is_ok() { 400 } else { 0 } {
        wait_ms(50);
        let (now, s) = (unsafe { GetForegroundWindow() }, p.now());
        let ours = if found { now == s.edge() } else { now != before && !old.contains(&now) && browsers().contains(&now) };
        if ours && !s.typing {
            give_focus(before);
            clear = 0;
        } else if found {
            clear += 1;
            if clear == 20 {
                break;
            }
        }
        // The page calls itself by the pane's id until it hears that it was found.
        if !found && let Some(h) = browsers().into_iter().find(|h| title(*h).contains(id)) {
            let (me, h) = (p.clone(), h.0 as isize);
            on_desk(true, move || me.adopt(h));
            found = true;
        }
    }
    if !found {
        on_desk(false, move || drop_pane(&p));
    }
}

fn drop_pane(p: &Arc<Pane>) {
    PANES.lock().unwrap().retain(|x| !Arc::ptr_eq(x, p));
    p.dispose();
    attend();
}

/// The touches on one window, as its page wants them.
pub fn listen(id: &str) -> Option<Receiver<String>> {
    let (p, (send, receive)) = (get(id)?, sync_channel(1024));
    let mut l = p.listeners.lock().unwrap();
    if p.now().window != 0 {
        let _ = send.try_send(READY.into());
    }
    l.push(send);
    drop(l);
    Some(receive)
}

/// The page says how much of its window the title bar and borders take.
pub fn trim(id: String, top: i32, side: i32) {
    on_desk(false, move || get(&id).iter().for_each(|p| p.trim(top, side)));
}

/// Writing in a text field needs the real keyboard, so only then Edge gets focus and the layer steps
/// aside. Afterwards focus goes back to the game.
pub fn allow_typing(id: String, on: bool) {
    on_desk(false, move || get(&id).iter().for_each(|p| p.typing(on)));
}

/// Usually asked for by a tap. If the window went at once, Windows would finish that touch on whatever
/// is behind it and make that the active window, so wait until the finger is long gone.
pub fn close(id: String) {
    let Some(p) = get(&id) else { return };
    thread::spawn(move || {
        wait_ms(400);
        on_desk(false, move || drop_pane(&p));
    });
}

pub fn close_full() {
    glass::close();
    on_desk(false, || all().iter().filter(|p| !p.small).for_each(drop_pane));
}

/// On the windows' thread.
pub fn close_all() {
    glass::close_all();
    all().iter().for_each(drop_pane);
}

pub fn settle(now: i32, next: i32) -> i32 {
    if next < now && now - next <= 4 { now } else { next }
}

pub const LEAST: i32 = 240; // how small a window can be made
const READY: &str = "{\"kind\":\"ready\"}";

/// One Edge window, the touch layer over it and, for a small window, the frame around it.
pub struct Pane {
    pub id: String,
    pub small: bool,
    shown: Mutex<Shown>, // changed only on the windows' thread, and never kept locked while a window is told something
    listeners: Mutex<Vec<SyncSender<String>>>,
}

#[derive(Clone, Copy, Default)]
struct Shown {
    window: isize, // Edge's
    layer: isize,
    frame: isize,
    before: isize, // what had focus before typing
    area: Area,    // where the page shows
    asked: Area,   // where Edge's window should be
    top: i32,
    side: i32,
    tries: i32,
    away: bool,
    typing: bool,
    drag: Option<Drag>,
}

/// A finger on the frame.
#[derive(Clone, Copy)]
pub struct Drag {
    pub finger: u32,
    pub part: Part,
    pub from: (i32, i32),
    pub start: Area,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Part {
    Move,
    Resize,
    Close,
}

/// The height of the bar above a small window.
pub fn bar(a: Area) -> i32 {
    (40.0 * ui::zoom(a)) as i32
}
/// The frame round a page, with its bar above it and a thin line on the other sides.
pub fn outside(a: Area) -> Area {
    let (bar, line) = (bar(a), bar(a) / 5);
    Area { x: a.x - line, y: a.y - bar, w: a.w + 2 * line, h: a.h + bar + line }
}

impl Drag {
    /// A finger that comes down on the frame round a page.
    pub fn new(t: &Touch, page: Area) -> Drag {
        let (r, corner) = (outside(page), bar(page) * 5 / 4);
        let part = if t.x >= r.x + r.w - corner {
            Part::Close
        } else if t.x < r.x + corner {
            Part::Resize
        } else {
            Part::Move
        };
        Drag { finger: t.id, part, from: (t.x, t.y), start: page }
    }
    /// Where the page goes while the finger is here. When it is resized, the bottom right corner stays put.
    pub fn to(&self, t: &Touch) -> Area {
        let (dx, dy, a) = (t.x - self.from.0, t.y - self.from.1, self.start);
        match self.part {
            Part::Move => Area { x: a.x + dx, y: a.y + dy, ..a },
            Part::Resize => {
                let (w, h) = ((a.w - dx).max(LEAST), (a.h - dy).max(LEAST));
                Area { x: a.x + a.w - w, y: a.y + a.h - h, w, h }
            }
            Part::Close => a,
        }
    }
    /// Whether the finger is still about where it came down.
    pub fn stayed(&self, t: &Touch) -> bool {
        let near = bar(self.start);
        (t.x - self.from.0).abs() < near && (t.y - self.from.1).abs() < near
    }
}

impl Shown {
    fn edge(&self) -> HWND {
        HWND(self.window as _)
    }
    fn layer(&self) -> HWND {
        HWND(self.layer as _)
    }
    fn frame(&self) -> HWND {
        HWND(self.frame as _)
    }
    fn alive(&self) -> bool {
        self.window != 0 && unsafe { IsWindow(Some(self.edge())) }.as_bool()
    }
}

impl Pane {
    fn now(&self) -> Shown {
        *self.shown.lock().unwrap()
    }
    fn change<T>(&self, f: impl FnOnce(&mut Shown) -> T) -> T {
        f(&mut self.shown.lock().unwrap())
    }
    pub fn area(&self) -> Area {
        self.now().area
    }
    pub fn window(&self) -> HWND {
        self.now().edge()
    }
    pub fn covered(&self) -> bool {
        let s = self.now();
        unsafe { IsWindowVisible(s.layer()) }.as_bool() && bounds(s.layer()) == s.area && bounds(s.edge()) == s.asked && above(s.layer(), s.edge())
    }

    fn build(&self) {
        let quiet = |class: PCWSTR, title: PCWSTR, proc: ui::Proc, ex: WINDOW_EX_STYLE, back: HBRUSH| {
            let h = ui::window(class, title, proc, ex | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST, WS_POPUP, back, (0, 0));
            h.0 as isize
        };
        let layer = quiet(w!("GlasspitTouch"), w!("Glasspit touch layer"), layer_proc, WS_EX_LAYERED, HBRUSH(unsafe { GetStockObject(BLACK_BRUSH) }.0));
        let _ = unsafe { SetLayeredWindowAttributes(HWND(layer as _), COLORREF(0), 2, LWA_ALPHA) };
        self.change(|s| s.layer = layer);
        if self.small {
            let frame = quiet(w!("GlasspitFrame"), w!("Glasspit"), frame_proc, WINDOW_EX_STYLE(0), unsafe { CreateSolidBrush(HULL) });
            self.change(|s| s.frame = frame);
            self.put_frame(false);
        }
    }

    fn adopt(&self, window: isize) {
        self.change(|s| s.window = window);
        let h = HWND(window as _);
        unsafe { SetWindowLongW(h, GWL_STYLE, GetWindowLongW(h, GWL_STYLE) & !(WS_CAPTION | WS_THICKFRAME).0 as i32) };
        self.place();
        self.send(READY.into());
    }

    /// Edge goes below the frame and the touch layer. Its title bar and thin borders are pushed outside the area and clipped off.
    /// Edge sometimes undoes the clipping, so the frame covers them as well.
    fn place(&self) {
        if !self.now().alive() {
            return;
        }
        let (s, edge, bar) = self.change(|s| {
            let edge = s.side / 2;
            let bar = (s.top - edge).max(0); // the measured height includes the bottom border
            let want = Area { x: s.area.x - edge, y: s.area.y - bar, w: s.area.w + s.side, h: s.area.h + s.top };
            if want != s.asked {
                (s.asked, s.tries) = (want, 0);
            }
            (*s, edge, bar)
        });
        // Without NOSENDCHANGING, Windows would cut a window that has to be larger than the desktop.
        put(s.edge(), s.asked, SWP_FRAMECHANGED | SWP_NOSENDCHANGING);
        unsafe { SetWindowRgn(s.edge(), Some(CreateRectRgn(edge, bar, edge + s.area.w, bar + s.area.h)), true) };
        if self.small {
            self.put_frame(true);
        }
        if s.typing { hide(s.layer()) } else { put(s.layer(), s.area, Default::default()) }
    }

    /// The frame, open in the middle for the page, or closed while there is none to show.
    fn put_frame(&self, open: bool) {
        let s = self.now();
        let (r, a) = (outside(s.area), s.area);
        unsafe {
            let hole = open.then(|| {
                let all = CreateRectRgn(0, 0, r.w, r.h);
                let page = CreateRectRgn(a.x - r.x, a.y - r.y, a.x - r.x + a.w, a.y - r.y + a.h);
                CombineRgn(Some(all), Some(all), Some(page), RGN_DIFF);
                let _ = DeleteObject(page.into());
                all
            });
            SetWindowRgn(s.frame(), hole, true);
            put(s.frame(), r, Default::default());
            let _ = InvalidateRect(Some(s.frame()), None, true);
        }
    }

    /// While the frame is dragged. Edge follows when it can, without holding up the finger.
    fn move_to(&self, to: Area) {
        let s = self.change(|s| {
            (s.asked.x, s.asked.y) = (s.asked.x + to.x - s.area.x, s.asked.y + to.y - s.area.y);
            (s.area, s.tries) = (to, 0);
            *s
        });
        let only = |h, a: Area, flags| _ = unsafe { SetWindowPos(h, None, a.x, a.y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | flags) };
        only(s.frame(), outside(s.area), Default::default());
        only(s.layer(), to, Default::default());
        if s.alive() {
            only(s.edge(), s.asked, SWP_ASYNCWINDOWPOS);
        }
    }

    /// Runs a few times a second. Returns false when Edge has closed its window.
    fn check(&self) -> bool {
        let s = self.now();
        if s.window == 0 {
            return true; // still opening
        }
        if !s.alive() {
            return false;
        }
        if unsafe { IsIconic(s.edge()).as_bool() || !IsWindowVisible(s.edge()).as_bool() } {
            if !s.away {
                self.change(|s| s.away = true);
                hide(s.layer());
                hide(s.frame());
            }
            return true;
        }
        if s.drag.is_some() {
            return true;
        }
        // The layer must cover Edge exactly, or a tap would reach Edge. Moving between displays or
        // picking the window from the taskbar can change that.
        let mut wrong = s.away || !s.typing && !above(s.layer(), s.edge());
        if !wrong && s.tries < 5 && (bounds(s.edge()) != s.asked || unsafe { GetWindowRgnBox(s.edge(), &mut RECT::default()) } == RGN_ERROR) {
            self.change(|s| s.tries += 1);
            wrong = true;
        }
        self.change(|s| s.away = false);
        if wrong {
            self.place();
        }
        true
    }

    fn trim(&self, top: i32, side: i32) {
        if !(0..=300).contains(&top) || !(0..=100).contains(&side) {
            return;
        }
        // On scaled displays the page's rounding flips by a pixel or two after every move. Following it
        // would move Edge forever, and Windows holds touches back while it does. Keep the larger value.
        let changed = self.change(|s| {
            let before = (s.top, s.side);
            (s.top, s.side) = (settle(s.top, top), settle(s.side, side));
            before != (s.top, s.side)
        });
        if changed {
            self.place();
        }
    }

    fn typing(&self, on: bool) {
        let s = self.now();
        if !s.alive() || on == s.typing {
            return;
        }
        let front = unsafe { GetForegroundWindow() };
        self.change(|s| {
            s.typing = on;
            if on {
                s.before = front.0 as isize;
            }
        });
        self.place();
        if on {
            give_focus(s.edge());
        } else if front == s.edge() {
            give_focus(HWND(s.before as _));
        }
    }

    fn send(&self, json: String) {
        self.listeners.lock().unwrap().retain(|l| !matches!(l.try_send(json.clone()), Err(TrySendError::Disconnected(_))));
    }

    fn dispose(&self) {
        let s = self.change(|s| std::mem::take(s));
        unsafe {
            if s.alive() {
                let _ = PostMessageW(Some(s.edge()), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            for h in [s.layer(), s.frame()].into_iter().filter(|h| !h.is_invalid()) {
                let _ = DestroyWindow(h);
            }
        }
        self.listeners.lock().unwrap().clear();
    }

    fn on_layer(&self, t: Touch) {
        let a = self.now().area;
        let (x, y) = (t.x - a.x, t.y - a.y);
        self.send(match t.kind {
            Kind::Wheel(by) => format!("{{\"kind\":\"wheel\",\"by\":{by},\"x\":{x},\"y\":{y}}}"),
            kind => {
                let kind = match kind {
                    Kind::Down => "down",
                    Kind::Move => "move",
                    Kind::Up => "up",
                    _ => "cancel",
                };
                format!("{{\"kind\":\"{kind}\",\"id\":{},\"x\":{x},\"y\":{y}}}", t.id)
            }
        });
    }

    /// Drag the bar to move, drag its left corner to resize, tap its cross to close.
    fn on_frame(self: &Arc<Self>, t: Touch) {
        let s = self.now();
        let Some(d) = s.drag else {
            if t.kind == Kind::Down {
                self.change(|s| s.drag = Some(Drag::new(&t, s.area)));
            }
            return;
        };
        if t.id != d.finger {
            return;
        }
        match (t.kind, d.part) {
            (Kind::Down | Kind::Wheel(_), _) | (Kind::Move, Part::Close) => {}
            (Kind::Move, Part::Move) => self.move_to(d.to(&t)),
            (Kind::Move, Part::Resize) => {
                // Edge follows when the finger lifts.
                self.change(|s| s.area = d.to(&t));
                self.put_frame(false);
            }
            (_, part) => {
                self.change(|s| s.drag = None);
                if part != Part::Close {
                    self.place();
                    keep(self.now().area);
                } else if t.kind == Kind::Up && d.stayed(&t) {
                    close(self.id.clone());
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Down,
    Move,
    Up,
    Cancel,
    Wheel(i32),
}

/// In screen pixels.
#[derive(Clone, Copy)]
pub struct Touch {
    pub kind: Kind,
    pub id: u32,
    pub x: i32,
    pub y: i32,
}

/// Takes touch, pen and mouse without ever letting the window become the active one.
pub unsafe fn quiet(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, act: impl FnOnce(Touch)) -> LRESULT {
    const CONTACT: usize = 4;
    let (w, x, y) = (wp.0, lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32);
    let finger = |kind| Touch { kind, id: w as u32 & 0xffff, x, y };
    let mouse = |kind| {
        let mut p = POINT::default(); // the window itself may be moving
        let _ = unsafe { GetCursorPos(&mut p) };
        Touch { kind, id: 0, x: p.x, y: p.y }
    };
    match m {
        WM_MOUSEACTIVATE | WM_POINTERACTIVATE => return LRESULT(MA_NOACTIVATE as isize), // stay inactive, keep the input
        // Handled here, so Windows neither adds mouse clicks nor moves the pointer.
        WM_POINTERUPDATE if (w >> 16) & CONTACT == 0 => {}
        WM_POINTERDOWN => act(finger(Kind::Down)),
        WM_POINTERUPDATE => act(finger(Kind::Move)),
        WM_POINTERUP => act(finger(Kind::Up)),
        WM_POINTERCAPTURECHANGED => act(finger(Kind::Cancel)),
        WM_MOUSEWHEEL => act(Touch { kind: Kind::Wheel((w >> 16) as i16 as i32), id: 0, x, y }),
        WM_LBUTTONDOWN => {
            unsafe { SetCapture(h) };
            act(mouse(Kind::Down));
        }
        WM_LBUTTONUP => {
            act(mouse(Kind::Up));
            let _ = unsafe { ReleaseCapture() };
        }
        WM_MOUSEMOVE if w & 1 != 0 => act(mouse(Kind::Move)),
        _ => return unsafe { DefWindowProcW(h, m, wp, lp) },
    }
    LRESULT(0)
}

fn owner(h: HWND) -> Option<Arc<Pane>> {
    all().into_iter().find(|p| [p.now().layer, p.now().frame].contains(&(h.0 as isize)))
}

unsafe extern "system" fn layer_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { quiet(h, m, w, l, |t| owner(h).iter().for_each(|p| p.on_layer(t))) }
}

unsafe extern "system" fn frame_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_PAINT {
        unsafe {
            let mut p = PAINTSTRUCT::default();
            BeginPaint(h, &mut p);
            draw_bar(p.hdc, bounds(h).w, ui::zoom(bounds(h)));
            let _ = EndPaint(h, &p);
        }
        return LRESULT(0);
    }
    unsafe { quiet(h, m, w, l, |t| owner(h).iter().for_each(|p| p.on_frame(t))) }
}

pub const HULL: COLORREF = COLORREF(0x151712);
const LINES: COLORREF = COLORREF(0xa3aa9b);

/// The signs on the frame's bar: resize, grip and close, with soft edges.
pub unsafe fn draw_bar(dc: HDC, w: i32, u: f32) {
    let (h, wide) = ((40.0 * u) as i32, w as f32 / u);
    let (mid, r) = (wide / 2.0, wide - 25.0);
    let arrow = [(17.0, 12.0, 33.0, 28.0), (17.0, 19.0, 17.0, 12.0), (17.0, 12.0, 24.0, 12.0), (33.0, 21.0, 33.0, 28.0), (33.0, 28.0, 26.0, 28.0)];
    let grip = [15.0, 20.0, 25.0].map(|y| (mid - 16.0, y, mid + 16.0, y));
    let cross = [(r - 7.0, 13.0, r + 7.0, 27.0), (r - 7.0, 27.0, r + 7.0, 13.0)];
    let mut cover = vec![0f32; (w * h).max(0) as usize];
    for (x1, y1, x2, y2) in arrow.into_iter().chain(grip).chain(cross) {
        let (x1, y1, dx, dy) = (x1 * u, y1 * u, (x2 - x1) * u, (y2 - y1) * u);
        let reach = |a: f32, d: f32, most: i32| ((a + d.min(0.0) - 2.0 * u) as i32).max(0)..((a + d.max(0.0) + 2.0 * u) as i32 + 1).min(most);
        for y in reach(y1, dy, h) {
            for x in reach(x1, dx, w) {
                let (px, py) = (x as f32 + 0.5 - x1, y as f32 + 0.5 - y1);
                let along = ((px * dx + py * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                let away = (px - along * dx).hypot(py - along * dy);
                let c = &mut cover[(y * w + x) as usize];
                *c = c.max((u + 0.5 - away).clamp(0.0, 1.0));
            }
        }
    }
    let mix = |c: f32, shift: u32| {
        let part = |color: COLORREF| (color.0 >> shift & 255) as f32;
        (part(HULL) + (part(LINES) - part(HULL)) * c) as u32
    };
    let dots: Vec<u32> = cover.iter().map(|c| mix(*c, 0) << 16 | mix(*c, 8) << 8 | mix(*c, 16)).collect();
    let info = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
    let info = BITMAPINFO { bmiHeader: info, ..Default::default() };
    unsafe { SetDIBitsToDevice(dc, 0, 0, w as u32, h as u32, 0, 0, 0, h as u32, dots.as_ptr().cast(), &info, DIB_RGB_COLORS) };
}

// The parts of Windows used to place and watch other programs' windows.

fn put(h: HWND, a: Area, more: SET_WINDOW_POS_FLAGS) {
    let _ = unsafe { SetWindowPos(h, Some(HWND_TOPMOST), a.x, a.y, a.w, a.h, SWP_NOACTIVATE | SWP_SHOWWINDOW | more) };
}

fn hide(h: HWND) {
    let _ = unsafe { ShowWindow(h, SW_HIDE) };
}

pub fn bounds(h: HWND) -> Area {
    let mut r = RECT::default();
    let _ = unsafe { GetWindowRect(h, &mut r) };
    r.into()
}

fn above(upper: HWND, lower: HWND) -> bool {
    let next = |h: &HWND| unsafe { GetWindow(*h, GW_HWNDPREV) }.ok(); // the next one up
    std::iter::successors(next(&lower), next).any(|h| h == upper)
}

pub fn title(h: HWND) -> String {
    let mut b = [0; 256];
    let n = unsafe { GetWindowTextW(h, &mut b) } as usize;
    String::from_utf16_lossy(&b[..n])
}

pub fn browsers() -> Vec<HWND> {
    unsafe extern "system" fn look(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            let mut class = [0; 64];
            let n = GetClassNameW(h, &mut class) as usize;
            if IsWindowVisible(h).as_bool() && String::from_utf16_lossy(&class[..n]).starts_with("Chrome_WidgetWin") {
                (*(l.0 as *mut Vec<HWND>)).push(h);
            }
            true.into()
        }
    }
    let mut found: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumWindows(Some(look), LPARAM(&raw mut found as isize)) };
    found
}

/// Windows lets only the active program hand focus over, so join it for a moment.
pub fn give_focus(to: HWND) {
    unsafe {
        if !IsWindow(Some(to)).as_bool() {
            return;
        }
        let (owner, me) = (GetWindowThreadProcessId(GetForegroundWindow(), None), GetCurrentThreadId());
        let joined = owner != 0 && owner != me && AttachThreadInput(me, owner, true).as_bool();
        let _ = SetForegroundWindow(to);
        if joined {
            let _ = AttachThreadInput(me, owner, false);
        }
    }
}
