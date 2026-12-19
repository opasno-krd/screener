use crate::gdi::{HBitmapGuard, HBrushGuard, HPenGuard, MemDc, ScreenDc};
use std::collections::VecDeque;
use windows::Win32::Foundation::{COLORREF, HWND, HINSTANCE, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreatePen, DeleteObject, EndPaint, GetDC, GetDIBits,
    GetStockObject, LineTo, MoveToEx, Rectangle, ReleaseDC, SelectObject, SetDIBitsToDevice,
    BITMAPINFO, DIB_RGB_COLORS, HGDIOBJ, NULL_BRUSH, PEN_STYLE, PS_SOLID, SRCCOPY,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetCursorPos, GetMessageW,
    GetSystemMetrics, GetWindowLongPtrW as GetWindowLongPtrW_, LoadCursorW, LoadIconW,
    PostQuitMessage, RegisterClassExW, SetWindowLongPtrW, ShowWindow, TranslateMessage,
    CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, GWLP_USERDATA, IDC_ARROW, IDI_APPLICATION, MSG,
    SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_SHOW, WM_CLOSE,
    WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCDESTROY, WM_PAINT,
    WNDCLASSEXW, WS_BORDER, WS_CAPTION, WS_CHILD, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_POPUP,
    WS_SYSMENU, WS_VISIBLE, WINDOW_EX_STYLE, WINDOW_STYLE,
};

const BTN_H: i32 = 28;
const BTN_W: i32 = 34;
const TOOLBAR_H: i32 = BTN_H + 10;

pub struct RgbColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl RgbColor {
    pub const RED: RgbColor = RgbColor { r: 232, g: 17, b: 35 };
    pub const GREEN: RgbColor = RgbColor { r: 16, g: 185, b: 129 };
    pub const BLUE: RgbColor = RgbColor { r: 0, g: 120, b: 215 };
    pub const YELLOW: RgbColor = RgbColor { r: 255, g: 210, b: 0 };
    pub const WHITE: RgbColor = RgbColor { r: 255, g: 255, b: 255 };
    pub const BLACK: RgbColor = RgbColor { r: 20, g: 20, b: 20 };

    pub fn to_colorref(&self) -> COLORREF {
        COLORREF((self.b as u32) << 16 | (self.g as u32) << 8 | (self.r as u32))
    }

    pub fn to_bgra_u32(&self) -> u32 {
        0xFF000000u32 | ((self.r as u32) << 16) | ((self.g as u32) << 8) | (self.b as u32)
    }

    pub fn from_colorref(c: COLORREF) -> RgbColor {
        let v = c.0;
        RgbColor { r: (v & 0xFF) as u8, g: ((v >> 8) & 0xFF) as u8, b: ((v >> 16) & 0xFF) as u8 }
    }
}

pub const PALETTE: [RgbColor; 6] = [
    RgbColor::RED,
    RgbColor::GREEN,
    RgbColor::BLUE,
    RgbColor::YELLOW,
    RgbColor::WHITE,
    RgbColor::BLACK,
];

pub const THICKNESSES: [i32; 3] = [2, 4, 6];

#[derive(Clone)]
pub enum Shape {
    Pen { pts: Vec<(i32, i32)>, color: RgbColor, thickness: i32 },
    Line { x1: i32, y1: i32, x2: i32, y2: i32, color: RgbColor, thickness: i32 },
    Arrow { x1: i32, y1: i32, x2: i32, y2: i32, color: RgbColor, thickness: i32 },
    Rect { x: i32, y: i32, w: i32, h: i32, color: RgbColor, thickness: i32 },
    Pixelate { x: i32, y: i32, w: i32, h: i32, cell: i32 },
}

pub enum ToolKind {
    Pen,
    Arrow,
    Rect,
    Pixelate,
    Color(usize),
    Thickness(i32),
    Undo,
    Copy,
    Save,
    Close,
}

pub struct Editor {
    pub hwnd: HWND,
    pub buf: Vec<u8>,
    pub w: i32,
    pub h: i32,
    pub shapes: Vec<Shape>,
    pub undo: VecDeque<Vec<Shape>>,
    pub tool: ToolKind,
    pub drawing: bool,
    pub start: (i32, i32),
    pub cur: (i32, i32),
    pub current_color: RgbColor,
    pub current_thickness: i32,
    pub pixel_cell: i32,
    pub btn_rects: Vec<(i32, i32, i32, i32, ToolKind)>,
    pub current_points: Vec<(i32, i32)>,
    pub img_offset_x: i32,
    pub client_w: i32,
    pub client_h: i32,
}
