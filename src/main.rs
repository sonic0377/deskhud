#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod adl;
mod app;
mod config;
mod device;
mod editor;
mod gditext;
mod hwinfo;
mod hwrun;
mod hwshm;
mod nvml;
mod proto;
mod render;
mod sensors;
mod settings;
mod sim;
mod theme;
mod tray;
mod weather;

use device::Device;
use std::collections::HashMap;
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(|s| s.as_str()) {
        Some("hwtime") => {
            let t0 = std::time::Instant::now();
            if let Ok(h) = hwinfo::Hwinfo::open(&hwinfo::default_dll_path()) {
                println!("open {} ms", t0.elapsed().as_millis());
                for i in 0..3 {
                    let t = std::time::Instant::now();
                    let rs = h.scan();
                    println!("scan{} {} ms, {} readings", i, t.elapsed().as_millis(), rs.len());
                }
            }
        }
        Some("hwpow") => {
            if let Ok(h) = hwinfo::Hwinfo::open(&hwinfo::default_dll_path()) {
                for d in 0..h.device_count().min(32) {
                    h.select(d);
                    for kind in ["temp", "clock", "usage", "power"] {
                        for (j, name, val) in h.probe_kind(kind, d, 64) {
                            if name.to_ascii_lowercase().contains("gpu") || kind == "power" {
                                println!("dev{} {} j{} [{}] = {:.2}", d, kind, j, name, val);
                            }
                        }
                    }
                }
            }
        }
        Some("hwinfo") => {
            match hwinfo::Hwinfo::open(&hwinfo::default_dll_path()) {
                Ok(h) => {
                    println!("devices: {}", h.device_count());
                    for r in h.scan() {
                        println!("{} | {} | {} = {}", r.dev, r.kind, r.name, r.value);
                    }
                }
                Err(e) => println!("err: {e}"),
            }
        }
        Some("fonts") => {
            for n in gditext::font_families() {
                println!("font: [{n}]");
            }
        }
        Some("weather") => match weather::fetch_now() {
            Ok(s) => println!("[{}]", s),
            Err(e) => println!("err: {e}"),
        },
        Some("gpuprobe") => {
            if let Ok(a) = adl::Adl::new() {
                for i in 0..24 {
                    if let Some(d) = a.query(0) {
                        let m = adl::GpuMetrics::from_pmlog(&d);
                        let act_sup = d.sensors[adl::S_ACTIVITY_GFX].supported;
                        let clk_sup = d.sensors[adl::S_CLK_GFXCLK].supported;
                        println!("{:2} clk={:6} (sup {}) act={:3} (sup {}) pwr={:5}", i, m.gfx_clk_mhz, clk_sup, m.gfx_activity_pct, act_sup, m.board_power_w);
                    } else {
                        println!("{i} query None");
                    }
                    std::thread::sleep(std::time::Duration::from_millis(250));
                }
            }
        }
        Some("editor") => {
            let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())).unwrap_or_else(|| std::path::PathBuf::from("."));
            editor::show(exe_dir.join("config.json"));
            loop {
                std::thread::sleep(std::time::Duration::from_secs(60));
            }
        }
        Some("raw") => {
            let port = app::detect_port().unwrap_or_else(|| "COM3".to_string());
            println!("port {port}");
            match device::Device::open(&port) {
                Ok(mut d) => {
                    std::thread::sleep(std::time::Duration::from_millis(1500));
                    let mut skip = 2;
                    if args.get(2).map(|x| x == "init").unwrap_or(false) {
                        let _ = d.set_brightness(0);
                        let _ = d.cmd(110, 0, 0, 0, 0);
                        let _ = d.cmd(109, 0, 0, 0, 0);
                        std::thread::sleep(std::time::Duration::from_millis(150));
                        let _ = d.set_mirror(false);
                        let _ = d.set_rotation(2, 480, 320);
                        std::thread::sleep(std::time::Duration::from_millis(500));
                        println!("init sent");
                        skip = 3;
                    }
                    for tok in args.iter().skip(skip) {
                        let (c, v) = match tok.split_once(':') {
                            Some((a, b)) => (a.parse::<u16>().ok(), b.parse::<u16>().unwrap_or(0)),
                            None => (tok.parse::<u16>().ok(), 0),
                        };
                        if let Some(c) = c {
                            for _ in 0..5 {
                                match d.cmd(c as u8, v, 0, 0, 0) {
                                    Ok(_) => {}
                                    Err(e) => println!("err {c}: {e}"),
                                }
                                std::thread::sleep(std::time::Duration::from_millis(120));
                            }
                            println!("sent {c} val {v} x5");
                        }
                    }
                }
                Err(e) => println!("open {port} failed: {e}"),
            }
        }
        Some("gpu") => match adl::Adl::new() {
            Ok(a) => {
                println!("adapters: {:?}", a.adapter_count());
                match a.query(0) {
                    Some(d) => {
                        let m = adl::GpuMetrics::from_pmlog(&d);
                        println!("{m:#?}");
                    }
                    None => println!("query failed"),
                }
            }
            Err(e) => println!("ADL init failed: {e}"),
        },
        Some("screen-test") => {
            let port = args.get(2).map(|s| s.as_str()).unwrap_or("COM3");
            match screen_test(port) {
                Ok(()) => println!("screen-test: done"),
                Err(e) => println!("screen-test failed: {e}"),
            }
        }
        Some("preview") => {
            let dir = args.get(2).cloned().unwrap_or_default();
            let out = args.get(3).cloned().unwrap_or_else(|| "preview.ppm".to_string());
            preview_theme(&dir, &out);
        }
        Some("srclist") => {
            let h1 = crate::hwinfo::Hwinfo::open(&crate::hwinfo::default_dll_path());
            let mut rs1 = Vec::new();
            if let Ok(h) = &h1 {
                rs1 = h.scan();
                for r in rs1.iter().filter(|r| r.kind == "fan") { println!("1: {} | [{}] = {}", r.dev, r.name, r.value); }
            }
            println!("--- second instance ---");
            if let Ok(h2) = crate::hwinfo::Hwinfo::open(&crate::hwinfo::default_dll_path()) {
                let rs2 = h2.scan();
                for r in rs2.iter().filter(|r| r.kind == "fan") { println!("2: {} | [{}] = {}", r.dev, r.name, r.value); }
                for r in rs2.iter().filter(|r| r.kind == "temp" && r.dev.contains("CPU")) { println!("2t: [{}] = {}", r.name, r.value); }
            }
            if let Ok(h) = &h1 {
                let rs3 = h.scan();
                println!("--- after second: first instance ---");
                for r in rs3.iter().filter(|r| r.kind == "fan") { println!("3: {} | [{}] = {}", r.dev, r.name, r.value); }
            }
            println!("--- nets ---");
            for n in crate::sensors::net_interfaces() { println!("[{}]", n); }
        }
        Some("sensors") => {
            let mut s = sensors::Sensors::new();
            s.update();
            std::thread::sleep(std::time::Duration::from_millis(1000));
            s.update();
            println!("cpu_load {:.1}  cpu_freq {:.0} MHz", s.cpu_load, s.cpu_freq_mhz);
            println!("cpu_temp {:?}  cpu_power {:?}  cpu_fan {:?}", s.cpu_temp, s.cpu_power, s.cpu_fan);
            println!("ram_load {:.0}%  ram {:.1}/{:.1} GB", s.ram_load, s.ram_used_gb, s.ram_total_gb);
            println!("gpu {:?}", s.gpu);
            println!("hdd_temp {:?}", s.hdd_temp);
            println!("volume {:.0}%  hdd_load {:.0}%", s.volume_pct, s.hdd_load);
            println!("net [{}] down {:.2} MB/s  up {:.2} MB/s", s.net_if, s.net_down_bps / 1048576.0, s.net_up_bps / 1048576.0);
        }
        Some("run") | None => {
            let exe_dir = std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                .unwrap_or_else(|| std::path::PathBuf::from("."));
            let cfg = args.get(2).map(|s| s.to_string()).unwrap_or_else(|| exe_dir.join("config.json").to_string_lossy().to_string());
            let themes = args.get(3).map(|s| s.to_string()).unwrap_or_else(|| exe_dir.join("themes").to_string_lossy().to_string());
            let port = args.get(4).map(|s| s.to_string()).unwrap_or_default();
            match run(&cfg, &themes, &port) {
                Ok(()) => {}
                Err(e) => println!("run failed: {e}"),
            }
        }
        Some("sim") => {
            let exe_dir = std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                .unwrap_or_else(|| std::path::PathBuf::from("."));
            let cfg = args.get(2).map(|s| s.to_string()).unwrap_or_else(|| exe_dir.join("config.json").to_string_lossy().to_string());
            let themes = args.get(3).map(|s| s.to_string()).unwrap_or_else(|| exe_dir.join("themes").to_string_lossy().to_string());
            let only = args.get(4).map(|s| s.as_str());
            if let Err(e) = sim::run(std::path::Path::new(&cfg), std::path::Path::new(&themes), only) {
                println!("sim failed: {e}");
            }
        }
        Some("render-test") => {
            let theme_dir = args.get(2).map(|s| s.as_str()).unwrap_or("");
            let port = args.get(3).map(|s| s.as_str()).unwrap_or("COM3");
            match render_test(theme_dir, port) {
                Ok(()) => println!("render-test: done"),
                Err(e) => println!("render-test failed: {e}"),
            }
        }
        _ => {
            println!("DeskHUD");
            println!("  gpu                       read AMD GPU metrics (ADL)");
            println!("  screen-test [COM]         init + colour-block test image");
            println!("  render-test <theme_dir> [COM]  render a converted theme and push it");
            println!("  sim [cfg themes themeName]      simulated display window (no hardware)");
        }
    }
}


