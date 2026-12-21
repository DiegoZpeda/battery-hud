#![windows_subsystem = "windows"]

mod models;
mod providers;

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::panic::{self, AssertUnwindSafe};
use std::path::PathBuf;
use std::ptr;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use hidapi::HidApi;
use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreatePen, CreateRoundRectRgn, CreateSolidBrush, DeleteObject,
    DrawTextW, EndPaint, FillRect, HDC, InvalidateRect, RoundRect, SelectObject, SetBkMode,
    SetTextColor, SetWindowRgn, DT_CENTER, DT_NOCLIP, DT_SINGLELINE, DT_VCENTER, PAINTSTRUCT,
    PS_SOLID, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW,
    GetClientRect, GetCursorPos, GetMessageW, GetWindowRect, LoadCursorW, LoadIconW,
    PostQuitMessage, RegisterClassExW, SetForegroundWindow, SetTimer, SetWindowPos,
    TrackPopupMenu, TranslateMessage, CREATESTRUCTW, CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA,
    GetWindowLongPtrW, HWND_TOPMOST, HTBOTTOM, HTBOTTOMRIGHT, HTCAPTION, HTRIGHT, IDC_ARROW,
    MF_SEPARATOR, MF_STRING, MSG, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD, WM_COMMAND, WM_CREATE, WM_DESTROY,
    WM_ERASEBKGND, WM_EXITSIZEMOVE, WM_NCHITTEST, WM_NCRBUTTONUP, WM_PAINT, WM_RBUTTONUP,
    WM_TIMER, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    WS_VISIBLE, SetWindowLongPtrW,
};

use models::{ChargeState, DeviceKind, PeripheralStatus};

#[repr(C)]
struct GdiplusStartupInput {
    gdiplus_version: u32,
    debug_event_callback: usize,
    suppress_background_thread: i32,
    suppress_external_codecs: i32,
}

#[link(name = "gdiplus")]
extern "system" {
    fn GdiplusStartup(token: *mut usize, input: *const GdiplusStartupInput, output: usize) -> i32;
    fn GdipCreateFromHDC(hdc: HDC, graphics: *mut usize) -> i32;
    fn GdipDeleteGraphics(graphics: usize) -> i32;
    fn GdipSetSmoothingMode(graphics: usize, mode: i32) -> i32;
    fn GdipCreatePen1(color: u32, width: f32, unit: i32, pen: *mut usize) -> i32;
    fn GdipDeletePen(pen: usize) -> i32;
    fn GdipCreateSolidFill(color: u32, brush: *mut usize) -> i32;
    fn GdipDeleteBrush(brush: usize) -> i32;
    fn GdipCreatePath(brush_mode: i32, path: *mut usize) -> i32;
    fn GdipDeletePath(path: usize) -> i32;
    fn GdipAddPathArc(path: usize, x: f32, y: f32, w: f32, h: f32, start: f32, sweep: f32) -> i32;
    fn GdipClosePathFigure(path: usize) -> i32;
    fn GdipDrawPath(graphics: usize, pen: usize, path: usize) -> i32;
    fn GdipFillPath(graphics: usize, brush: usize, path: usize) -> i32;
    fn GdipDrawArc(graphics: usize, pen: usize, x: f32, y: f32, w: f32, h: f32, start: f32, sweep: f32) -> i32;
    fn GdipDrawLine(graphics: usize, pen: usize, x1: f32, y1: f32, x2: f32, y2: f32) -> i32;
    fn GdipFillEllipse(graphics: usize, brush: usize, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn GdipAddPathLine(path: usize, x1: f32, y1: f32, x2: f32, y2: f32) -> i32;
}

unsafe fn add_round_rect(path: usize, x: f32, y: f32, w: f32, h: f32, r: f32) {
    let d = (r * 2.0).min(w).min(h);
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
}

fn colorref_to_argb(c: COLORREF) -> u32 {
    let r = c & 0xFF;
    let g = (c >> 8) & 0xFF;
    let b = (c >> 16) & 0xFF;
    0xFF00_0000 | (r << 16) | (g << 8) | b
}

const TIMER_POLL_ID: usize = 1;
const CMD_REFRESH: usize = 1001;
const CMD_QUIT: usize = 1002;

#[derive(Clone, Copy, PartialEq)]
struct SavedWindowState {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

struct AppState {
    devices: Arc<Mutex<Vec<PeripheralStatus>>>,
    trigger_refresh: Arc<Mutex<bool>>,
    last_count: usize,
}

fn log_error(msg: &str) {
    if let Some(base) = std::env::var_os("LOCALAPPDATA") {
        let dir = PathBuf::from(base).join("battery-hud");
        let _ = fs::create_dir_all(&dir);
        if let Ok(mut f) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("error.log"))
        {
            let secs = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let _ = writeln!(f, "[{secs}] {msg}");
        }
    }
}

fn state_file_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(base).join("battery-hud").join("window_state.txt"))
}

