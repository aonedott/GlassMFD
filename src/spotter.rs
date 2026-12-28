//! The two ways to read an exact position that the telemetry doesn't offer. Both are off until the player turns them on.
use crate::atlas::{Atlas, Readout, now};
use crate::game::{GameLink, game_in_front, send, wait_ms};
use crate::hub::Settings;
use crate::screen_text;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HGLOBAL, POINT, RECT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Types one fixed command, /showlocation, into the game's chat: one press of the button, one command.
pub fn show_location() -> Result<(), &'static str> {
    const ENTER: u16 = 0x1C; // scan codes
    const ESCAPE: u16 = 0x01;
    const SHIFT: u16 = 0x2A;
    static SENT: Mutex<Option<Instant>> = Mutex::new(None);
    let tap = |scan| {
        let ok = send(scan, true);
        wait_ms(25);
        send(scan, false);
        wait_ms(25);
        ok
    };
    let Ok(mut sent) = SENT.try_lock() else { return Err("Still asking the game") };
    if sent.is_some_and(|s| s.elapsed() < Duration::from_secs(3)) {
        return Err("Wait a moment between presses");
    }
    if !game_in_front() {
        return Err("Click into the game first. This only works while it is the active window.");
    }
    let mut keys = Vec::new();
    unsafe {
        let layout = GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None));
        for c in "/showlocation".encode_utf16() {
            let k = VkKeyScanExW(c, layout);
            let scan = if k == -1 { 0 } else { MapVirtualKeyExW(k as u32 & 0xff, MAPVK_VK_TO_VSC, Some(layout)) };
            if scan == 0 || k >> 9 != 0 {
                return Err("This keyboard layout can't type the command");
            }
            keys.push((scan as u16, k >> 8 & 1 != 0));
        }
    }
    *sent = Some(Instant::now());
    let mut ok = tap(ENTER);
    wait_ms(350);
    for (scan, shift) in keys {
        // Stop at once if the player switches to another program.
        if !game_in_front() {
            return Err("Stopped, because the game is no longer the active window");
        }
        if shift {
            send(SHIFT, true);
        }
        ok &= tap(scan);
        if shift {
            send(SHIFT, false);
        }
    }
    wait_ms(80);
    ok &= tap(ENTER);
    wait_ms(300);
    if game_in_front() {
        tap(ESCAPE); // leaves the chat box
    }
    if ok { Ok(()) } else { Err("Windows blocked the key presses") }
}

/// Windows says when the clipboard changes. It is only looked at while the game is the active window, and nothing but
/// /showlocation's text is kept.
pub fn clipboard(settings: &Settings, link: &GameLink) {
    {
        let s = settings.lock();
        if !s.locate || s.demo {
            return;
        }
    }
    if !game_in_front() {
        return;
    }
    // Another program may still have it open.
    if let Some(text) = (0..5).find_map(|i| {
        wait_ms(i * 20);
        copied_text()
    }) && let Some(at) = Atlas::coordinates(&text)
    {
        let _ = link.locate(|l| l.fix(at, now()));
    }
}

/// None means the clipboard was busy.
pub fn copied_text() -> Option<String> {
    unsafe {
        OpenClipboard(None).ok()?;
        let mut text = String::new();
        if let Ok(h) = GetClipboardData(13) {
            let h = HGLOBAL(h.0);
            let (size, p) = (GlobalSize(h), GlobalLock(h).cast::<u16>());
            if !p.is_null() {
                if size < 1000 {
                    let all = std::slice::from_raw_parts(p, size / 2);
                    text = String::from_utf16_lossy(all.split(|c| *c == 0).next().unwrap());
                }
                let _ = GlobalUnlock(h);
            }
        }
        let _ = CloseClipboard();
        Some(text)
    }
}

/// Reads the debug text in the top right of the game's window while its setting is on, and sleeps otherwise.
/// The picture stays in memory and is dropped after reading.
pub fn watch_screen(settings: Arc<Settings>, link: Arc<GameLink>) {
    let me = link.clone();
    let t = thread::spawn(move || {
        let mut empty = 0;
        loop {
            let on = {
                let s = settings.lock();
                s.read_screen && !s.demo
            };
            let say = |what| *link.screen.lock().unwrap() = what;
            if !on {
                say("off");
                thread::park(); // until the settings change
                continue;
            }
            let Some(engine) = screen_text::engine() else {
                say("missing");
                thread::park_timeout(Duration::from_secs(5));
                continue;
            };
            let Some((x, y, w, h)) = corner() else {
                say("waiting");
                thread::park_timeout(Duration::from_secs(1));
                continue;
            };
            let lines = screen_text::capture(x, y, w, h).map(|shot| screen_text::read(&engine, &shot)).unwrap_or_default();
            let (used, seen) = link.locate(|l| {
                let read = Readout::parse(&lines, &l.atlas, l.system);
                (l.seen(read, now()), read.seen)
            });
            empty = if used { 0 } else { empty + 1 };
            if used {
                say("reading");
            } else if empty > 4 {
                say(if seen { "unclear" } else { "nothing" });
            }
            thread::park_timeout(Duration::from_millis(1500));
        }
    });
    let _ = me.reader.set(t.thread().clone());
}

/// The part of the game's window that holds the text. Its size follows the window's height.
fn corner() -> Option<(i32, i32, i32, i32)> {
    let (mut r, mut p) = (RECT::default(), POINT::default());
    unsafe {
        let w = GetForegroundWindow();
        if !game_in_front() || GetClientRect(w, &mut r).is_err() || r.right < 640 || !ClientToScreen(w, &mut p).as_bool() {
            return None;
        }
    }
    let (w, h) = (r.right.min((r.bottom as f64 * 0.9) as i32), (r.bottom as f64 * 0.42) as i32);
    if h < 1 { None } else { Some((p.x + r.right - w, p.y, w, h)) }
}