fn already_running() -> bool {
    unsafe {
        let name: Vec<u16> = "Local\\DeskHUD\0".encode_utf16().collect();
        let h = windows_sys::Win32::System::Threading::CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        let err = windows_sys::Win32::Foundation::GetLastError();
        if h == 0 {
            return err == windows_sys::Win32::Foundation::ERROR_ACCESS_DENIED;
        }
        // handle intentionally leaked: keeps the mutex alive for the process lifetime
        err == windows_sys::Win32::Foundation::ERROR_ALREADY_EXISTS
    }
}

fn run(cfg: &str, themes: &str, port: &str) -> Result<(), String> {
    if already_running() {
        let t: Vec<u16> = "DeskHUD 已在运行（见托盘图标）\0".encode_utf16().collect();
        let c: Vec<u16> = "DeskHUD\0".encode_utf16().collect();
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(0, t.as_ptr(), c.as_ptr(), 0);
        }
        return Ok(());
    }
    let mut a = app::App::start(Path::new(cfg), Path::new(themes), Some(port))?;
    app::dlog(&format!("started v{} pid={} port={} theme={}", env!("CARGO_PKG_VERSION"), std::process::id(), port, a.theme.name));
    a.init_screen()?;
    weather::spawn();
    tray::start(std::path::PathBuf::from(cfg));
    a.run_forever();
}

