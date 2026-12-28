//! Checks that touching the panels leaves the game in front: real Edge windows and simulated fingers beside a stand-in for the
//! game, in a program of its own. Run it with: cargo test --test touch
#![cfg(windows)]
use glasspit::game::{GameLink, wait_ms};
use glasspit::hub::{HubServer, Settings};
use glasspit::glass;
use glasspit::panel::{self, Pane, bounds, browsers, give_focus, title};
use glasspit::ui::{self, Area, screens, zoom};
use std::net::Ipv4Addr;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use serde_json::{Value, json};
use std::sync::{Arc, OnceLock};
use std::{env, fs, thread};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::CreateSolidBrush;
use windows::Win32::UI::Input::Pointer::*;
use windows::Win32::UI::Input::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

/// Where the stand-in notes how often it lost focus, how often it was told of a mouse movement, and its window.
static FILE: OnceLock<String> = OnceLock::new();
static LOST: AtomicU32 = AtomicU32::new(0);
static MOUSE: AtomicU32 = AtomicU32::new(0);

unsafe extern "system" fn game_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let count = match m {
        WM_ACTIVATEAPP if w.0 == 0 => Some(&LOST), // another program became active
        WM_INPUT => Some(&MOUSE),                  // the way games read the mouse
        _ => None,
    };
    if let Some(c) = count {
        c.fetch_add(1, SeqCst);
        note(h);
    }
    unsafe { DefWindowProcW(h, m, w, l) }
}

fn note(h: HWND) {
    let _ = fs::write(FILE.get().unwrap(), format!("{} {} {}", LOST.load(SeqCst), MOUSE.load(SeqCst), h.0 as isize));
}

fn stand_in(file: String) {
    let _ = FILE.set(file);
    unsafe {
        let h = ui::window(w!("PretendGame"), w!("Pretend game"), game_proc, WINDOW_EX_STYLE(0), WS_OVERLAPPEDWINDOW, CreateSolidBrush(COLORREF(0x8b3d48)), (500, 300));
        let _ = SetWindowPos(h, None, 0, 0, 500, 300, SWP_NOZORDER | SWP_SHOWWINDOW);
        let mouse = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: RIDEV_INPUTSINK, hwndTarget: h };
        RegisterRawInputDevices(&[mouse], size_of::<RAWINPUTDEVICE>() as u32).unwrap();
        give_focus(h);
        note(h);
    }
    ui::run(None);
}

type Point = (i32, i32);

fn finger(flags: POINTER_FLAGS, at: &[Point]) {
    static REFUSED: AtomicU32 = AtomicU32::new(0); // counted, so that only the first is printed
    let contact = |(i, (x, y)): (usize, &Point)| {
        let mut c = POINTER_TOUCH_INFO { touchMask: TOUCH_MASK_CONTACTAREA | TOUCH_MASK_ORIENTATION | TOUCH_MASK_PRESSURE, orientation: 90, pressure: 32000, ..Default::default() };
        c.rcContact = RECT { left: x - 2, top: y - 2, right: x + 2, bottom: y + 2 };
        (c.pointerInfo.pointerType, c.pointerInfo.pointerId, c.pointerInfo.pointerFlags) = (PT_TOUCH, i as u32, flags);
        c.pointerInfo.ptPixelLocation = POINT { x: *x, y: *y };
        c
    };
    let list: Vec<_> = at.iter().enumerate().map(contact).collect();
    if let Err(e) = unsafe { InjectTouchInput(&list) }
        && REFUSED.fetch_add(1, SeqCst) == 0
    {
        println!("        touch refused: {e}");
    }
    wait_ms(15);
}

const DOWN: POINTER_FLAGS = POINTER_FLAGS(0x10000 | 2 | 4); // down, in range, in contact
const MOVE: POINTER_FLAGS = POINTER_FLAGS(0x20000 | 2 | 4);

fn stroke(a: Point, b: Point, steps: i32) {
    finger(DOWN, &[a]);
    for i in 1..=steps {
        finger(MOVE, &[(a.0 + (b.0 - a.0) * i / steps, a.1 + (b.1 - a.1) * i / steps)]);
    }
    finger(POINTER_FLAG_UP, &[b]);
    wait_ms(700);
}
fn tap(x: i32, y: i32) {
    stroke((x, y), (x, y), 3);
}

