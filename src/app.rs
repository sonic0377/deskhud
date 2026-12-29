use crate::config::AppConfig;
use chrono::Datelike;
use crate::device::Device;
use crate::gditext::TextRender;
use crate::render::{self, Canvas};
use crate::sensors::Sensors;
use crate::theme::Theme;
use std::collections::HashMap;
use std::path::Path;


/// Append a line to deskhud.log next to the exe (the app has no console).
pub fn dlog(msg: &str) {
    if let Some(lg) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("deskhub.log"))) {
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(lg) {
            use std::io::Write;
            let ts = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
            let _ = writeln!(f, "[{ts}] {msg}");
        }
    }
}

pub fn build_values(s: &Sensors, cfg: &AppConfig) -> HashMap<String, String> {
    let mut m = HashMap::new();
    // optional Fahrenheit display
    let ft = |c: f32| -> f32 { if cfg.fah_temp { c * 9.0 / 5.0 + 32.0 } else { c } };
    m.insert("GpuTemp".to_string(), format!("{:.0}", ft(s.gpu.temp_edge_c)));
    m.insert(
        "GpuHotspot".to_string(),
        if s.gpu.temp_hotspot_c > 0.0 { format!("{:.0}", ft(s.gpu.temp_hotspot_c)) } else { "--".into() },
    );
    m.insert(
        "GpuMemTemp".to_string(),
        if s.gpu.temp_mem_c > 0.0 { format!("{:.0}", ft(s.gpu.temp_mem_c)) } else { "--".into() },
    );
    m.insert("GpuLoad".to_string(), format!("{:.0}", s.gpu.gfx_activity_pct));
    m.insert("GpuFan".to_string(), format!("{:.0}", s.gpu.fan_rpm));
    m.insert("GpuPower".to_string(), format!("{:.0}", s.gpu.board_power_w));
    m.insert("GpuFreq".to_string(), format!("{:.0}", s.gpu.gfx_clk_mhz));
    let vram_pct = if s.gpu.vram_total_mb > 0.0 {
        s.gpu.vram_used_mb / s.gpu.vram_total_mb * 100.0
    } else {
        0.0
    };
    m.insert("GpuRamLoad".to_string(), format!("{:.0}", vram_pct));
    m.insert("GpuRam".to_string(), format!("{:.1}G", s.gpu.vram_used_mb / 1024.0));
    m.insert("CpuLoad".to_string(), format!("{:.0}", s.cpu_load));
    m.insert("CpuFreq".to_string(), format!("{:.1}", s.cpu_freq_mhz / 1000.0));
    m.insert("CpuTemp".to_string(), s.cpu_temp.map(|v| format!("{:.0}", ft(v))).unwrap_or_else(|| "--".into()));
    m.insert("CpuPower".to_string(), s.cpu_power.map(|v| format!("{:.0}", v)).unwrap_or_else(|| "---".into()));
    m.insert("CpuFan".to_string(), s.cpu_fan.map(|v| format!("{:.0}", v)).unwrap_or_else(|| "-----".into()));
    m.insert("RamLoad".to_string(), format!("{:.0}", s.ram_load));
    m.insert("RamValue".to_string(), format!("{:.1}G", s.ram_used_gb));
    m.insert("HDDLoad".to_string(), format!("{:.0}", s.hdd_load));
    m.insert("HDDTemp".to_string(), s.hdd_temp.map(|v| format!("{:.0}", ft(v))).unwrap_or_else(|| "--".into()));
    m.insert("Volume".to_string(), format!("{:.0}", s.volume_pct));
    m.insert("VulomeLoad".to_string(), format!("{:.0}", s.volume_pct));
    // speeds in MB/s; two decimals below 1 MB/s so idle upload traffic is visible
    let bits_mode = cfg.net_unit_mode == "bits";
    let spd = |bps: f64| -> String {
        if bits_mode {
            // decimal megabits per second
            let v = bps * 8.0 / 1_000_000.0;
            if v < 1.0 { format!("{:.2}", v) } else { format!("{:.1}", v) }
        } else {
            // MiB/s (bytes, 1024-based)
            let v = bps / 1048576.0;
            if v < 1.0 { format!("{:.2}", v) } else { format!("{:.1}", v) }
        }
    };
    m.insert("InternetUp".to_string(), spd(s.net_up_bps));
    m.insert("InternetDown".to_string(), spd(s.net_down_bps));
    let now = chrono::Local::now();
    m.insert(
        "Time".to_string(),
        if cfg.time_12h { now.format("%I:%M").to_string() } else { now.format("%H:%M").to_string() },
    );
    let wd_name = ["星期一", "星期二", "星期三", "星期四", "星期五", "星期六", "星期日"][now.weekday().num_days_from_monday() as usize];
    m.insert("Weekday".to_string(), wd_name.to_string());
    m.insert("Weather".to_string(), crate::weather::value());
    m.insert("WeatherIcon".to_string(), crate::weather::code().to_string());
    m.insert("Date".to_string(), format!("{}/{}/{}", now.year(), now.month(), now.day()));
    let _ = cfg;
    m
}

