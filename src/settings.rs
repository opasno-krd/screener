use crate::config;
use crate::config::Config;
use crate::gdi::HBrushGuard;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetStockObject, SetBkMode, UpdateWindow, WHITE_BRUSH, TRANSPARENT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyNameTextW, VK_CONTROL, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetDlgItemTextW, GetDlgItem,
    HMENU, LoadCursorW, LoadIconW, RegisterClassExW, SendMessageW, SetDlgItemTextW,
    GetWindowLongPtrW as GetWindowLongPtrW_, SetWindowLongPtrW, ShowWindow,
    BN_CLICKED, BS_AUTOCHECKBOX, BS_AUTORADIOBUTTON, BS_PUSHBUTTON, CW_USEDEFAULT,
    GWLP_USERDATA, IDC_ARROW, IDI_APPLICATION, SW_SHOW, WM_COMMAND, WM_CREATE,
    WM_DESTROY, WM_KEYDOWN, WM_NCDESTROY, WM_PAINT, WNDCLASSEXW, WINDOW_EX_STYLE, WINDOW_STYLE,
    WS_BORDER, WS_CHILD, WS_OVERLAPPED, WS_SYSMENU, WS_VISIBLE,
};

const BM_SETCHECK: u32 = 0x00F1;
const BM_GETCHECK_CONST: u32 = 0x00F0;

pub struct SettingsDlg {
    pub hwnd: HWND,
    pub cfg: Config,
    pub capturing: bool,
}

impl SettingsDlg {
    pub fn open(parent: HWND, cfg: Config) -> Option<HWND> {
        unsafe {
            let class = w("ScrSettings");
            let hinst: HINSTANCE = GetModuleHandleW(None).ok()?.into();
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: windows::Win32::UI::WindowsAndMessaging::WNDCLASS_STYLES(0),
                lpfnWndProc: Some(settings_wnd_proc),
                hInstance: hinst,
                hCursor: LoadCursorW(None, IDC_ARROW).ok()?,
                hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH((COLOR_WINDOW.0 + 1) as *mut _),
                lpszClassName: PCWSTR(class.as_ptr()),
                hIcon: LoadIconW(None, IDI_APPLICATION).ok()?,
                ..Default::default()
            };
            let _ = RegisterClassExW(&wc);
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(class.as_ptr()),
                PCWSTR(w("Настройки").as_ptr()),
                WINDOW_STYLE(WS_OVERLAPPED.0 | WS_SYSMENU.0 | WS_VISIBLE.0),
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                460,
                340,
                Some(parent),
                None,
                Some(hinst),
                None,
            )
            .ok()?;
            let dlg = Box::new(SettingsDlg { hwnd, cfg, capturing: false });
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(dlg) as isize);
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = UpdateWindow(hwnd);
            Some(hwnd)
        }
    }

    pub fn apply(&mut self) {
        let mut buf = [0u16; 64];
        unsafe {
            let len = GetDlgItemTextW(self.hwnd, 1001, &mut buf);
            let key = String::from_utf16_lossy(&buf[..len as usize])
                .trim_end_matches('\0')
                .trim()
                .to_string();
            if !key.is_empty() {
                self.cfg.hotkey.key = key;
            }
            if let Ok(item) = GetDlgItem(Some(self.hwnd), 1002) {
                let mode = if SendMessageW(item, BM_GETCHECK_CONST, Some(WPARAM(0)), Some(LPARAM(0))).0 != 0 {
                    "editor"
                } else {
                    "silent"
                };
                self.cfg.mode = mode.into();
            }
            if let Ok(item) = GetDlgItem(Some(self.hwnd), 1004) {
                let autosave = SendMessageW(item, BM_GETCHECK_CONST, Some(WPARAM(0)), Some(LPARAM(0))).0 != 0;
                self.cfg.autosave = autosave;
            }
            if let Ok(item) = GetDlgItem(Some(self.hwnd), 1005) {
                let autorun = SendMessageW(item, BM_GETCHECK_CONST, Some(WPARAM(0)), Some(LPARAM(0))).0 != 0;
                self.cfg.autorun = autorun;
            }
        }
        config::save(&self.cfg);
        config::set_autorun(self.cfg.autorun);
    }
}

