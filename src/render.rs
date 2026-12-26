use crate::gditext::TextRender;
use crate::theme::Theme;
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::{Mutex, OnceLock};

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


fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let (r, g, b) = (r / 255.0, g / 255.0, b / 255.0);
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    let d = mx - mn;
    let h = if d == 0.0 {
        0.0
    } else if mx == r {
        ((g - b) / d).rem_euclid(6.0) / 6.0
    } else if mx == g {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    let s = if mx == 0.0 { 0.0 } else { d / mx };
    (h, s, mx)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (u8, u8, u8) {
    let h6 = (h.rem_euclid(1.0)) * 6.0;
    let i = h6.floor() as i32;
    let f = h6 - i as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    let (r, g, b) = match i % 6 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    ((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8)
}

/// Draw a bar whose colours are derived from the pixels currently under it:
/// unfilled = transparent (background shows through) with a 1px frame, filled = accent.
fn draw_bar_auto(c: &mut Canvas, b: &crate::theme::TBar, cur_len: usize) {
    let (len, h) = (b.length.max(0) as usize, b.height.max(0) as usize);
    if len == 0 || h == 0 {
        return;
    }
    let (x0, y0) = (b.item.pos_x, b.item.pos_y);
    let (mut sr, mut sg, mut sb, mut n) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for yy in 0..h {
        for xx in 0..len {
            let tx = x0 + xx as i32;
            let ty = y0 + yy as i32;
            if tx >= 0 && ty >= 0 && (tx as usize) < c.w && (ty as usize) < c.h {
                let (r, g, bl) = un565(c.px[ty as usize * c.w + tx as usize]);
                sr += r as f32;
                sg += g as f32;
                sb += bl as f32;
                n += 1.0;
            }
        }
    }
    let (r, g, bl) = if n > 0.0 { (sr / n, sg / n, sb / n) } else { (0.0, 0.0, 0.0) };
    let (mut hue, mut sat, mut val) = rgb_to_hsv(r, g, bl);
    if sat < 0.08 {
        hue = 0.47; // neutral background -> teal accent
        sat = 0.85;
    } else {
        sat = (sat + 0.25).min(1.0);
    }
    val = val.max(0.80);
    let (fr, fg, fb) = hsv_to_rgb(hue, sat, val);
    let (br, bgc, bb) = hsv_to_rgb(hue, (sat * 0.9).min(1.0), (val * 0.55).max(0.28));
    let fill = rgb565(fr, fg, fb);
    let border = rgb565(br, bgc, bb);
    for i in 0..cur_len.min(len) {
        for j in 0..h {
            let tx = x0 + i as i32;
            let ty = y0 + j as i32;
            if tx >= 0 && ty >= 0 && (tx as usize) < c.w && (ty as usize) < c.h {
                c.px[ty as usize * c.w + tx as usize] = fill;
            }
        }
    }
    // 1px frame around the whole track
    for i in 0..len {
        for j in [0i32, h as i32 - 1] {
            let tx = x0 + i as i32;
            let ty = y0 + j;
            if tx >= 0 && ty >= 0 && (tx as usize) < c.w && (ty as usize) < c.h {
                c.px[ty as usize * c.w + tx as usize] = border;
            }
        }
    }
    for j in 0..h {
        for i in [0i32, len as i32 - 1] {
            let tx = x0 + i;
            let ty = y0 + j as i32;
            if tx >= 0 && ty >= 0 && (tx as usize) < c.w && (ty as usize) < c.h {
                c.px[ty as usize * c.w + tx as usize] = border;
            }
        }
    }
}

/// Draw a StatuBar (barList item).
/// Vertical level meter: track = backColor, filled bottom-up = frontColor.
fn draw_bar_vertical(c: &mut Canvas, b: &crate::theme::TBar, pct: f32) {
    let (w, len) = (b.height.max(0) as usize, b.length.max(0) as usize);
    if w == 0 || len == 0 {
        return;
    }
    let (x0, y0) = (b.item.pos_x, b.item.pos_y);
    let track = rgb565(b.back_color[0], b.back_color[1], b.back_color[2]);
    let fill = rgb565(b.front_color[0], b.front_color[1], b.front_color[2]);
    let rows = ((pct.clamp(0.0, 100.0) / 100.0) * len as f32).round() as usize;
    for j in 0..len {
        let ty = y0 + j as i32;
        if ty < 0 || ty >= c.h as i32 {
            continue;
        }
        let filled = j >= len - rows;
        for i in 0..w {
            let tx = x0 + i as i32;
            if tx < 0 || tx >= c.w as i32 {
                continue;
            }
            if filled {
                c.px[ty as usize * c.w + tx as usize] = fill;
            } else if b.back_color[3] > 0 {
                c.px[ty as usize * c.w + tx as usize] = track;
            }
        }
    }
}

fn draw_bar(c: &mut Canvas, b: &crate::theme::TBar, value: &str, tr: &mut TextRender, dynamic_cur: Option<i32>) {
    if b.vertical {
        let pct = value.trim().parse::<f32>().unwrap_or(0.0);
        draw_bar_vertical(c, b, pct);
        if let Some(f) = &b.item.font {
            let t = value.trim_end();
            if !t.is_empty() {
                tr.draw_text(t, f, b.item.pos_x, b.item.pos_y, f.family.as_deref());
            }
        }
        return;
    }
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
    if b.auto_color {
        draw_bar_auto(c, b, cur_len);
        if let Some(f) = &b.item.font {
            let t = value.trim_end();
            if !t.is_empty() {
                tr.draw_text(t, f, b.item.pos_x, b.item.pos_y, f.family.as_deref());
            }
        }
        return;
    }
    for i in 0..len {
        let col: Option<&[u8]> = if i < cur_len {
            front_col.map(|v| v.as_slice())
        } else if back_cols.is_empty() {
            None
        } else {
            // resample the track texture when the bar length was edited
            let bi = if back_cols.len() == len { i } else { i * back_cols.len() / len };
            back_cols.get(bi).map(|v| v.as_slice())
        };
        if let Some(cc) = col {
            let src_rows = cc.len() / 2;
            if src_rows == 0 {
                continue;
            }
            for y in 0..h {
                let sy = if src_rows == h { y } else { y * src_rows / h };
                let px = u16::from_le_bytes([cc[sy * 2], cc[sy * 2 + 1]]);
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
            let sweep = if a.sweep_per > 0 { a.sweep_per as f32 } else { 100.0 };
            if p > sweep {
                continue;
            }
            let col = if p < pct * sweep / 100.0 { front } else { back };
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


fn graph_hist() -> &'static Mutex<HashMap<String, VecDeque<f32>>> {
    static H: OnceLock<Mutex<HashMap<String, VecDeque<f32>>>> = OnceLock::new();
    H.get_or_init(|| Mutex::new(HashMap::new()))
}

fn fill_rect(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, col: u16) {
    for yy in y..y + h {
        if yy < 0 || yy >= c.h as i32 {
            continue;
        }
        for xx in x..x + w {
            if xx < 0 || xx >= c.w as i32 {
                continue;
            }
            c.px[yy as usize * c.w + xx as usize] = col;
        }
    }
}

fn draw_line(c: &mut Canvas, x0: i32, y0: i32, x1: i32, y1: i32, width: i32, col: u16) {
    let dx = (x1 - x0).abs();
    let dy = -(y1 - y0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    let (mut x, mut y) = (x0, y0);
    let r = width / 2;
    loop {
        for oy in -r..=r {
            for ox in -r..=r {
                let (px, py) = (x + ox, y + oy);
                if px >= 0 && py >= 0 && (px as usize) < c.w && (py as usize) < c.h {
                    c.px[py as usize * c.w + px as usize] = col;
                }
            }
        }
        if x == x1 && y == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
}

/// Draw the theme's `graphList` history line graphs (values come from `vals`, one sample per render).
fn draw_graphs(c: &mut Canvas, th: &Theme, vals: &HashMap<String, String>) {
    if th.graph_list.is_empty() {
        return;
    }
    {
        let mut h = graph_hist().lock().unwrap();
        for g in &th.graph_list {
            if !g.enabled {
                continue;
            }
            if let Some(v) = vals.get(&g.item_name).and_then(|s| s.trim().parse::<f32>().ok()) {
                let cap = g.samples.max(2) as usize;
                let e = h.entry(g.item_name.clone()).or_default();
                while e.len() >= cap {
                    e.pop_front();
                }
                e.push_back(v);
            }
        }
    }
    let h = graph_hist().lock().unwrap();
    for g in &th.graph_list {
        if !g.enabled || g.width < 2 || g.height < 2 {
            continue;
        }
        if g.back_color[3] != 0 {
            fill_rect(c, g.pos_x, g.pos_y, g.width, g.height, rgb565(g.back_color[0], g.back_color[1], g.back_color[2]));
        }
        let Some(series) = h.get(&g.item_name) else { continue };
        let n = series.len().min(g.width as usize);
        if n < 2 {
            continue;
        }
        let maxv = if g.max_value > 0.0 { g.max_value } else { 100.0 };
        let col = rgb565(g.color[0], g.color[1], g.color[2]);
        let lw = g.line_width.max(1);
        let step = (g.width - 1) as f32 / (n - 1) as f32;
        let mut prev: Option<(i32, i32)> = None;
        for (i, v) in series.iter().rev().take(n).enumerate() {
            let vv = v.clamp(0.0, maxv);
            let px = g.pos_x + g.width - 1 - (i as f32 * step) as i32;
            let py = g.pos_y + g.height - 1 - (vv / maxv * (g.height - 1) as f32) as i32;
            if let Some((ox, oy)) = prev {
                draw_line(c, ox, oy, px, py, lw, col);
            }
            prev = Some((px, py));
        }
    }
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

    draw_graphs(&mut c, th, vals);
    Ok(c)
}
