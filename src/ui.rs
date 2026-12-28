//! Small helpers around Windows' own user interface.
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PCWSTR, w};

pub fn sharp_text() {
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

/// The value of --name=value.
pub fn arg(name: &str) -> Option<String> {
    std::env::args().find_map(|a| Some(a.strip_prefix("--")?.strip_prefix(name)?.strip_prefix('=')?.to_string()))
}

pub fn flag(name: &str) -> bool {
    std::env::args().any(|a| a == name)
}

/// Where the settings file is: next to the program, unless --data says otherwise.
pub fn data(file: &str) -> std::path::PathBuf {
    let beside = || std::env::current_exe().ok().and_then(|p| Some(p.parent()?.to_path_buf())).unwrap_or_default();
    arg("data").map_or_else(beside, Into::into).join(file)
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// "x,y,width,height"
pub fn area(s: &str) -> Option<Area> {
    let n: Vec<i32> = s.split(',').map_while(|n| n.parse().ok()).collect();
    if let [x, y, w, h] = n[..] { Some(Area { x, y, w, h }) } else { None }
}

pub struct Screen {
    pub area: Area,
    primary: bool,
}

pub fn screens() -> Vec<Screen> {
    unsafe extern "system" fn add(m: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        unsafe {
            let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            if GetMonitorInfoW(m, &mut i).as_bool() {
                let r = i.rcMonitor;
                let area = Area { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top };
                (*(list.0 as *mut Vec<Screen>)).push(Screen { area, primary: i.dwFlags & MONITORINFOF_PRIMARY != 0 });
            }
            true.into()
        }
    }
    let mut list: Vec<Screen> = Vec::new();
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(add), LPARAM(&raw mut list as isize)) };
    list
}

impl Screen {
    pub fn describe(&self, n: usize) -> String {
        format!("Display {n} ({} x {}{})", self.area.w, self.area.h, if self.primary { ", main" } else { "" })
    }
}

/// Opens an address in the usual browser.
pub fn open(url: &str) {
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(url), None, None, SW_SHOWNORMAL) };
}

pub fn message(text: &str, title: PCWSTR) {
    unsafe { MessageBoxW(None, &HSTRING::from(text), title, MB_OK) };
}

pub fn icon(size: i32) -> HICON {
    unsafe { CreateIconFromResourceEx(include_bytes!("icon.png"), true, 0x30000, size, size, LR_DEFAULTCOLOR) }.unwrap_or_default()
}

pub type Proc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

pub fn window(class: PCWSTR, title: PCWSTR, act: Proc, ex: WINDOW_EX_STYLE, style: WINDOW_STYLE, back: HBRUSH, size: (i32, i32)) -> HWND {
    unsafe {
        let module: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let c = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(act),
            hInstance: module,
            lpszClassName: class,
            hbrBackground: back,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hIcon: if style.contains(WS_CAPTION) { icon(32) } else { HICON::default() },
            ..Default::default()
        };
        RegisterClassExW(&c);
        CreateWindowExW(ex, class, title, style, CW_USEDEFAULT, CW_USEDEFAULT, size.0, size.1, None, None, Some(module), None).expect("no window")
    }
}

/// Handles the program's messages until it ends. `dialog` gets keyboard moves between its controls.
pub fn run(dialog: Option<HWND>) {
    unsafe {
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            if dialog.is_some_and(|d| IsDialogMessageW(d, &m).as_bool()) {
                continue;
            }
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

/// Shows a menu at the pointer and returns the number of the picked line, from 1, or 0. An empty text is a divider.
pub fn menu(owner: HWND, lines: &[String]) -> usize {
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return 0 };
        for (i, l) in lines.iter().enumerate() {
            let _ = AppendMenuW(m, if l.is_empty() { MF_SEPARATOR } else { MF_STRING }, i + 1, &HSTRING::from(l));
        }
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let _ = SetForegroundWindow(owner); // so a click elsewhere closes the menu
        let picked = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, None, owner, None);
        let _ = DestroyMenu(m);
        picked.0 as usize
    }
}