unsafe extern "system" fn settings_wnd_proc(
    hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_DESTROY => {
            LRESULT(0)
        }
        WM_ERASEBKGND => {
            LRESULT(0)
        }
        WM_NCDESTROY => {
            let ptr = GetWindowLongPtrW_(hwnd, GWLP_USERDATA) as *mut SettingsDlg;
            if !ptr.is_null() {
                let _ = Box::from_raw(ptr);
            }
            LRESULT(0)
        }
        WM_CREATE => {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let mk = |id: i32, x: i32, y: i32, width: i32, h: i32, text: &str, style: u32, cls: &str| {
                let _ = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    PCWSTR(w(cls).as_ptr()),
                    PCWSTR(w(text).as_ptr()),
                    WINDOW_STYLE(WS_CHILD.0 | WS_VISIBLE.0 | style),
                    x,
                    y,
                    width,
                    h,
                    Some(hwnd),
                    Some(HMENU(id as *mut _)),
                    Some(hinst.into()),
                    None,
                );
            };
            mk(1000, 12, 12, 140, 18, "Горячая клавиша:", 0, "STATIC");
            mk(1001, 160, 10, 150, 22, "Ctrl+Shift+S", WS_BORDER.0, "EDIT");
            mk(1002, 12, 44, 180, 22, "Редактор", BS_AUTORADIOBUTTON as u32, "BUTTON");
            mk(1003, 200, 44, 180, 22, "Сразу в буфер", BS_AUTORADIOBUTTON as u32, "BUTTON");
            mk(1004, 12, 78, 220, 22, "Автосохранение raw", BS_AUTOCHECKBOX as u32, "BUTTON");
            mk(1005, 12, 112, 260, 22, "Запускать с Windows", BS_AUTOCHECKBOX as u32, "BUTTON");
            mk(1, 250, 250, 80, 26, "OK", BS_PUSHBUTTON as u32, "BUTTON");
            mk(2, 340, 250, 80, 26, "Отмена", BS_PUSHBUTTON as u32, "BUTTON");
            let ptr = GetWindowLongPtrW_(hwnd, GWLP_USERDATA) as *mut SettingsDlg;
            if !ptr.is_null() {
                let dlg = &mut *ptr;
                let _ = SetDlgItemTextW(hwnd, 1001, PCWSTR(w(&dlg.cfg.hotkey.key).as_ptr()));
                if let Ok(item) = GetDlgItem(Some(hwnd), if dlg.cfg.mode == "editor" { 1002 } else { 1003 }) {
                    let _ = SendMessageW(item, BM_SETCHECK, Some(WPARAM(1)), Some(LPARAM(0)));
                }
                if let Ok(item) = GetDlgItem(Some(hwnd), 1004) {
                    let _ = SendMessageW(item, BM_SETCHECK, Some(WPARAM(if dlg.cfg.autosave { 1 } else { 0 })), Some(LPARAM(0)));
                }
                if let Ok(item) = GetDlgItem(Some(hwnd), 1005) {
                    let _ = SendMessageW(item, BM_SETCHECK, Some(WPARAM(if dlg.cfg.autorun { 1 } else { 0 })), Some(LPARAM(0)));
                }
            }
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC => {
            let hdc = windows::Win32::Graphics::Gdi::HDC(wparam.0 as _);
            let _ = SetBkMode(hdc, TRANSPARENT);
            LRESULT(GetStockObject(WHITE_BRUSH).0 as isize)
        }
        WM_PAINT => {
            let mut ps = windows::Win32::Graphics::Gdi::PAINTSTRUCT::default();
            let hdc = windows::Win32::Graphics::Gdi::BeginPaint(hwnd, &mut ps);
            if let Some(b) = HBrushGuard::solid(COLORREF(0x00FFFFFF)) {
                let _ = windows::Win32::Graphics::Gdi::FillRect(hdc, &ps.rcPaint, b.0);
            }
            let _ = windows::Win32::Graphics::Gdi::EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as i32;
            let code = (wparam.0 >> 16) as u32;
            if code == BN_CLICKED {
                let ptr = GetWindowLongPtrW_(hwnd, GWLP_USERDATA) as *mut SettingsDlg;
                if !ptr.is_null() {
                    let dlg = &mut *ptr;
                    match id {
                        1 => {
                            dlg.apply();
                            let _ = DestroyWindow(hwnd);
                        }
                        2 => {
                            let _ = DestroyWindow(hwnd);
                        }
                        1002 => {
                            dlg.cfg.mode = "editor".into();
                        }
                        1003 => {
                            dlg.cfg.mode = "silent".into();
                        }
                        1004 => {
                            dlg.cfg.autosave = !dlg.cfg.autosave;
                        }
                        1005 => {
                            dlg.cfg.autorun = !dlg.cfg.autorun;
                        }
                        _ => {}
                    }
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let ptr = GetWindowLongPtrW_(hwnd, GWLP_USERDATA) as *mut SettingsDlg;
            if !ptr.is_null() {
                let dlg = &mut *ptr;
                if dlg.capturing {
                    let vk = wparam.0 as u32;
                    let mods = if GetAsyncKeyState(VK_CONTROL.0 as i32) as u32 & 0x8000 != 0 { 1 } else { 0 }
                        | if GetAsyncKeyState(VK_SHIFT.0 as i32) as u32 & 0x8000 != 0 { 2 } else { 0 }
                        | if GetAsyncKeyState(VK_MENU.0 as i32) as u32 & 0x8000 != 0 { 4 } else { 0 };
                    let name = key_name(vk);
                    dlg.cfg.hotkey.modifiers = mods;
                    dlg.cfg.hotkey.key = name;
                    dlg.capturing = false;
                    let _ = SetDlgItemTextW(hwnd, 1001, PCWSTR(w(&dlg.cfg.hotkey.key).as_ptr()));
                }
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn key_name(vk: u32) -> String {
    unsafe {
        let mut buf = [0u16; 64];
        let len = GetKeyNameTextW((vk as i32) << 16, &mut buf) as usize;
        if len > 0 {
            String::from_utf16_lossy(&buf[..len])
        } else {
            format!("VK{:X}", vk)
        }
    }
}

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
