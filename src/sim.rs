//! Simulated display window ("模拟屏"): renders the active theme into a desktop window
//! without touching the serial device, for theme development / hardware-free testing.
//! Usage: deskhud.exe sim [themeName]

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

struct SimCtx {
    theme: crate::theme::Theme,
    dir: PathBuf,
    sensors: crate::sensors::Sensors,
    cfg: crate::config::AppConfig,
    w: usize,
    h: usize,
    px: Vec<u32>,
}

thread_local! {
    static SIM: RefCell<Option<SimCtx>> = RefCell::new(None);
}

fn render_frame() {
    SIM.with(|cell| {
        let mut b = cell.borrow_mut();
        let Some(ctx) = b.as_mut() else { return };
        let vals = crate::app::build_values(&ctx.sensors, &ctx.cfg);
        let mut tr = match crate::gditext::TextRender::new(ctx.w, ctx.h) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("sim: TextRender err {e}");
                return;
            }
        };
        match crate::render::render_theme(&ctx.theme, &ctx.dir, &mut tr, &vals) {
            Ok(c) => {
                for (i, p) in c.px.iter().enumerate() {
                    let (r, g, bl) = crate::render::un565(*p);
                    ctx.px[i] = 0xFF00_0000u32 | ((r as u32) << 16) | ((g as u32) << 8) | bl as u32;
                }
            }
            Err(e) => eprintln!("sim: render err {e}"),
        }
    });
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            SIM.with(|cell| {
                let b = cell.borrow();
                if let Some(ctx) = b.as_ref() {
                    if !ctx.px.is_empty() {
                        let mut bi: BITMAPINFO = std::mem::zeroed();
                        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
                        bi.bmiHeader.biWidth = ctx.w as i32;
                        bi.bmiHeader.biHeight = -(ctx.h as i32);
                        bi.bmiHeader.biPlanes = 1;
                        bi.bmiHeader.biBitCount = 32;
                        bi.bmiHeader.biCompression = BI_RGB;
                        StretchDIBits(
                            hdc,
                            0,
                            0,
                            ctx.w as i32,
                            ctx.h as i32,
                            0,
                            0,
                            ctx.w as i32,
                            ctx.h as i32,
                            ctx.px.as_ptr() as *const std::ffi::c_void,
                            &bi,
                            DIB_RGB_COLORS,
                            SRCCOPY,
                        );
                    }
                }
            });
            EndPaint(hwnd, &ps);
            0
        }
        WM_TIMER => {
            render_frame();
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub fn run(cfg_path: &Path, themes_dir: &Path, only_theme: Option<&str>) -> Result<(), String> {
    let cfg = crate::config::AppConfig::load(cfg_path)?;
    let name = match only_theme {
        Some(n) => n.to_string(),
        None => {
            let idx_s = std::fs::read_to_string(themes_dir.join("index.json")).map_err(|e| e.to_string())?;
            let idx: Vec<String> = serde_json::from_str(idx_s.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
            let ti = cfg.theme_index.max(0) as usize;
            idx.get(ti.min(idx.len().saturating_sub(1))).cloned().ok_or("empty theme index")?
        }
    };
    let dir = themes_dir.join(&name);
    let theme = crate::theme::Theme::load(&dir.join("theme.json"))?;
    let (w, h) = if theme.is_lanscape { (480usize, 320usize) } else { (320usize, 480usize) };
    let sensors = crate::sensors::Sensors::new();
    crate::weather::spawn();
    SIM.with(|cell| {
        *cell.borrow_mut() = Some(SimCtx { theme, dir, sensors, cfg, w, h, px: vec![0xFF00_0000; w * h] });
    });
    unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let cls: Vec<u16> = "DeskHUDSim\0".encode_utf16().collect();
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: LoadIconW(hinst, 1 as *const u16),
            hCursor: LoadCursorW(0, 32512 as *const u16),
            hbrBackground: 6,
            lpszMenuName: std::ptr::null(),
            lpszClassName: cls.as_ptr(),
        };
        RegisterClassW(&wc);
        let title: Vec<u16> = format!("DeskHUD 模拟屏 — {name}\0").encode_utf16().collect();
        let hwnd = CreateWindowExW(
            0,
            cls.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            200,
            120,
            (w + 16) as i32,
            (h + 39) as i32,
            0,
            0,
            hinst,
            std::ptr::null(),
        );
        if hwnd == 0 {
            return Err("CreateWindowExW failed".into());
        }
        render_frame();
        ShowWindow(hwnd, 5);
        UpdateWindow(hwnd);
        SetTimer(hwnd, 1, 1000, None);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}
