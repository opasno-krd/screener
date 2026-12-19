use crate::capture::bgra_to_rgba;
use crate::clipboard::copy_dib;
use crate::gdi::{HBitmapGuard, HBrushGuard, HPenGuard, MemDc};
use std::collections::VecDeque;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateSolidBrush, DeleteObject, EndPaint,
    GetDC, GetDIBits, GetStockObject, InvalidateRect, LineTo, MoveToEx, Rectangle, ReleaseDC,
    SelectObject, SetDIBitsToDevice, UpdateWindow, BITMAPINFO, DIB_RGB_COLORS, NULL_BRUSH,
    PAINTSTRUCT, PS_SOLID, SRCCOPY,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetSystemMetrics,
    GetWindowLongPtrW as GetWindowLongPtrW_, LoadCursorW, LoadIconW, RegisterClassExW,
    SetWindowLongPtrW, ShowWindow, CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA, IDC_ARROW,
    IDI_APPLICATION, SM_CXSCREEN, SM_CYSCREEN, SW_SHOW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLOSE,
    WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCDESTROY, WM_PAINT,
    WNDCLASSEXW, WS_BORDER, WS_CAPTION, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU,
};

const BTN_W: i32 = 34;
const BTN_H: i32 = 28;
const TOOLBAR_H: i32 = BTN_H + 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RgbColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl RgbColor {
    pub const RED: Self = Self { r: 232, g: 17, b: 35 };
    pub const GREEN: Self = Self { r: 16, g: 185, b: 129 };
    pub const BLUE: Self = Self { r: 0, g: 120, b: 215 };
    pub const YELLOW: Self = Self { r: 255, g: 210, b: 0 };
    pub const WHITE: Self = Self { r: 255, g: 255, b: 255 };
    pub const BLACK: Self = Self { r: 20, g: 20, b: 20 };

    pub fn to_colorref(self) -> COLORREF {
        COLORREF(((self.b as u32) << 16) | ((self.g as u32) << 8) | (self.r as u32))
    }

    pub fn to_bgra_u32(self) -> u32 {
        0xFF000000 | ((self.r as u32) << 16) | ((self.g as u32) << 8) | (self.b as u32)
    }
}

const PALETTE: [RgbColor; 6] = [
    RgbColor::RED,
    RgbColor::GREEN,
    RgbColor::BLUE,
    RgbColor::YELLOW,
    RgbColor::WHITE,
    RgbColor::BLACK,
];

const THICKNESSES: [i32; 3] = [1, 2, 4];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolKind {
    Pen,
    Arrow,
    Rect,
    Pixelate,
    Undo,
    Copy,
    Save,
    Close,
    Color(usize),
    Thickness(i32),
}

#[derive(Clone)]
pub enum Shape {
    Pen { pts: Vec<(i32, i32)>, color: RgbColor, thickness: i32 },
    Line { x1: i32, y1: i32, x2: i32, y2: i32, color: RgbColor, thickness: i32 },
    Arrow { x1: i32, y1: i32, x2: i32, y2: i32, color: RgbColor, thickness: i32 },
    Rect { x: i32, y: i32, w: i32, h: i32, color: RgbColor, thickness: i32 },
    Pixelate { x: i32, y: i32, w: i32, h: i32, cell: i32 },
}

pub struct Editor {
    pub hwnd: HWND,
    pub buf: Vec<u8>,
    pub w: i32,
    pub h: i32,
    pub client_w: i32,
    pub client_h: i32,
    pub img_offset_x: i32,
    pub shapes: Vec<Shape>,
    pub undo: VecDeque<Vec<Shape>>,
    pub tool: ToolKind,
    pub drawing: bool,
    pub start_x: i32,
    pub start_y: i32,
    pub cur_x: i32,
    pub cur_y: i32,
    pub current_points: Vec<(i32, i32)>,
    pub current_color: RgbColor,
    pub current_thickness: i32,
    pub pixel_cell: i32,
    pub btn_rects: Vec<(i32, i32, i32, i32, ToolKind)>,
}
