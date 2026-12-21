//! NVIDIA GPU metrics via NVML (nvml.dll), loaded dynamically so AMD-only machines are unaffected.

use crate::adl::GpuMetrics;
use std::ffi::c_void;

type CInt = i32;
type CUint = u32;

#[repr(C)]
#[derive(Default)]
struct Utilization {
    gpu: u32,
    memory: u32,
}

unsafe extern "system" {
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
}

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn sym<T>(lib: *mut c_void, name: &str) -> Option<T> {
    let mut n = name.as_bytes().to_vec();
    n.push(0);
    unsafe {
        let p = GetProcAddress(lib, n.as_ptr());
        if p.is_null() {
            None
        } else {
            Some(std::mem::transmute_copy::<*mut c_void, T>(&p))
        }
    }
}

type FnTemp = unsafe extern "system" fn(*mut c_void, u32, *mut CUint) -> CInt;
type FnUtil = unsafe extern "system" fn(*mut c_void, *mut Utilization) -> CInt;
type FnClk = unsafe extern "system" fn(*mut c_void, u32, *mut CUint) -> CInt;
type FnPwr = unsafe extern "system" fn(*mut c_void, *mut CUint) -> CInt;
type FnFan = unsafe extern "system" fn(*mut c_void, *mut CUint) -> CInt;
type FnFanRpm = unsafe extern "system" fn(*mut c_void, *mut CUint) -> CInt;

pub struct Nvml {
    _lib: *mut c_void,
    handle: *mut c_void,
    f_temp: FnTemp,
    f_util: FnUtil,
    f_clk: FnClk,
    f_pwr: FnPwr,
    f_fan: FnFan,
    f_fanrpm: Option<FnFanRpm>,
}

impl Nvml {
    pub fn new() -> Result<Nvml, String> {
        unsafe {
            let mut lib = std::ptr::null_mut();
            let candidates = [
                "nvml.dll".to_string(),
                "C:\\Windows\\System32\\nvml.dll".to_string(),
                format!("{}\\nvml.dll", std::env::var("ProgramFiles").unwrap_or_else(|_| "C:\\Program Files".into())),
                format!("{}\\NVIDIA Corporation\\NVSMI\\nvml.dll", std::env::var("ProgramFiles").unwrap_or_else(|_| "C:\\Program Files".into())),
            ];
            for c in &candidates {
                let wn = w(c);
                lib = LoadLibraryW(wn.as_ptr());
                if !lib.is_null() {
                    break;
                }
            }
            if lib.is_null() {
                return Err("nvml.dll not found".into());
            }
            let f_init: Option<unsafe extern "system" fn() -> CInt> = sym(lib, "nvmlInit_v2").or_else(|| sym(lib, "nvmlInit"));
            let f_handle: Option<unsafe extern "system" fn(u32, *mut *mut c_void) -> CInt> =
                sym(lib, "nvmlDeviceGetHandleByIndex_v2").or_else(|| sym(lib, "nvmlDeviceGetHandleByIndex"));
            let (f_init, f_handle) = match (f_init, f_handle) {
                (Some(a), Some(b)) => (a, b),
                _ => return Err("nvml: missing init/handle symbols".into()),
            };
            if f_init() != 0 {
                return Err("nvmlInit failed".into());
            }
            let mut handle = std::ptr::null_mut();
            if f_handle(0, &mut handle) != 0 || handle.is_null() {
                return Err("nvml: no device".into());
            }
            let f_temp: FnTemp = sym(lib, "nvmlDeviceGetTemperature").ok_or("nvml: no temp")?;
            let f_util: FnUtil = sym(lib, "nvmlDeviceGetUtilizationRates").ok_or("nvml: no util")?;
            let f_clk: FnClk = sym(lib, "nvmlDeviceGetClockInfo").ok_or("nvml: no clock")?;
            let f_pwr: FnPwr = sym(lib, "nvmlDeviceGetPowerUsage").ok_or("nvml: no power")?;
            let f_fan: FnFan = sym(lib, "nvmlDeviceGetFanSpeed").ok_or("nvml: no fan")?;
            let f_fanrpm: Option<FnFanRpm> = sym(lib, "nvmlDeviceGetFanSpeedRPM");
            Ok(Nvml { _lib: lib, handle, f_temp, f_util, f_clk, f_pwr, f_fan, f_fanrpm })
        }
    }

    pub fn query(&self) -> Option<GpuMetrics> {
        unsafe {
            let h = self.handle;
            let mut temp = 0u32;
            let r1 = (self.f_temp)(h, 0, &mut temp); // NVML_TEMPERATURE_GPU = 0
            let mut util = Utilization::default();
            let r2 = (self.f_util)(h, &mut util);
            let mut clk = 0u32;
            let r3 = (self.f_clk)(h, 0, &mut clk); // NVML_CLOCK_GRAPHICS = 0
            let mut mclk = 0u32;
            let _ = (self.f_clk)(h, 2, &mut mclk); // NVML_CLOCK_MEM = 2
            let mut pwr_mw = 0u32;
            let r5 = (self.f_pwr)(h, &mut pwr_mw);
            let mut fan_pct = 0u32;
            let r6 = (self.f_fan)(h, &mut fan_pct);
            let mut rpm = 0u32;
            if let Some(f) = self.f_fanrpm {
                let _ = f(h, &mut rpm);
            }
            if r1 != 0 && r2 != 0 && r3 != 0 && r5 != 0 && r6 != 0 {
                return None;
            }
            Some(GpuMetrics {
                board_power_w: pwr_mw as f32 / 1000.0,
                temp_edge_c: temp as f32,
                temp_hotspot_c: temp as f32,
                temp_mem_c: 0.0,
                gfx_clk_mhz: clk as f32,
                mem_clk_mhz: mclk as f32,
                gfx_activity_pct: util.gpu as f32,
                mem_activity_pct: util.memory as f32,
                gfx_voltage_mv: 0.0,
                fan_rpm: rpm as f32,
                fan_pct: fan_pct as f32,
                vram_used_mb: 0.0,
                vram_total_mb: 0.0,
            })
        }
    }
}
