//! The companion's own window: pairing, and what to show once paired. Plain Windows controls in the app's colors.
use crate::companion::{Found, HubLink};
use crate::{panel, ui};
use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::thread;
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus, IsWindowEnabled, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

const fn rgb(r: u32, g: u32, b: u32) -> COLORREF {
    COLORREF(r | g << 8 | b << 16)
}
const HULL: COLORREF = rgb(18, 23, 21);
const KEY: COLORREF = rgb(38, 48, 45);
const ACCENT: COLORREF = rgb(240, 166, 60);
const DIM: COLORREF = rgb(155, 170, 163);
const WHITE: COLORREF = rgb(255, 255, 255);

/// Text sizes in points.
const FONTS: [(f32, FONT_WEIGHT); 4] = [(16.0, FW_BOLD), (10.5, FW_NORMAL), (13.0, FW_NORMAL), (12.0, FW_NORMAL)];
const TITLE: usize = 0;
const TEXT: usize = 1;
const TYPED: usize = 2;

const SS_NOPREFIX: u32 = 0x80; // show & as it is
const PAD: i32 = 20;
const WIDE: i32 = 395;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Label,
    List,
    Edit,
    Main,
    Button,
    Pick, // opens a menu
    Check(bool),
}

#[derive(Clone, Copy)]
struct Item {
    h: HWND,
    kind: Kind,
    font: usize,
    color: COLORREF,
    above: i32, // room around it, before scaling
    height: i32,
    below: i32,
}

/// What a click means.
#[derive(Clone, Copy)]
#[repr(u16)]
enum Do {
    Connect = 1, // also what Enter does
    Choose = 100,
    FullScreen,
    Browser,
    Single,
    Display,
    Auto,
    Forget,
}

struct App {
    h: HWND,
    link: Arc<HubLink>,
    url: String,
    fonts: Vec<HFONT>,
    items: Vec<Item>,
    scroll: i32,
    found: Vec<Found>,
}

thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });
/// Changes whenever the window switches between pairing and paired, so late answers are dropped.
static VIEW: AtomicU32 = AtomicU32::new(0);
const LATER: u32 = WM_APP + 20;
type Job = Box<dyn FnOnce(&mut App) + Send>;

/// Borrows the app. Messages that arrive while it is in use get None, and Windows' normal handling.
fn app<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

/// Runs a job on the window's thread, from any thread.
fn later(window: isize, view: u32, job: impl FnOnce(&mut App) + Send + 'static) {
    let job = Box::into_raw(Box::new(Box::new(job) as Job));
    unsafe {
        if PostMessageW(Some(HWND(window as _)), LATER, WPARAM(view as usize), LPARAM(job as isize)).is_err() {
            drop(Box::from_raw(job));
        }
    }
}

pub fn run(link: Arc<HubLink>, url: String) {
    unsafe {
        let hull = CreateSolidBrush(HULL);
        let h = ui::window(w!("GlasspitCompanion"), w!("Glasspit Companion"), proc, WINDOW_EX_STYLE(0), WS_OVERLAPPEDWINDOW & !WS_MAXIMIZEBOX | WS_VSCROLL, hull, (440, 570));
        let mut a = App { h, link, url, fonts: Vec::new(), items: Vec::new(), scroll: 0, found: Vec::new() };
        a.make_fonts();
        a.center();
        let (paired, full) = {
            let s = a.link.settings.lock();
            (s.paired(), s.auto_full)
        };
        a.show(paired);
        if paired && full {
            a.full_screen();
        }
        APP.set(Some(a));
        app(App::arrange);
        let _ = ShowWindow(h, SW_SHOWNORMAL);
        ui::run(Some(h));
    }
}

impl App {
    fn scale(&self, n: i32) -> i32 {
        n * unsafe { GetDpiForWindow(self.h) }.max(96) as i32 / 96
    }

