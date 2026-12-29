//! Simple Win32 settings window (theme / brightness / mirror / rotation / autostart / port).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::{GetStockObject, DEFAULT_GUI_FONT};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

static RELOAD: AtomicBool = AtomicBool::new(false);
static HWDN: AtomicIsize = AtomicIsize::new(0);
static CONFIG_PATH: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

const WS_CHILD_: u32 = 0x4000_0000;
const WS_VISIBLE_: u32 = 0x1000_0000;
const WS_CAPTION_: u32 = 0x00C0_0000;
const WS_SYSMENU_: u32 = 0x0008_0000;
const WS_MINIMIZEBOX_: u32 = 0x0002_0000;
const WS_VSCROLL_: u32 = 0x0020_0000;
const WS_BORDER_: u32 = 0x0080_0000;

const CBS_DROPDOWNLIST_: u32 = 0x0003;
const BS_AUTOCHECKBOX_: u32 = 0x0003;
const BS_PUSHBUTTON_: u32 = 0x0000;
const ES_AUTOHSCROLL_: u32 = 0x0080;

const CB_ADDSTRING_: u32 = 0x0143;
const CB_SETCURSEL_: u32 = 0x014E;
const CB_GETCURSEL_: u32 = 0x0147;
const BM_SETCHECK_: u32 = 0x00F1;
const BM_GETCHECK_: u32 = 0x00F0;
const TBM_SETRANGE_: u32 = 0x0406;
const TBM_SETPOS_: u32 = 0x0405;
const TBM_GETPOS_: u32 = 0x0400;

const IDC_COMBO_THEME: usize = 101;
const IDC_TRACK_BRIGHT: usize = 102;
const IDC_CHK_MIRROR: usize = 103;
const IDC_COMBO_ROT: usize = 104;
const IDC_CHK_AUTO: usize = 105;
const IDC_EDIT_PORT: usize = 106;
const IDC_BTN_SAVE: usize = 107;
const IDC_BTN_CLOSE: usize = 108;
const IDC_COMBO_CITY: usize = 109;
const IDC_COMBO_CPUTEMP_SENSOR: usize = 110;
const IDC_COMBO_CPUFAN_SENSOR: usize = 111;
const IDC_COMBO_PUMP: usize = 116;
const IDC_COMBO_HDD: usize = 112;
const IDC_COMBO_NET: usize = 113;
const IDC_CHK_FAH: usize = 114;
const IDC_CHK_NOREAD: usize = 115;
const IDC_COMBO_NETUNIT: usize = 121;
const IDC_CHK_12H: usize = 122;
const IDC_COMBO_FANCASE: usize = 123; // 123..126 = SYS #1..#4
const CB_GETLBTEXT_: u32 = 0x0148;

const WM_APP_: u32 = 0x8000;
const WM_SHOW_SETTINGS: u32 = WM_APP_ + 2;

/// Called by the tray thread: show (or focus) the settings window.
pub fn show(config_path: PathBuf) {
    *CONFIG_PATH.lock().unwrap() = Some(config_path);
    let h = HWDN.load(Ordering::SeqCst);
    if h != 0 {
        unsafe {
            const SW_SHOW_: i32 = 5;
            const SW_RESTORE_: i32 = 9;
            ShowWindow(h, SW_SHOW_);
            ShowWindow(h, SW_RESTORE_);
            SetForegroundWindow(h);
        }
        return;
    }
    std::thread::spawn(|| unsafe { run_window() });
}

/// Ask the main loop to reload config/theme/screen (used by the editor too).
pub fn request_reload() {
    RELOAD.store(true, Ordering::SeqCst);
}

