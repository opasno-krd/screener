#![windows_subsystem = "windows"]
mod capture;
mod clipboard;
mod config;
mod editor;
mod gdi;
mod settings;

use capture::{bgra_to_rgba, capture_region, save_raw_png, Selection};
use clipboard::{copy_dib, write_png};
use config::Config;
use editor::Editor;
use gdi::{HBitmapGuard, HBrushGuard, HPenGuard, MemDc, ScreenDc};
use settings::SettingsDlg;

use chrono::Local;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::{Code, HotKey, Modifiers}};
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use tray_icon::{menu::MenuEvent, Icon, menu::MenuId, menu::MenuItem, TrayIconBuilder};
use windows::Win32::Foundation::{COLORREF, HANDLE, HWND, LPARAM, LRESULT, WAIT_OBJECT_0, WPARAM};
use windows::Win32::Graphics::Gdi::{
    AlphaBlend, BLENDFUNCTION, BITMAPINFO, DIB_RGB_COLORS, GetStockObject, GET_STOCK_OBJECT_FLAGS,
    HGDIOBJ, HDC, InvalidateRect, PAINTSTRUCT, UpdateWindow, CreateCompatibleBitmap,
    CreateCompatibleDC, DeleteDC, DeleteObject, SelectObject, BitBlt, SRCCOPY, CreatePen,
    PEN_STYLE, PS_SOLID, SetDIBitsToDevice, Rectangle,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, ReleaseCapture, SetCapture, SetFocus, VK_ESCAPE,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, NIF_ICON, NIF_MESSAGE,
    NIF_TIP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    GetSystemMetrics, GetWindowLongPtrW as GetWindowLongPtrW_, HMENU, LoadCursorW, LoadIconW,
    MsgWaitForMultipleObjects, PeekMessageW, PostQuitMessage, RegisterClassExW,
    SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    TranslateMessage, WM_ERASEBKGND, WM_LBUTTONDBLCLK,
    CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, GWLP_USERDATA, HWND_TOPMOST, IDC_ARROW,
    IDI_APPLICATION, LWA_COLORKEY, MSG, PM_REMOVE, QS_ALLINPUT, SM_CXSCREEN, SM_CYSCREEN,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOW, WM_APP, WM_DESTROY, WM_HOTKEY,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_QUIT, WM_RBUTTONDOWN,
    WINDOW_EX_STYLE, WINDOW_STYLE, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_TOPMOST, WS_POPUP,
};

const WM_TRAY: u32 = WM_APP + 1;
const COLOR_KEY: u32 = 0x00010101;

struct State {
    hwnd: HWND,
    selecting: bool,
    start: Option<(i32, i32)>,
    cur: Option<(i32, i32)>,
    screen_buf: Vec<u8>,
    screen_w: i32,
    screen_h: i32,
    hotkey: HotKey,
    tx: Sender<Msg>,
    cfg: Config,
}

enum Msg {
    Capture,
    Save(Option<Selection>),
    OpenEditor(Option<(Vec<u8>, i32, i32, i32, i32)>),
    OpenSettings,
    Quit,
}

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn hotkey_from_cfg(cfg: &Config) -> HotKey {
    let m = match cfg.hotkey.modifiers {
        1 => Modifiers::CONTROL,
        2 => Modifiers::SHIFT,
        4 => Modifiers::ALT,
        _ => Modifiers::CONTROL | Modifiers::SHIFT,
    };
    let kc = match cfg.hotkey.key.as_str() {
        "KeyA" => Code::KeyA,
        "KeyD" => Code::KeyD,
        "KeyF" => Code::KeyF,
        _ => Code::KeyS,
    };
    HotKey::new(Some(m), kc)
}

fn make_tray_icon() -> Result<Icon, Box<dyn std::error::Error>> {
    let mut rgba = Vec::with_capacity(16 * 16 * 4);
    for y in 0..16 {
        for x in 0..16 {
            let border = x == 0 || x == 15 || y == 0 || y == 15;
            let inner = x >= 4 && x <= 11 && y >= 4 && y <= 11;
            let (r, g, b) = if border {
                (0x1f, 0x1f, 0x1f)
            } else if inner {
                (0x2e, 0x86, 0xff)
            } else {
                (0xff, 0xff, 0xff)
            };
            rgba.push(r);
            rgba.push(g);
            rgba.push(b);
            rgba.push(0xff);
        }
    }
    Ok(Icon::from_rgba(rgba, 16, 16)?)
}