fn load_window_state() -> Option<SavedWindowState> {
    let path = state_file_path()?;
    let raw = fs::read_to_string(path).ok()?;
    let parts: Vec<i32> = raw
        .trim()
        .split(',')
        .filter_map(|s| s.trim().parse::<f32>().ok().map(|v| v.round() as i32))
        .collect();
    if parts.len() == 4 && parts[2] >= 100 && parts[3] >= 28 {
        Some(SavedWindowState {
            x: parts[0],
            y: parts[1],
            w: parts[2],
            h: parts[3],
        })
    } else {
        None
    }
}

fn save_window_state(hwnd: HWND) {
    unsafe {
        let mut rc: RECT = std::mem::zeroed();
        if GetWindowRect(hwnd, &mut rc) != 0 {
            let st = SavedWindowState {
                x: rc.left,
                y: rc.top,
                w: (rc.right - rc.left).max(110),
                h: (rc.bottom - rc.top).max(28),
            };
            if let Some(path) = state_file_path() {
                if let Some(parent) = path.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let _ = fs::write(path, format!("{},{},{},{}", st.x, st.y, st.w, st.h));
            }
        }
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

fn battery_color(pct: u8) -> COLORREF {
    if pct > 50 {
        rgb(74, 222, 128) // verde
    } else if pct > 20 {
        rgb(250, 204, 21) // amarillo
    } else {
        rgb(248, 113, 113) // rojo
    }
}

unsafe fn draw_icon(hdc: HDC, x: i32, cy: i32, kind: DeviceKind, color: COLORREF) {
    let mut g: usize = 0;
    if GdipCreateFromHDC(hdc, &mut g) != 0 || g == 0 {
        return;
    }
    GdipSetSmoothingMode(g, 4); // SmoothingModeAntiAlias

    let argb = colorref_to_argb(color);
    let mut pen: usize = 0;
    let mut brush: usize = 0;
    GdipCreatePen1(argb, 1.7, 2, &mut pen); // UnitPixel = 2
    GdipCreateSolidFill(argb, &mut brush);

    let fx = x as f32;
    let fcy = cy as f32;

    match kind {
        DeviceKind::Mouse => {
            let mut path: usize = 0;
            GdipCreatePath(0, &mut path);
            add_round_rect(path, fx + 1.0, fcy - 7.5, 11.0, 15.0, 5.5);
            GdipDrawPath(g, pen, path);
            GdipDeletePath(path);
            GdipDrawLine(g, pen, fx + 6.5, fcy - 4.5, fx + 6.5, fcy - 0.5);
        }
        DeviceKind::Headset => {
            // Arco suave de diadema
            GdipDrawArc(g, pen, fx + 1.0, fcy - 7.0, 12.0, 12.5, 180.0, 180.0);
            // Auriculares redondeados
            let mut p1: usize = 0;
            GdipCreatePath(0, &mut p1);
            add_round_rect(p1, fx + 0.0, fcy - 1.0, 3.6, 7.2, 1.6);
            GdipFillPath(g, brush, p1);
            GdipDeletePath(p1);

            let mut p2: usize = 0;
            GdipCreatePath(0, &mut p2);
            add_round_rect(p2, fx + 10.4, fcy - 1.0, 3.6, 7.2, 1.6);
            GdipFillPath(g, brush, p2);
            GdipDeletePath(p2);
        }
        DeviceKind::Gamepad => {
            let mut path: usize = 0;
            GdipCreatePath(0, &mut path);
            add_round_rect(path, fx + 0.5, fcy - 5.0, 14.0, 10.0, 4.0);
            GdipDrawPath(g, pen, path);
            GdipDeletePath(path);
            GdipFillEllipse(g, brush, fx + 3.5, fcy - 1.5, 2.6, 2.6);
            GdipFillEllipse(g, brush, fx + 9.0, fcy - 1.5, 2.6, 2.6);
        }
        DeviceKind::Keyboard | DeviceKind::Other => {
            let mut path: usize = 0;
            GdipCreatePath(0, &mut path);
            add_round_rect(path, fx + 0.5, fcy - 5.0, 14.0, 10.0, 2.2);
            GdipDrawPath(g, pen, path);
            GdipDeletePath(path);
            GdipDrawLine(g, pen, fx + 3.5, fcy + 1.5, fx + 11.5, fcy + 1.5);
        }
    }

    if pen != 0 {
        GdipDeletePen(pen);
    }
    if brush != 0 {
        GdipDeleteBrush(brush);
    }
    GdipDeleteGraphics(g);
}

unsafe fn draw_charging_bolt(hdc: HDC, x: i32, cy: i32, color: COLORREF) {
    let mut g: usize = 0;
    if GdipCreateFromHDC(hdc, &mut g) != 0 || g == 0 {
        return;
    }
    GdipSetSmoothingMode(g, 4);
    let mut brush: usize = 0;
    GdipCreateSolidFill(colorref_to_argb(color), &mut brush);
    let mut path: usize = 0;
    GdipCreatePath(0, &mut path);

    let fx = x as f32;
    let fcy = cy as f32;
    // Rayo estilizado de ~7x12 px
    let pts = [
        (fx + 4.5, fcy - 6.0),
        (fx + 0.0, fcy + 0.5),
        (fx + 3.2, fcy + 0.5),
        (fx + 1.8, fcy + 6.0),
        (fx + 7.0, fcy - 1.0),
        (fx + 3.6, fcy - 1.0),
    ];
    for w in pts.windows(2) {
        GdipAddPathLine(path, w[0].0, w[0].1, w[1].0, w[1].1);
    }
    GdipClosePathFigure(path);
    GdipFillPath(g, brush, path);

    GdipDeletePath(path);
    if brush != 0 {
        GdipDeleteBrush(brush);
    }
    GdipDeleteGraphics(g);
}

unsafe fn paint_window(hwnd: HWND, state: &AppState) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);

    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut rc);
    let w = rc.right - rc.left;
    let h = rc.bottom - rc.top;

    // Fondo y borde redondeado
    let bg_brush = CreateSolidBrush(rgb(20, 22, 27));
    let border_pen = CreatePen(PS_SOLID as i32, 1, rgb(52, 56, 68));
    FillRect(hdc, &rc, bg_brush);
    let old_pen = SelectObject(hdc, border_pen);
    let old_brush = SelectObject(hdc, bg_brush);
    RoundRect(hdc, 0, 0, w, h, 14, 14);
    SelectObject(hdc, old_pen);
    SelectObject(hdc, old_brush);
    DeleteObject(border_pen);
    DeleteObject(bg_brush);

    let font_name = to_wide("Segoe UI");
    let font = CreateFontW(
        17,
        0,
        0,
        0,
        600,
        0,
        0,
        0,
        1,
        0,
        0,
        4,
        0,
        font_name.as_ptr(),
    );
    let old_font = SelectObject(hdc, font);
    SetBkMode(hdc, TRANSPARENT as i32);

    let devices = state.devices.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let cy = h / 2;

    if devices.is_empty() {
        SetTextColor(hdc, rgb(156, 163, 175));
        let mut msg = to_wide("Buscando...");
        let mut trc = rc;
        DrawTextW(
            hdc,
            msg.as_mut_ptr(),
            -1,
            &mut trc,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
    } else {
        let mut x = 10;
        for dev in &devices {
            let color = dev
                .battery_pct
                .map(battery_color)
                .unwrap_or(rgb(156, 163, 175));

            draw_icon(hdc, x, cy, dev.kind, color);
            x += 19;

            let label = match dev.battery_pct {
                Some(p) => format!("{p}%"),
                None => "--".to_string(),
            };
            let mut wlabel = to_wide(&label);
            SetTextColor(hdc, color);
            let mut trc = RECT {
                left: x,
                top: 0,
                right: x + 42,
                bottom: h,
            };
            DrawTextW(
                hdc,
                wlabel.as_mut_ptr(),
                -1,
                &mut trc,
                DT_VCENTER | DT_SINGLELINE | DT_NOCLIP,
            );
            let text_w = match dev.battery_pct {
                Some(100) => 38,
                Some(p) if p >= 10 => 32,
                _ => 26,
            };
            x += text_w;
            if dev.charge_state == ChargeState::Charging {
                draw_charging_bolt(hdc, x, cy, rgb(250, 204, 21));
                x += 12;
            } else {
                x += 8;
            }
        }
    }

    SelectObject(hdc, old_font);
    DeleteObject(font);
    EndPaint(hwnd, &ps);
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CREATE {
        let cs = &*(lparam as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        let mut rc: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut rc);
        let rgn = CreateRoundRectRgn(0, 0, rc.right + 1, rc.bottom + 1, 14, 14);
        SetWindowRgn(hwnd, rgn, 1);
        SetTimer(hwnd, TIMER_POLL_ID, 1000, None);
        return 0;
    }

    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState;

    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            if !state_ptr.is_null() {
                paint_window(hwnd, &*state_ptr);
            }
            0
        }
        WM_TIMER => {
            if !state_ptr.is_null() {
                let st = &mut *state_ptr;
                let devs = st.devices.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let count = devs.len();
                if count > 0 {
                    let mut needed_w = 12i32;
                    for d in &devs {
                        let text_w = match d.battery_pct {
                            Some(100) => 38,
                            Some(p) if p >= 10 => 32,
                            _ => 26,
                        };
                        let extra = if d.charge_state == ChargeState::Charging { 12 } else { 8 };
                        needed_w += 19 + text_w + extra;
                    }
                    let new_w = needed_w.clamp(100, 560);
                    let mut rc: RECT = std::mem::zeroed();
                    GetWindowRect(hwnd, &mut rc);
                    let cur_w = rc.right - rc.left;
                    if count != st.last_count || (new_w - cur_w).abs() >= 4 {
                        st.last_count = count;
                        let h = (rc.bottom - rc.top).max(36);
                        let new_x = rc.right - new_w;
                        SetWindowPos(
                            hwnd,
                            HWND_TOPMOST,
                            new_x,
                            rc.top,
                            new_w,
                            h,
                            SWP_NOACTIVATE,
                        );
                        let rgn = CreateRoundRectRgn(0, 0, new_w + 1, h + 1, 14, 14);
                        SetWindowRgn(hwnd, rgn, 1);
                        save_window_state(hwnd);
                    } else {
                        SetWindowPos(
                            hwnd,
                            HWND_TOPMOST,
                            0,
                            0,
                            0,
                            0,
                            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                        );
                    }
                } else {
                    SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
                InvalidateRect(hwnd, ptr::null(), 0);
            }
            0
        }
        WM_NCHITTEST => {
            let mut rc: RECT = std::mem::zeroed();
            GetWindowRect(hwnd, &mut rc);
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let border = 7;
            let on_right = x >= rc.right - border;
            let on_bottom = y >= rc.bottom - border;
            if on_right && on_bottom {
                return HTBOTTOMRIGHT as LRESULT;
            }
            if on_right {
                return HTRIGHT as LRESULT;
            }
            if on_bottom {
                return HTBOTTOM as LRESULT;
            }
            HTCAPTION as LRESULT
        }
        WM_EXITSIZEMOVE => {
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            let rgn = CreateRoundRectRgn(0, 0, rc.right + 1, rc.bottom + 1, 14, 14);
            SetWindowRgn(hwnd, rgn, 1);
            save_window_state(hwnd);
            InvalidateRect(hwnd, ptr::null(), 0);
            0
        }
        WM_RBUTTONUP | WM_NCRBUTTONUP => {
            let menu = CreatePopupMenu();
            let txt_ref = to_wide("Actualizar ahora");
            let txt_quit = to_wide("Cerrar");
            AppendMenuW(menu, MF_STRING, CMD_REFRESH, txt_ref.as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
            AppendMenuW(menu, MF_STRING, CMD_QUIT, txt_quit.as_ptr());

            let mut pt: POINT = std::mem::zeroed();
            GetCursorPos(&mut pt);
            SetForegroundWindow(hwnd);
            let cmd = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD,
                pt.x,
                pt.y,
                0,
                hwnd,
                ptr::null(),
            );
            DestroyMenu(menu);

            if cmd == CMD_REFRESH as i32 && !state_ptr.is_null() {
                *(*state_ptr)
                    .trigger_refresh
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = true;
            } else if cmd == CMD_QUIT as i32 {
                PostQuitMessage(0);
            }
            0
        }
        WM_COMMAND => {
            let id = (wparam & 0xFFFF) as usize;
            if id == CMD_QUIT {
                PostQuitMessage(0);
            }
            0
        }
        WM_DESTROY => {
            save_window_state(hwnd);
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn main() {
    panic::set_hook(Box::new(|info| {
        log_error(&format!("PANIC: {info}"));
    }));

    let saved = load_window_state();
    let devices = Arc::new(Mutex::new(Vec::<PeripheralStatus>::new()));
    let trigger_refresh = Arc::new(Mutex::new(true));

    let devices_bg = Arc::clone(&devices);
    let trigger_bg = Arc::clone(&trigger_refresh);

    thread::spawn(move || {
        let mut hid = HidApi::new().ok();
        let mut cache = HashMap::new();
        let mut last_poll = Instant::now() - Duration::from_secs(60);

        loop {
            let manual = {
                let mut flag = trigger_bg.lock().unwrap_or_else(|e| e.into_inner());
                let was = *flag;
                *flag = false;
                was
            };

            if manual || last_poll.elapsed() >= Duration::from_secs(5) {
                if hid.is_none() {
                    hid = HidApi::new().ok();
                }

                let res = panic::catch_unwind(AssertUnwindSafe(|| {
                    providers::collect_all(hid.as_mut(), &mut cache)
                }));

                match res {
                    Ok(list) => {
                        *devices_bg.lock().unwrap_or_else(|e| e.into_inner()) = list;
                    }
                    Err(_) => {
                        log_error("Panic recuperado en lectura HID/PnP");
                    }
                }
                last_poll = Instant::now();
            }

            thread::sleep(Duration::from_millis(250));
        }
    });

    let app_state = Box::new(AppState {
        devices,
        trigger_refresh,
        last_count: 0,
    });
    let state_ptr = Box::into_raw(app_state);

    unsafe {
        let mut gdiplus_token: usize = 0;
        let gdip_input = GdiplusStartupInput {
            gdiplus_version: 1,
            debug_event_callback: 0,
            suppress_background_thread: 0,
            suppress_external_codecs: 0,
        };
        GdiplusStartup(&mut gdiplus_token, &gdip_input, 0);

        let hinstance = GetModuleHandleW(ptr::null());
        let class_name = to_wide("BatteryHudWin32");
        let title = to_wide("Batería de Periféricos");

        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: LoadIconW(hinstance, 1 as *const u16),
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
            hbrBackground: ptr::null_mut(),
            lpszMenuName: ptr::null(),
            lpszClassName: class_name.as_ptr(),
            hIconSm: ptr::null_mut(),
        };
        RegisterClassExW(&wc);

        let (x, y, w, h) = match saved {
            Some(s) => (s.x, s.y, s.w, s.h),
            None => (120, 120, 205, 36),
        };

        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_POPUP | WS_VISIBLE,
            x,
            y,
            w,
            h,
            ptr::null_mut(),
            ptr::null_mut(),
            hinstance,
            state_ptr as *const core::ffi::c_void,
        );

        if hwnd.is_null() {
            log_error("CreateWindowExW devolvio null");
            return;
        }

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
