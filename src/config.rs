#[derive(Clone)]
pub struct Config {
    pub hotkey: HotkeyCfg,
    pub mode: String,
    pub autosave: bool,
    pub autorun: bool,
}

#[derive(Clone)]
pub struct HotkeyCfg {
    pub modifiers: u32,
    pub key: String,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            hotkey: HotkeyCfg { modifiers: 3, key: "KeyS".into() },
            mode: "editor".into(),
            autosave: true,
            autorun: false,
        }
    }
}

const REG_PATH: &str = "Software\\Screener";

pub fn load() -> Config {
    unsafe {
        use windows::Win32::System::Registry::{
            HKEY_CURRENT_USER, KEY_READ, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
            RegCreateKeyExW, RegQueryValueExW,
        };
        let mut cfg = Config::default();
        let mut hkey = windows::Win32::System::Registry::HKEY::default();
        let path = w(REG_PATH);
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            windows::core::PCWSTR(path.as_ptr()),
            Some(0),
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_READ,
            None,
            &mut hkey,
            None,
        )
        .is_ok()
        {
            let mut buf = [0u16; 128];
            let mut len = (buf.len() * 2) as u32;
            let mut typ = windows::Win32::System::Registry::REG_VALUE_TYPE::default();
            if RegQueryValueExW(hkey, windows::core::PCWSTR(w("hotkey_mod").as_ptr()), None, Some(&mut typ), Some(buf.as_mut_ptr() as *mut u8), Some(&mut len)).is_ok() && typ.0 == 4 {
                cfg.hotkey.modifiers = (buf[0] as u32).max(1);
            }
            len = (buf.len() * 2) as u32;
            typ = windows::Win32::System::Registry::REG_VALUE_TYPE::default();
            if RegQueryValueExW(hkey, windows::core::PCWSTR(w("hotkey_key").as_ptr()), None, Some(&mut typ), Some(buf.as_mut_ptr() as *mut u8), Some(&mut len)).is_ok() && typ.0 == 1 {
                let n = (len as usize / 2).min(buf.len() - 1);
                let s = String::from_utf16_lossy(&buf[..n]).trim_end_matches('\0').to_string();
                if !s.is_empty() {
                    cfg.hotkey.key = s;
                }
            }
            len = (buf.len() * 2) as u32;
            typ = windows::Win32::System::Registry::REG_VALUE_TYPE::default();
            if RegQueryValueExW(hkey, windows::core::PCWSTR(w("mode").as_ptr()), None, Some(&mut typ), Some(buf.as_mut_ptr() as *mut u8), Some(&mut len)).is_ok() && typ.0 == 1 {
                let n = (len as usize / 2).min(buf.len() - 1);
                let s = String::from_utf16_lossy(&buf[..n]).trim_end_matches('\0').to_string();
                if s == "silent" || s == "editor" {
                    cfg.mode = s;
                }
            }
            len = (buf.len() * 2) as u32;
            typ = windows::Win32::System::Registry::REG_VALUE_TYPE::default();
            if RegQueryValueExW(hkey, windows::core::PCWSTR(w("autosave").as_ptr()), None, Some(&mut typ), Some(buf.as_mut_ptr() as *mut u8), Some(&mut len)).is_ok() && typ.0 == 4 {
                cfg.autosave = buf[0] as u32 != 0;
            }
            len = (buf.len() * 2) as u32;
            typ = windows::Win32::System::Registry::REG_VALUE_TYPE::default();
            if RegQueryValueExW(hkey, windows::core::PCWSTR(w("autorun").as_ptr()), None, Some(&mut typ), Some(buf.as_mut_ptr() as *mut u8), Some(&mut len)).is_ok() && typ.0 == 4 {
                cfg.autorun = buf[0] as u32 != 0;
            }
            let _ = RegCloseKey(hkey);
        }
        cfg
    }
}

pub fn save(cfg: &Config) {
    unsafe {
        use windows::Win32::System::Registry::{
            HKEY_CURRENT_USER, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
            RegCreateKeyExW, RegSetValueExW,
        };
        let mut hkey = windows::Win32::System::Registry::HKEY::default();
        let path = w(REG_PATH);
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            windows::core::PCWSTR(path.as_ptr()),
            Some(0),
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
        .is_ok()
        {
            let mk = w(&cfg.hotkey.key);
            let mode = w(&cfg.mode);
            let mut dword: u32 = cfg.hotkey.modifiers.max(1);
            let _ = RegSetValueExW(hkey, windows::core::PCWSTR(w("hotkey_mod").as_ptr()), Some(0), REG_DWORD, Some(std::slice::from_raw_parts(&dword as *const u32 as *const u8, 4)));
            let _ = RegSetValueExW(hkey, windows::core::PCWSTR(w("hotkey_key").as_ptr()), Some(0), REG_SZ, Some(std::slice::from_raw_parts(mk.as_ptr() as *const u8, (mk.len() * 2))));
            let _ = RegSetValueExW(hkey, windows::core::PCWSTR(w("mode").as_ptr()), Some(0), REG_SZ, Some(std::slice::from_raw_parts(mode.as_ptr() as *const u8, (mode.len() * 2))));
            dword = if cfg.autosave { 1 } else { 0 };
            let _ = RegSetValueExW(hkey, windows::core::PCWSTR(w("autosave").as_ptr()), Some(0), REG_DWORD, Some(std::slice::from_raw_parts(&dword as *const u32 as *const u8, 4)));
            dword = if cfg.autorun { 1 } else { 0 };
            let _ = RegSetValueExW(hkey, windows::core::PCWSTR(w("autorun").as_ptr()), Some(0), REG_DWORD, Some(std::slice::from_raw_parts(&dword as *const u32 as *const u8, 4)));
            let _ = RegCloseKey(hkey);
        }
    }
    set_autorun(cfg.autorun);
}

pub fn set_autorun(enable: bool) {
    unsafe {
        use windows::Win32::System::Registry::{
            HKEY_CURRENT_USER, KEY_WRITE, REG_OPTION_NON_VOLATILE, RegCloseKey, RegCreateKeyExW,
            RegDeleteValueW, RegSetValueExW,
        };
        let mut hkey = windows::Win32::System::Registry::HKEY::default();
        let path = w(r"Software\Microsoft\Windows\CurrentVersion\Run");
        let app = w("Screener");
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            windows::core::PCWSTR(path.as_ptr()),
            Some(0),
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
        .is_ok()
        {
            if enable {
                let exe = std::env::current_exe().unwrap_or_default();
                let exe_str = exe.to_string_lossy();
                let val = w(&exe_str);
                let bytes = std::slice::from_raw_parts(val.as_ptr() as *const u8, val.len() * 2);
                let _ = RegSetValueExW(hkey, windows::core::PCWSTR(app.as_ptr()), Some(0), windows::Win32::System::Registry::REG_SZ, Some(bytes));
            } else {
                let _ = RegDeleteValueW(hkey, windows::core::PCWSTR(app.as_ptr()));
            }
            let _ = RegCloseKey(hkey);
        }
    }
}

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
