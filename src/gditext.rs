//! GDI+ flat-API text rendering — mirrors what the original WinForms app does:
//!   new Font(privateFamily, size, FontStyle.Bold, GraphicsUnit.Pixel)
//!   new StringFormat { Alignment = Center, LineAlignment = Center }
//!   graphics.TextRenderingHint = AntiAlias
//!   graphics.DrawString(ch, font, brush, x + offsetX, y + offsetY, format)   // per character

use std::collections::HashMap;
use std::ffi::c_void;

#[repr(C)]
struct GdiplusStartupInput {
    version: u32,
    callback: *const c_void,
    no_bg_thread: i32,
    no_codecs: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RectF {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

#[link(name = "gdiplus")]
unsafe extern "system" {
    fn GdiplusStartup(token: *mut usize, input: *const GdiplusStartupInput, output: *mut c_void) -> i32;
    fn GdipCreateBitmapFromScan0(w: i32, h: i32, stride: i32, format: i32, scan0: *mut u8, bitmap: *mut *mut c_void) -> i32;
    fn GdipGetImageGraphicsContext(image: *mut c_void, graphics: *mut *mut c_void) -> i32;
    fn GdipDeleteGraphics(g: *mut c_void);
    fn GdipDisposeImage(img: *mut c_void);
    fn GdipSetTextRenderingHint(g: *mut c_void, hint: i32) -> i32;
    fn GdipSetSmoothingMode(g: *mut c_void, mode: i32) -> i32;
    fn GdipCreateSolidFill(argb: u32, brush: *mut *mut c_void) -> i32;
    fn GdipDeleteBrush(b: *mut c_void);
    fn GdipCreateStringFormat(flags: i32, lang: u16, fmt: *mut *mut c_void) -> i32;
    fn GdipDeleteStringFormat(f: *mut c_void);
    fn GdipSetStringFormatAlign(f: *mut c_void, align: i32) -> i32;
    fn GdipSetStringFormatLineAlign(f: *mut c_void, align: i32) -> i32;
    fn GdipNewPrivateFontCollection(pfc: *mut *mut c_void) -> i32;
    fn GdipPrivateAddMemoryFont(pfc: *mut c_void, mem: *const c_void, len: i32) -> i32;
    fn GdipPrivateAddFontFile(pfc: *mut c_void, filename: *const u16) -> i32;
    fn GdipGetFamilyName(family: *mut c_void, name: *mut u16, lang: u16) -> i32;
    fn GdipDeletePrivateFontCollection(pfc: *mut *mut c_void) -> i32;
    fn GdipGetFontCollectionFamilyCount(pfc: *mut c_void, count: *mut i32) -> i32;
    fn GdipGetFontCollectionFamilyList(pfc: *mut c_void, count: i32, families: *mut *mut c_void, found: *mut i32) -> i32;
    fn GdipCreateFont(family: *mut c_void, size: f32, style: i32, unit: i32, font: *mut *mut c_void) -> i32;
    fn GdipCreateFontFamilyFromName(name: *const u16, fc: *mut c_void, family: *mut *mut c_void) -> i32;
    fn GdipDeleteFont(f: *mut c_void);
    fn GdipMeasureString(
        graphics: *mut c_void,
        string: *const u16,
        length: i32,
        font: *mut c_void,
        layout_rect: *const RectF,
        string_format: *mut c_void,
        bounding_box: *mut RectF,
        codepoints_fitted: *mut i32,
        lines_filled: *mut i32,
    ) -> i32;
    fn GdipDrawString(
        g: *mut c_void,
        s: *const u16,
        len: i32,
        font: *mut c_void,
        rect: *const RectF,
        fmt: *mut c_void,
        brush: *mut c_void,
    ) -> i32;
}

const PIXEL_FORMAT_32BPP_ARGB: i32 = 0x26200A;

pub struct TextRender {
    _token: usize,
    pfc: *mut c_void,
    fams: Vec<*mut c_void>,
    names: Vec<String>,
    cjk_fam: *mut c_void,
    fonts: HashMap<(usize, i32), *mut c_void>,
    fmt: *mut c_void,
    fmt_near: *mut c_void,
    pub w: i32,
    pub h: i32,
    pub buf: Vec<u8>,
    bmp: *mut c_void,
    g: *mut c_void,
}

impl TextRender {
    pub fn new(w: usize, h: usize) -> Result<TextRender, String> {
        unsafe {
            let input = GdiplusStartupInput { version: 1, callback: std::ptr::null(), no_bg_thread: 0, no_codecs: 0 };
            let mut token = 0usize;
            let st = GdiplusStartup(&mut token, &input, std::ptr::null_mut());
            if st != 0 {
                return Err(format!("GdiplusStartup failed {st}"));
            }
            let mut pfc = std::ptr::null_mut();
            if GdipNewPrivateFontCollection(&mut pfc) != 0 {
                return Err("GdipNewPrivateFontCollection failed".into());
            }
            let (fams, names) = load_fonts(pfc);
            if fams.is_empty() {
                return Err("no private font families loaded".into());
            }
            let mut buf = vec![0u8; w * h * 4];
            let mut bmp = std::ptr::null_mut();
            let r = GdipCreateBitmapFromScan0(
                w as i32,
                h as i32,
                (w * 4) as i32,
                PIXEL_FORMAT_32BPP_ARGB,
                buf.as_mut_ptr(),
                &mut bmp,
            );
            if r != 0 {
                return Err(format!("GdipCreateBitmapFromScan0 failed {r}"));
            }
            let mut g = std::ptr::null_mut();
            GdipGetImageGraphicsContext(bmp, &mut g);
            GdipSetTextRenderingHint(g, 4); // TextRenderingHint.AntiAlias
            GdipSetSmoothingMode(g, 4); // SmoothingMode.HighQuality
            let mut fmt = std::ptr::null_mut();
            GdipCreateStringFormat(0, 0, &mut fmt);
            GdipSetStringFormatAlign(fmt, 1); // StringAlignment.Center
            GdipSetStringFormatLineAlign(fmt, 1); // StringAlignment.Center
            let mut fmt_near = std::ptr::null_mut();
            GdipCreateStringFormat(0, 0, &mut fmt_near); // default Near/Near alignment
            Ok(TextRender {
                _token: token,
                pfc,
                fams,
                names,
                cjk_fam: std::ptr::null_mut(),
                fonts: HashMap::new(),
                fmt,
                fmt_near,
                w: w as i32,
                h: h as i32,
                buf,
                bmp,
                g,
            })
        }
    }

    fn cjk_family(&mut self) -> *mut c_void {
        unsafe {
            if self.cjk_fam.is_null() {
                // CJK text: system Microsoft YaHei (bold) looks close to the theme's GeForce Bold
                let name: Vec<u16> = "Microsoft YaHei".encode_utf16().chain(std::iter::once(0)).collect();
                let mut f = std::ptr::null_mut();
                GdipCreateFontFamilyFromName(name.as_ptr(), std::ptr::null_mut(), &mut f);
                if !f.is_null() {
                    self.cjk_fam = f;
                }
            }
            if self.cjk_fam.is_null() {
                self.fams[0]
            } else {
                self.cjk_fam
            }
        }
    }

    /// Index of a loaded font family by name; unknown names fall back to the first font.
    pub fn family_index(&self, name: &str) -> usize {
        self.names
            .iter()
            .position(|n| n.eq_ignore_ascii_case(name.trim()))
            .unwrap_or(0)
    }

    fn font(&mut self, family: usize, size: i32) -> *mut c_void {
        if let Some(f) = self.fonts.get(&(family, size)) {
            return *f;
        }
        let fam = if family == usize::MAX {
            self.cjk_family()
        } else {
            self.fams.get(family).copied().unwrap_or(self.fams[0])
        };
        let mut font = std::ptr::null_mut();
        unsafe {
            // style Bold = 1, unit Pixel = 2
            GdipCreateFont(fam, size as f32, 1, 2, &mut font);
        }
        self.fonts.insert((family, size), font);
        font
    }

    /// Draw a string the way the original app does: one DrawString per character,
    /// each centred (Center/Center) on (posX + i*interval + offsetX, posY + offsetY).
    pub fn draw_text(&mut self, text: &str, f: &crate::theme::FontCfg, x: i32, y: i32, family: Option<&str>) {
        let mut fidx = match family {
            Some(n) => self.family_index(n),
            None => 0,
        };
        if text.chars().any(|c| (c as u32) >= 0x2E80) {
            fidx = usize::MAX; // CJK glyphs need a Chinese font
        }
        let font = self.font(fidx, size_of(f));
        let argb: u32 = ((f.color[3] as u32) << 24)
            | ((f.color[0] as u32) << 16)
            | ((f.color[1] as u32) << 8)
            | (f.color[2] as u32);
        unsafe {
            let mut brush = std::ptr::null_mut();
            GdipCreateSolidFill(argb, &mut brush);
            let mut cx = x + f.offset_x;
            for ch in text.chars() {
                if ch == 'x' {
                    // original uses 'x' as a blank padding placeholder
                    cx += f.interval;
                    continue;
                }
                let mut w: Vec<u16> = ch.to_string().encode_utf16().collect();
                let rect = RectF { x: cx as f32, y: (y + f.offset_y) as f32, w: 0.0, h: 0.0 };
                GdipDrawString(self.g, w.as_mut_ptr(), w.len() as i32, font, &rect, self.fmt, brush);
                cx += f.interval;
            }
            GdipDeleteBrush(brush);
        }
    }

    /// Draw a whole string once at top-left (posX, posY) with default Near/Near alignment —
    /// the original's `A_10: true` branch used for `isLongStr` items (userDefine text).
    pub fn draw_text_block(&mut self, text: &str, f: &crate::theme::FontCfg, x: i32, y: i32, family: Option<&str>, max_w: Option<f32>) {
        let mut fidx = match family {
            Some(n) => self.family_index(n),
            None => 0,
        };
        if text.chars().any(|c| (c as u32) >= 0x2E80) {
            fidx = usize::MAX;
        }
        let family = fidx;
        let argb: u32 = ((f.color[3] as u32) << 24)
            | ((f.color[0] as u32) << 16)
            | ((f.color[1] as u32) << 8)
            | (f.color[2] as u32);
        let w: Vec<u16> = text.encode_utf16().collect();
        // auto-shrink: fit text into (screen width - x - 2)
        let avail = max_w.unwrap_or((self.w - x - 2).max(16) as f32).max(16.0);
        let mut sz = f.size.max(6);
        let mut font = unsafe { self.font(family, sz) };
        unsafe {
            loop {
                let layout = RectF { x: 0.0, y: 0.0, w: 2000.0, h: 200.0 };
                let mut bbox: RectF = std::mem::zeroed();
                GdipMeasureString(self.g, w.as_ptr(), w.len() as i32, font, &layout, self.fmt_near, &mut bbox, std::ptr::null_mut(), std::ptr::null_mut());
                if bbox.w <= avail || sz <= 6 {
                    break;
                }
                sz -= 1;
                font = self.font(family, sz);
            }
            let mut brush = std::ptr::null_mut();
            GdipCreateSolidFill(argb, &mut brush);
            let rect = RectF { x: x as f32, y: y as f32, w: 500.0, h: 100.0 };
            GdipDrawString(self.g, w.as_ptr(), w.len() as i32, font, &rect, self.fmt_near, brush);
            GdipDeleteBrush(brush);
        }
    }

    /// Composite the ARGB overlay onto the RGB565 canvas, then clear it.
    pub fn commit(&mut self, canvas: &mut crate::render::Canvas) {
        for i in 0..canvas.px.len() {
            let o = i * 4;
            if o + 3 >= self.buf.len() {
                break;
            }
            let a = self.buf[o + 3];
            if a > 0 {
                let x = (i % canvas.w) as i32;
                let y = (i / canvas.w) as i32;
                canvas.blend_px(x, y, [self.buf[o + 2], self.buf[o + 1], self.buf[o]], a);
            }
        }
        self.buf.iter_mut().for_each(|b| *b = 0);
    }
}


fn fonts_dir() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let d = exe.parent()?.join("fonts");
    if d.is_dir() {
        Some(d)
    } else {
        None
    }
}

/// Load every .ttf/.otf/.ttc from `<exe dir>/fonts` into the private collection.
/// Falls back to the two embedded fonts when the folder is missing or empty.
fn load_fonts(pfc: *mut c_void) -> (Vec<*mut c_void>, Vec<String>) {
    unsafe {
        let mut files: Vec<std::path::PathBuf> = Vec::new();
        if let Some(dir) = fonts_dir() {
            if let Ok(rd) = std::fs::read_dir(&dir) {
                for e in rd.flatten() {
                    let p = e.path();
                    let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase();
                    if ext == "ttf" || ext == "otf" || ext == "ttc" {
                        files.push(p);
                    }
                }
            }
        }
        files.sort();
        for p in &files {
            let w: Vec<u16> = p.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
            GdipPrivateAddFontFile(pfc, w.as_ptr());
        }
        if files.is_empty() {
            let f1 = include_bytes!("../assets/fonts/GeForce_Bold.ttf");
            let f2 = include_bytes!("../assets/fonts/Roboto_Regular_14.ttf");
            GdipPrivateAddMemoryFont(pfc, f1.as_ptr() as *const c_void, f1.len() as i32);
            GdipPrivateAddMemoryFont(pfc, f2.as_ptr() as *const c_void, f2.len() as i32);
        }
        let mut cnt = 0i32;
        GdipGetFontCollectionFamilyCount(pfc, &mut cnt);
        let n = cnt.clamp(0, 128) as usize;
        let mut fam_buf = vec![std::ptr::null_mut::<c_void>(); n.max(1)];
        let mut found = 0i32;
        GdipGetFontCollectionFamilyList(pfc, n as i32, fam_buf.as_mut_ptr(), &mut found);
        let mut fams = Vec::new();
        let mut names = Vec::new();
        for &fam in &fam_buf[..found.max(0) as usize] {
            let mut nb = [0u16; 128];
            GdipGetFamilyName(fam, nb.as_mut_ptr(), 0);
            let end = nb.iter().position(|&c| c == 0).unwrap_or(128);
            names.push(String::from_utf16_lossy(&nb[..end]));
            fams.push(fam);
        }
        (fams, names)
    }
}

/// List the font family names that `TextRender` would see (same source: fonts folder or embedded).
pub fn font_families() -> Vec<String> {
    unsafe {
        let input = GdiplusStartupInput { version: 1, callback: std::ptr::null(), no_bg_thread: 0, no_codecs: 0 };
        let mut token = 0usize;
        if GdiplusStartup(&mut token, &input, std::ptr::null_mut()) != 0 {
            return Vec::new();
        }
        let mut pfc = std::ptr::null_mut();
        if GdipNewPrivateFontCollection(&mut pfc) != 0 {
            return Vec::new();
        }
        let (fams, names) = load_fonts(pfc);
        GdipDeletePrivateFontCollection(&mut pfc);
        let _ = fams;
        names
    }
}

fn size_of(f: &crate::theme::FontCfg) -> i32 {
    f.size
}

impl Drop for TextRender {
    fn drop(&mut self) {
        unsafe {
            for (_, f) in self.fonts.drain() {
                GdipDeleteFont(f);
            }
            if !self.fmt.is_null() {
                GdipDeleteStringFormat(self.fmt);
            }
            if !self.fmt_near.is_null() {
                GdipDeleteStringFormat(self.fmt_near);
            }
            if !self.g.is_null() {
                GdipDeleteGraphics(self.g);
            }
            if !self.bmp.is_null() {
                GdipDisposeImage(self.bmp);
            }
        }
    }
}
