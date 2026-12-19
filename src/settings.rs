use crate::config;
use crate::config::Config;
use crate::gdi::HBrushGuard;
use std::ffi::c_void;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetStockObject, SetBkMode, WHITE_BRUSH, TRANSPARENT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyNameTextW, SetFocus, VK_CONTROL, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetDlgItemTextW, GetDlgItem,
    HMENU, LoadCursorW, LoadIconW, RegisterClassExW, SendMessageW, SetDlgItemTextW,
    GetWindowLongPtrW as GetWindowLongPtrW_, SetWindowLongPtrW,
    BN_CLICKED, BS_AUTOCHECKBOX, BS_AUTORADIOBUTTON, BS_PUSHBUTTON, CW_USEDEFAULT,
    GWLP_USERDATA, IDC_ARROW, WM_COMMAND, WM_CLOSE, WM_CREATE,
    WM_CTLCOLORSTATIC, WM_DESTROY, WM_KEYDOWN, WM_NCDESTROY, WM_PAINT, WM_SYSKEYDOWN, WNDCLASSEXW, WINDOW_EX_STYLE, WINDOW_STYLE,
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
                hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH(windows::Win32::Graphics::Gdi::GetStockObject(windows::Win32::Graphics::Gdi::WHITE_BRUSH).0),
                lpszClassName: PCWSTR(class.as_ptr()),
                hIcon: LoadIconW(Some(hinst), PCWSTR(1 as *const u16)).unwrap_or_default(),
                hIconSm: LoadIconW(Some(hinst), PCWSTR(1 as *const u16)).unwrap_or_default(),
                ..Default::default()
            };
            let _ = RegisterClassExW(&wc);
            let dlg = Box::new(SettingsDlg { hwnd: HWND::default(), cfg, capturing: false });
            let ptr = Box::into_raw(dlg) as *const c_void;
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
                Some(ptr as *const _),
            )
            .ok()?;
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
        WM_NCDESTROY => {
            let ptr = GetWindowLongPtrW_(hwnd, GWLP_USERDATA) as *mut SettingsDlg;
            if !ptr.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Box::from_raw(ptr));
            }
            LRESULT(0)
        }
        WM_CREATE => {
            let cs = &*(lparam.0 as *const windows::Win32::UI::WindowsAndMessaging::CREATESTRUCTW);
            let ptr = cs.lpCreateParams as *mut SettingsDlg;
            if !ptr.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
            }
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
            mk(1001, 160, 10, 150, 22, "Ctrl+Shift+S", WS_BORDER.0 | 0x0800, "EDIT");
            mk(1006, 320, 10, 100, 22, "Задать", BS_PUSHBUTTON as u32, "BUTTON");
            mk(1002, 12, 44, 180, 22, "Редактор", BS_AUTORADIOBUTTON as u32, "BUTTON");
            mk(1003, 200, 44, 180, 22, "Сразу в буфер", BS_AUTORADIOBUTTON as u32, "BUTTON");
            mk(1004, 12, 78, 220, 22, "Автосохранение raw", BS_AUTOCHECKBOX as u32, "BUTTON");
            mk(1005, 12, 112, 260, 22, "Запускать с Windows", BS_AUTOCHECKBOX as u32, "BUTTON");
            mk(1, 250, 250, 80, 26, "OK", BS_PUSHBUTTON as u32, "BUTTON");
            mk(2, 340, 250, 80, 26, "Отмена", BS_PUSHBUTTON as u32, "BUTTON");
            let ptr = GetWindowLongPtrW_(hwnd, GWLP_USERDATA) as *mut SettingsDlg;
            if !ptr.is_null() {
                let dlg = &mut *ptr;
                let (mods, key) = (dlg.cfg.hotkey.modifiers, dlg.cfg.hotkey.key.as_str());
                let label = hotkey_label(mods, key);
                let _ = SetDlgItemTextW(hwnd, 1001, PCWSTR(w(&label).as_ptr()));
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
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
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
                        1006 => {
                            dlg.capturing = true;
                            let _ = SetDlgItemTextW(hwnd, 1001, PCWSTR(w("Нажмите клавиши...").as_ptr()));
                            let _ = SetFocus(Some(hwnd));
                        }
                        _ => {}
                    }
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let ptr = GetWindowLongPtrW_(hwnd, GWLP_USERDATA) as *mut SettingsDlg;
            if !ptr.is_null() {
                let dlg = &mut *ptr;
                if dlg.capturing {
                    let vk = wparam.0 as u32;
                    if vk == VK_CONTROL.0 as u32
                        || vk == VK_SHIFT.0 as u32
                        || vk == VK_MENU.0 as u32
                        || vk == 0x5B
                        || vk == 0x5C
                    {
                        return LRESULT(0);
                    }
                    let mut mods = 0u32;
                    if (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0 {
                        mods |= 1;
                    }
                    if (GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0 {
                        mods |= 2;
                    }
                    if (GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0 {
                        mods |= 4;
                    }
                    let key_code = vk_to_cfg_key(vk);
                    dlg.cfg.hotkey.modifiers = mods;
                    dlg.cfg.hotkey.key = key_code.clone();
                    dlg.capturing = false;
                    let label = hotkey_label(mods, &key_code);
                    let _ = SetDlgItemTextW(hwnd, 1001, PCWSTR(w(&label).as_ptr()));
                }
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn vk_to_cfg_key(vk: u32) -> String {
    match vk {
        0x41..=0x5A => format!("Key{}", (vk as u8) as char),
        0x30..=0x39 => format!("Digit{}", (vk as u8) as char),
        0x70..=0x7B => format!("F{}", vk - 0x6F),
        0x2C => "PrintScreen".to_string(),
        _ => key_name(vk),
    }
}

fn hotkey_label(mods: u32, key: &str) -> String {
    let mut s = String::new();
    if mods & 1 != 0 { s.push_str("Ctrl+"); }
    if mods & 2 != 0 { s.push_str("Shift+"); }
    if mods & 4 != 0 { s.push_str("Alt+"); }
    s.push_str(key);
    s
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