fn render_test(theme_dir: &str, port: &str) -> Result<(), String> {
    let dir = Path::new(theme_dir);
    let th = theme::Theme::load(&dir.join("theme.json"))?;
    println!("theme: {} landscape={}", th.name, th.is_lanscape);

    let (tw, thh) = if th.is_lanscape { (480usize, 320usize) } else { (320usize, 480usize) };
    let mut tr = gditext::TextRender::new(tw, thh)?;
    let mut s = sensors::Sensors::new();
    s.update();
    let vals = app::build_values(&s, &config::AppConfig::default());
    let c = render::render_theme(&th, dir, &mut tr, &vals)?;
    println!("canvas {}x{}", c.w, c.h);

    let (rot, w, h) = if th.is_lanscape { (2u16, 480u16, 320u16) } else { (0u16, 320u16, 480u16) };
    let mut dev = Device::open(port)?;
    dev.set_brightness(0)?;
    dev.cmd(proto::CMD_109, 0, 0, 0, 0)?;
    std::thread::sleep(std::time::Duration::from_millis(100));
    dev.set_mirror(false)?;
    dev.set_rotation(rot, w, h)?;
    std::thread::sleep(std::time::Duration::from_millis(500));
    dev.set_brightness(32)?;
    std::thread::sleep(std::time::Duration::from_millis(200));

    let mut buf = Vec::with_capacity(c.w * c.h * 2);
    for p in &c.px {
        buf.extend_from_slice(&p.to_le_bytes());
    }
    let t0 = std::time::Instant::now();
    dev.send_image(0, 0, w, h, &buf)?;
    println!("sent {} bytes in {:?}", buf.len(), t0.elapsed());
    Ok(())
}

fn screen_test(port: &str) -> Result<(), String> {
    let mut dev = Device::open(port)?;
    println!("opened {port}");
    dev.set_brightness(0)?;
    dev.cmd(proto::CMD_109, 0, 0, 0, 0)?;
    std::thread::sleep(std::time::Duration::from_millis(100));
    dev.set_mirror(false)?;
    dev.set_rotation(2, 480, 320)?;
    std::thread::sleep(std::time::Duration::from_millis(500));
    dev.set_brightness(255)?;

    let w = 480usize;
    let h = 320usize;
    let mut img = vec![0u8; w * h * 2];
    for y in 0..h {
        for x in 0..w {
            let c: u16 = match (x < w / 2, y < h / 2) {
                (true, true) => 0xF800,
                (false, true) => 0x07E0,
                (true, false) => 0x001F,
                (false, false) => 0xFFFF,
            };
            let i = (y * w + x) * 2;
            img[i] = (c & 0xFF) as u8;
            img[i + 1] = (c >> 8) as u8;
        }
    }
    let t0 = std::time::Instant::now();
    dev.send_image(0, 0, w as u16, h as u16, &img)?;
    println!("wrote full frame in {:?}", t0.elapsed());
    Ok(())
}

fn preview_theme(dir: &str, out: &str) {
    let p = std::path::Path::new(dir);
    let th = match crate::theme::Theme::load(&p.join("theme.json")) {
        Ok(t) => t,
        Err(e) => {
            println!("load error: {e}");
            return;
        }
    };
    let (w, h) = if th.is_lanscape { (480usize, 320usize) } else { (320usize, 480usize) };
    let mut tr = match crate::gditext::TextRender::new(w, h) {
        Ok(t) => t,
        Err(e) => {
            println!("text render error: {e}");
            return;
        }
    };
    let vals = crate::editor::fake_vals(&th);
    match crate::render::render_theme(&th, p, &mut tr, &vals) {
        Ok(c) => {
            let mut buf: Vec<u8> = Vec::with_capacity(c.px.len() * 3 + 32);
            buf.extend_from_slice(format!("P6\n{} {}\n255\n", c.w, c.h).as_bytes());
            for v in &c.px {
                let (r, g, b) = crate::render::un565(*v);
                buf.push(r);
                buf.push(g);
                buf.push(b);
            }
            let _ = std::fs::write(out, buf);
            println!("preview written: {} ({}x{})", out, c.w, c.h);
        }
        Err(e) => println!("render error: {e}"),
    }
}