    fn make_fonts(&mut self) {
        let dpi = unsafe { GetDpiForWindow(self.h) }.max(96) as f32;
        let font = |(points, weight): (f32, FONT_WEIGHT)| unsafe {
            let height = -(points * dpi / 72.0).round() as i32;
            CreateFontW(height, 0, 0, 0, weight.0 as i32, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"))
        };
        let old = std::mem::replace(&mut self.fonts, FONTS.map(font).into());
        for i in &self.items {
            self.dress(i);
        }
        old.iter().for_each(|f| _ = unsafe { DeleteObject((*f).into()) });
    }

    fn dress(&self, i: &Item) {
        unsafe { SendMessageW(i.h, WM_SETFONT, Some(WPARAM(self.fonts[i.font].0 as usize)), Some(LPARAM(1))) };
    }

    /// In the middle of the main display, and no taller than it.
    fn center(&self) {
        let (mut work, mut r) = (RECT::default(), RECT { left: 0, top: 0, right: self.scale(440), bottom: self.scale(570) });
        unsafe {
            let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some((&raw mut work).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
            let _ = AdjustWindowRectEx(&mut r, WS_OVERLAPPEDWINDOW, false, WINDOW_EX_STYLE(0));
            let (w, h) = (r.right - r.left, (r.bottom - r.top).min(work.bottom - work.top));
            let (x, y) = ((work.left + work.right - w) / 2, (work.top + work.bottom - h) / 2);
            let _ = SetWindowPos(self.h, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }

    fn add(&mut self, class: PCWSTR, text: &str, style: u32, id: u16, item: Item) -> HWND {
        let style = WINDOW_STYLE(style) | WS_CHILD | WS_VISIBLE;
        let made = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), class, &HSTRING::from(text), style, 0, 0, 0, 0, Some(self.h), Some(HMENU(id as usize as _)), None, None) };
        let item = Item { h: made.unwrap_or_default(), ..item };
        paint(item.h, item.color);
        self.dress(&item);
        self.items.push(item);
        item.h
    }

    fn say(&mut self, text: &str, font: usize, color: COLORREF, above: i32, below: i32) -> HWND {
        self.add(w!("STATIC"), text, SS_NOPREFIX, 0, Item { h: HWND::default(), kind: Kind::Label, font, color, above, height: 0, below })
    }

    fn push(&mut self, text: &str, kind: Kind, act: Do) -> HWND {
        let color = if kind == Kind::Main { rgb(0, 0, 0) } else { WHITE };
        let (font, height) = match kind {
            Kind::Pick => (3, 34),
            Kind::Check(_) => (TEXT, 30),
            _ => (TEXT, 46),
        };
        self.add(w!("BUTTON"), text, BS_OWNERDRAW as u32 | WS_TABSTOP.0, act as u16, Item { h: HWND::default(), kind, font, color, above: 4, height, below: 4 })
    }

    fn type_in(&mut self, label: &str, extra: i32) -> HWND {
        self.say(label, TEXT, DIM, 8, 2); // Windows reads the text before a box out as its name
        let style = (WS_TABSTOP | WS_BORDER).0 | (ES_AUTOHSCROLL | extra) as u32;
        self.add(w!("EDIT"), "", style, 0, Item { h: HWND::default(), kind: Kind::Edit, font: TYPED, color: WHITE, above: 0, height: 32, below: 3 })
    }

    fn text(&self, h: HWND) -> String {
        let mut b = [0; 512];
        let n = unsafe { GetWindowTextW(h, &mut b) } as usize;
        String::from_utf16_lossy(&b[..n])
    }

    /// Changes a line of text, and moves what follows if it takes more or less room now.
    fn set(&mut self, h: HWND, text: &str, color: COLORREF) {
        if color_of(h) == color && self.text(h) == text {
            return;
        }
        paint(h, color);
        let _ = unsafe { SetWindowTextW(h, &HSTRING::from(text)) };
        self.arrange();
    }

    /// Puts everything below each other, and offers a scroll bar when the window is too short.
    fn arrange(&mut self) {
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(self.h, &mut r) };
        let wide = self.scale(WIDE).min(r.right - 2 * self.scale(PAD));
        let mut y = self.scale(PAD);
        let mut places = Vec::new();
        for i in &self.items {
            y += self.scale(i.above);
            let height = if i.kind == Kind::Label { self.measure(i, wide) } else { self.scale(i.height) };
            places.push((i.h, y, height));
            y += height + self.scale(i.below);
        }
        let tall = y + self.scale(PAD);
        self.scroll = self.scroll.clamp(0, (tall - r.bottom).max(0));
        let bar = SCROLLINFO { cbSize: size_of::<SCROLLINFO>() as u32, fMask: SIF_ALL, nMin: 0, nMax: tall - 1, nPage: r.bottom.max(0) as u32, nPos: self.scroll, nTrackPos: 0 };
        unsafe {
            SetScrollInfo(self.h, SB_VERT, &bar, true);
            for (h, y, height) in places {
                let _ = MoveWindow(h, self.scale(PAD), y - self.scroll, wide, height, true);
            }
        }
    }

