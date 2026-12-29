//! Theme editor: left = item list + property fields, right = live preview (same renderer as the
//! device). Drag an item in the preview to move it. "应用" writes theme.json and the render
//! thread reloads (the 3.5" screen follows).

use std::path::PathBuf;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::Mutex;

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetKeyState, ReleaseCapture, SetCapture, SetFocus};
use windows_sys::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, GetSaveFileNameW, OPENFILENAMEW};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

static HWDN: AtomicIsize = AtomicIsize::new(0);
static CONFIG_PATH: Mutex<Option<PathBuf>> = Mutex::new(None);
static STATE: Mutex<Option<Ctx>> = Mutex::new(None);

#[derive(Clone, Copy, Debug)]
enum Sel {
    GroupItem(usize, usize),
    Bar(usize),
    Arch(usize),
}

struct Ctx {
    themes_dir: PathBuf,
    theme_names: Vec<String>,
    theme_dir: PathBuf,
    theme: crate::theme::Theme,
    sels: Vec<Sel>,
    labels: Vec<String>,
    fams: Vec<String>,
    pw: i32,
    ph: i32,
    ox: i32,
    oy: i32,
    preview: Vec<u32>,
    selected: Option<usize>,
    multi: Vec<usize>,
    dragging: bool,
    drag_sel: Option<usize>,
    drag_dx: i32,
    drag_dy: i32,
    drag_origin: Vec<(Sel, i32, i32)>,
    guides: (Option<i32>, Option<i32>),
    undo: Vec<crate::theme::Theme>,
    redo: Vec<crate::theme::Theme>,
    clip: Option<Clip>,
    live: Option<LiveSensor>,
}

struct LiveSensor(Option<crate::sensors::Sensors>);
unsafe impl Send for LiveSensor {}

#[derive(Clone)]
enum Clip {
    Item(crate::theme::ItemProps),
    Bar(crate::theme::TBar),
    Arch(crate::theme::TArch),
}

const WS_CHILD_: u32 = 0x4000_0000;
const WS_VISIBLE_: u32 = 0x1000_0000;
const WS_CAPTION_: u32 = 0x00C0_0000;
const WS_SYSMENU_: u32 = 0x0008_0000;
const WS_MINIMIZEBOX_: u32 = 0x0002_0000;
const WS_VSCROLL_: u32 = 0x0020_0000;
const WS_BORDER_: u32 = 0x0080_0000;
const WS_TABSTOP_: u32 = 0x0001_0000;

const CBS_DROPDOWNLIST_: u32 = 0x0003;
const BS_AUTOCHECKBOX_: u32 = 0x0003;
const BS_PUSHBUTTON_: u32 = 0;
const ES_AUTOHSCROLL_: u32 = 0x0080;
const LBS_NOTIFY_: u32 = 0x0001;

const CB_ADDSTRING_: u32 = 0x0143;
const CB_SETCURSEL_: u32 = 0x014E;
const CB_GETCURSEL_: u32 = 0x0147;
const CB_RESETCONTENT_: u32 = 0x014B;
const LB_ADDSTRING_: u32 = 0x0180;
const LB_SETCURSEL_: u32 = 0x0186;
const LB_GETCURSEL_: u32 = 0x0188;
const LB_RESETCONTENT_: u32 = 0x0184;
const BM_SETCHECK_: u32 = 0x00F1;
const BM_GETCHECK_: u32 = 0x00F0;
const WM_SETFONT_: u32 = 0x0030;

const IDC_THEME: usize = 301;
const IDC_LIST: usize = 302;
const IDC_VALUE: usize = 310;
const IDC_X: usize = 311;
const IDC_Y: usize = 312;
const IDC_SIZE: usize = 313;
const IDC_COLOR: usize = 314;
const IDC_INTERVAL: usize = 315;
const IDC_STRLEN: usize = 316;
const IDC_ENABLED: usize = 317;
const IDC_FONTFAM: usize = 318;
const IDC_APPLY: usize = 320;
const IDC_RELOAD: usize = 321;
const IDC_NEWNAME: usize = 330;
const IDC_ADDBTN: usize = 331;
const IDC_NEWTHEME: usize = 340;
const IDC_SETBG: usize = 341;
const IDC_DELTHEME: usize = 342;
const IDC_IMPORT: usize = 343;
const IDC_BARLEN: usize = 344;
const IDC_BARHEIGHT: usize = 345;
const IDC_BARAUTO: usize = 346;
const IDC_BARVERT: usize = 347;
const IDC_BARCORNER: usize = 348;
const IDC_BARBORDER: usize = 349;
const IDC_BARKNOB: usize = 350;
const IDC_GRAD: usize = 351;
const IDC_ARCHCAPS: usize = 352;
const IDC_ARCHBORDER: usize = 353;
const IDC_ARCHSEG: usize = 354;
const IDC_ARCHGAP: usize = 355;
const IDC_MIN: usize = 356;
const IDC_MAX: usize = 357;
const IDC_INV: usize = 358;
const IDC_VALID: usize = 360;
const IDC_UNDO: usize = 361;
const IDC_REDO: usize = 362;
const IDC_COPY: usize = 363;
const IDC_PASTE: usize = 364;
const IDC_DUP: usize = 365;
const IDC_DEL: usize = 366;
const IDC_EXPORTZIP: usize = 390;
const IDC_IMPORTZIP: usize = 391;
const IDC_ALIGN: usize = 370; // 370..375 = left, hcenter, right, top, vcenter, bottom
const IDC_DIST: usize = 380; // 380 h, 381 v
const WM_TIMER_: u32 = 0x0113;
const WM_KEYDOWN_: u32 = 0x0100;
const LB_EXTENDEDSEL_: u32 = 0x0008;
const LB_GETSELCOUNT_: u32 = 0x0190;
const LB_GETSELITEMS_: u32 = 0x0191;

const WM_COMMAND_: u32 = 0x0111;
const WM_PAINT_: u32 = 0x000F;
const WM_CLOSE_: u32 = 0x0010;
const WM_DESTROY_: u32 = 0x0002;
const WM_LBUTTONDOWN_: u32 = 0x0201;
const WM_MOUSEMOVE_: u32 = 0x0200;
const WM_LBUTTONUP_: u32 = 0x0202;

const SENSOR_NAMES: &[&str] = &[
    "GpuPower", "GpuFreq", "GpuTemp", "GpuHotspot", "GpuMemTemp", "GpuLoad", "GpuFan", "GpuRam", "GpuRamLoad", "CpuTemp",
    "CpuLoad", "CpuFreq", "CpuFan", "CpuPower", "RamLoad", "RamValue", "HDDLoad", "HDDTemp",
    "CpuPump", "FanCase1", "FanCase2", "FanCase3", "FanCase4", "Weekday",
    "WeatherIcon", "WeatherIconMono", "WeatherIconLine",
    "Volume", "VulomeLoad", "InternetUp", "InternetDown", "Time", "Date", "userDefine1",
    "userDefine2", "userDefine3", "userDefine4", "userDefine5", "userDefine6", "userDefine7",
    "userDefine8", "userDefine9", "userDefine10", "userDefine11", "userDefine12", "userDefine13",
    "userDefine14", "userDefine15", "userDefine16", "userDefine17", "userDefine18",
    "userDefine19", "userDefine20", "userDefine21",
];

pub fn elog(msg: &str) {
    let mut p = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("editor_log.txt")))
        .unwrap_or_else(|| PathBuf::from("editor_log.txt"));
    let line = format!("{}\n", msg);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&mut p) {
        use std::io::Write;
        let _ = f.write_all(line.as_bytes());
    }
}

/// (interval, W, H, offsetX, offsetY) per preset font size used by the theme data.
fn size_preset(size: i32) -> Option<(i32, i32, i32, i32, i32)> {
    match size {
        40 => Some((22, 22, 28, 11, 17)),
        30 => Some((18, 16, 21, 8, 13)),
        24 => Some((14, 14, 18, 7, 11)),
        18 => Some((11, 10, 13, 5, 8)),
        _ => None,
    }
}