unsafe extern "system" fn overlay_wnd_proc(
    hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_ERASEBKGND => {
            LRESULT(1)
        }
        WM_KEYDOWN => {
            if wparam.0 == VK_ESCAPE.0 as usize {
                let state_ptr = unsafe { GetWindowLongPtrW_(hwnd, GWLP_USERDATA) as *mut State };
                if !state_ptr.is_null() {
                    let state = unsafe { &mut *state_ptr };
                    state.selecting = false;
                    state.start = None;
                    state.cur = None;
                    let _ = ReleaseCapture();
                    let _ = state.tx.send(Msg::Save(None));
                }
                LRESULT(0)
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = unsafe { windows::Win32::Graphics::Gdi::BeginPaint(hwnd, &mut ps) };
            let state_ptr = GetWindowLongPtrW_(hwnd, GWLP_USERDATA) as *mut State;
            if !state_ptr.is_null() {
                let state = unsafe { &*state_ptr };
                let mem = MemDc::new();
                if let Some(mem) = mem {
                    let bmp = unsafe { CreateCompatibleBitmap(hdc, state.screen_w, state.screen_h) };
                    if !bmp.is_invalid() {
                        let _bmp = HBitmapGuard(bmp);
                        unsafe {
                            let old = SelectObject(*mem, bmp.into());
                            if !state.screen_buf.is_empty() && state.screen_w > 0 && state.screen_h > 0 {
                                let mut bmi = BITMAPINFO::default();
                                bmi.bmiHeader.biSize = std::mem::size_of::<windows::Win32::Graphics::Gdi::BITMAPINFOHEADER>() as u32;
                                bmi.bmiHeader.biWidth = state.screen_w;
                                bmi.bmiHeader.biHeight = -state.screen_h;
                                bmi.bmiHeader.biPlanes = 1;
                                bmi.bmiHeader.biBitCount = 32;
                                bmi.bmiHeader.biCompression = 0;
                                let _ = SetDIBitsToDevice(*mem, 0, 0, state.screen_w as u32, state.screen_h as u32, 0, 0, 0, state.screen_h as u32, state.screen_buf.as_ptr() as *const _, &bmi, DIB_RGB_COLORS);
                            }
                            if state.selecting {
                                if let (Some(s), Some(e)) = (state.start, state.cur) {
                                    let x = s.0.min(e.0);
                                    let y = s.1.min(e.1);
                                    let ww = (e.0 - s.0).abs();
                                    let hh = (e.1 - s.1).abs();
                                    if ww >= 5 && hh >= 5 {
                                        let pen = CreatePen(PEN_STYLE(0), 2, COLORREF(0x0000FF));
                                        let oldp = SelectObject(*mem, pen.into());
                                        let brush = GetStockObject(GET_STOCK_OBJECT_FLAGS(5));
                                        let _ = SelectObject(*mem, brush);
                                        Rectangle(*mem, x, y, x + ww, y + hh);
                                        let _ = SelectObject(*mem, oldp);
                                        let _ = DeleteObject(pen.into());
                                    }
                                }
                            }
                            let _ = BitBlt(hdc, 0, 0, state.screen_w, state.screen_h, Some(*mem), 0, 0, SRCCOPY);
                            let _ = SelectObject(*mem, old);
                        }
                    }
                }
            }
            let _ = windows::Win32::Graphics::Gdi::EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let state_ptr = GetWindowLongPtrW_(hwnd, GWLP_USERDATA) as *mut State;
            if !state_ptr.is_null() {
                let state = &mut *state_ptr;
                if state.selecting {
                    let x = ((lparam.0 & 0xFFFF) as i32) as i32;
                    let y = (((lparam.0 >> 16) & 0xFFFF) as i32) as i32;
                    state.cur = Some((x, y));
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
    let state_ptr = unsafe { GetWindowLongPtrW_(hwnd, GWLP_USERDATA) as *mut State };
    if !state_ptr.is_null() {
        let state = unsafe { &mut *state_ptr };
        state.selecting = true;
        let x = ((lparam.0 & 0xFFFF) as i32) as i32;
        let y = (((lparam.0 >> 16) & 0xFFFF) as i32) as i32;
        state.start = Some((x, y));
        state.cur = state.start;
        let _ = SetCapture(hwnd);
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
    LRESULT(0)
        }
        WM_LBUTTONUP => {
            let state_ptr = unsafe { GetWindowLongPtrW_(hwnd, GWLP_USERDATA) as *mut State };
            if !state_ptr.is_null() {
                let state = unsafe { &mut *state_ptr };
                if state.selecting {
                    state.selecting = false;
                    let _ = ReleaseCapture();
                    if let (Some(s), Some(e)) = (state.start, state.cur) {
                        if let Some(sel) = capture::normalize(s.0, s.1, e.0, e.1) {
                            let _ = state.tx.send(Msg::Save(Some(sel)));
                        } else {
                            let _ = state.tx.send(Msg::Save(None));
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            let state_ptr = unsafe { GetWindowLongPtrW_(hwnd, GWLP_USERDATA) as *mut State };
            if !state_ptr.is_null() {
                let state = unsafe { &mut *state_ptr };
                state.selecting = false;
                state.start = None;
                state.cur = None;
                let _ = ReleaseCapture();
                let _ = ShowWindow(hwnd, SW_HIDE);
                let _ = state.tx.send(Msg::Save(None));
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            let state_ptr = unsafe { GetWindowLongPtrW_(hwnd, GWLP_USERDATA) as *mut State };
            if !state_ptr.is_null() {
                let _ = (*state_ptr).tx.send(Msg::Capture);
            }
            LRESULT(0)
        }
        WM_TRAY => {
            let state_ptr = unsafe { GetWindowLongPtrW_(hwnd, GWLP_USERDATA) as *mut State };
            if !state_ptr.is_null() {
                let state = unsafe { &mut *state_ptr };
                if wparam.0 == 1 {
                    match lparam.0 as u32 {
                        WM_LBUTTONDBLCLK => {
                            let _ = state.tx.send(Msg::Capture);
                        }
                        _ => {}
                    }
                }
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    unsafe {
        windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
            windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        )?;
    }

    let mut cfg = config::load();
    let (tx, rx): (Sender<Msg>, Receiver<Msg>) = mpsc::channel();
    let mut hotkey = hotkey_from_cfg(&cfg);

    let hinstance = unsafe { GetModuleHandleW(None)? };
    let class_name = w("ScrClass");
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(overlay_wnd_proc),
        hInstance: hinstance.into(),
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW)? },
        hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH(std::ptr::null_mut()),
        lpszClassName: windows::core::PCWSTR(class_name.as_ptr()),
        ..Default::default()
    };
    unsafe {
        let _ = RegisterClassExW(&wc);
    }

    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(WS_EX_TOPMOST.0),
            windows::core::PCWSTR(class_name.as_ptr()),
            windows::core::PCWSTR(w("Scr").as_ptr()),
            WINDOW_STYLE(WS_POPUP.0),
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinstance.into()),
            None,
        )?
    };

    let state = Box::new(State {
        hwnd,
        selecting: false,
        start: None,
        cur: None,
        screen_buf: Vec::new(),
        screen_w: 0,
        screen_h: 0,
        hotkey: hotkey.clone(),
        tx: tx.clone(),
        cfg: cfg.clone(),
    });
    unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize) };

    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
        let _ = UpdateWindow(hwnd);
    }

    let mut manager = GlobalHotKeyManager::new()?;
    manager.register(hotkey.clone())?;

    let icon = make_tray_icon()?;
    let menu = tray_icon::menu::Menu::new();
    let id_capture = MenuId::new("capture");
    let id_settings = MenuId::new("settings");
    let id_quit = MenuId::new("quit");
    let _ = menu.append(&MenuItem::with_id(id_capture.clone(), "Сделать скриншот", true, None));
    let _ = menu.append(&MenuItem::with_id(id_settings.clone(), "Настройки", true, None));
    let _ = menu.append(&MenuItem::with_id(id_quit.clone(), "Выход", true, None));

    let _tray = TrayIconBuilder::new()
        .with_icon(icon)
        .with_menu(Box::new(menu))
        .with_tooltip("Скриншотер")
        .build()?;

    let mut msg = MSG::default();
    loop {
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id == id_capture {
                let _ = tx.send(Msg::Capture);
            } else if ev.id == id_settings {
                let _ = tx.send(Msg::OpenSettings);
            } else if ev.id == id_quit {
                let _ = tx.send(Msg::Quit);
            }
        }
        while let Ok(ev) = GlobalHotKeyEvent::receiver().try_recv() {
            if ev.state == HotKeyState::Released {
                let _ = tx.send(Msg::Capture);
            }
        }

        unsafe {
            let r = MsgWaitForMultipleObjects(Some(&[]), false, 20, QS_ALLINPUT);
            if r == WAIT_OBJECT_0 {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_QUIT {
                        break;
                    }
                    if msg.message == WM_HOTKEY {
                        let _ = tx.send(Msg::Capture);
                    }
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }

        let mut quit = false;
        loop {
            match rx.try_recv() {
                Ok(Msg::Capture) => {
                    let (left, top, cx, cy) = capture::virtual_screen_rect();
                    let full = capture::capture_region(capture::Selection { x: left, y: top, w: cx, h: cy }).unwrap_or_default();
                    {
                        unsafe {
                            let state_ptr = GetWindowLongPtrW_(hwnd, GWLP_USERDATA) as *mut State;
                            if !state_ptr.is_null() {
                                let state = &mut *state_ptr;
                                state.screen_buf = full;
                                state.screen_w = cx;
                                state.screen_h = cy;
                            }
                        }
                    }
                    unsafe {
                        let _ = SetWindowPos(
                            hwnd,
                            Some(HWND_TOPMOST),
                            left,
                            top,
                            cx,
                            cy,
                            SWP_NOACTIVATE,
                        );
                        let _ = ShowWindow(hwnd, SW_SHOW);
                        let _ = SetFocus(Some(hwnd));
                        let _ = UpdateWindow(hwnd);
                    }
                }
                Ok(Msg::Save(sel)) => {
                    if let Some(s) = sel {
                        unsafe {
                            let _ = ShowWindow(hwnd, SW_HIDE);
                            let _ = UpdateWindow(hwnd);
                            let _ = InvalidateRect(Some(hwnd), None, false);
                        }
                        let mut rgb: Vec<u8> = Vec::new();
                        unsafe {
                            let state_ptr = GetWindowLongPtrW_(hwnd, GWLP_USERDATA) as *mut State;
                            if !state_ptr.is_null() {
                                let st = &mut *state_ptr;
                                if s.x >= 0 && s.y >= 0 && s.w > 0 && s.h > 0
                                    && (s.x + s.w) <= st.screen_w && (s.y + s.h) <= st.screen_h
                                {
                                    let row = st.screen_w as usize * 4;
                                    let sx = s.x as usize * 4;
                                    let mut out = Vec::with_capacity((s.w * s.h * 4) as usize);
                                    for row_i in 0..s.h {
                                        let src_off = (s.y as usize + row_i as usize) * row + sx;
                                        let dst_off = row_i as usize * (s.w as usize * 4);
                                        if src_off + (s.w as usize * 4) <= st.screen_buf.len() {
                                            out.resize((row_i as usize + 1) * (s.w as usize * 4), 0);
                                            out[dst_off..dst_off + (s.w as usize * 4)]
                                                .copy_from_slice(&st.screen_buf[src_off..src_off + (s.w as usize * 4)]);
                                        }
                                    }
                                    rgb = bgra_to_rgba(&out);
                                }
                            }
                        }
                        if !rgb.is_empty() {
                            if cfg.autosave {
                                let _ = save_raw_png(&rgb, s.w as u32, s.h as u32);
                            }
                            if cfg.mode == "editor" {
                                let _ = tx.send(Msg::OpenEditor(Some((rgb, s.w, s.h, s.x, s.y))));
                            } else {
                                let _ = copy_dib(hwnd, &rgb, s.w as u32, s.h as u32);
                            }
                        }
                    } else {
                        unsafe {
                            let _ = ShowWindow(hwnd, SW_HIDE);
                        }
                    }
                }
                Ok(Msg::OpenEditor(Some((buf, w, h, x, y)))) => {
                    if let Some(editor_hwnd) = Editor::new(buf, w, h, x, y) {
                        let mut em = MSG::default();
                        loop {
                            while let Ok(ev) = MenuEvent::receiver().try_recv() {
                                if ev.id == id_quit {
                                    let _ = tx.send(Msg::Quit);
                                }
                            }
                            unsafe {
                                let r = MsgWaitForMultipleObjects(Some(&[]), false, 20, QS_ALLINPUT);
                                if r == WAIT_OBJECT_0 {
                                    while PeekMessageW(&mut em, None, 0, 0, PM_REMOVE).as_bool() {
                                        if em.message == WM_QUIT {
                                            break;
                                        }
                                        if em.message == WM_KEYDOWN {
                                            let vk = em.wParam.0 as u32;
                                            if vk == 27 {
                                                let _ = DestroyWindow(editor_hwnd);
                                                break;
                                            }
                                        }
                                        let _ = TranslateMessage(&em);
                                        let _ = DispatchMessageW(&em);
                                    }
                                }
                            }
                            unsafe {
                                let ptr = GetWindowLongPtrW_(editor_hwnd, GWLP_USERDATA) as *mut editor::Editor;
                                if ptr.is_null() {
                                    break;
                                }
                            }
                        }
                        unsafe {
                            let _ = ShowWindow(hwnd, SW_HIDE);
                        }
                    }
                }
                Ok(Msg::OpenEditor(None)) => {
                    unsafe {
                        let _ = ShowWindow(hwnd, SW_HIDE);
                    }
                }
                Ok(Msg::OpenSettings) => {
                    let dlg_cfg = cfg.clone();
                    if let Some(dlg_hwnd) = SettingsDlg::open(hwnd, dlg_cfg) {
                        let mut dm = MSG::default();
                        loop {
                            while let Ok(ev) = MenuEvent::receiver().try_recv() {
                                if ev.id == id_quit {
                                    let _ = tx.send(Msg::Quit);
                                }
                            }
                            unsafe {
                                let r = MsgWaitForMultipleObjects(Some(&[]), false, 20, QS_ALLINPUT);
                                if r == WAIT_OBJECT_0 {
                                    while PeekMessageW(&mut dm, None, 0, 0, PM_REMOVE).as_bool() {
                                        if dm.message == WM_QUIT {
                                            break;
                                        }
                                        TranslateMessage(&dm);
                                        DispatchMessageW(&dm);
                                    }
                                }
                            }
                            unsafe {
                                let ptr = GetWindowLongPtrW_(dlg_hwnd, GWLP_USERDATA) as *mut settings::SettingsDlg;
                                if ptr.is_null() {
                                    break;
                                }
                            }
                        }
                    }
                    cfg = config::load();
                    let new_hotkey = hotkey_from_cfg(&cfg);
                    if new_hotkey != hotkey {
                        let _ = manager.unregister(hotkey.clone());
                        let _ = manager.register(new_hotkey.clone());
                        hotkey = new_hotkey;
                        unsafe {
                            let state_ptr = GetWindowLongPtrW_(hwnd, GWLP_USERDATA) as *mut State;
                            if !state_ptr.is_null() {
                                let state = &mut *state_ptr;
                                state.hotkey = hotkey.clone();
                                state.cfg = cfg.clone();
                            }
                        }
                    }
                }
                Ok(Msg::Quit) => {
                    unsafe { PostQuitMessage(0); }
                    quit = true;
                    break;
                }
                Err(_) => {}
            }
            break;
        }
        if quit {
            break;
        }
    }
    Ok(())
}