    fn measure(&self, i: &Item, wide: i32) -> i32 {
        let mut r = RECT { right: wide, ..Default::default() };
        let mut text: Vec<u16> = self.text(i.h).encode_utf16().collect();
        unsafe {
            let dc = GetDC(Some(self.h));
            let old = SelectObject(dc, self.fonts[i.font].into());
            DrawTextW(dc, &mut text, &mut r, DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX);
            SelectObject(dc, old);
            ReleaseDC(Some(self.h), dc);
        }
        r.bottom
    }

    fn show(&mut self, paired: bool) {
        let view = VIEW.fetch_add(1, SeqCst) + 1;
        for i in std::mem::take(&mut self.items) {
            let _ = unsafe { DestroyWindow(i.h) };
        }
        self.scroll = 0;
        if paired { self.paired_view(view) } else { self.pair_view(view) }
        self.arrange();
        let _ = unsafe { InvalidateRect(Some(self.h), None, true) };
    }

    fn pair_view(&mut self, view: u32) {
        self.found.clear();
        self.say("Connect to your gaming PC", TITLE, WHITE, 0, 8);
        self.say("On that PC, run Glasspit Hub, right-click its icon by the clock and choose Add a device.", TEXT, DIM, 0, 8);
        let list = Item { h: HWND::default(), kind: Kind::List, font: TEXT, color: WHITE, above: 0, height: 76, below: 3 };
        self.add(w!("LISTBOX"), "Hubs found", (WS_TABSTOP | WS_VSCROLL).0 | (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32, Do::Choose as u16, list);
        self.type_in("Address (filled in when a hub is found)", 0);
        let code = self.type_in("Pairing code", ES_UPPERCASE);
        unsafe { SendMessageW(code, EM_SETLIMITTEXT, Some(WPARAM(9)), None) };
        self.push("Connect", Kind::Main, Do::Connect);
        let status = self.say("Looking for hubs on this network", TEXT, DIM, 4, 8);
        let _ = unsafe { SetFocus(Some(code)) };

        let (link, window, status) = (self.link.clone(), self.h.0 as isize, status.0 as isize);
        thread::spawn(move || {
            while VIEW.load(SeqCst) == view {
                let found = link.search();
                later(window, view, move |a| a.hubs(found, HWND(status as _)));
                thread::sleep(Duration::from_secs(2));
            }
        });
    }

    fn first(&self, kind: Kind, skip: usize) -> HWND {
        self.items.iter().filter(|i| i.kind == kind).nth(skip).map_or(HWND::default(), |i| i.h)
    }

    fn hubs(&mut self, found: Vec<Found>, status: HWND) {
        let list = self.first(Kind::List, 0);
        for f in found {
            if !self.found.iter().any(|x| x.id == f.id) {
                let line = HSTRING::from(format!("{}  ({})", f.name, f.host));
                unsafe { SendMessageW(list, LB_ADDSTRING, None, Some(LPARAM(line.as_ptr() as isize))) };
                self.found.push(f);
            }
        }
        if !self.found.is_empty() && self.text(self.first(Kind::Edit, 0)).is_empty() {
            unsafe { SendMessageW(list, LB_SETCURSEL, Some(WPARAM(0)), None) };
            self.choose();
        }
        if color_of(status) == DIM && unsafe { IsWindowEnabled(self.first(Kind::Main, 0)) }.as_bool() {
            let none = "No hub found yet. Check that both devices are on the same Wi-Fi.";
            self.set(status, if self.found.is_empty() { none } else { "Hub found. Enter the code shown on it." }, DIM);
        }
    }

    fn choose(&mut self) {
        let n = unsafe { SendMessageW(self.first(Kind::List, 0), LB_GETCURSEL, None, None) }.0;
        if let Some(f) = self.found.get(n as usize) {
            let _ = unsafe { SetWindowTextW(self.first(Kind::Edit, 0), &HSTRING::from(format!("{}:{}", f.host, f.port))) };
        }
    }

    fn connect(&mut self) {
        let Some(status) = self.items.last().map(|i| i.h) else { return };
        let (at, code) = (self.text(self.first(Kind::Edit, 0)), self.text(self.first(Kind::Edit, 1)));
        let (host, port) = at.trim().split_once(':').map_or((at.trim(), Ok(8950)), |(h, p)| (h, p.parse()));
        let (host, Ok(port)) = (host.to_string(), port) else { return self.set(status, WRONG_ADDRESS, ACCENT) };
        if host.is_empty() {
            return self.set(status, WRONG_ADDRESS, ACCENT);
        }
        self.enable(false);
        self.set(status, "Connecting", DIM);
        let (link, window, status, view) = (self.link.clone(), self.h.0 as isize, status.0 as isize, VIEW.load(SeqCst));
        thread::spawn(move || {
            let done = link.pair(&host, port, &code);
            later(window, view, move |a| match done {
                Ok(()) => a.show(true),
                Err(problem) => {
                    a.enable(true);
                    a.set(HWND(status as _), &problem, ACCENT);
                }
            });
        });
    }

    fn enable(&self, on: bool) {
        let go = self.first(Kind::Main, 0);
        unsafe {
            let _ = EnableWindow(go, on);
            let _ = InvalidateRect(Some(go), None, true);
        }
    }

    fn paired_view(&mut self, view: u32) {
        let (hub, auto, display) = {
            let s = self.link.settings.lock();
            (s.hub.clone(), s.auto_full, s.display)
        };
        self.say(&hub, TITLE, WHITE, 0, 8);
        let status = self.say("Checking the connection", TEXT, DIM, 0, 8);
        let screens = ui::screens();
        let n = if display < screens.len() { display } else { 0 };
        self.push(&screens.get(n).map_or(String::new(), |s| s.describe(n + 1)), Kind::Pick, Do::Display);
        self.push("Show full screen", Kind::Main, Do::FullScreen);
        self.push("Open in a browser window", Kind::Button, Do::Browser);
        self.push("Open a single MFD window", Kind::Button, Do::Single);
        self.push("Go full screen when this app starts", Kind::Check(auto), Do::Auto);
        self.say("To leave full screen, open settings in the top right corner of the panel.", TEXT, DIM, 4, 8);
        self.push("Pair with a different hub", Kind::Button, Do::Forget);

        let (link, window, status) = (self.link.clone(), self.h.0 as isize, status.0 as isize);
        thread::spawn(move || {
            while VIEW.load(SeqCst) == view {
                let (text, color) = match link.check() {
                    Some(true) => ("Connected, encrypted", DIM),
                    Some(false) => ("This device was removed on the hub. Pair it again below.", ACCENT),
                    None => ("Can't reach the hub. Is it running, and on the same Wi-Fi?", ACCENT),
                };
                later(window, view, move |a| a.set(HWND(status as _), text, color));
                thread::sleep(Duration::from_secs(4));
            }
        });
    }

    fn full_screen(&self) {
        let screens = ui::screens();
        let n = self.link.settings.lock().display;
        if let Some(s) = screens.get(n).or(screens.first()) {
            let (url, area) = (self.url.clone(), s.area);
            thread::spawn(move || panel::open(&url, area));
        }
    }

    fn click(&mut self, id: u16) {
        const FIRST: u16 = Do::Choose as u16;
        let act = [Do::Choose, Do::FullScreen, Do::Browser, Do::Single, Do::Display, Do::Auto, Do::Forget];
        match id.checked_sub(FIRST).and_then(|i| act.get(i as usize)) {
            None => self.connect(),
            Some(Do::FullScreen) => self.full_screen(),
            Some(Do::Browser) => ui::open(&self.url),
            Some(Do::Single) => {
                let url = self.url.clone();
                thread::spawn(move || panel::window(&url, ""));
            }
            Some(Do::Auto) => {
                let Some(i) = self.items.iter_mut().find(|i| matches!(i.kind, Kind::Check(_))) else { return };
                let on = i.kind != Kind::Check(true);
                i.kind = Kind::Check(on);
                let _ = unsafe { InvalidateRect(Some(i.h), None, true) };
                self.link.settings.change(|s| s.auto_full = on);
            }
            Some(Do::Forget) => {
                panel::close_all();
                self.link.settings.change(|s| s.forget());
                self.show(false);
            }
            _ => {}
        }
    }

    fn scroll_to(&mut self, y: i32) {
        self.scroll = y;
        self.arrange();
    }

    fn draw(&self, d: &DRAWITEMSTRUCT) {
        let Some(i) = self.items.iter().find(|i| i.h == d.hwndItem) else { return };
        let (dc, mut r, mut text) = (d.hDC, d.rcItem, self.text(i.h).encode_utf16().collect::<Vec<_>>());
        let on = |s: ODS_FLAGS| d.itemState.0 & s.0 != 0;
        unsafe {
            let back = match i.kind {
                Kind::Main => ACCENT,
                Kind::Check(_) => HULL,
                _ => KEY,
            };
            fill(dc, &r, if on(ODS_SELECTED) { mix(back, WHITE) } else if on(ODS_DISABLED) { mix(back, HULL) } else { back });
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, i.color);
            let old = SelectObject(dc, self.fonts[i.font].into());
            let mut how = DT_CENTER;
            if let Kind::Check(ticked) = i.kind {
                let size = self.scale(20);
                let y = (r.top + r.bottom - size) / 2;
                let square = RECT { left: r.left, top: y, right: r.left + size, bottom: y + size };
                fill(dc, &square, if ticked { ACCENT } else { KEY });
                if ticked {
                    let pen = CreatePen(PS_SOLID, self.scale(2).max(2), rgb(0, 0, 0));
                    let before = SelectObject(dc, pen.into());
                    let at = |x: i32, dy: i32| POINT { x: r.left + self.scale(x), y: y + self.scale(dy) };
                    let _ = Polyline(dc, &[at(5, 10), at(9, 14), at(15, 6)]);
                    SelectObject(dc, before);
                    let _ = DeleteObject(pen.into());
                }
                r.left += self.scale(28);
                how = DT_LEFT;
            } else if i.kind == Kind::Pick {
                let (x, y) = (r.right - self.scale(18), (r.top + r.bottom) / 2);
                let brush = SelectObject(dc, GetStockObject(DC_BRUSH));
                let pen = SelectObject(dc, GetStockObject(NULL_PEN));
                SetDCBrushColor(dc, DIM);
                let s = self.scale(5);
                let _ = Polygon(dc, &[POINT { x: x - s, y: y - s / 2 }, POINT { x: x + s, y: y - s / 2 }, POINT { x, y: y + s / 2 + 1 }]);
                SelectObject(dc, pen);
                SelectObject(dc, brush);
                r.left += self.scale(8);
                r.right -= self.scale(30);
                how = DT_LEFT;
            }
            DrawTextW(dc, &mut text, &mut r, how | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
            if on(ODS_FOCUS) && !on(ODS_NOFOCUSRECT) {
                let gap = self.scale(3);
                let f = RECT { left: d.rcItem.left + gap, top: d.rcItem.top + gap, right: d.rcItem.right - gap, bottom: d.rcItem.bottom - gap };
                let _ = DrawFocusRect(dc, if matches!(i.kind, Kind::Check(_)) { &r } else { &f });
            }
            SelectObject(dc, old);
        }
    }
}

/// A control's text color is kept with the control itself, because Windows can ask for it at any moment.
fn paint(h: HWND, color: COLORREF) {
    unsafe { SetWindowLongPtrW(h, GWLP_USERDATA, color.0 as isize) };
}

fn color_of(h: HWND) -> COLORREF {
    COLORREF(unsafe { GetWindowLongPtrW(h, GWLP_USERDATA) } as u32)
}

const WRONG_ADDRESS: &str = "Enter the address shown on the hub, like 192.168.1.20:8950.";

unsafe fn fill(dc: HDC, r: &RECT, color: COLORREF) {
    unsafe {
        SetDCBrushColor(dc, color);
        FillRect(dc, r, HBRUSH(GetStockObject(DC_BRUSH).0));
    }
}

/// A quarter of the way from one color to another.
fn mix(a: COLORREF, b: COLORREF) -> COLORREF {
    let part = |shift: u32| (((a.0 >> shift & 255) * 3 + (b.0 >> shift & 255)) / 4) << shift;
    COLORREF(part(0) | part(8) | part(16))
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let (low, high) = (wp.0 as u16, (wp.0 >> 16) as u16);
        match m {
            LATER => {
                let job = Box::from_raw(lp.0 as *mut Job);
                if VIEW.load(SeqCst) == wp.0 as u32 {
                    app(*job);
                }
            }
            WM_COMMAND => {
                let mut id = low;
                // Enter arrives as "Connect"; on another button it presses that one.
                if id == Do::Connect as u16 && lp.0 == 0 {
                    let focus = GetDlgCtrlID(GetFocus()) as u16;
                    let here = app(|a| a.items.iter().any(|i| i.kind == Kind::Main && GetDlgCtrlID(i.h) as u16 == id)).unwrap_or(false);
                    if focus > Do::Choose as u16 {
                        id = focus;
                    } else if !here || !app(|a| IsWindowEnabled(a.first(Kind::Main, 0)).as_bool()).unwrap_or(false) {
                        return LRESULT(0);
                    }
                }
                if id == Do::Choose as u16 {
                    if high as u32 == LBN_SELCHANGE {
                        app(App::choose);
                    }
                } else if id == Do::Display as u16 {
                    // The menu runs its own message loop, so the app must not be borrowed meanwhile.
                    let lines: Vec<String> = ui::screens().iter().enumerate().map(|(i, s)| s.describe(i + 1)).collect();
                    if let Some(n) = ui::menu(h, &lines).checked_sub(1) {
                        app(|a| {
                            a.link.settings.change(|s| s.display = n);
                            let _ = SetWindowTextW(a.first(Kind::Pick, 0), &HSTRING::from(&lines[n]));
                            let _ = InvalidateRect(Some(a.first(Kind::Pick, 0)), None, true);
                        });
                    }
                } else if id >= Do::Connect as u16 && high as u32 == BN_CLICKED && id != 2 {
                    app(|a| a.click(id));
                }
            }
            WM_DRAWITEM => {
                let d = &*(lp.0 as *const DRAWITEMSTRUCT);
                if app(|a| a.draw(d)).is_none() {
                    let _ = InvalidateRect(Some(d.hwndItem), None, false); // in the middle of a change, so draw it after that
                }
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
                let (dc, back) = (HDC(wp.0 as _), if m == WM_CTLCOLORSTATIC { HULL } else { KEY });
                SetTextColor(dc, color_of(HWND(lp.0 as _)));
                SetBkColor(dc, back);
                SetDCBrushColor(dc, back);
                return LRESULT(GetStockObject(DC_BRUSH).0 as isize);
            }
            WM_SIZE => _ = app(App::arrange),
            WM_DPICHANGED => {
                let r = &*(lp.0 as *const RECT);
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                app(|a| {
                    a.make_fonts();
                    a.arrange();
                });
            }
            WM_VSCROLL => {
                let mut i = SCROLLINFO { cbSize: size_of::<SCROLLINFO>() as u32, fMask: SIF_ALL, ..Default::default() };
                let _ = GetScrollInfo(h, SB_VERT, &mut i);
                let page = i.nPage as i32;
                let y = match SCROLLBAR_COMMAND(low as i32) {
                    SB_LINEUP => i.nPos - 40,
                    SB_LINEDOWN => i.nPos + 40,
                    SB_PAGEUP => i.nPos - page,
                    SB_PAGEDOWN => i.nPos + page,
                    SB_THUMBTRACK | SB_THUMBPOSITION => i.nTrackPos,
                    _ => i.nPos,
                };
                app(|a| a.scroll_to(y));
            }
            WM_MOUSEWHEEL => _ = app(|a| a.scroll_to(a.scroll - high as i16 as i32 / 2)),
            WM_DESTROY => {
                VIEW.fetch_add(1, SeqCst);
                PostQuitMessage(0);
            }
            _ => return DefWindowProcW(h, m, wp, lp),
        }
        LRESULT(0)
    }
}
