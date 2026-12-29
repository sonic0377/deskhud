//! Tray icon with a right-click "退出" menu (message-only window + Shell_NotifyIconW).

use std::ffi::c_void;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    ExtractIconW, Shell_NotifyIconW, NOTIFYICONDATAW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const WM_TRAYICON: u32 = WM_APP + 1;
const ID_EXIT: u32 = 1001;
const ID_SETTINGS: u32 = 1002;
const ID_EDITOR: u32 = 1003;
const ID_SIM: u32 = 1004;

static CONFIG_PATH: std::sync::Mutex<Option<std::path::PathBuf>> = std::sync::Mutex::new(None);
static REQ_OFF: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static OFF_OK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static SESSION_ENDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// True after WM_ENDSESSION (the session really is ending, don't restore the screen).
pub fn session_ending() -> bool {
    SESSION_ENDING.load(std::sync::atomic::Ordering::SeqCst)
}

/// True once if Windows asked us to end the session (power off / restart).
pub fn take_off_request() -> bool {
    REQ_OFF.swap(false, std::sync::atomic::Ordering::SeqCst)
}

/// Main loop calls this after it blanked the screen.
pub fn off_done() {
    OFF_OK.store(true, std::sync::atomic::Ordering::SeqCst);
}

pub fn start(config_path: std::path::PathBuf) {
    *CONFIG_PATH.lock().unwrap() = Some(config_path);
    std::thread::spawn(|| unsafe { run_tray() });
}

unsafe fn run_tray() {
    let hinst = GetModuleHandleW(std::ptr::null());
    let cls: Vec<u16> = "DeskHUDTray\0".encode_utf16().collect();
    let wc = WNDCLASSW {
        style: 0,
        lpfnWndProc: Some(wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: 0,
        hCursor: 0,
        hbrBackground: 0,
        lpszMenuName: std::ptr::null(),
        lpszClassName: cls.as_ptr(),
    };
    RegisterClassW(&wc);
    let title: Vec<u16> = "DeskHUD\0".encode_utf16().collect();
    let hwnd = CreateWindowExW(
        0,
        cls.as_ptr(),
        title.as_ptr(),
        0,
        0,
        0,
        0,
        0,
        0, // top-level (hidden) so session-end broadcast reaches us
        0,
        hinst,
        std::ptr::null(),
    );
    if hwnd == 0 {
        eprintln!("tray: CreateWindowExW failed");
        return;
    }

    // Our own embedded icon (resource id 1, see build.rs); fall back to the stock app icon.
    let mut hicon = LoadIconW(hinst, 1 as *const u16);
    if hicon == 0 {
        hicon = LoadIconW(0, 32512 as *const u16);
    }

    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    nid.uCallbackMessage = WM_TRAYICON;
    nid.hIcon = hicon;
    let tip: Vec<u16> = "DeskHUD".encode_utf16().collect();
    for (i, c) in tip.iter().take(127).enumerate() {
        nid.szTip[i] = *c;
    }
    if Shell_NotifyIconW(NIM_ADD, &nid) == 0 {
        eprintln!("tray: Shell_NotifyIconW(NIM_ADD) failed");
        return;
    }

    let mut msg: MSG = std::mem::zeroed();
    while GetMessageW(&mut msg, 0, 0, 0) > 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_TRAYICON => {
            let ev = (lparam as u32) & 0xFFFF;
            if ev == WM_RBUTTONUP || ev == WM_LBUTTONUP {
                show_menu(hwnd);
            }
            0
        }
        WM_COMMAND => {
            let id = (wparam & 0xFFFF) as u32;
            if id == ID_EXIT {
                std::process::exit(0);
            } else if id == ID_SETTINGS {
                if let Some(p) = CONFIG_PATH.lock().unwrap().clone() {
                    crate::settings::show(p);
                }
            } else if id == ID_EDITOR {
                if let Some(p) = CONFIG_PATH.lock().unwrap().clone() {
                    crate::editor::show(p);
                }
            } else if id == ID_SIM {
                open_sim();
            }
            0
        }
        WM_QUERYENDSESSION => {
            REQ_OFF.store(true, std::sync::atomic::Ordering::SeqCst);
            for _ in 0..320 {
                if OFF_OK.load(std::sync::atomic::Ordering::SeqCst) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            1 // allow session end
        }
        WM_ENDSESSION => {
            SESSION_ENDING.store(true, std::sync::atomic::Ordering::SeqCst);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn open_sim() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).arg("sim").spawn();
    }
}

unsafe fn show_menu(hwnd: HWND) {
    let hmenu = CreatePopupMenu();
    let s: Vec<u16> = "设置...\0".encode_utf16().collect();
    AppendMenuW(hmenu, MF_STRING, ID_SETTINGS as usize, s.as_ptr());
    let s: Vec<u16> = "主题编辑器...\0".encode_utf16().collect();
    AppendMenuW(hmenu, MF_STRING, ID_EDITOR as usize, s.as_ptr());
    let s: Vec<u16> = "模拟屏...\0".encode_utf16().collect();
    AppendMenuW(hmenu, MF_STRING, ID_SIM as usize, s.as_ptr());
    AppendMenuW(hmenu, MF_SEPARATOR, 0, std::ptr::null());
    let s: Vec<u16> = "退出\0".encode_utf16().collect();
    AppendMenuW(hmenu, MF_STRING, ID_EXIT as usize, s.as_ptr());
    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenu(
        hmenu,
        TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
        pt.x,
        pt.y,
        0,
        hwnd,
        std::ptr::null(),
    );
    DestroyMenu(hmenu);
    PostMessageW(hwnd, WM_NULL, 0, 0);
    if cmd as u32 == ID_EXIT {
        std::process::exit(0);
    } else if cmd as u32 == ID_SETTINGS {
        if let Some(p) = CONFIG_PATH.lock().unwrap().clone() {
            crate::settings::show(p);
        }
    } else if cmd as u32 == ID_SIM {
        open_sim();
    } else if cmd as u32 == ID_EDITOR {
        if let Some(p) = CONFIG_PATH.lock().unwrap().clone() {
            crate::editor::show(p);
        }
    }
}
