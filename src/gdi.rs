use std::ops::Deref;
use windows::Win32::Foundation::{COLORREF, HANDLE};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreatePen, CreateSolidBrush, DeleteDC, DeleteObject, GetDC, ReleaseDC,
    HDC, HBITMAP, HPEN, HBRUSH, HGDIOBJ, PEN_STYLE, PS_SOLID,
};
use windows::Win32::UI::WindowsAndMessaging::DestroyWindow;

pub struct ScreenDc(pub HDC);

impl ScreenDc {
    pub fn new() -> Option<Self> {
        unsafe {
            let hdc = GetDC(None);
            if hdc.is_invalid() { None } else { Some(ScreenDc(hdc)) }
        }
    }
}

impl Drop for ScreenDc {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_invalid() {
                let _ = ReleaseDC(None, self.0);
            }
        }
    }
}

impl Deref for ScreenDc {
    type Target = HDC;
    fn deref(&self) -> &Self::Target { &self.0 }
}

pub struct MemDc(pub HDC);

impl MemDc {
    pub fn new() -> Option<Self> {
        unsafe {
            let hdc = CreateCompatibleDC(None);
            if hdc.is_invalid() { None } else { Some(MemDc(hdc)) }
        }
    }
}

impl Drop for MemDc {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_invalid() {
                let _ = DeleteDC(self.0);
            }
        }
    }
}

impl Deref for MemDc {
    type Target = HDC;
    fn deref(&self) -> &Self::Target { &self.0 }
}

pub struct HBitmapGuard(pub HBITMAP);

impl Drop for HBitmapGuard {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_invalid() {
                let _ = DeleteObject(HGDIOBJ(self.0.0));
            }
        }
    }
}

impl Deref for HBitmapGuard {
    type Target = HBITMAP;
    fn deref(&self) -> &Self::Target { &self.0 }
}

pub struct HPenGuard(pub HPEN);

impl HPenGuard {
    pub fn new(style: PEN_STYLE, width: i32, color: COLORREF) -> Option<Self> {
        unsafe {
            let pen = CreatePen(style, width, color);
            if pen.is_invalid() { None } else { Some(HPenGuard(pen)) }
        }
    }
}

impl Drop for HPenGuard {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_invalid() {
                let _ = DeleteObject(HGDIOBJ(self.0.0));
            }
        }
    }
}

impl Deref for HPenGuard {
    type Target = HPEN;
    fn deref(&self) -> &Self::Target { &self.0 }
}

pub struct HBrushGuard(pub HBRUSH);

impl HBrushGuard {
    pub fn solid(color: COLORREF) -> Option<Self> {
        unsafe {
            let brush = CreateSolidBrush(color);
            if brush.is_invalid() { None } else { Some(HBrushGuard(brush)) }
        }
    }
}

impl Drop for HBrushGuard {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_invalid() {
                let _ = DeleteObject(HGDIOBJ(self.0.0));
            }
        }
    }
}

impl Deref for HBrushGuard {
    type Target = HBRUSH;
    fn deref(&self) -> &Self::Target { &self.0 }
}

