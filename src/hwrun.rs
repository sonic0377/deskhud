//! Bundled HWiNFO64 runner. Keeps `dist\hwinfo\HWiNFO64.exe` (SensorsOnly + Shared Memory,
//! minimized) alive so the app can read sensors through hwshm without any user action.
//! Also restarts it when the free-edition 12-hour shared-memory limit kicks in.

use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

static LAST_CHECK: AtomicU64 = AtomicU64::new(0);
static LAST_SPAWN: AtomicU64 = AtomicU64::new(0);
static LAST_RESTART: AtomicU64 = AtomicU64::new(0);

fn now_s() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("hwinfo")))
        .unwrap_or_else(|| PathBuf::from("hwinfo"))
}

fn exe_path() -> PathBuf {
    dir().join("HWiNFO64.exe")
}

pub fn process_running(name: &str) -> bool {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap == 0 {
            return false;
        }
        let mut pe: PROCESSENTRY32W = std::mem::zeroed();
        pe.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut pe) != 0;
        let mut found = false;
        while ok {
            let end = pe.szExeFile.iter().position(|&c| c == 0).unwrap_or(pe.szExeFile.len());
            let s = String::from_utf16_lossy(&pe.szExeFile[..end]);
            if s.eq_ignore_ascii_case(name) {
                found = true;
                break;
            }
            ok = Process32NextW(snap, &mut pe) != 0;
        }
        CloseHandle(snap);
        found
    }
}

fn log(msg: &str) {
    use std::io::Write;
    let p = dir().parent().map(|d| d.join("hwrun_log.txt")).unwrap_or_else(|| PathBuf::from("hwrun_log.txt"));
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
        let _ = writeln!(f, "{}", msg);
    }
}

fn wide(v: &str) -> Vec<u16> {
    v.encode_utf16().chain(std::iter::once(0)).collect()
}

fn spawn_hwinfo() {
    let exe = exe_path();
    let d = dir();
    let admin = unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() } != 0;
    // HWiNFO64.exe has a requireAdministrator manifest: CreateProcess fails with 740 even from
    // an elevated caller, so go through ShellExecuteEx (already elevated -> no UAC prompt).
    let ew = wide(&exe.to_string_lossy());
    let dw = wide(&d.to_string_lossy());
    unsafe {
        use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
        let mut sei: SHELLEXECUTEINFOW = std::mem::zeroed();
        sei.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        sei.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI;
        sei.lpFile = ew.as_ptr();
        sei.lpDirectory = dw.as_ptr();
        sei.nShow = 7; // SW_SHOWMINNOACTIVE
        let ok = ShellExecuteExW(&mut sei);
        if ok != 0 {
            log(&format!("spawned via ShellExecute admin={} exe={}", admin, exe.display()));
            if sei.hProcess != 0 {
                windows_sys::Win32::Foundation::CloseHandle(sei.hProcess);
            }
        } else {
            let e = std::io::Error::last_os_error();
            log(&format!("ShellExecute err {e} admin={} exe={} exists={}", admin, exe.display(), exe.exists()));
        }
    }
}

fn kill_hwinfo() {
    let _ = Command::new("taskkill")
        .args(["/F", "/IM", "HWiNFO64.exe"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
}

/// Call about once per second. `shm_ok` = shared memory gave fresh data this tick.
pub fn tick(shm_ok: bool) {
    let t = now_s();
    if t.saturating_sub(LAST_CHECK.load(Ordering::Relaxed)) < 10 {
        return;
    }
    LAST_CHECK.store(t, Ordering::Relaxed);
    if !exe_path().exists() {
        log(&format!("exe missing: {}", exe_path().display()));
        return;
    }
    let running = process_running("HWiNFO64.exe");
    if !running {
        if t.saturating_sub(LAST_SPAWN.load(Ordering::Relaxed)) >= 20 {
            LAST_SPAWN.store(t, Ordering::Relaxed);
            spawn_hwinfo();
        }
    } else if !shm_ok {
        // HWiNFO alive but shared memory unusable (12h free limit or disabled): restart it.
        let lr = LAST_RESTART.load(Ordering::Relaxed);
        if lr == 0 {
            LAST_RESTART.store(t, Ordering::Relaxed); // startup grace: first restart after 30 min
            return;
        }
        if t.saturating_sub(lr) >= 1800 {
            LAST_RESTART.store(t, Ordering::Relaxed);
            kill_hwinfo();
            std::thread::sleep(std::time::Duration::from_millis(1200));
            spawn_hwinfo();
        }
    }
}