fn default_strlen(name: &str) -> i32 {
    match name {
        "GpuPower" => 3,
        "GpuFreq" => 4,
        "CpuPower" => 3,
        "CpuFreq" => 3,
        "GpuTemp" | "GpuHotspot" | "GpuMemTemp" | "CpuTemp" | "GpuLoad" | "CpuLoad" | "RamLoad" | "HDDLoad" | "HDDTemp" | "VulomeLoad" => 2,
        "GpuFan" | "CpuFan" => 5,
        "InternetUp" | "InternetDown" => 4,
        "Time" => 5,
        _ => 0,
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn show(config_path: PathBuf) {
    *CONFIG_PATH.lock().unwrap() = Some(config_path);
    let h = HWDN.load(Ordering::SeqCst);
    if h != 0 {
        unsafe {
            ShowWindow(h, 5);
            SetForegroundWindow(h);
        }
        return;
    }
    std::thread::spawn(|| unsafe { run_window() });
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
    if hwnd == 0 {
        elog(&format!("CreateWindowExW({class},{text}) failed: {}", std::io::Error::last_os_error()));
    }
    let font = GetStockObject(DEFAULT_GUI_FONT as i32);
    SendMessageW(hwnd, WM_SETFONT_, font as usize, 1);
    hwnd
}

unsafe fn run_window() {
    let hinst = GetModuleHandleW(std::ptr::null());
    let cls = wide("DeskHUDEditor");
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
    let title = wide("主题编辑器");
    let hwnd = CreateWindowExW(
        0,
        cls.as_ptr(),
        title.as_ptr(),
        WS_CAPTION_ | WS_SYSMENU_ | WS_MINIMIZEBOX_,
        100,
        0,
        700,
        1000,
        0,
        0,
        hinst,
        std::ptr::null(),
    );
    if hwnd == 0 {
        return;
    }
    HWDN.store(hwnd, Ordering::SeqCst);

    add(hwnd, "STATIC", "主题", 0, 8, 10, 40, 20, 0);
    let cb = add(hwnd, "COMBOBOX", "", CBS_DROPDOWNLIST_ | WS_VSCROLL_, 55, 8, 270, 300, IDC_THEME);
    add(hwnd, "LISTBOX", "", LBS_NOTIFY_ | LB_EXTENDEDSEL_ | WS_VSCROLL_ | WS_BORDER_ | WS_TABSTOP_, 8, 40, 320, 280, IDC_LIST);

    let mut y = 328;
    let lab = |t: &str, x: i32, y: i32, w: i32| {
        add(hwnd, "STATIC", t, 0, x, y, w, 20, 0);
    };
    lab("文本", 8, y, 40);
    add(hwnd, "EDIT", "", ES_AUTOHSCROLL_ | WS_BORDER_, 50, y - 2, 278, 22, IDC_VALUE);
    y += 28;
    lab("X", 8, y + 2, 20);
    add(hwnd, "EDIT", "", ES_AUTOHSCROLL_ | WS_BORDER_, 30, y, 60, 22, IDC_X);
    lab("Y", 100, y + 2, 20);
    add(hwnd, "EDIT", "", ES_AUTOHSCROLL_ | WS_BORDER_, 122, y, 60, 22, IDC_Y);
    lab("字号", 192, y + 2, 36);
    add(hwnd, "EDIT", "", ES_AUTOHSCROLL_ | WS_BORDER_, 232, y, 50, 22, IDC_SIZE);
    lab("间隔", 288, y + 2, 36);
    add(hwnd, "EDIT", "", ES_AUTOHSCROLL_ | WS_BORDER_, 0, y, 0, 0, IDC_INTERVAL); // moved below
    y += 28;
    lab("间隔", 8, y + 2, 36);
    add(hwnd, "EDIT", "", ES_AUTOHSCROLL_ | WS_BORDER_, 50, y, 50, 22, IDC_INTERVAL);
    lab("颜色", 108, y + 2, 36);
    add(hwnd, "EDIT", "", ES_AUTOHSCROLL_ | WS_BORDER_, 150, y, 80, 22, IDC_COLOR);
    lab("位宽", 238, y + 2, 36);
    add(hwnd, "EDIT", "", ES_AUTOHSCROLL_ | WS_BORDER_, 280, y, 48, 22, IDC_STRLEN);
    y += 28;
    lab("字体", 8, y + 2, 36);
    add(hwnd, "COMBOBOX", "", CBS_DROPDOWNLIST_ | WS_VSCROLL_, 50, y, 250, 300, IDC_FONTFAM);
    y += 28;
    lab("长度", 8, y + 2, 36);
    add(hwnd, "EDIT", "", ES_AUTOHSCROLL_ | WS_BORDER_, 50, y, 60, 22, IDC_BARLEN);
    lab("高度", 122, y + 2, 36);
    add(hwnd, "EDIT", "", ES_AUTOHSCROLL_ | WS_BORDER_, 164, y, 60, 22, IDC_BARHEIGHT);
    add(hwnd, "BUTTON", "自适应色", BS_AUTOCHECKBOX_, 236, y + 2, 86, 22, IDC_BARAUTO);
    y += 28;
    add(hwnd, "BUTTON", "启用", BS_AUTOCHECKBOX_, 50, y, 80, 22, IDC_ENABLED);
    add(hwnd, "BUTTON", "竖直条", BS_AUTOCHECKBOX_, 150, y, 80, 22, IDC_BARVERT);
    y += 30;
    y += 34;
    lab("添加数据项", 8, y + 2, 80);
    let nc = add(hwnd, "COMBOBOX", "", CBS_DROPDOWNLIST_ | WS_VSCROLL_, 96, y, 150, 300, IDC_NEWNAME);
    for n in SENSOR_NAMES {
        let w = wide(n);
        SendMessageW(nc, CB_ADDSTRING_, 0, w.as_ptr() as isize);
    }
    SendMessageW(nc, CB_SETCURSEL_, 0, 0);
    add(hwnd, "BUTTON", "添加", BS_PUSHBUTTON_, 250, y, 70, 26, IDC_ADDBTN);
    y += 34;
    add(hwnd, "BUTTON", "新建主题…", BS_PUSHBUTTON_, 8, y, 100, 26, IDC_NEWTHEME);
    add(hwnd, "BUTTON", "设置背景图…", BS_PUSHBUTTON_, 116, y, 110, 26, IDC_SETBG);
    add(hwnd, "BUTTON", "删除主题…", BS_PUSHBUTTON_, 232, y, 98, 26, IDC_DELTHEME);
    y += 34;
    add(hwnd, "BUTTON", "导入原版主题(.data)…", BS_PUSHBUTTON_, 8, y, 150, 26, IDC_IMPORT);
    y += 32;
    add(hwnd, "BUTTON", "导出主题包(.zip)…", BS_PUSHBUTTON_, 8, y, 156, 26, IDC_EXPORTZIP);
    add(hwnd, "BUTTON", "导入主题包(.zip)…", BS_PUSHBUTTON_, 172, y, 156, 26, IDC_IMPORTZIP);
    y += 32;
    // bar / ring styling
    lab("圆角", 8, y + 2, 36);
    add(hwnd, "EDIT", "", ES_AUTOHSCROLL_ | WS_BORDER_, 50, y, 60, 22, IDC_BARCORNER);
    lab("边宽", 122, y + 2, 36);
    add(hwnd, "EDIT", "", ES_AUTOHSCROLL_ | WS_BORDER_, 164, y, 60, 22, IDC_BARBORDER);
    lab("旋钮", 238, y + 2, 36);
    add(hwnd, "EDIT", "", ES_AUTOHSCROLL_ | WS_BORDER_, 280, y, 54, 22, IDC_BARKNOB);
    y += 28;
    lab("渐变色", 8, y + 2, 50);
    add(hwnd, "EDIT", "", ES_AUTOHSCROLL_ | WS_BORDER_, 60, y, 86, 22, IDC_GRAD);
    add(hwnd, "BUTTON", "圆帽", BS_AUTOCHECKBOX_, 158, y, 62, 22, IDC_ARCHCAPS);
    add(hwnd, "BUTTON", "描边", BS_AUTOCHECKBOX_, 226, y, 62, 22, IDC_ARCHBORDER);
    y += 28;
    lab("分段°", 8, y + 2, 44);
    add(hwnd, "EDIT", "", ES_AUTOHSCROLL_ | WS_BORDER_, 58, y, 50, 22, IDC_ARCHSEG);
    lab("间隔°", 116, y + 2, 44);
    add(hwnd, "EDIT", "", ES_AUTOHSCROLL_ | WS_BORDER_, 166, y, 50, 22, IDC_ARCHGAP);
    y += 28;
    lab("最小", 8, y + 2, 36);
    add(hwnd, "EDIT", "", ES_AUTOHSCROLL_ | WS_BORDER_, 50, y, 60, 22, IDC_MIN);
    lab("最大", 122, y + 2, 36);
    add(hwnd, "EDIT", "", ES_AUTOHSCROLL_ | WS_BORDER_, 164, y, 60, 22, IDC_MAX);
    add(hwnd, "BUTTON", "反向", BS_AUTOCHECKBOX_, 238, y, 70, 22, IDC_INV);
    y += 30;
    add(hwnd, "BUTTON", "撤销", BS_PUSHBUTTON_, 8, y, 48, 24, IDC_UNDO);
    add(hwnd, "BUTTON", "重做", BS_PUSHBUTTON_, 60, y, 48, 24, IDC_REDO);
    add(hwnd, "BUTTON", "复制", BS_PUSHBUTTON_, 112, y, 48, 24, IDC_COPY);
    add(hwnd, "BUTTON", "粘贴", BS_PUSHBUTTON_, 164, y, 48, 24, IDC_PASTE);
    add(hwnd, "BUTTON", "再制", BS_PUSHBUTTON_, 216, y, 48, 24, IDC_DUP);
    add(hwnd, "BUTTON", "删除", BS_PUSHBUTTON_, 268, y, 48, 24, IDC_DEL);
    y += 28;
    add(hwnd, "BUTTON", "左对齐", BS_PUSHBUTTON_, 8, y, 52, 24, IDC_ALIGN);
    add(hwnd, "BUTTON", "水平居中", BS_PUSHBUTTON_, 62, y, 56, 24, IDC_ALIGN + 1);
    add(hwnd, "BUTTON", "右对齐", BS_PUSHBUTTON_, 120, y, 52, 24, IDC_ALIGN + 2);
    add(hwnd, "BUTTON", "上对齐", BS_PUSHBUTTON_, 174, y, 52, 24, IDC_ALIGN + 3);
    add(hwnd, "BUTTON", "垂直居中", BS_PUSHBUTTON_, 228, y, 56, 24, IDC_ALIGN + 4);
    add(hwnd, "BUTTON", "下对齐", BS_PUSHBUTTON_, 286, y, 46, 24, IDC_ALIGN + 5);
    y += 28;
    add(hwnd, "BUTTON", "水平分布", BS_PUSHBUTTON_, 8, y, 70, 24, IDC_DIST);
    add(hwnd, "BUTTON", "垂直分布", BS_PUSHBUTTON_, 82, y, 70, 24, IDC_DIST + 1);
    y += 30;
    add(hwnd, "STATIC", "校验：OK", 0, 8, y, 320, 26, IDC_VALID);
    y += 40;
    add(hwnd, "BUTTON", "应用(写回)", BS_PUSHBUTTON_, 8, y, 150, 28, IDC_APPLY);
    add(hwnd, "BUTTON", "重新载入", BS_PUSHBUTTON_, 168, y, 150, 28, IDC_RELOAD);

    init_state(hwnd, cb);
    // keyboard shortcuts on the item list + 1 s live binding refresh
    let lb = GetDlgItem(hwnd, IDC_LIST as i32);
    let old = SetWindowLongPtrW(lb, GWLP_WNDPROC, list_subclass as usize as isize);
    LIST_OLD_PROC.store(old, Ordering::SeqCst);
    SetTimer(hwnd, 1, 1000, None);
    ShowWindow(hwnd, 5);
    let mut msg: MSG = std::mem::zeroed();
    while GetMessageW(&mut msg, 0, 0, 0) > 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    HWDN.store(0, Ordering::SeqCst);
}

pub fn fake_vals(th: &crate::theme::Theme) -> std::collections::HashMap<String, String> {
    let mut m = std::collections::HashMap::new();
    let defs: &[(&str, &str)] = &[
        ("GpuTemp", "45"),
        ("GpuHotspot", "78"),
        ("GpuMemTemp", "66"),
        ("GpuLoad", "12"),
        ("GpuFan", "900"),
        ("GpuPower", "65"),
        ("GpuFreq", "2650"),
        ("GpuRam", "8.0"),
        ("GpuRamLoad", "10"),
        ("CpuTemp", "45"),
        ("CpuLoad", "8"),
        ("CpuFreq", "4.8"),
        ("CpuFan", "860"),
        ("CpuPower", "53"),
        ("RamLoad", "45"),
        ("RamValue", "14.2G"),
        ("HDDLoad", "3"),
        ("HDDTemp", "34"),
        ("Volume", "50"),
        ("VulomeLoad", "50"),
        ("InternetUp", "0.0"),
        ("InternetDown", "0.0"),
        ("Time", "12:34"),
        ("Date", "2026/1/1"),
        ("Weather", "晴间多云 西北风1级 22℃"),
        ("WaterPump", "----"),
        ("CpuPump", "1450"),
        ("FanCase1", "980"),
        ("FanCase2", "760"),
        ("FanCase3", "0"),
        ("FanCase4", "--"),
        ("Weekday", "星期三"),
        ("WeatherIcon", "2"),
        ("WeatherIconMono", "2"),
        ("WeatherIconLine", "2"),
    ];
    for (k, v) in defs {
        m.insert(k.to_string(), v.to_string());
    }
    // userDefine text from the theme itself
    for g in &th.group_list {
        for it in &g.item_list {
            if it.item_name.starts_with("userDefine") {
                if let Some(v) = &it.value_str {
                    m.insert(it.item_name.clone(), v.clone());
                }
            }
        }
    }
    m
}

unsafe fn init_state(hwnd: HWND, cb: HWND) {
    let cfg_path = CONFIG_PATH.lock().unwrap().clone().unwrap_or_default();
    let themes_dir = cfg_path.parent().unwrap_or(std::path::Path::new(".")).join("themes");
    let names: Vec<String> = std::fs::read_to_string(themes_dir.join("index.json"))
        .ok()
        .and_then(|s| serde_json::from_str(s.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default();
    let cfg: serde_json::Value = std::fs::read_to_string(&cfg_path)
        .ok()
        .and_then(|s| serde_json::from_str(s.trim_start_matches('\u{feff}')).ok())
        .unwrap_or(serde_json::Value::Null);
    let cur = cfg.get("themeIndex").and_then(|v| v.as_i64()).unwrap_or(0) as usize;

    SendMessageW(cb, CB_RESETCONTENT_, 0, 0);
    for n in &names {
        let w = wide(n);
        SendMessageW(cb, CB_ADDSTRING_, 0, w.as_ptr() as isize);
    }
    SendMessageW(cb, CB_SETCURSEL_, cur as usize, 0);

    let fams = crate::gditext::font_families();
    let fcb = GetDlgItem(hwnd, IDC_FONTFAM as i32);
    if fcb != 0 {
        let w0 = wide("默认");
        SendMessageW(fcb, CB_ADDSTRING_, 0, w0.as_ptr() as isize);
        for n in &fams {
            let w = wide(n);
            SendMessageW(fcb, CB_ADDSTRING_, 0, w.as_ptr() as isize);
        }
        SendMessageW(fcb, CB_SETCURSEL_, 0, 0);
    }
    let ctx = Ctx {
        themes_dir,
        theme_names: names,
        theme_dir: PathBuf::new(),
        theme: Default::default(),
        sels: Vec::new(),
        labels: Vec::new(),
        fams,
        pw: 0,
        ph: 0,
        ox: 340,
        oy: 30,
        preview: Vec::new(),
        selected: None,
        multi: Vec::new(),
        dragging: false,
        drag_sel: None,
        drag_dx: 0,
        drag_dy: 0,
        drag_origin: Vec::new(),
        guides: (None, None),
        undo: Vec::new(),
        redo: Vec::new(),
        clip: None,
        live: None,
    };
    *STATE.lock().unwrap() = Some(ctx);
    load_theme(hwnd, cur);
}


/// Keep every element inside the visible canvas (bars/arches account for their own size).
fn clamp_theme(th: &mut crate::theme::Theme) -> bool {
    let (cw, ch) = if th.is_lanscape { (480i32, 320i32) } else { (320i32, 480i32) };
    let mut changed = false;
    for g in &mut th.group_list {
        for it in &mut g.item_list {
            let nx = it.pos_x.clamp(0, cw - 1);
            let ny = it.pos_y.clamp(0, ch - 1);
            if nx != it.pos_x || ny != it.pos_y {
                it.pos_x = nx;
                it.pos_y = ny;
                changed = true;
            }
        }
    }
    for b in &mut th.bar_list {
        let (bw, bh) = if b.vertical { (b.height, b.length) } else { (b.length, b.height) };
        let maxx = (cw - bw.max(1)).max(0);
        let maxy = (ch - bh.max(1)).max(0);
        let nx = b.item.pos_x.clamp(0, maxx);
        let ny = b.item.pos_y.clamp(0, maxy);
        if nx != b.item.pos_x || ny != b.item.pos_y {
            b.item.pos_x = nx;
            b.item.pos_y = ny;
            changed = true;
        }
    }
    for a in &mut th.arch_list {
        let maxx = (cw - a.arch_r.max(1)).max(0);
        let maxy = (ch - a.arch_r.max(1)).max(0);
        let nx = a.item.pos_x.clamp(0, maxx);
        let ny = a.item.pos_y.clamp(0, maxy);
        if nx != a.item.pos_x || ny != a.item.pos_y {
            a.item.pos_x = nx;
            a.item.pos_y = ny;
            changed = true;
        }
    }
    changed
}

unsafe fn load_theme(hwnd: HWND, idx: usize) {
    let mut need_save = false;
    {
        let mut guard = STATE.lock().unwrap();
        let Some(ctx) = guard.as_mut() else { return };
        let Some(name) = ctx.theme_names.get(idx).cloned() else { return };
        let dir = ctx.themes_dir.join(&name);
        match crate::theme::Theme::load(&dir.join("theme.json")) {
            Ok(mut th) => {
                let (cw, ch) = if th.is_lanscape { (480i32, 320i32) } else { (320i32, 480i32) };
                let mut clamped = false;
                for g in &mut th.group_list {
                    for it in &mut g.item_list {
                        if it.pos_x > cw - 1 {
                            it.pos_x = cw - 1;
                            clamped = true;
                        }
                        if it.pos_y > ch - 1 {
                            it.pos_y = ch - 1;
                            clamped = true;
                        }
                    }
                }
                for b in &mut th.bar_list {
                    if b.item.pos_x > cw - 1 {
                        b.item.pos_x = cw - 1;
                        clamped = true;
                    }
                    if b.item.pos_y > ch - 1 {
                        b.item.pos_y = ch - 1;
                        clamped = true;
                    }
                }
                for a in &mut th.arch_list {
                    if a.item.pos_x > cw - 1 {
                        a.item.pos_x = cw - 1;
                        clamped = true;
                    }
                    if a.item.pos_y > ch - 1 {
                        a.item.pos_y = ch - 1;
                        clamped = true;
                    }
                }
                clamped |= clamp_theme(&mut th);
                ctx.theme_dir = dir;
                ctx.theme = th;
                rebuild_labels(ctx);
                need_save = clamped;
            }
            Err(e) => {
                eprintln!("editor load: {e}");
                return;
            }
        }
    }
    if need_save {
        save_theme();
    }
    // window size for preview
    let (cw, ch) = {
        let g = STATE.lock().unwrap();
        let ctx = g.as_ref().unwrap();
        if ctx.theme.is_lanscape { (480i32, 320i32) } else { (320i32, 480i32) }
    };
    SetWindowPos(hwnd, 0, 0, 0, 340 + cw + 30, (30 + ch + 190).max(1000), SWP_NOMOVE | SWP_NOZORDER);
    refresh_list(hwnd, 0);
    render_preview(hwnd);
    show_validation(hwnd);
    InvalidateRect(hwnd, std::ptr::null(), 0);
}

fn rebuild_labels(ctx: &mut Ctx) {
    ctx.sels.clear();
    ctx.labels.clear();
    let th = &ctx.theme;
    for (gi, g) in th.group_list.iter().enumerate() {
        for (ii, it) in g.item_list.iter().enumerate() {
            ctx.sels.push(Sel::GroupItem(gi, ii));
            ctx.labels.push(format!(
                "{}/{} {}{}",
                g.group_name,
                it.item_name,
                it.cn_name.clone().unwrap_or_default(),
                if it.enabled { "" } else { " [off]" }
            ));
        }
    }
    for (bi, b) in th.bar_list.iter().enumerate() {
        ctx.sels.push(Sel::Bar(bi));
        ctx.labels.push(format!(
            "[条] {} {}{}",
            b.item.item_name,
            b.item.cn_name.clone().unwrap_or_default(),
            if b.item.enabled { "" } else { " [off]" }
        ));
    }
    for (ai, a) in th.arch_list.iter().enumerate() {
        ctx.sels.push(Sel::Arch(ai));
        ctx.labels.push(format!(
            "[弧] {} {}{}",
            a.item.item_name,
            a.item.cn_name.clone().unwrap_or_default(),
            if a.item.enabled { "" } else { " [off]" }
        ));
    }
}

unsafe fn refresh_list(hwnd: HWND, select: i32) {
    let labels = {
        let g = STATE.lock().unwrap();
        g.as_ref().map(|c| c.labels.clone()).unwrap_or_default()
    };
    let lb = GetDlgItem(hwnd, IDC_LIST as i32);
    SendMessageW(lb, LB_RESETCONTENT_, 0, 0);
    for l in &labels {
        let w = wide(l);
        SendMessageW(lb, LB_ADDSTRING_, 0, w.as_ptr() as isize);
    }
    if !labels.is_empty() {
        let s = if select < 0 { 0 } else { (select as usize).min(labels.len() - 1) };
        SendMessageW(lb, LB_SETCURSEL_, s, 0);
        if let Some(ctx) = STATE.lock().unwrap().as_mut() {
            ctx.selected = Some(s);
            ctx.multi = vec![s];
        }
        fill_fields(hwnd, s);
    }
}

unsafe fn render_preview(hwnd: HWND) {
    let (th, dir) = {
        let g = STATE.lock().unwrap();
        let Some(ctx) = g.as_ref() else { return };
        (ctx.theme.clone(), ctx.theme_dir.clone())
    };
    let (w, h) = if th.is_lanscape { (480usize, 320usize) } else { (320usize, 480usize) };
    let vals = fake_vals(&th);
    let mut tr = match crate::gditext::TextRender::new(w, h) {
        Ok(t) => t,
        Err(e) => {
            elog(&format!("TextRender err {e}"));
            return;
        }
    };
    let canvas = match crate::render::render_theme(&th, &dir, &mut tr, &vals) {
        Ok(c) => c,
        Err(e) => {
            elog(&format!("render err {e}"));
            return;
        }
    };
    elog(&format!("render_preview ok {}x{} dir={}", canvas.w, canvas.h, dir.display()));
    let mut px = Vec::with_capacity(w * h);
    for p in &canvas.px {
        let (r, g, b) = crate::render::un565(*p);
        px.push(0xFF00_0000u32 | ((r as u32) << 16) | ((g as u32) << 8) | b as u32);
    }
    if let Some(ctx) = STATE.lock().unwrap().as_mut() {
        ctx.pw = w as i32;
        ctx.ph = h as i32;
        ctx.preview = px;
    }
    let _ = hwnd;
}

unsafe fn draw_preview(hdc: HDC) {
    let g = STATE.lock().unwrap();
    let Some(ctx) = g.as_ref() else {
        elog("draw_preview: no ctx");
        return;
    };
    elog(&format!("draw_preview pw={} ph={} ox={} oy={} len={}", ctx.pw, ctx.ph, ctx.ox, ctx.oy, ctx.preview.len()));
    if ctx.preview.is_empty() || ctx.pw == 0 {
        return;
    }
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth = ctx.pw;
    bi.bmiHeader.biHeight = -ctx.ph;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    bi.bmiHeader.biCompression = BI_RGB;
    StretchDIBits(
        hdc,
        ctx.ox,
        ctx.oy,
        ctx.pw,
        ctx.ph,
        0,
        0,
        ctx.pw,
        ctx.ph,
        ctx.preview.as_ptr() as *const std::ffi::c_void,
        &bi,
        DIB_RGB_COLORS,
        SRCCOPY,
    );
    // highlight every selected item (green), primary slightly thicker
    let mut sel_idxs: Vec<usize> = ctx.multi.clone();
    if sel_idxs.is_empty() {
        if let Some(i) = ctx.selected {
            sel_idxs.push(i);
        }
    }
    let pen = CreatePen(PS_SOLID, 2, 0x0000FF00);
    let old = SelectObject(hdc, pen);
    let hollow = GetStockObject(HOLLOW_BRUSH as i32);
    let oldb = SelectObject(hdc, hollow);
    for idx in sel_idxs {
        if let Some(sel) = ctx.sels.get(idx).copied() {
            if let Some((bx, by, bw, bh)) = item_box(ctx, sel) {
                let x1 = ctx.ox + bx;
                let y1 = ctx.oy + by;
                let _ = Rectangle(hdc, x1 - 2, y1 - 2, x1 + bw + 2, y1 + bh + 2);
            }
        }
    }
    SelectObject(hdc, oldb);
    SelectObject(hdc, old);
    DeleteObject(pen);
    // snap guides (yellow)
    let gpen = CreatePen(PS_DOT, 1, 0x0000FFFF);
    let gold = SelectObject(hdc, gpen);
    if let Some(gx) = ctx.guides.0 {
        let x = ctx.ox + gx;
        let _ = MoveToEx(hdc, x, ctx.oy, std::ptr::null_mut());
        let _ = LineTo(hdc, x, ctx.oy + ctx.ph);
    }
    if let Some(gy) = ctx.guides.1 {
        let y = ctx.oy + gy;
        let _ = MoveToEx(hdc, ctx.ox, y, std::ptr::null_mut());
        let _ = LineTo(hdc, ctx.ox + ctx.pw, y);
    }
    SelectObject(hdc, gold);
    DeleteObject(gpen);
}


static PROMPT_RES: Mutex<Option<String>> = Mutex::new(None);

unsafe extern "system" fn prompt_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND_ => {
            let id = (wparam & 0xFFFF) as usize;
            if id == 502 {
                let t = ctl_text(hwnd, 501);
                *PROMPT_RES.lock().unwrap() = Some(t);
                DestroyWindow(hwnd);
            } else if id == 503 {
                DestroyWindow(hwnd);
            }
            0
        }
        WM_TIMER_ => {
            tick_live(hwnd);
            0
        }
        WM_CLOSE_ => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY_ => {
            KillTimer(hwnd, 1);
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn prompt_name(owner: HWND, default_text: &str) -> Option<String> {
    *PROMPT_RES.lock().unwrap() = None;
    let hinst = GetModuleHandleW(std::ptr::null());
    let cls = wide("DeskHUDPrompt");
    let wc = WNDCLASSW {
        style: 0,
        lpfnWndProc: Some(prompt_proc),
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
    let title = wide("新建主题");
    let hwnd = CreateWindowExW(
        0,
        cls.as_ptr(),
        title.as_ptr(),
        WS_CAPTION_ | WS_SYSMENU_,
        400,
        300,
        340,
        160,
        owner,
        0,
        hinst,
        std::ptr::null(),
    );
    if hwnd == 0 {
        return None;
    }
    add(hwnd, "STATIC", "主题名称：", 0, 12, 14, 90, 20, 0);
    let ed = add(hwnd, "EDIT", default_text, ES_AUTOHSCROLL_ | WS_BORDER_ | WS_TABSTOP_, 12, 40, 300, 24, 501);
    add(hwnd, "BUTTON", "确定", BS_PUSHBUTTON_, 130, 86, 80, 28, 502);
    add(hwnd, "BUTTON", "取消", BS_PUSHBUTTON_, 220, 86, 80, 28, 503);
    ShowWindow(hwnd, 5);
    SetFocus(ed);
    let mut msg: MSG = std::mem::zeroed();
    while GetMessageW(&mut msg, 0, 0, 0) > 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    PROMPT_RES.lock().unwrap().clone()
}

unsafe fn msg_box(hwnd: HWND, text: &str) {
    let t = wide(text);
    let c = wide("提示");
    MessageBoxW(hwnd, t.as_ptr(), c.as_ptr(), 0);
}

fn set_config_theme_index(idx: usize) {
    if let Some(p) = CONFIG_PATH.lock().unwrap().clone() {
        if let Ok(s) = std::fs::read_to_string(&p) {
            if let Ok(mut v) = serde_json::from_str::<serde_json::Value>(s.trim_start_matches('\u{feff}')) {
                v["themeIndex"] = serde_json::json!(idx);
                if let Ok(ns) = serde_json::to_string_pretty(&v) {
                    let _ = std::fs::write(&p, ns);
                    crate::settings::request_reload();
                }
            }
        }
    }
}

/// Create a brand-new (empty) theme folder + theme.json + index entry and select it.
unsafe fn new_theme(hwnd: HWND) {
    let def = {
        let g = STATE.lock().unwrap();
        let names: Vec<String> = g.as_ref().map(|c| c.theme_names.clone()).unwrap_or_default();
        let mut i = 1;
        loop {
            let cand = if i == 1 { "新主题".to_string() } else { format!("新主题{}", i) };
            if !names.contains(&cand) {
                break cand;
            }
            i += 1;
        }
    };
    EnableWindow(hwnd, 0);
    let picked = prompt_name(hwnd, &def);
    EnableWindow(hwnd, 1);
    let Some(name) = picked else { return };
    let name = name.trim().to_string();
    if name.is_empty() {
        return;
    }
    let (themes_dir, mut names) = {
        let g = STATE.lock().unwrap();
        match g.as_ref() {
            Some(c) => (c.themes_dir.clone(), c.theme_names.clone()),
            None => return,
        }
    };
    if names.iter().any(|n| n == &name) {
        msg_box(hwnd, "已存在同名主题，请换个名字");
        return;
    }
    let dir = themes_dir.join(&name);
    if let Err(e) = std::fs::create_dir_all(&dir) {
        msg_box(hwnd, &format!("创建目录失败: {e}"));
        return;
    }
    let mut th = crate::theme::Theme::default();
    th.name = name.clone();
    th.is_lanscape = false;
    th.device_index = 1;
    th.group_list.push(crate::theme::TGroup {
        enabled: true,
        group_name: "group1".to_string(),
        back_img: None,
        base_x: 0,
        base_y: 0,
        item_list: Vec::new(),
    });
    match serde_json::to_string(&th) {
        Ok(js) => {
            if let Err(e) = std::fs::write(dir.join("theme.json"), js) {
                msg_box(hwnd, &format!("写入 theme.json 失败: {e}"));
                return;
            }
        }
        Err(e) => {
            msg_box(hwnd, &format!("序列化失败: {e}"));
            return;
        }
    }
    names.push(name.clone());
    if let Ok(s) = serde_json::to_string(&names) {
        let _ = std::fs::write(themes_dir.join("index.json"), s);
    }
    if let Some(c) = STATE.lock().unwrap().as_mut() {
        c.theme_names = names.clone();
    }
    let cb = GetDlgItem(hwnd, IDC_THEME as i32);
    SendMessageW(cb, CB_RESETCONTENT_, 0, 0);
    for n in &names {
        let w = wide(n);
        SendMessageW(cb, CB_ADDSTRING_, 0, w.as_ptr() as isize);
    }
    let new_idx = names.len() - 1;
    SendMessageW(cb, CB_SETCURSEL_, new_idx, 0);
    load_theme(hwnd, new_idx);
    set_config_theme_index(new_idx);
}

/// Pick an image file, resize it to the screen size and set it as the theme background.
unsafe fn set_background(hwnd: HWND) {
    let filter: Vec<u16> = "图片 (*.png;*.jpg;*.jpeg;*.bmp)\0*.png;*.jpg;*.jpeg;*.bmp\0所有文件 (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "选择背景图片\0".encode_utf16().collect();
    let mut file_buf = [0u16; 1024];
    let mut ofn: OPENFILENAMEW = std::mem::zeroed();
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = hwnd;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.nFilterIndex = 1;
    ofn.lpstrFile = file_buf.as_mut_ptr();
    ofn.nMaxFile = 1024;
    ofn.lpstrTitle = title.as_ptr();
    ofn.Flags = 0x4 | 0x800 | 0x1000 | 0x80000; // HIDEREADONLY | PATHMUSTEXIST | FILEMUSTEXIST | EXPLORER
    if GetOpenFileNameW(&mut ofn) == 0 {
        return;
    }
    let end = file_buf.iter().position(|&c| c == 0).unwrap_or(0);
    let path = String::from_utf16_lossy(&file_buf[..end]);
    let img = match image::open(&path) {
        Ok(i) => i,
        Err(e) => {
            msg_box(hwnd, &format!("无法读取图片: {e}"));
            return;
        }
    };
    let (w, h, dir) = {
        let g = STATE.lock().unwrap();
        match g.as_ref() {
            Some(c) => (c.pw.max(1) as u32, c.ph.max(1) as u32, c.theme_dir.clone()),
            None => return,
        }
    };
    let resized = img.resize_to_fill(w, h, image::imageops::FilterType::Lanczos3);
    let out = dir.join("bg.png");
    if let Err(e) = resized.save(&out) {
        msg_box(hwnd, &format!("保存背景失败: {e}"));
        return;
    }
    {
        let mut g = STATE.lock().unwrap();
        if let Some(c) = g.as_mut() {
            c.theme.back_img = Some("bg.png".to_string());
        }
    }
    save_theme();
    render_preview(hwnd);
    InvalidateRect(hwnd, std::ptr::null(), 0);
}


/// Delete the currently selected theme: confirm -> remove folder -> drop from index -> switch to another.

/// Import an original UsbMonitor theme file (.data) via the external themedump.exe tool.
unsafe fn import_theme(hwnd: HWND) {
    let filter: Vec<u16> = "原版主题 (*.data)\0*.data\0所有文件 (*.*)\0*.*\0\0".encode_utf16().collect();
    let title: Vec<u16> = "选择原版主题文件 (.data)\0".encode_utf16().collect();
    let mut file_buf = [0u16; 1024];
    let mut ofn: OPENFILENAMEW = std::mem::zeroed();
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = hwnd;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.nFilterIndex = 1;
    ofn.lpstrFile = file_buf.as_mut_ptr();
    ofn.nMaxFile = 1024;
    ofn.lpstrTitle = title.as_ptr();
    ofn.Flags = 0x4 | 0x800 | 0x1000 | 0x80000;
    if GetOpenFileNameW(&mut ofn) == 0 {
        return;
    }
    let end = file_buf.iter().position(|&c| c == 0).unwrap_or(0);
    let path = String::from_utf16_lossy(&file_buf[..end]);
    let stem = std::path::Path::new(&path)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    // locate themedump.exe: next to the exe, in <exe>/tools/themedump, or ../tools/themedump
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_default();
    let cands = [
        exe_dir.join("themedump.exe"),
        exe_dir.join("tools").join("themedump").join("themedump.exe"),
        exe_dir.join("..").join("tools").join("themedump").join("themedump.exe"),
    ];
    let Some(tool) = cands.iter().find(|p| p.exists()) else {
        msg_box(hwnd, "未找到 themedump.exe（请先用 tools/themedump/build.cmd 编译，并把 themedump.exe + usb_hid.dll 放到 exe 同目录或 tools/themedump 目录）");
        return;
    };
    let themes_dir = {
        let g = STATE.lock().unwrap();
        match g.as_ref() {
            Some(c) => c.themes_dir.clone(),
            None => return,
        }
    };
    match std::process::Command::new(tool).arg(&path).arg(&themes_dir).output() {
        Ok(o) if o.status.success() => {}
        Ok(o) => {
            let out = String::from_utf8_lossy(&o.stdout);
            msg_box(hwnd, &format!("转换失败：{}", out.trim()));
            return;
        }
        Err(e) => {
            msg_box(hwnd, &format!("无法运行 themedump.exe：{e}"));
            return;
        }
    }
    // reload the theme index and select the imported theme
    let names: Vec<String> = std::fs::read_to_string(themes_dir.join("index.json"))
        .ok()
        .and_then(|s| serde_json::from_str(s.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default();
    if names.is_empty() {
        msg_box(hwnd, "导入后 index.json 读取失败");
        return;
    }
    if let Some(c) = STATE.lock().unwrap().as_mut() {
        c.theme_names = names.clone();
    }
    let cb = GetDlgItem(hwnd, IDC_THEME as i32);
    SendMessageW(cb, CB_RESETCONTENT_, 0, 0);
    for n in &names {
        let w = wide(n);
        SendMessageW(cb, CB_ADDSTRING_, 0, w.as_ptr() as isize);
    }
    let sel = names.iter().position(|n| n == &stem).unwrap_or(names.len() - 1);
    SendMessageW(cb, CB_SETCURSEL_, sel, 0);
    load_theme(hwnd, sel);
    set_config_theme_index(sel);
}

unsafe fn delete_theme(hwnd: HWND) {
    let cb = GetDlgItem(hwnd, IDC_THEME as i32);
    let idx = SendMessageW(cb, CB_GETCURSEL_, 0, 0);
    if idx < 0 {
        return;
    }
    let idx = idx as usize;
    let (themes_dir, mut names) = {
        let g = STATE.lock().unwrap();
        match g.as_ref() {
            Some(c) => (c.themes_dir.clone(), c.theme_names.clone()),
            None => return,
        }
    };
    if names.len() <= 1 {
        msg_box(hwnd, "至少保留一个主题");
        return;
    }
    let Some(name) = names.get(idx).cloned() else { return };
    let msg = format!("确定删除主题「{}」吗？\n文件夹及其中图片会被永久删除。", name);
    let t = wide(&msg);
    let c = wide("删除主题");
    // MB_YESNO (0x4) | MB_ICONWARNING (0x30)
    if MessageBoxW(hwnd, t.as_ptr(), c.as_ptr(), 0x4 | 0x30) != 6 {
        return;
    }
    let dir = themes_dir.join(&name);
    if dir.is_dir() {
        if let Err(e) = std::fs::remove_dir_all(&dir) {
            msg_box(hwnd, &format!("删除失败: {e}"));
            return;
        }
    }
    names.remove(idx);
    if let Ok(js) = serde_json::to_string(&names) {
        let _ = std::fs::write(themes_dir.join("index.json"), js);
    }
    if let Some(c) = STATE.lock().unwrap().as_mut() {
        c.theme_names = names.clone();
    }
    SendMessageW(cb, CB_RESETCONTENT_, 0, 0);
    for n in &names {
        let w = wide(n);
        SendMessageW(cb, CB_ADDSTRING_, 0, w.as_ptr() as isize);
    }
    let sel = idx.min(names.len() - 1);
    SendMessageW(cb, CB_SETCURSEL_, sel, 0);
    load_theme(hwnd, sel);
    set_config_theme_index(sel);
}

unsafe fn ctl_text(hwnd: HWND, id: usize) -> String {
    let h = GetDlgItem(hwnd, id as i32);
    let mut buf = [0u16; 256];
    let n = GetWindowTextW(h, buf.as_mut_ptr(), 256);
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

unsafe fn set_text(hwnd: HWND, id: usize, t: &str) {
    let h = GetDlgItem(hwnd, id as i32);
    let w = wide(t);
    SetWindowTextW(h, w.as_ptr());
}

unsafe fn fill_fields(hwnd: HWND, sel_idx: usize) {
    let g = STATE.lock().unwrap();
    let Some(ctx) = g.as_ref() else { return };
    let Some(sel) = ctx.sels.get(sel_idx).copied() else { return };
    let (pos_x, pos_y, size, color, interval, str_len, enabled, value, fam_opt) = match sel {
        Sel::GroupItem(gi, ii) => {
            let it = &ctx.theme.group_list[gi].item_list[ii];
            let f = it.font.clone().unwrap_or_default();
            (it.pos_x, it.pos_y, f.size, f.color, f.interval, it.str_len, it.enabled, it.value_str.clone().unwrap_or_default(), f.family.clone())
        }
        Sel::Bar(bi) => {
            let b = &ctx.theme.bar_list[bi];
            let f = b.item.font.clone().unwrap_or_default();
            (b.item.pos_x, b.item.pos_y, f.size, f.color, f.interval, b.item.str_len, b.item.enabled, b.item.value_str.clone().unwrap_or_default(), f.family.clone())
        }
        Sel::Arch(ai) => {
            let a = &ctx.theme.arch_list[ai];
            let f = a.item.font.clone().unwrap_or_default();
            (a.item.pos_x, a.item.pos_y, f.size, f.color, f.interval, a.item.str_len, a.item.enabled, a.item.value_str.clone().unwrap_or_default(), f.family.clone())
        }
    };
    let fam_sel: usize = match &fam_opt {
        Some(n) => ctx.fams.iter().position(|x| x.eq_ignore_ascii_case(n)).map(|i| i + 1).unwrap_or(0),
        None => 0,
    };
    let bar_dims: Option<(i32, i32)> = match sel {
        Sel::Bar(bi) => Some((ctx.theme.bar_list[bi].length, ctx.theme.bar_list[bi].height)),
        _ => None,
    };
    let bar_auto = match sel {
        Sel::Bar(bi) => ctx.theme.bar_list[bi].auto_color,
        _ => false,
    };
    let bar_vert = match sel {
        Sel::Bar(bi) => ctx.theme.bar_list[bi].vertical,
        _ => false,
    };
    let bar_style = match sel {
        Sel::Bar(bi) => {
            let b = &ctx.theme.bar_list[bi];
            (b.corner_radius, b.border_width, b.knob_size)
        }
        _ => (0, 0, 0),
    };
    let arch_style = match sel {
        Sel::Arch(ai) => {
            let a = &ctx.theme.arch_list[ai];
            (a.round_caps, a.border, a.seg_deg, a.seg_gap_deg)
        }
        _ => (false, false, 0, 0),
    };
    let grad_hex = match sel {
        Sel::Bar(bi) => ctx.theme.bar_list[bi].grad_to,
        Sel::Arch(ai) => ctx.theme.arch_list[ai].grad_to,
        _ => None,
    }
    .map(|c| format!("{:02X}{:02X}{:02X}", c[0], c[1], c[2]))
    .unwrap_or_default();
    let (bmin, bmax, binv) = match sel {
        Sel::Bar(bi) => (ctx.theme.bar_list[bi].item.min_value, ctx.theme.bar_list[bi].item.max_value, ctx.theme.bar_list[bi].item.invert),
        Sel::Arch(ai) => (ctx.theme.arch_list[ai].item.min_value, ctx.theme.arch_list[ai].item.max_value, ctx.theme.arch_list[ai].item.invert),
        Sel::GroupItem(gi, ii) => {
            let it = &ctx.theme.group_list[gi].item_list[ii];
            (it.min_value, it.max_value, it.invert)
        }
    };
    drop(g);
    match bar_dims {
        Some((bl, bh)) => {
            set_text(hwnd, IDC_BARLEN, &bl.to_string());
            set_text(hwnd, IDC_BARHEIGHT, &bh.to_string());
        }
        None => {
            set_text(hwnd, IDC_BARLEN, "");
            set_text(hwnd, IDC_BARHEIGHT, "");
        }
    }
    set_text(hwnd, IDC_VALUE, &value);
    set_text(hwnd, IDC_X, &pos_x.to_string());
    set_text(hwnd, IDC_Y, &pos_y.to_string());
    set_text(hwnd, IDC_SIZE, &size.to_string());
    set_text(hwnd, IDC_INTERVAL, &interval.to_string());
    set_text(hwnd, IDC_COLOR, &format!("{:02X}{:02X}{:02X}", color[0], color[1], color[2]));
    set_text(hwnd, IDC_STRLEN, &str_len.to_string());
    let chk = GetDlgItem(hwnd, IDC_ENABLED as i32);
    SendMessageW(chk, BM_SETCHECK_, if enabled { 1 } else { 0 }, 0);
    let chk_auto = GetDlgItem(hwnd, IDC_BARAUTO as i32);
    SendMessageW(chk_auto, BM_SETCHECK_, if bar_auto { 1 } else { 0 }, 0);
    let chk_vert = GetDlgItem(hwnd, IDC_BARVERT as i32);
    SendMessageW(chk_vert, BM_SETCHECK_, if bar_vert { 1 } else { 0 }, 0);
    // bar-only / arch-only / binding controls
    let is_bar = if bar_dims.is_some() { 1 } else { 0 };
    for id in [IDC_BARLEN, IDC_BARHEIGHT, IDC_BARAUTO, IDC_BARVERT, IDC_BARCORNER, IDC_BARBORDER, IDC_BARKNOB] {
        EnableWindow(GetDlgItem(hwnd, id as i32), is_bar);
    }
    let is_arch = if matches!(sel, Sel::Arch(_)) { 1 } else { 0 };
    for id in [IDC_ARCHCAPS, IDC_ARCHBORDER, IDC_ARCHSEG, IDC_ARCHGAP] {
        EnableWindow(GetDlgItem(hwnd, id as i32), is_arch);
    }
    for id in [IDC_GRAD, IDC_MIN, IDC_MAX, IDC_INV] {
        EnableWindow(GetDlgItem(hwnd, id as i32), if is_bar == 1 || is_arch == 1 { 1 } else { 0 });
    }
    set_text(hwnd, IDC_BARCORNER, &bar_style.0.to_string());
    set_text(hwnd, IDC_BARBORDER, &bar_style.1.to_string());
    set_text(hwnd, IDC_BARKNOB, &bar_style.2.to_string());
    set_text(hwnd, IDC_GRAD, &grad_hex);
    SendMessageW(GetDlgItem(hwnd, IDC_ARCHCAPS as i32), BM_SETCHECK_, if arch_style.0 { 1 } else { 0 }, 0);
    SendMessageW(GetDlgItem(hwnd, IDC_ARCHBORDER as i32), BM_SETCHECK_, if arch_style.1 { 1 } else { 0 }, 0);
    set_text(hwnd, IDC_ARCHSEG, &arch_style.2.to_string());
    set_text(hwnd, IDC_ARCHGAP, &arch_style.3.to_string());
    set_text(hwnd, IDC_MIN, &format!("{}", bmin));
    set_text(hwnd, IDC_MAX, &format!("{}", if bmax > 0.0 { bmax } else { 100.0 }));
    SendMessageW(GetDlgItem(hwnd, IDC_INV as i32), BM_SETCHECK_, if binv { 1 } else { 0 }, 0);
    let fcb2 = GetDlgItem(hwnd, IDC_FONTFAM as i32);
    SendMessageW(fcb2, CB_SETCURSEL_, fam_sel, 0);
}

unsafe fn save_theme() {
    let g = STATE.lock().unwrap();
    let Some(ctx) = g.as_ref() else { return };
    let path = ctx.theme_dir.join("theme.json");
    match serde_json::to_string(&ctx.theme) {
        Ok(s) => {
            if let Err(e) = std::fs::write(&path, s) {
                eprintln!("editor save: {e}");
            } else {
                crate::settings::request_reload();
            }
        }
        Err(e) => eprintln!("editor serialize: {e}"),
    }
}

fn apply_size_preset(f: &mut crate::theme::FontCfg, size: i32, typed_interval: i32) {
    f.size = size;
    match size_preset(size) {
        Some((iv, w, h, ox, oy)) => {
            f.interval = iv;
            f.w = w;
            f.h = h;
            f.offset_x = ox;
            f.offset_y = oy;
        }
        None => {
            f.interval = typed_interval;
        }
    }
}

unsafe fn apply_fields(hwnd: HWND) {
    let lb = GetDlgItem(hwnd, IDC_LIST as i32);
    let idx = SendMessageW(lb, LB_GETCURSEL_, 0, 0);
    if idx < 0 {
        return;
    }
    let sel_idx = idx as usize;
    let value = ctl_text(hwnd, IDC_VALUE);
    let x: i32 = ctl_text(hwnd, IDC_X).trim().parse().unwrap_or(0);
    let y: i32 = ctl_text(hwnd, IDC_Y).trim().parse().unwrap_or(0);
    let size: i32 = ctl_text(hwnd, IDC_SIZE).trim().parse().unwrap_or(24);
    let interval: i32 = ctl_text(hwnd, IDC_INTERVAL).trim().parse().unwrap_or(14);
    let str_len: i32 = ctl_text(hwnd, IDC_STRLEN).trim().parse().unwrap_or(0);
    let blen: i32 = ctl_text(hwnd, IDC_BARLEN).trim().parse().unwrap_or(0);
    let bhgt: i32 = ctl_text(hwnd, IDC_BARHEIGHT).trim().parse().unwrap_or(0);
    let fam_sel = SendMessageW(GetDlgItem(hwnd, IDC_FONTFAM as i32), CB_GETCURSEL_, 0, 0);
    let col_s = ctl_text(hwnd, IDC_COLOR);
    let col_s = col_s.trim();
    let mut color = [255u8, 255, 255, 255];
    if col_s.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&col_s[0..2], 16),
            u8::from_str_radix(&col_s[2..4], 16),
            u8::from_str_radix(&col_s[4..6], 16),
        ) {
            color = [r, g, b, 255];
        }
    }
    let chk = GetDlgItem(hwnd, IDC_ENABLED as i32);
    let enabled = SendMessageW(chk, BM_GETCHECK_, 0, 0) != 0;
    let auto_col = SendMessageW(GetDlgItem(hwnd, IDC_BARAUTO as i32), BM_GETCHECK_, 0, 0) != 0;
    let vert_bar = SendMessageW(GetDlgItem(hwnd, IDC_BARVERT as i32), BM_GETCHECK_, 0, 0) != 0;
    let corner: i32 = ctl_text(hwnd, IDC_BARCORNER).trim().parse().unwrap_or(0);
    let border_w: i32 = ctl_text(hwnd, IDC_BARBORDER).trim().parse().unwrap_or(0);
    let knob: i32 = ctl_text(hwnd, IDC_BARKNOB).trim().parse().unwrap_or(0);
    let caps = SendMessageW(GetDlgItem(hwnd, IDC_ARCHCAPS as i32), BM_GETCHECK_, 0, 0) != 0;
    let arch_border = SendMessageW(GetDlgItem(hwnd, IDC_ARCHBORDER as i32), BM_GETCHECK_, 0, 0) != 0;
    let seg_deg: i32 = ctl_text(hwnd, IDC_ARCHSEG).trim().parse().unwrap_or(0);
    let seg_gap: i32 = ctl_text(hwnd, IDC_ARCHGAP).trim().parse().unwrap_or(0);
    let inv = SendMessageW(GetDlgItem(hwnd, IDC_INV as i32), BM_GETCHECK_, 0, 0) != 0;
    let bmin: f32 = ctl_text(hwnd, IDC_MIN).trim().parse().unwrap_or(0.0);
    let bmax: f32 = ctl_text(hwnd, IDC_MAX).trim().parse().unwrap_or(100.0);
    let grad_to: Option<[u8; 4]> = {
        let g = ctl_text(hwnd, IDC_GRAD);
        let g = g.trim().trim_start_matches('#');
        if g.len() == 6 {
            let p = (
                u8::from_str_radix(&g[0..2], 16),
                u8::from_str_radix(&g[2..4], 16),
                u8::from_str_radix(&g[4..6], 16),
            );
            match p {
                (Ok(r), Ok(gg), Ok(b)) => Some([r, gg, b, 255]),
                _ => None,
            }
        } else {
            None
        }
    };

    {
        let mut g = STATE.lock().unwrap();
        let Some(ctx) = g.as_mut() else { return };
        let Some(sel) = ctx.sels.get(sel_idx).copied() else { return };
        push_undo(ctx);
        let (cw, ch) = if ctx.theme.is_lanscape { (480i32, 320i32) } else { (320i32, 480i32) };
        let x = x.clamp(0, cw - 1);
        let y = y.clamp(0, ch - 1);
        let fam_name: Option<String> = if fam_sel > 0 { ctx.fams.get((fam_sel - 1) as usize).cloned() } else { None };
        match sel {
            Sel::GroupItem(gi, ii) => {
                let it = &mut ctx.theme.group_list[gi].item_list[ii];
                it.pos_x = x;
                it.pos_y = y;
                it.enabled = enabled;
                it.str_len = str_len;
                it.value_str = if value.is_empty() { None } else { Some(value) };
                it.min_value = bmin;
                it.max_value = bmax;
                it.invert = inv;
                if let Some(f) = &mut it.font {
                    f.size = size;
                    f.color = color;
                    apply_size_preset(f, size, interval);
                    f.family = fam_name.clone();
                }
            }
            Sel::Bar(bi) => {
                let b = &mut ctx.theme.bar_list[bi];
                b.item.pos_x = x;
                b.item.pos_y = y;
                b.item.enabled = enabled;
                b.item.str_len = str_len;
                if blen > 0 {
                    b.length = blen;
                }
                if bhgt > 0 {
                    b.height = bhgt;
                }
                b.auto_color = auto_col;
                b.vertical = vert_bar;
                b.corner_radius = corner.max(0);
                b.border_width = border_w.max(0);
                b.knob_size = knob.max(0);
                b.grad_to = grad_to;
                b.item.min_value = bmin;
                b.item.max_value = bmax;
                b.item.invert = inv;
                if let Some(f) = &mut b.item.font {
                    f.size = size;
                    f.color = color;
                    apply_size_preset(f, size, interval);
                    f.family = fam_name.clone();
                }
            }
            Sel::Arch(ai) => {
                let a = &mut ctx.theme.arch_list[ai];
                a.item.pos_x = x;
                a.item.pos_y = y;
                a.item.enabled = enabled;
                a.item.str_len = str_len;
                a.round_caps = caps;
                a.border = arch_border;
                a.seg_deg = seg_deg.max(0);
                a.seg_gap_deg = seg_gap.max(0);
                a.grad_to = grad_to;
                a.item.min_value = bmin;
                a.item.max_value = bmax;
                a.item.invert = inv;
                if let Some(f) = &mut a.item.font {
                    f.size = size;
                    f.color = color;
                    apply_size_preset(f, size, interval);
                    f.family = fam_name.clone();
                }
            }
        }
    }
    if let Some(c) = STATE.lock().unwrap().as_mut() {
        clamp_theme(&mut c.theme);
    }
    save_theme();
    fill_fields(hwnd, sel_idx);
    render_preview(hwnd);
    show_validation(hwnd);
    InvalidateRect(hwnd, std::ptr::null(), 0);
}

unsafe fn add_item(hwnd: HWND) {
    let nc = GetDlgItem(hwnd, IDC_NEWNAME as i32);
    let ni = SendMessageW(nc, CB_GETCURSEL_, 0, 0);
    if ni < 0 {
        return;
    }
    let name = SENSOR_NAMES.get(ni as usize).copied().unwrap_or("GpuPower").to_string();
    let lb = GetDlgItem(hwnd, IDC_LIST as i32);
    let cur = SendMessageW(lb, LB_GETCURSEL_, 0, 0);
    let mut new_sel_idx = 0usize;
    {
        let mut g = STATE.lock().unwrap();
        let Some(ctx) = g.as_mut() else { return };
        push_undo(ctx);
        // group: the group of the currently selected item if it is a GroupItem, else first enabled group
        let mut gi = ctx.theme.group_list.iter().position(|g| g.enabled).unwrap_or(0);
        if cur >= 0 {
            if let Some(Sel::GroupItem(g2, _)) = ctx.sels.get(cur as usize) {
                gi = *g2;
            }
        }
        if ctx.theme.group_list.is_empty() {
            return;
        }
        let font = crate::theme::FontCfg {
            name: "24".to_string(),
            size: 24,
            color: [255, 255, 255, 255],
            offset_x: 7,
            offset_y: 11,
            interval: 14,
            w: 14,
            h: 18,
            family: None,
        };
        let item = crate::theme::ItemProps {
            enabled: true,
            value_str: if name.starts_with("userDefine") { Some(String::new()) } else { None },
            is_long_str: name.starts_with("userDefine"),
            item_name: name.clone(),
            str_len: default_strlen(&name),
            cn_name: None,
            pos_x: 100,
            pos_y: 100,
            flash_data_offset: 0,
            interval_all: 0,
            font: Some(font),
            min_value: 0.0,
            max_value: 100.0,
            invert: false,
        };
        ctx.theme.group_list[gi].item_list.push(item);
        rebuild_labels(ctx);
        let _ = &mut new_sel_idx;
        new_sel_idx = ctx
            .sels
            .iter()
            .position(|s| matches!(s, Sel::GroupItem(g3, i3) if *g3 == gi && *i3 == ctx.theme.group_list[gi].item_list.len() - 1))
            .unwrap_or(0);
    }
    refresh_list(hwnd, new_sel_idx as i32);
    save_theme();
    render_preview(hwnd);
    InvalidateRect(hwnd, std::ptr::null(), 0);
}

/// Bounding box of an item in canvas coordinates.
fn item_box(ctx: &Ctx, sel: Sel) -> Option<(i32, i32, i32, i32)> {
    match sel {
        Sel::GroupItem(gi, ii) => {
            let it = ctx.theme.group_list.get(gi)?.item_list.get(ii)?;
            let f = it.font.clone().unwrap_or_default();
            let n = if it.str_len > 0 {
                it.str_len
            } else if let Some(v) = &it.value_str {
                v.chars().count() as i32
            } else {
                3
            };
            let w = (n.max(1)) * f.interval.max(4);
            let h = f.size + 4;
            Some((it.pos_x, it.pos_y, w.max(8), h.max(8)))
        }
        Sel::Bar(bi) => {
            let b = ctx.theme.bar_list.get(bi)?;
            let (bw, bh) = if b.vertical { (b.height, b.length) } else { (b.length, b.height) };
            Some((b.item.pos_x, b.item.pos_y, bw.max(8), bh.max(4)))
        }
        Sel::Arch(ai) => {
            let a = ctx.theme.arch_list.get(ai)?;
            Some((a.item.pos_x, a.item.pos_y, a.arch_r.max(8), a.arch_r.max(8)))
        }
    }
}

fn hit_test(ctx: &Ctx, cx: i32, cy: i32) -> Option<usize> {
    let mut best: Option<(i32, usize)> = None;
    for (i, sel) in ctx.sels.iter().enumerate() {
        if let Some((x, y, w, h)) = item_box(ctx, *sel) {
            if cx >= x && cx < x + w && cy >= y && cy < y + h {
                let area = w * h;
                if best.map_or(true, |(a, _)| area < a) {
                    best = Some((area, i));
                }
            }
        }
    }
    best.map(|(_, i)| i)
}

unsafe fn start_drag(hwnd: HWND, mx: i32, my: i32) {
    sync_multi(hwnd);
    let mut g = STATE.lock().unwrap();
    let Some(ctx) = g.as_mut() else { return };
    let cx = mx - ctx.ox;
    let cy = my - ctx.oy;
    if cx < 0 || cy < 0 || cx >= ctx.pw || cy >= ctx.ph {
        return;
    }
    let Some(idx) = hit_test(ctx, cx, cy) else { return };
    // clicking an unselected item selects only it; clicking a selected one keeps the group
    if !ctx.multi.contains(&idx) {
        ctx.multi = vec![idx];
        ctx.selected = Some(idx);
    }
    ctx.selected = Some(idx);
    if let Some(sel) = ctx.sels.get(idx).copied() {
        if let Some((px, py)) = sel_pos(ctx, sel) {
            push_undo(ctx);
            ctx.drag_origin = ctx
                .multi
                .iter()
                .filter_map(|i| {
                    let s = ctx.sels.get(*i).copied()?;
                    let (x, y) = sel_pos(ctx, s)?;
                    Some((s, x, y))
                })
                .collect();
            ctx.dragging = true;
            ctx.drag_sel = Some(idx);
            ctx.drag_dx = cx - px;
            ctx.drag_dy = cy - py;
            ctx.guides = (None, None);
        }
    }
    drop(g);
    let Some(idx) = STATE.lock().unwrap().as_ref().and_then(|c| c.drag_sel) else { return };
    let lb = GetDlgItem(hwnd, IDC_LIST as i32);
    SendMessageW(lb, LB_SETCURSEL_, idx as usize, 0);
    fill_fields(hwnd, idx);
    SetCapture(hwnd);
}

unsafe fn continue_drag(hwnd: HWND, mx: i32, my: i32) {
    let mut nx = 0i32;
    let mut ny = 0i32;
    let mut moved = false;
    {
        let mut g = STATE.lock().unwrap();
        if let Some(ctx) = g.as_mut() {
            if ctx.dragging {
                if let Some(idx) = ctx.drag_sel {
                    let cx = mx - ctx.ox;
                    let cy = my - ctx.oy;
                    nx = cx - ctx.drag_dx;
                    ny = cy - ctx.drag_dy;
                    let (cw, ch) = (ctx.pw, ctx.ph);
                    if cw > 0 && ch > 0 {
                        let (mut maxx, mut maxy) = (cw - 1, ch - 1);
                        match ctx.sels.get(idx).copied() {
                            Some(Sel::Bar(bi)) => {
                                let b = &ctx.theme.bar_list[bi];
                                let (bw, bh) = if b.vertical { (b.height, b.length) } else { (b.length, b.height) };
                                maxx = (cw - bw.max(1)).max(0);
                                maxy = (ch - bh.max(1)).max(0);
                            }
                            Some(Sel::Arch(ai)) => {
                                let a = &ctx.theme.arch_list[ai];
                                maxx = (cw - a.arch_r.max(1)).max(0);
                                maxy = (ch - a.arch_r.max(1)).max(0);
                            }
                            _ => {}
                        }
                        nx = nx.clamp(0, maxx);
                        ny = ny.clamp(0, maxy);
                        // snapping: canvas edges/centre + other elements' edges/centres
                        let mut gx: Option<i32> = None;
                        let mut gy: Option<i32> = None;
                        if let Some((bx, by, bw, bh)) = item_box(ctx, ctx.sels[idx]) {
                            let _ = (bx, by);
                            let mut tx: Vec<i32> = vec![0, cw / 2, cw];
                            let mut ty: Vec<i32> = vec![0, ch / 2, ch];
                            let sel_set: Vec<usize> = ctx.multi.clone();
                            for (i, sel) in ctx.sels.iter().enumerate() {
                                if sel_set.contains(&i) {
                                    continue;
                                }
                                if let Some((ox, oy, ow, oh)) = item_box(ctx, *sel) {
                                    tx.extend([ox, ox + ow / 2, ox + ow]);
                                    ty.extend([oy, oy + oh / 2, oy + oh]);
                                }
                            }
                            let mut bestx: Option<(i32, i32)> = None;
                            for target in &tx {
                                for (edge, off) in [(nx, 0), (nx + bw / 2, bw / 2), (nx + bw, bw)] {
                                    let d = target - edge;
                                    if d.abs() <= 5 && bestx.map_or(true, |(bd, _)| d.abs() < bd.abs()) {
                                        bestx = Some((d, *target - off));
                                    }
                                }
                            }
                            if let Some((_, cand)) = bestx {
                                nx = cand.clamp(0, maxx);
                                gx = Some(tx.iter().min_by_key(|t| (**t - (nx + bw / 2)).abs()).copied().unwrap_or(nx));
                            }
                            let mut besty: Option<(i32, i32)> = None;
                            for target in &ty {
                                for (edge, off) in [(ny, 0), (ny + bh / 2, bh / 2), (ny + bh, bh)] {
                                    let d = target - edge;
                                    if d.abs() <= 5 && besty.map_or(true, |(bd, _)| d.abs() < bd.abs()) {
                                        besty = Some((d, *target - off));
                                    }
                                }
                            }
                            if let Some((_, cand)) = besty {
                                ny = cand.clamp(0, maxy);
                                gy = Some(ty.iter().min_by_key(|t| (**t - (ny + bh / 2)).abs()).copied().unwrap_or(ny));
                            }
                        }
                        ctx.guides = (gx, gy);
                    }
                    // move every dragged element by the primary delta
                    let primary_origin = ctx
                        .drag_origin
                        .iter()
                        .find(|(s, _, _)| matches!(ctx.sels.get(idx), Some(p) if format!("{:?}", p) == format!("{:?}", s)))
                        .map(|(_, x, y)| (*x, *y))
                        .unwrap_or((nx, ny));
                    let ddx = nx - primary_origin.0;
                    let ddy = ny - primary_origin.1;
                    let origin = ctx.drag_origin.clone();
                    for (sel, ox, oy) in origin {
                        set_sel_pos(ctx, sel, ox + ddx, oy + ddy);
                    }
                    moved = true;
                }
            }
        }
    }
    if !moved {
        return;
    }
    set_text(hwnd, IDC_X, &nx.to_string());
    set_text(hwnd, IDC_Y, &ny.to_string());
    render_preview(hwnd);
    InvalidateRect(hwnd, std::ptr::null(), 0);
}

unsafe fn end_drag(hwnd: HWND) {
    let was = {
        let mut g = STATE.lock().unwrap();
        match g.as_mut() {
            Some(c) if c.dragging => {
                c.dragging = false;
                c.guides = (None, None);
                c.drag_origin.clear();
                true
            }
            _ => false,
        }
    };
    ReleaseCapture();
    if was {
        if let Some(c) = STATE.lock().unwrap().as_mut() {
            clamp_theme(&mut c.theme);
        }
        save_theme();
        show_validation(hwnd);
        InvalidateRect(hwnd, std::ptr::null(), 0);
    }
}


static LIST_OLD_PROC: AtomicIsize = AtomicIsize::new(0);

unsafe fn sync_multi(hwnd: HWND) {
    let lb = GetDlgItem(hwnd, IDC_LIST as i32);
    let primary = SendMessageW(lb, LB_GETCURSEL_, 0, 0);
    let count = SendMessageW(lb, LB_GETSELCOUNT_, 0, 0).max(0) as usize;
    let mut idxs: Vec<usize> = Vec::new();
    if count > 1 && count < 4096 {
        let mut buf = vec![0i32; count];
        let got = SendMessageW(lb, LB_GETSELITEMS_, count as usize, buf.as_mut_ptr() as isize);
        for v in buf.iter().take(got.max(0) as usize) {
            if *v >= 0 {
                idxs.push(*v as usize);
            }
        }
    }
    if idxs.is_empty() && primary >= 0 {
        idxs.push(primary as usize);
    }
    if let Some(c) = STATE.lock().unwrap().as_mut() {
        c.multi = idxs;
        c.selected = if primary >= 0 { Some(primary as usize) } else { None };
    }
}

fn push_undo(ctx: &mut Ctx) {
    ctx.undo.push(ctx.theme.clone());
    if ctx.undo.len() > 80 {
        ctx.undo.remove(0);
    }
    ctx.redo.clear();
}

unsafe fn show_validation(hwnd: HWND) {
    let msgs = {
        let g = STATE.lock().unwrap();
        match g.as_ref() {
            Some(c) => validate_theme(&c.theme),
            None => Vec::new(),
        }
    };
    let text = if msgs.is_empty() { "校验：OK".to_string() } else { format!("校验：{}", msgs.join("；")) };
    let h = GetDlgItem(hwnd, IDC_VALID as i32);
    if h != 0 {
        let w = wide(&text);
        SetWindowTextW(h, w.as_ptr());
    }
}

fn validate_theme(th: &crate::theme::Theme) -> Vec<String> {
    let (cw, ch) = if th.is_lanscape { (480i32, 320i32) } else { (320i32, 480i32) };
    let mut out = Vec::new();
    let mut oob = 0;
    for g in &th.group_list {
        for it in &g.item_list {
            if it.pos_x < 0 || it.pos_y < 0 || it.pos_x > cw - 1 || it.pos_y > ch - 1 {
                oob += 1;
            }
        }
    }
    for b in &th.bar_list {
        let (bw, bh) = if b.vertical { (b.height, b.length) } else { (b.length, b.height) };
        if b.item.pos_x < 0 || b.item.pos_y < 0 || b.item.pos_x + bw > cw || b.item.pos_y + bh > ch {
            oob += 1;
        }
    }
    for a in &th.arch_list {
        if a.item.pos_x < 0 || a.item.pos_y < 0 || a.item.pos_x + a.arch_r > cw || a.item.pos_y + a.arch_r > ch {
            oob += 1;
        }
    }
    if oob > 0 {
        out.push(format!("{oob} 个元素超出画布"));
    }
    let mut bad = 0;
    for b in &th.bar_list {
        if b.length <= 0 || b.height <= 0 {
            bad += 1;
        }
    }
    for a in &th.arch_list {
        if a.arch_r <= 0 || a.arch_width <= 0.0 {
            bad += 1;
        }
    }
    if bad > 0 {
        out.push(format!("{bad} 个条/弧尺寸无效"));
    }
    let known = |name: &str| -> bool {
        name.starts_with("userDefine") || name == "Weather" || SENSOR_NAMES.contains(&name)
    };
    let mut unknown = 0;
    for g in &th.group_list {
        for it in &g.item_list {
            if it.enabled && !known(&it.item_name) {
                unknown += 1;
            }
        }
    }
    for b in &th.bar_list {
        if b.item.enabled && !known(&b.item.item_name) { unknown += 1; }
    }
    for a in &th.arch_list {
        if a.item.enabled && !known(&a.item.item_name) { unknown += 1; }
    }
    if unknown > 0 {
        out.push(format!("{unknown} 个数据项名未知"));
    }
    out
}

unsafe fn after_change(hwnd: HWND, select: Option<usize>) {
    {
        let mut g = STATE.lock().unwrap();
        if let Some(c) = g.as_mut() {
            clamp_theme(&mut c.theme);
            rebuild_labels(c);
        }
    }
    let sel = select.map(|v| v as i32).unwrap_or(-1);
    refresh_list(hwnd, sel);
    save_theme();
    render_preview(hwnd);
    show_validation(hwnd);
    InvalidateRect(hwnd, std::ptr::null(), 0);
}

unsafe fn do_undo(hwnd: HWND, is_redo: bool) {
    let (theme_opt, idx) = {
        let mut g = STATE.lock().unwrap();
        match g.as_mut() {
            Some(c) => {
                let src = if is_redo { &mut c.redo } else { &mut c.undo };
                let t = src.pop();
                match t {
                    Some(prev) => {
                        let cur = std::mem::replace(&mut c.theme, prev);
                        if is_redo { c.undo.push(cur); } else { c.redo.push(cur); }
                        rebuild_labels(c);
                        (true, 0usize)
                    }
                    None => (false, 0),
                }
            }
            None => (false, 0),
        }
    };
    if theme_opt {
        let _ = idx;
        refresh_list(hwnd, -1);
        save_theme();
        render_preview(hwnd);
        show_validation(hwnd);
        InvalidateRect(hwnd, std::ptr::null(), 0);
    }
}

unsafe fn copy_sel(hwnd: HWND) {
    sync_multi(hwnd);
    let mut g = STATE.lock().unwrap();
    let Some(c) = g.as_mut() else { return };
    let idx = match c.selected.or_else(|| c.multi.first().copied()) {
        Some(i) => i,
        None => return,
    };
    let Some(sel) = c.sels.get(idx).copied() else { return };
    c.clip = match sel {
        Sel::GroupItem(gi, ii) => c.theme.group_list.get(gi).and_then(|g| g.item_list.get(ii)).cloned().map(Clip::Item),
        Sel::Bar(bi) => c.theme.bar_list.get(bi).cloned().map(Clip::Bar),
        Sel::Arch(ai) => c.theme.arch_list.get(ai).cloned().map(Clip::Arch),
    };
}

unsafe fn paste_clip(hwnd: HWND, offset_link: bool) -> Option<usize> {
    let (cw, ch) = {
        let g = STATE.lock().unwrap();
        match g.as_ref() {
            Some(c) => (if c.theme.is_lanscape { 480 } else { 320 }, if c.theme.is_lanscape { 320 } else { 480 }),
            None => return None,
        }
    };
    let mut g = STATE.lock().unwrap();
    let c = g.as_mut()?;
    let clip = c.clip.clone()?;
    push_undo(c);
    let new_idx;
    match clip {
        Clip::Item(mut it) => {
            it.pos_x = (it.pos_x + 10).clamp(0, cw - 1);
            it.pos_y = (it.pos_y + 10).clamp(0, ch - 1);
            let gi = match c.selected.and_then(|i| c.sels.get(i).copied()) {
                Some(Sel::GroupItem(g2, _)) => g2,
                _ => c.theme.group_list.iter().position(|g| g.enabled).unwrap_or(0),
            };
            if c.theme.group_list.is_empty() {
                return None;
            }
            let list = &mut c.theme.group_list[gi].item_list;
            list.push(it);
            let n = list.len() - 1;
            rebuild_labels(c);
            new_idx = c.sels.iter().position(|s| matches!(s, Sel::GroupItem(g3, i3) if *g3 == gi && *i3 == n)).unwrap_or(0);
        }
        Clip::Bar(mut b) => {
            b.item.pos_x = (b.item.pos_x + 10).clamp(0, cw - 1);
            b.item.pos_y = (b.item.pos_y + 10).clamp(0, ch - 1);
            c.theme.bar_list.push(b);
            let n = c.theme.bar_list.len() - 1;
            rebuild_labels(c);
            new_idx = c.sels.iter().position(|s| matches!(s, Sel::Bar(i3) if *i3 == n)).unwrap_or(0);
        }
        Clip::Arch(mut a) => {
            a.item.pos_x = (a.item.pos_x + 10).clamp(0, cw - 1);
            a.item.pos_y = (a.item.pos_y + 10).clamp(0, ch - 1);
            c.theme.arch_list.push(a);
            let n = c.theme.arch_list.len() - 1;
            rebuild_labels(c);
            new_idx = c.sels.iter().position(|s| matches!(s, Sel::Arch(i3) if *i3 == n)).unwrap_or(0);
        }
    }
    let _ = offset_link;
    drop(g);
    // the pasted element becomes the new clipboard content (so repeated paste keeps stepping)
    copy_sel(hwnd);
    after_change(hwnd, Some(new_idx));
    Some(new_idx)
}

unsafe fn paste_sel(hwnd: HWND) {
    let _ = paste_clip(hwnd, false);
}

unsafe fn duplicate_sel(hwnd: HWND) {
    copy_sel(hwnd);
    let _ = paste_clip(hwnd, false);
}

unsafe fn delete_selected(hwnd: HWND) {
    sync_multi(hwnd);
    let mut g = STATE.lock().unwrap();
    let Some(c) = g.as_mut() else { return };
    let mut positions: Vec<usize> = c.multi.clone();
    if positions.is_empty() {
        if let Some(i) = c.selected {
            positions.push(i);
        }
    }
    if positions.is_empty() {
        return;
    }
    push_undo(c);
    let mut sels: Vec<Sel> = positions.iter().filter_map(|i| c.sels.get(*i).copied()).collect();
    sels.sort_by_key(|sel| match sel {
        Sel::GroupItem(gi, ii) => (0i64, (*gi as i64) * 10000 + *ii as i64),
        Sel::Bar(bi) => (1, *bi as i64),
        Sel::Arch(ai) => (2, *ai as i64),
    });
    for sel in sels.into_iter().rev() {
        match sel {
            Sel::GroupItem(gi, ii) => {
                if let Some(gl) = c.theme.group_list.get_mut(gi) {
                    if ii < gl.item_list.len() {
                        gl.item_list.remove(ii);
                    }
                }
            }
            Sel::Bar(bi) => {
                if bi < c.theme.bar_list.len() {
                    c.theme.bar_list.remove(bi);
                }
            }
            Sel::Arch(ai) => {
                if ai < c.theme.arch_list.len() {
                    c.theme.arch_list.remove(ai);
                }
            }
        }
    }
    rebuild_labels(c);
    c.multi.clear();
    drop(g);
    after_change(hwnd, Some(0));
}

unsafe fn nudge(hwnd: HWND, dx: i32, dy: i32) {
    sync_multi(hwnd);
    {
        let mut g = STATE.lock().unwrap();
        let Some(c) = g.as_mut() else { return };
        let (cw, ch) = (if c.theme.is_lanscape { 480 } else { 320 }, if c.theme.is_lanscape { 320 } else { 480 });
        if c.multi.is_empty() {
            return;
        }
        push_undo(c);
        let idxs = c.multi.clone();
        for idx in idxs {
            if let Some(sel) = c.sels.get(idx).copied() {
                match sel {
                    Sel::GroupItem(gi, ii) => {
                        if let Some(it) = c.theme.group_list.get_mut(gi).and_then(|g2| g2.item_list.get_mut(ii)) {
                            it.pos_x = (it.pos_x + dx).clamp(0, cw - 1);
                            it.pos_y = (it.pos_y + dy).clamp(0, ch - 1);
                        }
                    }
                    Sel::Bar(bi) => {
                        if let Some(b) = c.theme.bar_list.get_mut(bi) {
                            let (bw, bh) = if b.vertical { (b.height, b.length) } else { (b.length, b.height) };
                            b.item.pos_x = (b.item.pos_x + dx).clamp(0, (cw - bw.max(1)).max(0));
                            b.item.pos_y = (b.item.pos_y + dy).clamp(0, (ch - bh.max(1)).max(0));
                        }
                    }
                    Sel::Arch(ai) => {
                        if let Some(a) = c.theme.arch_list.get_mut(ai) {
                            a.item.pos_x = (a.item.pos_x + dx).clamp(0, (cw - a.arch_r.max(1)).max(0));
                            a.item.pos_y = (a.item.pos_y + dy).clamp(0, (ch - a.arch_r.max(1)).max(0));
                        }
                    }
                }
            }
        }
    }
    {
        let g = STATE.lock().unwrap();
        if let Some(c) = g.as_ref() {
            if let Some(idx) = c.selected {
                if let Some(sel) = c.sels.get(idx).copied() {
                    if let Some((px, py)) = sel_pos(c, sel) {
                        drop(g);
                        set_text(hwnd, IDC_X, &px.to_string());
                        set_text(hwnd, IDC_Y, &py.to_string());
                    }
                }
            }
        }
    }
    save_theme();
    render_preview(hwnd);
    InvalidateRect(hwnd, std::ptr::null(), 0);
}

fn sel_pos(c: &Ctx, sel: Sel) -> Option<(i32, i32)> {
    match sel {
        Sel::GroupItem(gi, ii) => {
            let it = c.theme.group_list.get(gi)?.item_list.get(ii)?;
            Some((it.pos_x, it.pos_y))
        }
        Sel::Bar(bi) => c.theme.bar_list.get(bi).map(|b| (b.item.pos_x, b.item.pos_y)),
        Sel::Arch(ai) => c.theme.arch_list.get(ai).map(|a| (a.item.pos_x, a.item.pos_y)),
    }
}

fn set_sel_pos(c: &mut Ctx, sel: Sel, x: i32, y: i32) {
    let (cw, ch) = (if c.theme.is_lanscape { 480 } else { 320 }, if c.theme.is_lanscape { 320 } else { 480 });
    match sel {
        Sel::GroupItem(gi, ii) => {
            if let Some(it) = c.theme.group_list.get_mut(gi).and_then(|g| g.item_list.get_mut(ii)) {
                it.pos_x = x.clamp(0, cw - 1);
                it.pos_y = y.clamp(0, ch - 1);
            }
        }
        Sel::Bar(bi) => {
            if let Some(b) = c.theme.bar_list.get_mut(bi) {
                let (bw, bh) = if b.vertical { (b.height, b.length) } else { (b.length, b.height) };
                b.item.pos_x = x.clamp(0, (cw - bw.max(1)).max(0));
                b.item.pos_y = y.clamp(0, (ch - bh.max(1)).max(0));
            }
        }
        Sel::Arch(ai) => {
            if let Some(a) = c.theme.arch_list.get_mut(ai) {
                a.item.pos_x = x.clamp(0, (cw - a.arch_r.max(1)).max(0));
                a.item.pos_y = y.clamp(0, (ch - a.arch_r.max(1)).max(0));
            }
        }
    }
}

unsafe fn align_selected(hwnd: HWND, mode: usize) {
    sync_multi(hwnd);
    {
        let mut g = STATE.lock().unwrap();
        let Some(c) = g.as_mut() else { return };
        let sels: Vec<Sel> = c.multi.iter().filter_map(|i| c.sels.get(*i).copied()).collect();
        if sels.is_empty() {
            return;
        }
        let (cw, ch) = (if c.theme.is_lanscape { 480 } else { 320 }, if c.theme.is_lanscape { 320 } else { 480 });
        let boxes: Vec<(Sel, i32, i32, i32, i32)> = sels
            .iter()
            .filter_map(|s| item_box(c, *s).map(|(x, y, w, h)| (*s, x, y, w, h)))
            .collect();
        if boxes.is_empty() {
            return;
        }
        push_undo(c);
        if boxes.len() == 1 {
            let (sel, x, y, w, h) = boxes[0];
            let (nx, ny) = match mode {
                0 => (0, y),
                1 => ((cw - w) / 2, y),
                2 => (cw - w, y),
                3 => (x, 0),
                4 => (x, (ch - h) / 2),
                _ => (x, ch - h),
            };
            set_sel_pos(c, sel, nx, ny);
        } else {
            let minx = boxes.iter().map(|b| b.1).min().unwrap();
            let maxx = boxes.iter().map(|b| b.1 + b.3).max().unwrap();
            let miny = boxes.iter().map(|b| b.2).min().unwrap();
            let maxy = boxes.iter().map(|b| b.2 + b.4).max().unwrap();
            for (sel, x, y, w, h) in boxes {
                let (nx, ny) = match mode {
                    0 => (minx, y),
                    1 => ((minx + maxx) / 2 - w / 2, y),
                    2 => (maxx - w, y),
                    3 => (x, miny),
                    4 => (x, (miny + maxy) / 2 - h / 2),
                    _ => (x, maxy - h),
                };
                set_sel_pos(c, sel, nx, ny);
            }
        }
    }
    after_change(hwnd, None);
}

unsafe fn distribute_selected(hwnd: HWND, vertical: bool) {
    sync_multi(hwnd);
    {
        let mut g = STATE.lock().unwrap();
        let Some(c) = g.as_mut() else { return };
        let sels: Vec<Sel> = c.multi.iter().filter_map(|i| c.sels.get(*i).copied()).collect();
        let mut boxes: Vec<(Sel, i32, i32, i32, i32)> = sels
            .iter()
            .filter_map(|s| item_box(c, *s).map(|(x, y, w, h)| (*s, x, y, w, h)))
            .collect();
        if boxes.len() < 3 {
            return;
        }
        // sort by start position along the axis
        boxes.sort_by_key(|b| if vertical { b.2 } else { b.1 });
        let n = boxes.len();
        let start = if vertical { boxes[0].2 } else { boxes[0].1 };
        let end = if vertical { boxes[n - 1].2 + boxes[n - 1].4 } else { boxes[n - 1].1 + boxes[n - 1].3 };
        let total: i32 = boxes.iter().map(|b| if vertical { b.4 } else { b.3 }).sum();
        let gap = (end - start - total) / (n as i32 - 1);
        push_undo(c);
        let mut cursor = start;
        for (sel, x, y, w, h) in boxes {
            if vertical {
                set_sel_pos(c, sel, x, cursor);
                cursor += h + gap;
            } else {
                set_sel_pos(c, sel, cursor, y);
                cursor += w + gap;
            }
        }
    }
    after_change(hwnd, None);
}

/// Binding picker: refresh the "添加数据项" combo labels with live sensor values.
unsafe fn tick_live(hwnd: HWND) {
    let vals = {
        let mut g = STATE.lock().unwrap();
        let Some(c) = g.as_mut() else { return };
        if c.live.is_none() {
            c.live = Some(LiveSensor(Some(crate::sensors::Sensors::new())));
        }
        let s = match c.live.as_mut().and_then(|l| l.0.as_mut()) {
            Some(s) => s,
            None => return,
        };
        s.update();
        let cfg_path = CONFIG_PATH.lock().unwrap().clone().unwrap_or_default();
        let cfg = match crate::config::AppConfig::load(&cfg_path) {
            Ok(c) => c,
            Err(_) => return,
        };
        crate::app::build_values(s, &cfg)
    };
    let nc = GetDlgItem(hwnd, IDC_NEWNAME as i32);
    if nc == 0 {
        return;
    }
    let cur = SendMessageW(nc, CB_GETCURSEL_, 0, 0);
    SendMessageW(nc, CB_RESETCONTENT_, 0, 0);
    for n in SENSOR_NAMES {
        let v = vals.get(*n).cloned().unwrap_or_default();
        let label = if v.is_empty() { (*n).to_string() } else { format!("{}  [{}]", n, v) };
        let w = wide(&label);
        SendMessageW(nc, CB_ADDSTRING_, 0, w.as_ptr() as isize);
    }
    if cur >= 0 {
        SendMessageW(nc, CB_SETCURSEL_, cur as usize, 0);
    } else {
        SendMessageW(nc, CB_SETCURSEL_, 0, 0);
    }
}

unsafe extern "system" fn list_subclass(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_KEYDOWN_ {
        let vk = wparam as u32;
        let shift = (GetKeyState(0x10) & (0x8000u16 as i16)) != 0;
        let ctrl = (GetKeyState(0x11) & (0x8000u16 as i16)) != 0;
        let parent = GetParent(hwnd);
        let step = if shift { 10 } else { 1 };
        match vk {
            0x25 => { nudge(parent, -step, 0); return 0; }
            0x27 => { nudge(parent, step, 0); return 0; }
            0x26 => { nudge(parent, 0, -step); return 0; }
            0x28 => { nudge(parent, 0, step); return 0; }
            0x2E => { delete_selected(parent); return 0; }
            _ => {
                if ctrl {
                    match vk {
                        0x43 => { copy_sel(parent); return 0; }
                        0x56 => { paste_sel(parent); return 0; }
                        0x44 => { duplicate_sel(parent); return 0; }
                        0x5A => { do_undo(parent, false); return 0; }
                        0x59 => { do_undo(parent, true); return 0; }
                        _ => {}
                    }
                }
            }
        }
    }
    let old = LIST_OLD_PROC.load(Ordering::SeqCst);
    if old != 0 {
        let f: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT = std::mem::transmute(old);
        f(hwnd, msg, wparam, lparam)
    } else {
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}


fn ps_quote(p: &str) -> String {
    p.replace('\'', "''")
}

fn run_powershell(cmd: &str) -> Result<(), String> {
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", cmd])
        .output()
        .map_err(|e| format!("powershell: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout).trim(),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

/// Export the current theme folder as a .zip package (theme.json + images + fonts).
unsafe fn export_zip(hwnd: HWND) {
    let (theme_dir, name) = {
        let g = STATE.lock().unwrap();
        match g.as_ref() {
            Some(c) => (c.theme_dir.clone(), c.theme.name.clone()),
            None => return,
        }
    };
    let filter: Vec<u16> = "主题包 (*.zip)\\0*.zip\\0所有文件 (*.*)\\0*.*\\0\\0".encode_utf16().collect();
    let title: Vec<u16> = "导出主题包\\0".encode_utf16().collect();
    let mut file_buf = [0u16; 1024];
    let def_name = format!("{}.zip", if name.is_empty() { "theme" } else { &name });
    for (i, ch) in def_name.encode_utf16().enumerate().take(1000) {
        file_buf[i] = ch;
    }
    let mut ofn: OPENFILENAMEW = std::mem::zeroed();
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = hwnd;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.nFilterIndex = 1;
    ofn.lpstrFile = file_buf.as_mut_ptr();
    ofn.nMaxFile = 1024;
    ofn.lpstrTitle = title.as_ptr();
    ofn.lpstrDefExt = "zip\0".encode_utf16().collect::<Vec<u16>>().as_ptr();
    ofn.Flags = 0x2 | 0x4 | 0x800 | 0x80000; // OVERWRITEPROMPT | HIDEREADONLY | PATHMUSTEXIST | EXPLORER
    let defext: Vec<u16> = "zip\0".encode_utf16().collect();
    ofn.lpstrDefExt = defext.as_ptr();
    if GetSaveFileNameW(&mut ofn) == 0 {
        return;
    }
    let end = file_buf.iter().position(|&c| c == 0).unwrap_or(0);
    let mut out = String::from_utf16_lossy(&file_buf[..end]);
    if !out.to_lowercase().ends_with(".zip") {
        out.push_str(".zip");
    }
    let _ = std::fs::remove_file(&out);
    let cmd = format!(
        "Compress-Archive -Path '{}' -DestinationPath '{}' -Force",
        ps_quote(&format!("{}\\*", theme_dir.display())),
        ps_quote(&out)
    );
    match run_powershell(&cmd) {
        Ok(()) => msg_box(hwnd, &format!("已导出主题包：\n{out}")),
        Err(e) => msg_box(hwnd, &format!("导出失败：{e}")),
    }
}

/// Import a .zip theme package: unpack, validate theme.json, add to themes/index.json and open it.
unsafe fn import_zip(hwnd: HWND) {
    let filter: Vec<u16> = "主题包 (*.zip)\\0*.zip\\0所有文件 (*.*)\\0*.*\\0\\0".encode_utf16().collect();
    let title: Vec<u16> = "导入主题包\\0".encode_utf16().collect();
    let mut file_buf = [0u16; 1024];
    let mut ofn: OPENFILENAMEW = std::mem::zeroed();
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = hwnd;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.nFilterIndex = 1;
    ofn.lpstrFile = file_buf.as_mut_ptr();
    ofn.nMaxFile = 1024;
    ofn.lpstrTitle = title.as_ptr();
    ofn.Flags = 0x4 | 0x800 | 0x1000 | 0x80000;
    if GetOpenFileNameW(&mut ofn) == 0 {
        return;
    }
    let end = file_buf.iter().position(|&c| c == 0).unwrap_or(0);
    let zip_path = String::from_utf16_lossy(&file_buf[..end]);
    let (themes_dir, mut names) = {
        let g = STATE.lock().unwrap();
        match g.as_ref() {
            Some(c) => (c.themes_dir.clone(), c.theme_names.clone()),
            None => return,
        }
    };
    let stem = std::path::Path::new(&zip_path)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "导入主题".to_string());
    let stem: String = stem.chars().filter(|c| !"\\\\/:*?\"<>|".contains(*c)).collect();
    let stem = if stem.trim().is_empty() { "导入主题".to_string() } else { stem.trim().to_string() };
    // unique folder name
    let mut folder = stem.clone();
    let mut n = 2;
    while names.contains(&folder) || themes_dir.join(&folder).exists() {
        folder = format!("{}_{}", stem, n);
        n += 1;
    }
    let tmp = themes_dir.join(format!(".import_tmp_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let _ = std::fs::create_dir_all(&tmp);
    let cmd = format!(
        "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
        ps_quote(&zip_path),
        ps_quote(&tmp.to_string_lossy())
    );
    if let Err(e) = run_powershell(&cmd) {
        let _ = std::fs::remove_dir_all(&tmp);
        msg_box(hwnd, &format!("解压失败：{e}"));
        return;
    }
    // some zips wrap the theme in a single top-level folder: unwrap it
    let mut src = tmp.clone();
    if !src.join("theme.json").is_file() {
        if let Ok(rd) = std::fs::read_dir(&src) {
            let subs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
            if subs.len() == 1 && subs[0].join("theme.json").is_file() {
                src = subs[0].clone();
            }
        }
    }
    let tj = src.join("theme.json");
    if !tj.is_file() {
        let _ = std::fs::remove_dir_all(&tmp);
        msg_box(hwnd, "导入失败：压缩包里没有 theme.json");
        return;
    }
    let mut th = match crate::theme::Theme::load(&tj) {
        Ok(t) => t,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&tmp);
            msg_box(hwnd, &format!("导入失败：theme.json 解析错误：\n{e}"));
            return;
        }
    };
    let msgs = validate_theme(&th);
    let clamped = clamp_theme(&mut th);
    let dest = themes_dir.join(&folder);
    if let Err(e) = std::fs::create_dir_all(&dest) {
        let _ = std::fs::remove_dir_all(&tmp);
        msg_box(hwnd, &format!("创建目录失败：{e}"));
        return;
    }
    if let Ok(rd) = std::fs::read_dir(&src) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() {
                let to = dest.join(e.file_name());
                let _ = std::fs::copy(&p, &to);
            }
        }
    }
    let _ = std::fs::remove_dir_all(&tmp);
    th.name = folder.clone();
    if let Ok(js) = serde_json::to_string(&th) {
        let _ = std::fs::write(dest.join("theme.json"), js);
    }
    names.push(folder.clone());
    if let Ok(js) = serde_json::to_string(&names) {
        let _ = std::fs::write(themes_dir.join("index.json"), js);
    }
    if let Some(c) = STATE.lock().unwrap().as_mut() {
        c.theme_names = names.clone();
    }
    let cb = GetDlgItem(hwnd, IDC_THEME as i32);
    SendMessageW(cb, CB_RESETCONTENT_, 0, 0);
    for nm in &names {
        let w = wide(nm);
        SendMessageW(cb, CB_ADDSTRING_, 0, w.as_ptr() as isize);
    }
    let idx = names.len() - 1;
    SendMessageW(cb, CB_SETCURSEL_, idx, 0);
    load_theme(hwnd, idx);
    set_config_theme_index(idx);
    let note = if msgs.is_empty() {
        "主题校验 OK".to_string()
    } else {
        format!("校验提示：{}", msgs.join("；"))
    };
    let extra = if clamped { "\n（部分越界元素已自动收回画布）" } else { "" };
    msg_box(hwnd, &format!("已导入主题「{}」\n{}{}", folder, note, extra));
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND_ => {
            let id = (wparam & 0xFFFF) as usize;
            let code = ((wparam >> 16) & 0xFFFF) as u32;
            match id {
                IDC_THEME => {
                    if code == 1 {
                        let cb = GetDlgItem(hwnd, IDC_THEME as i32);
                        let idx = SendMessageW(cb, CB_GETCURSEL_, 0, 0);
                        if idx >= 0 {
                            load_theme(hwnd, idx as usize);
                            set_config_theme_index(idx as usize);
                        }
                    }
                }
                IDC_LIST => {
                    if code == 1 {
                        sync_multi(hwnd);
                        let lb = GetDlgItem(hwnd, IDC_LIST as i32);
                        let idx = SendMessageW(lb, LB_GETCURSEL_, 0, 0);
                        if idx >= 0 {
                            fill_fields(hwnd, idx as usize);
                        }
                        InvalidateRect(hwnd, std::ptr::null(), 0);
                    }
                }
                IDC_UNDO => do_undo(hwnd, false),
                IDC_REDO => do_undo(hwnd, true),
                IDC_COPY => copy_sel(hwnd),
                IDC_PASTE => paste_sel(hwnd),
                IDC_DUP => duplicate_sel(hwnd),
                IDC_DEL => delete_selected(hwnd),
                x if x >= IDC_ALIGN && x <= IDC_ALIGN + 5 => align_selected(hwnd, x - IDC_ALIGN),
                IDC_DIST => distribute_selected(hwnd, false),
                x if x == IDC_DIST + 1 => distribute_selected(hwnd, true),
                IDC_APPLY => {
                    apply_fields(hwnd);
                }
                IDC_RELOAD => {
                    let cb = GetDlgItem(hwnd, IDC_THEME as i32);
                    let idx = SendMessageW(cb, CB_GETCURSEL_, 0, 0).max(0) as usize;
                    load_theme(hwnd, idx);
                }
                IDC_ADDBTN => {
                    add_item(hwnd);
                }
                IDC_NEWTHEME => {
                    new_theme(hwnd);
                }
                IDC_SETBG => {
                    set_background(hwnd);
                }
                IDC_DELTHEME => {
                    delete_theme(hwnd);
                }
                IDC_IMPORT => {
                    import_theme(hwnd);
                }
                IDC_EXPORTZIP => export_zip(hwnd),
                IDC_IMPORTZIP => import_zip(hwnd),
                _ => {}
            }
            0
        }
        WM_PAINT_ => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            // Clear the whole client area first so a previously drawn (larger) preview
            // can never leave leftovers after switching themes.
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            FillRect(hdc, &rc, GetSysColorBrush(5)); // COLOR_WINDOW
            draw_preview(hdc);
            EndPaint(hwnd, &ps);
            0
        }
        WM_LBUTTONDOWN_ => {
            let mx = (lparam & 0xFFFF) as i16 as i32;
            let my = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            start_drag(hwnd, mx, my);
            0
        }
        WM_MOUSEMOVE_ => {
            let mx = (lparam & 0xFFFF) as i16 as i32;
            let my = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            continue_drag(hwnd, mx, my);
            0
        }
        WM_LBUTTONUP_ => {
            end_drag(hwnd);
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