/// Auto-detect the screen's COM port: VID 1A86 / PID 5722 (USB35INCH) first, then any USB serial.
pub fn detect_port() -> Option<String> {
    let ports = serialport::available_ports().ok()?;
    for p in &ports {
        if let serialport::SerialPortType::UsbPort(i) = &p.port_type {
            if i.vid == 0x1a86 && i.pid == 0x5722 {
                return Some(p.port_name.clone());
            }
        }
    }
    for p in &ports {
        if matches!(p.port_type, serialport::SerialPortType::UsbPort(_)) {
            return Some(p.port_name.clone());
        }
    }
    ports.first().map(|p| p.port_name.clone())
}

pub struct App {
    pub cfg: AppConfig,
    pub theme: Theme,
    pub theme_dir: std::path::PathBuf,
    pub tr: TextRender,
    pub sensors: Sensors,
    pub dev: Device,
    pub port: String,
    pub cfg_path: std::path::PathBuf,
    pub themes_dir: std::path::PathBuf,
}

impl App {
    pub fn start(cfg_path: &Path, themes_dir: &Path, com: Option<&str>) -> Result<App, String> {
        let cfg = AppConfig::load(cfg_path)?;
        crate::weather::set_location(cfg.weather_lat, cfg.weather_lon);
        let idx_s = std::fs::read_to_string(themes_dir.join("index.json")).map_err(|e| e.to_string())?;
        let idx: Vec<String> = serde_json::from_str(idx_s.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
        let ti = cfg.theme_index.max(0) as usize;
        let name = idx.get(ti.min(idx.len().saturating_sub(1))).cloned().ok_or("empty theme index")?;
        let theme_dir = themes_dir.join(&name);
        let theme = Theme::load(&theme_dir.join("theme.json"))?;
        let (tw, thh) = if theme.is_lanscape { (480usize, 320usize) } else { (320usize, 480usize) };
        let tr = TextRender::new(tw, thh)?;
        let mut sensors = Sensors::new();
        sensors.apply_cfg(&cfg);
        let port = match com {
            Some(p) if !p.is_empty() && p != "auto" => p.to_string(),
            _ if !cfg.port.is_empty() => cfg.port.clone(),
            _ => detect_port().unwrap_or_else(|| "COM3".to_string()),
        };
        let dev = Device::open(&port)?;
        Ok(App { cfg, theme, theme_dir, tr, sensors, dev, port, cfg_path: cfg_path.to_path_buf(), themes_dir: themes_dir.to_path_buf() })
    }

    pub fn init_screen(&mut self) -> Result<(), String> {
        let (mut rot, mut w, mut h) = if self.theme.is_lanscape { (2u16, 480u16, 320u16) } else { (0u16, 320u16, 480u16) };
        let r = (self.cfg.rotation & 3) as u16;
        if r != 0 {
            rot = r;
            if r >= 2 {
                std::mem::swap(&mut w, &mut h);
            }
        }
        self.dev.set_brightness(0)?;
        self.dev.cmd(crate::proto::CMD_109, 0, 0, 0, 0)?;
        std::thread::sleep(std::time::Duration::from_millis(100));
        self.dev.set_mirror(self.cfg.mirror_mode)?;
        self.dev.set_rotation(rot, w, h)?;
        std::thread::sleep(std::time::Duration::from_millis(500));
        self.dev.set_brightness(self.cfg.blk_value.max(0).min(255) as u16)?;
        std::thread::sleep(std::time::Duration::from_millis(200));
        Ok(())
    }

    fn reconnect(&mut self) {
        dlog(&format!("send failed -> reconnecting to {}", self.port));
        loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            if let Ok(d) = Device::open(&self.port) {
                self.dev = d;
                if self.init_screen().is_ok() {
                    dlog("reconnected");
                    return;
                }
            }
        }
    }

