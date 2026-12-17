use crate::gdi::{HBitmapGuard, MemDc, ScreenDc};
use chrono::Local;
use image::{ImageBuffer, RgbaImage};
use image::ImageEncoder;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, GetDIBits, GetDC, ReleaseDC, SelectObject, BITMAPINFO,
    DIB_RGB_COLORS, SRCCOPY,
};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SYSTEM_METRICS_INDEX};

#[derive(Clone, Copy)]
pub struct Selection {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

pub fn normalize(x1: i32, y1: i32, x2: i32, y2: i32) -> Option<Selection> {
    let x = x1.min(x2);
    let y = y1.min(y2);
    let w = (x2 - x1).abs();
    let h = (y2 - y1).abs();
    if w < 5 || h < 5 {
        return None;
    }
    Some(Selection { x, y, w, h })
}

pub fn virtual_screen_rect() -> (i32, i32, i32, i32) {
    unsafe {
        let left = GetSystemMetrics(SYSTEM_METRICS_INDEX(76));
        let top = GetSystemMetrics(SYSTEM_METRICS_INDEX(77));
        let cx = GetSystemMetrics(SYSTEM_METRICS_INDEX(78));
        let cy = GetSystemMetrics(SYSTEM_METRICS_INDEX(79));
        (left, top, cx, cy)
    }
}

pub fn capture_region(sel: Selection) -> Option<Vec<u8>> {
    let screen = ScreenDc::new()?;
    let mem = MemDc::new()?;
    unsafe {
        let hbmp = CreateCompatibleBitmap(*screen, sel.w, sel.h);
        if hbmp.is_invalid() {
            return None;
        }
        let _bmp = HBitmapGuard(hbmp);
        let old = SelectObject(*mem, hbmp.into());
        let ok = BitBlt(*mem, 0, 0, sel.w, sel.h, Some(*screen), sel.x, sel.y, SRCCOPY);
        let mut buf: Vec<u8> = Vec::new();
        if ok.is_ok() {
            let mut bmi = BITMAPINFO::default();
            bmi.bmiHeader.biSize = std::mem::size_of::<windows::Win32::Graphics::Gdi::BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = sel.w;
            bmi.bmiHeader.biHeight = -sel.h;
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = 0;
            buf.resize((sel.w * sel.h * 4) as usize, 0);
            let got = GetDIBits(
                *screen,
                hbmp,
                0,
                sel.h as u32,
                Some(buf.as_mut_ptr() as *mut _),
                &mut bmi,
                DIB_RGB_COLORS,
            );
            if got == 0 {
                buf.clear();
            }
        }
        let _ = SelectObject(*mem, old);
        if buf.is_empty() { None } else { Some(buf) }
    }
}

pub fn bgra_to_rgba(buf: &[u8]) -> Vec<u8> {
    let mut out = buf.to_vec();
    for chunk in out.chunks_exact_mut(4) {
        chunk.swap(0, 2);
    }
    out
}

pub fn captures_dir() -> PathBuf {
    let mut p = std::env::current_exe().unwrap_or_default();
    p.pop();
    p.push("captures");
    p
}

pub fn save_raw_png(buf: &[u8], w: u32, h: u32) -> Option<PathBuf> {
    let dir = captures_dir();
    let _ = fs::create_dir_all(&dir);
    let name = Local::now().format("%Y-%m-%d_%H-%M-%S").to_string();
    let path = dir.join(format!("raw_{}.png", name));
    let rgb = bgra_to_rgba(buf);
    let img: RgbaImage = ImageBuffer::from_raw(w, h, rgb).unwrap_or_else(|| ImageBuffer::new(w, h));
    let mut f = std::fs::File::create(&path).ok()?;
    let enc = image::codecs::png::PngEncoder::new(&mut f);
    let _ = enc.write_image(&img.as_raw(), w, h, image::ExtendedColorType::Rgba8);
    let _ = f.flush();
    Some(path)
}
