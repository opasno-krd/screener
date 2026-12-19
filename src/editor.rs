use crate::capture::{bgra_to_rgba, save_raw_png};
use crate::clipboard::copy_dib;
use crate::gdi::{HBitmapGuard, HBrushGuard, HPenGuard, MemDc};
use std::collections::VecDeque;
use std::ffi::c_void;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateDIBSection, CreateSolidBrush, DeleteObject,
    EndPaint, GdiFlush, GetStockObject, InvalidateRect, LineTo, MoveToEx,
    Polygon, Rectangle, SelectObject, SetDIBitsToDevice, UpdateWindow, BITMAPINFO,
    DIB_RGB_COLORS, NULL_BRUSH, PAINTSTRUCT, PS_SOLID, SRCCOPY,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, CreateWindowExW, DefWindowProcW, DestroyWindow, GetSystemMetrics,
    GetWindowLongPtrW as GetWindowLongPtrW_, LoadCursorW, LoadIconW, RegisterClassExW,
    SetWindowLongPtrW, ShowWindow, CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA, IDC_ARROW,
    IDI_APPLICATION, SM_CXSCREEN, SM_CYSCREEN, SW_SHOW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLOSE,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCDESTROY, WM_PAINT,
    WNDCLASSEXW, WS_BORDER, WS_CAPTION, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU,
};

const BTN_W: i32 = 30;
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

impl Editor {
    pub fn new(buf: Vec<u8>, width: i32, height: i32, x: i32, y: i32) -> Option<HWND> {
        unsafe {
            let hinst: HINSTANCE = GetModuleHandleW(None).ok()?.into();
            let sw = GetSystemMetrics(SM_CXSCREEN);
            let sh = GetSystemMetrics(SM_CYSCREEN);

            let min_toolbar_w = 8 * (BTN_W + 4) + 6 * 22 + 3 * 22 + 28;
            let client_w = width.max(min_toolbar_w);
            let client_h = height + TOOLBAR_H;
            let img_offset_x = (client_w - width) / 2;

            let class_name: Vec<u16> = "ScreenerEditorWnd\0".encode_utf16().collect();
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(editor_wndproc),
                hInstance: hinst,
                hCursor: LoadCursorW(None, IDC_ARROW).ok()?,
                hIcon: LoadIconW(Some(hinst), PCWSTR(1 as *const u16)).unwrap_or_default(),
                hIconSm: LoadIconW(Some(hinst), PCWSTR(1 as *const u16)).unwrap_or_default(),
                lpszClassName: PCWSTR(class_name.as_ptr()),
                ..Default::default()
            };

            let _ = RegisterClassExW(&wc);

            let style = WINDOW_STYLE(
                WS_OVERLAPPED.0 | WS_CAPTION.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_BORDER.0,
            );
            let mut wr = windows::Win32::Foundation::RECT {
                left: 0,
                top: 0,
                right: client_w,
                bottom: client_h,
            };
            let _ = AdjustWindowRectEx(&mut wr, style, false, WINDOW_EX_STYLE(0));
            let win_w = wr.right - wr.left;
            let win_h = wr.bottom - wr.top;
            let win_x = x.clamp(0, (sw - win_w).max(0));
            let win_y = y.clamp(0, (sh - win_h).max(0));

            let title: Vec<u16> = "Screener Editor\0".encode_utf16().collect();
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(class_name.as_ptr()),
                PCWSTR(title.as_ptr()),
                style,
                win_x,
                win_y,
                win_w,
                win_h,
                None,
                None,
                Some(hinst),
                None,
            )
            .ok()?;