    pub fn reload(&mut self) -> Result<(), String> {
        let cfg = AppConfig::load(&self.cfg_path)?;
        crate::weather::set_location(cfg.weather_lat, cfg.weather_lon);
        let idx_s = std::fs::read_to_string(self.themes_dir.join("index.json")).map_err(|e| e.to_string())?;
        let idx: Vec<String> = serde_json::from_str(idx_s.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
        let ti = cfg.theme_index.max(0) as usize;
        let name = idx.get(ti.min(idx.len().saturating_sub(1))).cloned().ok_or("empty theme index")?;
        let theme_dir = self.themes_dir.join(&name);
        let theme = Theme::load(&theme_dir.join("theme.json"))?;
        let (tw, thh) = if theme.is_lanscape { (480usize, 320usize) } else { (320usize, 480usize) };
        let tr = TextRender::new(tw, thh)?;
        self.sensors.apply_cfg(&cfg);
        self.cfg = cfg;
        self.theme = theme;
        self.theme_dir = theme_dir;
        self.tr = tr;
        self.init_screen()?;
        Ok(())
    }

    pub fn run_forever(&mut self) -> ! {
        let mut prev: Option<Canvas> = None;
        let mut halted = false;
        let mut halted_at: Option<std::time::Instant> = None;
        let mut last_keepalive = std::time::Instant::now();
        loop {
            if halted {
                // WM_QUERYENDSESSION can arrive without the session actually ending
                // (another app blocks shutdown, screen lock quirks, ...). If no
                // WM_ENDSESSION follows within a few seconds, restore the screen.
                if let Some(t) = halted_at {
                    if t.elapsed() >= std::time::Duration::from_secs(6) && !crate::tray::session_ending() {
                        if let Err(e) = self.reload() {
                            dlog(&format!("resume after query-endsession failed: {e}"));
                        }
                        prev = None;
                        halted = false;
                        halted_at = None;
                        dlog("resumed after spurious WM_QUERYENDSESSION");
                        continue;
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(200));
                continue;
            }
            if crate::tray::take_off_request() {
                // Windows session ending: blank the panel like the original's SessionEnding
                // handler does: brightness 255 (dark) + cmds 108 / 103.
                let _ = self.dev.set_brightness(255);
                let _ = self.dev.cmd(103, 0, 0, 0, 0); // TO_BLACK
                let _ = self.dev.cmd(108, 0, 0, 0, 0); // SCREEN_OFF (0x6C) last
                if let Some(lg) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("off_log.txt"))) {
                    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(lg) {
                        use std::io::Write;
                        let _ = writeln!(f, "blanked");
                    }
                }
                crate::tray::off_done();
                halted = true;
                halted_at = Some(std::time::Instant::now());
                continue;
            }
            if crate::settings::take_reload() {
                if let Err(e) = self.reload() {
                    dlog(&format!("reload failed: {e}"));
                }
                prev = None;
            }
            // heartbeat: re-assert screen-on + brightness every 30 s so a panel-side
            // sleep / blank (no traffic for a while) cannot leave the screen dark
            if last_keepalive.elapsed() >= std::time::Duration::from_secs(30) {
                last_keepalive = std::time::Instant::now();
                let ka = self
                    .dev
                    .cmd(crate::proto::CMD_109, 0, 0, 0, 0)
                    .and_then(|_| self.dev.set_brightness(self.cfg.blk_value.max(0).min(255) as u16));
                if let Err(e) = ka {
                    dlog(&format!("keepalive failed: {e} -> reconnect"));
                    self.reconnect();
                    prev = None;
                    continue;
                }
            }
            self.sensors.update();
            let vals = build_values(&self.sensors, &self.cfg);
            let cur = match render::render_theme(&self.theme, &self.theme_dir, &mut self.tr, &vals) {
                Ok(c) => c,
                Err(e) => {
                    dlog(&format!("render error: {e}"));
                    std::thread::sleep(std::time::Duration::from_millis(1000));
                    continue;
                }
            };
            if let Err(e) = send_diff(&mut self.dev, prev.as_ref(), &cur) {
                dlog(&format!("send error: {e}"));
                prev = None;
                self.reconnect();
                continue;
            }
            prev = Some(cur);
            std::thread::sleep(std::time::Duration::from_millis(1000));
        }
    }
}

/// Send only the rows that changed (one rect per contiguous changed band).
pub fn send_diff(dev: &mut Device, prev: Option<&Canvas>, cur: &Canvas) -> Result<(), String> {
    let w = cur.w;
    let h = cur.h;
    let mut y = 0usize;
    while y < h {
        // skip unchanged rows
        let mut row_changed = false;
        if let Some(p) = prev {
            for x in 0..w {
                if p.px[y * w + x] != cur.px[y * w + x] {
                    row_changed = true;
                    break;
                }
            }
        } else {
            row_changed = true;
        }
        if !row_changed {
            y += 1;
            continue;
        }
        // start band
        let y0 = y;
        let mut y1 = y;
        while y1 + 1 < h {
            let mut changed = false;
            if let Some(p) = prev {
                for x in 0..w {
                    if p.px[(y1 + 1) * w + x] != cur.px[(y1 + 1) * w + x] {
                        changed = true;
                        break;
                    }
                }
            } else {
                changed = true;
            }
            if !changed {
                break;
            }
            y1 += 1;
        }
        // x range in band
        let mut x0 = w;
        let mut x1 = 0usize;
        let mut any = false;
        for yy in y0..=y1 {
            for x in 0..w {
                let ch = match prev {
                    Some(p) => p.px[yy * w + x] != cur.px[yy * w + x],
                    None => true,
                };
                if ch {
                    any = true;
                    if x < x0 {
                        x0 = x;
                    }
                    if x > x1 {
                        x1 = x;
                    }
                }
            }
        }
        if any && x1 >= x0 {
            let rw = x1 - x0 + 1;
            let rh = y1 - y0 + 1;
            let mut buf = Vec::with_capacity(rw * rh * 2);
            for yy in y0..=y1 {
                for x in x0..=x1 {
                    buf.extend_from_slice(&cur.px[yy * w + x].to_le_bytes());
                }
            }
            dev.send_image(x0 as u16, y0 as u16, rw as u16, rh as u16, &buf)?;
        }
        y = y1 + 1;
    }
    Ok(())
}
