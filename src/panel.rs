//! Shows the page in an Edge window under an invisible touch layer. Edge would take focus from the
//! game on every tap; the layer refuses focus and passes the touches to the page instead.
use crate::game::wait_ms;
use crate::ui::{self, Area};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::sync::{Mutex, OnceLock};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, w};

#[derive(Clone, Copy, Default)]
struct Shown {
    window: isize, // Edge's
    area: Area,
    top: i32,
    side: i32,
    typing: bool,
}

impl Shown {
    fn edge(&self) -> HWND {
        HWND(self.window as _)
    }
    fn alive(&self) -> bool {
        self.window != 0 && unsafe { IsWindow(Some(self.edge())) }.as_bool()
    }
}

struct Layer {
    window: isize,
    profile: &'static str,
}

static SHOWN: Mutex<Shown> = Mutex::new(Shown { window: 0, area: Area { x: 0, y: 0, w: 0, h: 0 }, top: 0, side: 0, typing: false });
static LAYER: OnceLock<Layer> = OnceLock::new();
static LISTENERS: Mutex<Vec<SyncSender<String>>> = Mutex::new(Vec::new());

const ARRANGE: u32 = WM_APP;
const HIDE: u32 = WM_APP + 1;

/// Called once on the thread that runs the program's windows. The hub and the companion each need their own Edge profile.
pub fn init(profile: &'static str) {
    let ex = WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
    let black = HBRUSH(unsafe { GetStockObject(BLACK_BRUSH) }.0);
    let h = ui::window(w!("GlasspitTouch"), w!("Glasspit touch layer"), layer_proc, ex, WS_POPUP, black, (0, 0));
    let _ = unsafe { SetLayeredWindowAttributes(h, COLORREF(0), 2, LWA_ALPHA) };
    let _ = LAYER.set(Layer { window: h.0 as isize, profile });
}

fn layer() -> Option<HWND> {
    LAYER.get().map(|l| HWND(l.window as _))
}

fn post(message: u32) {
    if let Some(l) = layer() {
        let _ = unsafe { PostMessageW(Some(l), message, WPARAM(0), LPARAM(0)) };
    }
}

/// The touches on the panel, as the page wants them.
pub fn listen() -> Receiver<String> {
    let (send, receive) = sync_channel(256);
    LISTENERS.lock().unwrap().push(send);
    receive
}

pub fn touch(kind: &str, id: u32, x: i32, y: i32) {
    let json = format!("{{\"kind\":\"{kind}\",\"id\":{id},\"x\":{x},\"y\":{y}}}");
    LISTENERS.lock().unwrap().retain(|l| !matches!(l.try_send(json.clone()), Err(TrySendError::Disconnected(_))));
}

fn edge_path() -> Option<PathBuf> {
    let (mut b, mut size) = ([0u16; 512], 1024);
    let key = w!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\msedge.exe");
    unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key, None, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut size)) }.ok().ok()?;
    let path = PathBuf::from(String::from_utf16_lossy(&b[..size as usize / 2]).trim_end_matches('\0'));
    path.exists().then_some(path)
}

/// An ordinary small window with one MFD. Open as many as you like; each keeps its own page.
pub fn window(url: &str) {
    let url = format!("{url}?single");
    let started = edge_path().and_then(|e| Command::new(e).args([&format!("--app={url}"), "--window-size=560,680"]).spawn().ok());
    if started.is_none() {
        ui::open(&url);
    }
}

pub fn open(url: &str, area: Area) {
    let (Some(edge), Some(own)) = (edge_path(), LAYER.get()) else { return ui::open(url) };
    let before = unsafe { GetForegroundWindow() };
    let alive = {
        let mut s = SHOWN.lock().unwrap();
        (s.area, s.typing) = (area, false);
        s.alive()
    };
    if !alive {
        // Private window, sign-in off: a plain new profile makes Edge sign in with the Windows account and sync into it.
        let profile = std::env::temp_dir().join(own.profile);
        let started = Command::new(edge)
            .raw_arg(format!("--app={url}?panel=1 --user-data-dir=\"{}\"", profile.display()))
            .args(["--inprivate", "--disable-sync", "--allow-browser-signin=false", "--disable-features=msImplicitSignin"])
            .args(["--no-first-run", "--no-default-browser-check"])
            .spawn();
        let Ok(p) = started else { return };
        let Some(found) = (0..75).find_map(|_| {
            wait_ms(200);
            find(p.id())
        }) else {
            return;
        };
        unsafe { SetWindowLongW(found, GWL_STYLE, GetWindowLongW(found, GWL_STYLE) & !(WS_CAPTION | WS_THICKFRAME).0 as i32) };
        let mut s = SHOWN.lock().unwrap();
        (s.window, s.top, s.side) = (found.0 as isize, 0, 0);
    }
    post(ARRANGE);
    // Edge may take focus a moment after its window appears.
    let (window, mut clear) = (SHOWN.lock().unwrap().edge(), 0);
    for _ in 0..30 {
        wait_ms(100);
        if unsafe { GetForegroundWindow() } == window {
            give_back_focus(window, before);
            clear = 0;
        } else {
            clear += 1;
            if clear == 10 {
                break;
            }
        }
    }
}

