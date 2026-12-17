use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Serialize, Deserialize)]
pub struct Config {
    pub hotkey: HotkeyCfg,
    pub mode: String,
    pub autosave: bool,
    pub save_dir: String,
    pub autorun: bool,
}

#[derive(Clone, Serialize, Deserialize)]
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
            save_dir: "".into(),
            autorun: false,
        }
    }
}

pub fn config_path() -> PathBuf {
    let mut p = std::env::current_exe().unwrap_or_default();
    p.pop();
    p.push("config.toml");
    p
}

pub fn load() -> Config {
    let path = config_path();
    if let Ok(s) = fs::read_to_string(&path) {
        if let Ok(cfg) = toml::from_str(&s) {
            return cfg;
        }
    }
    Config::default()
}

pub fn save(cfg: &Config) {
    if let Ok(s) = toml::to_string_pretty(cfg) {
        let _ = fs::write(config_path(), s);
    }
}

pub fn set_autorun(enable: bool) {
    use windows::Win32::System::Registry::{
        RegCreateKeyExW, RegSetValueExW, HKEY_CURRENT_USER, KEY_WRITE, REG_OPEN_CREATE_OPTIONS,
        REG_OPTION_NON_VOLATILE, REG_VALUE_TYPE,
    };
    use windows::core::PCWSTR;
    unsafe {
        let mut hkey = windows::Win32::System::Registry::HKEY::default();
        let path = w(r"Software\Microsoft\Windows\CurrentVersion\Run");
        let app = w("ScrShot");
        let exe = std::env::current_exe().unwrap_or_default();
        let exe_str = exe.to_string_lossy();
        let val = w(&exe_str);
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(path.as_ptr()),
            0,
            None,
            Some(REG_OPTION_NON_VOLATILE.0),
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
        .is_ok()
        {
            if enable {
                let bytes =
                    std::slice::from_raw_parts(val.as_ptr() as *const u8, val.len() * 2);
                let _ = RegSetValueExW(
                    hkey,
                    PCWSTR(app.as_ptr()),
                    Some(0),
                    REG_VALUE_TYPE(1),
                    Some(bytes),
                );
            } else {
                let _ = windows::Win32::System::Registry::RegDeleteValueW(hkey, PCWSTR(app.as_ptr()));
            }
            let _ = windows::Win32::System::Registry::RegCloseKey(hkey);
        }
    }
}

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

