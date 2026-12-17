use crate::gdi::{HBitmapGuard, HBrushGuard, HPenGuard, MemDc, ScreenDc};
use std::collections::VecDeque;
use windows::Win32::Foundation::{COLORREF, HWND, HINSTANCE, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreatePen, DeleteObject, EndPaint, GetDC, GetDIBits,
    GetStockObject, LineTo, MoveToEx, Rectangle, ReleaseDC, SelectObject, SetDIBitsToDevice,
    BITMAPINFO, DIB_RGB_COLORS, HGDIOBJ, NULL_BRUSH, PEN_STYLE, PS_SOLID, SRCCOPY,
    UpdateWindow, InvalidateRect, PAINTSTRUCT,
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

const BTN_H: i32 = 26;
const BTN_W: i32 = 78;

#[derive(Clone)]
pub enum Shape {
    Pen { pts: Vec<(i32, i32)>, color: COLORREF, width: i32 },
    Line { x1: i32, y1: i32, x2: i32, y2: i32, color: COLORREF, width: i32 },
    Arrow { x1: i32, y1: i32, x2: i32, y2: i32, color: COLORREF, width: i32 },
    Rect { x: i32, y: i32, w: i32, h: i32, color: COLORREF, width: i32 },
    Pixelate { x: i32, y: i32, w: i32, h: i32, cell: i32 },
}

pub struct Editor {
    pub hwnd: HWND,
    pub buf: Vec<u8>,
    pub w: i32,
    pub h: i32,
    pub shapes: Vec<Shape>,
    pub undo: VecDeque<Vec<Shape>>,
    pub tool: Tool,
    pub drawing: bool,
    pub start: (i32, i32),
    pub cur: (i32, i32),
    pub color: COLORREF,
    pub width: i32,
    pub pixel_cell: i32,
    pub btn_rects: Vec<(i32, i32, i32, i32, ToolAction)>,
    pub current_points: Vec<(i32, i32)>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Tool {
    Pen,
    Arrow,
    Rect,
    Pixelate,
    None,
}

#[derive(Clone, Copy, PartialEq)]
pub enum ToolAction {
    Pen,
    Arrow,
    Rect,
    Pixelate,
    Undo,
    Copy,
    Save,
    Close,
}

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

impl Editor {
    pub fn new(buf: Vec<u8>, width: i32, height: i32, x: i32, y: i32) -> Option<HWND> {
        unsafe {
            let class = w("ScrEdit");
            let hinst: HINSTANCE = GetModuleHandleW(None).ok()?.into();
            let sw = GetSystemMetrics(SM_CXSCREEN);
            let sh = GetSystemMetrics(SM_CYSCREEN);
            let toolbar_h = BTN_H + 8;
            let win_w = width + 16;
            let win_h = height + toolbar_h + 40;
            let cx = (sw - win_w) / 2;
            let cy = (sh - win_h) / 2;
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(edit_wnd_proc),
                hInstance: hinst,
                hCursor: LoadCursorW(None, IDC_ARROW).ok()?,
                hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH(5 as *mut _),
                lpszClassName: windows::core::PCWSTR(class.as_ptr()),
                hIcon: LoadIconW(None, IDI_APPLICATION).ok()?,
                ..Default::default()
            };
            let _ = RegisterClassExW(&wc);
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                windows::core::PCWSTR(class.as_ptr()),
                windows::core::PCWSTR(w("Скриншот — редактор").as_ptr()),
                WINDOW_STYLE(
                    WS_OVERLAPPED.0 | WS_CAPTION.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_BORDER.0,
                ),
                cx,
                cy,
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
                shapes: Vec::new(),
                undo: VecDeque::with_capacity(64),
                tool: Tool::Pen,
                drawing: false,
                start: (0, 0),
                cur: (0, 0),
                color: COLORREF(0x00FF0000),
                width: 2,
                pixel_cell: 8,
                btn_rects: Vec::new(),
                current_points: Vec::new(),
            });
            editor.build_buttons();
            editor.undo.push_back(editor.shapes.clone());
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(editor) as isize);
            ShowWindow(hwnd, SW_SHOW);
            UpdateWindow(hwnd);
            Some(hwnd)
        }
    }

    fn build_buttons(&mut self) {
        let labels: [(&str, ToolAction); 8] = [
            ("Pen", ToolAction::Pen),
            ("Arrow", ToolAction::Arrow),
            ("Rect", ToolAction::Rect),
            ("Mosaic", ToolAction::Pixelate),
            ("Undo", ToolAction::Undo),
            ("Copy", ToolAction::Copy),
            ("Save", ToolAction::Save),
            ("Close", ToolAction::Close),
        ];
        let toolbar_h = BTN_H + 8;
        let mut x = 4;
        self.btn_rects = labels
            .iter()
            .map(|(_l, a)| {
                let r = (x, self.h + 4, BTN_W, toolbar_h - 6, *a);
                x += BTN_W + 4;
                r
            })
            .collect();
    }

    pub fn push(&mut self) {
        self.undo.push_back(self.shapes.clone());
        if self.undo.len() > 64 {
            self.undo.pop_front();
        }
    }

    pub fn undo(&mut self) {
        if let Some(prev) = self.undo.pop_back() {
            self.shapes = prev;
            let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
        }
    }

    pub fn action(&mut self, a: ToolAction) {
        match a {
            ToolAction::Pen => {
                self.tool = Tool::Pen;
                let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
            }
            ToolAction::Arrow => {
                self.tool = Tool::Arrow;
                let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
            }
            ToolAction::Rect => {
                self.tool = Tool::Rect;
                let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
            }
            ToolAction::Pixelate => {
                self.tool = Tool::Pixelate;
                let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
            }
            ToolAction::Undo => self.undo(),
            ToolAction::Copy => {
                let out = self.finalize();
                let _ = crate::clipboard::copy_dib(self.hwnd, &out, self.w as u32, self.h as u32);
                let _ = unsafe { DestroyWindow(self.hwnd) };
            }
            ToolAction::Save => {
                let out = self.finalize();
                let dir = crate::capture::captures_dir();
                let _ = std::fs::create_dir_all(&dir);
                let name = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S").to_string();
                let path = dir.join(format!("edit_{}.png", name));
                let _ = crate::clipboard::write_png(&path, &out, self.w as u32, self.h as u32);
            }
            ToolAction::Close => {
                let _ = unsafe { DestroyWindow(self.hwnd) };
            }
        }
    }

    pub fn render(&self, hdc: windows::Win32::Graphics::Gdi::HDC) {
        let mem = match MemDc::new() {
            Some(m) => m,
            None => return,
        };
        let bmp = unsafe { CreateCompatibleBitmap(hdc, self.w, self.h + BTN_H) };
        if bmp.is_invalid() {
            return;
        }
        let _bmp = HBitmapGuard(bmp);
        unsafe {
            let old = SelectObject(*mem, bmp.into());
            let mut bmi = BITMAPINFO::default();
            bmi.bmiHeader.biSize = std::mem::size_of::<windows::Win32::Graphics::Gdi::BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = self.w;
            bmi.bmiHeader.biHeight = -self.h;
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = 0;
            let bgra = crate::capture::rgba_to_bgra(&self.buf);
            let _ = SetDIBitsToDevice(*mem, 0, 0, self.w as u32, self.h as u32, 0, 0, 0, self.h as u32, bgra.as_ptr() as *const _, &bmi, DIB_RGB_COLORS);

            for s in &self.shapes {
                self.draw_shape(*mem, s);
            }
            if self.drawing {
                if let Some(shape) = self.current_shape() {
                    self.draw_shape(*mem, &shape);
                }
            }
            self.draw_toolbar(*mem);
            let _ = BitBlt(hdc, 0, 0, self.w, self.h + BTN_H, Some(*mem), 0, 0, SRCCOPY);
            let _ = SelectObject(*mem, old);
        }
    }

    fn current_shape(&self) -> Option<Shape> {
        if !self.drawing {
            return None;
        }
        let (sx, sy) = self.start;
        let (cx, cy) = self.cur;
        match self.tool {
            Tool::Pen => Some(Shape::Line { x1: sx, y1: sy, x2: cx, y2: cy, color: self.color, width: self.width }),
            Tool::Arrow => Some(Shape::Arrow { x1: sx, y1: sy, x2: cx, y2: cy, color: self.color, width: self.width }),
            Tool::Rect => {
                let w = cx - sx;
                let h = cy - sy;
                Some(Shape::Rect { x: sx, y: sy, w, h, color: self.color, width: self.width })
            }
            Tool::Pixelate => {
                let w = cx - sx;
                let h = cy - sy;
                Some(Shape::Pixelate { x: sx, y: sy, w, h, cell: self.pixel_cell })
            }
            Tool::None => Some(Shape::Line { x1: sx, y1: sy, x2: cx, y2: cy, color: self.color, width: self.width }),
        }
    }

    fn draw_shape(&self, hdc: windows::Win32::Graphics::Gdi::HDC, s: &Shape) {
        unsafe {
            match s {
                Shape::Line { x1, y1, x2, y2, color, width } => {
                    if let Some(pen) = HPenGuard::new(PS_SOLID, *width, *color) {
                        let oldp = SelectObject(hdc, pen.0.into());
                        MoveToEx(hdc, *x1, *y1, None);
                        LineTo(hdc, *x2, *y2);
                        let _ = SelectObject(hdc, oldp);
                    }
                }
                Shape::Pen { pts, color, width } => {
                    if let Some(pen) = HPenGuard::new(PS_SOLID, *width, *color) {
                        let oldp = SelectObject(hdc, pen.0.into());
                        for w in pts.windows(2) {
                            MoveToEx(hdc, w[0].0, w[0].1, None);
                            LineTo(hdc, w[1].0, w[1].1);
                        }
                        if pts.len() == 1 {
                            MoveToEx(hdc, pts[0].0, pts[0].1, None);
                            LineTo(hdc, pts[0].0, pts[0].1);
                        }
                        let _ = SelectObject(hdc, oldp);
                    }
                }
                Shape::Arrow { x1, y1, x2, y2, color, width } => {
                    if let Some(pen) = HPenGuard::new(PS_SOLID, *width, *color) {
                        let oldp = SelectObject(hdc, pen.0.into());
                        MoveToEx(hdc, *x1, *y1, None);
                        LineTo(hdc, *x2, *y2);
                        let angle = ((*y2 - *y1) as f32).atan2((*x2 - *x1) as f32);
                        let tip_len = 14.0f32;
                        let a1 = angle + 2.65f32;
                        let a2 = angle - 2.65f32;
                        let p1x = *x2 as f32 + tip_len * a1.cos();
                        let p1y = *y2 as f32 + tip_len * a1.sin();
                        let p2x = *x2 as f32 + tip_len * a2.cos();
                        let p2y = *y2 as f32 + tip_len * a2.sin();
                        MoveToEx(hdc, *x2, *y2, None);
                        LineTo(hdc, p1x as i32, p1y as i32);
                        MoveToEx(hdc, *x2, *y2, None);
                        LineTo(hdc, p2x as i32, p2y as i32);
                        let _ = SelectObject(hdc, oldp);
                    }
                }
                Shape::Rect { x, y, w, h, color, width } => {
                    if let Some(pen) = HPenGuard::new(PS_SOLID, *width, *color) {
                        let oldp = SelectObject(hdc, pen.0.into());
                        let brush = GetStockObject(NULL_BRUSH);
                        let oldb = SelectObject(hdc, brush);
                        Rectangle(hdc, *x, *y, *x + *w, *y + *h);
                        let _ = SelectObject(hdc, oldp);
                        let _ = SelectObject(hdc, oldb);
                    }
                }
                Shape::Pixelate { x, y, w, h, cell } => {
                    let c = *cell as i32;
                    for yy in (*y..*y + *h).step_by(c as usize) {
                        for xx in (*x..*x + *w).step_by(c as usize) {
                            let mut r = 0u32;
                            let mut g = 0u32;
                            let mut b = 0u32;
                            let mut n = 0u32;
                            for iy in 0..c {
                                for ix in 0..c {
                                    let px = xx + ix;
                                    let py = yy + iy;
                                    if px < self.w && py < self.h {
                                        let off = ((py * self.w + px) * 4) as usize;
                                        if off + 2 < self.buf.len() {
                                            b += self.buf[off] as u32;
                                            g += self.buf[off + 1] as u32;
                                            r += self.buf[off + 2] as u32;
                                            n += 1;
                                        }
                                    }
                                }
                            }
                            if n > 0 {
                                let col = COLORREF(((r / n) << 16) | ((g / n) << 8) | (b / n));
                                if let Some(brush) = HBrushGuard::solid(col) {
                                    let oldb = SelectObject(hdc, brush.0.into());
                                    Rectangle(hdc, xx, yy, xx + c, yy + c);
                                    let _ = SelectObject(hdc, oldb);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    fn draw_toolbar(&self, hdc: windows::Win32::Graphics::Gdi::HDC) {
        unsafe {
            let toolbar_h = BTN_H + 8;
            if let Some(b) = HBrushGuard::solid(COLORREF(0x00202020)) {
                let old = SelectObject(hdc, b.0.into());
                Rectangle(hdc, 0, self.h, self.w, self.h + toolbar_h);
                let _ = SelectObject(hdc, old);
            }
            for (bx, by, bw, bh, action) in &self.btn_rects {
                let fill = match action {
                    ToolAction::Pen if self.tool == Tool::Pen => 0x00444444,
                    ToolAction::Arrow if self.tool == Tool::Arrow => 0x00444444,
                    ToolAction::Rect if self.tool == Tool::Rect => 0x00444444,
                    ToolAction::Pixelate if self.tool == Tool::Pixelate => 0x00444444,
                    _ => 0x00333333,
                };
                if let Some(b) = HBrushGuard::solid(COLORREF(fill)) {
                    let old = SelectObject(hdc, b.0.into());
                    Rectangle(hdc, *bx, *by, *bx + *bw, *by + *bh);
                    let _ = SelectObject(hdc, old);
                }
                let label = match action {
                    ToolAction::Pen => "Pen",
                    ToolAction::Arrow => "Arrow",
                    ToolAction::Rect => "Rect",
                    ToolAction::Pixelate => "Mosaic",
                    ToolAction::Undo => "Undo",
                    ToolAction::Copy => "Copy",
                    ToolAction::Save => "Save",
                    ToolAction::Close => "Close",
                };
                let _ = windows::Win32::Graphics::Gdi::TextOutA(hdc, *bx + 6, *by + 6, label.as_bytes());
            }
        }
    }

    pub fn finalize(&self) -> Vec<u8> {
        let mut bgra = Vec::new();
        unsafe {
            let hdc = GetDC(Some(self.hwnd));
            if !hdc.is_invalid() {
                if let Some(mem) = MemDc::new() {
                    let bmp = CreateCompatibleBitmap(hdc, self.w, self.h);
                    if !bmp.is_invalid() {
                        let _bmp = HBitmapGuard(bmp);
                        let old = SelectObject(*mem, bmp.into());
                        self.render(*mem);
                        let mut bmi = BITMAPINFO::default();
                        bmi.bmiHeader.biSize = std::mem::size_of::<windows::Win32::Graphics::Gdi::BITMAPINFOHEADER>() as u32;
                        bmi.bmiHeader.biWidth = self.w;
                        bmi.bmiHeader.biHeight = -self.h;
                        bmi.bmiHeader.biPlanes = 1;
                        bmi.bmiHeader.biBitCount = 32;
                        bmi.bmiHeader.biCompression = 0;
                        bgra.resize((self.w * self.h * 4) as usize, 0);
                        let _ = GetDIBits(hdc, bmp, 0, self.h as u32, Some(bgra.as_mut_ptr() as *mut _), &mut bmi, DIB_RGB_COLORS);
                        let _ = SelectObject(*mem, old);
                    }
                }
                let _ = ReleaseDC(Some(self.hwnd), hdc);
            }
        }
        crate::capture::rgba_to_bgra(&crate::capture::bgra_to_rgba(&bgra))
    }
}

unsafe extern "system" fn edit_wnd_proc(
    hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_DESTROY => {
            LRESULT(0)
        }
        WM_NCDESTROY => {
            let ptr = GetWindowLongPtrW_(hwnd, GWLP_USERDATA) as *mut Editor;
            if !ptr.is_null() {
                let _ = Box::from_raw(ptr);
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let ptr = GetWindowLongPtrW_(hwnd, GWLP_USERDATA) as *mut Editor;
            if !ptr.is_null() {
                (*ptr).render(hdc);
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP => {
            let ptr = unsafe { GetWindowLongPtrW_(hwnd, GWLP_USERDATA) as *mut Editor };
            if ptr.is_null() {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            let ed = unsafe { &mut *ptr };
            let x = (lparam.0 & 0xFFFF) as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i32;
            match msg {
                WM_LBUTTONDOWN => {
                    if y >= ed.h {
                        for (bx, by, bw, bh, action) in &ed.btn_rects {
                            if x >= *bx && x <= *bx + *bw && y >= *by && y <= *by + *bh {
                                ed.action(*action);
                                let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
                                return LRESULT(0);
                            }
                        }
                        return LRESULT(0);
                    }
                    ed.drawing = true;
                    ed.start = (x, y);
                    ed.cur = (x, y);
                    ed.current_points.clear();
                    ed.current_points.push((x, y));
                    let _ = unsafe { SetCapture(hwnd) };
                    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
                }
                WM_MOUSEMOVE => {
                    if ed.drawing {
                        ed.cur = (x, y);
                        if ed.tool == Tool::Pen {
                            ed.current_points.push((x, y));
                        }
                        let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
                    }
                }
                WM_LBUTTONUP => {
                    if ed.drawing {
                        if ed.tool == Tool::Pen && !ed.current_points.is_empty() {
                            let pts: Vec<(i32, i32)> = ed.current_points.clone();
                            ed.push();
                            ed.shapes.push(Shape::Pen { pts, color: ed.color, width: ed.width });
                            let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
                        } else if let Some(shape) = ed.current_shape() {
                            ed.push();
                            ed.shapes.push(shape);
                            let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
                        }
                        ed.drawing = false;
                        ed.current_points.clear();
                        let _ = unsafe { ReleaseCapture() };
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let ptr = GetWindowLongPtrW_(hwnd, GWLP_USERDATA) as *mut Editor;
            if ptr.is_null() {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            let ed = &mut *ptr;
            if wparam.0 == 27 {
                let _ = DestroyWindow(hwnd);
            } else if wparam.0 == 0x5A && (GetAsyncKeyState(0x11) as u32 & 0x8000) != 0 {
                ed.undo();
                let _ = InvalidateRect(Some(hwnd), None, false);
            } else if wparam.0 == 0x43 && (GetAsyncKeyState(0x11) as u32 & 0x8000) != 0 {
                let out = ed.finalize();
                let _ = crate::clipboard::copy_dib(ed.hwnd, &out, ed.w as u32, ed.h as u32);
                let _ = DestroyWindow(hwnd);
            } else if wparam.0 == 0x53 && (GetAsyncKeyState(0x11) as u32 & 0x8000) != 0 {
                let out = ed.finalize();
                let dir = crate::capture::captures_dir();
                let _ = std::fs::create_dir_all(&dir);
                let name = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S").to_string();
                let path = dir.join(format!("edit_{}.png", name));
                let _ = crate::clipboard::write_png(&path, &out, ed.w as u32, ed.h as u32);
            } else if wparam.0 == 13 {
                let out = ed.finalize();
                let _ = crate::clipboard::copy_dib(ed.hwnd, &out, ed.w as u32, ed.h as u32);
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
