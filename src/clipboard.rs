use std::io::Write;
use windows::Win32::Foundation::{HANDLE, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GHND};
use windows::Win32::System::Ole::CF_DIB;
use windows::Win32::Graphics::Gdi::BITMAPINFOHEADER;

pub fn copy_dib(hwnd: HWND, buf: &[u8], w: u32, h: u32) -> bool {
    unsafe {
        if OpenClipboard(Some(hwnd)).is_ok() {
            let _ = EmptyClipboard();
            let header_size = std::mem::size_of::<BITMAPINFOHEADER>();
            let pixels = (w * h * 4) as usize;
            let total = header_size + pixels;
            let Ok(hglobal) = GlobalAlloc(GHND, total) else {
                let _ = CloseClipboard();
                return false;
            };
            let ptr = GlobalLock(hglobal) as *mut u8;
            if !ptr.is_null() {
                let bmih = BITMAPINFOHEADER {
                    biSize: header_size as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: 0,
                    biSizeImage: pixels as u32,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                };
                std::ptr::copy_nonoverlapping(
                    &bmih as *const _ as *const u8,
                    ptr,
                    header_size,
                );
                std::ptr::copy_nonoverlapping(buf.as_ptr(), ptr.add(header_size), pixels);
                let _ = GlobalUnlock(hglobal);
                let _ = SetClipboardData(CF_DIB.0 as u32, Some(HANDLE(hglobal.0)));
                let _ = CloseClipboard();
                return true;
            }
            let _ = CloseClipboard();
        }
    }
    false
}

pub fn write_png(path: &std::path::Path, buf: &[u8], w: u32, h: u32) -> std::io::Result<()> {
    use image::{ImageBuffer, RgbaImage};
    use image::ImageEncoder;
    let rgb = crate::capture::bgra_to_rgba(buf);
    let img: RgbaImage = ImageBuffer::from_raw(w, h, rgb).unwrap_or_else(|| ImageBuffer::new(w, h));
    let mut f = std::fs::File::create(path)?;
    let enc = image::codecs::png::PngEncoder::new(&mut f);
    let _ = enc.write_image(&img.as_raw(), w, h, image::ExtendedColorType::Rgba8);
    f.flush()
}
