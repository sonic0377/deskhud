use crate::gditext::TextRender;
use crate::theme::Theme;
use std::collections::HashMap;
use std::path::Path;

pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u16>,
}

impl Canvas {
    pub fn new(w: usize, h: usize) -> Self {
        Canvas { w, h, px: vec![0; w * h] }
    }

    pub fn from_png(p: &Path) -> Result<Canvas, String> {
        let img = image::open(p).map_err(|e| format!("{}: {e}", p.display()))?.to_rgb8();
        let (w, h) = img.dimensions();
        let mut c = Canvas::new(w as usize, h as usize);
        for (i, px) in img.pixels().enumerate() {
            c.px[i] = rgb565(px[0], px[1], px[2]);
        }
        Ok(c)
    }

    /// Alpha-blend an RGBA PNG over this canvas at (0,0).
    pub fn overlay_png(&mut self, p: &Path) -> Result<(), String> {
        let img = image::open(p).map_err(|e| format!("{}: {e}", p.display()))?.to_rgba8();
        let (iw, ih) = img.dimensions();
        for (i, px) in img.pixels().enumerate() {
            let x = (i % iw as usize) as i32;
            let y = (i / iw as usize) as i32;
            if y >= self.h as i32 || x >= self.w as i32 {
                continue;
            }
            let a = px[3];
            if a == 0 {
                continue;
            }
            if a == 255 {
                self.px[y as usize * self.w + x as usize] = rgb565(px[0], px[1], px[2]);
            } else {
                self.blend_px(x, y, [px[0], px[1], px[2]], a);
            }
        }
        let _ = ih;
        Ok(())
    }

    pub fn blit(&mut self, src: &Canvas, dx: i32, dy: i32) {
        for y in 0..src.h {
            let ty = dy + y as i32;
            if ty < 0 || ty >= self.h as i32 {
                continue;
            }
            for x in 0..src.w {
                let tx = dx + x as i32;
                if tx < 0 || tx >= self.w as i32 {
                    continue;
                }
                self.px[ty as usize * self.w + tx as usize] = src.px[y * src.w + x];
            }
        }
    }

    pub fn blend_px(&mut self, x: i32, y: i32, rgb: [u8; 3], alpha: u8) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 || alpha == 0 {
            return;
        }
        let i = y as usize * self.w + x as usize;
        let bg = self.px[i];
        let (br, bg_, bb) = un565(bg);
        let a = alpha as u32;
        let r = (rgb[0] as u32 * a + br as u32 * (255 - a)) / 255;
        let g = (rgb[1] as u32 * a + bg_ as u32 * (255 - a)) / 255;
        let b = (rgb[2] as u32 * a + bb as u32 * (255 - a)) / 255;
        self.px[i] = rgb565(r as u8, g as u8, b as u8);
    }
}

pub fn rgb565(r: u8, g: u8, b: u8) -> u16 {
    (((r as u16) >> 3) << 11) | (((g as u16) >> 2) << 5) | ((b as u16) >> 3)
}

pub fn un565(c: u16) -> (u8, u8, u8) {
    let r = ((c >> 11) & 0x1F) as u8;
    let g = ((c >> 5) & 0x3F) as u8;
    let b = (c & 0x1F) as u8;
    (((r as u16 * 255) / 31) as u8, ((g as u16 * 255) / 63) as u8, ((b as u16 * 255) / 31) as u8)
}

