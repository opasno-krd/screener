impl Editor {
    pub fn new(buf: Vec<u8>, width: i32, height: i32, x: i32, y: i32) -> Option<HWND> {
        let _ = (x, y);
        unsafe {
            let class = w("ScrEdit");
            let hinst: HINSTANCE = GetModuleHandleW(None).ok()?.into();
            let sw = GetSystemMetrics(SM_CXSCREEN);
            let sh = GetSystemMetrics(SM_CYSCREEN);
            let toolbar_h = BTN_H + 10;
            let client_w = width.max(8 * BTN_W + 8 * 4 + 16);
            let client_h = height + toolbar_h;
            let cx = (sw - client_w) / 2;
            let cy = (sh - client_h) / 2;
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(edit_wnd_proc),
                hInstance: hinst,
                hCursor: LoadCursorW(None, IDC_ARROW).ok()?,
                hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH(std::ptr::null_mut()),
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
                client_w,
                client_h,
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
                tool: ToolKind::Pen,
                drawing: false,
                start_x: 0,
                start_y: 0,
                cur_x: 0,
                cur_y: 0,
                current_color: RgbColor::RED,
                current_thickness: 2,
                pixel_cell: 8,
                btn_rects: Vec::new(),
                current_points: Vec::new(),
                img_offset_x: (client_w - width) / 2,
                client_w,
                client_h,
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
        let actions: [(ToolKind, &str); 8] = [
            (ToolKind::Pen, "P"),
            (ToolKind::Arrow, "A"),
            (ToolKind::Rect, "R"),
            (ToolKind::Pixelate, "M"),
            (ToolKind::Undo, "U"),
            (ToolKind::Copy, "C"),
            (ToolKind::Save, "S"),
            (ToolKind::Close, "X"),
        ];
        let mut x = 4;
        self.btn_rects = actions
            .iter()
            .map(|(a, _)| {
                let r = (x, self.h + 5, BTN_W, TOOLBAR_H - 8, *a);
                x += BTN_W + 4;
                r
            })
            .collect();
        let pal_x = x + 6;
        for (i, _c) in PALETTE.iter().enumerate() {
            self.btn_rects.push((pal_x + (i as i32) * (BTN_W / 2 + 2), self.h + 5, BTN_W / 2, TOOLBAR_H - 8, ToolKind::Color(i)));
        }
        let thick_x = pal_x + 6 * (BTN_W / 2 + 2) + 6;
        for (i, &t) in THICKNESSES.iter().enumerate() {
            self.btn_rects.push((thick_x + (i as i32) * (BTN_W / 2 + 2), self.h + 5, BTN_W / 2, TOOLBAR_H - 8, ToolKind::Thickness(t)));
        }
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

    pub fn action(&mut self, a: ToolKind) {
        match a {
            ToolKind::Pen => {
                self.tool = ToolKind::Pen;
                let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
            }
            ToolKind::Arrow => {
                self.tool = ToolKind::Arrow;
                let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
            }
            ToolKind::Rect => {
                self.tool = ToolKind::Rect;
                let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
            }
            ToolKind::Pixelate => {
                self.tool = ToolKind::Pixelate;
                let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
            }
            ToolKind::Color(i) => {
                if let Some(c) = PALETTE.get(i) {
                    self.current_color = *c;
                    let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
                }
            }
            ToolKind::Thickness(t) => {
                self.current_thickness = t;
                let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
            }
            ToolKind::Undo => self.undo(),
            ToolKind::Copy => {
                let out = self.finalize();
                let _ = crate::clipboard::copy_dib(self.hwnd, &out, self.w as u32, self.h as u32);
                let _ = unsafe { DestroyWindow(self.hwnd) };
            }
            ToolKind::Save => {
                let out = self.finalize();
                let dir = crate::capture::captures_dir();
                let _ = std::fs::create_dir_all(&dir);
                let secs = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs();
                let path = dir.join(format!("edit_{}.png", secs));
                let _ = crate::clipboard::write_png(&path, &out, self.w as u32, self.h as u32);
            }
            ToolKind::Close => {
                let _ = unsafe { DestroyWindow(self.hwnd) };
            }
        }
    }

    pub fn render(&self, hdc: windows::Win32::Graphics::Gdi::HDC) {
        let mem = match MemDc::new() {
            Some(m) => m,
            None => return,
        };
        let bmp = unsafe { CreateCompatibleBitmap(hdc, self.client_w, self.client_h) };
        if bmp.is_invalid() {
            return;
        }
        let _bmp = HBitmapGuard(bmp);
        unsafe {
            let old = SelectObject(*mem, bmp.into());
            let bg = CreateSolidBrush(COLORREF(0x00202020));
            let oldb = SelectObject(*mem, bg);
            Rectangle(*mem, 0, 0, self.client_w, self.client_h);
            let _ = SelectObject(*mem, oldb);
            let _ = DeleteObject(bg.into());
            let mut bmi = BITMAPINFO::default();
            bmi.bmiHeader.biSize = std::mem::size_of::<windows::Win32::Graphics::Gdi::BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = self.w;
            bmi.bmiHeader.biHeight = -self.h;
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = 0;
            let bgra = crate::capture::rgba_to_bgra(&self.buf);
            let _ = SetDIBitsToDevice(*mem, self.img_offset_x, 0, self.w as u32, self.h as u32, 0, 0, 0, self.h as u32, bgra.as_ptr() as *const _, &bmi, DIB_RGB_COLORS);

            for s in &self.shapes {
                self.draw_shape(*mem, s);
            }
            if self.drawing {
                if let Some(shape) = self.current_shape() {
                    self.draw_shape(*mem, &shape);
                }
            }
            self.draw_toolbar(*mem);
            let _ = BitBlt(hdc, 0, 0, self.client_w, self.client_h, Some(*mem), 0, 0, SRCCOPY);
            let _ = SelectObject(*mem, old);
        }
    }

    fn current_shape(&self) -> Option<Shape> {
        if !self.drawing {
            return None;
        }
        let col = self.current_color;
        let th = self.current_thickness;
        match self.tool {
            ToolKind::Pen => Some(Shape::Pen { pts: self.current_points.clone(), color: col, thickness: th }),
            ToolKind::Arrow => Some(Shape::Arrow { x1: self.start_x, y1: self.start_y, x2: self.cur_x, y2: self.cur_y, color: col, thickness: th }),
            ToolKind::Rect => {
                let w = self.cur_x - self.start_x;
                let h = self.cur_y - self.start_y;
                Some(Shape::Rect { x: self.start_x, y: self.start_y, w, h, color: col, thickness: th })
            }
            ToolKind::Pixelate => {
                let w = self.cur_x - self.start_x;
                let h = self.cur_y - self.start_y;
                Some(Shape::Pixelate { x: self.start_x, y: self.start_y, w, h, cell: self.pixel_cell })
            }
            ToolKind::Color(_) | ToolKind::Thickness(_) | ToolKind::Undo | ToolKind::Copy | ToolKind::Save | ToolKind::Close => None,
        }
    }

    fn draw_shape(&self, hdc: windows::Win32::Graphics::Gdi::HDC, s: &Shape) {
        unsafe {
            match s {
                Shape::Line { x1, y1, x2, y2, color, thickness } => {
                    if let Some(pen) = HPenGuard::new(PS_SOLID, *thickness, color.to_colorref()) {
                        let oldp = SelectObject(hdc, pen.0.into());
                        MoveToEx(hdc, *x1, *y1, None);
                        LineTo(hdc, *x2, *y2);
                        let _ = SelectObject(hdc, oldp);
                    }
                }
                Shape::Pen { pts, color, thickness } => {
                    if let Some(pen) = HPenGuard::new(PS_SOLID, *thickness, color.to_colorref()) {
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
                Shape::Arrow { x1, y1, x2, y2, color, thickness } => {
                    if let Some(pen) = HPenGuard::new(PS_SOLID, *thickness, color.to_colorref()) {
                        let oldp = SelectObject(hdc, pen.0.into());
                        MoveToEx(hdc, *x1, *y1, None);
                        LineTo(hdc, *x2, *y2);
                        let angle = ((*y2 - *y1) as f32).atan2((*x2 - *x1) as f32);
                        let tip = 14.0f32;
                        let a1 = angle + 2.65f32;
                        let a2 = angle - 2.65f32;
                        let p1x = *x2 as f32 + tip * a1.cos();
                        let p1y = *y2 as f32 + tip * a1.sin();
                        let p2x = *x2 as f32 + tip * a2.cos();
                        let p2y = *y2 as f32 + tip * a2.sin();
                        MoveToEx(hdc, *x2, *y2, None);
                        LineTo(hdc, p1x as i32, p1y as i32);
                        MoveToEx(hdc, *x2, *y2, None);
                        LineTo(hdc, p2x as i32, p2y as i32);
                        let _ = SelectObject(hdc, oldp);
                    }
                }
                Shape::Rect { x, y, w, h, color, thickness } => {
                    if let Some(pen) = HPenGuard::new(PS_SOLID, *thickness, color.to_colorref()) {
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
                                let col = RgbColor { r: (r / n) as u8, g: (g / n) as u8, b: (b / n) as u8 }.to_colorref();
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
            let toolbar_h = TOOLBAR_H;
            if let Some(b) = HBrushGuard::solid(COLORREF(0x00202020)) {
                let old = SelectObject(hdc, b.0.into());
                Rectangle(hdc, 0, self.h, self.client_w, self.h + toolbar_h);
                let _ = SelectObject(hdc, old);
            }
            for (bx, by, bw, bh, action) in &self.btn_rects {
                let fill = match action {
                    ToolKind::Pen if self.tool == ToolKind::Pen => 0x00444444,
                    ToolKind::Arrow if self.tool == ToolKind::Arrow => 0x00444444,
                    ToolKind::Rect if self.tool == ToolKind::Rect => 0x00444444,
                    ToolKind::Pixelate if self.tool == ToolKind::Pixelate => 0x00444444,
                    ToolKind::Color(i) => {
                        if let Some(c) = PALETTE.get(*i) {
                            if c == &self.current_color {
                                0x00444444
                            } else {
                                0x00333333
                            }
                        } else {
                            0x00333333
                        }
                    }
                    ToolKind::Thickness(t) => {
                        if *t == self.current_thickness {
                            0x00444444
                        } else {
                            0x00333333
                        }
                    }
                    _ => 0x00333333,
                };
                if let Some(b) = HBrushGuard::solid(COLORREF(fill)) {
                    let old = SelectObject(hdc, b.0.into());
                    Rectangle(hdc, *bx, *by, *bx + *bw, *by + *bh);
                    let _ = SelectObject(hdc, old);
                }
                if let ToolKind::Color(i) = action {
                    if let Some(c) = PALETTE.get(*i) {
                        if let Some(b2) = HBrushGuard::solid(c.to_colorref()) {
                            let old2 = SelectObject(hdc, b2.0.into());
                            Rectangle(hdc, *bx + 2, *by + 2, *bx + *bw - 2, *by + *bh - 2);
                            let _ = SelectObject(hdc, old2);
                        }
                    }
                }
                if let ToolKind::Thickness(t) = action {
                    if let Some(p) = HPenGuard::new(PS_SOLID, *t, COLORREF(0x00FFFFFF)) {
                        let oldp = SelectObject(hdc, p.0.into());
                        MoveToEx(hdc, *bx + 4, *by + *bh / 2, None);
                        LineTo(hdc, *bx + *bw - 4, *by + *bh / 2);
                        let _ = SelectObject(hdc, oldp);
                    }
                }
                let label = match action {
                    ToolKind::Pen => "P",
                    ToolKind::Arrow => "A",
                    ToolKind::Rect => "R",
                    ToolKind::Pixelate => "M",
                    ToolKind::Undo => "U",
                    ToolKind::Copy => "C",
                    ToolKind::Save => "S",
                    ToolKind::Close => "X",
                    ToolKind::Color(_) => "",
                    ToolKind::Thickness(_) => "",
                };
                if !label.is_empty() {
                    let _ = windows::Win32::Graphics::Gdi::TextOutA(hdc, *bx + 6, *by + 6, label.as_bytes());
                }
            }
        }
    }

    pub fn finalize(&self) -> Vec<u8> {
        let mut bgra = Vec::new();
        unsafe {
            let hdc = GetDC(Some(self.hwnd));
            if !hdc.is_invalid() {
                if let Some(mem) = MemDc::new() {
                    let bmp = CreateCompatibleBitmap(hdc, self.client_w, self.client_h);
                    if !bmp.is_invalid() {
                        let _bmp = HBitmapGuard(bmp);
                        let old = SelectObject(*mem, bmp.into());
                        self.render(*mem);
                        let mut bmi = BITMAPINFO::default();
                        bmi.bmiHeader.biSize = std::mem::size_of::<windows::Win32::Graphics::Gdi::BITMAPINFOHEADER>() as u32;
                        bmi.bmiHeader.biWidth = self.client_w;
                        bmi.bmiHeader.biHeight = -self.client_h;
                        bmi.bmiHeader.biPlanes = 1;
                        bmi.bmiHeader.biBitCount = 32;
                        bmi.bmiHeader.biCompression = 0;
                        bgra.resize((self.client_w * self.client_h * 4) as usize, 0);
                        let _ = GetDIBits(hdc, bmp, 0, self.client_h as u32, Some(bgra.as_mut_ptr() as *mut _), &mut bmi, DIB_RGB_COLORS);
                        let _ = SelectObject(*mem, old);
                    }
                }
                let _ = ReleaseDC(Some(self.hwnd), hdc);
            }
        }
        crate::capture::bgra_to_rgba(&bgra)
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
            let rx = (lparam.0 & 0xFFFF) as i32;
            let ry = ((lparam.0 >> 16) & 0xFFFF) as i32;
            let img_x = rx.saturating_sub(ed.img_offset_x).clamp(0, ed.w);
            let img_y = ry.clamp(0, ed.h);
            match msg {
                WM_LBUTTONDOWN => {
                    if ry >= ed.h {
                        for (bx, by, bw, bh, action) in &ed.btn_rects {
                            if rx >= *bx && rx <= *bx + *bw && ry >= *by && ry <= *by + *bh {
                                ed.action(*action);
                                let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
                                return LRESULT(0);
                            }
                        }
                        return LRESULT(0);
                    }
                    ed.drawing = true;
                    ed.start_x = img_x;
                    ed.start_y = img_y;
                    ed.cur_x = img_x;
                    ed.cur_y = img_y;
                    ed.current_points.clear();
                    ed.current_points.push((img_x, img_y));
                    let _ = unsafe { SetCapture(hwnd) };
                    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
                }
                WM_MOUSEMOVE => {
                    if ed.drawing {
                        ed.cur_x = img_x;
                        ed.cur_y = img_y;
                        if ed.tool == ToolKind::Pen {
                            ed.current_points.push((img_x, img_y));
                        }
                        let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
                    }
                }
                WM_LBUTTONUP => {
                    if ed.drawing {
                        if ed.tool == ToolKind::Pen && !ed.current_points.is_empty() {
                            let pts: Vec<(i32, i32)> = ed.current_points.clone();
                            ed.push();
                            ed.shapes.push(Shape::Pen { pts, color: ed.current_color, thickness: ed.current_thickness });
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
            let ed = unsafe { &mut *ptr };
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
                let secs = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs();
                let path = dir.join(format!("edit_{}.png", secs));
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

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}