            let mut editor = Box::new(Editor {
                hwnd,
                buf,
                w: width,
                h: height,
                client_w,
                client_h,
                img_offset_x,
                shapes: Vec::new(),
                undo: VecDeque::with_capacity(64),
                tool: ToolKind::Pen,
                drawing: false,
                start_x: 0,
                start_y: 0,
                cur_x: 0,
                cur_y: 0,
                current_points: Vec::new(),
                current_color: RgbColor::RED,
                current_thickness: 3,
                pixel_cell: 10,
                btn_rects: Vec::new(),
            });
            editor.layout_buttons();

            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(editor) as isize);
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = UpdateWindow(hwnd);
            Some(hwnd)
        }
    }

    fn layout_buttons(&mut self) {
        self.btn_rects.clear();
        let mut x = 8;
        let y = self.h + 5;
        let h = TOOLBAR_H - 10;

        let tools = [
            ToolKind::Pen,
            ToolKind::Arrow,
            ToolKind::Rect,
            ToolKind::Pixelate,
        ];
        for t in tools {
            self.btn_rects.push((x, y, BTN_W, h, t));
            x += BTN_W + 4;
        }
        x += 6;

        for i in 0..PALETTE.len() {
            self.btn_rects.push((x, y, 20, h, ToolKind::Color(i)));
            x += 22;
        }
        x += 6;

        for &t in &THICKNESSES {
            self.btn_rects.push((x, y, 20, h, ToolKind::Thickness(t)));
            x += 22;
        }
        x += 6;

        let actions = [
            ToolKind::Undo,
            ToolKind::Copy,
            ToolKind::Save,
            ToolKind::Close,
        ];
        for a in actions {
            self.btn_rects.push((x, y, BTN_W, h, a));
            x += BTN_W + 4;
        }
    }

    fn push_undo(&mut self) {
        if self.undo.len() == 64 {
            self.undo.pop_front();
        }
        self.undo.push_back(self.shapes.clone());
    }

    fn undo(&mut self) {
        if let Some(prev) = self.undo.pop_back() {
            self.shapes = prev;
            let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
        }
    }

    pub fn action(&mut self, a: ToolKind) {
        match a {
            ToolKind::Pen | ToolKind::Arrow | ToolKind::Rect | ToolKind::Pixelate => {
                self.tool = a;
                let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
            }
            ToolKind::Color(i) => {
                if let Some(&c) = PALETTE.get(i) {
                    self.current_color = c;
                    let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
                }
            }
            ToolKind::Thickness(t) => {
                self.current_thickness = t;
                let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
            }
            ToolKind::Undo => self.undo(),
            ToolKind::Copy => {
                let bgra = self.render_final_bgra();
                let _ = copy_dib(self.hwnd, &bgra, self.w as u32, self.h as u32);
                let _ = unsafe { DestroyWindow(self.hwnd) };
            }
            ToolKind::Save => {
                let bgra = self.render_final_bgra();
                let rgba = bgra_to_rgba(&bgra);
                let _ = save_raw_png(&rgba, self.w as u32, self.h as u32);
                let _ = unsafe { DestroyWindow(self.hwnd) };
            }
            ToolKind::Close => {
                let _ = unsafe { DestroyWindow(self.hwnd) };
            }
        }
    }

    fn current_preview_shape(&self) -> Option<Shape> {
        if !self.drawing {
            return None;
        }
        let col = self.current_color;
        let th = self.current_thickness;
        match self.tool {
            ToolKind::Pen => Some(Shape::Pen {
                pts: self.current_points.clone(),
                color: col,
                thickness: th,
            }),
            ToolKind::Arrow => Some(Shape::Arrow {
                x1: self.start_x,
                y1: self.start_y,
                x2: self.cur_x,
                y2: self.cur_y,
                color: col,
                thickness: th,
            }),
            ToolKind::Rect => {
                let x = self.start_x.min(self.cur_x);
                let y = self.start_y.min(self.cur_y);
                let w = (self.cur_x - self.start_x).abs();
                let h = (self.cur_y - self.start_y).abs();
                Some(Shape::Rect { x, y, w, h, color: col, thickness: th })
            }
            ToolKind::Pixelate => {
                let x = self.start_x.min(self.cur_x);
                let y = self.start_y.min(self.cur_y);
                let w = (self.cur_x - self.start_x).abs();
                let h = (self.cur_y - self.start_y).abs();
                Some(Shape::Pixelate { x, y, w, h, cell: self.pixel_cell })
            }
            _ => None,
        }
    }

    fn render_canvas_to_dc(&self, hdc: windows::Win32::Graphics::Gdi::HDC, offset_x: i32) {
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader.biSize = std::mem::size_of::<windows::Win32::Graphics::Gdi::BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = self.w;
        bmi.bmiHeader.biHeight = -self.h;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = 0;
        unsafe {
            let _ = SetDIBitsToDevice(
                hdc,
                offset_x,
                0,
                self.w as u32,
                self.h as u32,
                0,
                0,
                0,
                self.h as u32,
                self.buf.as_ptr() as *const _,
                &bmi,
                DIB_RGB_COLORS,
            );
        }
        for s in &self.shapes {
            self.draw_shape(hdc, s, offset_x);
        }
        if let Some(preview) = self.current_preview_shape() {
            self.draw_shape(hdc, &preview, offset_x);
        }
    }

    fn render_final_bgra(&self) -> Vec<u8> {
        let mut out = self.buf.clone();
        unsafe {
            if let Some(mem) = MemDc::new() {
                let mut bmi = BITMAPINFO::default();
                bmi.bmiHeader.biSize = std::mem::size_of::<windows::Win32::Graphics::Gdi::BITMAPINFOHEADER>() as u32;
                bmi.bmiHeader.biWidth = self.w;
                bmi.bmiHeader.biHeight = -self.h;
                bmi.bmiHeader.biPlanes = 1;
                bmi.bmiHeader.biBitCount = 32;
                bmi.bmiHeader.biCompression = 0;
                let mut bits_ptr: *mut c_void = std::ptr::null_mut();
                let dib = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0);
                if let Ok(dib) = dib {
                    if !dib.0.is_null() && !bits_ptr.is_null() {
                        let _dib_guard = HBitmapGuard(dib);
                        let old = SelectObject(*mem, dib.into());
                        std::ptr::copy_nonoverlapping(self.buf.as_ptr(), bits_ptr as *mut u8, (self.w * self.h * 4) as usize);
                        let _ = GdiFlush();
                        for s in &self.shapes {
                            self.draw_shape(*mem, s, 0);
                        }
                        let _ = GdiFlush();
                        let _ = SelectObject(*mem, old);
                        std::ptr::copy_nonoverlapping(bits_ptr as *const u8, out.as_mut_ptr(), out.len());
                        for px in out.chunks_exact_mut(4) {
                            px[3] = 255;
                        }
                    }
                }
            }
        }
        out
    }

    fn draw_shape(&self, hdc: windows::Win32::Graphics::Gdi::HDC, s: &Shape, ox: i32) {
        unsafe {
            match s {
                Shape::Pen { pts, color, thickness } => {
                    if let Some(pen) = HPenGuard::new(PS_SOLID, *thickness, color.to_colorref()) {
                        let oldp = SelectObject(hdc, pen.0.into());
                        if pts.len() >= 2 {
                            for w in pts.windows(2) {
                                let _ = MoveToEx(hdc, w[0].0 + ox, w[0].1, None);
                                let _ = LineTo(hdc, w[1].0 + ox, w[1].1);
                            }
                        } else if pts.len() == 1 {
                            let _ = MoveToEx(hdc, pts[0].0 + ox, pts[0].1, None);
                            let _ = LineTo(hdc, pts[0].0 + ox, pts[0].1);
                        }
                        let _ = SelectObject(hdc, oldp);
                    }
                }
                Shape::Arrow { x1, y1, x2, y2, color, thickness } => {
                    let cr = color.to_colorref();
                    if let Some(pen) = HPenGuard::new(PS_SOLID, *thickness, cr) {
                        let oldp = SelectObject(hdc, pen.0.into());
                        let _ = MoveToEx(hdc, *x1 + ox, *y1, None);
                        let _ = LineTo(hdc, *x2 + ox, *y2);
                        let _ = SelectObject(hdc, oldp);
                    }
                    let dx = (*x2 - *x1) as f64;
                    let dy = (*y2 - *y1) as f64;
                    let len = (dx * dx + dy * dy).sqrt();
                    if len > 2.0 {
                        let ux = dx / len;
                        let uy = dy / len;
                        let head = (10.0 + (*thickness as f64) * 2.0).min(len * 0.6);
                        let wing = head * 0.45;
                        let bx = (*x2 as f64) - ux * head;
                        let by = (*y2 as f64) - uy * head;
                        let pts = [
                            POINT { x: *x2 + ox, y: *y2 },
                            POINT { x: (bx - uy * wing) as i32 + ox, y: (by + ux * wing) as i32 },
                            POINT { x: (bx + uy * wing) as i32 + ox, y: (by - ux * wing) as i32 },
                        ];
                        if let (Some(pen), Some(brush)) =
                            (HPenGuard::new(PS_SOLID, 1, cr), HBrushGuard::solid(cr))
                        {
                            let oldp = SelectObject(hdc, pen.0.into());
                            let oldb = SelectObject(hdc, brush.0.into());
                            let _ = Polygon(hdc, &pts);
                            let _ = SelectObject(hdc, oldp);
                            let _ = SelectObject(hdc, oldb);
                        }
                    }
                }
                Shape::Rect { x, y, w, h, color, thickness } => {
                    if let Some(pen) = HPenGuard::new(PS_SOLID, *thickness, color.to_colorref()) {
                        let oldp = SelectObject(hdc, pen.0.into());
                        let oldb = SelectObject(hdc, GetStockObject(NULL_BRUSH));
                        let _ = Rectangle(hdc, *x + ox, *y, *x + *w + ox, *y + *h);
                        let _ = SelectObject(hdc, oldp);
                        let _ = SelectObject(hdc, oldb);
                    }
                }
                Shape::Pixelate { x, y, w, h, cell } => {
                    let c = (*cell).max(4);
                    let x0 = (*x).clamp(0, self.w);
                    let y0 = (*y).clamp(0, self.h);
                    let x1 = (*x + *w).clamp(0, self.w);
                    let y1 = (*y + *h).clamp(0, self.h);
                    let mut yy = y0;
                    while yy < y1 {
                        let mut xx = x0;
                        while xx < x1 {
                            let bw = (x1 - xx).min(c);
                            let bh = (y1 - yy).min(c);
                            let mut r_sum: u32 = 0;
                            let mut g_sum: u32 = 0;
                            let mut b_sum: u32 = 0;
                            let mut n: u32 = 0;
                            for py in yy..(yy + bh) {
                                for px in xx..(xx + bw) {
                                    let idx = ((py * self.w + px) * 4) as usize;
                                    if idx + 2 < self.buf.len() {
                                        b_sum += self.buf[idx] as u32;
                                        g_sum += self.buf[idx + 1] as u32;
                                        r_sum += self.buf[idx + 2] as u32;
                                        n += 1;
                                    }
                                }
                            }
                            if n > 0 {
                                let col = RgbColor {
                                    r: (r_sum / n) as u8,
                                    g: (g_sum / n) as u8,
                                    b: (b_sum / n) as u8,
                                }
                                .to_colorref();
                                if let (Some(brush), Some(pen)) =
                                    (HBrushGuard::solid(col), HPenGuard::new(PS_SOLID, 1, col))
                                {
                                    let oldb = SelectObject(hdc, brush.0.into());
                                    let oldp = SelectObject(hdc, pen.0.into());
                                    let _ = Rectangle(hdc, xx + ox, yy, xx + bw + ox, yy + bh);
                                    let _ = SelectObject(hdc, oldp);
                                    let _ = SelectObject(hdc, oldb);
                                }
                            }
                            xx += c;
                        }
                        yy += c;
                    }
                }
            }
        }
    }

    fn paint(&self, hdc: windows::Win32::Graphics::Gdi::HDC) {
        unsafe {
            let mem = match MemDc::new() {
                Some(m) => m,
                None => return,
            };
            let bmp = CreateCompatibleBitmap(hdc, self.client_w, self.client_h);
            if bmp.0.is_null() {
                return;
            }
            let _bmp_guard = HBitmapGuard(bmp);
            let old_bmp = SelectObject(*mem, bmp.into());
            let bg = CreateSolidBrush(COLORREF(0x00202020));
            let old_bg = SelectObject(*mem, bg.into());
            let _ = Rectangle(*mem, -1, -1, self.client_w + 1, self.client_h + 1);
            let _ = SelectObject(*mem, old_bg);
            let _ = DeleteObject(bg.into());
            self.render_canvas_to_dc(*mem, self.img_offset_x);
            self.draw_toolbar(*mem);
            let _ = BitBlt(hdc, 0, 0, self.client_w, self.client_h, Some(*mem), 0, 0, SRCCOPY);
            let _ = SelectObject(*mem, old_bmp);
        }
    }

    fn draw_toolbar(&self, hdc: windows::Win32::Graphics::Gdi::HDC) {
        unsafe {
            if let Some(bar_bg) = HBrushGuard::solid(COLORREF(0x002B2B2B)) {
                let oldb = SelectObject(hdc, bar_bg.0.into());
                let _ = Rectangle(hdc, -1, self.h, self.client_w + 1, self.client_h + 1);
                let _ = SelectObject(hdc, oldb);
            }
            for &(bx, by, bw, bh, kind) in &self.btn_rects {
                let active = match kind {
                    ToolKind::Pen | ToolKind::Arrow | ToolKind::Rect | ToolKind::Pixelate => {
                        self.tool == kind
                    }
                    ToolKind::Color(i) => PALETTE.get(i) == Some(&self.current_color),
                    ToolKind::Thickness(t) => self.current_thickness == t,
                    _ => false,
                };
                let fill = if active { COLORREF(0x00505050) } else { COLORREF(0x00383838) };
                let border = if active { COLORREF(0x00FFFFFF) } else { COLORREF(0x00555555) };
                if let (Some(b), Some(p)) =
                    (HBrushGuard::solid(fill), HPenGuard::new(PS_SOLID, 1, border))
                {
                    let oldb = SelectObject(hdc, b.0.into());
                    let oldp = SelectObject(hdc, p.0.into());
                    let _ = Rectangle(hdc, bx, by, bx + bw, by + bh);
                    let _ = SelectObject(hdc, oldp);
                    let _ = SelectObject(hdc, oldb);
                }
                let cx = bx + bw / 2;
                let cy = by + bh / 2;
                let fg = COLORREF(0x00F0F0F0);
                match kind {
                    ToolKind::Pen => {
                        if let Some(p) = HPenGuard::new(PS_SOLID, 2, fg) {
                            let oldp = SelectObject(hdc, p.0.into());
                            let _ = MoveToEx(hdc, bx + 7, by + bh - 7, None);
                            let _ = LineTo(hdc, bx + bw - 7, by + 7);
                            let _ = SelectObject(hdc, oldp);
                        }
                    }
                    ToolKind::Arrow => {
                        if let Some(p) = HPenGuard::new(PS_SOLID, 2, fg) {
                            let oldp = SelectObject(hdc, p.0.into());
                            let _ = MoveToEx(hdc, bx + 7, by + bh - 7, None);
                            let _ = LineTo(hdc, bx + bw - 7, by + 7);
                            let _ = LineTo(hdc, bx + bw - 13, by + 7);
                            let _ = MoveToEx(hdc, bx + bw - 7, by + 7, None);
                            let _ = LineTo(hdc, bx + bw - 7, by + 13);
                            let _ = SelectObject(hdc, oldp);
                        }
                    }
                    ToolKind::Rect => {
                        if let Some(p) = HPenGuard::new(PS_SOLID, 2, fg) {
                            let oldp = SelectObject(hdc, p.0.into());
                            let oldb = SelectObject(hdc, GetStockObject(NULL_BRUSH));
                            let _ = Rectangle(hdc, bx + 7, by + 7, bx + bw - 7, by + bh - 7);
                            let _ = SelectObject(hdc, oldp);
                            let _ = SelectObject(hdc, oldb);
                        }
                    }
                    ToolKind::Pixelate => {
                        if let Some(b) = HBrushGuard::solid(fg) {
                            let oldb = SelectObject(hdc, b.0.into());
                            let _ = Rectangle(hdc, cx - 6, cy - 6, cx, cy);
                            let _ = Rectangle(hdc, cx, cy, cx + 6, cy + 6);
                            let _ = SelectObject(hdc, oldb);
                        }
                    }
                    ToolKind::Color(i) => {
                        if let Some(c) = PALETTE.get(i) {
                            if let Some(b) = HBrushGuard::solid(c.to_colorref()) {
                                let oldb = SelectObject(hdc, b.0.into());
                                let _ = Rectangle(hdc, bx + 4, by + 4, bx + bw - 4, by + bh - 4);
                                let _ = SelectObject(hdc, oldb);
                            }
                        }
                    }
                    ToolKind::Thickness(t) => {
                        if let Some(p) = HPenGuard::new(PS_SOLID, t, fg) {
                            let oldp = SelectObject(hdc, p.0.into());
                            let _ = MoveToEx(hdc, bx + 4, cy, None);
                            let _ = LineTo(hdc, bx + bw - 4, cy);
                            let _ = SelectObject(hdc, oldp);
                        }
                    }
                    ToolKind::Undo => {
                        if let Some(p) = HPenGuard::new(PS_SOLID, 2, fg) {
                            let oldp = SelectObject(hdc, p.0.into());
                            let _ = MoveToEx(hdc, bx + bw - 8, cy + 3, None);
                            let _ = LineTo(hdc, bx + bw - 8, cy - 2);
                            let _ = LineTo(hdc, bx + 8, cy - 2);
                            let _ = LineTo(hdc, bx + 12, cy - 6);
                            let _ = MoveToEx(hdc, bx + 8, cy - 2, None);
                            let _ = LineTo(hdc, bx + 12, cy + 2);
                            let _ = SelectObject(hdc, oldp);
                        }
                    }
                    ToolKind::Copy => {
                        if let Some(p) = HPenGuard::new(PS_SOLID, 1, fg) {
                            let oldp = SelectObject(hdc, p.0.into());
                            let oldb = SelectObject(hdc, GetStockObject(NULL_BRUSH));
                            let _ = Rectangle(hdc, bx + 7, by + 6, bx + bw - 10, by + bh - 9);
                            let _ = Rectangle(hdc, bx + 10, by + 9, bx + bw - 7, by + bh - 6);
                            let _ = SelectObject(hdc, oldp);
                            let _ = SelectObject(hdc, oldb);
                        }
                    }
                    ToolKind::Save => {
                        if let Some(p) = HPenGuard::new(PS_SOLID, 2, fg) {
                            let oldp = SelectObject(hdc, p.0.into());
                            let _ = MoveToEx(hdc, cx, by + 6, None);
                            let _ = LineTo(hdc, cx, by + bh - 9);
                            let _ = LineTo(hdc, cx - 4, by + bh - 13);
                            let _ = MoveToEx(hdc, cx, by + bh - 9, None);
                            let _ = LineTo(hdc, cx + 4, by + bh - 13);
                            let _ = MoveToEx(hdc, bx + 7, by + bh - 6, None);
                            let _ = LineTo(hdc, bx + bw - 7, by + bh - 6);
                            let _ = SelectObject(hdc, oldp);
                        }
                    }
                    ToolKind::Close => {
                        if let Some(p) = HPenGuard::new(PS_SOLID, 2, COLORREF(0x005555FF)) {
                            let oldp = SelectObject(hdc, p.0.into());
                            let _ = MoveToEx(hdc, bx + 8, by + 7, None);
                            let _ = LineTo(hdc, bx + bw - 8, by + bh - 7);
                            let _ = MoveToEx(hdc, bx + bw - 8, by + 7, None);
                            let _ = LineTo(hdc, bx + 8, by + bh - 7);
                            let _ = SelectObject(hdc, oldp);
                        }
                    }
                }
            }
        }
    }
}