/// Draw a StatuBar (barList item).
fn draw_bar(c: &mut Canvas, b: &crate::theme::TBar, value: &str, tr: &mut TextRender, dynamic_cur: Option<i32>) {
    if !b.item.enabled {
        return;
    }
    let len = b.length.max(0) as usize;
    let h = b.height.max(0) as usize;
    if len == 0 || h == 0 {
        return;
    }
    let cur_len = dynamic_cur.unwrap_or(b.cur_len).max(0).min(b.length) as usize;
    let front = b.front_data.as_deref().map(b64).unwrap_or_default();
    let front_col: Option<&Vec<u8>> = if front.len() >= h * 2 { Some(&front) } else { None };
    let back_cols: Vec<Vec<u8>> = b
        .back_img_data
        .as_ref()
        .map(|v| v.iter().map(|s| s.as_deref().map(b64).unwrap_or_default()).collect())
        .unwrap_or_default();
    for i in 0..len {
        let col: Option<&[u8]> = if i < cur_len {
            front_col.map(|v| v.as_slice())
        } else {
            back_cols.get(i).map(|v| v.as_slice())
        };
        if let Some(cc) = col {
            for y in 0..h {
                if y * 2 + 1 >= cc.len() {
                    break;
                }
                let px = u16::from_le_bytes([cc[y * 2], cc[y * 2 + 1]]);
                let tx = b.item.pos_x + i as i32;
                let ty = b.item.pos_y + y as i32;
                if tx >= 0 && ty >= 0 && (tx as usize) < c.w && (ty as usize) < c.h {
                    c.px[ty as usize * c.w + tx as usize] = px;
                }
            }
        }
    }
    if let Some(f) = &b.item.font {
        let t = value.trim_end();
        if !t.is_empty() {
            tr.draw_text(t, f, b.item.pos_x, b.item.pos_y, f.family.as_deref());
        }
    }
}

/// ArchBar: ring segments (3.6 deg each) drawn around (30 + archR/2, 30 + archR/2),
/// pixel coords shifted by -offsetX/-offsetY and placed at (posX, posY).
fn draw_arch(c: &mut Canvas, a: &crate::theme::TArch, pct: f32) {
    let r = a.arch_r as f32;
    let wdt = a.arch_width;
    if r <= 0.0 || wdt <= 0.0 {
        return;
    }
    let start_per = a.start_per as f32;
    let cx = 30.0 + r / 2.0;
    let cy = 30.0 + r / 2.0;
    let ro = r / 2.0 + wdt / 2.0;
    let ri = (r / 2.0 - wdt / 2.0).max(0.0);
    let ox = a.offset_x;
    let oy = a.offset_y;
    let front = rgb565(a.front_arch_color[0], a.front_arch_color[1], a.front_arch_color[2]);
    let back = rgb565(a.back_arch_color[0], a.back_arch_color[1], a.back_arch_color[2]);
    let y0 = (cy - ro).floor() as i32;
    let y1 = (cy + ro).ceil() as i32;
    let x0 = (cx - ro).floor() as i32;
    let x1 = (cx + ro).ceil() as i32;
    for yy in y0..=y1 {
        for xx in x0..=x1 {
            let dx = xx as f32 + 0.5 - cx;
            let dy = yy as f32 + 0.5 - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist < ri || dist > ro {
                continue;
            }
            let mut ang = dy.atan2(dx).to_degrees();
            if ang < 0.0 {
                ang += 360.0;
            }
            let rel = ((ang - start_per * 3.6) % 360.0 + 360.0) % 360.0;
            let p = (rel / 3.6).floor();
            let col = if p < pct { front } else { back };
            let tx = a.item.pos_x + (xx - ox);
            let ty = a.item.pos_y + (yy - oy);
            if tx >= 0 && ty >= 0 && (tx as usize) < c.w && (ty as usize) < c.h {
                c.px[ty as usize * c.w + tx as usize] = col;
            }
        }
    }
}

fn b64(s: &str) -> Vec<u8> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.decode(s).unwrap_or_default()
}

/// Compose a whole theme into a 480x320 / 320x480 RGB565 canvas.

/// Nearest blocking element to the right of a long-text item (other text items, bars, arches)
/// whose vertical band overlaps. Used as the auto-shrink width limit.
fn right_limit(th: &Theme, me_g: usize, me_i: usize, x: i32, y: i32, h: i32) -> i32 {
    let mut lim = i32::MAX;
    let y2 = y + h;
    let overlaps = |oy: i32, oh: i32| -> bool { oy < y2 && oy + oh.max(8) > y };
    for (gi, g) in th.group_list.iter().enumerate() {
        if !g.enabled {
            continue;
        }
        for (ii, it) in g.item_list.iter().enumerate() {
            if !it.enabled || (gi == me_g && ii == me_i) {
                continue;
            }
            let fs = it.font.as_ref().map(|f| f.size).unwrap_or(18);
            if it.pos_x > x && overlaps(it.pos_y, fs) {
                lim = lim.min(it.pos_x);
            }
        }
    }
    for b in &th.bar_list {
        if b.item.enabled && b.item.pos_x > x && overlaps(b.item.pos_y, b.height) {
            lim = lim.min(b.item.pos_x);
        }
    }
    for a in &th.arch_list {
        if a.item.enabled && a.item.pos_x > x && overlaps(a.item.pos_y, a.arch_r) {
            lim = lim.min(a.item.pos_x);
        }
    }
    lim
}