/// A new Edge window takes focus once when it opens; return it to whatever had it (usually the game).
fn give_back_focus(from: HWND, to: HWND) {
    unsafe {
        if !IsWindow(Some(to)).as_bool() {
            return;
        }
        let (owner, me) = (GetWindowThreadProcessId(from, None), GetCurrentThreadId());
        let _ = AttachThreadInput(me, owner, true);
        let _ = SetForegroundWindow(to);
        let _ = AttachThreadInput(me, owner, false);
    }
}

fn find(pid: u32) -> Option<HWND> {
    struct Search(u32, Option<HWND>);
    unsafe extern "system" fn look(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            let (s, mut pid, mut class) = (&mut *(l.0 as *mut Search), 0, [0; 64]);
            GetWindowThreadProcessId(h, Some(&mut pid));
            let n = GetClassNameW(h, &mut class) as usize;
            if pid == s.0 && IsWindowVisible(h).as_bool() && String::from_utf16_lossy(&class[..n]).starts_with("Chrome_WidgetWin") {
                s.1 = Some(h);
            }
            s.1.is_none().into()
        }
    }
    let mut s = Search(pid, None);
    let _ = unsafe { EnumWindows(Some(look), LPARAM(&raw mut s as isize)) };
    s.1
}

/// On the windows' thread. The settings are copied first, because moving windows can bring other messages in between.
fn arrange(layer: HWND) {
    let s = *SHOWN.lock().unwrap();
    if !s.alive() {
        return;
    }
    let (a, flags) = (s.area, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    unsafe {
        if s.typing {
            hide(layer);
        } else {
            let _ = SetWindowPos(layer, Some(HWND_TOPMOST), a.x, a.y, a.w, a.h, flags);
            // The layer is invisible, so it must never outlive the window under it.
            SetTimer(Some(layer), 1, 300, None);
        }
        // Edge goes just below the layer, with its title bar and thin borders pushed outside the area and clipped off.
        let edge = s.side / 2;
        let bar = (s.top - edge).max(0); // the measured height includes the bottom border
        let after = if s.typing { HWND_TOPMOST } else { layer };
        let _ = SetWindowPos(s.edge(), Some(after), a.x - edge, a.y - bar, a.w + s.side, a.h + s.top, flags | SWP_FRAMECHANGED);
        SetWindowRgn(s.edge(), Some(CreateRectRgn(edge, bar, edge + a.w, bar + a.h)), true);
    }
}

fn hide(layer: HWND) {
    unsafe {
        let _ = KillTimer(Some(layer), 1);
        let _ = ShowWindow(layer, SW_HIDE);
    }
}

/// The page says how much of its window the title bar and borders take.
pub fn trim(top: i32, side: i32) {
    let mut s = SHOWN.lock().unwrap();
    if !s.alive() || !(0..=300).contains(&top) || !(0..=100).contains(&side) {
        return;
    }
    // On scaled displays the page's rounding flips by a pixel or two after every move. Following it
    // would move Edge forever, and Windows holds touches back while it does. Keep the larger value.
    let next = (settle(s.top, top), settle(s.side, side));
    if next != (s.top, s.side) {
        (s.top, s.side) = next;
        post(ARRANGE);
    }
}

pub fn settle(now: i32, next: i32) -> i32 {
    if next < now && now - next <= 4 { now } else { next }
}

/// Settings need a real keyboard, so the layer steps aside while they are open.
pub fn allow_typing(on: bool) {
    let mut s = SHOWN.lock().unwrap();
    if s.alive() {
        s.typing = on;
        post(ARRANGE);
    }
}

pub fn close() {
    let mut s = SHOWN.lock().unwrap();
    if s.alive() {
        let _ = unsafe { PostMessageW(Some(s.edge()), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
    s.window = 0;
    post(HIDE);
}

unsafe extern "system" fn layer_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    const PEN_OR_FINGER_DOWN: usize = 4;
    let (w, x, y) = (wp.0, lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32);
    unsafe {
        match m {
            ARRANGE => arrange(h),
            HIDE => hide(h),
            WM_TIMER => {
                let s = *SHOWN.lock().unwrap();
                if !s.alive() || IsIconic(s.edge()).as_bool() || !IsWindowVisible(s.edge()).as_bool() {
                    hide(h);
                }
            }
            WM_MOUSEACTIVATE | WM_POINTERACTIVATE => return LRESULT(MA_NOACTIVATE as isize), // stay inactive, keep the input
            // Handled here, so Windows does not add delayed mouse clicks.
            WM_POINTERUPDATE if (w >> 16) & PEN_OR_FINGER_DOWN == 0 => {}
            WM_POINTERDOWN | WM_POINTERUP | WM_POINTERUPDATE | WM_POINTERCAPTURECHANGED => {
                let a = SHOWN.lock().unwrap().area;
                let kind = match m {
                    WM_POINTERDOWN => "down",
                    WM_POINTERUP => "up",
                    WM_POINTERUPDATE => "move",
                    _ => "cancel",
                };
                touch(kind, w as u32 & 0xffff, x - a.x, y - a.y);
            }
            WM_LBUTTONDOWN => {
                SetCapture(h);
                touch("down", 0, x, y);
            }
            WM_LBUTTONUP => {
                touch("up", 0, x, y);
                let _ = ReleaseCapture();
            }
            WM_MOUSEMOVE if w & 1 != 0 => touch("move", 0, x, y),
            _ => return DefWindowProcW(h, m, wp, lp),
        }
    }
    LRESULT(0)
}
