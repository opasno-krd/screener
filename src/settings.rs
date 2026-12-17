use crate::config::Config;
use crate::gdi::HBrushGuard;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HINSTANCE, HWND, HMENU, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyNameTextW, VK_CONTROL, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetDlgItemTextW,
    GetDlgItem, GetMessageW, LoadCursorW, LoadIconW, RegisterClassExW, SendMessageW,
    SetDlgItemTextW, SetWindowLongPtrW, ShowWindow, TranslateMessage,
    BM_GETCHECK, BN_CLICKED, BS_AUTOCHECKBOX, BS_AUTORADIOBUTTON, BS_PUSHBUTTON, CW_USEDEFAULT,
    GWLP_USERDATA, IDC_ARROW, IDI_APPLICATION, MB_OK, SW_SHOW, WM_COMMAND, WM_CREATE,
    WM_DESTROY, WM_KEYDOWN, WM_NCDESTROY, WM_PAINT, WNDCLASSEXW, WINDOW_EX_STYLE, WINDOW_STYLE,
    WS_BORDER, WS_CHILD, WS_OVERLAPPED, WS_SYSMENU, WS_VISIBLE,
};

pub struct SettingsDlg {
    pub hwnd: HWND,
    pub cfg: Config,
    pub capturing: bool,
}

