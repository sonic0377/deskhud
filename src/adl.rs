// AMD GPU metrics via ADL2 PMLog (atiadlxx.dll, dynamically loaded).
//
// Verified on RX 9070 XT (RDNA4): RDNA4 only reports BOARD_POWER(73);
// classic indices ASIC_POWER(23)/GFX_POWER(30) are not supported.

use std::ffi::c_void;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryA(name: *const u8) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
}

const GPTR: u32 = 0x0040;

extern "C" fn alloc_cb(size: i32) -> *mut c_void {
    unsafe { GlobalAlloc(GPTR, size.max(1) as usize) }
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct AdlSensor {
    pub supported: i32,
    pub value: i32,
}

#[repr(C)]
#[derive(Debug)]
pub struct PmLogData {
    pub size: i32,
    pub sensors: [AdlSensor; 256],
}

impl Default for PmLogData {
    fn default() -> Self {
        PmLogData {
            size: 4 + 256 * 8,
            sensors: [AdlSensor::default(); 256],
        }
    }
}

// PMLOG sensor ids (ADLSensorType)
pub const S_CLK_GFXCLK: usize = 1;
pub const S_CLK_MEMCLK: usize = 2;
pub const S_TEMP_EDGE: usize = 8;
pub const S_TEMP_MEM: usize = 9;
pub const S_FAN_RPM: usize = 14;
pub const S_FAN_PERCENT: usize = 15;
pub const S_ACTIVITY_GFX: usize = 19;
pub const S_ACTIVITY_MEM: usize = 20;
pub const S_GFX_VOLTAGE: usize = 21;
pub const S_ASIC_POWER: usize = 23;
pub const S_TEMP_HOTSPOT: usize = 27;
pub const S_GFX_POWER: usize = 30;
pub const S_BUS_SPEED: usize = 40;
pub const S_BUS_LANES: usize = 41;
pub const S_BOARD_POWER: usize = 73;

type CreateFn =
    unsafe extern "C" fn(extern "C" fn(i32) -> *mut c_void, i32, *mut *mut c_void) -> i32;
type QueryFn = unsafe extern "C" fn(*mut c_void, i32, *mut PmLogData) -> i32;
type DestroyFn = unsafe extern "C" fn(*mut c_void) -> i32;
type NumAdaptersFn = unsafe extern "C" fn(*mut c_void, *mut i32) -> i32;

pub struct Adl {
    ctx: *mut c_void,
    f_query: QueryFn,
    f_destroy: DestroyFn,
    f_num: Option<NumAdaptersFn>,
}

impl Adl {
    pub fn new() -> Result<Self, String> {
        unsafe {
            let lib = LoadLibraryA(b"atiadlxx.dll\0".as_ptr());
            if lib.is_null() {
                return Err("atiadlxx.dll not found".into());
            }
            let p_create = GetProcAddress(lib, b"ADL2_Main_Control_Create\0".as_ptr());
            let p_query = GetProcAddress(lib, b"ADL2_New_QueryPMLogData_Get\0".as_ptr());
            let p_destroy = GetProcAddress(lib, b"ADL2_Main_Control_Destroy\0".as_ptr());
            let p_num = GetProcAddress(lib, b"ADL2_Adapter_NumberOfAdapters_Get\0".as_ptr());
            if p_create.is_null() || p_query.is_null() || p_destroy.is_null() {
                return Err("ADL2 entry points missing".into());
            }
            let f_create: CreateFn = std::mem::transmute(p_create);
            let f_query: QueryFn = std::mem::transmute(p_query);
            let f_destroy: DestroyFn = std::mem::transmute(p_destroy);
            let f_num: Option<NumAdaptersFn> = if p_num.is_null() {
                None
            } else {
                Some(std::mem::transmute(p_num))
            };

            let mut ctx: *mut c_void = std::ptr::null_mut();
            let rc = f_create(alloc_cb, 1, &mut ctx);
            if rc != 0 {
                return Err(format!("ADL2_Main_Control_Create failed: {rc}"));
            }
            Ok(Adl {
                ctx,
                f_query,
                f_destroy,
                f_num,
            })
        }
    }

    pub fn adapter_count(&self) -> Option<i32> {
        let f = self.f_num?;
        let mut n: i32 = 0;
        let rc = unsafe { f(self.ctx, &mut n) };
        if rc == 0 {
            Some(n)
        } else {
            None
        }
    }

    /// Query the PMLog sensors of adapter index `adapter` (0-based).
    pub fn query(&self, adapter: i32) -> Option<PmLogData> {
        let mut d = PmLogData::default();
        let rc = unsafe { (self.f_query)(self.ctx, adapter, &mut d) };
        if rc == 0 {
            Some(d)
        } else {
            None
        }
    }
}

impl Drop for Adl {
    fn drop(&mut self) {
        unsafe {
            (self.f_destroy)(self.ctx);
        }
    }
}

/// A snapshot of the GPU metrics we care about.
#[derive(Debug, Clone, Copy, Default)]
pub struct GpuMetrics {
    pub board_power_w: f32,
    pub temp_edge_c: f32,
    pub temp_hotspot_c: f32,
    pub temp_mem_c: f32,
    pub gfx_clk_mhz: f32,
    pub mem_clk_mhz: f32,
    pub gfx_activity_pct: f32,
    pub mem_activity_pct: f32,
    pub gfx_voltage_mv: f32,
    pub fan_rpm: f32,
    pub fan_pct: f32,
    pub vram_used_mb: f32,
    pub vram_total_mb: f32,
}

impl GpuMetrics {
    pub fn from_pmlog(d: &PmLogData) -> Self {
        let g = |i: usize| -> f32 { d.sensors[i].value as f32 };
        // RDNA4 exposes BOARD_POWER; older cards ASIC_POWER or GFX_POWER.
        let power = if d.sensors[S_BOARD_POWER].supported != 0 {
            g(S_BOARD_POWER)
        } else if d.sensors[S_ASIC_POWER].supported != 0 {
            g(S_ASIC_POWER)
        } else if d.sensors[S_GFX_POWER].supported != 0 {
            g(S_GFX_POWER)
        } else {
            0.0
        };
        GpuMetrics {
            board_power_w: power,
            temp_edge_c: g(S_TEMP_EDGE),
            temp_hotspot_c: g(S_TEMP_HOTSPOT),
            temp_mem_c: g(S_TEMP_MEM),
            gfx_clk_mhz: g(S_CLK_GFXCLK),
            mem_clk_mhz: g(S_CLK_MEMCLK),
            gfx_activity_pct: g(S_ACTIVITY_GFX),
            mem_activity_pct: g(S_ACTIVITY_MEM),
            gfx_voltage_mv: g(S_GFX_VOLTAGE),
            fan_rpm: g(S_FAN_RPM),
            fan_pct: g(S_FAN_PERCENT),
            vram_used_mb: 0.0,
            vram_total_mb: 0.0,
        }
    }
}