unsafe extern "system" fn editor_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let ptr = GetWindowLongPtrW_(hwnd, GWLP_USERDATA) as *mut Editor;
            if !ptr.is_null() {
                (*ptr).paint(hdc);
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let ptr = GetWindowLongPtrW_(hwnd, GWLP_USERDATA) as *mut Editor;
            if ptr.is_null() {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            let ed = &mut *ptr;
            let mx = (lparam.0 & 0xFFFF) as i16 as i32;
            let my = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            for &(bx, by, bw, bh, kind) in &ed.btn_rects.clone() {
                if mx >= bx && mx < bx + bw && my >= by && my < by + bh {
                    ed.action(kind);
                    return LRESULT(0);
                }
            }
            if my < ed.h {
                let ix = (mx - ed.img_offset_x).clamp(0, ed.w);
                let iy = my.clamp(0, ed.h);
                ed.drawing = true;
                ed.start_x = ix;
                ed.start_y = iy;
                ed.cur_x = ix;
                ed.cur_y = iy;
                if ed.tool == ToolKind::Pen {
                    ed.current_points.clear();
                    ed.current_points.push((ix, iy));
                }
                let _ = SetCapture(hwnd);
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let ptr = GetWindowLongPtrW_(hwnd, GWLP_USERDATA) as *mut Editor;
            if !ptr.is_null() {
                let ed = &mut *ptr;
                if ed.drawing {
                    let mx = (lparam.0 & 0xFFFF) as i16 as i32;
                    let my = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    let ix = (mx - ed.img_offset_x).clamp(0, ed.w);
                    let iy = my.clamp(0, ed.h);
                    ed.cur_x = ix;
                    ed.cur_y = iy;
                    if ed.tool == ToolKind::Pen {
                        ed.current_points.push((ix, iy));
                    }
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let ptr = GetWindowLongPtrW_(hwnd, GWLP_USERDATA) as *mut Editor;
            if !ptr.is_null() {
                let ed = &mut *ptr;
                if ed.drawing {
                    let shape = ed.current_preview_shape();
                    let is_nonempty = match &shape {
                        Some(Shape::Pen { pts, .. }) => !pts.is_empty(),
                        Some(Shape::Rect { w, h, .. }) => *w > 0 && *h > 0,
                        Some(Shape::Pixelate { w, h, .. }) => *w > 0 && *h > 0,
                        Some(Shape::Arrow { x1, y1, x2, y2, .. }) => *x1 != *x2 || *y1 != *y2,
                        _ => true,
                    };
                    if let Some(shape) = shape {
                        if is_nonempty {
                            ed.push_undo();
                            ed.shapes.push(shape);
                        }
                    }
                    ed.drawing = false;
                    let _ = ReleaseCapture();
                    ed.current_points.clear();
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let ptr = GetWindowLongPtrW_(hwnd, GWLP_USERDATA) as *mut Editor;
            if !ptr.is_null() {
                let ed = &mut *ptr;
                let ctrl = (GetAsyncKeyState(0x11) as u16 & 0x8000) != 0;
                if wparam.0 == 0x1B {
                    ed.action(ToolKind::Close);
                } else if ctrl && wparam.0 == 0x5A {
                    ed.action(ToolKind::Undo);
                } else if ctrl && wparam.0 == 0x43 {
                    ed.action(ToolKind::Copy);
                } else if ctrl && wparam.0 == 0x53 {
                    ed.action(ToolKind::Save);
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_NCDESTROY => {
            let ptr = GetWindowLongPtrW_(hwnd, GWLP_USERDATA) as *mut Editor;
            if !ptr.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Box::from_raw(ptr));
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}