fn titled(part: &str) -> Option<HWND> {
    browsers().into_iter().find(|h| title(*h).contains(part))
}
fn soon(f: impl Fn() -> bool) -> bool {
    (0..100).any(|_| f() || {
        wait_ms(100);
        false
    })
}
fn there(h: HWND) -> bool {
    unsafe { IsWindow(Some(h)) }.as_bool()
}
fn front() -> HWND {
    unsafe { GetForegroundWindow() }
}
fn pointer() -> Point {
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

static FAILED: AtomicU32 = AtomicU32::new(0);
fn check(what: &str, ok: bool) {
    println!("{}  {what}", if ok { "ok    " } else { "FAILED" });
    FAILED.fetch_add(!ok as u32, SeqCst);
}

fn main() {
    ui::sharp_text();
    if let Some(file) = env::args().skip_while(|a| a != "game").nth(1) {
        return stand_in(file);
    }
    let dir = env::temp_dir().join(format!("glasspit-touch-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("game.txt");
    let s = Settings::load(dir.join("settings.json"));
    s.lock().demo = true;
    let link = GameLink::new(s.clone(), None);
    let hub = HubServer::start(s.clone(), link.clone(), 18980, Some(Ipv4Addr::new(127, 0, 0, 2))).unwrap();
    let (ready, wait) = std::sync::mpsc::channel();
    thread::spawn(move || {
        panel::init("glasspit-test-panel", "", |_| {});
        ready.send(()).unwrap();
        ui::run(None);
    });
    wait.recv().unwrap();
    let mut game = Command::new(env::current_exe().unwrap()).arg("game").arg(&file).spawn().unwrap();
    let seen = || -> Vec<i64> { fs::read_to_string(&file).unwrap_or_default().split(' ').filter_map(|n| n.parse().ok()).collect() };
    check("the stand-in game starts", soon(|| seen().len() == 3));
    wait_ms(1000);
    touches(HWND(seen()[2] as _), &seen);
    drawn(HWND(seen()[2] as _), &seen, link, s);
    let _ = game.kill();
    hub.forget_key();
    let _ = fs::remove_dir_all(dir);
    let failed = FAILED.load(SeqCst);
    println!("touch: {}", if failed == 0 { "all passed".into() } else { format!("{failed} failed") });
    std::process::exit(failed as i32);
}

fn drawn(game: HWND, seen: &dyn Fn() -> Vec<i64>, link: Arc<GameLink>, settings: Arc<Settings>) {
    give_focus(game);
    check("the stand-in game is in front again", soon(|| front() == game));
    let start = seen();
    settings.change(|s| s.panel = json!({ "count": -1, "pages": ["SHIP"] }).as_object().unwrap().clone());
    let page = |what: &str| soon(|| settings.lock().panel["pages"][0] == what);
    let lights = || serde_json::from_str::<Value>(&link.text()).unwrap()["vehicle"]["state"]["lights_enabled"].clone();
    let a = Area { x: 60, y: 20, w: 900, h: 700 };
    let url = "http://127.0.0.1:18980/";
    let shown = |n: usize| soon(|| glass::windows().len() == n && glass::windows().iter().all(|h| unsafe { IsWindowVisible(*h) }.as_bool()));
    glass::open(url, a);
    check("the panel without Edge opens", shown(1) && bounds(glass::windows()[0]) == a);
    wait_ms(1500);
    let before = lights();
    check("it leaves the game in front", front() == game);
    // The two rows of keys at the foot of the Ship overview. Some need holding, or aren't offered by the demo, so tap them all.
    for y in [560, 607] {
        [90, 235, 380, 520, 665, 810].iter().for_each(|x| tap(a.x + x, a.y + y));
    }
    check("a tap on a key reaches the game's actions", before.is_boolean() && soon(|| lights() != before));
    tap(a.x + a.w - 30, a.y + a.h - 25);
    check("a tap turns its page", page("FLT"));
    stroke((a.x + 100, a.y + 300), (a.x + 350, a.y + 300), 8);
    check("a swipe turns it back", page("SHIP"));
    let end = seen();
    check(&format!("the game never lost focus to it ({} times)", end[0] - start[0]), front() == game && end[0] == start[0]);
    check(&format!("and saw no mouse input ({})", end[1] - start[1]), end[1] == start[1]);
    let window = glass::windows()[0];
    glass::close();
    check("it closes and leaves the game in front", soon(|| !there(window)) && front() == game);

    // Small windows, each with its own page.
    let start = seen();
    panel::small(url, "SHIP");
    check("a small window without Edge opens", shown(1));
    wait_ms(1000);
    let place = || glass::small().last().copied().unwrap_or_default();
    let a = place();
    let scale = |n: i32| (n as f32 * zoom(a)) as i32;
    // The window is as large as the last one was, so its keys can be out of sight at first. Any that switches something will do.
    let switches = || {
        let s = serde_json::from_str::<Value>(&link.text()).unwrap()["vehicle"]["state"].clone();
        [&s["lights_enabled"], &s["power"], &s["master_mode"]].map(Value::clone)
    };
    let before = switches();
    stroke((a.x + a.w / 2, a.y + a.h * 3 / 4), (a.x + a.w / 2, a.y + a.h / 4), 10);
    let keys = (50..=a.h / 2).step_by(35).flat_map(|y| [1, 3, 5, 7, 9, 11].map(|x| (a.x + a.w * x / 12, a.y + a.h - scale(20) - y)));
    let found = keys.into_iter().any(|(x, y)| {
        tap(x, y);
        switches() != before
    });
    check("a tap on a key in it reaches the game's actions", found);
    let bar = a.y - scale(20);
    stroke((a.x + a.w / 2, bar), (a.x + a.w / 2 - 90, bar + 30), 10);
    let b = place();
    check("dragging its bar moves it", b == Area { x: a.x - 90, y: a.y + 30, ..a });
    stroke((b.x + 15, b.y - 15), (b.x + 75, b.y + 35), 10);
    let c = place();
    check("dragging its corner resizes it", c.w == b.w - 60 && c.x + c.w == b.x + b.w && c.y + c.h == b.y + b.h);
    check("and its window goes along", bounds(glass::windows()[0]) == panel::outside(c));
    check("its page isn't kept for the full screen", settings.lock().panel["pages"][0] == "SHIP");
    panel::small(url, "FLT");
    let work = screens()[0].work;
    check("a second one opens beside it, all on the screen", shown(2) && place() != c && work.contains(place().x, place().y) && work.contains(place().x + place().w - 1, place().y + place().h - 1));
    wait_ms(700);
    let (d, one) = (place(), glass::windows()[0]);
    tap(d.x + d.w - scale(20), d.y - scale(20));
    check("its cross closes it", soon(|| glass::windows().len() == 1) && there(one));
    let end = seen();
    check(&format!("the game never lost focus to them ({} times), and saw no mouse input ({})", end[0] - start[0], end[1] - start[1]), front() == game && end[..2] == start[..2]);
    glass::close_all();
    check("the other one closes too", soon(|| !there(one)) && front() == game);
}

fn touches(game: HWND, seen: &dyn Fn() -> Vec<i64>) {
    let (url, in_front) = ("http://127.0.0.1:18980/", || front() == game);
    let unmoved = |since: &[i64]| seen()[..2] == since[..2]; // neither lost focus nor heard the mouse
    check("touch can be simulated here", unsafe { InitializeTouchInjection(4, TOUCH_FEEDBACK_DEFAULT) }.is_ok());
    give_focus(game);
    check("the stand-in game is in front", soon(in_front));

    panel::window(url, "SHIP");
    check("a small window opens", soon(|| titled("Ship overview").is_some()));
    wait_ms(1500);
    let Some(one) = titled("Ship overview") else { return };
    check("and hands focus back to the game", in_front());
    let pane = |h: HWND| -> Arc<Pane> { panel::all().into_iter().find(|p| p.window() == h).unwrap() };
    let p = pane(one);
    let scale = |n: i32| (n as f32 * zoom(p.area())) as i32;
    let _ = unsafe { SetCursorPos(5, 5) };
    wait_ms(300);
    let start = seen();

    let a = p.area();
    tap(a.x + a.w - scale(30), a.y + a.h - scale(28));
    check("a tap turns the page", title(one).starts_with("Flight"));
    let mid = (a.x + a.w / 2, a.y + a.h / 2);
    stroke((mid.0 + 120, mid.1), (mid.0 - 120, mid.1), 8);
    check("a swipe turns the page", title(one).starts_with("Power"));
    stroke((mid.0, mid.1 + 100), (mid.0, mid.1 - 100), 8);
    let bar = a.y - scale(20);
    stroke((mid.0, bar), (mid.0 - 90, bar + 30), 10);
    check("dragging its bar moves it", p.area() == Area { x: a.x - 90, y: a.y + 30, ..a });
    let a = p.area();
    stroke((a.x + 15, a.y - 15), (a.x + 75, a.y + 35), 10);
    wait_ms(500);
    let b = p.area();
    check("dragging its corner resizes it", b.w == a.w - 60 && b.x + b.w == a.x + a.w && b.y + b.h == a.y + a.h);
    check("the touch layer covers Edge", p.covered());
    let end = seen();
    check(&format!("the game never lost focus ({} times)", end[0] - start[0]), in_front() && end[0] == start[0]);
    check(&format!("the mouse didn't move, and the game saw no mouse input ({})", end[1] - start[1]), pointer() == (5, 5) && end[1] == start[1]);

    panel::allow_typing(p.id.clone(), true);
    check("a text field gets the keyboard", soon(|| front() == one));
    panel::allow_typing(p.id.clone(), false);
    check("and focus returns to the game after it", soon(in_front));

    panel::window(url, "FLT");
    check("a second window opens beside it", soon(|| titled("Flight").is_some()) && panel::all().len() == 2);
    wait_ms(1000);
    let Some(two) = titled("Flight") else { return };
    let a = pane(two).area();
    tap(a.x + a.w - scale(20), a.y - scale(20));
    check("its cross closes it", soon(|| panel::all().len() == 1 && !there(two)) && there(one));
    wait_ms(500);
    check("without handing focus to what is behind it", in_front());
    panel::close(p.id.clone());
    check("the other one closes too", soon(|| !there(one)));
    check("the game is still in front", in_front());

    let area = screens()[0].area;
    panel::open(url, area);
    wait_ms(1500);
    let start = seen();
    let Some(full) = panel::all().pop() else { return check("the full-screen panel opens", false) };
    check("it fills the display", full.covered() && full.area() == area);
    check("the full-screen panel leaves the game in front", in_front());
    let mid = (area.w / 4, area.h / 2);
    (0..3).for_each(|_| tap(mid.0, mid.1));
    stroke(mid, (mid.0, mid.1 - 150), 8);
    let two = |i: i32| [mid, (mid.0 + 60 + i * 8, mid.1)];
    finger(DOWN, &two(0));
    (1..8).for_each(|i| finger(MOVE, &two(i)));
    finger(POINTER_FLAG_UP, &two(7));
    wait_ms(500);
    check("and so do taps, drags and two fingers on it", in_front() && unmoved(&start));
    let window = full.window();
    tap(mid.0, mid.1);
    panel::close(full.id.clone());
    check("closing it from its page keeps the game in front too", soon(|| !there(window)) && in_front());

    // The same touch on a plain Edge window, to show that this test would notice.
    let profile = env::temp_dir().join("glasspit-test-plain");
    let edge = panel::edge_path().unwrap();
    let args = [&format!("--app={url}?single=SHIP"), "--inprivate", "--no-first-run", &format!("--user-data-dir={}", profile.display()), "--window-position=300,100", "--window-size=500,500"];
    let _ = Command::new(edge).args(args).spawn();
    check("a plain Edge window opens", soon(|| titled("Ship overview").is_some()));
    let Some(plain) = titled("Ship overview") else { return };
    wait_ms(1500);
    give_focus(game);
    soon(in_front);
    let (a, start) = (bounds(plain), seen());
    tap(a.x + a.w / 2, a.y + a.h / 2);
    let end = seen();
    println!("        a plain Edge window: focus lost {} times, pointer now at {:?}, mouse input {}", end[0] - start[0], pointer(), end[1] - start[1]);
    check("a plain Edge window does take focus", !in_front());
    let _ = unsafe { PostMessageW(Some(plain), WM_CLOSE, WPARAM(0), LPARAM(0)) };
}
