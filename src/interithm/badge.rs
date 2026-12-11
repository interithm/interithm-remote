//! Customer-edition session badge (docs §7.6): a small always-on-top window
//! shown while a support session grant exists. Two states only:
//! "Technician connected — <name>" and "Support session active — waiting
//! for reconnection", always with End Support. No close or minimise control,
//! no taskbar entry, re-asserted on top and kept on screen.
//! Runs on its own thread in the `--tray` process. Interithm addition (AGPL-3.0).

use hbb_common::{log, serde_json::{self, Value}};
use std::{ptr::null_mut, sync::Mutex};
use winapi::{
    shared::{
        minwindef::{LPARAM, LRESULT, UINT, WPARAM},
        windef::{HWND, RECT},
    },
    um::{libloaderapi::GetModuleHandleW, wingdi::*, winuser::*},
};

const W: i32 = 330;
const H: i32 = 64;
const ID_END: usize = 1001;
const TIMER_POLL: usize = 1;

#[derive(Default, Clone, PartialEq)]
struct View {
    technician: String,
    connected: bool,
}

lazy_static::lazy_static! {
    static ref VIEW: Mutex<View> = Mutex::new(View::default());
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn start() {
    if !super::is_customer_edition() || !super::agent::is_enabled() {
        return;
    }
    std::thread::spawn(|| unsafe { run() });
}

fn poll() -> View {
    let raw = crate::ipc::get_config("interithm-status").ok().flatten().unwrap_or_default();
    let v: Value = serde_json::from_str(&raw).unwrap_or(Value::Null);
    View {
        technician: v.get("sessionTechnician").and_then(Value::as_str).unwrap_or_default().to_owned(),
        connected: v.get("sessionConnected").and_then(Value::as_bool).unwrap_or(false),
    }
}

unsafe fn default_pos() -> (i32, i32) {
    let mut wa: RECT = std::mem::zeroed();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut wa as *mut _ as _, 0);
    (wa.right - W - 16, wa.top + 16)
}

unsafe fn run() {
    let class = wide("InterithmSupportBadge");
    let hinst = GetModuleHandleW(null_mut());
    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(wnd_proc),
        hInstance: hinst,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        lpszClassName: class.as_ptr(),
        ..std::mem::zeroed()
    };
    RegisterClassW(&wc);
    let (x, y) = default_pos();
    let hwnd = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        class.as_ptr(),
        wide("Interithm Support").as_ptr(),
        WS_POPUP | WS_BORDER,
        x, y, W, H,
        null_mut(), null_mut(), hinst, null_mut(),
    );
    if hwnd.is_null() {
        log::error!("interithm: badge window not created");
        return;
    }
    let btn = CreateWindowExW(
        0,
        wide("BUTTON").as_ptr(),
        wide("End Support").as_ptr(),
        WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32,
        W - 108, 15, 96, 32,
        hwnd, ID_END as _, hinst, null_mut(),
    );
    let font = GetStockObject(DEFAULT_GUI_FONT as i32);
    SendMessageW(btn, WM_SETFONT, font as WPARAM, 1);
    SetTimer(hwnd, TIMER_POLL, 2000, None);
    let mut msg: MSG = std::mem::zeroed();
    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
}

unsafe fn refresh(hwnd: HWND) {
    let v = poll();
    let changed = {
        let mut cur = VIEW.lock().unwrap();
        let changed = *cur != v;
        *cur = v.clone();
        changed
    };
    if v.technician.is_empty() {
        ShowWindow(hwnd, SW_HIDE);
        return;
    }
    // Keep it visible, on top and on a screen (it may be dragged or hidden by anyone).
    let mut r: RECT = std::mem::zeroed();
    GetWindowRect(hwnd, &mut r);
    if MonitorFromRect(&r, MONITOR_DEFAULTTONULL).is_null() {
        let (x, y) = default_pos();
        r.left = x;
        r.top = y;
    }
    SetWindowPos(hwnd, HWND_TOPMOST, r.left, r.top, W, H, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    if changed {
        InvalidateRect(hwnd, null_mut(), 1);
    }
}

unsafe fn paint(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    let v = VIEW.lock().unwrap().clone();
    let (bg, dot) = if v.connected { (RGB(232, 246, 236), RGB(19, 138, 75)) } else { (RGB(253, 243, 221), RGB(196, 120, 0)) };
    let brush = CreateSolidBrush(bg);
    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut rc);
    FillRect(hdc, &rc, brush);
    DeleteObject(brush as _);

    let dot_brush = CreateSolidBrush(dot);
    let old = SelectObject(hdc, dot_brush as _);
    let pen = SelectObject(hdc, GetStockObject(NULL_PEN as i32));
    Ellipse(hdc, 12, 15, 22, 25);
    SelectObject(hdc, pen);
    SelectObject(hdc, old);
    DeleteObject(dot_brush as _);

    SetBkMode(hdc, TRANSPARENT as i32);
    SelectObject(hdc, GetStockObject(DEFAULT_GUI_FONT as i32));
    let (l1, l2) = if v.connected {
        ("Technician connected".to_owned(), v.technician.clone())
    } else {
        ("Support session active".to_owned(), "Waiting for reconnection".to_owned())
    };
    let mut r1 = RECT { left: 30, top: 11, right: W - 116, bottom: 30 };
    let mut r2 = RECT { left: 30, top: 31, right: W - 116, bottom: 52 };
    SetTextColor(hdc, RGB(23, 32, 43));
    let t1 = wide(&l1);
    DrawTextW(hdc, t1.as_ptr(), -1, &mut r1, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
    SetTextColor(hdc, RGB(80, 90, 100));
    let t2 = wide(&l2);
    DrawTextW(hdc, t2.as_ptr(), -1, &mut r2, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
    EndPaint(hwnd, &ps);
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: UINT, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => {
            refresh(hwnd);
            0
        }
        WM_TIMER => {
            refresh(hwnd);
            0
        }
        WM_PAINT => {
            paint(hwnd);
            0
        }
        // Drag anywhere except the button.
        WM_NCHITTEST => {
            let hit = DefWindowProcW(hwnd, msg, wp, lp);
            if hit == HTCLIENT as isize { HTCAPTION as isize } else { hit }
        }
        WM_COMMAND if (wp & 0xffff) == ID_END => {
            std::thread::spawn(|| {
                hbb_common::allow_err!(crate::ipc::set_config("interithm-end", "Y".to_owned()));
            });
            ShowWindow(hwnd, SW_HIDE);
            0
        }
        // No way to close it while a session exists; End Support is the way out.
        WM_CLOSE | WM_SYSCOMMAND if msg == WM_CLOSE || (wp & 0xfff0) == SC_CLOSE || (wp & 0xfff0) == SC_MINIMIZE => 0,
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