impl SettingsDlg {
    pub fn open(parent: HWND, cfg: Config) -> Option<HWND> {
        unsafe {
            let class = w("ScrSettings");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: windows::Win32::UI::WindowsAndMessaging::WNDCLASS_STYLES(0),
                lpfnWndProc: Some(settings_wnd_proc),
                hInstance: GetModuleHandleW(None).ok()?.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).ok()?,
                hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH(5 as *mut _),
                lpszClassName: PCWSTR(class.as_ptr()),
                hIcon: LoadIconW(None, IDI_APPLICATION).ok()?,
                ..Default::default()
            };
            let _ = RegisterClassExW(&wc);
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(class.as_ptr()),
                PCWSTR(w("РќР°СЃС‚СЂРѕР№РєРё").as_ptr()),
                WINDOW_STYLE(WS_OVERLAPPED.0 | WS_SYSMENU.0 | WS_VISIBLE.0),
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                460,
                340,
                Some(parent),
                None,
                wc.hInstance,
                None,
            )
            .ok()?;
            let dlg = Box::new(SettingsDlg { hwnd, cfg, capturing: false });
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(dlg) as isize);
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = windows::Win32::Graphics::Gdi::UpdateWindow(hwnd);
            Some(hwnd)
        }
    }

    pub fn apply(&mut self) {
        let mut buf = [0u16; 64];
        unsafe {
            let _ = GetDlgItemTextW(self.hwnd, 1001, &mut buf);
            let key = String::from_utf16_lossy(&buf).trim().to_string();
            if !key.is_empty() {
                self.cfg.hotkey.key = key;
            }
            let mode = if SendMessageW(GetDlgItem(self.hwnd, 1002), BM_GETCHECK, Some(WPARAM(0)), Some(LPARAM(0))).0 != 0 {
                "editor"
            } else {
                "silent"
            };
            self.cfg.mode = mode.into();
            let autosave = SendMessageW(GetDlgItem(self.hwnd, 1004), BM_GETCHECK, Some(WPARAM(0)), Some(LPARAM(0))).0 != 0;
            self.cfg.autosave = autosave;
            let autorun = SendMessageW(GetDlgItem(self.hwnd, 1005), BM_GETCHECK, Some(WPARAM(0)), Some(LPARAM(0))).0 != 0;
            self.cfg.autorun = autorun;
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
            let ptr = windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SettingsDlg;
            if !ptr.is_null() {
                let _ = Box::from_raw(ptr);
            }
            LRESULT(0)
        }
        WM_CREATE => {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let _ = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(w("STATIC").as_ptr()),
                PCWSTR(w("Р“РѕСЂСЏС‡Р°СЏ РєР»Р°РІРёС€Р°:").as_ptr()),
                WINDOW_STYLE(WS_CHILD.0 | WS_VISIBLE.0),
                12,
                12,
                140,
                18,
                hwnd,
                Some(windows::Win32::UI::WindowsAndMessaging::HMENU(1000)),
                hinst,
                None,
            );
            let _ = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(w("EDIT").as_ptr()),
                PCWSTR(w("Ctrl+Shift+S").as_ptr()),
                WINDOW_STYLE(WS_CHILD.0 | WS_VISIBLE.0 | WS_BORDER.0),
                160,
                10,
                150,
                22,
                hwnd,
                Some(windows::Win32::UI::WindowsAndMessaging::HMENU(1001)),
                hinst,
                None,
            );
            let _ = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(w("BUTTON").as_ptr()),
                PCWSTR(w("Р РµРґР°РєС‚РѕСЂ").as_ptr()),
                WINDOW_STYLE(WS_CHILD.0 | WS_VISIBLE.0 | BS_AUTORADIOBUTTON.0),
                12,
                44,
                180,
                22,
                hwnd,
                Some(windows::Win32::UI::WindowsAndMessaging::HMENU(1002)),
                hinst,
                None,
            );
            let _ = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(w("BUTTON").as_ptr()),
                PCWSTR(w("РЎСЂР°Р·Сѓ РІ Р±СѓС„РµСЂ").as_ptr()),
                WINDOW_STYLE(WS_CHILD.0 | WS_VISIBLE.0 | BS_AUTORADIOBUTTON.0),
                200,
                44,
                180,
                22,
                hwnd,
                Some(windows::Win32::UI::WindowsAndMessaging::HMENU(1003)),
                hinst,
                None,
            );
            let _ = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(w("BUTTON").as_ptr()),
                PCWSTR(w("РђРІС‚РѕСЃРѕС…СЂР°РЅРµРЅРёРµ raw").as_ptr()),
                WINDOW_STYLE(WS_CHILD.0 | WS_VISIBLE.0 | BS_AUTOCHECKBOX.0),
                12,
                78,
                220,
                22,
                hwnd,
                Some(windows::Win32::UI::WindowsAndMessaging::HMENU(1004)),
                hinst,
                None,
            );
            let _ = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(w("BUTTON").as_ptr()),
                PCWSTR(w("Р—Р°РїСѓСЃРєР°С‚СЊ СЃ Windows").as_ptr()),
                WINDOW_STYLE(WS_CHILD.0 | WS_VISIBLE.0 | BS_AUTOCHECKBOX.0),
                12,
                112,
                260,
                22,
                hwnd,
                Some(windows::Win32::UI::WindowsAndMessaging::HMENU(1005)),
                hinst,
                None,
            );
            let _ = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(w("BUTTON").as_ptr()),
                PCWSTR(w("OK").as_ptr()),
                WINDOW_STYLE(WS_CHILD.0 | WS_VISIBLE.0 | BS_PUSHBUTTON.0),
                250,
                250,
                80,
                26,
                hwnd,
                Some(windows::Win32::UI::WindowsAndMessaging::HMENU(1)),
                hinst,
                None,
            );
            let _ = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(w("BUTTON").as_ptr()),
                PCWSTR(w("РћС‚РјРµРЅР°").as_ptr()),
                WINDOW_STYLE(WS_CHILD.0 | WS_VISIBLE.0 | BS_PUSHBUTTON.0),
                340,
                250,
                80,
                26,
                hwnd,
                Some(windows::Win32::UI::WindowsAndMessaging::HMENU(2)),
                hinst,
                None,
            );
            let ptr = windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SettingsDlg;
            if !ptr.is_null() {
                let dlg = &mut *ptr;
                let _ = SetDlgItemTextW(hwnd, 1001, &w(&dlg.cfg.hotkey.key));
                let _ = SendMessageW(
                    GetDlgItem(hwnd, if dlg.cfg.mode == "editor" { 1002 } else { 1003 }),
                    BM_SETCHECK,
                    Some(WPARAM(1)),
                    Some(LPARAM(0)),
                );
                let _ = SendMessageW(
                    GetDlgItem(hwnd, 1004),
                    BM_SETCHECK,
                    Some(WPARAM(if dlg.cfg.autosave { 1 } else { 0 })),
                    Some(LPARAM(0)),
                );
                let _ = SendMessageW(
                    GetDlgItem(hwnd, 1005),
                    BM_SETCHECK,
                    Some(WPARAM(if dlg.cfg.autorun { 1 } else { 0 })),
                    Some(LPARAM(0)),
                );
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = windows::Win32::Graphics::Gdi::PAINTSTRUCT::default();
            let hdc = windows::Win32::Graphics::Gdi::BeginPaint(hwnd, &mut ps);
            let brush = HBrushGuard::solid(0x00FFFFFF);
            if let Some(b) = brush {
                let _ = windows::Win32::Graphics::Gdi::FillRect(hdc, &ps.rcPaint, b.0);
            }
            let _ = windows::Win32::Graphics::Gdi::EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as i32;
            let code = (wparam.0 >> 16) as u32;
            if code == BN_CLICKED.0 {
                let ptr = windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SettingsDlg;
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
            let ptr = windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SettingsDlg;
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
                    let _ = SetDlgItemTextW(hwnd, 1001, &w(&dlg.cfg.hotkey.key));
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