/// Main loop polls this: true → reload config/theme.
pub fn take_reload() -> bool {
    RELOAD.swap(false, Ordering::SeqCst)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe impl Send for SettingsState {}

struct SettingsState {
    theme: usize,
    city: usize,
    bright: usize,
    mirror: bool,
    rot: usize,
    autostart: bool,
    port: String,
    themes: Vec<String>,
    cpu_temp: String,
    cpu_fan: String,
    cpu_pump: String,
    hdd: i64,
    netcard: String,
    fah: bool,
    noread: bool,
    net_unit: String,
    time_12h: bool,
    fan_cases: Vec<String>,
}

fn load_state() -> SettingsState {
    let path = CONFIG_PATH.lock().unwrap().clone().unwrap_or_default();
    let cfg: serde_json::Value = std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(s.trim_start_matches('\u{feff}')).ok())
        .unwrap_or(serde_json::Value::Null);
    let themes_dir = path.parent().unwrap_or(std::path::Path::new(".")).join("themes");
    let themes: Vec<String> = std::fs::read_to_string(themes_dir.join("index.json"))
        .ok()
        .and_then(|s| serde_json::from_str(s.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default();
    SettingsState {
        theme: cfg.get("themeIndex").and_then(|v| v.as_i64()).unwrap_or(0) as usize,
        bright: cfg.get("blkValue").and_then(|v| v.as_i64()).unwrap_or(128) as usize,
        mirror: cfg.get("mirrorMode").and_then(|v| v.as_bool()).unwrap_or(false),
        rot: cfg.get("rotation").and_then(|v| v.as_i64()).unwrap_or(0) as usize,
        autostart: cfg.get("autoRun").and_then(|v| v.as_bool()).unwrap_or(false),
        port: cfg.get("port").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        city: {
            let la = cfg.get("weatherLat").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let lo = cfg.get("weatherLon").and_then(|v| v.as_f64()).unwrap_or(0.0);
            crate::weather::CITIES
                .iter()
                .position(|c| (c.1 - la).abs() < 0.01 && (c.2 - lo).abs() < 0.01)
                .or_else(|| crate::weather::CITIES.iter().position(|c| c.0 == "金华"))
                .unwrap_or(0)
        },
        themes,
        cpu_temp: cfg.get("cpuTempSensorSubName").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        cpu_fan: cfg.get("cpuFanSensorSubName").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        cpu_pump: cfg.get("cpuPumpSensorSubName").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        hdd: cfg.get("hddIndex").and_then(|v| v.as_i64()).unwrap_or(-1),
        netcard: cfg.get("netcardName").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        fah: cfg.get("fahTemp").and_then(|v| v.as_bool()).unwrap_or(false),
        noread: cfg.get("isUnReadHardDisk").and_then(|v| v.as_bool()).unwrap_or(false),
        net_unit: cfg.get("netUnitMode").and_then(|v| v.as_str()).unwrap_or("bytes").to_string(),
        time_12h: cfg.get("time12h").and_then(|v| v.as_bool()).unwrap_or(false),
        fan_cases: cfg
            .get("fanCaseSensorSubNames")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
            .unwrap_or_default(),
    }
}

unsafe fn add(parent: HWND, class: &str, text: &str, style: u32, x: i32, y: i32, w: i32, h: i32, id: usize) -> HWND {
    let c = wide(class);
    let t = wide(text);
    let hwnd = CreateWindowExW(
        0,
        c.as_ptr(),
        t.as_ptr(),
        style | WS_CHILD_ | WS_VISIBLE_,
        x,
        y,
        w,
        h,
        parent,
        id as isize,
        GetModuleHandleW(std::ptr::null()),
        std::ptr::null(),
    );
    let font = GetStockObject(DEFAULT_GUI_FONT as i32);
    SendMessageW(hwnd, WM_SETFONT_, font as usize, 1);
    hwnd
}

const WM_SETFONT_: u32 = 0x0030;


/// Options for the data-source combos: (CPU temp sensor names, fan names, drive names).
fn sensor_lists() -> (Vec<String>, Vec<String>, Vec<String>) {
    let mut temps = Vec::new();
    let mut fans = Vec::new();
    let mut drives = Vec::new();
    if let Ok(h) = crate::hwinfo::Hwinfo::open(&crate::hwinfo::default_dll_path()) {
        let rs = h.scan();
        for r in &rs {
            if r.kind == "temp" && r.dev.contains("CPU") && !temps.contains(&r.name.clone()) {
                temps.push(r.name.clone());
            }
            if r.kind == "fan" && !r.dev.contains("GPU") && !fans.iter().any(|f: &String| f.starts_with(&format!("{}\u{2009}", r.name))) {
                fans.push(format!("{}\u{2009}·\u{2009}{:.0} RPM", r.name, r.value));
            }
            if r.kind == "temp" && r.name == "Drive Temperature" && !drives.contains(&r.dev.clone()) {
                drives.push(r.dev.clone());
            }
        }
    }
    (temps, fans, drives)
}

/// Fill a combobox with "(自动)" + items, selecting `cur` when present.
unsafe fn fill_source_combo(cb: HWND, cur: &str, items: &[String]) -> usize {
    let auto = wide("(自动)");
    SendMessageW(cb, CB_ADDSTRING_, 0, auto.as_ptr() as isize);
    let mut sel = 0usize;
    for (i, it) in items.iter().enumerate() {
        let w = wide(it);
        SendMessageW(cb, CB_ADDSTRING_, 0, w.as_ptr() as isize);
        let plain = it.split('\u{2009}').next().unwrap_or(it);
        if !cur.is_empty() && plain == cur {
            sel = i + 1;
        }
    }
    SendMessageW(cb, CB_SETCURSEL_, sel, 0);
    sel
}

/// Text of the selected item of a source combobox ("" for "(自动)").
unsafe fn combo_text(hwnd: HWND, id: usize) -> String {
    let cb = GetDlgItem(hwnd, id as i32);
    let i = SendMessageW(cb, CB_GETCURSEL_, 0, 0);
    if i <= 0 {
        return String::new();
    }
    let mut buf = [0u16; 512];
    let n = SendMessageW(cb, CB_GETLBTEXT_, i as usize, buf.as_mut_ptr() as isize);
    let t = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
    t.split('\u{2009}').next().unwrap_or("").to_string()
}

unsafe fn run_window() {
    let hinst = GetModuleHandleW(std::ptr::null());
    let cls = wide("DeskHUDSettings");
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

    let title = wide("DeskHUD 设置");
    let hwnd = CreateWindowExW(
        0,
        cls.as_ptr(),
        title.as_ptr(),
        WS_CAPTION_ | WS_SYSMENU_ | WS_MINIMIZEBOX_,
        180,
        100,
        430,
        700,
        0,
        0,
        hinst,
        std::ptr::null(),
    );
    if hwnd == 0 {
        return;
    }
    HWDN.store(hwnd, Ordering::SeqCst);

    let st = load_state();
    let mut y = 12;
    add(hwnd, "STATIC", "主题", 0, 12, y + 4, 60, 20, 0);
    let cb = add(hwnd, "COMBOBOX", "", CBS_DROPDOWNLIST_ | WS_VSCROLL_, 80, y, 270, 200, IDC_COMBO_THEME);
    for t in &st.themes {
        let wt = wide(t);
        SendMessageW(cb, CB_ADDSTRING_, 0, wt.as_ptr() as isize);
    }
    SendMessageW(cb, CB_SETCURSEL_, st.theme, 0);
    y += 40;

    add(hwnd, "STATIC", "亮度", 0, 12, y + 4, 60, 20, 0);
    let tb = add(hwnd, "msctls_trackbar32", "", 0, 80, y, 200, 28, IDC_TRACK_BRIGHT);
    SendMessageW(tb, TBM_SETRANGE_, 1, (0 | (255 << 16)) as isize);
    SendMessageW(tb, TBM_SETPOS_, 1, st.bright as isize);
    y += 40;

    add(hwnd, "BUTTON", "镜像显示", BS_AUTOCHECKBOX_, 12, y, 120, 22, IDC_CHK_MIRROR);
    SendMessageW(FindWindowChild(hwnd, IDC_CHK_MIRROR), BM_SETCHECK_, if st.mirror { 1 } else { 0 }, 0);
    add(hwnd, "STATIC", "旋转", 0, 170, y, 40, 22, 0);
    let rc = add(hwnd, "COMBOBOX", "", CBS_DROPDOWNLIST_, 220, y, 130, 150, IDC_COMBO_ROT);
    for s in ["0°", "90°", "180°", "270°"] {
        let ws = wide(s);
        SendMessageW(rc, CB_ADDSTRING_, 0, ws.as_ptr() as isize);
    }
    SendMessageW(rc, CB_SETCURSEL_, st.rot & 3, 0);
    y += 34;

    add(hwnd, "STATIC", "天气城市", 0, 12, y + 4, 70, 20, 0);
    let cc = add(hwnd, "COMBOBOX", "", CBS_DROPDOWNLIST_ | WS_VSCROLL_, 80, y, 270, 240, IDC_COMBO_CITY);
    for c in crate::weather::CITIES {
        let wn = wide(c.0);
        SendMessageW(cc, CB_ADDSTRING_, 0, wn.as_ptr() as isize);
    }
    SendMessageW(cc, CB_SETCURSEL_, st.city, 0);
    y += 34;

    add(hwnd, "BUTTON", "开机自启", BS_AUTOCHECKBOX_, 12, y, 120, 22, IDC_CHK_AUTO);
    SendMessageW(FindWindowChild(hwnd, IDC_CHK_AUTO), BM_SETCHECK_, if st.autostart { 1 } else { 0 }, 0);
    add(hwnd, "STATIC", "端口", 0, 170, y + 2, 40, 20, 0);
    let ep = add(hwnd, "EDIT", &st.port, ES_AUTOHSCROLL_ | WS_BORDER_, 220, y, 130, 22, IDC_EDIT_PORT);
    let _ = ep;
    y += 44;

    // ---- data-source selection (original app's "源" settings) ----
    let (cpu_temps, cpu_fans, drives) = sensor_lists();
    add(hwnd, "STATIC", "CPU温度传感器", 0, 12, y + 4, 100, 20, 0);
    let cb_t = add(hwnd, "COMBOBOX", "", CBS_DROPDOWNLIST_ | WS_VSCROLL_, 116, y, 300, 260, IDC_COMBO_CPUTEMP_SENSOR);
    fill_source_combo(cb_t, &st.cpu_temp, &cpu_temps);
    y += 32;

    add(hwnd, "STATIC", "风扇显示", 0, 12, y + 4, 100, 20, 0);
    let cb_f = add(hwnd, "COMBOBOX", "", CBS_DROPDOWNLIST_ | WS_VSCROLL_, 116, y, 300, 260, IDC_COMBO_CPUFAN_SENSOR);
    fill_source_combo(cb_f, &st.cpu_fan, &cpu_fans);
    y += 32;

    add(hwnd, "STATIC", "水泵 (CPU OPT)", 0, 12, y + 4, 100, 20, 0);
    let cb_p = add(hwnd, "COMBOBOX", "", CBS_DROPDOWNLIST_ | WS_VSCROLL_, 116, y, 300, 260, IDC_COMBO_PUMP);
    fill_source_combo(cb_p, &st.cpu_pump, &cpu_fans);
    y += 32;

    for i in 0..4 {
        let lbl = format!("机箱风扇 SYS #{}", i + 1);
        add(hwnd, "STATIC", &lbl, 0, 12, y + 4, 100, 20, 0);
        let cur = st.fan_cases.get(i).cloned().unwrap_or_default();
        let cbx = add(hwnd, "COMBOBOX", "", CBS_DROPDOWNLIST_ | WS_VSCROLL_, 116, y, 300, 260, IDC_COMBO_FANCASE + i);
        fill_source_combo(cbx, &cur, &cpu_fans);
        y += 32;
    }

    add(hwnd, "STATIC", "硬盘(SMART)", 0, 12, y + 4, 100, 20, 0);
    let cb_d = add(hwnd, "COMBOBOX", "", CBS_DROPDOWNLIST_ | WS_VSCROLL_, 116, y, 300, 260, IDC_COMBO_HDD);
    {
        let auto = wide("(自动)");
        SendMessageW(cb_d, CB_ADDSTRING_, 0, auto.as_ptr() as isize);
        for d in &drives {
            let w = wide(d);
            SendMessageW(cb_d, CB_ADDSTRING_, 0, w.as_ptr() as isize);
        }
        let sel = if st.hdd >= 0 { (st.hdd as usize + 1).min(drives.len()) } else { 0 };
        SendMessageW(cb_d, CB_SETCURSEL_, sel, 0);
    }
    y += 32;

    let nets = crate::sensors::net_interfaces();
    add(hwnd, "STATIC", "网卡", 0, 12, y + 4, 100, 20, 0);
    let cb_n = add(hwnd, "COMBOBOX", "", CBS_DROPDOWNLIST_ | WS_VSCROLL_, 116, y, 300, 260, IDC_COMBO_NET);
    fill_source_combo(cb_n, &st.netcard, &nets);
    y += 36;

    add(hwnd, "STATIC", "网速单位", 0, 12, y + 4, 70, 20, 0);
    let cb_u = add(hwnd, "COMBOBOX", "", CBS_DROPDOWNLIST_, 92, y, 130, 120, IDC_COMBO_NETUNIT);
    for s_ in ["KiB/s (字节)", "Kb/s (比特)"] {
        let ws = wide(s_);
        SendMessageW(cb_u, CB_ADDSTRING_, 0, ws.as_ptr() as isize);
    }
    SendMessageW(cb_u, CB_SETCURSEL_, if st.net_unit == "bits" { 1 } else { 0 }, 0);
    add(hwnd, "BUTTON", "12小时制", BS_AUTOCHECKBOX_, 240, y, 100, 22, IDC_CHK_12H);
    SendMessageW(FindWindowChild(hwnd, IDC_CHK_12H), BM_SETCHECK_, if st.time_12h { 1 } else { 0 }, 0);
    y += 32;
    add(hwnd, "BUTTON", "华氏度", BS_AUTOCHECKBOX_, 12, y, 90, 22, IDC_CHK_FAH);
    SendMessageW(FindWindowChild(hwnd, IDC_CHK_FAH), BM_SETCHECK_, if st.fah { 1 } else { 0 }, 0);
    add(hwnd, "BUTTON", "禁止读盘", BS_AUTOCHECKBOX_, 130, y, 110, 22, IDC_CHK_NOREAD);
    SendMessageW(FindWindowChild(hwnd, IDC_CHK_NOREAD), BM_SETCHECK_, if st.noread { 1 } else { 0 }, 0);
    y += 40;

    add(hwnd, "BUTTON", "保存", BS_PUSHBUTTON_, 210, y, 80, 28, IDC_BTN_SAVE);
    add(hwnd, "BUTTON", "关闭", BS_PUSHBUTTON_, 310, y, 80, 28, IDC_BTN_CLOSE);

    const SW_SHOW_: i32 = 5;
    ShowWindow(hwnd, SW_SHOW_);

    let mut msg: MSG = std::mem::zeroed();
    while GetMessageW(&mut msg, 0, 0, 0) > 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    HWDN.store(0, Ordering::SeqCst);
}

unsafe fn FindWindowChild(parent: HWND, id: usize) -> HWND {
    GetDlgItem(parent, id as i32)
}

unsafe fn control_text(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), 128);
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

unsafe fn save_settings(hwnd: HWND) {
    let path = CONFIG_PATH.lock().unwrap().clone().unwrap_or_default();
    let mut cfg: serde_json::Value = std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(s.trim_start_matches('\u{feff}')).ok())
        .unwrap_or(serde_json::json!({}));

    let theme = SendMessageW(GetDlgItem(hwnd, IDC_COMBO_THEME as i32), CB_GETCURSEL_, 0, 0) as i64;
    let bright = SendMessageW(GetDlgItem(hwnd, IDC_TRACK_BRIGHT as i32), TBM_GETPOS_, 0, 0) as i64;
    let mirror = SendMessageW(GetDlgItem(hwnd, IDC_CHK_MIRROR as i32), BM_GETCHECK_, 0, 0) != 0;
    let rot = SendMessageW(GetDlgItem(hwnd, IDC_COMBO_ROT as i32), CB_GETCURSEL_, 0, 0) as i64;
    let city = SendMessageW(GetDlgItem(hwnd, IDC_COMBO_CITY as i32), CB_GETCURSEL_, 0, 0) as i64;
    let port = control_text(GetDlgItem(hwnd, IDC_EDIT_PORT as i32));
    let auto = SendMessageW(GetDlgItem(hwnd, IDC_CHK_AUTO as i32), BM_GETCHECK_, 0, 0) != 0;
    let old_auto = cfg.get("autoRun").and_then(|v| v.as_bool()).unwrap_or(false);
    let old_port = cfg.get("port").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if auto != old_auto {
        cfg["autoRun"] = serde_json::json!(auto);
    }
    // Keep the "DeskHUD" logon task in sync with the checkbox: enable/disable it and
    // re-point it at *this* exe (the program directory may have been moved).
    {
        let mut exe = std::env::current_exe()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        if let Some(stripped) = exe.strip_prefix("\\?\\") {
            exe = stripped.to_string();
        }
        if !exe.is_empty() {
            if auto {
                let tr = format!("\"{}\" run", exe);
                let ok = std::process::Command::new("schtasks")
                    .args(["/Change", "/TN", "DeskHUD", "/ENABLE", "/TR", &tr])
                    .output()
                    .map(|o| o.status.success())
                    .unwrap_or(false);
                if !ok {
                    let _ = std::process::Command::new("schtasks")
                        .args(["/Create", "/TN", "DeskHUD", "/TR", &tr, "/SC", "ONLOGON", "/RL", "HIGHEST", "/F"])
                        .output();
                }
            } else {
                let _ = std::process::Command::new("schtasks")
                    .args(["/Change", "/TN", "DeskHUD", "/DISABLE"])
                    .output();
            }
        }
    }
    if port.trim() != old_port {
        cfg["port"] = serde_json::json!(port.trim());
    }
    if theme >= 0 {
        cfg["themeIndex"] = serde_json::json!(theme);
    }
    cfg["blkValue"] = serde_json::json!(bright);
    cfg["mirrorMode"] = serde_json::json!(mirror);
    if rot >= 0 {
        cfg["rotation"] = serde_json::json!(rot);
    }
    if city >= 0 {
        if let Some(c) = crate::weather::CITIES.get(city as usize) {
            cfg["cityName"] = serde_json::json!(c.0);
            cfg["weatherLat"] = serde_json::json!(c.1);
            cfg["weatherLon"] = serde_json::json!(c.2);
        }
    }
    // data-source selections
    let ct = combo_text(hwnd, IDC_COMBO_CPUTEMP_SENSOR);
    let cf = combo_text(hwnd, IDC_COMBO_CPUFAN_SENSOR);
    let cp = combo_text(hwnd, IDC_COMBO_PUMP);
    let mut case_names: Vec<String> = Vec::new();
    for i in 0..4 {
        case_names.push(combo_text(hwnd, IDC_COMBO_FANCASE + i));
    }
    let net_unit = if SendMessageW(GetDlgItem(hwnd, IDC_COMBO_NETUNIT as i32), CB_GETCURSEL_, 0, 0) == 1 { "bits" } else { "bytes" };
    let time_12h = SendMessageW(GetDlgItem(hwnd, IDC_CHK_12H as i32), BM_GETCHECK_, 0, 0) != 0;
    let hd = SendMessageW(GetDlgItem(hwnd, IDC_COMBO_HDD as i32), CB_GETCURSEL_, 0, 0) as i64 - 1;
    let nt = combo_text(hwnd, IDC_COMBO_NET);
    let fah = SendMessageW(GetDlgItem(hwnd, IDC_CHK_FAH as i32), BM_GETCHECK_, 0, 0) != 0;
    let noread = SendMessageW(GetDlgItem(hwnd, IDC_CHK_NOREAD as i32), BM_GETCHECK_, 0, 0) != 0;
    cfg["cpuTempSensorSubName"] = serde_json::json!(ct);
    cfg["cpuFanSensorSubName"] = serde_json::json!(cf);
    cfg["cpuPumpSensorSubName"] = serde_json::json!(cp);
    cfg["hddIndex"] = serde_json::json!(hd);
    cfg["netcardName"] = serde_json::json!(nt);
    cfg["fahTemp"] = serde_json::json!(fah);
    cfg["isUnReadHardDisk"] = serde_json::json!(noread);
    cfg["netUnitMode"] = serde_json::json!(net_unit);
    cfg["time12h"] = serde_json::json!(time_12h);
    cfg["fanCaseSensorSubNames"] = serde_json::json!(case_names);
    // keep netcardIndex in sync (index into net_interfaces order, -1 when auto)
    let nets = crate::sensors::net_interfaces();
    cfg["netcardIndex"] = serde_json::json!(if nt.is_empty() { -1 } else { nets.iter().position(|n| *n == nt).map(|i| i as i64).unwrap_or(-1) });
    let _ = port;
    if let Ok(s) = serde_json::to_string_pretty(&cfg) {
        let _ = std::fs::write(&path, s);
        RELOAD.store(true, Ordering::SeqCst);
    }
}

const WM_COMMAND_: u32 = 0x0111;
const WM_DESTROY_: u32 = 0x0002;
const WM_CLOSE_: u32 = 0x0010;

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND_ => {
            let id = (wparam & 0xFFFF) as usize;
            if id == IDC_BTN_SAVE {
                save_settings(hwnd);
            } else if id == IDC_BTN_CLOSE {
                DestroyWindow(hwnd);
            }
            0
        }
        WM_CLOSE_ => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY_ => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