pub fn render_theme(
    th: &Theme,
    dir: &Path,
    tr: &mut TextRender,
    vals: &HashMap<String, String>,
) -> Result<Canvas, String> {
    let (w, h) = if th.is_lanscape { (480, 320) } else { (320, 480) };
    // Original: start from backImg (plain base), then alpha-blend osdImg on top
    // (_.cs:8857 new Bitmap(backImg) ... _.cs:8921 DrawImage(osdImg, 0, 0)).
    let base = [th.back_img.as_deref(), th.osd_img.as_deref()]
        .into_iter()
        .flatten()
        .find(|f| !f.is_empty());
    let mut c = match base {
        Some(f) => Canvas::from_png(&dir.join(f))?,
        None => Canvas::new(w, h),
    };
    if let Some(osd) = th.osd_img.as_deref() {
        if !osd.is_empty() && Some(osd) != th.back_img.as_deref() {
            c.overlay_png(&dir.join(osd))?;
        }
    }
    if c.w != w || c.h != h {
        let mut n = Canvas::new(w, h);
        n.blit(&c, 0, 0);
        c = n;
    }

    for (gi, g) in th.group_list.iter().enumerate() {
        if !g.enabled {
            continue;
        }
        if let Some(bg) = g.back_img.as_deref() {
            if !bg.is_empty() {
                if let Ok(gc) = Canvas::from_png(&dir.join(bg)) {
                    c.blit(&gc, g.base_x, g.base_y);
                }
            }
        }
        for (ii, it) in g.item_list.iter().enumerate() {
            if !it.enabled {
                continue;
            }
            let txt = if it.item_name.starts_with("userDefine") {
                it.value_str.as_deref().unwrap_or("")
            } else {
                vals.get(&it.item_name).map(|s| s.as_str()).unwrap_or("")
            };
            if txt.is_empty() {
                continue;
            }
            let padded = if it.str_len > 0 && txt.chars().count() < it.str_len as usize {
                format!("{}{}", "x".repeat(it.str_len as usize - txt.chars().count()), txt)
            } else {
                txt.to_string()
            };
            if let Some(f) = &it.font {
                let fam = f.family.as_deref();
                if it.is_long_str {
                    let lim = right_limit(th, gi, ii, it.pos_x, it.pos_y, f.size);
                    let max_w = match lim {
                        l if l == i32::MAX => None,
                        l => Some((l - it.pos_x - 2).max(16) as f32),
                    };
                    tr.draw_text_block(txt, f, it.pos_x, it.pos_y, fam, max_w);
                } else {
                    tr.draw_text(&padded, f, it.pos_x, it.pos_y, fam);
                }
            }
        }
    }

    tr.commit(&mut c);

    for b in &th.bar_list {
        if b.item.enabled {
            let v = vals.get(&b.item.item_name).cloned().unwrap_or_default();
            let dyn_cur = v
                .trim()
                .parse::<f32>()
                .ok()
                .map(|pct| (pct * 0.01 * b.length as f32) as i32);
            draw_bar(&mut c, b, &v, tr, dyn_cur);
        }
    }
    tr.commit(&mut c);

    // draw arches in reverse list order: later-listed rings sit on top
    for a in th.arch_list.iter().rev() {
        if !a.item.enabled {
            continue;
        }
        let pct = vals
            .get(&a.item.item_name)
            .and_then(|v| v.trim().parse::<f32>().ok())
            .unwrap_or(0.0)
            .clamp(0.0, 100.0);
        draw_arch(&mut c, a, pct);
    }

    Ok(c)
}
